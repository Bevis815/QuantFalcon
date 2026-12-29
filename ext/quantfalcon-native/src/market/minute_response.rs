// SPDX-License-Identifier: GPL-3.0-only

pub const RESPONSE_TYPE: u16 = 0x423e;
pub const RECORD_AREA_OFFSET: usize = 0x68;
pub const SOURCE_RECORD_SIZE: usize = 36;
/// Bytes added to the length word to obtain the complete frame length.
pub const FRAME_LENGTH_PREFIX: usize = 8;
/// Value subtracted from the length word to obtain the record area length.
pub const RECORD_LENGTH_BASE: usize = 0x60;
/// Largest length word accepted by the generic frame decoder for this header.
pub const MAX_LENGTH_WORD: usize = 0x87f8;
/// Smallest frame that contains every header field read below.
const MIN_HEADER_LEN: usize = 0x33;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MinuteResponse {
    pub response_type: u16,
    /// 16-bit length word read from frame `+6`.
    pub length_word: u16,
    /// Complete frame length, `length_word + 8`.
    pub expected_frame_len: usize,
    /// Record area length, `length_word - 0x60`, or 0 when the length word is
    /// not greater than `0x60`.
    pub payload_len: usize,
    pub date_position: u16,
    /// Frame `+0x0a`. Historical intraday arrives as 7 and is restored to 4.
    pub data_type: u16,
    pub segment_total: u16,
    pub segment_index: u16,
    pub request_id: u32,
    /// Frame `+0x2c`.
    pub market: u8,
    /// Frame `+0x2d`.
    pub contract: u16,
    pub trade_time: i32,
    pub header: Vec<u8>,
    pub payload: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ResponseError {
    TooShort(usize),
    UnexpectedType(u16),
    /// The length word is above the limit of the generic frame decoder.
    LengthExceedsLimit { length_word: usize, limit: usize },
    /// An offset or length computation overflowed.
    LengthOverflow,
    /// The delivered frame is shorter than `length_word + 8`.
    FrameTooShort { expected_frame_len: usize, available: usize },
    /// The delivered frame is longer than `length_word + 8`.
    FrameTooLong { expected_frame_len: usize, available: usize },
    /// The computed record area does not lie inside the frame.
    LengthOutOfRange { length: usize, available: usize },
}

/// Complete frame length for a length word: `length_word + 8`.
pub fn expected_frame_len(length_word: usize) -> Option<usize> {
    length_word.checked_add(FRAME_LENGTH_PREFIX)
}

pub fn payload_len(length_word: usize) -> usize {
    if length_word > RECORD_LENGTH_BASE {
        length_word - RECORD_LENGTH_BASE
    } else {
        0
    }
}

pub fn parse_response(frame: &[u8]) -> Result<MinuteResponse, ResponseError> {
    if frame.len() < MIN_HEADER_LEN {
        return Err(ResponseError::TooShort(frame.len()));
    }
    let word = |offset: usize| u16::from_le_bytes([frame[offset], frame[offset + 1]]);
    let response_type = word(2);
    if response_type != RESPONSE_TYPE {
        return Err(ResponseError::UnexpectedType(response_type));
    }

    let length_word = usize::from(word(6));
    if length_word > MAX_LENGTH_WORD {
        return Err(ResponseError::LengthExceedsLimit {
            length_word,
            limit: MAX_LENGTH_WORD,
        });
    }
    let expected_frame_len = expected_frame_len(length_word).ok_or(ResponseError::LengthOverflow)?;
    if expected_frame_len < MIN_HEADER_LEN {
        return Err(ResponseError::LengthOutOfRange {
            length: expected_frame_len,
            available: frame.len(),
        });
    }
    if frame.len() < expected_frame_len {
        return Err(ResponseError::FrameTooShort {
            expected_frame_len,
            available: frame.len(),
        });
    }
    if frame.len() > expected_frame_len {
        return Err(ResponseError::FrameTooLong {
            expected_frame_len,
            available: frame.len(),
        });
    }

    let payload_len = payload_len(length_word);
    let payload = if payload_len > 0 {
        let record_end = RECORD_AREA_OFFSET
            .checked_add(payload_len)
            .ok_or(ResponseError::LengthOverflow)?;
        if record_end != expected_frame_len || record_end > frame.len() {
            return Err(ResponseError::LengthOutOfRange {
                length: record_end,
                available: frame.len(),
            });
        }
        frame
            .get(RECORD_AREA_OFFSET..record_end)
            .ok_or(ResponseError::LengthOutOfRange {
                length: record_end,
                available: frame.len(),
            })?
            .to_vec()
    } else {
        Vec::new()
    };

    let header_end = frame.len().min(RECORD_AREA_OFFSET);
    let header = frame.get(0x28..header_end).unwrap_or(&[]).to_vec();

    Ok(MinuteResponse {
        response_type,
        length_word: length_word as u16,
        expected_frame_len,
        payload_len,
        date_position: word(0x08),
        data_type: word(0x0a),
        segment_total: word(0x0e),
        segment_index: word(0x10),
        request_id: u32::from_le_bytes(frame[0x28..0x2c].try_into().unwrap()),
        market: frame[0x2c],
        contract: word(0x2d),
        trade_time: i32::from_le_bytes(frame[0x2f..0x33].try_into().unwrap()),
        header,
        payload,
    })
}

pub fn restored_type(data_type: u16) -> u16 {
    if data_type == 7 { 4 } else { data_type }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn frame(total: u16, index: u16, payload: &[u8]) -> Vec<u8> {
        frame_for(total, index, payload, 3, 58201, 0x1122_3344)
    }

    pub(crate) fn frame_for(
        total: u16,
        index: u16,
        payload: &[u8],
        market: u8,
        contract: u16,
        request_id: u32,
    ) -> Vec<u8> {
        let length_word = RECORD_LENGTH_BASE + payload.len();
        let total_frame_len = length_word + FRAME_LENGTH_PREFIX;
        let mut frame = vec![0u8; total_frame_len];
        frame[0..2].copy_from_slice(&0x6c3au16.to_le_bytes());
        frame[2..4].copy_from_slice(&RESPONSE_TYPE.to_le_bytes());
        frame[5] = 0xbf;
        frame[6..8].copy_from_slice(&(length_word as u16).to_le_bytes());
        frame[8..10].copy_from_slice(&3u16.to_le_bytes());
        frame[0x0a..0x0c].copy_from_slice(&7u16.to_le_bytes());
        frame[0x0e..0x10].copy_from_slice(&total.to_le_bytes());
        frame[0x10..0x12].copy_from_slice(&index.to_le_bytes());
        frame[0x28..0x2c].copy_from_slice(&request_id.to_le_bytes());
        frame[0x2c] = market;
        frame[0x2d..0x2f].copy_from_slice(&contract.to_le_bytes());
        frame[0x28 + 0x13..0x28 + 0x17].copy_from_slice(&2210.0f32.to_le_bytes());
        frame[RECORD_AREA_OFFSET..RECORD_AREA_OFFSET + payload.len()].copy_from_slice(payload);
        frame
    }

    #[test]
    fn reads_segment_words_and_contract_key() {
        let parsed = parse_response(&frame(2, 1, &[7; 36])).unwrap();
        assert_eq!(parsed.segment_total, 2);
        assert_eq!(parsed.segment_index, 1);
        assert_eq!(parsed.market, 3);
        assert_eq!(parsed.contract, 58201);
        assert_eq!(parsed.request_id, 0x1122_3344);
        assert_eq!(parsed.date_position, 3);
        assert_eq!(parsed.payload.len(), 36);
        assert_eq!(parsed.length_word as usize, 0x60 + 36);
        assert_eq!(parsed.expected_frame_len, 0x68 + 36);
        assert_eq!(parsed.payload_len, 36);
        assert_eq!(restored_type(parsed.data_type), 4);
    }

    #[test]
    fn rejects_other_types_and_short_frames() {
        let mut other = frame(1, 0, &[0; 36]);
        other[2..4].copy_from_slice(&0x423fu16.to_le_bytes());
        assert_eq!(parse_response(&other), Err(ResponseError::UnexpectedType(0x423f)));
        assert_eq!(parse_response(&[0; 10]), Err(ResponseError::TooShort(10)));
    }

    #[test]
    fn length_at_or_below_header_has_no_payload() {
        let parsed = parse_response(&frame(1, 0, &[])).unwrap();
        assert!(parsed.payload.is_empty());
        assert_eq!(parsed.payload_len, 0);
        assert_eq!(parsed.length_word, 0x60);
        assert_eq!(parsed.expected_frame_len, 0x68);
    }

    #[test]
    fn record_area_extends_to_the_end_of_the_frame() {
        let payload: Vec<u8> = (0..3 * 36).map(|value| value as u8).collect();
        let bytes = frame(1, 0, &payload);
        let parsed = parse_response(&bytes).unwrap();
        assert_eq!(bytes.len(), usize::from(parsed.length_word) + 8);
        assert_eq!(parsed.payload, payload);
        assert_eq!(&bytes[RECORD_AREA_OFFSET..], payload.as_slice());
        assert_eq!(RECORD_AREA_OFFSET + parsed.payload_len, bytes.len());
    }

    const SOURCE_DAY7: &[u8] = local_fixture!("j2701_local_reassembly_day7.bin");

    #[test]
    fn empty_record_area() {
        let bytes = frame(1, 0, &[]);
        assert_eq!(bytes.len(), 0x68);
        let parsed = parse_response(&bytes).unwrap();
        assert_eq!(parsed.length_word, 0x60);
        assert_eq!(parsed.expected_frame_len, 0x68);
        assert_eq!(parsed.payload_len, 0);
        assert!(parsed.payload.is_empty());
    }

    #[cfg(quantfalcon_local_data)]
    #[test]
    fn one_record_of_36_bytes() {
        let bytes = frame(1, 0, &SOURCE_DAY7[..36]);
        assert_eq!(bytes.len(), usize::from(u16::from_le_bytes([bytes[6], bytes[7]])) + 8);
        let parsed = parse_response(&bytes).unwrap();
        assert_eq!(parsed.payload_len, 36);
        assert_eq!(parsed.payload, &SOURCE_DAY7[..36]);
        assert_eq!(crate::market::minute_record::parse_source_records(&parsed.payload).unwrap().len(), 1);
    }

    #[cfg(quantfalcon_local_data)]
    #[test]
    fn several_records() {
        let payload = &SOURCE_DAY7[..25 * 36];
        let parsed = parse_response(&frame(1, 0, payload)).unwrap();
        assert_eq!(parsed.payload, payload);
        assert_eq!(parsed.payload_len, 25 * 36);
        assert_eq!(crate::market::minute_record::parse_source_records(&parsed.payload).unwrap().len(), 25);
    }

    #[cfg(quantfalcon_local_data)]
    #[test]
    fn two_segments_accumulate_complete_records() {
        use crate::market::minute_segment::{MAIN_CAPACITY, SegmentAssembler, SegmentOutcome};
        let split = 150 * 36;
        let mut assembler = SegmentAssembler::new(MAIN_CAPACITY);
        let first = parse_response(&frame_for(2, 0, &SOURCE_DAY7[..split], 3, 58301, 1)).unwrap();
        let second = parse_response(&frame_for(2, 1, &SOURCE_DAY7[split..], 3, 58301, 1)).unwrap();
        assert_eq!(first.payload.len(), split);
        assert!(matches!(assembler.accept(&first), SegmentOutcome::Waiting { accumulated } if accumulated == split));
        match assembler.accept(&second) {
            SegmentOutcome::Complete { data, record_count, .. } => {
                assert_eq!(data, SOURCE_DAY7);
                assert_eq!(record_count, 347);
                assert_eq!(crate::market::minute_record::parse_source_records(&data).unwrap().len(), 347);
            }
            other => panic!("unexpected {other:?}"),
        }
    }

    #[cfg(quantfalcon_local_data)]
    #[test]
    fn segment_ending_inside_a_record_is_completed_by_next_segment() {
        use crate::market::minute_segment::{MAIN_CAPACITY, SegmentAssembler, SegmentOutcome};
        // First segment ends 10 bytes into the 101st record.
        let split = 100 * 36 + 10;
        let first_bytes = frame_for(2, 0, &SOURCE_DAY7[..split], 3, 58302, 2);
        let second_bytes = frame_for(2, 1, &SOURCE_DAY7[split..], 3, 58302, 2);
        let first = parse_response(&first_bytes).unwrap();
        assert_eq!(first.payload.len(), split);
        assert_ne!(first.payload.len() % SOURCE_RECORD_SIZE, 0);
        assert_eq!(first.payload, &SOURCE_DAY7[..split]);

        let mut assembler = SegmentAssembler::new(MAIN_CAPACITY);
        assert!(matches!(assembler.accept(&first), SegmentOutcome::Waiting { accumulated } if accumulated == split));
        let second = parse_response(&second_bytes).unwrap();
        assert_ne!(second.payload.len() % SOURCE_RECORD_SIZE, 0);
        match assembler.accept(&second) {
            SegmentOutcome::Complete { data, record_count, .. } => {
                assert_eq!(data.len() % SOURCE_RECORD_SIZE, 0);
                assert_eq!(data, SOURCE_DAY7);
                assert_eq!(record_count, 347);
            }
            other => panic!("unexpected {other:?}"),
        }
    }

    #[cfg(quantfalcon_local_data)]
    #[test]
    fn frame_shorter_than_expected_is_rejected() {
        let bytes = frame(1, 0, &SOURCE_DAY7[..72]);
        let short = &bytes[..bytes.len() - 1];
        assert_eq!(
            parse_response(short),
            Err(ResponseError::FrameTooShort {
                expected_frame_len: bytes.len(),
                available: bytes.len() - 1,
            })
        );
        assert!(matches!(parse_response(&bytes[..0x40]), Err(ResponseError::FrameTooShort { .. })));
    }

    #[cfg(quantfalcon_local_data)]
    #[test]
    fn length_word_computation_checks_overflow() {
        assert_eq!(expected_frame_len(usize::MAX), None);
        assert_eq!(expected_frame_len(0x60), Some(0x68));
        assert_eq!(payload_len(0x60), 0);
        assert_eq!(payload_len(0x5f), 0);
        assert_eq!(payload_len(0x60 + 36), 36);

        let mut bytes = frame(1, 0, &SOURCE_DAY7[..36]);
        bytes[6..8].copy_from_slice(&u16::MAX.to_le_bytes());
        assert_eq!(
            parse_response(&bytes),
            Err(ResponseError::LengthExceedsLimit {
                length_word: usize::from(u16::MAX),
                limit: MAX_LENGTH_WORD,
            })
        );
    }

    #[test]
    fn length_word_above_maximum_frame_limit_is_rejected() {
        let mut at_limit = vec![0u8; MAX_LENGTH_WORD + FRAME_LENGTH_PREFIX];
        at_limit[0..2].copy_from_slice(&0x6c3au16.to_le_bytes());
        at_limit[2..4].copy_from_slice(&RESPONSE_TYPE.to_le_bytes());
        at_limit[6..8].copy_from_slice(&(MAX_LENGTH_WORD as u16).to_le_bytes());
        let parsed = parse_response(&at_limit).unwrap();
        assert_eq!(parsed.expected_frame_len, 0x8800);
        assert_eq!(parsed.payload_len, MAX_LENGTH_WORD - 0x60);
        assert_eq!(RECORD_AREA_OFFSET + parsed.payload.len(), at_limit.len());

        let mut above = at_limit.clone();
        above.push(0);
        above[6..8].copy_from_slice(&((MAX_LENGTH_WORD + 1) as u16).to_le_bytes());
        assert_eq!(
            parse_response(&above),
            Err(ResponseError::LengthExceedsLimit {
                length_word: MAX_LENGTH_WORD + 1,
                limit: MAX_LENGTH_WORD,
            })
        );
    }

    #[cfg(quantfalcon_local_data)]
    #[test]
    fn two_consecutive_complete_frames_are_separated_by_decoder() {
        use crate::quote::reassembly::PacketReassembler;
        let first = frame_for(2, 0, &SOURCE_DAY7[..36], 3, 58303, 3);
        let second = frame_for(2, 1, &SOURCE_DAY7[36..108], 3, 58303, 3);
        let mut stream = first.clone();
        stream.extend_from_slice(&second);
        let packets = PacketReassembler::new().push(&stream);
        assert_eq!(packets.len(), 2);
        assert_eq!(packets[0].bytes, first);
        assert_eq!(packets[1].bytes, second);
        assert_eq!(parse_response(&packets[0].bytes).unwrap().payload, &SOURCE_DAY7[..36]);
        assert_eq!(parse_response(&packets[1].bytes).unwrap().payload, &SOURCE_DAY7[36..108]);
    }

    #[cfg(quantfalcon_local_data)]
    #[test]
    fn frame_tail_is_part_of_record_area_and_extra_bytes_are_not_accepted() {
        use crate::quote::reassembly::PacketReassembler;
        let first = frame(2, 0, &SOURCE_DAY7[..36]);
        let next = frame(2, 1, &SOURCE_DAY7[36..72]);
        let mut stream = first.clone();
        stream.extend_from_slice(&next);
        let packets = PacketReassembler::new().push(&stream);
        let parsed = parse_response(&packets[0].bytes).unwrap();
        // The last bytes of the frame belong to its record area.
        assert_eq!(&parsed.payload[parsed.payload.len() - 8..], &first[first.len() - 8..]);
        assert_eq!(parsed.payload, &SOURCE_DAY7[..36]);
        // Bytes of the next frame are not included in the first frame.
        assert!(!parsed.payload.ends_with(&next[..8]));

        // Passing both frames together to the response parser is rejected,
        // because the input is longer than length word + 8.
        assert_eq!(
            parse_response(&stream),
            Err(ResponseError::FrameTooLong {
                expected_frame_len: first.len(),
                available: stream.len(),
            })
        );
    }

    #[cfg(quantfalcon_local_data)]
    #[test]
    fn completed_reassembly_not_multiple_of_36_is_rejected() {
        use crate::market::minute_network::{
            Diagnostic, DispatchResult, FrameOrigin, HISTORY_CHANNEL_KEY, HISTORY_SUB_CONNECTION,
            HistoricalNetworkAdapter, QueuedFrame,
        };
        use crate::quote::reassembly::FramePacket;

        let mut payload = SOURCE_DAY7[..2 * 36].to_vec();
        payload.extend_from_slice(&[0x11; 7]);
        let queued = |total: u16, index: u16, data: &[u8]| {
            let bytes = frame_for(total, index, data, 3, 58304, 4);
            QueuedFrame {
                channel_key: HISTORY_CHANNEL_KEY,
                sub_connection: HISTORY_SUB_CONNECTION,
                origin: FrameOrigin::TestData,
                packet: FramePacket { bytes, packet_type: RESPONSE_TYPE },
            }
        };
        let mut adapter = HistoricalNetworkAdapter::new();
        assert_eq!(adapter.dispatch(queued(2, 0, &payload[..40])), DispatchResult::Waiting);
        let result = adapter.dispatch(queued(2, 1, &payload[40..]));
        assert_eq!(result, DispatchResult::CompletedWithoutRecords);
        assert!(adapter.diagnostics.iter().any(|item| matches!(
            item,
            Diagnostic::RejectedFrame { reason } if reason.contains("not a multiple of 36")
        )));
        assert!(
            crate::market::minute_history_cache::get_day(
                crate::market::minute_history_cache::TimeshareSource::TestData,
                3,
                58304,
                "2026-12-17"
            )
            .is_none()
        );
    }
}
