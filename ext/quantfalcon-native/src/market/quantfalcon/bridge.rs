// SPDX-License-Identifier: GPL-3.0-only
//! Status and market rows transferred from Rust to TSX. Passwords are never returned.

use super::{
    adapter::{Adapter, QuantFalconMarketAdapter},
    credentials,
    data::{MarketOutput, SourcedOutput},
};
use crate::market::domain::{admission::MarketDataSource, *};
use crate::quote::live::LiveQuote;
use nsh_core::prelude::*;
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};

#[derive(Debug, Clone, PartialEq, Eq, JsObject)]
pub struct QuantFalconMarketStatusDto {
    pub state: String,
    pub connection_state: String,
    pub authentication_state: String,
    pub source: String,
    pub authenticated: bool,
    pub error: String,
    pub latency: String,
    pub subscriptions: Vec<String>,
    pub real_market_connected: bool,
    pub last_frame: String,
}

#[derive(Debug, Clone, PartialEq, Eq, JsObject)]
pub struct QuantFalconMarketLevelDto {
    pub side: String,
    pub level: u32,
    pub price: String,
    pub volume: String,
}

#[derive(Debug, Clone, PartialEq, Eq, JsObject)]
pub struct QuantFalconMarketOutputDto {
    pub kind: String,
    pub exchange: String,
    pub symbol: String,
    pub source: String,
    pub detail: String,
    pub last: String,
    pub period: String,
    pub time: String,
    pub open: String,
    pub high: String,
    pub low: String,
    pub close: String,
    pub volume: String,
    pub levels: Vec<QuantFalconMarketLevelDto>,
}

static ADAPTER: LazyLock<Mutex<Adapter>> = LazyLock::new(|| Mutex::new(Adapter::new()));
static LAST_LOGIN_ATTEMPT: LazyLock<Mutex<Option<Instant>>> = LazyLock::new(|| Mutex::new(None));
const LOGIN_RETRY_GAP: Duration = Duration::from_secs(3);
const LOGIN_REJECT_GAP: Duration = Duration::from_secs(20);

fn status_dto(adapter: &mut Adapter) -> QuantFalconMarketStatusDto {
    let status = adapter.get_status();
    let is_mock = status.source.contains("Mock");
    QuantFalconMarketStatusDto {
        state: status.state.as_str().into(),
        connection_state: if status.transport_connected {
            "已连接".into()
        } else {
            "未连接".into()
        },
        authentication_state: if status.authenticated {
            if is_mock {
                "Mock 认证通过".into()
            } else {
                "已登录".into()
            }
        } else {
            "未认证".into()
        },
        source: status.source,
        authenticated: status.authenticated,
        error: status.error.unwrap_or_default(),
        latency: status
            .latency_ms
            .map(|latency| format!("{latency} ms"))
            .unwrap_or_else(|| "未测量".into()),
        subscriptions: status
            .subscriptions
            .into_iter()
            .map(|(symbol, state)| format!("{symbol} · {state}"))
            .collect(),
        real_market_connected: status.authenticated && status.transport_connected && !is_mock,
        last_frame: status.last_frame,
    }
}

fn optional(value: Option<Decimal>) -> String {
    value
        .map(|value| value.to_string())
        .unwrap_or_else(|| "—".into())
}

fn add_levels(target: &mut Vec<QuantFalconMarketLevelDto>, depth: &DepthSnapshot) {
    for (side, levels) in [("买", &depth.bids), ("卖", &depth.asks)] {
        for (index, level) in levels.iter().enumerate() {
            if let Some(level) = level {
                target.push(QuantFalconMarketLevelDto {
                    side: side.into(),
                    level: index as u32 + 1,
                    price: level.price.to_string(),
                    volume: optional(level.volume),
                });
            }
        }
    }
}

pub(crate) fn output_dto(output: &SourcedOutput) -> QuantFalconMarketOutputDto {
    let key = output.data.instrument();
    let mut dto = QuantFalconMarketOutputDto {
        kind: output.data.kind().into(),
        exchange: key.exchange.as_str().into(),
        symbol: key.symbol.as_str().into(),
        source: match output.source {
            MarketDataSource::TestData => "TestData",
            MarketDataSource::LivePush => "LivePush",
            MarketDataSource::HistoricalNetwork => "HistoricalNetwork",
            MarketDataSource::LocalFile => "LocalFile",
            MarketDataSource::LocalHistoricalMemoryCache => "LocalHistoricalMemoryCache",
        }
        .into(),
        detail: output.detail.clone(),
        last: "—".into(),
        period: "—".into(),
        time: "—".into(),
        open: "—".into(),
        high: "—".into(),
        low: "—".into(),
        close: "—".into(),
        volume: "—".into(),
        levels: Vec::new(),
    };
    let quote = match &output.data {
        MarketOutput::Snapshot(snapshot) => {
            if let Some(depth) = &snapshot.depth {
                add_levels(&mut dto.levels, depth);
            }
            snapshot.tick.as_ref()
        }
        MarketOutput::Tick(tick) => Some(tick),
        _ => None,
    };
    if let Some(tick) = quote {
        dto.last = optional(tick.last_price);
        dto.volume = optional(tick.volume);
        if let Some(time) = tick.exchange_timestamp {
            dto.time = time.as_unix_millis().to_string();
        }
        for (side, level) in [("买", tick.bid), ("卖", tick.ask)] {
            if let Some(level) = level {
                dto.levels.push(QuantFalconMarketLevelDto {
                    side: side.into(),
                    level: 1,
                    price: level.price.to_string(),
                    volume: optional(level.volume),
                });
            }
        }
    }
    match &output.data {
        MarketOutput::Depth(depth) => add_levels(&mut dto.levels, depth),
        MarketOutput::Bar(bar) => {
            dto.period = bar.period.as_str().into();
            dto.time = bar.time.as_unix_millis().to_string();
            dto.open = optional(bar.open);
            dto.high = optional(bar.high);
            dto.low = optional(bar.low);
            dto.close = optional(bar.close);
            dto.volume = optional(bar.volume);
        }
        _ => {}
    }
    dto
}

fn with_adapter<T>(action: impl FnOnce(&mut Adapter) -> T) -> T {
    let mut adapter = ADAPTER.lock().unwrap_or_else(|error| error.into_inner());
    action(&mut adapter)
}

pub fn status() -> QuantFalconMarketStatusDto {
    with_adapter(status_dto)
}

static LIVE_KLINE_NOTE: LazyLock<Mutex<String>> = LazyLock::new(|| Mutex::new(String::new()));

static HISTORY_LOCK: LazyLock<Mutex<()>> = LazyLock::new(|| Mutex::new(()));

pub fn live_history_handle() -> Result<crate::quote::live::LiveHandle, String> {
    with_adapter(|adapter| adapter.live_handle())
}

pub fn request_live_klines(symbol: String, period: String) -> Vec<crate::kline::Bar> {
    let _history = HISTORY_LOCK.lock().unwrap_or_else(|error| error.into_inner());
    let outcome = live_history_handle().and_then(|handle| handle.request_klines(&symbol, &period));
    match outcome {
        Ok(status) => {
            *LIVE_KLINE_NOTE
                .lock()
                .unwrap_or_else(|error| error.into_inner()) = status.kline_message.clone();
            if let Ok(parsed) = crate::kline::parse_period(&period) {
                let _ = crate::kline::remember_live_series(&symbol, parsed, status.kline_bars.clone());
            }
            status.kline_bars
        }
        Err(error) => {
            *LIVE_KLINE_NOTE
                .lock()
                .unwrap_or_else(|e| e.into_inner()) = error;
            Vec::new()
        }
    }
}

/// Asks for the newest page again and merges it into the series on screen, older pages included.
/// Empty when nothing came or another series is shown by now.
pub fn request_recent_klines(symbol: String, period: String) -> Vec<crate::kline::Bar> {
    let _history = HISTORY_LOCK.lock().unwrap_or_else(|error| error.into_inner());
    let Ok(parsed) = crate::kline::parse_period(&period) else {
        return Vec::new();
    };
    live_history_handle()
        .and_then(|handle| handle.request_klines(&symbol, &period))
        .ok()
        .and_then(|status| crate::kline::merge_recent_page(&symbol, parsed, &status.kline_bars))
        .unwrap_or_default()
}

pub fn request_older_ticks(symbol: String, before_unix: i32) -> crate::quote::live::LiveStatus {
    let _history = HISTORY_LOCK.lock().unwrap_or_else(|error| error.into_inner());
    let outcome = live_history_handle()
        .and_then(|handle| handle.request_older_klines(&symbol, "Tick", before_unix, 0));
    match outcome {
        Ok(status) => status,
        Err(error) => crate::quote::live::LiveStatus {
            kline_message: error,
            kline_done: true,
            ..crate::quote::live::LiveStatus::default()
        },
    }
}

pub fn request_older_klines(
    symbol: String,
    period: String,
    before_unix: i32,
    loaded_count: i32,
) -> Vec<crate::kline::Bar> {
    let _history = HISTORY_LOCK.lock().unwrap_or_else(|error| error.into_inner());
    let outcome = live_history_handle().and_then(|handle| {
        handle.request_older_klines(&symbol, &period, before_unix, loaded_count)
    });
    match outcome {
        Ok(status) => {
            *LIVE_KLINE_NOTE
                .lock()
                .unwrap_or_else(|error| error.into_inner()) = status.kline_message.clone();
            if status.kline_bars.is_empty() {
                return Vec::new();
            }
            match crate::kline::parse_period(&period)
                .and_then(|parsed| crate::kline::merge_live_series(&symbol, parsed, &status.kline_bars))
            {
                Ok(merged) => merged,
                Err(_) => status.kline_bars,
            }
        }
        Err(error) => {
            *LIVE_KLINE_NOTE
                .lock()
                .unwrap_or_else(|error| error.into_inner()) = error;
            Vec::new()
        }
    }
}

pub fn live_kline_note() -> String {
    LIVE_KLINE_NOTE
        .lock()
        .unwrap_or_else(|error| error.into_inner())
        .clone()
}

pub fn request_live_timeshare(
    symbol: String,
    trade_date: String,
) -> crate::quote::live::LiveStatus {
    let _history = HISTORY_LOCK.lock().unwrap_or_else(|error| error.into_inner());
    let outcome = live_history_handle().and_then(|handle| handle.request_timeshare(&symbol, &trade_date));
    match outcome {
        Ok(status) => {
            *LIVE_KLINE_NOTE
                .lock()
                .unwrap_or_else(|error| error.into_inner()) = status.kline_message.clone();
            status
        }
        Err(error) => {
            *LIVE_KLINE_NOTE
                .lock()
                .unwrap_or_else(|e| e.into_inner()) = error.clone();
            crate::quote::live::LiveStatus {
                kline_message: error,
                kline_done: true,
                ..crate::quote::live::LiveStatus::default()
            }
        }
    }
}

pub fn request_live_ticks(symbol: String) -> crate::quote::live::LiveStatus {
    let _history = HISTORY_LOCK.lock().unwrap_or_else(|error| error.into_inner());
    let outcome = live_history_handle().and_then(|handle| handle.request_klines(&symbol, "Tick"));
    match outcome {
        Ok(status) => {
            *LIVE_KLINE_NOTE
                .lock()
                .unwrap_or_else(|error| error.into_inner()) = status.kline_message.clone();
            status
        }
        Err(error) => {
            *LIVE_KLINE_NOTE
                .lock()
                .unwrap_or_else(|e| e.into_inner()) = error.clone();
            crate::quote::live::LiveStatus {
                kline_message: error,
                kline_done: true,
                ..crate::quote::live::LiveStatus::default()
            }
        }
    }
}

pub fn live_quote(symbol: &str) -> Option<LiveQuote> {
    with_adapter(|adapter| adapter.live_quote(symbol))
}

/// Merges the latest timed quote into the remembered day, week, month or minute series.
/// Other periods only move the bar in progress; `request_recent_klines` brings their new bars.
pub fn refresh_live_day_chart(symbol: &str, period: &str) -> Vec<crate::kline::Bar> {
    let Ok(parsed) = crate::kline::parse_period(period) else {
        return Vec::new();
    };
    if matches!(parsed, crate::kline::Period::Tick | crate::kline::Period::TimeShare) {
        return Vec::new();
    }
    let Some(quote) = live_quote(symbol) else {
        return Vec::new();
    };
    crate::kline::refresh_live_series(symbol, parsed, &quote).unwrap_or_default()
}

#[allow(dead_code)]
pub fn live_quotes() -> Vec<LiveQuote> {
    with_adapter(|adapter| adapter.live_quotes())
}

/// Session status of the live quote channels, TAS link included.
pub fn live_status() -> crate::quote::live::LiveStatus {
    with_adapter(|adapter| adapter.live_status())
}

pub fn startup_snapshot() -> Option<Option<crate::startup::QuoteSnapshot>> {
    match ADAPTER.try_lock() {
        Ok(adapter) => Some(adapter.startup_snapshot()),
        Err(std::sync::TryLockError::Poisoned(error)) => {
            Some(error.into_inner().startup_snapshot())
        }
        Err(std::sync::TryLockError::WouldBlock) => None,
    }
}

pub fn test_process() -> bool {
    let Ok(exe) = std::env::current_exe() else {
        return false;
    };
    let name = exe.to_string_lossy().to_ascii_lowercase();
    name.contains("headless")
        || name.contains("nsh-test")
        || name.contains("nsh_test")
        || name.contains("-test")
        || name.ends_with("test.exe")
}

pub fn autostart_allowed() -> bool {
    if matches!(
        std::env::var(crate::local_values::ENV_LIVE_AUTOSTART).ok().as_deref(),
        Some("0") | Some("false") | Some("off")
    ) {
        return false;
    }
    if matches!(
        std::env::var(crate::local_values::ENV_LIVE_AUTOSTART).ok().as_deref(),
        Some("1") | Some("true") | Some("on")
    ) {
        return true;
    }
    let Ok(exe) = std::env::current_exe() else {
        return true;
    };
    let name = exe.to_string_lossy().to_ascii_lowercase();
    !(name.contains("headless")
        || name.contains("nsh-test")
        || name.contains("nsh_test")
        || name.contains("-test")
        || name.ends_with("test.exe"))
}

fn begin_quantfalcon_saved() -> QuantFalconMarketStatusDto {
    let install_dir = crate::quote::live::default_install_dir();
    match crate::quote::autologin::load_saved_login(&install_dir) {
        Some(saved) => {
            let account = saved.account().to_owned();
            let password = saved.password().to_owned();
            drop(saved);
            with_adapter(|adapter| {
                let _ = adapter.begin_authenticate(&account, &password);
                status_dto(adapter)
            })
        }
        None => with_adapter(|adapter| {
            adapter.session.error = Some(
                "未在本机QuantFalcon安装目录找到已保存的行情登录信息（sys\\Userinfo.dat、config.ini、PassWord.ini）。"
                    .into(),
            );
            status_dto(adapter)
        }),
    }
}

/// Starts saved-state login when needed and leaves the wait to the live worker.
pub fn ensure_login() -> QuantFalconMarketStatusDto {
    let current = status();
    if current.authenticated || !autostart_allowed() {
        return current;
    }
    let pending = matches!(
        current.state.as_str(),
        "Connecting" | "AwaitingAuthentication"
    );
    if pending {
        return current;
    }
    let gap = if current.state == "Rejected" {
        LOGIN_REJECT_GAP
    } else {
        LOGIN_RETRY_GAP
    };
    let mut last = LAST_LOGIN_ATTEMPT
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    if last.is_none_or(|at| at.elapsed() >= gap) {
        *last = Some(Instant::now());
        drop(last);
        return begin_quantfalcon_saved();
    }
    current
}

pub fn ensure_board(symbols: Vec<String>) -> QuantFalconMarketStatusDto {
    let _ = ensure_login();
    with_adapter(|adapter| {
        adapter.replace_live_board(symbols);
        status_dto(adapter)
    })
}

pub fn outputs() -> Vec<QuantFalconMarketOutputDto> {
    with_adapter(|adapter| {
        adapter.get_status();
        adapter.outputs().iter().map(output_dto).collect()
    })
}

pub fn connect() -> QuantFalconMarketStatusDto {
    with_adapter(|adapter| {
        let _ = adapter.connect();
        status_dto(adapter)
    })
}

pub fn disconnect() -> QuantFalconMarketStatusDto {
    with_adapter(|adapter| {
        adapter.disconnect();
        status_dto(adapter)
    })
}

pub fn reconnect() -> QuantFalconMarketStatusDto {
    with_adapter(|adapter| {
        let _ = adapter.reconnect();
        status_dto(adapter)
    })
}

pub fn authenticate(account: String, mut password: String) -> QuantFalconMarketStatusDto {
    let result = with_adapter(|adapter| {
        let _ = adapter.authenticate(&account, &password);
        status_dto(adapter)
    });
    credentials::wipe_password(&mut password);
    result
}

pub fn authenticate_saved() -> QuantFalconMarketStatusDto {
    match credentials::load() {
        Ok(Some((account, mut password))) => {
            let status = authenticate(account, password.clone());
            credentials::wipe_password(&mut password);
            status
        }
        Ok(None) => with_adapter(|adapter| {
            adapter.session.error = Some("没有已保存的行情账号。".into());
            status_dto(adapter)
        }),
        Err(error) => with_adapter(|adapter| {
            adapter.session.error = Some(error.message().into());
            status_dto(adapter)
        }),
    }
}

pub fn authenticate_quantfalcon_saved() -> QuantFalconMarketStatusDto {
    let install_dir = crate::quote::live::default_install_dir();
    match crate::quote::autologin::load_saved_login(&install_dir) {
        Some(saved) => {
            let account = saved.account().to_owned();
            let password = saved.password().to_owned();
            drop(saved);
            authenticate(account, password)
        }
        None => with_adapter(|adapter| {
            adapter.session.error = Some(
                "未在本机QuantFalcon安装目录找到已保存的行情登录信息（sys\\Userinfo.dat、config.ini、PassWord.ini）。"
                    .into(),
            );
            status_dto(adapter)
        }),
    }
}

pub fn autologin_state() -> String {
    crate::quote::autologin::autologin_state(&crate::quote::live::default_install_dir())
}

pub fn subscribe(symbol: String) -> QuantFalconMarketStatusDto {
    with_adapter(|adapter| {
        let _ = adapter.subscribe(&symbol);
        status_dto(adapter)
    })
}

pub fn unsubscribe(symbol: String) -> QuantFalconMarketStatusDto {
    with_adapter(|adapter| {
        let _ = adapter.unsubscribe(&symbol);
        status_dto(adapter)
    })
}

pub fn save_credentials(account: String, mut password: String) -> String {
    let result = credentials::save(&account, &password);
    credentials::wipe_password(&mut password);
    match result {
        Ok(()) => "凭据已保存到 Windows 凭据管理器。".into(),
        Err(error) => error.message().into(),
    }
}

pub fn saved_account() -> String {
    credentials::saved_account()
        .ok()
        .flatten()
        .unwrap_or_default()
}

pub fn delete_credentials() -> String {
    match credentials::delete() {
        Ok(()) => "已删除本应用保存的行情凭据。".into(),
        Err(error) => error.message().into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::market::quantfalcon::data::parse_mock_output;

    #[test]
    fn rust_output_dto_preserves_kind_source_precision_and_depth() {
        let bytes = br#"{"source":"TestData","kind":"Snapshot","exchange":"SHFE","symbol":"rb2701","last":"3500.1250","volume":"12","volume_kind":"SessionCumulative","bids":[{"price":"3500.0000","volume":"8"}],"asks":[{"price":"3501.0000","volume":null}]}"#;
        let dto = output_dto(&parse_mock_output(bytes).unwrap());
        // Serialize the same public DTO fields used by the generated NSH binding.
        let transfer = serde_json::json!({
            "kind": dto.kind,
            "symbol": dto.symbol,
            "source": dto.source,
            "last": dto.last,
            "levels": dto.levels.iter().map(|level| serde_json::json!({
                "side": level.side, "level": level.level,
                "price": level.price, "volume": level.volume
            })).collect::<Vec<_>>()
        });
        let text = serde_json::to_string(&transfer).unwrap();
        let received: serde_json::Value = serde_json::from_str(&text).unwrap();
        assert_eq!(received["kind"], "Snapshot");
        assert_eq!(received["source"], "TestData");
        assert_eq!(received["symbol"], "rb2701");
        assert_eq!(received["last"], "3500.1250");
        assert_eq!(received["levels"][0]["price"], "3500.0000");
        assert_eq!(received["levels"][1]["volume"], "—");
    }

    #[test]
    fn fresh_production_status_does_not_claim_real_connection() {
        let mut adapter = Adapter::new();
        let status = status_dto(&mut adapter);
        assert!(!status.real_market_connected);
        assert!(!status.authenticated);
        assert_eq!(status.state, "Disconnected");
        assert_eq!(status.latency, "未测量");
    }
}
