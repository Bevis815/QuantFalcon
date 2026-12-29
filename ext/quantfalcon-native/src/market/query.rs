// SPDX-License-Identifier: GPL-3.0-only

pub(crate) mod bridge;
pub(crate) mod directory;
#[allow(dead_code)]
pub(crate) mod historical_provider;
#[cfg(test)]
mod tests;

use super::domain::{
    admission::{
        Authorization, DataMode, MarketDataSource, OriginEvidence, Provenance, ProviderId,
        ProviderSession, SessionKey, Sourced,
    },
    *,
};
use super::minute_history_cache::{self, TimeshareSource};
use crate::kline::Period;
use crate::{historical_data, kline, quote, storage};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::str::FromStr;
use std::sync::{LazyLock, Mutex};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum QueryErrorCode {
    InvalidArgument,
    UnknownInstrument,
    AmbiguousInstrument,
    NoProvider,
    NotConnected,
    Unauthorized,
    InvalidData,
    Storage,
    InactiveGeneration,
    ProviderMismatch,
    NonRealtimeSource,
    UnsupportedCapability,
    Cancelled,
}

impl QueryErrorCode {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::InvalidArgument => "InvalidArgument",
            Self::UnknownInstrument => "UnknownInstrument",
            Self::AmbiguousInstrument => "AmbiguousInstrument",
            Self::NoProvider => "NoProvider",
            Self::NotConnected => "NotConnected",
            Self::Unauthorized => "Unauthorized",
            Self::InvalidData => "InvalidData",
            Self::Storage => "Storage",
            Self::InactiveGeneration => "InactiveGeneration",
            Self::ProviderMismatch => "ProviderMismatch",
            Self::NonRealtimeSource => "NonRealtimeSource",
            Self::UnsupportedCapability => "UnsupportedCapability",
            Self::Cancelled => "Cancelled",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct QueryError {
    pub(crate) code: QueryErrorCode,
    pub(crate) message: String,
}

impl QueryError {
    pub(crate) fn new(code: QueryErrorCode, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum QueryResult<T> {
    Data {
        value: T,
        source: String,
        mode: String,
        provider: String,
    },
    NoData {
        reason: String,
    },
    Unverified {
        value: T,
        location: String,
        reason: String,
    },
    Error(QueryError),
}

impl<T> QueryResult<T> {
    pub(crate) fn kind(&self) -> &'static str {
        match self {
            Self::Data { .. } => "Data",
            Self::NoData { .. } => "NoData",
            Self::Unverified { .. } => "Unverified",
            Self::Error(_) => "Error",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum QuoteSelection {
    Realtime,
    TestData,
    Replay,
}

#[derive(Debug, Clone)]
struct StoredQuote {
    provider: String,
    generation: u64,
    instrument: InstrumentKey,
    snapshot: Sourced<QuoteSnapshot>,
}

/// Session identity issued by the query engine. Callers cannot construct one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SessionHandle {
    provider: ProviderId,
    generation: u64,
}

impl SessionHandle {
    #[cfg(test)]
    pub(crate) fn generation(&self) -> u64 {
        self.generation
    }
}

#[derive(Debug, Clone)]
pub(crate) struct ProviderEvent {
    pub(crate) session: SessionHandle,
    pub(crate) provider: String,
    pub(crate) instrument: InstrumentKey,
    pub(crate) snapshot: Sourced<QuoteSnapshot>,
}

struct EngineSession {
    session: ProviderSession,
    active_generation: Option<u64>,
}

#[derive(Default)]
struct FacadeState {
    sessions: HashMap<String, EngineSession>,
    /// Last generation issued for each provider, including revoked generations.
    issued_generations: HashMap<String, u64>,
    /// Historical provider session. Kept apart from realtime provider sessions.
    historical_session: Option<EngineSession>,
    historical_closed: bool,
    cancelled_queries: std::collections::HashSet<String>,
    quotes: Vec<StoredQuote>,
    #[cfg(test)]
    disconnect_steps: Vec<&'static str>,
    #[cfg(test)]
    directory: Option<Vec<directory::DirectoryEntry>>,
    subscription_requests: u64,
}

static STATE: LazyLock<Mutex<FacadeState>> = LazyLock::new(|| Mutex::new(FacadeState::default()));

fn lock() -> std::sync::MutexGuard<'static, FacadeState> {
    STATE.lock().unwrap_or_else(|error| error.into_inner())
}

fn mode_name(mode: DataMode) -> String {
    match mode {
        DataMode::Native => "Native".into(),
        DataMode::Replay { run_id } => format!("Replay:{run_id}"),
        DataMode::Fixture => "Fixture".into(),
    }
}

fn source_name(source: MarketDataSource) -> &'static str {
    match source {
        MarketDataSource::TestData => "TestData",
        MarketDataSource::LivePush => "LivePush",
        MarketDataSource::HistoricalNetwork => "HistoricalNetwork",
        MarketDataSource::LocalFile => "LocalFile",
        MarketDataSource::LocalHistoricalMemoryCache => "LocalHistoricalMemoryCache",
    }
}

fn directory_entries() -> Vec<directory::DirectoryEntry> {
    #[cfg(test)]
    if let Some(entries) = lock().directory.clone() {
        return entries;
    }
    static LOADED: LazyLock<Mutex<Option<Vec<directory::DirectoryEntry>>>> =
        LazyLock::new(|| Mutex::new(None));
    let mut cached = LOADED.lock().unwrap_or_else(|error| error.into_inner());
    if let Some(entries) = cached.as_ref() {
        if !entries.is_empty() {
            return entries.clone();
        }
    }
    let entries = directory::load();
    if !entries.is_empty() {
        *cached = Some(entries.clone());
    }
    entries
}

pub(crate) fn resolve_instrument(
    symbol: &str,
    exchange: Option<&str>,
) -> Result<InstrumentKey, QueryError> {
    let entries = directory_entries();
    let requested = symbol.trim();
    let symbol = match Symbol::new(requested) {
        Ok(symbol) => symbol,
        Err(_) => {
            let mut matched: Vec<String> = entries
                .iter()
                .filter(|entry| entry.symbol == requested || entry.name == requested)
                .map(|entry| entry.symbol.clone())
                .collect();
            matched.sort();
            matched.dedup();
            if matched.len() != 1 {
                return Err(QueryError::new(
                    QueryErrorCode::InvalidArgument,
                    "合约代码无效",
                ));
            }
            Symbol::from_directory(&matched[0])
                .map_err(|_| QueryError::new(QueryErrorCode::InvalidArgument, "合约代码无效"))?
        }
    };
    let exchange = match exchange.map(str::trim).filter(|value| !value.is_empty()) {
        Some(value) => Some(
            Exchange::new(value)
                .map_err(|_| QueryError::new(QueryErrorCode::InvalidArgument, "交易所代码无效"))?,
        ),
        None => None,
    };
    let keys: Vec<InstrumentKey> = entries
        .iter()
        .filter(|entry| entry.symbol.eq_ignore_ascii_case(symbol.as_str()))
        .filter_map(|entry| {
            Some(InstrumentKey {
                exchange: Exchange::new(&entry.exchange).ok()?,
                symbol: Symbol::from_directory(&entry.symbol).ok()?,
            })
        })
        .collect();
    let canonical = keys
        .iter()
        .find(|key| key.symbol.as_str().eq_ignore_ascii_case(symbol.as_str()))
        .map(|key| key.symbol.clone())
        .unwrap_or(symbol);
    match InstrumentKey::resolve(&canonical, exchange.as_ref(), keys.iter()) {
        Ok(key) => Ok(key),
        Err(DomainError::AmbiguousInstrument) => Err(QueryError::new(
            QueryErrorCode::AmbiguousInstrument,
            "同一合约代码对应多个交易所，请指定交易所",
        )),
        Err(DomainError::UnknownInstrument) => Err(QueryError::new(
            QueryErrorCode::UnknownInstrument,
            "合约不在本地目录中",
        )),
        Err(error) => Err(QueryError::new(
            QueryErrorCode::InvalidArgument,
            error.to_string(),
        )),
    }
}

fn decimal_from_float(value: f64) -> Option<Decimal> {
    if !value.is_finite() {
        return None;
    }
    Decimal::from_str(&value.to_string()).ok()
}

fn decimal_text(value: Option<Decimal>) -> Value {
    value
        .map(|value| Value::String(value.to_string()))
        .unwrap_or(Value::Null)
}

fn float_text(value: Option<f64>) -> Value {
    decimal_text(value.and_then(decimal_from_float))
}

fn level_json(level: Option<Level>) -> Value {
    match level {
        Some(level) => json!({
            "price": level.price.to_string(),
            "volume": decimal_text(level.volume),
        }),
        None => Value::Null,
    }
}

pub(crate) fn quote_json(snapshot: &QuoteSnapshot) -> Value {
    let tick = snapshot.tick.as_ref().map(|tick| {
        json!({
            "last_price": decimal_text(tick.last_price),
            "volume": decimal_text(tick.volume),
            "volume_kind": tick.volume_kind.map(|kind| match kind {
                VolumeKind::Trade => "Trade",
                VolumeKind::SessionCumulative => "SessionCumulative",
            }),
            "open_interest": decimal_text(tick.open_interest),
            "bid": level_json(tick.bid),
            "ask": level_json(tick.ask),
            "exchange_timestamp_ms": tick.exchange_timestamp.map(|time| time.as_unix_millis().to_string()),
            "receive_timestamp_ms": tick.receive_timestamp.map(|time| time.as_unix_millis().to_string()),
        })
    });
    let depth = snapshot.depth.as_ref().map(|depth| {
        json!({
            "bids": depth.bids.iter().map(|level| level_json(*level)).collect::<Vec<_>>(),
            "asks": depth.asks.iter().map(|level| level_json(*level)).collect::<Vec<_>>(),
        })
    });
    let statistics = snapshot.statistics.as_ref().map(|stats| {
        json!({
            "trading_date": stats.trading_date.to_string(),
            "open": decimal_text(stats.open),
            "high": decimal_text(stats.high),
            "low": decimal_text(stats.low),
            "close": decimal_text(stats.close),
            "previous_close": decimal_text(stats.previous_close),
            "previous_settlement": decimal_text(stats.previous_settlement),
            "settlement": decimal_text(stats.settlement),
            "cumulative_volume": decimal_text(stats.cumulative_volume),
            "open_interest": decimal_text(stats.open_interest),
        })
    });
    json!({
        "exchange": snapshot.instrument.exchange.as_str(),
        "symbol": snapshot.instrument.symbol.as_str(),
        "tick": tick,
        "depth": depth,
        "statistics": statistics,
    })
}

fn legacy_quote(key: &InstrumentKey) -> Option<Value> {
    let symbol = key.symbol.as_str();
    let row = quote::snapshot()
        .ok()?
        .into_iter()
        .find(|row| row.symbol.eq_ignore_ascii_case(symbol))?;
    let book = quote::depth(symbol).ok();
    let fields = quote::snap_fields(symbol).unwrap_or_default();
    let slots = quote::five_level_slots(symbol).unwrap_or_default();
    let has_price = row.last.is_some() || row.bid.is_some() || row.ask.is_some();
    let has_book = book.as_ref().is_some_and(|book| {
        book.bids
            .iter()
            .chain(book.asks.iter())
            .any(|level| level.price.is_some() || level.volume.is_some())
    });
    if !has_price && !has_book && fields.is_empty() && slots.is_empty() {
        return None;
    }
    let parse = |value: &Option<String>| value.as_deref().and_then(|text| text.parse::<f64>().ok());
    Some(json!({
        "exchange": key.exchange.as_str(),
        "symbol": symbol,
        "last": float_text(parse(&row.last)),
        "bid": float_text(parse(&row.bid)),
        "ask": float_text(parse(&row.ask)),
        "change": float_text(parse(&row.change)),
        "legacy_source": match row.source {
            quote::QuoteSource::Disconnected => "disconnected",
            quote::QuoteSource::Cache => "cache",
        },
        "depth": book.map(|book| json!({
            "bids": book.bids.iter().map(|level| json!({"price": float_text(level.price), "volume": float_text(level.volume)})).collect::<Vec<_>>(),
            "asks": book.asks.iter().map(|level| json!({"price": float_text(level.price), "volume": float_text(level.volume)})).collect::<Vec<_>>(),
        })),
        "unnamed_fields": fields.len() + slots.len(),
    }))
}

fn selection_matches(selection: QuoteSelection, provenance: &Provenance) -> bool {
    match selection {
        QuoteSelection::Realtime => {
            provenance.source() == MarketDataSource::LivePush && provenance.mode() == DataMode::Native
        }
        QuoteSelection::TestData => provenance.source() == MarketDataSource::TestData,
        QuoteSelection::Replay => matches!(provenance.mode(), DataMode::Replay { .. }),
    }
}

pub(crate) fn get_quote(
    symbol: &str,
    exchange: Option<&str>,
    provider: Option<&str>,
    selection: QuoteSelection,
) -> QueryResult<Value> {
    let key = match resolve_instrument(symbol, exchange) {
        Ok(key) => key,
        Err(error) => return QueryResult::Error(error),
    };
    let state = lock();
    if let Some(provider) = provider {
        let Some(engine_session) = state.sessions.get(provider) else {
            return QueryResult::Error(QueryError::new(
                QueryErrorCode::NoProvider,
                format!("没有 Provider {provider}"),
            ));
        };
        let session = &engine_session.session;
        if selection == QuoteSelection::Realtime {
            if engine_session.active_generation.is_none() {
                return QueryResult::Error(QueryError::new(
                    QueryErrorCode::NotConnected,
                    "行情源已断开，实时快照已失效",
                ));
            }
            if session.readiness() == super::domain::admission::ProviderReadiness::Closed {
                return QueryResult::Error(QueryError::new(
                    QueryErrorCode::NotConnected,
                    "行情源已断开，实时快照已失效",
                ));
            }
            if let Err(error) = session.confirmed_live_push() {
                let code = match error {
                    DomainError::Unauthorized => QueryErrorCode::Unauthorized,
                    DomainError::InactiveGeneration => QueryErrorCode::NotConnected,
                    _ => QueryErrorCode::NotConnected,
                };
                return QueryResult::Error(QueryError::new(code, "Provider 未取得实时行情授权或尚未就绪"));
            }
        }
        let found = state.quotes.iter().rev().find(|stored| {
            stored.provider == provider
                && stored.instrument == key
                && Some(stored.generation) == engine_session.active_generation
                && selection_matches(selection, stored.snapshot.provenance())
        });
        return match found {
            Some(stored) => {
                if selection == QuoteSelection::Realtime
                    && stored.snapshot.validate_realtime(session).is_err()
                {
                    return QueryResult::Error(QueryError::new(
                        QueryErrorCode::NonRealtimeSource,
                        "快照不满足实时来源条件",
                    ));
                }
                QueryResult::Data {
                    value: quote_json(stored.snapshot.value()),
                    source: source_name(stored.snapshot.provenance().source()).into(),
                    mode: mode_name(stored.snapshot.provenance().mode()),
                    provider: provider.into(),
                }
            }
            None => QueryResult::NoData {
                reason: "该 Provider 当前会话没有符合所选来源的快照".into(),
            },
        };
    }
    drop(state);

    if selection == QuoteSelection::Realtime {
        if let Some(value) = legacy_quote(&key) {
            return QueryResult::Unverified {
                value,
                location: "quote::STATE.cache".into(),
                reason: "旧缓存有记录，但没有来源证明，来源未核实".into(),
            };
        }
        match storage::load_ticks(key.symbol.as_str()) {
            Ok(ticks) if !ticks.is_empty() => {
                return QueryResult::Unverified {
                    value: json!({
                        "exchange": key.exchange.as_str(),
                        "symbol": key.symbol.as_str(),
                        "ticks": ticks.iter().map(|tick| json!({
                            "time_unix_ms": tick.time_unix_ms.to_string(),
                            "price": float_text(Some(tick.price)),
                            "volume": float_text(Some(tick.volume)),
                        })).collect::<Vec<_>>(),
                    }),
                    location: "SQLite ticks".into(),
                    reason: "SQLite 中有 Tick 记录，但没有来源证明，来源未核实；历史 Tick 不作为实时 Tick".into(),
                };
            }
            Err(error) => {
                return QueryResult::Error(QueryError::new(QueryErrorCode::Storage, error.to_string()));
            }
            Ok(_) => {}
        }
    }
    let state = lock();
    if state.sessions.is_empty() {
        if selection == QuoteSelection::Realtime {
            return QueryResult::Error(QueryError::new(
                QueryErrorCode::NoProvider,
                "没有已注册的行情 Provider，实时行情未连接",
            ));
        }
        return QueryResult::NoData {
            reason: "没有符合所选来源的快照".into(),
        };
    }
    let providers: Vec<&String> = state
        .quotes
        .iter()
        .filter(|stored| {
            stored.instrument == key && selection_matches(selection, stored.snapshot.provenance())
        })
        .map(|stored| &stored.provider)
        .collect();
    if providers.iter().any(|provider| providers.iter().any(|other| other != provider)) {
        return QueryResult::Error(QueryError::new(
            QueryErrorCode::ProviderMismatch,
            "多个 Provider 都有该合约的数据，请指定 Provider",
        ));
    }
    if state.sessions.len() > 1 && provider.is_none() {
        return QueryResult::Error(QueryError::new(
            QueryErrorCode::ProviderMismatch,
            "存在多个 Provider，请指定 Provider",
        ));
    }
    let only = state.sessions.keys().next().cloned().unwrap_or_default();
    drop(state);
    get_quote(symbol, exchange, Some(&only), selection)
}

fn kline_json(key: &InstrumentKey, period: Period, bars: &[kline::Bar]) -> Value {
    json!({
        "exchange": key.exchange.as_str(),
        "symbol": key.symbol.as_str(),
        "period": period.as_str(),
        "bars": bars.iter().map(|bar| json!({
            "time_unix_seconds": bar.time_unix.to_string(),
            "open": float_text(Some(bar.open)),
            "high": float_text(Some(bar.high)),
            "low": float_text(Some(bar.low)),
            "close": float_text(Some(bar.close)),
            "volume": float_text(Some(bar.volume)),
            "open_interest": float_text(Some(bar.open_interest)),
        })).collect::<Vec<_>>(),
    })
}

/// Historical K-line query through HistoricalProvider. SQLite rows without
/// provenance remain `Unverified`.
pub(crate) fn get_klines(
    symbol: &str,
    exchange: Option<&str>,
    period: &str,
) -> QueryResult<Value> {
    get_klines_range(symbol, exchange, period, None, None, 0, None, "")
}

/// Historical K-line query with the half-open range `[from, to)`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn get_klines_range(
    symbol: &str,
    exchange: Option<&str>,
    period: &str,
    from: Option<i64>,
    to: Option<i64>,
    offset: usize,
    limit: Option<usize>,
    request_id: &str,
) -> QueryResult<Value> {
    if historical_query_cancelled(request_id) {
        return QueryResult::Error(QueryError::new(
            QueryErrorCode::Cancelled,
            "历史 K 线查询已取消",
        ));
    }
    let session = match historical_session_for_query() {
        Ok(session) => session,
        Err(error) => return QueryResult::Error(error),
    };
    let mut query = historical_provider::KlineQuery::new(symbol, exchange, period);
    query.start = from;
    query.end = to;
    query.offset = offset;
    query.limit = limit;
    let result = historical_provider::HistoricalProvider::new().get_klines(&session, &query);
    if historical_query_cancelled(request_id) {
        return QueryResult::Error(QueryError::new(
            QueryErrorCode::Cancelled,
            "历史 K 线查询已取消",
        ));
    }
    result
}

#[allow(dead_code)]
fn legacy_get_klines(
    symbol: &str,
    exchange: Option<&str>,
    period: &str,
) -> QueryResult<Value> {
    let key = match resolve_instrument(symbol, exchange) {
        Ok(key) => key,
        Err(error) => return QueryResult::Error(error),
    };
    let period = match kline::parse_period(period) {
        Ok(period) => period,
        Err(error) => {
            return QueryResult::Error(QueryError::new(
                QueryErrorCode::InvalidArgument,
                error.to_string(),
            ));
        }
    };
    if matches!(period, Period::Tick | Period::TimeShare) {
        return QueryResult::Error(QueryError::new(
            QueryErrorCode::InvalidArgument,
            "Tick 和分时不属于 K 线周期查询",
        ));
    }
    let normalized = match quote::normalize_symbol(key.symbol.as_str()) {
        Ok(symbol) => symbol,
        Err(error) => {
            return QueryResult::Error(QueryError::new(
                QueryErrorCode::InvalidArgument,
                error.to_string(),
            ));
        }
    };
    match kline::cached_history(&normalized, period) {
        Ok(bars) if !bars.is_empty() => {
            return QueryResult::Unverified {
                value: kline_json(&key, period, &bars),
                location: "SQLite bars / LAST_SERIES".into(),
                reason: "旧 K 线缓存没有来源证明，来源未核实；位于 SQLite 不表示 LocalFile".into(),
            };
        }
        Ok(_) => {}
        Err(crate::error::CoreError::NotConnected { .. }) => {}
        Err(error) => {
            return QueryResult::Error(QueryError::new(QueryErrorCode::Storage, error.to_string()));
        }
    }
    match historical_data::import_quantfalcon_history(&normalized, period) {
        Ok(imported) if !imported.bars.is_empty() => {
            if let Err(error) = validate_bars(&key, period, &imported.bars) {
                return QueryResult::Error(error);
            }
            QueryResult::Data {
                value: kline_json(&key, period, &imported.bars),
                source: "LocalFile".into(),
                mode: "Native".into(),
                provider: format!("local-file:{}", imported.source),
            }
        }
        Ok(_) => QueryResult::NoData {
            reason: "本地历史文件没有 K 线记录".into(),
        },
        Err(crate::error::CoreError::NotConnected { message, .. }) => QueryResult::NoData {
            reason: message,
        },
        Err(error) => QueryResult::Error(QueryError::new(
            QueryErrorCode::InvalidData,
            error.to_string(),
        )),
    }
}

fn validate_bars(
    key: &InstrumentKey,
    period: Period,
    bars: &[kline::Bar],
) -> Result<(), QueryError> {
    for bar in bars {
        let time = UtcMillis::from_unix_seconds(bar.time_unix).map_err(|_| {
            QueryError::new(QueryErrorCode::InvalidData, "K 线时间超出范围")
        })?;
        let convert = |value: f64| {
            decimal_from_float(value).ok_or_else(|| {
                QueryError::new(QueryErrorCode::InvalidData, "K 线数值无法转换为十进制")
            })
        };
        let item = Kline {
            instrument: key.clone(),
            period,
            time,
            trading_date: None,
            open: Some(convert(bar.open)?),
            high: Some(convert(bar.high)?),
            low: Some(convert(bar.low)?),
            close: Some(convert(bar.close)?),
            volume: Some(convert(bar.volume)?),
            open_interest: Some(convert(bar.open_interest)?),
        };
        item.validate()
            .map_err(|error| QueryError::new(QueryErrorCode::InvalidData, error.to_string()))?;
    }
    Ok(())
}

fn timeshare_json(key: &InstrumentKey, day: &minute_history_cache::HistoricalDay) -> Value {
    json!({
        "exchange": key.exchange.as_str(),
        "symbol": key.symbol.as_str(),
        "trading_date": day.trade_date,
        "previous_settlement": float_text(Some(f64::from(day.previous_settlement))),
        "points": day.records.iter().map(|record| json!({
            "time_unix_seconds": record.source.time_unix.to_string(),
            "price": float_text(Some(f64::from(record.source.close))),
            "average_price": float_text(Some(f64::from(record.source.field_1c_average_line))),
            "volume": float_text(Some(f64::from(record.source.volume))),
            "open_interest": float_text(Some(f64::from(record.source.field_unknown_18))),
            "direction_flag": format!("Raw({})", record.flag),
        })).collect::<Vec<_>>(),
    })
}

/// Historical timeshare query through HistoricalProvider.
pub(crate) fn get_historical_timeshare(
    symbol: &str,
    exchange: Option<&str>,
    trading_date: &str,
) -> QueryResult<Value> {
    get_historical_timeshare_request(symbol, exchange, trading_date, "")
}

pub(crate) fn get_historical_timeshare_request(
    symbol: &str,
    exchange: Option<&str>,
    trading_date: &str,
    request_id: &str,
) -> QueryResult<Value> {
    if historical_query_cancelled(request_id) {
        return QueryResult::Error(QueryError::new(
            QueryErrorCode::Cancelled,
            "历史分时查询已取消",
        ));
    }
    let session = match historical_session_for_query() {
        Ok(session) => session,
        Err(error) => return QueryResult::Error(error),
    };
    let date = if trading_date.trim().is_empty() {
        "2026-12-22"
    } else {
        trading_date.trim()
    };
    let result = historical_provider::HistoricalProvider::new().get_historical_timeshare(
        &session,
        &historical_provider::TimeshareQuery {
            symbol: symbol.to_owned(),
            exchange: exchange.map(str::to_owned),
            trading_date: date.to_owned(),
            selection: historical_provider::HistoricalSelection::Default,
        },
    );
    if historical_query_cancelled(request_id) {
        return QueryResult::Error(QueryError::new(
            QueryErrorCode::Cancelled,
            "历史分时查询已取消",
        ));
    }
    result
}

/// Historical Tick query through HistoricalProvider.
#[allow(clippy::too_many_arguments)]
pub(crate) fn get_historical_ticks(
    symbol: &str,
    exchange: Option<&str>,
    from_ms: Option<i64>,
    to_ms: Option<i64>,
    offset: usize,
    limit: Option<usize>,
    request_id: &str,
) -> QueryResult<Value> {
    if historical_query_cancelled(request_id) {
        return QueryResult::Error(QueryError::new(
            QueryErrorCode::Cancelled,
            "历史 Tick 查询已取消",
        ));
    }
    let session = match historical_session_for_query() {
        Ok(session) => session,
        Err(error) => return QueryResult::Error(error),
    };
    let result = historical_provider::HistoricalProvider::new().get_historical_ticks(
        &session,
        &historical_provider::TickQuery {
            symbol: symbol.to_owned(),
            exchange: exchange.map(str::to_owned),
            start_ms: from_ms,
            end_ms: to_ms,
            offset,
            limit,
            selection: historical_provider::HistoricalSelection::Default,
        },
    );
    if historical_query_cancelled(request_id) {
        return QueryResult::Error(QueryError::new(
            QueryErrorCode::Cancelled,
            "历史 Tick 查询已取消",
        ));
    }
    result
}

pub(crate) fn historical_provider_status() -> Value {
    historical_provider::HistoricalProvider::new().status()
}

#[allow(dead_code)]
fn legacy_get_historical_timeshare(
    symbol: &str,
    exchange: Option<&str>,
    trading_date: &str,
) -> QueryResult<Value> {
    let key = match resolve_instrument(symbol, exchange) {
        Ok(key) => key,
        Err(error) => return QueryResult::Error(error),
    };
    let date = trading_date.trim();
    if TradingDate::from_str(date).is_err() {
        return QueryResult::Error(QueryError::new(
            QueryErrorCode::InvalidArgument,
            "历史分时查询需要 YYYY-MM-DD 格式的交易日",
        ));
    }
    if let Some(points) = super::minute_cache::get(key.symbol.as_str(), date) {
        if !points.is_empty() {
            return QueryResult::Unverified {
                value: json!({
                    "exchange": key.exchange.as_str(),
                    "symbol": key.symbol.as_str(),
                    "trading_date": date,
                    "points": points.iter().map(|point| json!({
                        "time_unix_seconds": point.time_unix.to_string(),
                        "price": float_text(Some(point.price)),
                        "volume": float_text(Some(point.volume)),
                    })).collect::<Vec<_>>(),
                }),
                location: "minute_cache".into(),
                reason: "本地分时缓存没有来源证明，来源未核实".into(),
            };
        }
    }
    let is_j2701 = key.symbol.as_str().eq_ignore_ascii_case("J2701")
        && key.exchange.as_str() == "DCE";
    if !is_j2701 {
        return QueryResult::NoData {
            reason: format!("{} 没有可读取的历史分时记录", key.symbol.as_str()),
        };
    }
    if let Some(day) = minute_history_cache::get_day(TimeshareSource::LocalHistoricalMemoryCache, 3, 58201, date)
        .or_else(|| {
            minute_history_cache::load_local_snapshot();
            minute_history_cache::get_day(TimeshareSource::LocalHistoricalMemoryCache, 3, 58201, date)
        })
    {
        return QueryResult::Data {
            value: timeshare_json(&key, &day),
            source: "LocalHistoricalMemoryCache".into(),
            mode: "Native".into(),
            provider: "local-historical-snapshot".into(),
        };
    }
    for source in [
        TimeshareSource::HistoricalNetwork,
        TimeshareSource::LocalFile,
        TimeshareSource::MemoryCache,
        TimeshareSource::LivePush,
    ] {
        if let Some(day) = minute_history_cache::get_day(source, 3, 58201, date) {
            return QueryResult::Unverified {
                value: timeshare_json(&key, &day),
                location: format!("minute_history_cache:{}", source.label()),
                reason: format!(
                    "缓存标签为 {}，但没有请求关联或来源证明，来源未核实",
                    source.label()
                ),
            };
        }
    }
    if let Some(day) = minute_history_cache::get_day(TimeshareSource::TestData, 3, 58201, date) {
        return QueryResult::Data {
            value: timeshare_json(&key, &day),
            source: "TestData".into(),
            mode: "Fixture".into(),
            provider: "test-data".into(),
        };
    }
    QueryResult::NoData {
        reason: format!("J2701 在 {date} 没有历史分时记录"),
    }
}

pub(crate) fn get_metadata(symbol: &str, exchange: Option<&str>) -> QueryResult<Value> {
    let key = match resolve_instrument(symbol, exchange) {
        Ok(key) => key,
        Err(error) => return QueryResult::Error(error),
    };
    let entry = directory_entries().into_iter().find(|entry| {
        entry.symbol.eq_ignore_ascii_case(key.symbol.as_str())
            && entry.exchange.eq_ignore_ascii_case(key.exchange.as_str())
    });
    match entry {
        Some(entry) => QueryResult::Data {
            value: json!({
                "exchange": key.exchange.as_str(),
                "symbol": key.symbol.as_str(),
                "name": entry.name,
                "decimal": entry.decimal,
                "min_price": entry.min_price,
            }),
            source: "LocalFile".into(),
            mode: "Native".into(),
            provider: "local-code-table".into(),
        },
        None => QueryResult::NoData {
            reason: "没有合约元数据".into(),
        },
    }
}

pub(crate) fn get_status() -> Value {
    let historical = historical_provider_status();
    let state = lock();
    let providers: Vec<Value> = state
        .sessions
        .iter()
        .map(|(id, session)| {
            json!({
                "provider_id": id,
                "generation": session.active_generation,
                "readiness": format!("{:?}", session.session.readiness()),
            })
        })
        .collect();
    json!({
        "providers": providers,
        "provider_count": state.sessions.len(),
        "realtime_connected": false,
        "historical_provider": historical,
        "subscription_requests": state.subscription_requests,
        "quote_connect": "NotConnected",
        "note": "统一查询为只读接口，不建立连接或订阅。真实网络行情未接入。",
    })
}

fn open_session(
    provider: &str,
    authorization: Authorization,
    ready: bool,
    reconnect: bool,
) -> Result<SessionHandle, QueryError> {
    let id = ProviderId::new(provider)
        .map_err(|_| QueryError::new(QueryErrorCode::InvalidArgument, "Provider 标识无效"))?;
    let mut state = lock();
    if !reconnect {
        if let Some(existing) = state.sessions.get(provider) {
            if let Some(generation) = existing.active_generation {
                return Ok(SessionHandle {
                    provider: id,
                    generation,
                });
            }
        }
    }
    let generation = state
        .issued_generations
        .get(provider)
        .copied()
        .unwrap_or(0)
        .checked_add(1)
        .ok_or_else(|| QueryError::new(QueryErrorCode::InvalidArgument, "Generation 已耗尽"))?;
    let mut session = ProviderSession::new(
        SessionKey {
            provider_id: id.clone(),
            generation: super::domain::admission::Generation(generation),
        },
        authorization,
    );
    if ready {
        session.confirm_application_ready().map_err(|_| {
            QueryError::new(QueryErrorCode::Unauthorized, "Provider 未授权，不能标记就绪")
        })?;
    }
    // The previous generation stops being valid before its snapshots are removed.
    if let Some(previous) = state.sessions.get_mut(provider) {
        previous.active_generation = None;
        previous.session.close();
    }
    state.quotes.retain(|quote| quote.provider != provider);
    state.issued_generations.insert(provider.to_owned(), generation);
    state.sessions.insert(
        provider.to_owned(),
        EngineSession {
            session,
            active_generation: Some(generation),
        },
    );
    Ok(SessionHandle {
        provider: id,
        generation,
    })
}

/// Open an in-process provider session. The engine assigns the generation.
/// Does not open a network connection or register a real provider.
#[allow(dead_code)]
pub(crate) fn register_provider(
    provider: &str,
    authorization: Authorization,
    ready: bool,
) -> Result<SessionHandle, QueryError> {
    open_session(provider, authorization, ready, false)
}

/// Start a new session and issue a new generation.
#[allow(dead_code)]
pub(crate) fn reconnect_provider(
    provider: &str,
    authorization: Authorization,
    ready: bool,
) -> Result<SessionHandle, QueryError> {
    if !lock().sessions.contains_key(provider) {
        return Err(QueryError::new(QueryErrorCode::NoProvider, "没有该 Provider"));
    }
    open_session(provider, authorization, ready, true)
}

#[allow(dead_code)]
pub(crate) fn disconnect_provider(provider: &str) {
    let mut state = lock();
    if let Some(session) = state.sessions.get_mut(provider) {
        // Revoke the active generation before closing and clearing snapshots.
        session.active_generation = None;
        #[cfg(test)]
        state.disconnect_steps.push("revoke_generation");
        if let Some(session) = state.sessions.get_mut(provider) {
            session.session.close();
        }
    }
    #[cfg(test)]
    state.disconnect_steps.push("clear_snapshots");
    state.quotes.retain(|quote| quote.provider != provider);
}

/// Capture provenance from the engine session identified by an issued handle.
#[allow(dead_code)]
pub(crate) fn live_provenance_for(
    handle: &SessionHandle,
    mode: DataMode,
    evidence_id: &str,
) -> Result<Provenance, QueryError> {
    let state = lock();
    let provider = state
        .sessions
        .iter()
        .find(|(_, session)| session.session.key().provider_id == handle.provider)
        .map(|(name, _)| name.clone())
        .ok_or_else(|| QueryError::new(QueryErrorCode::NoProvider, "没有该 Provider"))?;
    let engine_session = &state.sessions[&provider];
    if engine_session.active_generation != Some(handle.generation) {
        return Err(QueryError::new(
            QueryErrorCode::InactiveGeneration,
            "会话句柄的 Generation 已失效",
        ));
    }
    let evidence = engine_session
        .session
        .confirmed_live_push()
        .map_err(|_| QueryError::new(QueryErrorCode::Unauthorized, "没有实时来源证据"))?;
    Provenance::new(
        handle.provider.clone(),
        mode,
        evidence,
        evidence_id,
        None,
    )
    .map_err(|error| QueryError::new(QueryErrorCode::InvalidData, error.to_string()))
}

#[allow(dead_code)]
pub(crate) fn publish_event(event: ProviderEvent) -> Result<(), QueryError> {
    let mut state = lock();
    let Some(engine_session) = state.sessions.get(&event.provider) else {
        return Err(QueryError::new(QueryErrorCode::NoProvider, "没有该 Provider"));
    };
    let target = ProviderId::new(&event.provider)
        .map_err(|_| QueryError::new(QueryErrorCode::InvalidArgument, "Provider 标识无效"))?;
    let provenance = event.snapshot.provenance();
    if event.session.provider != target || provenance.provider_id() != &target {
        return Err(QueryError::new(
            QueryErrorCode::ProviderMismatch,
            "事件、会话句柄或来源证据的 Provider 不一致",
        ));
    }
    if provenance
        .network_session()
        .is_some_and(|session| session.provider_id != target)
    {
        return Err(QueryError::new(
            QueryErrorCode::ProviderMismatch,
            "来源证据的 Provider 不一致",
        ));
    }
    if event.instrument != event.snapshot.value().instrument {
        return Err(QueryError::new(
            QueryErrorCode::InvalidData,
            "事件的合约键与快照合约不一致",
        ));
    }
    let Some(active) = engine_session.active_generation else {
        return Err(QueryError::new(
            QueryErrorCode::InactiveGeneration,
            "Provider 会话已撤销，迟到事件被拒绝",
        ));
    };
    if engine_session.session.readiness() == super::domain::admission::ProviderReadiness::Closed
        || event.session.generation != active
        || engine_session.session.key().generation.0 != active
    {
        return Err(QueryError::new(
            QueryErrorCode::InactiveGeneration,
            "事件的 Generation 不是 Engine 当前有效的 Generation",
        ));
    }
    match provenance.network_session() {
        Some(session) if session.generation.0 != active => {
            return Err(QueryError::new(
                QueryErrorCode::InactiveGeneration,
                "Provenance 中的会话证据不属于当前 Generation",
            ));
        }
        None if matches!(
            provenance.source(),
            MarketDataSource::LivePush | MarketDataSource::HistoricalNetwork
        ) =>
        {
            return Err(QueryError::new(
                QueryErrorCode::InvalidData,
                "网络来源缺少会话证据",
            ));
        }
        _ => {}
    }

    let instrument = event.instrument;
    state.quotes.retain(|stored| {
        !(stored.provider == event.provider
            && stored.instrument == instrument
            && stored.snapshot.provenance().mode() == provenance.mode()
            && stored.snapshot.provenance().source() == provenance.source())
    });
    state.quotes.push(StoredQuote {
        provider: event.provider,
        generation: active,
        instrument,
        snapshot: event.snapshot,
    });
    Ok(())
}

#[cfg(test)]
pub(crate) fn current_handle(provider: &str) -> Option<SessionHandle> {
    let state = lock();
    let session = state.sessions.get(provider)?;
    Some(SessionHandle {
        provider: session.session.key().provider_id.clone(),
        generation: session
            .active_generation
            .or_else(|| state.issued_generations.get(provider).copied())?,
    })
}

#[cfg(test)]
pub(crate) fn stored_quote_count(provider: &str) -> usize {
    lock()
        .quotes
        .iter()
        .filter(|quote| quote.provider == provider)
        .count()
}

#[cfg(test)]
pub(crate) fn disconnect_steps() -> Vec<&'static str> {
    lock().disconnect_steps.clone()
}

#[allow(dead_code)]
pub(crate) fn live_provenance(
    provider: &str,
    mode: DataMode,
    evidence_id: &str,
) -> Result<Provenance, QueryError> {
    let state = lock();
    let engine_session = state
        .sessions
        .get(provider)
        .ok_or_else(|| QueryError::new(QueryErrorCode::NoProvider, "没有该 Provider"))?;
    if engine_session.active_generation.is_none() {
        return Err(QueryError::new(
            QueryErrorCode::NotConnected,
            "Provider 会话已撤销",
        ));
    }
    let session = &engine_session.session;
    let evidence = session
        .confirmed_live_push()
        .map_err(|_| QueryError::new(QueryErrorCode::Unauthorized, "没有实时来源证据"))?;
    Provenance::new(
        session.key().provider_id.clone(),
        mode,
        evidence,
        evidence_id,
        None,
    )
    .map_err(|error| QueryError::new(QueryErrorCode::InvalidData, error.to_string()))
}

#[allow(dead_code)]
pub(crate) fn fixture_provenance(provider: &str, mode: DataMode) -> Result<Provenance, QueryError> {
    Provenance::new(
        ProviderId::new(provider)
            .map_err(|_| QueryError::new(QueryErrorCode::InvalidArgument, "Provider 标识无效"))?,
        mode,
        OriginEvidence::TestFixture,
        "query-fixture",
        None,
    )
    .map_err(|error| QueryError::new(QueryErrorCode::InvalidData, error.to_string()))
}

pub(crate) const HISTORICAL_PROVIDER_ID: &str = "historical-local";

/// Open the local historical provider session. Generation is issued by the engine.
pub(crate) fn open_historical_session() -> Result<SessionHandle, QueryError> {
    let id = ProviderId::new(HISTORICAL_PROVIDER_ID)
        .map_err(|_| QueryError::new(QueryErrorCode::InvalidArgument, "Provider 标识无效"))?;
    let mut state = lock();
    if let Some(existing) = state.historical_session.as_ref() {
        if let Some(generation) = existing.active_generation {
            return Ok(SessionHandle {
                provider: id,
                generation,
            });
        }
    }
    let generation = state
        .issued_generations
        .get(HISTORICAL_PROVIDER_ID)
        .copied()
        .unwrap_or(0)
        .checked_add(1)
        .ok_or_else(|| QueryError::new(QueryErrorCode::InvalidArgument, "Generation 已耗尽"))?;
    let mut session = ProviderSession::new(
        SessionKey {
            provider_id: id.clone(),
            generation: super::domain::admission::Generation(generation),
        },
        Authorization::Historical,
    );
    session.confirm_application_ready().map_err(|_| {
        QueryError::new(QueryErrorCode::Unauthorized, "历史数据集未就绪")
    })?;
    state
        .issued_generations
        .insert(HISTORICAL_PROVIDER_ID.to_owned(), generation);
    state.historical_session = Some(EngineSession {
        session,
        active_generation: Some(generation),
    });
    state.historical_closed = false;
    Ok(SessionHandle {
        provider: id,
        generation,
    })
}

/// Revoke the historical provider generation.
pub(crate) fn close_historical_session() {
    let mut state = lock();
    state.historical_closed = true;
    if let Some(session) = state.historical_session.as_mut() {
        session.active_generation = None;
        session.session.close();
    }
}

pub(crate) fn historical_session_generation() -> Option<u64> {
    lock()
        .historical_session
        .as_ref()
        .and_then(|session| session.active_generation)
}

pub(crate) fn historical_session_opened() -> bool {
    let state = lock();
    state.historical_session.is_some() || state.historical_closed
}

/// Session used by the query facade. A provider that has never been opened is
/// opened here for local reads. An explicitly closed provider stays closed.
pub(crate) fn historical_session_for_query() -> Result<SessionHandle, QueryError> {
    if lock().historical_closed {
        return Err(QueryError::new(
            QueryErrorCode::NotConnected,
            "HistoricalProvider 已关闭，当前没有有效的历史查询会话",
        ));
    }
    if historical_session_generation().is_none() && historical_session_opened() {
        return Err(QueryError::new(
            QueryErrorCode::NotConnected,
            "HistoricalProvider 已关闭，当前没有有效的历史查询会话",
        ));
    }
    open_historical_session()
}

pub(crate) fn cancel_historical_query(request_id: &str) {
    let request_id = request_id.trim();
    if request_id.is_empty() {
        return;
    }
    lock().cancelled_queries.insert(request_id.to_owned());
}

pub(crate) fn historical_query_cancelled(request_id: &str) -> bool {
    let request_id = request_id.trim();
    !request_id.is_empty() && lock().cancelled_queries.contains(request_id)
}

/// Check that a handle belongs to the historical provider's current generation.
pub(crate) fn check_historical_handle(handle: &SessionHandle) -> Result<u64, QueryError> {
    if ProviderId::new(HISTORICAL_PROVIDER_ID).ok().as_ref() != Some(&handle.provider) {
        return Err(QueryError::new(
            QueryErrorCode::ProviderMismatch,
            "会话句柄不属于 HistoricalProvider",
        ));
    }
    match historical_session_generation() {
        Some(active) if active == handle.generation => Ok(active),
        Some(_) => Err(QueryError::new(
            QueryErrorCode::InactiveGeneration,
            "历史 Provider 会话句柄的 Generation 已失效",
        )),
        None => Err(QueryError::new(
            QueryErrorCode::NotConnected,
            "HistoricalProvider 已关闭，旧会话数据不可读取",
        )),
    }
}

#[cfg(test)]
pub(crate) fn tests_lock() -> std::sync::MutexGuard<'static, ()> {
    tests::QUERY_LOCK
        .lock()
        .unwrap_or_else(|error| error.into_inner())
}

#[cfg(test)]
pub(crate) fn reset_for_tests() {
    let mut state = lock();
    *state = FacadeState::default();
}

#[cfg(test)]
pub(crate) fn set_directory_for_tests(entries: Vec<directory::DirectoryEntry>) {
    lock().directory = Some(entries);
}

#[cfg(test)]
pub(crate) fn subscription_requests() -> u64 {
    lock().subscription_requests
}
