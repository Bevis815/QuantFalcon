// SPDX-License-Identifier: GPL-3.0-only
//! Independent TCP connection built on the standard library.
//!
//! Connection attempts run on a worker thread and can be cancelled. The socket
//! is non-blocking; `poll` performs one receive pass and writes queued output.
//! The endpoint policy is checked before starting a connection task.

use super::buffer::ReceiveBuffer;
use super::endpoint::EndpointPolicy;
use super::error::TransportError;
use super::event::{ReceiveContext, TransportEvent, TransportOrigin};
use super::send_queue::{DEFAULT_SEND_CAPACITY, SendQueue};
use super::session_state::{SessionIdentity, TransportState};
use std::io::{ErrorKind, Read};
use std::net::{Shutdown, SocketAddr, TcpStream};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::thread;
use std::time::{Duration, Instant, SystemTime};

static NEXT_CONNECTION_ID: AtomicU64 = AtomicU64::new(1);

/// Size of the temporary buffer used by one `read` call.
pub const READ_CHUNK: usize = 0x2000;
const SESSION_WRITE_BUDGET: usize = 64 * 1024;

#[derive(Debug, Clone)]
pub struct TcpOptions {
    pub connect_timeout: Duration,
    pub send_capacity: usize,
    pub origin: TransportOrigin,
    pub endpoint_policy: EndpointPolicy,
}

impl Default for TcpOptions {
    fn default() -> Self {
        Self {
            connect_timeout: Duration::from_secs(5),
            send_capacity: DEFAULT_SEND_CAPACITY,
            origin: TransportOrigin::TestData,
            endpoint_policy: EndpointPolicy::default(),
        }
    }
}

struct PendingConnect {
    receiver: Receiver<(Instant, std::io::Result<TcpStream>)>,
    cancelled: Arc<AtomicBool>,
    started: Instant,
    worker: Option<thread::JoinHandle<()>>,
}

pub(super) struct RawRead {
    pub context: ReceiveContext,
    pub bytes: Vec<u8>,
}

pub struct TcpConnection {
    identity: SessionIdentity,
    options: TcpOptions,
    state: TransportState,
    stream: Option<TcpStream>,
    pending: Option<PendingConnect>,
    endpoint: Option<SocketAddr>,
    send_queue: SendQueue,
    receive: Option<ReceiveBuffer>,
    events: Vec<TransportEvent>,
    bytes_sent: u64,
    bytes_received: u64,
}

#[cfg(windows)]
fn socket_handle(stream: &TcpStream) -> Option<u64> {
    use std::os::windows::io::AsRawSocket;
    Some(stream.as_raw_socket())
}

#[cfg(not(windows))]
fn socket_handle(stream: &TcpStream) -> Option<u64> {
    use std::os::fd::AsRawFd;
    Some(stream.as_raw_fd() as u64)
}

impl TcpConnection {
    pub fn new(channel_key: u32, subconnection_index: u32, options: TcpOptions) -> Self {
        Self {
            identity: SessionIdentity {
                connection_id: NEXT_CONNECTION_ID.fetch_add(1, Ordering::Relaxed),
                channel_key,
                subconnection_index,
            },
            send_queue: SendQueue::new(options.send_capacity),
            options,
            state: TransportState::Disconnected,
            stream: None,
            pending: None,
            endpoint: None,
            receive: None,
            events: Vec::new(),
            bytes_sent: 0,
            bytes_received: 0,
        }
    }

    pub fn identity(&self) -> SessionIdentity {
        self.identity
    }

    pub fn state(&self) -> TransportState {
        self.state
    }

    pub fn endpoint(&self) -> Option<SocketAddr> {
        self.endpoint
    }

    pub fn origin(&self) -> TransportOrigin {
        self.options.origin
    }

    /// Current socket handle, for diagnostics only.
    pub fn socket_handle(&self) -> Option<u64> {
        self.stream.as_ref().and_then(socket_handle)
    }

    pub fn queued_send_bytes(&self) -> usize {
        self.send_queue.queued()
    }

    pub fn pending_receive_bytes(&self) -> usize {
        self.receive.as_ref().map_or(0, ReceiveBuffer::pending)
    }

    pub fn bytes_sent(&self) -> u64 {
        self.bytes_sent
    }

    pub fn bytes_received(&self) -> u64 {
        self.bytes_received
    }

    pub fn take_events(&mut self) -> Vec<TransportEvent> {
        std::mem::take(&mut self.events)
    }

    /// Starts a connection attempt on a worker thread and returns immediately.
    pub fn begin_connect(&mut self, endpoint: SocketAddr) -> Result<(), TransportError> {
        self.begin_connect_with(endpoint, TcpStream::connect_timeout)
    }

    fn begin_connect_with(
        &mut self,
        endpoint: SocketAddr,
        connect: impl FnOnce(&SocketAddr, Duration) -> std::io::Result<TcpStream> + Send + 'static,
    ) -> Result<(), TransportError> {
        self.options.endpoint_policy.check(endpoint)?;
        if matches!(
            self.state,
            TransportState::Connecting | TransportState::Connected
        ) {
            return Err(TransportError::InvalidState("connection already started"));
        }
        let timeout = self.options.connect_timeout;
        if timeout.is_zero() {
            return Err(TransportError::InvalidState(
                "connect timeout must be nonzero",
            ));
        }
        let started = Instant::now();
        let cancelled = Arc::new(AtomicBool::new(false));
        let worker_cancelled = Arc::clone(&cancelled);
        let (tx, rx) = mpsc::channel();
        let worker = thread::Builder::new()
            .name("tcp-connect".into())
            .spawn(move || {
                if worker_cancelled.load(Ordering::Acquire) {
                    return;
                }
                let remaining = timeout.saturating_sub(started.elapsed());
                let result = if remaining.is_zero() {
                    Err(ErrorKind::TimedOut.into())
                } else {
                    connect(&endpoint, remaining).and_then(|stream| {
                        stream.set_nonblocking(true)?;
                        stream.set_nodelay(true)?;
                        Ok(stream)
                    })
                };
                let completed = Instant::now();
                if !worker_cancelled.load(Ordering::Acquire) {
                    // Dropping the receiver on cancellation also drops any result
                    // sent concurrently, or makes this send return the socket.
                    let _ = tx.send((completed, result));
                }
            })
            .map_err(|error| TransportError::io("spawn connect worker", &error))?;
        self.release_io();
        self.endpoint = Some(endpoint);
        self.pending = Some(PendingConnect {
            receiver: rx,
            cancelled,
            started,
            worker: Some(worker),
        });
        self.state = TransportState::Connecting;
        Ok(())
    }

    /// Checks the connection attempt. Returns the current state.
    pub fn poll_connect(&mut self) -> Result<TransportState, TransportError> {
        let Some(pending) = self.pending.as_ref() else {
            return Ok(self.state);
        };
        let timeout = self.options.connect_timeout;
        match pending.receiver.try_recv() {
            Ok((completed, _)) if completed.duration_since(pending.started) >= timeout => {
                Err(self.fail_connect(TransportError::Timeout("connect")))
            }
            Ok((_, Ok(stream))) => {
                self.finish_pending();
                let handle = socket_handle(&stream);
                self.stream = Some(stream);
                self.state = TransportState::Connected;
                self.events.push(TransportEvent::Connected {
                    connection_id: self.identity.connection_id,
                    socket_handle: handle,
                });
                Ok(self.state)
            }
            Ok((_, Err(error))) => {
                let failure = if error.kind() == ErrorKind::TimedOut {
                    TransportError::Timeout("connect")
                } else {
                    TransportError::io("connect", &error)
                };
                Err(self.fail_connect(failure))
            }
            Err(TryRecvError::Empty) if pending.started.elapsed() >= timeout => {
                Err(self.fail_connect(TransportError::Timeout("connect")))
            }
            Err(TryRecvError::Empty) => Ok(self.state),
            Err(TryRecvError::Disconnected) => Err(self.fail_connect(TransportError::Io {
                operation: "connect",
                kind: ErrorKind::Other,
                message: "connect worker ended without a result".to_owned(),
            })),
        }
    }

    fn fail_connect(&mut self, error: TransportError) -> TransportError {
        self.cancel_connect();
        self.fail(error.clone());
        error
    }

    /// Waits until the connection attempt finishes or `limit` passes.
    pub fn wait_connected(&mut self, limit: Duration) -> Result<TransportState, TransportError> {
        let started = Instant::now();
        loop {
            let state = self.poll_connect()?;
            if state != TransportState::Connecting {
                return Ok(state);
            }
            let remaining = limit.saturating_sub(started.elapsed());
            if remaining.is_zero() {
                return Err(self.fail_connect(TransportError::Timeout("connect")));
            }
            thread::sleep(remaining.min(Duration::from_millis(2)));
        }
    }

    /// Cancels a connection attempt. A socket opened afterwards is closed by the worker.
    pub fn cancel_connect(&mut self) {
        if let Some(pending) = self.pending.as_ref() {
            pending.cancelled.store(true, Ordering::Release);
        }
        if self.state == TransportState::Connecting {
            self.finish_pending();
            self.state = TransportState::Cancelled;
        }
    }

    fn finish_pending(&mut self) {
        if let Some(mut pending) = self.pending.take() {
            // The worker is not joined: a pending connect may last until its timeout.
            if let Some(worker) = pending.worker.take() {
                if worker.is_finished() {
                    let _ = worker.join();
                }
            }
        }
    }

    /// Connects and waits for completion.
    pub fn connect(&mut self, endpoint: SocketAddr) -> Result<(), TransportError> {
        self.begin_connect(endpoint)?;
        match self.wait_connected(self.options.connect_timeout)? {
            TransportState::Connected => Ok(()),
            other => Err(TransportError::InvalidState(other.as_str())),
        }
    }

    /// Queues bytes for sending and writes as much as the socket accepts now.
    pub fn send(&mut self, bytes: &[u8]) -> Result<usize, TransportError> {
        self.enqueue_send(bytes)?;
        self.flush()
    }

    pub(super) fn enqueue_send(&mut self, bytes: &[u8]) -> Result<(), TransportError> {
        if self.state != TransportState::Connected {
            return Err(TransportError::NotConnected);
        }
        self.send_queue.push(bytes)
    }

    /// Writes queued bytes until the queue is empty or the socket would block.
    pub fn flush(&mut self) -> Result<usize, TransportError> {
        self.flush_budget(usize::MAX)
    }

    fn flush_budget(&mut self, budget: usize) -> Result<usize, TransportError> {
        let Some(stream) = self.stream.as_mut() else {
            return Err(TransportError::NotConnected);
        };
        let (written_total, result) = self.send_queue.write_available(stream, budget);
        if written_total > 0 {
            self.bytes_sent += written_total as u64;
            self.events.push(TransportEvent::Sent {
                connection_id: self.identity.connection_id,
                bytes: written_total,
            });
        }
        if let Err(error) = result {
            let failure = if error.kind() == ErrorKind::WriteZero {
                TransportError::PeerClosed
            } else {
                TransportError::io("send", &error)
            };
            self.fail(failure.clone());
            return Err(failure);
        }
        Ok(written_total)
    }

    /// Writes all queued bytes, waiting up to `limit`.
    pub fn flush_within(&mut self, limit: Duration) -> Result<(), TransportError> {
        let deadline = Instant::now() + limit;
        loop {
            self.flush()?;
            if self.send_queue.is_empty() {
                return Ok(());
            }
            if Instant::now() >= deadline {
                return Err(TransportError::Timeout("send"));
            }
            thread::sleep(Duration::from_millis(1));
        }
    }

    /// Reads available bytes once, decodes frames, and writes queued output.
    pub fn poll(&mut self) -> Result<Vec<TransportEvent>, TransportError> {
        self.poll_io(usize::MAX, usize::MAX, |connection, read| {
            connection.accept_received(read)
        })?;
        Ok(self.take_events())
    }

    /// Session path: pass raw bytes to Channel's decoder, at most one socket
    /// read per tick so a continuously readable peer cannot starve cancellation.
    pub(super) fn poll_raw(&mut self) -> (Option<RawRead>, Result<(), TransportError>) {
        let mut read = None;
        let result = self.poll_io(1, SESSION_WRITE_BUDGET, |_, received| read = Some(received));
        self.events.clear();
        let result = if result.is_ok() && self.state == TransportState::Failed {
            Err(TransportError::PeerClosed)
        } else {
            result
        };
        (read, result)
    }

    fn poll_io(
        &mut self,
        max_reads: usize,
        write_budget: usize,
        accept: impl FnOnce(&mut Self, RawRead),
    ) -> Result<(), TransportError> {
        if self.state != TransportState::Connected {
            return Err(TransportError::NotConnected);
        }
        self.flush_budget(write_budget)?;
        let stream = self.stream.as_mut().ok_or(TransportError::NotConnected)?;
        let mut chunk = [0u8; READ_CHUNK];
        let mut received = Vec::new();
        let mut closed = false;
        let mut failure = None;
        let mut reads = 0;
        while reads < max_reads {
            match stream.read(&mut chunk) {
                Ok(0) => {
                    closed = true;
                    break;
                }
                Ok(n) => {
                    received.extend_from_slice(&chunk[..n]);
                    reads += 1;
                }
                Err(error) if error.kind() == ErrorKind::WouldBlock => break,
                Err(error) if error.kind() == ErrorKind::Interrupted => {}
                Err(error) => {
                    failure = Some(TransportError::io("receive", &error));
                    break;
                }
            }
        }
        if !received.is_empty() {
            self.bytes_received += received.len() as u64;
            let context = ReceiveContext {
                connection_id: self.identity.connection_id,
                channel_key: self.identity.channel_key,
                subconnection_index: self.identity.subconnection_index,
                socket_handle: self.socket_handle(),
                received_at: SystemTime::now(),
                connection_state: self.state,
                origin: self.options.origin,
            };
            accept(
                self,
                RawRead {
                    context,
                    bytes: received,
                },
            );
        }
        if let Some(error) = failure {
            self.fail(error.clone());
            return Err(error);
        }
        if closed {
            self.release_io();
            self.state = TransportState::Failed;
            self.events.push(TransportEvent::PeerClosed {
                connection_id: self.identity.connection_id,
            });
        }
        Ok(())
    }

    fn accept_received(&mut self, RawRead { context, bytes }: RawRead) {
        self.events.push(TransportEvent::Received {
            connection_id: context.connection_id,
            channel_key: context.channel_key,
            subconnection_index: context.subconnection_index,
            received_bytes: bytes.len(),
            received_at: context.received_at,
            connection_state: context.connection_state,
            socket_handle: context.socket_handle,
            origin: context.origin,
        });
        let (frames, notices, _) = self
            .receive
            .get_or_insert_with(ReceiveBuffer::new)
            .push(&bytes);
        for notice in notices {
            self.events.push(TransportEvent::DecoderNotice {
                connection_id: self.identity.connection_id,
                notice,
            });
        }
        for frame in frames {
            self.events.push(TransportEvent::Frame {
                context: context.clone(),
                frame,
            });
        }
    }

    /// Polls until at least one complete frame arrives or `limit` passes.
    pub fn receive_frames_within(
        &mut self,
        limit: Duration,
    ) -> Result<Vec<TransportEvent>, TransportError> {
        let deadline = Instant::now() + limit;
        let mut collected = Vec::new();
        loop {
            let events = match self.poll() {
                Ok(events) => events,
                Err(error) => {
                    collected.extend(self.take_events());
                    if collected
                        .iter()
                        .any(|event| matches!(event, TransportEvent::Frame { .. }))
                    {
                        return Ok(collected);
                    }
                    return Err(error);
                }
            };
            collected.extend(events);
            if collected
                .iter()
                .any(|event| matches!(event, TransportEvent::Frame { .. }))
            {
                return Ok(collected);
            }
            if self.state != TransportState::Connected {
                return Err(TransportError::PeerClosed);
            }
            if Instant::now() >= deadline {
                return Err(TransportError::Timeout("receive"));
            }
            thread::sleep(Duration::from_millis(2));
        }
    }

    fn fail(&mut self, error: TransportError) {
        self.release_io();
        self.state = TransportState::Failed;
        self.events.push(TransportEvent::Failed {
            connection_id: self.identity.connection_id,
            message: error.to_string(),
        });
    }

    fn release_stream(&mut self) {
        if let Some(stream) = self.stream.take() {
            let _ = stream.shutdown(Shutdown::Both);
        }
    }

    fn release_io(&mut self) {
        self.release_stream();
        self.send_queue.clear();
        self.receive = None;
    }

    /// Closes the connection from this side and releases buffers.
    pub fn close(&mut self) {
        if self.state == TransportState::Connecting {
            self.cancel_connect();
        }
        self.release_io();
        self.pending = None;
        if self.state != TransportState::Cancelled {
            self.state = TransportState::Closed;
        }
        self.events.push(TransportEvent::Closed {
            connection_id: self.identity.connection_id,
        });
    }
}

impl Drop for TcpConnection {
    fn drop(&mut self) {
        if let Some(pending) = self.pending.as_ref() {
            pending.cancelled.store(true, Ordering::SeqCst);
        }
        self.release_stream();
    }
}

#[cfg(test)]
#[path = "connect_tests.rs"]
mod connect_tests;
