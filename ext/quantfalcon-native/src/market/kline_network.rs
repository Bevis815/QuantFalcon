// SPDX-License-Identifier: GPL-3.0-only

use crate::kline::{Bar, Period};
use crate::market::minute_record::{SOURCE_RECORD_SIZE, parse_source_record, parse_source_records};
use crate::market::minute_response::{self, MinuteResponse};

pub const REQUEST_LENGTH_WORD: u16 = 0x62;
pub const REQUEST_FRAME_LEN: usize = 0x66;
pub const KLINE_RESPONSE_TYPE: u16 = 0x4202;
pub const DAY_RESPONSE_TYPE: u16 = 0x4239;
pub const MINUTE_REQUEST_TYPE: u16 = 0x029d;
pub const MINUTE_RESPONSE_TYPE: u16 = 0x429d;
pub const MINUTE_REQUEST_LENGTH_WORD: u16 = 0x40;
pub const MINUTE_REQUEST_FRAME_LEN: usize = 0x48;
pub const MINUTE_RECORD_SIZE: usize = 0x24;
pub const DAY_RECORD_SIZE: usize = 0x25;
pub const REJECT_MARKET: u8 = 0x40;
pub const CHANNEL_KEY2_MARKETS: [u8; 13] = [39, 25, 26, 31, 21, 45, 29, 32, 34, 41, 48, 42, 14];
pub const END_TIME_SLACK: i32 = 0x3f480;
pub const DAY_END_TIME_SLACK: i32 = 0x15180;
pub const DEFAULT_BAR_COUNT: i32 = 600;
pub const MINUTE_BAR_CAP: i32 = 800;
pub const DAY_BAR_CAP: i32 = 7999;

pub fn minute_continue_time(first_bar_unix: i32) -> i32 {
    first_bar_unix.saturating_sub(1)
}
pub const TICK_RESPONSE_TYPE: u16 = 0x423d;
pub const TIMESHARE_RESPONSE_TYPE: u16 = 0x423e;
pub const TICK_REQUEST_LENGTH_WORD: u16 = 0x60;
pub const TICK_REQUEST_FRAME_LEN: usize = 0x68;
pub const TIMESHARE_REQUEST_LENGTH_WORD: u16 = 0x40;
pub const TIMESHARE_REQUEST_FRAME_LEN: usize = 0x48;
pub const TICK_RECORD_SIZE: usize = 0x65;
pub const COMPACT_TICK_RECORD_SIZE: usize = 0x11;
pub const BIG_TICK_MARKETS: [u8; 41] = [
    0, 1, 2, 3, 4, 5, 7, 8, 9, 10, 11, 12, 13, 16, 17, 20, 21, 22, 23, 24, 25, 26, 27, 28, 29, 30,
    32, 36, 38, 39, 44, 45, 46, 47, 52, 54, 56, 57, 59, 60, 61,
];
pub const TICK_END_TIME_SLACK: i32 = 300;
/// Invalid open count falls back to 500; the linker caps tick count at 2000.
pub const TICK_BAR_COUNT: i32 = 500;
pub const TICK_BAR_CAP: i32 = 2000;

#[derive(Debug, Clone, PartialEq)]
pub struct KlineReply {
    pub response_type: u16,
    pub period: u16,
    pub segment_total: u16,
    pub segment_index: u16,
    pub request_id: u32,
    pub market: u8,
    pub contract: u16,
    pub payload: Vec<u8>,
}

/// One tick decoded from a `0x423d` or compact `0x4202` record.
#[derive(Debug, Clone, PartialEq)]
pub struct TickRecord {
    pub time_unix: i64,
    pub price: f64,
    pub volume: f64,
    pub open_interest: f64,
    pub flag: u8,
    pub book: Option<crate::tick_book::Book>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TickReply {
    pub response_type: u16,
    pub segment_total: u16,
    pub segment_index: u16,
    pub request_id: u32,
    pub market: u8,
    pub contract: u16,
    pub payload: Vec<u8>,
}

#[derive(Debug, Clone)]
pub struct SegmentAssembler {
    request_id: u32,
    market: u8,
    contract: u16,
    period: u16,
    bytes: Vec<u8>,
    total: u16,
    last_index: Option<u16>,
}

impl SegmentAssembler {
    pub fn new(request_id: u32, market: u8, contract: u16, period: u16) -> Self {
        Self {
            request_id,
            market,
            contract,
            period,
            bytes: Vec::new(),
            total: 0,
            last_index: None,
        }
    }

    pub fn push(&mut self, reply: &KlineReply) -> Result<bool, String> {
        if reply.market != self.market || reply.contract != self.contract || reply.period != self.period
        {
            return Err("K线响应的市场、合约或周期与请求不一致".into());
        }
        if matches!(
            reply.response_type,
            DAY_RESPONSE_TYPE | KLINE_RESPONSE_TYPE | MINUTE_RESPONSE_TYPE
        ) && reply.request_id != self.request_id
        {
            return Err("K线响应的申请编号与请求不一致".into());
        }
        if reply.segment_index == 0 {
            self.bytes.clear();
            self.total = reply.segment_total;
        }
        self.bytes.extend_from_slice(&reply.payload);
        self.last_index = Some(reply.segment_index);
        let complete = reply.segment_total == 0
            || u32::from(reply.segment_index) + 1 >= u32::from(reply.segment_total);
        Ok(complete)
    }

    pub fn bars(&self) -> Result<Vec<Bar>, String> {
        if uses_day_response(self.period) {
            decode_day_records(&self.bytes)
        } else {
            decode_minute_records(&self.bytes)
        }
    }

    pub fn market(&self) -> u8 {
        self.market
    }

    pub fn contract(&self) -> u16 {
        self.contract
    }

    pub fn period(&self) -> u16 {
        self.period
    }
}

#[derive(Debug, Clone, Copy, Default)]
pub struct LastBarQuote {
    pub open: Option<f64>,
    pub last: Option<f64>,
    pub high: Option<f64>,
    pub low: Option<f64>,
    pub volume: Option<f64>,
    pub open_interest: Option<f64>,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct LiveDayQuote {
    pub time_unix: i64,
    pub open: Option<f64>,
    pub last: Option<f64>,
    pub high: Option<f64>,
    pub low: Option<f64>,
    pub volume: Option<f64>,
    pub open_interest: Option<f64>,
}

pub fn merge_live_day_bar(
    bars: &mut Vec<Bar>,
    market: u8,
    contract: u16,
    quote: LiveDayQuote,
) -> bool {
    if quote.time_unix <= 0 {
        return false;
    }
    let (Some(open), Some(high), Some(low)) = (quote.open, quote.high, quote.low) else {
        return false;
    };
    if high < low || open <= 0.0 || high <= 0.0 || low <= 0.0 {
        return false;
    }
    let Some(last) = bars.last() else {
        return false;
    };
    let Some(same) = crate::trade_calendar::same_day_session(
        market,
        contract,
        last.time_unix,
        quote.time_unix,
    ) else {
        return false;
    };
    if same {
        let last = bars.last_mut().expect("last bar");
        last.time_unix = quote.time_unix;
        if let Some(close) = quote.last {
            if close > 0.0 {
                last.close = close;
            }
        }
        last.high = last.high.max(high);
        last.low = last.low.min(low);
        if let Some(volume) = quote.volume {
            if volume > 0.0 {
                last.volume = volume;
            }
        }
        if let Some(open_interest) = quote.open_interest {
            if open_interest > 0.0 {
                last.open_interest = open_interest;
            }
        }
        return true;
    }
    let Some(quote_date) = crate::trade_calendar::trade_date(market, contract, quote.time_unix)
    else {
        return false;
    };
    let Some(last_date) = crate::trade_calendar::trade_date(market, contract, last.time_unix) else {
        return false;
    };
    if quote_date <= last_date {
        return false;
    }
    let Some(close) = quote.last else {
        return false;
    };
    if close <= 0.0 {
        return false;
    }
    bars.push(Bar {
        time_unix: quote.time_unix,
        open,
        high,
        low,
        close,
        volume: quote.volume.filter(|volume| *volume > 0.0).unwrap_or(0.0),
        open_interest: quote.open_interest.filter(|value| *value > 0.0).unwrap_or(0.0),
        settlement: 0.0,
    });
    true
}

#[derive(Debug, Clone, Default)]
pub struct WeekMonthLive {
    pub accum_volume: f64,
    pub accum_open_interest: f64,
    pub saved: Option<LiveDayQuote>,
}

fn accumulates_open_interest(market: u8) -> bool {
    matches!(market, 0 | 1 | 12 | 24)
}

pub fn merge_live_week_month_bar(
    bars: &mut Vec<Bar>,
    market: u8,
    contract: u16,
    quote: LiveDayQuote,
    state: &mut WeekMonthLive,
    month: bool,
) -> bool {
    if quote.time_unix <= 0 {
        return false;
    }
    let (Some(open), Some(high), Some(low)) = (quote.open, quote.high, quote.low) else {
        return false;
    };
    if high < low || open <= 0.0 || high <= 0.0 || low <= 0.0 {
        return false;
    }
    let Some(last) = bars.last() else {
        return false;
    };
    let same = |left: i64, right: i64| {
        if month {
            crate::trade_calendar::same_month_session(market, contract, left, right)
        } else {
            crate::trade_calendar::same_week_session(market, contract, left, right)
        }
    };
    if state.saved.is_none() && state.accum_volume <= 1.0 {
        let Some(same_period) = same(last.time_unix, quote.time_unix) else {
            return false;
        };
        if same_period {
            let day_volume = quote.volume.unwrap_or(0.0);
            state.accum_volume = last.volume - day_volume;
            if accumulates_open_interest(market) {
                state.accum_open_interest =
                    last.open_interest - quote.open_interest.unwrap_or(0.0);
            } else {
                state.accum_open_interest = 0.0;
            }
            if state.accum_volume <= 1.0 {
                state.accum_volume = 0.0;
                state.accum_open_interest = 0.0;
            }
        }
    }
    let append = if last.time_unix <= quote.time_unix {
        let Some(same_period) = same(last.time_unix, quote.time_unix) else {
            return false;
        };
        !same_period
    } else {
        false
    };
    if append {
        let Some(close) = quote.last else {
            return false;
        };
        bars.push(Bar {
            time_unix: quote.time_unix,
            open,
            high,
            low,
            close,
            volume: quote.volume.unwrap_or(0.0),
            open_interest: quote.open_interest.unwrap_or(0.0),
            settlement: 0.0,
        });
        state.accum_volume = 0.0;
        state.accum_open_interest = 0.0;
        state.saved = Some(quote);
        return true;
    }
    if let Some(saved) = state.saved {
        let Some(same_day) = crate::trade_calendar::same_day_session(
            market,
            contract,
            saved.time_unix,
            quote.time_unix,
        ) else {
            return false;
        };
        if !same_day {
            state.accum_volume += saved.volume.unwrap_or(0.0);
            if accumulates_open_interest(market) {
                state.accum_open_interest += saved.open_interest.unwrap_or(0.0);
            } else {
                state.accum_open_interest = 0.0;
            }
        }
    }
    let last = bars.last_mut().expect("last bar");
    last.time_unix = quote.time_unix;
    if let Some(close) = quote.last {
        last.close = close;
    }
    last.high = last.high.max(high);
    last.low = last.low.min(low);
    if let Some(volume) = quote.volume {
        last.volume = volume + state.accum_volume;
    }
    if let Some(open_interest) = quote.open_interest {
        last.open_interest = if accumulates_open_interest(market) {
            open_interest + state.accum_open_interest
        } else {
            open_interest
        };
    }
    state.saved = Some(quote);
    true
}

#[derive(Debug, Clone)]
pub struct MinuteLiveSlot {
    pub bar: Bar,
    pub counter: i32,
    pub volume_baseline: Option<f64>,
    pub applied_time: i64,
    pub applied_volume: Option<f64>,
}

fn minute_bar_takes_delta(market: u8) -> bool {
    matches!(market, 0 | 1 | 2 | 3 | 4 | 5 | 12 | 20 | 24 | 30)
}

pub fn update_minute_slot(
    slot: &mut MinuteLiveSlot,
    market: u8,
    contract: u16,
    period_code: u16,
    quote: LiveDayQuote,
) -> bool {
    let Some(last) = quote.last else {
        return false;
    };
    if quote.time_unix <= 0 || last <= 0.0 {
        return false;
    }
    if slot.bar.time_unix > 0 && quote.time_unix < slot.bar.time_unix {
        return false;
    }
    if slot.applied_time == quote.time_unix && slot.applied_volume == quote.volume {
        return false;
    }
    let delta = match (slot.volume_baseline, quote.volume) {
        (Some(previous), Some(volume)) if volume > previous => volume - previous,
        _ => 0.0,
    };
    if let Some(volume) = quote.volume {
        slot.volume_baseline = Some(volume);
    }
    slot.applied_time = quote.time_unix;
    slot.applied_volume = quote.volume;
    let same = if slot.bar.time_unix <= 0 {
        Some(false)
    } else {
        crate::trade_calendar::same_minute_slot_bucket(
            market,
            contract,
            slot.bar.time_unix,
            quote.time_unix,
            period_code,
        )
    };
    let Some(same) = same else {
        return false;
    };
    if same {
        slot.bar.time_unix = quote.time_unix;
        slot.bar.close = last;
        slot.bar.high = slot.bar.high.max(last);
        slot.bar.low = slot.bar.low.min(last);
        if delta > 0.0 {
            slot.bar.volume += delta;
        }
        if let Some(open_interest) = quote.open_interest {
            slot.bar.open_interest = open_interest;
        }
        return true;
    }
    slot.counter = slot.counter.saturating_add(1);
    slot.bar = Bar {
        time_unix: quote.time_unix,
        open: last,
        high: last,
        low: last,
        close: last,
        volume: if minute_bar_takes_delta(market) {
            delta.max(0.0)
        } else {
            0.0
        },
        open_interest: quote.open_interest.unwrap_or(0.0),
        settlement: 0.0,
    };
    true
}

pub fn merge_live_minute_bar(
    bars: &mut Vec<Bar>,
    slot: &MinuteLiveSlot,
    period_code: u16,
    chart_counter: &mut i32,
) -> bool {
    let bar = &slot.bar;
    if bar.open == 0.0 || bar.high == 0.0 || bar.low == 0.0 || bar.close == 0.0 {
        return false;
    }
    let Some(last) = bars.last() else {
        return false;
    };
    let Some(same) = crate::trade_calendar::same_minute_bucket(last.time_unix, bar.time_unix, period_code)
    else {
        return false;
    };
    if same {
        let last = bars.last_mut().expect("last bar");
        let changed = last.time_unix != bar.time_unix
            || last.open != bar.open
            || last.high != bar.high
            || last.low != bar.low
            || last.close != bar.close
            || last.volume != bar.volume
            || last.open_interest != bar.open_interest;
        *last = bar.clone();
        return changed;
    }
    if *chart_counter > slot.counter {
        return false;
    }
    bars.push(bar.clone());
    *chart_counter = slot.counter;
    true
}

pub fn refresh_last_period_bar(bar: &mut Bar, quote: LastBarQuote) {
    if let Some(open) = quote.open {
        bar.open = open;
    }
    if let Some(last) = quote.last {
        bar.close = last;
    }
    if let Some(high) = quote.high {
        bar.high = high;
    }
    if let Some(low) = quote.low {
        bar.low = low;
    }
    if let Some(volume) = quote.volume {
        bar.volume = volume;
    }
    if let Some(open_interest) = quote.open_interest {
        bar.open_interest = open_interest;
    }
    if bar.close > bar.high {
        bar.high = bar.close;
    }
    if bar.open > bar.high {
        bar.high = bar.open;
    }
    if bar.low > bar.close {
        bar.low = bar.close;
    }
    if bar.low > bar.open {
        bar.low = bar.open;
    }
}

pub fn period_code(period: Period) -> Option<u16> {
    match period {
        Period::Min1 => Some(1),
        Period::Min5 => Some(2),
        Period::Min15 => Some(3),
        Period::Min30 => Some(4),
        Period::Min60 => Some(5),
        Period::Day => Some(6),
        Period::Week => Some(7),
        Period::Month => Some(8),
        Period::Min3 => Some(0x0e),
        Period::Min10 => Some(0x0f),
        Period::Hour2 => Some(0x37),
        Period::Hour3 => Some(0x0d),
        Period::Hour4 => Some(0x38),
        Period::Sec5 => Some(0x32),
        Period::Sec10 => Some(0x33),
        Period::Sec15 => Some(0x29),
        Period::Sec30 => Some(0x2a),
        Period::TimeShare | Period::Tick => None,
    }
}

pub fn uses_minute_request(period_code: u16) -> bool {
    matches!(
        period_code,
        1 | 2 | 3 | 4 | 5 | 0x0d | 0x0e | 0x0f | 0x29 | 0x2a | 0x32 | 0x33 | 0x37 | 0x38
    )
}

pub fn uses_day_response(period_code: u16) -> bool {
    matches!(period_code, 6 | 7 | 8)
}

pub fn uses_big_tick(market: u8) -> bool {
    BIG_TICK_MARKETS.contains(&market)
}

pub fn last_tick_uses_quote_open_interest(market: u8, compact: bool) -> bool {
    if matches!(market, 0 | 1 | 12 | 24) {
        return false;
    }
    if compact {
        return true;
    }
    !matches!(market, 23 | 58)
}

pub fn history_channel(market: u8) -> u8 {
    if CHANNEL_KEY2_MARKETS.contains(&market) {
        1
    } else {
        1
    }
}

pub fn encode_minute_request(
    request_id: u32,
    frame_word: u16,
    period: u16,
    market: u8,
    contract: u16,
    start_time: i32,
    end_time: i32,
    count: i32,
) -> Result<Vec<u8>, String> {
    if market == REJECT_MARKET {
        return Err(format!("市场 {market} 被历史请求拒绝"));
    }
    if !uses_minute_request(period) {
        return Err(format!("周期 {period} 不是分钟线历史请求"));
    }
    if period > u16::from(u8::MAX) {
        return Err("分钟线周期超出请求字节".into());
    }
    let mut frame = vec![0u8; MINUTE_REQUEST_FRAME_LEN];
    frame[0] = 0x3a;
    frame[1] = 0x6c;
    frame[2..4].copy_from_slice(&MINUTE_REQUEST_TYPE.to_le_bytes());
    frame[5] = 0xbf;
    frame[6..8].copy_from_slice(&MINUTE_REQUEST_LENGTH_WORD.to_le_bytes());
    frame[8..10].copy_from_slice(&frame_word.to_le_bytes());
    frame[0x28..0x2c].copy_from_slice(&request_id.to_le_bytes());
    frame[0x2c] = market;
    frame[0x2d..0x2f].copy_from_slice(&contract.to_le_bytes());
    frame[0x2f] = period as u8;
    frame[0x30..0x34].copy_from_slice(&start_time.to_le_bytes());
    frame[0x34..0x38].copy_from_slice(&end_time.to_le_bytes());
    frame[0x38..0x3c].copy_from_slice(&count.to_le_bytes());
    frame[0x3d] = 1;
    Ok(frame)
}

pub fn encode_request(
    request_id: u32,
    period: u16,
    market: u8,
    contract: u16,
    start_time: i32,
    end_time: i32,
    count: i32,
) -> Result<Vec<u8>, String> {
    if market == REJECT_MARKET {
        return Err(format!("市场 {market} 被历史请求拒绝"));
    }
    if period == 0 {
        return Err("周期编号 0 不是K线历史请求".into());
    }
    let mut frame = vec![0u8; REQUEST_FRAME_LEN];
    frame[0] = 0x3a;
    frame[1] = 0xe6;
    frame[2..4].copy_from_slice(&REQUEST_LENGTH_WORD.to_le_bytes());
    frame[4..6].copy_from_slice(&0x0202u16.to_le_bytes());
    frame[6..8].copy_from_slice(&period.to_le_bytes());
    frame[8..16].copy_from_slice(&2u64.to_le_bytes());
    frame[0x26..0x2a].copy_from_slice(&request_id.to_le_bytes());
    frame[0x2a] = market;
    frame[0x2b..0x2d].copy_from_slice(&contract.to_le_bytes());
    frame[0x2d..0x31].copy_from_slice(&count.to_le_bytes());
    frame[0x31..0x35].copy_from_slice(&start_time.to_le_bytes());
    frame[0x35..0x39].copy_from_slice(&end_time.to_le_bytes());
    frame[0x3d..0x3f].copy_from_slice(&period.to_le_bytes());
    Ok(frame)
}

pub fn is_kline_reply(frame: &[u8]) -> bool {
    if frame.len() < 6 || frame[0] != 0x3a {
        return false;
    }
    if frame[1] == 0xe6 {
        return frame.len() >= 6 && u16::from_le_bytes([frame[4], frame[5]]) == KLINE_RESPONSE_TYPE;
    }
    if frame[1] == 0x6c && frame.len() >= 4 {
        let response_type = u16::from_le_bytes([frame[2], frame[3]]);
        return matches!(
            response_type,
            KLINE_RESPONSE_TYPE
                | DAY_RESPONSE_TYPE
                | MINUTE_RESPONSE_TYPE
                | TICK_RESPONSE_TYPE
                | TIMESHARE_RESPONSE_TYPE
        );
    }
    false
}

pub fn parse_reply(frame: &[u8]) -> Result<KlineReply, String> {
    if frame.len() < 6 || frame[0] != 0x3a {
        return Err("K线响应不是 3a 帧".into());
    }
    if frame[1] == 0xe6 {
        return parse_e6_reply(frame);
    }
    if frame[1] != 0x6c || frame.len() < 8 {
        return Err("K线响应不是 3a 6c 或 3a e6 帧".into());
    }
    let response_type = u16::from_le_bytes([frame[2], frame[3]]);
    let length_word = usize::from(u16::from_le_bytes([frame[6], frame[7]]));
    let expected = length_word
        .checked_add(8)
        .ok_or_else(|| "K线响应长度溢出".to_string())?;
    if frame.len() < expected {
        return Err(format!("K线响应短于长度字 {length_word}"));
    }
    let frame = &frame[..expected];
    match response_type {
        KLINE_RESPONSE_TYPE => parse_long_kline_reply(frame),
        DAY_RESPONSE_TYPE => parse_day_reply(frame, length_word),
        MINUTE_RESPONSE_TYPE => parse_minute_reply(frame),
        other => Err(format!("未处理的K线响应类型 0x{other:04x}")),
    }
}

fn parse_e6_reply(frame: &[u8]) -> Result<KlineReply, String> {
    let length_word = usize::from(u16::from_le_bytes([frame[2], frame[3]]));
    let expected = length_word
        .checked_add(4)
        .ok_or_else(|| "K线响应长度溢出".to_string())?;
    if frame.len() < expected {
        return Err(format!("K线响应短于长度字 {length_word}"));
    }
    let frame = &frame[..expected];
    if frame.len() < 0x46 {
        return Err("0x4202 请求布局响应头部不足".into());
    }
    let response_type = u16::from_le_bytes([frame[4], frame[5]]);
    if response_type != KLINE_RESPONSE_TYPE {
        return Err(format!("3a e6 帧类型 0x{response_type:04x} 不是K线响应"));
    }
    let kind = u16::from_le_bytes([frame[8], frame[9]]);
    let stride = record_stride(kind)?;
    let count = i32::from_le_bytes(frame[0x31..0x35].try_into().unwrap());
    let payload = counted_payload(frame, 0x46, count, stride)?;
    Ok(KlineReply {
        response_type,
        period: u16::from_le_bytes([frame[6], frame[7]]),
        segment_total: u16::from_le_bytes([frame[0x0c], frame[0x0d]]),
        segment_index: one_based_index(u16::from_le_bytes([frame[0x0e], frame[0x0f]])),
        request_id: u32::from_le_bytes(frame[0x26..0x2a].try_into().unwrap()),
        market: frame[0x2a],
        contract: u16::from_le_bytes([frame[0x2b], frame[0x2c]]),
        payload,
    })
}

fn parse_long_kline_reply(frame: &[u8]) -> Result<KlineReply, String> {
    if frame.len() < 0x48 {
        return Err("0x4202 长帧响应头部不足".into());
    }
    if u16::from_le_bytes([frame[0x0a], frame[0x0b]]) != 3 {
        return Err("0x4202 长帧 +0x0a 不是 3".into());
    }
    let count = i32::from_le_bytes(frame[0x33..0x37].try_into().unwrap());
    let payload = counted_payload(frame, 0x48, count, DAY_RECORD_SIZE)?;
    Ok(KlineReply {
        response_type: KLINE_RESPONSE_TYPE,
        period: u16::from_le_bytes([frame[8], frame[9]]),
        segment_total: u16::from_le_bytes([frame[0x0e], frame[0x0f]]),
        segment_index: one_based_index(u16::from_le_bytes([frame[0x10], frame[0x11]])),
        request_id: u32::from_le_bytes(frame[0x28..0x2c].try_into().unwrap()),
        market: frame[0x2c],
        contract: u16::from_le_bytes([frame[0x2d], frame[0x2e]]),
        payload,
    })
}

fn record_stride(kind: u16) -> Result<usize, String> {
    match kind {
        2 => Ok(DAY_RECORD_SIZE),
        0 => Err("0x4202 的 17 字节记录不是已核对的K线柱".into()),
        other => Err(format!("0x4202 记录种类 {other} 暂不支持")),
    }
}

fn counted_payload(
    frame: &[u8],
    start: usize,
    count: i32,
    stride: usize,
) -> Result<Vec<u8>, String> {
    if count < 0 {
        return Err("K线响应记录数为负".into());
    }
    let bytes = (count as usize)
        .checked_mul(stride)
        .ok_or_else(|| "K线记录区溢出".to_string())?;
    let end = start
        .checked_add(bytes)
        .ok_or_else(|| "K线记录区溢出".to_string())?;
    if frame.len() < end {
        return Err("K线记录区超出帧长".into());
    }
    Ok(frame[start..end].to_vec())
}

fn one_based_index(index: u16) -> u16 {
    index.saturating_sub(1)
}

fn parse_day_reply(frame: &[u8], length_word: usize) -> Result<KlineReply, String> {
    if frame.len() < 0x2f {
        return Err("日线响应头部不足".into());
    }
    let segment_index = u16::from_le_bytes([frame[0x10], frame[0x11]]);
    let payload = if segment_index == 0 {
        slice_payload(frame, length_word, 0x64, 0x6c)?
    } else {
        slice_payload(frame, length_word, 0x40, 0x48)?
    };
    Ok(KlineReply {
        response_type: DAY_RESPONSE_TYPE,
        period: u16::from_le_bytes([frame[8], frame[9]]),
        segment_total: u16::from_le_bytes([frame[0x0e], frame[0x0f]]),
        segment_index,
        request_id: u32::from_le_bytes(frame[0x28..0x2c].try_into().unwrap()),
        market: frame[0x2c],
        contract: u16::from_le_bytes([frame[0x2d], frame[0x2e]]),
        payload,
    })
}

fn parse_minute_reply(frame: &[u8]) -> Result<KlineReply, String> {
    if frame.len() < 0x48 {
        return Err("分钟线响应头部不足".into());
    }
    if u16::from_le_bytes([frame[0x0a], frame[0x0b]]) != 0 {
        return Err("分钟线响应 +0x0a 不是 0".into());
    }
    let period = u16::from(frame[0x2f]);
    if matches!(period, 6 | 7 | 8 | 0x25 | 0x26) {
        return Err("0x429d 的周期属于日线族，分钟连接器不接收".into());
    }
    let record_bytes = ((frame.len() - 0x48) / MINUTE_RECORD_SIZE) * MINUTE_RECORD_SIZE;
    Ok(KlineReply {
        response_type: MINUTE_RESPONSE_TYPE,
        period,
        segment_total: u16::from_le_bytes([frame[0x0e], frame[0x0f]]),
        segment_index: u16::from_le_bytes([frame[0x10], frame[0x11]]),
        request_id: u32::from_le_bytes(frame[0x28..0x2c].try_into().unwrap()),
        market: frame[0x2c],
        contract: u16::from_le_bytes([frame[0x2d], frame[0x2e]]),
        payload: frame[0x48..0x48 + record_bytes].to_vec(),
    })
}

fn slice_payload(
    frame: &[u8],
    length_word: usize,
    base: usize,
    start: usize,
) -> Result<Vec<u8>, String> {
    if length_word <= base {
        return Ok(Vec::new());
    }
    let len = length_word - base;
    let end = start
        .checked_add(len)
        .ok_or_else(|| "K线记录区溢出".to_string())?;
    if frame.len() < end {
        return Err("K线记录区超出帧长".into());
    }
    Ok(frame[start..end].to_vec())
}

pub fn encode_compact_tick_request(
    request_id: u32,
    market: u8,
    contract: u16,
    start_time: i32,
    end_time: i32,
    count: i32,
) -> Result<Vec<u8>, String> {
    if market == REJECT_MARKET {
        return Err(format!("市场 {market} 被历史请求拒绝"));
    }
    let request_word = u16::try_from(request_id).map_err(|_| "紧凑Tick申请编号超出字宽".to_string())?;
    let count = if count < 1 { TICK_BAR_COUNT } else { count.min(TICK_BAR_CAP) };
    let mut frame = vec![0u8; REQUEST_FRAME_LEN];
    frame[0] = 0x3a;
    frame[1] = 0xe6;
    frame[2..4].copy_from_slice(&REQUEST_LENGTH_WORD.to_le_bytes());
    frame[4..6].copy_from_slice(&0x0202u16.to_le_bytes());
    frame[6..8].copy_from_slice(&request_word.to_le_bytes());
    frame[0x26..0x2a].copy_from_slice(&request_id.to_le_bytes());
    frame[0x2a] = market;
    frame[0x2b..0x2d].copy_from_slice(&contract.to_le_bytes());
    frame[0x2d..0x31].copy_from_slice(&count.to_le_bytes());
    frame[0x31..0x35].copy_from_slice(&start_time.to_le_bytes());
    frame[0x35..0x39].copy_from_slice(&end_time.to_le_bytes());
    frame[0x39..0x3d].copy_from_slice(&1u32.to_le_bytes());
    Ok(frame)
}

pub fn encode_tick_request(
    request_id: u32,
    market: u8,
    contract: u16,
    start_time: i32,
    end_time: i32,
    count: i32,
) -> Result<Vec<u8>, String> {
    if market == REJECT_MARKET {
        return Err(format!("市场 {market} 被历史请求拒绝"));
    }
    let count = if count < 1 { TICK_BAR_COUNT } else { count.min(TICK_BAR_CAP) };
    let mut frame = vec![0u8; TICK_REQUEST_FRAME_LEN];
    frame[0] = 0x3a;
    frame[1] = 0x6c;
    frame[2] = 0x3d;
    frame[3] = 0x02;
    frame[5] = 0xbf;
    frame[6..8].copy_from_slice(&TICK_REQUEST_LENGTH_WORD.to_le_bytes());
    frame[0x0e..0x12].copy_from_slice(&1u32.to_le_bytes());
    frame[0x28..0x2c].copy_from_slice(&request_id.to_le_bytes());
    frame[0x2c] = market;
    frame[0x2d..0x2f].copy_from_slice(&contract.to_le_bytes());
    frame[0x2f..0x33].copy_from_slice(&count.to_le_bytes());
    frame[0x33..0x37].copy_from_slice(&start_time.to_le_bytes());
    frame[0x37..0x3b].copy_from_slice(&end_time.to_le_bytes());
    frame[0x3b..0x3f].copy_from_slice(&1u32.to_le_bytes());
    Ok(frame)
}

pub fn encode_timeshare_request(
    request_id: u32,
    date_position: u16,
    data_type: u16,
    market: u8,
    contract: u16,
    start_time: i32,
    end_time: i32,
    flag: u8,
) -> Result<Vec<u8>, String> {
    if market == REJECT_MARKET {
        return Err(format!("市场 {market} 被历史请求拒绝"));
    }
    let data_type = if data_type == 4 { 7 } else { data_type };
    let mut frame = vec![0u8; TIMESHARE_REQUEST_FRAME_LEN];
    frame[0] = 0x3a;
    frame[1] = 0x6c;
    frame[2] = 0x3e;
    frame[3] = 0x02;
    frame[5] = 0xbf;
    frame[6..8].copy_from_slice(&TIMESHARE_REQUEST_LENGTH_WORD.to_le_bytes());
    frame[8..10].copy_from_slice(&date_position.to_le_bytes());
    frame[0x0a..0x0c].copy_from_slice(&data_type.to_le_bytes());
    frame[0x0e..0x12].copy_from_slice(&1u32.to_le_bytes());
    frame[0x28..0x2c].copy_from_slice(&request_id.to_le_bytes());
    frame[0x2c] = market;
    frame[0x2d..0x2f].copy_from_slice(&contract.to_le_bytes());
    frame[0x2f..0x33].copy_from_slice(&start_time.to_le_bytes());
    frame[0x33] = flag;
    frame[0x34..0x38].copy_from_slice(&end_time.to_le_bytes());
    Ok(frame)
}

pub fn is_tick_reply(frame: &[u8]) -> bool {
    frame.len() >= 4 && frame[0] == 0x3a && frame[1] == 0x6c && u16::from_le_bytes([frame[2], frame[3]]) == TICK_RESPONSE_TYPE
}

pub fn is_compact_tick_reply(frame: &[u8]) -> bool {
    frame.len() >= 0x0a
        && frame[0] == 0x3a
        && frame[1] == 0xe6
        && u16::from_le_bytes([frame[4], frame[5]]) == KLINE_RESPONSE_TYPE
        && u16::from_le_bytes([frame[8], frame[9]]) == 0
}

pub fn is_timeshare_reply(frame: &[u8]) -> bool {
    frame.len() >= 4
        && frame[0] == 0x3a
        && frame[1] == 0x6c
        && u16::from_le_bytes([frame[2], frame[3]]) == TIMESHARE_RESPONSE_TYPE
}

pub fn parse_tick_reply(frame: &[u8]) -> Result<TickReply, String> {
    if !is_tick_reply(frame) || frame.len() < 8 {
        return Err("Tick 响应不是 0x423d 帧".into());
    }
    let length_word = usize::from(u16::from_le_bytes([frame[6], frame[7]]));
    let expected = length_word
        .checked_add(8)
        .ok_or_else(|| "Tick 响应长度溢出".to_string())?;
    if frame.len() < expected {
        return Err(format!("Tick 响应短于长度字 {length_word}"));
    }
    let frame = &frame[..expected];
    if frame.len() < 0x48 {
        return Err("Tick 响应头部不足".into());
    }
    if u16::from_le_bytes([frame[0x0a], frame[0x0b]]) != 0 {
        return Err("Tick 响应 +0x0a 不是 0".into());
    }
    if u16::from_le_bytes([frame[8], frame[9]]) != 0 {
        return Err("Tick 响应周期不是 0".into());
    }
    let payload_len = length_word.saturating_sub(0x40);
    let count = payload_len / TICK_RECORD_SIZE;
    let bytes = count
        .checked_mul(TICK_RECORD_SIZE)
        .ok_or_else(|| "Tick 记录区溢出".to_string())?;
    let end = 0x48usize
        .checked_add(bytes)
        .ok_or_else(|| "Tick 记录区溢出".to_string())?;
    if frame.len() < end {
        return Err("Tick 记录区超出帧长".into());
    }
    Ok(TickReply {
        response_type: TICK_RESPONSE_TYPE,
        segment_total: u16::from_le_bytes([frame[0x0e], frame[0x0f]]),
        segment_index: u16::from_le_bytes([frame[0x10], frame[0x11]]),
        request_id: u32::from_le_bytes(frame[0x28..0x2c].try_into().unwrap()),
        market: frame[0x2c],
        contract: u16::from_le_bytes([frame[0x2d], frame[0x2e]]),
        payload: frame[0x48..end].to_vec(),
    })
}

pub fn parse_compact_tick_reply(frame: &[u8]) -> Result<TickReply, String> {
    if !is_compact_tick_reply(frame) {
        return Err("紧凑Tick响应不是 0x4202 种类 0 帧".into());
    }
    let length_word = usize::from(u16::from_le_bytes([frame[2], frame[3]]));
    let expected = length_word
        .checked_add(4)
        .ok_or_else(|| "紧凑Tick响应长度溢出".to_string())?;
    if frame.len() < expected {
        return Err(format!("紧凑Tick响应短于长度字 {length_word}"));
    }
    let frame = &frame[..expected];
    if frame.len() < 0x46 {
        return Err("紧凑Tick响应头部不足".into());
    }
    let count = i32::from_le_bytes(frame[0x31..0x35].try_into().unwrap());
    let payload = counted_payload(frame, 0x46, count, COMPACT_TICK_RECORD_SIZE)?;
    let request_word = u32::from(u16::from_le_bytes([frame[6], frame[7]]));
    let request_dword = u32::from_le_bytes(frame[0x26..0x2a].try_into().unwrap());
    Ok(TickReply {
        response_type: KLINE_RESPONSE_TYPE,
        segment_total: u16::from_le_bytes([frame[0x0c], frame[0x0d]]),
        segment_index: u16::from_le_bytes([frame[0x0e], frame[0x0f]]),
        request_id: if request_word != 0 { request_word } else { request_dword },
        market: frame[0x2a],
        contract: u16::from_le_bytes([frame[0x2b], frame[0x2c]]),
        payload,
    })
}

pub fn parse_timeshare_reply(frame: &[u8]) -> Result<MinuteResponse, String> {
    minute_response::parse_response(frame).map_err(|error| format!("分时响应无法解析: {error:?}"))
}

pub fn decode_tick_records(bytes: &[u8]) -> Result<Vec<TickRecord>, String> {
    if bytes.len() % TICK_RECORD_SIZE != 0 {
        return Err(format!(
            "Tick 记录区长度 {} 不是 {} 的倍数",
            bytes.len(),
            TICK_RECORD_SIZE
        ));
    }
    let mut ticks = Vec::with_capacity(bytes.len() / TICK_RECORD_SIZE);
    for record in bytes.chunks_exact(TICK_RECORD_SIZE) {
        let price = f32::from_le_bytes(record[4..8].try_into().unwrap());
        let volume = f32::from_le_bytes(record[8..12].try_into().unwrap());
        let open_interest = f32::from_le_bytes(record[12..16].try_into().unwrap());
        if !(price.is_finite() && volume.is_finite() && open_interest.is_finite()) {
            return Err("Tick 记录含有非有限价格或数量".into());
        }
        ticks.push(TickRecord {
            time_unix: i64::from(i32::from_le_bytes(record[0..4].try_into().unwrap())),
            price: f64::from(price),
            volume: f64::from(volume),
            open_interest: f64::from(open_interest),
            flag: record[0x10],
            book: crate::tick_book::decode(record, f64::from(price)),
        });
    }
    Ok(ticks)
}

pub fn decode_compact_tick_records(bytes: &[u8]) -> Result<Vec<TickRecord>, String> {
    if bytes.len() % COMPACT_TICK_RECORD_SIZE != 0 {
        return Err(format!(
            "紧凑Tick记录区长度 {} 不是 {} 的倍数",
            bytes.len(),
            COMPACT_TICK_RECORD_SIZE
        ));
    }
    let mut ticks = Vec::with_capacity(bytes.len() / COMPACT_TICK_RECORD_SIZE);
    for record in bytes.chunks_exact(COMPACT_TICK_RECORD_SIZE) {
        let price = f32::from_le_bytes(record[4..8].try_into().unwrap());
        let volume = f32::from_le_bytes(record[8..12].try_into().unwrap());
        let open_interest = f32::from_le_bytes(record[0x0c..0x10].try_into().unwrap());
        if !(price.is_finite() && volume.is_finite() && open_interest.is_finite()) {
            return Err("紧凑Tick记录含有非有限价格或数量".into());
        }
        ticks.push(TickRecord {
            time_unix: i64::from(i32::from_le_bytes(record[0..4].try_into().unwrap())),
            price: f64::from(price),
            volume: f64::from(volume),
            open_interest: f64::from(open_interest),
            flag: record[0x10],
            book: None,
        });
    }
    Ok(ticks)
}

pub fn decode_timeshare_records(
    bytes: &[u8],
) -> Result<Vec<crate::market::minute_record::SourceRecord>, String> {
    parse_source_records(bytes).map_err(|error| format!("分时记录无法解析: {error:?}"))
}

#[derive(Debug, Clone)]
pub struct TickAssembler {
    request_id: u32,
    market: u8,
    contract: u16,
    compact: bool,
    bytes: Vec<u8>,
}

impl TickAssembler {
    pub fn new(request_id: u32, market: u8, contract: u16) -> Self {
        Self {
            request_id,
            market,
            contract,
            compact: false,
            bytes: Vec::new(),
        }
    }

    pub fn new_compact(request_id: u32, market: u8, contract: u16) -> Self {
        Self {
            request_id,
            market,
            contract,
            compact: true,
            bytes: Vec::new(),
        }
    }

    pub fn market(&self) -> u8 {
        self.market
    }

    pub fn contract(&self) -> u16 {
        self.contract
    }

    pub fn compact(&self) -> bool {
        self.compact
    }

    pub fn push(&mut self, reply: &TickReply) -> Result<bool, String> {
        if reply.market != self.market || reply.contract != self.contract {
            return Err("Tick 响应的市场或合约与请求不一致".into());
        }
        if reply.request_id != self.request_id {
            return Err("Tick 响应的申请编号与请求不一致".into());
        }
        if reply.segment_index == 0 {
            self.bytes.clear();
        }
        self.bytes.extend_from_slice(&reply.payload);
        let complete = reply.segment_total == 0
            || u32::from(reply.segment_index) + 1 >= u32::from(reply.segment_total);
        Ok(complete)
    }

    pub fn ticks(&self) -> Result<Vec<TickRecord>, String> {
        if self.compact {
            decode_compact_tick_records(&self.bytes)
        } else {
            decode_tick_records(&self.bytes)
        }
    }
}

#[derive(Debug, Clone)]
pub struct TimeshareAssembler {
    request_id: u32,
    market: u8,
    contract: u16,
    bytes: Vec<u8>,
}

impl TimeshareAssembler {
    pub fn new(request_id: u32, market: u8, contract: u16) -> Self {
        Self {
            request_id,
            market,
            contract,
            bytes: Vec::new(),
        }
    }

    pub fn push(&mut self, reply: &MinuteResponse) -> Result<bool, String> {
        if reply.market != self.market || reply.contract != self.contract {
            return Err("分时响应的市场或合约与请求不一致".into());
        }
        if reply.request_id != self.request_id {
            return Err("分时响应的申请编号与请求不一致".into());
        }
        if reply.segment_index == 0 {
            self.bytes.clear();
        }
        self.bytes.extend_from_slice(&reply.payload);
        let complete = reply.segment_total == 0
            || u32::from(reply.segment_index) + 1 >= u32::from(reply.segment_total);
        Ok(complete)
    }

    pub fn records(&self) -> Result<Vec<crate::market::minute_record::SourceRecord>, String> {
        decode_timeshare_records(&self.bytes)
    }
}

pub fn decode_records(bytes: &[u8]) -> Result<Vec<Bar>, String> {
    if bytes.is_empty() {
        return Ok(Vec::new());
    }
    if bytes.len() % DAY_RECORD_SIZE == 0 && bytes.len() % SOURCE_RECORD_SIZE != 0 {
        return decode_day_records(bytes);
    }
    decode_minute_records(bytes)
}

fn decode_day_records(bytes: &[u8]) -> Result<Vec<Bar>, String> {
    if bytes.is_empty() {
        return Ok(Vec::new());
    }
    crate::historical_data::decode_day(bytes).map_err(|error| error.to_string())
}

fn decode_minute_records(bytes: &[u8]) -> Result<Vec<Bar>, String> {
    if bytes.is_empty() {
        return Ok(Vec::new());
    }
    if bytes.len() % SOURCE_RECORD_SIZE != 0 {
        return Err(format!(
            "K线记录区长度 {} 不是 36 的倍数",
            bytes.len()
        ));
    }
    let mut bars = Vec::with_capacity(bytes.len() / SOURCE_RECORD_SIZE);
    for record in bytes.chunks_exact(SOURCE_RECORD_SIZE) {
        let source = parse_source_record(record);
        let open = f64::from(source.open);
        let close = f64::from(source.close);
        let high = f64::from(source.high);
        let low = f64::from(source.low);
        let volume = f64::from(source.volume);
        let open_interest = f64::from(source.field_unknown_18);
        if !(open.is_finite()
            && close.is_finite()
            && high.is_finite()
            && low.is_finite()
            && volume.is_finite())
        {
            return Err("K线记录含有非有限价格".into());
        }
        if high < open.max(close) || low > open.min(close) || high < low {
            return Err("K线记录不满足最高价和最低价关系".into());
        }
        bars.push(Bar {
            time_unix: i64::from(source.time_unix),
            open,
            high,
            low,
            close,
            volume,
            open_interest: if open_interest.is_finite() {
                open_interest
            } else {
                0.0
            },
            settlement: {
                let value = f64::from(source.field_1c_average_line);
                if value.is_finite() && value > 0.0 { value } else { 0.0 }
            },
        });
    }
    for pair in bars.windows(2) {
        if pair[1].time_unix <= pair[0].time_unix {
            return Err("K线时间没有严格递增".into());
        }
    }
    Ok(bars)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn day_request_matches_builder_layout() {
        let frame = encode_request(7, 6, 5, 63572, 0, 1_700_000_000, 600).unwrap();
        assert_eq!(frame.len(), 0x66);
        assert_eq!(&frame[..6], &[0x3a, 0xe6, 0x62, 0x00, 0x02, 0x02]);
        assert_eq!(u16::from_le_bytes(frame[6..8].try_into().unwrap()), 6);
        assert_eq!(u64::from_le_bytes(frame[8..16].try_into().unwrap()), 2);
        assert_eq!(u32::from_le_bytes(frame[0x26..0x2a].try_into().unwrap()), 7);
        assert_eq!(frame[0x2a], 5);
        assert_eq!(u16::from_le_bytes(frame[0x2b..0x2d].try_into().unwrap()), 63572);
        assert_eq!(i32::from_le_bytes(frame[0x2d..0x31].try_into().unwrap()), 600);
        assert_eq!(i32::from_le_bytes(frame[0x31..0x35].try_into().unwrap()), 0);
        assert_eq!(
            i32::from_le_bytes(frame[0x35..0x39].try_into().unwrap()),
            1_700_000_000
        );
        assert_eq!(u16::from_le_bytes(frame[0x3d..0x3f].try_into().unwrap()), 6);
    }

    fn record(time: i32, open: f32, close: f32, high: f32, low: f32) -> [u8; 36] {
        let mut bytes = [0u8; 36];
        bytes[0..4].copy_from_slice(&time.to_le_bytes());
        bytes[4..8].copy_from_slice(&open.to_le_bytes());
        bytes[8..12].copy_from_slice(&close.to_le_bytes());
        bytes[12..16].copy_from_slice(&high.to_le_bytes());
        bytes[16..20].copy_from_slice(&low.to_le_bytes());
        bytes[20..24].copy_from_slice(&10f32.to_le_bytes());
        bytes[24..28].copy_from_slice(&20f32.to_le_bytes());
        bytes
    }

    fn day_record(time: i32, open: f32, close: f32, high: f32, low: f32) -> [u8; 37] {
        let mut bytes = [0u8; 37];
        bytes[..36].copy_from_slice(&record(time, open, close, high, low));
        bytes
    }

    #[test]
    fn day_response_reads_first_segment_records() {
        let rec = record(1_700_000_000, 10.0, 11.0, 12.0, 9.0);
        let length_word = 0x64 + 36;
        let mut frame = vec![0u8; length_word + 8];
        frame[0] = 0x3a;
        frame[1] = 0x6c;
        frame[2..4].copy_from_slice(&DAY_RESPONSE_TYPE.to_le_bytes());
        frame[6..8].copy_from_slice(&(length_word as u16).to_le_bytes());
        frame[8..10].copy_from_slice(&6u16.to_le_bytes());
        frame[0x0e..0x10].copy_from_slice(&1u16.to_le_bytes());
        frame[0x28..0x2c].copy_from_slice(&7u32.to_le_bytes());
        frame[0x2c] = 5;
        frame[0x2d..0x2f].copy_from_slice(&63572u16.to_le_bytes());
        frame[0x6c..0x6c + 36].copy_from_slice(&rec);
        let reply = parse_reply(&frame).unwrap();
        assert_eq!(reply.request_id, 7);
        assert_eq!(reply.period, 6);
        let mut assembler = SegmentAssembler::new(7, 5, 63572, 6);
        assert!(assembler.push(&reply).unwrap());
        let bars = assembler.bars().unwrap();
        assert_eq!(bars.len(), 1);
        assert_eq!(bars[0].close, 11.0);
        assert_eq!(bars[0].open_interest, 20.0);
    }

    #[test]
    fn e6_kline_reply_reads_37_byte_records() {
        let rec = day_record(1_700_000_000, 10.0, 11.0, 12.0, 9.0);
        let frame_len = 0x46 + 37;
        let mut frame = vec![0u8; frame_len];
        frame[0] = 0x3a;
        frame[1] = 0xe6;
        frame[2..4].copy_from_slice(&((frame_len - 4) as u16).to_le_bytes());
        frame[4..6].copy_from_slice(&KLINE_RESPONSE_TYPE.to_le_bytes());
        frame[6..8].copy_from_slice(&6u16.to_le_bytes());
        frame[8..10].copy_from_slice(&2u16.to_le_bytes());
        frame[0x0c..0x0e].copy_from_slice(&1u16.to_le_bytes());
        frame[0x0e..0x10].copy_from_slice(&1u16.to_le_bytes());
        frame[0x26..0x2a].copy_from_slice(&7u32.to_le_bytes());
        frame[0x2a] = 5;
        frame[0x2b..0x2d].copy_from_slice(&63572u16.to_le_bytes());
        frame[0x31..0x35].copy_from_slice(&1i32.to_le_bytes());
        frame[0x46..0x46 + 37].copy_from_slice(&rec);
        assert!(is_kline_reply(&frame));
        let reply = parse_reply(&frame).unwrap();
        assert_eq!(reply.request_id, 7);
        assert_eq!(reply.period, 6);
        assert_eq!(reply.segment_index, 0);
        let mut assembler = SegmentAssembler::new(7, 5, 63572, 6);
        assert!(assembler.push(&reply).unwrap());
        let bars = assembler.bars().unwrap();
        assert_eq!(bars.len(), 1);
        assert_eq!(bars[0].close, 11.0);
        assert_eq!(bars[0].open_interest, 20.0);
    }

    #[test]
    fn long_kline_reply_reads_37_byte_records() {
        let rec = day_record(1_700_000_000, 10.0, 11.0, 12.0, 9.0);
        let frame_len = 0x48 + 37;
        let length_word = frame_len - 8;
        let mut frame = vec![0u8; frame_len];
        frame[0] = 0x3a;
        frame[1] = 0x6c;
        frame[2..4].copy_from_slice(&KLINE_RESPONSE_TYPE.to_le_bytes());
        frame[6..8].copy_from_slice(&(length_word as u16).to_le_bytes());
        frame[8..10].copy_from_slice(&6u16.to_le_bytes());
        frame[0x0a..0x0c].copy_from_slice(&3u16.to_le_bytes());
        frame[0x0e..0x10].copy_from_slice(&1u16.to_le_bytes());
        frame[0x10..0x12].copy_from_slice(&1u16.to_le_bytes());
        frame[0x28..0x2c].copy_from_slice(&7u32.to_le_bytes());
        frame[0x2c] = 5;
        frame[0x2d..0x2f].copy_from_slice(&63572u16.to_le_bytes());
        frame[0x33..0x37].copy_from_slice(&1i32.to_le_bytes());
        frame[0x48..0x48 + 37].copy_from_slice(&rec);
        let reply = parse_reply(&frame).unwrap();
        assert_eq!(reply.market, 5);
        assert_eq!(reply.contract, 63572);
        let mut assembler = SegmentAssembler::new(7, 5, 63572, 6);
        assert!(assembler.push(&reply).unwrap());
        assert_eq!(assembler.bars().unwrap()[0].high, 12.0);
    }

    #[test]
    fn tick_request_matches_builder_layout() {
        let frame = encode_tick_request(9, 3, 58201, 0, 1_700_000_300, 500).unwrap();
        assert_eq!(frame.len(), 0x68);
        assert_eq!(&frame[..6], &[0x3a, 0x6c, 0x3d, 0x02, 0x00, 0xbf]);
        assert_eq!(u16::from_le_bytes(frame[6..8].try_into().unwrap()), 0x60);
        assert_eq!(u16::from_le_bytes(frame[8..10].try_into().unwrap()), 0);
        assert_eq!(u32::from_le_bytes(frame[0x0e..0x12].try_into().unwrap()), 1);
        assert_eq!(u32::from_le_bytes(frame[0x28..0x2c].try_into().unwrap()), 9);
        assert_eq!(frame[0x2c], 3);
        assert_eq!(u16::from_le_bytes(frame[0x2d..0x2f].try_into().unwrap()), 58201);
        assert_eq!(i32::from_le_bytes(frame[0x2f..0x33].try_into().unwrap()), 500);
        assert_eq!(i32::from_le_bytes(frame[0x33..0x37].try_into().unwrap()), 0);
        assert_eq!(
            i32::from_le_bytes(frame[0x37..0x3b].try_into().unwrap()),
            1_700_000_300
        );
        assert_eq!(u32::from_le_bytes(frame[0x3b..0x3f].try_into().unwrap()), 1);
    }

    #[test]
    fn timeshare_request_matches_builder_layout() {
        let frame = encode_timeshare_request(11, 0, 4, 3, 58201, 0, 1_700_000_000, 1).unwrap();
        assert_eq!(frame.len(), 0x48);
        assert_eq!(&frame[..6], &[0x3a, 0x6c, 0x3e, 0x02, 0x00, 0xbf]);
        assert_eq!(u16::from_le_bytes(frame[6..8].try_into().unwrap()), 0x40);
        assert_eq!(u16::from_le_bytes(frame[8..10].try_into().unwrap()), 0);
        assert_eq!(u16::from_le_bytes(frame[0x0a..0x0c].try_into().unwrap()), 7);
        assert_eq!(u32::from_le_bytes(frame[0x0e..0x12].try_into().unwrap()), 1);
        assert_eq!(u32::from_le_bytes(frame[0x28..0x2c].try_into().unwrap()), 11);
        assert_eq!(frame[0x2c], 3);
        assert_eq!(u16::from_le_bytes(frame[0x2d..0x2f].try_into().unwrap()), 58201);
        assert_eq!(i32::from_le_bytes(frame[0x2f..0x33].try_into().unwrap()), 0);
        assert_eq!(frame[0x33], 1);
        assert_eq!(
            i32::from_le_bytes(frame[0x34..0x38].try_into().unwrap()),
            1_700_000_000
        );
    }

    #[test]
    fn tick_response_reads_101_byte_records() {
        let mut record = [0u8; TICK_RECORD_SIZE];
        record[0..4].copy_from_slice(&1_700_000_000i32.to_le_bytes());
        record[4..8].copy_from_slice(&2117.5f32.to_le_bytes());
        record[8..12].copy_from_slice(&3f32.to_le_bytes());
        record[12..16].copy_from_slice(&88f32.to_le_bytes());
        record[0x10] = 1;
        let length_word = 0x40 + TICK_RECORD_SIZE;
        let mut frame = vec![0u8; length_word + 8];
        frame[0] = 0x3a;
        frame[1] = 0x6c;
        frame[2..4].copy_from_slice(&TICK_RESPONSE_TYPE.to_le_bytes());
        frame[6..8].copy_from_slice(&(length_word as u16).to_le_bytes());
        frame[0x0e..0x10].copy_from_slice(&1u16.to_le_bytes());
        frame[0x28..0x2c].copy_from_slice(&9u32.to_le_bytes());
        frame[0x2c] = 3;
        frame[0x2d..0x2f].copy_from_slice(&58201u16.to_le_bytes());
        frame[0x48..0x48 + TICK_RECORD_SIZE].copy_from_slice(&record);
        assert!(is_kline_reply(&frame));
        let reply = parse_tick_reply(&frame).unwrap();
        let mut assembler = TickAssembler::new(9, 3, 58201);
        assert!(assembler.push(&reply).unwrap());
        let ticks = assembler.ticks().unwrap();
        assert_eq!(ticks.len(), 1);
        assert_eq!(ticks[0].price, 2117.5);
        assert_eq!(ticks[0].volume, 3.0);
        assert_eq!(ticks[0].open_interest, 88.0);
        assert_eq!(ticks[0].flag, 1);
        assert_eq!(reply.response_type, TICK_RESPONSE_TYPE);
    }

    #[test]
    fn compact_tick_request_matches_linker_builder() {
        assert!(uses_big_tick(3));
        assert!(!uses_big_tick(19));
        assert!(!uses_big_tick(6));
        let frame = encode_compact_tick_request(9, 19, 12001, 0, 1_700_000_300, 500).unwrap();
        assert_eq!(frame.len(), 0x66);
        assert_eq!(&frame[..2], &[0x3a, 0xe6]);
        assert_eq!(u16::from_le_bytes(frame[2..4].try_into().unwrap()), 0x62);
        assert_eq!(u16::from_le_bytes(frame[4..6].try_into().unwrap()), 0x0202);
        assert_eq!(u16::from_le_bytes(frame[6..8].try_into().unwrap()), 9);
        assert_eq!(u64::from_le_bytes(frame[8..16].try_into().unwrap()), 0);
        assert_eq!(u32::from_le_bytes(frame[0x26..0x2a].try_into().unwrap()), 9);
        assert_eq!(frame[0x2a], 19);
        assert_eq!(u16::from_le_bytes(frame[0x2b..0x2d].try_into().unwrap()), 12001);
        assert_eq!(i32::from_le_bytes(frame[0x2d..0x31].try_into().unwrap()), 500);
        assert_eq!(i32::from_le_bytes(frame[0x31..0x35].try_into().unwrap()), 0);
        assert_eq!(
            i32::from_le_bytes(frame[0x35..0x39].try_into().unwrap()),
            1_700_000_300
        );
        assert_eq!(u32::from_le_bytes(frame[0x39..0x3d].try_into().unwrap()), 1);
        assert!(frame[0x3d..].iter().all(|byte| *byte == 0));
        assert!(encode_request(9, 0, 19, 12001, 0, 1, 500).is_err());
        assert!(encode_compact_tick_request(9, 0x40, 1, 0, 1, 500).is_err());
    }

    #[test]
    fn compact_tick_response_reads_17_byte_records() {
        let mut record = [0u8; COMPACT_TICK_RECORD_SIZE];
        record[0..4].copy_from_slice(&1_700_000_000i32.to_le_bytes());
        record[4..8].copy_from_slice(&512.5f32.to_le_bytes());
        record[8..12].copy_from_slice(&4f32.to_le_bytes());
        record[0x0c..0x10].copy_from_slice(&90f32.to_le_bytes());
        record[0x10] = 2;
        let frame_len = 0x46 + COMPACT_TICK_RECORD_SIZE;
        let mut frame = vec![0u8; frame_len];
        frame[0] = 0x3a;
        frame[1] = 0xe6;
        frame[2..4].copy_from_slice(&((frame_len - 4) as u16).to_le_bytes());
        frame[4..6].copy_from_slice(&KLINE_RESPONSE_TYPE.to_le_bytes());
        frame[6..8].copy_from_slice(&9u16.to_le_bytes());
        frame[0x0c..0x0e].copy_from_slice(&1u16.to_le_bytes());
        frame[0x0e..0x10].copy_from_slice(&0u16.to_le_bytes());
        frame[0x26..0x2a].copy_from_slice(&9u32.to_le_bytes());
        frame[0x2a] = 19;
        frame[0x2b..0x2d].copy_from_slice(&12001u16.to_le_bytes());
        frame[0x31..0x35].copy_from_slice(&1i32.to_le_bytes());
        frame[0x46..].copy_from_slice(&record);
        assert!(is_kline_reply(&frame));
        assert!(is_compact_tick_reply(&frame));
        assert!(parse_reply(&frame).is_err());
        let reply = parse_compact_tick_reply(&frame).unwrap();
        assert_eq!(reply.request_id, 9);
        assert_eq!(reply.segment_index, 0);
        let mut assembler = TickAssembler::new_compact(9, 19, 12001);
        assert!(assembler.push(&reply).unwrap());
        let ticks = assembler.ticks().unwrap();
        assert_eq!(ticks.len(), 1);
        assert_eq!(ticks[0].price, 512.5);
        assert_eq!(ticks[0].volume, 4.0);
        assert_eq!(ticks[0].open_interest, 90.0);
        assert_eq!(ticks[0].flag, 2);
        assert!(last_tick_uses_quote_open_interest(19, true));
        assert!(!last_tick_uses_quote_open_interest(0, true));
        assert!(!last_tick_uses_quote_open_interest(23, false));
        assert!(last_tick_uses_quote_open_interest(3, false));

        let mut assembler = TickAssembler::new_compact(9, 19, 12001);
        for index in 0..3u16 {
            let mut part = frame.clone();
            part[0x0c..0x0e].copy_from_slice(&3u16.to_le_bytes());
            part[0x0e..0x10].copy_from_slice(&index.to_le_bytes());
            let part_reply = parse_compact_tick_reply(&part).unwrap();
            assert_eq!(part_reply.segment_index, index);
            let complete = assembler.push(&part_reply).unwrap();
            assert_eq!(complete, index == 2);
        }
        assert_eq!(assembler.ticks().unwrap().len(), 3);
    }

    fn beijing_unix(text: &str) -> i64 {
        let (day, clock) = text.split_once(' ').unwrap();
        let mut date = day.split('-');
        let year: i32 = date.next().unwrap().parse().unwrap();
        let month: u32 = date.next().unwrap().parse().unwrap();
        let day_n: u32 = date.next().unwrap().parse().unwrap();
        let mut time = clock.split(':');
        let hour: i64 = time.next().unwrap().parse().unwrap();
        let minute: i64 = time.next().unwrap().parse().unwrap();
        let second: i64 = time.next().unwrap().parse().unwrap();
        crate::session_time::rata_die(year, month, day_n).unwrap() as i64 * 86_400
            - 719_163 * 86_400
            + hour * 3600
            + minute * 60
            + second
            - 8 * 3600
    }

    #[test]
    fn live_day_merge_keeps_open_and_appends_the_next_trade_date() {
        if crate::trade_calendar::load_calendar().is_err() {
            return;
        }
        let mut bars = vec![Bar {
            time_unix: beijing_unix("2026-12-24 11:29:41"),
            open: 2105.0,
            high: 2131.0,
            low: 2105.0,
            close: 2111.0,
            volume: 5247.0,
            open_interest: 7887.0,
            settlement: 0.0,
        }];
        assert!(merge_live_day_bar(
            &mut bars,
            3,
            58201,
            LiveDayQuote {
                time_unix: beijing_unix("2026-12-24 14:00:00"),
                open: Some(2100.0),
                last: Some(2120.0),
                high: Some(2135.0),
                low: Some(2104.0),
                volume: Some(5300.0),
                open_interest: Some(7900.0),
            },
        ));
        assert_eq!(bars.len(), 1);
        assert_eq!(bars[0].open, 2105.0);
        assert_eq!(bars[0].close, 2120.0);
        assert_eq!(bars[0].high, 2135.0);
        assert_eq!(bars[0].low, 2104.0);
        assert_eq!(bars[0].time_unix, beijing_unix("2026-12-24 14:00:00"));
        assert!(merge_live_day_bar(
            &mut bars,
            3,
            58201,
            LiveDayQuote {
                time_unix: beijing_unix("2026-12-24 21:30:00"),
                open: Some(2122.0),
                last: Some(2124.0),
                high: Some(2126.0),
                low: Some(2120.0),
                volume: Some(100.0),
                open_interest: Some(7910.0),
            },
        ));
        assert_eq!(bars.len(), 2);
        assert_eq!(bars[1].open, 2122.0);
        assert_eq!(bars[1].close, 2124.0);
        assert_eq!(bars[1].time_unix, beijing_unix("2026-12-24 21:30:00"));
        assert!(merge_live_day_bar(
            &mut bars,
            3,
            58201,
            LiveDayQuote {
                time_unix: beijing_unix("2026-12-24 21:31:00"),
                open: Some(2122.0),
                last: Some(0.0),
                high: Some(2126.0),
                low: Some(2120.0),
                volume: Some(0.0),
                open_interest: Some(7910.0),
            },
        ));
        assert_eq!(bars[1].close, 2124.0);
        assert_eq!(bars[1].volume, 100.0);
        assert!(!merge_live_day_bar(
            &mut bars,
            3,
            58201,
            LiveDayQuote {
                time_unix: beijing_unix("2026-12-24 21:32:00"),
                open: Some(2122.0),
                last: Some(2124.0),
                high: Some(2126.0),
                low: Some(0.0),
                volume: Some(100.0),
                open_interest: Some(7910.0),
            },
        ));
        assert_eq!(bars[1].low, 2120.0);
    }

    #[test]
    fn live_week_merge_keeps_prior_volume_and_appends_the_next_week() {
        if crate::trade_calendar::load_calendar().is_err() {
            return;
        }
        let mut bars = vec![Bar {
            time_unix: beijing_unix("2026-12-24 11:29:41"),
            open: 2080.0,
            high: 2131.0,
            low: 2070.0,
            close: 2111.0,
            volume: 18_000.0,
            open_interest: 7887.0,
            settlement: 0.0,
        }];
        let mut state = WeekMonthLive::default();
        assert!(merge_live_week_month_bar(
            &mut bars,
            3,
            58201,
            LiveDayQuote {
                time_unix: beijing_unix("2026-12-24 14:00:00"),
                open: Some(2105.0),
                last: Some(2112.0),
                high: Some(2135.0),
                low: Some(2104.0),
                volume: Some(6000.0),
                open_interest: Some(7900.0),
            },
            &mut state,
            false,
        ));
        assert_eq!(bars.len(), 1);
        assert_eq!(bars[0].open, 2080.0);
        assert_eq!(bars[0].close, 2112.0);
        assert_eq!(bars[0].high, 2135.0);
        assert_eq!(bars[0].volume, 18_000.0);
        assert_eq!(bars[0].open_interest, 7900.0);
        assert!(merge_live_week_month_bar(
            &mut bars,
            3,
            58201,
            LiveDayQuote {
                time_unix: beijing_unix("2026-12-25 21:00:00"),
                open: Some(2120.0),
                last: Some(2122.0),
                high: Some(2124.0),
                low: Some(2118.0),
                volume: Some(80.0),
                open_interest: Some(7910.0),
            },
            &mut state,
            false,
        ));
        assert_eq!(bars.len(), 2);
        assert_eq!(bars[1].open, 2120.0);
        assert_eq!(bars[1].volume, 80.0);
    }

    #[test]
    fn live_month_merge_keeps_the_month_open() {
        if crate::trade_calendar::load_calendar().is_err() {
            return;
        }
        let mut bars = vec![Bar {
            time_unix: beijing_unix("2026-12-24 11:29:41"),
            open: 2000.0,
            high: 2131.0,
            low: 1990.0,
            close: 2111.0,
            volume: 40_000.0,
            open_interest: 7887.0,
            settlement: 0.0,
        }];
        let mut state = WeekMonthLive::default();
        assert!(merge_live_week_month_bar(
            &mut bars,
            3,
            58201,
            LiveDayQuote {
                time_unix: beijing_unix("2026-12-24 14:52:52"),
                open: Some(2105.0),
                last: Some(2111.0),
                high: Some(2131.0),
                low: Some(2105.0),
                volume: Some(6037.0),
                open_interest: Some(7716.0),
            },
            &mut state,
            true,
        ));
        assert_eq!(bars.len(), 1);
        assert_eq!(bars[0].open, 2000.0);
        assert_eq!(bars[0].close, 2111.0);
        assert_eq!(bars[0].volume, 40_000.0);
        assert_eq!(bars[0].open_interest, 7716.0);
    }

    #[test]
    fn live_minute_slot_updates_the_same_bucket_and_appends_the_next() {
        if crate::trade_calendar::load_calendar().is_err() {
            return;
        }
        let mut slot = MinuteLiveSlot {
            bar: Bar {
                time_unix: beijing_unix("2026-12-24 14:52:10"),
                open: 2110.0,
                high: 2112.0,
                low: 2109.0,
                close: 2111.0,
                volume: 20.0,
                open_interest: 7700.0,
                settlement: 0.0,
            },
            counter: 0,
            volume_baseline: None,
            applied_time: 0,
            applied_volume: None,
        };
        assert!(update_minute_slot(
            &mut slot,
            3,
            58201,
            1,
            LiveDayQuote {
                time_unix: beijing_unix("2026-12-24 14:52:40"),
                open: Some(2105.0),
                last: Some(2112.0),
                high: Some(2131.0),
                low: Some(2105.0),
                volume: Some(6000.0),
                open_interest: Some(7710.0),
            },
        ));
        assert_eq!(slot.bar.open, 2110.0);
        assert_eq!(slot.bar.close, 2112.0);
        assert_eq!(slot.bar.high, 2112.0);
        assert_eq!(slot.bar.volume, 20.0);
        assert!(update_minute_slot(
            &mut slot,
            3,
            58201,
            1,
            LiveDayQuote {
                time_unix: beijing_unix("2026-12-24 14:52:52"),
                open: Some(2105.0),
                last: Some(2108.0),
                high: Some(2131.0),
                low: Some(2105.0),
                volume: Some(6006.0),
                open_interest: Some(7716.0),
            },
        ));
        assert_eq!(slot.bar.close, 2108.0);
        assert_eq!(slot.bar.low, 2108.0);
        assert_eq!(slot.bar.volume, 26.0);
        let mut bars = vec![slot.bar.clone()];
        bars[0].time_unix = beijing_unix("2026-12-24 14:52:10");
        let mut counter = 0;
        assert!(merge_live_minute_bar(&mut bars, &slot, 1, &mut counter));
        assert_eq!(bars.len(), 1);
        assert_eq!(bars[0].close, 2108.0);
        assert!(update_minute_slot(
            &mut slot,
            3,
            58201,
            1,
            LiveDayQuote {
                time_unix: beijing_unix("2026-12-24 14:53:01"),
                open: Some(2105.0),
                last: Some(2109.0),
                high: Some(2131.0),
                low: Some(2105.0),
                volume: Some(6010.0),
                open_interest: Some(7718.0),
            },
        ));
        assert_eq!(slot.bar.open, 2109.0);
        assert_eq!(slot.bar.volume, 4.0);
        assert!(merge_live_minute_bar(&mut bars, &slot, 1, &mut counter));
        assert_eq!(bars.len(), 2);
        assert_eq!(bars[1].close, 2109.0);
    }

    #[test]
    fn last_day_bar_follows_quote_and_keeps_high_low_outside_open_close() {
        let mut bar = Bar {
            time_unix: 1_700_000_000,
            open: 10.0,
            high: 12.0,
            low: 9.0,
            close: 11.0,
            volume: 3.0,
            open_interest: 4.0,
            settlement: 0.0,
        };
        refresh_last_period_bar(
            &mut bar,
            LastBarQuote {
                open: Some(10.5),
                last: Some(13.0),
                high: Some(12.5),
                low: Some(10.0),
                volume: Some(8.0),
                open_interest: Some(6.0),
            },
        );
        assert_eq!(bar.open, 10.5);
        assert_eq!(bar.close, 13.0);
        assert_eq!(bar.high, 13.0);
        assert_eq!(bar.low, 10.0);
        assert_eq!(bar.volume, 8.0);
        assert_eq!(bar.open_interest, 6.0);
        let mut blank = Bar {
            time_unix: 0,
            open: 1.0,
            high: 1.0,
            low: 1.0,
            close: 1.0,
            volume: 1.0,
            open_interest: 1.0,
            settlement: 0.0,
        };
        refresh_last_period_bar(
            &mut blank,
            LastBarQuote {
                last: Some(9.0),
                ..LastBarQuote::default()
            },
        );
        assert_eq!(blank.close, 9.0);
        assert_eq!(blank.high, 9.0);
        let mut history_only = Bar {
            time_unix: 1_700_000_000,
            open: 10.0,
            high: 9.0,
            low: 11.0,
            close: 10.5,
            volume: 3.0,
            open_interest: 4.0,
            settlement: 0.0,
        };
        refresh_last_period_bar(&mut history_only, LastBarQuote::default());
        assert_eq!(history_only.close, 10.5);
        assert_eq!(history_only.high, 10.5);
        assert_eq!(history_only.low, 10.0);
    }

    #[test]
    fn minute_request_matches_period_linker_builder() {
        let frame = encode_minute_request(7, 8, 2, 3, 58201, 1_700_000_000, 0, -600).unwrap();
        assert_eq!(frame.len(), 0x48);
        assert_eq!(&frame[..6], &[0x3a, 0x6c, 0x9d, 0x02, 0x00, 0xbf]);
        assert_eq!(u16::from_le_bytes(frame[6..8].try_into().unwrap()), 0x40);
        assert_eq!(u16::from_le_bytes(frame[8..10].try_into().unwrap()), 8);
        assert_eq!(u32::from_le_bytes(frame[0x28..0x2c].try_into().unwrap()), 7);
        assert_eq!(frame[0x2c], 3);
        assert_eq!(u16::from_le_bytes(frame[0x2d..0x2f].try_into().unwrap()), 58201);
        assert_eq!(frame[0x2f], 2);
        assert_eq!(
            i32::from_le_bytes(frame[0x30..0x34].try_into().unwrap()),
            1_700_000_000
        );
        assert_eq!(i32::from_le_bytes(frame[0x34..0x38].try_into().unwrap()), 0);
        assert_eq!(i32::from_le_bytes(frame[0x38..0x3c].try_into().unwrap()), -600);
        assert_eq!(frame[0x3c], 0);
        assert_eq!(frame[0x3d], 1);
        assert!(encode_minute_request(7, 8, 6, 3, 58201, 0, 1, -600).is_err());
        let older = encode_minute_request(
            7,
            8,
            2,
            3,
            58201,
            minute_continue_time(1_700_000_000),
            0,
            -600,
        )
        .unwrap();
        assert_eq!(
            i32::from_le_bytes(older[0x30..0x34].try_into().unwrap()),
            1_699_999_999
        );
        assert_eq!(i32::from_le_bytes(older[0x34..0x38].try_into().unwrap()), 0);
        assert_eq!(older[0x3d], 1);
    }

    #[test]
    fn minute_response_reads_36_byte_records() {
        let mut record = [0u8; MINUTE_RECORD_SIZE];
        record[0..4].copy_from_slice(&1_700_000_000i32.to_le_bytes());
        record[4..8].copy_from_slice(&2100f32.to_le_bytes());
        record[8..12].copy_from_slice(&2110f32.to_le_bytes());
        record[12..16].copy_from_slice(&2120f32.to_le_bytes());
        record[16..20].copy_from_slice(&2090f32.to_le_bytes());
        record[20..24].copy_from_slice(&15f32.to_le_bytes());
        let mut frame = vec![0u8; 0x48 + MINUTE_RECORD_SIZE];
        frame[0] = 0x3a;
        frame[1] = 0x6c;
        frame[2..4].copy_from_slice(&MINUTE_RESPONSE_TYPE.to_le_bytes());
        frame[6..8].copy_from_slice(&((0x48 + MINUTE_RECORD_SIZE - 8) as u16).to_le_bytes());
        frame[0x0e..0x10].copy_from_slice(&1u16.to_le_bytes());
        frame[0x28..0x2c].copy_from_slice(&7u32.to_le_bytes());
        frame[0x2c] = 3;
        frame[0x2d..0x2f].copy_from_slice(&58201u16.to_le_bytes());
        frame[0x2f] = 2;
        frame[0x48..].copy_from_slice(&record);
        assert!(is_kline_reply(&frame));
        let reply = parse_reply(&frame).unwrap();
        let mut assembler = SegmentAssembler::new(7, 3, 58201, 2);
        assert!(assembler.push(&reply).unwrap());
        let bars = assembler.bars().unwrap();
        assert_eq!(bars.len(), 1);
        assert_eq!(bars[0].close, 2110.0);
        assert_eq!(bars[0].high, 2120.0);
        assert_eq!(bars[0].low, 2090.0);
    }

    #[test]
    fn minute_payload_divisible_by_day_stride_stays_minute() {
        let mut bytes = Vec::new();
        for index in 0..37 {
            let mut record = [0u8; MINUTE_RECORD_SIZE];
            let time = 1_700_000_000i32 + index * 60;
            record[0..4].copy_from_slice(&time.to_le_bytes());
            record[4..8].copy_from_slice(&2100f32.to_le_bytes());
            record[8..12].copy_from_slice(&2110f32.to_le_bytes());
            record[12..16].copy_from_slice(&2120f32.to_le_bytes());
            record[16..20].copy_from_slice(&2090f32.to_le_bytes());
            record[20..24].copy_from_slice(&15f32.to_le_bytes());
            record[24..28].copy_from_slice(&800f32.to_le_bytes());
            bytes.extend_from_slice(&record);
        }
        assert_eq!(bytes.len() % DAY_RECORD_SIZE, 0);
        let mut assembler = SegmentAssembler::new(7, 3, 58201, 1);
        assembler.bytes = bytes;
        let bars = assembler.bars().unwrap();
        assert_eq!(bars.len(), 37);
        assert_eq!(bars[0].close, 2110.0);
        assert_eq!(bars[0].open_interest, 800.0);
    }

    #[test]
    fn extra_minute_periods_use_restored_request_codes() {
        assert_eq!(period_code(Period::Min10), Some(0x0f));
        assert_eq!(period_code(Period::Hour3), Some(0x0d));
        assert_eq!(period_code(Period::Week), Some(7));
        assert_eq!(period_code(Period::Month), Some(8));
        assert!(uses_minute_request(0x0f));
        assert!(!uses_day_response(1));
    }
}
