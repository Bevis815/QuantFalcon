// SPDX-License-Identifier: GPL-3.0-only

use std::collections::{BTreeMap, HashMap};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc::SyncSender;
use std::time::{Duration, Instant};

use super::fingerprint::local_clock;

/// Third header byte of the two connections.
pub const QUOTE: u8 = 0x34;
pub const NEWS: u8 = 0x2a;
pub const TIMEOUT: Duration = Duration::from_secs(10);
const TAG_JSON: u32 = 17001;
const TAG_PART_COUNT: u32 = 10029;
const TAG_PART: u32 = 11360;
const HEADER: usize = 0x28;
const SUBSTITUTE: [u8; 16] = [2, 5, 15, 1, 0, 3, 7, 9, 11, 13, 6, 10, 8, 12, 4, 14];
const KEY: [u32; 8] = [
    0xddbb_9977,
    0x6543_21ff,
    0xedcb_a987,
    0x7553_310f,
    0xfddb_b997,
    0x8563_411f,
    0x0deb_c9a7,
    0x9573_512f,
];

fn key_byte(index: usize) -> u8 {
    KEY[index % 32 / 4].to_le_bytes()[index % 4]
}

fn encrypt(data: &mut [u8]) {
    for (index, byte) in data.iter_mut().enumerate() {
        let (high, low) = (*byte >> 4, *byte & 15);
        *byte = (SUBSTITUTE[usize::from(high)] << 4 | SUBSTITUTE[usize::from(low)]) ^ key_byte(index);
    }
}

fn decrypt(data: &mut [u8]) {
    let mut inverse = [0u8; 16];
    for (plain, coded) in SUBSTITUTE.iter().enumerate() {
        inverse[usize::from(*coded)] = plain as u8;
    }
    for (index, byte) in data.iter_mut().enumerate() {
        let mixed = *byte ^ key_byte(index);
        *byte = inverse[usize::from(mixed >> 4)] << 4 | inverse[usize::from(mixed & 15)];
    }
}

fn find(data: &[u8], needle: &[u8]) -> Option<usize> {
    data.windows(needle.len()).position(|part| part == needle)
}

/// Offset just behind the `56=` pair, where the encrypted part starts.
fn secret_start(body: &[u8]) -> Option<usize> {
    let tag = find(body, b"\x0156=")? + 1;
    Some(tag + find(&body[tag..], b"\x01")? + 1)
}

fn build_request(server: u8, seq: u16, msg_type: u32, json: &str) -> Vec<u8> {
    let (year, month, day, hour, minute) = local_clock();
    let json = encoding_rs::GBK.encode(json).0;
    let mut inner = format!("35={msg_type}\x0149=\x0156=\x0134=0\x01{TAG_JSON}=").into_bytes();
    inner.extend_from_slice(&json);
    inner.extend_from_slice(
        format!(
            "\x0110908={seq}\x0152={year:04}{month:02}{day:02}-{hour:02}:{minute:02}:00\x01"
        )
        .as_bytes(),
    );
    let mut body = format!("8=\x019={}\x01", inner.len()).into_bytes();
    body.extend_from_slice(&inner);
    let sum = body.iter().fold(0u8, |sum, byte| sum.wrapping_add(*byte));
    if let Some(start) = secret_start(&body) {
        let end = body.len() - 1;
        encrypt(&mut body[start..end]);
    }
    body.extend_from_slice(format!("10={sum:03}\x01").as_bytes());

    let mut frame = vec![0u8; HEADER];
    frame[..6].copy_from_slice(&[0x3a, 0x6c, server, 0x30, 0x00, 0xff]);
    frame[6..8].copy_from_slice(&((body.len() + HEADER - 8) as u16).to_le_bytes());
    frame[8..10].copy_from_slice(&seq.to_le_bytes());
    frame[0x13..0x17].copy_from_slice(&(body.len() as u32).to_le_bytes());
    frame.extend_from_slice(&body);
    frame
}

fn message_type(method: &str) -> Option<u32> {
    match method {
        "getPreviewList" => Some(0x520d),
        "getSubscribeList" => Some(0x5273),
        "inquiryCase" => Some(0x5275),
        "getHistoryData" => Some(0x5279),
        _ => None,
    }
}

fn reply_seq(frame: &[u8]) -> Option<u16> {
    (frame.len() > HEADER
        && frame[..2] == [0x3a, 0x6c]
        && matches!(frame[2], QUOTE | NEWS)
        && frame[3] == 0x70)
        .then(|| u16::from_le_bytes([frame[8], frame[9]]))
}

/// Body of one frame with the secret part decrypted.
fn plain_body(body: &[u8]) -> Vec<u8> {
    let mut plain = body.to_vec();
    let end = plain.windows(4).rposition(|part| part == b"\x0110=");
    if let (Some(start), Some(end)) = (secret_start(&plain), end) {
        if start < end {
            decrypt(&mut plain[start..end]);
        }
    }
    plain
}

fn tag(body: &[u8], number: u32) -> Option<&[u8]> {
    let name = format!("\x01{number}=").into_bytes();
    let start = find(body, &name)? + name.len();
    let end = find(&body[start..], b"\x01")?;
    Some(&body[start..start + end])
}

fn number(body: &[u8], name: u32) -> Option<usize> {
    std::str::from_utf8(tag(body, name)?).ok()?.trim().parse().ok()
}

/// Parts of one answer.
#[derive(Default)]
struct Parts {
    count: Option<usize>,
    parts: BTreeMap<usize, Vec<u8>>,
}

impl Parts {
    /// Adds one frame; returns the GBK JSON when the last part is here.
    fn push(&mut self, frame: &[u8]) -> Option<Vec<u8>> {
        let body = plain_body(&frame[HEADER..]);
        if let Some(count) = number(&body, TAG_PART_COUNT) {
            self.count = Some(count);
        }
        if let Some(json) = tag(&body, TAG_JSON) {
            self.parts.insert(number(&body, TAG_PART).unwrap_or(1), json.to_vec());
        }
        (self.count? <= self.parts.len()).then(|| self.parts.values().flatten().copied().collect())
    }
}

static RENEWALS: AtomicU32 = AtomicU32::new(0);

/// Counts the frames that answer no request: notices of changed values.
pub fn renewals() -> u32 {
    RENEWALS.load(Ordering::Relaxed)
}

pub type Reply = SyncSender<Result<String, String>>;

pub struct Request {
    pub method: String,
    pub json: String,
    pub reply: Reply,
}

/// Open requests of one connection.
pub struct Calendar {
    server: u8,
    next_seq: u16,
    open: HashMap<u16, (Reply, Parts, Instant)>,
}

impl Calendar {
    pub fn new(server: u8) -> Self {
        Self { server, next_seq: 1, open: HashMap::new() }
    }

    /// Sends one request; failures go to the caller of the request.
    pub fn send(&mut self, request: Request, write: impl FnOnce(&[u8]) -> Result<(), String>) {
        let Request { method, json, reply } = request;
        self.open.retain(|_, (_, _, started)| started.elapsed() < TIMEOUT);
        let seq = self.next_seq;
        let sent = message_type(&method)
            .ok_or_else(|| format!("未知的日历请求 {method}"))
            .and_then(|kind| write(&build_request(self.server, seq, kind, &json)));
        match sent {
            Ok(()) => {
                self.next_seq = seq.checked_add(1).unwrap_or(1);
                self.open.insert(seq, (reply, Parts::default(), Instant::now()));
            }
            Err(error) => {
                let _ = reply.send(Err(error));
            }
        }
    }

    /// Returns false when the frame is not a calendar frame.
    pub fn receive(&mut self, frame: &[u8]) -> bool {
        let Some(seq) = reply_seq(frame) else {
            return false;
        };
        let Some((_, parts, _)) = self.open.get_mut(&seq) else {
            RENEWALS.fetch_add(1, Ordering::Relaxed);
            return true;
        };
        if let Some(json) = parts.push(frame) {
            if let Some((reply, _, _)) = self.open.remove(&seq) {
                let _ = reply.send(Ok(encoding_rs::GBK.decode(&json).0.into_owned()));
            }
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn request_round_trips() {
        let frame = build_request(NEWS, 7, 21005, r#"{"period":"3"}"#);
        assert_eq!(&frame[..6], &[0x3a, 0x6c, 0x2a, 0x30, 0x00, 0xff]);
        assert_eq!(u16::from_le_bytes([frame[6], frame[7]]) as usize, frame.len() - 8);
        assert_eq!(frame[0x13] as usize, frame.len() - HEADER);
        let plain = plain_body(&frame[HEADER..]);
        let text = String::from_utf8(plain.clone()).unwrap();
        assert!(text.contains("\x0117001={\"period\":\"3\"}\x0110908=7\x01"), "{text:?}");
        let end = plain.len() - 7;
        let sum = plain[..end].iter().fold(0u8, |sum, byte| sum.wrapping_add(*byte));
        assert_eq!(&plain[end..], format!("10={sum:03}\x01").as_bytes());
    }

    fn answer(fields: &str) -> Vec<u8> {
        let mut body = b"8=FIX.4.2\x019=1\x0135=21006\x0149=a\x0156=0004\x01".to_vec();
        let mut secret = fields.as_bytes().to_vec();
        encrypt(&mut secret);
        body.extend_from_slice(&secret);
        body.extend_from_slice(b"\x0110=001\x01");
        let mut frame = vec![0u8; HEADER];
        frame[..4].copy_from_slice(&[0x3a, 0x6c, 0x2a, 0x70]);
        frame[8] = 3;
        frame.extend_from_slice(&body);
        frame
    }

    #[test]
    fn answer_parts_are_joined_in_order() {
        let mut parts = Parts::default();
        let head = answer("34=1\x0110029=2\x0110908=3");
        assert_eq!(reply_seq(&head), Some(3));
        assert_eq!(parts.push(&head), None);
        assert_eq!(parts.push(&answer("34=3\x0111360=2\x0117001=2]}\x0110908=3")), None);
        assert_eq!(
            parts.push(&answer("34=2\x0111360=1\x0117001={\"a\":[1,\x0110908=3")),
            Some(b"{\"a\":[1,2]}".to_vec())
        );
    }
}
