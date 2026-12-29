// SPDX-License-Identifier: GPL-3.0-only
//! In-memory cache for decoded local timeshare points.
//! Empty results are stored as empty, so a missing file never becomes a curve.

use super::minute::MinutePoint;
use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};

static CACHE: LazyLock<Mutex<HashMap<(String, String), Vec<MinutePoint>>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

pub fn get(symbol: &str, trade_date: &str) -> Option<Vec<MinutePoint>> {
    CACHE
        .lock()
        .unwrap_or_else(|error| error.into_inner())
        .get(&(symbol.to_string(), trade_date.to_string()))
        .cloned()
}

pub fn put(symbol: &str, trade_date: &str, points: Vec<MinutePoint>) {
    CACHE
        .lock()
        .unwrap_or_else(|error| error.into_inner())
        .insert((symbol.to_string(), trade_date.to_string()), points);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cache_keeps_contracts_and_dates_separate() {
        put("J2701", "2026-12-21", Vec::new());
        put(
            "J2702",
            "2026-12-21",
            vec![MinutePoint { time_unix: 1, price: 10.0, volume: 1.0 }],
        );
        assert_eq!(get("J2701", "2026-12-21").unwrap().len(), 0);
        assert_eq!(get("J2702", "2026-12-21").unwrap().len(), 1);
        assert!(get("J2701", "2026-12-18").is_none());
    }
}
