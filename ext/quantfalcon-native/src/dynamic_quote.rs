// SPDX-License-Identifier: GPL-3.0-only

use crate::error::CoreError;

pub const RECORD_LEN: usize = 5;
pub const FIVE_LEVEL_CAP: usize = 40;

#[derive(Debug, Clone, PartialEq)]
pub struct SnapField {
    pub type_byte: u8,
    pub name: &'static str,
    pub offset: u8,
    pub value: f32,
    pub delta: Option<f32>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct FiveLevelRecord {
    pub type_byte: u8,
    pub name: &'static str,
    pub slot_offset: u32,
    pub value: f32,
    pub truncated: i32,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct ParsedDynamicQuote {
    pub snap: Vec<SnapField>,
    pub five_level: Vec<FiveLevelRecord>,
    pub other: Vec<(u8, f32)>,
}

pub fn snap_meta(type_byte: u8) -> Option<(&'static str, u8, bool)> {
    Some(match type_byte {
        0x03 => ("NEW", 0x1c, false),
        0x4a => ("FIELD_UNKNOWN_4A", 0x00, true),
        0x4b => ("FIELD_UNKNOWN_4B", 0x04, true),
        0x58 => ("FIELD_UNKNOWN_58", 0x08, true),
        0x59 => ("FIELD_UNKNOWN_59", 0x0c, true),
        0x4c => ("FIELD_UNKNOWN_4C", 0x10, true),
        0x4d => ("FIELD_UNKNOWN_4D", 0x14, true),
        0x5a => ("FIELD_UNKNOWN_5A", 0x18, true),
        0x5b => ("FIELD_UNKNOWN_5B", 0x1c, true),
        0x54 => ("FIELD_UNKNOWN_54", 0x20, false),
        0x55 => ("FIELD_UNKNOWN_55", 0x24, false),
        0x62 => ("FIELD_UNKNOWN_62", 0x28, false),
        0x63 => ("FIELD_UNKNOWN_63", 0x2c, false),
        0x1b => ("FIELD_UNKNOWN_1B", 0xa4, false),
        0x47 => ("FIELD_UNKNOWN_47", 0xe8, false),
        0x76 => ("FIELD_UNKNOWN_76", 0xc8, false),
        0x77 => ("FIELD_UNKNOWN_77", 0xcc, false),
        0x78 => ("FIELD_UNKNOWN_78", 0xd0, false),
        0x80 => ("FIELD_UNKNOWN_80", 0xd4, false),
        0x81 => ("FIELD_UNKNOWN_81", 0xd8, false),
        0x82 => ("FIELD_UNKNOWN_82", 0xdc, false),
        0xf1 => ("FIELD_UNKNOWN_F1", 0xf0, false),
        0xf2 => ("FIELD_UNKNOWN_F2", 0xec, false),
        0x85 => ("RISELIMIT", 0xe0, false),
        0x86 => ("FALLLIMIT", 0xe4, false),
        _ => return None,
    })
}

fn five_level_meta(type_byte: u8) -> Option<(&'static str, u32)> {
    Some(match type_byte {
        0xc8 => ("FIELD_UNKNOWN_C8", 0x40d98),
        0xc9 => ("FIELD_UNKNOWN_C9", 0x40d9c),
        0xca => ("FIELD_UNKNOWN_CA", 0x40da0),
        0xcb => ("FIELD_UNKNOWN_CB", 0x40da4),
        0xcc => ("FIELD_UNKNOWN_CC", 0x40da8),
        0xcd => ("FIELD_UNKNOWN_CD", 0x40dac),
        0xce => ("FIELD_UNKNOWN_CE", 0x40db0),
        0xcf => ("FIELD_UNKNOWN_CF", 0x40db4),
        0xd0 => ("FIELD_UNKNOWN_D0", 0x40db8),
        0xd1 => ("FIELD_UNKNOWN_D1", 0x40dbc),
        0xd2 => ("FIELD_UNKNOWN_D2", 0x40dc4),
        0xd3 => ("FIELD_UNKNOWN_D3", 0x40dc8),
        0xd4 => ("FIELD_UNKNOWN_D4", 0x40dcc),
        0xd5 => ("FIELD_UNKNOWN_D5", 0x40dd0),
        0xd6 => ("FIELD_UNKNOWN_D6", 0x40dd4),
        0xd7 => ("FIELD_UNKNOWN_D7", 0x40dd8),
        0xd8 => ("FIELD_UNKNOWN_D8", 0x40ddc),
        0xd9 => ("FIELD_UNKNOWN_D9", 0x40de0),
        0xda => ("FIELD_UNKNOWN_DA", 0x40de4),
        0xdb => ("FIELD_UNKNOWN_DB", 0x40de8),
        0xdc => ("FIELD_UNKNOWN_DC", 0x40f14),
        0xdd => ("FIELD_UNKNOWN_DD", 0x40f18),
        _ => return None,
    })
}

fn read_f32_le(bytes: &[u8]) -> f32 {
    f32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]])
}

pub fn parse_records(bytes: &[u8]) -> Result<ParsedDynamicQuote, CoreError> {
    if bytes.len() % RECORD_LEN != 0 {
        return Err(CoreError::invalid(
            "quote",
            "动态行情记录长度必须是 5 的倍数",
        ));
    }
    let mut parsed = ParsedDynamicQuote::default();
    let count = bytes.len() / RECORD_LEN;
    for index in 0..count {
        let rec = &bytes[index * RECORD_LEN..(index + 1) * RECORD_LEN];
        let type_byte = rec[0];
        let value = read_f32_le(&rec[1..]);
        if !value.is_finite() {
            return Err(CoreError::invalid("quote", "动态行情记录含有非有限浮点"));
        }
        if let Some((name, slot_offset)) = five_level_meta(type_byte) {
            if value >= 0.0 {
                if parsed.five_level.len() >= FIVE_LEVEL_CAP {
                    return Err(CoreError::invalid(
                        "quote",
                        "接收盘口五档买卖量数组长度不足",
                    ));
                }
                parsed.five_level.push(FiveLevelRecord {
                    type_byte,
                    name,
                    slot_offset,
                    value,
                    truncated: value as i32,
                });
            }
        }
        if five_level_meta(type_byte).is_none() && snap_meta(type_byte).is_none() {
            parsed.other.push((type_byte, value));
        }
        if let Some((name, offset, has_delta)) = snap_meta(type_byte) {
            if let Some(existing) = parsed.snap.iter_mut().find(|row| row.type_byte == type_byte) {
                if existing.value.to_bits() != value.to_bits() {
                    existing.delta = if has_delta {
                        Some(value - existing.value)
                    } else {
                        None
                    };
                    existing.value = value;
                }
            } else {
                parsed.snap.push(SnapField {
                    type_byte,
                    name,
                    offset,
                    value,
                    delta: None,
                });
            }
        }
    }
    Ok(parsed)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rec(type_byte: u8, value: f32) -> [u8; 5] {
        let mut out = [0u8; 5];
        out[0] = type_byte;
        out[1..].copy_from_slice(&value.to_le_bytes());
        out
    }

    #[test]
    fn writes_confirmed_snap_offsets_without_naming_prices() {
        let mut bytes = Vec::new();
        bytes.extend_from_slice(&rec(0x4a, 12.5));
        bytes.extend_from_slice(&rec(0x4b, 3.0));
        let parsed = parse_records(&bytes).unwrap();
        assert_eq!(parsed.snap[0].name, "FIELD_UNKNOWN_4A");
        assert_eq!(parsed.snap[0].offset, 0x00);
        assert_eq!(parsed.snap[0].value, 12.5);
        assert_eq!(parsed.snap[1].offset, 0x04);
        assert!(parsed.five_level.is_empty());
    }

    #[test]
    fn collects_five_level_types_as_unnamed_slots() {
        let parsed = parse_records(&rec(0xc8, 9.7)).unwrap();
        assert_eq!(parsed.five_level.len(), 1);
        assert_eq!(parsed.five_level[0].name, "FIELD_UNKNOWN_C8");
        assert_eq!(parsed.five_level[0].slot_offset, 0x40d98);
        assert_eq!(parsed.five_level[0].truncated, 9);
    }

    #[test]
    fn rejects_odd_length_and_negative_five_level() {
        assert!(parse_records(&[0x4a, 0, 0]).is_err());
        let parsed = parse_records(&rec(0xc8, -1.0)).unwrap();
        assert!(parsed.five_level.is_empty());
    }

    #[test]
    fn keeps_week_speed_and_capital_records() {
        let mut bytes = Vec::new();
        bytes.extend_from_slice(&rec(0x76, 3800.0));
        bytes.extend_from_slice(&rec(0x47, 0.0002));
        bytes.extend_from_slice(&rec(0xf1, 176_012_000_000.0));
        let parsed = parse_records(&bytes).unwrap();
        assert_eq!(parsed.snap.len(), 3);
        assert_eq!(parsed.snap[0].type_byte, 0x76);
        assert_eq!(parsed.snap[1].value, 0.0002);
        assert_eq!(parsed.snap[2].offset, 0xf0);
    }

    #[test]
    fn keeps_last_price_record() {
        let parsed = parse_records(&rec(0x03, 3844.4)).unwrap();
        assert_eq!(parsed.snap[0].name, "NEW");
        assert_eq!(parsed.snap[0].offset, 0x1c);
        assert_eq!(parsed.snap[0].value, 3844.4);
    }

    #[test]
    fn keeps_rise_and_fall_limit_records() {
        let mut bytes = Vec::new();
        bytes.extend_from_slice(&rec(0x85, 4200.0));
        bytes.extend_from_slice(&rec(0x86, 3600.0));
        let parsed = parse_records(&bytes).unwrap();
        assert_eq!(parsed.snap[0].name, "RISELIMIT");
        assert_eq!(parsed.snap[0].offset, 0xe0);
        assert_eq!(parsed.snap[1].name, "FALLLIMIT");
        assert_eq!(parsed.snap[1].offset, 0xe4);
    }
}
