// SPDX-License-Identifier: GPL-3.0-only
//! A channel owns one session and one receive FIFO per subconnection index.

use super::buffer::ReceiveBuffer;
use super::callback::{ChannelCallback, ChannelEvent};
use super::error::TransportError;
use super::frame_queue::{FrameQueue, ReceivedFrame};
use super::session::TcpSession;
use super::session_state::{SessionIdentity, TransportState};
use super::tcp::{RawRead, TcpOptions};
use std::net::SocketAddr;
use std::sync::{Arc, RwLock};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ChannelKey(pub u32);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SubConnection(pub u16);

struct Child {
    session: TcpSession,
    frames: Arc<FrameQueue>,
}

pub struct Channel {
    key: ChannelKey,
    children: Vec<Child>,
    closed: RwLock<bool>,
}

impl Channel {
    pub(super) fn new(
        key: ChannelKey,
        subconnections: u16,
        options: TcpOptions,
        callback: &Arc<dyn ChannelCallback>,
    ) -> Self {
        let children = (0..subconnections)
            .map(|index| {
                let frames = Arc::new(FrameQueue::default());
                Child {
                    session: TcpSession::new(
                        key.0,
                        u32::from(index),
                        options.clone(),
                        Arc::clone(&frames),
                        Arc::clone(callback),
                    ),
                    frames,
                }
            })
            .collect();
        Self {
            key,
            children,
            closed: RwLock::new(false),
        }
    }

    pub fn key(&self) -> ChannelKey {
        self.key
    }

    pub fn subconnection_count(&self) -> usize {
        self.children.len()
    }

    fn child(&self, sub: SubConnection) -> Result<&Child, TransportError> {
        self.children
            .get(usize::from(sub.0))
            .ok_or(TransportError::SubConnectionNotFound(sub.0))
    }

    /// Starts an asynchronous connection under the configured endpoint policy.
    /// A retry gets a new identity; Connected refers only to the TCP stream.
    pub fn connect(
        &self,
        sub: SubConnection,
        endpoint: SocketAddr,
    ) -> Result<SessionIdentity, TransportError> {
        let closed = self.closed.read().unwrap();
        if *closed {
            return Err(TransportError::InvalidState("channel closed"));
        }
        self.child(sub)?.session.connect(endpoint)
    }

    pub fn state(&self, sub: SubConnection) -> Result<TransportState, TransportError> {
        Ok(self.child(sub)?.session.state())
    }

    /// Success means copied into the session's FIFO, not sent or acknowledged.
    pub fn send(&self, sub: SubConnection, bytes: &[u8]) -> Result<(), TransportError> {
        let closed = self.closed.read().unwrap();
        if *closed {
            return Err(TransportError::NotConnected);
        }
        self.child(sub)?.session.send(bytes)
    }

    pub fn queued_send_bytes(&self, sub: SubConnection) -> Result<usize, TransportError> {
        Ok(self.child(sub)?.session.queued_send_bytes())
    }

    pub fn frame_queue(&self, sub: SubConnection) -> Result<Arc<FrameQueue>, TransportError> {
        Ok(Arc::clone(&self.child(sub)?.frames))
    }

    /// Stops only this session. Explicit `connect` can start a new attempt.
    pub fn disconnect(&self, sub: SubConnection) -> Result<(), TransportError> {
        self.child(sub)?.session.disconnect();
        Ok(())
    }

    /// Retires all sessions, discards unread frames and rejects new operations.
    /// Outstanding callback references remain valid.
    pub fn close(&self) {
        let mut closed = self.closed.write().unwrap();
        if !*closed {
            *closed = true;
            for child in &self.children {
                child.session.retire();
                child.frames.clear();
            }
        }
    }
}

impl Drop for Channel {
    fn drop(&mut self) {
        self.close();
    }
}

/// Channel's receive pipeline, run by a session worker with a decoder local
/// to the current connection attempt. No decoder or FIFO crosses child indexes.
pub(super) struct ChannelReceiver {
    frames: Arc<FrameQueue>,
    decoder: Option<(u64, ReceiveBuffer)>,
}

impl ChannelReceiver {
    pub(super) fn new(frames: Arc<FrameQueue>) -> Self {
        Self {
            frames,
            decoder: None,
        }
    }

    pub(super) fn reset(&mut self) {
        self.decoder = None;
    }

    pub(super) fn accept(
        &mut self,
        RawRead { context, bytes }: RawRead,
        pending: &mut Vec<ChannelEvent>,
    ) {
        let id = context.connection_id;
        if self.decoder.as_ref().map(|(current, _)| *current) != Some(id) {
            self.decoder = Some((id, ReceiveBuffer::new()));
        }
        let (_, decoder) = self.decoder.as_mut().unwrap();
        let (packets, notices, _) = decoder.push(&bytes);
        pending.extend(
            notices
                .into_iter()
                .map(|notice| ChannelEvent::DecoderNotice {
                    context: context.clone(),
                    notice,
                }),
        );
        for packet in packets {
            let frame = Arc::new(ReceivedFrame {
                context: context.clone(),
                packet,
            });
            self.frames.push(Arc::clone(&frame));
            pending.push(ChannelEvent::Frame(frame));
        }
    }
}
