// SPDX-License-Identifier: GPL-3.0-only

use super::auth::AuthError;
use crate::kline::Period;
use crate::market::domain::{admission::MarketDataSource, *};
use serde_json::Value;
use std::str::FromStr;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum MarketOutput {
    Snapshot(QuoteSnapshot),
    Depth(DepthSnapshot),
    Tick(Tick),
    Bar(Kline),
}

impl MarketOutput {
    pub(crate) fn kind(&self) -> &'static str {
        match self {
            Self::Snapshot(_) => "Snapshot",
            Self::Depth(_) => "Depth",
            Self::Tick(_) => "Tick",
            Self::Bar(_) => "Bar",
        }
    }

    pub(crate) fn instrument(&self) -> &InstrumentKey {
        match self {
            Self::Snapshot(value) => &value.instrument,
            Self::Depth(value) => &value.instrument,
            Self::Tick(value) => &value.instrument,
            Self::Bar(value) => &value.instrument,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SourcedOutput {
    pub(crate) data: MarketOutput,
    pub(crate) source: MarketDataSource,
    pub(crate) detail: String,
}

fn invalid<T>(_: T) -> AuthError {
    AuthError::InvalidData
}

fn instrument(value: &Value) -> Result<InstrumentKey, AuthError> {
    let exchange = value["exchange"].as_str().ok_or(AuthError::InvalidData)?;
    let symbol = value["symbol"].as_str().ok_or(AuthError::InvalidData)?;
    Ok(InstrumentKey {
        exchange: Exchange::new(exchange).map_err(invalid)?,
        symbol: Symbol::new(symbol).map_err(invalid)?,
    })
}

fn decimal(value: &Value) -> Result<Option<Decimal>, AuthError> {
    match value {
        Value::Null => Ok(None),
        Value::String(text) => Decimal::from_str(text).map(Some).map_err(invalid),
        _ => Err(AuthError::InvalidData),
    }
}

fn timestamp(value: &Value) -> Result<Option<UtcMillis>, AuthError> {
    match value {
        Value::Null => Ok(None),
        Value::Number(number) => number
            .as_i64()
            .map(|value| Some(UtcMillis::from_unix_millis(value)))
            .ok_or(AuthError::InvalidData),
        _ => Err(AuthError::InvalidData),
    }
}

fn level(value: &Value) -> Result<Option<Level>, AuthError> {
    if value.is_null() {
        return Ok(None);
    }
    if !value.is_object() {
        return Err(AuthError::InvalidData);
    }
    Ok(Some(Level {
        price: decimal(&value["price"])?.ok_or(AuthError::InvalidData)?,
        volume: decimal(&value["volume"])?,
    }))
}

fn levels(value: &Value) -> Result<[Option<Level>; 5], AuthError> {
    if value.is_null() {
        return Ok([None; 5]);
    }
    let values = value.as_array().ok_or(AuthError::InvalidData)?;
    if values.len() > 5 {
        return Err(AuthError::InvalidData);
    }
    let mut result = [None; 5];
    for (index, item) in values.iter().enumerate() {
        result[index] = level(item)?;
    }
    Ok(result)
}

fn depth(value: &Value, key: InstrumentKey) -> Result<DepthSnapshot, AuthError> {
    let result = DepthSnapshot {
        instrument: key,
        bids: levels(&value["bids"])?,
        asks: levels(&value["asks"])?,
        exchange_timestamp: timestamp(&value["exchange_timestamp"])?,
        receive_timestamp: timestamp(&value["receive_timestamp"])?,
    };
    result.validate().map_err(invalid)?;
    Ok(result)
}

fn tick(value: &Value, key: InstrumentKey) -> Result<Tick, AuthError> {
    let volume = decimal(&value["volume"])?;
    let kind = match value["volume_kind"].as_str() {
        Some("Trade") => Some(VolumeKind::Trade),
        Some("SessionCumulative") => Some(VolumeKind::SessionCumulative),
        None if value["volume_kind"].is_null() => None,
        _ => return Err(AuthError::InvalidData),
    };
    let result = Tick {
        instrument: key,
        last_price: decimal(&value["last"])?,
        volume,
        volume_kind: kind,
        open_interest: decimal(&value["open_interest"])?,
        bid: level(&value["bid"])?,
        ask: level(&value["ask"])?,
        exchange_timestamp: timestamp(&value["exchange_timestamp"])?,
        receive_timestamp: timestamp(&value["receive_timestamp"])?,
    };
    result.validate().map_err(invalid)?;
    Ok(result)
}

/// Decode the test-only JSON contract used by the loopback Mock Server.
/// This format is not a QuantFalcon wire protocol and is unavailable to production input.
pub(crate) fn parse_mock_output(bytes: &[u8]) -> Result<SourcedOutput, AuthError> {
    if bytes.len() > 65_536 {
        return Err(AuthError::InvalidData);
    }
    let value: Value = serde_json::from_slice(bytes).map_err(invalid)?;
    if value["source"].as_str() != Some("TestData") {
        return Err(AuthError::InvalidData);
    }
    let key = instrument(&value)?;
    let kind = value["kind"].as_str().ok_or(AuthError::InvalidData)?;
    let data = match kind {
        "Snapshot" => {
            let quote = tick(&value, key.clone())?;
            let book = if value["bids"].is_null() && value["asks"].is_null() {
                None
            } else {
                Some(depth(&value, key.clone())?)
            };
            let snapshot = QuoteSnapshot {
                instrument: key,
                tick: Some(quote),
                depth: book,
                statistics: None,
            };
            snapshot.validate().map_err(invalid)?;
            MarketOutput::Snapshot(snapshot)
        }
        "Depth" => MarketOutput::Depth(depth(&value, key)?),
        "Tick" => {
            if value["trade_event"].as_bool() != Some(true)
                || value["volume_kind"].as_str() != Some("Trade")
            {
                return Err(AuthError::InvalidData);
            }
            MarketOutput::Tick(tick(&value, key)?)
        }
        "Bar" => {
            let period = match value["period"].as_str() {
                Some("min1") => Period::Min1,
                Some("min3") => Period::Min3,
                Some("min5") => Period::Min5,
                Some("min15") => Period::Min15,
                Some("min30") => Period::Min30,
                Some("min60") => Period::Min60,
                Some("day") => Period::Day,
                Some("week") => Period::Week,
                Some("month") => Period::Month,
                _ => return Err(AuthError::InvalidData),
            };
            let time = timestamp(&value["time"])?.ok_or(AuthError::InvalidData)?;
            let bar = Kline {
                instrument: key,
                period,
                time,
                trading_date: None,
                open: decimal(&value["open"])?,
                high: decimal(&value["high"])?,
                low: decimal(&value["low"])?,
                close: decimal(&value["close"])?,
                volume: decimal(&value["volume"])?,
                open_interest: decimal(&value["open_interest"])?,
            };
            bar.validate().map_err(invalid)?;
            MarketOutput::Bar(bar)
        }
        _ => return Err(AuthError::InvalidData),
    };
    Ok(SourcedOutput {
        data,
        source: MarketDataSource::TestData,
        detail: "Mock Server 测试数据".into(),
    })
}

/// Reuse the existing historical frame and record decoders for offline bars.
/// The caller supplies the instrument because the numeric contract key alone
/// does not establish an exchange/symbol mapping.
pub(crate) fn parse_historical_bars(
    frame: &[u8],
    key: InstrumentKey,
) -> Result<Vec<SourcedOutput>, AuthError> {
    let response = crate::market::minute_response::parse_response(frame).map_err(invalid)?;
    if response.segment_total != 1 || response.segment_index > 1 {
        // Segment reassembly belongs to the existing historical repository.
        return Err(AuthError::InvalidData);
    }
    let records =
        crate::market::minute_record::parse_source_records(&response.payload).map_err(invalid)?;
    let mut result = Vec::new();
    for record in records {
        if ![
            record.open,
            record.close,
            record.high,
            record.low,
            record.volume,
        ]
        .iter()
        .all(|value| value.is_finite())
        {
            return Err(AuthError::InvalidData);
        }
        let bar = Kline {
            instrument: key.clone(),
            period: Period::Min1,
            time: UtcMillis::from_unix_seconds(i64::from(record.time_unix)).map_err(invalid)?,
            trading_date: None,
            open: Some(Decimal::from_str(&record.open.to_string()).map_err(invalid)?),
            high: Some(Decimal::from_str(&record.high.to_string()).map_err(invalid)?),
            low: Some(Decimal::from_str(&record.low.to_string()).map_err(invalid)?),
            close: Some(Decimal::from_str(&record.close.to_string()).map_err(invalid)?),
            volume: Some(Decimal::from_str(&record.volume.to_string()).map_err(invalid)?),
            open_interest: None,
        };
        bar.validate().map_err(invalid)?;
        result.push(SourcedOutput {
            data: MarketOutput::Bar(bar),
            source: MarketDataSource::LocalFile,
            detail: "离线历史分时记录 0x423e；分钟记录，非实时K线".into(),
        });
    }
    if result
        .windows(2)
        .any(|pair| match (&pair[0].data, &pair[1].data) {
            (MarketOutput::Bar(a), MarketOutput::Bar(b)) => a.time >= b.time,
            _ => false,
        })
    {
        return Err(AuthError::InvalidData);
    }
    Ok(result)
}
