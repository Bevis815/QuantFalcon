// SPDX-License-Identifier: GPL-3.0-only
//! Local formula helpers whose algorithms are written in `funcDes.json`.
//! Live quote fields, settlement and average price stay refused.

use crate::code_table;
use crate::error::CoreError;
use crate::indicator;
use crate::kline::{self, Bar, Period};
use std::time::{SystemTime, UNIX_EPOCH};

pub fn refuse(message: &str) -> CoreError {
    CoreError::invalid("formula", message)
}

pub fn const_series(len: usize, value: f64) -> Vec<Option<f64>> {
    vec![Some(value); len]
}

pub fn empty_series(len: usize) -> Vec<Option<f64>> {
    vec![None; len]
}

pub fn ceiling_xy(x: f64, y: f64) -> Option<f64> {
    if !x.is_finite() || !y.is_finite() || y == 0.0 {
        return None;
    }
    if x > 0.0 && y < 0.0 {
        return None;
    }
    let ratio = x / y;
    let rounded = if x >= 0.0 && y > 0.0 {
        ratio.ceil()
    } else if x < 0.0 && y < 0.0 {
        ratio.ceil()
    } else {
        // X negative, Y positive: round toward zero.
        ratio.trunc()
    };
    let value = rounded * y;
    value.is_finite().then_some(value)
}

pub fn adma(series: &[Option<f64>], period: usize, fast: f64, slow: f64) -> Vec<Option<f64>> {
    let mut out = vec![None; series.len()];
    if period == 0 || fast <= 0.0 || slow <= 0.0 {
        return out;
    }
    let Ok(ema) = ema_optional(series, period) else {
        return out;
    };
    for index in period..series.len() {
        let Some(price) = series[index] else { continue };
        let Some(prev) = series[index - period] else { continue };
        let Some(prev_ema) = ema[index - 1] else { continue };
        let mut volatility = 0.0;
        let mut ok = true;
        for slot in (index + 1 - period)..=index {
            let Some(curr) = series[slot] else {
                ok = false;
                break;
            };
            let Some(before) = series[slot - 1] else {
                ok = false;
                break;
            };
            volatility += (curr - before).abs();
        }
        if !ok || volatility == 0.0 {
            continue;
        }
        let er = (price - prev).abs() / volatility;
        let fast_sc = 2.0 / (fast + 1.0);
        let slow_sc = 2.0 / (slow + 1.0);
        let smooth = er * (fast_sc - slow_sc) + slow_sc;
        let constant = smooth * smooth;
        out[index] = Some(prev_ema + constant * (price - prev_ema));
    }
    out
}

fn ema_optional(series: &[Option<f64>], period: usize) -> Result<Vec<Option<f64>>, CoreError> {
    let mut compact = Vec::new();
    for value in series {
        let Some(number) = *value else {
            return Err(CoreError::invalid("formula", "ADMA 输入含空值"));
        };
        compact.push(number);
    }
    indicator::ema(&compact, period)
}

pub fn refx1(series: &[Option<f64>], lag: usize) -> Vec<Option<f64>> {
    let mut out = vec![None; series.len()];
    if series.is_empty() {
        return out;
    }
    let last = series.iter().rev().find_map(|value| *value);
    for index in 0..series.len() {
        let ahead = index + lag;
        out[index] = if ahead < series.len() {
            series[ahead]
        } else {
            last
        };
    }
    out
}

pub fn new_bars1(
    current: &[Option<f64>],
    probe: &[Option<f64>],
    nth: usize,
    high: bool,
) -> Vec<Option<f64>> {
    let mut out = vec![None; current.len()];
    if nth == 0 {
        return out;
    }
    for index in 0..current.len() {
        let Some(limit) = current[index] else { continue };
        let mut found = 0;
        for prev in (0..index).rev() {
            let Some(value) = probe[prev] else { break };
            let hit = if high { value > limit } else { value < limit };
            if hit {
                found += 1;
                if found == nth {
                    out[index] = Some((index - prev) as f64);
                    break;
                }
            }
        }
    }
    out
}

pub fn sort_pick(kind: f64, pos: usize, cols: &[Vec<Option<f64>>], index: usize) -> Option<f64> {
    let mut values = Vec::new();
    for col in cols {
        values.push(col.get(index).copied().flatten()?);
    }
    if pos == 0 || pos > values.len() {
        return None;
    }
    values.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    if kind != 0.0 {
        values.reverse();
    }
    Some(values[pos - 1])
}

pub fn sort_pos(kind: f64, pos: usize, cols: &[Vec<Option<f64>>], index: usize) -> Option<f64> {
    let mut pairs = Vec::new();
    for (slot, col) in cols.iter().enumerate() {
        pairs.push((col.get(index).copied().flatten()?, slot + 1));
    }
    if pos == 0 || pos > pairs.len() {
        return None;
    }
    pairs.sort_by(|a, b| {
        let order = a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal);
        if kind != 0.0 {
            order.reverse()
        } else {
            order
        }
        .then(a.1.cmp(&b.1))
    });
    Some(pairs[pos - 1].1 as f64)
}

pub fn normpdf(x: f64, mu: f64, sigma: f64) -> Option<f64> {
    if sigma <= 0.0 || !x.is_finite() || !mu.is_finite() || !sigma.is_finite() {
        return None;
    }
    let z = (x - mu) / sigma;
    let value = (-0.5 * z * z).exp() / (sigma * (2.0 * std::f64::consts::PI).sqrt());
    value.is_finite().then_some(value)
}

pub fn numpow(series: &[Option<f64>], period: usize, power: f64) -> Vec<Option<f64>> {
    let mut out = vec![None; series.len()];
    if period == 0 {
        return out;
    }
    for index in 0..series.len() {
        if index + 1 < period {
            continue;
        }
        let mut sum = 0.0;
        let mut ok = true;
        for back in 0..period {
            let Some(value) = series[index - back] else {
                ok = false;
                break;
            };
            sum += ((period - back) as f64).powf(power) * value;
        }
        if ok {
            out[index] = Some(sum);
        }
    }
    out
}

pub fn rand_int(low: f64, high: f64, salt: u64) -> Option<f64> {
    if !low.is_finite() || !high.is_finite() || low > high || (high - low) < 1.0 {
        return None;
    }
    let start = low.ceil() as i64;
    let end = high.floor() as i64;
    if start > end {
        return None;
    }
    let span = (end - start + 1) as u64;
    let mut state = salt ^ 0x9E37_79B9_7F4A_7C15;
    state ^= state << 13;
    state ^= state >> 7;
    state ^= state << 17;
    Some((start + (state % span) as i64) as f64)
}

pub fn t0_to_time(seconds: f64) -> Option<f64> {
    if !seconds.is_finite() || seconds < 0.0 {
        return None;
    }
    let total = seconds.trunc() as i64;
    let hour = total / 3600;
    let minute = (total % 3600) / 60;
    let second = total % 60;
    Some((hour * 10_000 + minute * 100 + second) as f64)
}

pub fn time_to_t0(hhmmss: f64) -> Option<f64> {
    if !hhmmss.is_finite() || hhmmss < 0.0 {
        return None;
    }
    let raw = hhmmss.trunc() as i64;
    let hour = raw / 10_000;
    let minute = (raw / 100) % 100;
    let second = raw % 100;
    if minute > 59 || second > 59 {
        return None;
    }
    Some((hour * 3600 + minute * 60 + second) as f64)
}

pub fn wave_extreme(series: &[Option<f64>], index: usize, span: usize, peak: bool) -> Option<f64> {
    if span == 0 || index < span || index + span >= series.len() {
        return Some(0.0);
    }
    let Some(current) = series[index] else {
        return Some(0.0);
    };
    for slot in (index - span)..index {
        let Some(value) = series[slot] else {
            return Some(0.0);
        };
        if peak && value >= current || !peak && value <= current {
            return Some(0.0);
        }
    }
    for slot in (index + 1)..=(index + span) {
        let Some(value) = series[slot] else {
            return Some(0.0);
        };
        if peak && value >= current || !peak && value <= current {
            return Some(0.0);
        }
    }
    Some(1.0)
}

pub fn cond_bars(left: &[Option<f64>], right: &[Option<f64>]) -> Vec<Option<f64>> {
    let mut out = vec![None; left.len()];
    let mut last_left = None;
    let mut last_right = None;
    for index in 0..left.len() {
        if matches!(left[index], Some(value) if value != 0.0) {
            last_left = Some(index);
        }
        if matches!(right[index], Some(value) if value != 0.0) {
            last_right = Some(index);
        }
        out[index] = match (last_left, last_right) {
            (Some(a), Some(b)) if a != b => Some(a.abs_diff(b) as f64),
            _ => None,
        };
    }
    out
}

fn last_true(cond: &[Option<f64>], from: usize) -> Option<usize> {
    (0..=from).rev().find(|index| matches!(cond[*index], Some(value) if value != 0.0))
}

fn prior_true(cond: &[Option<f64>], before: usize) -> Option<usize> {
    if before == 0 {
        return None;
    }
    (0..before).rev().find(|index| matches!(cond[*index], Some(value) if value != 0.0))
}

pub fn horizontal_line(cond: &[Option<f64>], data: &[Option<f64>]) -> Vec<Option<f64>> {
    let mut out = vec![None; cond.len()];
    let mut level = None;
    for index in 0..cond.len() {
        if matches!(cond[index], Some(value) if value != 0.0) {
            level = data[index];
        }
        out[index] = level;
    }
    out
}

fn pair_anchors(
    cond1: &[Option<f64>],
    data1: &[Option<f64>],
    cond2: &[Option<f64>],
    data2: &[Option<f64>],
    index: usize,
) -> Option<(usize, f64, usize, f64)> {
    let first = last_true(cond1, index)?;
    let second = prior_true(cond2, first).or_else(|| last_true(cond2, index))?;
    Some((first, data1[first]?, second, data2[second]?))
}

pub fn trend_line(
    cond1: &[Option<f64>],
    data1: &[Option<f64>],
    cond2: &[Option<f64>],
    data2: &[Option<f64>],
) -> Vec<Option<f64>> {
    let mut out = vec![None; cond1.len()];
    for index in 0..cond1.len() {
        let Some((a, pa, b, pb)) = pair_anchors(cond1, data1, cond2, data2, index) else {
            continue;
        };
        if a == b {
            out[index] = Some(pa);
            continue;
        }
        let t = (index as f64 - b as f64) / (a as f64 - b as f64);
        out[index] = Some(pb + (pa - pb) * t);
    }
    out
}

pub fn golden_line(
    cond1: &[Option<f64>],
    data1: &[Option<f64>],
    cond2: &[Option<f64>],
    data2: &[Option<f64>],
    ratio: f64,
) -> Vec<Option<f64>> {
    let mut out = vec![None; cond1.len()];
    for index in 0..cond1.len() {
        let Some((_, pa, _, pb)) = pair_anchors(cond1, data1, cond2, data2, index) else {
            continue;
        };
        out[index] = Some(pb + (pa - pb) * ratio);
    }
    out
}

pub fn angle_line(
    cond1: &[Option<f64>],
    data1: &[Option<f64>],
    cond2: &[Option<f64>],
    data2: &[Option<f64>],
    ratio: f64,
) -> Vec<Option<f64>> {
    // Angle line joins DATA1 to DATA1 + ratio * (DATA2-DATA1), then extends.
    let mut out = vec![None; cond1.len()];
    for index in 0..cond1.len() {
        let Some((a, pa, b, pb)) = pair_anchors(cond1, data1, cond2, data2, index) else {
            continue;
        };
        let end = pa + (pb - pa) * ratio;
        if a == b {
            out[index] = Some(pa);
            continue;
        }
        let t = (index as f64 - a as f64) / (b as f64 - a as f64);
        out[index] = Some(pa + (end - pa) * t);
    }
    out
}

pub fn wave_ruler(
    cond1: &[Option<f64>],
    data1: &[Option<f64>],
    cond2: &[Option<f64>],
    data2: &[Option<f64>],
    cond3: &[Option<f64>],
    data3: &[Option<f64>],
    ratio: f64,
) -> Vec<Option<f64>> {
    let mut out = vec![None; cond1.len()];
    for index in 0..cond1.len() {
        let Some(first) = last_true(cond1, index) else { continue };
        let Some(second) = prior_true(cond2, first) else { continue };
        let Some(third) = prior_true(cond3, second) else { continue };
        let (Some(p1), Some(p2), Some(p3)) = (data1[first], data2[second], data3[third]) else {
            continue;
        };
        out[index] = Some(p3 + ratio * (p2 - p1));
    }
    out
}

pub fn divergence(
    left: &[Option<f64>],
    right: &[Option<f64>],
    side: usize,
    span: usize,
    high: bool,
) -> Vec<Option<f64>> {
    let mut out = vec![None; left.len()];
    if side == 0 || span == 0 {
        return out;
    }
    for index in 0..left.len() {
        if index < span {
            out[index] = Some(0.0);
            continue;
        }
        let start = index - span;
        let mut pivots = Vec::new();
        for slot in start..index {
            if slot < side || slot + side >= left.len() {
                continue;
            }
            if matches!(wave_extreme(left, slot, side, high), Some(1.0)) {
                pivots.push(slot);
            }
        }
        if pivots.len() < 2 {
            out[index] = Some(0.0);
            continue;
        }
        let prev = pivots[pivots.len() - 2];
        let last = pivots[pivots.len() - 1];
        let (Some(x_prev), Some(x_last), Some(y_prev), Some(y_last)) =
            (left[prev], left[last], right[prev], right[last])
        else {
            out[index] = Some(0.0);
            continue;
        };
        let hit = if high {
            x_last > x_prev && y_last <= y_prev
        } else {
            x_last < x_prev && y_last >= y_prev
        };
        out[index] = Some(if hit { 1.0 } else { 0.0 });
    }
    out
}

fn yang(bar: &Bar) -> bool {
    bar.close > bar.open
}
fn yin(bar: &Bar) -> bool {
    bar.close < bar.open
}
fn body(bar: &Bar) -> f64 {
    (bar.close - bar.open).abs()
}
fn body_high(bar: &Bar) -> f64 {
    bar.open.max(bar.close)
}
fn body_low(bar: &Bar) -> f64 {
    bar.open.min(bar.close)
}
fn bar_at(bars: &[Bar], index: usize, back: usize) -> Option<&Bar> {
    index.checked_sub(back).and_then(|slot| bars.get(slot))
}
fn hhv_high(bars: &[Bar], index: usize, period: usize) -> Option<f64> {
    if period == 0 || index + 1 < period {
        return None;
    }
    Some(
        bars[index + 1 - period..=index]
            .iter()
            .map(|bar| bar.high)
            .fold(f64::NEG_INFINITY, f64::max),
    )
}
fn llv_low(bars: &[Bar], index: usize, period: usize) -> Option<f64> {
    if period == 0 || index + 1 < period {
        return None;
    }
    Some(
        bars[index + 1 - period..=index]
            .iter()
            .map(|bar| bar.low)
            .fold(f64::INFINITY, f64::min),
    )
}
fn every_yin(bars: &[Bar], index: usize, period: usize) -> bool {
    period > 0
        && index + 1 >= period
        && (0..period).all(|back| yin(&bars[index - back]))
}
fn every_yang(bars: &[Bar], index: usize, period: usize) -> bool {
    period > 0
        && index + 1 >= period
        && (0..period).all(|back| yang(&bars[index - back]))
}

pub fn k_state(bars: &[Bar], index: usize, name: &str) -> Option<f64> {
    let bar = bars.get(index)?;
    let prev = index.checked_sub(1).and_then(|slot| bars.get(slot));
    let prev2 = index.checked_sub(2).and_then(|slot| bars.get(slot));
    let hit = match name {
        "十字线" => {
            let range = bar.high - bar.low;
            range > 1e-6 && body(bar) <= 1e-6
        }
        "光头阳线" => yang(bar) && (bar.close - bar.high).abs() <= 1e-6,
        "光头阴线" => yin(bar) && (bar.close - bar.low).abs() <= 1e-6,
        "红三兵" => every_yang(bars, index, 3)
            && prev.zip(prev2).is_some_and(|(p1, p2)| p1.close > p2.close && bar.close > p1.close),
        "末路红卫兵" => every_yang(bars, index, 3)
            && prev.zip(prev2).is_some_and(|(p1, p2)| body(bar) < body(p1) && body(p1) < body(p2)),
        "三只乌鸦" => every_yin(bars, index, 3)
            && prev.zip(prev2).is_some_and(|(p1, p2)| p1.close < p2.close && bar.close < p1.close),
        "多方炮" => prev.zip(prev2).is_some_and(|(p1, p2)| yang(p2) && yin(p1) && yang(bar)),
        "空方炮" => prev.zip(prev2).is_some_and(|(p1, p2)| yin(p2) && yang(p1) && yin(bar)),
        "并排阳线" => prev.zip(prev2).is_some_and(|(p1, p2)| {
            every_yang(bars, index, 3)
                && bar.open > p2.close
                && ((bar.low - p1.low).abs() <= 1e-6 || bar.low < p1.low)
                && bar.high >= p1.high
        }),
        "向上跳空缺口" => prev.is_some_and(|p| bar.low > p.high),
        "看涨吞没线" => prev.is_some_and(|p| yin(p) && yang(bar) && bar.open <= p.close && bar.close >= p.open),
        "看跌吞没线" => prev.is_some_and(|p| yang(p) && yin(bar) && bar.open >= p.close && bar.close <= p.open),
        "乌云盖顶" => prev.is_some_and(|p| {
            yang(p) && yin(bar) && bar.open > p.close && bar.close < p.close && bar.close > p.open
        }),
        "孕线" => prev.is_some_and(|p| body_high(bar) < body_high(p) && body_low(bar) > body_low(p)),
        "看涨提腰带线" => yang(bar) && (bar.open - bar.low).abs() < 1e-9 && body(bar) > (bar.high - bar.low) * 0.6,
        "看跌提腰带线" => yin(bar) && (bar.open - bar.high).abs() < 1e-9 && body(bar) > (bar.high - bar.low) * 0.6,
        "跳高上扬" => prev.zip(prev2).is_some_and(|(p1, p2)| {
            yang(p2) && yin(p1) && yang(bar) && p1.open < p2.close && bar.close > p1.open
        }),
        "双飞乌鸦" => prev.is_some_and(|p| every_yin(bars, index, 2) && bar.close < p.close),
        "跳空并排阳线" => prev.zip(prev2).is_some_and(|(p1, _)| {
            every_yang(bars, index, 2)
                && bar.close < body_low(p1)
                && ((bar.low - body_low(p1)).abs() <= 1e-6 || bar.low < body_low(p1))
                && ((bar.close - body_low(p1)).abs() <= 1e-6 || bar.close < body_low(p1))
                && body_low(bar) > body_low(p1)
        }),
        "上涨分离线" => prev.is_some_and(|p| yin(p) && yang(bar) && (bar.open - p.open).abs() <= 1e-6),
        "下跌分离线" => prev.is_some_and(|p| yang(p) && yin(bar) && (bar.open - p.open).abs() <= 1e-6),
        "上涨汇合线" => prev.is_some_and(|p| yang(p) && yin(bar) && (bar.close - p.close).abs() > 1e-6),
        "下跌汇合线" => prev.is_some_and(|p| yin(p) && yang(bar) && (bar.close - p.close).abs() > 1e-6),
        "阳后双阴阳" => prev.zip(prev2).is_some_and(|(p1, p2)| yang(p2) && yin(p1) && yang(bar)),
        "阴后双阳阴" => prev.zip(prev2).is_some_and(|(p1, p2)| yin(p2) && yang(p1) && yin(bar)),
        "叠叠多方炮" => index >= 4
            && yang(&bars[index - 4])
            && yin(&bars[index - 3])
            && yang(&bars[index - 2])
            && yin(&bars[index - 1])
            && yang(bar)
            && bar.close > bars[index - 4].close,
        "叠叠空方炮" => index >= 4
            && yin(&bars[index - 4])
            && yang(&bars[index - 3])
            && yin(&bars[index - 2])
            && yang(&bars[index - 1])
            && yin(bar)
            && bar.close < bars[index - 4].close,
        "跳空上涨卷轴线" => prev.zip(prev2).is_some_and(|(p1, p2)| {
            yang(p1)
                && yin(bar)
                && body_high(p2) > body_low(p1)
                && bar.high > body_low(p1)
                && body_low(bar) > body_low(p1)
        }),
        "跳空下跌卷轴线" => prev.zip(prev2).is_some_and(|(p1, p2)| {
            yin(p1)
                && yang(bar)
                && body_low(p2) < body_high(p1)
                && bar.low < body_high(p1)
                && body_high(bar) < body_high(p1)
        }),
        "跳空并排阴阳线" => prev.zip(prev2).is_some_and(|(p1, p2)| {
            yin(p1)
                && yang(bar)
                && p1.open < body_low(p2)
                && ((bar.low - body_low(p2)).abs() <= 1e-6 || bar.low < body_low(p2))
                && ((bar.close - p2.open).abs() <= 1e-6 || bar.close < p2.open)
                && p1.open < bar.low
        }),
        _ => return None,
    };
    Some(if hit { 1.0 } else { 0.0 })
}

fn ma_close(bars: &[Bar], index: usize, period: usize) -> Option<f64> {
    if period == 0 || index + 1 < period {
        return None;
    }
    let start = index + 1 - period;
    let sum: f64 = bars[start..=index].iter().map(|bar| bar.close).sum();
    Some(sum / period as f64)
}

fn prev_two_gap_up(bars: &[Bar], index: usize, ratio: f64) -> bool {
    let Some(bar) = bars.get(index) else {
        return false;
    };
    let Some(prev) = bar_at(bars, index, 1) else {
        return false;
    };
    let Some(prev2) = bar_at(bars, index, 2) else {
        return false;
    };
    let floor = body_low(bar).min(body_low(prev));
    let ceil = body_high(bar).max(body_high(prev));
    yang(prev2)
        && yang(prev)
        && bar.close > prev2.close
        && prev.close > prev2.close
        && bar.low > prev2.low
        && prev.low > prev2.low
        && (1.0 + ratio) * floor > ceil
}

fn hovering_top(bars: &[Bar], index: usize, n: f64) -> bool {
    let Some(bar) = bars.get(index) else {
        return false;
    };
    if index < 5 {
        return false;
    }
    let bodies: Vec<f64> = bars[index + 1 - 5..=index].iter().map(body).collect();
    let floor = bodies.iter().copied().fold(f64::INFINITY, f64::min);
    let ratio = n / 100.0;
    let yang_ok = yang(bar) && body(bar) > floor;
    let window = 5usize;
    if index + 1 < window {
        return false;
    }
    let high = hhv_high(bars, index, window).unwrap_or(bar.high);
    let low = llv_low(bars, index, window).unwrap_or(bar.low);
    yang_ok
        && bar.close > high - (high - low).max(1e-12)
        && (1.0 + ratio) * low > high.min(bar.close)
        && bar.low >= llv_low(bars, index - 1, window).unwrap_or(bar.low)
}

fn v_reversal(bars: &[Bar], index: usize, span: usize, up: bool) -> bool {
    if span == 0 || index < span * 2 {
        return false;
    }
    if up {
        let rising = (0..span).all(|back| bars[index - back].high > bars[index - back - 1].high);
        let lows_up = (0..span).all(|back| bars[index - back].low > bars[index - span].low);
        let pivot = bars[index - span].high;
        let window = hhv_high(bars, index, span * 2 + 1).unwrap_or(pivot);
        rising && lows_up && (pivot - window).abs() >= 1e-6
    } else {
        let falling = (0..span).all(|back| bars[index - back].low < bars[index - back - 1].low);
        let highs_down = (0..span).all(|back| bars[index - back].high < bars[index - span].high);
        let pivot = bars[index - span].low;
        let window = llv_low(bars, index, span * 2 + 1).unwrap_or(pivot);
        falling && highs_down && (pivot - window).abs() >= 1e-6
    }
}

fn hammer(bars: &[Bar], index: usize, ratio: f64, inverted: bool) -> bool {
    let Some(bar) = bars.get(index) else {
        return false;
    };
    let Some(ma) = ma_close(bars, index, 5) else {
        return false;
    };
    let range = bar.high - bar.low;
    if inverted {
        let upper = bar.high - body_high(bar);
        (bar.high - body_low(bar)).abs() >= 1e-6 && range > upper * ratio && bar.close < ma
    } else {
        let lower = body_low(bar) - bar.low;
        (body_high(bar) - bar.low).abs() >= 1e-6 && range > lower * ratio && bar.close > ma
    }
}

fn shooting_star(bars: &[Bar], index: usize, ratio: f64) -> bool {
    let Some(bar) = bars.get(index) else {
        return false;
    };
    let Some(ma) = ma_close(bars, index, 5) else {
        return false;
    };
    let range = bar.high - bar.low;
    let upper = bar.high - body_high(bar);
    (body_low(bar) - bar.high).abs() >= 1e-6 && range > upper * ratio && bar.close > ma
}

fn big_candle(bar: &Bar, params: &[f64], yang_side: bool) -> bool {
    let n1 = params.first().copied().unwrap_or(3.0) / 100.0;
    let n2 = params.get(1).copied().unwrap_or(30.0) / 1000.0;
    if bar.open.abs() <= 1e-6 || bar.high.abs() <= 1e-6 {
        return false;
    }
    if yang_side {
        let body_ratio = bar.close / bar.open;
        body_ratio > 1.0 + n1 && bar.low / bar.high < body_ratio + n2
    } else {
        if bar.close.abs() <= 1e-6 {
            return false;
        }
        let body_ratio = bar.open / bar.close;
        body_ratio > 1.0 + n1 && bar.low / bar.high < body_ratio + n2
    }
}

fn evening_star(bars: &[Bar], index: usize, params: &[f64]) -> bool {
    let first = params.first().copied().unwrap_or(3.0) / 100.0;
    let second = params.get(1).copied().unwrap_or(5.0) / 100.0;
    let Some(left) = bar_at(bars, index, 2) else {
        return false;
    };
    let Some(mid) = bar_at(bars, index, 1) else {
        return false;
    };
    let bar = &bars[index];
    if left.open.abs() <= 1e-6 || mid.close.abs() <= 1e-6 || bar.open.abs() <= 1e-6 {
        return false;
    }
    mid.close / mid.open.max(1e-12) > 1.0 + first
        && mid.open > left.close
        && (mid.open - mid.close).abs() / mid.close.abs() < second
        && bar.close / bar.open < 1.0 - first
        && bar.close < mid.close
}

fn ma_spider(bars: &[Bar], index: usize, params: &[f64], golden: bool) -> bool {
    let p1 = params.first().copied().unwrap_or(5.0).max(1.0) as usize;
    let p2 = params.get(1).copied().unwrap_or(10.0).max(1.0) as usize;
    let p3 = params.get(2).copied().unwrap_or(20.0).max(1.0) as usize;
    let order = |slot: usize| match (ma_close(bars, slot, p1), ma_close(bars, slot, p2), ma_close(bars, slot, p3)) {
        (Some(short), Some(mid), Some(long)) if golden => short > mid && mid > long,
        (Some(short), Some(mid), Some(long)) => short < mid && mid < long,
        _ => false,
    };
    index > 0 && order(index) && !order(index - 1)
}

fn guillotine(bars: &[Bar], index: usize, params: &[f64]) -> bool {
    let p1 = params.first().copied().unwrap_or(5.0).max(1.0) as usize;
    let p2 = params.get(1).copied().unwrap_or(10.0).max(1.0) as usize;
    let p3 = params.get(2).copied().unwrap_or(20.0).max(1.0) as usize;
    let bar = &bars[index];
    match (ma_close(bars, index, p1), ma_close(bars, index, p2), ma_close(bars, index, p3)) {
        (Some(a), Some(b), Some(c)) => {
            let top = a.max(b).max(c);
            let bottom = a.min(b).min(c);
            yin(bar) && bar.open > top && bar.close < bottom
        }
        _ => false,
    }
}

pub fn k_state_n(bars: &[Bar], index: usize, name: &str, params: &[f64]) -> Option<f64> {
    let bar = bars.get(index)?;
    let hit = match name {
        "上升三法" => {
            let ratio = params.first().copied().unwrap_or(3.0) / 100.0;
            let span = 3usize;
            if index < span + 1 {
                false
            } else {
                let lead = &bars[index - span - 1];
                let lead_ratio = if lead.open.abs() > 1e-6 {
                    body(lead) / lead.open
                } else {
                    0.0
                };
                let tail_ok = yang(bar) && bar.close > lead.close;
                let inside = (1..=span).all(|back| {
                    let mid = &bars[index - back];
                    yin(mid) && mid.high <= lead.high && mid.low >= lead.low
                });
                yang(lead) && lead_ratio > ratio && inside && tail_ok
            }
        }
        "早晨之星" => {
            let first = params.first().copied().unwrap_or(3.0) / 100.0;
            let second = params.get(1).copied().unwrap_or(5.0) / 100.0;
            index >= 2 && {
                let left = &bars[index - 2];
                let mid = &bars[index - 1];
                let left_ratio = if left.open.abs() > 1e-6 {
                    body(left) / left.open
                } else {
                    0.0
                };
                let mid_ratio = if mid.open.abs() > 1e-6 {
                    body(mid) / mid.open
                } else {
                    0.0
                };
                yin(left)
                    && left_ratio > first
                    && mid_ratio < second
                    && yang(bar)
                    && bar.close > (left.open + left.close) / 2.0
            }
        }
        "下降三法" => {
            let ratio = params.first().copied().unwrap_or(3.0) / 100.0;
            let span = 3usize;
            if index < span + 1 {
                false
            } else {
                let lead = &bars[index - span - 1];
                let lead_ratio = if lead.open.abs() > 1e-6 {
                    lead.close / lead.open
                } else {
                    0.0
                };
                let tail_ok = yin(bar) && bar.close < lead.close;
                let inside = (1..=span).all(|back| {
                    let mid = &bars[index - back];
                    yang(mid) && mid.high <= lead.high && mid.low >= lead.low
                });
                yin(lead) && (1.0 - lead_ratio) > ratio && inside && tail_ok && every_yang(bars, index - 1, span)
            }
        }
        "曙光初现" => {
            let ratio = params.first().copied().unwrap_or(3.0) / 100.0;
            bar_at(bars, index, 1).is_some_and(|prev| {
                let prev_ratio = if prev.open.abs() > 1e-6 {
                    prev.close / prev.open
                } else {
                    1.0
                };
                let now_ratio = if bar.open.abs() > 1e-6 {
                    bar.close / bar.open
                } else {
                    0.0
                };
                prev.close.abs() >= 0.001
                    && (1.0 - prev_ratio) > ratio
                    && now_ratio > 1.0 + ratio
                    && bar.close > prev.close
                    && bar.open < prev.close
            })
        }
        "平底" => {
            let ratio = params.first().copied().unwrap_or(1.0) / 1000.0;
            match (bar_at(bars, index, 1), bar_at(bars, index, 2)) {
                (Some(prev), Some(prev2)) => {
                    bar.high.abs() > 1e-6
                        && prev.high.abs() > 1e-6
                        && (bar.high - prev.high).abs() / bar.high <= ratio
                        && (prev.high - prev2.high).abs() / prev.high <= ratio
                }
                _ => false,
            }
        }
        "平顶" => {
            let ratio = params.first().copied().unwrap_or(1.0) / 1000.0;
            bar_at(bars, index, 1).is_some_and(|prev| {
                let floor = bar.low.min(prev.low);
                let ceil = bar.low.max(prev.low);
                (ratio + 1.0) * floor > ceil
            })
        }
        "双飞燕" => prev_two_gap_up(bars, index, params.first().copied().unwrap_or(1.0) / 100.0),
        "上档盘旋" => hovering_top(bars, index, params.first().copied().unwrap_or(3.0)),
        "V形反转" => v_reversal(bars, index, params.first().copied().unwrap_or(3.0) as usize, true),
        "倒V形反转" => v_reversal(bars, index, params.first().copied().unwrap_or(3.0) as usize, false),
        "T形线" | "蜻蜓" => {
            let ratio = params.first().copied().unwrap_or(3.0) / 100.0;
            let upper = bar.high - body_high(bar);
            let lower = body_low(bar) - bar.low;
            (body(bar) - upper * ratio).abs() < 1e-6 || (body(bar) <= upper * ratio && lower > upper)
        }
        "倒锤线" => hammer(bars, index, params.first().copied().unwrap_or(3.0), true),
        "吊颈线" => hammer(bars, index, params.first().copied().unwrap_or(3.0), false),
        "长上影线" => {
            let ratio = params.first().copied().unwrap_or(30.0) / 1000.0;
            let span = bar.high - bar.low;
            span > 1e-6 && (bar.high - body_high(bar)) / span > ratio
        }
        "长下影线" => {
            let ratio = params.first().copied().unwrap_or(30.0) / 1000.0;
            let span = bar.high - bar.low;
            span > 1e-6 && (body_low(bar) - bar.low) / span > ratio
        }
        "射击之星" => shooting_star(bars, index, params.first().copied().unwrap_or(3.0)),
        "大阳线" => big_candle(bar, params, true),
        "大阴线" => big_candle(bar, params, false),
        "黄昏之星" => evening_star(bars, index, params),
        "出水芙蓉" => {
            let p1 = params.first().copied().unwrap_or(5.0).max(1.0) as usize;
            let p2 = params.get(1).copied().unwrap_or(10.0).max(1.0) as usize;
            let p3 = params.get(2).copied().unwrap_or(20.0).max(1.0) as usize;
            match (ma_close(bars, index, p1), ma_close(bars, index, p2), ma_close(bars, index, p3)) {
                (Some(a), Some(b), Some(c)) => {
                    yang(bar) && bar.close > b && bar.close > c && a > b && b > c && bar.open < a
                }
                _ => false,
            }
        }
        "东方红大阳升" => {
            let p1 = params.first().copied().unwrap_or(5.0).max(1.0) as usize;
            let p2 = params.get(1).copied().unwrap_or(10.0).max(1.0) as usize;
            let p3 = params.get(2).copied().unwrap_or(20.0).max(1.0) as usize;
            match (ma_close(bars, index, p1), ma_close(bars, index, p2), ma_close(bars, index, p3)) {
                (Some(short), Some(mid), Some(long)) => {
                    every_yang(bars, index, 3) && short > mid && mid > long
                }
                _ => false,
            }
        }
        "断头铡刀" => guillotine(bars, index, params),
        "金蜘蛛" => ma_spider(bars, index, params, true),
        "死蜘蛛" => ma_spider(bars, index, params, false),
        "九阴白骨爪" => {
            let run = params.first().copied().unwrap_or(5.0).max(1.0) as usize;
            let p2 = params.get(1).copied().unwrap_or(5.0).max(1.0) as usize;
            let p3 = params.get(2).copied().unwrap_or(10.0).max(1.0) as usize;
            let p4 = params.get(3).copied().unwrap_or(20.0).max(1.0) as usize;
            if index + 1 < run {
                false
            } else {
                let all_yin = (0..run).all(|back| yin(&bars[index - back]));
                match (ma_close(bars, index, p2), ma_close(bars, index, p3), ma_close(bars, index, p4)) {
                    (Some(a), Some(b), Some(c)) => {
                        a < b && b < c && all_yin
                    }
                    _ => false,
                }
            }
        }
        _ => return k_state(bars, index, name),
    };
    Some(if hit { 1.0 } else { 0.0 })
}

pub fn stk_type(market_id: u32, symbol: &str) -> f64 {
    if symbol.contains("-C-") || symbol.contains("-P-") {
        return 8.0;
    }
    match market_id {
        0 | 1 | 24 => 1.0,
        2 | 3 | 4 | 5 | 20 | 30 | 47 | 64 => 7.0,
        7 | 9 | 10 | 11 | 13 | 17 | 19 | 22 | 43 | 46 | 49 | 52 | 53 | 54 | 56 | 57 | 59 | 60
        | 61 => 9.0,
        6 => 6.0,
        _ => 5.0,
    }
}

pub fn beijing_now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs() as i64)
        .unwrap_or(0)
}

pub fn current_date_value(time_unix: i64) -> f64 {
    let local = time_unix + 8 * 3600;
    let days = local.div_euclid(86_400);
    let (year, month, day) = civil_from_days(days);
    let yymmdd = (year % 100) as u32 * 10_000 + month * 100 + day;
    if year >= 2000 {
        f64::from(1_000_000 + yymmdd)
    } else {
        f64::from(yymmdd)
    }
}

pub fn current_time_value(time_unix: i64) -> f64 {
    let local = time_unix + 8 * 3600;
    let secs = local.rem_euclid(86_400);
    let hour = secs / 3600;
    let minute = (secs % 3600) / 60;
    let second = secs % 60;
    (hour * 10_000 + minute * 100 + second) as f64
}

fn civil_from_days(days: i64) -> (i32, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let month = (if mp < 10 { mp + 3 } else { mp - 9 }) as u32;
    let year = (y + i64::from(month <= 2)) as i32;
    (year, month, day)
}

pub fn weekend_flags(times: &[i64]) -> Vec<Option<f64>> {
    let mut out = vec![Some(0.0); times.len()];
    for index in 0..times.len() {
        let week = week_id(times[index]);
        let last = index + 1 == times.len() || week_id(times[index + 1]) != week;
        if last {
            out[index] = Some(1.0);
        }
    }
    out
}

fn week_id(time_unix: i64) -> i64 {
    let local = time_unix + 8 * 3600;
    let days = local.div_euclid(86_400);
    // Monday-based week. Thursday-origin unix day 0 is Monday=0 after +3.
    (days + 3).div_euclid(7)
}

pub fn seconds_of_day(time_unix: i64) -> f64 {
    let local = time_unix + 8 * 3600;
    local.rem_euclid(86_400) as f64
}

pub fn price_field(bar: &Bar, field: &str) -> Result<f64, CoreError> {
    match field.to_ascii_uppercase().as_str() {
        "OPEN" | "O" => Ok(bar.open),
        "HIGH" | "H" => Ok(bar.high),
        "LOW" | "L" => Ok(bar.low),
        "CLOSE" | "C" => Ok(bar.close),
        "VOLUME" | "VOL" | "V" => Ok(bar.volume),
        "OPI" => Ok(bar.open_interest),
        "SETTLE" | "AVPRICE" | "YSETTLE" | "NEW" | "BID1" | "ASK1" | "BIDVOL1" | "ASKVOL1"
        | "SCALE" => Err(refuse(
            "该报价字段需要实时行情或未核对的历史尾字段，保持拒绝",
        )),
        other => Err(CoreError::invalid(
            "formula",
            format!("不支持的报价字段 {other}"),
        )),
    }
}

pub fn load_symbol_bars(symbol: &str, period: Period) -> Result<Vec<Bar>, CoreError> {
    let _ = code_table::load_catalog();
    kline::load_history_with_source(symbol, period).map(|(bars, _)| bars)
}

fn ensure_catalog() {
    let _ = code_table::load_catalog();
}

pub fn resolve_cross(
    spec: &str,
    current: &[Bar],
    period: Period,
    symbol: &str,
) -> Result<Vec<Option<f64>>, CoreError> {
    let parts: Vec<&str> = spec.split('$').collect();
    if parts.len() == 2 {
        let owned_underlying;
        let target = if parts[0].eq_ignore_ascii_case("UNDERLYING") {
            ensure_catalog();
            let record = code_table::lookup(symbol).ok_or_else(|| {
                refuse("当前合约不在本地 CodeTable 中，无法解析期权标的")
            })?;
            let underlying = record.underlying_symbol.clone().ok_or_else(|| {
                refuse("当前合约没有已解析的期权标的")
            })?;
            owned_underlying = underlying;
            owned_underlying.as_str()
        } else {
            parts[0]
        };
        let field = parts[1];
        if matches!(
            field.to_ascii_uppercase().as_str(),
            "SETTLE" | "AVPRICE" | "SCALE"
        ) {
            return Err(refuse("跨合约 SETTLE/AVPRICE/SCALE 未接入"));
        }
        let other = if target.eq_ignore_ascii_case(symbol) {
            current.to_vec()
        } else {
            ensure_catalog();
            let record = code_table::lookup_code(target).ok_or_else(|| {
                CoreError::invalid("formula", format!("本地合约表没有 {target}"))
            })?;
            load_symbol_bars(&record.symbol, period)?
        };
        return Ok(align_same_period(current, &other, field));
    }
    if parts.len() == 3 {
        let other_period = parse_ref_period(parts[0], parts[1])?;
        if other_period == period {
            return Ok(align_same_period(current, current, parts[2]));
        }
        if period_rank(other_period) <= period_rank(period) {
            return Err(CoreError::invalid(
                "formula",
                "跨周期只允许小周期引用更大周期",
            ));
        }
        if symbol.is_empty() {
            return Err(CoreError::invalid("formula", "跨周期引用需要当前合约"));
        }
        let other = load_symbol_bars(symbol, other_period)?;
        return Ok(align_previous_period(current, &other, parts[2]));
    }
    Err(CoreError::invalid("formula", "跨合约或跨周期写法无效"))
}

fn align_same_period(current: &[Bar], other: &[Bar], field: &str) -> Vec<Option<f64>> {
    current
        .iter()
        .map(|bar| {
            other
                .iter()
                .find(|row| row.time_unix == bar.time_unix)
                .and_then(|row| price_field(row, field).ok())
        })
        .collect()
}

fn align_previous_period(current: &[Bar], other: &[Bar], field: &str) -> Vec<Option<f64>> {
    current
        .iter()
        .map(|bar| {
            other
                .iter()
                .rev()
                .find(|row| row.time_unix < bar.time_unix)
                .and_then(|row| price_field(row, field).ok())
        })
        .collect()
}

fn parse_ref_period(kind: &str, number: &str) -> Result<Period, CoreError> {
    let upper = kind.to_ascii_uppercase();
    match (upper.as_str(), number) {
        ("MIN", "1") => Ok(Period::Min1),
        ("MIN", "3") => Ok(Period::Min3),
        ("MIN", "5") => Ok(Period::Min5),
        ("MIN", "15") => Ok(Period::Min15),
        ("MIN", "30") => Ok(Period::Min30),
        ("HOUR", "1") | ("MIN", "60") => Ok(Period::Min60),
        ("DAY", _) => Ok(Period::Day),
        ("WEEK", _) => Ok(Period::Week),
        ("MONTH", _) => Ok(Period::Month),
        _ => Err(CoreError::invalid("formula", "不支持的跨周期类型")),
    }
}

fn period_rank(period: Period) -> i32 {
    match period {
        Period::Tick | Period::TimeShare => 0,
        Period::Min1 => 1,
        Period::Min3 => 2,
        Period::Min5 => 3,
        Period::Min10 => 4,
        Period::Min15 => 5,
        Period::Min30 => 6,
        Period::Min60 => 7,
        Period::Hour2 => 8,
        Period::Hour3 => 9,
        Period::Hour4 => 10,
        Period::Sec5 => 11,
        Period::Sec10 => 12,
        Period::Sec15 => 13,
        Period::Sec30 => 14,
        Period::Day => 15,
        Period::Week => 16,
        Period::Month => 17,
    }
}

pub fn is_style_word(name: &str) -> bool {
    let upper = name.to_ascii_uppercase();
    matches!(
        upper.as_str(),
        "NODRAW"
            | "NOTEXT"
            | "DASH"
            | "DOT"
            | "POINTDOT"
            | "DASHDOT"
            | "DASHDOTDOT"
            | "CIRCLEDOT"
            | "CROSSDOT"
            | "STICK"
            | "COLORSTICK"
            | "VOLSTICK"
            | "VOLUMESTICK"
            | "CENTERSTICK"
            | "OPISTICK"
            | "BAMBOOLINE"
            | "TRENDLINE"
            | "BOLD"
            | "SOLID"
            | "HOLLOW"
            | "COLOR"
            | "ALIGN"
            | "VALIGN"
            | "LINETHICK"
            | "FONTSIZE"
            | "PRECIS"
            | "PRECISION"
    ) || upper.starts_with("COLOR")
        || upper.starts_with("LINETHICK")
        || upper.starts_with("FONTSIZE")
        || upper.starts_with("PRECIS")
        || upper.starts_with("ALIGN")
        || upper.starts_with("VALIGN")
}
