// SPDX-License-Identifier: GPL-3.0-only
//! Owned FIFO for socket writes. A partially written entry stays at the head.

use super::error::TransportError;
use std::collections::VecDeque;
use std::io::{self, ErrorKind, Write};

pub const DEFAULT_SEND_CAPACITY: usize = 1 << 20;

#[derive(Debug)]
pub struct SendQueue {
    chunks: VecDeque<Vec<u8>>,
    offset: usize,
    queued: usize,
    capacity: usize,
}

impl SendQueue {
    pub fn new(capacity: usize) -> Self {
        Self {
            chunks: VecDeque::new(),
            offset: 0,
            queued: 0,
            capacity,
        }
    }

    pub fn queued(&self) -> usize {
        self.queued
    }

    pub fn is_empty(&self) -> bool {
        self.queued == 0
    }

    pub fn capacity(&self) -> usize {
        self.capacity
    }

    /// Copies the entire submission or rejects it without changing the queue.
    pub fn push(&mut self, bytes: &[u8]) -> Result<(), TransportError> {
        if bytes.len() > self.capacity - self.queued {
            return Err(TransportError::SendQueueFull {
                queued: self.queued,
                capacity: self.capacity,
            });
        }
        if !bytes.is_empty() {
            self.chunks.push_back(bytes.to_vec());
            self.queued += bytes.len();
        }
        Ok(())
    }

    pub fn front(&self) -> &[u8] {
        self.chunks
            .front()
            .map_or(&[], |chunk| &chunk[self.offset..])
    }

    pub fn advance(&mut self, mut count: usize) {
        while let Some(chunk) = self.chunks.front() {
            let remaining = chunk.len() - self.offset;
            if count < remaining {
                self.offset += count;
                self.queued -= count;
                break;
            }
            self.chunks.pop_front();
            self.offset = 0;
            self.queued -= remaining;
            count -= remaining;
        }
    }

    /// The writer borrows the head only until `write` returns. Advance only
    /// by the accepted bytes; a WouldBlock leaves the suffix queued.
    pub(super) fn write_available(
        &mut self,
        writer: &mut impl Write,
        budget: usize,
    ) -> (usize, io::Result<()>) {
        let mut written = 0;
        while written < budget && !self.is_empty() {
            let front = self.front();
            match writer.write(&front[..front.len().min(budget - written)]) {
                Ok(0) => return (written, Err(ErrorKind::WriteZero.into())),
                Ok(n) => {
                    self.advance(n);
                    written += n;
                }
                Err(error) if error.kind() == ErrorKind::WouldBlock => break,
                Err(error) if error.kind() == ErrorKind::Interrupted => continue,
                Err(error) => return (written, Err(error)),
            }
        }
        (written, Ok(()))
    }

    pub fn clear(&mut self) {
        self.chunks.clear();
        self.offset = 0;
        self.queued = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_data_short_writes_and_would_block_preserve_owned_fifo() {
        struct TestDataWriter {
            bytes: Vec<u8>,
            budget: usize,
        }

        impl Write for TestDataWriter {
            fn write(&mut self, input: &[u8]) -> io::Result<usize> {
                if self.budget == 0 {
                    return Err(ErrorKind::WouldBlock.into());
                }
                let n = input.len().min(self.budget).min(2);
                self.bytes.extend_from_slice(&input[..n]);
                self.budget -= n;
                Ok(n)
            }

            fn flush(&mut self) -> io::Result<()> {
                Ok(())
            }
        }

        let mut queue = SendQueue::new(8);
        let mut caller = *b"abcd";
        queue.push(&caller).unwrap();
        caller.fill(b'x');
        queue.push(b"efgh").unwrap();
        assert!(matches!(
            queue.push(b"!"),
            Err(TransportError::SendQueueFull { .. })
        ));
        let mut writer = TestDataWriter {
            bytes: Vec::new(),
            budget: 3,
        };
        let (n, result) = queue.write_available(&mut writer, usize::MAX);
        result.unwrap();
        assert_eq!(n, 3);
        assert_eq!(queue.front(), b"d");
        assert_eq!(queue.queued(), 5);
        writer.budget = 5;
        let (n, result) = queue.write_available(&mut writer, 4);
        result.unwrap();
        assert_eq!(n, 4);
        assert_eq!(queue.front(), b"h");
        let (n, result) = queue.write_available(&mut writer, usize::MAX);
        result.unwrap();
        assert_eq!(n, 1);
        assert_eq!(writer.bytes, b"abcdefgh");
        assert!(queue.is_empty());
    }
}
