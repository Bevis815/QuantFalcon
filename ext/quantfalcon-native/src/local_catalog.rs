// SPDX-License-Identifier: GPL-3.0-only
//! Local F10 catalogs shipped with the QuantFalcon install.
//!
//! Numbers that are not in these files stay blank. Series values for F9
//! columns are not stored locally, so those rows keep an em dash.

use crate::code_table::{self, CodeRecord};
use crate::error::CoreError;
use encoding_rs::GBK;
use serde_json::Value;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CatalogRow {
    pub label: String,
    pub value: String,
}

fn sys_dir() -> PathBuf {
    if let Ok(path) = std::env::var(crate::local_values::ENV_SYS_DIR) {
        return PathBuf::from(path);
    }
    PathBuf::from(crate::local_values::path_sys())
}

fn decode(bytes: &[u8]) -> String {
    if let Ok(text) = std::str::from_utf8(bytes) {
        if !text.contains('\u{FFFD}') {
            return text.to_owned();
        }
    }
    let (text, _, _) = GBK.decode(bytes);
    text.into_owned()
}

fn read_text(path: &Path) -> Result<String, CoreError> {
    let bytes = std::fs::read(path)
        .map_err(|err| CoreError::not_connected("catalog", format!("读不到 {}：{err}", path.display())))?;
    Ok(decode(&bytes))
}

fn strip_json_comments(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    let mut in_string = false;
    let mut escape = false;
    while let Some(ch) = chars.next() {
        if in_string {
            out.push(ch);
            if escape {
                escape = false;
            } else if ch == '\\' {
                escape = true;
            } else if ch == '"' {
                in_string = false;
            }
            continue;
        }
        if ch == '"' {
            in_string = true;
            out.push(ch);
            continue;
        }
        if ch == '/' && chars.peek() == Some(&'/') {
            chars.next();
            for next in chars.by_ref() {
                if next == '\n' {
                    out.push('\n');
                    break;
                }
            }
            continue;
        }
        out.push(ch);
    }
    out
}

fn parse_json(path: &Path) -> Result<Value, CoreError> {
    let text = strip_json_comments(&read_text(path)?);
    serde_json::from_str(&text)
        .map_err(|err| CoreError::invalid("catalog", format!("{} 无法解析：{err}", path.display())))
}

fn breed_key(market_id: u32, class_id: u32) -> String {
    format!("{market_id},{class_id}")
}

static UNIT_INFO: LazyLock<Mutex<Option<HashMap<String, (String, String)>>>> =
    LazyLock::new(|| Mutex::new(None));

fn unit_info(market_id: u32, class_id: u32) -> Option<(String, String)> {
    let mut cache = UNIT_INFO.lock().unwrap_or_else(|err| err.into_inner());
    if cache.is_none() {
        let mut map = HashMap::new();
        if let Ok(value) = parse_json(&sys_dir().join("UnitInfo.json")) {
            if let Some(rows) = value.get("Breed").and_then(Value::as_array) {
                for row in rows {
                    let Some(key) = row.get("breed").and_then(Value::as_str) else {
                        continue;
                    };
                    let num = row
                        .get("NumOfUnit")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_owned();
                    let price = row
                        .get("PriceOfUnit")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_owned();
                    map.insert(key.to_owned(), (num, price));
                }
            }
        }
        *cache = Some(map);
    }
    cache
        .as_ref()
        .and_then(|map| map.get(&breed_key(market_id, class_id)).cloned())
}

/// `NumOfUnit`, `PriceOfUnit` from `UnitInfo.json`, keyed by market and `ClassPlate` kind.
pub fn unit_pair(market_id: u32, kind: u32) -> Option<(String, String)> {
    unit_info(market_id, kind)
}

fn product_kind(record: &CodeRecord) -> Option<u32> {
    crate::quote_board::plate_kind(record).or(record.class_id)
}

fn margin_ratio(market_id: u32, class_id: u32) -> Option<String> {
    let text = read_text(&sys_dir().join("BidBondRatioEx.ini")).ok()?;
    let section = format!("[Market{market_id}]");
    let mut in_section = false;
    for raw in text.lines() {
        let line = raw.trim();
        if line.starts_with('[') {
            in_section = line.eq_ignore_ascii_case(&section);
            continue;
        }
        if !in_section || !line.to_ascii_lowercase().starts_with("breed") {
            continue;
        }
        let Some((_, rest)) = line.split_once('=') else { continue };
        let body = rest.split(';').next().unwrap_or(rest).trim();
        let mut parts = body.split(',');
        let breed = parts.next()?.trim().parse::<u32>().ok()?;
        let ratio = parts.next()?.trim();
        if breed == class_id {
            return Some(format!("{ratio}%"));
        }
    }
    None
}

fn opi_limit(market_id: u32, name_id: u32) -> Option<String> {
    let text = read_text(&sys_dir().join("OpiLimit.ini")).ok()?;
    for raw in text.lines() {
        let line = raw.trim();
        if !line.to_ascii_lowercase().starts_with("contract") {
            continue;
        }
        let Some((_, rest)) = line.split_once('=') else { continue };
        let mut parts = rest.split(',');
        let market = parts.next()?.trim().parse::<u32>().ok()?;
        let id = parts.next()?.trim().parse::<u32>().ok()?;
        let limit = parts.next()?.trim();
        if market == market_id && id == name_id {
            return Some(limit.to_owned());
        }
    }
    None
}

fn industry_name(market_id: u32, class_id: u32) -> Option<String> {
    let value = parse_json(&sys_dir().join("Folders").join("Future").join("行业分类.json")).ok()?;
    let folders = value.get("DATA")?.get("Folders")?.as_array()?;
    let key = breed_key(market_id, class_id);
    for folder in folders {
        let classes = folder.get("TabClass")?.as_array()?;
        if classes.iter().any(|item| item.as_str() == Some(key.as_str())) {
            return folder.get("TabName").and_then(Value::as_str).map(ToOwned::to_owned);
        }
    }
    None
}

fn variety_tabs_for(record: &CodeRecord, class_id: u32) -> Vec<(String, Vec<String>)> {
    if let Some(plate) = crate::quote_board::plate_for(record) {
        let by_code = variety_tabs_by_code(record.market_id, &plate.code);
        if !by_code.is_empty() {
            return by_code;
        }
    }
    variety_tabs(record.market_id, class_id)
}

fn variety_tabs_by_code(market_id: u32, code: &str) -> Vec<(String, Vec<String>)> {
    let Ok(value) = parse_json(&sys_dir().join("F9Variety.Json")) else {
        return Vec::new();
    };
    let Some(rows) = value.get("Variety").and_then(Value::as_array) else {
        return Vec::new();
    };
    for row in rows {
        let market = row.get("MarketID").and_then(Value::as_u64).unwrap_or(u64::MAX) as u32;
        let row_code = row.get("Code").and_then(Value::as_str).unwrap_or("");
        if market == market_id && row_code.eq_ignore_ascii_case(code) {
            return tabs_from_variety(row);
        }
    }
    Vec::new()
}

fn variety_tabs(market_id: u32, class_id: u32) -> Vec<(String, Vec<String>)> {
    let Ok(value) = parse_json(&sys_dir().join("F9Variety.Json")) else {
        return Vec::new();
    };
    let Some(rows) = value.get("Variety").and_then(Value::as_array) else {
        return Vec::new();
    };
    for row in rows {
        let market = row.get("MarketID").and_then(Value::as_u64).unwrap_or(u64::MAX) as u32;
        let class = row.get("ClassID").and_then(Value::as_u64).unwrap_or(u64::MAX) as u32;
        if market != market_id || class != class_id {
            continue;
        }
        return tabs_from_variety(row);
    }
    Vec::new()
}

fn tabs_from_variety(row: &Value) -> Vec<(String, Vec<String>)> {
    let mut tabs = Vec::new();
    if let Some(types) = row.get("Types").and_then(Value::as_array) {
        for tab in types {
            let name = tab
                .get("TabName")
                .and_then(Value::as_str)
                .unwrap_or("未命名")
                .to_owned();
            let mut cols = Vec::new();
            if let Some(items) = tab.get("Cols").and_then(Value::as_array) {
                for col in items {
                    if let Some(col_name) = col.get("ColName").and_then(Value::as_str) {
                        cols.push(col_name.to_owned());
                    }
                }
            }
            tabs.push((name, cols));
        }
    }
    tabs
}

fn record_for(symbol: &str) -> Result<CodeRecord, CoreError> {
    let _ = code_table::load_catalog()?;
    code_table::lookup(symbol).ok_or_else(|| {
        CoreError::invalid("catalog", format!("{symbol} 不在本地合约表中"))
    })
}

fn blank() -> String {
    "—".into()
}

pub fn contract_rows(symbol: &str) -> Result<Vec<CatalogRow>, CoreError> {
    let record = record_for(symbol)?;
    let mut rows = vec![
        CatalogRow {
            label: "交易品种".into(),
            value: record.name.clone(),
        },
        CatalogRow {
            label: "合约代码".into(),
            value: record.symbol.clone(),
        },
        CatalogRow {
            label: "市场".into(),
            value: record.market.clone(),
        },
        CatalogRow {
            label: "小数位".into(),
            value: record.decimal.to_string(),
        },
        CatalogRow {
            label: "最小变动价位".into(),
            value: record
                .min_price
                .map(code_table::format_min_price)
                .unwrap_or_else(blank),
        },
        CatalogRow {
            label: "交易单位".into(),
            value: record
                .unit
                .map(|unit| unit.to_string())
                .unwrap_or_else(blank),
        },
    ];
    if let Some(simple) = record.simple_name.clone().filter(|name| !name.is_empty()) {
        rows.push(CatalogRow {
            label: "简称".into(),
            value: simple,
        });
    }
    if let Some(class_id) = product_kind(&record) {
        rows.push(CatalogRow {
            label: "品种号".into(),
            value: class_id.to_string(),
        });
        if let Some((num, price)) = unit_info(record.market_id, class_id) {
            rows.push(CatalogRow {
                label: "手数单位".into(),
                value: if num.is_empty() { blank() } else { num },
            });
            rows.push(CatalogRow {
                label: "报价单位".into(),
                value: if price.is_empty() { blank() } else { price },
            });
        }
        if let Some(ratio) = margin_ratio(record.market_id, class_id) {
            rows.push(CatalogRow {
                label: "保证金比例".into(),
                value: ratio,
            });
        } else {
            rows.push(CatalogRow {
                label: "保证金比例".into(),
                value: blank(),
            });
        }
        if let Some(industry) = industry_name(record.market_id, class_id) {
            rows.push(CatalogRow {
                label: "行业分类".into(),
                value: industry,
            });
        }
    } else {
        rows.push(CatalogRow {
            label: "保证金比例".into(),
            value: blank(),
        });
    }
    if let Some(name_id) = record.name_id {
        rows.push(CatalogRow {
            label: "持仓限额".into(),
            value: opi_limit(record.market_id, name_id).unwrap_or_else(blank),
        });
    }
    if record.series_bit() == 8 {
        if let Some(name_id) = record.name_id {
            rows.push(CatalogRow {
                label: "最近换月".into(),
                value: latest_rollover(record.market_id, name_id).unwrap_or_else(blank),
            });
        }
    }
    if let Some(name_id) = record.name_id {
        if let Some(trade) = series_trade_contract(record.market_id, name_id) {
            rows.push(CatalogRow {
                label: "对应交易合约".into(),
                value: trade,
            });
        }
    }
    rows.push(CatalogRow {
        label: "上市日".into(),
        value: listing_date(record.market_id, &record.symbol).unwrap_or_else(blank),
    });
    Ok(rows)
}

/// The trade contract of each 主连 row, from `SeriesToTradeCon.json`.
static SERIES_TRADES: LazyLock<Mutex<Option<HashMap<(u32, u32), String>>>> = LazyLock::new(|| Mutex::new(None));

/// Reads `SeriesToTradeCon.json` again on the next use.
pub(crate) fn forget_series_trades() {
    *SERIES_TRADES.lock().unwrap_or_else(|err| err.into_inner()) = None;
}

pub(crate) fn series_trade_contract(market_id: u32, name_id: u32) -> Option<String> {
    let mut cache = SERIES_TRADES.lock().unwrap_or_else(|err| err.into_inner());
    if cache.is_none() {
        let value = parse_json(&sys_dir().join("SeriesToTradeCon.json")).ok()?;
        let number = |row: &Value, key: &str| row.get(key).and_then(Value::as_u64).map(|id| id as u32);
        *cache = Some(
            value
                .get("series")?
                .as_array()?
                .iter()
                .filter_map(|row| {
                    let trade = row.get("TradeCon").and_then(Value::as_str)?;
                    Some(((number(row, "MarketID")?, number(row, "NameID")?), trade.to_ascii_uppercase()))
                })
                .collect(),
        );
    }
    cache.as_ref()?.get(&(market_id, name_id)).cloned()
}

fn czce_market_code(symbol: &str) -> Option<String> {
    let upper = symbol.trim().to_ascii_uppercase();
    let split = upper.find(|ch: char| ch.is_ascii_digit())?;
    let (product, digits) = upper.split_at(split);
    if product.is_empty() || digits.len() != 3 || !digits.chars().all(|ch| ch.is_ascii_digit()) {
        return None;
    }
    // CZCE codes on the quote board use one year digit; MarketIni stores two.
    Some(format!("{product}2{digits}"))
}

fn market_time_fields(market_id: u32, symbol: &str) -> Option<(String, String)> {
    market_time_fields_exact(market_id, symbol).or_else(|| {
        if market_id != 2 {
            return None;
        }
        let alias = czce_market_code(symbol)?;
        market_time_fields_exact(market_id, &alias)
    })
}

static MARKET_TIMES: LazyLock<Mutex<HashMap<u32, HashMap<String, (String, String)>>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

fn parse_market_times(market_id: u32) -> HashMap<String, (String, String)> {
    let path = sys_dir()
        .join("MarketIni")
        .join(format!("Market{market_id}.ini"));
    let Ok(text) = read_text(&path) else {
        return HashMap::new();
    };
    let mut map = HashMap::new();
    for raw in text.lines() {
        let line = raw.trim();
        let Some(body) = line.split_once('=').map(|(_, rest)| rest) else {
            continue;
        };
        if !line.starts_with("time") {
            continue;
        }
        let mut parts = body.split(',');
        let Some(listed) = parts.next().map(str::trim) else {
            continue;
        };
        let Some(last_trade) = parts.next().map(str::trim) else {
            continue;
        };
        let Some(code) = parts.next().map(str::trim) else {
            continue;
        };
        if listed.len() == 8
            && listed.chars().all(|ch| ch.is_ascii_digit())
            && last_trade.len() == 8
            && last_trade.chars().all(|ch| ch.is_ascii_digit())
        {
            map.entry(code.to_ascii_lowercase())
                .or_insert_with(|| (listed.to_owned(), last_trade.to_owned()));
        }
    }
    map
}

fn market_time_fields_exact(market_id: u32, symbol: &str) -> Option<(String, String)> {
    let mut cache = MARKET_TIMES.lock().unwrap_or_else(|err| err.into_inner());
    cache
        .entry(market_id)
        .or_insert_with(|| parse_market_times(market_id))
        .get(&symbol.to_ascii_lowercase())
        .cloned()
}

fn listing_date(market_id: u32, symbol: &str) -> Option<String> {
    let (listed, _) = market_time_fields(market_id, symbol)?;
    Some(format!("{}-{}-{}", &listed[0..4], &listed[4..6], &listed[6..8]))
}

/// Last trade day `YYYYMMDD` from `sys/MarketIni/Market{id}.ini` for this exact code.
pub(crate) fn market_last_trade_yyyymmdd(market_id: u32, symbol: &str) -> Option<u32> {
    let (_, last_trade) = market_time_fields(market_id, symbol)?;
    last_trade.parse().ok()
}

fn latest_rollover(market_id: u32, name_id: u32) -> Option<String> {
    let value = parse_json(&sys_dir().join("ChangeMonthEx.json")).ok()?;
    let key = format!("Market{market_id}-Name{name_id}");
    let rows = value.get(&key)?.as_object()?;
    let mut best: Option<(u32, String)> = None;
    for (index, item) in rows {
        let Ok(order) = index.parse::<u32>() else {
            continue;
        };
        let Some(text) = item.as_str() else { continue };
        if best.as_ref().is_none_or(|(current, _)| order >= *current) {
            best = Some((order, text.to_owned()));
        }
    }
    best.map(|(_, text)| text)
}

fn catalog_tab_rows(symbol: &str, wanted: &[&str]) -> Result<Vec<CatalogRow>, CoreError> {
    let record = record_for(symbol)?;
    let Some(class_id) = product_kind(&record) else {
        return Ok(vec![CatalogRow {
            label: "目录".into(),
            value: "本地合约没有品种号，F9 栏目保持空白。".into(),
        }]);
    };
    let tabs = variety_tabs_for(&record, class_id);
    if tabs.is_empty() {
        return Ok(vec![CatalogRow {
            label: "目录".into(),
            value: "F9Variety.Json 没有该品种的本地栏目。".into(),
        }]);
    }
    let mut rows = Vec::new();
    for (tab, cols) in tabs {
        if !wanted.is_empty() && !wanted.iter().any(|name| tab.contains(name)) {
            continue;
        }
        rows.push(CatalogRow {
            label: tab.clone(),
            value: "本地只有栏目名，序列值未落盘。".into(),
        });
        for col in cols {
            rows.push(CatalogRow {
                label: format!("{tab} / {col}"),
                value: blank(),
            });
        }
    }
    if rows.is_empty() {
        rows.push(CatalogRow {
            label: "目录".into(),
            value: "该页在本地 F9 目录中没有对应栏目。".into(),
        });
    }
    Ok(rows)
}

pub fn f10_rows(symbol: &str, tab: &str) -> Result<Vec<CatalogRow>, CoreError> {
    match tab {
        "合约资料" => contract_rows(symbol),
        "基本面" => catalog_tab_rows(symbol, &[]),
        "现货价格" => catalog_tab_rows(symbol, &["现货"]),
        "基差" => catalog_tab_rows(symbol, &["基差", "期现"]),
        "流动性" | "持仓龙虎榜" | "资金流向" | "研报" | "公告" => Ok(vec![CatalogRow {
            label: tab.into(),
            value: "本地没有该页的序列文件，栏目保持空白。".into(),
        }]),
        other => Err(CoreError::invalid("catalog", format!("未知 F10 页 {other}"))),
    }
}

pub fn rows_as_text(rows: &[CatalogRow]) -> Vec<String> {
    rows.iter()
        .map(|row| format!("{}\t{}", row.label, row.value))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rb2701_reads_local_unit_and_margin_when_present() {
        let _guard = code_table::test_guard();
        if code_table::load_catalog().unwrap_or(0) == 0 {
            return;
        }
        let rows = contract_rows("RB2701").unwrap();
        assert!(rows.iter().any(|row| row.label == "最小变动价位" && row.value == "1"));
        assert!(rows.iter().any(|row| row.label == "交易单位" && row.value != "—"));
        assert!(rows.iter().any(|row| row.label == "保证金比例"));
        assert!(rows.iter().any(|row| row.label == "报价单位" && row.value == "元(人民币)/吨"));
        assert!(rows.iter().any(|row| row.label == "品种号" && row.value == "7"));
        assert!(rows.iter().any(|row| row.label == "简称" && row.value == "螺纹2701"));
        assert!(rows.iter().any(|row| row.label == "上市日" && row.value == "2026-01-16"));
        assert_eq!(market_last_trade_yyyymmdd(2, "FG703"), Some(20270312));
        assert_eq!(market_last_trade_yyyymmdd(2, "ZC701"), Some(20270108));
    }
}
