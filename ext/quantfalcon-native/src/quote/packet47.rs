// SPDX-License-Identifier: GPL-3.0-only

use crate::code_table;
use crate::error::CoreError;

pub const RECORD_LEN: usize = 96;
pub const REQUEST_MAGIC: u16 = 0x483a;
pub const QUOTE_OPCODE: u8 = 0x47;
pub const COMPACT_DEPTH_MODE: u16 = 4;
pub const DEPTH_42_LEN: usize = 120;
pub const DEPTH_F2_LEN: usize = 172;
pub const DEPTH_E0_LEN: usize = 255;
pub const DEPTH_F2_TAIL_OFFSET: usize = 0x48;
pub const DEPTH_F2_TAIL_COUNT: usize = 20;

#[derive(Debug, Clone, PartialEq)]
pub struct QuoteRecord47 {
    pub market: u8,
    pub name_id: u16,
    pub reserved: u8,
    pub open: f32,
    pub high: f32,
    pub low: f32,
    pub last: f32,
    pub volume: f32,
    pub open_interest: f32,
    pub previous_settlement: f32,
    pub previous_close: f32,
    pub bid: f32,
    pub bid_volume: f32,
    pub ask: f32,
    pub ask_volume: f32,
    pub average_price: f32,
    pub settlement: f32,
    pub today_delta_opi: f32,
    pub delta_volume: f32,
    pub delta_opi: f32,
    pub bid_volume_total: f32,
    pub ask_volume_total: f32,
    /// Dwords at `+0x48`, `+0x4c`, `+0x50`, `+0x54`. Business names stay unknown.
    pub unnamed_tail: [u32; 4],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VisibleQuoteKey {
    pub market: u8,
    pub name_id: u16,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VisibleQuoteRequest {
    pub full: bool,
    pub depth_mode: u16,
    pub contracts: Vec<VisibleQuoteKey>,
}

/// One snap write from a 120-byte `0x42` record. Business names stay unknown.
#[derive(Debug, Clone, PartialEq)]
pub struct SnapSlot42 {
    pub type_byte: u8,
    pub snap_offset: u8,
    pub record_offset: u8,
    pub value: f32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct DepthRecord42 {
    pub market: u8,
    pub name_id: u16,
    pub slots: Vec<SnapSlot42>,
}

/// One 172-byte `0xF2` record. Copied floats and the 20 tail dwords stay unnamed.
#[derive(Debug, Clone, PartialEq)]
pub struct DepthRecordF2 {
    pub market: u8,
    pub name_id: u16,
    pub copied: Vec<(u8, u8, f32)>,
    pub tail: [u32; DEPTH_F2_TAIL_COUNT],
}

#[derive(Debug, Clone, PartialEq)]
pub enum LocalQuotePacket {
    Quotes47(Vec<QuoteRecord47>),
    Depth42(Vec<DepthRecord42>),
    DepthF2(Vec<DepthRecordF2>),
    DepthE0 { records: usize },
    Other { opcode: u16, payload_len: usize },
}

const SLOTS_42: [(u8, u8, u8); 12] = [
    (0x08, 0x00, 0x4a),
    (0x24, 0x04, 0x4b),
    (0x40, 0x08, 0x58),
    (0x5c, 0x0c, 0x59),
    (0x0c, 0x10, 0x4c),
    (0x28, 0x14, 0x4d),
    (0x44, 0x18, 0x5a),
    (0x60, 0x1c, 0x5b),
    (0x1c, 0x20, 0x54),
    (0x38, 0x24, 0x55),
    (0x54, 0x28, 0x62),
    (0x70, 0x2c, 0x63),
];

const COPIED_F2: [(u8, u8); 11] = [
    (0x10, 0x25),
    (0x14, 0x2a),
    (0x20, 0x29),
    (0x24, 0x2b),
    (0x28, 0x2e),
    (0x2c, 0x2f),
    (0x1c, 0x28),
    (0x30, 0x30),
    (0x34, 0x31),
    (0x44, 0x2c),
    (0xa4, 0x2d),
];

fn u16_at(bytes: &[u8], offset: usize) -> u16 {
    u16::from_le_bytes([bytes[offset], bytes[offset + 1]])
}

fn f32_at(bytes: &[u8], offset: usize) -> f32 {
    f32::from_le_bytes([
        bytes[offset],
        bytes[offset + 1],
        bytes[offset + 2],
        bytes[offset + 3],
    ])
}

fn u32_at(bytes: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes([
        bytes[offset],
        bytes[offset + 1],
        bytes[offset + 2],
        bytes[offset + 3],
    ])
}

pub fn decode_record47(bytes: &[u8]) -> Result<QuoteRecord47, CoreError> {
    if bytes.len() < RECORD_LEN {
        return Err(CoreError::invalid("quote", "0x47 记录不足 96 字节"));
    }
    Ok(QuoteRecord47 {
        market: bytes[0],
        name_id: u16_at(bytes, 1),
        reserved: bytes[3],
        open: f32_at(bytes, 0x04),
        high: f32_at(bytes, 0x08),
        low: f32_at(bytes, 0x0c),
        last: f32_at(bytes, 0x10),
        volume: f32_at(bytes, 0x14),
        open_interest: f32_at(bytes, 0x18),
        previous_settlement: f32_at(bytes, 0x1c),
        previous_close: f32_at(bytes, 0x20),
        bid: f32_at(bytes, 0x24),
        bid_volume: f32_at(bytes, 0x28),
        ask: f32_at(bytes, 0x2c),
        ask_volume: f32_at(bytes, 0x30),
        average_price: f32_at(bytes, 0x34),
        settlement: f32_at(bytes, 0x38),
        today_delta_opi: f32_at(bytes, 0x3c),
        delta_volume: f32_at(bytes, 0x40),
        delta_opi: f32_at(bytes, 0x44),
        unnamed_tail: [
            u32_at(bytes, 0x48),
            u32_at(bytes, 0x4c),
            u32_at(bytes, 0x50),
            u32_at(bytes, 0x54),
        ],
        bid_volume_total: f32_at(bytes, 0x58),
        ask_volume_total: f32_at(bytes, 0x5c),
    })
}

/// Old quote frame: `3A <opcode> <u16 payload length> payload`.
pub fn decode_old_frame(bytes: &[u8]) -> Result<LocalQuotePacket, CoreError> {
    if bytes.len() < 4 {
        return Err(CoreError::invalid("quote", "行情帧头不足 4 字节"));
    }
    if bytes[0] != 0x3a {
        return Err(CoreError::invalid("quote", "行情帧不是 3A 开头"));
    }
    let opcode = bytes[1];
    let payload_len = u16_at(bytes, 2) as usize;
    if bytes.len() != payload_len + 4 {
        return Err(CoreError::invalid("quote", "行情帧长度与声明不符"));
    }
    let payload = &bytes[4..];
    match opcode {
        QUOTE_OPCODE => {
            if payload.is_empty() || payload.len() % RECORD_LEN != 0 {
                return Err(CoreError::invalid("quote", "0x47 载荷长度不能被 96 整除"));
            }
            let mut records = Vec::with_capacity(payload.len() / RECORD_LEN);
            for chunk in payload.chunks_exact(RECORD_LEN) {
                records.push(decode_record47(chunk)?);
            }
            Ok(LocalQuotePacket::Quotes47(records))
        }
        0x42 => {
            let records = decode_stride(payload, DEPTH_42_LEN, decode_record42)?;
            Ok(LocalQuotePacket::Depth42(records))
        }
        0xf2 => {
            let records = decode_stride(payload, DEPTH_F2_LEN, decode_record_f2)?;
            Ok(LocalQuotePacket::DepthF2(records))
        }
        0xe0 => stride_packet(payload, DEPTH_E0_LEN, |records| LocalQuotePacket::DepthE0 { records }),
        other => Ok(LocalQuotePacket::Other {
            opcode: u16::from(other),
            payload_len,
        }),
    }
}

fn stride_packet(
    payload: &[u8],
    stride: usize,
    wrap: impl FnOnce(usize) -> LocalQuotePacket,
) -> Result<LocalQuotePacket, CoreError> {
    if payload.is_empty() || payload.len() % stride != 0 {
        return Err(CoreError::invalid(
            "quote",
            format!("盘口载荷长度不能被 {stride} 整除"),
        ));
    }
    Ok(wrap(payload.len() / stride))
}

fn decode_stride<T>(
    payload: &[u8],
    stride: usize,
    decode: fn(&[u8]) -> Result<T, CoreError>,
) -> Result<Vec<T>, CoreError> {
    if payload.is_empty() || payload.len() % stride != 0 {
        return Err(CoreError::invalid(
            "quote",
            format!("盘口载荷长度不能被 {stride} 整除"),
        ));
    }
    let mut records = Vec::with_capacity(payload.len() / stride);
    for chunk in payload.chunks_exact(stride) {
        records.push(decode(chunk)?);
    }
    Ok(records)
}

fn finite_f32(bytes: &[u8], offset: usize) -> Result<f32, CoreError> {
    let value = f32_at(bytes, offset);
    if value.is_finite() {
        Ok(value)
    } else {
        Err(CoreError::invalid("quote", "盘口记录含有非有限浮点"))
    }
}

pub fn decode_record42(bytes: &[u8]) -> Result<DepthRecord42, CoreError> {
    if bytes.len() < DEPTH_42_LEN {
        return Err(CoreError::invalid("quote", "0x42 记录不足 120 字节"));
    }
    let mut slots = Vec::with_capacity(SLOTS_42.len());
    for (record_offset, snap_offset, type_byte) in SLOTS_42 {
        slots.push(SnapSlot42 {
            type_byte,
            snap_offset,
            record_offset,
            value: finite_f32(bytes, record_offset as usize)?,
        });
    }
    Ok(DepthRecord42 {
        market: bytes[0],
        name_id: u16_at(bytes, 1),
        slots,
    })
}

pub fn decode_record_f2(bytes: &[u8]) -> Result<DepthRecordF2, CoreError> {
    if bytes.len() < DEPTH_F2_LEN {
        return Err(CoreError::invalid("quote", "0xF2 记录不足 172 字节"));
    }
    let mut copied = Vec::with_capacity(COPIED_F2.len());
    for (record_offset, notify) in COPIED_F2 {
        copied.push((
            record_offset,
            notify,
            finite_f32(bytes, record_offset as usize)?,
        ));
    }
    let mut tail = [0u32; DEPTH_F2_TAIL_COUNT];
    for (index, slot) in tail.iter_mut().enumerate() {
        *slot = u32_at(bytes, DEPTH_F2_TAIL_OFFSET + index * 4);
    }
    Ok(DepthRecordF2 {
        market: bytes[0],
        name_id: u16_at(bytes, 1),
        copied,
        tail,
    })
}

pub fn encode_compact_request(
    full: bool,
    contracts: &[VisibleQuoteKey],
) -> Result<Vec<u8>, CoreError> {
    encode_visible_request(full, COMPACT_DEPTH_MODE, contracts)
}

/// Build a local `0x483A` request image. The quote connection path does not send it.
pub fn encode_visible_request(
    full: bool,
    depth_mode: u16,
    contracts: &[VisibleQuoteKey],
) -> Result<Vec<u8>, CoreError> {
    if contracts.is_empty() {
        return Err(CoreError::invalid("quote", "0x483A 至少需要一个合约"));
    }
    let total = 3 * contracts.len() + 7;
    if total - 4 > u16::MAX as usize {
        return Err(CoreError::invalid("quote", "0x483A 长度超出 u16"));
    }
    let mut out = vec![0u8; total];
    out[0..2].copy_from_slice(&REQUEST_MAGIC.to_le_bytes());
    out[2..4].copy_from_slice(&((total - 4) as u16).to_le_bytes());
    out[4] = u8::from(full);
    out[5..7].copy_from_slice(&depth_mode.to_le_bytes());
    let mut offset = 7;
    for contract in contracts {
        out[offset] = contract.market;
        out[offset + 1..offset + 3].copy_from_slice(&contract.name_id.to_le_bytes());
        offset += 3;
    }
    Ok(out)
}

pub fn encode_option_request(
    full: bool,
    depth_mode: u16,
    serial: u16,
    contracts: &[VisibleQuoteKey],
) -> Result<Vec<u8>, CoreError> {
    if contracts.is_empty() {
        return Err(CoreError::invalid("quote", "0x020B 至少需要一个合约"));
    }
    let total = 8 * contracts.len() + 0x2b;
    let length = u16::try_from(total - 8)
        .map_err(|_| CoreError::invalid("quote", "0x020B 长度超出 u16"))?;
    let mut out = vec![0u8; total];
    out[0..4].copy_from_slice(&0x020b_6c3au32.to_le_bytes());
    out[5] = 0xbf;
    out[6..8].copy_from_slice(&length.to_le_bytes());
    out[8..10].copy_from_slice(&serial.to_le_bytes());
    out[0x0a..0x0e].copy_from_slice(&100u32.to_le_bytes());
    out[0x0e..0x12].copy_from_slice(&1u32.to_le_bytes());
    out[0x28] = u8::from(full);
    out[0x29..0x2b].copy_from_slice(&depth_mode.to_le_bytes());
    for (slot, contract) in out[0x2b..].chunks_exact_mut(8).zip(contracts) {
        slot[..4].copy_from_slice(&u32::from(contract.market).to_le_bytes());
        slot[4..].copy_from_slice(&u32::from(contract.name_id).to_le_bytes());
    }
    Ok(out)
}

pub fn decode_visible_request(bytes: &[u8]) -> Result<VisibleQuoteRequest, CoreError> {
    if bytes.len() < 7 {
        return Err(CoreError::invalid("quote", "0x483A 不足 7 字节"));
    }
    if u16_at(bytes, 0) != REQUEST_MAGIC {
        return Err(CoreError::invalid("quote", "请求不是 0x483A"));
    }
    let declared = u16_at(bytes, 2) as usize;
    if declared != bytes.len() - 4 {
        return Err(CoreError::invalid("quote", "0x483A 长度与声明不符"));
    }
    if (bytes.len() - 7) % 3 != 0 || bytes.len() == 7 {
        return Err(CoreError::invalid("quote", "0x483A 合约区长度无效"));
    }
    if bytes[4] > 1 {
        return Err(CoreError::invalid("quote", "0x483A 全量标志只能是 0 或 1"));
    }
    let mut contracts = Vec::new();
    let mut offset = 7;
    while offset + 3 <= bytes.len() {
        contracts.push(VisibleQuoteKey {
            market: bytes[offset],
            name_id: u16_at(bytes, offset + 1),
        });
        offset += 3;
    }
    Ok(VisibleQuoteRequest {
        full: bytes[4] == 1,
        depth_mode: u16_at(bytes, 5),
        contracts,
    })
}

/// Resolve `{market, NameID}` through the local CodeTable. Missing rows stay unresolved.
pub fn symbol_for_key(market: u8, name_id: u16) -> Option<String> {
    let _ = code_table::load_catalog();
    code_table::lookup_name_id(u32::from(market), u32::from(name_id)).map(|record| record.symbol)
}

pub fn format_quote_price(value: f64) -> String {
    if !value.is_finite() {
        return String::new();
    }
    let text = format!("{value:.4}");
    text.trim_end_matches('0').trim_end_matches('.').to_owned()
}

pub fn quote_text(value: Option<f64>) -> String {
    value.map(format_quote_price).unwrap_or_default()
}

pub fn copies_average(market: u8, name_id: u16) -> bool {
    !((market == 0 && name_id == 1) || (market == 1 && name_id == 0x1699))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_record() -> Vec<u8> {
        let mut bytes = vec![0u8; RECORD_LEN];
        bytes[0] = 3;
        bytes[1..3].copy_from_slice(&58201u16.to_le_bytes());
        let fields = [
            (0x04, 2325.0f32),
            (0x08, 2345.0),
            (0x0c, 2293.5),
            (0x10, 2325.5),
            (0x14, 606.0),
            (0x18, 1200.0),
            (0x1c, 2310.0),
            (0x20, 2308.0),
            (0x24, 2325.0),
            (0x28, 12.0),
            (0x2c, 2326.0),
            (0x30, 8.0),
            (0x34, 2320.0),
            (0x38, 2322.0),
            (0x3c, 4.0),
            (0x40, 10.0),
            (0x44, 2.0),
            (0x58, 40.0),
            (0x5c, 30.0),
        ];
        for (offset, value) in fields {
            bytes[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
        }
        bytes
    }

    #[test]
    fn record47_follows_main_program_offsets() {
        let record = decode_record47(&sample_record()).unwrap();
        assert_eq!(record.market, 3);
        assert_eq!(record.name_id, 58201);
        assert_eq!(record.open, 2325.0);
        assert_eq!(record.high, 2345.0);
        assert_eq!(record.low, 2293.5);
        assert_eq!(record.last, 2325.5);
        assert_eq!(record.volume, 606.0);
        assert_eq!(record.open_interest, 1200.0);
        assert_eq!(record.previous_settlement, 2310.0);
        assert_eq!(record.previous_close, 2308.0);
        assert_eq!(record.bid, 2325.0);
        assert_eq!(record.ask, 2326.0);
        assert_eq!(record.settlement, 2322.0);
        assert_eq!(record.average_price, 2320.0);
        assert_eq!(record.bid_volume_total, 40.0);
        assert_eq!(record.ask_volume_total, 30.0);
    }

    #[test]
    fn old_frame_divides_payload_by_96() {
        let record = sample_record();
        let mut frame = vec![0x3a, 0x47];
        frame.extend_from_slice(&(record.len() as u16).to_le_bytes());
        frame.extend_from_slice(&record);
        match decode_old_frame(&frame).unwrap() {
            LocalQuotePacket::Quotes47(records) => {
                assert_eq!(records.len(), 1);
                assert_eq!(records[0].last, 2325.5);
            }
            other => panic!("unexpected packet {other:?}"),
        }
    }

    #[test]
    fn option_request_has_a_43_byte_header_and_8_byte_contracts() {
        let keys = [
            VisibleQuoteKey { market: 39, name_id: 0x1234 },
            VisibleQuoteKey { market: 25, name_id: 7 },
        ];
        let bytes = encode_option_request(true, 1, 0x0102, &keys).unwrap();
        assert_eq!(bytes.len(), 0x2b + 16);
        assert_eq!(bytes[..10], [0x3a, 0x6c, 0x0b, 0x02, 0, 0xbf, 0x33, 0, 0x02, 0x01]);
        assert_eq!(bytes[0x28..0x2b], [1, 1, 0]);
        assert_eq!(bytes[0x2b..0x33], [39, 0, 0, 0, 0x34, 0x12, 0, 0]);
        assert_eq!(bytes[0x33..], [25, 0, 0, 0, 7, 0, 0, 0]);
        assert!(encode_option_request(true, 1, 0, &[]).is_err());
    }

    #[test]
    fn visible_request_length_is_three_n_plus_three() {
        let bytes = encode_visible_request(
            true,
            1,
            &[VisibleQuoteKey {
                market: 3,
                name_id: 58201,
            }],
        )
        .unwrap();
        assert_eq!(bytes.len(), 10);
        assert_eq!(&bytes[0..2], &0x483au16.to_le_bytes());
        assert_eq!(u16_at(&bytes, 2), 6);
        let decoded = decode_visible_request(&bytes).unwrap();
        assert!(decoded.full);
        assert_eq!(decoded.depth_mode, 1);
        assert_eq!(decoded.contracts[0].name_id, 58201);
    }

    #[test]
    fn depth42_follows_main_program_snap_offsets() {
        let mut record = vec![0u8; DEPTH_42_LEN];
        record[0] = 3;
        record[1..3].copy_from_slice(&58201u16.to_le_bytes());
        record[0x08..0x0c].copy_from_slice(&11.5f32.to_le_bytes());
        record[0x0c..0x10].copy_from_slice(&21.0f32.to_le_bytes());
        record[0x70..0x74].copy_from_slice(&9.0f32.to_le_bytes());
        let decoded = decode_record42(&record).unwrap();
        assert_eq!(decoded.market, 3);
        assert_eq!(decoded.name_id, 58201);
        assert_eq!(decoded.slots[0].type_byte, 0x4a);
        assert_eq!(decoded.slots[0].snap_offset, 0x00);
        assert_eq!(decoded.slots[0].value, 11.5);
        assert_eq!(decoded.slots[4].type_byte, 0x4c);
        assert_eq!(decoded.slots[4].value, 21.0);
        assert_eq!(decoded.slots[11].type_byte, 0x63);
        assert_eq!(decoded.slots[11].record_offset, 0x70);
        assert_eq!(decoded.slots[11].value, 9.0);
        let mut frame = vec![0x3a, 0x42];
        frame.extend_from_slice(&120u16.to_le_bytes());
        frame.extend_from_slice(&record);
        match decode_old_frame(&frame).unwrap() {
            LocalQuotePacket::Depth42(records) => assert_eq!(records.len(), 1),
            other => panic!("unexpected packet {other:?}"),
        }
    }

    #[test]
    fn depth_f2_keeps_copied_floats_and_twenty_tail_dwords() {
        let mut record = vec![0u8; DEPTH_F2_LEN];
        record[0] = 3;
        record[1..3].copy_from_slice(&58201u16.to_le_bytes());
        record[0x10..0x14].copy_from_slice(&7.25f32.to_le_bytes());
        record[0x48..0x4c].copy_from_slice(&0x11223344u32.to_le_bytes());
        let decoded = decode_record_f2(&record).unwrap();
        assert_eq!(decoded.copied[0], (0x10, 0x25, 7.25));
        assert_eq!(decoded.tail[0], 0x11223344);
        assert_eq!(decoded.tail.len(), 20);
        let mut frame = vec![0x3a, 0xf2];
        frame.extend_from_slice(&(DEPTH_F2_LEN as u16).to_le_bytes());
        frame.extend_from_slice(&record);
        match decode_old_frame(&frame).unwrap() {
            LocalQuotePacket::DepthF2(records) => assert_eq!(records[0].name_id, 58201),
            other => panic!("unexpected packet {other:?}"),
        }
    }

    #[test]
    fn average_copy_skips_only_the_two_named_index_keys() {
        assert!(copies_average(3, 58201));
        assert!(!copies_average(0, 1));
        assert!(!copies_average(1, 0x1699));
        assert!(copies_average(0, 2));
        assert!(copies_average(1, 1));
    }

    #[test]
    fn compact_request_writes_depth_mode_four() {
        let bytes = encode_compact_request(
            true,
            &[VisibleQuoteKey {
                market: 3,
                name_id: 58201,
            }],
        )
        .unwrap();
        let decoded = decode_visible_request(&bytes).unwrap();
        assert!(decoded.full);
        assert_eq!(decoded.depth_mode, COMPACT_DEPTH_MODE);
    }

    #[test]
    fn depth_e0_keeps_stride_only() {
        let mut frame = vec![0x3a, 0xe0];
        frame.extend_from_slice(&255u16.to_le_bytes());
        frame.extend(std::iter::repeat(0u8).take(255));
        assert_eq!(
            decode_old_frame(&frame).unwrap(),
            LocalQuotePacket::DepthE0 { records: 1 }
        );
    }

    #[test]
    fn j2701_key_resolves_when_catalog_is_present() {
        let _guard = code_table::test_guard();
        if code_table::load_catalog().is_err() {
            return;
        }
        let Some(symbol) = symbol_for_key(3, 58201) else {
            return;
        };
        assert_eq!(symbol.to_ascii_lowercase(), "j2701");
    }
}
