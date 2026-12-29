// SPDX-License-Identifier: GPL-3.0-only
//! Historical ticks and confirmed QuantFalcon `.dat` bars.
//!
//! Day files are 37-byte records. Minute and hour files start with a `u32`
//! count, then 36-byte records. Both layouts store little-endian
//! `time, open, close, high, low, volume`. Later floats and the day tail byte
//! stay unused. A missing file, a bad length, or a bar that breaks the
//! high/low invariant fails closed.

use crate::code_table;
use crate::error::CoreError;
use crate::kline::{Bar, Period};
use crate::quote;
use crate::storage::{self, StoredTick};
use std::path::PathBuf;
#[cfg(test)]
use std::path::Path;
#[cfg(test)]
use std::sync::Mutex;

const DAY_STRIDE: usize = 37;
const MINUTE_STRIDE: usize = 36;

#[cfg(test)]
static TEST_DATA_DIR: Mutex<Option<PathBuf>> = Mutex::new(None);

#[derive(Debug, Clone, PartialEq)]
pub struct ImportedHistory {
    pub bars: Vec<Bar>,
    pub source: String,
}

pub fn historical_ticks(symbol: &str) -> Result<Vec<String>, CoreError> {
    let symbol = quote::normalize_symbol(symbol)?;
    let ticks = storage::load_ticks(&symbol)?;
    if ticks.is_empty() {
        return Err(CoreError::not_connected(
            "historical_data",
            "本地缓存没有 Tick。行情通道未接入，界面不生成模拟明细。",
        ));
    }
    Ok(ticks
        .into_iter()
        .map(|tick| format!("{} {} {}", tick.time_unix_ms, tick.price, tick.volume))
        .collect())
}

#[allow(dead_code)]
pub fn store_tick(tick: &StoredTick) -> Result<(), CoreError> {
    let symbol = quote::normalize_symbol(&tick.symbol)?;
    storage::insert_tick(&StoredTick {
        symbol,
        time_unix_ms: tick.time_unix_ms,
        price: tick.price,
        volume: tick.volume,
        side: tick.side.clone(),
    })
}

/// Reads a confirmed local QuantFalcon history file for `symbol` and `period`.
pub fn import_quantfalcon_history(symbol: &str, period: Period) -> Result<ImportedHistory, CoreError> {
    let symbol = quote::history_symbol(symbol)?;
    let folder_period = period_folder(period).ok_or_else(|| {
        CoreError::not_connected(
            "kline",
            format!(
                "{} 的 QuantFalcon 历史文件布局仍为 UNKNOWN，界面不绘制虚构K线。",
                period.as_str()
            ),
        )
    })?;
    code_table::load_catalog()?;
    let record = code_table::lookup(&symbol).ok_or_else(|| {
        CoreError::not_connected(
            "kline",
            format!("{symbol} 不在本地合约表中，无法定位历史文件。"),
        )
    })?;
    let name_id = record.name_id.ok_or_else(|| {
        CoreError::not_connected("kline", format!("{symbol} 的 NameID 为 UNKNOWN。"))
    })?;
    let folder = market_folder(record.market_id).ok_or_else(|| {
        CoreError::not_connected(
            "kline",
            format!(
                "市场 {} 的历史目录尚未用本地文件核对，不导入。",
                record.market_id
            ),
        )
    })?;
    let path = data_root()
        .join(folder)
        .join(folder_period)
        .join(format!("{name_id:08}.dat"));
    if !path.is_file() {
        return Err(CoreError::not_connected(
            "kline",
            format!(
                "没有找到 {} 的本地历史文件 {}。界面不绘制虚构K线。",
                symbol,
                path.display()
            ),
        ));
    }
    let bytes = std::fs::read(&path).map_err(|err| CoreError::storage(err.to_string()))?;
    let bars = if period == Period::Day {
        decode_day(&bytes)?
    } else {
        decode_minute(&bytes)?
    };
    if bars.is_empty() {
        return Err(CoreError::not_connected(
            "kline",
            format!("{} 没有可导入的K线。", path.display()),
        ));
    }
    Ok(ImportedHistory {
        bars,
        source: path.display().to_string(),
    })
}

fn period_folder(period: Period) -> Option<&'static str> {
    match period {
        Period::Min1 => Some("min1"),
        Period::Min3 => Some("min3"),
        Period::Min5 => Some("min5"),
        Period::Min15 => Some("min15"),
        Period::Min60 => Some("hour"),
        Period::Day => Some("day"),
        Period::TimeShare
        | Period::Tick
        | Period::Min10
        | Period::Min30
        | Period::Hour2
        | Period::Hour3
        | Period::Hour4
        | Period::Sec5
        | Period::Sec10
        | Period::Sec15
        | Period::Sec30
        | Period::Week
        | Period::Month => None,
    }
}

/// Folders whose every local history NameID belongs to that market's CodeTable.
/// Market 5 is labeled `SHFE` in `MarketEName.ini`, while its files sit in `SHME`.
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
        21 => Some("广州期权"),
        25 => Some("郑州期权"),
        26 => Some("上海期权"),
        29 => Some("上证期权"),
        31 => Some("能源期权"),
        32 => Some("深证期权"),
        39 => Some("大连期权"),
        45 => Some("中金期权"),
        _ => None,
    }
}

fn data_root() -> PathBuf {
    #[cfg(test)]
    {
        if let Some(dir) = TEST_DATA_DIR.lock().unwrap_or_else(|e| e.into_inner()).clone() {
            return dir;
        }
    }
    if let Ok(dir) = std::env::var(crate::local_values::ENV_DATA_DIR) {
        return PathBuf::from(dir);
    }
    PathBuf::from(crate::local_values::path_data())
}

pub fn decode_day(bytes: &[u8]) -> Result<Vec<Bar>, CoreError> {
    if bytes.is_empty() || bytes.len() % DAY_STRIDE != 0 {
        return Err(CoreError::invalid(
            "kline",
            format!("日线文件长度 {} 不是 37 的倍数", bytes.len()),
        ));
    }
    let mut bars = Vec::with_capacity(bytes.len() / DAY_STRIDE);
    for (index, record) in bytes.chunks_exact(DAY_STRIDE).enumerate() {
        bars.push(decode_bar(record, index)?);
    }
    reject_unordered(&bars)?;
    Ok(bars)
}

pub fn decode_minute(bytes: &[u8]) -> Result<Vec<Bar>, CoreError> {
    if bytes.len() < 4 || (bytes.len() - 4) % MINUTE_STRIDE != 0 {
        return Err(CoreError::invalid(
            "kline",
            format!("分钟线文件长度 {} 不能按 4+36 解析", bytes.len()),
        ));
    }
    let count = u32::from_le_bytes(bytes[0..4].try_into().unwrap()) as usize;
    let body = &bytes[4..];
    let records = body.len() / MINUTE_STRIDE;
    if count != records {
        return Err(CoreError::invalid(
            "kline",
            format!("分钟线文件头计数 {count} 与记录数 {records} 不一致"),
        ));
    }
    let mut bars = Vec::with_capacity(records);
    for (index, record) in body.chunks_exact(MINUTE_STRIDE).enumerate() {
        bars.push(decode_bar(record, index)?);
    }
    reject_unordered(&bars)?;
    Ok(bars)
}

fn decode_bar(record: &[u8], index: usize) -> Result<Bar, CoreError> {
    let time = u32::from_le_bytes(record[0..4].try_into().unwrap());
    let open = read_f32(record, 4);
    let close = read_f32(record, 8);
    let high = read_f32(record, 12);
    let low = read_f32(record, 16);
    let volume = read_f32(record, 20);
    let open_interest = if record.len() >= 28 {
        read_f32(record, 24)
    } else {
        0.0
    };
    let settlement = if record.len() >= 32 {
        read_f32(record, 28)
    } else {
        0.0
    };
    if !(open.is_finite() && close.is_finite() && high.is_finite() && low.is_finite() && volume.is_finite())
    {
        return Err(CoreError::invalid(
            "kline",
            format!("第 {index} 根K线含有非有限价格"),
        ));
    }
    if volume < 0.0 {
        return Err(CoreError::invalid(
            "kline",
            format!("第 {index} 根K线成交量为负"),
        ));
    }
    if high + 1e-3 < open.max(close).max(low) || low - 1e-3 > open.min(close).min(high) {
        return Err(CoreError::invalid(
            "kline",
            format!("第 {index} 根K线高低价不包含开收盘"),
        ));
    }
    if !(631_152_000..=4_102_444_800).contains(&time) {
        return Err(CoreError::invalid(
            "kline",
            format!("第 {index} 根K线时间戳超出 1990–2100"),
        ));
    }
    let open_interest = if open_interest.is_finite() && open_interest >= 0.0 {
        f64::from(open_interest)
    } else {
        0.0
    };
    Ok(Bar {
        time_unix: i64::from(time),
        open: f64::from(open),
        high: f64::from(high),
        low: f64::from(low),
        close: f64::from(close),
        volume: f64::from(volume),
        open_interest,
        settlement: if settlement.is_finite() && settlement > 0.0 {
            f64::from(settlement)
        } else {
            0.0
        },
    })
}

fn read_f32(record: &[u8], offset: usize) -> f32 {
    f32::from_le_bytes(record[offset..offset + 4].try_into().unwrap())
}

fn reject_unordered(bars: &[Bar]) -> Result<(), CoreError> {
    for pair in bars.windows(2) {
        if pair[1].time_unix <= pair[0].time_unix {
            return Err(CoreError::invalid("kline", "K线时间没有严格递增"));
        }
    }
    Ok(())
}

/// Beijing time text for a unix timestamp. The stored clock is UTC seconds.
pub fn format_beijing(time_unix: i64) -> String {
    let local = time_unix + 8 * 3600;
    let days = local.div_euclid(86_400);
    let secs = local.rem_euclid(86_400);
    let (year, month, day) = civil_from_days(days);
    let hour = secs / 3600;
    let minute = (secs % 3600) / 60;
    let second = secs % 60;
    format!("{year:04}-{month:02}-{day:02} {hour:02}:{minute:02}:{second:02}")
}

fn civil_from_days(days: i64) -> (i32, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = mp + if mp < 10 { 3 } else { -9 };
    let year = y + if month <= 2 { 1 } else { 0 };
    (year as i32, month as u32, day as u32)
}

pub fn format_price(value: f64) -> String {
    let text = format!("{value:.6}");
    text.trim_end_matches('0').trim_end_matches('.').to_owned()
}

#[cfg(test)]
pub fn use_data_dir_for_tests(dir: PathBuf) {
    *TEST_DATA_DIR.lock().unwrap_or_else(|e| e.into_inner()) = Some(dir);
}

#[cfg(test)]
pub fn reset_data_dir_for_tests() {
    *TEST_DATA_DIR.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

#[cfg(test)]
fn write_day_fixture(path: &Path, bars: &[(u32, f32, f32, f32, f32, f32)]) {
    let mut bytes = Vec::new();
    for (time, open, close, high, low, volume) in bars {
        bytes.extend_from_slice(&time.to_le_bytes());
        for value in [open, close, high, low, volume] {
            bytes.extend_from_slice(&value.to_le_bytes());
        }
        bytes.extend_from_slice(&[0u8; 13]);
    }
    std::fs::write(path, bytes).unwrap();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::code_table::CodeRecord;

    #[test]
    fn day_fixture_keeps_open_close_high_low_order() {
        let mut bytes = Vec::new();
        bytes.extend_from_slice(&1_717_657_200u32.to_le_bytes());
        for value in [2325.0f32, 2325.5, 2345.0, 2293.5, 606.0, 3327.0, 2315.0, 0.47] {
            bytes.extend_from_slice(&value.to_le_bytes());
        }
        bytes.push(0);
        let bars = decode_day(&bytes).unwrap();
        assert_eq!(bars.len(), 1);
        assert_eq!(bars[0].open, 2325.0);
        assert_eq!(bars[0].close, 2325.5);
        assert_eq!(bars[0].high, 2345.0);
        assert_eq!(bars[0].low, 2293.5);
        assert_eq!(bars[0].volume, 606.0);
        assert_eq!(bars[0].open_interest, 3327.0);
        assert_eq!(format_beijing(bars[0].time_unix), "2024-06-06 15:00:00");
    }

    #[test]
    fn minute_header_must_match_record_count() {
        let mut bytes = 2u32.to_le_bytes().to_vec();
        bytes.extend_from_slice(&[0u8; 36]);
        assert!(decode_minute(&bytes).is_err());
    }

    #[test]
    fn broken_high_low_fails_closed() {
        let mut bytes = Vec::new();
        bytes.extend_from_slice(&1_717_657_200u32.to_le_bytes());
        for value in [10.0f32, 12.0, 11.0, 9.0, 1.0] {
            bytes.extend_from_slice(&value.to_le_bytes());
        }
        bytes.extend_from_slice(&[0u8; 13]);
        assert!(decode_day(&bytes).is_err());
    }

    #[test]
    fn local_j2701_min5_file_matches_header_count() {
        let path = PathBuf::from(crate::local_values::path_data_dce_min5_00058201_dat());
        if !path.is_file() {
            return;
        }
        let bars = decode_minute(&std::fs::read(path).unwrap()).unwrap();
        assert_eq!(bars.len(), 6000);
        assert_eq!(bars[0].open, 1928.0);
        assert_eq!(bars[0].close, 1923.5);
        assert_eq!(bars[0].high, 1930.0);
        assert_eq!(bars[0].low, 1923.0);
    }

    #[test]
    fn local_j2701_day_file_matches_confirmed_first_bar() {
        let path = PathBuf::from(crate::local_values::path_data_dce_day_00058201_dat());
        if !path.is_file() {
            return;
        }
        let bars = decode_day(&std::fs::read(path).unwrap()).unwrap();
        assert!(bars.len() >= 600);
        assert_eq!(bars[0].time_unix, 1_717_657_200);
        assert_eq!(bars[0].open, 2325.0);
        assert_eq!(bars[0].close, 2325.5);
        assert_eq!(bars[0].high, 2345.0);
        assert_eq!(bars[0].low, 2293.5);
        assert_eq!(bars[0].volume, 606.0);
        assert_eq!(bars[0].open_interest, 3327.0);
    }

    #[test]
    fn import_reads_fixture_and_ignores_other_markets() {
        let _storage = storage::test_guard();
        let _catalog = code_table::test_guard();
        storage::reset_for_tests();
        code_table::reset_for_tests();
        let dir = std::env::temp_dir().join(format!("quantfalcon-histdata-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("DCE").join("day")).unwrap();
        write_day_fixture(
            &dir.join("DCE").join("day").join("00058201.dat"),
            &[(1_717_657_200, 2325.0, 2325.5, 2345.0, 2293.5, 606.0)],
        );
        use_data_dir_for_tests(dir.clone());
        code_table::insert_for_tests(CodeRecord {
            symbol: "J2701".into(),
            name: "焦炭2701".into(),
            market_id: 3,
            market: "DCE".into(),
            decimal: 1,
            min_price: Some(0.5),
            name_id: Some(58201),
            code: Some(8361),
            class_id: Some(9),
            unit: Some(100),
            ..CodeRecord::default()
        });
        let imported = import_quantfalcon_history("j2701", Period::Day).unwrap();
        assert_eq!(imported.bars.len(), 1);
        assert_eq!(imported.bars[0].close, 2325.5);
        assert!(import_quantfalcon_history("j2701", Period::Week).is_err());
        let _ = std::fs::remove_dir_all(dir);
        reset_data_dir_for_tests();
        code_table::reset_for_tests();
        storage::reset_for_tests();
    }

    #[test]
    fn import_reads_catalog_symbol_when_ename_is_empty() {
        let _storage = storage::test_guard();
        let _catalog = code_table::test_guard();
        storage::reset_for_tests();
        code_table::reset_for_tests();
        let dir = std::env::temp_dir().join(format!("quantfalcon-histdata-cn-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("CFFEX").join("day")).unwrap();
        write_day_fixture(
            &dir.join("CFFEX").join("day").join("00010067.dat"),
            &[(1_717_657_200, 3900.0, 3910.0, 3920.0, 3890.0, 100.0)],
        );
        use_data_dir_for_tests(dir.clone());
        code_table::insert_for_tests(CodeRecord {
            symbol: "300股指主连".into(),
            name: "300股指主连".into(),
            market_id: 47,
            market: "CFFEX".into(),
            decimal: 1,
            min_price: Some(0.2),
            name_id: Some(10067),
            code: Some(8618),
            class_id: Some(8),
            ..CodeRecord::default()
        });
        let imported = import_quantfalcon_history("300股指主连", Period::Day).unwrap();
        assert_eq!(imported.bars.len(), 1);
        assert_eq!(imported.bars[0].close, 3910.0);
        let _ = std::fs::remove_dir_all(dir);
        reset_data_dir_for_tests();
        code_table::reset_for_tests();
        storage::reset_for_tests();
    }
}
