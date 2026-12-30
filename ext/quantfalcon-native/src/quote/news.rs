// SPDX-License-Identifier: GPL-3.0-only

use super::fingerprint::{collect as collect_machine, MachineFingerprint};
use super::request::build_login_request;
use crate::log::{self, Level};
use std::collections::HashMap;
use std::io::{ErrorKind, Read, Write};
use std::net::{IpAddr, SocketAddr, TcpStream};
use std::sync::mpsc::{sync_channel, Receiver, Sender, SyncSender, TryRecvError};
use std::sync::{Arc, LazyLock, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

pub const NEWS_LOGIN_RESPONSE_STATUS_OFFSET: usize = 0x665;
pub const NEWS_LOGIN_RESPONSE_TEXT_OFFSET: usize = 0x669;
pub const EXTENDED_MAGIC: u16 = 0x5df9;
pub const MSG_NEWS_LIST: u16 = 0x1002;
pub const MSG_NEWS_INFO: u16 = 0x1003;
pub const MSG_INFO_CHAIN: u16 = 0x1006;
pub const MSG_KLINENEWS: u16 = 0x1007;
pub const MSG_NEWS_PUSH: u16 = 0xd002;
pub const KEEPALIVE: [u8; 4] = [0x3a, 0x56, 0x00, 0x00];
const READ_TIMEOUT: Duration = Duration::from_millis(150);
const CONNECT_TIMEOUT: Duration = Duration::from_millis(800);
const HEARTBEAT_INTERVAL: Duration = Duration::from_secs(1);
const REQUEST_TIMEOUT: Duration = Duration::from_secs(5);

fn log_line(level: Level, message: impl Into<String>) {
    log::write(level, "quote.news", message);
}

/// News server nodes from `NewsServer.ini` `[SERVERS] CEI_Addr*`.
pub fn news_endpoints() -> Vec<(String, SocketAddr)> {
    ini_endpoints("NewsServer.ini")
}

/// Built-in default node when an install directory has no server list file.
pub(super) fn default_endpoint(file: &str) -> Option<(String, SocketAddr)> {
    let host = IpAddr::V4(std::net::Ipv4Addr::new(119, 97, 166, 37));
    let (name, port) = match file {
        "NewsServer.ini" => ("默认资讯节点", 8213),
        "Option.ini" => ("默认期权节点", 8200),
        _ => return None,
    };
    Some((name.to_owned(), SocketAddr::new(host, port)))
}

/// Named `CEI_Addr*` nodes of a server list in the QuantFalcon directory.
pub(super) fn ini_endpoints(file: &str) -> Vec<(String, SocketAddr)> {
    let mut out: Vec<(String, SocketAddr)> = Vec::new();
    let path = super::live::default_install_dir().join(file);
    if let Ok(bytes) = std::fs::read(path) {
        let text = encoding_rs::GBK.decode(&bytes).0;
        for line in text.lines() {
            let line = line.trim();
            let Some(rest) = line.strip_prefix("CEI_Addr") else {
                continue;
            };
            let Some((_, value)) = rest.split_once('=') else {
                continue;
            };
            let parts: Vec<&str> = value.split_whitespace().collect();
            if parts.len() < 3 {
                continue;
            }
            let ip = parts[parts.len() - 2].parse::<IpAddr>();
            let port = parts[parts.len() - 1].parse::<u16>();
            if let (Ok(ip), Ok(port)) = (ip, port) {
                let addr = SocketAddr::new(ip, port);
                if !out.iter().any(|(_, existing)| *existing == addr) {
                    out.push((parts[..parts.len() - 2].join(" "), addr));
                }
            }
        }
    }
    if out.is_empty() {
        if let Some(fallback) = default_endpoint(file) {
            out.push(fallback);
        }
    }
    out
}

#[cfg(quantfalcon_private_login)]
include!("../../private/news_login.rs");
#[cfg(not(quantfalcon_private_login))]
include!("public/news_login.rs");

/// Parses an `0x3a 0xe6` login reply. Returns `(status, text)`.
pub fn parse_login_reply(frame: &[u8]) -> Option<(u32, String)> {
    if frame.len() < 6 || frame[0] != 0x3a || frame[1] != 0xe6 {
        return None;
    }
    if frame.len() <= NEWS_LOGIN_RESPONSE_STATUS_OFFSET + 4 {
        return Some((u32::MAX, "登录响应长度不足".into()));
    }
    let status = u32::from_le_bytes(
        frame[NEWS_LOGIN_RESPONSE_STATUS_OFFSET..NEWS_LOGIN_RESPONSE_STATUS_OFFSET + 4]
            .try_into()
            .ok()?,
    );
    let tail = &frame[NEWS_LOGIN_RESPONSE_TEXT_OFFSET.min(frame.len())..];
    let end = tail.iter().position(|&b| b == 0).unwrap_or(tail.len());
    let text = encoding_rs::GBK.decode(&tail[..end]).0.into_owned();
    Some((status, text))
}

// ---------------------------------------------------------------------------
// Minimal protobuf wire codec
// ---------------------------------------------------------------------------

fn pb_raw_varint(out: &mut Vec<u8>, mut value: u64) {
    while value >= 0x80 {
        out.push((value as u8) | 0x80);
        value >>= 7;
    }
    out.push(value as u8);
}

fn pb_key(out: &mut Vec<u8>, field: u32, wire: u8) {
    pb_raw_varint(out, (u64::from(field) << 3) | u64::from(wire));
}

pub(crate) fn pb_varint(out: &mut Vec<u8>, field: u32, value: u64) {
    if value == 0 {
        return;
    }
    pb_key(out, field, 0);
    pb_raw_varint(out, value);
}

pub(crate) fn pb_bytes(out: &mut Vec<u8>, field: u32, value: &[u8]) {
    if value.is_empty() {
        return;
    }
    pb_key(out, field, 2);
    pb_raw_varint(out, value.len() as u64);
    out.extend_from_slice(value);
}

#[derive(Debug, Clone)]
pub(crate) struct PbField<'a> {
    pub(crate) field: u32,
    pub(crate) wire: u8,
    pub(crate) varint: u64,
    pub(crate) bytes: &'a [u8],
}

pub(crate) fn pb_parse(mut data: &[u8]) -> Vec<PbField<'_>> {
    let mut out = Vec::new();
    let read_varint = |data: &mut &[u8]| -> Option<u64> {
        let mut value = 0u64;
        let mut shift = 0u32;
        loop {
            let (&byte, rest) = data.split_first()?;
            *data = rest;
            value |= u64::from(byte & 0x7f) << shift;
            if byte & 0x80 == 0 {
                return Some(value);
            }
            shift += 7;
            if shift >= 64 {
                return None;
            }
        }
    };
    while !data.is_empty() {
        let Some(key) = read_varint(&mut data) else {
            break;
        };
        let field = (key >> 3) as u32;
        let wire = (key & 7) as u8;
        match wire {
            0 => {
                let Some(value) = read_varint(&mut data) else {
                    break;
                };
                out.push(PbField {
                    field,
                    wire,
                    varint: value,
                    bytes: &[],
                });
            }
            1 => {
                if data.len() < 8 {
                    break;
                }
                let (chunk, rest) = data.split_at(8);
                data = rest;
                out.push(PbField {
                    field,
                    wire,
                    varint: 0,
                    bytes: chunk,
                });
            }
            2 => {
                let Some(len) = read_varint(&mut data) else {
                    break;
                };
                let len = len as usize;
                if data.len() < len {
                    break;
                }
                let (chunk, rest) = data.split_at(len);
                data = rest;
                out.push(PbField {
                    field,
                    wire,
                    varint: 0,
                    bytes: chunk,
                });
            }
            5 => {
                if data.len() < 4 {
                    break;
                }
                let (chunk, rest) = data.split_at(4);
                data = rest;
                out.push(PbField {
                    field,
                    wire,
                    varint: 0,
                    bytes: chunk,
                });
            }
            _ => break,
        }
    }
    out
}

/// Text that is always GBK on the wire. Short words such as `桶` are also valid
/// UTF-8 byte pairs, so guessing would corrupt them.
pub(crate) fn gbk_text(bytes: &[u8]) -> String {
    let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
    encoding_rs::GBK.decode(&bytes[..end]).0.into_owned()
}

pub(crate) fn pb_text(bytes: &[u8]) -> String {
    let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
    let slice = &bytes[..end];
    match std::str::from_utf8(slice) {
        Ok(text) if !text.contains('\u{fffd}') => text.to_owned(),
        _ => encoding_rs::GBK.decode(slice).0.into_owned(),
    }
}

// ---------------------------------------------------------------------------
// Application messages
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct NewsItem {
    pub id: String,
    pub title: String,
    pub time: i64,
    pub kind: i32,
    pub colour: i32,
    pub org: String,
    pub author: String,
    pub short_info: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct NewsArticle {
    pub id: String,
    pub title: String,
    pub body: String,
    pub time: i64,
}

/// `NewsListClassifyApply` (0x1002 subtype 0).
pub fn encode_list_apply(class_id: u16, news_type: u8, start: u32, num: u32) -> Vec<u8> {
    let mut body = Vec::new();
    pb_varint(&mut body, 1, u64::from(start));
    pb_varint(&mut body, 2, u64::from(num));
    pb_varint(&mut body, 5, u64::from(class_id));
    pb_varint(&mut body, 6, u64::from(news_type));
    body
}

/// `NewsInfoApply` (0x1003 subtype 0): byNewsID (string) + nClientType=1 (PC).
pub fn encode_info_apply(news_id: &str) -> Vec<u8> {
    let mut body = Vec::new();
    pb_bytes(&mut body, 1, news_id.as_bytes());
    pb_varint(&mut body, 5, 1);
    body
}

/// Extended `0x5df9` frame with the 0x20-byte header.
pub fn wrap_extended(seq: u16, msg_type: u16, subtype: u16, payload: &[u8]) -> Vec<u8> {
    let mut out = vec![0u8; 0x20];
    out[0..2].copy_from_slice(&EXTENDED_MAGIC.to_le_bytes());
    out[2..4].copy_from_slice(&seq.to_le_bytes());
    out[4..6].copy_from_slice(&msg_type.to_le_bytes());
    out[8..12].copy_from_slice(&(payload.len() as u32).to_le_bytes());
    out[12..14].copy_from_slice(&1u16.to_le_bytes());
    out[14..16].copy_from_slice(&0u16.to_le_bytes());
    out[16..18].copy_from_slice(&subtype.to_le_bytes());
    out.extend_from_slice(payload);
    out
}

pub fn build_search_request(seq: u16, kind: u16, num: u32, keywords: &[String]) -> Vec<u8> {
    let mut text = Vec::new();
    for keyword in keywords.iter().filter(|word| !word.is_empty()) {
        let bytes = encoding_rs::GBK.encode(keyword).0;
        if text.len() + bytes.len() >= 0x1fcf {
            break;
        }
        text.extend_from_slice(&bytes);
        text.push(b';');
    }
    text.push(0);
    let mut out = vec![0u8; 0x30];
    out[..6].copy_from_slice(&[0x3a, 0x6c, 0xac, 0x02, 0x00, 0xbf]);
    out[6..8].copy_from_slice(&((0x28 + text.len()) as u16).to_le_bytes());
    out[8..10].copy_from_slice(&seq.to_le_bytes());
    out[10..12].copy_from_slice(&kind.to_le_bytes());
    out[0x28..0x2c].copy_from_slice(&num.to_le_bytes());
    out[0x2c..0x30].copy_from_slice(&(text.len() as u32).to_le_bytes());
    out.extend_from_slice(&text);
    out
}

/// Fixed 141-byte title record shared by the search reply and the `3a a5` push:
/// class, colour (2 = red), GBK title at `+3`, unix time at `+113`, id at `+117`.
const NEWS_RECORD_LEN: usize = 141;

pub fn parse_news_records(data: &[u8]) -> Vec<NewsItem> {
    data.chunks_exact(NEWS_RECORD_LEN)
        .filter_map(|row| {
            let id = pb_text(&row[117..131]);
            if id.is_empty() {
                return None;
            }
            Some(NewsItem {
                id,
                title: gbk_text(&row[3..100]),
                time: i64::from(u32::from_le_bytes([row[113], row[114], row[115], row[116]])),
                kind: i32::from(row[0]),
                colour: i32::from(row[1]),
                ..Default::default()
            })
        })
        .collect()
}

/// Search reply header: sequence `+8`, part count `+0x0e`, part index `+0x10`,
/// records from `+0x28`.
fn search_reply_part(frame: &[u8]) -> Option<(u16, usize, usize, &[u8])> {
    if frame.len() < 0x28 || frame[0] != 0x3a || frame[1] != 0x6c {
        return None;
    }
    let word = |at: usize| u16::from_le_bytes([frame[at], frame[at + 1]]);
    Some((
        word(8),
        usize::from(word(0x0e)).max(1),
        usize::from(word(0x10)),
        &frame[0x28..],
    ))
}

pub fn parse_list_reply(payload: &[u8]) -> Vec<NewsItem> {
    let mut out = Vec::new();
    for field in pb_parse(payload) {
        if field.field == 1 && field.wire == 2 {
            out.push(parse_news_basic(field.bytes));
        }
    }
    out
}

fn parse_news_basic(data: &[u8]) -> NewsItem {
    let mut item = NewsItem::default();
    for field in pb_parse(data) {
        match (field.field, field.wire) {
            (1, 0) => item.kind = field.varint as i32,
            (2, 0) => item.colour = field.varint as i32,
            (4, 2) => item.title = pb_text(field.bytes),
            (6, 0) => item.time = field.varint as i64,
            (7, 2) => item.id = pb_text(field.bytes),
            (8, 2) => item.short_info = pb_text(field.bytes),
            (9, 2) => item.org = pb_text(field.bytes),
            (10, 2) => item.author = pb_text(field.bytes),
            _ => {}
        }
    }
    item
}

fn apply_basic_fields(data: &[u8], article: &mut NewsArticle) {
    for field in pb_parse(data) {
        match (field.field, field.wire) {
            (4, 2) if article.title.is_empty() => article.title = pb_text(field.bytes),
            (6, 0) if article.time == 0 => article.time = field.varint as i64,
            (7, 2) => {
                if !field.bytes.is_empty() {
                    article.id = pb_text(field.bytes);
                }
            }
            _ => {}
        }
    }
}

/// `CompatibleNewsContReply` (field 1 = NewsInfo container, field 2 = body) with
/// plain `NewsInfoReply` (field 4 title / field 6 body) fallback.
pub fn parse_info_reply(payload: &[u8], fallback_id: &str) -> NewsArticle {
    let mut article = NewsArticle {
        id: fallback_id.to_owned(),
        ..Default::default()
    };
    let mut longest: &[u8] = &[];
    for field in pb_parse(payload) {
        match (field.field, field.wire) {
            // CompatibleNewsContReply: field 1 = NewsInfo, field 2 = body text,
            // field 3 = related news. Plain NewsInfoReply uses field 4 title / 6 body.
            (1, 2) => {
                for inner in pb_parse(field.bytes) {
                    match (inner.field, inner.wire) {
                        (1, 2) => apply_basic_fields(inner.bytes, &mut article),
                        (4, 2) if article.title.is_empty() => article.title = pb_text(inner.bytes),
                        (6, 2) if article.body.is_empty() => article.body = pb_text(inner.bytes),
                        (7, 2) => {
                            if !inner.bytes.is_empty() {
                                article.id = pb_text(inner.bytes);
                            }
                        }
                        (12, 0) if article.time == 0 => article.time = inner.varint as i64,
                        (_, 2) if inner.bytes.len() > longest.len() => longest = inner.bytes,
                        _ => {}
                    }
                }
            }
            (2, 2) => {
                if article.body.is_empty() {
                    article.body = pb_text(field.bytes);
                }
            }
            (3, 2) => {}
            (3, 0) => article.time = field.varint as i64,
            (4, 2) => {
                if article.title.is_empty() {
                    article.title = pb_text(field.bytes);
                }
            }
            (6, 2) => article.body = pb_text(field.bytes),
            (_, 2) if field.bytes.len() > longest.len() => longest = field.bytes,
            _ => {}
        }
    }
    if article.body.is_empty() && !longest.is_empty() {
        article.body = pb_text(longest);
    }
    article
}

/// Splits one complete frame from the front of `buf`, if present.
/// Handles short `3a <type> <len16>`, long `3a 6c ... <len16@6>` and the
/// extended `0x5df9` frame (`0x20 + chunk_len`).
pub fn split_frame(buf: &mut Vec<u8>) -> Option<Vec<u8>> {
    if buf.len() >= 2 && buf[0] == 0xf9 && buf[1] == 0x5d {
        if buf.len() < 0x20 {
            return None;
        }
        let chunk_len = u32::from_le_bytes([buf[8], buf[9], buf[10], buf[11]]) as usize;
        let total = 0x20usize.saturating_add(chunk_len);
        if total > 0x20_0000 {
            buf.drain(..);
            return None;
        }
        if buf.len() < total {
            return None;
        }
        let frame = buf[..total].to_vec();
        buf.drain(..total);
        return Some(frame);
    }
    if buf.is_empty() || buf[0] != 0x3a {
        if !buf.is_empty() {
            buf.remove(0);
        }
        return None;
    }
    if buf.len() < 2 {
        return None;
    }
    if buf[1] == 0x6c {
        if buf.len() < 8 {
            return None;
        }
        let len = u16::from_le_bytes([buf[6], buf[7]]) as usize;
        let total = len + 8;
        if buf.len() < total {
            return None;
        }
        let frame = buf[..total].to_vec();
        buf.drain(..total);
        return Some(frame);
    }
    if buf.len() < 4 {
        return None;
    }
    let len = u16::from_le_bytes([buf[2], buf[3]]) as usize;
    let total = len + 4;
    if buf.len() < total {
        return None;
    }
    let frame = buf[..total].to_vec();
    buf.drain(..total);
    Some(frame)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum NewsPhase {
    #[default]
    Disconnected,
    Connecting,
    LoggingIn,
    Authenticated,
    Rejected,
    Failed,
}

impl NewsPhase {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Disconnected => "disconnected",
            Self::Connecting => "connecting",
            Self::LoggingIn => "logging_in",
            Self::Authenticated => "authenticated",
            Self::Rejected => "rejected",
            Self::Failed => "failed",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct NewsStatus {
    pub phase: NewsPhase,
    pub message: String,
    pub endpoint: String,
    pub authenticated: bool,
    pub frames_received: u64,
    pub push_classes: Vec<u16>,
    pub recent: Vec<String>,
}

impl NewsStatus {
    fn push_recent(&mut self, line: String) {
        self.recent.push(line);
        if self.recent.len() > 16 {
            self.recent.remove(0);
        }
    }
}

enum PendingReply {
    List(SyncSender<Result<Vec<NewsItem>, String>>),
    Article {
        news_id: String,
        reply: SyncSender<Result<NewsArticle, String>>,
    },
    Raw(SyncSender<Result<Vec<u8>, String>>),
}

enum NewsCommand {
    Search {
        kind: u16,
        num: u32,
        keywords: Vec<String>,
        reply: SyncSender<Result<Vec<NewsItem>, String>>,
    },
    /// Any `0x5df9` request; the reply is the reassembled protobuf payload.
    Raw {
        msg_type: u16,
        subtype: u16,
        payload: Vec<u8>,
        reply: SyncSender<Result<Vec<u8>, String>>,
    },
    Calendar(super::calendar::Request),
    List {
        class_id: u16,
        news_type: u8,
        start: u32,
        num: u32,
        reply: SyncSender<Result<Vec<NewsItem>, String>>,
    },
    Article {
        news_id: String,
        reply: SyncSender<Result<NewsArticle, String>>,
    },
    Shutdown,
}

struct NewsHandle {
    shared: Arc<Mutex<NewsStatus>>,
    tx: Sender<NewsCommand>,
    worker: Option<JoinHandle<()>>,
}

static SESSION: LazyLock<Mutex<Option<NewsHandle>>> = LazyLock::new(|| Mutex::new(None));

/// Titles from the `3a a5` push, keyed by news id. The server sends the recent
/// futures news after login and new items as they appear.
static PUSHED: LazyLock<Mutex<HashMap<String, NewsItem>>> = LazyLock::new(|| Mutex::new(HashMap::new()));

fn store_pushed(items: Vec<NewsItem>) {
    let mut rows = PUSHED.lock().unwrap_or_else(|e| e.into_inner());
    rows.extend(items.into_iter().map(|item| (item.id.clone(), item)));
}

/// Pushed titles of one `newsclass.ini` class (0: every class), newest first.
pub fn pushed(class_id: u32) -> Vec<NewsItem> {
    let rows = PUSHED.lock().unwrap_or_else(|e| e.into_inner());
    let mut out: Vec<NewsItem> = rows
        .values()
        .filter(|item| class_id == 0 || u32::try_from(item.kind) == Ok(class_id))
        .cloned()
        .collect();
    out.sort_by(|a, b| b.time.cmp(&a.time).then_with(|| b.id.cmp(&a.id)));
    out
}

fn shared_lock(shared: &Arc<Mutex<NewsStatus>>) -> std::sync::MutexGuard<'_, NewsStatus> {
    shared.lock().unwrap_or_else(|e| e.into_inner())
}

fn set_phase(shared: &Arc<Mutex<NewsStatus>>, phase: NewsPhase, message: impl Into<String>) {
    let mut guard = shared_lock(shared);
    guard.phase = phase;
    guard.message = message.into();
    guard.authenticated = phase == NewsPhase::Authenticated;
}

/// Starts the news connection worker (reuses an authenticated session).
pub fn start() -> NewsStatus {
    let mut guard = SESSION.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(handle) = guard.as_ref() {
        let status = shared_lock(&handle.shared).clone();
        if matches!(
            status.phase,
            NewsPhase::Connecting | NewsPhase::LoggingIn | NewsPhase::Authenticated
        ) {
            return status;
        }
    }
    if let Some(mut old) = guard.take() {
        let _ = old.tx.send(NewsCommand::Shutdown);
        if let Some(worker) = old.worker.take() {
            let _ = worker.join();
        }
    }
    let shared = Arc::new(Mutex::new(NewsStatus {
        phase: NewsPhase::Connecting,
        message: "正在连接资讯服务器…".into(),
        ..Default::default()
    }));
    let (tx, rx) = std::sync::mpsc::channel::<NewsCommand>();
    let worker_shared = shared.clone();
    let worker = std::thread::Builder::new()
        .name("news-worker".into())
        .spawn(move || worker_loop(worker_shared, rx))
        .ok();
    let status = shared_lock(&shared).clone();
    *guard = Some(NewsHandle {
        shared,
        tx,
        worker,
    });
    status
}

pub fn status() -> NewsStatus {
    let guard = SESSION.lock().unwrap_or_else(|e| e.into_inner());
    guard
        .as_ref()
        .map(|handle| shared_lock(&handle.shared).clone())
        .unwrap_or_default()
}

pub(crate) fn try_status_phase() -> Option<NewsPhase> {
    match SESSION.try_lock() {
        Ok(guard) => Some(
            guard
                .as_ref()
                .map(|handle| shared_lock(&handle.shared).phase)
                .unwrap_or_default(),
        ),
        Err(std::sync::TryLockError::Poisoned(error)) => Some(
            error
                .into_inner()
                .as_ref()
                .map(|handle| shared_lock(&handle.shared).phase)
                .unwrap_or_default(),
        ),
        Err(std::sync::TryLockError::WouldBlock) => None,
    }
}

pub fn disconnect() -> NewsStatus {
    let mut guard = SESSION.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(mut handle) = guard.take() {
        let _ = handle.tx.send(NewsCommand::Shutdown);
        if let Some(worker) = handle.worker.take() {
            let _ = worker.join();
        }
    }
    NewsStatus {
        phase: NewsPhase::Disconnected,
        message: "资讯连接已断开".into(),
        ..Default::default()
    }
}

fn request_channel() -> Result<(Arc<Mutex<NewsStatus>>, Sender<NewsCommand>), String> {
    let guard = SESSION.lock().unwrap_or_else(|e| e.into_inner());
    let Some(handle) = guard.as_ref() else {
        return Err("资讯尚未登录".into());
    };
    Ok((handle.shared.clone(), handle.tx.clone()))
}

pub fn fetch_list(
    class_id: u16,
    news_type: u8,
    start: u32,
    num: u32,
) -> Result<Vec<NewsItem>, String> {
    let (_, tx) = request_channel()?;
    let (reply, rx) = sync_channel(1);
    tx.send(NewsCommand::List {
        class_id,
        news_type,
        start,
        num,
        reply,
    })
    .map_err(|_| "资讯线程已退出".to_owned())?;
    rx.recv_timeout(REQUEST_TIMEOUT)
        .map_err(|_| "等待资讯服务器列表响应超时".to_owned())?
}

pub fn fetch_article(news_id: &str) -> Result<NewsArticle, String> {
    let (_, tx) = request_channel()?;
    let (reply, rx) = sync_channel(1);
    tx.send(NewsCommand::Article {
        news_id: news_id.to_owned(),
        reply,
    })
        .map_err(|_| "资讯线程已退出".to_owned())?;
    rx.recv_timeout(REQUEST_TIMEOUT)
        .map_err(|_| "等待资讯服务器正文响应超时".to_owned())?
}

/// Sends one `0x5df9` request and waits for its reassembled payload.
pub fn request_raw(msg_type: u16, subtype: u16, payload: Vec<u8>) -> Result<Vec<u8>, String> {
    let (_, tx) = request_channel()?;
    let (reply, rx) = sync_channel(1);
    tx.send(NewsCommand::Raw {
        msg_type,
        subtype,
        payload,
        reply,
    })
    .map_err(|_| "资讯线程已退出".to_owned())?;
    rx.recv_timeout(REQUEST_TIMEOUT)
        .map_err(|_| "等待资讯服务器响应超时".to_owned())?
}

/// One request of the analyst calendar page; the answer is JSON text.
pub fn request_calendar(method: &str, json: &str) -> Result<String, String> {
    let (_, tx) = request_channel()?;
    let (reply, rx) = sync_channel(1);
    tx.send(NewsCommand::Calendar(super::calendar::Request {
        method: method.to_owned(),
        json: json.to_owned(),
        reply,
    }))
    .map_err(|_| "资讯线程已退出".to_owned())?;
    rx.recv_timeout(super::calendar::TIMEOUT)
        .map_err(|_| "等待资讯服务器响应超时".to_owned())?
}

/// `NewsListReportClassApply` (0x1002 subtype 3): articles of one report class.
pub fn fetch_report_list(report_id: u32, start: u32, num: u32) -> Result<Vec<NewsItem>, String> {
    let mut body = Vec::new();
    pb_varint(&mut body, 1, u64::from(start));
    pb_varint(&mut body, 2, u64::from(num));
    pb_varint(&mut body, 3, u64::from(report_id));
    pb_varint(&mut body, 4, 8);
    pb_varint(&mut body, 5, 2);
    request_raw(MSG_NEWS_LIST, 3, body).map(|reply| parse_list_reply(&reply))
}

/// Server-side keyword search, newest first.
pub fn search(kind: u16, num: u32, keywords: Vec<String>) -> Result<Vec<NewsItem>, String> {
    let (_, tx) = request_channel()?;
    let (reply, rx) = sync_channel(1);
    tx.send(NewsCommand::Search {
        kind,
        num,
        keywords,
        reply,
    })
    .map_err(|_| "资讯线程已退出".to_owned())?;
    rx.recv_timeout(REQUEST_TIMEOUT)
        .map_err(|_| "等待资讯服务器搜索响应超时".to_owned())?
}

fn worker_loop(shared: Arc<Mutex<NewsStatus>>, rx: Receiver<NewsCommand>) {
    let install_dir = super::live::default_install_dir();
    let endpoints = news_endpoints();
    if endpoints.is_empty() {
        set_phase(&shared, NewsPhase::Failed, "NewsServer.ini 中没有可用节点");
        return;
    }

    let saved = super::autologin::load_saved_login(&install_dir);
    let (account, password) = match saved.as_ref() {
        Some(login) => (login.account().to_owned(), login.password().to_owned()),
        None => (String::new(), String::new()),
    };
    drop(saved);

    let mut endpoint_index = 0usize;
    let mut stream: Option<(TcpStream, SocketAddr)> = None;
    while endpoint_index < endpoints.len() {
        let (name, addr) = &endpoints[endpoint_index];
        {
            let mut guard = shared_lock(&shared);
            guard.endpoint = format!("{name} {addr}");
            guard.message = format!("正在连接资讯服务器 {name} {addr}");
        }
        match TcpStream::connect_timeout(addr, CONNECT_TIMEOUT) {
            Ok(connected) => {
                stream = Some((connected, *addr));
                break;
            }
            Err(_) => endpoint_index += 1,
        }
    }
    let Some((mut stream, mut addr)) = stream else {
        set_phase(&shared, NewsPhase::Failed, "所有资讯服务器连接失败");
        return;
    };
    let _ = stream.set_nodelay(true);
    let _ = stream.set_read_timeout(Some(READ_TIMEOUT));
    let local_ip = stream.local_addr().ok().map(|addr| addr.ip());
    let machine = collect_machine(local_ip, &install_dir);
    let login = match build_news_login_request(&account, &password, &machine) {
        Ok(bytes) => bytes,
        Err(error) => {
            set_phase(&shared, NewsPhase::Failed, format!("资讯登录帧: {error}"));
            return;
        }
    };
    if stream.write_all(&login).is_err() {
        set_phase(&shared, NewsPhase::Failed, "发送资讯登录帧失败");
        return;
    }
    set_phase(&shared, NewsPhase::LoggingIn, "已发送资讯登录请求");

    let mut buffer: Vec<u8> = Vec::new();
    let mut authenticated = false;
    let mut heartbeat_due = Instant::now() + HEARTBEAT_INTERVAL;
    let mut next_seq: u16 = 1;
    let mut pending: HashMap<u16, (u16, PendingReply, Instant)> = HashMap::new();
    let mut partial: HashMap<u16, (u16, u16, Vec<Option<Vec<u8>>>, usize)> = HashMap::new();
    let mut search_parts: HashMap<u16, Vec<Option<Vec<u8>>>> = HashMap::new();
    let mut calendar = super::calendar::Calendar::new(super::calendar::NEWS);
    let mut chunk = [0u8; 8192];

    loop {
        // Commands
        loop {
            match rx.try_recv() {
                Ok(NewsCommand::Shutdown) => {
                    set_phase(&shared, NewsPhase::Disconnected, "资讯连接已断开");
                    return;
                }
                Ok(NewsCommand::List {
                    class_id,
                    news_type,
                    start,
                    num,
                    reply,
                }) => {
                    if !authenticated {
                        let _ = reply.send(Err("资讯尚未登录".into()));
                        continue;
                    }
                    let seq = next_seq;
                    next_seq = if next_seq == u16::MAX { 1 } else { next_seq + 1 };
                    let payload = encode_list_apply(class_id, news_type, start, num);
                    let frame = wrap_extended(seq, MSG_NEWS_LIST, 0, &payload);
                    if stream.write_all(&frame).is_err() {
                        let _ = reply.send(Err("发送资讯列表请求失败".into()));
                        continue;
                    }
                    pending.insert(
                        seq,
                        (MSG_NEWS_LIST, PendingReply::List(reply), Instant::now()),
                    );
                }
                Ok(NewsCommand::Search {
                    kind,
                    num,
                    keywords,
                    reply,
                }) => {
                    if !authenticated {
                        let _ = reply.send(Err("资讯尚未登录".into()));
                        continue;
                    }
                    let seq = next_seq;
                    next_seq = if next_seq == u16::MAX { 1 } else { next_seq + 1 };
                    let frame = build_search_request(seq, kind, num, &keywords);
                    if stream.write_all(&frame).is_err() {
                        let _ = reply.send(Err("发送资讯搜索请求失败".into()));
                        continue;
                    }
                    pending.insert(seq, (0, PendingReply::List(reply), Instant::now()));
                }
                Ok(NewsCommand::Raw {
                    msg_type,
                    subtype,
                    payload,
                    reply,
                }) => {
                    if !authenticated {
                        let _ = reply.send(Err("资讯尚未登录".into()));
                        continue;
                    }
                    let seq = next_seq;
                    next_seq = if next_seq == u16::MAX { 1 } else { next_seq + 1 };
                    let frame = wrap_extended(seq, msg_type, subtype, &payload);
                    if stream.write_all(&frame).is_err() {
                        let _ = reply.send(Err("发送资讯请求失败".into()));
                        continue;
                    }
                    pending.insert(seq, (msg_type, PendingReply::Raw(reply), Instant::now()));
                }
                Ok(NewsCommand::Calendar(request)) => {
                    if !authenticated {
                        let _ = request.reply.send(Err("资讯尚未登录".into()));
                        continue;
                    }
                    calendar.send(request, |frame| {
                        stream.write_all(frame).map_err(|_| "发送资讯请求失败".to_owned())
                    });
                }
                Ok(NewsCommand::Article { news_id, reply }) => {
                    if !authenticated {
                        let _ = reply.send(Err("资讯尚未登录".into()));
                        continue;
                    }
                    let seq = next_seq;
                    next_seq = if next_seq == u16::MAX { 1 } else { next_seq + 1 };
                    let payload = encode_info_apply(&news_id);
                    let frame = wrap_extended(seq, MSG_NEWS_INFO, 0, &payload);
                    if stream.write_all(&frame).is_err() {
                        let _ = reply.send(Err("发送资讯正文请求失败".into()));
                        continue;
                    }
                    pending.insert(
                        seq,
                        (
                            MSG_NEWS_INFO,
                            PendingReply::Article { news_id, reply },
                            Instant::now(),
                        ),
                    );
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    set_phase(&shared, NewsPhase::Disconnected, "资讯线程结束");
                    return;
                }
            }
        }

        // Heartbeat after login
        if authenticated && Instant::now() >= heartbeat_due {
            if stream.write_all(&KEEPALIVE).is_err() {
                set_phase(&shared, NewsPhase::Failed, "资讯心跳发送失败");
                return;
            }
            heartbeat_due = Instant::now() + HEARTBEAT_INTERVAL;
        }

        // Read available bytes
        match stream.read(&mut chunk) {
            Ok(0) => {
                set_phase(&shared, NewsPhase::Failed, "资讯服务器关闭连接");
                return;
            }
            Ok(n) => buffer.extend_from_slice(&chunk[..n]),
            Err(error) if matches!(error.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => {}
            Err(error) => {
                set_phase(
                    &shared,
                    NewsPhase::Failed,
                    format!("资讯连接读取失败: {error}"),
                );
                return;
            }
        }

        while let Some(frame) = split_frame(&mut buffer) {
            {
                let mut guard = shared_lock(&shared);
                guard.frames_received += 1;
            }
            if frame.len() >= 2 && frame[0] == 0x3a && frame[1] == 0xe6 {
                if let Some((status, text)) = parse_login_reply(&frame) {
                    if status == 0 {
                        authenticated = true;
                        set_phase(&shared, NewsPhase::Authenticated, "资讯登录成功");
                        log_line(Level::Info, "news login accepted");
                    } else {
                        let message = if text.is_empty() {
                            format!("资讯登录被拒绝 (status={status})")
                        } else {
                            format!("资讯登录被拒绝: {text}")
                        };
                        log_line(Level::Warn, message.clone());
                        let mut switched = false;
                        endpoint_index += 1;
                        while endpoint_index < endpoints.len() {
                            let (name, next) = &endpoints[endpoint_index];
                            {
                                let mut guard = shared_lock(&shared);
                                guard.endpoint = format!("{name} {next}");
                                guard.message = format!("登录被拒绝，改连资讯服务器 {name} {next}");
                            }
                            set_phase(&shared, NewsPhase::Connecting, format!("改连资讯服务器 {name} {next}"));
                            match TcpStream::connect_timeout(next, CONNECT_TIMEOUT) {
                                Ok(mut connected) => {
                                    let _ = connected.set_nodelay(true);
                                    let _ = connected.set_read_timeout(Some(READ_TIMEOUT));
                                    let local_ip = connected.local_addr().ok().map(|addr| addr.ip());
                                    let machine = collect_machine(local_ip, &install_dir);
                                    match build_news_login_request(&account, &password, &machine) {
                                        Ok(login) if connected.write_all(&login).is_ok() => {
                                            stream = connected;
                                            addr = *next;
                                            buffer.clear();
                                            set_phase(&shared, NewsPhase::LoggingIn, "已发送资讯登录请求");
                                            switched = true;
                                            break;
                                        }
                                        Ok(_) => endpoint_index += 1,
                                        Err(error) => {
                                            set_phase(&shared, NewsPhase::Failed, format!("资讯登录帧: {error}"));
                                            return;
                                        }
                                    }
                                }
                                Err(_) => endpoint_index += 1,
                            }
                        }
                        if switched {
                            continue;
                        }
                        set_phase(&shared, NewsPhase::Rejected, message);
                        return;
                    }
                }
                continue;
            }
            if frame.len() >= 4 && frame[0] == 0x3a && frame[1] == 0x57 {
                // Server keepalive; ignore.
                continue;
            }
            if calendar.receive(&frame) {
                continue;
            }
            if let Some((seq, total, index, records)) = search_reply_part(&frame) {
                if !pending.contains_key(&seq) {
                    continue;
                }
                let parts = search_parts.entry(seq).or_insert_with(|| vec![None; total]);
                if let Some(slot) = parts.get_mut(index) {
                    *slot = Some(records.to_vec());
                }
                if parts.iter().all(Option::is_some) {
                    let parts = search_parts.remove(&seq).unwrap_or_default();
                    let items = parts
                        .into_iter()
                        .flatten()
                        .flat_map(|records| parse_news_records(&records))
                        .collect();
                    if let Some((_, PendingReply::List(reply), _)) = pending.remove(&seq) {
                        let _ = reply.send(Ok(items));
                    }
                }
                continue;
            }
            if frame.len() >= 8 && frame[0] == 0x3a && frame[1] == 0xa5 {
                let items = parse_news_records(&frame[4..]);
                {
                    let mut guard = shared_lock(&shared);
                    for item in &items {
                        let class_id = item.kind as u16;
                        if !guard.push_classes.contains(&class_id) {
                            guard.push_classes.push(class_id);
                        }
                    }
                    guard.push_recent(format!("push {} titles", items.len()));
                }
                store_pushed(items);
                continue;
            }
            if frame.len() >= 0x20 && frame[0] == 0xf9 && frame[1] == 0x5d {
                let seq = u16::from_le_bytes([frame[2], frame[3]]);
                let msg_type = u16::from_le_bytes([frame[4], frame[5]]);
                let chunk_total = u16::from_le_bytes([frame[12], frame[13]]) as usize;
                let chunk_index = u16::from_le_bytes([frame[14], frame[15]]) as usize;
                let payload = &frame[0x20..];
                {
                    let mut guard = shared_lock(&shared);
                    guard.push_recent(format!(
                        "ext type=0x{msg_type:04x} seq={seq} chunk={chunk_index}/{chunk_total} len={}",
                        payload.len()
                    ));
                }
                let entry = partial
                    .entry(seq)
                    .or_insert_with(|| (msg_type, chunk_total.max(1) as u16, vec![None; chunk_total.max(1)], 0));
                if chunk_index < entry.2.len() {
                    if entry.2[chunk_index].is_none() {
                        entry.2[chunk_index] = Some(payload.to_vec());
                        entry.3 += 1;
                    }
                }
                if entry.3 < entry.2.len() {
                    continue;
                }
                let (msg_type, _, chunks, _) = partial.remove(&seq).unwrap();
                let mut full = Vec::new();
                for piece in chunks.into_iter().flatten() {
                    full.extend_from_slice(&piece);
                }
                if let Some((expected, reply, _)) = pending.remove(&seq) {
                    // Replies set the 0x4000 response flag (`0x1002` → `0x5002`).
                    let matches_expected =
                        msg_type == expected || msg_type == (expected | 0x4000);
                    match reply {
                        PendingReply::List(reply) => {
                            if matches_expected {
                                let _ = reply.send(Ok(parse_list_reply(&full)));
                            } else {
                                let _ = reply.send(Err(format!(
                                    "资讯列表响应类型不符: 0x{msg_type:04x}"
                                )));
                            }
                        }
                        PendingReply::Raw(reply) => {
                            let _ = reply.send(if matches_expected {
                                Ok(full)
                            } else {
                                Err(format!("资讯响应类型不符: 0x{msg_type:04x}"))
                            });
                        }
                        PendingReply::Article { news_id, reply } => {
                            if matches_expected {
                                let _ = reply.send(Ok(parse_info_reply(&full, &news_id)));
                            } else {
                                let _ = reply.send(Err(format!(
                                    "资讯正文响应类型不符: 0x{msg_type:04x}"
                                )));
                            }
                        }
                    }
                }
                continue;
            }
            {
                let mut guard = shared_lock(&shared);
                guard.push_recent(format!("frame type=0x{:02x} len={}", frame.get(1).copied().unwrap_or(0), frame.len()));
            }
        }

        // Drop expired pending requests so their receivers time out.
        let now = Instant::now();
        pending.retain(|_, (_, _, started)| now.duration_since(*started) < REQUEST_TIMEOUT);
        search_parts.retain(|seq, _| pending.contains_key(seq));
        let _ = addr;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(quantfalcon_private_login)]
    include!("../../private/news_login_test1.rs");

    #[test]
    fn login_reply_status_and_text_offsets() {
        let mut frame = vec![0u8; 2310];
        frame[0] = 0x3a;
        frame[1] = 0xe6;
        frame[2] = 0x02;
        frame[3] = 0x09;
        frame[5] = 0x41;
        frame[NEWS_LOGIN_RESPONSE_STATUS_OFFSET] = 1;
        let text = encoding_rs::GBK.encode("登录失败").0;
        frame[NEWS_LOGIN_RESPONSE_TEXT_OFFSET..NEWS_LOGIN_RESPONSE_TEXT_OFFSET + text.len()]
            .copy_from_slice(&text);
        let (status, text) = parse_login_reply(&frame).unwrap();
        assert_eq!(status, 1);
        assert_eq!(text, "登录失败");
        frame[NEWS_LOGIN_RESPONSE_STATUS_OFFSET] = 0;
        assert_eq!(parse_login_reply(&frame).unwrap().0, 0);
    }

    #[test]
    fn builds_list_and_article_apply_payloads() {
        let list = encode_list_apply(116, 1, 1, 20);
        // field1=1 -> 08 01, field2=20 -> 10 14, field5=116 -> 2a 74, field6=1 -> 30 01
        assert_eq!(list, vec![0x08, 0x01, 0x10, 0x14, 0x28, 0x74, 0x30, 0x01]);
        let info = encode_info_apply("20261224A00315");
        assert_eq!(info[0], 0x0a);
        assert_eq!(info[1], 14);
        assert_eq!(&info[2..16], b"20261224A00315");
        assert_eq!(&info[16..], &[0x28, 0x01]);
    }

    #[test]
    fn search_request_and_records_match_the_captured_layout() {
        let frame = build_search_request(2, 1, 100, &["镍".into(), "沪镍".into()]);
        let text = encoding_rs::GBK.encode("镍;沪镍;\0").0.into_owned();
        assert_eq!(&frame[..6], &[0x3a, 0x6c, 0xac, 0x02, 0x00, 0xbf]);
        assert_eq!(u16::from_le_bytes([frame[6], frame[7]]) as usize, frame.len() - 8);
        assert_eq!(&frame[8..12], &[2, 0, 1, 0]);
        assert_eq!(frame[0x28], 100);
        assert_eq!(frame[0x2c] as usize, text.len());
        assert_eq!(&frame[0x30..], &text[..]);

        let mut row = vec![0u8; NEWS_RECORD_LEN];
        row[0] = 124;
        row[1] = 2;
        let title = encoding_rs::GBK.encode("[市场统计]基差报告").0.into_owned();
        row[3..3 + title.len()].copy_from_slice(&title);
        row[113..117].copy_from_slice(&1_798_189_294u32.to_le_bytes());
        row[117..131].copy_from_slice(b"20261225000463");
        let items = parse_news_records(&row);
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].title, "[市场统计]基差报告");
        assert_eq!((items[0].kind, items[0].colour), (124, 2));
        assert_eq!(items[0].time, 1_798_189_294);
        assert_eq!(items[0].id, "20261225000463");

        store_pushed(items);
        assert_eq!(pushed(124)[0].id, "20261225000463");
        assert!(pushed(125).is_empty());
        assert!(!pushed(0).is_empty());

        let mut reply = vec![0u8; 0x28];
        reply[..2].copy_from_slice(&[0x3a, 0x6c]);
        reply[8] = 2;
        reply[0x0e] = 2;
        reply[0x10] = 1;
        reply.extend_from_slice(&row);
        let (seq, total, index, records) = search_reply_part(&reply).unwrap();
        assert_eq!((seq, total, index, records.len()), (2, 2, 1, NEWS_RECORD_LEN));
    }

    #[test]
    fn parses_list_reply_items() {
        let mut basic = Vec::new();
        pb_varint(&mut basic, 1, 1);
        pb_varint(&mut basic, 2, 3);
        pb_bytes(&mut basic, 4, "螺纹钢早报".as_bytes());
        pb_varint(&mut basic, 6, 1_700_000_000);
        pb_bytes(&mut basic, 7, b"20261224A00315");
        pb_bytes(&mut basic, 9, b"QF");
        let mut reply = Vec::new();
        pb_bytes(&mut reply, 1, &basic);
        pb_varint(&mut reply, 3, 1);
        let items = parse_list_reply(&reply);
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].id, "20261224A00315");
        assert_eq!(items[0].title, "螺纹钢早报");
        assert_eq!(items[0].time, 1_700_000_000);
        assert_eq!(items[0].kind, 1);
        assert_eq!(items[0].org, "QF");
    }

    #[test]
    fn parses_article_reply_with_title_and_body() {
        let mut basic = Vec::new();
        pb_bytes(&mut basic, 4, b"Title");
        pb_bytes(&mut basic, 7, b"20261224A00315");
        let mut cont = Vec::new();
        pb_bytes(&mut cont, 1, &basic);
        let mut reply = Vec::new();
        pb_bytes(&mut reply, 1, &cont);
        pb_bytes(&mut reply, 2, b"<p>Body</p>");
        let article = parse_info_reply(&reply, "7");
        assert_eq!(article.id, "20261224A00315");
        assert_eq!(article.title, "Title");
        assert_eq!(article.body, "<p>Body</p>");

        let mut plain = Vec::new();
        pb_bytes(&mut plain, 4, b"Title");
        pb_bytes(&mut plain, 6, b"<p>Body</p>");
        let flat = parse_info_reply(&plain, "7");
        assert_eq!(flat.id, "7");
        assert_eq!(flat.title, "Title");
        assert_eq!(flat.body, "<p>Body</p>");

        let fallback = parse_info_reply(&reply_without_field6(), "9");
        assert_eq!(fallback.id, "9");
        assert!(fallback.body.contains("Body"));
    }

    fn reply_without_field6() -> Vec<u8> {
        let mut reply = Vec::new();
        pb_bytes(&mut reply, 5, b"Body2");
        reply
    }

    #[test]
    fn splits_short_extended_and_e6_frames() {
        let mut buf = Vec::new();
        buf.extend_from_slice(&[0x3a, 0x56, 0x00, 0x00]);
        let ext = wrap_extended(7, MSG_NEWS_LIST, 0, &[1, 2, 3]);
        buf.extend_from_slice(&ext);
        buf.extend_from_slice(&[0x3a, 0x57, 0, 0]);
        let first = split_frame(&mut buf).unwrap();
        assert_eq!(first, vec![0x3a, 0x56, 0x00, 0x00]);
        let second = split_frame(&mut buf).unwrap();
        assert_eq!(second, ext);
        assert_eq!(second[0..2], [0xf9, 0x5d]);
        assert_eq!(&second[2..4], &7u16.to_le_bytes());
        assert_eq!(&second[4..6], &MSG_NEWS_LIST.to_le_bytes());
        assert_eq!(&second[8..12], &3u32.to_le_bytes());
        assert_eq!(&second[0x20..], &[1, 2, 3]);
        let third = split_frame(&mut buf).unwrap();
        assert_eq!(third, vec![0x3a, 0x57, 0, 0]);
        assert!(split_frame(&mut buf).is_none());
    }

    #[test]
    fn missing_server_lists_fall_back_to_default_nodes() {
        let news = default_endpoint("NewsServer.ini").unwrap();
        assert_eq!(news.1.port(), 8213);
        assert_eq!(news.1.ip().to_string(), "119.97.166.37");
        let option = default_endpoint("Option.ini").unwrap();
        assert_eq!(option.1.port(), 8200);
        assert_eq!(option.1.ip().to_string(), "119.97.166.37");
        assert!(default_endpoint("TASServer.ini").is_none());
        assert!(default_endpoint("wenhua.ini").is_none());
    }

    #[test]
    fn partial_extended_frame_waits_for_more_bytes() {
        let ext = wrap_extended(9, MSG_NEWS_INFO, 0, &[0xaa; 50]);
        let mut buf = ext[..40].to_vec();
        assert!(split_frame(&mut buf).is_none());
        assert_eq!(buf.len(), 40);
        buf.extend_from_slice(&ext[40..]);
        let frame = split_frame(&mut buf).unwrap();
        assert_eq!(frame.len(), ext.len());
    }

    #[test]
    #[ignore = "live server"]
    fn live_calendar() {
        start();
        for _ in 0..60 {
            if status().authenticated {
                break;
            }
            std::thread::sleep(Duration::from_millis(200));
        }
        for (method, json) in [
            ("getPreviewList", r#"{"pageType":"fxs","period":"4"}"#),
            ("getSubscribeList", crate::local_values::VALUE_USER_ID_ISALL_1_PAGETYPE_FXS),
        ] {
            let reply = request_calendar(method, json).unwrap();
            assert!(reply.contains("\"status\":true"), "{reply}");
        }
        let reports = fetch_report_list(2307, 0, 3).unwrap();
        assert!(!reports.is_empty() && reports.iter().all(|row| row.title.contains("LPR")));
        disconnect();
    }
}
