// SPDX-License-Identifier: GPL-3.0-only
//! Local historical data provider.
//!
//! Reads existing SQLite rows, local `.dat` history files and the stored
//! historical timeshare snapshots. It never opens a network connection and
//! never creates records that are not already stored.
//!
//! Session generations are issued and revoked by the query engine.

use super::super::domain::{
    admission::{DataMode, MarketDataSource, OriginEvidence, Provenance, ProviderId, Sourced},
    *,
};
use super::super::minute_history_cache::{self, TimeshareSource};
use super::{
    QueryError, QueryErrorCode, QueryResult, SessionHandle, directory_entries, float_text,
    kline_json, resolve_instrument, timeshare_json, validate_bars,
};
use crate::kline::Period;
use crate::{code_table, historical_data, kline, quote, storage};
use serde_json::{Value, json};
use std::collections::BTreeSet;
use std::str::FromStr;
use std::sync::{LazyLock, Mutex};

pub(crate) const PROVIDER_ID: &str = super::HISTORICAL_PROVIDER_ID;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum HistoricalSelection {
    /// Native historical records. TestData and Replay are excluded.
    Default,
    TestData,
    Replay,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct KlineQuery {
    pub(crate) symbol: String,
    pub(crate) exchange: Option<String>,
    pub(crate) period: String,
    /// Inclusive lower bound `from`, Unix seconds. Range is `[from, to)`.
    pub(crate) start: Option<i64>,
    /// Exclusive upper bound `to`, Unix seconds. Range is `[from, to)`.
    pub(crate) end: Option<i64>,
    pub(crate) offset: usize,
    pub(crate) limit: Option<usize>,
    pub(crate) selection: HistoricalSelection,
}

impl KlineQuery {
    pub(crate) fn new(symbol: &str, exchange: Option<&str>, period: &str) -> Self {
        Self {
            symbol: symbol.to_owned(),
            exchange: exchange.map(str::to_owned),
            period: period.to_owned(),
            start: None,
            end: None,
            offset: 0,
            limit: None,
            selection: HistoricalSelection::Default,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TimeshareQuery {
    pub(crate) symbol: String,
    pub(crate) exchange: Option<String>,
    pub(crate) trading_date: String,
    pub(crate) selection: HistoricalSelection,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TickQuery {
    pub(crate) symbol: String,
    pub(crate) exchange: Option<String>,
    /// Inclusive lower bound `from`, Unix milliseconds. Range is `[from, to)`.
    pub(crate) start_ms: Option<i64>,
    /// Exclusive upper bound `to`, Unix milliseconds. Range is `[from, to)`.
    pub(crate) end_ms: Option<i64>,
    pub(crate) offset: usize,
    pub(crate) limit: Option<usize>,
    pub(crate) selection: HistoricalSelection,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DatasetKind {
    Kline,
    Timeshare,
    Tick,
}

/// Historical record stored with the complete isolation key.
#[derive(Debug, Clone)]
struct IsolatedRecord {
    kind: DatasetKind,
    exchange: String,
    symbol: String,
    provider_id: String,
    source: String,
    mode: DataMode,
    trading_date: String,
    period: String,
    payload: Value,
}

static ISOLATED: LazyLock<Mutex<Vec<IsolatedRecord>>> = LazyLock::new(|| Mutex::new(Vec::new()));

fn isolated() -> std::sync::MutexGuard<'static, Vec<IsolatedRecord>> {
    ISOLATED.lock().unwrap_or_else(|error| error.into_inner())
}

/// Local historical provider. `connect` opens local datasets only.
#[derive(Debug, Default)]
pub(crate) struct HistoricalProvider;

impl HistoricalProvider {
    pub(crate) fn new() -> Self {
        Self
    }

    pub(crate) fn connect(&self) -> Result<SessionHandle, QueryError> {
        super::open_historical_session()
    }

    pub(crate) fn disconnect(&self) {
        super::close_historical_session();
    }

    pub(crate) fn status(&self) -> Value {
        let generation = super::historical_session_generation();
        let state = if generation.is_some() {
            "Ready"
        } else if super::historical_session_opened() {
            "Closed"
        } else {
            "Disconnected"
        };
        let snapshot_days = minute_history_cache::load_local_snapshot();
        let snapshot: Vec<Value> = snapshot_days
            .iter()
            .map(|day| {
                json!({
                    "exchange": "DCE",
                    "symbol": "J2701",
                    "trading_date": day.trade_date,
                    "points": day.records.len(),
                    "source": day.source.label(),
                })
            })
            .collect();
        let data_root = std::env::var(crate::local_values::ENV_DATA_DIR).unwrap_or_else(|_| crate::local_values::path_data());
        json!({
            "provider_id": PROVIDER_ID,
            "kind": "HistoricalProvider",
            "state": state,
            "generation": generation,
            "dataset_state": if generation.is_some() { "Readable" } else { "Unavailable" },
            "ready_meaning": "Ready 只表示本地数据集可以读取，不表示所有合约都有历史记录",
            "network_access": false,
            "realtime_subscription": false,
            "capabilities": {
                "klines": ["min1", "min3", "min5", "min15", "min60", "day"],
                "historical_timeshare": true,
                "historical_ticks": "existing SQLite records only",
                "unsupported_kline_periods": ["min30", "week", "month"],
            },
            "datasets": {
                "local_kline_root": data_root,
                "local_kline_root_exists": std::path::Path::new(&data_root).is_dir(),
                "sqlite_bars": "Unverified when provenance is absent",
                "sqlite_ticks": "Unverified when provenance is absent",
                "local_historical_timeshare": snapshot,
            },
            "isolation_keys": ["Exchange", "Symbol", "ProviderId", "DataSource", "TradingDate", "Period"],
        })
    }

    pub(crate) fn get_klines(&self, session: &SessionHandle, query: &KlineQuery) -> QueryResult<Value> {
        let generation = match super::check_historical_handle(session) {
            Ok(generation) => generation,
            Err(error) => return QueryResult::Error(error),
        };
        let key = match resolve_instrument(&query.symbol, query.exchange.as_deref()) {
            Ok(key) => key,
            Err(error) => return QueryResult::Error(error),
        };
        let period = match kline::parse_period(&query.period) {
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
                QueryErrorCode::UnsupportedCapability,
                "Tick 和分时不属于 K 线周期；历史分时请使用 get_historical_timeshare，历史 Tick 请使用 get_historical_ticks",
            ));
        }
        if let Err(error) = check_range(query.start, query.end, query.limit) {
            return QueryResult::Error(error);
        }
        if query.selection != HistoricalSelection::Default {
            return isolated_result(
                DatasetKind::Kline,
                &key,
                period.as_str(),
                None,
                query.selection,
                generation,
            );
        }

        let normalized = match quote::history_symbol(key.symbol.as_str()) {
            Ok(symbol) => symbol,
            Err(error) => {
                return QueryResult::Error(QueryError::new(
                    QueryErrorCode::InvalidArgument,
                    error.to_string(),
                ));
            }
        };
        let exchange_unverified = legacy_exchange_unverified(key.symbol.as_str());

        match kline::cached_history(&normalized, period) {
            Ok(bars) if !bars.is_empty() => {
                let mut value = kline_json(&key, period, &bars);
                let page = paginate_array(&mut value, "bars", "time_unix_seconds", query.start, query.end, query.offset, query.limit);
                if page.matched == 0 {
                    return QueryResult::NoData {
                        reason: "指定时间范围内没有 SQLite K 线记录".into(),
                    };
                }
                attach_coverage(&mut value, &page, query);
                attach_isolation(
                    &mut value,
                    &key,
                    "Unverified",
                    None,
                    period.as_str(),
                    generation,
                    exchange_unverified,
                    "SQLite bars / LAST_SERIES",
                );
                return QueryResult::Unverified {
                    value,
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

        if matches!(
            period,
            Period::Min10
                | Period::Min30
                | Period::Hour2
                | Period::Hour3
                | Period::Hour4
                | Period::Sec5
                | Period::Sec10
                | Period::Sec15
                | Period::Sec30
                | Period::Week
                | Period::Month
        ) {
            return QueryResult::Error(QueryError::new(
                QueryErrorCode::UnsupportedCapability,
                format!("{} 周期没有已核实的本地历史文件布局", period.as_str()),
            ));
        }

        if !local_file_matches_exchange(&key) {
            return QueryResult::NoData {
                reason: format!(
                    "{} 在 {} 没有可读取的本地历史 K 线文件",
                    key.symbol.as_str(),
                    key.exchange.as_str()
                ),
            };
        }

        match historical_data::import_quantfalcon_history(&normalized, period) {
            Ok(imported) if !imported.bars.is_empty() => {
                if let Err(error) = validate_bars(&key, period, &imported.bars) {
                    return QueryResult::Error(error);
                }
                if let Err(error) = validate_local_file_provenance(&imported) {
                    return QueryResult::Error(error);
                }
                let mut value = kline_json(&key, period, &imported.bars);
                let page = paginate_array(&mut value, "bars", "time_unix_seconds", query.start, query.end, query.offset, query.limit);
                if page.matched == 0 {
                    return QueryResult::NoData {
                        reason: "指定时间范围内没有本地文件 K 线记录".into(),
                    };
                }
                attach_coverage(&mut value, &page, query);
                attach_isolation(
                    &mut value,
                    &key,
                    "LocalFile",
                    None,
                    period.as_str(),
                    generation,
                    false,
                    &imported.source,
                );
                value["file"] = Value::String(imported.source.clone());
                QueryResult::Data {
                    value,
                    source: "LocalFile".into(),
                    mode: "Native".into(),
                    provider: PROVIDER_ID.into(),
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

    pub(crate) fn get_historical_timeshare(
        &self,
        session: &SessionHandle,
        query: &TimeshareQuery,
    ) -> QueryResult<Value> {
        let generation = match super::check_historical_handle(session) {
            Ok(generation) => generation,
            Err(error) => return QueryResult::Error(error),
        };
        let key = match resolve_instrument(&query.symbol, query.exchange.as_deref()) {
            Ok(key) => key,
            Err(error) => return QueryResult::Error(error),
        };
        let date = query.trading_date.trim();
        if TradingDate::from_str(date).is_err() {
            return QueryResult::Error(QueryError::new(
                QueryErrorCode::InvalidArgument,
                "历史分时查询需要 YYYY-MM-DD 格式的交易日",
            ));
        }
        if query.selection != HistoricalSelection::Default {
            return isolated_result(
                DatasetKind::Timeshare,
                &key,
                "timeshare",
                Some(date),
                query.selection,
                generation,
            );
        }

        if let Some(points) = super::super::minute_cache::get(key.symbol.as_str(), date) {
            if !points.is_empty() {
                let mut value = json!({
                    "exchange": key.exchange.as_str(),
                    "symbol": key.symbol.as_str(),
                    "trading_date": date,
                    "kind": "HistoricalTimeshare",
                    "points": points.iter().map(|point| json!({
                        "time_unix_seconds": point.time_unix.to_string(),
                        "price": float_text(Some(point.price)),
                        "volume": float_text(Some(point.volume)),
                    })).collect::<Vec<_>>(),
                });
                attach_isolation(
                    &mut value,
                    &key,
                    "Unverified",
                    Some(date),
                    "timeshare",
                    generation,
                    legacy_exchange_unverified(key.symbol.as_str()),
                    "minute_cache",
                );
                return QueryResult::Unverified {
                    value,
                    location: "minute_cache".into(),
                    reason: "本地分时缓存没有来源证明，来源未核实".into(),
                };
            }
        }

        let is_j2701 = key.symbol.as_str().eq_ignore_ascii_case("J2701") && key.exchange.as_str() == "DCE";
        if !is_j2701 {
            return QueryResult::NoData {
                reason: format!(
                    "{} {} 在 {} 没有可读取的历史分时记录",
                    key.exchange.as_str(),
                    key.symbol.as_str(),
                    date
                ),
            };
        }

        if let Some(day) = minute_history_cache::get_day(
            TimeshareSource::LocalHistoricalMemoryCache,
            3,
            58201,
            date,
        )
        .or_else(|| {
            minute_history_cache::load_local_snapshot();
            minute_history_cache::get_day(TimeshareSource::LocalHistoricalMemoryCache, 3, 58201, date)
        }) {
            if day.trade_date != date {
                return QueryResult::NoData {
                    reason: format!("J2701 在 {date} 没有历史分时记录"),
                };
            }
            if let Err(error) = validate_timeshare(&key, date, &day) {
                return QueryResult::Error(error);
            }
            let mut value = timeshare_json(&key, &day);
            value["kind"] = Value::String("HistoricalTimeshare".into());
            value["point_count"] = json!(day.records.len());
            attach_isolation(
                &mut value,
                &key,
                "LocalHistoricalMemoryCache",
                Some(date),
                "timeshare",
                generation,
                false,
                "local-historical-snapshot",
            );
            return QueryResult::Data {
                value,
                source: "LocalHistoricalMemoryCache".into(),
                mode: "Native".into(),
                provider: PROVIDER_ID.into(),
            };
        }

        for source in [
            TimeshareSource::HistoricalNetwork,
            TimeshareSource::LocalFile,
            TimeshareSource::MemoryCache,
            TimeshareSource::LivePush,
        ] {
            if let Some(day) = minute_history_cache::get_day(source, 3, 58201, date) {
                let mut value = timeshare_json(&key, &day);
                value["kind"] = Value::String("HistoricalTimeshare".into());
                value["cache_label"] = Value::String(source.label().into());
                attach_isolation(
                    &mut value,
                    &key,
                    "Unverified",
                    Some(date),
                    "timeshare",
                    generation,
                    false,
                    &format!("minute_history_cache:{}", source.label()),
                );
                return QueryResult::Unverified {
                    value,
                    location: format!("minute_history_cache:{}", source.label()),
                    reason: format!(
                        "缓存标签为 {}，但没有请求关联或会话证据，来源未核实",
                        source.label()
                    ),
                };
            }
        }

        QueryResult::NoData {
            reason: format!(
                "J2701 在 {date} 没有可进入默认历史查询的分时记录；TestData 不进入默认结果"
            ),
        }
    }

    pub(crate) fn get_historical_ticks(
        &self,
        session: &SessionHandle,
        query: &TickQuery,
    ) -> QueryResult<Value> {
        let generation = match super::check_historical_handle(session) {
            Ok(generation) => generation,
            Err(error) => return QueryResult::Error(error),
        };
        let key = match resolve_instrument(&query.symbol, query.exchange.as_deref()) {
            Ok(key) => key,
            Err(error) => return QueryResult::Error(error),
        };
        if let Err(error) = check_range(query.start_ms, query.end_ms, query.limit) {
            return QueryResult::Error(error);
        }
        if query.selection != HistoricalSelection::Default {
            return isolated_result(
                DatasetKind::Tick,
                &key,
                "tick",
                None,
                query.selection,
                generation,
            );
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
        let ticks = match storage::load_ticks(&normalized) {
            Ok(ticks) => ticks,
            Err(error) => {
                return QueryResult::Error(QueryError::new(QueryErrorCode::Storage, error.to_string()));
            }
        };
        if ticks.is_empty() {
            return QueryResult::NoData {
                reason: "本地没有已保存的历史 Tick 记录，不生成逐笔数据".into(),
            };
        }
        let mut value = json!({
            "exchange": key.exchange.as_str(),
            "symbol": key.symbol.as_str(),
            "kind": "HistoricalTick",
            "ticks": ticks.iter().map(|tick| json!({
                "time_unix_ms": tick.time_unix_ms.to_string(),
                "price": float_text(Some(tick.price)),
                "volume": float_text(Some(tick.volume)),
                "side": tick.side,
            })).collect::<Vec<_>>(),
        });
        let page = paginate_array(
            &mut value,
            "ticks",
            "time_unix_ms",
            query.start_ms,
            query.end_ms,
            query.offset,
            query.limit,
        );
        if page.matched == 0 {
            return QueryResult::NoData {
                reason: "指定时间范围内没有历史 Tick 记录".into(),
            };
        }
        value["coverage"] = json!({
            "requested_start": query.start_ms.map(|v| v.to_string()),
            "requested_end": query.end_ms.map(|v| v.to_string()),
            "available_start": page.available_start.map(|v| v.to_string()),
            "available_end": page.available_end.map(|v| v.to_string()),
            "returned_start": page.returned_start.map(|v| v.to_string()),
            "returned_end": page.returned_end.map(|v| v.to_string()),
            "matched_count": page.matched,
            "returned_count": page.returned,
            "offset": query.offset,
            "limit": query.limit,
            "has_more": page.has_more,
            "time_unit": "unix_milliseconds",
            "range": "[from, to)",
        });
        attach_isolation(
            &mut value,
            &key,
            "Unverified",
            None,
            "tick",
            generation,
            legacy_exchange_unverified(key.symbol.as_str()),
            "SQLite ticks",
        );
        QueryResult::Unverified {
            value,
            location: "SQLite ticks".into(),
            reason: "SQLite 中的历史 Tick 没有来源证明，来源未核实；位于 SQLite 不表示 LocalFile".into(),
        }
    }
}

fn check_range(start: Option<i64>, end: Option<i64>, limit: Option<usize>) -> Result<(), QueryError> {
    if let (Some(start), Some(end)) = (start, end) {
        if start > end {
            return Err(QueryError::new(
                QueryErrorCode::InvalidArgument,
                "起始时间晚于结束时间",
            ));
        }
    }
    if limit == Some(0) {
        return Err(QueryError::new(
            QueryErrorCode::InvalidArgument,
            "分页大小必须大于 0",
        ));
    }
    Ok(())
}

struct PageInfo {
    available_start: Option<i64>,
    available_end: Option<i64>,
    returned_start: Option<i64>,
    returned_end: Option<i64>,
    matched: usize,
    returned: usize,
    has_more: bool,
    observed_dates: Vec<String>,
}

fn item_time(item: &Value, field: &str) -> Option<i64> {
    item.get(field)
        .and_then(Value::as_str)
        .and_then(|text| text.parse().ok())
}

fn paginate_array(
    value: &mut Value,
    array: &str,
    time_field: &str,
    start: Option<i64>,
    end: Option<i64>,
    offset: usize,
    limit: Option<usize>,
) -> PageInfo {
    let items = value
        .get(array)
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let available_start = items.first().and_then(|item| item_time(item, time_field));
    let available_end = items.last().and_then(|item| item_time(item, time_field));
    let matched: Vec<Value> = items
        .into_iter()
        .filter(|item| {
            let Some(time) = item_time(item, time_field) else {
                return false;
            };
            start.is_none_or(|start| time >= start) && end.is_none_or(|end| time < end)
        })
        .collect();
    let matched_count = matched.len();
    let page: Vec<Value> = matched
        .iter()
        .skip(offset)
        .take(limit.unwrap_or(usize::MAX))
        .cloned()
        .collect();
    let divisor = if time_field == "time_unix_ms" { 1000 } else { 1 };
    let observed_dates: BTreeSet<String> = matched
        .iter()
        .filter_map(|item| item_time(item, time_field))
        .map(|time| minute_history_cache::trading_date(time / divisor))
        .collect();
    let info = PageInfo {
        available_start,
        available_end,
        returned_start: page.first().and_then(|item| item_time(item, time_field)),
        returned_end: page.last().and_then(|item| item_time(item, time_field)),
        matched: matched_count,
        returned: page.len(),
        has_more: offset.saturating_add(page.len()) < matched_count,
        observed_dates: observed_dates.into_iter().collect(),
    };
    value[array] = Value::Array(page);
    info
}

fn attach_coverage(value: &mut Value, page: &PageInfo, query: &KlineQuery) {
    value["coverage"] = json!({
        "requested_start": query.start.map(|v| v.to_string()),
        "requested_end": query.end.map(|v| v.to_string()),
        "available_start": page.available_start.map(|v| v.to_string()),
        "available_end": page.available_end.map(|v| v.to_string()),
        "returned_start": page.returned_start.map(|v| v.to_string()),
        "returned_end": page.returned_end.map(|v| v.to_string()),
        "matched_count": page.matched,
        "returned_count": page.returned,
        "offset": query.offset,
        "limit": query.limit,
        "has_more": page.has_more,
        "observed_trading_dates": page.observed_dates,
        "missing_dates_filled": false,
        "time_unit": "unix_seconds",
        "range": "[from, to)",
    });
}

#[allow(clippy::too_many_arguments)]
fn attach_isolation(
    value: &mut Value,
    key: &InstrumentKey,
    source: &str,
    trading_date: Option<&str>,
    period: &str,
    generation: u64,
    exchange_unverified: bool,
    location: &str,
) {
    let mut unverified = Vec::new();
    if exchange_unverified {
        unverified.push("Exchange");
    }
    if source == "Unverified" {
        unverified.push("DataSource");
        unverified.push("ProviderId");
    }
    if trading_date.is_none() && period != "tick" && period != "timeshare" {
        unverified.push("TradingDate");
    }
    value["isolation"] = json!({
        "exchange": key.exchange.as_str(),
        "symbol": key.symbol.as_str(),
        "provider_id": if source == "Unverified" { Value::Null } else { Value::String(PROVIDER_ID.into()) },
        "query_provider_id": PROVIDER_ID,
        "data_source": source,
        "trading_date": trading_date,
        "period": period,
        "generation": generation,
        "location": location,
        "unverified_fields": unverified,
    });
}

/// Old SQLite tables are keyed by symbol only.
fn legacy_exchange_unverified(symbol: &str) -> bool {
    let exchanges: BTreeSet<String> = directory_entries()
        .into_iter()
        .filter(|entry| entry.symbol.eq_ignore_ascii_case(symbol))
        .map(|entry| entry.exchange.to_ascii_uppercase())
        .collect();
    exchanges.len() > 1
}

/// The local file importer locates files through a catalog that keeps one record
/// per symbol. Refuse the file when that record belongs to another exchange.
fn local_file_matches_exchange(key: &InstrumentKey) -> bool {
    let _ = code_table::load_catalog();
    let Some(record) = code_table::lookup(key.symbol.as_str()) else {
        return true;
    };
    let entries: Vec<_> = directory_entries()
        .into_iter()
        .filter(|entry| entry.symbol.eq_ignore_ascii_case(key.symbol.as_str()))
        .collect();
    let distinct: BTreeSet<String> = entries
        .iter()
        .map(|entry| entry.exchange.to_ascii_uppercase())
        .collect();
    if distinct.len() <= 1 {
        return true;
    }
    let record_exchange = if Exchange::new(&record.market).is_ok() {
        record.market.to_ascii_uppercase()
    } else {
        format!("MKT{}", record.market_id)
    };
    record_exchange.eq_ignore_ascii_case(key.exchange.as_str())
}

fn validate_local_file_provenance(imported: &historical_data::ImportedHistory) -> Result<(), QueryError> {
    let provider = ProviderId::new(PROVIDER_ID)
        .map_err(|_| QueryError::new(QueryErrorCode::InvalidArgument, "Provider 标识无效"))?;
    let provenance = Provenance::new(
        provider,
        DataMode::Native,
        OriginEvidence::VerifiedLocalFile,
        &format!("local-file:{}", imported.source),
        None,
    )
    .map_err(|error| QueryError::new(QueryErrorCode::InvalidData, error.to_string()))?;
    if provenance.source() != MarketDataSource::LocalFile {
        return Err(QueryError::new(
            QueryErrorCode::InvalidData,
            "本地文件来源校验失败",
        ));
    }
    let _ = &imported.bars;
    Ok(())
}

fn validate_timeshare(
    key: &InstrumentKey,
    date: &str,
    day: &minute_history_cache::HistoricalDay,
) -> Result<(), QueryError> {
    let trading_date = TradingDate::from_str(date)
        .map_err(|_| QueryError::new(QueryErrorCode::InvalidArgument, "交易日无效"))?;
    let convert = |value: f32| super::decimal_from_float(f64::from(value));
    let points = day
        .records
        .iter()
        .map(|record| {
            let time = UtcMillis::from_unix_seconds(i64::from(record.source.time_unix))
                .map_err(|_| QueryError::new(QueryErrorCode::InvalidData, "分时时间超出范围"))?;
            Ok(TimesharePoint {
                time,
                price: convert(record.source.close),
                average_price: convert(record.source.field_1c_average_line),
                volume: convert(record.source.volume),
                direction_flag: Some(DirectionFlag::Raw(record.flag)),
            })
        })
        .collect::<Result<Vec<_>, QueryError>>()?;
    let series = HistoricalTimeshare {
        instrument: key.clone(),
        trading_date,
        points,
        previous_settlement: convert(day.previous_settlement),
    };
    let provider = ProviderId::new(PROVIDER_ID)
        .map_err(|_| QueryError::new(QueryErrorCode::InvalidArgument, "Provider 标识无效"))?;
    let provenance = Provenance::new(
        provider,
        DataMode::Native,
        OriginEvidence::VerifiedLocalHistoricalSnapshot,
        "local-historical-snapshot",
        None,
    )
    .map_err(|error| QueryError::new(QueryErrorCode::InvalidData, error.to_string()))?;
    let sourced = Sourced::new(series, Some(provenance))
        .map_err(|error| QueryError::new(QueryErrorCode::InvalidData, error.to_string()))?;
    if sourced.provenance().source() != MarketDataSource::LocalHistoricalMemoryCache {
        return Err(QueryError::new(
            QueryErrorCode::InvalidData,
            "本地历史分时缓存来源校验失败",
        ));
    }
    Ok(())
}

fn mode_name(mode: DataMode) -> String {
    match mode {
        DataMode::Native => "Native".into(),
        DataMode::Replay { run_id } => format!("Replay:{run_id}"),
        DataMode::Fixture => "Fixture".into(),
    }
}

fn isolated_result(
    kind: DatasetKind,
    key: &InstrumentKey,
    period: &str,
    trading_date: Option<&str>,
    selection: HistoricalSelection,
    generation: u64,
) -> QueryResult<Value> {
    let records = isolated();
    let found = records.iter().find(|record| {
        record.kind == kind
            && record.exchange.eq_ignore_ascii_case(key.exchange.as_str())
            && record.symbol.eq_ignore_ascii_case(key.symbol.as_str())
            && record.period == period
            && trading_date.is_none_or(|date| record.trading_date == date)
            && match selection {
                HistoricalSelection::TestData => {
                    record.source == "TestData" && record.mode == DataMode::Fixture
                }
                HistoricalSelection::Replay => matches!(record.mode, DataMode::Replay { .. }),
                HistoricalSelection::Default => false,
            }
    });
    match found {
        Some(record) => {
            let mut value = record.payload.clone();
            value["isolation"] = json!({
                "exchange": record.exchange,
                "symbol": record.symbol,
                "provider_id": record.provider_id,
                "data_source": record.source,
                "trading_date": record.trading_date,
                "period": record.period,
                "mode": mode_name(record.mode),
                "generation": generation,
                "unverified_fields": [],
            });
            QueryResult::Data {
                value,
                source: record.source.clone(),
                mode: mode_name(record.mode),
                provider: record.provider_id.clone(),
            }
        }
        None => QueryResult::NoData {
            reason: "没有符合所选来源和隔离键的历史记录".into(),
        },
    }
}

/// Store a TestData or Replay historical record under its full isolation key.
#[cfg(test)]
#[allow(clippy::too_many_arguments)]
pub(crate) fn put_isolated_for_tests(
    kind: &str,
    exchange: &str,
    symbol: &str,
    provider_id: &str,
    source: &str,
    mode: DataMode,
    trading_date: &str,
    period: &str,
    payload: Value,
) {
    let kind = match kind {
        "timeshare" => DatasetKind::Timeshare,
        "tick" => DatasetKind::Tick,
        _ => DatasetKind::Kline,
    };
    isolated().push(IsolatedRecord {
        kind,
        exchange: exchange.into(),
        symbol: symbol.into(),
        provider_id: provider_id.into(),
        source: source.into(),
        mode,
        trading_date: trading_date.into(),
        period: period.into(),
        payload,
    });
}

#[cfg(test)]
pub(crate) fn reset_isolated_for_tests() {
    isolated().clear();
}

#[cfg(test)]
mod tests;
