// SPDX-License-Identifier: GPL-3.0-only

pub const SOURCE_RECORD_SIZE: usize = 36;
pub const CACHE_RECORD_SIZE: usize = 37;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SourceRecord {
    pub time_unix: i32,
    /// `+0x04`, same position as open in the local minute K-line layout.
    pub open: f32,
    pub close: f32,
    /// `+0x0c`, same position as high in the local minute K-line layout.
    pub high: f32,
    /// `+0x10`, same position as low in the local minute K-line layout.
    pub low: f32,
    pub volume: f32,
    /// `+0x18`.
    pub field_unknown_18: f32,
    pub field_1c_average_line: f32,
    /// `+0x20`.
    pub field_unknown_20: f32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CacheRecord {
    pub source: SourceRecord,
    /// `+0x24`.
    pub flag: u8,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RecordError {
    LengthNotMultiple { length: usize, record_size: usize },
}

fn f32_at(bytes: &[u8], offset: usize) -> f32 {
    f32::from_le_bytes(bytes[offset..offset + 4].try_into().unwrap())
}

pub fn parse_source_record(bytes: &[u8]) -> SourceRecord {
    SourceRecord {
        time_unix: i32::from_le_bytes(bytes[0..4].try_into().unwrap()),
        open: f32_at(bytes, 0x04),
        close: f32_at(bytes, 0x08),
        high: f32_at(bytes, 0x0c),
        low: f32_at(bytes, 0x10),
        volume: f32_at(bytes, 0x14),
        field_unknown_18: f32_at(bytes, 0x18),
        field_1c_average_line: f32_at(bytes, 0x1c),
        field_unknown_20: f32_at(bytes, 0x20),
    }
}

pub fn parse_source_records(bytes: &[u8]) -> Result<Vec<SourceRecord>, RecordError> {
    if bytes.len() % SOURCE_RECORD_SIZE != 0 {
        return Err(RecordError::LengthNotMultiple { length: bytes.len(), record_size: SOURCE_RECORD_SIZE });
    }
    Ok(bytes.chunks_exact(SOURCE_RECORD_SIZE).map(parse_source_record).collect())
}

pub fn parse_cache_records(bytes: &[u8]) -> Result<Vec<CacheRecord>, RecordError> {
    if bytes.len() % CACHE_RECORD_SIZE != 0 {
        return Err(RecordError::LengthNotMultiple { length: bytes.len(), record_size: CACHE_RECORD_SIZE });
    }
    Ok(bytes
        .chunks_exact(CACHE_RECORD_SIZE)
        .map(|record| CacheRecord { source: parse_source_record(&record[..SOURCE_RECORD_SIZE]), flag: record[0x24] })
        .collect())
}

pub fn flag_from_comparison(xmm1: f32, xmm2: f32) -> u8 {
    if xmm2 > xmm1 {
        0
    } else if xmm1 > xmm2 {
        1
    } else {
        2
    }
}

pub fn to_cache_record(source: SourceRecord) -> CacheRecord {
    CacheRecord { flag: flag_from_comparison(source.open, source.close), source }
}

pub fn encode_cache_record(record: &CacheRecord) -> [u8; CACHE_RECORD_SIZE] {
    let mut out = [0u8; CACHE_RECORD_SIZE];
    let s = &record.source;
    out[0..4].copy_from_slice(&s.time_unix.to_le_bytes());
    for (index, value) in [
        s.open,
        s.close,
        s.high,
        s.low,
        s.volume,
        s.field_unknown_18,
        s.field_1c_average_line,
        s.field_unknown_20,
    ]
    .into_iter()
    .enumerate()
    {
        let offset = 4 + index * 4;
        out[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
    }
    out[0x24] = record.flag;
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const SOURCE_DAY7: &[u8] = local_fixture!("j2701_local_reassembly_day7.bin");
    const CACHE_DAY7: &[u8] = local_fixture!("j2701_local_cache_day7.bin");
    const CACHE_DAY10: &[u8] = local_fixture!("j2701_local_cache_day10.bin");

    #[cfg(quantfalcon_local_data)]
    #[test]
    fn parses_local_reassembly_records() {
        let records = parse_source_records(SOURCE_DAY7).unwrap();
        assert_eq!(records.len(), 347);
        assert_eq!(records[0].time_unix, 1797425940);
        assert_eq!(records[1].open, 2205.0);
        assert_eq!(records[1].close, 2205.0);
        assert_eq!(records[1].high, 2209.5);
        assert_eq!(records[1].low, 2200.0);
        assert_eq!(records[1].volume, 979.0);
        assert_eq!(records[1].time_unix - records[0].time_unix, 60);
    }

    #[test]
    fn conversion_matches_local_cache_byte_for_byte() {
        let source = parse_source_records(SOURCE_DAY7).unwrap();
        let converted: Vec<u8> = source.iter().flat_map(|record| encode_cache_record(&to_cache_record(*record))).collect();
        assert_eq!(converted, CACHE_DAY7);
    }

    #[test]
    fn flag_matches_local_cache_for_latest_day() {
        for record in parse_cache_records(CACHE_DAY10).unwrap() {
            assert_eq!(record.flag, flag_from_comparison(record.source.open, record.source.close));
        }
    }

    #[test]
    fn rejects_partial_record() {
        assert!(parse_source_records(&[0; 35]).is_err());
        assert!(parse_cache_records(&[0; 36]).is_err());
    }
}
