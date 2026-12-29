// SPDX-License-Identifier: GPL-3.0-only

use crate::dynamic_quote::{self, ParsedDynamicQuote};
use crate::error::CoreError;
use crate::log::{self, Level};
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;

pub const QUEUE_CAP: usize = 0xbb8;

/// Local poll interval, matching the confirmed `SetTimer(id=1, elapse=0x32)`.
pub const LOCAL_POLL_INTERVAL: Duration = Duration::from_millis(50);

const CLASS2_WORD: u16 = 0x6c3a;
const WORD_8000: u16 = 0x8000;

#[derive(Debug, Clone)]
struct QueuedFrame {
    seq: u64,
    bytes: Vec<u8>,
}

#[derive(Debug, Default)]
struct Inner {
    queue: VecDeque<QueuedFrame>,
    consumed: Vec<u64>,
}

/// One dequeued frame after header parse and handler execution.
#[derive(Debug, Clone, PartialEq)]
pub struct DispatchRecord {
    pub seq: u64,
    pub word_plus_2: Option<u16>,
    pub subtype: Option<u8>,
    pub handlers: Vec<&'static str>,
    pub raw: Vec<u8>,
    pub parsed_unnamed: Option<ParsedDynamicQuote>,
    /// Raw 6-byte records from subtype `0x42` or `0x43`. Field names stay unnamed.
    pub unnamed_six_byte_records: Vec<[u8; 6]>,
    pub note: String,
}

/// Channel[0] queue and local consumer.
#[derive(Debug, Default)]
pub struct Channel0 {
    inner: Mutex<Inner>,
    next_seq: AtomicU64,
}

impl Channel0 {
    pub fn new() -> Self {
        Self {
            inner: Mutex::new(Inner::default()),
            next_seq: AtomicU64::new(1),
        }
    }

    /// Accept one already assembled frame. This is not a network receive.
    pub fn enqueue(&self, bytes: Vec<u8>) -> Result<u64, CoreError> {
        if bytes.is_empty() {
            return Err(CoreError::invalid("channel0", "空帧不入队"));
        }
        let mut inner = self.lock();
        if inner.queue.len() >= QUEUE_CAP {
            return Err(CoreError::invalid("channel0", "Channel[0] 队列已满，帧未入队"));
        }
        let seq = self.next_seq.fetch_add(1, Ordering::Relaxed);
        inner.queue.push_back(QueuedFrame { seq, bytes });
        Ok(seq)
    }

    pub fn queued_len(&self) -> usize {
        self.lock().queue.len()
    }

    /// Dequeue every waiting frame once, in enqueue order, and run handlers.
    pub fn poll(&self) -> Vec<DispatchRecord> {
        let mut batch = Vec::new();
        loop {
            let frame = {
                let mut inner = self.lock();
                inner.queue.pop_front()
            };
            let Some(frame) = frame else {
                break;
            };
            let record = dispatch_frame(frame.seq, frame.bytes, 0);
            self.lock().consumed.push(record.seq);
            batch.push(record);
        }
        batch
    }

    pub fn consumed_seqs(&self) -> Vec<u64> {
        self.lock().consumed.clone()
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|err| err.into_inner())
    }
}

/// Start a local event loop that polls `channel` until `stop` is set.
pub fn spawn_timer(channel: Arc<Channel0>, stop: Arc<AtomicBool>) -> JoinHandle<()> {
    thread::spawn(move || {
        while !stop.load(Ordering::Relaxed) {
            let _ = channel.poll();
            thread::sleep(LOCAL_POLL_INTERVAL);
        }
        let _ = channel.poll();
    })
}

fn dispatch_frame(seq: u64, bytes: Vec<u8>, r9b: u8) -> DispatchRecord {
    let header = match parse_header(&bytes) {
        Ok(header) => header,
        Err(note) => {
            log::write(Level::Warn, "channel0", format!("seq={seq} {note}"));
            return DispatchRecord {
                seq,
                word_plus_2: None,
                subtype: None,
                handlers: Vec::new(),
                raw: bytes,
                parsed_unnamed: None,
                unnamed_six_byte_records: Vec::new(),
                note,
            };
        }
    };

    if !is_class2(&bytes) || header.word_plus_2 != WORD_8000 {
        let note = format!(
            "seq={seq} 未进入 0x8000 分支 word+2=0x{:04x}",
            header.word_plus_2
        );
        log::write(Level::Info, "channel0", &note);
        return DispatchRecord {
            seq,
            word_plus_2: Some(header.word_plus_2),
            subtype: Some(header.subtype),
            handlers: Vec::new(),
            raw: bytes,
            parsed_unnamed: None,
            unnamed_six_byte_records: Vec::new(),
            note,
        };
    }

    if header.b4 != 0 {
        let note = match header.b4 {
            0xc0 => format!(
                "seq={seq} 字节+4=0xc0，处理步骤 handler_1 -> handler_2；暂不支持解码，保留原始帧"
            ),
            0x40 => format!(
                "seq={seq} 字节+4=0x40，处理步骤 handler_3 -> handler_4；暂不支持解码，保留原始帧"
            ),
            other => format!(
                "seq={seq} 字节+4=0x{other:02x}，处理步骤 handler_5 返回 0，保留原始帧"
            ),
        };
        log::write(Level::Warn, "channel0", &note);
        return DispatchRecord {
            seq,
            word_plus_2: Some(header.word_plus_2),
            subtype: Some(header.subtype),
            handlers: vec!["handler_6"],
            raw: bytes,
            parsed_unnamed: None,
            unnamed_six_byte_records: Vec::new(),
            note,
        };
    }

    match header.subtype {
        0x01 => handle_subtype_01(seq, bytes, header, r9b, 0x01),
        0x0e => handle_subtype_01(seq, bytes, header, r9b, 0x0e),
        0x42 => handle_logged_pair(
            seq,
            bytes,
            header,
            r9b,
            "handler_7",
            "子类型 0x42 业务名 UNKNOWN，保留原始帧",
            0x0c,
        ),
        0x43 => handle_logged_pair(
            seq,
            bytes,
            header,
            r9b,
            "handler_8",
            "子类型 0x43 业务名 UNKNOWN，保留原始帧",
            4,
        ),
        other => {
            let note = format!("seq={seq} 子类型 0x{other:02x} 未确认，保留原始帧");
            log::write(Level::Warn, "channel0", &note);
            DispatchRecord {
                seq,
                word_plus_2: Some(header.word_plus_2),
                subtype: Some(other),
                handlers: vec!["handler_6"],
                raw: bytes,
                parsed_unnamed: None,
                unnamed_six_byte_records: Vec::new(),
                note,
            }
        }
    }
}

fn handle_subtype_01(
    seq: u64,
    bytes: Vec<u8>,
    header: FrameHeader,
    r9b: u8,
    subtype: u8,
) -> DispatchRecord {
    let mut handlers = vec!["handler_6"];
    if subtype == 0x0e && r9b == 0 {
        handlers.push("handler_9");
    }
    handlers.push("handler_10");
    let parsed = parse_subtype_01_records(&bytes, header.word_plus_6);
    let note = match &parsed {
        Ok(parsed) => format!(
            "seq={seq} 子类型 0x{subtype:02x} 进入 handler_10，未命名记录 {} 条",
            parsed.snap.len() + parsed.five_level.len()
        ),
        Err(err) => format!("seq={seq} 子类型 0x{subtype:02x} 记录区未按已确认布局切开：{err}"),
    };
    log::write(Level::Info, "channel0", &note);
    if r9b == 0 {
        handlers.push("handler_11");
        log::write(
            Level::Info,
            "channel0",
            format!("seq={seq} handler_11 业务名 UNKNOWN，保留原始帧"),
        );
    }
    if subtype == 0x0e {
        handlers.push("handler_12");
    } else {
        handlers.push("handler_13");
    }
    DispatchRecord {
        seq,
        word_plus_2: Some(header.word_plus_2),
        subtype: Some(subtype),
        handlers,
        raw: bytes,
        parsed_unnamed: parsed.ok(),
        unnamed_six_byte_records: Vec::new(),
        note,
    }
}

fn handle_logged_pair(
    seq: u64,
    bytes: Vec<u8>,
    header: FrameHeader,
    r9b: u8,
    final_handler: &'static str,
    note_tail: &str,
    length_adjust: u16,
) -> DispatchRecord {
    let mut handlers = vec!["handler_6"];
    if r9b == 0 {
        handlers.push("handler_14");
        log::write(
            Level::Info,
            "channel0",
            format!("seq={seq} handler_14 业务名 UNKNOWN，保留原始帧"),
        );
    }
    handlers.push(final_handler);
    let records = split_six_byte_records(&bytes, header.word_plus_6, length_adjust);
    let note = format!(
        "seq={seq} {note_tail}；6 字节未命名记录 {} 条",
        records.len()
    );
    log::write(Level::Info, "channel0", &note);
    DispatchRecord {
        seq,
        word_plus_2: Some(header.word_plus_2),
        subtype: Some(header.subtype),
        handlers,
        raw: bytes,
        parsed_unnamed: None,
        unnamed_six_byte_records: records,
        note,
    }
}

/// Subtype `0x42` uses `(word +6 - 0x0c) / 6`.
/// Subtype `0x43` uses `(word +6 - 4) / 6`.
/// Records start at buffer `+12`. The stride in both handlers is 6.
fn split_six_byte_records(bytes: &[u8], word_plus_6: u16, length_adjust: u16) -> Vec<[u8; 6]> {
    if word_plus_6 < length_adjust {
        return Vec::new();
    }
    let count = ((word_plus_6 - length_adjust) / 6) as usize;
    let end = 12 + count * 6;
    if count == 0 || bytes.len() < end {
        return Vec::new();
    }
    bytes[12..end]
        .chunks_exact(6)
        .map(|chunk| {
            let mut record = [0u8; 6];
            record.copy_from_slice(chunk);
            record
        })
        .collect()
}

#[derive(Debug, Clone, Copy)]
struct FrameHeader {
    word_plus_2: u16,
    b4: u8,
    word_plus_6: u16,
    subtype: u8,
}

fn parse_header(bytes: &[u8]) -> Result<FrameHeader, String> {
    if bytes.len() < 9 {
        return Err("帧短于 9 字节，不能读取 +2 和 +8".into());
    }
    Ok(FrameHeader {
        word_plus_2: u16::from_le_bytes([bytes[2], bytes[3]]),
        b4: bytes[4],
        word_plus_6: u16::from_le_bytes([bytes[6], bytes[7]]),
        subtype: bytes[8],
    })
}

fn is_class2(bytes: &[u8]) -> bool {
    if bytes.len() < 2 || bytes[1] != 0x6c {
        return false;
    }
    let word0 = u16::from_le_bytes([bytes[0], bytes[1]]);
    word0.wrapping_sub(CLASS2_WORD) & 0xfeff == 0
}

fn parse_subtype_01_records(bytes: &[u8], word_plus_6: u16) -> Result<ParsedDynamicQuote, String> {
    if word_plus_6 < 4 {
        return Err("长度字小于 4".into());
    }
    let payload = (word_plus_6 - 4) as usize;
    if payload % 5 != 0 {
        return Err("长度字减 4 后不是 5 的倍数".into());
    }
    let end = 12 + payload;
    if bytes.len() < end {
        return Err("帧长度不够放下已确认的记录区".into());
    }
    dynamic_quote::parse_records(&bytes[12..end]).map_err(|err| format!("{err:?}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicBool;
    use std::time::Instant;

    fn frame(marker: u8, subtype: u8) -> Vec<u8> {
        let mut bytes = vec![0u8; 17];
        bytes[0] = 0x3a;
        bytes[1] = 0x6c;
        bytes[2] = 0x00;
        bytes[3] = 0x80;
        bytes[4] = 0x00;
        bytes[6..8].copy_from_slice(&9u16.to_le_bytes());
        bytes[8] = subtype;
        bytes[12] = 0x4a;
        bytes[13..17].copy_from_slice(&1.0f32.to_le_bytes());
        bytes[9] = marker;
        bytes
    }

    #[test]
    fn one_hundred_eighty_nine_frames_enqueue_dequeue_in_order_once() {
        let channel = Channel0::new();
        let mut seqs = Vec::new();
        for index in 0..189 {
            seqs.push(channel.enqueue(frame(index as u8, 0x42)).unwrap());
        }
        assert_eq!(channel.queued_len(), 189);
        let consumed = channel.poll();
        assert_eq!(consumed.len(), 189);
        assert_eq!(channel.queued_len(), 0);
        let consumed_seqs: Vec<u64> = consumed.iter().map(|row| row.seq).collect();
        assert_eq!(consumed_seqs, seqs);
        assert_eq!(channel.consumed_seqs(), seqs);
        let mut unique = consumed_seqs.clone();
        unique.sort_unstable();
        unique.dedup();
        assert_eq!(unique.len(), 189);
        for (index, row) in consumed.iter().enumerate() {
            assert_eq!(row.raw[9], index as u8);
            assert_eq!(row.word_plus_2, Some(0x8000));
            assert_eq!(row.handlers, vec!["handler_6", "handler_14", "handler_7"]);
            assert_eq!(row.raw, frame(index as u8, 0x42));
        }
        assert!(channel.poll().is_empty());
        assert_eq!(channel.consumed_seqs().len(), 189);
    }

    #[test]
    fn subtype_bytes_select_confirmed_handlers() {
        let channel = Channel0::new();
        channel.enqueue(frame(1, 0x01)).unwrap();
        channel.enqueue(frame(2, 0x42)).unwrap();
        channel.enqueue(frame(3, 0x43)).unwrap();
        channel.enqueue(frame(4, 0x7f)).unwrap();
        let rows = channel.poll();
        assert_eq!(
            rows[0].handlers,
            vec!["handler_6", "handler_10", "handler_11", "handler_13"]
        );
        assert!(rows[0].parsed_unnamed.is_some());
        assert_eq!(
            rows[0].parsed_unnamed.as_ref().unwrap().snap[0].name,
            "FIELD_UNKNOWN_4A"
        );
        assert_eq!(
            rows[1].handlers,
            vec!["handler_6", "handler_14", "handler_7"]
        );
        assert!(rows[1].parsed_unnamed.is_none());
        assert_eq!(rows[1].raw[8], 0x42);
        assert_eq!(
            rows[2].handlers,
            vec!["handler_6", "handler_14", "handler_8"]
        );
        assert_eq!(rows[2].raw, frame(3, 0x43));
        assert_eq!(rows[3].handlers, vec!["handler_6"]);
        assert_eq!(rows[3].raw[8], 0x7f);
    }

    #[test]
    fn empty_queue_poll_returns_immediately() {
        let channel = Channel0::new();
        assert!(channel.poll().is_empty());
        assert_eq!(channel.queued_len(), 0);
    }

    #[test]
    fn concurrent_enqueue_and_poll_do_not_deadlock_or_drop() {
        let channel = Arc::new(Channel0::new());
        let producer = {
            let channel = Arc::clone(&channel);
            thread::spawn(move || {
                for index in 0..1000u16 {
                    channel.enqueue(frame((index % 251) as u8, 0x43)).unwrap();
                }
            })
        };
        let consumer = {
            let channel = Arc::clone(&channel);
            thread::spawn(move || {
                let deadline = Instant::now() + Duration::from_secs(5);
                let mut seen = Vec::new();
                while seen.len() < 1000 {
                    if Instant::now() > deadline {
                        panic!("consumer timed out with {} frames", seen.len());
                    }
                    seen.extend(channel.poll());
                    thread::yield_now();
                }
                seen
            })
        };
        producer.join().expect("producer");
        let seen = consumer.join().expect("consumer");
        assert_eq!(seen.len(), 1000);
        let mut seqs: Vec<u64> = seen.iter().map(|row| row.seq).collect();
        seqs.sort_unstable();
        seqs.dedup();
        assert_eq!(seqs.len(), 1000);
        assert_eq!(channel.queued_len(), 0);
        assert!(seen.iter().all(|row| row.handlers.last() == Some(&"handler_8")));
    }

    #[test]
    fn local_timer_consumes_queued_frames() {
        let channel = Arc::new(Channel0::new());
        let stop = Arc::new(AtomicBool::new(false));
        let handle = spawn_timer(Arc::clone(&channel), Arc::clone(&stop));
        for index in 0..20u8 {
            channel.enqueue(frame(index, 0x01)).unwrap();
        }
        let deadline = Instant::now() + Duration::from_secs(2);
        while channel.consumed_seqs().len() < 20 {
            if Instant::now() > deadline {
                stop.store(true, Ordering::Relaxed);
                let _ = handle.join();
                panic!("timer did not consume queued frames");
            }
            thread::sleep(Duration::from_millis(10));
        }
        stop.store(true, Ordering::Relaxed);
        handle.join().expect("timer");
        assert_eq!(channel.consumed_seqs().len(), 20);
        assert_eq!(channel.queued_len(), 0);
    }

    #[test]
    fn subtype_0e_follows_confirmed_calls_and_keeps_raw_frame() {
        let channel = Channel0::new();
        let input = frame(8, 0x0e);
        channel.enqueue(input.clone()).unwrap();
        let rows = channel.poll();
        assert_eq!(
            rows[0].handlers,
            vec![
                "handler_6",
                "handler_9",
                "handler_10",
                "handler_11",
                "handler_12"
            ]
        );
        assert_eq!(rows[0].raw, input);
        assert_eq!(
            rows[0].parsed_unnamed.as_ref().unwrap().snap[0].name,
            "FIELD_UNKNOWN_4A"
        );
    }

    #[test]
    fn nonzero_flag_at_plus_4_keeps_original_bytes() {
        let channel = Channel0::new();
        for flag in [0xc0u8, 0x40, 0x01] {
            let mut input = frame(flag, 0x01);
            input[4] = flag;
            channel.enqueue(input.clone()).unwrap();
            let rows = channel.poll();
            assert_eq!(rows.len(), 1);
            assert_eq!(rows[0].raw, input);
            assert_eq!(rows[0].handlers, vec!["handler_6"]);
            assert!(rows[0].parsed_unnamed.is_none());
            if flag == 0xc0 {
                assert!(rows[0].note.contains("handler_1"));
            } else if flag == 0x40 {
                assert!(rows[0].note.contains("handler_3"));
            } else {
                assert!(rows[0].note.contains("返回 0"));
            }
        }
    }

    #[test]
    fn six_byte_records_follow_confirmed_counts() {
        let channel = Channel0::new();
        let mut sub42 = frame(1, 0x42);
        sub42.resize(24, 0);
        sub42[6..8].copy_from_slice(&24u16.to_le_bytes());
        sub42[12..18].copy_from_slice(&[0x7a, 0x75, 1, 2, 3, 4]);
        sub42[18..24].copy_from_slice(&[0x1b, 0x79, 5, 6, 7, 8]);

        let mut sub43 = frame(2, 0x43);
        sub43.resize(28, 0);
        sub43[6..8].copy_from_slice(&16u16.to_le_bytes());
        sub43[12..18].copy_from_slice(&[9, 8, 7, 6, 5, 4]);
        sub43[18..24].copy_from_slice(&[3, 2, 1, 0, 1, 2]);

        channel.enqueue(sub42.clone()).unwrap();
        channel.enqueue(sub43.clone()).unwrap();
        let rows = channel.poll();
        assert_eq!(rows[0].raw, sub42);
        assert_eq!(
            rows[0].unnamed_six_byte_records,
            vec![[0x7a, 0x75, 1, 2, 3, 4], [0x1b, 0x79, 5, 6, 7, 8]]
        );
        assert_eq!(rows[1].raw, sub43);
        assert_eq!(
            rows[1].unnamed_six_byte_records,
            vec![[9, 8, 7, 6, 5, 4], [3, 2, 1, 0, 1, 2]]
        );
        assert_eq!(rows[1].handlers, vec!["handler_6", "handler_14", "handler_8"]);
    }

    #[test]
    fn full_local_queue_rejects_new_frame_and_keeps_queued_frames() {
        let channel = Channel0::new();
        for index in 0..QUEUE_CAP {
            channel.enqueue(frame((index % 251) as u8, 0x01)).unwrap();
        }
        assert_eq!(channel.queued_len(), QUEUE_CAP);
        assert!(channel.enqueue(frame(0xaa, 0x01)).is_err());
        assert_eq!(channel.queued_len(), QUEUE_CAP);
        let rows = channel.poll();
        assert_eq!(rows.len(), QUEUE_CAP);
        assert_eq!(rows[0].raw[9], 0);
    }

    #[test]
    fn local_poll_interval_matches_confirmed_timer() {
        assert_eq!(LOCAL_POLL_INTERVAL, Duration::from_millis(50));
    }
}
