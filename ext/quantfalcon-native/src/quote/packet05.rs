// SPDX-License-Identifier: GPL-3.0-only

use crate::error::CoreError;

pub const OPCODE: u8 = 0x05;
pub const TIMED_SUBTYPE: u8 = 0x39;
pub const RECORD_LEN: usize = 0x9d;

#[derive(Debug, Clone, PartialEq)]
pub struct TimedQuote {
    pub market: u8,
    pub name_id: u16,
    pub time_unix: i32,
    pub open: f32,
    pub last: f32,
    pub high: f32,
    pub low: f32,
    pub volume: f32,
    pub open_interest: f32,
}

pub fn decode_timed_frame(bytes: &[u8]) -> Result<Option<Vec<TimedQuote>>, CoreError> {
    if bytes.len() < 5 || bytes[0] != 0x3a || bytes[1] != OPCODE {
        return Err(CoreError::invalid("quote", "定时行情帧不是 3A 05"));
    }
    let payload_len = u16::from_le_bytes([bytes[2], bytes[3]]) as usize;
    if bytes.len() != payload_len + 4 {
        return Err(CoreError::invalid("quote", "0x05 帧长度与声明不符"));
    }
    if bytes[4] != TIMED_SUBTYPE {
        return Ok(None);
    }
    if payload_len < 1 || (payload_len - 1) % RECORD_LEN != 0 {
        return Err(CoreError::invalid("quote", "0x39 载荷长度不能分成 157 字节记录"));
    }
    let count = (payload_len - 1) / RECORD_LEN;
    let mut records = Vec::with_capacity(count);
    for index in 0..count {
        let start = 5 + index * RECORD_LEN;
        records.push(decode_record(&bytes[start..start + RECORD_LEN])?);
    }
    Ok(Some(records))
}

fn decode_record(bytes: &[u8]) -> Result<TimedQuote, CoreError> {
    if bytes.len() < RECORD_LEN {
        return Err(CoreError::invalid("quote", "0x39 记录不足 157 字节"));
    }
    Ok(TimedQuote {
        market: bytes[0],
        name_id: u16::from_le_bytes([bytes[2], bytes[3]]),
        time_unix: i32::from_le_bytes(bytes[0x0d..0x11].try_into().unwrap()),
        open: f32_at(bytes, 0x19),
        last: f32_at(bytes, 0x1d),
        high: f32_at(bytes, 0x21),
        low: f32_at(bytes, 0x25),
        volume: f32_at(bytes, 0x59),
        open_interest: f32_at(bytes, 0x5d),
    })
}

fn f32_at(bytes: &[u8], offset: usize) -> f32 {
    f32::from_le_bytes(bytes[offset..offset + 4].try_into().unwrap())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn timed_snapshot_reads_confirmed_offsets() {
        let mut record = vec![0u8; RECORD_LEN];
        record[0] = 3;
        record[2..4].copy_from_slice(&58201u16.to_le_bytes());
        record[0x0d..0x11].copy_from_slice(&1_700_000_000i32.to_le_bytes());
        record[0x19..0x1d].copy_from_slice(&2105.0f32.to_le_bytes());
        record[0x1d..0x21].copy_from_slice(&2111.0f32.to_le_bytes());
        record[0x21..0x25].copy_from_slice(&2131.0f32.to_le_bytes());
        record[0x25..0x29].copy_from_slice(&2105.0f32.to_le_bytes());
        record[0x59..0x5d].copy_from_slice(&5247.0f32.to_le_bytes());
        record[0x5d..0x61].copy_from_slice(&7887.0f32.to_le_bytes());
        let mut frame = vec![0x3a, 0x05];
        let payload_len = (1 + RECORD_LEN) as u16;
        frame.extend_from_slice(&payload_len.to_le_bytes());
        frame.push(TIMED_SUBTYPE);
        frame.extend_from_slice(&record);
        let decoded = decode_timed_frame(&frame).unwrap().unwrap();
        assert_eq!(decoded.len(), 1);
        assert_eq!(decoded[0].market, 3);
        assert_eq!(decoded[0].name_id, 58201);
        assert_eq!(decoded[0].time_unix, 1_700_000_000);
        assert_eq!(decoded[0].last, 2111.0);
        assert_eq!(decoded[0].open_interest, 7887.0);
    }

    #[test]
    fn other_subtype_is_left_unparsed() {
        let frame = [0x3a, 0x05, 0x01, 0x00, 0x01];
        assert_eq!(decode_timed_frame(&frame).unwrap(), None);
    }
}
