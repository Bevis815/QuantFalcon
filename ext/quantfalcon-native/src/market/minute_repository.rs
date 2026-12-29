// SPDX-License-Identifier: GPL-3.0-only
//! Locates candidate local timeshare files without using the live quote connection.

use super::minute::MinutePoint;
use super::minute_parser;
use crate::code_table;
use crate::error::CoreError;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq)]
pub struct TimeshareLookup {
    pub symbol: String,
    pub directory: PathBuf,
    pub file: Option<PathBuf>,
    pub points: Vec<MinutePoint>,
    pub reason: String,
}

fn data_root() -> PathBuf {
    if let Ok(dir) = std::env::var(crate::local_values::ENV_DATA_DIR) {
        return PathBuf::from(dir);
    }
    PathBuf::from(crate::local_values::path_data())
}

fn market_folder(market_id: u32) -> Option<&'static str> {
    match market_id {
        2 => Some("CZCE"),
        3 => Some("DCE"),
        4 => Some("SHFE"),
        5 => Some("SHME"),
        20 => Some("GFEX"),
        27 => Some("上海黄金"),
        30 => Some("INE"),
        47 => Some("CFFEX"),
        _ => None,
    }
}

/// Looks for `Data/<market>/QLRT/<NameID>.dat`.
/// `sys\OverlapQLRT.json` 的注释写明“分时图右键”，因此 QLRT 与分时图有关。
/// 该目录下的文件名规则仍未由实际分时文件确认；这里沿用其他周期的 NameID 文件名作为查找候选。
pub fn load_local_timeshare(symbol: &str, trade_date: &str) -> Result<TimeshareLookup, CoreError> {
    let requested = symbol.trim();
    if requested.is_empty() {
        return Err(CoreError::invalid("timeshare", "合约为空。"));
    }
    code_table::load_catalog()?;
    let record = code_table::lookup(requested)
        .or_else(|| {
            code_table::all_records()
                .into_iter()
                .find(|record| record.name == requested || record.symbol == requested)
        })
        .ok_or_else(|| {
        CoreError::not_connected("timeshare",             format!("{requested} 不在本地合约表中。"))
    })?;
    let symbol = if record.symbol.is_empty() {
        record.name.clone()
    } else {
        record.symbol.clone()
    };
    let folder = market_folder(record.market_id).ok_or_else(|| {
        CoreError::not_connected(
            "timeshare",
            format!("{symbol} 所属市场 {} 的分时目录尚未核对。", record.market_id),
        )
    })?;
    let directory = data_root().join(folder).join("QLRT");
    let file = record
        .name_id
        .map(|name_id| directory.join(format!("{name_id:08}.dat")));
    let date_note = if trade_date.is_empty() {
        "未指定交易日".to_string()
    } else {
        format!("交易日 {trade_date}")
    };

    let Some(path) = file.filter(|path| path.is_file()) else {
        return Ok(TimeshareLookup {
            symbol,
            reason: format!(
                "{date_note}：候选目录 {} 中没有该合约的分时历史文件。分时文件布局仍为 UNKNOWN。分钟 K 线文件不作为分时数据使用。",
                directory.display()
            ),
            directory,
            file: None,
            points: Vec::new(),
        });
    };

    let bytes = std::fs::read(&path).map_err(|err| CoreError::storage(err.to_string()))?;
    match minute_parser::parse_timeshare(&bytes) {
        Ok(points) => Ok(TimeshareLookup {
            symbol,
            directory,
            file: Some(path),
            points,
            reason: date_note,
        }),
        Err(error) => Ok(TimeshareLookup {
            symbol,
            directory,
            reason: format!("{} 读取 {} 失败：{error}", date_note, path.display()),
            file: Some(path),
            points: Vec::new(),
        }),
    }
}

pub fn directory_file_count(directory: &Path) -> usize {
    std::fs::read_dir(directory)
        .map(|entries| entries.filter_map(Result::ok).filter(|entry| entry.path().is_file()).count())
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn local_qlrt_directories_have_no_files() {
        let root = PathBuf::from(crate::local_values::path_data());
        let root = Path::new(&root);
        if !root.is_dir() {
            return;
        }
        let mut directories = 0;
        for market in std::fs::read_dir(root).unwrap().filter_map(Result::ok) {
            let qlrt = market.path().join("QLRT");
            if qlrt.is_dir() {
                directories += 1;
                assert_eq!(directory_file_count(&qlrt), 0, "{}", qlrt.display());
            }
        }
        assert!(directories > 0);
    }

    #[test]
    fn j2701_has_no_local_timeshare_points() {
        let _catalog = crate::code_table::test_guard();
        let codetable = PathBuf::from(crate::local_values::path_marketdata_codetable());
        if !Path::new(&codetable).is_dir() {
            return;
        }
        crate::code_table::reset_for_tests();
        let _ = crate::code_table::load_catalog();
        let lookup = load_local_timeshare("J2701", "2026-12-21").unwrap();
        assert!(lookup.points.is_empty());
        assert!(lookup.file.is_none());
        assert!(lookup.reason.contains("UNKNOWN"));
        assert!(lookup.directory.ends_with(Path::new("DCE").join("QLRT")));
    }
}
