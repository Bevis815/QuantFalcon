// SPDX-License-Identifier: GPL-3.0-only

use crate::error::CoreError;
use crate::quote;
use crate::storage;
use std::sync::{LazyLock, Mutex};

#[derive(Debug, Clone, PartialEq)]
pub struct LocalPriceWarning {
    pub id: i64,
    pub symbol: String,
    pub compare: String,
    pub trigger_price: f64,
    pub status: String,
    pub triggered_price: Option<f64>,
}

static MEMORY: LazyLock<Mutex<Vec<LocalPriceWarning>>> = LazyLock::new(|| Mutex::new(Vec::new()));
static NEXT_ID: LazyLock<Mutex<i64>> = LazyLock::new(|| Mutex::new(1));

fn memory() -> std::sync::MutexGuard<'static, Vec<LocalPriceWarning>> {
    MEMORY.lock().unwrap_or_else(|e| e.into_inner())
}

pub fn list() -> Result<Vec<LocalPriceWarning>, CoreError> {
    if let Some(rows) = storage::load_price_warnings()? {
        return Ok(rows);
    }
    Ok(memory().clone())
}

pub fn add(symbol: &str, compare: &str, trigger_price: f64) -> Result<Vec<LocalPriceWarning>, CoreError> {
    let symbol = quote::normalize_symbol(symbol)?;
    let compare = match compare {
        ">=" | "gte" | "大于等于" => ">=",
        "<=" | "lte" | "小于等于" => "<=",
        _ => return Err(CoreError::invalid("warn", "比较只能是大于等于或小于等于")),
    };
    if !trigger_price.is_finite() || trigger_price <= 0.0 {
        return Err(CoreError::invalid("warn", "预警价必须是正数"));
    }
    let row = LocalPriceWarning {
        id: 0,
        symbol,
        compare: compare.into(),
        trigger_price,
        status: "等待行情".into(),
        triggered_price: None,
    };
    if storage::insert_price_warning(&row)?.is_none() {
        let mut next = NEXT_ID.lock().unwrap_or_else(|e| e.into_inner());
        let mut saved = row;
        saved.id = *next;
        *next += 1;
        memory().push(saved);
    }
    list()
}

pub fn remove(id: i64) -> Result<Vec<LocalPriceWarning>, CoreError> {
    if storage::delete_price_warning(id)?.is_none() {
        memory().retain(|row| row.id != id);
    }
    list()
}

fn crossed(compare: &str, trigger: f64, last: f64) -> bool {
    match compare {
        ">=" => last >= trigger,
        "<=" => last <= trigger,
        _ => false,
    }
}

/// Evaluates pending warnings against the supplied live price lookup.
pub fn evaluate(
    live_price: impl Fn(&str) -> Option<f64>,
) -> Result<Vec<LocalPriceWarning>, CoreError> {
    let mut rows = list()?;
    for row in rows.iter_mut() {
        if row.triggered_price.is_some() || row.status == "已触发" {
            continue;
        }
        let Some(last) = live_price(&row.symbol) else {
            row.status = "未收到实时行情".into();
            continue;
        };
        if crossed(&row.compare, row.trigger_price, last) {
            row.status = format!("已触发 @{last}");
            row.triggered_price = Some(last);
            let _ = storage::update_price_warning(row.id, &row.status, Some(last));
        } else {
            row.status = format!("等待行情（最新 {last}）");
        }
        if let Some(memory_row) = memory().iter_mut().find(|item| item.id == row.id) {
            *memory_row = row.clone();
        }
    }
    Ok(rows)
}

#[cfg(test)]
pub fn reset_for_tests() {
    memory().clear();
    *NEXT_ID.lock().unwrap_or_else(|e| e.into_inner()) = 1;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn warning_triggers_only_when_live_price_crosses() {
        let _guard = storage::test_guard();
        storage::reset_for_tests();
        reset_for_tests();
        let rows = add("rb2701", ">=", 3500.0).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].status, "等待行情");

        let waiting = evaluate(|_| None).unwrap();
        assert_eq!(waiting[0].status, "未收到实时行情");

        let below = evaluate(|_| Some(3400.0)).unwrap();
        assert!(below[0].status.starts_with("等待行情"));
        assert!(below[0].triggered_price.is_none());

        let hit = evaluate(|_| Some(3501.0)).unwrap();
        assert!(hit[0].status.starts_with("已触发 @3501"));
        assert_eq!(hit[0].triggered_price, Some(3501.0));

        let id = hit[0].id;
        assert!(remove(id).unwrap().is_empty());
        storage::reset_for_tests();
        reset_for_tests();
    }

    #[test]
    fn rejects_invalid_warning_fields() {
        let _guard = storage::test_guard();
        storage::reset_for_tests();
        reset_for_tests();
        assert!(add("rb2701", "==", 1.0).is_err());
        assert!(add("rb2701", ">=", 0.0).is_err());
        assert!(add("", ">=", 1.0).is_err());
        storage::reset_for_tests();
        reset_for_tests();
    }
}
