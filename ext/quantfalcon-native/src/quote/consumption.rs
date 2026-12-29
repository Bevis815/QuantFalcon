// SPDX-License-Identifier: GPL-3.0-only

use crate::dynamic_quote::{self, ParsedDynamicQuote};
use std::collections::VecDeque;

pub const WORD_8000: u16 = 0x8000;
pub const TIMER_BATCH_LIMIT: usize = 0x200;
pub const ORIGINAL_CLEAR_THRESHOLD: usize = 0xbb8;
pub const FRAME_21_LEN: usize = 21;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ParseError {
    HeaderIncomplete,
    NotClass2,
    NotType8000,
    LengthMismatch,
    CompressedFlagUnsupported,
    RecordAreaIncomplete,
    UnknownSubtype,
    InvalidRecordValue,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SixByteRecord {
    /// Word at record offset `+0`. Business name UNKNOWN.
    pub key: u16,
    /// Four bytes at record offset `+2`, kept as raw bits. Business name UNKNOWN.
    pub value_bits: u32,
}

#[derive(Debug, Clone, PartialEq)]
pub enum ParsedBody {
    FiveByte(ParsedDynamicQuote),
    SixByte(Vec<SixByteRecord>),
}

#[derive(Debug, Clone, PartialEq)]
pub struct ParsedFrame8000 {
    pub total_len: usize,
    pub word_plus_6: u16,
    pub subtype: u8,
    /// Byte at `+9`, passed as `dl`. Business name UNKNOWN.
    pub key_byte: u8,
    /// Word at `+10`, passed as `r8w`. Business name UNKNOWN.
    pub key_word: u16,
    pub body: ParsedBody,
    pub handlers: Vec<&'static str>,
}

fn word(bytes: &[u8], offset: usize) -> u16 {
    u16::from_le_bytes([bytes[offset], bytes[offset + 1]])
}

fn is_class2(bytes: &[u8]) -> bool {
    bytes[1] == 0x6c && word(bytes, 0).wrapping_sub(0x6c3a) & 0xfeff == 0
}

/// Parse one complete `0x8000` frame. Truncated input is rejected before any
/// record is returned.
pub fn parse_frame_8000(bytes: &[u8]) -> Result<ParsedFrame8000, ParseError> {
    if bytes.len() < 12 {
        return Err(ParseError::HeaderIncomplete);
    }
    if !is_class2(bytes) {
        return Err(ParseError::NotClass2);
    }
    if word(bytes, 2) != WORD_8000 {
        return Err(ParseError::NotType8000);
    }
    if bytes[4] != 0 {
        return Err(ParseError::CompressedFlagUnsupported);
    }
    let word_plus_6 = word(bytes, 6);
    let declared = word_plus_6 as usize + 8;
    if bytes.len() != declared {
        return Err(ParseError::LengthMismatch);
    }
    let subtype = bytes[8];
    let key_byte = bytes[9];
    let key_word = word(bytes, 10);
    let (body, handlers) = match subtype {
        0x01 | 0x0e => {
            let adjust = if subtype == 0x01 { 4 } else { 5 };
            if word_plus_6 < adjust {
                return Err(ParseError::RecordAreaIncomplete);
            }
            let count = ((word_plus_6 - adjust) / 5) as usize;
            let end = 12 + count * 5;
            if bytes.len() < end {
                return Err(ParseError::RecordAreaIncomplete);
            }
            let parsed = dynamic_quote::parse_records(&bytes[12..end])
                .map_err(|_| ParseError::InvalidRecordValue)?;
            let handlers = if subtype == 0x01 {
                vec!["handler_6", "handler_10", "handler_11", "handler_13"]
            } else {
                vec![
                    "handler_6",
                    "handler_9",
                    "handler_10",
                    "handler_11",
                    "handler_12",
                ]
            };
            (ParsedBody::FiveByte(parsed), handlers)
        }
        0x42 | 0x43 => {
            let adjust = if subtype == 0x42 { 0x0c } else { 4 };
            if word_plus_6 < adjust {
                return Err(ParseError::RecordAreaIncomplete);
            }
            let count = ((word_plus_6 - adjust) / 6) as usize;
            let end = 12 + count * 6;
            if bytes.len() < end {
                return Err(ParseError::RecordAreaIncomplete);
            }
            let records = bytes[12..end]
                .chunks_exact(6)
                .map(|chunk| SixByteRecord {
                    key: u16::from_le_bytes([chunk[0], chunk[1]]),
                    value_bits: u32::from_le_bytes([chunk[2], chunk[3], chunk[4], chunk[5]]),
                })
                .collect();
            let handlers = if subtype == 0x42 {
                vec!["handler_6", "handler_14", "handler_7"]
            } else {
                vec!["handler_6", "handler_14", "handler_8"]
            };
            (ParsedBody::SixByte(records), handlers)
        }
        _ => return Err(ParseError::UnknownSubtype),
    };
    Ok(ParsedFrame8000 {
        total_len: bytes.len(),
        word_plus_6,
        subtype,
        key_byte,
        key_word,
        body,
        handlers,
    })
}

/// Local FIFO used to model timer batch consumption.
#[derive(Debug, Default)]
pub struct ConsumptionQueue {
    frames: VecDeque<Vec<u8>>,
    overflow_clears: u64,
}

impl ConsumptionQueue {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn enqueue(&mut self, bytes: Vec<u8>) {
        self.frames.push_back(bytes);
        if self.frames.len() >= ORIGINAL_CLEAR_THRESHOLD {
            self.frames.clear();
            self.overflow_clears += 1;
        }
    }

    pub fn len(&self) -> usize {
        self.frames.len()
    }

    pub fn is_empty(&self) -> bool {
        self.frames.is_empty()
    }

    pub fn overflow_clears(&self) -> u64 {
        self.overflow_clears
    }

    /// One timer pass. At most `0x200` frames leave the queue.
    pub fn consume_timer_batch(&mut self) -> Vec<Vec<u8>> {
        let queued = self.frames.len();
        let take = if queued > TIMER_BATCH_LIMIT {
            TIMER_BATCH_LIMIT
        } else {
            queued
        };
        self.frames.drain(..take).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    pub(crate) fn frame_21(subtype: u8, key_byte: u8, key_word: u16, record: &[u8]) -> Vec<u8> {
        let mut bytes = vec![0u8; FRAME_21_LEN];
        bytes[0] = 0x3a;
        bytes[1] = 0x6c;
        bytes[2..4].copy_from_slice(&WORD_8000.to_le_bytes());
        bytes[6..8].copy_from_slice(&13u16.to_le_bytes());
        bytes[8] = subtype;
        bytes[9] = key_byte;
        bytes[10..12].copy_from_slice(&key_word.to_le_bytes());
        bytes[12..12 + record.len()].copy_from_slice(record);
        bytes
    }

    fn five(type_byte: u8, value: f32) -> Vec<u8> {
        let mut record = vec![type_byte];
        record.extend_from_slice(&value.to_le_bytes());
        record
    }

    #[test]
    fn parses_21_byte_frame_layout_without_naming_fields() {
        let bytes = frame_21(0x01, 7, 0x1234, &five(0x4a, 12.5));
        assert_eq!(bytes.len(), 21);
        assert_eq!(&bytes[..6], &[0x3a, 0x6c, 0x00, 0x80, 0x00, 0x00]);
        let parsed = parse_frame_8000(&bytes).unwrap();
        assert_eq!(parsed.total_len, 21);
        assert_eq!(parsed.word_plus_6, 13);
        assert_eq!(parsed.subtype, 0x01);
        assert_eq!(parsed.key_byte, 7);
        assert_eq!(parsed.key_word, 0x1234);
        assert_eq!(
            parsed.handlers,
            vec!["handler_6", "handler_10", "handler_11", "handler_13"]
        );
        match parsed.body {
            ParsedBody::FiveByte(body) => {
                assert_eq!(body.snap.len(), 1);
                assert_eq!(body.snap[0].name, "FIELD_UNKNOWN_4A");
                assert_eq!(body.snap[0].offset, 0x00);
            }
            other => panic!("unexpected body {other:?}"),
        }
    }

    #[test]
    fn parses_six_byte_record_from_21_byte_subtype_43() {
        let mut record = 0x757au16.to_le_bytes().to_vec();
        record.extend_from_slice(&0x01020304u32.to_le_bytes());
        let parsed = parse_frame_8000(&frame_21(0x43, 3, 9, &record)).unwrap();
        assert_eq!(
            parsed.handlers,
            vec!["handler_6", "handler_14", "handler_8"]
        );
        assert_eq!(
            parsed.body,
            ParsedBody::SixByte(vec![SixByteRecord {
                key: 0x757a,
                value_bits: 0x01020304
            }])
        );
    }

    #[test]
    fn incomplete_fields_are_rejected() {
        let bytes = frame_21(0x01, 7, 0x1234, &five(0x4a, 1.0));
        assert_eq!(
            parse_frame_8000(&bytes[..8]),
            Err(ParseError::HeaderIncomplete)
        );
        assert_eq!(
            parse_frame_8000(&bytes[..20]),
            Err(ParseError::LengthMismatch)
        );
        let mut short_records = bytes.clone();
        short_records[6..8].copy_from_slice(&8u16.to_le_bytes());
        short_records[8] = 0x42;
        short_records.truncate(16);
        assert_eq!(
            parse_frame_8000(&short_records),
            Err(ParseError::RecordAreaIncomplete)
        );
        let mut partial = frame_21(0x01, 1, 1, &five(0x4a, 1.0));
        // Subtype 0x0e subtracts 5. A length word of 4 is below that.
        partial[6..8].copy_from_slice(&4u16.to_le_bytes());
        partial[8] = 0x0e;
        partial.truncate(12);
        assert_eq!(
            parse_frame_8000(&partial),
            Err(ParseError::RecordAreaIncomplete)
        );
    }

    #[test]
    fn timer_batch_consumes_at_most_512_frames_in_order() {
        let mut queue = ConsumptionQueue::new();
        for index in 0..600u16 {
            let mut bytes = frame_21(0x01, 1, index, &five(0x4a, index as f32));
            bytes[10..12].copy_from_slice(&index.to_le_bytes());
            queue.enqueue(bytes);
        }
        let first = queue.consume_timer_batch();
        assert_eq!(first.len(), TIMER_BATCH_LIMIT);
        assert_eq!(queue.len(), 600 - TIMER_BATCH_LIMIT);
        for (index, frame) in first.iter().enumerate() {
            assert_eq!(word(frame, 10), index as u16);
        }
        let second = queue.consume_timer_batch();
        assert_eq!(second.len(), 88);
        assert_eq!(word(&second[0], 10), TIMER_BATCH_LIMIT as u16);
        assert!(queue.is_empty());
    }

    #[test]
    fn original_overflow_threshold_clears_the_whole_queue() {
        let mut queue = ConsumptionQueue::new();
        for _ in 0..ORIGINAL_CLEAR_THRESHOLD - 1 {
            queue.enqueue(frame_21(0x43, 1, 1, &[0; 6]));
        }
        assert_eq!(queue.len(), ORIGINAL_CLEAR_THRESHOLD - 1);
        queue.enqueue(frame_21(0x43, 1, 1, &[0; 6]));
        assert_eq!(queue.len(), 0);
        assert_eq!(queue.overflow_clears(), 1);
    }

    #[test]
    fn duplicate_frames_stay_separate_queue_entries() {
        let mut queue = ConsumptionQueue::new();
        let frame = frame_21(0x01, 2, 3, &five(0x4b, 4.0));
        queue.enqueue(frame.clone());
        queue.enqueue(frame.clone());
        let batch = queue.consume_timer_batch();
        assert_eq!(batch, vec![frame.clone(), frame]);
    }
}
