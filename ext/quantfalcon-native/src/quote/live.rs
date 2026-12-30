// SPDX-License-Identifier: GPL-3.0-only

use super::consumption::{self, ParsedFrame8000};
use super::fingerprint::{MachineFingerprint, collect as collect_machine};
use super::packet47::{self, VisibleQuoteKey};
use super::reassembly::{FramePacket, PacketReassembler};
use super::request::build_login_request;
use crate::code_table;
use crate::log::{self, Level};
use std::collections::{BTreeMap, HashSet};
use std::io::{ErrorKind, Read, Write};
use std::net::{IpAddr, SocketAddr, TcpStream};
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

pub const BOARD_SUBSCRIBE_LIMIT: usize = 200;
pub const HEARTBEAT: [u8; 8] = [0x3a, 0x6c, 0xb9, 0x02, 0x00, 0xbf, 0x00, 0x00];
const HEARTBEAT_INTERVAL: Duration = Duration::from_millis(1000);
const READ_TIMEOUT: Duration = Duration::from_millis(30);
const CONNECT_TIMEOUT: Duration = Duration::from_secs(3);
const LOGIN_WAIT: Duration = Duration::from_secs(8);
const LOGIN_WAIT_SILENT: Duration = Duration::from_millis(2500);
const CHANNEL1_RECOVER_LIMIT: u8 = 8;
/// Index of the option server connection, next to quote channels 0 and 1.
const OPTION_CHANNEL: u8 = 2;
/// Index of the TAS server connection (`TASServer.ini`, port 8211, channel key 4).
const TAS_CHANNEL: u8 = 4;
const OPTION_CONNECT_TIMEOUT: Duration = Duration::from_millis(800);
const OPTION_RETRY: Duration = Duration::from_secs(10);
const LOOPBACK_POLL: Duration = Duration::from_millis(10);
/// Node chosen in 优选行情服务器. The outer `None` means the saved choice was not read yet.
static CHOSEN_ENDPOINT: Mutex<Option<Option<SocketAddr>>> = Mutex::new(None);
static LAST_GOOD_ENDPOINT: Mutex<Option<SocketAddr>> = Mutex::new(None);
const LOGIN_RESPONSE_LEN: usize = 3846;
const LOGIN_STATUS_OFFSET: usize = 0xc65;
const LOGIN_TEXT_OFFSET: usize = 0xc69;
const LOGIN_RANDOM_OFFSET: usize = 0xe72;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LivePhase {
    Disconnected,
    Connecting,
    AwaitingLogin,
    LoggingIn,
    Authenticated,
    Rejected,
    Failed,
}

impl LivePhase {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Disconnected => "Disconnected",
            Self::Connecting => "Connecting",
            Self::AwaitingLogin => "AwaitingLogin",
            Self::LoggingIn => "LoggingIn",
            Self::Authenticated => "Authenticated",
            Self::Rejected => "Rejected",
            Self::Failed => "Failed",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct LiveQuote {
    pub symbol: String,
    pub market: u8,
    pub name_id: u16,
    pub last: Option<f64>,
    pub bid: Option<f64>,
    pub ask: Option<f64>,
    pub open: Option<f64>,
    pub high: Option<f64>,
    pub low: Option<f64>,
    pub volume: Option<f64>,
    pub open_interest: Option<f64>,
    pub bid_volume: Option<f64>,
    pub ask_volume: Option<f64>,
    pub settlement: Option<f64>,
    pub previous_settlement: Option<f64>,
    pub previous_close: Option<f64>,
    pub average_price: Option<f64>,
    pub outer_volume: Option<f64>,
    pub inner_volume: Option<f64>,
    pub today_delta_opi: Option<f64>,
    pub delta_volume: Option<f64>,
    pub delta_opi: Option<f64>,
    /// Week base selected by `DeltaMethod.ini`. Mode 0/1/2 reads five-byte `0x76`/`0x77`/`0x78`.
    pub week_base: Option<f64>,
    /// Month base selected by `DeltaMethod.ini`. Mode 0/1/2 reads five-byte `0x80`/`0x81`/`0x82`.
    pub month_base: Option<f64>,
    pub speed: Option<f64>,
    pub deposited: Option<f64>,
    pub fund_flow: Option<f64>,
    pub rise_limit: Option<f64>,
    pub fall_limit: Option<f64>,
    pub delta2: Option<f64>,
    pub direction: Option<u8>,
    pub kaiping_ready: bool,
    /// `0x8000` 5-byte record values keyed by record type byte. Names stay UNKNOWN.
    pub dynamic: BTreeMap<u8, f32>,
    /// `0x4c` 买二价.
    pub bid2: Option<f64>,
    /// `0x4d` 买二量.
    pub bid2_volume: Option<f64>,
    /// `0x5a` 卖二价.
    pub ask2: Option<f64>,
    /// `0x5b` 卖二量.
    pub ask2_volume: Option<f64>,
    pub total_bid_price: Option<f64>,
    /// `0x55` 总买量.
    pub total_bid_volume: Option<f64>,
    pub total_ask_price: Option<f64>,
    /// `0x63` 总卖量.
    pub total_ask_volume: Option<f64>,
    /// `0x8000` five-level slots keyed by record type byte `0xc8..=0xdd`.
    pub five_level: BTreeMap<u8, f32>,
    /// `0x8000` six-byte `0x42`/`0x43` records: field id → f32 value.
    pub extended: BTreeMap<u16, f32>,
    pub time_unix: Option<i64>,
    pub updated_ms: u128,
}

pub const BOOK_BID_TYPES: [(u8, u8); 4] = [(0x0a, 0x0b), (0x0e, 0x0f), (0x4a, 0x4b), (0x4c, 0x4d)];
pub const BOOK_ASK_TYPES: [(u8, u8); 4] = [(0x0c, 0x0d), (0x10, 0x11), (0x58, 0x59), (0x5a, 0x5b)];

/// `0x8000` five-level bid price/volume type-byte pairs, 买一..买五.
pub const FIVE_LEVEL_BID_TYPES: [(u8, u8); 5] = [
    (0xc8, 0xc9),
    (0xca, 0xcb),
    (0xcc, 0xcd),
    (0xce, 0xcf),
    (0xd0, 0xd1),
];
/// `0x8000` five-level ask price/volume type-byte pairs, 卖一..卖五.
pub const FIVE_LEVEL_ASK_TYPES: [(u8, u8); 5] = [
    (0xd2, 0xd3),
    (0xd4, 0xd5),
    (0xd6, 0xd7),
    (0xd8, 0xd9),
    (0xda, 0xdb),
];

impl LiveQuote {
    pub(super) fn new(symbol: String, market: u8, name_id: u16) -> Self {
        Self {
            symbol,
            market,
            name_id,
            last: None,
            bid: None,
            ask: None,
            open: None,
            high: None,
            low: None,
            volume: None,
            open_interest: None,
            bid_volume: None,
            ask_volume: None,
            settlement: None,
            previous_settlement: None,
            previous_close: None,
            average_price: None,
            outer_volume: None,
            inner_volume: None,
            today_delta_opi: None,
            delta_volume: None,
            delta_opi: None,
            week_base: None,
            month_base: None,
            speed: None,
            deposited: None,
            fund_flow: None,
            rise_limit: None,
            fall_limit: None,
            delta2: None,
            direction: None,
            kaiping_ready: false,
            dynamic: BTreeMap::new(),
            bid2: None,
            bid2_volume: None,
            ask2: None,
            ask2_volume: None,
            total_bid_price: None,
            total_bid_volume: None,
            total_ask_price: None,
            total_ask_volume: None,
            five_level: BTreeMap::new(),
            extended: BTreeMap::new(),
            time_unix: None,
            updated_ms: now_ms(),
        }
    }

    pub fn five_level_bids(&self) -> [(Option<f64>, Option<f64>); 5] {
        self.with_book_types(
            five_level_levels(&self.five_level, FIVE_LEVEL_BID_TYPES),
            BOOK_BID_TYPES,
        )
    }

    pub fn five_level_asks(&self) -> [(Option<f64>, Option<f64>); 5] {
        self.with_book_types(
            five_level_levels(&self.five_level, FIVE_LEVEL_ASK_TYPES),
            BOOK_ASK_TYPES,
        )
    }

    fn with_book_types(
        &self,
        mut levels: [(Option<f64>, Option<f64>); 5],
        types: [(u8, u8); 4],
    ) -> [(Option<f64>, Option<f64>); 5] {
        let read = |type_byte: u8| self.dynamic.get(&type_byte).copied().and_then(finite);
        for (level, (price_type, volume_type)) in levels[1..].iter_mut().zip(types) {
            level.0 = level.0.or_else(|| read(price_type));
            level.1 = level.1.or_else(|| read(volume_type));
        }
        levels
    }

    pub(super) fn note_last(&mut self, next: Option<f64>) {
        let Some(next) = next else {
            return;
        };
        let previous = self.last.unwrap_or(0.0);
        self.delta2 = Some(if previous == 0.0 { 0.0 } else { next - previous });
        self.last = Some(next);
    }

    pub(super) fn refresh_direction(&mut self) {
        let Some(last) = self.last else {
            return;
        };
        self.direction = Some(super::kaiping::direction_flag(
            last as f32,
            self.bid.unwrap_or(0.0) as f32,
            self.ask.unwrap_or(0.0) as f32,
            self.rise_limit.unwrap_or(0.0) as f32,
            self.fall_limit.unwrap_or(0.0) as f32,
            self.delta2.unwrap_or(0.0) as f32,
        ));
    }

    pub fn refresh_period_bases(&mut self) {
        let mode = delta_method(self.market);
        self.week_base = self
            .dynamic
            .get(&(0x76 + mode))
            .copied()
            .and_then(finite);
        self.month_base = self
            .dynamic
            .get(&(0x80 + mode))
            .copied()
            .and_then(finite);
    }

    pub fn kaiping_text(&self) -> Option<&'static str> {
        super::kaiping::dynamic_text(
            self.market,
            self.last,
            self.bid,
            self.ask,
            self.volume,
            self.open_interest,
            self.delta_volume,
            self.delta_opi,
            self.rise_limit,
            self.fall_limit,
            self.delta2,
            if self.kaiping_ready {
                self.direction
            } else {
                Some(2)
            },
        )
    }
}

fn five_level_levels(
    slots: &BTreeMap<u8, f32>,
    types: [(u8, u8); 5],
) -> [(Option<f64>, Option<f64>); 5] {
    types.map(|(price_type, volume_type)| {
        (
            slots.get(&price_type).copied().and_then(finite),
            slots.get(&volume_type).copied().and_then(finite),
        )
    })
}

#[derive(Debug, Clone, PartialEq)]
pub struct SubscriptionRow {
    pub symbol: String,
    pub market: u8,
    pub name_id: u16,
    pub state: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct LiveStatus {
    pub phase: LivePhase,
    pub message: String,
    pub transport_connected: bool,
    pub authenticated: bool,
    pub latency_ms: Option<u64>,
    pub frames_received: u64,
    pub quote_frames: u64,
    pub last_frame: String,
    pub recent: Vec<String>,
    pub subscriptions: Vec<SubscriptionRow>,
    pub quotes: BTreeMap<String, LiveQuote>,
    pub(crate) endpoint: Option<SocketAddr>,
    pub kline_seq: u64,
    pub kline_done: bool,
    pub kline_message: String,
    pub kline_bars: Vec<crate::kline::Bar>,
    pub kline_ticks: Vec<crate::market::kline_network::TickRecord>,
    pub kline_timeshare: Vec<LiveTimesharePoint>,
    pub kline_trade_date: String,
    pub kline_previous_settlement: f64,
    pub(crate) kline_trace: Vec<String>,
    /// TAS 服务器（8211）连接：`""` 未连接、`LoggingIn`、`Authenticated`、`Rejected`、`Disconnected`.
    pub tas_phase: String,
    pub tas_endpoint: Option<SocketAddr>,
    pub tas_message: String,
    /// Keepalive replies (`3a 57 00 00`) received on the TAS link.
    pub tas_keepalives: u64,
    /// Login states of quote channel 0, quote channel 1 and the option channel.
    pub(crate) startup_channels: [&'static str; 3],
}

/// One timeshare point decoded from a live `0x423e` record.
#[derive(Debug, Clone, PartialEq)]
pub struct LiveTimesharePoint {
    pub time_unix: i64,
    pub price: f64,
    pub average: f64,
    pub volume: f64,
    pub open_interest: f64,
    pub flag: u8,
}

impl Default for LiveStatus {
    fn default() -> Self {
        Self {
            phase: LivePhase::Disconnected,
            message: String::new(),
            transport_connected: false,
            authenticated: false,
            latency_ms: None,
            frames_received: 0,
            quote_frames: 0,
            last_frame: String::new(),
            recent: Vec::new(),
            subscriptions: Vec::new(),
            quotes: BTreeMap::new(),
            endpoint: None,
            kline_seq: 0,
            kline_done: false,
            kline_message: String::new(),
            kline_bars: Vec::new(),
            kline_ticks: Vec::new(),
            kline_timeshare: Vec::new(),
            kline_trade_date: String::new(),
            kline_previous_settlement: 0.0,
            kline_trace: Vec::new(),
            tas_phase: String::new(),
            tas_endpoint: None,
            tas_message: String::new(),
            tas_keepalives: 0,
            startup_channels: ["pending"; 3],
        }
    }
}

impl LiveStatus {
    fn push_recent(&mut self, line: String) {
        self.last_frame = line.clone();
        self.recent.push(line);
        if self.recent.len() > 12 {
            self.recent.remove(0);
        }
    }
}

enum Command {
    Connect,
    Login { account: String, password: String },
    Subscribe { symbol: String },
    ReplaceBoard { symbols: Vec<String> },
    Unsubscribe { symbol: String },
    RequestKline {
        symbol: String,
        period: String,
        seq: u64,
        before_unix: Option<i32>,
        count: i32,
    },
    RequestTimeshare { symbol: String, trade_date: String, seq: u64 },
    Calendar(super::calendar::Request),
    Disconnect,
}

pub struct LiveSession {
    shared: Arc<Mutex<LiveStatus>>,
    tx: Sender<Command>,
    worker: Option<JoinHandle<()>>,
}

/// Cloneable history handle. Waiting for a K-line reply does not need the session worker.
#[derive(Clone)]
pub struct LiveHandle {
    shared: Arc<Mutex<LiveStatus>>,
    tx: Sender<Command>,
}

impl LiveSession {
    pub fn new() -> Self {
        let shared = Arc::new(Mutex::new(LiveStatus::default()));
        let (tx, rx) = mpsc::channel();
        let worker = {
            let shared = Arc::clone(&shared);
            thread::Builder::new()
                .name("quantfalcon-quote-live".into())
                .spawn(move || worker_loop(shared, rx))
                .ok()
        };
        Self {
            shared,
            tx,
            worker,
        }
    }

    pub fn status(&self) -> LiveStatus {
        self.shared
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .clone()
    }

    pub(crate) fn startup_snapshot(&self) -> crate::startup::QuoteSnapshot {
        let status = self.shared.lock().unwrap_or_else(|e| e.into_inner());
        crate::startup::QuoteSnapshot {
            phase: status.phase,
            channels: status.startup_channels,
            tas_phase: status.tas_phase.clone(),
            loopback: status.endpoint.is_some_and(|addr| addr.ip().is_loopback()),
        }
    }

    pub fn quote(&self, symbol: &str) -> Option<LiveQuote> {
        let shared = self.shared.lock().unwrap_or_else(|e| e.into_inner());
        if !shared.authenticated {
            return None;
        }
        shared
            .quotes
            .get(&symbol.trim().to_ascii_uppercase())
            .cloned()
    }

    pub fn connect(&self, endpoint: SocketAddr) {
        {
            let mut shared = self.shared.lock().unwrap_or_else(|e| e.into_inner());
            shared.phase = LivePhase::Connecting;
            shared.message.clear();
            shared.endpoint = Some(endpoint);
        }
        let _ = self.tx.send(Command::Connect);
    }

    pub fn login(&self, account: &str, password: &str) -> Result<(), String> {
        if account.trim().is_empty() || password.is_empty() {
            return Err("请输入行情账号和密码".into());
        }
        self.tx
            .send(Command::Login {
                account: account.to_owned(),
                password: password.to_owned(),
            })
            .map_err(|_| "行情通道线程已退出".to_owned())
    }

    pub fn subscribe(&self, symbol: &str) -> Result<(), String> {
        self.tx
            .send(Command::Subscribe {
                symbol: symbol.to_owned(),
            })
            .map_err(|_| "行情通道线程已退出".to_owned())
    }

    pub fn replace_board(&self, symbols: Vec<String>) -> Result<(), String> {
        self.tx
            .send(Command::ReplaceBoard { symbols })
            .map_err(|_| "行情通道线程已退出".to_owned())
    }

    pub fn unsubscribe(&self, symbol: &str) -> Result<(), String> {
        self.tx
            .send(Command::Unsubscribe {
                symbol: symbol.to_owned(),
            })
            .map_err(|_| "行情通道线程已退出".to_owned())
    }

    pub fn handle(&self) -> LiveHandle {
        LiveHandle {
            shared: Arc::clone(&self.shared),
            tx: self.tx.clone(),
        }
    }

    pub fn request_klines(&self, symbol: &str, period: &str) -> Result<LiveStatus, String> {
        self.handle().request_klines(symbol, period)
    }

    pub fn request_older_klines(
        &self,
        symbol: &str,
        period: &str,
        before_unix: i32,
        loaded_count: i32,
    ) -> Result<LiveStatus, String> {
        self.handle()
            .request_older_klines(symbol, period, before_unix, loaded_count)
    }

    pub fn request_timeshare(&self, symbol: &str, trade_date: &str) -> Result<LiveStatus, String> {
        self.handle().request_timeshare(symbol, trade_date)
    }

}

impl LiveHandle {
    pub fn status(&self) -> LiveStatus {
        self.shared
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .clone()
    }

    pub fn request_klines(&self, symbol: &str, period: &str) -> Result<LiveStatus, String> {
        self.request_klines_window(symbol, period, None, 0)
    }

    pub fn request_older_klines(
        &self,
        symbol: &str,
        period: &str,
        before_unix: i32,
        loaded_count: i32,
    ) -> Result<LiveStatus, String> {
        self.request_klines_window(symbol, period, Some(before_unix), loaded_count)
    }

    fn request_klines_window(
        &self,
        symbol: &str,
        period: &str,
        before_unix: Option<i32>,
        loaded_count: i32,
    ) -> Result<LiveStatus, String> {
        self.begin_history_wait()?;
        let seq = self.status().kline_seq;
        self.tx
            .send(Command::RequestKline {
                symbol: symbol.to_owned(),
                period: period.to_owned(),
                seq,
                before_unix,
                count: loaded_count,
            })
            .map_err(|_| "行情通道线程已退出".to_owned())?;
        self.wait_history(seq)
    }

    pub fn request_timeshare(&self, symbol: &str, trade_date: &str) -> Result<LiveStatus, String> {
        self.begin_history_wait()?;
        let seq = self.status().kline_seq;
        self.tx
            .send(Command::RequestTimeshare {
                symbol: symbol.to_owned(),
                trade_date: trade_date.to_owned(),
                seq,
            })
            .map_err(|_| "行情通道线程已退出".to_owned())?;
        self.wait_history(seq)
    }

    /// One request of the economic calendar page; the answer is JSON text.
    pub fn request_calendar(&self, method: &str, json: &str) -> Result<String, String> {
        if !self.status().authenticated {
            return Err("行情尚未登录".into());
        }
        let (reply, rx) = mpsc::sync_channel(1);
        self.tx
            .send(Command::Calendar(super::calendar::Request {
                method: method.to_owned(),
                json: json.to_owned(),
                reply,
            }))
            .map_err(|_| "行情通道线程已退出".to_owned())?;
        rx.recv_timeout(super::calendar::TIMEOUT)
            .map_err(|_| "等待行情服务器响应超时".to_owned())?
    }

    fn begin_history_wait(&self) -> Result<(), String> {
        let mut shared = self.shared.lock().unwrap_or_else(|e| e.into_inner());
        shared.kline_seq = shared.kline_seq.saturating_add(1);
        shared.kline_done = false;
        shared.kline_message.clear();
        shared.kline_bars.clear();
        shared.kline_ticks.clear();
        shared.kline_timeshare.clear();
        shared.kline_trade_date.clear();
        shared.kline_previous_settlement = 0.0;
        shared.kline_trace.clear();
        Ok(())
    }

    fn wait_history(&self, seq: u64) -> Result<LiveStatus, String> {
        let deadline = Instant::now() + Duration::from_millis(8500);
        loop {
            let status = self.status();
            if status.kline_seq == seq && status.kline_done {
                return Ok(status);
            }
            if Instant::now() >= deadline {
                let mut shared = self.shared.lock().unwrap_or_else(|e| e.into_inner());
                if shared.kline_seq == seq && !shared.kline_done {
                    shared.kline_done = true;
                    shared.kline_bars.clear();
                    shared.kline_ticks.clear();
                    shared.kline_timeshare.clear();
                    let trace = shared.kline_trace.join(" | ");
                    shared.kline_message =
                        format!("K线历史响应超时，没有可绘制的服务器记录。请求记录：{trace}");
                }
                return Ok(shared.clone());
            }
            thread::sleep(Duration::from_millis(20));
        }
    }
}

impl LiveSession {
    pub fn shutdown(&mut self) {
        let _ = self.tx.send(Command::Disconnect);
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
        let mut shared = self.shared.lock().unwrap_or_else(|e| e.into_inner());
        shared.phase = LivePhase::Disconnected;
        shared.transport_connected = false;
        shared.authenticated = false;
        shared.quotes.clear();
        shared.subscriptions.clear();
    }
}

impl Drop for LiveSession {
    fn drop(&mut self) {
        let _ = self.tx.send(Command::Disconnect);
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

pub fn delta_method(market: u8) -> u8 {
    static METHODS: std::sync::OnceLock<[u8; 256]> = std::sync::OnceLock::new();
    METHODS.get_or_init(load_delta_methods)[market as usize]
}

fn load_delta_methods() -> [u8; 256] {
    let mut modes = [0u8; 256];
    let Ok(bytes) = std::fs::read(default_install_dir().join("DeltaMethod.ini")) else {
        return modes;
    };
    let text = String::from_utf8_lossy(&bytes);
    let mut in_section = false;
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            in_section = line.eq_ignore_ascii_case("[DELTAMETHOD]");
            continue;
        }
        if !in_section || line.starts_with(';') || line.starts_with('/') {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let Some(id) = key.trim().strip_prefix("MarketID") else {
            continue;
        };
        let (Ok(market), Ok(mode)) = (id.parse::<usize>(), value.trim().parse::<u8>()) else {
            continue;
        };
        if market < modes.len() {
            modes[market] = if mode > 2 { 0 } else { mode };
        }
    }
    modes
}

pub fn default_install_dir() -> PathBuf {
    PathBuf::from(crate::local_values::path())
}

pub fn quote_endpoint_entries() -> Vec<(String, SocketAddr)> {
    if let Ok(text) = std::env::var(crate::local_values::ENV_QUOTE_ADDR) {
        if let Ok(addr) = text.parse::<SocketAddr>() {
            return vec![(crate::local_values::ENV_QUOTE_ADDR.to_owned(), addr)];
        }
    }
    let mut candidates: Vec<(String, SocketAddr)> = Vec::new();
    if let Ok(bytes) = std::fs::read(default_install_dir().join(crate::local_values::VALUE_SERVICE_INI)) {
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
                if !candidates.iter().any(|(_, existing)| *existing == addr) {
                    let name = parts[..parts.len() - 2].join(" ");
                    candidates.push((name, addr));
                }
            }
        }
    }
    if candidates.is_empty() {
        candidates.push((
            "默认节点".to_owned(),
            SocketAddr::from(([119, 97, 166, 37], 8206)),
        ));
    }
    candidates
}

pub(crate) fn option_servers_configured() -> bool {
    !option_endpoints().is_empty()
}

/// Option servers: `CEI_Addr*` of `Option.ini`.
fn option_endpoints() -> Vec<SocketAddr> {
    super::news::ini_endpoints("Option.ini").into_iter().map(|(_, addr)| addr).collect()
}

pub fn quote_endpoints() -> Vec<SocketAddr> {
    quote_endpoint_entries()
        .into_iter()
        .map(|(_, addr)| addr)
        .collect()
}

fn remember_good_endpoint(endpoint: SocketAddr) {
    *LAST_GOOD_ENDPOINT
        .lock()
        .unwrap_or_else(|error| error.into_inner()) = Some(endpoint);
}

fn endpoint_reachable(candidate: SocketAddr) -> bool {
    TcpStream::connect_timeout(&candidate, Duration::from_millis(400)).is_ok()
}

fn chosen_endpoint() -> Option<SocketAddr> {
    let mut chosen = CHOSEN_ENDPOINT.lock().unwrap_or_else(|error| error.into_inner());
    *chosen.get_or_insert_with(|| {
        crate::settings::load("quote_node").ok().and_then(|text| text.parse().ok())
    })
}

/// Selects a configured node for the next connection. An empty address returns to automatic choice.
pub fn choose_endpoint(address: &str) -> Result<(), String> {
    let next = if address.is_empty() {
        None
    } else {
        let endpoint = address.parse::<SocketAddr>().map_err(|_| "行情服务器地址无效".to_owned())?;
        if !quote_endpoints().contains(&endpoint) {
            return Err("该地址不在行情服务器列表中".into());
        }
        Some(endpoint)
    };
    crate::settings::save("quote_node", address).map_err(|error| error.to_string())?;
    *CHOSEN_ENDPOINT.lock().unwrap_or_else(|error| error.into_inner()) = Some(next);
    Ok(())
}

/// Address that accepted the latest login.
pub fn active_endpoint() -> Option<SocketAddr> {
    *LAST_GOOD_ENDPOINT.lock().unwrap_or_else(|error| error.into_inner())
}

pub fn resolve_endpoint() -> SocketAddr {
    let candidates = quote_endpoints();
    if let Some(chosen) = chosen_endpoint() {
        if candidates.contains(&chosen) && endpoint_reachable(chosen) {
            return chosen;
        }
    }
    if let Some(last) = *LAST_GOOD_ENDPOINT
        .lock()
        .unwrap_or_else(|error| error.into_inner())
    {
        if candidates.contains(&last) && endpoint_reachable(last) {
            return last;
        }
    }
    for candidate in &candidates {
        if endpoint_reachable(*candidate) {
            return *candidate;
        }
    }
    candidates[0]
}

fn now_ms() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0)
}

fn log_line(level: Level, message: impl Into<String>) {
    log::write(level, "quote.live", message);
}

struct Conn {
    stream: TcpStream,
    reassembler: PacketReassembler,
    local_ip: Option<IpAddr>,
}

/// 期权连接 (channel key 2): a server of `Option.ini`, port 8200. It logs in with
/// the frame of the news server and carries quotes and history of option markets.
struct OptionLink {
    conn: Conn,
    accepted: bool,
    started: Instant,
    heartbeat_due: Instant,
}

/// TAS 连接 (channel key 4): a server of `TASServer.ini`, port 8211. It logs in with
/// its own 296-byte `3a 6c` frame (`a7 02 00 ef`) and keeps alive with `3a 56 00 00`.
struct TasLink {
    conn: Conn,
    accepted: bool,
    started: Instant,
    heartbeat_due: Instant,
    keepalives: u64,
}

struct Session {
    endpoint: SocketAddr,
    candidates: Vec<SocketAddr>,
    candidate_index: usize,
    install_dir: PathBuf,
    shared: Arc<Mutex<LiveStatus>>,
    ch0: Option<Conn>,
    ch1: Option<Conn>,
    phase: LivePhase,
    random: u32,
    ch0_random: u32,
    ch0_accepted: bool,
    login_rx: bool,
    ch1_recoveries: u8,
    account: String,
    password: String,
    hb_due: Option<Instant>,
    login_started: Option<Instant>,
    machine: Option<MachineFingerprint>,
    next_kline_id: u32,
    pending_kline: Option<PendingKline>,
    calendar: super::calendar::Calendar,
    option: Option<OptionLink>,
    option_retry: Option<Instant>,
    option_candidate: usize,
    /// The server refused the login or ended it for another one: no more tries.
    option_refused: bool,
    tas: Option<TasLink>,
    tas_retry: Option<Instant>,
    tas_candidate: usize,
    tas_refused: bool,
}

enum PendingHistory {
    Bars(crate::market::kline_network::SegmentAssembler),
    Ticks(crate::market::kline_network::TickAssembler),
    Timeshare(crate::market::kline_network::TimeshareAssembler),
}

struct PendingKline {
    seq: u64,
    history: PendingHistory,
    started: Instant,
    reaches_live_end: bool,
}

impl Session {
    fn new(endpoint: SocketAddr, install_dir: PathBuf, shared: Arc<Mutex<LiveStatus>>) -> Self {
        let mut candidates = quote_endpoints();
        if !candidates.contains(&endpoint) {
            candidates.insert(0, endpoint);
        }
        let candidate_index = candidates
            .iter()
            .position(|candidate| *candidate == endpoint)
            .unwrap_or(0);
        Self {
            endpoint,
            candidates,
            candidate_index,
            install_dir,
            shared,
            ch0: None,
            ch1: None,
            phase: LivePhase::Disconnected,
            random: 0,
            ch0_random: 0,
            ch0_accepted: false,
            login_rx: false,
            ch1_recoveries: 0,
            account: String::new(),
            password: String::new(),
            hb_due: None,
            login_started: None,
            machine: None,
            next_kline_id: 1,
            pending_kline: None,
            calendar: super::calendar::Calendar::new(super::calendar::QUOTE),
            option: None,
            option_retry: None,
            option_candidate: 0,
            option_refused: false,
            tas: None,
            tas_retry: None,
            tas_candidate: 0,
            tas_refused: false,
        }
    }

    fn shared_mut(&self) -> std::sync::MutexGuard<'_, LiveStatus> {
        self.shared.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn publish_startup_channels(&self) {
        let main_failed = matches!(self.phase, LivePhase::Failed | LivePhase::Rejected);
        let failed = if self.phase == LivePhase::Rejected { "rejected" } else { "failed" };
        let ch0 = if self.ch0_accepted && self.ch0.is_some() {
            "authenticated"
        } else if main_failed {
            failed
        } else {
            "pending"
        };
        let ch1 = if self.phase == LivePhase::Authenticated && self.ch1.is_some() {
            "authenticated"
        } else if main_failed {
            failed
        } else {
            "pending"
        };
        let option = if let Some(link) = self.option.as_ref() {
            if link.accepted { "authenticated" } else { "pending" }
        } else if self.phase == LivePhase::Authenticated && self.endpoint.ip().is_loopback() {
            "skipped"
        } else if main_failed {
            failed
        } else {
            "pending"
        };
        let mut shared = self.shared_mut();
        shared.startup_channels = [ch0, ch1, option];
    }

    fn set_phase(&mut self, phase: LivePhase, message: impl Into<String>) {
        self.phase = phase;
        let mut shared = self.shared_mut();
        shared.phase = phase;
        let message = message.into();
        if !message.is_empty() {
            shared.message = message;
        }
        shared.authenticated = phase == LivePhase::Authenticated;
        if matches!(phase, LivePhase::Disconnected | LivePhase::Failed | LivePhase::Rejected) {
            shared.transport_connected = false;
            shared.authenticated = false;
        } else if matches!(
            phase,
            LivePhase::AwaitingLogin | LivePhase::LoggingIn | LivePhase::Authenticated
        ) {
            shared.transport_connected = true;
        }
    }

    fn fail(&mut self, message: impl Into<String>) {
        let message = message.into();
        log_line(Level::Error, message.clone());
        self.close_connections();
        self.set_phase(LivePhase::Failed, message);
    }

    fn close_connections(&mut self) {
        let option = self.option.take().map(|link| link.conn);
        let tas = self.tas.take().map(|link| link.conn);
        for conn in [self.ch0.take(), self.ch1.take(), option, tas].into_iter().flatten() {
            let _ = conn.stream.shutdown(std::net::Shutdown::Both);
        }
        self.hb_due = None;
        self.pending_kline = None;
        self.ch0_accepted = false;
        self.login_rx = false;
    }

    fn open_conn(&mut self, index: u8) -> Result<Conn, String> {
        let started = Instant::now();
        let stream = TcpStream::connect_timeout(&self.endpoint, CONNECT_TIMEOUT)
            .map_err(|error| format!("连接 {} 失败: {error}", self.endpoint))?;
        let _ = stream.set_nodelay(true);
        stream
            .set_read_timeout(Some(READ_TIMEOUT))
            .map_err(|error| format!("设置读超时失败: {error}"))?;
        stream
            .set_write_timeout(Some(Duration::from_secs(5)))
            .map_err(|error| format!("设置写超时失败: {error}"))?;
        let local_ip = stream.local_addr().ok().map(|addr| addr.ip());
        if index == 0 {
            self.shared_mut().latency_ms = Some(started.elapsed().as_millis() as u64);
        }
        log_line(
            Level::Info,
            format!(
                "channel[{index}] connected to {} from {:?}",
                self.endpoint, local_ip
            ),
        );
        Ok(Conn {
            stream,
            reassembler: PacketReassembler::new(),
            local_ip,
        })
    }

    fn ensure_machine(&mut self, local_ip: Option<IpAddr>) -> MachineFingerprint {
        let fingerprint = collect_machine(local_ip, &self.install_dir);
        self.machine = Some(fingerprint.clone());
        fingerprint
    }

    fn send(&mut self, index: u8, bytes: &[u8]) -> Result<(), String> {
        let conn = match index {
            0 => self.ch0.as_mut(),
            OPTION_CHANNEL => self.option.as_mut().filter(|link| link.accepted).map(|link| &mut link.conn),
            TAS_CHANNEL => self.tas.as_mut().filter(|link| link.accepted).map(|link| &mut link.conn),
            _ => self.ch1.as_mut(),
        }
        .ok_or_else(|| format!("channel[{index}] 未连接"))?;
        conn.stream
            .write_all(bytes)
            .map_err(|error| format!("channel[{index}] 发送失败: {error}"))?;
        Ok(())
    }

    fn start_connect(&mut self) {
        self.close_connections();
        self.set_phase(LivePhase::Connecting, "");
        match self.open_conn(0) {
            Ok(conn) => {
                self.ch0 = Some(conn);
                self.set_phase(LivePhase::AwaitingLogin, "TCP 已连接，等待输入账号密码");
            }
            Err(error) => self.fail(error),
        }
    }

    fn start_login(&mut self, account: String, password: String) {
        self.account = account;
        self.password = password;
        self.option_refused = false;
        self.option_retry = None;
        self.tas_refused = false;
        self.tas_retry = None;
        if self.ch0.is_none()
            || !matches!(self.phase, LivePhase::AwaitingLogin | LivePhase::LoggingIn)
        {
            self.close_connections();
            match self.open_conn(0) {
                Ok(conn) => self.ch0 = Some(conn),
                Err(error) => {
                    self.fail(error);
                    return;
                }
            }
        }
        if let Some(conn) = self.ch0.as_mut() {
            conn.reassembler.clear();
        }
        let local_ip = self.ch0.as_ref().and_then(|conn| conn.local_ip);
        let machine = self.ensure_machine(local_ip);
        let request = match build_login_request(
            0,
            0,
            self.random,
            &self.account,
            &self.password,
            &machine,
        ) {
            Ok(request) => request,
            Err(error) => {
                self.fail(format!("登录请求字段无效: {error:?}"));
                return;
            }
        };
        self.random = 0;
        self.ch0_random = 0;
        self.ch0_accepted = false;
        self.login_rx = false;
        self.ch1_recoveries = 0;
        if let Err(error) = self.send(0, &request) {
            self.fail(error);
            return;
        }
        self.login_started = Some(Instant::now());
        self.set_phase(LivePhase::LoggingIn, "已发送登录请求");
        log_line(
            Level::Info,
            format!("channel[0] login request sent, {} bytes", request.len()),
        );
    }

    fn try_next_endpoint(&mut self, reason: &str) -> bool {
        if self.account.is_empty() || self.password.is_empty() {
            return false;
        }
        let mut next = self.candidate_index + 1;
        while next < self.candidates.len() {
            let endpoint = self.candidates[next];
            // Keep a loopback session on loopback nodes so a local test
            // server cannot fall through to the production quote list.
            if self.endpoint.ip().is_loopback() != endpoint.ip().is_loopback() {
                next += 1;
                continue;
            }
            log_line(
                Level::Warn,
                format!("{reason}，改连下一个行情节点 {endpoint}"),
            );
            self.candidate_index = next;
            self.endpoint = endpoint;
            self.shared_mut().endpoint = Some(endpoint);
            self.close_connections();
            self.random = 0;
            self.ch0_random = 0;
            self.ch0_accepted = false;
            self.login_rx = false;
            match self.open_conn(0) {
                Ok(conn) => {
                    self.ch0 = Some(conn);
                    self.set_phase(LivePhase::AwaitingLogin, "TCP 已连接，等待输入账号密码");
                    let account = self.account.clone();
                    let password = self.password.clone();
                    self.start_login(account, password);
                    return true;
                }
                Err(error) => {
                    log_line(Level::Warn, error);
                    next += 1;
                }
            }
        }
        false
    }

    fn recover_channel1(&mut self, reason: &str) -> Result<(), String> {
        if !self.ch0_accepted || self.ch0.is_none() {
            return Err(reason.to_owned());
        }
        if self.ch1_recoveries >= CHANNEL1_RECOVER_LIMIT {
            return Err(reason.to_owned());
        }
        self.ch1_recoveries = self.ch1_recoveries.saturating_add(1);
        if let Some(conn) = self.ch1.take() {
            let _ = conn.stream.shutdown(std::net::Shutdown::Both);
        }
        log_line(
            Level::Warn,
            format!("{reason}，保持 channel[0]，重连 channel[1] ({}/{})", self.ch1_recoveries, CHANNEL1_RECOVER_LIMIT),
        );
        self.random = self.ch0_random;
        self.login_rx = false;
        self.login_started = Some(Instant::now());
        self.set_phase(
            LivePhase::LoggingIn,
            format!("{reason}，正在重连 channel[1]"),
        );
        self.send_channel1_login()
    }

    fn send_channel1_login(&mut self) -> Result<(), String> {
        let conn = self.open_conn(1)?;
        self.ch1 = Some(conn);
        let local_ip = self.ch1.as_ref().and_then(|conn| conn.local_ip);
        let machine = self.ensure_machine(local_ip);
        let request = build_login_request(
            1,
            1,
            self.random,
            &self.account,
            &self.password,
            &machine,
        )
        .map_err(|error| format!("登录请求字段无效: {error:?}"))?;
        self.send(1, &request)?;
        log_line(
            Level::Info,
            format!("channel[1] login request sent, {} bytes", request.len()),
        );
        Ok(())
    }

    fn on_authenticated(&mut self) -> Result<(), String> {
        self.login_started = None;
        self.ch1_recoveries = 0;
        remember_good_endpoint(self.endpoint);
        self.set_phase(LivePhase::Authenticated, "登录成功，行情通道就绪");
        self.send(0, &market_status_request())?;
        self.send_heartbeats()?;
        self.hb_due = Some(Instant::now() + HEARTBEAT_INTERVAL);
        self.send_quote_board()
    }

    fn send_heartbeats(&mut self) -> Result<(), String> {
        self.send(0, &HEARTBEAT)?;
        if self.phase == LivePhase::Authenticated && self.ch1.is_some() {
            self.send(1, &HEARTBEAT)?;
        }
        Ok(())
    }

    fn send_quote_board(&mut self) -> Result<(), String> {
        if self.phase != LivePhase::Authenticated {
            return Ok(());
        }
        let keys: Vec<_> = self
            .shared_mut()
            .subscriptions
            .iter()
            .map(|row| VisibleQuoteKey {
                market: row.market,
                name_id: row.name_id,
            })
            .collect();
        if keys.is_empty() {
            return Ok(());
        }
        let (_, keys): (Vec<_>, Vec<_>) = keys
            .into_iter()
            .partition(|key| crate::market::kline_network::CHANNEL_KEY2_MARKETS.contains(&key.market));
        if !keys.is_empty() {
            let request = packet47::encode_visible_request(true, 1, &keys)
                .map_err(|error| format!("0x483A 请求构造失败: {error}"))?;
            self.send(0, &request)?;
        }
        self.send_option_board();
        log_line(
            Level::Info,
            format!("0x483A quote board sent for {} contracts", keys.len()),
        );
        for row in &mut self.shared_mut().subscriptions {
            row.state = "已发送".into();
        }
        Ok(())
    }

    fn option_keys(&self) -> Vec<VisibleQuoteKey> {
        self.shared_mut()
            .subscriptions
            .iter()
            .filter(|row| crate::market::kline_network::CHANNEL_KEY2_MARKETS.contains(&row.market))
            .map(|row| VisibleQuoteKey { market: row.market, name_id: row.name_id })
            .collect()
    }

    /// Sends the option contracts of the board to the option server once it
    /// accepted the login. Its errors never end the quote session.
    fn send_option_board(&mut self) {
        if !self.option.as_ref().is_some_and(|link| link.accepted) {
            return;
        }
        let keys = self.option_keys();
        if keys.is_empty() {
            return;
        }
        let serial = self.next_kline_id as u16;
        self.next_kline_id = self.next_kline_id.saturating_add(1);
        let sent = packet47::encode_option_request(true, 1, serial, &keys)
            .map_err(|error| format!("0x020B 请求构造失败: {error}"))
            .and_then(|request| self.send(OPTION_CHANNEL, &request));
        match sent {
            Ok(()) => log_line(Level::Info, format!("option board sent for {} contracts", keys.len())),
            Err(error) => self.drop_option(&error),
        }
    }

    fn drop_option(&mut self, reason: &str) {
        if let Some(link) = self.option.take() {
            let _ = link.conn.stream.shutdown(std::net::Shutdown::Both);
        }
        self.option_retry = Some(Instant::now() + OPTION_RETRY);
        self.option_candidate += 1;
        log_line(Level::Warn, format!("期权连接断开: {reason}"));
        self.shared_mut().push_recent(format!("option link: {reason}"));
    }

    /// Connects to an option server, the one at the address of the quote node
    /// first, and sends the login.
    fn open_option(&mut self) {
        // A local test server has no option server beside it.
        if self.option.is_some() || self.option_refused || self.account.is_empty() || self.endpoint.ip().is_loopback() {
            return;
        }
        let mut servers = option_endpoints();
        if servers.is_empty() {
            return;
        }
        servers.sort_by_key(|server| server.ip() != self.endpoint.ip());
        let server = servers[self.option_candidate % servers.len()];
        let opened = TcpStream::connect_timeout(&server, OPTION_CONNECT_TIMEOUT)
            .and_then(|stream| {
                stream.set_nodelay(true)?;
                stream.set_read_timeout(Some(READ_TIMEOUT))?;
                stream.set_write_timeout(Some(Duration::from_secs(5)))?;
                Ok(stream)
            })
            .map_err(|error| format!("连接 {server} 失败: {error}"));
        let sent = opened.and_then(|mut stream| {
            let local_ip = stream.local_addr().ok().map(|addr| addr.ip());
            let machine = self.ensure_machine(local_ip);
            let request = super::news::build_news_login_request(&self.account, &self.password, &machine)?;
            stream.write_all(&request).map_err(|error| format!("登录请求发送失败: {error}"))?;
            Ok(Conn { stream, reassembler: PacketReassembler::new(), local_ip })
        });
        match sent {
            Ok(conn) => {
                log_line(Level::Info, format!("option login request sent to {server}"));
                self.option = Some(OptionLink {
                    conn,
                    accepted: false,
                    started: Instant::now(),
                    heartbeat_due: Instant::now(),
                });
            }
            Err(error) => self.drop_option(&error),
        }
    }

    fn pump_option(&mut self) {
        if self.option.is_none() {
            let due = self.option_retry.map_or(true, |due| Instant::now() >= due);
            // Logged in ahead of the first option page, so that its quotes come at once.
            if due && self.phase == LivePhase::Authenticated {
                self.open_option();
            }
            return;
        }
        let Some(link) = self.option.as_mut() else { return };
        let (frames, closed) = match Self::read_conn(OPTION_CHANNEL, &mut link.conn) {
            Ok(read) => read,
            Err(error) => return self.drop_option(&error),
        };
        for frame in frames {
            let accepted = self.option.as_ref().is_some_and(|link| link.accepted);
            if !accepted {
                match super::news::parse_login_reply(&frame.bytes) {
                    Some((0, _)) => {
                        if let Some(link) = self.option.as_mut() {
                            link.accepted = true;
                            link.heartbeat_due = Instant::now();
                        }
                        self.option_candidate = 0;
                        log_line(Level::Info, "option login accepted");
                        self.send_option_board();
                    }
                    Some((status, text)) => {
                        return self.drop_option(&format!("登录被拒绝 (status={status}) {text}"));
                    }
                    None => {}
                }
                continue;
            }
            if let Err(error) = self.on_frame(OPTION_CHANNEL, frame) {
                self.option_refused = true;
                return self.drop_option(&error);
            }
        }
        if closed {
            return self.drop_option("被服务器关闭");
        }
        let now = Instant::now();
        let Some(link) = self.option.as_mut() else { return };
        if !link.accepted {
            if link.started.elapsed() >= LOGIN_WAIT {
                self.drop_option("登录响应超时");
            }
        } else if now >= link.heartbeat_due {
            link.heartbeat_due = now + HEARTBEAT_INTERVAL;
            if let Err(error) = self.send(OPTION_CHANNEL, &super::news::KEEPALIVE) {
                self.drop_option(&error);
            }
        }
    }

    fn drop_tas(&mut self, reason: &str) {
        if let Some(link) = self.tas.take() {
            let _ = link.conn.stream.shutdown(std::net::Shutdown::Both);
        }
        self.tas_retry = Some(Instant::now() + OPTION_RETRY);
        self.tas_candidate += 1;
        {
            let mut shared = self.shared_mut();
            shared.tas_phase = "Disconnected".into();
            shared.tas_message = reason.to_owned();
            shared.push_recent(format!("tas link: {reason}"));
        }
        log_line(Level::Warn, format!("TAS连接断开: {reason}"));
    }

    fn open_tas(&mut self) {
        // A local test server has no TAS server beside it.
        if self.tas.is_some() || self.tas_refused || self.account.is_empty() || self.endpoint.ip().is_loopback() {
            return;
        }
        let mut servers: Vec<SocketAddr> = super::tas::tas_endpoints().into_iter().map(|(_, addr)| addr).collect();
        if servers.is_empty() {
            return;
        }
        servers.sort_by_key(|server| server.ip() != self.endpoint.ip());
        let server = servers[self.tas_candidate % servers.len()];
        self.open_tas_server(server);
    }

    fn open_tas_server(&mut self, server: SocketAddr) {
        {
            let mut shared = self.shared_mut();
            shared.tas_phase = "LoggingIn".into();
            shared.tas_endpoint = Some(server);
            shared.tas_message.clear();
        }
        let opened = TcpStream::connect_timeout(&server, OPTION_CONNECT_TIMEOUT)
            .and_then(|stream| {
                stream.set_nodelay(true)?;
                stream.set_read_timeout(Some(READ_TIMEOUT))?;
                stream.set_write_timeout(Some(Duration::from_secs(5)))?;
                Ok(stream)
            })
            .map_err(|error| format!("连接 {server} 失败: {error}"));
        let sent = opened.and_then(|mut stream| {
            let local_ip = stream.local_addr().ok().map(|addr| addr.ip());
            let machine = self.ensure_machine(local_ip);
            let request = super::tas::build_tas_login_request(&self.account, &self.password, &machine)?;
            stream.write_all(&request).map_err(|error| format!("登录请求发送失败: {error}"))?;
            Ok(Conn { stream, reassembler: PacketReassembler::new(), local_ip })
        });
        match sent {
            Ok(conn) => {
                log_line(Level::Info, format!("TAS login request sent to {server}"));
                self.shared_mut().push_recent(format!("tas login sent {} ({} bytes)", server, super::tas::TAS_LOGIN_LEN));
                self.tas = Some(TasLink {
                    conn,
                    accepted: false,
                    started: Instant::now(),
                    heartbeat_due: Instant::now(),
                    keepalives: 0,
                });
            }
            Err(error) => self.drop_tas(&error),
        }
    }

    fn pump_tas(&mut self) {
        if self.tas.is_none() {
            let due = self.tas_retry.map_or(true, |due| Instant::now() >= due);
            if due && self.phase == LivePhase::Authenticated {
                self.open_tas();
            }
            return;
        }
        let Some(link) = self.tas.as_mut() else { return };
        let (frames, closed) = match Self::read_conn(TAS_CHANNEL, &mut link.conn) {
            Ok(read) => read,
            Err(error) => return self.drop_tas(&error),
        };
        for frame in frames {
            let accepted = self.tas.as_ref().is_some_and(|link| link.accepted);
            if !accepted {
                match super::tas::parse_tas_login_reply(&frame.bytes) {
                    Some((0, _)) => {
                        if let Some(link) = self.tas.as_mut() {
                            link.accepted = true;
                            link.heartbeat_due = Instant::now();
                        }
                        self.tas_candidate = 0;
                        {
                            let mut shared = self.shared_mut();
                            shared.tas_phase = "Authenticated".into();
                            shared.tas_message = "TAS登录成功".into();
                            shared.push_recent(format!("tas login accepted len={}", frame.bytes.len()));
                        }
                        log_line(Level::Info, "TAS login accepted");
                    }
                    Some((status, text)) => {
                        let message = if text.is_empty() {
                            format!("登录被拒绝 (status={status})")
                        } else {
                            format!("登录被拒绝 (status={status}) {text}")
                        };
                        return self.drop_tas(&message);
                    }
                    None => {}
                }
                continue;
            }
            let summary = format!("tas type=0x{:04x} len={}", frame_type(&frame.bytes), frame.bytes.len());
            if frame.bytes.len() == 4 && frame.bytes == super::tas::KEEPALIVE_REPLY {
                if let Some(link) = self.tas.as_mut() {
                    link.keepalives += 1;
                }
                let keepalives = self.tas.as_ref().map_or(0, |link| link.keepalives);
                self.shared_mut().tas_keepalives = keepalives;
            } else {
                self.shared_mut().push_recent(summary);
            }
        }
        if closed {
            return self.drop_tas("被服务器关闭");
        }
        let now = Instant::now();
        let Some(link) = self.tas.as_mut() else { return };
        if !link.accepted {
            if link.started.elapsed() >= LOGIN_WAIT {
                self.drop_tas("登录响应超时");
            }
        } else if now >= link.heartbeat_due {
            link.heartbeat_due = now + HEARTBEAT_INTERVAL;
            if let Err(error) = self.send(TAS_CHANNEL, &super::tas::KEEPALIVE) {
                self.drop_tas(&error);
            }
        }
    }

    fn history_channel(&mut self, market: u8) -> u8 {
        if self.endpoint.ip().is_loopback()
            || !crate::market::kline_network::CHANNEL_KEY2_MARKETS.contains(&market)
        {
            return crate::market::kline_network::history_channel(market);
        }
        let started = Instant::now();
        self.open_option();
        while self.option.as_ref().is_some_and(|link| !link.accepted) && started.elapsed() < Duration::from_secs(3) {
            self.pump_option();
        }
        if self.option.as_ref().is_some_and(|link| link.accepted) {
            OPTION_CHANNEL
        } else {
            crate::market::kline_network::history_channel(market)
        }
    }

    fn subscription_row(symbol: &str) -> Option<SubscriptionRow> {
        let symbol = symbol.trim();
        let record = code_table::lookup(symbol)?;
        Some(SubscriptionRow {
            symbol: record.symbol,
            market: u8::try_from(record.market_id).ok()?,
            name_id: u16::try_from(record.name_id?).ok()?,
            state: "待发送".into(),
        })
    }

    fn replace_board(&mut self, symbols: &[String]) {
        let mut keys = HashSet::new();
        let mut rows: Vec<_> = symbols
            .iter()
            .filter_map(|symbol| Self::subscription_row(symbol))
            .filter(|row| keys.insert((row.market, row.name_id)))
            .take(BOARD_SUBSCRIBE_LIMIT)
            .collect();
        let underlyings: Vec<_> = rows
            .iter()
            .filter(|row| code_table::is_option_market(u32::from(row.market)))
            .filter_map(|row| code_table::lookup(&row.symbol)?.underlying_symbol)
            .filter_map(|symbol| Self::subscription_row(&symbol))
            .filter(|row| keys.insert((row.market, row.name_id)))
            .collect();
        rows.extend(underlyings);
        {
            let mut shared = self.shared_mut();
            // Sorting by a live value reorders the page; the contracts stay the same.
            let before: HashSet<_> = shared.subscriptions.iter().map(|r| (r.market, r.name_id)).collect();
            if before == rows.iter().map(|r| (r.market, r.name_id)).collect() {
                return;
            }
            shared.subscriptions = rows;
        }
        let resolved = self.shared_mut().subscriptions.len();
        let first = self
            .shared_mut()
            .subscriptions
            .first()
            .map(|row| format!("{} {}/{}", row.symbol, row.market, row.name_id))
            .unwrap_or_default();
        log_line(
            Level::Info,
            format!(
                "quote board replace requested={} resolved={} first={first}",
                symbols.len(),
                resolved
            ),
        );
        if let Err(error) = self.send_quote_board() {
            self.fail(error);
        }
    }

    fn subscribe(&mut self, symbol: &str) {
        let Some(row) = Self::subscription_row(symbol) else {
            self.shared_mut().message = format!("本地代码表没有可订阅的合约 {symbol}");
            return;
        };
        {
            let mut shared = self.shared_mut();
            if shared
                .subscriptions
                .iter()
                .any(|old| (old.market, old.name_id) == (row.market, row.name_id))
            {
                return;
            }
            if shared.subscriptions.len() >= BOARD_SUBSCRIBE_LIMIT {
                shared.subscriptions.pop();
            }
            shared.subscriptions.push(row);
        }
        if let Err(error) = self.send_quote_board() {
            self.fail(error);
        }
    }

    fn unsubscribe(&mut self, symbol: &str) {
        let symbol = symbol.trim();
        let changed = {
            let mut shared = self.shared_mut();
            let before = shared.subscriptions.len();
            shared
                .subscriptions
                .retain(|row| !row.symbol.eq_ignore_ascii_case(symbol));
            shared.subscriptions.len() != before
        };
        if changed {
            if let Err(error) = self.send_quote_board() {
                self.fail(error);
            }
        }
    }

    fn finish_kline(&mut self, seq: u64, bars: Vec<crate::kline::Bar>, message: String) {
        self.finish_history(seq, bars, Vec::new(), Vec::new(), String::new(), message);
    }

    fn finish_history(
        &mut self,
        seq: u64,
        bars: Vec<crate::kline::Bar>,
        ticks: Vec<crate::market::kline_network::TickRecord>,
        timeshare: Vec<LiveTimesharePoint>,
        trade_date: String,
        message: String,
    ) {
        {
            let mut shared = self.shared_mut();
            if shared.kline_seq == seq {
                shared.kline_bars = bars;
                shared.kline_ticks = ticks;
                shared.kline_timeshare = timeshare;
                shared.kline_trade_date = trade_date;
                shared.kline_message = message;
                shared.kline_done = true;
            }
        }
        self.pending_kline = None;
    }

    fn request_kline(
        &mut self,
        symbol: &str,
        period: &str,
        seq: u64,
        before_unix: Option<i32>,
        loaded_count: i32,
    ) {
        if self.phase != LivePhase::Authenticated {
            self.finish_kline(seq, Vec::new(), "行情尚未登录，未发送K线历史请求".into());
            return;
        }
        let parsed = match crate::kline::parse_period(period) {
            Ok(parsed) => parsed,
            Err(error) => {
                self.finish_kline(seq, Vec::new(), error.to_string());
                return;
            }
        };
        if parsed == crate::kline::Period::Tick {
            self.request_ticks(symbol, seq, before_unix);
            return;
        }
        if parsed == crate::kline::Period::TimeShare {
            self.request_timeshare_now(symbol, "", seq);
            return;
        }
        let Some(period_code) = crate::market::kline_network::period_code(parsed) else {
            self.finish_kline(seq, Vec::new(), "该周期暂不支持K线历史请求".into());
            return;
        };
        let _ = code_table::load_catalog();
        let Some(record) = code_table::lookup(symbol).or_else(|| {
            let hits: Vec<_> = code_table::all_records()
                .into_iter()
                .filter(|record| record.name == symbol.trim())
                .collect();
            (hits.len() == 1).then(|| hits[0].clone())
        }) else {
            self.finish_kline(seq, Vec::new(), format!("本地代码表没有合约 {symbol}"));
            return;
        };
        let Some(name_id) = record.name_id else {
            self.finish_kline(seq, Vec::new(), format!("合约 {symbol} 缺少 NameID"));
            return;
        };
        if record.market_id > 0xff || name_id > 0xffff {
            self.finish_kline(
                seq,
                Vec::new(),
                format!("合约 {symbol} 的市场号或 NameID 超出范围"),
            );
            return;
        }
        let market = record.market_id as u8;
        let contract = name_id as u16;
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let Ok(now) = i32::try_from(now) else {
            self.finish_kline(seq, Vec::new(), "当前时间超出K线请求时间字段".into());
            return;
        };
        let minute_path = crate::market::kline_network::uses_minute_request(period_code);
        let count = if before_unix.is_some() && !minute_path {
            loaded_count
                .saturating_add(crate::market::kline_network::DEFAULT_BAR_COUNT)
                .clamp(
                    crate::market::kline_network::DEFAULT_BAR_COUNT,
                    crate::market::kline_network::DAY_BAR_CAP,
                )
        } else if minute_path {
            crate::market::kline_network::DEFAULT_BAR_COUNT
                .min(crate::market::kline_network::MINUTE_BAR_CAP)
        } else {
            crate::market::kline_network::DEFAULT_BAR_COUNT
        };
        if before_unix.is_some()
            && !minute_path
            && loaded_count >= crate::market::kline_network::DAY_BAR_CAP
        {
            self.finish_kline(seq, Vec::new(), "日线历史已达到请求上限 7999 根".into());
            return;
        }
        let end_slack = if minute_path {
            crate::market::kline_network::END_TIME_SLACK
        } else {
            crate::market::kline_network::DAY_END_TIME_SLACK
        };
        let request_id = self.next_kline_id;
        self.next_kline_id = self.next_kline_id.saturating_add(1);
        let frame = if minute_path {
            let frame_word = self.next_kline_id as u16;
            self.next_kline_id = self.next_kline_id.saturating_add(1);
            let first_time = match before_unix {
                Some(before) if before > 0 => {
                    crate::market::kline_network::minute_continue_time(before)
                }
                _ => now.saturating_add(end_slack),
            };
            crate::market::kline_network::encode_minute_request(
                request_id,
                frame_word,
                period_code,
                market,
                contract,
                first_time,
                0,
                -count,
            )
        } else {
            crate::market::kline_network::encode_request(
                request_id,
                period_code,
                market,
                contract,
                0,
                now.saturating_add(end_slack),
                count,
            )
        };
        let frame = match frame {
            Ok(frame) => frame,
            Err(error) => {
                self.finish_kline(seq, Vec::new(), error);
                return;
            }
        };
        let channel = self.history_channel(market);
        self.subscribe(symbol);
        if let Err(error) = self.send(channel, &frame) {
            self.finish_kline(seq, Vec::new(), error);
            return;
        }
        log_line(
            Level::Info,
            format!(
                "kline request sent ch{channel} id={request_id} {symbol} market={market} name_id={contract} period={period_code}"
            ),
        );
        self.pending_kline = Some(PendingKline {
            seq,
            history: PendingHistory::Bars(crate::market::kline_network::SegmentAssembler::new(
                request_id, market, contract, period_code,
            )),
            started: Instant::now(),
            reaches_live_end: true,
        });
        let head = frame
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect::<Vec<_>>()
            .join("");
        let line = format!(
            "ch{channel} kline request id={request_id} period={period_code} len={} hex={head}",
            frame.len()
        );
        let mut shared = self.shared_mut();
        shared.push_recent(line.clone());
        shared.kline_trace.push(line);
    }

    fn trace_kline_frame(&mut self, channel: u8, bytes: &[u8]) {
        if bytes.len() >= 4 && bytes[0] == 0x3a && bytes[1] == 0x6c {
            let ty = u16::from_le_bytes([bytes[2], bytes[3]]);
            if ty == 0x8000 {
                return;
            }
        }
        if bytes.len() >= 2 && bytes[0] == 0x3a && matches!(bytes[1], 0x47 | 0x42 | 0xf2 | 0xe0) {
            return;
        }
        let ty = if bytes.len() >= 6 && bytes[0] == 0x3a && bytes[1] == 0xe6 {
            format!("e6/0x{:04x}", u16::from_le_bytes([bytes[4], bytes[5]]))
        } else if bytes.len() >= 4 && bytes[0] == 0x3a && bytes[1] == 0x6c {
            format!("0x{:04x}", u16::from_le_bytes([bytes[2], bytes[3]]))
        } else {
            format!("0x{:04x}", frame_type(bytes))
        };
        let hex_len = if bytes.len() >= 2 && bytes[0] == 0x3a && bytes[1] == 0xe6 {
            0x36
        } else {
            16
        };
        let hex = bytes
            .iter()
            .take(hex_len)
            .map(|byte| format!("{byte:02x}"))
            .collect::<Vec<_>>()
            .join("");
        let mut shared = self.shared_mut();
        if shared.kline_trace.len() >= 80 {
            return;
        }
        shared.kline_trace.push(format!(
            "ch{channel} type={ty} len={} hex={hex}",
            bytes.len()
        ));
    }

    fn lookup_contract(&self, symbol: &str) -> Result<(String, u8, u16), String> {
        let _ = code_table::load_catalog();
        let Some(record) = code_table::lookup(symbol).or_else(|| {
            let hits: Vec<_> = code_table::all_records()
                .into_iter()
                .filter(|record| record.name == symbol.trim())
                .collect();
            (hits.len() == 1).then(|| hits[0].clone())
        }) else {
            return Err(format!("本地代码表没有合约 {symbol}"));
        };
        let Some(name_id) = record.name_id else {
            return Err(format!("合约 {symbol} 缺少 NameID"));
        };
        if record.market_id > 0xff || name_id > 0xffff {
            return Err(format!("合约 {symbol} 的市场号或 NameID 超出范围"));
        }
        Ok((record.symbol, record.market_id as u8, name_id as u16))
    }

    fn now_unix(&self) -> Result<i32, String> {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        i32::try_from(now).map_err(|_| "当前时间超出历史请求时间字段".to_string())
    }

    fn request_ticks(&mut self, symbol: &str, seq: u64, before_unix: Option<i32>) {
        if self.phase != LivePhase::Authenticated {
            self.finish_kline(seq, Vec::new(), "行情尚未登录，未发送Tick历史请求".into());
            return;
        }
        let (symbol, market, contract) = match self.lookup_contract(symbol) {
            Ok(found) => found,
            Err(error) => {
                self.finish_kline(seq, Vec::new(), error);
                return;
            }
        };
        let now = match self.now_unix() {
            Ok(now) => now,
            Err(error) => {
                self.finish_kline(seq, Vec::new(), error);
                return;
            }
        };
        let request_id = self.next_kline_id;
        self.next_kline_id = self.next_kline_id.saturating_add(1);
        let compact = !crate::market::kline_network::uses_big_tick(market);
        let end = before_unix
            .filter(|before| *before > 0)
            .unwrap_or_else(|| now.saturating_add(crate::market::kline_network::TICK_END_TIME_SLACK));
        let count = crate::market::kline_network::TICK_BAR_CAP;
        let frame = if compact {
            crate::market::kline_network::encode_compact_tick_request(
                request_id, market, contract, 0, end, count,
            )
        } else {
            crate::market::kline_network::encode_tick_request(
                request_id, market, contract, 0, end, count,
            )
        };
        let frame = match frame {
            Ok(frame) => frame,
            Err(error) => {
                self.finish_kline(seq, Vec::new(), error);
                return;
            }
        };
        let channel = self.history_channel(market);
        self.subscribe(&symbol);
        if let Err(error) = self.send(channel, &frame) {
            self.finish_kline(seq, Vec::new(), error);
            return;
        }
        let assembler = if compact {
            crate::market::kline_network::TickAssembler::new_compact(request_id, market, contract)
        } else {
            crate::market::kline_network::TickAssembler::new(request_id, market, contract)
        };
        self.pending_kline = Some(PendingKline {
            seq,
            history: PendingHistory::Ticks(assembler),
            started: Instant::now(),
            reaches_live_end: before_unix.is_none(),
        });
        let line = format!("ch{channel} tick request id={request_id}");
        let mut shared = self.shared_mut();
        shared.push_recent(line.clone());
        shared.kline_trace.push(line);
    }

    fn request_timeshare_now(&mut self, symbol: &str, trade_date: &str, seq: u64) {
        if self.phase != LivePhase::Authenticated {
            self.finish_kline(seq, Vec::new(), "行情尚未登录，未发送分时历史请求".into());
            return;
        }
        let (symbol, market, contract) = match self.lookup_contract(symbol) {
            Ok(found) => found,
            Err(error) => {
                self.finish_kline(seq, Vec::new(), error);
                return;
            }
        };
        let now = match self.now_unix() {
            Ok(now) => now,
            Err(error) => {
                self.finish_kline(seq, Vec::new(), error);
                return;
            }
        };
        let (data_type, start_time, end_time, flag, resolved_date) =
            match timeshare_window(trade_date, now) {
                Ok(window) => window,
                Err(error) => {
                    self.finish_kline(seq, Vec::new(), error);
                    return;
                }
            };
        let request_id = self.next_kline_id;
        self.next_kline_id = self.next_kline_id.saturating_add(1);
        let frame = match crate::market::kline_network::encode_timeshare_request(
            request_id,
            0,
            data_type,
            market,
            contract,
            start_time,
            end_time,
            flag,
        ) {
            Ok(frame) => frame,
            Err(error) => {
                self.finish_kline(seq, Vec::new(), error);
                return;
            }
        };
        let channel = self.history_channel(market);
        self.subscribe(&symbol);
        if let Err(error) = self.send(channel, &frame) {
            self.finish_kline(seq, Vec::new(), error);
            return;
        }
        self.pending_kline = Some(PendingKline {
            seq,
            history: PendingHistory::Timeshare(crate::market::kline_network::TimeshareAssembler::new(
                request_id, market, contract,
            )),
            started: Instant::now(),
            reaches_live_end: true,
        });
        self.shared_mut().kline_trade_date = resolved_date;
        let line = format!("ch{channel} timeshare request id={request_id}");
        let mut shared = self.shared_mut();
        shared.push_recent(line.clone());
        shared.kline_trace.push(line);
    }

    fn handle_kline(&mut self, channel: u8, bytes: &[u8], summary: &str) {
        if crate::market::kline_network::is_tick_reply(bytes) {
            self.handle_tick(channel, bytes, summary);
            return;
        }
        if crate::market::kline_network::is_compact_tick_reply(bytes) {
            self.handle_compact_tick(channel, bytes, summary);
            return;
        }
        if crate::market::kline_network::is_timeshare_reply(bytes) {
            self.handle_timeshare(channel, bytes, summary);
            return;
        }
        let reply = match crate::market::kline_network::parse_reply(bytes) {
            Ok(reply) => reply,
            Err(error) => {
                let line = format!("{summary} parse error: {error}");
                let mut shared = self.shared_mut();
                shared.push_recent(line.clone());
                shared.kline_trace.push(line);
                return;
            }
        };
        let Some(pending) = self.pending_kline.as_mut() else {
            let line = format!("{summary} no pending kline request");
            let mut shared = self.shared_mut();
            shared.push_recent(line.clone());
            shared.kline_trace.push(line);
            return;
        };
        let PendingHistory::Bars(assembler) = &mut pending.history else {
            let line = format!("{summary} ignored: pending request is not a bar request");
            let mut shared = self.shared_mut();
            shared.push_recent(line.clone());
            shared.kline_trace.push(line);
            return;
        };
        match assembler.push(&reply) {
            Ok(false) => {
                self.shared_mut().push_recent(format!(
                    "{summary} segment {}/{}",
                    reply.segment_index + 1,
                    reply.segment_total
                ));
            }
            Ok(true) => {
                let seq = pending.seq;
                let decoded = match &pending.history {
                    PendingHistory::Bars(assembler) => assembler.bars(),
                    _ => Err("当前等待的不是K线柱响应".into()),
                };
                match decoded {
                    Ok(mut bars) => {
                        self.refresh_last_period_bar(&mut bars);
                        let message = format!(
                            "服务器K线 {} 根，响应 0x{:04x}，通道 {channel}",
                            bars.len(),
                            reply.response_type
                        );
                        self.finish_kline(seq, bars, message);
                    }
                    Err(error) => self.finish_kline(seq, Vec::new(), error),
                }
            }
            Err(error) => {
                let line = format!("{summary} ignored: {error}");
                let mut shared = self.shared_mut();
                shared.push_recent(line.clone());
                shared.kline_trace.push(line);
            }
        }
    }

    fn handle_tick(&mut self, channel: u8, bytes: &[u8], summary: &str) {
        let reply = match crate::market::kline_network::parse_tick_reply(bytes) {
            Ok(reply) => reply,
            Err(error) => {
                let line = format!("{summary} parse error: {error}");
                let mut shared = self.shared_mut();
                shared.push_recent(line.clone());
                shared.kline_trace.push(line);
                return;
            }
        };
        self.finish_tick_reply(channel, reply, summary);
    }

    fn handle_compact_tick(&mut self, channel: u8, bytes: &[u8], summary: &str) {
        let reply = match crate::market::kline_network::parse_compact_tick_reply(bytes) {
            Ok(reply) => reply,
            Err(error) => {
                let line = format!("{summary} parse error: {error}");
                let mut shared = self.shared_mut();
                shared.push_recent(line.clone());
                shared.kline_trace.push(line);
                return;
            }
        };
        self.finish_tick_reply(channel, reply, summary);
    }

    fn finish_tick_reply(
        &mut self,
        channel: u8,
        reply: crate::market::kline_network::TickReply,
        summary: &str,
    ) {
        let Some(pending) = self.pending_kline.as_mut() else {
            return;
        };
        let PendingHistory::Ticks(assembler) = &mut pending.history else {
            return;
        };
        let compact = assembler.compact();
        match assembler.push(&reply) {
            Ok(false) => {
                let stride = if compact {
                    crate::market::kline_network::COMPACT_TICK_RECORD_SIZE
                } else {
                    crate::market::kline_network::TICK_RECORD_SIZE
                };
                let line = format!(
                    "{summary} segment {}/{} records {} market {} contract {}",
                    reply.segment_index,
                    reply.segment_total,
                    reply.payload.len() / stride.max(1),
                    reply.market,
                    reply.contract
                );
                self.shared_mut().kline_trace.push(line);
            }
            Ok(true) => {
                let seq = pending.seq;
                let reaches_live_end = pending.reaches_live_end;
                let (market, contract, compact, decoded) = match &pending.history {
                    PendingHistory::Ticks(assembler) => (
                        assembler.market(),
                        assembler.contract(),
                        assembler.compact(),
                        assembler.ticks(),
                    ),
                    _ => (0, 0, false, Err("当前等待的不是Tick响应".into())),
                };
                match decoded {
                    Ok(mut ticks) => {
                        if reaches_live_end {
                            self.refresh_last_tick(market, contract, compact, &mut ticks);
                        }
                        let message = format!(
                            "服务器Tick {} 条，响应 0x{:04x}，通道 {channel}",
                            ticks.len(),
                            reply.response_type
                        );
                        self.finish_history(seq, Vec::new(), ticks, Vec::new(), String::new(), message);
                    }
                    Err(error) => self.finish_kline(seq, Vec::new(), error),
                }
            }
            Err(error) => {
                let line = format!("{summary} ignored: {error}");
                let mut shared = self.shared_mut();
                shared.push_recent(line.clone());
                shared.kline_trace.push(line);
            }
        }
    }

    fn refresh_last_period_bar(&self, bars: &mut [crate::kline::Bar]) {
        let Some(pending) = self.pending_kline.as_ref() else {
            return;
        };
        let PendingHistory::Bars(assembler) = &pending.history else {
            return;
        };
        if assembler.period() != 6 {
            return;
        }
        let market = assembler.market();
        let contract = assembler.contract();
        let Some(last) = bars.last_mut() else {
            return;
        };
        let Some(symbol) = crate::quote::packet47::symbol_for_key(market, contract) else {
            crate::market::kline_network::refresh_last_period_bar(
                last,
                crate::market::kline_network::LastBarQuote::default(),
            );
            return;
        };
        let shared = self.shared_mut();
        let quote = shared
            .quotes
            .get(&symbol)
            .or_else(|| shared.quotes.get(&symbol.to_ascii_uppercase()));
        let snapshot = quote.and_then(|quote| {
            let fields = crate::market::kline_network::LastBarQuote {
                open: quote.open,
                last: quote.last,
                high: quote.high,
                low: quote.low,
                volume: quote.volume,
                open_interest: quote.open_interest,
            };
            (fields.open.is_some()
                || fields.last.is_some()
                || fields.high.is_some()
                || fields.low.is_some()
                || fields.volume.is_some()
                || fields.open_interest.is_some())
            .then_some(fields)
        });
        drop(shared);
        crate::market::kline_network::refresh_last_period_bar(last, snapshot.unwrap_or_default());
    }

    fn refresh_last_tick(
        &self,
        market: u8,
        contract: u16,
        compact: bool,
        ticks: &mut [crate::market::kline_network::TickRecord],
    ) {
        let Some(last) = ticks.last_mut() else {
            return;
        };
        let Some(symbol) = crate::quote::packet47::symbol_for_key(market, contract) else {
            return;
        };
        let shared = self.shared_mut();
        let quote = shared
            .quotes
            .get(&symbol)
            .or_else(|| shared.quotes.get(&symbol.to_ascii_uppercase()));
        let Some(quote) = quote else {
            return;
        };
        if let Some(price) = quote.last {
            last.price = price;
        }
        if let Some(volume) = quote.volume {
            last.volume = volume;
        }
        if crate::market::kline_network::last_tick_uses_quote_open_interest(market, compact) {
            if let Some(open_interest) = quote.open_interest {
                last.open_interest = open_interest;
            }
        }
    }

    fn handle_timeshare(&mut self, channel: u8, bytes: &[u8], summary: &str) {
        let reply = match crate::market::kline_network::parse_timeshare_reply(bytes) {
            Ok(reply) => reply,
            Err(error) => {
                let line = format!("{summary} parse error: {error}");
                let mut shared = self.shared_mut();
                shared.push_recent(line.clone());
                shared.kline_trace.push(line);
                return;
            }
        };
        let Some(pending) = self.pending_kline.as_mut() else {
            return;
        };
        let PendingHistory::Timeshare(assembler) = &mut pending.history else {
            return;
        };
        match assembler.push(&reply) {
            Ok(false) => {}
            Ok(true) => {
                let seq = pending.seq;
                let (previous_settlement, header_date) = timeshare_header(&reply);
                let requested_date = self
                    .shared
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .kline_trade_date
                    .clone();
                let decoded = match &pending.history {
                    PendingHistory::Timeshare(assembler) => assembler.records(),
                    _ => Err("当前等待的不是分时响应".into()),
                }
                .and_then(|records| {
                    records
                        .into_iter()
                        .map(|record| {
                            let cache = crate::market::minute_record::to_cache_record(record);
                            let price = f64::from(cache.source.close);
                            let average = f64::from(cache.source.field_1c_average_line);
                            let volume = f64::from(cache.source.volume);
                            let open_interest = f64::from(cache.source.field_unknown_18);
                            if ![price, average, volume, open_interest].iter().all(|value| value.is_finite()) {
                                return Err("分时记录含有非有限价格".into());
                            }
                            Ok(LiveTimesharePoint {
                                time_unix: i64::from(cache.source.time_unix),
                                price,
                                average,
                                volume,
                                open_interest,
                                flag: cache.flag,
                            })
                        })
                        .collect::<Result<Vec<_>, String>>()
                });
                match decoded {
                    Ok(points) => {
                        let message = format!(
                            "服务器分时 {} 点，响应 0x423e，通道 {channel}",
                            points.len()
                        );
                        let trade_date = points
                            .last()
                            .map(|point| crate::market::minute_history_cache::trading_date(point.time_unix))
                            .or(header_date)
                            .unwrap_or(requested_date);
                        self.shared_mut().kline_previous_settlement = previous_settlement;
                        self.finish_history(
                            seq,
                            Vec::new(),
                            Vec::new(),
                            points,
                            trade_date,
                            message,
                        );
                    }
                    Err(error) => self.finish_kline(seq, Vec::new(), error),
                }
            }
            Err(error) => {
                let line = format!("{summary} ignored: {error}");
                let mut shared = self.shared_mut();
                shared.push_recent(line.clone());
                shared.kline_trace.push(line);
            }
        }
    }

    /// Reads all currently available bytes from one channel.
    fn read_conn(index: u8, conn: &mut Conn) -> Result<(Vec<FramePacket>, bool), String> {
        let mut buffer = [0u8; 8192];
        let mut frames = Vec::new();
        let mut closed = false;
        loop {
            match conn.stream.read(&mut buffer) {
                Ok(0) => {
                    closed = true;
                    break;
                }
                Ok(n) => {
                    frames.extend(conn.reassembler.push(&buffer[..n]));
                }
                Err(error)
                    if matches!(
                        error.kind(),
                        ErrorKind::WouldBlock | ErrorKind::TimedOut | ErrorKind::Interrupted
                    ) =>
                {
                    break;
                }
                Err(error) => return Err(format!("channel[{index}] 接收失败: {error}")),
            }
        }
        Ok((frames, closed))
    }

    fn read_channels(&mut self) -> Result<Vec<(u8, Vec<FramePacket>, bool)>, String> {
        let mut out = Vec::new();
        if let Some(conn) = self.ch0.as_mut() {
            let (frames, closed) = Self::read_conn(0, conn)?;
            out.push((0u8, frames, closed));
        }
        if let Some(conn) = self.ch1.as_mut() {
            let (frames, closed) = Self::read_conn(1, conn)?;
            out.push((1u8, frames, closed));
        }
        Ok(out)
    }

    fn on_logins(&mut self, channel: u8, bytes: &[u8]) -> Result<(), String> {
        let status = if bytes.len() >= LOGIN_STATUS_OFFSET + 4 {
            i32::from_le_bytes([
                bytes[LOGIN_STATUS_OFFSET],
                bytes[LOGIN_STATUS_OFFSET + 1],
                bytes[LOGIN_STATUS_OFFSET + 2],
                bytes[LOGIN_STATUS_OFFSET + 3],
            ])
        } else {
            -1
        };
        let preview = login_reject_text(bytes);
        self.shared_mut().push_recent(format!(
            "ch{channel} login response len={} status={status} text={preview:?}",
            bytes.len()
        ));
        if status == 0 {
            if bytes.len() >= LOGIN_RANDOM_OFFSET + 4 {
                self.random = u32::from_le_bytes([
                    bytes[LOGIN_RANDOM_OFFSET],
                    bytes[LOGIN_RANDOM_OFFSET + 1],
                    bytes[LOGIN_RANDOM_OFFSET + 2],
                    bytes[LOGIN_RANDOM_OFFSET + 3],
                ]);
            }
            log_line(
                Level::Info,
                format!("channel[{channel}] login accepted, random={:#x}", self.random),
            );
            match (channel, self.phase) {
                (0, LivePhase::LoggingIn) => {
                    self.ch0_random = self.random;
                    self.ch0_accepted = true;
                    self.login_rx = false;
                    self.login_started = Some(Instant::now());
                    if let Err(error) = self.send_channel1_login() {
                        self.fail(error);
                    }
                }
                (1, LivePhase::LoggingIn) => {
                    if let Err(error) = self.on_authenticated() {
                        self.fail(error);
                    }
                }
                _ => {}
            }
        } else {
            let text = login_reject_text(bytes);
            let message = if status == 1 && !text.is_empty() {
                format!("登录被服务器拒绝: {text}")
            } else {
                format!("登录被服务器拒绝 (status={status})")
            };
            // Channel 0 already accepted: retry channel 1 (it validates the
            // channel-0 random and may land on another backend) before
            // rejecting the whole login.
            if channel == 1
                && self.ch0_accepted
                && self.ch1.is_some()
                && self.ch1_recoveries < CHANNEL1_RECOVER_LIMIT
            {
                std::thread::sleep(Duration::from_millis(250));
                if self.recover_channel1(&message).is_ok() {
                    return Ok(());
                }
            }
            log_line(Level::Warn, message.clone());
            if matches!(self.phase, LivePhase::LoggingIn | LivePhase::AwaitingLogin)
                && self.try_next_endpoint(&message)
            {
                return Ok(());
            }
            self.set_phase(LivePhase::Rejected, message);
        }
        Ok(())
    }

    fn on_frame(&mut self, channel: u8, packet: FramePacket) -> Result<(), String> {
        let bytes = packet.bytes;
        {
            let mut shared = self.shared_mut();
            shared.frames_received += 1;
        }
        if bytes.len() >= 2 && bytes[0] == 0x3a && bytes[1] == 0xe6 {
            if matches!(self.phase, LivePhase::LoggingIn | LivePhase::AwaitingLogin) {
                return self.on_logins(channel, &bytes);
            }
            if self.pending_kline.is_some() {
                self.trace_kline_frame(channel, &bytes);
            }
            if crate::market::kline_network::is_kline_reply(&bytes) {
                let summary = format!("ch{channel} e6 kline len={}", bytes.len());
                self.handle_kline(channel, &bytes, &summary);
                return Ok(());
            }
            let summary = format!("ch{channel} e6 len={}", bytes.len());
            self.shared_mut().push_recent(summary);
            return Ok(());
        }
        let kind = frame_type(&bytes);
        if self.pending_kline.is_some() {
            self.trace_kline_frame(channel, &bytes);
        }
        if self.calendar.receive(&bytes) {
            return Ok(());
        }
        if bytes.len() >= 8 && bytes[0] == 0x3a && bytes[1] == 0x6c {
            let ty = u16::from_le_bytes([bytes[2], bytes[3]]);
            let summary = format!("ch{channel} new type=0x{ty:04x} len={}", bytes.len());
            if ty == 0x8007 {
                self.shared_mut().push_recent(summary);
                return Err("行情账号被服务器踢掉".into());
            }
            if ty == super::option::SNAPSHOT_TYPE && self.handle_option_snapshot(&bytes) {
                self.shared_mut().push_recent(summary);
            } else if ty == 0x8000 {
                self.handle_8000(channel, &bytes, &summary);
            } else if crate::market::kline_network::is_kline_reply(&bytes) {
                self.handle_kline(channel, &bytes, &summary);
            } else {
                self.shared_mut().push_recent(summary);
            }
            return Ok(());
        }
        if bytes.len() >= 4 && bytes[0] == 0x3a && matches!(bytes[1], 0x47 | 0x42 | 0xf2 | 0xe0) {
            self.handle_old_quote(channel, &bytes);
            return Ok(());
        }
        if bytes.len() >= 5 && bytes[0] == 0x3a && bytes[1] == 0x05 {
            self.handle_timed_quote(channel, &bytes);
            return Ok(());
        }
        let summary = format!("ch{channel} type=0x{kind:04x} len={}", bytes.len());
        self.shared_mut().push_recent(summary);
        Ok(())
    }

    fn handle_option_snapshot(&mut self, bytes: &[u8]) -> bool {
        let Some(records) = super::option::snapshot_records(bytes) else {
            return false;
        };
        let mut shared = self.shared_mut();
        shared.quote_frames += 1;
        for (market, name_id, record) in records {
            let Some(symbol) = packet47::symbol_for_key(market, name_id) else {
                continue;
            };
            let symbol = symbol.to_ascii_uppercase();
            let quote = shared
                .quotes
                .entry(symbol.clone())
                .or_insert_with(|| LiveQuote::new(symbol, market, name_id));
            quote.updated_ms = now_ms();
            super::option::apply_snapshot(quote, record);
        }
        true
    }

    fn handle_8000(&mut self, channel: u8, bytes: &[u8], summary: &str) {
        match consumption::parse_frame_8000(bytes) {
            Ok(parsed) => {
                let mut shared = self.shared_mut();
                shared.quote_frames += 1;
                let mut detail = format!(
                    "{summary} subtype=0x{:02x} key=({},{})",
                    parsed.subtype, parsed.key_byte, parsed.key_word
                );
                if let consumption::ParsedBody::FiveByte(body) = &parsed.body {
                    for field in &body.snap {
                        detail.push_str(&format!(" {:02x}={}", field.type_byte, field.value));
                    }
                }
                shared.push_recent(detail);
                let noted = self.apply_dynamic(&mut shared, &parsed);
                drop(shared);
                if let Some(noted) = noted {
                    crate::kline::note_live_quote(&noted);
                }
            }
            Err(error) => {
                let mut shared = self.shared_mut();
                shared.push_recent(format!("{summary} parse error: {error:?}"));
            }
        }
        let _ = channel;
    }

    /// Returns the quote when the minute bars have to take it over.
    fn apply_dynamic(&self, shared: &mut LiveStatus, parsed: &ParsedFrame8000) -> Option<LiveQuote> {
        let symbol = packet47::symbol_for_key(parsed.key_byte, parsed.key_word);
        let Some(symbol) = symbol else {
            shared.push_recent(format!(
                "unmapped key market={} name_id={}",
                parsed.key_byte, parsed.key_word
            ));
            return None;
        };
        let symbol = symbol.to_ascii_uppercase();
        if code_table::is_option_market(u32::from(parsed.key_byte)) {
            static OPTION_FRAMES: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
            let seen = OPTION_FRAMES.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            if seen < 40 {
                log_line(
                    Level::Info,
                    format!(
                        "option frame market={} name_id={} symbol={symbol}",
                        parsed.key_byte, parsed.key_word
                    ),
                );
            }
        }
        let quote = shared.quotes.entry(symbol.clone()).or_insert_with(|| {
            LiveQuote::new(symbol.clone(), parsed.key_byte, parsed.key_word)
        });
        quote.updated_ms = now_ms();
        let mut noted = None;
        match &parsed.body {
            consumption::ParsedBody::FiveByte(body) => {
                for field in &body.snap {
                    quote.dynamic.insert(field.type_byte, field.value);
                    if field.type_byte == 0x03 {
                        apply_last_tick(quote, field.value);
                    } else {
                        apply_dynamic_snap(quote, field.type_byte, field.value);
                    }
                }
                for (type_byte, value) in &body.other {
                    quote.dynamic.insert(*type_byte, *value);
                }
                if code_table::is_option_market(u32::from(parsed.key_byte)) {
                    let snap = body.snap.iter().map(|field| (field.type_byte, field.value));
                    for (type_byte, value) in snap.chain(body.other.iter().copied()) {
                        super::option::apply_change(quote, type_byte, value);
                    }
                } else {
                    apply_trade_fields(quote, &body.other);
                    if !has_timed_quotes(parsed.key_byte) && body.snap.iter().any(|field| field.type_byte == 0x03) {
                        noted = quote.time_unix.map(|_| quote.clone());
                    }
                }
                for slot in &body.five_level {
                    quote.five_level.insert(slot.type_byte, slot.value);
                    apply_five_level_slot(quote, slot.type_byte, slot.value);
                }
                quote.refresh_period_bases();
                quote.refresh_direction();
                super::remember_dynamic_fields(
                    &symbol,
                    quote.week_base,
                    quote.month_base,
                    quote.speed,
                    quote.deposited,
                    quote.fund_flow,
                );
            }
            consumption::ParsedBody::SixByte(records) => {
                for record in records {
                    let value = f32::from_bits(record.value_bits);
                    if value.is_finite() {
                        quote.extended.insert(record.key, value);
                    }
                }
                super::remember_option_fields(
                    &symbol,
                    quote.extended.get(&0x166).copied().map(f64::from),
                    quote.extended.get(&0x167).copied().map(f64::from),
                );
            }
        }
        noted
    }

    fn handle_timed_quote(&mut self, channel: u8, bytes: &[u8]) {
        match super::packet05::decode_timed_frame(bytes) {
            Ok(Some(records)) => {
                let summary = format!(
                    "ch{channel} timed quote opcode=0x05 subtype=0x39 len={} records={}",
                    bytes.len(),
                    records.len()
                );
                {
                    let mut shared = self.shared_mut();
                    shared.quote_frames += 1;
                    shared.push_recent(summary);
                }
                for record in records {
                    let Some(symbol) = packet47::symbol_for_key(record.market, record.name_id) else {
                        continue;
                    };
                    let symbol = symbol.to_ascii_uppercase();
                    let mut shared = self.shared_mut();
                    let quote = shared.quotes.entry(symbol.clone()).or_insert_with(|| {
                        LiveQuote::new(symbol.clone(), record.market, record.name_id)
                    });
                    quote.updated_ms = now_ms();
                    if record.time_unix > 0 {
                        quote.time_unix = Some(i64::from(record.time_unix));
                    }
                    keep_positive_market_value(&mut quote.open, finite(record.open));
                    quote.note_last(finite(record.last));
                    keep_positive_market_value(&mut quote.high, finite(record.high));
                    keep_positive_market_value(&mut quote.low, finite(record.low));
                    keep_positive_market_value(&mut quote.volume, finite(record.volume));
                    keep_positive_market_value(&mut quote.open_interest, finite(record.open_interest));
                    quote.refresh_direction();
                    let noted = quote.clone();
                    drop(shared);
                    crate::kline::note_live_quote(&noted);
                }
            }
            Ok(None) => {
                let summary = format!(
                    "ch{channel} type=0x0005 subtype=0x{:02x} len={}",
                    bytes[4],
                    bytes.len()
                );
                self.shared_mut().push_recent(summary);
            }
            Err(error) => {
                self.shared_mut()
                    .push_recent(format!("ch{channel} 0x05 decode error: {error}"));
            }
        }
    }

    fn handle_old_quote(&mut self, channel: u8, bytes: &[u8]) {
        match packet47::decode_old_frame(bytes) {
            Ok(packet) => {
                let count = match &packet {
                    packet47::LocalQuotePacket::Quotes47(records) => records.len(),
                    packet47::LocalQuotePacket::Depth42(records) => records.len(),
                    packet47::LocalQuotePacket::DepthF2(records) => records.len(),
                    packet47::LocalQuotePacket::DepthE0 { records } => *records,
                    packet47::LocalQuotePacket::Other { .. } => 0,
                };
                let summary = format!(
                    "ch{channel} old quote opcode=0x{:02x} len={} records={count}",
                    bytes.get(1).copied().unwrap_or(0),
                    bytes.len()
                );
                {
                    let mut shared = self.shared_mut();
                    shared.quote_frames += 1;
                    shared.push_recent(summary);
                }
                if let packet47::LocalQuotePacket::Quotes47(records) = packet {
                    for record in &records {
                        let Some(symbol) = packet47::symbol_for_key(record.market, record.name_id)
                        else {
                            continue;
                        };
                        let symbol = symbol.to_ascii_uppercase();
                        let mut shared = self.shared_mut();
                        let quote = shared.quotes.entry(symbol.clone()).or_insert_with(|| {
                            LiveQuote::new(symbol.clone(), record.market, record.name_id)
                        });
                        quote.updated_ms = now_ms();
                        quote.note_last(finite(record.last));
                        keep_positive_market_value(&mut quote.bid, finite(record.bid));
                        keep_positive_market_value(&mut quote.ask, finite(record.ask));
                        keep_positive_market_value(&mut quote.open, finite(record.open));
                        keep_positive_market_value(&mut quote.high, finite(record.high));
                        keep_positive_market_value(&mut quote.low, finite(record.low));
                        keep_positive_market_value(&mut quote.volume, finite(record.volume));
                        keep_positive_market_value(&mut quote.open_interest, finite(record.open_interest));
                        quote.bid_volume = finite(record.bid_volume);
                        quote.ask_volume = finite(record.ask_volume);
                        keep_positive_market_value(&mut quote.settlement, finite(record.settlement));
                        keep_positive_market_value(&mut quote.previous_settlement, finite(record.previous_settlement));
                        keep_positive_market_value(&mut quote.previous_close, finite(record.previous_close));
                        if super::packet47::copies_average(record.market, record.name_id) {
                            keep_positive_market_value(&mut quote.average_price, finite(record.average_price));
                        }
                        quote.outer_volume = finite(record.bid_volume_total);
                        quote.inner_volume = finite(record.ask_volume_total);
                        quote.today_delta_opi = finite(record.today_delta_opi);
                        quote.delta_volume = finite(record.delta_volume);
                        quote.delta_opi = finite(record.delta_opi);
                        quote.kaiping_ready = false;
                        quote.refresh_direction();
                        let noted = quote.clone();
                        drop(shared);
                        crate::kline::note_live_quote(&noted);
                    }
                }
                if let Err(error) = super::ingest_local_quote_frame(bytes) {
                    log_line(Level::Warn, format!("quote cache ingest failed: {error}"));
                }
            }
            Err(error) => {
                self.shared_mut()
                    .push_recent(format!("ch{channel} old frame decode error: {error}"));
            }
        }
    }

    fn pump(&mut self) -> Result<(), String> {
        let batches = self.read_channels()?;
        for (channel, frames, closed) in batches {
            if !frames.is_empty() && self.phase == LivePhase::LoggingIn {
                self.login_rx = true;
            }
            for frame in frames {
                self.on_frame(channel, frame)?;
            }
            if closed {
                let message = format!("channel[{channel}] 被服务器关闭");
                if matches!(self.phase, LivePhase::LoggingIn | LivePhase::AwaitingLogin)
                    && self.try_next_endpoint(&message)
                {
                    return Ok(());
                }
                if channel == 1 && self.ch0_accepted && self.ch0.is_some() {
                    if let Err(error) = self.recover_channel1(&message) {
                        if matches!(self.phase, LivePhase::LoggingIn | LivePhase::Authenticated)
                            && self.try_next_endpoint(&error)
                        {
                            return Ok(());
                        }
                        return Err(error);
                    }
                    return Ok(());
                }
                return Err(message);
            }
        }
        if self.phase == LivePhase::LoggingIn {
            let wait = if self.login_rx {
                LOGIN_WAIT
            } else {
                LOGIN_WAIT_SILENT
            };
            if self
                .login_started
                .is_some_and(|started| started.elapsed() >= wait)
            {
                let message = format!("登录响应超时 {}", self.endpoint);
                if self.ch0_accepted && self.ch1.is_none() {
                    if let Err(error) = self.recover_channel1(&message) {
                        if !self.try_next_endpoint(&error) {
                            return Err(error);
                        }
                    }
                } else if !self.try_next_endpoint(&message) {
                    return Err(message);
                }
            }
        }
        if let Some(pending) = self.pending_kline.as_ref() {
            if pending.started.elapsed() >= Duration::from_millis(8000) {
                let seq = pending.seq;
                let trace = self.shared_mut().kline_trace.join(" | ");
                self.finish_kline(
                    seq,
                    Vec::new(),
                    format!("K线历史响应超时，没有可绘制的服务器记录。请求记录：{trace}"),
                );
            }
        }
        if self.ch0_accepted {
            if let Some(due) = self.hb_due {
                if Instant::now() >= due {
                    self.send_heartbeats()?;
                    self.hb_due = Some(Instant::now() + HEARTBEAT_INTERVAL);
                }
            }
        }
        self.pump_option();
        self.pump_tas();
        Ok(())
    }
}

fn finite(value: f32) -> Option<f64> {
    value.is_finite().then_some(f64::from(value))
}

fn keep_positive_market_value(slot: &mut Option<f64>, next: Option<f64>) {
    match next {
        Some(value) if value > 0.0 => *slot = Some(value),
        Some(value) if !slot.is_some_and(|previous| previous > 0.0) => *slot = Some(value),
        _ => {}
    }
}

fn apply_last_tick(quote: &mut LiveQuote, value: f32) {
    let Some(next) = finite(value) else {
        return;
    };
    let previous = quote.last.unwrap_or(0.0) as f32;
    if previous == value {
        return;
    }
    quote.note_last(Some(next));
    if next > 0.0 {
        quote.high = quote.high.map(|high| high.max(next));
        quote.low = quote.low.map(|low| if low > 0.0 { low.min(next) } else { low });
    }
    quote.refresh_direction();
    quote.kaiping_ready = true;
}

fn has_timed_quotes(market: u8) -> bool {
    matches!(market, 2 | 3 | 4 | 5 | 20 | 30 | 47)
}

/// Seconds a market's quotes trail the clock: the smallest gap seen so far.
static QUOTE_LAG: Mutex<BTreeMap<u8, i64>> = Mutex::new(BTreeMap::new());

fn apply_trade_fields(quote: &mut LiveQuote, fields: &[(u8, f32)]) {
    let read = |wanted: u8| {
        fields
            .iter()
            .find(|(type_byte, _)| *type_byte == wanted)
            .and_then(|(_, value)| finite(*value))
    };
    let set = |slot: &mut Option<f64>, value: Option<f64>| {
        if value.is_some() {
            *slot = value;
        }
    };
    set(&mut quote.bid, read(0x06));
    set(&mut quote.bid_volume, read(0x07));
    set(&mut quote.ask, read(0x08));
    set(&mut quote.ask_volume, read(0x09));
    let interest = read(0x13);
    if let Some(volume) = read(0x12).filter(|value| *value > 0.0) {
        if let Some(before) = quote.volume.filter(|before| *before > 0.0 && volume > *before) {
            quote.delta_volume = Some(volume - before);
            quote.delta_opi = Some(match (interest, quote.open_interest) {
                (Some(now), Some(before)) => now - before,
                _ => 0.0,
            });
        }
        quote.volume = Some(volume);
    }
    set(&mut quote.open_interest, interest);
    set(&mut quote.today_delta_opi, read(0x17));
    set(&mut quote.outer_volume, read(0x21));
    set(&mut quote.inner_volume, read(0x22));

    if has_timed_quotes(quote.market) {
        return;
    }
    let now = (now_ms() / 1000) as i64;
    let sent = fields
        .iter()
        .find(|(type_byte, _)| *type_byte == 0x23)
        .map(|(_, value)| i64::from(value.to_bits()))
        .filter(|time| (1_000_000_000..=now + 60).contains(time));
    let mut lags = QUOTE_LAG.lock().unwrap_or_else(|err| err.into_inner());
    if let Some(time) = sent {
        let lag = (now - time).max(0);
        lags.entry(quote.market).and_modify(|known| *known = lag.min(*known)).or_insert(lag);
        quote.time_unix = Some(time);
    } else if read(0x12).is_some() {
        if let Some(lag) = lags.get(&quote.market).filter(|lag| **lag < 1800) {
            quote.time_unix = Some(now - lag);
        }
    }
}

/// Maps the confirmed `0x8000` 5-byte type bytes to named quote fields.
fn apply_dynamic_snap(quote: &mut LiveQuote, type_byte: u8, value: f32) {
    let Some(value) = finite(value) else {
        return;
    };
    match type_byte {
        0x54 => quote.total_bid_price = Some(value),
        0x55 => quote.total_bid_volume = Some(value),
        0x62 => quote.total_ask_price = Some(value),
        0x63 => quote.total_ask_volume = Some(value),
        0x1b => quote.delta_volume = Some(value),
        0x47 => quote.speed = Some(value),
        0xf1 => quote.deposited = Some(value),
        0xf2 => quote.fund_flow = Some(value),
        0x85 if value > 0.0 => quote.rise_limit = Some(value),
        0x86 if value > 0.0 => quote.fall_limit = Some(value),
        _ => {}
    }
}

/// `0xc8..=0xd1` are 买一..买五 price/volume pairs, `0xd2..=0xdb` 卖一..卖五.
fn apply_five_level_slot(quote: &mut LiveQuote, type_byte: u8, value: f32) {
    let Some(value) = finite(value) else {
        return;
    };
    match type_byte {
        0xc8 => quote.bid = Some(value),
        0xc9 => quote.bid_volume = Some(value),
        0xca => quote.bid2 = Some(value),
        0xcb => quote.bid2_volume = Some(value),
        0xd2 => quote.ask = Some(value),
        0xd3 => quote.ask_volume = Some(value),
        0xd4 => quote.ask2 = Some(value),
        0xd5 => quote.ask2_volume = Some(value),
        _ => {}
    }
}

fn login_reject_text(bytes: &[u8]) -> String {
    if bytes.len() <= LOGIN_TEXT_OFFSET {
        return String::new();
    }
    let slice = &bytes[LOGIN_TEXT_OFFSET..bytes.len().min(LOGIN_TEXT_OFFSET + 256)];
    let end = slice.iter().position(|&b| b == 0).unwrap_or(slice.len());
    let (text, _, _) = encoding_rs::GBK.decode(&slice[..end]);
    text.trim().to_owned()
}

fn frame_type(bytes: &[u8]) -> u16 {
    if bytes.len() >= 2 && bytes[0] == 0x3a && bytes[1] == 0x6c && bytes.len() >= 4 {
        return u16::from_le_bytes([bytes[2], bytes[3]]);
    }
    if bytes.len() >= 2 && bytes[0] == 0x3a {
        return u16::from(bytes[1]);
    }
    if bytes.len() >= 2 && bytes[0] == 0xf9 && bytes[1] == 0x5d && bytes.len() >= 6 {
        return u16::from_le_bytes([bytes[4], bytes[5]]);
    }
    0
}

fn market_status_request() -> Vec<u8> {
    let mut frame = Vec::with_capacity(40);
    frame.extend_from_slice(&[0x3a, 0x6c, 0x45, 0x02, 0x00, 0xbf, 0x20, 0x00]);
    frame.extend_from_slice(&[0u8; 32]);
    frame
}

fn worker_loop(shared: Arc<Mutex<LiveStatus>>, rx: Receiver<Command>) {
    let mut session: Option<Session> = None;
    loop {
        loop {
            match rx.try_recv() {
                Ok(Command::Connect) => {
                    // `connect()` stores the endpoint into the shared status before sending.
                    let endpoint = shared
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .endpoint;
                    let Some(addr) = endpoint else {
                        continue;
                    };
                    {
                        let mut status = shared.lock().unwrap_or_else(|e| e.into_inner());
                        status.subscriptions.clear();
                        status.quotes.clear();
                        status.tas_phase.clear();
                        status.tas_endpoint = None;
                        status.tas_message.clear();
                        status.tas_keepalives = 0;
                    }
                    let mut new_session = Session::new(
                        addr,
                        default_install_dir(),
                        Arc::clone(&shared),
                    );
                    new_session.start_connect();
                    session = Some(new_session);
                }
                Ok(Command::Login { account, password }) => {
                    if let Some(current) = session.as_mut() {
                        current.start_login(account, password);
                    }
                }
                Ok(Command::Subscribe { symbol }) => {
                    if let Some(current) = session.as_mut() {
                        current.subscribe(&symbol);
                    }
                }
                Ok(Command::ReplaceBoard { symbols }) => {
                    if let Some(current) = session.as_mut() {
                        current.replace_board(&symbols);
                    }
                }
                Ok(Command::Unsubscribe { symbol }) => {
                    if let Some(current) = session.as_mut() {
                        current.unsubscribe(&symbol);
                    }
                }
                Ok(Command::RequestKline {
                    symbol,
                    period,
                    seq,
                    before_unix,
                    count,
                }) => {
                    if let Some(current) = session.as_mut() {
                        current.request_kline(&symbol, &period, seq, before_unix, count);
                    }
                }
                Ok(Command::RequestTimeshare {
                    symbol,
                    trade_date,
                    seq,
                }) => {
                    if let Some(current) = session.as_mut() {
                        current.request_timeshare_now(&symbol, &trade_date, seq);
                    }
                }
                Ok(Command::Calendar(request)) => {
                    if let Some(Session { ch0: Some(conn), calendar, .. }) = session.as_mut() {
                        calendar.send(request, |frame| {
                            conn.stream
                                .write_all(frame)
                                .map_err(|error| format!("channel[0] 发送失败: {error}"))
                        });
                    }
                }
                Ok(Command::Disconnect) => {
                    if let Some(current) = session.as_mut() {
                        current.close_connections();
                        current.set_phase(LivePhase::Disconnected, "");
                        let mut status = shared.lock().unwrap_or_else(|e| e.into_inner());
                        if !status.tas_phase.is_empty() {
                            status.tas_phase = "Disconnected".into();
                        }
                    }
                    return;
                }
                Err(mpsc::TryRecvError::Empty) => break,
                Err(mpsc::TryRecvError::Disconnected) => return,
            }
        }
        if let Some(current) = session.as_mut() {
            if let Err(error) = current.pump() {
                current.fail(error);
            }
            current.publish_startup_channels();
        }
        thread::sleep(LOOPBACK_POLL);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;

    fn login_response(random: u32) -> Vec<u8> {
        let mut bytes = vec![0u8; LOGIN_RESPONSE_LEN];
        bytes[..6].copy_from_slice(&[0x3a, 0xe6, 0x02, 0x0f, 0x08, 0x41]);
        bytes[LOGIN_RANDOM_OFFSET..LOGIN_RANDOM_OFFSET + 4]
            .copy_from_slice(&random.to_le_bytes());
        bytes
    }

    fn read_exact(stream: &mut TcpStream, len: usize) -> Vec<u8> {
        stream
            .set_read_timeout(Some(Duration::from_secs(4)))
            .unwrap();
        let mut out = vec![0u8; len];
        stream.read_exact(&mut out).unwrap();
        out
    }

    fn frame_8000(market: u8, name_id: u16, type_byte: u8, value: f32) -> Vec<u8> {
        let mut bytes = vec![0u8; 21];
        bytes[0] = 0x3a;
        bytes[1] = 0x6c;
        bytes[2..4].copy_from_slice(&0x8000u16.to_le_bytes());
        bytes[5] = 0xbf;
        bytes[6..8].copy_from_slice(&13u16.to_le_bytes());
        bytes[8] = 0x0e;
        bytes[9] = market;
        bytes[10..12].copy_from_slice(&name_id.to_le_bytes());
        bytes[12] = type_byte;
        bytes[13..17].copy_from_slice(&value.to_le_bytes());
        bytes
    }

    fn rec5(type_byte: u8, value: f32) -> [u8; 5] {
        let mut out = [0u8; 5];
        out[0] = type_byte;
        out[1..].copy_from_slice(&value.to_le_bytes());
        out
    }

    fn rec6(key: u16, value: f32) -> [u8; 6] {
        let mut out = [0u8; 6];
        out[0..2].copy_from_slice(&key.to_le_bytes());
        out[2..6].copy_from_slice(&value.to_le_bytes());
        out
    }

    /// Builds a complete `0x8000` frame with the trailing bytes each subtype needs.
    fn frame_8000_records(market: u8, name_id: u16, subtype: u8, records: &[u8]) -> Vec<u8> {
        let (adjust, trailing) = match subtype {
            0x01 => (4usize, 0usize),
            0x0e => (5, 1),
            0x42 => (0x0c, 8),
            0x43 => (4, 0),
            other => panic!("unsupported subtype {other:#04x}"),
        };
        let word_plus_6 = (adjust + records.len()) as u16;
        let mut bytes = vec![0u8; 12 + records.len() + trailing];
        bytes[0] = 0x3a;
        bytes[1] = 0x6c;
        bytes[2..4].copy_from_slice(&0x8000u16.to_le_bytes());
        bytes[5] = 0xbf;
        bytes[6..8].copy_from_slice(&word_plus_6.to_le_bytes());
        bytes[8] = subtype;
        bytes[9] = market;
        bytes[10..12].copy_from_slice(&name_id.to_le_bytes());
        bytes[12..12 + records.len()].copy_from_slice(records);
        bytes
    }

    #[test]
    fn futures_book_levels_come_from_the_five_byte_snapshot() {
        let mut quote = LiveQuote::new("NI2702".into(), 5, 63472);
        for (type_byte, value) in [
            (0x0a, 110760.0), (0x0b, 2.0), (0x0c, 110890.0), (0x0d, 15.0),
            (0x0e, 110750.0), (0x0f, 13.0), (0x10, 110900.0), (0x11, 50.0),
            (0x4a, 110740.0), (0x4b, 8.0), (0x58, 110910.0), (0x59, 32.0),
            (0x4c, 110730.0), (0x4d, 3.0), (0x5a, 110920.0), (0x5b, 28.0),
        ] {
            quote.dynamic.insert(type_byte, value);
        }
        let pair = |price: f64, volume: f64| (Some(price), Some(volume));
        assert_eq!(quote.five_level_bids()[1..], [pair(110760.0, 2.0), pair(110750.0, 13.0), pair(110740.0, 8.0), pair(110730.0, 3.0)]);
        assert_eq!(quote.five_level_asks()[1..], [pair(110890.0, 15.0), pair(110900.0, 50.0), pair(110910.0, 32.0), pair(110920.0, 28.0)]);
        assert_eq!(quote.five_level_bids()[0], (None, None));
    }

    #[cfg(quantfalcon_local_settings)]
    #[test]
    fn maps_8000_dynamic_five_level_and_extended_fields() {
        let _guard = crate::code_table::test_guard();
        crate::code_table::load_catalog().unwrap();
        let record = crate::code_table::all_records()
            .into_iter()
            .find(|record| record.name_id.is_some() && record.market_id <= 0xff)
            .expect("catalog row");
        let market = record.market_id as u8;
        let name_id = record.name_id.unwrap() as u16;
        let symbol = record.symbol.to_ascii_uppercase();

        let shared = Arc::new(Mutex::new(LiveStatus::default()));
        let session = Session::new(
            "127.0.0.1:1".parse().unwrap(),
            PathBuf::from("."),
            Arc::clone(&shared),
        );
        let mut push = |frame: &[u8]| {
            let parsed = consumption::parse_frame_8000(frame).unwrap();
            let mut status = shared.lock().unwrap();
            session.apply_dynamic(&mut status, &parsed);
        };

        let mut snaps = Vec::new();
        for (type_byte, value) in [
            (0x4a, 3057.0),
            (0x4b, 30.0),
            (0x58, 3058.0),
            (0x59, 45.0),
            (0x4c, 3056.0),
            (0x4d, 12.0),
            (0x5a, 3059.0),
            (0x5b, 13.0),
            (0x54, 3055.5),
            (0x55, 100.0),
            (0x62, 3050.0),
            (0x63, 200.0),
        ] {
            snaps.extend_from_slice(&rec5(type_byte, value));
        }
        push(&frame_8000_records(market, name_id, 0x01, &snaps));
        {
            let status = shared.lock().unwrap();
            let quote = &status.quotes[&symbol];
            assert_eq!(quote.bid, None);
            assert_eq!(quote.bid_volume, None);
            assert_eq!(quote.ask, None);
            assert_eq!(quote.ask_volume, None);
            assert_eq!(quote.bid2, None);
            assert_eq!(quote.bid2_volume, None);
            assert_eq!(quote.ask2, None);
            assert_eq!(quote.ask2_volume, None);
            assert_eq!(quote.average_price, None);
            assert_eq!(quote.total_bid_price, Some(3055.5));
            assert_eq!(quote.total_bid_volume, Some(100.0));
            assert_eq!(quote.previous_settlement, None);
            assert_eq!(quote.total_ask_price, Some(3050.0));
            assert_eq!(quote.dynamic.get(&0x62), Some(&3050.0));
            assert_eq!(quote.total_ask_volume, Some(200.0));
            assert_eq!(quote.dynamic.get(&0x4a), Some(&3057.0));
        }

        let mut extras = Vec::new();
        for (type_byte, value) in [
            (0x1b, 18.0),
            (0x76, 3800.0),
            (0x77, 3810.0),
            (0x78, 3820.0),
            (0x80, 3600.0),
            (0x81, 3610.0),
            (0x82, 3620.0),
            (0x47, 0.0002),
            (0xf1, 176_012_000_000.0),
            (0xf2, -688_100.0),
        ] {
            extras.extend_from_slice(&rec5(type_byte, value));
        }
        push(&frame_8000_records(market, name_id, 0x01, &extras));
        {
            let status = shared.lock().unwrap();
            let quote = &status.quotes[&symbol];
            let mode = delta_method(market);
            assert_eq!(quote.delta_volume, Some(18.0));
            assert_eq!(quote.week_base, Some(3800.0 + f64::from(mode) * 10.0));
            assert_eq!(quote.month_base, Some(3600.0 + f64::from(mode) * 10.0));
            assert_eq!(quote.speed, Some(f64::from(0.0002_f32)));
            assert_eq!(quote.deposited, Some(f64::from(176_012_000_000.0_f32)));
            assert_eq!(quote.fund_flow, Some(f64::from(-688_100.0_f32)));
        }

        let mut six = Vec::new();
        six.extend_from_slice(&rec6(0x1399, 7.0));
        six.extend_from_slice(&rec6(0x139a, 1.5));
        push(&frame_8000_records(market, name_id, 0x42, &six));
        {
            let status = shared.lock().unwrap();
            let quote = &status.quotes[&symbol];
            assert_eq!(quote.extended.get(&0x1399), Some(&7.0));
            assert_eq!(quote.extended.get(&0x139a), Some(&1.5));
        }

        let mut option_board = Vec::new();
        option_board.extend_from_slice(&rec6(0x166, 18369.0));
        option_board.extend_from_slice(&rec6(0x167, 48527.0));
        push(&frame_8000_records(market, name_id, 0x42, &option_board));
        {
            let status = shared.lock().unwrap();
            let quote = &status.quotes[&symbol];
            assert_eq!(quote.extended.get(&0x166), Some(&18369.0));
            assert_eq!(quote.extended.get(&0x167), Some(&48527.0));
        }

        let mut limits = Vec::new();
        limits.extend_from_slice(&rec5(0x85, 4200.0));
        limits.extend_from_slice(&rec5(0x86, 3600.0));
        push(&frame_8000_records(market, name_id, 0x01, &limits));
        {
            let status = shared.lock().unwrap();
            let quote = &status.quotes[&symbol];
            assert_eq!(quote.rise_limit, Some(f64::from(4200.0_f32)));
            assert_eq!(quote.fall_limit, Some(f64::from(3600.0_f32)));
        }

        let mut book = Vec::new();
        for (index, (price_type, volume_type)) in FIVE_LEVEL_BID_TYPES.into_iter().enumerate() {
            book.extend_from_slice(&rec5(price_type, 3005.0 + index as f32));
            book.extend_from_slice(&rec5(volume_type, 10.0 + index as f32));
        }
        for (index, (price_type, volume_type)) in FIVE_LEVEL_ASK_TYPES.into_iter().enumerate() {
            book.extend_from_slice(&rec5(price_type, 3010.0 + index as f32));
            book.extend_from_slice(&rec5(volume_type, 20.0 + index as f32));
        }
        push(&frame_8000_records(market, name_id, 0x01, &book));
        let status = shared.lock().unwrap();
        let quote = &status.quotes[&symbol];
        assert_eq!(quote.five_level.len(), 20);
        let bids = quote.five_level_bids();
        let asks = quote.five_level_asks();
        assert_eq!(bids[0], (Some(3005.0), Some(10.0)));
        assert_eq!(bids[4], (Some(3009.0), Some(14.0)));
        assert_eq!(asks[0], (Some(3010.0), Some(20.0)));
        assert_eq!(asks[4], (Some(3014.0), Some(24.0)));
        assert_eq!(quote.bid, Some(3005.0));
        assert_eq!(quote.ask, Some(3010.0));
    }

    #[cfg(quantfalcon_local_settings)]
    #[test]
    fn kaiping_ready_follows_changed_last_and_clears_on_quote47() {
        let _guard = crate::code_table::test_guard();
        crate::code_table::load_catalog().unwrap();
        let record = crate::code_table::all_records()
            .into_iter()
            .find(|record| record.name_id.is_some() && record.market_id <= 0xff)
            .expect("catalog row");
        let market = record.market_id as u8;
        let name_id = record.name_id.unwrap() as u16;
        let symbol = record.symbol.to_ascii_uppercase();

        let shared = Arc::new(Mutex::new(LiveStatus::default()));
        let mut session = Session::new(
            "127.0.0.1:1".parse().unwrap(),
            PathBuf::from("."),
            Arc::clone(&shared),
        );
        let push = |session: &Session, frame: &[u8]| {
            let parsed = consumption::parse_frame_8000(frame).unwrap();
            let mut status = shared.lock().unwrap();
            session.apply_dynamic(&mut status, &parsed);
        };

        push(&session, &frame_8000_records(market, name_id, 0x01, &rec5(0x03, 3500.5)));
        {
            let status = shared.lock().unwrap();
            let quote = &status.quotes[&symbol];
            assert_eq!(quote.last, Some(f64::from(3500.5_f32)));
            assert!(quote.kaiping_ready);
        }

        let mut snapshot = frame_47(market, name_id, 3500.5, 3500.0, 3501.0);
        snapshot[4 + 0x14..4 + 0x18].copy_from_slice(&120.0_f32.to_le_bytes());
        snapshot[4 + 0x18..4 + 0x1c].copy_from_slice(&80.0_f32.to_le_bytes());
        snapshot[4 + 0x40..4 + 0x44].copy_from_slice(&2.0_f32.to_le_bytes());
        snapshot[4 + 0x44..4 + 0x48].copy_from_slice(&2.0_f32.to_le_bytes());
        session.handle_old_quote(0, &snapshot);
        {
            let status = shared.lock().unwrap();
            let quote = &status.quotes[&symbol];
            assert!(!quote.kaiping_ready);
            assert_eq!(quote.kaiping_text(), Some("----"));
        }

        push(&session, &frame_8000_records(market, name_id, 0x01, &rec5(0x03, 3500.5)));
        {
            let status = shared.lock().unwrap();
            assert!(!status.quotes[&symbol].kaiping_ready);
        }

        push(&session, &frame_8000_records(market, name_id, 0x01, &rec5(0x03, 3501.0)));
        {
            let status = shared.lock().unwrap();
            let quote = &status.quotes[&symbol];
            assert_eq!(quote.last, Some(f64::from(3501.0_f32)));
            assert!(quote.kaiping_ready);
        }
    }

    fn frame_47(market: u8, name_id: u16, last: f32, bid: f32, ask: f32) -> Vec<u8> {
        let mut bytes = vec![0u8; 4 + 96];
        bytes[0] = 0x3a;
        bytes[1] = 0x47;
        bytes[2..4].copy_from_slice(&96u16.to_le_bytes());
        let record = &mut bytes[4..];
        record[0] = market;
        record[1..3].copy_from_slice(&name_id.to_le_bytes());
        record[0x10..0x14].copy_from_slice(&last.to_le_bytes());
        record[0x24..0x28].copy_from_slice(&bid.to_le_bytes());
        record[0x2c..0x30].copy_from_slice(&ask.to_le_bytes());
        bytes
    }

    fn wait_for(session: &LiveSession, predicate: impl Fn(&LiveStatus) -> bool) -> LiveStatus {
        let deadline = Instant::now() + Duration::from_secs(6);
        loop {
            let status = session.status();
            if predicate(&status) {
                return status;
            }
            assert!(
                Instant::now() < deadline,
                "timeout waiting for live state; last={:?}",
                status
            );
            thread::sleep(Duration::from_millis(20));
        }
    }

    #[cfg(quantfalcon_private_login)]
    #[test]
    fn loopback_dual_channel_login_heartbeat_subscribe_and_frames() {
        let _guard = crate::code_table::test_guard();
        crate::code_table::load_catalog().unwrap();
        let record = crate::code_table::all_records()
            .into_iter()
            .find(|record| record.name_id.is_some() && record.market_id <= 0xff)
            .expect("catalog row");
        let market = record.market_id as u8;
        let name_id = record.name_id.unwrap() as u16;
        let symbol_upper = record.symbol.to_ascii_uppercase();

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let (seen_tx, seen_rx) = mpsc::channel::<String>();
        let server = thread::spawn(move || {
            let (mut ch0, _) = listener.accept().unwrap();
            let request0 = read_exact(&mut ch0, 518);
            assert_eq!(&request0[..6], &[0x3a, 0xe6, 0x02, 0x02, 0x08, 0x01]);
            assert_eq!(u32::from_le_bytes(request0[0x4e..0x52].try_into().unwrap()), 1);
            ch0.write_all(&login_response(0x11223344)).unwrap();

            let (mut ch1, _) = listener.accept().unwrap();
            let request1 = read_exact(&mut ch1, 518);
            assert_eq!(&request1[..6], &[0x3a, 0xe6, 0x02, 0x02, 0x08, 0x01]);
            assert_eq!(u32::from_le_bytes(request1[0x4e..0x52].try_into().unwrap()), 0);
            ch1.write_all(&login_response(0x55667788)).unwrap();

            // Wait for heartbeat, market status and the 0x483A subscription.
            let mut buffer = Vec::new();
            let mut seen_hb = false;
            let mut seen_market = false;
            let mut seen_sub = false;
            let mut announced = false;
            ch0.set_read_timeout(Some(Duration::from_millis(1500))).unwrap();
            let deadline = Instant::now() + Duration::from_secs(5);
            while !seen_sub && Instant::now() < deadline {
                let mut chunk = [0u8; 256];
                match ch0.read(&mut chunk) {
                    Ok(0) => break,
                    Ok(n) => buffer.extend_from_slice(&chunk[..n]),
                    Err(_) => break,
                }
                if seen_hb && seen_market && !announced {
                    announced = true;
                    let _ = seen_tx.send("ready".into());
                }
                while buffer.len() >= 8 {
                    if buffer[..8] == HEARTBEAT {
                        seen_hb = true;
                        buffer.drain(..8);
                    } else if buffer[..8] == [0x3a, 0x6c, 0x45, 0x02, 0x00, 0xbf, 0x20, 0x00] {
                        seen_market = true;
                        buffer.drain(..40);
                    } else if buffer[..2] == [0x3a, 0x48] && buffer.len() >= 4 {
                        let len = u16::from_le_bytes([buffer[2], buffer[3]]) as usize + 4;
                        if buffer.len() < len {
                            break;
                        }
                        assert_eq!(buffer[4], 1, "full flag");
                        assert_eq!(u16::from_le_bytes([buffer[5], buffer[6]]), 1);
                        assert_eq!(buffer[7], market);
                        assert_eq!(u16::from_le_bytes([buffer[8], buffer[9]]), name_id);
                        seen_sub = true;
                        buffer.drain(..len);
                    } else {
                        buffer.drain(..1);
                    }
                }
            }
            assert!(seen_hb && seen_market && seen_sub);

            // Push one 0x8000 dynamic quote and one 0x47 record.
            ch0.write_all(&frame_8000(market, name_id, 0x4a, 12.5)).unwrap();
            ch0.write_all(&frame_47(market, name_id, 3500.5, 3500.0, 3501.0))
                .unwrap();
            thread::sleep(Duration::from_millis(400));
        });

        let mut session = LiveSession::new();
        session.connect(addr);
        wait_for(&session, |status| status.phase == LivePhase::AwaitingLogin);
        session.login("DATA", "12345678").unwrap();
        let status = wait_for(&session, |status| {
            status.phase == LivePhase::Authenticated
        });
        assert!(status.authenticated);
        assert!(status.message.contains("登录成功"));
        let _ = seen_rx.recv_timeout(Duration::from_secs(4)).unwrap();
        session.subscribe(&record.symbol).unwrap();
        let status = wait_for(&session, |status| {
            status
                .quotes
                .get(&symbol_upper)
                .is_some_and(|quote| quote.last == Some(3500.5) && quote.dynamic.contains_key(&0x4a))
        });
        let quote = &status.quotes[&symbol_upper];
        assert_eq!(quote.dynamic.get(&0x4a), Some(&12.5));
        assert_eq!(quote.last, Some(3500.5));
        assert_eq!(quote.bid, Some(3500.0));
        assert_eq!(quote.ask, Some(3501.0));
        assert!(status.quote_frames >= 2);
        assert!(status
            .subscriptions
            .iter()
            .any(|row| row.symbol == record.symbol));
        session.shutdown();
        server.join().unwrap();
    }

    #[cfg(quantfalcon_private_login)]
    #[test]
    fn loopback_board_sends_all_contracts_and_refreshes_the_last_quote() {
        let _guard = crate::code_table::test_guard();
        crate::code_table::load_catalog().unwrap();
        let mut keys = HashSet::new();
        let (symbols, expected): (Vec<_>, Vec<_>) = crate::code_table::all_records()
            .into_iter()
            .filter_map(|record| Session::subscription_row(&record.symbol))
            .filter(|row| !crate::market::kline_network::CHANNEL_KEY2_MARKETS.contains(&row.market))
            .filter(|row| keys.insert((row.market, row.name_id)))
            .take(BOARD_SUBSCRIBE_LIMIT)
            .map(|row| {
                (row.symbol, VisibleQuoteKey { market: row.market, name_id: row.name_id })
            })
            .unzip();
        assert_eq!(expected.len(), BOARD_SUBSCRIBE_LIMIT);
        let last = expected.last().unwrap().clone();
        let last_symbol = packet47::symbol_for_key(last.market, last.name_id).unwrap();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let (push_tx, push_rx) = mpsc::channel();
        let server = thread::spawn(move || {
            let (mut ch0, _) = listener.accept().unwrap();
            read_exact(&mut ch0, 518);
            ch0.write_all(&login_response(1)).unwrap();
            let (mut ch1, _) = listener.accept().unwrap();
            read_exact(&mut ch1, 518);
            ch1.write_all(&login_response(2)).unwrap();
            assert_eq!(read_exact(&mut ch0, 40), market_status_request());

            let board = loop {
                let mut header = read_exact(&mut ch0, 4);
                if header == HEARTBEAT[..4] {
                    assert_eq!(read_exact(&mut ch0, 4), HEARTBEAT[4..]);
                    continue;
                }
                let len = u16::from_le_bytes([header[2], header[3]]) as usize;
                header.extend(read_exact(&mut ch0, len));
                break packet47::decode_visible_request(&header).unwrap();
            };
            assert!(board.full);
            assert_eq!(board.contracts, expected);

            for price in [3500.0, 3501.0] {
                ch0.write_all(&frame_47(last.market, last.name_id, price, price, price))
                    .unwrap();
                push_rx.recv_timeout(Duration::from_secs(8)).unwrap();
            }
        });

        let mut session = LiveSession::new();
        session.connect(addr);
        wait_for(&session, |status| status.phase == LivePhase::AwaitingLogin);
        session.replace_board(symbols).unwrap();
        session.login("TEST", "00000000").unwrap();
        wait_for(&session, |status| status.authenticated);
        for price in [3500.0, 3501.0] {
            wait_for(&session, |status| {
                status.quotes.get(&last_symbol.to_ascii_uppercase()).and_then(|quote| quote.last)
                    == Some(price)
            });
            assert_eq!(session.quote(&last_symbol).and_then(|quote| quote.last), Some(price));
            push_tx.send(()).unwrap();
        }
        session.shutdown();
        server.join().unwrap();
    }

    /// Logs in to the option server alone, with the login saved by QuantFalcon.
    #[test]
    #[ignore = "live server"]
    fn live_option_board() {
        let _guard = crate::code_table::test_guard();
        crate::code_table::load_catalog().unwrap();
        let login = super::super::autologin::load_saved_login(&default_install_dir()).unwrap();
        let text = std::fs::read_to_string(default_install_dir().join("sys/optionMainContract.json")).unwrap();
        let value: serde_json::Value = serde_json::from_str(&text).unwrap();
        let rows: Vec<_> = value["optionBeans"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|row| {
                let record = crate::code_table::lookup_name_id(
                    row["optionMarketId"].as_u64()? as u32,
                    row["optionNameId"].as_u64()? as u32,
                )?;
                Session::subscription_row(&record.symbol)
            })
            .take(BOARD_SUBSCRIBE_LIMIT)
            .collect();
        let shared = Arc::new(Mutex::new(LiveStatus::default()));
        let endpoint = SocketAddr::from(([119, 97, 166, 37], 8206));
        let mut session = Session::new(endpoint, default_install_dir(), Arc::clone(&shared));
        session.account = login.account().to_owned();
        session.password = login.password().to_owned();
        session.phase = LivePhase::Authenticated;
        let wanted = rows.len();
        session.shared_mut().subscriptions = rows;
        let started = Instant::now();
        while started.elapsed() < Duration::from_secs(12) {
            session.pump_option();
            thread::sleep(LOOPBACK_POLL);
        }
        let status = session.shared_mut().clone();
        println!("wanted={wanted} frames={} quotes={}", status.frames_received, status.quotes.len());
        for line in status.recent.iter().take(30) {
            println!("recent {}", line.chars().take(200).collect::<String>());
        }
        for quote in status.quotes.values().take(12) {
            println!(
                "{} last={:?} bid={:?} ask={:?} vol={:?} oi={:?} settle={:?} pre={:?} ext={:?} dyn={:?}",
                quote.symbol, quote.last, quote.bid, quote.ask, quote.volume, quote.open_interest,
                quote.settlement, quote.previous_settlement, quote.extended, quote.dynamic
            );
        }
        assert!(session.option.as_ref().is_some_and(|link| link.accepted));
        assert!(!status.quotes.is_empty());
        session.close_connections();
    }

    #[cfg(quantfalcon_private_login)]
    #[test]
    fn loopback_tas_link_logs_in_and_keeps_alive() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let (seen_tx, seen_rx) = mpsc::channel::<String>();
        let server = thread::spawn(move || {
            let (mut sock, _) = listener.accept().unwrap();
            sock.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
            let request = read_exact(&mut sock, crate::quote::tas::TAS_LOGIN_LEN);
            // Header `3a 6c a7 02 00 ef`, payload length 288 at +6, dword 1 at +0x0e.
            assert_eq!(&request[..6], &[0x3a, 0x6c, 0xa7, 0x02, 0x00, 0xef]);
            assert_eq!(&request[6..8], &[0x20, 0x01]);
            assert_eq!(&request[0x0e..0x12], &[1, 0, 0, 0]);
            // Common login body starts at +0x28: 0x200 then the account field.
            assert_eq!(&request[0x28..0x2c], &[0x00, 0x02, 0x00, 0x00]);
            let account = crate::quote::fingerprint::credential_field("data");
            assert_eq!(&request[0x2c..0x2c + account.len()], account.as_slice());
            let mut reply = vec![0u8; 3880];
            reply[..6].copy_from_slice(&[0x3a, 0x6c, 0xa7, 0x42, 0x00, 0xef]);
            reply[6..8].copy_from_slice(&3872u16.to_le_bytes());
            sock.write_all(&reply).unwrap();
            // The TAS link keeps alive with `3a 56 00 00`, answered by `3a 57 00 00`.
            let keepalive = read_exact(&mut sock, 4);
            assert_eq!(keepalive, crate::quote::tas::KEEPALIVE);
            sock.write_all(&crate::quote::tas::KEEPALIVE_REPLY).unwrap();
            let _ = seen_tx.send("ok".into());
            thread::sleep(Duration::from_millis(200));
        });
        let shared = Arc::new(Mutex::new(LiveStatus::default()));
        let endpoint = SocketAddr::from(([127, 0, 0, 1], 8206));
        let mut session = Session::new(endpoint, default_install_dir(), Arc::clone(&shared));
        session.account = "DATA".into();
        session.password = "12345678".into();
        session.phase = LivePhase::Authenticated;
        session.open_tas_server(addr);
        let deadline = Instant::now() + Duration::from_secs(3);
        while !session.tas.as_ref().is_some_and(|link| link.accepted && link.keepalives >= 1)
            && Instant::now() < deadline
        {
            session.pump_tas();
            thread::sleep(LOOPBACK_POLL);
        }
        let status = shared.lock().unwrap().clone();
        assert_eq!(status.tas_phase, "Authenticated");
        assert_eq!(status.tas_endpoint, Some(addr));
        assert!(status.tas_keepalives >= 1);
        assert!(status.recent.iter().any(|line| line.contains("tas login accepted")));
        assert!(session.tas.as_ref().is_some_and(|link| link.accepted));
        seen_rx.recv_timeout(Duration::from_secs(2)).unwrap();
        session.close_connections();
        server.join().unwrap();
    }

    #[cfg(quantfalcon_private_login)]
    #[test]
    fn loopback_tas_rejected_login_reports_server_text() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let server = thread::spawn(move || {
            let (mut sock, _) = listener.accept().unwrap();
            let _ = read_exact(&mut sock, crate::quote::tas::TAS_LOGIN_LEN);
            let mut reply = vec![0u8; 3880];
            reply[..6].copy_from_slice(&[0x3a, 0x6c, 0xa7, 0x42, 0x00, 0xef]);
            reply[6..8].copy_from_slice(&3872u16.to_le_bytes());
            reply[0xc87..0xc8b].copy_from_slice(&1u32.to_le_bytes());
            let text = encoding_rs::GBK.encode("TAS账号无权限").0;
            reply[0xc8b..0xc8b + text.len()].copy_from_slice(&text);
            sock.write_all(&reply).unwrap();
            thread::sleep(Duration::from_millis(300));
        });
        let shared = Arc::new(Mutex::new(LiveStatus::default()));
        let endpoint = SocketAddr::from(([127, 0, 0, 1], 8206));
        let mut session = Session::new(endpoint, default_install_dir(), Arc::clone(&shared));
        session.account = "DATA".into();
        session.password = "12345678".into();
        session.phase = LivePhase::Authenticated;
        session.open_tas_server(addr);
        let deadline = Instant::now() + Duration::from_secs(3);
        while session.tas.is_some() && Instant::now() < deadline {
            session.pump_tas();
            thread::sleep(LOOPBACK_POLL);
        }
        let status = shared.lock().unwrap().clone();
        assert_eq!(status.tas_phase, "Disconnected");
        assert!(status.tas_message.contains("TAS账号无权限"), "{}", status.tas_message);
        assert!(session.tas_retry.is_some());
        assert!(session.tas.is_none());
        server.join().unwrap();
    }

    #[cfg(quantfalcon_private_login)]
    #[test]
    fn rejected_login_response_reports_server_text() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let server = thread::spawn(move || {
            let (mut ch0, _) = listener.accept().unwrap();
            let _ = read_exact(&mut ch0, 518);
            let mut reject = login_response(0);
            reject[LOGIN_STATUS_OFFSET..LOGIN_STATUS_OFFSET + 4].copy_from_slice(&1i32.to_le_bytes());
            let text = encoding_rs::GBK
                .encode("账号密码错或非PC版账号，无法登录。")
                .0;
            reject[LOGIN_TEXT_OFFSET..LOGIN_TEXT_OFFSET + text.len()].copy_from_slice(&text);
            ch0.write_all(&reject).unwrap();
            thread::sleep(Duration::from_millis(200));
        });
        let mut session = LiveSession::new();
        session.connect(addr);
        wait_for(&session, |status| status.phase == LivePhase::AwaitingLogin);
        session.login("DATA", "12345678").unwrap();
        let status = wait_for(&session, |status| status.phase == LivePhase::Rejected);
        assert!(status.message.contains("账号密码错"), "{}", status.message);
        session.shutdown();
        server.join().unwrap();
    }

    #[cfg(quantfalcon_private_login)]
    #[test]
    fn rejected_login_tries_the_next_loopback_node() {
        let rejector = TcpListener::bind("127.0.0.1:0").unwrap();
        let reject_addr = rejector.local_addr().unwrap();
        let acceptor = TcpListener::bind("127.0.0.1:0").unwrap();
        let accept_addr = acceptor.local_addr().unwrap();
        let reject_server = thread::spawn(move || {
            let (mut ch0, _) = rejector.accept().unwrap();
            let _ = read_exact(&mut ch0, 518);
            let mut reject = login_response(0);
            reject[LOGIN_STATUS_OFFSET..LOGIN_STATUS_OFFSET + 4].copy_from_slice(&1i32.to_le_bytes());
            ch0.write_all(&reject).unwrap();
            thread::sleep(Duration::from_millis(300));
        });
        let accept_server = thread::spawn(move || {
            let (mut ch0, _) = acceptor.accept().unwrap();
            let _ = read_exact(&mut ch0, 518);
            ch0.write_all(&login_response(0x11223344)).unwrap();
            let (mut ch1, _) = acceptor.accept().unwrap();
            let _ = read_exact(&mut ch1, 518);
            ch1.write_all(&login_response(0x55667788)).unwrap();
            thread::sleep(Duration::from_millis(400));
        });
        let shared = Arc::new(Mutex::new(LiveStatus::default()));
        let mut session = Session::new(reject_addr, default_install_dir(), Arc::clone(&shared));
        session.candidates = vec![reject_addr, accept_addr];
        session.candidate_index = 0;
        session.endpoint = reject_addr;
        session.start_connect();
        assert_eq!(session.phase, LivePhase::AwaitingLogin);
        session.start_login("DATA".into(), "12345678".into());
        let deadline = Instant::now() + Duration::from_secs(4);
        while session.phase != LivePhase::Authenticated && Instant::now() < deadline {
            let _ = session.pump();
            thread::sleep(LOOPBACK_POLL);
        }
        assert_eq!(session.phase, LivePhase::Authenticated, "{}", shared.lock().unwrap().message);
        assert_eq!(session.endpoint, accept_addr);
        session.close_connections();
        reject_server.join().unwrap();
        accept_server.join().unwrap();
    }
}

fn timeshare_window(trade_date: &str, now: i32) -> Result<(u16, i32, i32, u8, String), String> {
    let requested = trade_date.trim();
    if requested.is_empty() {
        return Ok((4, 0, now, 1, beijing_date(now)));
    }
    Ok((4, beijing_midnight(requested)?, 0, 1, requested.to_owned()))
}

/// Previous settlement and trading day of a timeshare reply (frame `+0x3b`, `+0x2f`).
fn timeshare_header(reply: &crate::market::minute_response::MinuteResponse) -> (f64, Option<String>) {
    let settlement = reply
        .header
        .get(0x13..0x17)
        .map_or(0.0, |bytes| f64::from(f32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]])));
    let settlement = if settlement.is_finite() && settlement > 0.0 { settlement } else { 0.0 };
    (settlement, (reply.trade_time > 0).then(|| beijing_date(reply.trade_time)))
}

fn beijing_date(unix: i32) -> String {
    let days = (i64::from(unix) + 8 * 3600).div_euclid(86_400);
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    format!("{y:04}-{m:02}-{d:02}")
}

fn beijing_midnight(date: &str) -> Result<i32, String> {
    let mut parts = date.split('-');
    let year: i32 = parts
        .next()
        .and_then(|value| value.parse().ok())
        .ok_or_else(|| format!("分时日期 {date} 无法解析"))?;
    let month: u32 = parts
        .next()
        .and_then(|value| value.parse().ok())
        .ok_or_else(|| format!("分时日期 {date} 无法解析"))?;
    let day: u32 = parts
        .next()
        .and_then(|value| value.parse().ok())
        .ok_or_else(|| format!("分时日期 {date} 无法解析"))?;
    if parts.next().is_some() || !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return Err(format!("分时日期 {date} 无法解析"));
    }
    let days = days_from_civil(year, month, day);
    let unix = days
        .checked_mul(86_400)
        .and_then(|value| value.checked_sub(8 * 3600))
        .ok_or_else(|| format!("分时日期 {date} 超出时间字段"))?;
    i32::try_from(unix).map_err(|_| format!("分时日期 {date} 超出时间字段"))
}

fn days_from_civil(year: i32, month: u32, day: u32) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let yoe = year.rem_euclid(400) as u32;
    let mp = if month > 2 { month - 3 } else { month + 9 };
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    i64::from(era) * 146_097 + i64::from(doe) - 719_468
}
