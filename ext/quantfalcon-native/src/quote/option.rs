// SPDX-License-Identifier: GPL-3.0-only

use super::live::LiveQuote;

pub const SNAPSHOT_TYPE: u16 = 0x420b;
const SNAPSHOT_CLASS: u16 = 100;
const RECORDS_AT: usize = 0x28;
const RECORD_LEN: usize = 0x221;

/// Five-byte types of the option values, kept in `LiveQuote::dynamic`.
pub const DELTA: u8 = 0x8f;
pub const GAMMA: u8 = 0x90;
pub const THETA: u8 = 0x91;
pub const VEGA: u8 = 0x92;
pub const RHO: u8 = 0x93;
pub const THEORY: u8 = 0x94;
pub const IMPLIED_VOLATILITY: u8 = 0x99;
pub const HISTORICAL_VOLATILITY: u8 = 0xad;

pub fn snapshot_records(frame: &[u8]) -> Option<impl Iterator<Item = (u8, u16, &[u8])>> {
    if frame.len() < RECORDS_AT || u16::from_le_bytes([frame[0x0a], frame[0x0b]]) != SNAPSHOT_CLASS {
        return None;
    }
    Some(frame[RECORDS_AT..].chunks_exact(RECORD_LEN).filter_map(|record| {
        let word = |at: usize| u32::from_le_bytes([record[at], record[at + 1], record[at + 2], record[at + 3]]);
        Some((u8::try_from(word(0)).ok()?, u16::try_from(word(4)).ok()?, record))
    }))
}

pub fn apply_snapshot(quote: &mut LiveQuote, record: &[u8]) {
    let single = |at: usize| {
        let mut raw = [0u8; 8];
        raw.copy_from_slice(&record[at..at + 8]);
        Some(f64::from_le_bytes(raw) as f32).filter(|value| value.is_finite())
    };
    let value = |at: usize| single(at).map(f64::from);
    let float = |at: usize| {
        let raw = [record[at], record[at + 1], record[at + 2], record[at + 3]];
        Some(f64::from(f32::from_le_bytes(raw))).filter(|value| value.is_finite())
    };
    quote.bid = value(0x08);
    quote.bid_volume = value(0x44);
    quote.ask = value(0x80);
    quote.ask_volume = value(0xbc);
    quote.bid2 = value(0x14);
    quote.bid2_volume = value(0x50);
    quote.ask2 = value(0x8c);
    quote.ask2_volume = value(0xc8);
    for level in 0..5usize {
        let step = level * 12;
        let code = level as u8 * 2;
        for (kind, at) in [(0xc8, 0x08), (0xc9, 0x44), (0xd2, 0x80), (0xd3, 0xbc)] {
            if let Some(value) = single(at + step) {
                quote.five_level.insert(kind + code, value);
            }
        }
    }
    quote.volume = value(0x104);
    quote.open_interest = value(0x110);
    quote.today_delta_opi = value(0x110).zip(value(0x11c)).map(|(now, before)| now - before);
    quote.rise_limit = value(0x128);
    quote.fall_limit = value(0x134);
    quote.high = value(0x140);
    quote.low = value(0x14c);
    quote.open = value(0x158);
    quote.previous_close = value(0x170);
    quote.settlement = value(0x17c);
    quote.previous_settlement = value(0x188);
    quote.average_price = value(0x1dc);
    quote.delta_volume = float(0x20c);
    quote.outer_volume = float(0x210);
    quote.inner_volume = float(0x214);
    for (kind, at) in [
        (THEORY, 0x194),
        (DELTA, 0x1a0),
        (GAMMA, 0x1ac),
        (THETA, 0x1b8),
        (VEGA, 0x1c4),
        (RHO, 0x1d0),
        (IMPLIED_VOLATILITY, 0x1e8),
    ] {
        if let Some(value) = single(at) {
            quote.dynamic.insert(kind, value);
        }
    }
    quote.note_last(value(0xf8));
    quote.refresh_direction();
}

/// Stores a five-byte change of an option. The last price (`0x03`) and the
/// values kept in `dynamic` are stored by the caller.
pub fn apply_change(quote: &mut LiveQuote, kind: u8, value: f32) {
    if !value.is_finite() {
        return;
    }
    let slot = match kind {
        0x02 => &mut quote.open,
        0x04 => &mut quote.high,
        0x05 => &mut quote.low,
        0x06 => &mut quote.bid,
        0x07 => &mut quote.bid_volume,
        0x08 => &mut quote.ask,
        0x09 => &mut quote.ask_volume,
        0x12 => &mut quote.volume,
        0x13 => &mut quote.open_interest,
        0x14 => &mut quote.settlement,
        0x15 => &mut quote.previous_close,
        0x16 => &mut quote.previous_settlement,
        0x17 => &mut quote.today_delta_opi,
        0x1a => &mut quote.average_price,
        _ => return,
    };
    if value > 0.0 || matches!(kind, 0x06..=0x09 | 0x13 | 0x17) {
        *slot = Some(f64::from(value));
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Valuation {
    pub intrinsic: f64,
    pub time_value: f64,
    pub premium: f64,
    pub moneyness: f64,
    pub leverage: f64,
}

/// `price` and `underlying` are the prices to use: the last one, or the base of
/// the day before without a trade. `None` without a price of the underlying.
pub fn valuation(call: bool, strike: f64, price: f64, underlying: f64) -> Option<Valuation> {
    if strike <= 0.0 || underlying <= 0.0 {
        return None;
    }
    let inside = if call { underlying - strike } else { strike - underlying };
    let intrinsic = inside.max(0.0);
    let premium = if call { strike + price - underlying } else { underlying - (strike - price) };
    Some(Valuation {
        intrinsic,
        time_value: price - intrinsic,
        premium: premium / underlying * 100.0,
        moneyness: inside / strike * 100.0,
        leverage: if price > 0.0 { underlying / price } else { 0.0 },
    })
}

pub fn price_or_base(quote: &LiveQuote, close_base: bool) -> Option<f64> {
    let base = if close_base { quote.previous_close } else { quote.previous_settlement };
    quote.last.filter(|last| *last != 0.0).or(base)
}

pub fn underlying_uses_close(option_market: u32) -> bool {
    matches!(option_market, 29 | 32 | 45)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(records: &[(u32, u32)]) -> Vec<u8> {
        let mut out = vec![0u8; RECORDS_AT];
        out[..4].copy_from_slice(&[0x3a, 0x6c, 0x0b, 0x42]);
        out[0x0a] = 100;
        for (index, (market, name_id)) in records.iter().enumerate() {
            let mut record = vec![0u8; RECORD_LEN];
            record[..4].copy_from_slice(&market.to_le_bytes());
            record[4..8].copy_from_slice(&name_id.to_le_bytes());
            for at in (0x08..0x20c).step_by(12) {
                let value = (index * 1000 + at) as f64;
                record[at..at + 8].copy_from_slice(&value.to_le_bytes());
            }
            record[0x20c..0x210].copy_from_slice(&22.0f32.to_le_bytes());
            out.extend_from_slice(&record);
        }
        out
    }

    #[test]
    fn snapshot_fields_follow_the_original_offsets() {
        let bytes = frame(&[(45, 10639), (25, 46636)]);
        let records: Vec<_> = snapshot_records(&bytes).unwrap().collect();
        assert_eq!(records.iter().map(|row| (row.0, row.1)).collect::<Vec<_>>(), [(45, 10639), (25, 46636)]);
        let mut quote = LiveQuote::new("X".into(), 25, 46636);
        apply_snapshot(&mut quote, records[1].2);
        assert_eq!(quote.bid, Some(1008.0));
        assert_eq!(quote.ask_volume, Some(1188.0));
        assert_eq!(quote.last, Some(1248.0));
        assert_eq!(quote.volume, Some(1260.0));
        assert_eq!(quote.today_delta_opi, Some(-12.0));
        assert_eq!(quote.previous_close, Some(1368.0));
        assert_eq!(quote.previous_settlement, Some(1392.0));
        assert_eq!(quote.delta_volume, Some(22.0));
        assert_eq!(quote.dynamic[&DELTA], 1416.0);
        assert_eq!(quote.dynamic[&IMPLIED_VOLATILITY], 1488.0);
        assert_eq!(quote.five_level[&0xcc], 1032.0);
    }

    #[test]
    fn other_classes_and_short_frames_have_no_records() {
        let mut bytes = frame(&[(45, 1)]);
        bytes[0x0a] = 2;
        assert!(snapshot_records(&bytes).is_none());
        assert!(snapshot_records(&bytes[..20]).is_none());
        bytes[0x0a] = 100;
        assert_eq!(snapshot_records(&bytes[..bytes.len() - 1]).unwrap().count(), 0);
    }

    #[test]
    fn changes_keep_the_day_values_over_zero() {
        let mut quote = LiveQuote::new("X".into(), 25, 1);
        apply_change(&mut quote, 0x12, 30.0);
        apply_change(&mut quote, 0x12, 0.0);
        apply_change(&mut quote, 0x13, 7.0);
        apply_change(&mut quote, 0x06, 5.5);
        apply_change(&mut quote, 0x06, 0.0);
        assert_eq!(quote.volume, Some(30.0));
        assert_eq!(quote.open_interest, Some(7.0));
        assert_eq!(quote.bid, Some(0.0));
    }

    #[test]
    fn valuation_of_a_call_and_a_put() {
        let call = valuation(true, 100.0, 8.0, 105.0).unwrap();
        assert_eq!((call.intrinsic, call.time_value, call.moneyness), (5.0, 3.0, 5.0));
        assert!((call.premium - 3.0 / 105.0 * 100.0).abs() < 1e-9);
        assert_eq!(call.leverage, 105.0 / 8.0);
        let put = valuation(false, 100.0, 2.0, 105.0).unwrap();
        assert_eq!((put.intrinsic, put.time_value, put.moneyness), (0.0, 2.0, -5.0));
        assert!((put.premium - 7.0 / 105.0 * 100.0).abs() < 1e-9);
        assert!(valuation(true, 100.0, 8.0, 0.0).is_none());
    }
}
