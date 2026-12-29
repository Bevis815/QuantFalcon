// SPDX-License-Identifier: GPL-3.0-only

use crate::error::CoreError;
use encoding_rs::GBK;
use serde_json::Value;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{LazyLock, Mutex};

const DAY_SECONDS: i64 = 86_400;
const BEIJING_OFFSET: i64 = 8 * 3600;
pub const SAME_SESSION_LIMIT: i64 = 0x69780;

#[derive(Debug, Clone)]
struct SessionRecord {
    end_unix: Option<i64>,
    t1: bool,
    close_seconds: u32,
    /// First session start, seconds from Beijing midnight. Flag 0 rolls one minute earlier.
    first_start: u32,
}

#[derive(Debug, Clone)]
struct ContractCalendar {
    current: SessionRecord,
    history: Vec<SessionRecord>,
}

#[derive(Default)]
struct Calendar {
    loaded: bool,
    markets: HashMap<u8, MarketCalendar>,
}

#[derive(Default)]
struct MarketCalendar {
    common: Option<ContractCalendar>,
    contracts: HashMap<u16, ContractCalendar>,
}

static CALENDAR: LazyLock<Mutex<Calendar>> = LazyLock::new(|| Mutex::new(Calendar::default()));

fn lock() -> std::sync::MutexGuard<'static, Calendar> {
    CALENDAR.lock().unwrap_or_else(|error| error.into_inner())
}

fn catalog_path() -> PathBuf {
    if let Ok(path) = std::env::var(crate::local_values::ENV_FSZS_JSON) {
        return PathBuf::from(path);
    }
    PathBuf::from(crate::local_values::path_sys_fszs_json())
}

pub fn load_calendar() -> Result<usize, CoreError> {
    let mut calendar = lock();
    if calendar.loaded {
        return Ok(calendar.markets.len());
    }
    let path = catalog_path();
    let bytes = std::fs::read(&path).map_err(|err| {
        CoreError::not_connected("fszs", format!("读不到交易时段表 {}：{err}", path.display()))
    })?;
    let text = if let Ok(utf8) = std::str::from_utf8(&bytes) {
        utf8.to_owned()
    } else {
        let (gbk, _, _) = GBK.decode(&bytes);
        gbk.into_owned()
    };
    *calendar = parse_calendar(&text)?;
    Ok(calendar.markets.len())
}

fn parse_calendar(text: &str) -> Result<Calendar, CoreError> {
    let stripped = strip_line_comments(text);
    let value: Value = serde_json::from_str(&stripped)
        .map_err(|err| CoreError::invalid("fszs", format!("fszs.json 无法解析：{err}")))?;
    let rows = value
        .get("Markets")
        .and_then(Value::as_array)
        .ok_or_else(|| CoreError::invalid("fszs", "fszs.json 缺少 Markets"))?;
    let mut markets = HashMap::new();
    for row in rows {
        let Some(market_id) = row.get("MarketID").and_then(Value::as_u64) else {
            continue;
        };
        if market_id > u64::from(u8::MAX) {
            continue;
        }
        let mut market = MarketCalendar::default();
        if let Some(common) = row.get("Common") {
            market.common = parse_group(common, false);
        }
        for key in ["Special", "SpecialCode"] {
            let Some(groups) = row.get(key).and_then(Value::as_array) else {
                continue;
            };
            for group in groups {
                let Some(parsed) = parse_group(group, group_t1(group)) else {
                    continue;
                };
                for name_id in group_name_ids(group) {
                    market.contracts.insert(name_id, parsed.clone());
                }
            }
        }
        markets.insert(market_id as u8, market);
    }
    Ok(Calendar {
        loaded: true,
        markets,
    })
}

fn group_t1(group: &Value) -> bool {
    group.get("T+1").and_then(Value::as_i64) == Some(1)
}

fn group_name_ids(group: &Value) -> Vec<u16> {
    let Some(object) = group.as_object() else {
        return Vec::new();
    };
    let mut ids = Vec::new();
    for (key, value) in object {
        if !key.starts_with("NameID") {
            continue;
        }
        if let Some(name_id) = value.as_u64() {
            if name_id <= u64::from(u16::MAX) {
                ids.push(name_id as u16);
            }
        }
    }
    ids
}

fn parse_group(group: &Value, group_t1: bool) -> Option<ContractCalendar> {
    let current_value = group.get("Current").unwrap_or(group);
    let current = parse_record(current_value, group_t1 || group_t1_flag(current_value), None)?;
    let mut history = Vec::new();
    if let Some(rows) = group.get("History").and_then(Value::as_array) {
        for row in rows {
            let end = row
                .get("EndDate")
                .and_then(Value::as_str)
                .and_then(parse_end_unix);
            if let Some(record) = parse_record(row, group_t1 || group_t1_flag(row), end) {
                history.push(record);
            }
        }
    }
    history.sort_by_key(|record| record.end_unix.unwrap_or(i64::MAX));
    Some(ContractCalendar { current, history })
}

fn group_t1_flag(value: &Value) -> bool {
    value.get("T+1").and_then(Value::as_i64) == Some(1)
}

fn parse_record(value: &Value, t1: bool, end_unix: Option<i64>) -> Option<SessionRecord> {
    let count = value.get("PeriodNum").and_then(Value::as_u64).unwrap_or(0) as usize;
    if count == 0 {
        return None;
    }
    let mut day_ends = Vec::new();
    let mut first_start = None;
    for index in 0..count {
        let key = format!("Period{index:02}");
        let text = value.get(&key).and_then(Value::as_str)?;
        let (start, end) = parse_period(text)?;
        if first_start.is_none() {
            first_start = Some(start);
        }
        if end >= start {
            day_ends.push(end);
        }
    }
    let close_seconds = *day_ends.last()?;
    Some(SessionRecord {
        end_unix,
        t1,
        close_seconds,
        first_start: first_start?,
    })
}

fn parse_period(text: &str) -> Option<(u32, u32)> {
    let (start, end) = text.split_once('-')?;
    Some((parse_clock(start)?, parse_clock(end)?))
}

fn parse_clock(text: &str) -> Option<u32> {
    let (hour, minute) = text.split_once(':')?;
    let hour: u32 = hour.parse().ok()?;
    let minute: u32 = minute.parse().ok()?;
    Some(hour * 3600 + minute * 60)
}

fn parse_end_unix(text: &str) -> Option<i64> {
    let (day, clock) = text.split_once('-')?;
    let mut parts = day.split('/');
    let year: i32 = parts.next()?.parse().ok()?;
    let month: u32 = parts.next()?.parse().ok()?;
    let day_n: u32 = parts.next()?.parse().ok()?;
    let mut clock_parts = clock.split(':');
    let hour: i64 = clock_parts.next()?.parse().ok()?;
    let minute: i64 = clock_parts.next()?.parse().ok()?;
    let second: i64 = clock_parts.next().unwrap_or("0").parse().ok()?;
    let days = days_from_civil(year, month, day_n)?;
    Some(days * DAY_SECONDS + hour * 3600 + minute * 60 + second - BEIJING_OFFSET)
}

fn strip_line_comments(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    let mut in_string = false;
    while let Some(ch) = chars.next() {
        if in_string {
            out.push(ch);
            if ch == '\\' {
                if let Some(next) = chars.next() {
                    out.push(next);
                }
                continue;
            }
            if ch == '"' {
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

fn lookup_contract(market: u8, contract: u16) -> Option<ContractCalendar> {
    let calendar = lock();
    let market = calendar.markets.get(&market)?;
    market
        .contracts
        .get(&contract)
        .cloned()
        .or_else(|| market.common.clone())
}

fn record_at(calendar: &ContractCalendar, time_unix: i64) -> &SessionRecord {
    for record in &calendar.history {
        if record.end_unix.is_some_and(|end| time_unix < end) {
            return record;
        }
    }
    &calendar.current
}

/// Maps a quote or bar timestamp to the HQTime trading date.
pub fn trade_date(market: u8, contract: u16, time_unix: i64) -> Option<(i32, u32, u32)> {
    if time_unix <= 0 {
        return None;
    }
    load_calendar().ok()?;
    let calendar = lookup_contract(market, contract)?;
    let record = record_at(&calendar, time_unix);
    let local = time_unix + BEIJING_OFFSET;
    let mut days = local.div_euclid(DAY_SECONDS);
    let seconds = local.rem_euclid(DAY_SECONDS) as u32;
    if record.t1 {
        if seconds > record.close_seconds {
            days += 1;
        }
        while is_weekend(days) {
            days += 1;
        }
    }
    Some(civil_from_days(days))
}

pub fn flag0_date(market: u8, contract: u16, time_unix: i64) -> Option<(i32, u32, u32)> {
    if time_unix <= 0 {
        return None;
    }
    load_calendar().ok()?;
    let calendar = lookup_contract(market, contract)?;
    let record = record_at(&calendar, time_unix);
    let local = time_unix + BEIJING_OFFSET;
    let mut days = local.div_euclid(DAY_SECONDS);
    let seconds = local.rem_euclid(DAY_SECONDS) as u32;
    if record.t1 && record.first_start > record.close_seconds {
        let rollover = record.first_start.saturating_sub(60);
        if seconds >= rollover {
            days += 1;
        }
        while is_weekend(days) {
            days += 1;
        }
    }
    Some(civil_from_days(days))
}

fn date_serial(date: (i32, u32, u32)) -> Option<i32> {
    crate::session_time::rata_die(date.0, date.1, date.2)
}

pub fn same_week_session(
    market: u8,
    contract: u16,
    last_time: i64,
    quote_time: i64,
) -> Option<bool> {
    if last_time <= 0 || quote_time <= 0 {
        return Some(false);
    }
    if last_time == quote_time {
        return Some(true);
    }
    let last = date_serial(flag0_date(market, contract, last_time)?)?;
    let quote = date_serial(flag0_date(market, contract, quote_time)?)?;
    let last_week = last - (crate::session_time::get_day_of_week(last) - 1);
    let quote_week = quote - (crate::session_time::get_day_of_week(quote) - 1);
    Some(last_week == quote_week)
}

pub fn same_month_session(
    market: u8,
    contract: u16,
    last_time: i64,
    quote_time: i64,
) -> Option<bool> {
    if last_time <= 0 || quote_time <= 0 {
        return Some(false);
    }
    if last_time == quote_time {
        return Some(true);
    }
    let last = flag0_date(market, contract, last_time)?;
    let quote = flag0_date(market, contract, quote_time)?;
    Some(last.0 == quote.0 && last.1 == quote.1)
}

pub fn minute_bucket_seconds(period_code: u16) -> Option<i64> {
    match period_code {
        1 => Some(0x3c),
        2 => Some(300),
        3 => Some(900),
        0x0e => Some(0xb4),
        _ => None,
    }
}

pub fn same_minute_bucket(last_time: i64, quote_time: i64, period_code: u16) -> Option<bool> {
    let bucket = minute_bucket_seconds(period_code)?;
    if last_time <= 0 || quote_time <= 0 {
        return Some(false);
    }
    if last_time == quote_time {
        return Some(true);
    }
    Some((last_time + 0x7080).div_euclid(bucket) == (quote_time + 0x7080).div_euclid(bucket))
}

pub fn same_minute_slot_bucket(
    market: u8,
    contract: u16,
    slot_time: i64,
    quote_time: i64,
    period_code: u16,
) -> Option<bool> {
    if !same_day_session(market, contract, slot_time, quote_time)? {
        return Some(false);
    }
    same_minute_bucket(slot_time, quote_time, period_code)
}

pub fn same_day_session(
    market: u8,
    contract: u16,
    last_time: i64,
    quote_time: i64,
) -> Option<bool> {
    if last_time <= 0 || quote_time <= 0 {
        return Some(false);
    }
    if last_time == quote_time {
        return Some(true);
    }
    if (quote_time - last_time).abs() >= SAME_SESSION_LIMIT {
        return Some(false);
    }
    let last_date = trade_date(market, contract, last_time)?;
    let quote_date = trade_date(market, contract, quote_time)?;
    Some(last_date == quote_date)
}

fn is_weekend(days: i64) -> bool {
    let weekday = (days + 4).rem_euclid(7);
    weekday == 0 || weekday == 6
}

fn civil_from_days(days: i64) -> (i32, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = mp + if mp < 10 { 3 } else { -9 };
    let year = y + if month <= 2 { 1 } else { 0 };
    (year as i32, month as u32, day as u32)
}

fn days_from_civil(year: i32, month: u32, day: u32) -> Option<i64> {
    if !(1..=9999).contains(&year) || !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    let year = i64::from(year) - i64::from(month <= 2);
    let era = year.div_euclid(400);
    let yoe = year.rem_euclid(400);
    let month = i64::from(month);
    let doy = (153 * (month + if month > 2 { -3 } else { 9 }) + 2) / 5 + i64::from(day) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    Some(era * 146_097 + doe - 719_468)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unix(text: &str) -> i64 {
        let (day, clock) = text.split_once(' ').unwrap();
        let mut date = day.split('-');
        let year: i32 = date.next().unwrap().parse().unwrap();
        let month: u32 = date.next().unwrap().parse().unwrap();
        let day_n: u32 = date.next().unwrap().parse().unwrap();
        let mut time = clock.split(':');
        let hour: i64 = time.next().unwrap().parse().unwrap();
        let minute: i64 = time.next().unwrap().parse().unwrap();
        let second: i64 = time.next().unwrap().parse().unwrap();
        days_from_civil(year, month, day_n).unwrap() * DAY_SECONDS + hour * 3600 + minute * 60
            + second
            - BEIJING_OFFSET
    }

    fn expect(market: u8, contract: u16, text: &str, date: (i32, u32, u32)) {
        if load_calendar().is_err() {
            return;
        }
        assert_eq!(trade_date(market, contract, unix(text)), Some(date), "{text}");
    }

    #[test]
    fn j2701_trade_dates_match_hqtime_samples() {
        expect(3, 58201, "2026-12-23 15:00:00", (2026, 12, 23));
        expect(3, 58201, "2026-12-23 20:59:00", (2026, 12, 24));
        expect(3, 58201, "2026-12-24 15:00:00", (2026, 12, 24));
        expect(3, 58201, "2026-12-24 15:01:00", (2026, 12, 25));
        expect(3, 58201, "2026-12-25 21:00:00", (2026, 12, 28));
        expect(3, 58201, "2026-02-13 15:01:00", (2026, 2, 16));
        expect(3, 58201, "2015-01-06 02:00:00", (2015, 1, 6));
        expect(3, 58201, "2014-12-26 16:00:00", (2014, 12, 29));
        expect(3, 1, "2026-12-24 15:01:00", (2026, 12, 24));
        expect(0, 1, "2026-12-26 10:00:00", (2026, 12, 26));
    }

    #[test]
    fn j2701_day_session_follows_mapped_trade_date() {
        if load_calendar().is_err() {
            return;
        }
        assert_eq!(
            same_day_session(
                3,
                58201,
                unix("2026-12-24 11:29:41"),
                unix("2026-12-24 14:00:00")
            ),
            Some(true)
        );
        assert_eq!(
            same_day_session(
                3,
                58201,
                unix("2026-12-24 15:00:00"),
                unix("2026-12-24 21:30:00")
            ),
            Some(false)
        );
        assert_eq!(
            same_day_session(
                3,
                58201,
                unix("2026-12-23 21:30:00"),
                unix("2026-12-24 09:30:00")
            ),
            Some(true)
        );
    }

    #[test]
    fn j2701_flag0_rolls_one_minute_before_the_night_open() {
        if load_calendar().is_err() {
            return;
        }
        assert_eq!(
            flag0_date(3, 58201, unix("2026-12-24 15:01:00")),
            Some((2026, 12, 24))
        );
        assert_eq!(
            flag0_date(3, 58201, unix("2026-12-24 20:58:00")),
            Some((2026, 12, 24))
        );
        assert_eq!(
            flag0_date(3, 58201, unix("2026-12-24 20:59:00")),
            Some((2026, 12, 25))
        );
        assert_eq!(
            flag0_date(3, 58201, unix("2026-12-25 20:59:00")),
            Some((2026, 12, 28))
        );
        assert_eq!(
            same_week_session(
                3,
                58201,
                unix("2026-12-24 14:00:00"),
                unix("2026-12-25 14:00:00")
            ),
            Some(true)
        );
        assert_eq!(
            same_week_session(
                3,
                58201,
                unix("2026-12-25 14:00:00"),
                unix("2026-12-25 21:00:00")
            ),
            Some(false)
        );
        assert_eq!(
            same_month_session(
                3,
                58201,
                unix("2026-12-24 14:00:00"),
                unix("2026-12-31 14:00:00")
            ),
            Some(true)
        );
    }

    #[test]
    fn minute_buckets_follow_hqtime_wall_clock() {
        assert_eq!(
            same_minute_bucket(unix("2026-12-24 14:52:10"), unix("2026-12-24 14:52:52"), 1),
            Some(true)
        );
        assert_eq!(
            same_minute_bucket(unix("2026-12-24 14:52:52"), unix("2026-12-24 14:53:00"), 1),
            Some(false)
        );
        assert_eq!(
            same_minute_bucket(unix("2026-12-24 14:50:00"), unix("2026-12-24 14:54:59"), 2),
            Some(true)
        );
        assert_eq!(
            same_minute_bucket(unix("2026-12-24 14:54:59"), unix("2026-12-24 14:55:00"), 2),
            Some(false)
        );
        assert_eq!(
            same_minute_bucket(unix("2026-12-24 10:15:00"), unix("2026-12-24 10:20:00"), 1),
            Some(false)
        );
    }
}
