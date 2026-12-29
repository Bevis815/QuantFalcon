// SPDX-License-Identifier: GPL-3.0-only
use super::model::*;
use base64::{Engine as _, engine::general_purpose::STANDARD};
use rust_decimal::Decimal;
use serde_json::{Value, json};
use std::collections::HashSet;
use std::io::Read;

pub fn decode(v: &Value) -> Res<Value> {
    let s = v.as_str().ok_or("压缩消息不是 Base64 字符串")?;
    let bytes = STANDARD.decode(s).map_err(err)?;
    let mut out = Vec::new();
    flate2::read::DeflateDecoder::new(bytes.as_slice())
        .take(16 * 1024 * 1024 + 1)
        .read_to_end(&mut out)
        .map_err(err)?;
    if out.len() > 16 * 1024 * 1024 {
        return Err("解压后的行情消息过大".into());
    }
    let text = String::from_utf8(out).map_err(err)?;
    serde_json::from_str(&text).map_err(err)
}

#[derive(Clone, Debug, PartialEq)]
pub struct Level {
    pub price: Decimal,
    pub size: Decimal,
    pub count: Option<u32>,
    pub previous_count: Option<u32>,
}
impl Level {
    fn json(&self) -> Value {
        json!({"price":ds(Some(self.price)),"size":ds(Some(self.size)),"count":self.count,
        "previousCount":self.previous_count,"countStale":self.count.is_none()})
    }
}

#[derive(Clone, Debug)]
pub struct Book {
    pub coin: String,
    pub bids: Vec<Level>,
    pub asks: Vec<Level>,
    pub time: i64,
    pub received: i64,
    pub state: String,
    pub source: String,
}
impl Book {
    pub fn empty(coin: &str) -> Self {
        Self {
            coin: coin.into(),
            bids: vec![],
            asks: vec![],
            time: 0,
            received: 0,
            state: "OutOfSync".into(),
            source: String::new(),
        }
    }
    pub fn snapshot(v: &Value, received: i64, source: &str) -> Res<Self> {
        let levels = v["levels"].as_array().ok_or("盘口缺少 levels")?;
        if levels.len() != 2 {
            return Err("盘口方向数量无效".into());
        }
        let mut sides = [Vec::new(), Vec::new()];
        for s in 0..2 {
            for l in levels[s].as_array().ok_or("盘口档位无效")? {
                let price = req_dec(l, "px")?;
                let size = req_dec(l, "sz")?;
                if price <= Decimal::ZERO || size < Decimal::ZERO {
                    return Err("盘口价格或数量无效".into());
                }
                sides[s].push(Level {
                    price,
                    size,
                    count: l["n"].as_u64().and_then(|n| u32::try_from(n).ok()),
                    previous_count: None,
                });
            }
        }
        let [bids, asks] = sides;
        let mut b = Self {
            coin: text(v, "coin")?.into(),
            bids,
            asks,
            time: int(v, "time")?,
            received,
            state: "Snapshot".into(),
            source: source.into(),
        };
        b.sort();
        b.validate()?;
        Ok(b)
    }
    fn sort(&mut self) {
        self.bids.sort_by(|a, b| b.price.cmp(&a.price));
        self.asks.sort_by(|a, b| a.price.cmp(&b.price));
    }
    fn validate(&self) -> Res<()> {
        for side in [&self.bids, &self.asks] {
            if side.windows(2).any(|w| w[0].price == w[1].price) {
                return Err("盘口存在重复价格档位".into());
            }
        }
        if let (Some(b), Some(a)) = (self.bids.first(), self.asks.first()) {
            if b.price > a.price {
                return Err("盘口买卖价格交叉".into());
            }
        }
        Ok(())
    }
    pub fn apply(&mut self, data: &Value, received: i64) -> Res<()> {
        let result = self.apply_inner(data, received);
        if result.is_err() {
            self.state = "OutOfSync".into();
        }
        result
    }
    fn apply_inner(&mut self, data: &Value, received: i64) -> Res<()> {
        if let Some(s) = data.get("s") {
            let next = Self::snapshot(s, received, "ws:l2")?;
            if next.coin != self.coin {
                return Err("盘口合约不匹配".into());
            }
            *self = next;
            return Ok(());
        }
        if self.state == "OutOfSync" || self.source != "ws:l2" {
            return Err("盘口增量到达时尚未收到 WebSocket 快照".into());
        }
        let decoded;
        let d = if let Some(u) = data.get("u") {
            u
        } else if let Some(c) = data.get("c") {
            decoded = decode(c)?;
            &decoded
        } else {
            return Err("未知的盘口消息".into());
        };
        if text(d, "c")? != self.coin {
            return Err("盘口增量合约不匹配".into());
        }
        let time = int(d, "t")?;
        if time < self.time {
            return Err("盘口增量时间倒退".into());
        }
        let r = d["r"].as_array().filter(|a| a.len() == 2).ok_or("盘口增量缺少删除索引")?;
        let l = d["l"].as_array().filter(|a| a.len() == 2).ok_or("盘口增量缺少更新档位")?;
        let mut next = self.clone();
        for s in 0..2 {
            let side = if s == 0 { &mut next.bids } else { &mut next.asks };
            let mut remove = HashSet::new();
            for idx in r[s].as_array().ok_or("删除索引无效")? {
                let i = idx.as_u64().ok_or("删除索引无效")? as usize;
                if i >= side.len() || !remove.insert(i) {
                    return Err(format!("盘口删除索引越界或重复: {i}"));
                }
            }
            let mut i = 0;
            side.retain(|_| {
                let keep = !remove.contains(&i);
                i += 1;
                keep
            });
            for change in l[s].as_array().ok_or("盘口更新无效")? {
                let price = req_dec(change, "p")?;
                let size = req_dec(change, "s")?;
                if price <= Decimal::ZERO || size < Decimal::ZERO {
                    return Err("盘口增量价格或数量无效".into());
                }
                if size.is_zero() {
                    // The captured protocol removes levels through `r`; resynchronize on an unverified zero update.
                    return Err("盘口增量包含未验证的零数量档位".into());
                }
                if let Some(old) = side.iter_mut().find(|x| x.price == price) {
                    old.size = size;
                    old.previous_count = old.count.or(old.previous_count);
                    old.count = None;
                } else {
                    side.push(Level {
                        price,
                        size,
                        count: None,
                        previous_count: None,
                    });
                }
            }
        }
        next.sort();
        next.validate()?;
        next.time = time;
        next.received = received;
        next.state = "Synced".into();
        *self = next;
        Ok(())
    }
    pub fn json(&self, depth: usize) -> Value {
        let depth = depth.min(20);
        json!({"symbol":self.coin,"bids":self.bids.iter().take(depth).map(Level::json).collect::<Vec<_>>(),
        "asks":self.asks.iter().take(depth).map(Level::json).collect::<Vec<_>>(),
        "time":self.time,"receivedAt":self.received,"syncState":self.state,"source":self.source})
    }
}

#[derive(Clone, Debug)]
pub struct Bbo {
    pub bid: Option<Level>,
    pub ask: Option<Level>,
    pub time: i64,
    pub received: i64,
}
impl Bbo {
    pub fn parse(v: &Value, received: i64) -> Res<Self> {
        let a = v["bbo"].as_array().filter(|a| a.len() == 2).ok_or("BBO 数据无效")?;
        let level = |x: &Value| -> Res<Option<Level>> {
            if x.is_null() {
                return Ok(None);
            }
            Ok(Some(Level {
                price: req_dec(x, "px")?,
                size: req_dec(x, "sz")?,
                count: x["n"].as_u64().and_then(|n| u32::try_from(n).ok()),
                previous_count: None,
            }))
        };
        Ok(Self {
            bid: level(&a[0])?,
            ask: level(&a[1])?,
            time: int(v, "time")?,
            received,
        })
    }
}

/// Reference-counted subscriptions. Owners make repeated UI updates idempotent.
#[derive(Default)]
pub struct Subscriptions {
    pub entries: std::collections::BTreeMap<String, SubEntry>,
}
pub struct SubEntry {
    pub message: Value,
    pub owners: HashSet<String>,
    pub released_at: Option<i64>,
}
impl Subscriptions {
    pub fn key(message: &Value) -> String {
        format!("hyperliquid||{}", message)
    }
    pub fn set_owner(&mut self, owner: &str, wanted: Vec<Value>, t: i64, limit: usize) -> Res<()> {
        let keys: HashSet<String> = wanted.iter().map(Self::key).collect();
        let new = keys.iter().filter(|k| !self.entries.contains_key(*k)).count();
        let active = self.entries.values().filter(|e| !e.owners.is_empty()).count();
        if active + new > limit {
            // Allow replacement when the same owner releases subscriptions.
            let remaining = self
                .entries
                .values()
                .filter(|e| e.owners.iter().any(|o| o != owner))
                .count();
            if remaining + keys.len() > limit {
                return Err("WebSocket 订阅数量超过上限".into());
            }
        }
        for (k, e) in self.entries.iter_mut() {
            if !keys.contains(k) && e.owners.remove(owner) && e.owners.is_empty() {
                e.released_at = Some(t);
            }
        }
        for m in wanted {
            let k = Self::key(&m);
            let e = self.entries.entry(k).or_insert(SubEntry {
                message: m,
                owners: HashSet::new(),
                released_at: None,
            });
            e.owners.insert(owner.to_string());
            e.released_at = None;
        }
        Ok(())
    }
    pub fn expire(&mut self, t: i64, delay: i64) {
        self.entries.retain(|_, e| {
            if !e.owners.is_empty() {
                return true;
            }
            let delayed = matches!(e.message["type"].as_str(), Some("bbo"));
            delayed && e.released_at.is_some_and(|r| t - r < delay)
        });
    }
    pub fn has(&self, kind: &str, coin: &str, interval: Option<&str>) -> bool {
        self.entries.values().any(|e| {
            let m = &e.message;
            m["type"] == kind
                && (m["coin"] == coin || m["c"] == coin)
                && interval.is_none_or(|i| m["interval"] == i)
        })
    }
}
