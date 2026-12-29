// SPDX-License-Identifier: GPL-3.0-only
//! Local condition-order drafts. They are stored on this machine and never
//! evaluated against a live price, because the quote feed is disconnected.

use crate::error::CoreError;
use crate::quote;
use crate::storage;
use std::sync::{LazyLock, Mutex};

#[derive(Debug, Clone, PartialEq)]
pub struct LocalCondition {
    pub id: i64,
    pub symbol: String,
    pub side: String,
    pub compare: String,
    pub trigger_price: f64,
    pub quantity: u32,
    pub status: String,
}

static MEMORY: LazyLock<Mutex<Vec<LocalCondition>>> = LazyLock::new(|| Mutex::new(Vec::new()));
static NEXT_ID: LazyLock<Mutex<i64>> = LazyLock::new(|| Mutex::new(1));

fn memory() -> std::sync::MutexGuard<'static, Vec<LocalCondition>> {
    MEMORY.lock().unwrap_or_else(|e| e.into_inner())
}

pub fn list() -> Result<Vec<LocalCondition>, CoreError> {
    if let Some(rows) = storage::load_local_conditions()? {
        return Ok(rows);
    }
    Ok(memory().clone())
}

pub fn add(
    symbol: &str,
    side: &str,
    compare: &str,
    trigger_price: f64,
    quantity: u32,
) -> Result<Vec<LocalCondition>, CoreError> {
    let symbol = quote::normalize_symbol(symbol)?;
    let side = match side {
        "买" | "buy" => "买",
        "卖" | "sell" => "卖",
        _ => return Err(CoreError::invalid("condition", "方向只能是买或卖")),
    };
    let compare = match compare {
        ">=" | "gte" | "大于等于" => ">=",
        "<=" | "lte" | "小于等于" => "<=",
        _ => return Err(CoreError::invalid("condition", "比较只能是大于等于或小于等于")),
    };
    if !trigger_price.is_finite() || trigger_price <= 0.0 {
        return Err(CoreError::invalid("condition", "触发价必须是正数"));
    }
    if quantity == 0 {
        return Err(CoreError::invalid("condition", "数量必须大于 0"));
    }
    let row = LocalCondition {
        id: 0,
        symbol,
        side: side.into(),
        compare: compare.into(),
        trigger_price,
        quantity,
        status: "等待行情，未触发".into(),
    };
    if let Some(id) = storage::insert_local_condition(&row)? {
        let _ = id;
    } else {
        let mut next = NEXT_ID.lock().unwrap_or_else(|e| e.into_inner());
        let mut saved = row;
        saved.id = *next;
        *next += 1;
        memory().push(saved);
    }
    list()
}

pub fn remove(id: i64) -> Result<Vec<LocalCondition>, CoreError> {
    if storage::delete_local_condition(id)?.is_none() {
        memory().retain(|row| row.id != id);
    }
    list()
}

/// Trigger checks stay closed while no authorized quote is present.
pub fn evaluate() -> Result<(), CoreError> {
    Err(CoreError::not_connected(
        "condition",
        "条件单未触发：行情源未接入，不能用本地历史价代替最新价。",
    ))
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
    fn draft_is_stored_and_does_not_fire_without_quotes() {
        let _guard = storage::test_guard();
        storage::reset_for_tests();
        reset_for_tests();
        let rows = add("rb2701", "买", ">=", 3500.0, 1).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].status, "等待行情，未触发");
        assert!(evaluate().is_err());
        storage::reset_for_tests();
        reset_for_tests();
    }
}
