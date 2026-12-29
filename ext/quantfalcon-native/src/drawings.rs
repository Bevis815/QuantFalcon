// SPDX-License-Identifier: GPL-3.0-only
//! Local chart drawings in **data coordinates** `(time_unix, price)`.
//! Screen pixels are never stored. Zoom/pan only changes which bars are visible;
//! anchors keep the same unix time and price.

use crate::error::CoreError;
use crate::quote;
use crate::storage;
use std::sync::{LazyLock, Mutex};

#[derive(Debug, Clone, PartialEq)]
pub struct Drawing {
    pub id: i64,
    pub symbol: String,
    pub kind: String,
    pub price: f64,
    pub price2: f64,
    pub price3: f64,
    pub time_unix: i64,
    pub time_unix2: i64,
    pub time_unix3: i64,
    pub text: String,
    pub color: String,
}

static MEMORY: LazyLock<Mutex<Vec<Drawing>>> = LazyLock::new(|| Mutex::new(Vec::new()));
static NEXT_ID: LazyLock<Mutex<i64>> = LazyLock::new(|| Mutex::new(1));

fn memory() -> std::sync::MutexGuard<'static, Vec<Drawing>> {
    MEMORY.lock().unwrap_or_else(|e| e.into_inner())
}

fn valid_price(price: f64) -> Result<(), CoreError> {
    if !price.is_finite() {
        return Err(CoreError::invalid("drawing", "画线价格必须是有限数字"));
    }
    Ok(())
}

fn normalize_segment(
    time_unix: i64,
    price: f64,
    time_unix2: i64,
    price2: f64,
) -> Result<(i64, f64, i64, f64), CoreError> {
    valid_price(price)?;
    valid_price(price2)?;
    if time_unix == time_unix2 {
        return Err(CoreError::invalid("drawing", "线段需要两个不同的时间锚点"));
    }
    if time_unix < time_unix2 {
        Ok((time_unix, price, time_unix2, price2))
    } else {
        Ok((time_unix2, price2, time_unix, price))
    }
}

/// Horizontal line: only `price` is meaningful.
pub fn add_hline(symbol: &str, price: f64) -> Result<Vec<Drawing>, CoreError> {
    let symbol = quote::normalize_symbol(symbol)?;
    valid_price(price)?;
    insert(Drawing {
        id: 0,
        symbol,
        kind: "hline".into(),
        price,
        price2: price,
        price3: 0.0,
        time_unix: 0,
        time_unix2: 0,
        time_unix3: 0,
        text: String::new(),
        color: String::new(),
    })
}

/// Finite trend segment between two bar anchors.
pub fn add_trend(
    symbol: &str,
    time_unix: i64,
    price: f64,
    time_unix2: i64,
    price2: f64,
) -> Result<Vec<Drawing>, CoreError> {
    let symbol = quote::normalize_symbol(symbol)?;
    let (time_unix, price, time_unix2, price2) =
        normalize_segment(time_unix, price, time_unix2, price2)?;
    insert(Drawing {
        id: 0,
        symbol,
        kind: "trend".into(),
        price,
        price2,
        price3: 0.0,
        time_unix,
        time_unix2,
        time_unix3: 0,
        text: String::new(),
        color: String::new(),
    })
}

/// Ray from the first anchor through the second, continuing past the second in time.
pub fn add_ray(
    symbol: &str,
    time_unix: i64,
    price: f64,
    time_unix2: i64,
    price2: f64,
) -> Result<Vec<Drawing>, CoreError> {
    let symbol = quote::normalize_symbol(symbol)?;
    valid_price(price)?;
    valid_price(price2)?;
    if time_unix == time_unix2 {
        return Err(CoreError::invalid("drawing", "射线需要两个不同的时间锚点"));
    }
    insert(Drawing {
        id: 0,
        symbol,
        kind: "ray".into(),
        price,
        price2,
        price3: 0.0,
        time_unix,
        time_unix2,
        time_unix3: 0,
        text: String::new(),
        color: String::new(),
    })
}

/// Parallel pair: base segment (t1,p1)-(t2,p2) and a third anchor (t3,p3).
/// The second line shares the base slope and passes through the third anchor.
pub fn add_parallel(
    symbol: &str,
    time_unix: i64,
    price: f64,
    time_unix2: i64,
    price2: f64,
    time_unix3: i64,
    price3: f64,
) -> Result<Vec<Drawing>, CoreError> {
    let symbol = quote::normalize_symbol(symbol)?;
    let (time_unix, price, time_unix2, price2) =
        normalize_segment(time_unix, price, time_unix2, price2)?;
    valid_price(price3)?;
    insert(Drawing {
        id: 0,
        symbol,
        kind: "parallel".into(),
        price,
        price2,
        price3,
        time_unix,
        time_unix2,
        time_unix3,
        text: String::new(),
        color: String::new(),
    })
}

pub fn add_span(
    symbol: &str,
    kind: &str,
    time_unix: i64,
    price: f64,
    time_unix2: i64,
    price2: f64,
) -> Result<Vec<Drawing>, CoreError> {
    let symbol = quote::normalize_symbol(symbol)?;
    if !matches!(
        kind,
        "segment" | "gold" | "goldprice" | "percent" | "wave" | "box" | "speed" | "gann"
            | "measure" | "yunwarn" | "regression" | "channel" | "pricespan" | "timespan"
            | "sine" | "arc" | "multiarc" | "ellipse" | "rect" | "period" | "fiboperiod"
            | "fiboexpand" | "guide" | "symmetry" | "up45" | "down45"
    ) {
        return Err(CoreError::invalid("drawing", "不支持的两点画线种类"));
    }
    let (time_unix, price, time_unix2, price2) =
        normalize_segment(time_unix, price, time_unix2, price2)?;
    insert(Drawing {
        id: 0,
        symbol,
        kind: kind.into(),
        price,
        price2,
        price3: 0.0,
        time_unix,
        time_unix2,
        time_unix3: 0,
        text: String::new(),
        color: String::new(),
    })
}

/// Horizontal levels for ratio tools. Empty for kinds that are not level tools.
pub fn level_prices(drawing: &Drawing) -> Vec<f64> {
    let ratios: &[f64] = match drawing.kind.as_str() {
        "gold" | "goldprice" => &[
            0.0,
            0.191,
            0.382,
            0.5,
            0.618,
            0.809,
            1.0,
            1.382,
            1.618,
            2.618,
        ],
        "percent" => &[0.0, 0.25, 0.5, 0.75, 1.0],
        "wave" => &[0.0, 0.382, 0.5, 0.618, 1.0],
        "box" => return vec![drawing.price, drawing.price2],
        "measure" => &[0.0, 1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0, 9.0],
        "fiboexpand" => &[0.0, 1.0, 1.618, 2.0, 2.618, 3.618],
        _ => return Vec::new(),
    };
    let span = drawing.price2 - drawing.price;
    ratios
        .iter()
        .map(|ratio| drawing.price + span * ratio)
        .collect()
}

pub fn fan_price(drawing: &Drawing, slot: usize, time_unix: i64) -> Option<f64> {
    let ratios: &[f64] = match drawing.kind.as_str() {
        "speed" => &[0.3333, 0.6667],
        "gann" => &[0.125, 0.25, 0.333, 0.5],
        _ => return None,
    };
    let ratio = *ratios.get(slot)?;
    let target = drawing.price + (drawing.price2 - drawing.price) * ratio;
    interpolate(
        drawing.time_unix,
        drawing.price,
        drawing.time_unix2,
        target,
        time_unix,
    )
}

/// Three-anchor triangle. Anchor order is the click order from `GetYWTrendParam` case 0x2e.
pub fn add_triangle(
    symbol: &str,
    time_unix: i64,
    price: f64,
    time_unix2: i64,
    price2: f64,
    time_unix3: i64,
    price3: f64,
) -> Result<Vec<Drawing>, CoreError> {
    let symbol = quote::normalize_symbol(symbol)?;
    valid_price(price)?;
    valid_price(price2)?;
    valid_price(price3)?;
    insert(Drawing {
        id: 0,
        symbol,
        kind: "triangle".into(),
        price,
        price2,
        price3,
        time_unix,
        time_unix2,
        time_unix3,
        text: String::new(),
        color: String::new(),
    })
}

pub fn add_marker(
    symbol: &str,
    kind: &str,
    time_unix: i64,
    price: f64,
) -> Result<Vec<Drawing>, CoreError> {
    let symbol = quote::normalize_symbol(symbol)?;
    if !matches!(
        kind,
        "vline"
            | "arrowup"
            | "arrowdown"
            | "arrowleftup"
            | "arrowrightup"
            | "arrowleftdown"
            | "arrowrightdown"
            | "circle"
            | "solidcircle"
            | "hollowcircle"
    ) {
        return Err(CoreError::invalid("drawing", "不支持的单点画线种类"));
    }
    valid_price(price)?;
    insert(Drawing {
        id: 0,
        symbol,
        kind: kind.into(),
        price,
        price2: price,
        price3: 0.0,
        time_unix,
        time_unix2: time_unix,
        time_unix3: 0,
        text: String::new(),
        color: String::new(),
    })
}

/// One triangle edge. Slot 0 is anchors 1-2, slot 1 is 2-3, slot 2 is 3-1.
pub fn triangle_price(drawing: &Drawing, slot: usize, time_unix: i64) -> Option<f64> {
    if drawing.kind != "triangle" {
        return None;
    }
    let edges = [
        (
            drawing.time_unix,
            drawing.price,
            drawing.time_unix2,
            drawing.price2,
        ),
        (
            drawing.time_unix2,
            drawing.price2,
            drawing.time_unix3,
            drawing.price3,
        ),
        (
            drawing.time_unix3,
            drawing.price3,
            drawing.time_unix,
            drawing.price,
        ),
    ];
    let (t1, p1, t2, p2) = *edges.get(slot)?;
    if t1 == t2 {
        return (time_unix == t1).then_some(p1);
    }
    let (lo, hi) = if t1 < t2 { (t1, t2) } else { (t2, t1) };
    if time_unix < lo || time_unix > hi {
        return None;
    }
    interpolate(t1, p1, t2, p2, time_unix)
}

pub fn regression_price(
    bars: &[crate::kline::Bar],
    drawing: &Drawing,
    slot: usize,
    time_unix: i64,
) -> Option<f64> {
    if drawing.kind != "regression" && drawing.kind != "channel" {
        return None;
    }
    let start = bars.iter().position(|bar| bar.time_unix == drawing.time_unix)?;
    let end = bars.iter().position(|bar| bar.time_unix == drawing.time_unix2)?;
    let at = bars.iter().position(|bar| bar.time_unix == time_unix)?;
    let (lo, hi) = if start <= end { (start, end) } else { (end, start) };
    if hi <= lo || at < lo || at > hi {
        return None;
    }
    let n = (hi - lo + 1) as f64;
    let mut sum_x = 0.0;
    let mut sum_y = 0.0;
    let mut sum_xx = 0.0;
    let mut sum_xy = 0.0;
    for index in lo..=hi {
        let x = index as f64;
        let y = bars[index].close;
        sum_x += x;
        sum_y += y;
        sum_xx += x * x;
        sum_xy += x * y;
    }
    let denom = sum_x * sum_x - sum_xx * n;
    if denom.abs() < 1e-12 {
        return None;
    }
    let slope = (sum_y * sum_x - n * sum_xy) / denom;
    let intercept = (sum_y - sum_x * slope) / n;
    let fitted = |index: usize| slope * index as f64 + intercept;
    if slot == 0 {
        return Some(fitted(at));
    }
    let mut upper = 0.0;
    let mut lower = 0.0;
    for index in lo..=hi {
        let fit = fitted(index);
        let high_gap = bars[index].high - fit;
        let low_gap = bars[index].low - fit;
        if high_gap > upper {
            upper = high_gap;
        }
        if low_gap < lower {
            lower = low_gap;
        }
    }
    match slot {
        1 => Some(fitted(at) + upper),
        2 => Some(fitted(at) + lower),
        _ => None,
    }
}

/// Multi-point polyline. Points stay in `text` as `time:price` pairs.
pub fn add_fold(symbol: &str, points: &[(i64, f64)]) -> Result<Vec<Drawing>, CoreError> {
    let symbol = quote::normalize_symbol(symbol)?;
    if points.len() < 2 {
        return Err(CoreError::invalid("drawing", "折线至少需要两个锚点"));
    }
    for (_, price) in points {
        valid_price(*price)?;
    }
    let text = points
        .iter()
        .map(|(time, price)| format!("{time}:{price}"))
        .collect::<Vec<_>>()
        .join(",");
    insert(Drawing {
        id: 0,
        symbol,
        kind: "fold".into(),
        price: points[0].1,
        price2: points[1].1,
        price3: points.get(2).map(|point| point.1).unwrap_or(0.0),
        time_unix: points[0].0,
        time_unix2: points[1].0,
        time_unix3: points.get(2).map(|point| point.0).unwrap_or(0),
        text,
        color: String::new(),
    })
}

fn fold_points_from_text(text: &str) -> Vec<(i64, f64)> {
    text.split(',')
        .filter_map(|part| {
            let (time, price) = part.split_once(':')?;
            Some((time.parse().ok()?, price.parse().ok()?))
        })
        .collect()
}

pub fn fold_points(drawing: &Drawing) -> Vec<(i64, f64)> {
    if drawing.kind != "fold" {
        return Vec::new();
    }
    drawing
        .text
        .split(',')
        .filter_map(|part| {
            let (time, price) = part.split_once(':')?;
            Some((time.parse().ok()?, price.parse().ok()?))
        })
        .collect()
}

pub fn shape_price(
    drawing: &Drawing,
    slot: usize,
    index: i32,
    index1: i32,
    index2: i32,
) -> Option<f64> {
    if index1 == index2 {
        return None;
    }
    let (left, right) = if index1 < index2 {
        (index1, index2)
    } else {
        (index2, index1)
    };
    if drawing.kind != "symmetry" && (index < left || index > right) {
        return None;
    }
    let x1 = index1 as f64;
    let x2 = index2 as f64;
    let x = index as f64;
    match drawing.kind.as_str() {
        "sine" => {
            let dx = (x2 - x1).abs();
            let dy = (drawing.price2 - drawing.price).abs();
            let wave = (((x - x1) / (2.0 * dx)) * std::f64::consts::PI).sin() * dy;
            let rising = (drawing.price2 - drawing.price) * (x2 - x1) >= 0.0;
            Some(if rising {
                drawing.price + wave
            } else {
                drawing.price - wave
            })
        }
        "arc" | "multiarc" => {
            let ratios: &[f64] = if drawing.kind == "multiarc" {
                &[0.382, 0.5, 0.618]
            } else {
                &[1.0]
            };
            let ratio_count = ratios.len();
            let ratio = *ratios.get(slot % ratio_count)?;
            let cx = (x1 + x2) / 2.0;
            let cy = (drawing.price + drawing.price2) / 2.0;
            let rx = ((x2 - x1).abs() / 2.0) * ratio;
            let ry = ((drawing.price2 - drawing.price).abs() / 2.0) * ratio;
            if rx == 0.0 || ry == 0.0 {
                return None;
            }
            let nx = (x - cx) / rx;
            if nx.abs() > 1.0 {
                return None;
            }
            let lift = ry * (1.0 - nx * nx).sqrt();
            Some(if slot < ratio_count { cy + lift } else { cy - lift })
        }
        "ellipse" | "rect" | "box" => {
            let top = drawing.price.max(drawing.price2);
            let bottom = drawing.price.min(drawing.price2);
            if drawing.kind == "ellipse" {
                let cx = (x1 + x2) / 2.0;
                let cy = (top + bottom) / 2.0;
                let rx = (x2 - x1).abs() / 2.0;
                let ry = (top - bottom) / 2.0;
                if rx == 0.0 || ry == 0.0 {
                    return None;
                }
                let nx = (x - cx) / rx;
                if nx.abs() > 1.0 {
                    return None;
                }
                let lift = ry * (1.0 - nx * nx).max(0.0).sqrt();
                Some(if slot == 0 { cy + lift } else { cy - lift })
            } else if slot == 0 {
                Some(top)
            } else {
                Some(bottom)
            }
        }
        "symmetry" => {
            if slot == 0 {
                let t = (x - x1) / (x2 - x1);
                return Some(drawing.price + (drawing.price2 - drawing.price) * t);
            }
            let mirror_x = x2 + (x2 - x1);
            let (start, end) = if x2 < mirror_x {
                (x2, mirror_x)
            } else {
                (mirror_x, x2)
            };
            if x < start || x > end || (mirror_x - x2).abs() < f64::EPSILON {
                return None;
            }
            let t = (x - x2) / (mirror_x - x2);
            Some(drawing.price2 + (drawing.price - drawing.price2) * t)
        }
        _ => None,
    }
}

pub fn period_times(drawing: &Drawing, times: &[i64]) -> Vec<i64> {
    let Some(start) = times.iter().position(|time| *time == drawing.time_unix) else {
        return Vec::new();
    };
    let Some(end) = times.iter().position(|time| *time == drawing.time_unix2) else {
        return Vec::new();
    };
    let mut marks = Vec::new();
    if drawing.kind == "fiboperiod" {
        let mut prev = 1usize;
        let mut step = 0usize;
        loop {
            let index = start + step;
            if index >= times.len() {
                break;
            }
            marks.push(times[index]);
            let next = if step == 0 { 1 } else { step + prev };
            prev = step.max(1);
            if next <= step {
                break;
            }
            step = next;
            if marks.len() > times.len() {
                break;
            }
        }
        return marks;
    }
    if drawing.kind != "period" {
        return marks;
    }
    let span = end.abs_diff(start);
    if span == 0 {
        return marks;
    }
    let mut index = start;
    while index < times.len() {
        marks.push(times[index]);
        index += span;
    }
    marks
}

/// Text note anchored at one bar time and price.
pub fn add_note(
    symbol: &str,
    time_unix: i64,
    price: f64,
    text: &str,
) -> Result<Vec<Drawing>, CoreError> {
    let symbol = quote::normalize_symbol(symbol)?;
    valid_price(price)?;
    let text = text.trim();
    if text.is_empty() {
        return Err(CoreError::invalid("drawing", "标注文本不能为空"));
    }
    if text.chars().count() > 80 {
        return Err(CoreError::invalid("drawing", "标注文本过长"));
    }
    insert(Drawing {
        id: 0,
        symbol,
        kind: "note".into(),
        price,
        price2: price,
        price3: 0.0,
        time_unix,
        time_unix2: time_unix,
        time_unix3: 0,
        text: text.into(),
        color: String::new(),
    })
}

/// Price label. The stored text is the anchor price in data coordinates.
pub fn add_price_note(symbol: &str, time_unix: i64, price: f64) -> Result<Vec<Drawing>, CoreError> {
    let symbol = quote::normalize_symbol(symbol)?;
    valid_price(price)?;
    insert(Drawing {
        id: 0,
        symbol,
        kind: "pricenote".into(),
        price,
        price2: price,
        price3: 0.0,
        time_unix,
        time_unix2: time_unix,
        time_unix3: 0,
        text: crate::historical_data::format_price(price),
        color: String::new(),
    })
}

fn insert(mut drawing: Drawing) -> Result<Vec<Drawing>, CoreError> {
    if let Some(saved) = storage::insert_drawing(&drawing)? {
        drawing.id = saved;
    } else {
        let mut next = NEXT_ID.lock().unwrap_or_else(|e| e.into_inner());
        drawing.id = *next;
        *next += 1;
        memory().push(drawing.clone());
    }
    list(&drawing.symbol)
}

pub fn list(symbol: &str) -> Result<Vec<Drawing>, CoreError> {
    let symbol = quote::history_symbol(symbol)?;
    if let Some(rows) = storage::load_drawings(&symbol)? {
        return Ok(rows);
    }
    Ok(memory()
        .iter()
        .filter(|row| row.symbol == symbol)
        .cloned()
        .collect())
}

/// Drawings of every contract, for 画线管理.
pub fn list_all() -> Result<Vec<Drawing>, CoreError> {
    Ok(storage::load_all_drawings()?.unwrap_or_else(|| memory().clone()))
}

pub fn remove(symbol: &str, id: i64) -> Result<Vec<Drawing>, CoreError> {
    let symbol = quote::normalize_symbol(symbol)?;
    if storage::delete_drawing(&symbol, id)?.is_none() {
        memory().retain(|row| !(row.symbol == symbol && row.id == id));
    }
    list(&symbol)
}

pub fn clear(symbol: &str) -> Result<Vec<Drawing>, CoreError> {
    let symbol = quote::normalize_symbol(symbol)?;
    if storage::clear_drawings(&symbol)?.is_none() {
        memory().retain(|row| row.symbol != symbol);
    }
    list(&symbol)
}

/// Updates color/text properties. Empty color keeps the previous value when `keep_color`.
pub fn update_props(
    symbol: &str,
    id: i64,
    color: &str,
    text: &str,
) -> Result<Vec<Drawing>, CoreError> {
    let symbol = quote::normalize_symbol(symbol)?;
    let color = color.trim();
    let text = text.trim();
    if color.chars().count() > 32 {
        return Err(CoreError::invalid("drawing", "颜色字段过长"));
    }
    if text.chars().count() > 400 {
        return Err(CoreError::invalid("drawing", "标注文本过长"));
    }
    let current = list(&symbol)?
        .into_iter()
        .find(|row| row.id == id)
        .ok_or_else(|| CoreError::invalid("drawing", "找不到该画线"))?;
    if current.kind == "fold" && !text.is_empty() && fold_points_from_text(text).len() < 2 {
        return Err(CoreError::invalid("drawing", "折线文本必须保留时间:价格锚点"));
    }
    if let Some(()) = storage::update_drawing_props(&symbol, id, color, text)? {
        return list(&symbol);
    }
    let mut rows = memory();
    let Some(row) = rows.iter_mut().find(|row| row.symbol == symbol && row.id == id) else {
        return Err(CoreError::invalid("drawing", "找不到该画线"));
    };
    if !color.is_empty() {
        row.color = color.into();
    }
    if row.kind == "note" || row.kind == "pricenote" {
        if text.is_empty() {
            return Err(CoreError::invalid("drawing", "标注文本不能为空"));
        }
        row.text = text.into();
    } else if row.kind == "fold" {
        if !text.is_empty() {
            if fold_points_from_text(text).len() < 2 {
                return Err(CoreError::invalid("drawing", "折线文本必须保留时间:价格锚点"));
            }
            row.text = text.into();
        }
    } else if !text.is_empty() {
        row.text = text.into();
    }
    let symbol = row.symbol.clone();
    drop(rows);
    list(&symbol)
}

/// Moves anchors in data space. Unused slots stay as the current values when passed as `None`.
pub fn move_drawing(
    symbol: &str,
    id: i64,
    time_unix: Option<i64>,
    price: Option<f64>,
    time_unix2: Option<i64>,
    price2: Option<f64>,
    time_unix3: Option<i64>,
    price3: Option<f64>,
) -> Result<Vec<Drawing>, CoreError> {
    let symbol = quote::normalize_symbol(symbol)?;
    for price in [price, price2, price3].into_iter().flatten() {
        valid_price(price)?;
    }

    let current = list(&symbol)?
        .into_iter()
        .find(|row| row.id == id)
        .ok_or_else(|| CoreError::invalid("drawing", "找不到该画线"))?;

    let mut next_time = time_unix.unwrap_or(current.time_unix);
    let mut next_price = price.unwrap_or(current.price);
    let mut next_time2 = time_unix2.unwrap_or(current.time_unix2);
    let mut next_price2 = price2.unwrap_or(current.price2);
    let next_time3 = time_unix3.unwrap_or(current.time_unix3);
    let next_price3 = price3.unwrap_or(current.price3);

    match current.kind.as_str() {
        "hline" => {
            next_price2 = next_price;
        }
        "note" | "pricenote" | "vline" | "arrowup" | "arrowdown" | "arrowleftup" | "arrowrightup"
        | "arrowleftdown" | "arrowrightdown" | "circle" | "solidcircle" | "hollowcircle" => {
            next_time2 = next_time;
            next_price2 = next_price;
        }
        "fold" => {
            let mut points = fold_points(&current);
            if points.is_empty() {
                points.push((current.time_unix, current.price));
                points.push((current.time_unix2, current.price2));
            }
            if let Some(first) = points.first_mut() {
                *first = (next_time, next_price);
            }
            if points.len() > 1 {
                let last = points.len() - 1;
                points[last] = (next_time2, next_price2);
            }
            let text = points
                .iter()
                .map(|(time, price)| format!("{time}:{price}"))
                .collect::<Vec<_>>()
                .join(",");
            if let Some(()) = storage::update_drawing_props(&symbol, id, "", &text)? {
                let _ = storage::update_drawing_anchors(
                    &symbol,
                    id,
                    Some(next_time),
                    Some(next_price),
                    Some(next_time2),
                    Some(next_price2),
                    Some(next_time3),
                    Some(next_price3),
                )?;
                return list(&symbol);
            }
        }
        "trend" | "segment" | "gold" | "goldprice" | "percent" | "wave" | "box" | "speed"
        | "gann" | "measure" | "yunwarn" | "regression" | "channel" | "pricespan" | "timespan"
        | "sine" | "arc" | "multiarc" | "ellipse" | "rect" | "period" | "fiboperiod"
        | "fiboexpand" | "guide" | "symmetry" | "up45" | "down45" => {
            let (t1, p1, t2, p2) = normalize_segment(next_time, next_price, next_time2, next_price2)?;
            next_time = t1;
            next_price = p1;
            next_time2 = t2;
            next_price2 = p2;
        }
        "ray" | "parallel" => {
            if next_time == next_time2 {
                return Err(CoreError::invalid("drawing", "线段需要两个不同的时间锚点"));
            }
        }
        _ => {}
    }

    if let Some(()) = storage::update_drawing_anchors(
        &symbol,
        id,
        Some(next_time),
        Some(next_price),
        Some(next_time2),
        Some(next_price2),
        Some(next_time3),
        Some(next_price3),
    )? {
        return list(&symbol);
    }
    let mut rows = memory();
    let Some(row) = rows.iter_mut().find(|row| row.symbol == symbol && row.id == id) else {
        return Err(CoreError::invalid("drawing", "找不到该画线"));
    };
    row.time_unix = next_time;
    row.price = next_price;
    row.time_unix2 = next_time2;
    row.price2 = next_price2;
    row.time_unix3 = next_time3;
    row.price3 = next_price3;
    if row.kind == "fold" {
        let mut points = fold_points(row);
        if points.is_empty() {
            points.push((next_time, next_price));
            points.push((next_time2, next_price2));
        } else {
            if let Some(first) = points.first_mut() {
                *first = (next_time, next_price);
            }
            if points.len() > 1 {
                let last = points.len() - 1;
                points[last] = (next_time2, next_price2);
            }
        }
        row.text = points
            .iter()
            .map(|(time, price)| format!("{time}:{price}"))
            .collect::<Vec<_>>()
            .join(",");
    }
    let symbol = row.symbol.clone();
    drop(rows);
    list(&symbol)
}

fn slope(t1: i64, p1: f64, t2: i64, p2: f64) -> Option<f64> {
    let span = (t2 - t1) as f64;
    if span == 0.0 {
        None
    } else {
        Some((p2 - p1) / span)
    }
}

fn interpolate(t1: i64, p1: f64, t2: i64, p2: f64, at: i64) -> Option<f64> {
    let m = slope(t1, p1, t2, p2)?;
    Some(p1 + m * (at - t1) as f64)
}

/// Primary line price at `time_unix`. `None` when outside the geometry.
pub fn line_price(drawing: &Drawing, time_unix: i64) -> Option<f64> {
    match drawing.kind.as_str() {
        "hline" => Some(drawing.price),
        "note" | "pricenote" | "arrowup" | "arrowdown" | "arrowleftup" | "arrowrightup" | "arrowleftdown"
        | "arrowrightdown" | "circle" | "solidcircle" | "hollowcircle" => {
            if time_unix == drawing.time_unix {
                Some(drawing.price)
            } else {
                None
            }
        }
        "vline" | "period" | "fiboperiod" => {
            if time_unix == drawing.time_unix {
                Some(drawing.price)
            } else {
                None
            }
        }
        "yunwarn" => interpolate(
            drawing.time_unix,
            drawing.price,
            drawing.time_unix2,
            drawing.price2,
            time_unix,
        ),
        "trend" | "segment" | "pricespan" | "timespan" | "guide" | "up45" | "down45" => {
            if time_unix < drawing.time_unix || time_unix > drawing.time_unix2 {
                return None;
            }
            interpolate(
                drawing.time_unix,
                drawing.price,
                drawing.time_unix2,
                drawing.price2,
                time_unix,
            )
        }
        "ray" => {
            // Half-line starting at the first anchor, passing through the second.
            let (t0, p0, t1, p1) = (
                drawing.time_unix,
                drawing.price,
                drawing.time_unix2,
                drawing.price2,
            );
            let forward = t1 >= t0;
            if forward && time_unix < t0 {
                return None;
            }
            if !forward && time_unix > t0 {
                return None;
            }
            interpolate(t0, p0, t1, p1, time_unix)
        }
        "parallel" => interpolate(
            drawing.time_unix,
            drawing.price,
            drawing.time_unix2,
            drawing.price2,
            time_unix,
        ),
        "fold" => {
            let points = fold_points(drawing);
            for pair in points.windows(2) {
                let (t1, p1) = pair[0];
                let (t2, p2) = pair[1];
                let (lo, hi) = if t1 <= t2 { (t1, t2) } else { (t2, t1) };
                if time_unix >= lo && time_unix <= hi {
                    return interpolate(t1, p1, t2, p2, time_unix);
                }
            }
            None
        }
        _ => None,
    }
}

/// Second parallel line price at `time_unix`.
pub fn parallel_second_price(drawing: &Drawing, time_unix: i64) -> Option<f64> {
    if drawing.kind != "parallel" {
        return None;
    }
    let m = slope(
        drawing.time_unix,
        drawing.price,
        drawing.time_unix2,
        drawing.price2,
    )?;
    Some(drawing.price3 + m * (time_unix - drawing.time_unix3) as f64)
}

/// Backward-compatible name used by older call sites.
#[allow(dead_code)]
pub fn trend_price(drawing: &Drawing, time_unix: i64) -> Option<f64> {
    line_price(drawing, time_unix)
}

pub fn label_for(drawing: &Drawing) -> String {
    // The label names the drawing; its colour and line style have columns of their own.
    let color = "";
    match drawing.kind.as_str() {
        "hline" => format!(
            "水平线 {}{}",
            crate::historical_data::format_price(drawing.price),
            color
        ),
        "trend" => format!(
            "趋势线 {} → {}{}",
            crate::historical_data::format_price(drawing.price),
            crate::historical_data::format_price(drawing.price2),
            color
        ),
        "ray" => format!(
            "射线 {} → {}{}",
            crate::historical_data::format_price(drawing.price),
            crate::historical_data::format_price(drawing.price2),
            color
        ),
        "parallel" => format!(
            "通道线 {} / {}{}",
            crate::historical_data::format_price(drawing.price),
            crate::historical_data::format_price(drawing.price3),
            color
        ),
        "note" => format!("文字标注 {} {}", drawing.text, color),
        "pricenote" => format!("价格标注 {} {}", drawing.text, color),
        "segment" => format!(
            "线段 {} → {}{}",
            crate::historical_data::format_price(drawing.price),
            crate::historical_data::format_price(drawing.price2),
            color
        ),
        "gold" => format!("黄金率 {} → {}{}", drawing.price, drawing.price2, color),
        "goldprice" => format!("黄金价位线 {} → {}{}", drawing.price, drawing.price2, color),
        "percent" => format!("百分比线 {} → {}{}", drawing.price, drawing.price2, color),
        "wave" => format!("波浪尺 {} → {}{}", drawing.price, drawing.price2, color),
        "box" => format!("箱体 {} / {}{}", drawing.price, drawing.price2, color),
        "speed" => format!("阻速线 {} → {}{}", drawing.price, drawing.price2, color),
        "gann" => format!("甘氏线 {} → {}{}", drawing.price, drawing.price2, color),
        "measure" => format!("量度目标 {} → {}{}", drawing.price, drawing.price2, color),
        "yunwarn" => format!("云趋势线 {} → {}{}", drawing.price, drawing.price2, color),
        "regression" => format!("线性回归带 {} → {}{}", drawing.price, drawing.price2, color),
        "channel" => format!("回归通道 {} → {}{}", drawing.price, drawing.price2, color),
        "triangle" => format!(
            "三角形 {} / {} / {}{}",
            drawing.price, drawing.price2, drawing.price3, color
        ),
        "vline" => format!("竖线{}", color),
        "arrowup" => format!("上箭头{}", color),
        "arrowdown" => format!("下箭头{}", color),
        "circle" => format!("圆{}", color),
        "pricespan" => format!(
            "价差尺 {}{}",
            crate::historical_data::format_price((drawing.price2 - drawing.price).abs()),
            color
        ),
        "timespan" => format!("时间尺{}", color),
        "sine" => format!("正弦线{}", color),
        "arc" => format!("弧线{}", color),
        "multiarc" => format!("圆弧{}", color),
        "ellipse" => format!("椭圆{}", color),
        "rect" => format!("矩形{}", color),
        "period" => format!("周期线{}", color),
        "fiboperiod" => format!("斐波那契时间序列{}", color),
        "fiboexpand" => format!("斐波那契时间扩展{}", color),
        "guide" => format!("指引线{}", color),
        "symmetry" => format!("对称角度线{}", color),
        "up45" => format!("上45度{}", color),
        "down45" => format!("下45度{}", color),
        "fold" => format!("折线{}", color),
        "arrowleftup" => format!("左上箭头{}", color),
        "arrowrightup" => format!("右上箭头{}", color),
        "arrowleftdown" => format!("左下箭头{}", color),
        "arrowrightdown" => format!("右下箭头{}", color),
        "solidcircle" => format!("红色实心圆圈{}", color),
        "hollowcircle" => format!("蓝色空心圆圈{}", color),
        other => format!("{other}{color}"),
    }
}

#[cfg(test)]
pub fn reset_for_tests() {
    memory().clear();
    *NEXT_ID.lock().unwrap_or_else(|e| e.into_inner()) = 1;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn horizontal_line_stays_on_the_local_symbol() {
        let _guard = storage::test_guard();
        storage::reset_for_tests();
        reset_for_tests();
        let rows = add_hline("j2701", 2115.0).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].price, 2115.0);
        assert!(list("RB2701").unwrap().is_empty());
        storage::reset_for_tests();
        reset_for_tests();
    }

    #[test]
    fn gold_levels_follow_lines_dll_ratios() {
        let _guard = storage::test_guard();
        storage::reset_for_tests();
        reset_for_tests();
        let rows = add_span("j2701", "gold", 100, 100.0, 110, 200.0).unwrap();
        let levels = level_prices(&rows[0]);
        assert_eq!(levels.len(), 10);
        assert!((levels[0] - 100.0).abs() < 1e-9);
        assert!((levels[2] - 138.2).abs() < 1e-9);
        assert!((levels[6] - 200.0).abs() < 1e-9);
        assert!((levels[9] - 361.8).abs() < 1e-9);
        storage::reset_for_tests();
        reset_for_tests();
    }

    #[test]
    fn measure_levels_use_written_ratios() {
        let _guard = storage::test_guard();
        storage::reset_for_tests();
        reset_for_tests();
        let rows = add_span("j2701", "measure", 100, 100.0, 110, 200.0).unwrap();
        let levels = level_prices(&rows[0]);
        assert_eq!(levels.len(), 10);
        assert!((levels[0] - 100.0).abs() < 1e-9);
        assert!((levels[1] - 200.0).abs() < 1e-9);
        assert!((levels[9] - 1000.0).abs() < 1e-9);
        storage::reset_for_tests();
        reset_for_tests();
    }

    #[test]
    fn sine_reaches_the_second_anchor() {
        let drawing = Drawing {
            id: 1,
            symbol: "J2701".into(),
            kind: "sine".into(),
            price: 100.0,
            price2: 120.0,
            price3: 0.0,
            time_unix: 1,
            time_unix2: 5,
            time_unix3: 0,
            text: String::new(),
            color: String::new(),
        };
        assert!((shape_price(&drawing, 0, 0, 0, 4).unwrap() - 100.0).abs() < 1e-9);
        assert!((shape_price(&drawing, 0, 4, 0, 4).unwrap() - 120.0).abs() < 1e-9);
    }

    #[test]
    fn fibonacci_time_marks_follow_lines_dll_steps() {
        let drawing = Drawing {
            id: 1,
            symbol: "J2701".into(),
            kind: "fiboperiod".into(),
            price: 1.0,
            price2: 2.0,
            price3: 0.0,
            time_unix: 10,
            time_unix2: 20,
            time_unix3: 0,
            text: String::new(),
            color: String::new(),
        };
        let times: Vec<i64> = (0..12).map(|index| 10 + index).collect();
        assert_eq!(period_times(&drawing, &times), vec![10, 11, 12, 13, 15, 18]);
    }

    #[test]
    fn fold_interpolates_stored_anchors() {
        let drawing = Drawing {
            id: 1,
            symbol: "J2701".into(),
            kind: "fold".into(),
            price: 10.0,
            price2: 20.0,
            price3: 15.0,
            time_unix: 1,
            time_unix2: 3,
            time_unix3: 5,
            text: "1:10,3:20,5:15".into(),
            color: String::new(),
        };
        assert!((line_price(&drawing, 2).unwrap() - 15.0).abs() < 1e-9);
        assert!((line_price(&drawing, 4).unwrap() - 17.5).abs() < 1e-9);
    }

    #[test]
    fn regression_band_follows_close_fit_and_high_low_residuals() {
        let bars = vec![
            crate::kline::Bar {
                time_unix: 1,
                open: 10.0,
                high: 12.0,
                low: 9.0,
                close: 10.0,
                volume: 1.0,
                open_interest: 0.0,
                settlement: 0.0,
            },
            crate::kline::Bar {
                time_unix: 2,
                open: 11.0,
                high: 14.0,
                low: 10.0,
                close: 12.0,
                volume: 1.0,
                open_interest: 0.0,
                settlement: 0.0,
            },
            crate::kline::Bar {
                time_unix: 3,
                open: 12.0,
                high: 13.0,
                low: 11.0,
                close: 12.0,
                volume: 1.0,
                open_interest: 0.0,
                settlement: 0.0,
            },
        ];
        let drawing = Drawing {
            id: 1,
            symbol: "J2701".into(),
            kind: "regression".into(),
            price: 10.0,
            price2: 12.0,
            price3: 0.0,
            time_unix: 1,
            time_unix2: 3,
            time_unix3: 0,
            text: String::new(),
            color: String::new(),
        };
        let mid = regression_price(&bars, &drawing, 0, 2).unwrap();
        let upper = regression_price(&bars, &drawing, 1, 2).unwrap();
        let lower = regression_price(&bars, &drawing, 2, 2).unwrap();
        assert!(upper >= mid);
        assert!(lower <= mid);
        assert!(regression_price(&bars, &drawing, 0, 4).is_none());
    }

    #[test]
    fn ray_extends_past_the_second_anchor() {
        let _guard = storage::test_guard();
        storage::reset_for_tests();
        reset_for_tests();
        let rows = add_ray("j2701", 100, 10.0, 110, 20.0).unwrap();
        let ray = &rows[0];
        assert_eq!(line_price(ray, 90), None);
        assert_eq!(line_price(ray, 100), Some(10.0));
        assert_eq!(line_price(ray, 110), Some(20.0));
        assert_eq!(line_price(ray, 120), Some(30.0));
        storage::reset_for_tests();
        reset_for_tests();
    }

    #[test]
    fn parallel_keeps_slope_through_third_anchor() {
        let _guard = storage::test_guard();
        storage::reset_for_tests();
        reset_for_tests();
        let rows = add_parallel("j2701", 100, 10.0, 110, 20.0, 100, 15.0).unwrap();
        let row = &rows[0];
        assert_eq!(line_price(row, 110), Some(20.0));
        assert_eq!(parallel_second_price(row, 110), Some(25.0));
        storage::reset_for_tests();
        reset_for_tests();
    }

    #[test]
    fn note_move_and_props_use_data_anchors() {
        let _guard = storage::test_guard();
        storage::reset_for_tests();
        reset_for_tests();
        let rows = add_note("j2701", 100, 2104.0, "压力").unwrap();
        let id = rows[0].id;
        let moved = move_drawing("j2701", id, Some(200), Some(2110.0), None, None, None, None).unwrap();
        assert_eq!(moved[0].time_unix, 200);
        assert_eq!(moved[0].price, 2110.0);
        let props = update_props("j2701", id, "#c62828", "支撑").unwrap();
        assert_eq!(props[0].color, "#c62828");
        assert_eq!(props[0].text, "支撑");
        assert!(remove("j2701", id).unwrap().is_empty());
        storage::reset_for_tests();
        reset_for_tests();
    }

    #[test]
    fn moving_a_trend_handle_keeps_data_anchors() {
        let _guard = storage::test_guard();
        storage::reset_for_tests();
        reset_for_tests();
        let rows = add_trend("j2701", 100, 10.0, 200, 20.0).unwrap();
        let id = rows[0].id;
        let moved = move_drawing(
            "j2701",
            id,
            Some(120),
            Some(12.0),
            Some(200),
            Some(22.0),
            None,
            None,
        )
        .unwrap();
        assert_eq!(moved[0].time_unix, 120);
        assert_eq!(moved[0].price, 12.0);
        assert_eq!(moved[0].price2, 22.0);
        let swapped = move_drawing(
            "j2701",
            id,
            Some(220),
            Some(30.0),
            Some(180),
            Some(18.0),
            None,
            None,
        )
        .unwrap();
        assert_eq!(swapped[0].time_unix, 180);
        assert_eq!(swapped[0].time_unix2, 220);
        storage::reset_for_tests();
        reset_for_tests();
    }
}
