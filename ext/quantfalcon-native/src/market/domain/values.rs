// SPDX-License-Identifier: GPL-3.0-only
use super::DomainError;
use std::{cmp::Ordering, fmt, str::FromStr};

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct Exchange(String);

impl Exchange {
    pub(crate) fn new(code: &str) -> Result<Self, DomainError> {
        let code = code.trim();
        if code.len() > 32
            || !code.as_bytes().first().is_some_and(u8::is_ascii_alphabetic)
            || !code
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-'))
        {
            return Err(DomainError::InvalidExchange);
        }
        Ok(Self(code.to_ascii_uppercase()))
    }

    pub(crate) fn as_str(&self) -> &str {
        &self.0
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct Symbol(String);

impl Symbol {
    pub(crate) fn new(code: &str) -> Result<Self, DomainError> {
        let code = code.trim();
        if code.is_empty()
            || code.len() > 128
            || !code.bytes().all(|c| c.is_ascii_graphic() || c == b' ')
        {
            return Err(DomainError::InvalidSymbol);
        }
        // Case and internal spaces can be part of a directory's canonical code.
        Ok(Self(code.to_owned()))
    }

    /// CodeTable symbols can be the Chinese contract name when `EName` is empty.
    /// `Symbol::new` stays ASCII-only; directory rows use this constructor.
    pub(crate) fn from_directory(code: &str) -> Result<Self, DomainError> {
        let code = code.trim();
        if code.is_empty() || code.len() > 128 || code.chars().any(char::is_control) {
            return Err(DomainError::InvalidSymbol);
        }
        Ok(Self(code.to_owned()))
    }

    pub(crate) fn as_str(&self) -> &str {
        &self.0
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct InstrumentKey {
    pub(crate) exchange: Exchange,
    pub(crate) symbol: Symbol,
}

impl InstrumentKey {
    pub(crate) fn resolve<'a>(
        symbol: &Symbol,
        exchange: Option<&Exchange>,
        keys: impl IntoIterator<Item = &'a Self>,
    ) -> Result<Self, DomainError> {
        let mut found = None;
        for key in keys {
            if &key.symbol != symbol || exchange.is_some_and(|exchange| exchange != &key.exchange) {
                continue;
            }
            if found.is_some_and(|other| other != key) {
                return Err(DomainError::AmbiguousInstrument);
            }
            found = Some(key);
        }
        found.cloned().ok_or(DomainError::UnknownInstrument)
    }
}

/// Exact decimal with a bounded scale. Equality and order are numeric, not representational.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Decimal {
    mantissa: i64,
    scale: u8,
}

impl Decimal {
    pub(crate) const MAX_SCALE: u8 = 18;

    pub(crate) fn new(mantissa: i64, scale: u8) -> Result<Self, DomainError> {
        if scale > Self::MAX_SCALE {
            return Err(DomainError::InvalidScale);
        }
        Ok(Self { mantissa, scale })
    }

    pub(crate) fn mantissa(self) -> i64 {
        self.mantissa
    }

    pub(crate) fn scale(self) -> u8 {
        self.scale
    }

    pub(crate) fn checked_rescale(self, scale: u8) -> Result<Self, DomainError> {
        if scale > Self::MAX_SCALE {
            return Err(DomainError::InvalidScale);
        }
        let factor = 10_i64.pow(u32::from(self.scale.abs_diff(scale)));
        let mantissa = if scale >= self.scale {
            self.mantissa
                .checked_mul(factor)
                .ok_or(DomainError::Overflow)?
        } else {
            if self.mantissa % factor != 0 {
                return Err(DomainError::PrecisionLoss);
            }
            self.mantissa / factor
        };
        Ok(Self { mantissa, scale })
    }

    fn at_max_scale(self) -> i128 {
        // An i64 multiplied by at most 10^18 fits in i128.
        i128::from(self.mantissa) * 10_i128.pow(u32::from(Self::MAX_SCALE - self.scale))
    }
}

impl FromStr for Decimal {
    type Err = DomainError;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        let negative = text.starts_with('-');
        let digits = text.strip_prefix(['-', '+']).unwrap_or(text);
        let (whole, fraction) = match digits.split_once('.') {
            Some((_, "")) => return Err(DomainError::InvalidDecimal),
            Some(parts) => parts,
            None => (digits, ""),
        };
        if whole.is_empty()
            || !whole
                .bytes()
                .chain(fraction.bytes())
                .all(|c| c.is_ascii_digit())
        {
            return Err(DomainError::InvalidDecimal);
        }
        if fraction.len() > usize::from(Self::MAX_SCALE) {
            return Err(DomainError::InvalidScale);
        }
        // Accumulate negatives directly so i64::MIN is representable.
        let mantissa = whole
            .bytes()
            .chain(fraction.bytes())
            .try_fold(0_i64, |n, c| {
                let digit = i64::from(c - b'0');
                n.checked_mul(10)
                    .and_then(|n| {
                        if negative {
                            n.checked_sub(digit)
                        } else {
                            n.checked_add(digit)
                        }
                    })
                    .ok_or(DomainError::Overflow)
            })?;
        Self::new(mantissa, fraction.len() as u8)
    }
}

impl fmt::Display for Decimal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.scale == 0 {
            return write!(f, "{}", self.mantissa);
        }
        let factor = 10_u64.pow(u32::from(self.scale));
        let value = self.mantissa.unsigned_abs();
        let sign = if self.mantissa < 0 { "-" } else { "" };
        write!(
            f,
            "{sign}{}.{:0width$}",
            value / factor,
            value % factor,
            width = usize::from(self.scale)
        )
    }
}

impl PartialEq for Decimal {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other).is_eq()
    }
}
impl Eq for Decimal {}
impl PartialOrd for Decimal {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}
impl Ord for Decimal {
    fn cmp(&self, other: &Self) -> Ordering {
        self.at_max_scale().cmp(&other.at_max_scale())
    }
}

const DAY_MS: i64 = 86_400_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct UtcMillis(i64);

impl UtcMillis {
    pub(crate) fn from_unix_millis(value: i64) -> Self {
        Self(value)
    }

    pub(crate) fn from_unix_seconds(value: i64) -> Result<Self, DomainError> {
        value
            .checked_mul(1_000)
            .map(Self)
            .ok_or(DomainError::Overflow)
    }

    pub(crate) fn as_unix_millis(self) -> i64 {
        self.0
    }

    /// Convert a wall clock with an explicit UTC offset. The civil date is not a trading date.
    pub(crate) fn from_local(
        civil_date: CivilDate,
        millis_since_midnight: u32,
        utc_offset_minutes: i16,
    ) -> Result<Self, DomainError> {
        if i64::from(millis_since_midnight) >= DAY_MS {
            return Err(DomainError::InvalidLocalTime);
        }
        let offset = offset_millis(utc_offset_minutes)?;
        Ok(Self(
            civil_date.days_since_epoch() * DAY_MS + i64::from(millis_since_midnight) - offset,
        ))
    }

    pub(crate) fn to_local(self, utc_offset_minutes: i16) -> Result<(CivilDate, u32), DomainError> {
        let offset = offset_millis(utc_offset_minutes)?;
        let local = self.0.checked_add(offset).ok_or(DomainError::Overflow)?;
        Ok((
            CivilDate::from_days_since_epoch(local.div_euclid(DAY_MS))?,
            local.rem_euclid(DAY_MS) as u32,
        ))
    }
}

fn offset_millis(minutes: i16) -> Result<i64, DomainError> {
    if !(-1439..=1439).contains(&minutes) {
        return Err(DomainError::InvalidUtcOffset);
    }
    Ok(i64::from(minutes) * 60_000)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct CivilDate {
    year: u16,
    month: u8,
    day: u8,
}

impl CivilDate {
    fn new(year: u16, month: u8, day: u8) -> Result<Self, DomainError> {
        if !(1..=9999).contains(&year)
            || !(1..=12).contains(&month)
            || !(1..=days_in_month(year, month)).contains(&day)
        {
            return Err(DomainError::InvalidDate);
        }
        Ok(Self { year, month, day })
    }

    fn days_since_epoch(self) -> i64 {
        let months: i64 = (1..self.month)
            .map(|month| i64::from(days_in_month(self.year, month)))
            .sum();
        days_before_year(self.year) - days_before_year(1970) + months + i64::from(self.day) - 1
    }

    fn from_days_since_epoch(days: i64) -> Result<Self, DomainError> {
        let days = days + days_before_year(1970);
        if !(0..days_before_year(10_000)).contains(&days) {
            return Err(DomainError::InvalidDate);
        }
        let (mut year, mut end) = (1, 10_000);
        while end - year > 1 {
            let middle = year + (end - year) / 2;
            if days_before_year(middle) <= days {
                year = middle;
            } else {
                end = middle;
            }
        }
        let mut ordinal = days - days_before_year(year);
        for month in 1..=12 {
            let span = i64::from(days_in_month(year, month));
            if ordinal < span {
                return Self::new(year, month, ordinal as u8 + 1);
            }
            ordinal -= span;
        }
        Err(DomainError::InvalidDate)
    }
}

fn days_before_year(year: u16) -> i64 {
    let years = i64::from(year) - 1;
    365 * years + years / 4 - years / 100 + years / 400
}

fn days_in_month(year: u16, month: u8) -> u8 {
    match month {
        2 if year.is_multiple_of(4) && (!year.is_multiple_of(100) || year.is_multiple_of(400)) => {
            29
        }
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

impl FromStr for CivilDate {
    type Err = DomainError;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        let parse = |digits: &[u8]| -> Option<u16> {
            digits.iter().try_fold(0, |n, &c| {
                c.is_ascii_digit().then(|| n * 10 + u16::from(c - b'0'))
            })
        };
        match text.as_bytes() {
            [y @ .., b'-', m1, m2, b'-', d1, d2] if y.len() == 4 => Self::new(
                parse(y).ok_or(DomainError::InvalidDate)?,
                parse(&[*m1, *m2]).ok_or(DomainError::InvalidDate)? as u8,
                parse(&[*d1, *d2]).ok_or(DomainError::InvalidDate)? as u8,
            ),
            _ => Err(DomainError::InvalidDate),
        }
    }
}

impl fmt::Display for CivilDate {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:04}-{:02}-{:02}", self.year, self.month, self.day)
    }
}

/// An explicit exchange trading-day label, not a local wall-clock date.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct TradingDate(CivilDate);

impl FromStr for TradingDate {
    type Err = DomainError;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        text.parse().map(Self)
    }
}

impl fmt::Display for TradingDate {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct TradingSessionWindow {
    trading_date: TradingDate,
    start: UtcMillis,
    end: UtcMillis,
}

impl TradingSessionWindow {
    pub(crate) fn new(
        trading_date: TradingDate,
        start: UtcMillis,
        end: UtcMillis,
    ) -> Result<Self, DomainError> {
        if start >= end {
            return Err(DomainError::InvalidSessionWindow);
        }
        Ok(Self {
            trading_date,
            start,
            end,
        })
    }

    /// Windows must come from the applicable instrument's verified exchange calendar.
    pub(crate) fn trading_date_at(
        at: UtcMillis,
        windows: &[Self],
    ) -> Result<TradingDate, DomainError> {
        let mut date = None;
        for window in windows.iter().filter(|w| w.start <= at && at < w.end) {
            if date.is_some_and(|date| date != window.trading_date) {
                return Err(DomainError::AmbiguousTradingDate);
            }
            date = Some(window.trading_date);
        }
        date.ok_or(DomainError::OutsideTradingSession)
    }
}
