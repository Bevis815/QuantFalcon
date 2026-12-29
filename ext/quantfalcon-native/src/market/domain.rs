// SPDX-License-Identifier: GPL-3.0-only
//! Normalized market data and pure admission checks. No transport, I/O or NSH exports.

pub(crate) mod admission;
mod values;

pub(crate) use values::*;

use crate::kline::Period;
use std::fmt;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum DomainError {
    InvalidExchange,
    InvalidSymbol,
    UnknownInstrument,
    AmbiguousInstrument,
    MixedInstruments,
    InvalidMetadata,
    InvalidDecimal,
    InvalidScale,
    Overflow,
    PrecisionLoss,
    InvalidDate,
    InvalidLocalTime,
    InvalidUtcOffset,
    InvalidSessionWindow,
    OutsideTradingSession,
    AmbiguousTradingDate,
    TradingDateMismatch,
    EmptyPayload,
    NegativeQuantity(&'static str),
    InvalidOhlc,
    VolumeKindMismatch,
    InvalidDepthOrder,
    CrossedBook,
    InvalidPeriod,
    InvalidTimeshareOrder,
    UnverifiedSource,
    InvalidSourceMode,
    InvalidSourceForRecord,
    SourcePartitionMismatch,
    Unauthorized,
    ProviderNotReady,
    ProviderMismatch,
    InactiveGeneration,
    WrongStream,
    NonRealtimeSource,
    MissingReceiveTimestamp,
    NonIncreasingReceiveOrder,
    DuplicateSourceSequence(u64),
    RegressedSourceSequence { previous: u64, actual: u64 },
    SourceSequenceGap { expected: u64, actual: u64 },
    StreamRequiresRecovery,
}

impl fmt::Display for DomainError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{self:?}")
    }
}

impl std::error::Error for DomainError {}

pub(crate) trait Validate {
    fn validate(&self) -> Result<(), DomainError>;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Instrument {
    pub(crate) key: InstrumentKey,
    pub(crate) name: Option<String>,
    pub(crate) product_code: Option<String>,
}

impl Validate for Instrument {
    fn validate(&self) -> Result<(), DomainError> {
        if [&self.name, &self.product_code]
            .into_iter()
            .flatten()
            .any(|text| text.trim().is_empty())
        {
            return Err(DomainError::InvalidMetadata);
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum VolumeKind {
    Trade,
    SessionCumulative,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Level {
    pub(crate) price: Decimal,
    pub(crate) volume: Option<Decimal>,
}

impl Validate for Level {
    fn validate(&self) -> Result<(), DomainError> {
        nonnegative(self.volume, "level.volume")
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Tick {
    pub(crate) instrument: InstrumentKey,
    pub(crate) last_price: Option<Decimal>,
    pub(crate) volume: Option<Decimal>,
    pub(crate) volume_kind: Option<VolumeKind>,
    pub(crate) open_interest: Option<Decimal>,
    pub(crate) bid: Option<Level>,
    pub(crate) ask: Option<Level>,
    pub(crate) exchange_timestamp: Option<UtcMillis>,
    pub(crate) receive_timestamp: Option<UtcMillis>,
}

impl Validate for Tick {
    fn validate(&self) -> Result<(), DomainError> {
        if self.volume.is_some() != self.volume_kind.is_some() {
            return Err(DomainError::VolumeKindMismatch);
        }
        nonnegative(self.volume, "tick.volume")?;
        nonnegative(self.open_interest, "tick.open_interest")?;
        for level in [self.bid, self.ask].into_iter().flatten() {
            level.validate()?;
        }
        uncrossed(self.bid, self.ask)?;
        any_data(
            self.last_price.is_some()
                || self.volume.is_some()
                || self.open_interest.is_some()
                || self.bid.is_some()
                || self.ask.is_some(),
        )
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct DepthSnapshot {
    pub(crate) instrument: InstrumentKey,
    pub(crate) bids: [Option<Level>; 5],
    pub(crate) asks: [Option<Level>; 5],
    pub(crate) exchange_timestamp: Option<UtcMillis>,
    pub(crate) receive_timestamp: Option<UtcMillis>,
}

impl Validate for DepthSnapshot {
    fn validate(&self) -> Result<(), DomainError> {
        fn side(
            levels: &[Option<Level>; 5],
            descending: bool,
        ) -> Result<Option<Level>, DomainError> {
            let mut first = None;
            let mut previous: Option<Level> = None;
            for &level in levels.iter().flatten() {
                level.validate()?;
                if previous.is_some_and(|old| {
                    if descending {
                        old.price <= level.price
                    } else {
                        old.price >= level.price
                    }
                }) {
                    return Err(DomainError::InvalidDepthOrder);
                }
                first.get_or_insert(level);
                previous = Some(level);
            }
            Ok(first)
        }
        let bid = side(&self.bids, true)?;
        let ask = side(&self.asks, false)?;
        uncrossed(bid, ask)?;
        any_data(bid.is_some() || ask.is_some())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SessionStatistics {
    pub(crate) instrument: InstrumentKey,
    pub(crate) trading_date: TradingDate,
    pub(crate) open: Option<Decimal>,
    pub(crate) high: Option<Decimal>,
    pub(crate) low: Option<Decimal>,
    pub(crate) close: Option<Decimal>,
    pub(crate) previous_close: Option<Decimal>,
    pub(crate) previous_settlement: Option<Decimal>,
    pub(crate) settlement: Option<Decimal>,
    pub(crate) cumulative_volume: Option<Decimal>,
    pub(crate) open_interest: Option<Decimal>,
    pub(crate) exchange_timestamp: Option<UtcMillis>,
    pub(crate) receive_timestamp: Option<UtcMillis>,
}

impl Validate for SessionStatistics {
    fn validate(&self) -> Result<(), DomainError> {
        ohlc(self.open, self.high, self.low, self.close)?;
        nonnegative(self.cumulative_volume, "statistics.cumulative_volume")?;
        nonnegative(self.open_interest, "statistics.open_interest")?;
        any_data(
            [
                self.open,
                self.high,
                self.low,
                self.close,
                self.previous_close,
                self.previous_settlement,
                self.settlement,
                self.cumulative_volume,
                self.open_interest,
            ]
            .iter()
            .any(Option::is_some),
        )
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct QuoteSnapshot {
    pub(crate) instrument: InstrumentKey,
    pub(crate) tick: Option<Tick>,
    pub(crate) depth: Option<DepthSnapshot>,
    pub(crate) statistics: Option<SessionStatistics>,
}

impl Validate for QuoteSnapshot {
    fn validate(&self) -> Result<(), DomainError> {
        if let Some(tick) = &self.tick {
            same_instrument(&self.instrument, &tick.instrument)?;
            tick.validate()?;
        }
        if let Some(depth) = &self.depth {
            same_instrument(&self.instrument, &depth.instrument)?;
            depth.validate()?;
        }
        if let Some(statistics) = &self.statistics {
            same_instrument(&self.instrument, &statistics.instrument)?;
            statistics.validate()?;
        }
        any_data(self.tick.is_some() || self.depth.is_some() || self.statistics.is_some())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Kline {
    pub(crate) instrument: InstrumentKey,
    pub(crate) period: Period,
    pub(crate) time: UtcMillis,
    pub(crate) trading_date: Option<TradingDate>,
    pub(crate) open: Option<Decimal>,
    pub(crate) high: Option<Decimal>,
    pub(crate) low: Option<Decimal>,
    pub(crate) close: Option<Decimal>,
    pub(crate) volume: Option<Decimal>,
    pub(crate) open_interest: Option<Decimal>,
}

impl Validate for Kline {
    fn validate(&self) -> Result<(), DomainError> {
        if matches!(self.period, Period::Tick | Period::TimeShare) {
            return Err(DomainError::InvalidPeriod);
        }
        ohlc(self.open, self.high, self.low, self.close)?;
        nonnegative(self.volume, "kline.volume")?;
        nonnegative(self.open_interest, "kline.open_interest")?;
        any_data(
            [
                self.open,
                self.high,
                self.low,
                self.close,
                self.volume,
                self.open_interest,
            ]
            .iter()
            .any(Option::is_some),
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DirectionFlag {
    Up,
    Down,
    Flat,
    Raw(u8),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TimesharePoint {
    pub(crate) time: UtcMillis,
    pub(crate) price: Option<Decimal>,
    pub(crate) average_price: Option<Decimal>,
    pub(crate) volume: Option<Decimal>,
    pub(crate) direction_flag: Option<DirectionFlag>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct HistoricalTimeshare {
    pub(crate) instrument: InstrumentKey,
    pub(crate) trading_date: TradingDate,
    pub(crate) points: Vec<TimesharePoint>,
    pub(crate) previous_settlement: Option<Decimal>,
}

impl Validate for HistoricalTimeshare {
    fn validate(&self) -> Result<(), DomainError> {
        any_data(!self.points.is_empty())?;
        if self.points.windows(2).any(|p| p[0].time >= p[1].time) {
            return Err(DomainError::InvalidTimeshareOrder);
        }
        for point in &self.points {
            nonnegative(point.volume, "timeshare.volume")?;
            any_data(
                point.price.is_some() || point.average_price.is_some() || point.volume.is_some(),
            )?;
        }
        Ok(())
    }
}

impl HistoricalTimeshare {
    pub(crate) fn validate_sessions(
        &self,
        windows: &[TradingSessionWindow],
    ) -> Result<(), DomainError> {
        self.validate()?;
        for point in &self.points {
            if TradingSessionWindow::trading_date_at(point.time, windows)? != self.trading_date {
                return Err(DomainError::TradingDateMismatch);
            }
        }
        Ok(())
    }
}

fn any_data(present: bool) -> Result<(), DomainError> {
    if present {
        Ok(())
    } else {
        Err(DomainError::EmptyPayload)
    }
}

fn nonnegative(value: Option<Decimal>, field: &'static str) -> Result<(), DomainError> {
    if value.is_some_and(|value| value.mantissa() < 0) {
        return Err(DomainError::NegativeQuantity(field));
    }
    Ok(())
}

fn uncrossed(bid: Option<Level>, ask: Option<Level>) -> Result<(), DomainError> {
    if bid.zip(ask).is_some_and(|(bid, ask)| bid.price > ask.price) {
        return Err(DomainError::CrossedBook);
    }
    Ok(())
}

fn ohlc(
    open: Option<Decimal>,
    high: Option<Decimal>,
    low: Option<Decimal>,
    close: Option<Decimal>,
) -> Result<(), DomainError> {
    let above = |value: Option<Decimal>, limit: Option<Decimal>| {
        value.zip(limit).is_some_and(|(x, y)| x > y)
    };
    if above(low, high)
        || above(low, open)
        || above(low, close)
        || above(open, high)
        || above(close, high)
    {
        return Err(DomainError::InvalidOhlc);
    }
    Ok(())
}

fn same_instrument(expected: &InstrumentKey, found: &InstrumentKey) -> Result<(), DomainError> {
    if expected != found {
        Err(DomainError::MixedInstruments)
    } else {
        Ok(())
    }
}

#[cfg(test)]
mod tests;
