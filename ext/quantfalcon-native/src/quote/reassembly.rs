// SPDX-License-Identifier: GPL-3.0-only

use std::collections::{HashMap, VecDeque};

pub const RING_CAPACITY: usize = 0x11000;
const SEGMENT_STRIDE: usize = 0x1fd8;
const MULTI_FRAGMENT_TYPE: u16 = 0x42bf;
const MULTI_BUFFER_TYPE: u16 = 0x7fff;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FramePacket {
    pub bytes: Vec<u8>,
    pub packet_type: u16,
}

impl FramePacket {
    pub fn len(&self) -> usize {
        self.bytes.len()
    }

    pub fn is_empty(&self) -> bool {
        self.bytes.is_empty()
    }

    pub fn word_at_2(&self) -> Option<u16> {
        if self.bytes.len() >= 4 {
            Some(u16::from_le_bytes([self.bytes[2], self.bytes[3]]))
        } else {
            None
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppendResult {
    Appended(usize),
    Rejected,
    Invalid,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReassemblyNotice {
    InvalidHeaderCleared,
    BufferOverflow { count: u32 },
    CompressedMultiBufferUnsupported,
    CompressedMultiBufferFailed,
    MultiBufferRejected,
    FragmentRejected,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum HeaderResult {
    NeedMore,
    Invalid,
    Frame { packet_type: u16, length: usize },
}

#[derive(Debug, Clone)]
struct FragmentGroup {
    total_len: usize,
    count: usize,
    marks: Vec<bool>,
    output: Vec<u8>,
}

#[derive(Debug, Clone)]
struct RingBuffer {
    data: Vec<u8>,
    read: usize,
    write: usize,
    wrapped: bool,
    overflow_count: u32,
}

impl RingBuffer {
    fn new() -> Self {
        Self {
            data: vec![0; RING_CAPACITY],
            read: 0,
            write: 0,
            wrapped: false,
            overflow_count: 0,
        }
    }

    fn clear(&mut self) {
        self.data.fill(0);
        self.read = 0;
        self.write = 0;
        self.wrapped = false;
        self.overflow_count = 0;
    }

    fn available(&self) -> usize {
        if self.wrapped {
            RING_CAPACITY - self.read + self.write
        } else {
            self.write - self.read
        }
    }

    fn append(&mut self, input: &[u8]) -> AppendResult {
        if input.is_empty() {
            return AppendResult::Appended(0);
        }
        if input.len() > RING_CAPACITY {
            return AppendResult::Invalid;
        }
        let tail = RING_CAPACITY - self.write;
        let space_basis = if self.wrapped {
            -(self.write as isize)
        } else {
            tail as isize
        };
        let limit = self.read as isize + space_basis;
        if (input.len() as isize) < limit {
            self.overflow_count = 0;
            if !self.wrapped && tail < input.len() {
                self.data[self.write..RING_CAPACITY].copy_from_slice(&input[..tail]);
                self.data[..input.len() - tail].copy_from_slice(&input[tail..]);
                self.write = self.write + input.len() - RING_CAPACITY;
                self.wrapped = true;
            } else {
                self.data[self.write..self.write + input.len()].copy_from_slice(input);
                self.write += input.len();
            }
            AppendResult::Appended(input.len())
        } else {
            self.overflow_count += 1;
            let count = self.overflow_count;
            if count > 100 {
                self.clear();
            }
            AppendResult::Rejected
        }
    }

    fn peek(&self, offset: usize, len: usize) -> Vec<u8> {
        let mut out = Vec::with_capacity(len);
        for i in 0..len {
            let index = (self.read + offset + i) % RING_CAPACITY;
            out.push(self.data[index]);
        }
        out
    }

    fn consume(&mut self, len: usize) -> Option<Vec<u8>> {
        if len == 0 || len > RING_CAPACITY || len > self.available() {
            return None;
        }
        let out = self.peek(0, len);
        if self.wrapped && self.read + len >= RING_CAPACITY {
            self.read = self.read + len - RING_CAPACITY;
            self.wrapped = false;
        } else {
            self.read += len;
        }
        if self.read == RING_CAPACITY {
            self.read = 0;
        }
        Some(out)
    }
}

fn u16_at(bytes: &[u8], offset: usize) -> u16 {
    u16::from_le_bytes([bytes[offset], bytes[offset + 1]])
}

fn parse_primary(ring: &RingBuffer) -> HeaderResult {
    let available = ring.available();
    if available < 4 {
        return HeaderResult::NeedMore;
    }
    let head = ring.peek(0, 4);
    if head[1] == 0x6c {
        if available < 8 {
            return HeaderResult::NeedMore;
        }
        let head = ring.peek(0, 8);
        let magic = u16_at(&head, 0);
        if (magic.wrapping_sub(0x6c3a) & 0xfeff) != 0 {
            return HeaderResult::Invalid;
        }
        let body = u16_at(&head, 6);
        if body > 0x87f8 {
            return HeaderResult::Invalid;
        }
        return HeaderResult::Frame {
            packet_type: u16_at(&head, 2),
            length: body as usize + 8,
        };
    }
    if head[0] == 0x3a {
        let body = u16_at(&head, 2);
        if body > 0x87fc {
            return HeaderResult::Invalid;
        }
        return HeaderResult::Frame {
            packet_type: head[1] as u16,
            length: body as usize + 4,
        };
    }
    HeaderResult::Invalid
}

fn parse_extended(ring: &RingBuffer, magic: u16, length_is_dword_limit: bool) -> HeaderResult {
    let available = ring.available();
    if available < 0x20 {
        return HeaderResult::NeedMore;
    }
    let head = ring.peek(0, 0x20);
    if u16_at(&head, 0) != magic {
        return HeaderResult::Invalid;
    }
    let too_long = if length_is_dword_limit {
        u32::from_le_bytes([head[8], head[9], head[10], head[11]]) > 0x87e0
    } else {
        u16_at(&head, 8) > 0x87e0
    };
    if too_long {
        return HeaderResult::Invalid;
    }
    HeaderResult::Frame {
        packet_type: u16_at(&head, 4),
        length: u16_at(&head, 8) as usize + 0x20,
    }
}

fn detect_header(ring: &RingBuffer) -> HeaderResult {
    let parsers = [
        parse_primary(ring),
        parse_extended(ring, 0x5df9, true),
        parse_extended(ring, 0xa3f9, false),
        parse_extended(ring, 0xc7f9, false),
    ];
    for result in parsers {
        match result {
            HeaderResult::Invalid => continue,
            other => return other,
        }
    }
    HeaderResult::Invalid
}

#[derive(Debug, Clone)]
pub struct PacketReassembler {
    ring: RingBuffer,
    pending: VecDeque<FramePacket>,
    fragments: HashMap<[u8; 16], FragmentGroup>,
    notices: Vec<ReassemblyNotice>,
    buffered: bool,
}

impl Default for PacketReassembler {
    fn default() -> Self {
        Self::new()
    }
}

impl PacketReassembler {
    pub fn new() -> Self {
        Self {
            ring: RingBuffer::new(),
            pending: VecDeque::new(),
            fragments: HashMap::new(),
            notices: Vec::new(),
            buffered: true,
        }
    }

    pub fn with_buffered_mode(buffered: bool) -> Self {
        let mut this = Self::new();
        this.buffered = buffered;
        this
    }

    pub fn buffered_len(&self) -> usize {
        self.ring.available()
    }

    pub fn take_notices(&mut self) -> Vec<ReassemblyNotice> {
        std::mem::take(&mut self.notices)
    }

    pub fn clear(&mut self) {
        self.ring.clear();
        self.pending.clear();
        self.fragments.clear();
    }

    pub fn append(&mut self, input: &[u8]) -> AppendResult {
        let result = self.ring.append(input);
        if let AppendResult::Rejected = result {
            self.notices.push(ReassemblyNotice::BufferOverflow {
                count: self.ring.overflow_count,
            });
        }
        result
    }

    /// Append one receive callback's bytes and return every complete packet.
    pub fn push(&mut self, input: &[u8]) -> Vec<FramePacket> {
        if input.is_empty() {
            return Vec::new();
        }
        if !self.buffered {
            return vec![FramePacket {
                bytes: input.to_vec(),
                packet_type: 0,
            }];
        }
        self.append(input);
        let mut packets = Vec::new();
        while let Some(packet) = self.next_packet() {
            packets.push(packet);
        }
        packets
    }

    fn next_packet(&mut self) -> Option<FramePacket> {
        let packet = self.extract_one()?;
        if packet.packet_type != MULTI_FRAGMENT_TYPE {
            return Some(packet);
        }
        let mut current = packet;
        loop {
            if let Some(done) = self.add_fragment(&current) {
                return Some(done);
            }
            match self.extract_one() {
                None => return None,
                Some(next) if next.packet_type != MULTI_FRAGMENT_TYPE => return Some(next),
                Some(next) => current = next,
            }
        }
    }

    fn extract_one(&mut self) -> Option<FramePacket> {
        if let Some(packet) = self.pending.pop_front() {
            return Some(packet);
        }
        if self.ring.available() == 0 {
            return None;
        }
        let (packet_type, length) = match detect_header(&self.ring) {
            HeaderResult::NeedMore => return None,
            HeaderResult::Invalid => {
                self.ring.clear();
                self.notices.push(ReassemblyNotice::InvalidHeaderCleared);
                return None;
            }
            HeaderResult::Frame {
                packet_type,
                length,
            } => (packet_type, length),
        };
        let bytes = self.ring.consume(length)?;
        if packet_type == MULTI_BUFFER_TYPE {
            return self.expand_multi_buffer(&bytes);
        }
        Some(FramePacket { bytes, packet_type })
    }

    fn expand_multi_buffer(&mut self, bytes: &[u8]) -> Option<FramePacket> {
        if bytes.len() < 10 || u16_at(bytes, 2) != MULTI_BUFFER_TYPE {
            self.notices.push(ReassemblyNotice::MultiBufferRejected);
            return None;
        }
        let expected = u16_at(bytes, 8) as usize;
        if expected == 0 {
            self.notices.push(ReassemblyNotice::MultiBufferRejected);
            return None;
        }
        let flag = bytes[4];
        let payload = if flag == 0xc0 {
            match crate::quote::compression::decode_multi_buffer(bytes) {
                Ok(decoded) => decoded,
                Err(_) => {
                    self.notices
                        .push(ReassemblyNotice::CompressedMultiBufferFailed);
                    return None;
                }
            }
        } else {
            if flag != 0
                || u16_at(bytes, 6) as usize != expected + 2
                || bytes.len() < 10 + expected
            {
                self.notices.push(ReassemblyNotice::MultiBufferRejected);
                return None;
            }
            bytes[10..10 + expected].to_vec()
        };
        let mut inner = RingBuffer::new();
        inner.append(&payload);
        let mut packets = VecDeque::new();
        while inner.available() > 0 {
            match detect_header(&inner) {
                HeaderResult::Frame {
                    packet_type,
                    length,
                } => match inner.consume(length) {
                    Some(frame) => packets.push_back(FramePacket {
                        bytes: frame,
                        packet_type,
                    }),
                    None => break,
                },
                HeaderResult::NeedMore | HeaderResult::Invalid => break,
            }
        }
        let first = packets.pop_front()?;
        self.pending.extend(packets);
        Some(first)
    }

    fn add_fragment(&mut self, packet: &FramePacket) -> Option<FramePacket> {
        let bytes = &packet.bytes;
        if bytes.len() < 0x28 || u16_at(bytes, 0) != 0x6c3a || u16_at(bytes, 2) != MULTI_FRAGMENT_TYPE
        {
            self.notices.push(ReassemblyNotice::FragmentRejected);
            return None;
        }
        let mut key = [0u8; 16];
        key.copy_from_slice(&bytes[8..24]);
        let total_len = i32::from_le_bytes([bytes[0x18], bytes[0x19], bytes[0x1a], bytes[0x1b]]);
        let count = u16_at(bytes, 0x1c) as usize;
        let index = u16_at(bytes, 0x1e) as usize;
        let declared = u16_at(bytes, 6) as usize;

        let is_new = !self.fragments.contains_key(&key);
        if is_new {
            if total_len <= 0 || count == 0 {
                self.notices.push(ReassemblyNotice::FragmentRejected);
                return None;
            }
            self.fragments.insert(
                key,
                FragmentGroup {
                    total_len: total_len as usize,
                    count,
                    marks: vec![false; count],
                    output: vec![0; total_len as usize],
                },
            );
        } else {
            let group = &self.fragments[&key];
            if group.count != count || group.total_len as i64 != total_len as i64 {
                self.fragments.remove(&key);
                self.notices.push(ReassemblyNotice::FragmentRejected);
                return None;
            }
            let full_fragment = declared + 8 == 0x2000;
            if !(index + 1 == count || full_fragment) || index >= count {
                self.fragments.remove(&key);
                self.notices.push(ReassemblyNotice::FragmentRejected);
                return None;
            }
        }

        if declared < 0x20 || index >= count {
            self.fragments.remove(&key);
            self.notices.push(ReassemblyNotice::FragmentRejected);
            return None;
        }
        let copy_len = declared - 0x20;
        let offset = index * SEGMENT_STRIDE;
        let group = self.fragments.get_mut(&key)?;
        if bytes.len() < 0x28 + copy_len || offset + copy_len > group.total_len {
            self.fragments.remove(&key);
            self.notices.push(ReassemblyNotice::FragmentRejected);
            return None;
        }
        group.output[offset..offset + copy_len].copy_from_slice(&bytes[0x28..0x28 + copy_len]);
        group.marks[index] = true;
        if group.marks.iter().all(|mark| *mark) {
            let group = self.fragments.remove(&key)?;
            return Some(FramePacket {
                bytes: group.output,
                packet_type: 0,
            });
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn short_frame(kind: u8, body_len: usize, fill: u8) -> Vec<u8> {
        let mut frame = vec![fill; body_len + 4];
        frame[0] = 0x3a;
        frame[1] = kind;
        frame[2..4].copy_from_slice(&(body_len as u16).to_le_bytes());
        frame
    }

    fn long_frame(packet_type: u16, body_len: usize, fill: u8) -> Vec<u8> {
        let mut frame = vec![fill; body_len + 8];
        frame[0..2].copy_from_slice(&0x6c3au16.to_le_bytes());
        frame[2..4].copy_from_slice(&packet_type.to_le_bytes());
        frame[6..8].copy_from_slice(&(body_len as u16).to_le_bytes());
        frame
    }

    fn login_response() -> Vec<u8> {
        let mut frame = short_frame(0xe6, 3842, 0x11);
        frame[4..6].copy_from_slice(&0x4108u16.to_le_bytes());
        assert_eq!(frame.len(), 3846);
        frame
    }

    fn fragment(key: u8, total: usize, count: u16, index: u16, payload: &[u8], declared: u16) -> Vec<u8> {
        let mut frame = vec![0u8; 0x28 + payload.len()];
        frame[0..2].copy_from_slice(&0x6c3au16.to_le_bytes());
        frame[2..4].copy_from_slice(&MULTI_FRAGMENT_TYPE.to_le_bytes());
        frame[6..8].copy_from_slice(&declared.to_le_bytes());
        frame[8..24].fill(key);
        frame[0x18..0x1c].copy_from_slice(&(total as i32).to_le_bytes());
        frame[0x1c..0x1e].copy_from_slice(&count.to_le_bytes());
        frame[0x1e..0x20].copy_from_slice(&index.to_le_bytes());
        frame[0x28..].copy_from_slice(payload);
        frame
    }

    #[test]
    fn channel1_split_receive_forms_3846_byte_login_frame() {
        let login = login_response();
        let next_a = long_frame(0x000c, 8, 0x22); // 16 bytes
        let next_b = long_frame(0x8267, 84, 0x33); // 92 bytes
        let mut stream = login.clone();
        stream.extend_from_slice(&next_a);
        stream.extend_from_slice(&next_b);
        assert_eq!(stream.len(), 3954);

        let mut reassembler = PacketReassembler::new();
        let first = reassembler.push(&stream[..2800]);
        assert!(first.is_empty());
        assert_eq!(reassembler.buffered_len(), 2800);

        let second = reassembler.push(&stream[2800..]);
        assert_eq!(second.len(), 3);
        assert_eq!(second[0].len(), 3846);
        assert_eq!(&second[0].bytes[..6], &[0x3a, 0xe6, 0x02, 0x0f, 0x08, 0x41]);
        assert_eq!(second[0].bytes, login);
        assert_eq!(second[1].len(), 16);
        assert_eq!(second[2].len(), 92);
        assert_eq!(reassembler.buffered_len(), 0);
    }

    #[test]
    fn one_receive_with_three_consecutive_frames_emits_all_three() {
        let mut stream = login_response();
        stream.extend(long_frame(0x000c, 8, 1));
        stream.extend(long_frame(0x8267, 84, 2));
        let mut reassembler = PacketReassembler::new();
        let packets = reassembler.push(&stream);
        assert_eq!(
            packets.iter().map(FramePacket::len).collect::<Vec<_>>(),
            vec![3846, 16, 92]
        );
    }

    #[test]
    fn incomplete_header_and_incomplete_body_are_retained() {
        let frame = long_frame(0x8000, 13, 7);
        assert_eq!(frame.len(), 21);
        let mut reassembler = PacketReassembler::new();
        assert!(reassembler.push(&frame[..2]).is_empty());
        assert!(reassembler.push(&frame[2..10]).is_empty());
        assert_eq!(reassembler.buffered_len(), 10);
        let packets = reassembler.push(&frame[10..]);
        assert_eq!(packets.len(), 1);
        assert_eq!(packets[0].word_at_2(), Some(0x8000));
        assert_eq!(packets[0].bytes, frame);
    }

    #[test]
    fn byte_at_a_time_delivery_emits_frame_once_complete() {
        let frame = long_frame(0x8000, 13, 9);
        let mut reassembler = PacketReassembler::new();
        let mut emitted = Vec::new();
        for byte in &frame {
            emitted.extend(reassembler.push(std::slice::from_ref(byte)));
        }
        assert_eq!(emitted.len(), 1);
        assert_eq!(emitted[0].bytes, frame);
    }

    #[test]
    fn invalid_header_clears_buffer() {
        let mut reassembler = PacketReassembler::new();
        let packets = reassembler.push(&[0x11; 40]);
        assert!(packets.is_empty());
        assert_eq!(reassembler.buffered_len(), 0);
        assert!(
            reassembler
                .take_notices()
                .contains(&ReassemblyNotice::InvalidHeaderCleared)
        );
    }

    #[test]
    fn ring_buffer_wraps_and_preserves_frame_order() {
        let mut reassembler = PacketReassembler::new();
        let filler = long_frame(0x0001, RING_CAPACITY - 200 - 8, 3);
        assert_eq!(reassembler.push(&filler).len(), 1);

        let first = long_frame(0x8000, 150, 4);
        let second = long_frame(0x8000, 100, 5);
        let mut stream = first.clone();
        stream.extend_from_slice(&second);
        let packets = reassembler.push(&stream);
        assert_eq!(packets.len(), 2);
        assert_eq!(packets[0].bytes, first);
        assert_eq!(packets[1].bytes, second);
    }

    #[test]
    fn oversized_append_is_rejected_and_repeated_overflow_clears() {
        let mut reassembler = PacketReassembler::new();
        assert_eq!(
            reassembler.append(&vec![0; RING_CAPACITY + 1]),
            AppendResult::Invalid
        );
        let frame = long_frame(0x8000, 13, 1);
        reassembler.push(&frame[..5]);
        for _ in 0..101 {
            assert_eq!(
                reassembler.append(&vec![1; RING_CAPACITY]),
                AppendResult::Rejected
            );
        }
        assert_eq!(reassembler.buffered_len(), 0);
    }

    #[test]
    fn multi_fragment_packets_are_combined_and_type_becomes_zero() {
        let total = SEGMENT_STRIDE + 10;
        let mut first_payload = vec![0u8; SEGMENT_STRIDE];
        first_payload.fill(0xa1);
        let second_payload = vec![0xb2; 10];
        let first = fragment(7, total, 2, 0, &first_payload, (0x2000 - 8) as u16);
        let second = fragment(7, total, 2, 1, &second_payload, (0x20 + 10) as u16);

        let mut reassembler = PacketReassembler::new();
        assert!(reassembler.push(&first).is_empty());
        let packets = reassembler.push(&second);
        assert_eq!(packets.len(), 1);
        assert_eq!(packets[0].packet_type, 0);
        assert_eq!(packets[0].len(), total);
        assert!(packets[0].bytes[..SEGMENT_STRIDE].iter().all(|b| *b == 0xa1));
        assert!(packets[0].bytes[SEGMENT_STRIDE..].iter().all(|b| *b == 0xb2));
    }

    #[test]
    fn uncompressed_multi_buffer_releases_inner_frames_in_order() {
        let inner_a = long_frame(0x8000, 13, 1);
        let inner_b = long_frame(0x8000, 5, 2);
        let mut payload = inner_a.clone();
        payload.extend_from_slice(&inner_b);
        let mut container = vec![0u8; 10 + payload.len()];
        container[0..2].copy_from_slice(&0x6c3au16.to_le_bytes());
        container[2..4].copy_from_slice(&MULTI_BUFFER_TYPE.to_le_bytes());
        container[4] = 0;
        container[6..8].copy_from_slice(&((payload.len() + 2) as u16).to_le_bytes());
        container[8..10].copy_from_slice(&(payload.len() as u16).to_le_bytes());
        container[10..].copy_from_slice(&payload);

        let mut reassembler = PacketReassembler::new();
        let packets = reassembler.push(&container);
        assert_eq!(packets.len(), 2);
        assert_eq!(packets[0].bytes, inner_a);
        assert_eq!(packets[1].bytes, inner_b);
    }

    #[test]
    fn invalid_compressed_multi_buffer_is_reported_and_not_delivered() {
        let mut container = vec![0u8; 20];
        container[0..2].copy_from_slice(&0x6c3au16.to_le_bytes());
        container[2..4].copy_from_slice(&MULTI_BUFFER_TYPE.to_le_bytes());
        container[4] = 0xc0;
        container[6..8].copy_from_slice(&12u16.to_le_bytes());
        container[8..10].copy_from_slice(&10u16.to_le_bytes());
        let mut reassembler = PacketReassembler::new();
        assert!(reassembler.push(&container).is_empty());
        assert!(
            reassembler
                .take_notices()
                .contains(&ReassemblyNotice::CompressedMultiBufferFailed)
        );
    }

    #[test]
    fn compressed_multi_buffer_delivers_inner_frames() {
        let inner_a = long_frame(0x8000, 13, 1);
        let inner_b = long_frame(0x8000, 5, 2);
        let mut plain = inner_a.clone();
        plain.extend_from_slice(&inner_b);

        // Synthetic literal encoding: token 0 followed by a length byte.
        let mut encoded = Vec::new();
        for chunk in plain.chunks(255) {
            encoded.push(0x00);
            encoded.push(chunk.len() as u8);
            encoded.extend_from_slice(chunk);
        }
        encoded.extend_from_slice(&[0x00, 0x00]);

        let mut container = vec![0u8; 10 + encoded.len()];
        container[0..2].copy_from_slice(&0x6c3au16.to_le_bytes());
        container[2..4].copy_from_slice(&MULTI_BUFFER_TYPE.to_le_bytes());
        container[4] = 0xc0;
        container[6..8].copy_from_slice(&((encoded.len() + 2) as u16).to_le_bytes());
        container[8..10].copy_from_slice(&(plain.len() as u16).to_le_bytes());
        container[10..].copy_from_slice(&encoded);

        let mut reassembler = PacketReassembler::new();
        let packets = reassembler.push(&container);
        assert_eq!(packets.len(), 2);
        assert_eq!(packets[0].bytes, inner_a);
        assert_eq!(packets[1].bytes, inner_b);
        assert!(reassembler.take_notices().is_empty());
    }

    #[test]
    fn unbuffered_mode_wraps_received_bytes_as_one_packet() {
        let mut reassembler = PacketReassembler::with_buffered_mode(false);
        let packets = reassembler.push(&[1, 2, 3]);
        assert_eq!(packets.len(), 1);
        assert_eq!(packets[0].packet_type, 0);
        assert_eq!(packets[0].bytes, vec![1, 2, 3]);
    }
}
