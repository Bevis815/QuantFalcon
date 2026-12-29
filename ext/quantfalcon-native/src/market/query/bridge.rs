// SPDX-License-Identifier: GPL-3.0-only
//! NSH projection of the read-only query facade.

use super::{QueryResult, QuoteSelection};
use nsh_core::prelude::*;
use serde_json::Value;

#[derive(Debug, Clone, PartialEq, Eq, JsObject)]
pub struct MarketQueryDto {
    /// `Data`, `NoData`, `Unverified` or `Error`.
    pub result: String,
    pub error_code: String,
    pub message: String,
    pub source: String,
    pub mode: String,
    pub provider: String,
    pub location: String,
    pub exchange: String,
    pub symbol: String,
    /// JSON payload. Missing numeric fields are `null`. Decimals are strings.
    pub payload_json: String,
}

fn project(result: QueryResult<Value>, symbol: &str, exchange: &str) -> MarketQueryDto {
    let mut dto = MarketQueryDto {
        result: result.kind().into(),
        error_code: String::new(),
        message: String::new(),
        source: String::new(),
        mode: String::new(),
        provider: String::new(),
        location: String::new(),
        exchange: exchange.to_owned(),
        symbol: symbol.to_owned(),
        payload_json: "null".into(),
    };
    let payload = match result {
        QueryResult::Data {
            value,
            source,
            mode,
            provider,
        } => {
            dto.source = source;
            dto.mode = mode;
            dto.provider = provider;
            Some(value)
        }
        QueryResult::NoData { reason } => {
            dto.message = reason;
            None
        }
        QueryResult::Unverified {
            value,
            location,
            reason,
        } => {
            dto.source = "Unverified".into();
            dto.location = location;
            dto.message = reason;
            Some(value)
        }
        QueryResult::Error(error) => {
            dto.error_code = error.code.as_str().into();
            dto.message = error.message;
            None
        }
    };
    if let Some(value) = payload {
        if let Some(found) = value.get("exchange").and_then(Value::as_str) {
            dto.exchange = found.to_owned();
        }
        if let Some(found) = value.get("symbol").and_then(Value::as_str) {
            dto.symbol = found.to_owned();
        }
        dto.payload_json = value.to_string();
    }
    dto
}

fn optional(value: &str) -> Option<&str> {
    let value = value.trim();
    (!value.is_empty()).then_some(value)
}

pub fn quote(symbol: String, exchange: String, provider: String, selection: String) -> MarketQueryDto {
    let selection = match selection.trim() {
        "" | "Realtime" => QuoteSelection::Realtime,
        "TestData" => QuoteSelection::TestData,
        "Replay" => QuoteSelection::Replay,
        _ => {
            return project(
                QueryResult::Error(super::QueryError {
                    code: super::QueryErrorCode::InvalidArgument,
                    message: "来源选择只能是 Realtime、TestData 或 Replay".into(),
                }),
                &symbol,
                &exchange,
            );
        }
    };
    project(
        super::get_quote(&symbol, optional(&exchange), optional(&provider), selection),
        &symbol,
        &exchange,
    )
}

pub fn klines(symbol: String, exchange: String, period: String) -> MarketQueryDto {
    project(
        super::get_klines(&symbol, optional(&exchange), &period),
        &symbol,
        &exchange,
    )
}

/// Parse a range boundary. Empty means unbounded. Accepts Unix seconds or
/// `YYYY-MM-DD`, interpreted as midnight in Beijing time.
fn parse_boundary(text: &str, millis: bool) -> Result<Option<i64>, super::QueryError> {
    let text = text.trim();
    if text.is_empty() {
        return Ok(None);
    }
    let scale = if millis { 1000 } else { 1 };
    if let Ok(value) = text.parse::<i64>() {
        return Ok(Some(value));
    }
    let invalid = || {
        super::QueryError::new(
            super::QueryErrorCode::InvalidArgument,
            format!("时间边界 {text} 无效，请使用 Unix 时间或 YYYY-MM-DD"),
        )
    };
    let parts: Vec<&str> = text.split('-').collect();
    if parts.len() != 3 {
        return Err(invalid());
    }
    let year: i64 = parts[0].parse().map_err(|_| invalid())?;
    let month: i64 = parts[1].parse().map_err(|_| invalid())?;
    let day: i64 = parts[2].parse().map_err(|_| invalid())?;
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return Err(invalid());
    }
    let y = if month <= 2 { year - 1 } else { year };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = if month > 2 { month - 3 } else { month + 9 };
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    Ok(Some((days * 86_400 - 8 * 3600) * scale))
}

fn invalid_boundary(error: super::QueryError, symbol: &str, exchange: &str) -> MarketQueryDto {
    project(QueryResult::Error(error), symbol, exchange)
}

fn parse_page(text: &str) -> Result<Option<usize>, super::QueryError> {
    let text = text.trim();
    if text.is_empty() {
        return Ok(None);
    }
    text.parse::<usize>().map(Some).map_err(|_| {
        super::QueryError::new(
            super::QueryErrorCode::InvalidArgument,
            format!("分页参数 {text} 无效"),
        )
    })
}

/// Historical K-line query with half-open range `[from, to)`, paging and request id.
#[allow(clippy::too_many_arguments)]
pub fn klines_range(
    symbol: String,
    exchange: String,
    period: String,
    from: String,
    to: String,
    offset: String,
    limit: String,
    request_id: String,
) -> MarketQueryDto {
    let from = match parse_boundary(&from, false) {
        Ok(value) => value,
        Err(error) => return invalid_boundary(error, &symbol, &exchange),
    };
    let to = match parse_boundary(&to, false) {
        Ok(value) => value,
        Err(error) => return invalid_boundary(error, &symbol, &exchange),
    };
    let offset = match parse_page(&offset) {
        Ok(value) => value.unwrap_or(0),
        Err(error) => return invalid_boundary(error, &symbol, &exchange),
    };
    let limit = match parse_page(&limit) {
        Ok(value) => value,
        Err(error) => return invalid_boundary(error, &symbol, &exchange),
    };
    project(
        super::get_klines_range(
            &symbol,
            optional(&exchange),
            &period,
            from,
            to,
            offset,
            limit,
            &request_id,
        ),
        &symbol,
        &exchange,
    )
}

pub fn historical_timeshare(
    symbol: String,
    exchange: String,
    trading_date: String,
) -> MarketQueryDto {
    historical_timeshare_request(symbol, exchange, trading_date, String::new())
}

pub fn historical_timeshare_request(
    symbol: String,
    exchange: String,
    trading_date: String,
    request_id: String,
) -> MarketQueryDto {
    project(
        super::get_historical_timeshare_request(
            &symbol,
            optional(&exchange),
            &trading_date,
            &request_id,
        ),
        &symbol,
        &exchange,
    )
}

/// Historical Tick query through HistoricalProvider. Range is `[from, to)`.
#[allow(clippy::too_many_arguments)]
pub fn historical_ticks(
    symbol: String,
    exchange: String,
    from: String,
    to: String,
    offset: String,
    limit: String,
    request_id: String,
) -> MarketQueryDto {
    let from = match parse_boundary(&from, true) {
        Ok(value) => value,
        Err(error) => return invalid_boundary(error, &symbol, &exchange),
    };
    let to = match parse_boundary(&to, true) {
        Ok(value) => value,
        Err(error) => return invalid_boundary(error, &symbol, &exchange),
    };
    let offset = match parse_page(&offset) {
        Ok(value) => value.unwrap_or(0),
        Err(error) => return invalid_boundary(error, &symbol, &exchange),
    };
    let limit = match parse_page(&limit) {
        Ok(value) => value,
        Err(error) => return invalid_boundary(error, &symbol, &exchange),
    };
    project(
        super::get_historical_ticks(
            &symbol,
            optional(&exchange),
            from,
            to,
            offset,
            limit,
            &request_id,
        ),
        &symbol,
        &exchange,
    )
}

pub fn historical_status() -> MarketQueryDto {
    let value = super::historical_provider_status();
    MarketQueryDto {
        result: "Data".into(),
        error_code: String::new(),
        message: "HistoricalProvider 状态与数据覆盖".into(),
        source: String::new(),
        mode: String::new(),
        provider: super::HISTORICAL_PROVIDER_ID.into(),
        location: String::new(),
        exchange: String::new(),
        symbol: String::new(),
        payload_json: value.to_string(),
    }
}

pub fn historical_connect() -> MarketQueryDto {
    match super::open_historical_session() {
        Ok(_) => historical_status(),
        Err(error) => project(QueryResult::Error(error), "", ""),
    }
}

pub fn historical_disconnect() -> MarketQueryDto {
    super::close_historical_session();
    historical_status()
}

pub fn cancel_query(request_id: String) -> MarketQueryDto {
    super::cancel_historical_query(&request_id);
    let mut dto = historical_status();
    dto.message = format!("已取消查询 {request_id}");
    dto
}

pub fn metadata(symbol: String, exchange: String) -> MarketQueryDto {
    project(
        super::get_metadata(&symbol, optional(&exchange)),
        &symbol,
        &exchange,
    )
}

pub fn status() -> MarketQueryDto {
    let value = super::get_status();
    MarketQueryDto {
        result: "Data".into(),
        error_code: String::new(),
        message: "统一查询状态".into(),
        source: String::new(),
        mode: String::new(),
        provider: String::new(),
        location: String::new(),
        exchange: String::new(),
        symbol: String::new(),
        payload_json: value.to_string(),
    }
}
