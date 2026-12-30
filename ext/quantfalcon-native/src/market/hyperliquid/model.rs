// SPDX-License-Identifier: GPL-3.0-only
use chrono::{DateTime, Datelike, TimeZone, Utc};
use rust_decimal::Decimal;
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashSet};

pub type Res<T> = Result<T, String>;
pub const DAY: i64 = 86_400_000;
pub const HOUR: i64 = 3_600_000;
pub const INTERVALS: [&str; 14] = [
    "1m", "3m", "5m", "15m", "30m", "1h", "2h", "4h", "8h", "12h", "1d", "3d", "1w", "1M",
];

pub fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

pub fn err<E: std::fmt::Display>(e: E) -> String {
    e.to_string()
}

pub fn dec(s: &str) -> Res<Decimal> {
    let digits = s.strip_prefix('-').unwrap_or(s);
    let mut parts = digits.split('.');
    let whole = parts.next().unwrap_or("");
    let frac = parts.next();
    if whole.is_empty()
        || !whole.bytes().all(|b| b.is_ascii_digit())
        || frac.is_some_and(|f| f.is_empty() || !f.bytes().all(|b| b.is_ascii_digit()))
        || parts.next().is_some()
    {
        return Err(format!("无效的十进制数值: {s}"));
    }
    Decimal::from_str_exact(s).map_err(|e| format!("十进制数值 {s}: {e}"))
}

pub fn opt(v: &Value) -> Res<Option<Decimal>> {
    match v {
        Value::Null => Ok(None),
        Value::String(s) => dec(s).map(Some),
        _ => Err(format!("预期十进制字符串，实际为 {v}")),
    }
}

pub fn req_dec(v: &Value, k: &str) -> Res<Decimal> {
    opt(&v[k])?.ok_or_else(|| format!("缺少字段 {k}"))
}
pub fn text<'a>(v: &'a Value, k: &str) -> Res<&'a str> {
    v[k].as_str().ok_or_else(|| format!("缺少字段 {k}"))
}
pub fn int(v: &Value, k: &str) -> Res<i64> {
    v[k].as_i64().ok_or_else(|| format!("缺少整数字段 {k}"))
}
pub fn ds(d: Option<Decimal>) -> Value {
    d.map(|x| Value::String(x.normalize().to_string()))
        .unwrap_or(Value::Null)
}
pub fn get(v: &Value, k: &str) -> Option<Decimal> {
    v[k].as_str().and_then(|s| dec(s).ok())
}
pub fn add(a: Decimal, b: Decimal) -> Option<Decimal> {
    a.checked_add(b)
}
pub fn sub(a: Option<Decimal>, b: Option<Decimal>) -> Option<Decimal> {
    a?.checked_sub(b?)
}
pub fn mul(a: Option<Decimal>, b: Option<Decimal>) -> Option<Decimal> {
    a?.checked_mul(b?)
}
pub fn div(a: Option<Decimal>, b: Option<Decimal>) -> Option<Decimal> {
    let b = b?;
    if b.is_zero() {
        return None;
    }
    a?.checked_div(b)
}
pub fn pct(v: Option<Decimal>) -> Option<Decimal> {
    mul(v, Some(Decimal::from(100)))
}
pub fn change_pct(a: Option<Decimal>, b: Option<Decimal>) -> Option<Decimal> {
    let b = b?;
    if b <= Decimal::ZERO {
        return None;
    }
    pct(div(sub(a, Some(b)), Some(b)))
}

#[derive(Clone, Debug, Hash, Eq, PartialEq, Ord, PartialOrd)]
pub struct MarketKey {
    pub exchange: String,
    pub market_type: String,
    pub dex: String,
    pub symbol: String,
}
impl MarketKey {
    pub fn main(symbol: &str) -> Self {
        Self {
            exchange: "hyperliquid".into(),
            market_type: "perp".into(),
            dex: String::new(),
            symbol: symbol.into(),
        }
    }
    pub fn hip3(dex: &str, symbol: &str) -> Self {
        Self {
            exchange: "hyperliquid".into(),
            market_type: "hip3".into(),
            dex: dex.into(),
            symbol: symbol.into(),
        }
    }
    pub fn spot(symbol: &str) -> Self {
        Self {
            exchange: "hyperliquid".into(),
            market_type: "spot".into(),
            dex: "spot".into(),
            symbol: symbol.into(),
        }
    }
    /// Classify the public API coin formats. Registered metadata takes precedence.
    pub fn infer(symbol: &str) -> Self {
        if let Some((dex, rest)) = symbol.split_once(':') {
            if !dex.is_empty() && !rest.is_empty() {
                return Self::hip3(dex, symbol);
            }
        }
        if symbol.starts_with('@') || symbol.contains('/') {
            return Self::spot(symbol);
        }
        Self::main(symbol)
    }
    pub fn storage_dex(&self) -> String {
        match self.market_type.as_str() {
            "spot" => "@spot".into(),
            "hip3" if self.dex.is_empty() || self.dex == "@spot" => format!("hip3|{}", self.dex),
            _ => self.dex.clone(),
        }
    }
    pub fn id(&self) -> String {
        format!(
            "{}|{}|{}|{}",
            self.exchange, self.market_type, self.dex, self.symbol
        )
    }
    pub fn json(&self) -> Value {
        json!({"exchange":self.exchange,"marketType":self.market_type,"dex":self.dex,"symbol":self.symbol,"id":self.id()})
    }
    /// Lossless conversion into the existing market domain, when its narrower decimal allows it.
    pub fn domain(&self) -> Option<crate::market::domain::InstrumentKey> {
        use crate::market::domain::{Exchange, InstrumentKey, Symbol};
        Some(InstrumentKey {
            exchange: Exchange::new(&self.exchange).ok()?,
            symbol: Symbol::new(&self.symbol).ok()?,
        })
    }
}

#[derive(Clone, Debug)]
pub struct Instrument {
    pub key: MarketKey,
    pub asset_index: u32,
    pub sz_decimals: u8,
    pub max_leverage: Option<u32>,
    pub is_delisted: Option<bool>,
    pub margin_mode: Option<String>,
    pub only_isolated_legacy: Option<bool>,
    pub margin_table_id: Option<u32>,
    pub updated: i64,
    pub raw: Value,
}
impl Instrument {
    pub fn json(&self) -> Value {
        json!({
            "key": self.key.json(), "symbol": self.key.symbol, "assetIndex": self.asset_index,
            "szDecimals": self.sz_decimals, "maxLeverage": self.max_leverage,
            "isDelisted": self.is_delisted,
            "marginMode": self.margin_mode.clone().or_else(|| if self.only_isolated_legacy == Some(true) {Some("isolated".into())} else {None}),
            "onlyIsolatedLegacy": self.only_isolated_legacy, "marginTableId": self.margin_table_id,
            "updatedAt": self.updated, "raw": self.raw
        })
    }
}

pub const CTX_FIELDS: [&str; 10] = [
    "markPx",
    "midPx",
    "oraclePx",
    "prevDayPx",
    "dayBaseVlm",
    "dayNtlVlm",
    "openInterest",
    "funding",
    "premium",
    "impactPxs",
];

#[derive(Clone, Debug, Default)]
pub struct Context {
    pub values: BTreeMap<String, Option<Decimal>>,
    pub impact_pxs: Option<Vec<Decimal>>,
    pub raw: Value,
    pub exchange_time: Option<i64>,
    pub received: i64,
    pub source: String,
    pub snapshot: bool,
}
impl Context {
    pub fn parse(v: &Value, received: i64, source: &str, snapshot: bool) -> Res<Self> {
        let mut c = Self {
            raw: json!({}),
            ..Default::default()
        };
        c.merge(v, received, source, snapshot)?;
        Ok(c)
    }
    pub fn merge(&mut self, v: &Value, received: i64, source: &str, snapshot: bool) -> Res<()> {
        let obj = v.as_object().ok_or("行情上下文不是对象")?;
        // Validate the whole update before changing anything.
        let mut parsed = Vec::new();
        let mut impact = None;
        for (k, val) in obj {
            if k == "impactPxs" {
                impact = Some(if val.is_null() {
                    None
                } else {
                    let a = val.as_array().ok_or("impactPxs 不是数组")?;
                    Some(
                        a.iter()
                            .map(|x| {
                                x.as_str()
                                    .ok_or_else(|| "impactPxs 数值无效".to_string())
                                    .and_then(dec)
                            })
                            .collect::<Res<Vec<_>>>()?,
                    )
                });
            } else if CTX_FIELDS.contains(&k.as_str()) {
                parsed.push((k.clone(), opt(val)?));
            }
        }
        for (k, val) in parsed {
            self.values.insert(k, val);
        }
        if let Some(i) = impact {
            self.impact_pxs = i;
        }
        if !self.raw.is_object() {
            self.raw = json!({});
        }
        let raw = self.raw.as_object_mut().unwrap();
        for (k, val) in obj {
            raw.insert(k.clone(), val.clone());
        }
        self.received = received;
        self.source = source.into();
        self.snapshot = snapshot;
        Ok(())
    }
    pub fn get(&self, k: &str) -> Option<Decimal> {
        self.values.get(k).copied().flatten()
    }
    /// Volume-weighted average price over the exchange's rolling 24 hours.
    pub fn average_price(&self) -> Option<Decimal> {
        div(self.get("dayNtlVlm"), self.get("dayBaseVlm")).map(|x| x.round_dp(12))
    }
    pub fn json(&self) -> Value {
        let mut out = serde_json::Map::new();
        for k in CTX_FIELDS {
            if k != "impactPxs" {
                out.insert(k.into(), ds(self.get(k)));
            }
        }
        out.insert(
            "impactPxs".into(),
            self.impact_pxs
                .as_ref()
                .map(|a| Value::Array(a.iter().map(|x| ds(Some(*x))).collect()))
                .unwrap_or(Value::Null),
        );
        Value::Object(out)
    }
}

pub fn parse_meta(v: &Value, t: i64) -> Res<Vec<Instrument>> {
    let a = v["universe"].as_array().ok_or("缺少 universe 数组")?;
    let mut seen = HashSet::new();
    let mut out = Vec::with_capacity(a.len());
    for (i, u) in a.iter().enumerate() {
        let name = text(u, "name")?;
        if name.is_empty() || !seen.insert(name.to_string()) {
            return Err(format!("合约名称无效或重复: {name}"));
        }
        let sz = u["szDecimals"]
            .as_u64()
            .and_then(|x| u8::try_from(x).ok())
            .ok_or_else(|| format!("{name} 缺少有效的 szDecimals"))?;
        out.push(Instrument {
            key: MarketKey::main(name),
            asset_index: i as u32,
            sz_decimals: sz,
            max_leverage: u["maxLeverage"].as_u64().and_then(|x| u32::try_from(x).ok()),
            is_delisted: u["isDelisted"].as_bool(),
            margin_mode: u["marginMode"].as_str().map(str::to_owned),
            only_isolated_legacy: u["onlyIsolated"].as_bool(),
            margin_table_id: u["marginTableId"]
                .as_u64()
                .and_then(|x| u32::try_from(x).ok()),
            updated: t,
            raw: u.clone(),
        });
    }
    Ok(out)
}

pub fn is_main(i: &Instrument) -> bool {
    !i.key.symbol.contains(':')
}

#[derive(Clone, Debug)]
pub struct Trade {
    pub key: MarketKey,
    pub side: String,
    pub price: Decimal,
    pub size: Decimal,
    pub time: i64,
    pub tid: u64,
    pub hash: String,
    pub raw: Value,
}
impl Trade {
    pub fn parse(v: &Value) -> Res<Self> {
        let price = req_dec(v, "px")?;
        let size = req_dec(v, "sz")?;
        if price < Decimal::ZERO || size < Decimal::ZERO {
            return Err("成交价格或数量为负".into());
        }
        Ok(Self {
            key: MarketKey::infer(text(v, "coin")?),
            side: text(v, "side")?.into(),
            price,
            size,
            time: int(v, "time")?,
            tid: v["tid"].as_u64().ok_or("缺少 tid")?,
            hash: v["hash"].as_str().unwrap_or("").into(),
            raw: v.clone(),
        })
    }
    pub fn id(&self) -> (i64, u64) {
        (self.time, self.tid)
    }
    pub fn direction(&self) -> &'static str {
        match self.side.as_str() {
            "B" => "TakerBuy",
            "A" => "TakerSell",
            _ => "Unknown",
        }
    }
    pub fn json(&self) -> Value {
        json!({"symbol":self.key.symbol,"side":self.side,"direction":self.direction(),
        "price":ds(Some(self.price)),"size":ds(Some(self.size)),
        "notional":ds(self.price.checked_mul(self.size)),"time":self.time,
        "tid":self.tid.to_string(),"hash":self.hash})
    }
}

#[derive(Clone, Debug)]
pub struct Candle {
    pub key: MarketKey,
    pub interval: String,
    pub open_time: i64,
    pub close_time: i64,
    pub open: Decimal,
    pub high: Decimal,
    pub low: Decimal,
    pub close: Decimal,
    pub volume: Decimal,
    pub count: u64,
    pub closed: bool,
    pub raw: Value,
}
impl Candle {
    pub fn parse(v: &Value, t: i64) -> Res<Self> {
        let interval = text(v, "i")?;
        if !INTERVALS.contains(&interval) {
            return Err(format!("不支持的 K 线周期 {interval}"));
        }
        let c = Self {
            key: MarketKey::infer(text(v, "s")?),
            interval: interval.into(),
            open_time: int(v, "t")?,
            close_time: int(v, "T")?,
            open: req_dec(v, "o")?,
            high: req_dec(v, "h")?,
            low: req_dec(v, "l")?,
            close: req_dec(v, "c")?,
            volume: req_dec(v, "v")?,
            count: v["n"].as_u64().ok_or("缺少成交笔数")?,
            closed: int(v, "T")? < t,
            raw: v.clone(),
        };
        if c.close_time < c.open_time
            || c.high < c.low
            || c.high < c.open
            || c.high < c.close
            || c.low > c.open
            || c.low > c.close
            || c.volume < Decimal::ZERO
        {
            return Err("K 线数据不一致".into());
        }
        Ok(c)
    }
    pub fn json(&self) -> Value {
        json!({"symbol":self.key.symbol,"interval":self.interval,"t":self.open_time,"T":self.close_time,
        "o":ds(Some(self.open)),"h":ds(Some(self.high)),"l":ds(Some(self.low)),"c":ds(Some(self.close)),
        "v":ds(Some(self.volume)),"n":self.count,"closed":self.closed})
    }
    pub fn domain(&self) -> Option<crate::market::domain::Kline> {
        use crate::kline::Period as P;
        use crate::market::domain::{Decimal as D, Kline, UtcMillis};
        let p = match self.interval.as_str() {
            "1m" => P::Min1,
            "3m" => P::Min3,
            "5m" => P::Min5,
            "15m" => P::Min15,
            "30m" => P::Min30,
            "1h" => P::Min60,
            "2h" => P::Hour2,
            "3h" => P::Hour3,
            "4h" => P::Hour4,
            "1d" => P::Day,
            "1w" => P::Week,
            "1M" => P::Month,
            _ => return None,
        };
        let conv = |d: Decimal| d.normalize().to_string().parse::<D>().ok();
        Some(Kline {
            instrument: self.key.domain()?,
            period: p,
            time: UtcMillis::from_unix_millis(self.open_time),
            trading_date: None,
            open: Some(conv(self.open)?),
            high: Some(conv(self.high)?),
            low: Some(conv(self.low)?),
            close: Some(conv(self.close)?),
            volume: Some(conv(self.volume)?),
            open_interest: None,
        })
    }
}

/// Build calendar-month candles from daily candles, using UTC month boundaries.
pub fn aggregate_monthly(series: &Series) -> Vec<Candle> {
    let mut groups: BTreeMap<i64, Vec<&Candle>> = BTreeMap::new();
    for c in series.values().filter(|c| c.interval == "1d") {
        if let Some(start) = period_start("1M", c.open_time) {
            groups.entry(start).or_default().push(c);
        }
    }
    let mut out = Vec::new();
    for (start, g) in groups {
        let Some(next) = period_start("1M", start + 32 * DAY) else { continue };
        if g.iter().enumerate().any(|(i, c)| {
            c.open_time != start + i as i64 * DAY || c.key != g[0].key
        }) {
            continue;
        }
        let Some(volume) = g.iter().try_fold(Decimal::ZERO, |a, c| a.checked_add(c.volume)) else {
            continue;
        };
        let mut c = g[0].clone();
        c.interval = "1M".into();
        c.open_time = start;
        c.close_time = next - 1;
        c.high = g.iter().map(|x| x.high).max().unwrap();
        c.low = g.iter().map(|x| x.low).min().unwrap();
        c.close = g[g.len() - 1].close;
        c.volume = volume;
        c.count = g.iter().map(|x| x.count).sum();
        c.closed = g[g.len() - 1].close_time == next - 1 && g.iter().all(|x| x.closed);
        c.raw = Value::Array(g.iter().map(|x| x.raw.clone()).collect());
        out.push(c);
    }
    out
}

pub fn interval_ms(i: &str) -> Option<i64> {
    Some(match i {
        "1m" => 60_000,
        "3m" => 180_000,
        "5m" => 300_000,
        "10m" => 600_000,
        "15m" => 900_000,
        "30m" => 1_800_000,
        "1h" => HOUR,
        "2h" => 2 * HOUR,
        "3h" => 3 * HOUR,
        "4h" => 4 * HOUR,
        "8h" => 8 * HOUR,
        "12h" => 12 * HOUR,
        "1d" => DAY,
        "3d" => 3 * DAY,
        "1w" => 7 * DAY,
        "1M" => 31 * DAY,
        _ => return None,
    })
}

pub fn period_start(i: &str, t: i64) -> Option<i64> {
    match i {
        "1w" => {
            // 1970-01-01 was a Thursday; weeks start on Monday UTC.
            let offset = 4 * DAY;
            Some((t - offset).div_euclid(7 * DAY) * 7 * DAY + offset)
        }
        "1M" => {
            let d: DateTime<Utc> = Utc.timestamp_millis_opt(t).single()?;
            Some(
                Utc.with_ymd_and_hms(d.year(), d.month(), 1, 0, 0, 0)
                    .single()?
                    .timestamp_millis(),
            )
        }
        _ => {
            let n = interval_ms(i)?;
            Some(t.div_euclid(n) * n)
        }
    }
}

pub type Series = BTreeMap<i64, Candle>;

pub fn merge_candle(series: &mut Series, c: Candle, from_ws: bool) {
    if let Some(old) = series.get(&c.open_time) {
        // Cumulative trade counts identify an older copy of the same candle.
        if c.count < old.count || (old.closed && !c.closed && !from_ws) {
            return;
        }
    }
    let t = c.open_time;
    for (_, prev) in series.range_mut(..t).rev().take(1) {
        prev.closed = true;
    }
    let mut c = c;
    if series.range((std::ops::Bound::Excluded(t), std::ops::Bound::Unbounded)).next().is_some() {
        c.closed = true;
    }
    series.insert(t, c);
}

/// Aggregate only three contiguous hourly candles aligned to UTC 3-hour boundaries.
pub fn aggregate_3h(series: &Series) -> Vec<Candle> {
    aggregate_fixed(series, "1h", "3h", HOUR, 3)
}

pub fn aggregate_10m(series: &Series) -> Vec<Candle> {
    aggregate_fixed(series, "5m", "10m", 300_000, 2)
}

fn aggregate_fixed(series: &Series, source: &str, target: &str, unit: i64, count: usize) -> Vec<Candle> {
    let span = unit * count as i64;
    let mut groups: BTreeMap<i64, Vec<&Candle>> = BTreeMap::new();
    for c in series.values().filter(|c| c.interval == source) {
        groups
            .entry(c.open_time.div_euclid(span) * span)
            .or_default()
            .push(c);
    }
    let mut out = Vec::new();
    for (start, g) in groups {
        if g.len() != count
            || g.iter()
                .enumerate()
                .any(|(i, c)| c.open_time != start + i as i64 * unit || c.key != g[0].key)
        {
            continue;
        }
        let volume = g.iter().try_fold(Decimal::ZERO, |a, c| a.checked_add(c.volume));
        let Some(volume) = volume else { continue };
        out.push(Candle {
            key: g[0].key.clone(),
            interval: target.into(),
            open_time: start,
            close_time: start + span - 1,
            open: g[0].open,
            high: g.iter().map(|c| c.high).max().unwrap(),
            low: g.iter().map(|c| c.low).min().unwrap(),
            close: g[count - 1].close,
            volume,
            count: g.iter().map(|c| c.count).sum(),
            closed: g.iter().all(|c| c.closed),
            raw: Value::Array(g.iter().map(|c| c.raw.clone()).collect()),
        });
    }
    out
}
