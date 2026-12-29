// SPDX-License-Identifier: GPL-3.0-only

use super::minute_response::{MinuteResponse, SOURCE_RECORD_SIZE};
use std::collections::HashMap;

pub const MAIN_CAPACITY: usize = 0x2bf20;
pub const OTHER_CAPACITY: usize = 0x11940;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SegmentKey {
    pub market: u8,
    pub contract: u16,
}

#[derive(Debug, Clone, Default)]
pub struct SegmentBuffer {
    pub bytes: Vec<u8>,
    pub received_indices: Vec<u16>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SegmentOutcome {
    Waiting { accumulated: usize },
    Complete { data: Vec<u8>, record_count: usize, header: Vec<u8>, date_position: u16, data_type: u16, request_id: u32 },
}

#[derive(Debug, Default)]
pub struct SegmentAssembler {
    buffers: HashMap<SegmentKey, SegmentBuffer>,
    capacity: usize,
}

impl SegmentAssembler {
    pub fn new(capacity: usize) -> Self {
        Self { buffers: HashMap::new(), capacity }
    }

    pub fn buffer(&self, key: SegmentKey) -> Option<&SegmentBuffer> {
        self.buffers.get(&key)
    }

    pub fn accept(&mut self, response: &MinuteResponse) -> SegmentOutcome {
        let key = SegmentKey { market: response.market, contract: response.contract };
        let capacity = if self.capacity == 0 { MAIN_CAPACITY } else { self.capacity };
        let buffer = self.buffers.entry(key).or_default();
        if response.segment_index == 0 {
            buffer.bytes.clear();
            buffer.received_indices.clear();
        }
        if !response.payload.is_empty() {
            append_with_capacity(&mut buffer.bytes, &response.payload, capacity);
        }
        buffer.received_indices.push(response.segment_index);

        if u32::from(response.segment_index) + 1 < u32::from(response.segment_total) {
            return SegmentOutcome::Waiting { accumulated: buffer.bytes.len() };
        }
        SegmentOutcome::Complete {
            record_count: buffer.bytes.len() / SOURCE_RECORD_SIZE,
            data: buffer.bytes.clone(),
            header: response.header.clone(),
            date_position: response.date_position,
            data_type: super::minute_response::restored_type(response.data_type),
            request_id: response.request_id,
        }
    }
}

pub fn append_with_capacity(buffer: &mut Vec<u8>, incoming: &[u8], capacity: usize) {
    let mut source = incoming;
    if incoming.len() >= capacity {
        buffer.clear();
        source = &incoming[incoming.len() - capacity..];
    } else if buffer.len() + incoming.len() > capacity {
        let drop = buffer.len() + incoming.len() - capacity;
        if drop < buffer.len() {
            buffer.drain(..drop);
        } else {
            buffer.clear();
        }
    }
    buffer.extend_from_slice(source);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::market::minute_response::parse_response;

    fn response(total: u16, index: u16, value: u8, contract: u16) -> MinuteResponse {
        let length_word = 0x60 + 36;
        let total_frame_len = length_word + 8;
        let mut frame = vec![0u8; total_frame_len];
        frame[0..2].copy_from_slice(&0x6c3au16.to_le_bytes());
        frame[2..4].copy_from_slice(&0x423eu16.to_le_bytes());
        frame[6..8].copy_from_slice(&(length_word as u16).to_le_bytes());
        frame[0x0a..0x0c].copy_from_slice(&7u16.to_le_bytes());
        frame[0x0e..0x10].copy_from_slice(&total.to_le_bytes());
        frame[0x10..0x12].copy_from_slice(&index.to_le_bytes());
        frame[0x2c] = 3;
        frame[0x2d..0x2f].copy_from_slice(&contract.to_le_bytes());
        frame[0x68..].fill(value);
        parse_response(&frame).unwrap()
    }

    #[test]
    fn joins_segments_in_arrival_order_and_finishes_on_last_index() {
        let mut assembler = SegmentAssembler::new(MAIN_CAPACITY);
        assert!(matches!(assembler.accept(&response(3, 0, 1, 58201)), SegmentOutcome::Waiting { accumulated: 36 }));
        assert!(matches!(assembler.accept(&response(3, 1, 2, 58201)), SegmentOutcome::Waiting { accumulated: 72 }));
        match assembler.accept(&response(3, 2, 3, 58201)) {
            SegmentOutcome::Complete { data, record_count, data_type, .. } => {
                assert_eq!(record_count, 3);
                assert_eq!(data_type, 4);
                assert_eq!(data[0], 1);
                assert_eq!(data[36], 2);
                assert_eq!(data[72], 3);
            }
            other => panic!("unexpected {other:?}"),
        }
    }

    #[test]
    fn index_zero_resets_previous_bytes() {
        let mut assembler = SegmentAssembler::new(MAIN_CAPACITY);
        assembler.accept(&response(2, 0, 9, 58201));
        assembler.accept(&response(2, 0, 4, 58201));
        let buffer = assembler.buffer(SegmentKey { market: 3, contract: 58201 }).unwrap();
        assert_eq!(buffer.bytes.len(), 36);
        assert_eq!(buffer.bytes[0], 4);
    }

    #[test]
    fn contracts_use_separate_buffers() {
        let mut assembler = SegmentAssembler::new(MAIN_CAPACITY);
        assembler.accept(&response(2, 0, 1, 58201));
        assembler.accept(&response(2, 0, 2, 58221));
        assert_eq!(assembler.buffer(SegmentKey { market: 3, contract: 58201 }).unwrap().bytes[0], 1);
        assert_eq!(assembler.buffer(SegmentKey { market: 3, contract: 58221 }).unwrap().bytes[0], 2);
    }

    #[test]
    fn repeated_segment_is_appended_again_as_original_does() {
        let mut assembler = SegmentAssembler::new(MAIN_CAPACITY);
        assembler.accept(&response(3, 0, 1, 58201));
        assembler.accept(&response(3, 1, 2, 58201));
        assert!(matches!(assembler.accept(&response(3, 1, 2, 58201)), SegmentOutcome::Waiting { accumulated: 108 }));
    }

    #[test]
    fn skipped_index_still_completes_when_index_reaches_total() {
        let mut assembler = SegmentAssembler::new(MAIN_CAPACITY);
        assembler.accept(&response(3, 0, 1, 58201));
        match assembler.accept(&response(3, 2, 3, 58201)) {
            SegmentOutcome::Complete { record_count, .. } => assert_eq!(record_count, 2),
            other => panic!("unexpected {other:?}"),
        }
    }

    #[test]
    fn capacity_overflow_keeps_the_newest_bytes() {
        let mut buffer = vec![1, 2, 3];
        append_with_capacity(&mut buffer, &[4, 5, 6], 4);
        assert_eq!(buffer, vec![3, 4, 5, 6]);
        append_with_capacity(&mut buffer, &[7, 8, 9, 10, 11], 4);
        assert_eq!(buffer, vec![8, 9, 10, 11]);
    }
}
