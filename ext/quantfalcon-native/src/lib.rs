// SPDX-License-Identifier: GPL-3.0-only
//! QuantFalcon native core. TSX imports this crate as `quantfalcon-native`.
//!
//! Heavy work, disk and sockets belong here. Unfinished behavior returns
//! [`error::CoreError`] instead of fabricated market or trading results.

include!(concat!(env!("OUT_DIR"), "/local_data.rs"));
include!(concat!(env!("OUT_DIR"), "/local_values.rs"));

mod account;
mod agent;
#[allow(dead_code)]
mod channel0;
mod bill_analysis;
mod chart;
mod condition_order;
mod diag;
mod code_table;
mod drawings;
mod line_names;
mod local_condition;
mod info_chain;
mod news_catalog;
mod holiday;
mod local_catalog;
mod pinyin;
mod pinyin_data;
mod quote_board;
mod screener;
mod tick_book;
mod configuration;
mod contract;
mod data_pack;
mod error;
mod expire;
mod formula;
mod formula_ext;
mod builtin_formulas;
mod formula_archive;
mod formula_library;
mod historical_data;
mod indicator;
mod kline;
mod log;
mod market;
mod session_time;
mod startup;
mod trade_calendar;
mod network;
mod order;
mod position;
mod price_warning;
mod dynamic_quote;
mod quote;

pub mod live_probe {
    pub use crate::code_table::{all_records, load_catalog, lookup};
    pub use crate::info_chain::{fetch as fetch_info_chain, fetch_events, fetch_news};
    pub use crate::quote::news as news_client;
    pub use crate::quote::autologin::{
        SavedLogin, autologin_state, load_saved_login, login_direct_enabled,
    };
    pub use crate::quote::fingerprint::{
        MachineFingerprint, collect as collect_machine, encode_time_token,
    };
    pub use crate::quote::live::{
        LivePhase, LiveQuote, LiveSession, LiveStatus, default_install_dir, resolve_endpoint,
    };
}
mod risk;
mod settings;
mod storage;
mod trading;
#[allow(dead_code)]
pub mod transport;
mod ui_layout;

use nsh_core::prelude::*;

/// What the nshm exports to TSX.
#[native_module("quantfalcon-native")]
fn native(registry: &mut Registry) {
    registry.module::<Core>();
}

#[derive(Debug, Clone, PartialEq, Eq, JsObject)]
pub struct RuntimeStatus {
    /// Product name.
    pub app_name: String,
    /// Quote feed state: `disconnected` until a real source is wired.
    pub quote_state: String,
    /// `paper` until the user authorizes live trading.
    pub trading_mode: String,
    /// Local storage note.
    pub storage: String,
    /// Network note.
    pub network: String,
    /// Chart note.
    pub chart: String,
}

/// One market folder from QuantFalcon `MenuFloder.ini`.
#[derive(Debug, Clone, PartialEq, Eq, JsObject)]
pub struct MarketGroupDto {
    pub section: String,
    pub name: String,
    pub code: String,
}

/// One watchlist row. Price fields stay empty while the feed is disconnected.
#[derive(Debug, Clone, PartialEq, Eq, JsObject)]
pub struct QuoteRowDto {
    pub symbol: String,
    pub name: String,
    pub last: String,
    pub bid: String,
    pub ask: String,
    pub change: String,
    pub open: String,
    pub high: String,
    pub low: String,
    pub volume: String,
    pub open_interest: String,
    pub bid_volume: String,
    pub ask_volume: String,
    pub settlement: String,
    pub previous_settlement: String,
    pub previous_close: String,
    pub today_delta_opi: String,
    pub delta_volume: String,
    pub delta_opi: String,
    pub week_base: String,
    pub month_base: String,
    pub speed: String,
    pub deposited: String,
    pub fund_flow: String,
    /// Six-byte `0x166`. Empty until the live session receives the field.
    pub option_volume: String,
    /// Six-byte `0x167`. Empty until the live session receives the field.
    pub option_interest: String,
    pub dynamic: String,
    pub source: String,
    pub market: String,
    pub decimal: String,
    /// Local `pb_Contract.Code` shown as 合约代码. Protocol NameID stays on the catalog row.
    pub name_id: String,
    pub contract_unit: String,
    pub is_main_contract: bool,
    pub last_trade_date: String,
    pub quote_unit: String,
    pub trade_unit: String,
}

/// One historical intraday point returned to the timeshare chart.
#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct HistoricalTimesharePointDto {
    pub time_unix: i64,
    pub time_label: String,
    /// Cache record `+0x08`, drawn as the price curve.
    pub price: f64,
    /// Cache record `+0x1c`, used by the average line when its mode is 0.
    pub average: f64,
    pub volume: f64,
    /// Cache record `+0x18`, the white line of the volume pane.
    pub open_interest: f64,
    /// Cache record `+0x24`, selects the volume bar color.
    pub flag: i64,
    /// `night` for records from 18:00 to 05:59, otherwise `day`.
    pub session: String,
}

/// Historical intraday result. `source` identifies where the records came from.
#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct HistoricalTimeshareDto {
    pub symbol: String,
    pub trade_date: String,
    pub source: String,
    pub note: String,
    pub previous_settlement: f64,
    pub points: Vec<HistoricalTimesharePointDto>,
}

/// One decoded history bar. Display strings and the numeric values the chart draws.
#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct HistoryBarDto {
    pub time_unix: i64,
    pub time: String,
    pub open: String,
    pub high: String,
    pub low: String,
    pub close: String,
    pub volume: String,
    pub open_value: f64,
    pub high_value: f64,
    pub low_value: f64,
    pub close_value: f64,
    pub volume_value: f64,
    pub open_interest: String,
    pub open_interest_value: f64,
    pub settlement_value: f64,
}

/// Result of reading local K-line history.
#[derive(Debug, Clone, PartialEq, Eq, JsObject)]
pub struct HistoryLoadDto {
    pub symbol: String,
    pub period: String,
    pub count: u32,
    pub source: String,
}

#[derive(Debug, Clone, PartialEq, Eq, JsObject)]
pub struct ContractSearchDto {
    pub code: String,
    pub name: String,
    pub market: String,
    /// Catalog symbol used to open the contract (`J2701`, `RB2701`, `AAPL`).
    pub symbol: String,
    pub is_main_contract: bool,
}

/// Contract lookup. Unresolved fields stay `UNKNOWN` until CodeTable is decoded.
#[derive(Debug, Clone, PartialEq, Eq, JsObject)]
pub struct ContractLookupDto {
    pub symbol: String,
    pub name: String,
    pub market: String,
    pub decimal: String,
    /// Local `pb_Contract.Code` shown as 合约代码. Protocol NameID stays on the catalog row.
    pub name_id: String,
    /// Local lot size or multiplier, separate from the unit label.
    pub contract_unit: String,
    pub is_main_contract: bool,
    /// The quote server sends this market late: a red `D` in lists, `延时` on the chart.
    pub delayed: bool,
    pub min_price: String,
    pub resolved: bool,
    pub note: String,
    /// Disk last-trade day as `YYYY-MM-DD`. Empty when the local file has no date.
    pub last_trade_date: String,
    /// Time of the last trade, `HH:MM`. Empty until the server has sent one.
    pub quote_time: String,
    /// `现涨`: the last price minus the one before it.
    pub delta_last: String,
    pub strike: String,
    /// `看涨` or `看跌` from `pb_OptionCont.CPFlag`. Empty for futures.
    pub option_type: String,
    pub underlying: String,
    /// Option month code from `pb_OptionRule.tab2`, such as `cu2712`. Empty for futures.
    pub month_code: String,
    /// Named `0x47` fields from the local cache. Empty while no local frame was ingested.
    pub last: String,
    pub bid: String,
    pub ask: String,
    pub open: String,
    pub high: String,
    pub low: String,
    pub volume: String,
    pub open_interest: String,
    pub bid_volume: String,
    pub ask_volume: String,
    pub settlement: String,
    pub previous_settlement: String,
    pub previous_close: String,
    pub today_delta_opi: String,
    pub delta_volume: String,
    pub delta_opi: String,
    /// `0x47` `+0x58`, chart panel `外盘`.
    pub outer_volume: String,
    /// `0x47` `+0x5c`, chart panel `内盘`.
    pub inner_volume: String,
    pub average: String,
    pub week_base: String,
    pub month_base: String,
    pub speed: String,
    pub deposited: String,
    pub fund_flow: String,
    /// Six-byte `0x166`. Empty until the live session receives the field.
    pub option_volume: String,
    /// Six-byte `0x167`. Empty until the live session receives the field.
    pub option_interest: String,
    pub dynamic: String,
    /// Five-byte `0x54`. K-line panel `总买` price. Empty until the live session receives it.
    pub total_bid_price: String,
    /// Five-byte `0x55`. K-line panel `总买` volume. Empty until the live session receives it.
    pub total_bid_volume: String,
    /// Five-byte `0x62`. K-line panel `总卖` price. Empty until the live session receives it.
    pub total_ask_price: String,
    /// Five-byte `0x63`. K-line panel `总卖` volume. Empty until the live session receives it.
    pub total_ask_volume: String,
    /// Five-byte `0x85` `RISELIMIT`. Empty until the live session receives it.
    pub rise_limit: String,
    /// Five-byte `0x86` `FALLLIMIT`. Empty until the live session receives it.
    pub fall_limit: String,
    /// `UnitInfo.json` `PriceOfUnit` for the `ClassPlate` product.
    pub quote_unit: String,
    /// `UnitInfo.json` `NumOfUnit` for the `ClassPlate` product.
    pub trade_unit: String,
    /// Option values of the option server (`quote::option`). Empty for other contracts and before a quote.
    pub theory: String,
    pub delta: String,
    pub gamma: String,
    pub theta: String,
    pub vega: String,
    pub rho: String,
    pub implied_volatility: String,
    pub historical_volatility: String,
    /// Worked out from the option and the price of its underlying.
    pub intrinsic: String,
    pub time_value: String,
    pub premium: String,
    pub moneyness: String,
    pub leverage: String,
    pub real_leverage: String,
}

/// One industry tab from `Folders/Future/行业分类.json`.
#[derive(Debug, Clone, PartialEq, Eq, JsObject)]
pub struct IndustryTabDto {
    pub label: String,
}

/// What the options of one underlying add up to, from the fields `0x166`..`0x179` of its live quote.
#[derive(Debug, Clone, PartialEq, Eq, JsObject)]
pub struct OptionTotalsDto {
    pub symbol: String,
    pub volume: String,
    pub interest: String,
    pub turnover: String,
    pub call_volume: String,
    pub put_volume: String,
    pub call_interest: String,
    pub put_interest: String,
    pub call_turnover: String,
    pub put_turnover: String,
    /// 平值IV and its change since yesterday, in percent.
    pub atm_iv: String,
    pub atm_iv_change: String,
    /// IV历史百分位.
    pub iv_rank: String,
    /// 标的月波幅: the span of the underlying within a month.
    pub month_range: String,
    /// The distance between two strikes.
    pub strike_gap: String,
    /// The last day of its nearest options, `YYYYMMDD`; only for the rows of 标的排名.
    pub expiry: String,
}

/// An entry of a tab's menu and the page it opens.
#[derive(Debug, Clone, PartialEq, Eq, JsObject)]
pub struct QuoteLinkDto {
    pub label: String,
    pub category: String,
    pub page: String,
}

/// One saved price warning. Trigger checks stay closed while quotes are disconnected.
#[derive(Debug, Clone, PartialEq, Eq, JsObject)]
pub struct PriceWarnDto {
    pub symbol: String,
    pub name: String,
    pub note: String,
}

/// One market number from `MarketEName.ini`.
#[derive(Debug, Clone, PartialEq, Eq, JsObject)]
pub struct MarketIdDto {
    pub id: u32,
    pub english_name: String,
}

/// One depth level. Price and volume stay `—` while the book is empty.
#[derive(Debug, Clone, PartialEq, Eq, JsObject)]
pub struct DepthLevelDto {
    pub side: String,
    pub level: u32,
    pub price: String,
    pub volume: String,
}

/// Unnamed `QBidAskSnap` field written by the confirmed 5-byte parser.
#[derive(Debug, Clone, PartialEq, Eq, JsObject)]
pub struct QuoteFieldDto {
    pub type_byte: u32,
    pub name: String,
    pub offset: u32,
    pub value: String,
}

/// Unnamed five-level slot. Labels 买一/卖一 are not bound yet.
#[derive(Debug, Clone, PartialEq, Eq, JsObject)]
pub struct FiveLevelSlotDto {
    pub type_byte: u32,
    pub name: String,
    pub slot_offset: u32,
    pub value: String,
    pub truncated: i32,
}

/// One cached tick. Empty until a feed or a local file writes it.
#[derive(Debug, Clone, PartialEq, Eq, JsObject)]
pub struct TickRowDto {
    pub time_unix_ms: i64,
    pub price: String,
    pub volume: String,
}

/// One tick decoded from a live `0x423d` or compact `0x4202` record.
#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct LiveTickDto {
    pub time_unix: i64,
    pub price: f64,
    pub volume: f64,
    pub open_interest: f64,
    /// Raw direction byte from record `+0x10`. Not interpreted as buy or sell.
    pub flag: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, JsObject)]
pub struct BreedUnitDto {
    pub market_id: u32,
    pub breed: u32,
    pub unit: String,
    pub name: String,
}

/// Indicator values aligned with the loaded local bars. Warmup slots are NaN.
#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct IndicatorPointDto {
    pub ma5: f64,
    pub ma10: f64,
    pub ma20: f64,
    pub boll_mid: f64,
    pub boll_upper: f64,
    pub boll_lower: f64,
    pub macd_dif: f64,
    pub macd_dea: f64,
    pub macd_hist: f64,
    pub rsi: f64,
    pub k: f64,
    pub d: f64,
    pub j: f64,
    pub atr: f64,
    pub cci: f64,
}

/// One local chart drawing. Anchors are unix time + price (never screen pixels).
#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct DrawingDto {
    pub id: i64,
    pub kind: String,
    pub label: String,
    pub price: f64,
    pub price2: f64,
    pub price3: f64,
    pub time_unix: i64,
    pub time_unix2: i64,
    pub time_unix3: i64,
    pub text: String,
    pub color: String,
}

/// One formula output line on the loaded local bars.
#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct FormulaLineDto {
    pub name: String,
    pub last: String,
    pub values: Vec<f64>,
    pub texts: Vec<String>,
    pub color: String,
    pub style: String,
    pub width: u32,
    pub nodraw: bool,
    pub output: bool,
    pub stick_from: Vec<f64>,
    pub stick_to: Vec<f64>,
    pub colors: Vec<String>,
    pub segments: Vec<f64>,
}

/// A formula's lines and the bars they were worked out on.
#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct FormulaRunDto {
    /// Time of each bar. `values` and bar numbers in `segments` count along these.
    pub times: Vec<i64>,
    /// One line per statement, in the order of the source.
    pub lines: Vec<FormulaLineDto>,
}

/// Common indicators for one formula category.
#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct FormulaCommonIndexDto {
    pub category: String,
    pub names: Vec<String>,
}

/// What importing or restoring indicator formulas did.
#[derive(Debug, Clone, PartialEq, Eq, JsObject)]
pub struct FormulaImportDto {
    /// Formulas written, new or replaced.
    pub written: u32,
    /// Formulas already there with the same content.
    pub unchanged: u32,
    /// `.XTRD` files that hold no formula or have an unusable name.
    pub unreadable: u32,
    /// Formulas already there with other content, as `group\file`. In mode `ask` nothing is written while there are any.
    pub conflicts: Vec<String>,
}

/// One local condition-order draft. It does not fire without a quote feed.
#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct LocalConditionDto {
    pub id: i64,
    pub symbol: String,
    pub side: String,
    pub compare: String,
    pub trigger_price: String,
    pub quantity: u32,
    pub status: String,
}

/// One parameter row from a `.XTRD` `<PARAM>` section.
#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct FormulaParamDto {
    pub name: String,
    pub min: f64,
    pub max: f64,
    pub default: f64,
}

/// Metadata for one local formula in `Formula\TYPES`.
#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct FormulaLibraryEntryDto {
    pub category: String,
    pub name: String,
    pub file: String,
    pub description: String,
    pub params: Vec<FormulaParamDto>,
    pub version: String,
    pub edit_time: String,
    pub encrypted: bool,
    pub code_len: u32,
    pub property: i32,
}

/// Full description and source for one local `.XTRD` formula.
#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct FormulaLibraryDetailDto {
    pub category: String,
    pub name: String,
    pub file: String,
    pub description: String,
    pub params: Vec<FormulaParamDto>,
    pub code: String,
    pub version: String,
    pub edit_time: String,
    pub encrypted: bool,
    pub property: i32,
}

/// One local price-alert row evaluated against live 8206 quotes.
#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct LocalPriceWarningDto {
    pub id: i64,
    pub symbol: String,
    pub compare: String,
    pub trigger_price: String,
    pub status: String,
}

/// One drawing with its contract, for 画线管理.
#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct ManagedDrawingDto {
    pub symbol: String,
    pub drawing: DrawingDto,
}

/// One 8206 quote node TCP-connect probe result.
#[derive(Debug, Clone, PartialEq, Eq, JsObject)]
pub struct QuoteNodePingDto {
    pub name: String,
    pub address: String,
    pub reachable: bool,
    pub latency_ms: String,
}

/// TAS 服务器（8211，`TASServer.ini`）连接状态。
#[derive(Debug, Clone, PartialEq, Eq, JsObject)]
pub struct TasStatusDto {
    pub phase: String,
    pub message: String,
    pub endpoint: String,
    pub authenticated: bool,
    pub keepalives: u32,
    pub recent: Vec<String>,
}

/// QuantFalcon 资讯服务器（8213）连接状态。
#[derive(Debug, Clone, PartialEq, Eq, JsObject)]
pub struct NewsStatusDto {
    pub phase: String,
    pub message: String,
    pub endpoint: String,
    pub authenticated: bool,
    pub frames_received: u32,
    pub push_classes: Vec<u32>,
    pub recent: Vec<String>,
}

/// 资讯列表中的一条标题（NewsBasic）。
#[derive(Debug, Clone, PartialEq, Eq, JsObject)]
pub struct NewsItemDto {
    pub id: String,
    pub title: String,
    pub time: String,
    pub kind: i32,
    pub colour: i32,
    pub org: String,
    pub author: String,
    pub short_info: String,
}

/// 资讯正文（NewsInfoReply）。
#[derive(Debug, Clone, PartialEq, Eq, JsObject)]
pub struct NewsArticleDto {
    pub id: String,
    pub title: String,
    pub body: String,
    pub time: String,
}

#[derive(Debug, Clone, PartialEq, Eq, JsObject)]
pub struct InfoIndicatorDto {
    pub name: String,
    pub previous: String,
    pub current: String,
    /// 基差没有“变化”，为空。
    pub change: String,
}

/// 资讯链：前 N 名席位的多空持仓。
#[derive(Debug, Clone, PartialEq, Eq, JsObject)]
pub struct InfoSeatDto {
    pub top: u32,
    pub long: u32,
    pub short: u32,
}

/// 资讯链：品种资料、席位持仓、一致性预期与产销数据。
#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct InfoChainDto {
    pub symbol: String,
    pub profile: String,
    pub indicator_time: String,
    pub indicators: Vec<InfoIndicatorDto>,
    pub seat_time: String,
    pub seats: Vec<InfoSeatDto>,
    pub has_consensus: bool,
    /// -100..100
    pub consensus: f64,
    pub bullish: u32,
    pub neutral: u32,
    pub bearish: u32,
}

/// Local history of a chart: the query result, its bars and their indicators.
#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct LocalHistoryDto {
    pub query: market::query::bridge::MarketQueryDto,
    pub bars: Vec<HistoryBarDto>,
    pub indicators: Vec<IndicatorPointDto>,
}

/// QuantFalcon AI runtime status. API keys are never included.
#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct AgentStatusDto {
    pub initialized: bool,
    pub agent_id: String,
    pub agent_name: String,
    pub provider: String,
    pub model: String,
    pub state: String,
    pub current_session_id: String,
    pub has_api_key: bool,
    pub last_error: String,
}

/// Public Agent provider settings. The API Key itself is never returned.
#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct AgentConfigDto {
    pub provider: String,
    pub base_url: String,
    pub model: String,
    pub temperature: f64,
    pub max_tokens: i32,
    pub has_api_key: bool,
}

/// One in-memory conversation session.
#[derive(Debug, Clone, PartialEq, Eq, JsObject)]
pub struct AgentSessionDto {
    pub id: String,
    pub title: String,
    pub updated_unix_ms: i64,
    pub ended: bool,
}

/// One reconstructed chat turn.
#[derive(Debug, Clone, PartialEq, Eq, JsObject)]
pub struct AgentMessageDto {
    pub role: String,
    pub text: String,
}

/// Streaming event for the chat UI: start / delta / complete / error.
#[derive(Debug, Clone, PartialEq, Eq, JsObject)]
pub struct AgentEventDto {
    pub session_id: String,
    pub kind: String,
    pub text: String,
}

#[module]
pub struct Core;

#[module]
impl Core {
    /// Hyperliquid public perpetual market data and local preferences.
    pub async fn hyperliquid(action: String, payload: String) -> Result<String, error::CoreError> {
        let dir = data_dir().or_else(storage::runtime_dir);
        blocking(move || market::hyperliquid::request(dir, &action, &payload))
            .await
            .map_err(|_| error::CoreError::storage("Hyperliquid task failed"))?
            .map_err(|e| error::CoreError::invalid("hyperliquid", e))
    }

    /// Read-only Hyperliquid agent tools. Calling a tool does not start a connection.
    pub async fn hyperliquid_tool(name: String, args: String) -> Result<String, error::CoreError> {
        let arguments: serde_json::Value = serde_json::from_str(&args)
            .map_err(|e| error::CoreError::invalid("hyperliquid", e.to_string()))?;
        let payload = serde_json::json!({"name":name,"arguments":arguments}).to_string();
        blocking(move || market::hyperliquid::request(None, "tool", &payload))
            .await
            .map_err(|_| error::CoreError::storage("Hyperliquid tool task failed"))?
            .map_err(|e| error::CoreError::invalid("hyperliquid", e))
    }

    /// Current shell status. Prices and fills are never invented here.
    pub fn status() -> RuntimeStatus {
        let session = trading::session();
        RuntimeStatus {
            app_name: "QuantFalcon".into(),
            quote_state: {
                let live = market::quantfalcon::bridge::status();
                if live.authenticated {
                    "live".into()
                } else {
                    network::network_status().into()
                }
            },
            trading_mode: match session.mode {
                trading::TradingMode::Paper => "paper".into(),
                trading::TradingMode::Live => "live".into(),
            },
            storage: storage::storage_status().into(),
            network: network::network_status().into(),
            chart: chart::chart_status().into(),
        }
    }

    pub fn market_groups() -> Vec<MarketGroupDto> {
        market::catalog()
            .into_iter()
            .map(|group| MarketGroupDto {
                section: group.section,
                name: group.name,
                code: group.code,
            })
            .collect()
    }

    fn rows_from_snapshot() -> Result<Vec<QuoteRowDto>, error::CoreError> {
        let _ = code_table::load_catalog();
        Ok(quote::snapshot()?
            .into_iter()
            .map(|row| {
                let record = code_table::lookup(&row.symbol).or_else(|| code_table::lookup_code(&row.symbol));
                let (trade_unit, quote_unit) = record
                    .as_ref()
                    .map(quote_board::quote_units)
                    .unwrap_or_default();
                let named = Self::overlay_live_named(&row.symbol, quote::named_quote(&row.symbol));
                let live = market::quantfalcon::bridge::live_quote(&row.symbol);
                let last = named
                    .last
                    .map(quote::packet47::format_quote_price)
                    .or(row.last);
                let bid = named
                    .bid
                    .map(quote::packet47::format_quote_price)
                    .or(row.bid);
                let ask = named
                    .ask
                    .map(quote::packet47::format_quote_price)
                    .or(row.ask);
                let change = match (named.last, named.previous_settlement) {
                    (Some(last), Some(previous)) => {
                        Some(quote::packet47::format_quote_price(last - previous))
                    }
                    _ => row.change,
                };
                QuoteRowDto {
                    symbol: row.symbol,
                    name: row.name,
                    last: last.unwrap_or_else(|| "—".into()),
                    bid: bid.unwrap_or_else(|| "—".into()),
                    ask: ask.unwrap_or_else(|| "—".into()),
                    change: change.unwrap_or_else(|| "—".into()),
                    open: named
                        .open
                        .map(quote::packet47::format_quote_price)
                        .or(row.open)
                        .unwrap_or_else(|| "—".into()),
                    high: named
                        .high
                        .map(quote::packet47::format_quote_price)
                        .or(row.high)
                        .unwrap_or_else(|| "—".into()),
                    low: named
                        .low
                        .map(quote::packet47::format_quote_price)
                        .or(row.low)
                        .unwrap_or_else(|| "—".into()),
                    volume: named
                        .volume
                        .map(quote::packet47::format_quote_price)
                        .or(row.volume)
                        .unwrap_or_else(|| "—".into()),
                    open_interest: named
                        .open_interest
                        .map(quote::packet47::format_quote_price)
                        .or(row.open_interest)
                        .unwrap_or_else(|| "—".into()),
                    bid_volume: named
                        .bid_volume
                        .map(quote::packet47::format_quote_price)
                        .or(row.bid_volume)
                        .unwrap_or_else(|| "—".into()),
                    ask_volume: named
                        .ask_volume
                        .map(quote::packet47::format_quote_price)
                        .or(row.ask_volume)
                        .unwrap_or_else(|| "—".into()),
                    settlement: named
                        .settlement
                        .map(quote::packet47::format_quote_price)
                        .or(row.settlement)
                        .unwrap_or_else(|| "—".into()),
                    previous_settlement: named
                        .previous_settlement
                        .map(quote::packet47::format_quote_price)
                        .or(row.previous_settlement)
                        .unwrap_or_else(|| "—".into()),
                    previous_close: named
                        .previous_close
                        .map(quote::packet47::format_quote_price)
                        .or(row.previous_close)
                        .unwrap_or_else(|| "—".into()),
                    today_delta_opi: named
                        .today_delta_opi
                        .map(quote::packet47::format_quote_price)
                        .or(row.today_delta_opi)
                        .unwrap_or_else(|| "—".into()),
                    delta_volume: named
                        .delta_volume
                        .map(quote::packet47::format_quote_price)
                        .or(row.delta_volume)
                        .unwrap_or_else(|| "—".into()),
                    delta_opi: named
                        .delta_opi
                        .map(quote::packet47::format_quote_price)
                        .or(row.delta_opi)
                        .unwrap_or_else(|| "—".into()),
                    week_base: named
                        .week_base
                        .map(quote::packet47::format_quote_price)
                        .unwrap_or_else(|| "—".into()),
                    month_base: named
                        .month_base
                        .map(quote::packet47::format_quote_price)
                        .unwrap_or_else(|| "—".into()),
                    speed: named
                        .speed
                        .map(quote::packet47::format_quote_price)
                        .unwrap_or_else(|| "—".into()),
                    deposited: named
                        .deposited
                        .map(quote::packet47::format_quote_price)
                        .unwrap_or_else(|| "—".into()),
                    fund_flow: named
                        .fund_flow
                        .map(quote::packet47::format_quote_price)
                        .unwrap_or_else(|| "—".into()),
                    option_volume: named
                        .option_volume
                        .map(quote::packet47::format_quote_price)
                        .unwrap_or_else(|| "—".into()),
                    option_interest: named
                        .option_interest
                        .map(quote::packet47::format_quote_price)
                        .unwrap_or_else(|| "—".into()),
                    dynamic: named
                        .dynamic
                        .clone()
                        .filter(|text| !text.is_empty())
                        .unwrap_or_else(|| "—".into()),
                    source: if live.is_some() {
                        "live".into()
                    } else {
                        match row.source {
                            quote::QuoteSource::Disconnected => "disconnected".into(),
                            quote::QuoteSource::Cache => "cache".into(),
                        }
                    },
                    market: record
                        .as_ref()
                        .map(|item| item.market.clone())
                        .unwrap_or_default(),
                    decimal: record.as_ref().map(|item| item.decimal.to_string()).unwrap_or_default(),
                    name_id: record.as_ref().and_then(|item| item.code).map(|id| id.to_string()).unwrap_or_default(),
                    contract_unit: record.as_ref().and_then(|item| item.unit).map(|unit| unit.to_string()).unwrap_or_default(),
                    is_main_contract: record.as_ref().is_some_and(code_table::CodeRecord::is_main_contract),
                    last_trade_date: record
                        .as_ref()
                        .map(Self::format_last_trade)
                        .unwrap_or_default(),
                    quote_unit,
                    trade_unit,
                }
            })
            .collect())
    }

    /// Watchlist rows currently held in memory. `last`/`bid`/`ask` are `—` while disconnected.
    pub fn quote_rows() -> Vec<QuoteRowDto> {
        Self::rows_from_snapshot().unwrap_or_default()
    }

    /// Loads the persisted watchlist off the UI thread.
    pub async fn load_watchlist() -> Result<Vec<QuoteRowDto>, error::CoreError> {
        let dir = data_dir();
        blocking(move || {
            storage::bind_runtime_dir(dir);
            quote::load_watchlist()?;
            Core::rows_from_snapshot()
        })
        .await
        .map_err(|_| error::CoreError::storage("watchlist load task failed"))?
    }

    /// Adds a contract code to the local watchlist. Does not fetch prices.
    pub async fn add_watch(symbol: String) -> Result<Vec<String>, error::CoreError> {
        let dir = data_dir();
        blocking(move || {
            storage::bind_runtime_dir(dir);
            quote::add_watch(&symbol)
        })
        .await
        .map_err(|_| error::CoreError::storage("watchlist write task failed"))?
    }

    /// Removes a contract code from the local watchlist.
    pub async fn remove_watch(symbol: String) -> Result<Vec<String>, error::CoreError> {
        let dir = data_dir();
        blocking(move || {
            storage::bind_runtime_dir(dir);
            quote::remove_watch(&symbol)
        })
        .await
        .map_err(|_| error::CoreError::storage("watchlist write task failed"))?
    }

    /// Clears the local watchlist.
    pub async fn clear_watchlist() -> Result<Vec<String>, error::CoreError> {
        let dir = data_dir();
        blocking(move || {
            storage::bind_runtime_dir(dir);
            quote::clear_watchlist()
        })
        .await
        .map_err(|_| error::CoreError::storage("watchlist write task failed"))?
    }

    /// Saved dock layout JSON. Empty means the shell should use its default.
    pub async fn load_dock_layout() -> Result<String, error::CoreError> {
        let dir = data_dir();
        blocking(move || {
            storage::bind_runtime_dir(dir);
            ui_layout::load()
        })
        .await
        .map_err(|_| error::CoreError::storage("layout load task failed"))?
    }

    /// Validates and stores the dock layout off the UI thread.
    pub async fn save_dock_layout(layout: String) -> Result<(), error::CoreError> {
        let dir = data_dir();
        blocking(move || {
            storage::bind_runtime_dir(dir);
            ui_layout::save(&layout)
        })
        .await
        .map_err(|_| error::CoreError::storage("layout write task failed"))?
    }

    /// Clears the saved dock layout.
    pub async fn clear_dock_layout() -> Result<(), error::CoreError> {
        let dir = data_dir();
        blocking(move || {
            storage::bind_runtime_dir(dir);
            ui_layout::clear()
        })
        .await
        .map_err(|_| error::CoreError::storage("layout clear task failed"))?
    }

    /// Saved K-line sub pane heights as JSON. Empty means the defaults apply.
    pub async fn load_sub_pane_heights() -> Result<String, error::CoreError> {
        let dir = data_dir();
        blocking(move || {
            storage::bind_runtime_dir(dir);
            storage::load_ui_state("kline_sub_pane_heights")
        })
        .await
        .map_err(|_| error::CoreError::storage("pane height load task failed"))?
    }

    /// Stores the K-line sub pane heights off the UI thread.
    pub async fn save_sub_pane_heights(heights: String) -> Result<(), error::CoreError> {
        let dir = data_dir();
        blocking(move || {
            storage::bind_runtime_dir(dir);
            storage::save_ui_state("kline_sub_pane_heights", &heights)
        })
        .await
        .map_err(|_| error::CoreError::storage("pane height write task failed"))?
    }

    /// The trading day before `date` for the contract's market. Empty when unknown.
    pub fn previous_trading_date(symbol: String, date: String) -> String {
        let _ = code_table::load_catalog();
        let market = code_table::lookup(&symbol).map_or(0, |record| record.market_id);
        holiday::previous_trading_date(market, &date).unwrap_or_default()
    }

    /// Saved number of days on the timeshare chart. Empty means the default applies.
    pub async fn load_timeshare_days() -> Result<String, error::CoreError> {
        let dir = data_dir();
        blocking(move || {
            storage::bind_runtime_dir(dir);
            storage::load_ui_state("timeshare_days")
        })
        .await
        .map_err(|_| error::CoreError::storage("timeshare day count load task failed"))?
    }

    /// Stores the number of days on the timeshare chart, like `[QLRT] QLDaysNum`.
    pub async fn save_timeshare_days(days: String) -> Result<(), error::CoreError> {
        let dir = data_dir();
        blocking(move || {
            storage::bind_runtime_dir(dir);
            storage::save_ui_state("timeshare_days", &days)
        })
        .await
        .map_err(|_| error::CoreError::storage("timeshare day count write task failed"))?
    }

    /// Loads local `CodeTable/*.dat` off the UI thread.
    pub async fn load_contract_catalog() -> Result<u32, error::CoreError> {
        blocking(|| {
            let count = code_table::load_catalog()? as u32;
            Self::warm_pages();
            Ok(count)
        })
            .await
            .map_err(|_| error::CoreError::storage("contract catalog load task failed"))?
    }

    /// Catalog load status for the quote workbench.
    pub fn contract_catalog_status() -> String {
        code_table::catalog_status()
    }

    fn format_last_trade(record: &code_table::CodeRecord) -> String {
        // `MarketIni` keeps the date for this exact code. `lastdate` is keyed by
        // NameID and can still hold the previous contract on a reused id.
        crate::local_catalog::market_last_trade_yyyymmdd(record.market_id, &record.symbol)
            .or_else(|| crate::expire::last_trade_yyyymmdd(record))
            .and_then(|date| {
                let (year, month, day) = crate::expire::ymd_parts(date)?;
                Some(format!("{year:04}-{month:02}-{day:02}"))
            })
            .unwrap_or_default()
    }

    /// Reads what the pages need ahead of their first press, away from the thread that draws.
    fn warm_pages() {
        std::thread::spawn(|| {
            // The first row of a market loads that market's files.
            for record in quote_board::warm_boards() {
                let _ = Self::contract_lookup_dto(record);
            }
        });
    }

    fn contract_lookup_dto(record: code_table::CodeRecord) -> ContractLookupDto {
        let option_type = match record.cp_flag {
            Some(0) => "看涨".into(),
            Some(1) => "看跌".into(),
            _ => String::new(),
        };
        let strike = record
            .strike
            .map(|value| {
                let text = format!("{value:.6}");
                text.trim_end_matches('0').trim_end_matches('.').to_owned()
            })
            .unwrap_or_default();
        let last_trade_date = Self::format_last_trade(&record);
        let named = Self::overlay_live_named(&record.symbol, quote::named_quote(&record.symbol));
        let live = market::quantfalcon::bridge::live_quote(&record.symbol);
        let (trade_unit, quote_unit) = quote_board::quote_units(&record);
        let is_main_contract = quote_board::is_main_month(&record);
        let delayed = quote_board::is_delayed(&record);
        let option = live.as_ref().filter(|_| code_table::is_option_market(record.market_id));
        let option_value = |kind: u8| option.and_then(|quote| quote.dynamic.get(&kind)).copied().map(f64::from);
        let valuation = option.and_then(|quote| {
            let underlying = market::quantfalcon::bridge::live_quote(record.underlying_symbol.as_deref()?)?;
            let close_base = quote::option::underlying_uses_close(record.market_id);
            quote::option::valuation(
                record.cp_flag? == 0,
                record.strike?.to_string().parse().ok()?,
                quote::option::price_or_base(quote, false)?,
                quote::option::price_or_base(&underlying, close_base)?,
            )
        });
        let delta = option_value(quote::option::DELTA);
        let month_code = quote_board::option_series(&record);
        let mainland = matches!(record.market_id, 0 | 1 | 24);
        let lots = |value: Option<f64>| quote::packet47::quote_text(if mainland { value.map(|shares| (shares / 100.0).round()) } else { value });
        ContractLookupDto {
            symbol: record.symbol,
            name: record.name,
            market: record.market,
            decimal: record.decimal.to_string(),
            name_id: record.code.map(|id| if mainland { format!("{id:06}") } else { id.to_string() }).unwrap_or_default(),
            contract_unit: record.unit.map(|unit| unit.to_string()).unwrap_or_default(),
            is_main_contract,
            delayed,
            min_price: record
                .min_price
                .map(code_table::format_min_price)
                .unwrap_or_default(),
            resolved: true,
            note: String::new(),
            last_trade_date,
            quote_time: live
                .as_ref()
                .and_then(|quote| quote.time_unix)
                .map(|time| {
                    let minute = (time + 8 * 3600).rem_euclid(86_400) / 60;
                    format!("{:02}:{:02}", minute / 60, minute % 60)
                })
                .unwrap_or_default(),
            delta_last: quote::packet47::quote_text(live.as_ref().and_then(|quote| quote.delta2)),
            strike,
            option_type,
            underlying: record.underlying_symbol.unwrap_or_default(),
            month_code,
            last: quote::packet47::quote_text(named.last),
            bid: quote::packet47::quote_text(named.bid),
            ask: quote::packet47::quote_text(named.ask),
            open: quote::packet47::quote_text(named.open),
            high: quote::packet47::quote_text(named.high),
            low: quote::packet47::quote_text(named.low),
            volume: lots(named.volume),
            open_interest: quote::packet47::quote_text(named.open_interest),
            bid_volume: lots(named.bid_volume),
            ask_volume: lots(named.ask_volume),
            settlement: quote::packet47::quote_text(named.settlement),
            previous_settlement: quote::packet47::quote_text(named.previous_settlement),
            previous_close: quote::packet47::quote_text(named.previous_close),
            today_delta_opi: quote::packet47::quote_text(named.today_delta_opi),
            delta_volume: lots(named.delta_volume),
            delta_opi: quote::packet47::quote_text(named.delta_opi),
            outer_volume: lots(named.outer_volume),
            inner_volume: lots(named.inner_volume),
            average: quote::packet47::quote_text(named.average_price),
            week_base: quote::packet47::quote_text(named.week_base),
            month_base: quote::packet47::quote_text(named.month_base),
            speed: quote::packet47::quote_text(named.speed),
            deposited: quote::packet47::quote_text(named.deposited),
            fund_flow: quote::packet47::quote_text(named.fund_flow),
            option_volume: quote::packet47::quote_text(named.option_volume),
            option_interest: quote::packet47::quote_text(named.option_interest),
            dynamic: named.dynamic.clone().unwrap_or_default(),
            rise_limit: quote::packet47::quote_text(live.as_ref().and_then(|quote| {
                quote.rise_limit.filter(|price| *price > 0.0).or_else(|| {
                    quote
                        .dynamic
                        .get(&0x85)
                        .copied()
                        .map(f64::from)
                        .filter(|price| *price > 0.0)
                })
            })),
            fall_limit: quote::packet47::quote_text(live.as_ref().and_then(|quote| {
                quote.fall_limit.filter(|price| *price > 0.0).or_else(|| {
                    quote
                        .dynamic
                        .get(&0x86)
                        .copied()
                        .map(f64::from)
                        .filter(|price| *price > 0.0)
                })
            })),
            total_bid_price: quote::packet47::quote_text(live.as_ref().and_then(|quote| quote.total_bid_price)),
            total_bid_volume: quote::packet47::quote_text(live.as_ref().and_then(|quote| quote.total_bid_volume)),
            total_ask_price: quote::packet47::quote_text(live.as_ref().and_then(|quote| quote.total_ask_price)),
            total_ask_volume: quote::packet47::quote_text(live.as_ref().and_then(|quote| quote.total_ask_volume)),
            quote_unit,
            trade_unit,
            theory: quote::packet47::quote_text(option_value(quote::option::THEORY)),
            delta: quote::packet47::quote_text(option_value(quote::option::DELTA)),
            gamma: quote::packet47::quote_text(option_value(quote::option::GAMMA)),
            theta: quote::packet47::quote_text(option_value(quote::option::THETA)),
            vega: quote::packet47::quote_text(option_value(quote::option::VEGA)),
            rho: quote::packet47::quote_text(option_value(quote::option::RHO)),
            implied_volatility: quote::packet47::quote_text(option_value(quote::option::IMPLIED_VOLATILITY)),
            historical_volatility: quote::packet47::quote_text(option_value(quote::option::HISTORICAL_VOLATILITY)),
            intrinsic: quote::packet47::quote_text(valuation.map(|value| value.intrinsic)),
            time_value: quote::packet47::quote_text(valuation.map(|value| value.time_value)),
            premium: quote::packet47::quote_text(valuation.map(|value| value.premium)),
            moneyness: quote::packet47::quote_text(valuation.map(|value| value.moneyness)),
            leverage: quote::packet47::quote_text(valuation.map(|value| value.leverage)),
            real_leverage: quote::packet47::quote_text(
                valuation.zip(delta).map(|(value, delta)| value.leverage * delta),
            ),
        }
    }

    fn name_matches_products(record: &code_table::CodeRecord, prefixes: &[&str]) -> bool {
        prefixes.iter().any(|prefix| record.name.starts_with(prefix))
    }

    fn local_sys_dir() -> std::path::PathBuf {
        std::env::var(crate::local_values::ENV_SYS_DIR)
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|_| std::path::PathBuf::from(crate::local_values::path_sys()))
    }

    fn local_data_dir() -> std::path::PathBuf {
        std::env::var(crate::local_values::ENV_DATA_DIR)
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|_| std::path::PathBuf::from(crate::local_values::path_data()))
    }

    fn read_local_text(path: &std::path::Path) -> String {
        let Ok(bytes) = std::fs::read(path) else {
            return String::new();
        };
        if let Ok(text) = std::str::from_utf8(&bytes) {
            if !text.contains('\u{FFFD}') {
                return text.to_owned();
            }
        }
        let (text, _, _) = encoding_rs::GBK.decode(&bytes);
        text.into_owned()
    }

    fn option_class_names() -> Vec<String> {
        let text = Self::read_local_text(&Self::local_sys_dir().join("optionMarket.ini"));
        let mut names = Vec::new();
        let mut section = "";
        for raw in text.lines() {
            let line = raw.trim();
            if line.starts_with('[') {
                section = line;
                continue;
            }
            if section != "[OptionClass_VIX]" && section != "[OptionClass_CName]" {
                continue;
            }
            let Some((_, value)) = line.split_once('=') else {
                continue;
            };
            let name = value.split([',', ' ']).next().unwrap_or("").trim();
            if !name.is_empty() && !names.iter().any(|item| item == name) {
                names.push(name.to_owned());
            }
        }
        names
    }

    fn option_json_tabs() -> Vec<String> {
        let mut tabs = Vec::new();
        let Ok(entries) = std::fs::read_dir(Self::local_data_dir()) else {
            return tabs;
        };
        for entry in entries.flatten() {
            let path = entry.path().join("Option.json");
            if !path.is_file() {
                continue;
            }
            let text = Self::read_local_text(&path);
            for line in text.lines() {
                let line = line.trim();
                let Some(rest) = line.strip_prefix("\"Tab\"") else {
                    continue;
                };
                let Some(value) = rest.split(':').nth(1) else {
                    continue;
                };
                let name = value.trim().trim_matches(|ch| ch == '"' || ch == ',').trim();
                if !name.is_empty() && !tabs.iter().any(|item| item == name) {
                    tabs.push(name.to_owned());
                }
            }
        }
        tabs
    }

    fn index_option_class(name: &str) -> bool {
        matches!(
            name,
            "上证50"
                | "沪深300"
                | "中证1000"
                | "上证50ETF"
                | "上证300ETF"
                | "上证500ETF"
                | "科创50ETF"
                | "科创50ETF易方达"
                | "深证100ETF"
                | "深证300ETF"
                | "深证500ETF"
                | "创业板ETF"
        )
    }

    fn expand_option_prefixes(products: &str) -> Vec<String> {
        let mut prefixes: Vec<String> = products
            .split('|')
            .filter(|item| !item.is_empty())
            .map(str::to_owned)
            .collect();
        let index_tab = prefixes.iter().any(|item| item.contains("股指"));
        for name in Self::option_class_names()
            .into_iter()
            .chain(Self::option_json_tabs())
        {
            let matched = prefixes.iter().any(|prefix| {
                name.starts_with(prefix) || prefix.starts_with(&name) || name == *prefix
            }) || (index_tab && Self::index_option_class(&name));
            if matched && !prefixes.iter().any(|item| item == &name) {
                prefixes.push(name);
            }
        }
        prefixes
    }

    /// Local contracts whose Chinese name starts with one of the product names in `products`.
    /// Names are separated by `|`. Prices are not part of this list.
    pub fn contracts_for_products(products: String) -> Vec<ContractLookupDto> {
        let _ = code_table::load_catalog();
        let prefixes: Vec<&str> = products.split('|').filter(|item| !item.is_empty()).collect();
        let mut records = code_table::all_records();
        records.retain(|record| {
            let option = record.name.contains('购')
                || record.name.contains('沽')
                || record.name.contains("期权")
                || record.symbol.contains("-C-")
                || record.symbol.contains("-P-")
                || record.symbol.contains('&');
            !option
                && !record.name.contains("VIX")
                && prefixes.iter().any(|prefix| record.name.starts_with(prefix))
        });
        records.retain(|record| {
            !["当月", "下月", "下季", "隔季"].iter().any(|suffix| record.name.ends_with(suffix))
        });
        records.sort_by(|a, b| {
            let rank = |name: &str| {
                prefixes
                    .iter()
                    .position(|prefix| name.starts_with(prefix))
                    .unwrap_or(usize::MAX)
            };
            let kind = |name: &str| {
                if name.contains("加权") {
                    0
                } else if name.contains("主连") {
                    1
                } else if name.contains("连续") {
                    2
                } else if name.contains("主力") {
                    3
                } else {
                    4
                }
            };
            rank(&a.name)
                .cmp(&rank(&b.name))
                .then(kind(&a.name).cmp(&kind(&b.name)))
                .then(a.name.cmp(&b.name))
        });
        records.into_iter().map(Self::contract_lookup_dto).collect()
    }

    /// Local option rows from `pb_MarketOptChain`. `products` filters the option
    /// name or the underlying Chinese name. `limit` 0 returns every match.
    pub fn option_contracts(products: String, limit: u32) -> Vec<ContractLookupDto> {
        let _ = code_table::load_catalog();
        let expanded = Self::expand_option_prefixes(&products);
        let prefixes: Vec<&str> = expanded.iter().map(String::as_str).collect();
        let mut records: Vec<_> = code_table::option_market_records()
            .into_iter()
            .filter(|record| {
                if prefixes.is_empty() {
                    return true;
                }
                if Self::name_matches_products(record, &prefixes) {
                    return true;
                }
                record
                    .underlying_symbol
                    .as_deref()
                    .and_then(code_table::lookup)
                    .is_some_and(|underlying| Self::name_matches_products(&underlying, &prefixes))
            })
            .collect();
        records.sort_by(|a, b| {
            a.market_id
                .cmp(&b.market_id)
                .then(a.underlying_symbol.cmp(&b.underlying_symbol))
                .then(a.strike.partial_cmp(&b.strike).unwrap_or(std::cmp::Ordering::Equal))
                .then(a.cp_flag.cmp(&b.cp_flag))
                .then(a.symbol.cmp(&b.symbol))
        });
        if limit > 0 {
            records.truncate(limit as usize);
        }
        records.into_iter().map(Self::contract_lookup_dto).collect()
    }

    /// Last selected underlying on one option bookmark, from `sys/OptionLastSel.json`.
    /// Empty when the local file has no selection for that page.
    pub fn option_last_underlying(page: String) -> String {
        let market = match page.as_str() {
            "广期所期权" => 21,
            "郑商所期权" => 25,
            "上期所期权" => 26,
            "上交所期权" => 29,
            "上期能源期权" => 31,
            "深交所期权" => 32,
            "大商所期权" => 39,
            "中金所期权" => 45,
            _ => return String::new(),
        };
        let text = Self::read_local_text(&Self::local_sys_dir().join("OptionLastSel.json"));
        let Ok(value) = serde_json::from_str::<serde_json::Value>(&text) else {
            return String::new();
        };
        let Some(rows) = value.get("MIDVarSel").and_then(|item| item.as_array()) else {
            return String::new();
        };
        for row in rows {
            if row.get("OpMID").and_then(|item| item.as_u64()) != Some(market) {
                continue;
            }
            let Some(rule) = row
                .get("VarRuleSel")
                .and_then(|item| item.as_array())
                .and_then(|items| items.first())
                .and_then(|item| item.get("OpRuleID"))
            else {
                continue;
            };
            let Some(sub_market) = rule.get("SubMID").and_then(|item| item.as_u64()) else {
                continue;
            };
            let Some(name_id) = rule.get("SubNID").and_then(|item| item.as_u64()) else {
                continue;
            };
            let _ = code_table::load_catalog();
            if let Some(record) = code_table::lookup_name_id(sub_market as u32, name_id as u32) {
                return record.symbol;
            }
        }
        String::new()
    }

    /// Main option contracts listed in `sys/optionMainContract.json`.
    pub fn option_main_contracts(limit: u32) -> Vec<ContractLookupDto> {
        let _ = code_table::load_catalog();
        let text = Self::read_local_text(&Self::local_sys_dir().join("optionMainContract.json"));
        let Ok(value) = serde_json::from_str::<serde_json::Value>(&text) else {
            return Vec::new();
        };
        let mut out = Vec::new();
        let Some(rows) = value.get("optionBeans").and_then(|item| item.as_array()) else {
            return out;
        };
        for row in rows {
            let Some(market) = row.get("optionMarketId").and_then(|item| item.as_u64()) else {
                continue;
            };
            let Some(name_id) = row.get("optionNameId").and_then(|item| item.as_u64()) else {
                continue;
            };
            if let Some(record) = code_table::lookup_name_id(market as u32, name_id as u32) {
                out.push(Self::contract_lookup_dto(record));
            }
            if limit > 0 && out.len() >= limit as usize {
                break;
            }
        }
        out
    }

    /// 键盘精灵: contracts whose exchange code or pinyin initials contain the query.
    /// Exchange codes display in exchange case, pinyin matches as initials (JT2701, HYJQ).
    pub fn search_contracts(query: String, limit: u32) -> Vec<ContractSearchDto> {
        let _ = code_table::load_catalog();
        code_table::search_wizard(&query, limit as usize)
            .into_iter()
            .map(|row| ContractSearchDto {
                code: row.code,
                name: row.name,
                market: row.market,
                symbol: row.symbol,
                is_main_contract: row.is_main_contract,
            })
            .collect()
    }

    /// Looks up a contract in the decoded local CodeTable.
    pub fn lookup_contract(symbol: String) -> Result<ContractLookupDto, error::CoreError> {
        let _ = code_table::load_catalog();
        let found = contract::lookup(&symbol)?;
        if let Some(record) = code_table::lookup(&found.symbol).or_else(|| code_table::lookup_code(&found.symbol))
        {
            return Ok(Self::contract_lookup_dto(record));
        }
        Ok(ContractLookupDto {
            symbol: found.symbol,
            name: found.name,
            market: found.market,
            decimal: found.decimal,
            name_id: String::new(),
            contract_unit: String::new(),
            is_main_contract: false,
            delayed: false,
            min_price: found.min_price,
            resolved: found.resolved,
            note: found.note,
            last_trade_date: String::new(),
            quote_time: String::new(),
            delta_last: String::new(),
            strike: String::new(),
            option_type: String::new(),
            underlying: String::new(),
            month_code: String::new(),
            last: String::new(),
            bid: String::new(),
            ask: String::new(),
            open: String::new(),
            high: String::new(),
            low: String::new(),
            volume: String::new(),
            open_interest: String::new(),
            bid_volume: String::new(),
            ask_volume: String::new(),
            settlement: String::new(),
            previous_settlement: String::new(),
            previous_close: String::new(),
            today_delta_opi: String::new(),
            delta_volume: String::new(),
            delta_opi: String::new(),
            outer_volume: String::new(),
            inner_volume: String::new(),
            average: String::new(),
            week_base: String::new(),
            month_base: String::new(),
            speed: String::new(),
            deposited: String::new(),
            fund_flow: String::new(),
            option_volume: String::new(),
            option_interest: String::new(),
            dynamic: String::new(),
            total_bid_price: String::new(),
            total_bid_volume: String::new(),
            total_ask_price: String::new(),
            total_ask_volume: String::new(),
            rise_limit: String::new(),
            fall_limit: String::new(),
            quote_unit: String::new(),
            trade_unit: String::new(),
            theory: String::new(),
            delta: String::new(),
            gamma: String::new(),
            theta: String::new(),
            vega: String::new(),
            rho: String::new(),
            implied_volatility: String::new(),
            historical_volatility: String::new(),
            intrinsic: String::new(),
            time_value: String::new(),
            premium: String::new(),
            moneyness: String::new(),
            leverage: String::new(),
            real_leverage: String::new(),
        })
    }

    /// Industry tabs from `Folders/Future/行业分类.json`.
    pub fn industry_tabs() -> Vec<IndustryTabDto> {
        quote_board::industry_tabs()
            .into_iter()
            .map(|tab| IndustryTabDto { label: tab.label })
            .collect()
    }

    /// Futures rows for one industry tab, filtered by the folder `Filter` bits.
    pub fn industry_contracts(label: String) -> Vec<ContractLookupDto> {
        quote_board::industry_contracts(&label)
            .into_iter()
            .map(Self::contract_lookup_dto)
            .collect()
    }

    /// Local main-month futures from CodeTable Type byte 4.
    pub fn main_futures_contracts(limit: u32) -> Vec<ContractLookupDto> {
        quote_board::main_futures(limit as usize)
            .into_iter()
            .map(Self::contract_lookup_dto)
            .collect()
    }

    /// Related contracts from `Related.ini` for the selected index or series.
    pub fn related_contracts(symbol: String) -> Vec<ContractLookupDto> {
        quote_board::related_contracts(&symbol)
            .into_iter()
            .map(Self::contract_lookup_dto)
            .collect()
    }

    /// Local quote pages for one side-tab category, from `Folders/Lev2Folder.json`.
    pub fn quote_pages(category: String) -> Vec<IndustryTabDto> {
        quote_board::quote_pages(&category)
            .into_iter()
            .map(|label| IndustryTabDto { label })
            .collect()
    }

    /// Tabs on one local quote page.
    pub fn quote_tabs(category: String, page: String) -> Vec<IndustryTabDto> {
        quote_board::quote_tabs(&category, &page)
            .into_iter()
            .map(|label| IndustryTabDto { label })
            .collect()
    }

    /// Secondary bookmarks under one stock tab. Empty when the tab lists contracts directly.
    pub fn quote_tab_items(category: String, page: String, tab: String) -> Vec<IndustryTabDto> {
        quote_board::quote_tab_items(&category, &page, &tab)
            .into_iter()
            .map(|label| IndustryTabDto { label })
            .collect()
    }

    fn overlay_live_named(symbol: &str, mut named: quote::NamedQuote) -> quote::NamedQuote {
        let Some(live) = market::quantfalcon::bridge::live_quote(symbol) else {
            return named;
        };
        named.last = live.last.or(named.last);
        named.bid = live.bid.or(named.bid);
        named.ask = live.ask.or(named.ask);
        named.open = live.open.or(named.open);
        named.high = live.high.or(named.high);
        named.low = live.low.or(named.low);
        named.volume = live.volume.or(named.volume);
        named.open_interest = live.open_interest.or(named.open_interest);
        named.bid_volume = live.bid_volume.or(named.bid_volume);
        named.ask_volume = live.ask_volume.or(named.ask_volume);
        named.settlement = live.settlement.or(named.settlement);
        named.previous_settlement = live.previous_settlement.or(named.previous_settlement);
        named.previous_close = live.previous_close.or(named.previous_close);
        named.average_price = live.average_price.or(named.average_price);
        named.outer_volume = live.outer_volume.or(named.outer_volume);
        named.inner_volume = live.inner_volume.or(named.inner_volume);
        named.today_delta_opi = live.today_delta_opi.or(named.today_delta_opi);
        named.delta_volume = live.delta_volume.or(named.delta_volume);
        named.delta_opi = live.delta_opi.or(named.delta_opi);
        named.week_base = live.week_base.or(named.week_base);
        named.month_base = live.month_base.or(named.month_base);
        named.speed = live.speed.or(named.speed);
        named.deposited = live.deposited.or(named.deposited);
        named.fund_flow = live.fund_flow.or(named.fund_flow);
        named.option_volume = live
            .extended
            .get(&0x166)
            .copied()
            .map(f64::from)
            .or(named.option_volume);
        named.option_interest = live
            .extended
            .get(&0x167)
            .copied()
            .map(f64::from)
            .or(named.option_interest);
        if let Some(text) = live.kaiping_text() {
            named.dynamic = Some(text.to_string());
        }
        named
    }

    /// Contracts listed by one local folder page. Prices come from the 8206 live session.
    pub fn quote_contracts(category: String, page: String, tab: String) -> Vec<ContractLookupDto> {
        quote_board::quote_contracts(&category, &page, &tab)
            .into_iter()
            .map(Self::contract_lookup_dto)
            .collect()
    }

    /// Only the names of `quote_contracts`: the page of all stocks has more than 5000 rows.
    pub fn quote_contract_symbols(category: String, page: String, tab: String) -> Vec<String> {
        quote_board::quote_contracts(&category, &page, &tab).into_iter().map(|record| record.symbol).collect()
    }

    /// The contracts of the list a tab shows. The product tabs of an exchange page share one list.
    pub fn quote_list(category: String, page: String, tab: String) -> Vec<ContractLookupDto> {
        quote_board::quote_list(&category, &page, &tab).into_iter().map(Self::contract_lookup_dto).collect()
    }

    /// The menu of a tab such as 外盘关联, which leads to other pages. Empty for a tab that shows a list.
    pub fn quote_tab_menu(category: String, page: String, tab: String) -> Vec<QuoteLinkDto> {
        quote_board::quote_tab_menu(&category, &page, &tab)
            .into_iter()
            .map(|(label, category, page)| QuoteLinkDto { label, category, page })
            .collect()
    }

    /// The row of that list the tab leads to.
    pub fn quote_tab_start(category: String, page: String, tab: String) -> u32 {
        quote_board::quote_tab_start(&category, &page, &tab) as u32
    }

    /// Ranges a stock or futures screen can cover.
    pub async fn screen_scopes(kind: String) -> Result<Vec<String>, error::CoreError> {
        blocking(move || screener::scopes(&kind))
            .await
            .map_err(|_| error::CoreError::storage("筛选范围读取失败"))
    }

    /// Symbols of one screening range, for live subscriptions.
    pub async fn screen_symbols(kind: String, scope: String, watch: Vec<String>) -> Result<Vec<String>, error::CoreError> {
        blocking(move || {
            screener::scope_records(&kind, &scope, &watch)
                .into_iter()
                .map(|record| record.symbol)
                .collect()
        })
        .await
        .map_err(|_| error::CoreError::storage("筛选范围读取失败"))
    }

    /// Screens mainland stocks or futures by quote, daily-history and formula conditions.
    #[allow(clippy::too_many_arguments)]
    pub async fn screen_contracts(
        kind: String,
        scope: String,
        watch: Vec<String>,
        conditions: Vec<screener::ScreenConditionDto>,
        any: bool,
        keyword: String,
        exclude_st: bool,
        formula: String,
        sort: String,
        descending: bool,
    ) -> Result<screener::ScreenResultDto, error::CoreError> {
        let dir = data_dir();
        blocking(move || {
            storage::bind_runtime_dir(dir);
            screener::screen(screener::ScreenRequest {
                kind, scope, watch, conditions, any, keyword, exclude_st, formula, sort, descending,
            })
        })
        .await
        .map_err(|_| error::CoreError::storage("条件筛选任务失败"))?
    }

    /// Whether the chart symbol is an index with a constituent list.
    pub fn has_index_constituents(symbol: String) -> bool {
        screener::is_index(&symbol)
    }

    /// Constituents of an index with their weights and contributions.
    pub async fn index_constituents(symbol: String) -> Result<screener::IndexConstituentsDto, error::CoreError> {
        blocking(move || screener::constituents(&symbol))
            .await
            .map_err(|_| error::CoreError::storage("指数成分读取失败"))
    }

    /// The named contracts with their current quotes, in the given order; unknown names are left out.
    pub fn lookup_contracts(symbols: Vec<String>) -> Vec<ContractLookupDto> {
        symbols
            .iter()
            .filter_map(|symbol| code_table::lookup(symbol))
            .map(Self::contract_lookup_dto)
            .collect()
    }

    /// Saved at-the-money options from `atTheMoneyOption.json`.
    pub fn atm_option_contracts(limit: u32) -> Vec<ContractLookupDto> {
        quote_board::atm_option_contracts(limit as usize)
            .into_iter()
            .map(Self::contract_lookup_dto)
            .collect()
    }

    /// Option VIX contracts listed by `optionMarket.ini`. Prices stay blank until a live frame exists.
    pub fn option_vix_contracts(limit: u32) -> Vec<ContractLookupDto> {
        quote_board::option_vix_contracts(limit as usize)
            .into_iter()
            .map(Self::contract_lookup_dto)
            .collect()
    }

    /// Option totals of underlyings and VIX contracts, in the order asked for.
    pub fn option_totals(symbols: Vec<String>) -> Vec<OptionTotalsDto> {
        let ends = if symbols.len() > 2 { quote_board::option_ends() } else { Default::default() };
        symbols
            .into_iter()
            .map(|symbol| {
                let live = market::quantfalcon::bridge::live_quote(&symbol);
                let raw = |key: u16| live.as_ref().and_then(|quote| quote.extended.get(&key)).copied().map(f64::from);
                let text = |key: u16| quote::packet47::quote_text(raw(key));
                OptionTotalsDto {
                    expiry: ends.get(&symbol).map(u32::to_string).unwrap_or_default(),
                    volume: text(0x166),
                    interest: text(0x167),
                    turnover: text(0x16c),
                    put_volume: text(0x16d),
                    put_interest: text(0x16e),
                    put_turnover: text(0x16f),
                    call_volume: text(0x170),
                    call_interest: text(0x171),
                    call_turnover: text(0x172),
                    iv_rank: text(0x173),
                    strike_gap: text(0x174),
                    atm_iv: quote::packet47::quote_text(raw(0x176).map(|iv| iv * 100.0)),
                    atm_iv_change: quote::packet47::quote_text(
                        raw(0x176).zip(raw(0x177)).map(|(now, before)| (now - before) * 100.0),
                    ),
                    month_range: quote::packet47::quote_text(raw(0x178).zip(raw(0x179)).map(|(high, low)| high - low)),
                    symbol,
                }
            })
            .collect()
    }

    /// Underlying futures for the option `标的排名` page.
    pub fn option_underlying_rank(limit: u32) -> Vec<ContractLookupDto> {
        quote_board::option_underlying_rank(limit as usize)
            .into_iter()
            .map(Self::contract_lookup_dto)
            .collect()
    }

    /// Price warnings saved in `Warning.json`. They are not evaluated.
    pub fn price_warnings() -> Vec<PriceWarnDto> {
        quote_board::price_warnings()
            .into_iter()
            .map(|row| PriceWarnDto {
                symbol: row.symbol,
                name: row.name,
                note: row.note,
            })
            .collect()
    }

    pub fn breed_units() -> Vec<BreedUnitDto> {
        contract::breed_units()
            .into_iter()
            .map(|row| BreedUnitDto {
                market_id: row.market_id,
                breed: row.breed,
                unit: row.unit,
                name: row.name,
            })
            .collect()
    }

    pub fn market_ids() -> Vec<MarketIdDto> {
        contract::market_ids()
            .into_iter()
            .map(|row| MarketIdDto {
                id: row.id,
                english_name: row.english_name,
            })
            .collect()
    }

    /// Five-level book. Empty levels stay `—`. Live `0x8000` book records
    /// (`0xc8..=0xdb`) and 买一/卖一 fields overlay the local cache.
    pub fn depth_rows(symbol: String) -> Result<Vec<DepthLevelDto>, error::CoreError> {
        let book = quote::depth(&symbol)?;
        let mut bids = book.bids;
        let mut asks = book.asks;
        if let Some(live) = market::quantfalcon::bridge::live_quote(&symbol) {
            for (index, (price, volume)) in live.five_level_bids().into_iter().enumerate() {
                if let Some(price) = price {
                    bids[index].price = Some(price);
                }
                if let Some(volume) = volume {
                    bids[index].volume = Some(volume);
                }
            }
            for (index, (price, volume)) in live.five_level_asks().into_iter().enumerate() {
                if let Some(price) = price {
                    asks[index].price = Some(price);
                }
                if let Some(volume) = volume {
                    asks[index].volume = Some(volume);
                }
            }
            let named_bid = [live.bid, live.bid2];
            let named_bid_volume = [live.bid_volume, live.bid2_volume];
            let named_ask = [live.ask, live.ask2];
            let named_ask_volume = [live.ask_volume, live.ask2_volume];
            for index in 0..2 {
                if bids[index].price.is_none() {
                    bids[index].price = named_bid[index];
                }
                if bids[index].volume.is_none() {
                    bids[index].volume = named_bid_volume[index];
                }
                if asks[index].price.is_none() {
                    asks[index].price = named_ask[index];
                }
                if asks[index].volume.is_none() {
                    asks[index].volume = named_ask_volume[index];
                }
            }
        }
        let mut rows = Vec::with_capacity(10);
        for (index, level) in asks.iter().enumerate().rev() {
            rows.push(DepthLevelDto {
                side: "卖".into(),
                level: (index as u32) + 1,
                price: level
                    .price
                    .map(|value| value.to_string())
                    .unwrap_or_else(|| "—".into()),
                volume: level
                    .volume
                    .map(|value| value.to_string())
                    .unwrap_or_else(|| "—".into()),
            });
        }
        for (index, level) in bids.iter().enumerate() {
            rows.push(DepthLevelDto {
                side: "买".into(),
                level: (index as u32) + 1,
                price: level
                    .price
                    .map(|value| value.to_string())
                    .unwrap_or_else(|| "—".into()),
                volume: level
                    .volume
                    .map(|value| value.to_string())
                    .unwrap_or_else(|| "—".into()),
            });
        }
        Ok(rows)
    }

    /// Unnamed snap fields from the local cache. Empty while no records were ingested.
    pub fn quote_fields(symbol: String) -> Result<Vec<QuoteFieldDto>, error::CoreError> {
        Ok(quote::snap_fields(&symbol)?
            .into_iter()
            .map(|field| QuoteFieldDto {
                type_byte: field.type_byte as u32,
                name: field.name.into(),
                offset: field.offset as u32,
                value: field.value.to_string(),
            })
            .collect())
    }

    /// Unnamed five-level slots. Does not map them to 买一/卖一.
    pub fn five_level_slots(symbol: String) -> Result<Vec<FiveLevelSlotDto>, error::CoreError> {
        Ok(quote::five_level_slots(&symbol)?
            .into_iter()
            .map(|slot| FiveLevelSlotDto {
                type_byte: slot.type_byte as u32,
                name: slot.name.into(),
                slot_offset: slot.slot_offset,
                value: slot.value.to_string(),
                truncated: slot.truncated,
            })
            .collect())
    }

    /// Cached ticks for the workbench. Empty list when the cache has none.
    pub async fn tick_rows(symbol: String) -> Result<Vec<TickRowDto>, error::CoreError> {
        let dir = data_dir();
        blocking(move || {
            storage::bind_runtime_dir(dir);
            let symbol = quote::normalize_symbol(&symbol)?;
            Ok(storage::load_ticks(&symbol)?
                .into_iter()
                .map(|tick| TickRowDto {
                    time_unix_ms: tick.time_unix_ms,
                    price: tick.price.to_string(),
                    volume: tick.volume.to_string(),
                })
                .collect())
        })
        .await
        .map_err(|_| error::CoreError::storage("tick row task failed"))?
    }

    pub fn trade_time_rule() -> String {
        session_time::trade_time_rule().into()
    }

    /// Attempts to open the quote feed. Fails closed until a real channel exists.
    pub fn connect_quotes() -> Result<RuntimeStatus, error::CoreError> {
        quote::connect()?;
        Ok(Core::status())
    }

    /// Simple moving average used by the indicator module smoke test.
    pub fn sma(values: Vec<f64>, period: u32) -> Result<Vec<f64>, error::CoreError> {
        let series = indicator::sma(&values, period as usize)?;
        Ok(series.into_iter().map(|value| value.unwrap_or(f64::NAN)).collect())
    }

    /// Token count of a formula. Full Mai language execution is not claimed.
    pub fn formula_token_count(source: String) -> Result<u32, error::CoreError> {
        Ok(formula::tokenize(&source)?.len() as u32)
    }

    /// The packed indicators and the user's own `.XTRD` formulas.
    pub fn formula_library() -> Vec<FormulaLibraryEntryDto> {
        formula_library::load_library()
            .into_iter()
            .map(formula_entry_dto)
            .collect()
    }

    /// Common indicators from `CommonIndex.ini`. User edits stay in app data.
    pub fn formula_common_indexes() -> Vec<FormulaCommonIndexDto> {
        formula_library::load_common_index()
            .into_iter()
            .map(|(category, names)| FormulaCommonIndexDto { category, names })
            .collect()
    }

    pub fn save_formula_common_indexes(
        rows: Vec<FormulaCommonIndexDto>,
    ) -> Result<(), error::CoreError> {
        let mapped: Vec<(String, Vec<String>)> = rows
            .into_iter()
            .map(|row| (row.category, row.names))
            .collect();
        formula_library::save_common_index(&mapped).map_err(|err| error::CoreError::invalid("formula", err))
    }

    /// Parses a formula without running it.
    pub fn formula_check(source: String) -> Result<u32, error::CoreError> {
        formula::check_syntax(&source)
    }

    pub fn save_formula_entry(
        category: String,
        file: String,
        description: String,
        code: String,
        params: Vec<FormulaParamDto>,
        property: i32,
    ) -> Result<FormulaLibraryDetailDto, error::CoreError> {
        let saved = formula_library::save_entry(&formula_library::FormulaEntry {
            category,
            name: String::new(),
            file,
            description,
            params: params
                .into_iter()
                .map(|param| formula_library::FormulaParam {
                    name: param.name,
                    min: param.min,
                    max: param.max,
                    default: param.default,
                })
                .collect(),
            code,
            version: "130112".into(),
            edit_time: String::new(),
            encrypted: false,
            property,
        })
        .map_err(|err| error::CoreError::invalid("formula", err))?;
        Ok(formula_detail_dto(saved))
    }

    pub fn delete_formula_entry(category: String, file: String) -> Result<bool, error::CoreError> {
        formula_library::delete_user_entry(&category, &file)
            .map_err(|err| error::CoreError::invalid("formula", err))
    }

    /// True when the install library still has this formula.
    pub fn formula_is_system(category: String, file: String) -> bool {
        formula_library::install_entry_exists(&category, &file)
    }

    /// Exports one readable formula to a path chosen by the caller.
    pub fn export_formula_entry(
        category: String,
        file: String,
        dest: String,
    ) -> Result<(), error::CoreError> {
        formula_library::export_entry(&category, &file, std::path::Path::new(&dest))
            .map_err(|err| error::CoreError::invalid("formula", err))
    }

    pub fn import_formula_entry(
        category: String,
        source: String,
    ) -> Result<FormulaLibraryDetailDto, error::CoreError> {
        formula_library::import_entry(&category, std::path::Path::new(&source))
            .map(formula_detail_dto)
            .map_err(|err| error::CoreError::invalid("formula", err))
    }

    pub fn backup_formula_library() -> Result<String, error::CoreError> {
        formula_library::backup_user_formulas().map_err(|err| error::CoreError::invalid("formula", err))
    }

    /// Restores the newest local formula backup.
    pub fn restore_formula_library() -> Result<String, error::CoreError> {
        formula_library::restore_latest_backup().map_err(|err| error::CoreError::invalid("formula", err))
    }

    /// Indicator groups in display order, groups without formulas included.
    pub fn formula_groups() -> Vec<String> {
        formula_library::load_groups()
    }

    /// Creates an empty indicator group and returns its name.
    pub async fn create_formula_group(name: String) -> Result<String, error::CoreError> {
        formula_task(move || formula_library::create_group(&name)).await
    }

    /// Renames one of the user's groups with its formulas and returns the new name. System groups are refused.
    pub async fn rename_formula_group(from: String, to: String) -> Result<String, error::CoreError> {
        formula_task(move || formula_library::rename_group(&from, &to)).await
    }

    /// Deletes one of the user's groups and every formula in it. System groups are refused.
    pub async fn delete_formula_group(name: String) -> Result<(), error::CoreError> {
        formula_task(move || formula_library::delete_group(&name)).await
    }

    /// Saves the order the groups are listed in.
    pub async fn save_formula_group_order(names: Vec<String>) -> Result<(), error::CoreError> {
        formula_task(move || formula_library::save_group_order(&names)).await
    }

    /// Imports a picked `.XTRD` or `.zip` (`payload` in Base64). `existing` is `ask`, `keep` or `replace`.
    /// `restore` also takes over the package's group order and common indicators.
    pub async fn import_formula_archive(
        category: String,
        name: String,
        payload: String,
        existing: String,
        restore: bool,
    ) -> Result<FormulaImportDto, error::CoreError> {
        formula_task(move || {
            use base64::Engine;
            let raw = base64::engine::general_purpose::STANDARD
                .decode(payload)
                .map_err(|_| "文件内容无法读取。".to_string())?;
            let existing = match existing.as_str() {
                "keep" => formula_archive::Existing::Keep,
                "replace" => formula_archive::Existing::Replace,
                _ => formula_archive::Existing::Ask,
            };
            formula_archive::import(&category, &name, &raw, existing, restore)
        })
        .await
        .map(|report| FormulaImportDto {
            written: report.written,
            unchanged: report.unchanged,
            unreadable: report.unreadable,
            conflicts: report.conflicts,
        })
    }

    /// Exports one formula, or with an empty `file` its whole group, to a `.zip`. Returns how many it holds.
    pub async fn export_formula_archive(category: String, file: String, dest: String) -> Result<u32, error::CoreError> {
        formula_task(move || formula_archive::export(&category, &file, std::path::Path::new(&dest))).await
    }

    /// Backs up all groups and formulas to a `.zip`. Returns how many formulas it holds.
    pub async fn backup_formula_archive(dest: String) -> Result<u32, error::CoreError> {
        formula_task(move || formula_archive::backup(std::path::Path::new(&dest))).await
    }

    /// Cloud backup stays closed.
    pub fn cloud_backup_formula_library() -> Result<(), error::CoreError> {
        Err(error::CoreError::invalid(
            "formula",
            "云备份指标公式未接入。",
        ))
    }

    pub fn ping_quote_nodes(timeout_ms: u32) -> Vec<QuoteNodePingDto> {
        diag::ping_quote_nodes(u64::from(timeout_ms))
            .into_iter()
            .map(|row| QuoteNodePingDto {
                name: row.name,
                address: row.address,
                reachable: row.reachable,
                latency_ms: row
                    .latency_ms
                    .map(|value| format!("{value} ms"))
                    .unwrap_or_else(|| "—".into()),
            })
            .collect()
    }

    /// Version, install path and local data source summary (关于).
    pub fn about_info() -> Vec<String> {
        diag::about_lines()
    }

    /// One saved interface setting. Empty when it was never stored.
    pub async fn load_setting(key: String) -> Result<String, error::CoreError> {
        let dir = data_dir();
        blocking(move || {
            storage::bind_runtime_dir(dir);
            settings::load(&key)
        })
        .await
        .map_err(|_| error::CoreError::storage("setting load task failed"))?
    }

    /// Stores one interface setting off the UI thread.
    pub async fn save_setting(key: String, value: String) -> Result<(), error::CoreError> {
        let dir = data_dir();
        blocking(move || {
            storage::bind_runtime_dir(dir);
            settings::save(&key, &value)
        })
        .await
        .map_err(|_| error::CoreError::storage("setting write task failed"))?
    }

    /// Writes the named settings and tables to a backup file (备份个性化设置 → 导出).
    pub async fn export_settings(
        path: String,
        settings: Vec<String>,
        tables: Vec<String>,
    ) -> Result<(), error::CoreError> {
        let dir = data_dir();
        blocking(move || {
            storage::bind_runtime_dir(dir);
            let text = settings::export(&settings, &tables)?;
            std::fs::write(&path, text).map_err(|err| error::CoreError::storage(err.to_string()))
        })
        .await
        .map_err(|_| error::CoreError::storage("backup write task failed"))?
    }

    /// Restores the named parts of a backup text. Returns the parts that were in it.
    pub async fn import_settings(
        text: String,
        settings: Vec<String>,
        tables: Vec<String>,
    ) -> Result<Vec<String>, error::CoreError> {
        let dir = data_dir();
        blocking(move || {
            storage::bind_runtime_dir(dir);
            settings::import(&text, &settings, &tables)
        })
        .await
        .map_err(|_| error::CoreError::storage("backup read task failed"))?
    }

    /// Deletes the local `bars` or `ticks` cache (软件清理). Returns the removed row count.
    pub async fn clean_cache(table: String) -> Result<u32, error::CoreError> {
        let dir = data_dir();
        blocking(move || {
            storage::bind_runtime_dir(dir);
            storage::clean_cache(&table)
        })
        .await
        .map_err(|_| error::CoreError::storage("cleanup task failed"))?
    }

    /// Drawings of every contract (画线管理).
    pub async fn all_drawings() -> Result<Vec<ManagedDrawingDto>, error::CoreError> {
        let dir = data_dir();
        blocking(move || {
            storage::bind_runtime_dir(dir);
            Ok(drawings::list_all()?
                .into_iter()
                .map(|row| ManagedDrawingDto { symbol: row.symbol.clone(), drawing: drawing_dto(row) })
                .collect())
        })
        .await
        .map_err(|_| error::CoreError::storage("drawing load task failed"))?
    }

    /// Reads the local contract files again (更新交易所码表). Returns the contract count.
    pub async fn reload_contract_catalog() -> Result<u32, error::CoreError> {
        blocking(|| {
            let count = code_table::reload_catalog()? as u32;
            Self::warm_pages();
            Ok(count)
        })
            .await
            .map_err(|_| error::CoreError::storage("catalog task failed"))?
    }

    /// Busy share of all processors since the previous call, or -1 before the first interval.
    pub fn cpu_percent() -> f64 {
        settings::cpu_percent().unwrap_or(-1.0)
    }

    /// Names of the packed sounds.
    pub fn sounds() -> Vec<String> {
        settings::sounds()
    }

    /// Plays one of `sounds()`. Returns false when it could not start.
    pub fn play_sound(name: String) -> bool {
        settings::play_sound(&name)
    }

    /// Address of the quote node that accepted the latest login, or empty.
    pub fn active_quote_node() -> String {
        quote::live::active_endpoint().map(|addr| addr.to_string()).unwrap_or_default()
    }

    /// Selects the quote node for the next connection. Empty returns to automatic choice.
    pub fn choose_quote_node(address: String) -> Result<(), error::CoreError> {
        quote::live::choose_endpoint(address.trim())
            .map_err(|message| error::CoreError::invalid("quote", message))
    }

    /// Hash kept for the screen lock instead of the typed text.
    pub fn lock_digest(text: String) -> String {
        quote::md5::md5_hex(format!("{}{text}", crate::local_values::LOCK_PREFIX).as_bytes())
    }

    /// Clears the in-memory log ring (日志管理 → 清除日志).
    pub fn clear_logs() {
        log::clear_all();
    }

    /// Description, parameters and source of one `.XTRD` formula file.
    pub fn formula_library_entry(
        category: String,
        file: String,
    ) -> Result<FormulaLibraryDetailDto, error::CoreError> {
        let entry = formula_library::load_entry(&category, &file)
            .ok_or_else(|| error::CoreError::invalid("formula", "未找到该公式文件"))?;
        Ok(formula_detail_dto(entry))
    }

    /// Paper login. Live login is refused.
    pub fn login_paper(account_id: String) -> Result<String, error::CoreError> {
        let session = trading::login_paper(&account_id)?;
        Ok(session.account_id.unwrap_or_default())
    }

    /// Human-readable status line for the workbench banner.
    pub fn banner() -> String {
        let status = Core::status();
        format!(
            "{} · 行情 {} · 交易 {} · {}",
            status.app_name, status.quote_state, status.trading_mode, status.chart
        )
    }

    /// Paper-mode probe: live login stays refused.
    pub fn login_live(account_id: String) -> Result<String, error::CoreError> {
        trading::login_live(&account_id)?;
        Ok(String::new())
    }

    pub fn place_order(symbol: String, quantity: u32) -> Result<String, error::CoreError> {
        order::place_order(&order::OrderRequest {
            symbol,
            side: order::OrderSide::Buy,
            offset: order::OffsetFlag::Open,
            quantity,
            price: None,
        })
    }

    pub fn positions() -> Result<Vec<String>, error::CoreError> {
        position::positions()
    }

    pub fn evaluate_risk() -> Result<(), error::CoreError> {
        risk::evaluate_risk()
    }

    pub fn condition_orders() -> Result<Vec<String>, error::CoreError> {
        condition_order::list_condition_orders()
    }

    /// Historical ticks from the local cache. Empty cache fails closed.
    pub async fn historical_ticks(symbol: String) -> Result<Vec<String>, error::CoreError> {
        let dir = data_dir();
        blocking(move || {
            storage::bind_runtime_dir(dir);
            historical_data::historical_ticks(&symbol)
        })
        .await
        .map_err(|_| error::CoreError::storage("tick read task failed"))?
    }

    /// Local timeshare lookup. Missing files and an unknown layout return a reason and no points.
    /// Does not call `quote::connect`.
    pub fn load_local_timeshare(symbol: String, trade_date: String) -> Result<String, error::CoreError> {
        let lookup = market::minute_repository::load_local_timeshare(&symbol, &trade_date)?;
        market::minute_cache::put(&lookup.symbol, &trade_date, lookup.points.clone());
        Ok(format!(
            "{}：{} 个分时点。{} {}",
            lookup.symbol,
            lookup.points.len(),
            lookup.reason,
            market::trading_session::session_status()
        ))
    }

    /// Historical intraday data for the timeshare chart, through an interface
    /// separate from live quotes. Does not call `quote::connect`.
    pub fn load_historical_timeshare(symbol: String, trade_date: String) -> Result<HistoricalTimeshareDto, error::CoreError> {
        use market::minute_history_cache::{clock_label, lookup};
        let normalized = symbol.trim().to_ascii_uppercase();
        let contract = match normalized.as_str() {
            "J2701" | "焦炭2701" => 58201u16,
            _ => 0,
        };
        let requested = trade_date.trim();
        let date = if requested.is_empty() { "2026-12-22" } else { requested };
        let empty = |note: String| HistoricalTimeshareDto {
            symbol: normalized.clone(),
            trade_date: date.to_string(),
            source: String::new(),
            note,
            previous_settlement: 0.0,
            points: Vec::new(),
        };
        if contract == 0 {
            return Ok(empty(format!("{normalized} 没有可读取的历史分时记录。")));
        }
        let Some(day) = lookup(3, contract, date) else {
            return Ok(empty(format!("{normalized} 在 {date} 没有历史分时记录。")));
        };
        let points = day
            .records
            .iter()
            .map(|record| {
                let time = i64::from(record.source.time_unix);
                let hour = (time + 8 * 3600).rem_euclid(86400) / 3600;
                HistoricalTimesharePointDto {
                    time_unix: time,
                    time_label: clock_label(time),
                    price: f64::from(record.source.close),
                    average: f64::from(record.source.field_1c_average_line),
                    volume: f64::from(record.source.volume),
                    open_interest: f64::from(record.source.field_unknown_18),
                    flag: i64::from(record.flag),
                    session: if hour >= 18 || hour < 6 { "night".into() } else { "day".into() },
                }
            })
            .collect::<Vec<_>>();
        let source = day.source.label().to_string();
        let note = if source == "HistoricalNetwork" {
            format!("HistoricalNetwork：{normalized} {date}，{} 个历史分时点。", points.len())
        } else {
            format!(
                "{source}：{normalized} {date}，{} 个历史分时点。数据来自本地历史分时缓存。",
                points.len()
            )
        };
        Ok(HistoricalTimeshareDto {
            symbol: normalized,
            trade_date: date.to_string(),
            source,
            note,
            previous_settlement: f64::from(day.previous_settlement),
            points,
        })
    }

    /// K-line history from SQLite, then from a confirmed QuantFalcon `.dat` file.
    pub async fn load_history(
        symbol: String,
        period: String,
    ) -> Result<HistoryLoadDto, error::CoreError> {
        let dir = data_dir();
        blocking(move || {
            storage::bind_runtime_dir(dir);
            let parsed = kline::parse_period(&period)?;
            let normalized = quote::normalize_symbol(&symbol)?;
            let (bars, source) = kline::load_history_with_source(&normalized, parsed)?;
            Ok(HistoryLoadDto {
                symbol: normalized,
                period: parsed.as_str().into(),
                count: bars.len() as u32,
                source,
            })
        })
        .await
        .map_err(|_| error::CoreError::storage("history read task failed"))?
    }

    /// Cached bars for the K-line table. Does not invent rows.
    pub async fn history_rows(
        symbol: String,
        period: String,
    ) -> Result<Vec<HistoryBarDto>, error::CoreError> {
        let dir = data_dir();
        blocking(move || {
            storage::bind_runtime_dir(dir);
            let parsed = kline::parse_period(&period)?;
            let bars = kline::cached_history(&symbol, parsed)?;
            Ok(bars
                .into_iter()
                .rev()
                .take(80)
                .map(|bar| HistoryBarDto {
                    time_unix: bar.time_unix,
                    time: historical_data::format_beijing(bar.time_unix),
                    open: historical_data::format_price(bar.open),
                    high: historical_data::format_price(bar.high),
                    low: historical_data::format_price(bar.low),
                    close: historical_data::format_price(bar.close),
                    volume: historical_data::format_price(bar.volume),
                    open_value: bar.open,
                    high_value: bar.high,
                    low_value: bar.low,
                    close_value: bar.close,
                    volume_value: bar.volume,
                    open_interest: historical_data::format_price(bar.open_interest),
                    open_interest_value: bar.open_interest,
                    settlement_value: bar.settlement,
                })
                .collect())
        })
        .await
        .map_err(|_| error::CoreError::storage("history row task failed"))?
    }

    /// Recent log lines for the status panel.
    pub fn recent_logs() -> Vec<String> {
        log::recent()
            .into_iter()
            .map(|line| format!("{} {}", line.module, line.message))
            .collect()
    }

    pub fn paper_trading_default() -> bool {
        configuration::config().paper_trading
    }

    /// Formula execution without local bars stays closed.
    pub fn execute_formula(source: String) -> Result<(), error::CoreError> {
        formula::execute(&source)
    }

    /// All cached bars in time order. Does not invent rows.
    pub async fn chart_bars(
        symbol: String,
        period: String,
    ) -> Result<Vec<HistoryBarDto>, error::CoreError> {
        let dir = data_dir();
        blocking(move || {
            storage::bind_runtime_dir(dir);
            let parsed = kline::parse_period(&period)?;
            let bars = kline::cached_history(&symbol, parsed)?;
            Ok(bars.into_iter().map(bar_dto).collect())
        })
        .await
        .map_err(|_| error::CoreError::storage("chart bar task failed"))?
    }

    /// Standard indicators on the loaded local bars. Warmup values are NaN.
    pub async fn chart_indicators(
        symbol: String,
        period: String,
    ) -> Result<Vec<IndicatorPointDto>, error::CoreError> {
        let dir = data_dir();
        blocking(move || {
            storage::bind_runtime_dir(dir);
            let parsed = kline::parse_period(&period)?;
            let bars = kline::cached_history(&symbol, parsed)?;
            let close: Vec<f64> = bars.iter().map(|bar| bar.close).collect();
            let high: Vec<f64> = bars.iter().map(|bar| bar.high).collect();
            let low: Vec<f64> = bars.iter().map(|bar| bar.low).collect();
            // Defaults match Formula\DefaultParam.ini / .XTRD where applicable.
            let ma5 = indicator::chart_values(&indicator::sma(&close, 5)?);
            let ma10 = indicator::chart_values(&indicator::sma(&close, 10)?);
            let ma20 = indicator::chart_values(&indicator::sma(&close, 20)?);
            let (boll_mid, boll_upper, boll_lower) = indicator::boll(&close, 26, 26, 2.0)?;
            let (dif, dea, hist) = indicator::macd(&close, 12, 26, 9)?;
            let rsi = indicator::rsi(&close, 14)?;
            let (k, d, j) = indicator::kdj(&high, &low, &close, 9, 3, 3)?;
            let (_tr, atr_line) = indicator::atr(&high, &low, &close, 26)?;
            let cci = indicator::cci(&high, &low, &close, 14)?;
            let boll_mid = indicator::chart_values(&boll_mid);
            let boll_upper = indicator::chart_values(&boll_upper);
            let boll_lower = indicator::chart_values(&boll_lower);
            let dif = indicator::chart_values(&dif);
            let dea = indicator::chart_values(&dea);
            let hist = indicator::chart_values(&hist);
            let rsi = indicator::chart_values(&rsi);
            let k = indicator::chart_values(&k);
            let d = indicator::chart_values(&d);
            let j = indicator::chart_values(&j);
            let atr = indicator::chart_values(&atr_line);
            let cci = indicator::chart_values(&cci);
            Ok((0..bars.len())
                .map(|index| IndicatorPointDto {
                    ma5: ma5[index],
                    ma10: ma10[index],
                    ma20: ma20[index],
                    boll_mid: boll_mid[index],
                    boll_upper: boll_upper[index],
                    boll_lower: boll_lower[index],
                    macd_dif: dif[index],
                    macd_dea: dea[index],
                    macd_hist: hist[index],
                    rsi: rsi[index],
                    k: k[index],
                    d: d[index],
                    j: j[index],
                    atr: atr[index],
                    cci: cci[index],
                })
                .collect())
        })
        .await
        .map_err(|_| error::CoreError::storage("indicator task failed"))?
    }

    /// Runs a Mai language subset on the loaded local bars.
    pub async fn run_formula(
        symbol: String,
        period: String,
        source: String,
    ) -> Result<FormulaRunDto, error::CoreError> {
        let dir = data_dir();
        blocking(move || {
            storage::bind_runtime_dir(dir);
            let parsed = kline::parse_period(&period)?;
            let bars = kline::cached_history(&symbol, parsed)?;
            let lines = formula::execute_on_bars_period(&source, &bars, parsed, &symbol)?;
            Ok(formula_run_dto(&bars, lines, false))
        })
        .await
        .map_err(|_| error::CoreError::storage("formula task failed"))?
    }

    /// Runs a formula after binding parameter values. Lines the chart has no use for come without values.
    pub async fn run_formula_params(
        symbol: String,
        period: String,
        source: String,
        params: Vec<FormulaParamDto>,
    ) -> Result<FormulaRunDto, error::CoreError> {
        let dir = data_dir();
        blocking(move || {
            storage::bind_runtime_dir(dir);
            let parsed = kline::parse_period(&period)?;
            let bars = kline::cached_history(&symbol, parsed)?;
            let bound: Vec<(String, f64)> = params
                .into_iter()
                .map(|param| (param.name, param.default))
                .collect();
            let lines = formula::execute_on_bars_params(&source, &bars, parsed, &symbol, &bound)?;
            Ok(formula_run_dto(&bars, lines, true))
        })
        .await
        .map_err(|_| error::CoreError::storage("formula task failed"))?
    }

    /// Runs a formula over ticks: each one is a bar whose four prices are the trade price.
    pub async fn run_tick_formula(
        symbol: String,
        ticks: Vec<LiveTickDto>,
        source: String,
        params: Vec<FormulaParamDto>,
    ) -> Result<Vec<FormulaLineDto>, error::CoreError> {
        blocking(move || {
            let bars: Vec<kline::Bar> = ticks
                .into_iter()
                .map(|tick| kline::Bar {
                    time_unix: tick.time_unix,
                    open: tick.price,
                    high: tick.price,
                    low: tick.price,
                    close: tick.price,
                    volume: tick.volume,
                    open_interest: tick.open_interest,
                    settlement: 0.0,
                })
                .collect();
            let bound: Vec<(String, f64)> = params.into_iter().map(|param| (param.name, param.default)).collect();
            let books = tick_book::books_for(&symbol, &bars);
            let lines = formula::execute_on_ticks(&source, &bars, &symbol, &bound, books)?;
            Ok(formula_run_dto(&bars, lines, true).lines)
        })
        .await
        .map_err(|_| error::CoreError::storage("formula task failed"))?
    }

    /// Common indicators of the Tick chart.
    pub fn tick_common_indexes() -> Vec<FormulaCommonIndexDto> {
        formula_library::tick_common_index()
            .into_iter()
            .map(|(category, names)| FormulaCommonIndexDto { category, names })
            .collect()
    }

    /// Local drawings for one symbol.
    pub async fn list_drawings(symbol: String) -> Result<Vec<DrawingDto>, error::CoreError> {
        let dir = data_dir();
        blocking(move || {
            storage::bind_runtime_dir(dir);
            Ok(drawings::list(&symbol)?.into_iter().map(drawing_dto).collect())
        })
        .await
        .map_err(|_| error::CoreError::storage("drawing load task failed"))?
    }

    /// Stores a horizontal line on the local chart.
    pub async fn add_hline(symbol: String, price: f64) -> Result<Vec<DrawingDto>, error::CoreError> {
        let dir = data_dir();
        blocking(move || {
            storage::bind_runtime_dir(dir);
            Ok(drawings::add_hline(&symbol, price)?
                .into_iter()
                .map(drawing_dto)
                .collect())
        })
        .await
        .map_err(|_| error::CoreError::storage("drawing write task failed"))?
    }

    /// Stores a trend line between two local bar closes.
    pub async fn add_trend(
        symbol: String,
        time_unix: i64,
        price: f64,
        time_unix2: i64,
        price2: f64,
    ) -> Result<Vec<DrawingDto>, error::CoreError> {
        let dir = data_dir();
        blocking(move || {
            storage::bind_runtime_dir(dir);
            Ok(drawings::add_trend(&symbol, time_unix, price, time_unix2, price2)?
                .into_iter()
                .map(drawing_dto)
                .collect())
        })
        .await
        .map_err(|_| error::CoreError::storage("drawing write task failed"))?
    }

    /// Ray through two data anchors; continues past the second time.
    pub async fn add_ray(
        symbol: String,
        time_unix: i64,
        price: f64,
        time_unix2: i64,
        price2: f64,
    ) -> Result<Vec<DrawingDto>, error::CoreError> {
        let dir = data_dir();
        blocking(move || {
            storage::bind_runtime_dir(dir);
            Ok(drawings::add_ray(&symbol, time_unix, price, time_unix2, price2)?
                .into_iter()
                .map(drawing_dto)
                .collect())
        })
        .await
        .map_err(|_| error::CoreError::storage("drawing write task failed"))?
    }

    /// Parallel lines from a base segment and a third data anchor.
    pub async fn add_parallel(
        symbol: String,
        time_unix: i64,
        price: f64,
        time_unix2: i64,
        price2: f64,
        time_unix3: i64,
        price3: f64,
    ) -> Result<Vec<DrawingDto>, error::CoreError> {
        let dir = data_dir();
        blocking(move || {
            storage::bind_runtime_dir(dir);
            Ok(drawings::add_parallel(
                &symbol, time_unix, price, time_unix2, price2, time_unix3, price3,
            )?
            .into_iter()
            .map(drawing_dto)
            .collect())
        })
        .await
        .map_err(|_| error::CoreError::storage("drawing write task failed"))?
    }

    pub async fn add_span(
        symbol: String,
        kind: String,
        time_unix: i64,
        price: f64,
        time_unix2: i64,
        price2: f64,
    ) -> Result<Vec<DrawingDto>, error::CoreError> {
        let dir = data_dir();
        blocking(move || {
            storage::bind_runtime_dir(dir);
            Ok(drawings::add_span(&symbol, &kind, time_unix, price, time_unix2, price2)?
                .into_iter()
                .map(drawing_dto)
                .collect())
        })
        .await
        .map_err(|_| error::CoreError::storage("drawing write task failed"))?
    }

    /// One-anchor marks: 竖线、箭头、圆.
    pub async fn add_marker(
        symbol: String,
        kind: String,
        time_unix: i64,
        price: f64,
    ) -> Result<Vec<DrawingDto>, error::CoreError> {
        let dir = data_dir();
        blocking(move || {
            storage::bind_runtime_dir(dir);
            Ok(drawings::add_marker(&symbol, &kind, time_unix, price)?
                .into_iter()
                .map(drawing_dto)
                .collect())
        })
        .await
        .map_err(|_| error::CoreError::storage("drawing write task failed"))?
    }

    pub async fn add_fold(
        symbol: String,
        points: String,
    ) -> Result<Vec<DrawingDto>, error::CoreError> {
        let dir = data_dir();
        blocking(move || {
            storage::bind_runtime_dir(dir);
            let parsed = points
                .split(',')
                .map(|part| {
                    let (time, price) = part.split_once(':').ok_or_else(|| {
                        error::CoreError::invalid("drawing", "折线锚点格式无效")
                    })?;
                    let time_unix = time.parse::<i64>().map_err(|_| {
                        error::CoreError::invalid("drawing", "折线时间无效")
                    })?;
                    let price = price.parse::<f64>().map_err(|_| {
                        error::CoreError::invalid("drawing", "折线价格无效")
                    })?;
                    Ok((time_unix, price))
                })
                .collect::<Result<Vec<_>, error::CoreError>>()?;
            Ok(drawings::add_fold(&symbol, &parsed)?
                .into_iter()
                .map(drawing_dto)
                .collect())
        })
        .await
        .map_err(|_| error::CoreError::storage("drawing write task failed"))?
    }

    pub async fn add_triangle(
        symbol: String,
        time_unix: i64,
        price: f64,
        time_unix2: i64,
        price2: f64,
        time_unix3: i64,
        price3: f64,
    ) -> Result<Vec<DrawingDto>, error::CoreError> {
        let dir = data_dir();
        blocking(move || {
            storage::bind_runtime_dir(dir);
            Ok(drawings::add_triangle(
                &symbol, time_unix, price, time_unix2, price2, time_unix3, price3,
            )?
            .into_iter()
            .map(drawing_dto)
            .collect())
        })
        .await
        .map_err(|_| error::CoreError::storage("drawing write task failed"))?
    }

    /// One triangle edge price at unix time.
    pub fn triangle_price(
        time_unix: i64,
        price: f64,
        time_unix2: i64,
        price2: f64,
        time_unix3: i64,
        price3: f64,
        slot: u32,
        at: i64,
    ) -> String {
        drawings::triangle_price(
            &drawings::Drawing {
                id: 0,
                symbol: String::new(),
                kind: "triangle".into(),
                price,
                price2,
                price3,
                time_unix,
                time_unix2,
                time_unix3,
                text: String::new(),
                color: String::new(),
            },
            slot as usize,
            at,
        )
        .map(historical_data::format_price)
        .unwrap_or_default()
    }

    /// Regression or channel price. Slot 0 mid, 1 upper, 2 lower.
    pub fn regression_price(
        symbol: String,
        period: String,
        kind: String,
        time_unix: i64,
        price: f64,
        time_unix2: i64,
        price2: f64,
        slot: u32,
        at: i64,
    ) -> String {
        let Ok(parsed) = kline::parse_period(&period) else {
            return String::new();
        };
        let Ok(bars) = kline::cached_history(&symbol, parsed) else {
            return String::new();
        };
        drawings::regression_price(
            &bars,
            &drawings::Drawing {
                id: 0,
                symbol,
                kind,
                price,
                price2,
                price3: 0.0,
                time_unix,
                time_unix2,
                time_unix3: 0,
                text: String::new(),
                color: String::new(),
            },
            slot as usize,
            at,
        )
        .map(historical_data::format_price)
        .unwrap_or_default()
    }

    /// Curve price for sine, arc, ellipse, rectangle and symmetry tools.
    pub fn shape_price(
        kind: String,
        slot: u32,
        price: f64,
        price2: f64,
        index: i32,
        index1: i32,
        index2: i32,
    ) -> String {
        drawings::shape_price(
            &drawings::Drawing {
                id: 0,
                symbol: String::new(),
                kind,
                price,
                price2,
                price3: 0.0,
                time_unix: 0,
                time_unix2: 1,
                time_unix3: 0,
                text: String::new(),
                color: String::new(),
            },
            slot as usize,
            index,
            index1,
            index2,
        )
        .map(historical_data::format_price)
        .unwrap_or_default()
    }

    /// Comma-separated unix times for period and Fibonacci time lines.
    pub fn period_marks(kind: String, time_unix: i64, time_unix2: i64, times: String) -> String {
        let parsed = times
            .split(',')
            .filter_map(|part| part.parse::<i64>().ok())
            .collect::<Vec<_>>();
        drawings::period_times(
            &drawings::Drawing {
                id: 0,
                symbol: String::new(),
                kind,
                price: 0.0,
                price2: 0.0,
                price3: 0.0,
                time_unix,
                time_unix2,
                time_unix3: 0,
                text: String::new(),
                color: String::new(),
            },
            &parsed,
        )
        .into_iter()
        .map(|time| time.to_string())
        .collect::<Vec<_>>()
        .join(",")
    }

    /// Horizontal ratio levels for one stored drawing.
    pub fn drawing_levels(kind: String, price: f64, price2: f64) -> Vec<f64> {
        drawings::level_prices(&drawings::Drawing {
            id: 0,
            symbol: String::new(),
            kind,
            price,
            price2,
            price3: 0.0,
            time_unix: 0,
            time_unix2: 1,
            time_unix3: 0,
            text: String::new(),
            color: String::new(),
        })
    }

    /// Speed or Gann fan price at one bar time.
    pub fn fan_price(
        kind: String,
        slot: u32,
        time_unix: i64,
        price: f64,
        time_unix2: i64,
        price2: f64,
        at: i64,
    ) -> String {
        drawings::fan_price(
            &drawings::Drawing {
                id: 0,
                symbol: String::new(),
                kind,
                price,
                price2,
                price3: 0.0,
                time_unix,
                time_unix2,
                time_unix3: 0,
                text: String::new(),
                color: String::new(),
            },
            slot as usize,
            at,
        )
        .map(historical_data::format_price)
        .unwrap_or_default()
    }

    /// Text note at one data anchor.
    pub async fn add_note(
        symbol: String,
        time_unix: i64,
        price: f64,
        text: String,
    ) -> Result<Vec<DrawingDto>, error::CoreError> {
        let dir = data_dir();
        blocking(move || {
            storage::bind_runtime_dir(dir);
            Ok(drawings::add_note(&symbol, time_unix, price, &text)?
                .into_iter()
                .map(drawing_dto)
                .collect())
        })
        .await
        .map_err(|_| error::CoreError::storage("drawing write task failed"))?
    }

    /// Price label at one data anchor.
    pub async fn add_price_note(
        symbol: String,
        time_unix: i64,
        price: f64,
    ) -> Result<Vec<DrawingDto>, error::CoreError> {
        let dir = data_dir();
        blocking(move || {
            storage::bind_runtime_dir(dir);
            Ok(drawings::add_price_note(&symbol, time_unix, price)?
                .into_iter()
                .map(drawing_dto)
                .collect())
        })
        .await
        .map_err(|_| error::CoreError::storage("drawing write task failed"))?
    }

    /// Updates drawing color/text properties.
    pub async fn update_drawing_props(
        symbol: String,
        id: i64,
        color: String,
        text: String,
    ) -> Result<Vec<DrawingDto>, error::CoreError> {
        let dir = data_dir();
        blocking(move || {
            storage::bind_runtime_dir(dir);
            Ok(drawings::update_props(&symbol, id, &color, &text)?
                .into_iter()
                .map(drawing_dto)
                .collect())
        })
        .await
        .map_err(|_| error::CoreError::storage("drawing props task failed"))?
    }

    /// Moves drawing anchors in data coordinates.
    pub async fn move_drawing(
        symbol: String,
        id: i64,
        time_unix: i64,
        price: f64,
        time_unix2: i64,
        price2: f64,
        time_unix3: i64,
        price3: f64,
    ) -> Result<Vec<DrawingDto>, error::CoreError> {
        let dir = data_dir();
        blocking(move || {
            storage::bind_runtime_dir(dir);
            Ok(drawings::move_drawing(
                &symbol,
                id,
                Some(time_unix),
                Some(price),
                Some(time_unix2),
                Some(price2),
                Some(time_unix3),
                Some(price3),
            )?
            .into_iter()
            .map(drawing_dto)
            .collect())
        })
        .await
        .map_err(|_| error::CoreError::storage("drawing move task failed"))?
    }

    /// Removes one local drawing.
    pub async fn remove_drawing(symbol: String, id: i64) -> Result<Vec<DrawingDto>, error::CoreError> {
        let dir = data_dir();
        blocking(move || {
            storage::bind_runtime_dir(dir);
            Ok(drawings::remove(&symbol, id)?
                .into_iter()
                .map(drawing_dto)
                .collect())
        })
        .await
        .map_err(|_| error::CoreError::storage("drawing delete task failed"))?
    }

    /// Clears local drawings for one symbol.
    pub async fn clear_drawings(symbol: String) -> Result<Vec<DrawingDto>, error::CoreError> {
        let dir = data_dir();
        blocking(move || {
            storage::bind_runtime_dir(dir);
            Ok(drawings::clear(&symbol)?
                .into_iter()
                .map(drawing_dto)
                .collect())
        })
        .await
        .map_err(|_| error::CoreError::storage("drawing clear task failed"))?
    }

    /// Trend/ray/hline price at one bar time. Empty when outside the geometry.
    pub fn trend_price(
        time_unix: i64,
        time_unix2: i64,
        price: f64,
        price2: f64,
        at: i64,
    ) -> String {
        Self::drawing_price(
            "trend".into(),
            time_unix,
            price,
            time_unix2,
            price2,
            0,
            0.0,
            at,
            String::new(),
        )
    }

    /// Price on a drawing kind at unix time. Parallel returns the base line only.
    pub fn drawing_price(
        kind: String,
        time_unix: i64,
        price: f64,
        time_unix2: i64,
        price2: f64,
        time_unix3: i64,
        price3: f64,
        at: i64,
        text: String,
    ) -> String {
        let drawing = drawings::Drawing {
            id: 0,
            symbol: String::new(),
            kind,
            price,
            price2,
            price3,
            time_unix,
            time_unix2,
            time_unix3,
            text,
            color: String::new(),
        };
        drawings::line_price(&drawing, at)
            .map(historical_data::format_price)
            .unwrap_or_default()
    }

    /// Second parallel line price at unix time.
    pub fn parallel_second_price(
        time_unix: i64,
        price: f64,
        time_unix2: i64,
        price2: f64,
        time_unix3: i64,
        price3: f64,
        at: i64,
    ) -> String {
        let drawing = drawings::Drawing {
            id: 0,
            symbol: String::new(),
            kind: "parallel".into(),
            price,
            price2,
            price3,
            time_unix,
            time_unix2,
            time_unix3,
            text: String::new(),
            color: String::new(),
        };
        drawings::parallel_second_price(&drawing, at)
            .map(historical_data::format_price)
            .unwrap_or_default()
    }

    /// Paper session label. Empty when nobody has registered a paper account.
    pub fn paper_account() -> String {
        trading::session().account_id.unwrap_or_default()
    }

    /// Validates a ticket, then refuses to send it. No fill is created.
    pub fn place_order_ticket(
        symbol: String,
        side: String,
        offset: String,
        quantity: u32,
        price: String,
    ) -> Result<String, error::CoreError> {
        let side = match side.as_str() {
            "买" | "buy" => order::OrderSide::Buy,
            "卖" | "sell" => order::OrderSide::Sell,
            _ => return Err(error::CoreError::invalid("order", "方向只能是买或卖")),
        };
        let offset = match offset.as_str() {
            "开仓" | "open" => order::OffsetFlag::Open,
            "平仓" | "close" => order::OffsetFlag::Close,
            "平今" | "closeToday" => order::OffsetFlag::CloseToday,
            _ => return Err(error::CoreError::invalid("order", "开平只能是开仓、平仓或平今")),
        };
        let price = if price.trim().is_empty() {
            None
        } else {
            Some(
                price
                    .trim()
                    .parse::<f64>()
                    .map_err(|_| error::CoreError::invalid("order", "委托价不是数字"))?,
            )
        };
        order::place_order(&order::OrderRequest {
            symbol,
            side,
            offset,
            quantity,
            price,
        })
    }

    /// Cancel stays closed while the gateway is absent.
    pub fn cancel_order() -> Result<(), error::CoreError> {
        trading::cancel_order()
    }

    /// Funds query stays closed. No simulated balance is returned.
    pub fn funds() -> Result<String, error::CoreError> {
        trading::funds()
    }

    /// Local condition-order drafts. They do not fire without quotes.
    pub async fn local_conditions() -> Result<Vec<LocalConditionDto>, error::CoreError> {
        let dir = data_dir();
        blocking(move || {
            storage::bind_runtime_dir(dir);
            Ok(local_condition::list()?
                .into_iter()
                .map(condition_dto)
                .collect())
        })
        .await
        .map_err(|_| error::CoreError::storage("condition load task failed"))?
    }

    /// Saves a local condition-order draft.
    pub async fn add_local_condition(
        symbol: String,
        side: String,
        compare: String,
        trigger_price: f64,
        quantity: u32,
    ) -> Result<Vec<LocalConditionDto>, error::CoreError> {
        let dir = data_dir();
        blocking(move || {
            storage::bind_runtime_dir(dir);
            Ok(local_condition::add(&symbol, &side, &compare, trigger_price, quantity)?
                .into_iter()
                .map(condition_dto)
                .collect())
        })
        .await
        .map_err(|_| error::CoreError::storage("condition write task failed"))?
    }

    /// Removes one local condition-order draft.
    pub async fn remove_local_condition(id: i64) -> Result<Vec<LocalConditionDto>, error::CoreError> {
        let dir = data_dir();
        blocking(move || {
            storage::bind_runtime_dir(dir);
            Ok(local_condition::remove(id)?
                .into_iter()
                .map(condition_dto)
                .collect())
        })
        .await
        .map_err(|_| error::CoreError::storage("condition delete task failed"))?
    }

    /// Local price alerts stored in this application's SQLite database.
    pub async fn local_price_warnings() -> Result<Vec<LocalPriceWarningDto>, error::CoreError> {
        let dir = data_dir();
        blocking(move || {
            storage::bind_runtime_dir(dir);
            Ok(price_warning::list()?
                .into_iter()
                .map(price_warning_dto)
                .collect())
        })
        .await
        .map_err(|_| error::CoreError::storage("warning load task failed"))?
    }

    /// Adds a local price alert (>= or <= trigger price).
    pub async fn add_price_warning(
        symbol: String,
        compare: String,
        trigger_price: f64,
    ) -> Result<Vec<LocalPriceWarningDto>, error::CoreError> {
        let dir = data_dir();
        blocking(move || {
            storage::bind_runtime_dir(dir);
            Ok(price_warning::add(&symbol, &compare, trigger_price)?
                .into_iter()
                .map(price_warning_dto)
                .collect())
        })
        .await
        .map_err(|_| error::CoreError::storage("warning write task failed"))?
    }

    /// Removes one local price alert.
    pub async fn remove_price_warning(id: i64) -> Result<Vec<LocalPriceWarningDto>, error::CoreError> {
        let dir = data_dir();
        blocking(move || {
            storage::bind_runtime_dir(dir);
            Ok(price_warning::remove(id)?
                .into_iter()
                .map(price_warning_dto)
                .collect())
        })
        .await
        .map_err(|_| error::CoreError::storage("warning delete task failed"))?
    }

    /// Evaluates pending alerts against the live 8206 quote cache.
    pub async fn evaluate_price_warnings() -> Result<Vec<LocalPriceWarningDto>, error::CoreError> {
        let dir = data_dir();
        blocking(move || {
            storage::bind_runtime_dir(dir);
            Ok(price_warning::evaluate(|symbol| {
                market::quantfalcon::bridge::live_quote(symbol).and_then(|quote| quote.last)
            })?
            .into_iter()
            .map(price_warning_dto)
            .collect())
        })
        .await
        .map_err(|_| error::CoreError::storage("warning evaluate task failed"))?
    }

    /// Refuses to trigger drafts while the quote feed is disconnected.
    pub fn evaluate_local_conditions() -> Result<(), error::CoreError> {
        local_condition::evaluate()
    }

    /// Watchlist JSON for a local export. Prices are not included.
    pub async fn export_watchlist_json() -> Result<String, error::CoreError> {
        let dir = data_dir();
        blocking(move || {
            storage::bind_runtime_dir(dir);
            let symbols = quote::load_watchlist()?;
            serde_json::to_string(&serde_json::json!({ "watchlist": symbols }))
                .map_err(|err| error::CoreError::storage(err.to_string()))
        })
        .await
        .map_err(|_| error::CoreError::storage("watchlist export task failed"))?
    }

    pub async fn import_watchlist_json(raw: String) -> Result<Vec<QuoteRowDto>, error::CoreError> {
        let dir = data_dir();
        blocking(move || {
            storage::bind_runtime_dir(dir);
            let value: serde_json::Value = serde_json::from_str(&raw)
                .map_err(|_| error::CoreError::invalid("quote", "自选文件不是合法 JSON"))?;
            let Some(items) = value.get("watchlist").and_then(|item| item.as_array()) else {
                return Err(error::CoreError::invalid("quote", "自选文件缺少 watchlist 数组"));
            };
            let mut symbols = Vec::new();
            for item in items {
                let Some(symbol) = item.as_str() else {
                    return Err(error::CoreError::invalid("quote", "自选代码必须是字符串"));
                };
                symbols.push(symbol.to_string());
            }
            account::replace_watchlist(&symbols)?;
            Core::rows_from_snapshot()
        })
        .await
        .map_err(|_| error::CoreError::storage("watchlist import task failed"))?
    }

    /// Writes a user-chosen JSON export. The path must end with `.json`.
    pub fn write_export_file(path: String, text: String) -> Result<(), error::CoreError> {
        if !path.to_ascii_lowercase().ends_with(".json") {
            return Err(error::CoreError::invalid("export", "导出文件必须是 .json"));
        }
        if text.len() > 1_000_000 {
            return Err(error::CoreError::invalid("export", "导出内容超过长度限制"));
        }
        std::fs::write(&path, text).map_err(|err| error::CoreError::storage(err.to_string()))
    }

    pub fn quantfalcon_market_status() -> market::quantfalcon::bridge::QuantFalconMarketStatusDto {
        market::quantfalcon::bridge::status()
    }

    /// Screen X of the mouse cursor. Used while the chart is dragged.
    pub fn cursor_screen_x() -> i32 {
        #[cfg(windows)]
        {
            let mut point = windows_sys::Win32::Foundation::POINT { x: 0, y: 0 };
            unsafe {
                windows_sys::Win32::UI::WindowsAndMessaging::GetCursorPos(&mut point);
            }
            point.x
        }
        #[cfg(not(windows))]
        {
            0
        }
    }

    /// Screen Y of the mouse cursor. Used while the chart is dragged vertically.
    pub fn cursor_screen_y() -> i32 {
        #[cfg(windows)]
        {
            let mut point = windows_sys::Win32::Foundation::POINT { x: 0, y: 0 };
            unsafe {
                windows_sys::Win32::UI::WindowsAndMessaging::GetCursorPos(&mut point);
            }
            point.y
        }
        #[cfg(not(windows))]
        {
            0
        }
    }

    /// System DPI scale. Cursor pixels are physical; chart layout is logical.
    pub fn cursor_dpi_scale() -> f64 {
        #[cfg(windows)]
        {
            let dpi = unsafe { windows_sys::Win32::UI::HiDpi::GetDpiForSystem() };
            if dpi == 0 {
                1.0
            } else {
                f64::from(dpi) / 96.0
            }
        }
        #[cfg(not(windows))]
        {
            1.0
        }
    }

    /// The input method of the window in front takes letters as Chinese input.
    pub fn ime_composes() -> bool {
        #[cfg(windows)]
        unsafe {
            use windows_sys::Win32::UI::Input::Ime::ImmGetDefaultIMEWnd;
            use windows_sys::Win32::UI::WindowsAndMessaging::{
                GetForegroundWindow, SendMessageTimeoutW, SMTO_ABORTIFHUNG, WM_IME_CONTROL,
            };
            const IMC_GETCONVERSIONMODE: usize = 1;
            const IMC_GETOPENSTATUS: usize = 5;
            let ime = ImmGetDefaultIMEWnd(GetForegroundWindow());
            if ime.is_null() {
                return false;
            }
            let ask = |what: usize| {
                let mut answer = 0usize;
                SendMessageTimeoutW(ime, WM_IME_CONTROL, what, 0, SMTO_ABORTIFHUNG, 50, &mut answer);
                answer
            };
            ask(IMC_GETOPENSTATUS) != 0 && ask(IMC_GETCONVERSIONMODE) & 1 != 0
        }
        #[cfg(not(windows))]
        {
            false
        }
    }

    /// Presses one letter key again, for an input that had no focus at the first press.
    pub fn retype_letter(letter: String) {
        #[cfg(windows)]
        if let Some(key) = letter.bytes().next().filter(u8::is_ascii_alphabetic) {
            use windows_sys::Win32::UI::Input::KeyboardAndMouse::{keybd_event, MapVirtualKeyW, KEYEVENTF_KEYUP, MAPVK_VK_TO_VSC};
            let key = key.to_ascii_uppercase();
            unsafe {
                let scan = MapVirtualKeyW(u32::from(key), MAPVK_VK_TO_VSC) as u8;
                keybd_event(key, scan, 0, 0);
                keybd_event(key, scan, KEYEVENTF_KEYUP, 0);
            }
        }
        #[cfg(not(windows))]
        let _ = letter;
    }

    /// True while the left mouse button is held.
    pub fn left_button_down() -> bool {
        #[cfg(windows)]
        {
            unsafe {
                windows_sys::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState(0x01) < 0
            }
        }
        #[cfg(not(windows))]
        {
            false
        }
    }

    pub fn quantfalcon_market_outputs() -> Vec<market::quantfalcon::bridge::QuantFalconMarketOutputDto> {
        market::quantfalcon::bridge::outputs()
    }

    pub fn quantfalcon_market_connect() -> market::quantfalcon::bridge::QuantFalconMarketStatusDto {
        market::quantfalcon::bridge::connect()
    }

    pub fn quantfalcon_market_disconnect() -> market::quantfalcon::bridge::QuantFalconMarketStatusDto {
        market::quantfalcon::bridge::disconnect()
    }

    pub fn quantfalcon_market_reconnect() -> market::quantfalcon::bridge::QuantFalconMarketStatusDto {
        market::quantfalcon::bridge::reconnect()
    }

    pub fn quantfalcon_market_authenticate(
        account: String,
        password: String,
    ) -> market::quantfalcon::bridge::QuantFalconMarketStatusDto {
        market::quantfalcon::bridge::authenticate(account, password)
    }

    pub fn quantfalcon_market_authenticate_saved() -> market::quantfalcon::bridge::QuantFalconMarketStatusDto {
        market::quantfalcon::bridge::authenticate_saved()
    }

    pub fn quantfalcon_market_authenticate_quantfalcon_saved() -> market::quantfalcon::bridge::QuantFalconMarketStatusDto {
        market::quantfalcon::bridge::authenticate_quantfalcon_saved()
    }

    pub fn quantfalcon_market_autologin_state() -> String {
        market::quantfalcon::bridge::autologin_state()
    }

    pub fn quantfalcon_market_subscribe(symbol: String) -> market::quantfalcon::bridge::QuantFalconMarketStatusDto {
        market::quantfalcon::bridge::subscribe(symbol)
    }

    /// Auto-login when allowed, then subscribe the current quote-board symbols.
    pub fn quantfalcon_market_ensure_board(symbols: Vec<String>) -> market::quantfalcon::bridge::QuantFalconMarketStatusDto {
        market::quantfalcon::bridge::ensure_board(symbols)
    }

    /// Starts the saved 8206 login without waiting for the server response.
    pub fn quantfalcon_market_ensure_login() -> market::quantfalcon::bridge::QuantFalconMarketStatusDto {
        market::quantfalcon::bridge::ensure_login()
    }

    pub fn quantfalcon_market_autostart_allowed() -> bool {
        market::quantfalcon::bridge::autostart_allowed()
    }

    /// Existing UI tests open the main workspace directly.
    pub fn startup_screen_enabled() -> bool {
        !market::quantfalcon::bridge::test_process()
    }

    /// Starts all existing market-data logins in the background. Trading stays disabled.
    pub fn startup_login() {
        startup::start();
    }

    pub fn startup_login_status() -> Vec<startup::StartupSessionDto> {
        startup::status()
    }

    pub fn quantfalcon_market_unsubscribe(symbol: String) -> market::quantfalcon::bridge::QuantFalconMarketStatusDto {
        market::quantfalcon::bridge::unsubscribe(symbol)
    }

    pub fn quantfalcon_market_save_credentials(account: String, password: String) -> String {
        market::quantfalcon::bridge::save_credentials(account, password)
    }

    pub fn quantfalcon_market_saved_account() -> String {
        market::quantfalcon::bridge::saved_account()
    }

    pub fn quantfalcon_market_delete_credentials() -> String {
        market::quantfalcon::bridge::delete_credentials()
    }

    /// Read-only unified quote query. Does not connect or subscribe.
    pub fn market_query_quote(
        symbol: String,
        exchange: String,
        provider: String,
        selection: String,
    ) -> market::query::bridge::MarketQueryDto {
        market::query::bridge::quote(symbol, exchange, provider, selection)
    }

    /// Read-only unified historical K-line query.
    pub fn market_query_klines(
        symbol: String,
        exchange: String,
        period: String,
    ) -> market::query::bridge::MarketQueryDto {
        market::query::bridge::klines(symbol, exchange, period)
    }

    /// Read-only unified historical timeshare query.
    pub fn market_query_historical_timeshare(
        symbol: String,
        exchange: String,
        trading_date: String,
    ) -> market::query::bridge::MarketQueryDto {
        market::query::bridge::historical_timeshare(symbol, exchange, trading_date)
    }

    /// Read-only contract metadata query.
    pub fn market_query_metadata(symbol: String, exchange: String) -> market::query::bridge::MarketQueryDto {
        market::query::bridge::metadata(symbol, exchange)
    }

    /// Read-only query facade status.
    pub fn market_query_status() -> market::query::bridge::MarketQueryDto {
        market::query::bridge::status()
    }

    /// Historical K-line query through HistoricalProvider.
    /// The time range is half-open: `[from, to)`. Empty boundaries are unbounded.
    /// Boundaries accept Unix seconds or `YYYY-MM-DD` at Beijing midnight.
    #[allow(clippy::too_many_arguments)]
    pub fn market_query_klines_range(
        symbol: String,
        exchange: String,
        period: String,
        from: String,
        to: String,
        offset: String,
        limit: String,
        request_id: String,
    ) -> market::query::bridge::MarketQueryDto {
        market::query::bridge::klines_range(
            symbol, exchange, period, from, to, offset, limit, request_id,
        )
    }

    /// Local history, bars and indicators read together off the UI thread.
    pub async fn market_query_local_history(
        symbol: String,
        period: String,
        from: String,
        to: String,
        request_id: String,
    ) -> Result<LocalHistoryDto, error::CoreError> {
        let dir = data_dir();
        blocking(move || {
            storage::bind_runtime_dir(dir);
            let query = Core::market_query_klines_range(
                symbol.clone(), String::new(), period.clone(), from.clone(), to.clone(),
                String::new(), String::new(), request_id.clone(),
            );
            if query.result != "Data" && query.result != "Unverified" {
                return LocalHistoryDto { query, bars: Vec::new(), indicators: Vec::new() };
            }
            let bars = Core::market_query_kline_bars(
                symbol.clone(), String::new(), period.clone(), from.clone(), to.clone(),
                String::new(), String::new(), request_id.clone(),
            );
            let indicators = Core::market_query_kline_indicators_range(
                symbol, String::new(), period, from, to, request_id,
            );
            LocalHistoryDto { query, bars, indicators }
        })
        .await
        .map_err(|_| error::CoreError::storage("本地历史数据读取任务失败"))
    }

    /// Historical timeshare query through HistoricalProvider, with a request id for cancellation.
    pub fn market_query_historical_timeshare_request(
        symbol: String,
        exchange: String,
        trading_date: String,
        request_id: String,
    ) -> market::query::bridge::MarketQueryDto {
        market::query::bridge::historical_timeshare_request(symbol, exchange, trading_date, request_id)
    }

    /// Historical Tick query through HistoricalProvider. The time range is `[from, to)`.
    #[allow(clippy::too_many_arguments)]
    pub fn market_query_historical_ticks(
        symbol: String,
        exchange: String,
        from: String,
        to: String,
        offset: String,
        limit: String,
        request_id: String,
    ) -> market::query::bridge::MarketQueryDto {
        market::query::bridge::historical_ticks(symbol, exchange, from, to, offset, limit, request_id)
    }

    /// HistoricalProvider state and dataset coverage.
    pub fn market_query_historical_status() -> market::query::bridge::MarketQueryDto {
        market::query::bridge::historical_status()
    }

    /// Open the local HistoricalProvider session. Does not connect to a network.
    pub fn market_historical_provider_connect() -> market::query::bridge::MarketQueryDto {
        market::query::bridge::historical_connect()
    }

    /// Close the local HistoricalProvider session and revoke its generation.
    pub fn market_historical_provider_disconnect() -> market::query::bridge::MarketQueryDto {
        market::query::bridge::historical_disconnect()
    }

    /// Mark a historical query request as cancelled.
    pub fn market_query_cancel(request_id: String) -> market::query::bridge::MarketQueryDto {
        market::query::bridge::cancel_query(request_id)
    }

    /// Indicators calculated from the bars returned by HistoricalProvider.
    pub fn market_query_kline_indicators(
        symbol: String,
        exchange: String,
        period: String,
    ) -> Vec<IndicatorPointDto> {
        Self::market_query_kline_indicators_range(
            symbol,
            exchange,
            period,
            String::new(),
            String::new(),
            String::new(),
        )
    }

    /// Indicators calculated from HistoricalProvider bars in the half-open range `[from, to)`.
    #[allow(clippy::too_many_arguments)]
    pub fn market_query_kline_indicators_range(
        symbol: String,
        exchange: String,
        period: String,
        from: String,
        to: String,
        request_id: String,
    ) -> Vec<IndicatorPointDto> {
        let dto = market::query::bridge::klines_range(
            symbol,
            exchange,
            period,
            from,
            to,
            String::new(),
            String::new(),
            request_id,
        );
        let payload: serde_json::Value = serde_json::from_str(&dto.payload_json).unwrap_or(serde_json::Value::Null);
        let Some(bars) = payload.get("bars").and_then(serde_json::Value::as_array) else {
            return Vec::new();
        };
        let number = |bar: &serde_json::Value, field: &str| {
            bar.get(field)
                .and_then(serde_json::Value::as_str)
                .and_then(|text| text.parse::<f64>().ok())
                .unwrap_or(f64::NAN)
        };
        if bars.is_empty() {
            return Vec::new();
        }
        let close: Vec<f64> = bars.iter().map(|bar| number(bar, "close")).collect();
        let high: Vec<f64> = bars.iter().map(|bar| number(bar, "high")).collect();
        let low: Vec<f64> = bars.iter().map(|bar| number(bar, "low")).collect();
        let Ok(ma5) = indicator::sma(&close, 5) else { return Vec::new() };
        let Ok(ma10) = indicator::sma(&close, 10) else { return Vec::new() };
        let Ok(ma20) = indicator::sma(&close, 20) else { return Vec::new() };
        let Ok((boll_mid, boll_upper, boll_lower)) = indicator::boll(&close, 26, 26, 2.0) else { return Vec::new() };
        let Ok((dif, dea, hist)) = indicator::macd(&close, 12, 26, 9) else { return Vec::new() };
        let Ok(rsi) = indicator::rsi(&close, 14) else { return Vec::new() };
        let Ok((k, d, j)) = indicator::kdj(&high, &low, &close, 9, 3, 3) else { return Vec::new() };
        let Ok((_tr, atr_line)) = indicator::atr(&high, &low, &close, 26) else { return Vec::new() };
        let Ok(cci) = indicator::cci(&high, &low, &close, 14) else { return Vec::new() };
        let ma5 = indicator::chart_values(&ma5);
        let ma10 = indicator::chart_values(&ma10);
        let ma20 = indicator::chart_values(&ma20);
        let boll_mid = indicator::chart_values(&boll_mid);
        let boll_upper = indicator::chart_values(&boll_upper);
        let boll_lower = indicator::chart_values(&boll_lower);
        let dif = indicator::chart_values(&dif);
        let dea = indicator::chart_values(&dea);
        let hist = indicator::chart_values(&hist);
        let rsi = indicator::chart_values(&rsi);
        let k = indicator::chart_values(&k);
        let d = indicator::chart_values(&d);
        let j = indicator::chart_values(&j);
        let atr = indicator::chart_values(&atr_line);
        let cci = indicator::chart_values(&cci);
        (0..bars.len())
            .map(|index| IndicatorPointDto {
                ma5: ma5[index],
                ma10: ma10[index],
                ma20: ma20[index],
                boll_mid: boll_mid[index],
                boll_upper: boll_upper[index],
                boll_lower: boll_lower[index],
                macd_dif: dif[index],
                macd_dea: dea[index],
                macd_hist: hist[index],
                rsi: rsi[index],
                k: k[index],
                d: d[index],
                j: j[index],
                atr: atr[index],
                cci: cci[index],
            })
            .collect()
    }

    /// Clears the live K-line series so a later local read is not pinned to the previous reply.
    pub fn clear_live_chart_series() {
        kline::clear_live_series();
    }

    /// Requests K-line history on the authenticated 8206 session.
    pub async fn market_request_live_klines(
        symbol: String,
        period: String,
    ) -> Vec<HistoryBarDto> {
        blocking(move || market::quantfalcon::bridge::request_live_klines(symbol, period))
            .await
            .unwrap_or_default()
            .into_iter()
            .map(bar_dto)
            .collect()
    }

    /// The newest page of the series on screen, merged into it.
    pub async fn market_request_recent_klines(symbol: String, period: String) -> Vec<HistoryBarDto> {
        blocking(move || market::quantfalcon::bridge::request_recent_klines(symbol, period))
            .await
            .unwrap_or_default()
            .into_iter()
            .map(bar_dto)
            .collect()
    }

    /// Bars of a series shown earlier in this run, for the chart to draw while the server answers.
    pub fn reopen_chart_series(symbol: String, period: String) -> Vec<HistoryBarDto> {
        kline::parse_period(&period)
            .ok()
            .and_then(|parsed| kline::reopen_series(&symbol, parsed))
            .unwrap_or_default()
            .into_iter()
            .map(bar_dto)
            .collect()
    }

    /// Requests the history page that ends before `before_unix`.
    /// Minute-family pages use the oldest bar time minus one second.
    /// Day, week and month pages raise the requested count, at most 7999.
    pub async fn market_request_older_klines(
        symbol: String,
        period: String,
        before_unix: String,
        loaded_count: String,
    ) -> Vec<HistoryBarDto> {
        blocking(move || {
            let before = before_unix.trim().parse::<i32>().unwrap_or(0);
            let loaded = loaded_count.trim().parse::<i32>().unwrap_or(0);
            market::quantfalcon::bridge::request_older_klines(symbol, period, before, loaded)
        })
        .await
        .unwrap_or_default()
        .into_iter()
        .map(bar_dto)
        .collect()
    }

    /// Status text from the latest live K-line request.
    pub fn market_live_kline_note() -> String {
        market::quantfalcon::bridge::live_kline_note()
    }

    /// Merges the latest timed quote into the remembered day, week, month or minute series.
    /// Returns an empty list when the series did not change.
    pub fn market_refresh_live_day_chart(symbol: String, period: String) -> Vec<HistoryBarDto> {
        market::quantfalcon::bridge::refresh_live_day_chart(&symbol, &period)
            .into_iter()
            .map(bar_dto)
            .collect()
    }

    /// Requests historical timeshare on the authenticated 8206 session.
    pub async fn market_request_live_timeshare(
        symbol: String,
        trade_date: String,
    ) -> HistoricalTimeshareDto {
        blocking(move || {
            use market::minute_history_cache::clock_label;
            let status = market::quantfalcon::bridge::request_live_timeshare(symbol.clone(), trade_date.clone());
            let points = status
                .kline_timeshare
                .iter()
                .map(|point| {
                    let hour = (point.time_unix + 8 * 3600).rem_euclid(86400) / 3600;
                    HistoricalTimesharePointDto {
                        time_unix: point.time_unix,
                        time_label: clock_label(point.time_unix),
                        price: point.price,
                        average: point.average,
                        volume: point.volume,
                        open_interest: point.open_interest,
                        flag: i64::from(point.flag),
                        session: if hour >= 18 || hour < 6 {
                            "night".into()
                        } else {
                            "day".into()
                        },
                    }
                })
                .collect::<Vec<_>>();
            HistoricalTimeshareDto {
                symbol,
                trade_date: if status.kline_trade_date.is_empty() {
                    trade_date
                } else {
                    status.kline_trade_date
                },
                source: if points.is_empty() {
                    String::new()
                } else {
                    "HistoricalNetwork".into()
                },
                note: status.kline_message,
                previous_settlement: status.kline_previous_settlement,
                points,
            }
        })
        .await
        .unwrap_or_else(|_| HistoricalTimeshareDto {
            symbol: String::new(),
            trade_date: String::new(),
            source: String::new(),
            note: "分时历史请求没有完成".into(),
            previous_settlement: 0.0,
            points: Vec::new(),
        })
    }

    /// Requests historical ticks on the authenticated 8206 session.
    pub async fn market_request_live_ticks(symbol: String) -> Vec<LiveTickDto> {
        let ticks = blocking(move || {
            let ticks = market::quantfalcon::bridge::request_live_ticks(symbol.clone()).kline_ticks;
            let quote = market::quantfalcon::bridge::live_quote(&symbol);
            tick_book::remember(&symbol, &ticks, quote.as_ref());
            ticks
        })
            .await
            .unwrap_or_default();
        ticks.into_iter().map(live_tick_dto).collect()
    }

    /// Pages older ticks until the session volume starts, then drops page-end spikes.
    pub async fn market_request_session_ticks(symbol: String) -> Vec<LiveTickDto> {
        let ticks = blocking(move || {
            let status = market::quantfalcon::bridge::request_live_ticks(symbol.clone());
            let mut ticks = status.kline_ticks;
            for _ in 0..24 {
                let Some(first) = ticks.first() else { break };
                if first.volume <= 1.0 {
                    break;
                }
                // The page end is inclusive, so trades of the same second are not lost at the seam.
                let before = i32::try_from(first.time_unix).unwrap_or(0);
                let older = market::quantfalcon::bridge::request_older_ticks(symbol.clone(), before);
                let mut page = older
                    .kline_ticks
                    .into_iter()
                    .filter(|tick| {
                        tick.time_unix < first.time_unix
                            || (tick.time_unix == first.time_unix && tick.volume < first.volume)
                    })
                    .collect::<Vec<_>>();
                if page.is_empty() {
                    break;
                }
                page.append(&mut ticks);
                ticks = page;
            }
            clean_session_ticks(ticks)
        })
        .await
        .unwrap_or_default();
        ticks.into_iter().map(live_tick_dto).collect()
    }

    /// Historical K-line bars converted from the HistoricalProvider query result.
    #[allow(clippy::too_many_arguments)]
    pub fn market_query_kline_bars(
        symbol: String,
        exchange: String,
        period: String,
        from: String,
        to: String,
        offset: String,
        limit: String,
        request_id: String,
    ) -> Vec<HistoryBarDto> {
        let dto = market::query::bridge::klines_range(
            symbol, exchange, period, from, to, offset, limit, request_id,
        );
        if dto.result != "Data" && dto.result != "Unverified" {
            return Vec::new();
        }
        let payload: serde_json::Value =
            serde_json::from_str(&dto.payload_json).unwrap_or(serde_json::Value::Null);
        let number = |bar: &serde_json::Value, field: &str| {
            bar.get(field)
                .and_then(serde_json::Value::as_str)
                .and_then(|text| text.parse::<f64>().ok())
                .unwrap_or(0.0)
        };
        payload
            .get("bars")
            .and_then(serde_json::Value::as_array)
            .map(|bars| {
                bars.iter()
                    .map(|bar| {
                        bar_dto(kline::Bar {
                            time_unix: bar
                                .get("time_unix_seconds")
                                .and_then(serde_json::Value::as_str)
                                .and_then(|text| text.parse().ok())
                                .unwrap_or(0),
                            open: number(bar, "open"),
                            high: number(bar, "high"),
                            low: number(bar, "low"),
                            close: number(bar, "close"),
                            volume: number(bar, "volume"),
                            open_interest: number(bar, "open_interest"),
                            settlement: number(bar, "settlement"),
                        })
                    })
                    .collect()
            })
            .unwrap_or_default()
    }

    /// Historical timeshare points converted from the HistoricalProvider query result.
    pub fn market_query_timeshare_points(
        symbol: String,
        exchange: String,
        trading_date: String,
        request_id: String,
    ) -> HistoricalTimeshareDto {
        use market::minute_history_cache::clock_label;
        let dto = market::query::bridge::historical_timeshare_request(
            symbol.clone(),
            exchange,
            trading_date.clone(),
            request_id,
        );
        let payload: serde_json::Value =
            serde_json::from_str(&dto.payload_json).unwrap_or(serde_json::Value::Null);
        let number = |point: &serde_json::Value, field: &str| {
            point
                .get(field)
                .and_then(serde_json::Value::as_str)
                .and_then(|text| text.parse::<f64>().ok())
                .unwrap_or(0.0)
        };
        let points = if dto.result == "Data" || dto.result == "Unverified" {
            payload
                .get("points")
                .and_then(serde_json::Value::as_array)
                .map(|points| {
                    points
                        .iter()
                        .map(|point| {
                            let time = point
                                .get("time_unix_seconds")
                                .and_then(serde_json::Value::as_str)
                                .and_then(|text| text.parse::<i64>().ok())
                                .unwrap_or(0);
                            let hour = (time + 8 * 3600).rem_euclid(86400) / 3600;
                            let flag = point
                                .get("direction_flag")
                                .and_then(serde_json::Value::as_str)
                                .unwrap_or("")
                                .chars()
                                .filter(char::is_ascii_digit)
                                .collect::<String>()
                                .parse::<i64>()
                                .unwrap_or(0);
                            HistoricalTimesharePointDto {
                                time_unix: time,
                                time_label: clock_label(time),
                                price: number(point, "price"),
                                average: number(point, "average_price"),
                                volume: number(point, "volume"),
                                open_interest: number(point, "open_interest"),
                                flag,
                                session: if hour >= 18 || hour < 6 { "night".into() } else { "day".into() },
                            }
                        })
                        .collect()
                })
                .unwrap_or_default()
        } else {
            Vec::new()
        };
        HistoricalTimeshareDto {
            symbol: payload
                .get("symbol")
                .and_then(serde_json::Value::as_str)
                .unwrap_or(&symbol)
                .to_owned(),
            trade_date: payload
                .get("trading_date")
                .and_then(serde_json::Value::as_str)
                .unwrap_or(&trading_date)
                .to_owned(),
            source: if dto.result == "Unverified" {
                "Unverified".into()
            } else {
                dto.source
            },
            note: dto.message,
            previous_settlement: number(&payload, "previous_settlement"),
            points,
        }
    }

    /// When the picker only exposes a name and size, ask for bytes instead of guessing fields.
    pub fn inspect_settlement_file(name: String, size: u32) -> String {
        format!(
            "已选择 {name}（{size} 字节）。请提供本地路径以按 configure.ini 解析。"
        )
    }

    /// Parses a local settlement file with BillAnalysis `configure.ini` keywords.
    pub fn parse_settlement_file(path: String) -> Result<String, error::CoreError> {
        let parsed = bill_analysis::parse_file(std::path::Path::new(&path))?;
        Ok(bill_analysis::summarize(&parsed))
    }

    /// Parses settlement bytes picked by the UI. The picker does not expose a disk path.
    pub fn parse_settlement_base64(name: String, payload: String) -> Result<String, error::CoreError> {
        let bytes = bill_analysis::decode_base64(&payload)?;
        let parsed = bill_analysis::parse_bytes(&bytes, &name)?;
        Ok(bill_analysis::summarize(&parsed))
    }

    /// TAS连接（8211，TASServer.ini）当前状态：随行情登录后自动登录并每秒心跳。
    pub fn quantfalcon_tas_status() -> TasStatusDto {
        let status = market::quantfalcon::bridge::live_status();
        let authenticated = status.tas_phase == "Authenticated";
        TasStatusDto {
            phase: status.tas_phase,
            message: status.tas_message,
            endpoint: status.tas_endpoint.map(|addr| addr.to_string()).unwrap_or_default(),
            authenticated,
            keepalives: status.tas_keepalives.min(u64::from(u32::MAX)) as u32,
            recent: status.recent,
        }
    }

    /// 资讯服务器（8213）当前连接状态。
    pub fn news_status() -> NewsStatusDto {
        news_status_dto(quote::news::status())
    }

    /// 连接 NewsServer.ini 节点并发送 E6 资讯登录帧（后台线程持续心跳与收帧）。
    pub fn news_login() -> NewsStatusDto {
        news_status_dto(quote::news::start())
    }

    /// 断开资讯服务器（等待后台线程退出，最多一个连接超时）。
    pub async fn news_disconnect() -> Result<NewsStatusDto, error::CoreError> {
        blocking(quote::news::disconnect)
            .await
            .map(news_status_dto)
            .map_err(|_| error::CoreError::storage("news disconnect task failed"))
    }

    /// 请求资讯列表：class_id 为 newsclass.ini 分类号，news_type 0=全部 1=资讯 2=公告。
    pub async fn news_fetch_list(
        class_id: u32,
        news_type: u32,
        start: u32,
        num: u32,
    ) -> Result<Vec<NewsItemDto>, error::CoreError> {
        let class_id = u16::try_from(class_id)
            .map_err(|_| error::CoreError::invalid("news", "分类号超出 u16"))?;
        let news_type = u8::try_from(news_type)
            .map_err(|_| error::CoreError::invalid("news", "资讯类型超出 u8"))?;
        blocking(move || {
            quote::news::fetch_list(class_id, news_type, start, num)
                .map(|rows| rows.into_iter().map(news_item_dto).collect())
                .map_err(|message| error::CoreError::not_connected("news", message))
        })
        .await
        .map_err(|_| error::CoreError::storage("news list task failed"))?
    }

    /// 某个 newsclass.ini 分类（0=全部）已收到的推送标题，按时间倒序。
    pub fn news_pushed(class_id: u32) -> Vec<NewsItemDto> {
        quote::news::pushed(class_id).into_iter().map(news_item_dto).collect()
    }

    /// 按关键词查询资讯标题（最多 200 条）。
    pub async fn news_search(keyword: String) -> Result<Vec<NewsItemDto>, error::CoreError> {
        let keyword = keyword.trim().to_owned();
        if keyword.is_empty() {
            return Err(error::CoreError::invalid("news", "关键词不能为空"));
        }
        blocking(move || {
            quote::news::search(0, 200, vec![keyword])
                .map(|rows| rows.into_iter().map(news_item_dto).collect())
                .map_err(|message| error::CoreError::not_connected("news", message))
        })
        .await
        .map_err(|_| error::CoreError::storage("news search task failed"))?
    }

    /// 请求一条资讯正文（0x1003 / NewsInfoApply）。
    pub async fn news_fetch_article(news_id: String) -> Result<NewsArticleDto, error::CoreError> {
        let news_id = news_id.trim().to_owned();
        if news_id.is_empty() {
            return Err(error::CoreError::invalid("news", "资讯编号不能为空"));
        }
        blocking(move || {
            quote::news::fetch_article(&news_id)
                .map(news_article_dto)
                .map_err(|message| error::CoreError::not_connected("news", message))
        })
        .await
        .map_err(|_| error::CoreError::storage("news article task failed"))?
    }

    /// 日历网页向宿主要的数据，返回 JSON 文本；analyst 为真时查分析师日历，否则查经济数据日程表。
    pub async fn calendar_request(
        method: String,
        json: String,
        analyst: bool,
    ) -> Result<String, error::CoreError> {
        blocking(move || {
            if analyst {
                quote::news::request_calendar(&method, &json)
                    .map_err(|message| error::CoreError::not_connected("news", message))
            } else {
                market::quantfalcon::bridge::live_history_handle()
                    .and_then(|handle| handle.request_calendar(&method, &json))
                    .map_err(|message| error::CoreError::not_connected("quote", message))
            }
        })
        .await
        .map_err(|_| error::CoreError::storage("calendar task failed"))?
    }

    /// 服务器通知日历数据有更新的次数；数值变化时网页应重新取数。
    pub fn calendar_renewals() -> u32 {
        quote::calendar::renewals()
    }

    /// 分析师日历中某类报告的文章列表（0x1002 / NewsListReportClassApply）。
    pub async fn news_report_list(
        report_id: u32,
        start: u32,
        num: u32,
    ) -> Result<Vec<NewsItemDto>, error::CoreError> {
        blocking(move || {
            quote::news::fetch_report_list(report_id, start, num)
                .map(|rows| rows.into_iter().map(news_item_dto).collect())
                .map_err(|message| error::CoreError::not_connected("news", message))
        })
        .await
        .map_err(|_| error::CoreError::storage("news report task failed"))?
    }

    /// 资讯链页的合约数据（0x1006 / InfoChainApply）。
    pub async fn info_chain(symbol: String) -> Result<InfoChainDto, error::CoreError> {
        blocking(move || {
            info_chain::fetch(&symbol)
                .map(|(data, decimals)| info_chain_dto(symbol, data, decimals))
                .map_err(|message| error::CoreError::not_connected("news", message))
        })
        .await
        .map_err(|_| error::CoreError::storage("info chain task failed"))?
    }

    /// 资讯链页的标题列表：tab 1=资讯（关键词搜索），2=公告（按品种）。
    pub async fn info_chain_news(symbol: String, tab: u32) -> Result<Vec<NewsItemDto>, error::CoreError> {
        blocking(move || {
            info_chain::fetch_news(&symbol, tab)
                .map(|rows| rows.into_iter().map(news_item_dto).collect())
                .map_err(|message| error::CoreError::not_connected("news", message))
        })
        .await
        .map_err(|_| error::CoreError::storage("info chain news task failed"))?
    }

    /// 资讯链页的事件库（0x1007，按品种主连）。
    pub async fn info_chain_events(symbol: String) -> Result<Vec<NewsItemDto>, error::CoreError> {
        blocking(move || {
            info_chain::fetch_events(&symbol)
                .map(|rows| rows.into_iter().map(news_item_dto).collect())
                .map_err(|message| error::CoreError::not_connected("news", message))
        })
        .await
        .map_err(|_| error::CoreError::storage("info chain events task failed"))?
    }

    /// Local `newsclass.ini` rows. Does not request the news server.
    pub fn news_classes() -> Result<Vec<String>, error::CoreError> {
        Ok(news_catalog::load_classes()?
            .into_iter()
            .map(|row| format!("{} {}", row.class_id, row.name))
            .collect())
    }

    pub fn local_settings() -> String {
        let values: std::collections::BTreeMap<&str, &str> =
            local_values::frontend().into_iter().collect();
        serde_json::to_string(&values).unwrap_or_else(|_| "{}".into())
    }

    pub fn line_type_name(kind: i32) -> String {
        line_names::line_cname(kind).into()
    }

    /// Local F10 rows. Series that are not on disk stay `—`.
    pub fn f10_rows(symbol: String, tab: String) -> Result<Vec<String>, error::CoreError> {
        Ok(local_catalog::rows_as_text(&local_catalog::f10_rows(
            &symbol, &tab,
        )?))
    }

    pub fn f10_url(symbol: String) -> Result<String, error::CoreError> {
        let _ = code_table::load_catalog();
        let record = code_table::lookup(&symbol)
            .ok_or_else(|| error::CoreError::invalid("symbol", "合约表里没有这个合约"))?;
        f10_page_url(&record)
            .ok_or_else(|| error::CoreError::invalid("symbol", "这个合约没有 F10 编号"))
    }

    /// HQTime date conversion note, including the empty local session file.
    pub fn hqtime_date_rule() -> String {
        format!(
            "{} 1970-01-01 的日序号是 {}。",
            session_time::trade_time_rule(),
            session_time::rata_die(1970, 1, 1).unwrap_or(0)
        )
    }

    /// Build the single QuantFalcon LlmAgent on ADK-Rust. Missing API Key leaves a needs_config status.
    pub async fn initialize_agent() -> Result<AgentStatusDto, error::CoreError> {
        agent::initialize().await.map(agent_status_dto)
    }

    pub async fn get_agent_status() -> AgentStatusDto {
        agent_status_dto(agent::status().await)
    }

    pub async fn get_agent_config() -> AgentConfigDto {
        agent_config_dto(agent::get_config().await)
    }

    /// Update provider settings. An empty `api_key` keeps the stored secret.
    pub async fn update_agent_config(
        provider: String,
        api_key: String,
        base_url: String,
        model: String,
        temperature: f64,
        max_tokens: i32,
    ) -> Result<AgentConfigDto, error::CoreError> {
        let patch = agent::config::AgentConfigPatch {
            provider: Some(provider),
            api_key: if api_key.trim().is_empty() {
                None
            } else {
                Some(api_key)
            },
            base_url: Some(base_url),
            model: Some(model),
            temperature: Some(temperature as f32),
            max_tokens: Some(max_tokens),
        };
        agent::update_config(patch).await.map(agent_config_dto)
    }

    /// Calls the real model service. Never returns a mocked success.
    pub async fn test_provider_connection() -> Result<String, error::CoreError> {
        agent::test_connection().await
    }

    pub async fn create_session(title: String) -> Result<AgentSessionDto, error::CoreError> {
        agent::create_session(title).await.map(agent_session_dto)
    }

    pub async fn list_sessions() -> Result<Vec<AgentSessionDto>, error::CoreError> {
        agent::list_sessions()
            .await
            .map(|rows| rows.into_iter().map(agent_session_dto).collect())
    }

    pub async fn select_session(session_id: String) -> Result<AgentSessionDto, error::CoreError> {
        agent::select_session(session_id).await.map(agent_session_dto)
    }

    pub async fn end_session(session_id: String) -> Result<(), error::CoreError> {
        agent::end_session(session_id).await
    }

    pub async fn delete_session(session_id: String) -> Result<(), error::CoreError> {
        agent::delete_session(session_id).await
    }

    pub async fn session_messages(session_id: String) -> Result<Vec<AgentMessageDto>, error::CoreError> {
        agent::session_messages(session_id).await.map(|rows| {
            rows.into_iter()
                .map(|row| AgentMessageDto {
                    role: row.role,
                    text: row.text,
                })
                .collect()
        })
    }

    /// Starts a streaming turn. Poll `poll_agent_events` for start/delta/complete/error.
    pub async fn stream_message(session_id: String, text: String) -> Result<(), error::CoreError> {
        agent::stream_message(session_id, text).await
    }

    /// Sends a message and waits for the full reply. Used by tests and non-streaming callers.
    pub async fn send_message(session_id: String, text: String) -> Result<String, error::CoreError> {
        agent::send_message(session_id, text).await
    }

    pub async fn cancel_generation(session_id: String) -> Result<bool, error::CoreError> {
        agent::cancel_generation(session_id).await
    }

    pub async fn poll_agent_events(session_id: String) -> Vec<AgentEventDto> {
        agent::poll_events(session_id)
            .await
            .into_iter()
            .map(|event| AgentEventDto {
                session_id: event.session_id,
                kind: event.kind,
                text: event.text,
            })
            .collect()
    }
}

fn agent_status_dto(status: agent::AgentStatus) -> AgentStatusDto {
    AgentStatusDto {
        initialized: status.initialized,
        agent_id: status.agent_id,
        agent_name: status.agent_name,
        provider: status.provider,
        model: status.model,
        state: status.state,
        current_session_id: status.current_session_id,
        has_api_key: status.has_api_key,
        last_error: status.last_error,
    }
}

fn agent_config_dto(config: agent::config::AgentConfigPublic) -> AgentConfigDto {
    AgentConfigDto {
        provider: config.provider,
        base_url: config.base_url,
        model: config.model,
        temperature: f64::from(config.temperature),
        max_tokens: config.max_tokens,
        has_api_key: config.has_api_key,
    }
}

fn agent_session_dto(session: agent::session::SessionInfo) -> AgentSessionDto {
    AgentSessionDto {
        id: session.id,
        title: session.title,
        updated_unix_ms: session.updated_unix_ms,
        ended: session.ended,
    }
}

fn f10_page_url(record: &code_table::CodeRecord) -> Option<String> {
    const PAGE: &str = crate::local_values::URL;
    if PAGE.is_empty() {
        return None;
    }
    let market = record.market_id;
    if record.cp_flag.is_some() {
        let product: String = record
            .symbol
            .chars()
            .take_while(char::is_ascii_alphabetic)
            .collect();
        if !product.is_empty() {
            return Some(format!("{PAGE}?mid={market}&gc={product}&option=1"));
        }
    }
    record
        .name_id
        .map(|id| format!("{PAGE}?mid={market}&nid={id}"))
}

fn news_status_dto(status: quote::news::NewsStatus) -> NewsStatusDto {
    NewsStatusDto {
        phase: status.phase.as_str().to_owned(),
        message: status.message,
        endpoint: status.endpoint,
        authenticated: status.authenticated,
        frames_received: status.frames_received.min(u64::from(u32::MAX)) as u32,
        push_classes: status.push_classes.into_iter().map(u32::from).collect(),
        recent: status.recent,
    }
}

fn news_item_dto(item: quote::news::NewsItem) -> NewsItemDto {
    NewsItemDto {
        id: item.id,
        title: item.title,
        time: item.time.to_string(),
        kind: item.kind,
        colour: item.colour,
        org: item.org,
        author: item.author,
        short_info: item.short_info,
    }
}

fn info_chain_dto(symbol: String, data: info_chain::InfoChain, decimals: u32) -> InfoChainDto {
    let view = data.consensus.clone().unwrap_or_default();
    InfoChainDto {
        symbol,
        profile: data.profile,
        indicator_time: data.indicator_time.to_string(),
        indicators: data
            .indicators
            .iter()
            .map(|row| InfoIndicatorDto {
                name: row.name.clone(),
                previous: row.value_text(row.previous, decimals),
                current: row.value_text(row.current, decimals),
                change: row.change_text(decimals),
            })
            .collect(),
        seat_time: data.seat_time.to_string(),
        seats: data
            .seats
            .into_iter()
            .map(|(top, long, short)| InfoSeatDto { top, long, short })
            .collect(),
        has_consensus: data.consensus.is_some(),
        consensus: f64::from(view.index) * 100.0,
        bullish: view.bullish,
        neutral: view.neutral,
        bearish: view.bearish,
    }
}

fn news_article_dto(article: quote::news::NewsArticle) -> NewsArticleDto {
    NewsArticleDto {
        id: article.id,
        title: article.title,
        body: article.body,
        time: article.time.to_string(),
    }
}

fn price_warning_dto(row: price_warning::LocalPriceWarning) -> LocalPriceWarningDto {
    LocalPriceWarningDto {
        id: row.id,
        symbol: row.symbol,
        compare: row.compare,
        trigger_price: format!("{}", row.trigger_price),
        status: row.status,
    }
}

/// Runs disk work on the formula library off the UI thread.
async fn formula_task<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, error::CoreError> {
    let dir = data_dir();
    blocking(move || {
        storage::bind_runtime_dir(dir);
        work()
    })
    .await
    .map_err(|_| error::CoreError::storage("formula task failed"))?
    .map_err(|err| error::CoreError::invalid("formula", err))
}

fn formula_entry_dto(entry: formula_library::FormulaEntry) -> FormulaLibraryEntryDto {
    FormulaLibraryEntryDto {
        category: entry.category,
        name: entry.name,
        file: entry.file,
        description: entry.description,
        params: entry
            .params
            .into_iter()
            .map(|param| FormulaParamDto {
                name: param.name,
                min: param.min,
                max: param.max,
                default: param.default,
            })
            .collect(),
        version: entry.version,
        edit_time: entry.edit_time,
        encrypted: entry.encrypted,
        code_len: entry.code.len() as u32,
        property: entry.property,
    }
}

fn formula_detail_dto(entry: formula_library::FormulaEntry) -> FormulaLibraryDetailDto {
    FormulaLibraryDetailDto {
        category: entry.category,
        name: entry.name,
        file: entry.file,
        description: entry.description,
        params: entry
            .params
            .into_iter()
            .map(|param| FormulaParamDto {
                name: param.name,
                min: param.min,
                max: param.max,
                default: param.default,
            })
            .collect(),
        code: entry.code,
        version: entry.version,
        edit_time: entry.edit_time,
        encrypted: entry.encrypted,
        property: entry.property,
    }
}

/// `drawn_only` empties the lines that neither draw, sound nor show a value. They keep their
/// place, since the default colour of a line follows from it.
fn formula_run_dto(bars: &[kline::Bar], lines: Vec<formula::FormulaLine>, drawn_only: bool) -> FormulaRunDto {
    let lines = lines
        .into_iter()
        .map(|mut line| {
            if line.texts.iter().all(Option::is_none) {
                line.texts = Vec::new();
            }
            let used = line.output
                || !line.texts.is_empty()
                || !line.segments.is_empty()
                || !line.colors.is_empty()
                || line.style.starts_with("SOUND:");
            if drawn_only && !used {
                line.values = Vec::new();
                line.stick_from = Vec::new();
                line.stick_to = Vec::new();
            }
            formula_line_dto(line)
        })
        .collect();
    FormulaRunDto { times: bars.iter().map(|bar| bar.time_unix).collect(), lines }
}

fn formula_line_dto(line: formula::FormulaLine) -> FormulaLineDto {
    let last = line
        .values
        .iter()
        .rev()
        .flatten()
        .next()
        .map(|value| historical_data::format_price(*value))
        .unwrap_or_else(|| "—".into());
    FormulaLineDto {
        name: line.name,
        last,
        values: indicator::chart_values(&line.values),
        texts: line
            .texts
            .into_iter()
            .map(|text| text.unwrap_or_default())
            .collect(),
        color: line.color,
        style: line.style,
        width: line.width,
        nodraw: line.nodraw,
        output: line.output,
        stick_from: indicator::chart_values(&line.stick_from),
        stick_to: indicator::chart_values(&line.stick_to),
        colors: line.colors,
        segments: line
            .segments
            .into_iter()
            .flat_map(|(x1, y1, x2, y2)| [x1 as f64, y1, x2 as f64, y2])
            .collect(),
    }
}

fn live_tick_dto(tick: market::kline_network::TickRecord) -> LiveTickDto {
    LiveTickDto {
        time_unix: tick.time_unix,
        price: tick.price,
        volume: tick.volume,
        open_interest: tick.open_interest,
        flag: i64::from(tick.flag),
    }
}

/// Older tick pages can end with the live cumulative volume stamped onto an earlier time.
/// Drop those spikes and any later volume that runs backward.
fn clean_session_ticks(
    mut ticks: Vec<market::kline_network::TickRecord>,
) -> Vec<market::kline_network::TickRecord> {
    ticks.sort_by(|left, right| {
        left.time_unix
            .cmp(&right.time_unix)
            .then(left.volume.total_cmp(&right.volume))
    });
    let mut kept: Vec<market::kline_network::TickRecord> = Vec::with_capacity(ticks.len());
    for (index, tick) in ticks.iter().enumerate() {
        let previous = kept.last().map(|item| item.volume);
        let next = ticks.get(index + 1).map(|item| item.volume);
        if let (Some(previous), Some(next)) = (previous, next) {
            let rise = next - previous;
            if tick.volume > previous && tick.volume > next && tick.volume - next > rise.max(1.0) * 2.0 {
                continue;
            }
        }
        if previous.is_some_and(|volume| tick.volume + 1e-6 < volume) {
            continue;
        }
        kept.push(tick.clone());
    }
    kept
}

fn bar_dto(bar: kline::Bar) -> HistoryBarDto {
    HistoryBarDto {
        time_unix: bar.time_unix,
        time: historical_data::format_beijing(bar.time_unix),
        open: historical_data::format_price(bar.open),
        high: historical_data::format_price(bar.high),
        low: historical_data::format_price(bar.low),
        close: historical_data::format_price(bar.close),
        volume: historical_data::format_price(bar.volume),
        open_value: bar.open,
        high_value: bar.high,
        low_value: bar.low,
        close_value: bar.close,
        volume_value: bar.volume,
        open_interest: historical_data::format_price(bar.open_interest),
        open_interest_value: bar.open_interest,
        settlement_value: bar.settlement,
    }
}

fn drawing_dto(drawing: drawings::Drawing) -> DrawingDto {
    DrawingDto {
        id: drawing.id,
        kind: drawing.kind.clone(),
        label: drawings::label_for(&drawing),
        price: drawing.price,
        price2: drawing.price2,
        price3: drawing.price3,
        time_unix: drawing.time_unix,
        time_unix2: drawing.time_unix2,
        time_unix3: drawing.time_unix3,
        text: drawing.text,
        color: drawing.color,
    }
}

#[cfg(test)]
mod core_option_tests {
    #[test]
    fn f10_page_uses_market_and_name_id() {
        let _catalog = crate::code_table::test_guard();
        let url = |symbol: &str| super::Core::f10_url(symbol.to_owned());
        let Ok(nickel) = url("NI2702") else { return };
        assert!(nickel.contains("#/base?mid=5&nid="), "{nickel}");
        if let Ok(option) = url("NI2702C120000") {
            assert!(option.ends_with("?mid=26&gc=NI&option=1"), "{option}");
        }
        assert!(url("NO_SUCH_CONTRACT").is_err());
    }

    #[test]
    fn option_contracts_include_sse50_for_index_tab() {
        let _catalog = crate::code_table::test_guard();
        let rows = super::Core::option_contracts("300股指|50股指|500股指|1000股指".into(), 40);
        if rows.is_empty() {
            return;
        }
        assert!(
            rows.iter().any(|row| row.name.starts_with("上证50") && row.option_type == "看涨"),
            "index option tab should list local 上证50 calls, got {:?}",
            rows.iter().map(|row| row.name.clone()).collect::<Vec<_>>()
        );
        let mains = super::Core::option_main_contracts(20);
        assert!(
            !mains.is_empty(),
            "optionMainContract.json should resolve local option NameIDs"
        );
    }
}

fn condition_dto(row: local_condition::LocalCondition) -> LocalConditionDto {
    LocalConditionDto {
        id: row.id,
        symbol: row.symbol,
        side: row.side,
        compare: row.compare,
        trigger_price: historical_data::format_price(row.trigger_price),
        quantity: row.quantity,
        status: row.status,
    }
}
