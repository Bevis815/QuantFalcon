// SPDX-License-Identifier: GPL-3.0-only
//! One independently managed TCP subconnection.

use super::callback::{ChannelCallback, ChannelEvent};
use super::channel::ChannelReceiver;
use super::error::TransportError;
use super::frame_queue::FrameQueue;
use super::session_state::SessionUpdate;
pub use super::session_state::{SessionIdentity, TransportState};
use super::tcp::{TcpConnection, TcpOptions};
use std::net::SocketAddr;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::{Arc, Condvar, Mutex};
use std::thread;
use std::time::Duration;

const POLL_INTERVAL: Duration = Duration::from_millis(2);

struct SessionIo {
    connection: Option<TcpConnection>,
    state: TransportState,
    pending: Vec<ChannelEvent>,
    worker_running: bool,
    wake: bool,
    retired: bool,
}

impl SessionIo {
    fn transition(
        &mut self,
        connection: &TcpConnection,
        state: TransportState,
        error: Option<TransportError>,
    ) {
        let previous = std::mem::replace(&mut self.state, state);
        self.pending.push(ChannelEvent::State(SessionUpdate {
            identity: connection.identity(),
            previous,
            state,
            error,
            origin: connection.origin(),
        }));
    }

    fn pump(&mut self, receiver: &mut ChannelReceiver) {
        let Some(mut connection) = self.connection.take() else {
            receiver.reset();
            return;
        };
        let result = if self.state == TransportState::Connecting {
            connection.poll_connect().map(|state| {
                if state == TransportState::Connected {
                    self.transition(&connection, state, None);
                }
            })
        } else {
            let (read, result) = connection.poll_raw();
            if let Some(read) = read {
                receiver.accept(read, &mut self.pending);
            }
            result
        };
        if let Err(error) = result {
            connection.close();
            receiver.reset();
            self.transition(&connection, TransportState::Failed, Some(error));
        } else {
            self.connection = Some(connection);
        }
    }
}

struct Worker {
    io: Mutex<SessionIo>,
    ready: Condvar,
    callback: Arc<dyn ChannelCallback>,
    frames: Arc<FrameQueue>,
}

impl Worker {
    fn run(&self) {
        let mut receiver = ChannelReceiver::new(Arc::clone(&self.frames));
        loop {
            let events = {
                let mut io = self.io.lock().unwrap();
                if !io.wake && io.connection.is_some() {
                    (io, _) = self.ready.wait_timeout(io, POLL_INTERVAL).unwrap();
                }
                io.wake = false;
                if io.pending.is_empty() {
                    io.pump(&mut receiver);
                }
                if io.connection.is_none() && io.pending.is_empty() {
                    io.worker_running = false;
                    return;
                }
                std::mem::take(&mut io.pending)
            };
            for event in events {
                // A business callback must not kill the worker or strand its socket.
                let _ = catch_unwind(AssertUnwindSafe(|| self.callback.on_event(event)));
            }
        }
    }
}

pub struct TcpSession {
    channel_key: u32,
    subconnection_index: u32,
    options: TcpOptions,
    worker: Arc<Worker>,
}

impl TcpSession {
    pub(super) fn new(
        channel_key: u32,
        subconnection_index: u32,
        options: TcpOptions,
        frames: Arc<FrameQueue>,
        callback: Arc<dyn ChannelCallback>,
    ) -> Self {
        Self {
            channel_key,
            subconnection_index,
            options,
            worker: Arc::new(Worker {
                io: Mutex::new(SessionIo {
                    connection: None,
                    state: TransportState::Disconnected,
                    pending: Vec::new(),
                    worker_running: false,
                    wake: false,
                    retired: false,
                }),
                ready: Condvar::new(),
                callback,
                frames,
            }),
        }
    }

    pub(super) fn connect(&self, endpoint: SocketAddr) -> Result<SessionIdentity, TransportError> {
        let mut io = self.worker.io.lock().unwrap();
        if io.retired || io.connection.is_some() {
            return Err(TransportError::InvalidState(
                "session closed or already active",
            ));
        }
        let mut connection = TcpConnection::new(
            self.channel_key,
            self.subconnection_index,
            self.options.clone(),
        );
        connection.begin_connect(endpoint)?;
        if !io.worker_running {
            let worker = Arc::clone(&self.worker);
            thread::Builder::new()
                .name("tcp-session".into())
                .spawn(move || worker.run())
                .map_err(|error| TransportError::io("spawn session worker", &error))?;
            io.worker_running = true;
        }
        let identity = connection.identity();
        io.transition(&connection, TransportState::Connecting, None);
        io.connection = Some(connection);
        self.wake(&mut io);
        Ok(identity)
    }

    pub(super) fn state(&self) -> TransportState {
        self.worker.io.lock().unwrap().state
    }

    pub(super) fn queued_send_bytes(&self) -> usize {
        self.worker
            .io
            .lock()
            .unwrap()
            .connection
            .as_ref()
            .map_or(0, TcpConnection::queued_send_bytes)
    }

    pub(super) fn send(&self, bytes: &[u8]) -> Result<(), TransportError> {
        let mut io = self.worker.io.lock().unwrap();
        io.connection
            .as_mut()
            .ok_or(TransportError::NotConnected)?
            .enqueue_send(bytes)?;
        self.wake(&mut io);
        Ok(())
    }

    pub(super) fn disconnect(&self) {
        self.stop(false);
    }

    pub(super) fn retire(&self) {
        self.stop(true);
    }

    fn stop(&self, retire: bool) {
        let mut io = self.worker.io.lock().unwrap();
        io.retired |= retire;
        if let Some(mut connection) = io.connection.take() {
            connection.close();
            let error = (connection.state() == TransportState::Cancelled)
                .then_some(TransportError::Cancelled);
            io.transition(&connection, connection.state(), error);
            self.wake(&mut io);
        }
    }

    fn wake(&self, io: &mut SessionIo) {
        io.wake = true;
        self.worker.ready.notify_one();
    }
}

impl Drop for TcpSession {
    fn drop(&mut self) {
        self.retire();
    }
}
