// SPDX-License-Identifier: GPL-3.0-only
//! Local last-trade dates.
//!
//! Futures dates come from `Data\<market>\lastdate.json` (`NameID_<id>.date`)
//! and fall back to `lastdate.ini` (`dateN=nameid,YYYYMMDD,...`).
//! Option dates come from `pb_OptionRule.LastTradeDate` already decoded onto
//! the CodeTable row. Disk dates are returned as stored, including rolled
//! contracts whose files have not been refreshed.

use crate::code_table::{self, CodeRecord};
use crate::error::CoreError;
use encoding_rs::GBK;
use serde_json::Value;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{LazyLock, Mutex};

#[derive(Default)]
struct Cache {
    by_market: HashMap<u32, HashMap<u32, u32>>,
}

static CACHE: LazyLock<Mutex<Cache>> = LazyLock::new(|| Mutex::new(Cache::default()));

fn data_root() -> PathBuf {
    if let Ok(dir) = std::env::var(crate::local_values::ENV_DATA_DIR) {
        return PathBuf::from(dir);
    }
    PathBuf::from(crate::local_values::path_data())
}

fn lastdate_folder(market_id: u32) -> Option<&'static str> {
    match market_id {
        2 => Some("CZCE"),
        3 => Some("DCE"),
        4 => Some("SHFE"),
        5 => Some("SHME"),
        7 => Some("CBOT"),
        9 => Some("NYME-R"),
        13 => Some("HKEX"),
        20 => Some("GFEX"),
        27 => Some("上海黄金"),
        30 => Some("INE"),
        43 => Some("CBOE"),
        46 => Some("SGX期指"),
        47 => Some("CFFEX"),
        53 => Some("马来西亚R"),
        56 | 57 => Some("COMEX-HM"),
        19 | 22 => Some("JPX"),
        _ => None,
    }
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

fn parse_json(text: &str) -> HashMap<u32, u32> {
    let mut out = HashMap::new();
    let Ok(Value::Object(map)) = serde_json::from_str::<Value>(text) else {
        return out;
    };
    for (key, value) in map {
        let Some(id) = key.strip_prefix("NameID_").and_then(|part| part.parse().ok()) else {
            continue;
        };
        let date = value
            .get("date")
            .and_then(Value::as_str)
            .and_then(|text| text.parse().ok());
        if let Some(date) = date {
            out.insert(id, date);
        }
    }
    out
}

fn parse_ini(text: &str) -> HashMap<u32, u32> {
    let mut out = HashMap::new();
    for line in text.lines() {
        let line = line.trim();
        let Some((_, rest)) = line.split_once('=') else {
            continue;
        };
        let mut parts = rest.split(',');
        let Some(id) = parts.next().and_then(|part| part.trim().parse().ok()) else {
            continue;
        };
        let Some(date) = parts.next().and_then(|part| part.trim().parse().ok()) else {
            continue;
        };
        out.insert(id, date);
    }
    out
}

fn load_market(market_id: u32) -> HashMap<u32, u32> {
    let Some(folder) = lastdate_folder(market_id) else {
        return HashMap::new();
    };
    let dir = data_root().join(folder);
    let json_path = dir.join("lastdate.json");
    if json_path.is_file() {
        if let Ok(bytes) = std::fs::read(&json_path) {
            let parsed = parse_json(&decode(&bytes));
            if !parsed.is_empty() {
                return parsed;
            }
        }
    }
    let ini_path = dir.join("lastdate.ini");
    if ini_path.is_file() {
        if let Ok(bytes) = std::fs::read(&ini_path) {
            return parse_ini(&decode(&bytes));
        }
    }
    HashMap::new()
}

fn market_dates(market_id: u32) -> HashMap<u32, u32> {
    let mut cache = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(found) = cache.by_market.get(&market_id) {
        return found.clone();
    }
    let loaded = load_market(market_id);
    cache.by_market.insert(market_id, loaded.clone());
    loaded
}

/// Last trade day `YYYYMMDD` for one catalog row.
pub fn last_trade_yyyymmdd(record: &CodeRecord) -> Option<u32> {
    if let Some(date) = record.last_trade_date {
        return Some(date);
    }
    let name_id = record.name_id?;
    market_dates(record.market_id).get(&name_id).copied()
}

pub fn yymmdd(yyyymmdd: u32) -> f64 {
    f64::from(yyyymmdd % 100_0000)
}

pub fn ymd_parts(yyyymmdd: u32) -> Option<(i32, u32, u32)> {
    let year = (yyyymmdd / 10_000) as i32;
    let month = (yyyymmdd / 100) % 100;
    let day = yyyymmdd % 100;
    if year < 1970 || !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    Some((year, month, day))
}

/// Civil day count compatible with formula `trading_days` (Unix day 0 = 1970-01-01).
pub fn days_from_ymd(year: i32, month: u32, day: u32) -> Option<i64> {
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    let mut days = 0i64;
    for y in 1970..year {
        days += if leap(y) { 366 } else { 365 };
    }
    let md = [0, 31, 59, 90, 120, 151, 181, 212, 243, 273, 304, 334];
    days += md[(month - 1) as usize] as i64 + i64::from(day) - 1;
    if month > 2 && leap(year) {
        days += 1;
    }
    Some(days)
}

fn leap(year: i32) -> bool {
    year % 4 == 0 && (year % 100 != 0 || year % 400 == 0)
}

pub fn resolve_record(code: &str, current_symbol: &str) -> Result<CodeRecord, CoreError> {
    let _ = code_table::load_catalog();
    let trimmed = code.trim().trim_matches('\'').trim_matches('"');
    if trimmed.is_empty() {
        return code_table::lookup(current_symbol).ok_or_else(|| {
            CoreError::invalid("formula", "当前合约不在本地 CodeTable 中")
        });
    }
    code_table::lookup_code(trimmed).ok_or_else(|| {
        CoreError::invalid("formula", format!("本地合约表没有 {trimmed}"))
    })
}

#[cfg(test)]
pub fn reset_for_tests() {
    CACHE
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .by_market
        .clear();
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn local_shme_lastdate_reads_nameid_when_present() {
        reset_for_tests();
        let path = PathBuf::from(crate::local_values::path_data_shme_lastdate_json());
        let path = Path::new(&path);
        if !path.is_file() {
            return;
        }
        let record = CodeRecord {
            symbol: "CU2701".into(),
            market_id: 5,
            name_id: Some(37849),
            ..CodeRecord::default()
        };
        let date = last_trade_yyyymmdd(&record);
        assert_eq!(date, Some(20260115));
        assert_eq!(yymmdd(20260115), 260115.0);
    }
}
