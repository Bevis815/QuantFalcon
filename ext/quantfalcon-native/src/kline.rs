// SPDX-License-Identifier: GPL-3.0-only
//! K-line bars and period names. History comes from the SQLite cache, then from
//! confirmed QuantFalcon `.dat` files. Missing or undecoded periods fail closed.

use crate::error::CoreError;
use crate::quote;
use crate::storage::{self, StoredBar};
use std::sync::{LazyLock, Mutex};

static LAST_SERIES: LazyLock<Mutex<Option<(String, String, Vec<Bar>)>>> =
    LazyLock::new(|| Mutex::new(None));
/// Set when the current `LAST_SERIES` came from a live 8206 history reply.
static LIVE_SERIES: LazyLock<Mutex<bool>> = LazyLock::new(|| Mutex::new(false));
/// Series shown lately, newest last. Opening one again draws it before the server answers.
static RECENT_SERIES: Mutex<Vec<(String, String, Vec<Bar>)>> = Mutex::new(Vec::new());
const RECENT_LIMIT: usize = 24;
static WEEK_MONTH_LIVE: LazyLock<Mutex<Option<(String, String, crate::market::kline_network::WeekMonthLive)>>> =
    LazyLock::new(|| Mutex::new(None));
static MINUTE_SLOTS: LazyLock<
    Mutex<std::collections::HashMap<(String, u16), crate::market::kline_network::MinuteLiveSlot>>,
> = LazyLock::new(|| Mutex::new(std::collections::HashMap::new()));
static MINUTE_CHART_COUNTER: LazyLock<Mutex<i32>> = LazyLock::new(|| Mutex::new(0));

#[allow(dead_code)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Period {
    TimeShare,
    Tick,
    Min1,
    Min3,
    Min5,
    Min10,
    Min15,
    Min30,
    Min60,
    Hour2,
    Hour3,
    Hour4,
    Sec5,
    Sec10,
    Sec15,
    Sec30,
    Day,
    Week,
    Month,
}

impl Period {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::TimeShare => "timeshare",
            Self::Tick => "tick",
            Self::Min1 => "min1",
            Self::Min3 => "min3",
            Self::Min5 => "min5",
            Self::Min10 => "min10",
            Self::Min15 => "min15",
            Self::Min30 => "min30",
            Self::Min60 => "min60",
            Self::Hour2 => "hour2",
            Self::Hour3 => "hour3",
            Self::Hour4 => "hour4",
            Self::Sec5 => "sec5",
            Self::Sec10 => "sec10",
            Self::Sec15 => "sec15",
            Self::Sec30 => "sec30",
            Self::Day => "day",
            Self::Week => "week",
            Self::Month => "month",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Bar {
    pub time_unix: i64,
    pub open: f64,
    pub high: f64,
    pub low: f64,
    pub close: f64,
    pub volume: f64,
    pub open_interest: f64,
    pub settlement: f64,
}

impl From<StoredBar> for Bar {
    fn from(bar: StoredBar) -> Self {
        Self {
            time_unix: bar.time_unix,
            open: bar.open,
            high: bar.high,
            low: bar.low,
            close: bar.close,
            volume: bar.volume,
            open_interest: bar.open_interest.unwrap_or(0.0),
            settlement: 0.0,
        }
    }
}

/// Reads cached bars, then a confirmed QuantFalcon history file. Empty results fail closed.
/// Reports whether the rows came from SQLite or a `.dat` file.
pub fn load_history_with_source(
    symbol: &str,
    period: Period,
) -> Result<(Vec<Bar>, String), CoreError> {
    let symbol = quote::history_symbol(symbol)?;
    if let Some(mut bars) = live_series(&symbol, period) {
        fill_settlement_from_file(&symbol, period, &mut bars);
        return Ok((bars, "live".into()));
    }
    let cached = storage::load_bars(&symbol, period.as_str())?;
    let cache_has_interest = cached.iter().all(|bar| bar.open_interest.is_some());
    if !cached.is_empty() && cache_has_interest {
        let mut bars: Vec<Bar> = cached.into_iter().map(Bar::from).collect();
        fill_settlement_from_file(&symbol, period, &mut bars);
        *LAST_SERIES.lock().unwrap_or_else(|e| e.into_inner()) =
            Some((symbol.clone(), period.as_str().into(), bars.clone()));
        *LIVE_SERIES.lock().unwrap_or_else(|e| e.into_inner()) = false;
        return Ok((bars, "sqlite".into()));
    }
    let imported = match crate::historical_data::import_quantfalcon_history(&symbol, period) {
        Ok(imported) => imported,
        Err(err) if !cached.is_empty() => {
            let mut bars: Vec<Bar> = cached.into_iter().map(Bar::from).collect();
            fill_settlement_from_file(&symbol, period, &mut bars);
            *LAST_SERIES.lock().unwrap_or_else(|e| e.into_inner()) =
                Some((symbol.clone(), period.as_str().into(), bars.clone()));
            *LIVE_SERIES.lock().unwrap_or_else(|e| e.into_inner()) = false;
            let _ = err;
            return Ok((bars, "sqlite".into()));
        }
        Err(err) => return Err(err),
    };
    let stored: Vec<StoredBar> = imported
        .bars
        .iter()
        .map(|bar| StoredBar {
            time_unix: bar.time_unix,
            open: bar.open,
            high: bar.high,
            low: bar.low,
            close: bar.close,
            volume: bar.volume,
            open_interest: Some(bar.open_interest),
        })
        .collect();
    // Headless tests may have no app data directory. The decoded file rows still
    // stay in memory for this process; SQLite is written when the directory exists.
    if let Err(err) = storage::insert_bars(&symbol, period.as_str(), &stored) {
        let message = err.to_string();
        if !message.contains("app data directory") {
            return Err(err);
        }
    }
    *LAST_SERIES.lock().unwrap_or_else(|e| e.into_inner()) =
        Some((symbol, period.as_str().into(), imported.bars.clone()));
    *LIVE_SERIES.lock().unwrap_or_else(|e| e.into_inner()) = false;
    Ok((imported.bars, imported.source))
}

fn fill_settlement_from_file(symbol: &str, period: Period, bars: &mut [Bar]) {
    let Ok(imported) = crate::historical_data::import_quantfalcon_history(symbol, period) else {
        return;
    };
    let values: std::collections::HashMap<i64, f64> = imported
        .bars
        .into_iter()
        .filter(|bar| bar.settlement > 0.0)
        .map(|bar| (bar.time_unix, bar.settlement))
        .collect();
    for bar in bars {
        if let Some(value) = values.get(&bar.time_unix) {
            bar.settlement = *value;
        }
    }
}

fn live_series(symbol: &str, period: Period) -> Option<Vec<Bar>> {
    if !*LIVE_SERIES.lock().unwrap_or_else(|e| e.into_inner()) {
        return None;
    }
    let guard = LAST_SERIES.lock().unwrap_or_else(|e| e.into_inner());
    let (cached_symbol, cached_period, bars) = guard.as_ref()?;
    if cached_symbol == symbol && cached_period == period.as_str() && !bars.is_empty() {
        Some(bars.clone())
    } else {
        None
    }
}

/// Keeps the bars just received from the 8206 history reply for indicators and formulas.
pub fn remember_live_series(symbol: &str, period: Period, bars: Vec<Bar>) -> Result<(), CoreError> {
    if bars.is_empty() {
        return Ok(());
    }
    let symbol = quote::history_symbol(symbol)?;
    seed_live_merge(&symbol, period, &bars);
    store_live_series(symbol, period, bars);
    Ok(())
}

fn store_live_series(symbol: String, period: Period, bars: Vec<Bar>) {
    let mut recent = RECENT_SERIES.lock().unwrap_or_else(|e| e.into_inner());
    recent.retain(|(item, code, _)| *item != symbol || code != period.as_str());
    if recent.len() >= RECENT_LIMIT {
        recent.remove(0);
    }
    recent.push((symbol.clone(), period.as_str().into(), bars.clone()));
    drop(recent);
    *LAST_SERIES.lock().unwrap_or_else(|e| e.into_inner()) =
        Some((symbol, period.as_str().into(), bars));
    *LIVE_SERIES.lock().unwrap_or_else(|e| e.into_inner()) = true;
}

fn seed_live_merge(symbol: &str, period: Period, bars: &[Bar]) {
    if matches!(period, Period::Week | Period::Month) {
        *WEEK_MONTH_LIVE.lock().unwrap_or_else(|e| e.into_inner()) = Some((
            symbol.to_string(),
            period.as_str().to_string(),
            crate::market::kline_network::WeekMonthLive::default(),
        ));
    }
    let Some(code) = crate::market::kline_network::period_code(period) else {
        return;
    };
    if crate::trade_calendar::minute_bucket_seconds(code).is_none() {
        return;
    }
    let Some(last) = bars.last() else {
        return;
    };
    let mut slots = MINUTE_SLOTS.lock().unwrap_or_else(|e| e.into_inner());
    slots.insert(
        (symbol.to_string(), code),
        crate::market::kline_network::MinuteLiveSlot {
            bar: last.clone(),
            counter: 0,
            volume_baseline: None,
            applied_time: 0,
            applied_volume: None,
        },
    );
    *MINUTE_CHART_COUNTER.lock().unwrap_or_else(|e| e.into_inner()) = 0;
}

/// Applies one timed quote to the minute slots that the chart merge reads.
pub fn note_live_quote(quote: &crate::quote::live::LiveQuote) {
    crate::tick_book::note_live(quote);
    let Ok(symbol) = quote::history_symbol(&quote.symbol) else {
        return;
    };
    let Some(time_unix) = quote.time_unix else {
        return;
    };
    let live = crate::market::kline_network::LiveDayQuote {
        time_unix,
        open: quote.open,
        last: quote.last,
        high: quote.high,
        low: quote.low,
        volume: quote.volume,
        open_interest: quote.open_interest,
    };
    let mut slots = MINUTE_SLOTS.lock().unwrap_or_else(|e| e.into_inner());
    for code in [1_u16, 2, 3, 0x0e] {
        let Some(slot) = slots.get_mut(&(symbol.clone(), code)) else {
            continue;
        };
        let _ = crate::market::kline_network::update_minute_slot(
            slot,
            quote.market,
            quote.name_id,
            code,
            live,
        );
    }
}

fn live_quote_fields(quote: &crate::quote::live::LiveQuote) -> Option<crate::market::kline_network::LiveDayQuote> {
    Some(crate::market::kline_network::LiveDayQuote {
        time_unix: quote.time_unix?,
        open: quote.open,
        last: quote.last,
        high: quote.high,
        low: quote.low,
        volume: quote.volume,
        open_interest: quote.open_interest,
    })
}

/// Merges the latest quote into the remembered day, week, month or minute series.
pub fn refresh_live_series(
    symbol: &str,
    period: Period,
    quote: &crate::quote::live::LiveQuote,
) -> Option<Vec<Bar>> {
    let symbol = quote::history_symbol(symbol).ok()?;
    let live = live_quote_fields(quote)?;
    let mut bars = live_series(&symbol, period)?;
    let before = bars.clone();
    let changed = match period {
        Period::Day => crate::market::kline_network::merge_live_day_bar(
            &mut bars,
            quote.market,
            quote.name_id,
            live,
        ),
        Period::Week | Period::Month => {
            let mut guard = WEEK_MONTH_LIVE.lock().unwrap_or_else(|e| e.into_inner());
            let state = guard.get_or_insert_with(|| {
                (
                    symbol.clone(),
                    period.as_str().into(),
                    crate::market::kline_network::WeekMonthLive::default(),
                )
            });
            if state.0 != symbol || state.1 != period.as_str() {
                *state = (
                    symbol.clone(),
                    period.as_str().into(),
                    crate::market::kline_network::WeekMonthLive::default(),
                );
            }
            crate::market::kline_network::merge_live_week_month_bar(
                &mut bars,
                quote.market,
                quote.name_id,
                live,
                &mut state.2,
                period == Period::Month,
            )
        }
        Period::Min1 | Period::Min3 | Period::Min5 | Period::Min15 => {
            note_live_quote(quote);
            let code = crate::market::kline_network::period_code(period)?;
            let slots = MINUTE_SLOTS.lock().unwrap_or_else(|e| e.into_inner());
            let slot = slots.get(&(symbol.clone(), code))?;
            let mut counter = MINUTE_CHART_COUNTER.lock().unwrap_or_else(|e| e.into_inner());
            crate::market::kline_network::merge_live_minute_bar(&mut bars, slot, code, &mut counter)
        }
        // The other periods take new bars from the server; the last price moves the bar in progress.
        _ => match (bars.last_mut(), live.last) {
            (Some(bar), Some(last)) if last > 0.0 && live.time_unix >= bar.time_unix => {
                bar.close = last;
                bar.high = bar.high.max(last);
                bar.low = bar.low.min(last);
                true
            }
            _ => false,
        },
    };
    if !changed || bars == before {
        return None;
    }
    store_live_series(symbol, period, bars.clone());
    Some(bars)
}

/// Drops the live series so the next local read can use SQLite or a `.dat` file.
pub fn clear_live_series() {
    *LIVE_SERIES.lock().unwrap_or_else(|e| e.into_inner()) = false;
    *WEEK_MONTH_LIVE.lock().unwrap_or_else(|e| e.into_inner()) = None;
    MINUTE_SLOTS.lock().unwrap_or_else(|e| e.into_inner()).clear();
    *MINUTE_CHART_COUNTER.lock().unwrap_or_else(|e| e.into_inner()) = 0;
}

/// Makes a series shown earlier the current one again, for the chart and its indicators.
pub fn reopen_series(symbol: &str, period: Period) -> Option<Vec<Bar>> {
    let symbol = quote::history_symbol(symbol).ok()?;
    let bars = RECENT_SERIES
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .iter()
        .find(|(item, code, _)| *item == symbol && code == period.as_str())
        .map(|(_, _, bars)| bars.clone())?;
    *LAST_SERIES.lock().unwrap_or_else(|e| e.into_inner()) = Some((symbol, period.as_str().into(), bars.clone()));
    Some(bars)
}

/// Merges the newest page into the series on screen. `None` once another series is shown.
pub fn merge_recent_page(symbol: &str, period: Period, page: &[Bar]) -> Option<Vec<Bar>> {
    let wanted = quote::history_symbol(symbol).ok()?;
    let newest = LAST_SERIES
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .as_ref()
        .filter(|(item, code, _)| *item == wanted && code == period.as_str())
        .and_then(|(_, _, bars)| bars.last())
        .map(|bar| bar.time_unix)?;
    // A page that starts after the bars on screen would leave a hole: it replaces them.
    if page.first()?.time_unix > newest {
        remember_live_series(symbol, period, page.to_vec()).ok()?;
        return Some(page.to_vec());
    }
    merge_live_series(symbol, period, page).ok()
}

/// Merges an older history page into the remembered series. Bars are keyed by time.
pub fn merge_live_series(symbol: &str, period: Period, page: &[Bar]) -> Result<Vec<Bar>, CoreError> {
    let symbol = quote::history_symbol(symbol)?;
    let mut by_time = std::collections::BTreeMap::new();
    if let Some((cached_symbol, cached_period, bars)) = LAST_SERIES
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone()
    {
        if cached_symbol == symbol && cached_period == period.as_str() {
            for bar in bars {
                by_time.insert(bar.time_unix, bar);
            }
        }
    }
    for bar in page {
        by_time.insert(bar.time_unix, bar.clone());
    }
    let merged: Vec<Bar> = by_time.into_values().collect();
    remember_live_series(&symbol, period, merged.clone())?;
    Ok(merged)
}

/// Reads bars already stored in SQLite. Does not open QuantFalcon files.
pub fn cached_history(symbol: &str, period: Period) -> Result<Vec<Bar>, CoreError> {
    let symbol = quote::history_symbol(symbol)?;
    if let Some((cached_symbol, cached_period, bars)) = LAST_SERIES
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone()
    {
        if cached_symbol == symbol && cached_period == period.as_str() && !bars.is_empty() {
            return Ok(bars);
        }
    }
    let bars = storage::load_bars(&symbol, period.as_str())?;
    if bars.is_empty() {
        return Err(CoreError::not_connected(
            "kline",
            "本地缓存没有该合约的K线。",
        ));
    }
    if bars.iter().any(|bar| bar.open_interest.is_none()) {
        if let Ok(imported) = crate::historical_data::import_quantfalcon_history(&symbol, period) {
            if !imported.bars.is_empty() {
                return Ok(imported.bars);
            }
        }
    }
    Ok(bars.into_iter().map(Bar::from).collect())
}

pub fn parse_period(period: &str) -> Result<Period, CoreError> {
    match period {
        "timeshare" | "分时" => Ok(Period::TimeShare),
        "tick" | "Tick" => Ok(Period::Tick),
        "min1" | "1分钟" => Ok(Period::Min1),
        "min3" | "3分钟" => Ok(Period::Min3),
        "min5" | "5分钟" => Ok(Period::Min5),
        "min10" | "10分钟" => Ok(Period::Min10),
        "min15" | "15分钟" => Ok(Period::Min15),
        "min30" | "30分钟" => Ok(Period::Min30),
        "min60" | "60分钟" => Ok(Period::Min60),
        "hour2" | "2小时" => Ok(Period::Hour2),
        "hour3" | "3小时" => Ok(Period::Hour3),
        "hour4" | "4小时" => Ok(Period::Hour4),
        "sec5" | "5秒" => Ok(Period::Sec5),
        "sec10" | "10秒" => Ok(Period::Sec10),
        "sec15" | "15秒" => Ok(Period::Sec15),
        "sec30" | "30秒" => Ok(Period::Sec30),
        "day" | "日线" => Ok(Period::Day),
        "week" | "周线" => Ok(Period::Week),
        "month" | "月线" => Ok(Period::Month),
        other => Err(CoreError::invalid("kline", format!("未知周期 {other}"))),
    }
}

/// Stores one bar produced by a feed or a unit-test fixture.
#[cfg_attr(not(test), allow(dead_code))]
pub fn store_bar(symbol: &str, period: Period, bar: &Bar) -> Result<(), CoreError> {
    let symbol = quote::normalize_symbol(symbol)?;
    storage::insert_bar(
        &symbol,
        period.as_str(),
        &StoredBar {
            time_unix: bar.time_unix,
            open: bar.open,
            high: bar.high,
            low: bar.low,
            close: bar.close,
            volume: bar.volume,
            open_interest: Some(bar.open_interest),
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn history_is_not_fabricated() {
        let _guard = storage::test_guard();
        let _catalog = crate::code_table::test_guard();
        storage::reset_for_tests();
        crate::code_table::reset_for_tests();
        crate::historical_data::reset_data_dir_for_tests();
        assert!(load_history_with_source("RB2505", Period::Day).is_err());
        crate::code_table::reset_for_tests();
    }

    #[test]
    fn cached_bar_round_trips_without_inventing_neighbors() {
        let _guard = storage::test_guard();
        let dir = std::env::temp_dir().join(format!("quantfalcon-kline-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        storage::use_dir_for_tests(dir.clone());
        let bar = Bar {
            time_unix: 1_700_000_000,
            open: 1.0,
            high: 2.0,
            low: 0.5,
            close: 1.5,
            volume: 10.0,
            open_interest: 20.0,
            settlement: 0.0,
        };
        store_bar("RB2505", Period::Day, &bar).unwrap();
        let loaded = load_history_with_source("RB2505", Period::Day).unwrap().0;
        assert_eq!(loaded, vec![bar]);
        assert!(load_history_with_source("RB2505", Period::Min1).is_err());
        let _ = std::fs::remove_dir_all(dir);
        storage::reset_for_tests();
        clear_live_series();
    }

    #[test]
    fn live_series_is_kept_for_indicators_until_cleared() {
        let _guard = storage::test_guard();
        clear_live_series();
        let bar = Bar {
            time_unix: 1_700_000_060,
            open: 10.0,
            high: 11.0,
            low: 9.0,
            close: 10.5,
            volume: 3.0,
            open_interest: 4.0,
            settlement: 0.0,
        };
        remember_live_series("RB2505", Period::Day, vec![bar.clone()]).unwrap();
        let loaded = load_history_with_source("RB2505", Period::Day).unwrap();
        assert_eq!(loaded.0, vec![bar.clone()]);
        assert_eq!(loaded.1, "live");
        let older = Bar {
            time_unix: 1_699_999_000,
            open: 9.0,
            high: 9.5,
            low: 8.5,
            close: 9.2,
            volume: 2.0,
            open_interest: 5.0,
            settlement: 0.0,
        };
        let merged = merge_live_series("RB2505", Period::Day, &[older.clone()]).unwrap();
        assert_eq!(merged, vec![older, bar.clone()]);
        remember_live_series("RB2505", Period::Min30, vec![bar.clone()]).unwrap();
        assert!(merge_recent_page("RB2505", Period::Day, &[bar.clone()]).is_none());
        assert_eq!(reopen_series("RB2505", Period::Day).unwrap().len(), 2);
        assert_eq!(merge_recent_page("RB2505", Period::Day, &[bar]).unwrap().len(), 2);
        clear_live_series();
    }
}
