// SPDX-License-Identifier: GPL-3.0-only

#![allow(dead_code)]

use crate::error::CoreError;

/// One decoded session window. Times are comparable seconds, not QuantFalcon `CTime4`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SessionPeriod {
    pub start: i64,
    pub end: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DayKind {
    /// `IsKuaDay` is false when the byte equals 1.
    SameDay,
    /// `IsT1Type` is true when the byte equals 2.
    T1,
    /// Any other byte. Meaning UNKNOWN.
    Other(u8),
}

impl DayKind {
    pub fn from_flag(flag: u8) -> Self {
        match flag {
            1 => Self::SameDay,
            2 => Self::T1,
            other => Self::Other(other),
        }
    }

    pub fn is_kua_day(self) -> bool {
        !matches!(self, Self::SameDay)
    }

    pub fn is_t1(self) -> bool {
        matches!(self, Self::T1)
    }
}

/// Returns whether `time` falls in any period, using the HQTime comparison rule.
pub fn is_in_trade_time(periods: &[SessionPeriod], time: i64) -> Result<bool, CoreError> {
    if periods.is_empty() {
        return Ok(false);
    }
    for (index, period) in periods.iter().enumerate() {
        if period.end < period.start {
            return Err(CoreError::invalid(
                "hqtime",
                "session end is before session start",
            ));
        }
        let last = index + 1 == periods.len();
        let after_start = period.start <= time;
        let before_end = if last {
            time <= period.end
        } else {
            time < period.end
        };
        if after_start && before_end {
            return Ok(true);
        }
    }
    Ok(false)
}

pub fn rata_die(year: i32, month: u32, day: u32) -> Option<i32> {
    if !(1..=9999).contains(&year) || !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    let year_index = year - 1;
    let leaps = year_index / 4 - year_index / 100 + year_index / 400;
    let month_days = [0, 31, 59, 90, 120, 151, 181, 212, 243, 273, 304, 334];
    let mut serial = year * 365 - 365 + leaps + month_days[(month - 1) as usize] as i32 + day as i32;
    if month > 2 && is_leap(year) {
        serial += 1;
    }
    Some(serial.clamp(1, 0x37b9db))
}

fn is_leap(year: i32) -> bool {
    year % 4 == 0 && (year % 100 != 0 || year % 400 == 0)
}

/// `TransferTime2Date`. `bias_minutes` is `TIME_ZONE_INFORMATION.Bias`.
pub fn transfer_time2_date(seconds: i32, bias_minutes: i32) -> i32 {
    (seconds - bias_minutes * 60) / 86_400 + 719_163
}

pub fn china_bias_minutes() -> i32 {
    -480
}

pub fn clamp_serial(serial: i32) -> i32 {
    if serial == 0 {
        0
    } else if serial < 1 {
        1
    } else {
        serial.min(0x37b9db)
    }
}

pub fn transfer_date2_time(serial: i32, bias_minutes: i32) -> i32 {
    (serial - 719_163) * 86_400 + bias_minutes * 60
}

/// `CutTime2Date`: `time - (time - Bias*60) % 86400`.
pub fn cut_time2_date(seconds: i32, bias_minutes: i32) -> i32 {
    seconds - (seconds - bias_minutes * 60).rem_euclid(86_400)
}

pub fn is_leap_year(year: i32) -> bool {
    is_leap(year)
}

pub fn civil_from_serial(serial: i32) -> Option<(i32, u32, u32)> {
    let serial = clamp_serial(serial);
    if serial <= 0 {
        return None;
    }
    // Invert the same Rata Die used by `rata_die`.
    let mut remaining = serial;
    let mut year = 1;
    loop {
        let year_days = if is_leap(year) { 366 } else { 365 };
        if remaining <= year_days {
            break;
        }
        remaining -= year_days;
        year += 1;
        if year > 9999 {
            return None;
        }
    }
    let month_days = [
        31,
        if is_leap(year) { 29 } else { 28 },
        31,
        30,
        31,
        30,
        31,
        31,
        30,
        31,
        30,
        31,
    ];
    let mut month = 1u32;
    for days in month_days {
        if remaining <= days {
            return Some((year, month, remaining as u32));
        }
        remaining -= days;
        month += 1;
    }
    None
}

pub fn get_year(serial: i32) -> Option<i32> {
    civil_from_serial(serial).map(|parts| parts.0)
}

pub fn get_month(serial: i32) -> Option<u32> {
    civil_from_serial(serial).map(|parts| parts.1)
}

pub fn get_day(serial: i32) -> Option<u32> {
    civil_from_serial(serial).map(|parts| parts.2)
}

/// `GetDayOfWeek`: `serial % 7 + 1`.
pub fn get_day_of_week(serial: i32) -> i32 {
    serial % 7 + 1
}

pub fn is_in_trade_time_param2(
    periods: &[SessionPeriod],
    time: i64,
    first_start: i64,
    last_index: usize,
    last_start: i64,
    rewrite_last: bool,
) -> Result<bool, CoreError> {
    if periods.is_empty() {
        return Ok(false);
    }
    let mut rewritten = periods.to_vec();
    rewritten[0].start = first_start;
    if rewrite_last && last_index < rewritten.len() {
        rewritten[last_index].start = last_start;
    }
    is_in_trade_time(&rewritten, time)
}

pub fn trade_time_rule() -> &'static str {
    "HQTime IsInTradeTime：非最后一段为 start<=t<end，最后一段为 start<=t<=end。日期按 TransferTime2Date 与 CHQDate 的日序号换算。本机 TimeOrder.dat 为空，各品种时段表仍不填入推测开收盘时间。"
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn last_period_includes_the_end_and_earlier_periods_exclude_it() {
        let periods = [
            SessionPeriod {
                start: 100,
                end: 200,
            },
            SessionPeriod {
                start: 300,
                end: 400,
            },
        ];
        assert!(is_in_trade_time(&periods, 100).unwrap());
        assert!(!is_in_trade_time(&periods, 200).unwrap());
        assert!(is_in_trade_time(&periods, 199).unwrap());
        assert!(is_in_trade_time(&periods, 400).unwrap());
        assert!(!is_in_trade_time(&periods, 401).unwrap());
        assert!(!is_in_trade_time(&periods, 250).unwrap());
    }

    #[test]
    fn day_kind_flags_match_exported_predicates() {
        assert!(!DayKind::from_flag(1).is_kua_day());
        assert!(DayKind::from_flag(0).is_kua_day());
        assert!(DayKind::from_flag(2).is_t1());
        assert!(!DayKind::from_flag(1).is_t1());
    }

    #[test]
    fn rata_die_and_transfer_match_1970_01_01() {
        assert_eq!(rata_die(1970, 1, 1), Some(719_163));
        assert_eq!(rata_die(1970, 1, 2), Some(719_164));
        assert_eq!(transfer_time2_date(0, china_bias_minutes()), 719_163);
        assert_eq!(transfer_time2_date(86_400, china_bias_minutes()), 719_164);
        let serial = rata_die(1970, 1, 1).unwrap();
        assert_eq!(civil_from_serial(serial), Some((1970, 1, 1)));
        assert_eq!(get_day_of_week(serial), serial % 7 + 1);
        assert_eq!(
            transfer_time2_date(transfer_date2_time(serial, china_bias_minutes()), china_bias_minutes()),
            serial
        );
        assert_eq!(cut_time2_date(3_600, china_bias_minutes()), -28_800);
        assert_eq!(clamp_serial(0), 0);
        assert_eq!(clamp_serial(-3), 1);
    }

    #[test]
    fn param2_rewrites_first_and_marked_last_starts() {
        let periods = [
            SessionPeriod {
                start: 100,
                end: 200,
            },
            SessionPeriod {
                start: 300,
                end: 400,
            },
        ];
        assert!(!is_in_trade_time(&periods, 90).unwrap());
        assert!(is_in_trade_time_param2(&periods, 90, 80, 1, 280, true).unwrap());
        assert!(is_in_trade_time_param2(&periods, 290, 80, 1, 280, true).unwrap());
        assert!(!is_in_trade_time_param2(&periods, 290, 80, 1, 280, false).unwrap());
    }
}
