// SPDX-License-Identifier: GPL-3.0-only
//! Five-level books of Tick chart points: those carried by the tick history, and
//! those recorded from live quotes. Only data the server delivered is used.

use crate::kline::Bar;
use crate::market::kline_network::TickRecord;
use std::collections::VecDeque;
use std::sync::Mutex;

/// Bid prices 1–5, bid volumes 1–5, ask prices 1–5, ask volumes 1–5.
pub type Book = [f64; 20];

const SYMBOL_CAP: usize = 8;
const SNAPSHOT_CAP: usize = 4;
const LIVE_CAP: usize = 4000;

/// Normalizes a received book. `None` when it is not a five-level book.
pub fn normalize(mut book: Book, price: f64) -> Option<Book> {
    let mut deeper = false;
    for side in [0usize, 10] {
        let mut active = 0;
        let mut previous: Option<f64> = None;
        for level in 0..5 {
            let p = book[side + level];
            let v = book[side + 5 + level];
            if !p.is_finite() || !v.is_finite() || v < 0.0 {
                return None;
            }
            if v == 0.0 {
                book[side + level] = 0.0;
                continue;
            }
            if p <= 0.0 {
                return None;
            }
            if price > 0.0 && (p - price).abs() > price.abs() * 0.5 {
                return None;
            }
            if let Some(previous) = previous {
                if (side == 0 && p > previous) || (side == 10 && p < previous) {
                    return None;
                }
            }
            previous = Some(p);
            active += 1;
            if level > 0 {
                deeper = true;
            }
        }
        if active == 0 {
            return None;
        }
    }
    // A first-level-only quote is not a five-level book.
    if !deeper {
        return None;
    }
    let bid = book[0..5].iter().copied().find(|p| *p > 0.0)?;
    let ask = book[10..15].iter().copied().find(|p| *p > 0.0)?;
    if bid > ask {
        return None;
    }
    Some(book)
}

/// Packed 101-byte tick: 17 bytes of trade data, average price at `+0x11`, then
/// the four five-element arrays of the published tick data order.
pub fn decode(record: &[u8], price: f64) -> Option<Book> {
    if record.len() != crate::market::kline_network::TICK_RECORD_SIZE {
        return None;
    }
    let book = std::array::from_fn(|index| {
        let at = 0x15 + index * 4;
        f64::from(f32::from_le_bytes(record[at..at + 4].try_into().unwrap()))
    });
    normalize(book, price)
}

pub fn from_live(quote: &crate::quote::live::LiveQuote) -> Option<Book> {
    let mut bids = quote.five_level_bids();
    let mut asks = quote.five_level_asks();
    if bids[0].0.is_none() {
        bids[0].0 = quote.bid;
    }
    if bids[0].1.is_none() {
        bids[0].1 = quote.bid_volume;
    }
    if asks[0].0.is_none() {
        asks[0].0 = quote.ask;
    }
    if asks[0].1.is_none() {
        asks[0].1 = quote.ask_volume;
    }
    let mut book = [0.0; 20];
    for (side, levels) in [(0usize, bids), (10usize, asks)] {
        for (level, (price, volume)) in levels.into_iter().enumerate() {
            book[side + level] = price.unwrap_or(0.0);
            book[side + 5 + level] = volume.unwrap_or(0.0);
        }
    }
    normalize(book, quote.last.unwrap_or(0.0))
}

#[derive(Clone, Debug)]
struct Entry {
    time: i64,
    price: f64,
    book: Option<Book>,
}

#[derive(Default)]
struct SymbolBooks {
    symbol: String,
    snapshots: VecDeque<Vec<Entry>>,
    live: VecDeque<(i64, Book)>,
}

static STORE: Mutex<VecDeque<SymbolBooks>> = Mutex::new(VecDeque::new());

fn push_live(slot: &mut SymbolBooks, quote: &crate::quote::live::LiveQuote) {
    let (Some(time), Some(book)) = (quote.time_unix, from_live(quote)) else {
        return;
    };
    if let Some((last_time, last_book)) = slot.live.back_mut() {
        if time < *last_time {
            // A new session or an out-of-order quote.
            if *last_time - time > 3600 {
                slot.live.clear();
            } else {
                return;
            }
        } else if time == *last_time {
            *last_book = book;
            return;
        } else if *last_book == book {
            return;
        }
    }
    slot.live.push_back((time, book));
    while slot.live.len() > LIVE_CAP {
        slot.live.pop_front();
    }
}

/// Records live books of contracts whose Tick chart has loaded ticks.
pub fn note_live(quote: &crate::quote::live::LiveQuote) {
    let mut store = STORE.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(slot) = store.iter_mut().find(|slot| slot.symbol.eq_ignore_ascii_case(&quote.symbol)) {
        push_live(slot, quote);
    }
}

fn live_at(live: &VecDeque<(i64, Book)>, time: i64) -> Option<Book> {
    let end = live.partition_point(|(at, _)| *at <= time);
    let (at, book) = live.get(end.checked_sub(1)?)?;
    (time - at <= 600).then_some(*book)
}

pub fn remember(symbol: &str, ticks: &[TickRecord], quote: Option<&crate::quote::live::LiveQuote>) {
    if ticks.is_empty() {
        return;
    }
    let mut store = STORE.lock().unwrap_or_else(|e| e.into_inner());
    let mut slot = store
        .iter()
        .position(|slot| slot.symbol.eq_ignore_ascii_case(symbol))
        .and_then(|at| store.remove(at))
        .unwrap_or_else(|| SymbolBooks { symbol: symbol.to_ascii_uppercase(), ..Default::default() });
    if let Some(quote) = quote {
        push_live(&mut slot, quote);
    }
    let mut entries: Vec<Entry> = ticks
        .iter()
        .filter(|tick| tick.price.is_finite() && tick.price > 0.0)
        .map(|tick| Entry {
            time: tick.time_unix,
            price: tick.price,
            book: tick.book.or_else(|| live_at(&slot.live, tick.time_unix)),
        })
        .collect();
    // The newest tick is the current market: give it the book received with it.
    if let (Some(last), Some(quote)) = (entries.last_mut(), quote) {
        if last.book.is_none() {
            if let (Some(time), Some(book)) = (quote.time_unix, from_live(quote)) {
                if (time - last.time).abs() <= 5 {
                    last.book = Some(book);
                }
            }
        }
    }
    slot.snapshots.push_front(entries);
    slot.snapshots.truncate(SNAPSHOT_CAP);
    store.push_front(slot);
    store.truncate(SYMBOL_CAP);
}

fn align(entries: &[Entry], bars: &[Bar]) -> (usize, Vec<Option<Book>>) {
    let mut out = vec![None; bars.len()];
    let mut matched = 0;
    let mut at = 0;
    for (index, bar) in bars.iter().enumerate() {
        while at < entries.len() && entries[at].time < bar.time_unix {
            at += 1;
        }
        let mut end = at;
        while end < entries.len() && entries[end].time == bar.time_unix {
            end += 1;
        }
        let found = (at..end).find(|&k| entries[k].price == bar.close).or_else(|| {
            // The newest tick takes its price from the live quote.
            (index + 1 == bars.len() && at < end).then_some(end - 1)
        });
        if let Some(k) = found {
            matched += 1;
            out[index] = entries[k].book;
            at = k + 1;
        }
    }
    (matched, out)
}

/// Books aligned with the ticks the chart sent to the formula engine.
pub fn books_for(symbol: &str, bars: &[Bar]) -> Vec<Option<Book>> {
    let store = STORE.lock().unwrap_or_else(|e| e.into_inner());
    let Some(slot) = store.iter().find(|slot| slot.symbol.eq_ignore_ascii_case(symbol)) else {
        return vec![None; bars.len()];
    };
    let mut best: Option<(usize, Vec<Option<Book>>)> = None;
    for snapshot in &slot.snapshots {
        let current = align(snapshot, bars);
        if current.0 == bars.len() {
            best = Some(current);
            break;
        }
        if best.as_ref().is_none_or(|best| current.0 > best.0) {
            best = Some(current);
        }
    }
    let mut out = best.map(|best| best.1).unwrap_or_else(|| vec![None; bars.len()]);
    for (book, bar) in out.iter_mut().zip(bars) {
        if book.is_none() {
            *book = live_at(&slot.live, bar.time_unix);
        }
    }
    out
}

/// Index into [`Book`] of a formula's book variable.
pub fn field_index(name: &str) -> Option<usize> {
    let (side, rest) = if let Some(rest) = name.strip_prefix("BID") {
        (0, rest)
    } else {
        (10, name.strip_prefix("ASK")?)
    };
    let (level, volume) = match rest.strip_suffix("VOL") {
        Some(level) => (level, 5),
        None => (rest, 0),
    };
    let level: usize = level.parse().ok()?;
    (1..=5).contains(&level).then(|| side + volume + level - 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    pub(crate) fn record(time: i32, price: f32) -> Vec<u8> {
        let mut bytes = vec![0u8; 101];
        bytes[0..4].copy_from_slice(&time.to_le_bytes());
        bytes[4..8].copy_from_slice(&price.to_le_bytes());
        bytes[17..21].copy_from_slice(&price.to_le_bytes());
        for level in 0..5 {
            let values = [
                (21, price - 1.0 - level as f32),
                (41, 10.0),
                (61, price + 1.0 + level as f32),
                (81, 20.0),
            ];
            for (start, value) in values {
                let at = start + level * 4;
                bytes[at..at + 4].copy_from_slice(&value.to_le_bytes());
            }
        }
        bytes
    }

    #[test]
    fn wtd_draws_both_channels_from_received_five_level_ticks() {
        let mut bytes = Vec::new();
        for i in 0..40 {
            bytes.extend(record(1_798_000_000 + i, 100.0 + i as f32));
        }
        let ticks = crate::market::kline_network::decode_tick_records(&bytes).unwrap();
        assert_eq!(ticks[0].book.unwrap()[0], 99.0);
        remember("WTDTEST", &ticks, None);
        let bars: Vec<Bar> = ticks
            .iter()
            .map(|tick| Bar {
                time_unix: tick.time_unix,
                open: tick.price,
                high: tick.price,
                low: tick.price,
                close: tick.price,
                volume: 1.0,
                open_interest: 0.0,
                settlement: 0.0,
            })
            .collect();
        let source = include_str!("../formula/趋势分析/WTD.XTRD");
        let code = source.split("<CODE>").nth(1).unwrap().split("</CODE>").next().unwrap();
        let params = vec![("M".to_string(), 30.0), ("N".to_string(), 5.0)];
        let books = books_for("wtdtest", &bars);
        let lines: Vec<_> = crate::formula::execute_on_ticks(code, &bars, "WTDTEST", &params, books)
            .unwrap()
            .into_iter()
            .filter(|line| line.output)
            .collect();
        assert_eq!(lines.len(), 3);
        let middle = lines[0].values[39].unwrap();
        assert!((lines[1].values[39].unwrap() - (middle + 3.0)).abs() < 1e-6);
        assert!((lines[2].values[39].unwrap() - (middle - 3.0)).abs() < 1e-6);
        assert!(!lines[1].colors[39].is_empty());

        let empty: Vec<_> =
            crate::formula::execute_on_ticks(code, &bars, "WTDTEST", &params, vec![None; bars.len()])
                .unwrap()
                .into_iter()
                .filter(|line| line.output)
                .collect();
        assert!(empty[0].values[39].is_some());
        assert!(empty[1].values.iter().all(Option::is_none));
        assert!(empty[2].values.iter().all(Option::is_none));
    }

    #[test]
    fn ticks_without_five_levels_have_no_book() {
        let mut bytes = record(1_798_000_000, 100.0);
        for byte in &mut bytes[17..] {
            *byte = 0;
        }
        let ticks = crate::market::kline_network::decode_tick_records(&bytes).unwrap();
        assert_eq!(ticks[0].book, None);
        let compact = crate::market::kline_network::decode_compact_tick_records(&bytes[..17]).unwrap();
        assert_eq!(compact[0].book, None);

        let mut first_only = [0.0; 20];
        first_only[0] = 99.0;
        first_only[5] = 1.0;
        first_only[10] = 101.0;
        first_only[15] = 1.0;
        assert_eq!(normalize(first_only, 100.0), None);
        assert_eq!(field_index("ASK5VOL"), Some(19));
        assert_eq!(field_index("BID1"), Some(0));
    }
}
