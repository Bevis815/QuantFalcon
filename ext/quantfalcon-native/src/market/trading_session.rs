// SPDX-License-Identifier: GPL-3.0-only
//! Trading-session information for intraday charts.
//! Per-product session tables and night-session归属 remain UNKNOWN.

pub fn session_status() -> &'static str {
    "品种交易时段、夜盘归属和跨交易日边界仍为 UNKNOWN。没有本地分时记录时，不按推测时段补点。"
}

/// Maps a Beijing calendar date only when the timestamp itself is known.
/// It does not assign night-session records to a trading day.
pub fn night_session_trading_day_status() -> &'static str {
    "UNKNOWN"
}
