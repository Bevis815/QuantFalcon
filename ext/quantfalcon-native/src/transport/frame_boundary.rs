// SPDX-License-Identifier: GPL-3.0-only

#[cfg(test)]
mod tests {
    use crate::market::minute_record::parse_source_records;
    use crate::market::minute_response::{RECORD_AREA_OFFSET, parse_response};
    use crate::quote::reassembly::{PacketReassembler, RING_CAPACITY, ReassemblyNotice};
    use crate::transport::event::TransportOrigin;

    const ORIGIN: TransportOrigin = TransportOrigin::TestData;
    const SOURCE_DAY7: &[u8] = local_fixture!("j2701_local_reassembly_day7.bin");

    fn generic_frame(packet_type: u16, length_word: u16, total: u16, index: u16, payload: &[u8]) -> Vec<u8> {
        let mut frame = vec![0u8; usize::from(length_word) + 8];
        frame[0..2].copy_from_slice(&0x6c3au16.to_le_bytes());
        frame[2..4].copy_from_slice(&packet_type.to_le_bytes());
        frame[5] = 0xbf;
        frame[6..8].copy_from_slice(&length_word.to_le_bytes());
        if frame.len() >= RECORD_AREA_OFFSET {
            frame[0x0a..0x0c].copy_from_slice(&7u16.to_le_bytes());
            frame[0x0e..0x10].copy_from_slice(&total.to_le_bytes());
            frame[0x10..0x12].copy_from_slice(&index.to_le_bytes());
            frame[0x28..0x2c].copy_from_slice(&901u32.to_le_bytes());
            frame[0x2c] = 3;
            frame[0x2d..0x2f].copy_from_slice(&58221u16.to_le_bytes());
            let end = (RECORD_AREA_OFFSET + payload.len()).min(frame.len());
            frame[RECORD_AREA_OFFSET..end].copy_from_slice(&payload[..end - RECORD_AREA_OFFSET]);
        }
        frame
    }

    fn original_length_word(payload_len: usize) -> u16 {
        (0x60 + payload_len) as u16
    }

    fn original_record_area(frame: &[u8]) -> &[u8] {
        let length_word = usize::from(u16::from_le_bytes([frame[6], frame[7]]));
        if length_word <= 0x60 {
            return &[];
        }
        let end = (RECORD_AREA_OFFSET + length_word - 0x60).min(frame.len());
        &frame[RECORD_AREA_OFFSET..end]
    }

    #[test]
    fn fixtures_are_marked_test_data() {
        assert_eq!(ORIGIN.label(), "TestData");
    }

    #[cfg(quantfalcon_local_data)]
    #[test]
    fn exact_length_frame_is_delivered_once() {
        let frame = generic_frame(0x423e, original_length_word(72), 1, 0, &SOURCE_DAY7[..72]);
        assert_eq!(frame.len(), usize::from(original_length_word(72)) + 8);
        let mut decoder = PacketReassembler::new();
        let packets = decoder.push(&frame);
        assert_eq!(packets.len(), 1);
        assert_eq!(packets[0].bytes, frame);
        assert_eq!(packets[0].packet_type, 0x423e);
        assert_eq!(decoder.buffered_len(), 0);
    }

    #[cfg(quantfalcon_local_data)]
    #[test]
    fn incomplete_frame_is_retained_until_complete() {
        let frame = generic_frame(0x423e, original_length_word(108), 1, 0, &SOURCE_DAY7[..108]);
        let mut decoder = PacketReassembler::new();
        assert!(decoder.push(&frame[..frame.len() - 1]).is_empty());
        assert_eq!(decoder.buffered_len(), frame.len() - 1);
        let packets = decoder.push(&frame[frame.len() - 1..]);
        assert_eq!(packets.len(), 1);
        assert_eq!(packets[0].bytes, frame);
        assert_eq!(decoder.buffered_len(), 0);
    }

    #[cfg(quantfalcon_local_data)]
    #[test]
    fn consecutive_frames_keep_their_boundaries() {
        let first = generic_frame(0x423e, original_length_word(36), 2, 0, &SOURCE_DAY7[..36]);
        let second = generic_frame(0x423e, original_length_word(72), 2, 1, &SOURCE_DAY7[36..108]);
        let mut stream = first.clone();
        stream.extend_from_slice(&second);
        let mut decoder = PacketReassembler::new();
        let packets = decoder.push(&stream);
        assert_eq!(packets.len(), 2);
        assert_eq!(packets[0].bytes, first);
        assert_eq!(packets[1].bytes, second);
    }

    #[cfg(quantfalcon_local_data)]
    #[test]
    fn header_split_across_buffers_waits_for_length_word() {
        let frame = generic_frame(0x423e, original_length_word(36), 1, 0, &SOURCE_DAY7[..36]);
        let mut decoder = PacketReassembler::new();
        for end in [1, 3, 5, 7] {
            let start = match end {
                1 => 0,
                3 => 1,
                5 => 3,
                _ => 5,
            };
            assert!(decoder.push(&frame[start..end]).is_empty());
        }
        assert_eq!(decoder.buffered_len(), 7);
        let packets = decoder.push(&frame[7..]);
        assert_eq!(packets.len(), 1);
        assert_eq!(packets[0].bytes, frame);
    }

    #[cfg(quantfalcon_local_data)]
    #[test]
    fn body_split_across_buffers_is_joined() {
        let frame = generic_frame(0x423e, original_length_word(360), 1, 0, &SOURCE_DAY7[..360]);
        let mut decoder = PacketReassembler::new();
        let mut packets = Vec::new();
        for piece in frame.chunks(17) {
            packets.extend(decoder.push(piece));
        }
        assert_eq!(packets.len(), 1);
        assert_eq!(packets[0].bytes, frame);
        assert_eq!(decoder.buffered_len(), 0);
    }

    #[cfg(quantfalcon_local_data)]
    #[test]
    fn original_record_area_is_multiple_of_36_and_parser_reads_to_frame_end() {
        let payload = &SOURCE_DAY7[..10 * 36];
        let frame = generic_frame(0x423e, original_length_word(payload.len()), 1, 0, payload);
        let mut decoder = PacketReassembler::new();
        let delivered = decoder.push(&frame).remove(0).bytes;

        let original = original_record_area(&delivered);
        assert_eq!(original.len(), payload.len());
        assert_eq!(original, payload);
        assert_eq!(parse_source_records(original).unwrap().len(), 10);

        let parsed = parse_response(&delivered).unwrap();
        assert_eq!(parsed.payload.len(), payload.len());
        assert_eq!(parsed.payload, payload);
        assert_eq!(parsed.expected_frame_len, delivered.len());
        assert_eq!(parse_source_records(&parsed.payload).unwrap().len(), 10);
    }

    #[cfg(quantfalcon_local_data)]
    #[test]
    fn record_area_with_remainder_is_rejected_by_record_parser() {
        let payload_len = 2 * 36 + 5;
        let mut payload = SOURCE_DAY7[..2 * 36].to_vec();
        payload.extend_from_slice(&[0x55; 5]);
        let frame = generic_frame(0x423e, original_length_word(payload_len), 1, 0, &payload);
        let original = original_record_area(&frame);
        assert_eq!(original.len(), payload_len);
        assert_eq!(original.len() % 36, 5);
        assert!(parse_source_records(original).is_err());

        // A single segment may keep bytes that do not complete a record.
        let parsed = parse_response(&frame).unwrap();
        assert_eq!(parsed.payload.len(), payload_len);
        assert_eq!(parsed.payload, payload);
    }

    #[cfg(quantfalcon_local_data)]
    #[test]
    fn bytes_after_frame_end_belong_to_the_next_frame() {
        let first = generic_frame(0x423e, original_length_word(36), 2, 0, &SOURCE_DAY7[..36]);
        let next = generic_frame(0x0101, 12, 1, 0, &[]);
        let mut stream = first.clone();
        stream.extend_from_slice(&next);
        stream.extend_from_slice(&next[..3]);
        let mut decoder = PacketReassembler::new();
        let packets = decoder.push(&stream);
        assert_eq!(packets.len(), 2);
        assert_eq!(packets[0].bytes, first);
        assert_eq!(packets[1].bytes, next);
        assert_eq!(decoder.buffered_len(), 3);

        let length_word = usize::from(u16::from_le_bytes([first[6], first[7]]));
        assert_eq!(RECORD_AREA_OFFSET + length_word - 0x60, first.len());
        assert_eq!(original_record_area(&first).len() + RECORD_AREA_OFFSET, packets[0].bytes.len());
    }

    #[cfg(quantfalcon_local_data)]
    #[test]
    fn wrong_length_field_changes_boundary_or_is_rejected() {
        // Length word above the decoder limit is an invalid header.
        let mut invalid = generic_frame(0x423e, original_length_word(36), 1, 0, &SOURCE_DAY7[..36]);
        invalid[6..8].copy_from_slice(&0x87f9u16.to_le_bytes());
        let mut decoder = PacketReassembler::new();
        assert!(decoder.push(&invalid).is_empty());
        assert!(decoder.take_notices().contains(&ReassemblyNotice::InvalidHeaderCleared));
        assert_eq!(decoder.buffered_len(), 0);

        // A length word larger than the bytes present keeps the frame incomplete.
        let frame = generic_frame(0x423e, original_length_word(36), 1, 0, &SOURCE_DAY7[..36]);
        let mut longer = frame.clone();
        longer[6..8].copy_from_slice(&(original_length_word(36) + 40).to_le_bytes());
        let mut decoder = PacketReassembler::new();
        assert!(decoder.push(&longer).is_empty());
        assert_eq!(decoder.buffered_len(), longer.len());

        // Historical parser rejects a frame shorter than length word + 8.
        assert!(matches!(
            parse_response(&longer),
            Err(crate::market::minute_response::ResponseError::FrameTooShort { .. })
        ));
        assert!(matches!(
            parse_response(&invalid),
            Err(crate::market::minute_response::ResponseError::LengthExceedsLimit { .. })
        ));

        // Length word at or below 0x60 produces no record area in either reading.
        let empty = generic_frame(0x423e, 0x60, 1, 0, &[]);
        assert!(original_record_area(&empty).is_empty());
        assert!(parse_response(&empty).unwrap().payload.is_empty());
    }

    #[test]
    fn maximum_frame_capacity_is_accepted_and_one_more_is_rejected() {
        let max_word = 0x87f8u16;
        let frame = generic_frame(0x423e, max_word, 1, 0, &[]);
        assert_eq!(frame.len(), 0x8800);
        let mut decoder = PacketReassembler::new();
        let packets = decoder.push(&frame);
        assert_eq!(packets.len(), 1);
        assert_eq!(packets[0].bytes.len(), 0x8800);
        assert!(frame.len() <= RING_CAPACITY);

        let mut over = frame.clone();
        over[6..8].copy_from_slice(&(max_word + 1).to_le_bytes());
        let mut decoder = PacketReassembler::new();
        assert!(decoder.push(&over).is_empty());
        assert!(decoder.take_notices().contains(&ReassemblyNotice::InvalidHeaderCleared));
    }

    #[cfg(quantfalcon_local_data)]
    #[test]
    fn multiple_segments_follow_original_record_boundary() {
        let split = 150 * 36;
        let parts = [&SOURCE_DAY7[..split], &SOURCE_DAY7[split..]];
        let mut joined = Vec::new();
        let mut current_joined = Vec::new();
        for (index, part) in parts.iter().enumerate() {
            let frame = generic_frame(0x423e, original_length_word(part.len()), 2, index as u16, part);
            let mut decoder = PacketReassembler::new();
            let delivered = decoder.push(&frame).remove(0).bytes;
            assert_eq!(delivered.len(), usize::from(original_length_word(part.len())) + 8);
            joined.extend_from_slice(original_record_area(&delivered));
            current_joined.extend_from_slice(&parse_response(&delivered).unwrap().payload);
        }
        assert_eq!(joined, SOURCE_DAY7);
        assert_eq!(parse_source_records(&joined).unwrap().len(), 347);
        assert_eq!(current_joined, SOURCE_DAY7);
        assert_eq!(parse_source_records(&current_joined).unwrap().len(), 347);
    }
}
