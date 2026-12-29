// SPDX-License-Identifier: GPL-3.0-only
//! Domestic holiday calendar from `sys/holiday.json`.
//!
//! `ISNEARHOLIDAY` asks whether the next weekday after the bar's trading date
//! is listed for that market. Foreign markets are outside this file.

use crate::error::CoreError;
use encoding_rs::GBK;
use serde_json::Value;
use std::collections::{BTreeSet, HashMap};
use std::path::PathBuf;
use std::sync::{LazyLock, Mutex};

#[derive(Default)]
struct Calendar {
    loaded: bool,
    source: String,
    by_market: HashMap<u32, BTreeSet<u32>>,
    years: BTreeSet<i32>,
}

static CALENDAR: LazyLock<Mutex<Calendar>> = LazyLock::new(|| Mutex::new(Calendar::default()));

fn lock() -> std::sync::MutexGuard<'static, Calendar> {
    CALENDAR.lock().unwrap_or_else(|err| err.into_inner())
}

fn catalog_path() -> PathBuf {
    if let Ok(path) = std::env::var(crate::local_values::ENV_HOLIDAY_JSON) {
        return PathBuf::from(path);
    }
    PathBuf::from(crate::local_values::path_sys_holiday_json())
}

fn yyyymmdd(year: i32, month: u32, day: u32) -> u32 {
    (year as u32) * 10_000 + month * 100 + day
}

fn parse_holiday_token(text: &str) -> Option<u32> {
    let digits: String = text.chars().take_while(|ch| ch.is_ascii_digit()).collect();
    if digits.len() != 8 {
        return None;
    }
    digits.parse().ok()
}

fn parse_calendar(text: &str) -> Result<Calendar, CoreError> {
    let value: Value = serde_json::from_str(text)
        .map_err(|err| CoreError::invalid("holiday", format!("holiday.json 无法解析：{err}")))?;
    let rows = value
        .get("marketholidays")
        .and_then(Value::as_array)
        .ok_or_else(|| CoreError::invalid("holiday", "holiday.json 缺少 marketholidays"))?;
    let mut by_market: HashMap<u32, BTreeSet<u32>> = HashMap::new();
    let mut years = BTreeSet::new();
    for row in rows {
        let markets = row
            .get("markets")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        let holidays = row
            .get("holidays")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        let mut dates = BTreeSet::new();
        for item in holidays {
            let Some(text) = item.as_str() else { continue };
            let Some(date) = parse_holiday_token(text) else { continue };
            years.insert((date / 10_000) as i32);
            dates.insert(date);
        }
        for market in markets {
            let Some(id) = market.as_u64() else { continue };
            by_market.entry(id as u32).or_default().extend(dates.iter().copied());
        }
    }
    Ok(Calendar {
        loaded: true,
        source: catalog_path().display().to_string(),
        by_market,
        years,
    })
}

pub fn load_calendar() -> Result<usize, CoreError> {
    let mut calendar = lock();
    if calendar.loaded {
        return Ok(calendar.by_market.len());
    }
    let path = catalog_path();
    let bytes = std::fs::read(&path).map_err(|err| {
        CoreError::not_connected("holiday", format!("读不到假日表 {}：{err}", path.display()))
    })?;
    let text = if let Ok(utf8) = std::str::from_utf8(&bytes) {
        utf8.to_owned()
    } else {
        let (gbk, _, _) = GBK.decode(&bytes);
        gbk.into_owned()
    };
    *calendar = parse_calendar(&text)?;
    calendar.source = path.display().to_string();
    Ok(calendar.by_market.len())
}

pub fn covers_market(market_id: u32) -> bool {
    lock().by_market.contains_key(&market_id)
}

pub fn covers_year(year: i32) -> bool {
    lock().years.contains(&year)
}

pub fn is_holiday(market_id: u32, year: i32, month: u32, day: u32) -> bool {
    lock()
        .by_market
        .get(&market_id)
        .is_some_and(|dates| dates.contains(&yyyymmdd(year, month, day)))
}

/// Next calendar weekday after `days` (Sunday = 0 epoch day count).
pub fn next_weekday_days(days: i64) -> i64 {
    let mut next = days + 1;
    loop {
        let weekday = (next + 4).rem_euclid(7);
        if weekday != 0 && weekday != 6 {
            return next;
        }
        next += 1;
    }
}

fn civil_from_days(days: i64) -> (i32, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let month = (if mp < 10 { mp + 3 } else { mp - 9 }) as u32;
    let year = (y + i64::from(month <= 2)) as i32;
    (year, month, day)
}

fn trading_day(time_unix: i64) -> i64 {
    let local = time_unix + 8 * 3600;
    let hour = local.rem_euclid(86_400) / 3600;
    let mut days = local.div_euclid(86_400);
    if hour >= 21 {
        days += 1;
    }
    while matches!((days + 4).rem_euclid(7), 0 | 6) {
        days += 1;
    }
    days
}

pub fn previous_trading_date(market_id: u32, date: &str) -> Option<String> {
    let mut parts = date.trim().split('-').map(str::parse::<i64>);
    let (year, month, day) = (parts.next()?.ok()?, parts.next()?.ok()?, parts.next()?.ok()?);
    if parts.next().is_some() || !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    let _ = load_calendar();
    let shifted = if month <= 2 { year - 1 } else { year };
    let era = shifted.div_euclid(400);
    let yoe = shifted.rem_euclid(400);
    let doy = (153 * (if month > 2 { month - 3 } else { month + 9 }) + 2) / 5 + day - 1;
    let mut days = era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719_468;
    for _ in 0..31 {
        days -= 1;
        let (y, m, d) = civil_from_days(days);
        if !matches!((days + 4).rem_euclid(7), 0 | 6) && !is_holiday(market_id, y, m, d) {
            return Some(format!("{y:04}-{m:02}-{d:02}"));
        }
    }
    None
}

/// 1 when the next weekday after the bar trading date is a listed holiday.
pub fn near_holiday_flags(times: &[i64], market_id: u32) -> Result<Vec<Option<f64>>, CoreError> {
    load_calendar()?;
    if !covers_market(market_id) {
        return Err(CoreError::invalid(
            "formula",
            "ISNEARHOLIDAY 不支持该市场，保持拒绝",
        ));
    }
    let mut out = Vec::with_capacity(times.len());
    for time in times {
        let next = next_weekday_days(trading_day(*time));
        let (year, month, day) = civil_from_days(next);
        if !covers_year(year) {
            return Err(CoreError::invalid(
                "formula",
                format!("假日表没有 {year} 年，ISNEARHOLIDAY 保持拒绝"),
            ));
        }
        out.push(Some(if is_holiday(market_id, year, month, day) {
            1.0
        } else {
            0.0
        }));
    }
    Ok(out)
}

#[allow(dead_code)]
pub fn catalog_status() -> String {
    let calendar = lock();
    if !calendar.loaded {
        return "假日表尚未载入".into();
    }
    format!(
        "已载入 {} 个市场的假日，来源 {}",
        calendar.by_market.len(),
        calendar.source
    )
}

#[cfg(test)]
pub fn reset_for_tests() {
    *lock() = Calendar::default();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn local_holiday_json_marks_2024_spring_festival() {
        reset_for_tests();
        let path = PathBuf::from(crate::local_values::path_sys_holiday_json());
        if !path.is_file() {
            return;
        }
        load_calendar().unwrap();
        assert!(covers_market(5));
        assert!(is_holiday(5, 2024, 2, 9));
        assert!(!is_holiday(5, 2024, 2, 8));
        assert!(!covers_market(9));
    }

    #[test]
    fn next_weekday_skips_the_weekend() {
        // 1970-01-02 is Friday. Unix day 1.
        assert_eq!(next_weekday_days(1), 4);
    }
}
