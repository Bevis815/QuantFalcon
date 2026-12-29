// SPDX-License-Identifier: GPL-3.0-only

use super::minute_record::{CacheRecord, encode_cache_record, parse_cache_records, parse_source_records, to_cache_record};
use super::minute_response::{MinuteResponse, parse_response};
use super::minute_segment::{MAIN_CAPACITY, SegmentAssembler, SegmentOutcome};
use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TimeshareSource {
    LocalFile,
    MemoryCache,
    HistoricalNetwork,
    LivePush,
    LocalHistoricalMemoryCache,
    TestData,
}

impl TimeshareSource {
    pub fn label(self) -> &'static str {
        match self {
            Self::LocalFile => "LocalFile",
            Self::MemoryCache => "MemoryCache",
            Self::HistoricalNetwork => "HistoricalNetwork",
            Self::LivePush => "LivePush",
            Self::LocalHistoricalMemoryCache => "LocalHistoricalMemoryCache",
            Self::TestData => "TestData",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct HistoricalDay {
    pub market: u8,
    pub contract: u16,
    pub trade_date: String,
    pub source: TimeshareSource,
    pub records: Vec<CacheRecord>,
    pub previous_settlement: f32,
}

#[derive(Default)]
struct Store {
    assembler: Option<SegmentAssembler>,
    days: HashMap<(TimeshareSource, u8, u16, String), HistoricalDay>,
}

static STORE: LazyLock<Mutex<Store>> = LazyLock::new(|| Mutex::new(Store::default()));

fn lock() -> std::sync::MutexGuard<'static, Store> {
    STORE.lock().unwrap_or_else(|error| error.into_inner())
}

pub fn trading_date(time_unix: i64) -> String {
    let local = time_unix + 8 * 3600;
    let mut days = local.div_euclid(86400);
    let seconds = local.rem_euclid(86400);
    if seconds >= 18 * 3600 {
        days += 1;
    }
    // 1970-01-01 was Thursday. Monday = 0.
    let weekday = (days + 3).rem_euclid(7);
    if weekday == 5 {
        days += 2;
    } else if weekday == 6 {
        days += 1;
    }
    civil_date(days)
}

fn civil_date(days: i64) -> String {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    format!("{y:04}-{m:02}-{d:02}")
}

pub fn clock_label(time_unix: i64) -> String {
    let seconds = (time_unix + 8 * 3600).rem_euclid(86400);
    format!("{:02}:{:02}", seconds / 3600, (seconds % 3600) / 60)
}

pub fn put_day(day: HistoricalDay) {
    lock().days.insert((day.source, day.market, day.contract, day.trade_date.clone()), day);
}

pub fn get_day(source: TimeshareSource, market: u8, contract: u16, trade_date: &str) -> Option<HistoricalDay> {
    lock().days.get(&(source, market, contract, trade_date.to_string())).cloned()
}

pub fn store_completed(day: HistoricalDay) {
    put_day(day);
}

/// Feeds one response frame constructed by a test. Completed data is stored as
/// `TestData`, so it cannot be presented as a response received from a socket.
pub fn ingest_response(frame: &[u8]) -> Result<Option<HistoricalDay>, String> {
    let response: MinuteResponse = parse_response(frame).map_err(|error| format!("{error:?}"))?;
    let mut store = lock();
    let assembler = store.assembler.get_or_insert_with(|| SegmentAssembler::new(MAIN_CAPACITY));
    match assembler.accept(&response) {
        SegmentOutcome::Waiting { .. } => Ok(None),
        SegmentOutcome::Complete { data, header, data_type, .. } => {
            if data_type != 4 {
                return Ok(None);
            }
            let records: Vec<CacheRecord> = parse_source_records(&data)
                .map_err(|error| format!("{error:?}"))?
                .into_iter()
                .map(to_cache_record)
                .collect();
            let Some(last) = records.last() else {
                return Ok(None);
            };
            let previous_settlement = if header.len() >= 0x17 {
                f32::from_le_bytes(header[0x13..0x17].try_into().unwrap())
            } else {
                0.0
            };
            let day = HistoricalDay {
                market: response.market,
                contract: response.contract,
                trade_date: trading_date(i64::from(last.source.time_unix)),
                source: TimeshareSource::TestData,
                records,
                previous_settlement,
            };
            store.days.insert((day.source, day.market, day.contract, day.trade_date.clone()), day.clone());
            Ok(Some(day))
        }
    }
}

fn snapshot_day(bytes: &[u8], previous_settlement: f32) -> Option<HistoricalDay> {
    let records = parse_cache_records(bytes).ok()?;
    let last = records.last()?;
    Some(HistoricalDay {
        market: 3,
        contract: 58201,
        trade_date: trading_date(i64::from(last.source.time_unix)),
        source: TimeshareSource::LocalHistoricalMemoryCache,
        records,
        previous_settlement,
    })
}

pub fn load_local_snapshot() -> Vec<HistoricalDay> {
    #[cfg(not(quantfalcon_local_data))]
    return Vec::new();

    #[cfg(quantfalcon_local_data)]
    load_embedded_local_snapshot()
}

#[cfg(quantfalcon_local_data)]
fn load_embedded_local_snapshot() -> Vec<HistoricalDay> {
    let metadata = local_fixture!("j2701_local_day_metadata.bin");
    let days: [&[u8]; 4] = [
        local_fixture!("j2701_local_cache_day7.bin"),
        local_fixture!("j2701_local_cache_day8.bin"),
        local_fixture!("j2701_local_cache_day9.bin"),
        local_fixture!("j2701_local_cache_day10.bin"),
    ];
    let mut loaded = Vec::new();
    for (offset, bytes) in days.iter().enumerate() {
        let meta_index = offset + 7;
        let settlement = f32::from_le_bytes(metadata[meta_index * 0x38 + 0x18..meta_index * 0x38 + 0x1c].try_into().unwrap());
        if let Some(day) = snapshot_day(bytes, settlement) {
            put_day(day.clone());
            loaded.push(day);
        }
    }
    loaded
}

pub fn cache_bytes(day: &HistoricalDay) -> Vec<u8> {
    day.records.iter().flat_map(encode_cache_record).collect()
}

pub fn lookup(market: u8, contract: u16, trade_date: &str) -> Option<HistoricalDay> {
    if let Some(day) = get_day(TimeshareSource::HistoricalNetwork, market, contract, trade_date) {
        return Some(day);
    }
    load_local_snapshot();
    get_day(TimeshareSource::LocalHistoricalMemoryCache, market, contract, trade_date)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn night_session_belongs_to_next_trading_day() {
        // 2026-12-21 20:59:00 +08:00
        assert_eq!(trading_date(1797857940), "2026-12-22");
        // 2026-12-22 14:59:00 +08:00
        assert_eq!(trading_date(1797857940 + 18 * 3600), "2026-12-22");
        // 2026-12-18 20:59:00 +08:00, Friday evening
        assert_eq!(trading_date(1797598740), "2026-12-21");
        assert_eq!(clock_label(1797857940), "20:59");
    }

    #[cfg(quantfalcon_local_data)]
    #[test]
    fn local_snapshot_has_four_real_days() {
        let days = load_local_snapshot();
        assert_eq!(days.len(), 4);
        let dates: Vec<_> = days.iter().map(|day| day.trade_date.as_str()).collect();
        assert_eq!(dates, ["2026-12-17", "2026-12-18", "2026-12-21", "2026-12-22"]);
        for day in &days {
            assert_eq!(day.records.len(), 347);
            assert_eq!(day.source, TimeshareSource::LocalHistoricalMemoryCache);
            assert!(day.records.iter().all(|record| record.source.close > 0.0));
        }
        assert_eq!(days[3].previous_settlement, 2111.0);
    }

    #[cfg(quantfalcon_local_data)]
    #[test]
    fn constructed_response_frames_are_stored_as_test_data() {
        let source = local_fixture!("j2701_local_reassembly_day7.bin");
        let split = 100 * 36;
        let make = |total: u16, index: u16, payload: &[u8]| {
            let length_word = 0x60 + payload.len();
            let total_frame_len = length_word + 8;
            let mut frame = vec![0u8; total_frame_len];
            frame[0..2].copy_from_slice(&0x6c3au16.to_le_bytes());
            frame[2..4].copy_from_slice(&0x423eu16.to_le_bytes());
            frame[6..8].copy_from_slice(&(length_word as u16).to_le_bytes());
            frame[0x0a..0x0c].copy_from_slice(&7u16.to_le_bytes());
            frame[0x0e..0x10].copy_from_slice(&total.to_le_bytes());
            frame[0x10..0x12].copy_from_slice(&index.to_le_bytes());
            frame[0x2c] = 3;
            frame[0x2d..0x2f].copy_from_slice(&58201u16.to_le_bytes());
            frame[0x28 + 0x13..0x28 + 0x17].copy_from_slice(&2210.0f32.to_le_bytes());
            frame[0x68..].copy_from_slice(payload);
            frame
        };
        assert!(ingest_response(&make(2, 0, &source[..split])).unwrap().is_none());
        let day = ingest_response(&make(2, 1, &source[split..])).unwrap().unwrap();
        assert_eq!(day.source, TimeshareSource::TestData);
        assert_eq!(day.trade_date, "2026-12-17");
        assert_eq!(day.previous_settlement, 2210.0);
        let original = local_fixture!("j2701_local_cache_day7.bin");
        assert_eq!(cache_bytes(&day), original);
        let found = lookup(3, 58201, "2026-12-17").unwrap();
        assert_eq!(found.source, TimeshareSource::LocalHistoricalMemoryCache);
        assert!(get_day(TimeshareSource::HistoricalNetwork, 3, 58201, "2026-12-17").is_none());
    }

    #[test]
    fn sources_remain_distinct() {
        let labels = [
            TimeshareSource::LocalFile.label(),
            TimeshareSource::MemoryCache.label(),
            TimeshareSource::HistoricalNetwork.label(),
            TimeshareSource::LivePush.label(),
            TimeshareSource::LocalHistoricalMemoryCache.label(),
            TimeshareSource::TestData.label(),
        ];
        let unique: std::collections::HashSet<_> = labels.iter().collect();
        assert_eq!(unique.len(), labels.len());
    }
}
