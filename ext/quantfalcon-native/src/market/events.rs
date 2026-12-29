// SPDX-License-Identifier: GPL-3.0-only
//! Shared event bus for additional market providers.
use serde_json::{Value, json};
use std::collections::VecDeque;
use std::sync::{Mutex, OnceLock};

#[derive(Clone, Debug)]
pub struct ProviderEvent {
    pub sequence: u64,
    pub kind: &'static str,
    pub key: Option<Value>,
    pub exchange_time_ms: Option<i64>,
    pub received_at_ms: i64,
    pub source: String,
    pub quality: String,
    pub data: Value,
}

#[derive(Default)]
struct Bus {
    sequence: u64,
    events: VecDeque<ProviderEvent>,
}
fn bus() -> &'static Mutex<Bus> {
    static BUS: OnceLock<Mutex<Bus>> = OnceLock::new();
    BUS.get_or_init(|| Mutex::new(Bus::default()))
}

pub fn publish(
    kind: &'static str,
    key: Option<Value>,
    exchange_time_ms: Option<i64>,
    received_at_ms: i64,
    source: &str,
    quality: &str,
    data: Value,
) {
    let mut b = bus().lock().unwrap_or_else(|e| e.into_inner());
    b.sequence += 1;
    let sequence = b.sequence;
    b.events.push_back(ProviderEvent {
        sequence,
        kind,
        key,
        exchange_time_ms,
        received_at_ms,
        source: source.into(),
        quality: quality.into(),
        data,
    });
    while b.events.len() > 2000 {
        b.events.pop_front();
    }
}

pub fn recent(exchange: &str, limit: usize) -> Vec<Value> {
    let b = bus().lock().unwrap_or_else(|e| e.into_inner());
    b.events
        .iter()
        .rev()
        .filter(|e| {
            e.key
                .as_ref()
                .is_none_or(|k| k["exchange"].as_str() == Some(exchange))
        })
        .take(limit)
        .map(|e| {
            json!({"sequence":e.sequence,"type":e.kind,"key":e.key,
            "exchangeTimeMs":e.exchange_time_ms,"receivedAtMs":e.received_at_ms,
            "source":e.source,"quality":e.quality,"data":e.data})
        })
        .collect()
}
