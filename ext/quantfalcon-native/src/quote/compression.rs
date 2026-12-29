// SPDX-License-Identifier: GPL-3.0-only

pub const WINDOW_SIZE: usize = 0x1000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DecodeError {
    InvalidArgument,
    InputTruncated,
    OutputOverflow,
    InputNotFullyConsumed,
}

struct Window {
    bytes: [u8; WINDOW_SIZE],
    count: usize,
    write: usize,
}

impl Window {
    fn new() -> Self {
        Self {
            bytes: [0; WINDOW_SIZE],
            count: 0,
            write: 0,
        }
    }

    fn push(&mut self, byte: u8) {
        if self.count == 0 {
            self.bytes[0] = byte;
            self.count = 1;
            return;
        }
        if self.count < WINDOW_SIZE {
            self.write += 1;
            self.bytes[self.write] = byte;
            self.count += 1;
            return;
        }
        self.write = (self.write + 1) & (WINDOW_SIZE - 1);
        self.bytes[self.write] = byte;
    }
}

fn input_byte(input: &[u8], index: usize) -> Result<u8, DecodeError> {
    input.get(index).copied().ok_or(DecodeError::InputTruncated)
}

pub fn decode(input: &[u8], output_capacity: usize) -> Result<Vec<u8>, DecodeError> {
    if input.is_empty() || output_capacity < 1 {
        return Err(DecodeError::InvalidArgument);
    }
    let mut output = Vec::new();
    let mut window = Window::new();
    let mut pos = 0usize;

    let check_capacity = |produced: usize, added: usize| -> Result<(), DecodeError> {
        if output_capacity < produced + added + 1 {
            Err(DecodeError::OutputOverflow)
        } else {
            Ok(())
        }
    };

    let copy_match = |output: &mut Vec<u8>,
                          window: &mut Window,
                          start: usize,
                          len: usize|
     -> Result<(), DecodeError> {
        for i in 0..len {
            let byte = window.bytes[(start + i) & (WINDOW_SIZE - 1)];
            output.push(byte);
            window.push(byte);
        }
        Ok(())
    };

    let copy_literals = |output: &mut Vec<u8>,
                             window: &mut Window,
                             input: &[u8],
                             start: usize,
                             len: usize|
     -> Result<(), DecodeError> {
        for i in 0..len {
            let byte = input_byte(input, start + i)?;
            window.push(byte);
            output.push(byte);
        }
        Ok(())
    };

    loop {
        let token = input_byte(input, pos)?;
        if token < 0x40 {
            if (0x22..=0x27).contains(&token) {
                let next = input_byte(input, pos + 1)?;
                let match_len = (token & 7) as usize + 1;
                check_capacity(output.len(), match_len)?;
                let high = input_byte(input, pos + 2)? as usize;
                let start = high * 0x40 + (next >> 2) as usize;
                copy_match(&mut output, &mut window, start, match_len)?;
                let literals = (next & 3) as usize;
                if literals != 0 {
                    check_capacity(output.len(), literals)?;
                    copy_literals(&mut output, &mut window, input, pos + 3, literals)?;
                }
                pos += 3 + literals;
            } else if token == 0x20 {
                let match_len = input_byte(input, pos + 1)? as usize;
                check_capacity(output.len(), match_len)?;
                let offset_byte = input_byte(input, pos + 2)?;
                let high = input_byte(input, pos + 3)? as usize;
                let start = high * 0x40 + (offset_byte >> 2) as usize;
                copy_match(&mut output, &mut window, start, match_len)?;
                let literals = (offset_byte & 3) as usize;
                if literals != 0 {
                    check_capacity(output.len(), literals)?;
                    copy_literals(&mut output, &mut window, input, pos + 4, literals)?;
                }
                pos += 4 + literals;
            } else if (1..=0x0f).contains(&token) {
                let literals = token as usize + 3;
                check_capacity(output.len(), literals)?;
                copy_literals(&mut output, &mut window, input, pos + 1, literals)?;
                pos += 1 + literals;
            } else if token == 0 {
                let next = input_byte(input, pos + 1)?;
                if next == 0 {
                    pos += 2;
                    return if pos == input.len() {
                        Ok(output)
                    } else {
                        Err(DecodeError::InputNotFullyConsumed)
                    };
                }
                let literals = next as usize;
                check_capacity(output.len(), literals)?;
                copy_literals(&mut output, &mut window, input, pos + 2, literals)?;
                pos += 2 + literals;
            } else {
                // Bytes 0x10..=0x1f, 0x21, and 0x28..=0x3f advance the input
                // by one byte and produce no output.
                pos += 1;
            }
        } else {
            let match_len = (token >> 5) as usize + 1;
            check_capacity(output.len(), match_len)?;
            let next = input_byte(input, pos + 1)? as usize;
            let start = ((token >> 2) & 7) as usize + next * 8;
            copy_match(&mut output, &mut window, start, match_len)?;
            let literals = (token & 3) as usize;
            if literals != 0 {
                check_capacity(output.len(), literals)?;
                copy_literals(&mut output, &mut window, input, pos + 2, literals)?;
            }
            pos += 2 + literals;
        }

        if pos >= input.len() {
            return if pos == input.len() {
                Ok(output)
            } else {
                Err(DecodeError::InputNotFullyConsumed)
            };
        }
    }
}

/// Decode the payload of a compressed `0x7fff` packet and require the output
/// length to equal the length stored at packet offset `+8`.
pub fn decode_multi_buffer(packet: &[u8]) -> Result<Vec<u8>, DecodeError> {
    if packet.len() < 10
        || u16::from_le_bytes([packet[2], packet[3]]) != 0x7fff
        || packet[4] != 0xc0
    {
        return Err(DecodeError::InvalidArgument);
    }
    let expected = u16::from_le_bytes([packet[8], packet[9]]) as usize;
    if expected == 0 {
        return Err(DecodeError::InvalidArgument);
    }
    let input_len = (u16::from_le_bytes([packet[6], packet[7]]) as usize)
        .checked_sub(2)
        .ok_or(DecodeError::InvalidArgument)?;
    if input_len == 0 || packet.len() < 10 + input_len {
        return Err(DecodeError::InputTruncated);
    }
    let output = decode(&packet[10..10 + input_len], expected + 1)?;
    if output.len() != expected {
        return Err(DecodeError::OutputOverflow);
    }
    Ok(output)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn literal_run_and_end_marker_decode() {
        // token 1: literal count 4, followed by "ABCD", then end marker 00 00.
        let input = [0x01, b'A', b'B', b'C', b'D', 0x00, 0x00];
        assert_eq!(decode(&input, 16).unwrap(), b"ABCD");
    }

    #[test]
    fn zero_token_literal_run_decodes() {
        let input = [0x00, 0x03, b'x', b'y', b'z', 0x00, 0x00];
        assert_eq!(decode(&input, 16).unwrap(), b"xyz");
    }

    #[test]
    fn short_match_copies_from_window_and_appends_literals() {
        // Literals "ABCD" occupy window positions 0..4.
        // token >= 0x40: 0x40 gives match length 3, position bits 0.
        // next byte 0 gives position 0. low bits 1 add literal 'E'.
        let input = [
            0x01, b'A', b'B', b'C', b'D',
            0x41, 0x00, b'E',
            0x00, 0x00,
        ];
        assert_eq!(decode(&input, 32).unwrap(), b"ABCDABCE");
    }

    #[test]
    fn medium_match_uses_three_byte_header() {
        // token 0x22: match length (2 & 7) + 1 = 3.
        let input = [
            0x01, b'A', b'B', b'C', b'D',
            0x22, 0x00, 0x00,
            0x00, 0x00,
        ];
        assert_eq!(decode(&input, 32).unwrap(), b"ABCDABC");
    }

    #[test]
    fn long_match_uses_length_byte() {
        let input = [
            0x01, b'A', b'B', b'C', b'D',
            0x20, 0x04, 0x00, 0x00,
            0x00, 0x00,
        ];
        assert_eq!(decode(&input, 32).unwrap(), b"ABCDABCD");
    }

    #[test]
    fn overlapping_match_repeats_previous_bytes() {
        // Literal "A", then match of length 3 starting at position 0.
        // Copy proceeds one byte at a time and updates the window.
        let input = [0x00, 0x01, b'A', 0x40, 0x00, 0x00, 0x00];
        assert_eq!(decode(&input, 16).unwrap(), b"AAAA");
    }

    #[test]
    fn skipped_control_bytes_produce_no_output() {
        let input = [0x10, 0x01, b'A', b'B', b'C', b'D', 0x00, 0x00];
        assert_eq!(decode(&input, 16).unwrap(), b"ABCD");
    }

    #[test]
    fn failures_are_reported() {
        assert_eq!(decode(&[], 8), Err(DecodeError::InvalidArgument));
        assert_eq!(
            decode(&[0x01, b'A', b'B', b'C', b'D'], 3),
            Err(DecodeError::OutputOverflow)
        );
        assert_eq!(
            decode(&[0x01, b'A'], 16),
            Err(DecodeError::InputTruncated)
        );
        assert_eq!(
            decode(&[0x01, b'A', b'B', b'C', b'D', 0x00, 0x00, 0x01], 16),
            Err(DecodeError::InputNotFullyConsumed)
        );
    }

    #[test]
    fn compressed_multi_buffer_checks_expected_length() {
        let payload = [0x01, b'A', b'B', b'C', b'D', 0x00, 0x00];
        let mut packet = vec![0u8; 10 + payload.len()];
        packet[0..2].copy_from_slice(&0x6c3au16.to_le_bytes());
        packet[2..4].copy_from_slice(&0x7fffu16.to_le_bytes());
        packet[4] = 0xc0;
        packet[6..8].copy_from_slice(&((payload.len() + 2) as u16).to_le_bytes());
        packet[8..10].copy_from_slice(&4u16.to_le_bytes());
        packet[10..].copy_from_slice(&payload);
        assert_eq!(decode_multi_buffer(&packet).unwrap(), b"ABCD");

        packet[8..10].copy_from_slice(&5u16.to_le_bytes());
        assert!(decode_multi_buffer(&packet).is_err());

        packet[4] = 0;
        assert_eq!(
            decode_multi_buffer(&packet),
            Err(DecodeError::InvalidArgument)
        );
    }
}
