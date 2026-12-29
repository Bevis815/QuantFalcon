// SPDX-License-Identifier: GPL-3.0-only
//! Receive buffer backed by the existing generic frame decoder.

pub use super::send_queue::{DEFAULT_SEND_CAPACITY, SendQueue};
use crate::quote::reassembly::{FramePacket, PacketReassembler, ReassemblyNotice};

/// Receive buffer backed by the existing generic frame decoder.
#[derive(Debug)]
pub struct ReceiveBuffer {
    decoder: PacketReassembler,
}

impl Default for ReceiveBuffer {
    fn default() -> Self {
        Self::new()
    }
}

impl ReceiveBuffer {
    pub fn new() -> Self {
        Self {
            decoder: PacketReassembler::new(),
        }
    }

    /// Capacity of the decoder buffer, `0x11000` bytes.
    pub fn capacity(&self) -> usize {
        crate::quote::reassembly::RING_CAPACITY
    }

    /// Bytes of incomplete frames currently held.
    pub fn pending(&self) -> usize {
        self.decoder.buffered_len()
    }

    /// Appends received bytes and returns complete frames.
    pub fn push(&mut self, bytes: &[u8]) -> (Vec<FramePacket>, Vec<ReassemblyNotice>, bool) {
        let frames = self.decoder.push(bytes);
        let notices = self.decoder.take_notices();
        let rejected = notices
            .iter()
            .any(|notice| matches!(notice, ReassemblyNotice::BufferOverflow { .. }));
        (frames, notices, rejected)
    }

    pub fn clear(&mut self) {
        self.decoder.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::transport::error::TransportError;

    #[test]
    fn send_queue_keeps_order_across_partial_writes() {
        let mut queue = SendQueue::new(16);
        queue.push(b"abcd").unwrap();
        queue.push(b"efgh").unwrap();
        assert_eq!(queue.front(), b"abcd");
        queue.advance(2);
        assert_eq!(queue.front(), b"cd");
        queue.advance(2);
        assert_eq!(queue.front(), b"efgh");
        queue.advance(4);
        assert!(queue.is_empty());
    }

    #[test]
    fn send_queue_rejects_data_beyond_capacity() {
        let mut queue = SendQueue::new(4);
        queue.push(b"abc").unwrap();
        assert_eq!(
            queue.push(b"de"),
            Err(TransportError::SendQueueFull {
                queued: 3,
                capacity: 4
            })
        );
        assert_eq!(queue.queued(), 3);
    }
}
