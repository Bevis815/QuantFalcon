// SPDX-License-Identifier: GPL-3.0-only
//! Quote cache and watchlist. Live prices stay empty until a real feed writes them.

// The transport modules are independent of the UI connection path.
// `quote::connect` does not call them and remains fail-closed.
#[allow(dead_code)]
pub mod cache;
#[allow(dead_code)]
pub mod channel;
#[allow(dead_code)]
pub mod compression;
pub mod autologin;
pub mod calendar;
pub mod fingerprint;
pub mod live;
pub mod md5;
pub mod news;
#[allow(dead_code)]
pub mod consumption;
pub mod kaiping;
pub mod packet05;
pub mod option;
pub mod packet47;
#[allow(dead_code)]
pub mod reassembly;
#[allow(dead_code)]
pub mod request;
#[allow(dead_code)]
pub mod response;
#[allow(dead_code)]
pub mod state;
pub mod tas;
#[allow(dead_code)]
pub mod transport;

use crate::dynamic_quote::{self, FiveLevelRecord, SnapField};
use crate::error::CoreError;
use crate::log::{self, Level};
use crate::storage;
use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};

/// One watchlist row. Prices are absent until a feed writes them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuoteRow {
    pub symbol: String,
    pub name: String,
    pub last: Option<String>,
    pub bid: Option<String>,
    pub ask: Option<String>,
    pub change: Option<String>,
    pub open: Option<String>,
    pub high: Option<String>,
    pub low: Option<String>,
    pub volume: Option<String>,
    pub open_interest: Option<String>,
    pub bid_volume: Option<String>,
    pub ask_volume: Option<String>,
    pub settlement: Option<String>,
    pub previous_settlement: Option<String>,
    pub previous_close: Option<String>,
    pub today_delta_opi: Option<String>,
    pub delta_volume: Option<String>,
    pub delta_opi: Option<String>,
    pub source: QuoteSource,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QuoteSource {
    /// No market feed is attached. The UI must not invent prices.
    Disconnected,
    /// A local cache row written by an authorized feed or a unit-test fixture.
    Cache,
}

/// Five-level book. Empty until a feed writes levels.
#[derive(Debug, Clone, PartialEq)]
pub struct DepthLevel {
    pub price: Option<f64>,
    pub volume: Option<f64>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct DepthBook {
    pub symbol: String,
    pub bids: [DepthLevel; 5],
    pub asks: [DepthLevel; 5],
}

/// One trade print. Created only by a feed or a unit-test fixture.
#[allow(dead_code)]
#[derive(Debug, Clone, PartialEq)]
pub struct Tick {
    pub symbol: String,
    pub time_unix_ms: i64,
    pub price: f64,
    pub volume: f64,
    pub side: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct NamedQuote {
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
    pub today_delta_opi: Option<f64>,
    pub delta_volume: Option<f64>,
    pub delta_opi: Option<f64>,
    pub outer_volume: Option<f64>,
    pub inner_volume: Option<f64>,
    /// Week base chosen by `DeltaMethod.ini` from five-byte `0x76`/`0x77`/`0x78`.
    pub week_base: Option<f64>,
    /// Month base chosen by `DeltaMethod.ini` from five-byte `0x80`/`0x81`/`0x82`.
    pub month_base: Option<f64>,
    pub speed: Option<f64>,
    pub deposited: Option<f64>,
    pub fund_flow: Option<f64>,
    pub option_volume: Option<f64>,
    pub option_interest: Option<f64>,
    pub dynamic: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
struct CachedQuote {
    last: Option<f64>,
    bid: Option<f64>,
    ask: Option<f64>,
    change: Option<f64>,
    named: NamedQuote,
    book: DepthBook,
    snap: Vec<SnapField>,
    five_level: Vec<FiveLevelRecord>,
    /// Unnamed `0xF2` record kept after a local ingest. Business names stay unknown.
    depth_f2: Option<packet47::DepthRecordF2>,
}

#[derive(Default)]
struct QuoteState {
    watchlist: Vec<String>,
    cache: HashMap<String, CachedQuote>,
    loaded: bool,
}

static STATE: LazyLock<Mutex<QuoteState>> = LazyLock::new(|| Mutex::new(QuoteState::default()));

fn lock() -> std::sync::MutexGuard<'static, QuoteState> {
    STATE.lock().unwrap_or_else(|e| e.into_inner())
}

pub fn normalize_symbol(symbol: &str) -> Result<String, CoreError> {
    let trimmed = symbol.trim().to_ascii_uppercase();
    if trimmed.is_empty() {
        return Err(CoreError::invalid("quote", "symbol is empty"));
    }
    let ascii = trimmed.len() <= 32
        && trimmed
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '_' || c == '-');
    if ascii {
        return Ok(trimmed);
    }
    // FX, gold and some continuous contracts keep the Chinese CodeTable name as the symbol.
    let _ = crate::code_table::load_catalog();
    if let Some(record) = crate::code_table::lookup(symbol.trim()).or_else(|| crate::code_table::lookup(&trimmed)) {
        if !record.symbol.is_empty()
            && record.symbol.chars().count() <= 64
            && !record.symbol.chars().any(char::is_control)
        {
            return Ok(record.symbol);
        }
    }
    if trimmed.len() > 32 {
        return Err(CoreError::invalid("quote", "symbol is longer than 32 characters"));
    }
    Err(CoreError::invalid(
        "quote",
        "symbol may contain only letters, digits, '.', '_' and '-'",
    ))
}

/// Local K-line files are keyed by the CodeTable symbol. Some continuous
/// contracts have an empty `EName`, so that symbol is the Chinese name.
pub fn history_symbol(symbol: &str) -> Result<String, CoreError> {
    let trimmed = symbol.trim();
    if let Ok(normalized) = normalize_symbol(trimmed) {
        return Ok(normalized);
    }
    let _ = crate::code_table::load_catalog();
    if let Some(record) = crate::code_table::lookup(trimmed) {
        return Ok(record.symbol);
    }
    let hits: Vec<_> = crate::code_table::all_records()
        .into_iter()
        .filter(|record| record.name == trimmed)
        .collect();
    if hits.len() == 1 {
        return Ok(hits[0].symbol.clone());
    }
    Err(CoreError::invalid(
        "quote",
        "symbol may contain only letters, digits, '.', '_' and '-'",
    ))
}

fn format_price(value: Option<f64>) -> Option<String> {
    value.map(|price| format!("{price}"))
}

fn ensure_loaded(state: &mut QuoteState) -> Result<(), CoreError> {
    if state.loaded {
        return Ok(());
    }
    state.watchlist = storage::load_watchlist()?;
    state.loaded = true;
    Ok(())
}

pub fn load_watchlist() -> Result<Vec<String>, CoreError> {
    let mut state = lock();
    state.watchlist = storage::load_watchlist()?;
    state.loaded = true;
    Ok(state.watchlist.clone())
}

#[allow(dead_code)]
pub fn watchlist() -> Result<Vec<String>, CoreError> {
    let mut state = lock();
    ensure_loaded(&mut state)?;
    Ok(state.watchlist.clone())
}

pub fn add_watch(symbol: &str) -> Result<Vec<String>, CoreError> {
    let symbol = normalize_symbol(symbol)?;
    let mut state = lock();
    ensure_loaded(&mut state)?;
    if !state.watchlist.iter().any(|item| item == &symbol) {
        log::write(Level::Info, "quote", format!("watch {symbol}"));
        state.watchlist.push(symbol);
        storage::save_watchlist(&state.watchlist)?;
    }
    Ok(state.watchlist.clone())
}

pub fn remove_watch(symbol: &str) -> Result<Vec<String>, CoreError> {
    let symbol = normalize_symbol(symbol)?;
    let mut state = lock();
    ensure_loaded(&mut state)?;
    let before = state.watchlist.len();
    state.watchlist.retain(|item| item != &symbol);
    if state.watchlist.len() != before {
        storage::save_watchlist(&state.watchlist)?;
    }
    Ok(state.watchlist.clone())
}

pub fn clear_watchlist() -> Result<Vec<String>, CoreError> {
    let mut state = lock();
    state.watchlist.clear();
    state.loaded = true;
    storage::save_watchlist(&state.watchlist)?;
    Ok(Vec::new())
}

fn empty_book(symbol: &str) -> DepthBook {
    let empty = DepthLevel {
        price: None,
        volume: None,
    };
    DepthBook {
        symbol: symbol.to_owned(),
        bids: std::array::from_fn(|_| empty.clone()),
        asks: std::array::from_fn(|_| empty.clone()),
    }
}

pub fn snapshot() -> Result<Vec<QuoteRow>, CoreError> {
    let state = lock();
    Ok(state
        .watchlist
        .iter()
        .map(|symbol| {
            if let Some(cached) = state.cache.get(symbol) {
                QuoteRow {
                    symbol: symbol.clone(),
                    name: crate::code_table::display_name(symbol).unwrap_or_else(|| symbol.clone()),
                    last: format_price(cached.last),
                    bid: format_price(cached.bid),
                    ask: format_price(cached.ask),
                    change: format_price(cached.change),
                    open: cached.named.open.map(packet47::format_quote_price),
                    high: cached.named.high.map(packet47::format_quote_price),
                    low: cached.named.low.map(packet47::format_quote_price),
                    volume: cached.named.volume.map(packet47::format_quote_price),
                    open_interest: cached.named.open_interest.map(packet47::format_quote_price),
                    bid_volume: cached.named.bid_volume.map(packet47::format_quote_price),
                    ask_volume: cached.named.ask_volume.map(packet47::format_quote_price),
                    settlement: cached.named.settlement.map(packet47::format_quote_price),
                    previous_settlement: cached
                        .named
                        .previous_settlement
                        .map(packet47::format_quote_price),
                    previous_close: cached.named.previous_close.map(packet47::format_quote_price),
                    today_delta_opi: cached.named.today_delta_opi.map(packet47::format_quote_price),
                    delta_volume: cached.named.delta_volume.map(packet47::format_quote_price),
                    delta_opi: cached.named.delta_opi.map(packet47::format_quote_price),
                    source: QuoteSource::Cache,
                }
            } else {
                QuoteRow {
                    name: crate::code_table::display_name(symbol).unwrap_or_else(|| symbol.clone()),
                    symbol: symbol.clone(),
                    last: None,
                    bid: None,
                    ask: None,
                    change: None,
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
                    today_delta_opi: None,
                    delta_volume: None,
                    delta_opi: None,
                    source: QuoteSource::Disconnected,
                }
            }
        })
        .collect())
}

pub fn depth(symbol: &str) -> Result<DepthBook, CoreError> {
    let symbol = normalize_symbol(symbol)?;
    let state = lock();
    Ok(state
        .cache
        .get(&symbol)
        .map(|cached| cached.book.clone())
        .unwrap_or_else(|| empty_book(&symbol)))
}

/// Records a quote that an authorized feed already produced.
/// The TSX shell has no export that calls this.
#[allow(dead_code)]
pub fn ingest_quote(
    symbol: &str,
    last: Option<f64>,
    bid: Option<f64>,
    ask: Option<f64>,
    change: Option<f64>,
) -> Result<(), CoreError> {
    let symbol = normalize_symbol(symbol)?;
    let mut state = lock();
    let book = state
        .cache
        .get(&symbol)
        .map(|cached| cached.book.clone())
        .unwrap_or_else(|| empty_book(&symbol));
    let snap = state
        .cache
        .get(&symbol)
        .map(|cached| cached.snap.clone())
        .unwrap_or_default();
    let five_level = state
        .cache
        .get(&symbol)
        .map(|cached| cached.five_level.clone())
        .unwrap_or_default();
    let named = state
        .cache
        .get(&symbol)
        .map(|cached| cached.named.clone())
        .unwrap_or_default();
    let depth_f2 = state
        .cache
        .get(&symbol)
        .and_then(|cached| cached.depth_f2.clone());
    state.cache.insert(
        symbol,
        CachedQuote {
            last,
            bid,
            ask,
            change,
            named,
            book,
            snap,
            five_level,
            depth_f2,
        },
    );
    Ok(())
}

/// Applies confirmed 5-byte records into the local cache.
/// Named last/bid/ask stay empty: field business names are still UNKNOWN.
/// The TSX shell has no export that feeds live bytes.
#[allow(dead_code)]
pub fn ingest_dynamic_records(symbol: &str, bytes: &[u8]) -> Result<(), CoreError> {
    let symbol = normalize_symbol(symbol)?;
    let parsed = dynamic_quote::parse_records(bytes)?;
    let mut state = lock();
    let previous = state.cache.get(&symbol).cloned();
    state.cache.insert(
        symbol.clone(),
        CachedQuote {
            last: previous.as_ref().and_then(|row| row.last),
            bid: previous.as_ref().and_then(|row| row.bid),
            ask: previous.as_ref().and_then(|row| row.ask),
            change: previous.as_ref().and_then(|row| row.change),
            named: previous
                .as_ref()
                .map(|row| row.named.clone())
                .unwrap_or_default(),
            book: previous
                .as_ref()
                .map(|row| row.book.clone())
                .unwrap_or_else(|| empty_book(&symbol)),
            snap: parsed.snap,
            five_level: parsed.five_level,
            depth_f2: previous.as_ref().and_then(|row| row.depth_f2.clone()),
        },
    );
    Ok(())
}

/// Stores five-byte week, month, speed and capital fields beside the `0x47` cache.
pub fn remember_dynamic_fields(
    symbol: &str,
    week_base: Option<f64>,
    month_base: Option<f64>,
    speed: Option<f64>,
    deposited: Option<f64>,
    fund_flow: Option<f64>,
) {
    let Ok(symbol) = normalize_symbol(symbol) else {
        return;
    };
    let mut state = lock();
    let entry = state.cache.entry(symbol.clone()).or_insert_with(|| CachedQuote {
        last: None,
        bid: None,
        ask: None,
        change: None,
        named: NamedQuote::default(),
        book: empty_book(&symbol),
        snap: Vec::new(),
        five_level: Vec::new(),
        depth_f2: None,
    });
    if week_base.is_some() {
        entry.named.week_base = week_base;
    }
    if month_base.is_some() {
        entry.named.month_base = month_base;
    }
    if speed.is_some() {
        entry.named.speed = speed;
    }
    if deposited.is_some() {
        entry.named.deposited = deposited;
    }
    if fund_flow.is_some() {
        entry.named.fund_flow = fund_flow;
    }
}

/// Stores six-byte option volume and interest beside the `0x47` cache.
pub fn remember_option_fields(symbol: &str, option_volume: Option<f64>, option_interest: Option<f64>) {
    let Ok(symbol) = normalize_symbol(symbol) else {
        return;
    };
    let mut state = lock();
    let entry = state.cache.entry(symbol.clone()).or_insert_with(|| CachedQuote {
        last: None,
        bid: None,
        ask: None,
        change: None,
        named: NamedQuote::default(),
        book: empty_book(&symbol),
        snap: Vec::new(),
        five_level: Vec::new(),
        depth_f2: None,
    });
    if option_volume.is_some() {
        entry.named.option_volume = option_volume;
    }
    if option_interest.is_some() {
        entry.named.option_interest = option_interest;
    }
}

pub fn named_quote(symbol: &str) -> NamedQuote {
    let Ok(symbol) = normalize_symbol(symbol) else {
        return NamedQuote::default();
    };
    let state = lock();
    state
        .cache
        .get(&symbol)
        .map(|cached| cached.named.clone())
        .unwrap_or_default()
}

fn finite(value: f32) -> Option<f64> {
    value.is_finite().then_some(f64::from(value))
}

fn merge_snap(previous: &[SnapField], type_byte: u8, value: f32) -> Vec<SnapField> {
    let mut snap = previous.to_vec();
    let Some((name, offset, has_delta)) = dynamic_quote::snap_meta(type_byte) else {
        return snap;
    };
    if let Some(existing) = snap.iter_mut().find(|row| row.type_byte == type_byte) {
        if existing.value.to_bits() != value.to_bits() {
            existing.delta = if has_delta {
                Some(value - existing.value)
            } else {
                None
            };
            existing.value = value;
        }
    } else {
        snap.push(SnapField {
            type_byte,
            name,
            offset,
            value,
            delta: None,
        });
    }
    snap
}

fn cached_or_empty(previous: Option<&CachedQuote>, symbol: &str) -> CachedQuote {
    previous.cloned().unwrap_or_else(|| CachedQuote {
        last: None,
        bid: None,
        ask: None,
        change: None,
        named: NamedQuote::default(),
        book: empty_book(symbol),
        snap: Vec::new(),
        five_level: Vec::new(),
        depth_f2: None,
    })
}

/// Ingest a local old-format quote frame into the cache.
/// The TSX shell has no export that feeds live bytes, and this function does not open a socket.
pub fn ingest_local_quote_frame(bytes: &[u8]) -> Result<usize, CoreError> {
    match packet47::decode_old_frame(bytes)? {
        packet47::LocalQuotePacket::Quotes47(records) => ingest_quote47_records(&records),
        packet47::LocalQuotePacket::Depth42(records) => ingest_depth42_records(&records),
        packet47::LocalQuotePacket::DepthF2(records) => ingest_depth_f2_records(&records),
        packet47::LocalQuotePacket::DepthE0 { records } => Ok(records),
        packet47::LocalQuotePacket::Other { .. } => {
            Err(CoreError::invalid("quote", "本地帧不是已核对的行情包"))
        }
    }
}

/// Ingest a local `0x47` frame into the quote cache.
/// The TSX shell has no export that feeds live bytes, and this function does not open a socket.
pub fn ingest_quote47_frame(bytes: &[u8]) -> Result<usize, CoreError> {
    let packet = packet47::decode_old_frame(bytes)?;
    let packet47::LocalQuotePacket::Quotes47(records) = packet else {
        return Err(CoreError::invalid("quote", "本地帧不是 0x47"));
    };
    ingest_quote47_records(&records)
}

fn ingest_quote47_records(records: &[packet47::QuoteRecord47]) -> Result<usize, CoreError> {
    let mut applied = 0usize;
    for record in records {
        let Some(symbol) = packet47::symbol_for_key(record.market, record.name_id) else {
            continue;
        };
        let symbol = normalize_symbol(&symbol)?;
        let mut named = NamedQuote {
            last: finite(record.last),
            bid: finite(record.bid),
            ask: finite(record.ask),
            open: finite(record.open),
            high: finite(record.high),
            low: finite(record.low),
            volume: finite(record.volume),
            open_interest: finite(record.open_interest),
            bid_volume: finite(record.bid_volume),
            ask_volume: finite(record.ask_volume),
            settlement: finite(record.settlement),
            previous_settlement: finite(record.previous_settlement),
            previous_close: finite(record.previous_close),
            average_price: finite(record.average_price),
            today_delta_opi: finite(record.today_delta_opi),
            delta_volume: finite(record.delta_volume),
            delta_opi: finite(record.delta_opi),
            outer_volume: finite(record.bid_volume_total),
            inner_volume: finite(record.ask_volume_total),
            ..NamedQuote::default()
        };
        let mut state = lock();
        let previous = state.cache.get(&symbol).cloned();
        if !packet47::copies_average(record.market, record.name_id) {
            named.average_price = previous.as_ref().and_then(|row| row.named.average_price);
        }
        // `0x47` does not carry week, month, speed or capital. Keep the last five-byte values.
        if let Some(previous) = previous.as_ref() {
            named.week_base = previous.named.week_base;
            named.month_base = previous.named.month_base;
            named.speed = previous.named.speed;
            named.deposited = previous.named.deposited;
            named.fund_flow = previous.named.fund_flow;
            named.option_volume = previous.named.option_volume;
            named.option_interest = previous.named.option_interest;
        }
        state.cache.insert(
            symbol.clone(),
            CachedQuote {
                last: named.last,
                bid: named.bid,
                ask: named.ask,
                change: previous.as_ref().and_then(|row| row.change),
                named,
                book: previous
                    .as_ref()
                    .map(|row| row.book.clone())
                    .unwrap_or_else(|| empty_book(&symbol)),
                snap: previous
                    .as_ref()
                    .map(|row| row.snap.clone())
                    .unwrap_or_default(),
                five_level: previous
                    .as_ref()
                    .map(|row| row.five_level.clone())
                    .unwrap_or_default(),
                depth_f2: previous.as_ref().and_then(|row| row.depth_f2.clone()),
            },
        );
        applied += 1;
    }
    Ok(applied)
}

fn ingest_depth42_records(records: &[packet47::DepthRecord42]) -> Result<usize, CoreError> {
    let mut applied = 0usize;
    for record in records {
        let Some(symbol) = packet47::symbol_for_key(record.market, record.name_id) else {
            continue;
        };
        let symbol = normalize_symbol(&symbol)?;
        let mut state = lock();
        let mut cached = cached_or_empty(state.cache.get(&symbol), &symbol);
        for slot in &record.slots {
            cached.snap = merge_snap(&cached.snap, slot.type_byte, slot.value);
        }
        state.cache.insert(symbol, cached);
        applied += 1;
    }
    Ok(applied)
}

fn ingest_depth_f2_records(records: &[packet47::DepthRecordF2]) -> Result<usize, CoreError> {
    let mut applied = 0usize;
    for record in records {
        let Some(symbol) = packet47::symbol_for_key(record.market, record.name_id) else {
            continue;
        };
        let symbol = normalize_symbol(&symbol)?;
        let mut state = lock();
        let mut cached = cached_or_empty(state.cache.get(&symbol), &symbol);
        cached.depth_f2 = Some(record.clone());
        state.cache.insert(symbol, cached);
        applied += 1;
    }
    Ok(applied)
}

pub fn snap_fields(symbol: &str) -> Result<Vec<SnapField>, CoreError> {
    let symbol = normalize_symbol(symbol)?;
    let state = lock();
    Ok(state
        .cache
        .get(&symbol)
        .map(|cached| cached.snap.clone())
        .unwrap_or_default())
}

pub fn depth_f2(symbol: &str) -> Result<Option<packet47::DepthRecordF2>, CoreError> {
    let symbol = normalize_symbol(symbol)?;
    let state = lock();
    Ok(state.cache.get(&symbol).and_then(|cached| cached.depth_f2.clone()))
}

pub fn five_level_slots(symbol: &str) -> Result<Vec<FiveLevelRecord>, CoreError> {
    let symbol = normalize_symbol(symbol)?;
    let state = lock();
    Ok(state
        .cache
        .get(&symbol)
        .map(|cached| cached.five_level.clone())
        .unwrap_or_default())
}

/// Why `connect` returns before any network call.
///
/// The function has no branch that reads an address, a port, or a socket.
/// The failure is the unconditional return below.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConnectFailure {
    pub first_failure: &'static str,
    pub socket_attempted: bool,
    pub address_initialized: bool,
    pub port_initialized: bool,
    pub protocol_implemented: bool,
    pub authorized_feed_wired: bool,
    pub missing_local_config_checked: bool,
    pub runtime_network_error_observed: bool,
    pub logic_error: bool,
}

pub fn connect_failure() -> ConnectFailure {
    ConnectFailure {
        first_failure: "quote::connect returns NotConnected unconditionally",
        socket_attempted: false,
        address_initialized: false,
        port_initialized: false,
        protocol_implemented: false,
        authorized_feed_wired: false,
        missing_local_config_checked: false,
        runtime_network_error_observed: false,
        logic_error: false,
    }
}

pub fn connect() -> Result<(), CoreError> {
    let failure = connect_failure();
    log::write(
        Level::Warn,
        "quote",
        format!(
            "connect requested; no authorized quote feed is wired; {}",
            failure.first_failure
        ),
    );
    Err(CoreError::not_connected(
        "quote",
        "行情通道尚未接入。本地已能解析 0x47、0x42 和 0xF2 记录，实时连接仍失败关闭，界面不会填入模拟成交价。",
    ))
}

#[cfg(test)]
pub fn reset_for_tests() {
    let mut state = lock();
    state.watchlist.clear();
    state.cache.clear();
    state.loaded = false;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn watchlist_is_unique_and_prices_stay_empty() {
        let _guard = storage::test_guard();
        storage::reset_for_tests();
        reset_for_tests();
        add_watch(" rb2505 ").unwrap();
        add_watch("RB2505").unwrap();
        let rows = snapshot().unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].symbol, "RB2505");
        assert!(rows[0].last.is_none());
        assert_eq!(rows[0].source, QuoteSource::Disconnected);
        remove_watch("rb2505").unwrap();
        assert!(snapshot().unwrap().is_empty());
        storage::reset_for_tests();
    }

    #[test]
    fn connect_does_not_invent_a_live_session() {
        let _guard = storage::test_guard();
        let err = connect().unwrap_err();
        assert!(matches!(err, CoreError::NotConnected { .. }));
    }

    #[test]
    fn connect_failure_is_unconditional_before_socket_creation() {
        let _guard = storage::test_guard();
        let failure = connect_failure();
        assert_eq!(
            failure.first_failure,
            "quote::connect returns NotConnected unconditionally"
        );
        assert!(!failure.socket_attempted);
        assert!(!failure.address_initialized);
        assert!(!failure.port_initialized);
        assert!(!failure.protocol_implemented);
        assert!(!failure.authorized_feed_wired);
        assert!(!failure.missing_local_config_checked);
        assert!(!failure.runtime_network_error_observed);
        assert!(!failure.logic_error);

        let err = connect().unwrap_err();
        match err {
            CoreError::NotConnected { module, message } => {
                assert_eq!(module, "quote");
                assert!(message.contains("实时连接仍失败关闭"));
            }
            other => panic!("unexpected connect result: {other:?}"),
        }
        assert_eq!(crate::account::network_status(), "disconnected");
        let again = connect().unwrap_err();
        assert!(matches!(again, CoreError::NotConnected { .. }));
        assert_eq!(connect_failure(), failure);
    }

    #[test]
    fn local_config_has_no_quote_endpoint_and_connect_does_not_read_it() {
        let config = crate::account::config();
        assert_eq!(config.theme, "system");
        assert!(config.paper_trading);
        assert!(!connect_failure().missing_local_config_checked);
        let rows = {
            let _guard = storage::test_guard();
            reset_for_tests();
            assert!(connect().is_err());
            snapshot().unwrap()
        };
        assert!(rows.iter().all(|row| row.last.is_none()));
    }

    #[test]
    fn cache_returns_only_rows_a_feed_wrote() {
        let _guard = storage::test_guard();
        storage::reset_for_tests();
        reset_for_tests();
        add_watch("RB2505").unwrap();
        ingest_quote("RB2505", Some(3500.0), Some(3499.0), Some(3501.0), Some(10.0)).unwrap();
        let rows = snapshot().unwrap();
        assert_eq!(rows[0].last.as_deref(), Some("3500"));
        assert_eq!(rows[0].source, QuoteSource::Cache);
        let book = depth("RB2505").unwrap();
        assert!(book.bids[0].price.is_none());
        reset_for_tests();
        storage::reset_for_tests();
    }

    #[test]
    fn dynamic_records_fill_unnamed_slots_not_named_prices() {
        let _guard = storage::test_guard();
        storage::reset_for_tests();
        reset_for_tests();
        add_watch("J2701").unwrap();
        let mut bytes = Vec::new();
        bytes.push(0x4a);
        bytes.extend_from_slice(&12.5f32.to_le_bytes());
        bytes.push(0xc8);
        bytes.extend_from_slice(&9.0f32.to_le_bytes());
        ingest_dynamic_records("J2701", &bytes).unwrap();
        let rows = snapshot().unwrap();
        assert!(rows[0].last.is_none());
        assert_eq!(snap_fields("J2701").unwrap()[0].name, "FIELD_UNKNOWN_4A");
        assert_eq!(five_level_slots("J2701").unwrap()[0].slot_offset, 0x40d98);
        assert!(depth("J2701").unwrap().bids[0].price.is_none());
        reset_for_tests();
        storage::reset_for_tests();
    }

    #[test]
    fn local_quote47_frame_fills_named_cache_without_connecting() {
        let _guard = storage::test_guard();
        let _catalog = crate::code_table::test_guard();
        storage::reset_for_tests();
        reset_for_tests();
        if crate::code_table::load_catalog().unwrap_or(0) == 0 {
            return;
        }
        if crate::quote::packet47::symbol_for_key(3, 58201).is_none() {
            return;
        }
        let mut record = vec![0u8; packet47::RECORD_LEN];
        record[0] = 3;
        record[1..3].copy_from_slice(&58201u16.to_le_bytes());
        record[0x10..0x14].copy_from_slice(&2325.5f32.to_le_bytes());
        record[0x24..0x28].copy_from_slice(&2325.0f32.to_le_bytes());
        record[0x2c..0x30].copy_from_slice(&2326.0f32.to_le_bytes());
        record[0x04..0x08].copy_from_slice(&2325.0f32.to_le_bytes());
        let mut frame = vec![0x3a, 0x47];
        frame.extend_from_slice(&(record.len() as u16).to_le_bytes());
        frame.extend_from_slice(&record);
        assert_eq!(ingest_quote47_frame(&frame).unwrap(), 1);
        let named = named_quote("J2701");
        assert_eq!(named.last, Some(2325.5));
        assert_eq!(named.bid, Some(2325.0));
        assert_eq!(named.open, Some(2325.0));
        assert!(connect().is_err());
        reset_for_tests();
        storage::reset_for_tests();
    }

    #[test]
    fn local_depth42_and_f2_fill_unnamed_cache_without_connecting() {
        let _guard = storage::test_guard();
        let _catalog = crate::code_table::test_guard();
        storage::reset_for_tests();
        reset_for_tests();
        if crate::code_table::load_catalog().unwrap_or(0) == 0 {
            return;
        }
        if crate::quote::packet47::symbol_for_key(3, 58201).is_none() {
            return;
        }
        let mut record42 = vec![0u8; packet47::DEPTH_42_LEN];
        record42[0] = 3;
        record42[1..3].copy_from_slice(&58201u16.to_le_bytes());
        record42[0x08..0x0c].copy_from_slice(&11.5f32.to_le_bytes());
        let mut frame42 = vec![0x3a, 0x42];
        frame42.extend_from_slice(&(record42.len() as u16).to_le_bytes());
        frame42.extend_from_slice(&record42);
        assert_eq!(ingest_local_quote_frame(&frame42).unwrap(), 1);
        let snap = snap_fields("J2701").unwrap();
        assert_eq!(snap[0].name, "FIELD_UNKNOWN_4A");
        assert_eq!(snap[0].value, 11.5);
        assert!(named_quote("J2701").last.is_none());

        let mut record_f2 = vec![0u8; packet47::DEPTH_F2_LEN];
        record_f2[0] = 3;
        record_f2[1..3].copy_from_slice(&58201u16.to_le_bytes());
        record_f2[0x48..0x4c].copy_from_slice(&0xaabbccddu32.to_le_bytes());
        let mut frame_f2 = vec![0x3a, 0xf2];
        frame_f2.extend_from_slice(&(record_f2.len() as u16).to_le_bytes());
        frame_f2.extend_from_slice(&record_f2);
        assert_eq!(ingest_local_quote_frame(&frame_f2).unwrap(), 1);
        assert_eq!(depth_f2("J2701").unwrap().unwrap().tail[0], 0xaabbccdd);
        assert!(connect().is_err());
        reset_for_tests();
        storage::reset_for_tests();
    }
}
