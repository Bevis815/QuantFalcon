// SPDX-License-Identifier: GPL-3.0-only
//! Conditional screening of mainland stocks and futures, and the constituents of indexes.

use crate::code_table::{self, CodeRecord};
use crate::error::CoreError;
use crate::quote_board;
use nsh_core::prelude::*;
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::path::Path;

#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct ScreenConditionDto {
    pub field: String,
    pub compare: String,
    pub value: f64,
    pub upper: f64,
}

#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct ScreenRowDto {
    pub symbol: String,
    pub code: String,
    pub name: String,
    pub market: String,
    pub decimal: u32,
    pub last: String,
    pub change: String,
    pub change_pct: String,
    pub volume: String,
    pub open_interest: String,
    pub daily_interest: String,
    pub amplitude: String,
    pub weight: String,
    pub contribution: String,
    pub contribution_pct: String,
}

#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct ScreenResultDto {
    pub total: u32,
    pub quoted: u32,
    pub matched: u32,
    pub missing: u32,
    pub rows: Vec<ScreenRowDto>,
}

#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct IndexConstituentsDto {
    pub name: String,
    pub weighted: bool,
    pub note: String,
    pub rows: Vec<ScreenRowDto>,
}

fn text(path: &Path) -> String {
    let Ok(bytes) = std::fs::read(path) else { return String::new() };
    let bytes = bytes.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(&bytes);
    match std::str::from_utf8(bytes) {
        Ok(text) => text.to_owned(),
        Err(_) => encoding_rs::GBK.decode(bytes).0.into_owned(),
    }
}

fn pair(value: &str) -> Option<(u32, u32)> {
    let (market, code) = value.trim().split_once(',')?;
    Some((market.trim().parse().ok()?, code.trim().parse().ok()?))
}

/// The index list writes Shanghai indexes as `0,999xxx`; the code table lists them as `000xxx`.
fn index_key(market: u32, code: u32) -> (u32, u32) {
    if market == 0 && (999000..1_000_000).contains(&code) {
        (market, code - 999000)
    } else {
        (market, code)
    }
}

const EXCHANGES: [&str; 6] = ["上期所", "上能INE", "大商所", "郑商所", "广期所", "中金所"];

fn futures(exchange: &str) -> Vec<CodeRecord> {
    let mut out = Vec::new();
    for page in EXCHANGES {
        if !exchange.is_empty() && exchange != page {
            continue;
        }
        for tab in quote_board::quote_tabs("期货", page) {
            if ["主力", "加权", "主连", "外盘关联", "现货", "相关市场", "ETF基金", "TAS"].contains(&tab.as_str()) {
                continue;
            }
            out.extend(
                quote_board::quote_contracts("期货", page, &tab)
                    .into_iter()
                    .filter(|record| {
                        record.series_bit() == 1
                            && record.cp_flag.is_none()
                            && record.strike.is_none()
                            && !record.name.ends_with("TAS")
                    }),
            );
        }
    }
    out
}

fn unique(records: Vec<CodeRecord>) -> Vec<CodeRecord> {
    let mut seen = HashSet::new();
    records.into_iter().filter(|record| seen.insert(record.symbol.clone())).collect()
}

pub fn scopes(kind: &str) -> Vec<String> {
    let _ = code_table::load_catalog();
    let mut out: Vec<String> = Vec::new();
    if kind == "期货" {
        out.push("主力合约".into());
        out.push("全部期货".into());
        out.extend(EXCHANGES.iter().map(|name| (*name).to_owned()));
        out.push("品种加权".into());
        out.push("自选".into());
    } else {
        out.push("沪深京".into());
        for group in quote_board::quote_tabs("股票", "国内股票") {
            let items = quote_board::quote_tab_items("股票", "国内股票", &group);
            if items.is_empty() {
                if !out.contains(&group) {
                    out.push(group);
                }
            } else {
                for item in items {
                    let label = format!("{group} / {item}");
                    if item != "沪深京" && !out.contains(&label) {
                        out.push(label);
                    }
                }
            }
        }
        out.push("自选".into());
    }
    out
}

pub fn scope_records(kind: &str, scope: &str, watch: &[String]) -> Vec<CodeRecord> {
    let _ = code_table::load_catalog();
    let stock = kind != "期货";
    let records = if scope == "自选" {
        watch
            .iter()
            .filter_map(|symbol| code_table::lookup(symbol))
            .filter(|record| {
                if stock {
                    matches!(record.market_id, 0 | 1 | 24)
                } else {
                    ["SHFE", "INE", "DCE", "CZCE", "GFEX", "CFFEX"].contains(&record.market.as_str())
                        && record.cp_flag.is_none()
                        && record.strike.is_none()
                }
            })
            .collect()
    } else if stock {
        let tab = scope.split_once(" / ").map(|(_, item)| item).unwrap_or(scope);
        quote_board::quote_contracts("股票", "国内股票", if tab.is_empty() { "沪深京" } else { tab })
            .into_iter()
            .filter(|record| matches!(record.market_id, 0 | 1 | 24))
            .collect()
    } else {
        match scope {
            "" | "主力合约" => quote_board::main_futures(0),
            "全部期货" => futures(""),
            "品种加权" => quote_board::quote_contracts("期货", "品种加权排名", ""),
            exchange if EXCHANGES.contains(&exchange) => futures(exchange),
            _ => Vec::new(),
        }
    };
    unique(records)
}

#[derive(Default, Clone, Debug)]
pub struct Snapshot {
    pub last: Option<f64>,
    pub base: Option<f64>,
    pub open: Option<f64>,
    pub high: Option<f64>,
    pub low: Option<f64>,
    pub volume: Option<f64>,
    pub open_interest: Option<f64>,
    pub daily_interest: Option<f64>,
    pub speed: Option<f64>,
    pub week_base: Option<f64>,
    pub month_base: Option<f64>,
    pub deposited: Option<f64>,
    pub fund_flow: Option<f64>,
    pub average: Option<f64>,
    pub rise_limit: Option<f64>,
    pub fall_limit: Option<f64>,
    pub bid_volume: Option<f64>,
    pub ask_volume: Option<f64>,
}

fn positive(value: Option<f64>) -> Option<f64> {
    value.filter(|value| value.is_finite() && *value > 0.0)
}

pub fn snapshot(record: &CodeRecord, live: Option<&crate::quote::live::LiveQuote>) -> Snapshot {
    let cached = crate::quote::named_quote(&record.symbol);
    macro_rules! get {
        ($field:ident) => {
            live.and_then(|quote| quote.$field).or(cached.$field).filter(|value| value.is_finite())
        };
    }
    let stock = matches!(record.market_id, 0 | 1 | 24);
    let close = positive(get!(previous_close));
    let settlement = positive(get!(previous_settlement));
    let lots = |value: Option<f64>| if stock { value.map(|shares| (shares / 100.0).round()) } else { value };
    let limit = |named: Option<f64>, key: u8| {
        positive(named).or_else(|| {
            live.and_then(|quote| quote.dynamic.get(&key)).map(|value| f64::from(*value)).filter(|value| *value > 0.0)
        })
    };
    Snapshot {
        last: positive(get!(last)),
        base: if stock { close } else { settlement.or(close) },
        open: positive(get!(open)),
        high: positive(get!(high)),
        low: positive(get!(low)),
        volume: lots(get!(volume)),
        open_interest: get!(open_interest),
        daily_interest: get!(today_delta_opi),
        speed: get!(speed),
        week_base: positive(get!(week_base)),
        month_base: positive(get!(month_base)),
        deposited: get!(deposited),
        fund_flow: get!(fund_flow),
        average: positive(get!(average_price)),
        rise_limit: limit(live.and_then(|quote| quote.rise_limit), 0x85),
        fall_limit: limit(live.and_then(|quote| quote.fall_limit), 0x86),
        bid_volume: lots(get!(bid_volume)),
        ask_volume: lots(get!(ask_volume)),
    }
}

fn percent(value: Option<f64>, base: Option<f64>) -> Option<f64> {
    let (value, base) = (value?, base?);
    (base != 0.0).then(|| (value - base) / base.abs() * 100.0)
}

fn live_map() -> HashMap<String, crate::quote::live::LiveQuote> {
    crate::market::quantfalcon::bridge::live_quotes()
        .into_iter()
        .map(|quote| (quote.symbol.to_ascii_uppercase(), quote))
        .collect()
}

fn daily(symbol: &str, quote: &Snapshot) -> Vec<crate::kline::Bar> {
    let mut bars: Vec<crate::kline::Bar> = crate::storage::load_bars(symbol, "day")
        .unwrap_or_default()
        .into_iter()
        .map(Into::into)
        .collect();
    if bars.is_empty() {
        bars = crate::historical_data::import_quantfalcon_history(symbol, crate::kline::Period::Day)
            .map(|imported| imported.bars)
            .unwrap_or_default();
    }
    if let (Some(last), Some(bar)) = (quote.last, bars.last_mut()) {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |time| time.as_secs() as i64);
        // A futures night session belongs to the next trading day; only refresh the same calendar day.
        if (bar.time_unix + 8 * 3600).div_euclid(86400) == (now + 8 * 3600).div_euclid(86400) {
            bar.close = last;
            bar.high = bar.high.max(quote.high.unwrap_or(last));
            bar.low = bar.low.min(quote.low.unwrap_or(last));
            if let Some(volume) = quote.volume {
                bar.volume = volume;
            }
        }
    }
    bars
}

fn historical(field: &str) -> bool {
    matches!(field, "五日涨幅" | "二十日涨幅" | "量比" | "偏离MA5" | "偏离MA10" | "偏离MA20" | "偏离MA60")
}

pub fn metric(field: &str, quote: &Snapshot, bars: &[crate::kline::Bar]) -> Option<f64> {
    let value = match field {
        "最新价" => quote.last,
        "涨跌" => Some(quote.last? - quote.base?),
        "涨幅" => percent(quote.last, quote.base),
        "振幅" => {
            let base = quote.base?;
            Some((quote.high? - quote.low?) / base * 100.0)
        }
        "开盘涨幅" => percent(quote.open, quote.base),
        "成交量" => quote.volume,
        "成交额" => Some(quote.average? * quote.volume? * 100.0 / 10_000.0),
        "持仓量" => quote.open_interest,
        "日增仓" => quote.daily_interest,
        "日增仓%" => {
            let interest = quote.open_interest?;
            let added = quote.daily_interest?;
            percent(Some(interest), positive(Some(interest - added)))
        }
        "盘中速涨" => quote.speed.map(|speed| speed * 100.0),
        "周涨幅" => percent(quote.last, quote.week_base),
        "月涨幅" => percent(quote.last, quote.month_base),
        "沉淀资金" => quote.deposited.map(|value| value / 10_000.0),
        "资金流向" => quote.fund_flow.map(|value| value / 10_000.0),
        "投机度" => Some(quote.volume? / positive(quote.open_interest)?),
        "趋势度" => Some((quote.last? - quote.open?) / positive(Some(quote.high? - quote.low?))?),
        "委比" => {
            let (bid, ask) = (quote.bid_volume?, quote.ask_volume?);
            Some((bid - ask) / positive(Some(bid + ask))? * 100.0)
        }
        "涨停" => Some(if quote.last? + 1e-9 >= quote.rise_limit? { 1.0 } else { 0.0 }),
        "跌停" => Some(if quote.last? <= quote.fall_limit? + 1e-9 { 1.0 } else { 0.0 }),
        "五日涨幅" | "二十日涨幅" => {
            let count = if field == "五日涨幅" { 5 } else { 20 };
            let end = bars.len().checked_sub(1)?;
            let before = end.checked_sub(count)?;
            percent(Some(bars[end].close), positive(Some(bars[before].close)))
        }
        "量比" => {
            let end = bars.len().checked_sub(1)?;
            if end < 5 {
                return None;
            }
            let average = bars[end - 5..end].iter().map(|bar| bar.volume).sum::<f64>() / 5.0;
            Some(bars[end].volume / positive(Some(average))?)
        }
        "偏离MA5" | "偏离MA10" | "偏离MA20" | "偏离MA60" => {
            let count: usize = field.trim_start_matches("偏离MA").parse().ok()?;
            if bars.len() < count {
                return None;
            }
            let average = bars[bars.len() - count..].iter().map(|bar| bar.close).sum::<f64>() / count as f64;
            percent(Some(bars[bars.len() - 1].close), positive(Some(average)))
        }
        _ => None,
    };
    value.filter(|value| value.is_finite())
}

pub fn holds(condition: &ScreenConditionDto, value: f64) -> bool {
    match condition.compare.as_str() {
        ">" => value > condition.value,
        ">=" => value >= condition.value,
        "<" => value < condition.value,
        "<=" => value <= condition.value,
        "=" => (value - condition.value).abs() < 1e-9,
        "区间" => value >= condition.value && value <= condition.upper,
        _ => false,
    }
}

fn show(value: Option<f64>) -> String {
    value.filter(|value| value.is_finite()).map(|value| value.to_string()).unwrap_or_default()
}

fn row(record: &CodeRecord, quote: &Snapshot) -> ScreenRowDto {
    let stock = matches!(record.market_id, 0 | 1 | 24);
    ScreenRowDto {
        symbol: record.symbol.clone(),
        code: if stock {
            record.code.map(|code| format!("{code:06}")).unwrap_or_else(|| record.symbol.clone())
        } else {
            record.symbol.clone()
        },
        name: record.name.clone(),
        market: record.market.clone(),
        decimal: record.decimal,
        last: show(quote.last),
        change: show(metric("涨跌", quote, &[])),
        change_pct: show(metric("涨幅", quote, &[])),
        volume: show(quote.volume),
        open_interest: show(quote.open_interest),
        daily_interest: show(quote.daily_interest),
        amplitude: show(metric("振幅", quote, &[])),
        weight: String::new(),
        contribution: String::new(),
        contribution_pct: String::new(),
    }
}

fn is_st(record: &CodeRecord) -> bool {
    let name = record.name.trim().to_ascii_uppercase();
    name.starts_with("ST") || name.starts_with("*ST") || name.starts_with("S*ST") || name.starts_with("SST")
}

pub struct ScreenRequest {
    pub kind: String,
    pub scope: String,
    pub watch: Vec<String>,
    pub conditions: Vec<ScreenConditionDto>,
    pub any: bool,
    pub keyword: String,
    pub exclude_st: bool,
    pub formula: String,
    pub sort: String,
    pub descending: bool,
}

pub fn screen(request: ScreenRequest) -> Result<ScreenResultDto, CoreError> {
    for condition in &request.conditions {
        if !condition.value.is_finite() {
            return Err(CoreError::invalid("screener", "筛选数值无效"));
        }
        if ![">", ">=", "<", "<=", "=", "区间"].contains(&condition.compare.as_str()) {
            return Err(CoreError::invalid("screener", "不支持的比较方式"));
        }
        if condition.compare == "区间" && (!condition.upper.is_finite() || condition.upper < condition.value) {
            return Err(CoreError::invalid("screener", "区间上限不能小于下限"));
        }
    }
    let formula = request.formula.trim();
    if !formula.is_empty() {
        crate::formula::check_syntax(formula)?;
    }
    let records = scope_records(&request.kind, &request.scope, &request.watch);
    let live = live_map();
    let keyword = request.keyword.trim().to_uppercase();
    let needs_history = !formula.is_empty() || request.conditions.iter().any(|condition| historical(&condition.field));
    let mut quoted = 0;
    let mut missing = 0;
    let mut matched: Vec<(ScreenRowDto, Option<f64>)> = Vec::new();
    for record in &records {
        let quote = snapshot(record, live.get(&record.symbol.to_ascii_uppercase()));
        if quote.last.is_some() {
            quoted += 1;
        }
        if request.exclude_st && is_st(record) {
            continue;
        }
        if !keyword.is_empty()
            && !record.symbol.to_uppercase().contains(&keyword)
            && !record.name.to_uppercase().contains(&keyword)
            && !(matches!(record.market_id, 0 | 1 | 24)
                && record.code.is_some_and(|code| format!("{code:06}").contains(&keyword)))
        {
            continue;
        }
        let bars = if needs_history { daily(&record.symbol, &quote) } else { Vec::new() };
        let mut results: Vec<Option<bool>> = request
            .conditions
            .iter()
            .map(|condition| metric(&condition.field, &quote, &bars).map(|value| holds(condition, value)))
            .collect();
        if !formula.is_empty() {
            let result = if bars.is_empty() {
                None
            } else {
                crate::formula::execute_on_bars_period(formula, &bars, crate::kline::Period::Day, &record.symbol)
                    .ok()
                    .and_then(|lines| {
                        lines
                            .iter()
                            .rev()
                            .find(|line| line.output)
                            .and_then(|line| line.values.last().copied().flatten())
                    })
                    .map(|value| value != 0.0)
            };
            results.push(result);
        }
        let pass = if results.is_empty() {
            true
        } else if request.any {
            results.iter().any(|result| *result == Some(true))
        } else {
            results.iter().all(|result| *result == Some(true))
        };
        if !pass {
            if results.iter().any(Option::is_none) {
                missing += 1;
            }
            continue;
        }
        let order = if request.sort.is_empty() { None } else { metric(&request.sort, &quote, &bars) };
        matched.push((row(record, &quote), order));
    }
    if !request.sort.is_empty() {
        matched.sort_by(|a, b| match (a.1, b.1) {
            (Some(a), Some(b)) => {
                let order = a.partial_cmp(&b).unwrap_or(std::cmp::Ordering::Equal);
                if request.descending { order.reverse() } else { order }
            }
            (Some(_), None) => std::cmp::Ordering::Less,
            (None, Some(_)) => std::cmp::Ordering::Greater,
            (None, None) => std::cmp::Ordering::Equal,
        });
    }
    Ok(ScreenResultDto {
        total: records.len() as u32,
        quoted,
        matched: matched.len() as u32,
        missing,
        // The list is paged by the caller; keep the transfer bounded.
        rows: matched.into_iter().take(1000).map(|(row, _)| row).collect(),
    })
}

/// Weight file: u32 count, then `market u8, code f32, weight % f32` for each constituent.
pub fn parse_weights(bytes: &[u8]) -> Vec<(u32, u32, f64)> {
    if bytes.len() < 4 {
        return Vec::new();
    }
    let count = u32::from_le_bytes(bytes[..4].try_into().unwrap()) as usize;
    if count.checked_mul(9).and_then(|size| size.checked_add(4)) != Some(bytes.len()) {
        return Vec::new();
    }
    bytes[4..]
        .chunks_exact(9)
        .filter_map(|record| {
            let code = f32::from_le_bytes(record[1..5].try_into().unwrap());
            let weight = f32::from_le_bytes(record[5..9].try_into().unwrap());
            (code.is_finite() && code >= 0.0 && weight.is_finite() && weight >= 0.0)
                .then_some((u32::from(record[0]), code.round() as u32, f64::from(weight)))
        })
        .collect()
}

struct IndexList {
    name: String,
    members: Vec<(CodeRecord, Option<f64>)>,
    weighted: bool,
}

fn index_list(symbol: &str) -> Option<IndexList> {
    let _ = code_table::load_catalog();
    let index = code_table::lookup(symbol)?;
    let sys = quote_board::sys_dir();
    let root = sys.parent().map(Path::to_path_buf).unwrap_or_default();
    let stocks = code_table::records_in_markets(&[0, 1, 24]);
    let mut by_code: HashMap<(u32, u32), CodeRecord> = HashMap::new();
    for record in stocks {
        if let Some(code) = record.code {
            by_code.entry((record.market_id, code)).or_insert(record);
        }
    }
    let data: Value = serde_json::from_str(&text(&sys.join("Class").join("Stock").join("index_component.json")))
        .unwrap_or(Value::Null);
    let lists = data.get("Subclass").and_then(Value::as_array).cloned().unwrap_or_default();
    let found = lists.iter().find(|list| {
        let key = list.get("index").and_then(Value::as_str).and_then(pair);
        matches!(key, Some((market, code)) if index.code.is_some_and(|own| index_key(market, code) == index_key(index.market_id, own)))
    });
    if let Some(list) = found {
        let name = list.get("name").and_then(Value::as_str).unwrap_or(&index.name).to_owned();
        let file = match name.as_str() {
            "上证指数" => "999001Weight.dat".to_owned(),
            "深证成指" => "399001Weight.dat".to_owned(),
            "沪深300" => "HuShen300Weight.dat".to_owned(),
            "上证50" => "ShangZheng50Weight.dat".to_owned(),
            "中证500" => "ZhongZheng500Weight.dat".to_owned(),
            "中证1000" => "ZhongZheng1000Weight.dat".to_owned(),
            _ => format!("{}Weight.dat", index.code.unwrap_or(0)),
        };
        let weights = [root.join("syncfile").join(&file), root.join(&file)]
            .iter()
            .filter_map(|path| std::fs::read(path).ok())
            .map(|bytes| parse_weights(&bytes))
            .find(|weights| !weights.is_empty())
            .unwrap_or_default();
        let weight_map: HashMap<(u32, u32), f64> =
            weights.into_iter().map(|(market, code, weight)| ((market, code), weight)).collect();
        let mut keys: Vec<(u32, u32)> = list
            .get("constituent")
            .and_then(Value::as_array)
            .map(|items| items.iter().filter_map(Value::as_str).filter_map(pair).collect())
            .unwrap_or_default();
        let mut extra: Vec<_> = weight_map.keys().copied().filter(|key| !keys.contains(key)).collect();
        extra.sort_unstable();
        keys.extend(extra);
        let mut seen = HashSet::new();
        let members: Vec<_> = keys
            .into_iter()
            .filter_map(|key| {
                let record = by_code.get(&key)?.clone();
                seen.insert(record.symbol.clone()).then(|| (record, weight_map.get(&key).copied()))
            })
            .collect();
        let weighted = members.iter().any(|(_, weight)| weight.is_some());
        return Some(IndexList { name, members, weighted });
    }

    // Commodity indexes list their constituents in Related.ini.
    let commodity = index.market_id == 6;
    let weighted_product = !commodity
        && index.series_bit() == 2
        && ["SHFE", "INE", "DCE", "CZCE", "GFEX", "CFFEX"].contains(&index.market.as_str());
    if commodity {
        let members = quote_board::related_contracts(&index.symbol);
        if !members.is_empty() {
            return Some(IndexList {
                name: index.name,
                members: members.into_iter().map(|record| (record, None)).collect(),
                weighted: false,
            });
        }
    }
    if weighted_product {
        let members = quote_board::weighted_members(&index);
        if !members.is_empty() {
            return Some(IndexList {
                name: index.name,
                members: members.into_iter().map(|record| (record, None)).collect(),
                weighted: false,
            });
        }
    }
    None
}

pub fn is_index(symbol: &str) -> bool {
    let _ = code_table::load_catalog();
    let Some(record) = code_table::lookup(symbol) else { return false };
    if record.market_id == 6 {
        return !quote_board::related_contracts(symbol).is_empty();
    }
    if matches!(record.market_id, 0 | 1 | 24) {
        let Some(code) = record.code else { return false };
        let (market, code) = index_key(record.market_id, code);
        let key = format!("{market},{code}");
        static KEYS: std::sync::Mutex<Option<(std::path::PathBuf, HashSet<String>)>> = std::sync::Mutex::new(None);
        let path = quote_board::sys_dir().join("Class").join("Stock").join("index_component.json");
        let mut cache = KEYS.lock().unwrap_or_else(|err| err.into_inner());
        if cache.as_ref().map(|(cached, _)| cached != &path).unwrap_or(true) {
            let data: Value = serde_json::from_str(&text(&path)).unwrap_or(Value::Null);
            let keys = data
                .get("Subclass")
                .and_then(Value::as_array)
                .map(|lists| {
                    lists
                        .iter()
                        .filter_map(|list| list.get("index").and_then(Value::as_str))
                        .filter_map(pair)
                        .map(|(market, code)| {
                            let (market, code) = index_key(market, code);
                            format!("{market},{code}")
                        })
                        .collect()
                })
                .unwrap_or_default();
            *cache = Some((path, keys));
        }
        return cache.as_ref().is_some_and(|(_, keys)| keys.contains(&key));
    }
    record.series_bit() == 2 && ["SHFE", "INE", "DCE", "CZCE", "GFEX", "CFFEX"].contains(&record.market.as_str())
}

pub fn constituents(symbol: &str) -> IndexConstituentsDto {
    let Some(list) = index_list(symbol) else {
        return IndexConstituentsDto { name: String::new(), weighted: false, note: String::new(), rows: Vec::new() };
    };
    let live = live_map();
    let index = code_table::lookup(symbol);
    let index_quote = index.as_ref().map(|record| snapshot(record, live.get(&record.symbol.to_ascii_uppercase())));
    let index_base = index_quote.as_ref().and_then(|quote| quote.base);
    let quotes: Vec<Snapshot> = list
        .members
        .iter()
        .map(|(record, _)| snapshot(record, live.get(&record.symbol.to_ascii_uppercase())))
        .collect();

    // Without published weights, futures are weighted by deposited funds, else by open interest.
    let estimated: Vec<Option<f64>> = quotes.iter().map(|quote| positive(quote.deposited)).collect();
    let (fallback, basis): (Vec<Option<f64>>, &str) = if list.weighted {
        (vec![None; quotes.len()], "")
    } else if estimated.iter().any(Option::is_some) {
        (estimated, "按沉淀资金估算权重")
    } else {
        let interest: Vec<Option<f64>> = quotes.iter().map(|quote| positive(quote.open_interest)).collect();
        if interest.iter().any(Option::is_some) {
            (interest, "按持仓量估算权重")
        } else {
            (quotes.iter().map(|quote| quote.last.map(|_| 1.0)).collect(), "按等权估算权重")
        }
    };
    let total: f64 = fallback.iter().flatten().sum();
    let mut rows = Vec::with_capacity(list.members.len());
    for (at, (record, weight)) in list.members.iter().enumerate() {
        let quote = &quotes[at];
        let mut out = row(record, quote);
        let weight = if list.weighted {
            *weight
        } else if total > 0.0 {
            fallback[at].map(|value| value / total * 100.0)
        } else {
            None
        };
        let change = percent(quote.last, quote.base);
        out.weight = show(weight);
        if let (Some(weight), Some(change)) = (weight, change) {
            let contribution = weight / 100.0 * change;
            out.contribution_pct = show(Some(contribution));
            out.contribution = show(index_base.map(|base| base * contribution / 100.0));
        }
        rows.push(out);
    }
    IndexConstituentsDto {
        name: list.name,
        weighted: list.weighted,
        note: if list.weighted { "权重来自本地指数权重文件".into() } else { basis.into() },
        rows,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_index_weight_records() {
        let mut bytes = 1u32.to_le_bytes().to_vec();
        bytes.push(1);
        bytes.extend(2222f32.to_le_bytes());
        bytes.extend(2.5f32.to_le_bytes());
        assert_eq!(parse_weights(&bytes), vec![(1, 2222, 2.5)]);
        bytes.pop();
        assert!(parse_weights(&bytes).is_empty());
    }

    #[test]
    fn filters_quotes_and_keeps_missing_values_missing() {
        let quote = Snapshot { last: Some(110.0), base: Some(100.0), high: Some(112.0), low: Some(98.0), ..Default::default() };
        let change = metric("涨幅", &quote, &[]).unwrap();
        assert!((change - 10.0).abs() < 1e-9);
        assert!((metric("振幅", &quote, &[]).unwrap() - 14.0).abs() < 1e-9);
        assert_eq!(metric("持仓量", &quote, &[]), None);
        let condition = |compare: &str| ScreenConditionDto { field: "涨幅".into(), compare: compare.into(), value: 5.0, upper: 10.0 };
        assert!(holds(&condition(">"), change));
        assert!(holds(&condition("区间"), change));
        assert!(!holds(&condition("<="), change));
    }

    #[test]
    fn local_catalog_provides_screening_scopes_and_index_members() {
        let _catalog = crate::code_table::test_guard();
        if !quote_board::sys_dir().join("Class").join("Stock").join("index_component.json").exists() {
            return;
        }
        for (kind, scope) in [("股票", "沪深京"), ("期货", "主力合约"), ("期货", "全部期货"), ("期货", "上期所")] {
            let records = scope_records(kind, scope, &[]);
            println!("{kind} {scope}: {}", records.len());
            assert!(!records.is_empty(), "{kind} {scope}");
        }
        let sample = scope_records("股票", "沪深京", &[])
            .into_iter()
            .find(|record| !is_st(record) && !record.name.is_empty())
            .unwrap();
        let started = std::time::Instant::now();
        let result = screen(ScreenRequest {
            kind: "股票".into(),
            scope: "沪深京".into(),
            watch: vec![],
            conditions: vec![],
            any: false,
            keyword: sample.name.clone(),
            exclude_st: true,
            formula: String::new(),
            sort: "涨幅".into(),
            descending: true,
        }).unwrap();
        println!("screen {:?}: {:?}", started.elapsed(), result.rows.iter().map(|r| (&r.symbol, &r.name)).collect::<Vec<_>>());
        assert!(result.rows.iter().any(|r| r.symbol == sample.symbol));
        let stocks = scope_records("股票", "沪深京", &[]);
        assert!(stocks.iter().any(|r| r.name == "平安银行" && r.market_id == 1));
        assert!(!stocks.iter().any(|r| r.name == "上证指数"));

        for r in code_table::all_records().iter().filter(|r| {
            ["上证50", "上证指数", "沪深300", "深证成指", "平安银行"].contains(&r.name.as_str())
        }) {
            println!("record {:?} {:?} market {} code {:?} name_id {:?}", r.symbol, r.name, r.market_id, r.code, r.name_id);
        }
        let index = code_table::records_in_markets(&[0])
            .into_iter()
            .find(|r| r.name == "上证50")
            .expect("上证50");
        println!("index symbol {}", index.symbol);
        assert!(is_index(&index.symbol));
        let started = std::time::Instant::now();
        let data = constituents(&index.symbol);
        println!("index {:?}: {} {} {}", started.elapsed(), data.name, data.rows.len(), data.note);
        assert!(data.weighted);
        assert!(data.rows.len() >= 50);
    }
}
