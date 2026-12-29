// SPDX-License-Identifier: GPL-3.0-only
//! Account, position, risk, condition orders, history, storage, network, chart, configuration.

use crate::error::CoreError;

pub fn positions() -> Result<Vec<String>, CoreError> {
    Err(CoreError::not_implemented("position", "list"))
}

pub fn evaluate_risk() -> Result<(), CoreError> {
    Err(CoreError::not_implemented("risk", "evaluate"))
}

pub fn list_condition_orders() -> Result<Vec<String>, CoreError> {
    Err(CoreError::not_implemented("condition_order", "list"))
}

#[allow(dead_code)]
pub fn historical_ticks(symbol: &str) -> Result<Vec<String>, CoreError> {
    crate::historical_data::historical_ticks(symbol)
}

pub fn network_status() -> &'static str {
    "disconnected"
}

pub fn chart_status() -> &'static str {
    "local candles"
}

/// Replaces the watchlist with normalized symbols. Prices are not fetched.
pub fn replace_watchlist(symbols: &[String]) -> Result<Vec<String>, CoreError> {
    let mut normalized = Vec::new();
    for symbol in symbols {
        let symbol = crate::quote::normalize_symbol(symbol)?;
        if !normalized.iter().any(|item| item == &symbol) {
            normalized.push(symbol);
        }
    }
    if normalized.len() > 500 {
        return Err(CoreError::invalid("quote", "导入自选超过 500 个代码"));
    }
    crate::storage::save_watchlist(&normalized)?;
    crate::quote::load_watchlist()?;
    Ok(normalized)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppConfig {
    pub theme: String,
    pub paper_trading: bool,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            theme: "system".into(),
            paper_trading: true,
        }
    }
}

pub fn config() -> AppConfig {
    AppConfig::default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unfinished_queries_fail_closed() {
        assert!(positions().is_err());
        assert!(evaluate_risk().is_err());
        assert!(list_condition_orders().is_err());
        let _guard = crate::storage::test_guard();
        crate::storage::reset_for_tests();
        assert!(historical_ticks("RB2505").is_err());
        assert!(config().paper_trading);
    }
}
