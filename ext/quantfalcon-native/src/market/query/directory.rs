// SPDX-License-Identifier: GPL-3.0-only
//! Uncollapsed local contract directory for instrument resolution.
//!
//! `code_table::all_records` keeps one record per symbol. This reader uses the
//! existing decoder on each local CodeTable file so duplicate symbols on
//! different exchanges remain visible.

use crate::code_table;
use std::path::PathBuf;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct DirectoryEntry {
    pub(crate) exchange: String,
    pub(crate) symbol: String,
    pub(crate) name: String,
    pub(crate) decimal: u32,
    pub(crate) min_price: Option<String>,
}

fn directories() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Ok(dir) = std::env::var(crate::local_values::ENV_CODETABLE_DIR) {
        dirs.push(PathBuf::from(dir));
    }
    dirs.push(PathBuf::from(crate::local_values::path_marketdata_codetable()));
    dirs
}

fn exchange_code(market_id: u32, market: &str) -> String {
    if super::super::domain::Exchange::new(market).is_ok() {
        market.to_ascii_uppercase()
    } else {
        format!("MKT{market_id}")
    }
}

pub(crate) fn load() -> Vec<DirectoryEntry> {
    let _ = code_table::load_catalog();
    for dir in directories() {
        if !dir.is_dir() {
            continue;
        }
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        let mut result = Vec::new();
        for entry in entries.filter_map(Result::ok) {
            let path = entry.path();
            if path.extension().and_then(|ext| ext.to_str()) != Some("dat") {
                continue;
            }
            let Ok(bytes) = std::fs::read(&path) else {
                continue;
            };
            let Ok(records) = code_table::decode_market_file(&bytes) else {
                continue;
            };
            for record in records {
                result.push(DirectoryEntry {
                    exchange: exchange_code(record.market_id, &record.market),
                    symbol: record.symbol,
                    name: record.name,
                    decimal: record.decimal,
                    min_price: record.min_price.map(code_table::format_min_price),
                });
            }
        }
        if !result.is_empty() {
            return result;
        }
    }
    code_table::all_records()
        .into_iter()
        .map(|record| DirectoryEntry {
            exchange: exchange_code(record.market_id, &record.market),
            symbol: record.symbol,
            name: record.name,
            decimal: record.decimal,
            min_price: record.min_price.map(code_table::format_min_price),
        })
        .collect()
}
