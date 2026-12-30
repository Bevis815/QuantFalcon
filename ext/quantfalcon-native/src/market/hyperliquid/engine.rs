// SPDX-License-Identifier: GPL-3.0-only
use super::model::*;
use super::protocol::*;
use super::rest_client::*;
use super::storage::*;
use rust_decimal::Decimal;
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};

#[derive(Clone, Debug, Default)]
pub struct OiState {
    pub day: i64,
    pub first: Option<(i64, Decimal)>,
    pub previous: Option<(i64, Decimal)>,
    pub latest: Option<(i64, Decimal)>,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Job {
    Refresh,
    Cache(String, String),
    Candles {
        coin: String,
        interval: String,
        older: bool,
    },
    Trades(String),
    Book(String),
    Funding(String),
    Stats(String),
    DiscoverHip3,
    Hip3(String),
    Hip3Categories,
    DiscoverSpot,
    TokenDetails(String),
    Annotation(String),
    DexInfo(String),
}

#[derive(Default)]
pub struct Owner {
    pub seen: i64,
    pub detail: Option<(String, String)>,
    pub visible: Vec<String>,
    pub stats: bool,
    pub spot: bool,
}

pub struct State {
    pub markets: super::markets::Markets,
    pub instruments: Vec<Instrument>,
    pub index: HashMap<String, usize>,
    pub meta: Value,
    pub contexts: HashMap<String, Context>,
    pub dirty_contexts: HashSet<String>,
    pub trades: HashMap<String, Vec<Trade>>,
    pub trade_ids: HashMap<String, HashSet<(i64, u64)>>,
    pub trade_coverage: HashMap<String, i64>,
    pub books: HashMap<String, Arc<Book>>,
    pub bbo: HashMap<String, Bbo>,
    pub candles: HashMap<(String, String), Series>,
    pub loaded: HashSet<(String, String)>,
    pub fetched: HashMap<Job, i64>,
    pub funding: HashMap<String, BTreeMap<i64, Value>>,
    pub predicted: Value,
    pub oi: HashMap<String, OiState>,
    pub watchlist: Vec<String>,
    pub browse: Vec<String>,
    pub alerts: Vec<Value>,
    pub settings: HashMap<String, Value>,
    pub subs: Subscriptions,
    pub owners: HashMap<String, Owner>,
    pub connection: String,
    pub generation: u64,
    pub pac_synced: bool,
    pub last_message: i64,
    pub disconnected_at: Option<i64>,
    pub reconnects: u64,
    pub resubscribed: usize,
    pub force_reconnect: bool,
    pub reset_books: HashSet<String>,
    pub errors: BTreeMap<String, String>,
    pub pending: Vec<Write>,
    pub high: VecDeque<Job>,
    pub low: VecDeque<Job>,
    pub queued: HashSet<Job>,
    pub running: HashSet<Job>,
    pub acks: usize,
    pub book_seq: i64,
    pub last_oi: i64,
    pub initialized: bool,
}

impl State {
    pub fn new() -> Self {
        Self {
            markets: super::markets::Markets::default(),
            instruments: vec![],
            index: HashMap::new(),
            meta: Value::Null,
            contexts: HashMap::new(),
            dirty_contexts: HashSet::new(),
            trades: HashMap::new(),
            trade_ids: HashMap::new(),
            trade_coverage: HashMap::new(),
            books: HashMap::new(),
            bbo: HashMap::new(),
            candles: HashMap::new(),
            loaded: HashSet::new(),
            fetched: HashMap::new(),
            funding: HashMap::new(),
            predicted: Value::Null,
            oi: HashMap::new(),
            watchlist: vec![],
            browse: vec![],
            alerts: vec![],
            settings: HashMap::new(),
            subs: Subscriptions::default(),
            owners: HashMap::new(),
            connection: "disconnected".into(),
            generation: 0,
            pac_synced: false,
            last_message: 0,
            disconnected_at: None,
            reconnects: 0,
            resubscribed: 0,
            force_reconnect: false,
            reset_books: HashSet::new(),
            errors: BTreeMap::new(),
            pending: vec![],
            high: VecDeque::new(),
            low: VecDeque::new(),
            queued: HashSet::new(),
            running: HashSet::new(),
            acks: 0,
            book_seq: now() * 1000,
            last_oi: 0,
            initialized: false,
        }
    }

    pub fn event(
        &self,
        kind: &'static str,
        coin: Option<&str>,
        exchange_time: Option<i64>,
        source: &str,
        data: Value,
    ) {
        let quality = if self.connection == "connected" && self.pac_synced {
            "live"
        } else if source.starts_with("sqlite") {
            "cached"
        } else {
            "snapshot"
        };
        crate::market::events::publish(
            kind,
            coin.map(|c| self.market_key(c).json()),
            exchange_time,
            now(),
            source,
            quality,
            data,
        );
    }

    pub fn known(&self, coin: &str) -> Res<&Instrument> {
        self.index
            .get(coin)
            .and_then(|i| self.instruments.get(*i))
            .filter(|i| is_main(i))
            .or_else(|| self.markets.instruments.get(coin))
            .ok_or_else(|| format!("未知的 Hyperliquid 合约或交易对: {coin}"))
    }

    pub fn enqueue(&mut self, job: Job, high: bool) {
        if self.queued.contains(&job) || self.running.contains(&job) {
            return;
        }
        self.queued.insert(job.clone());
        if high {
            self.high.push_back(job);
        } else {
            self.low.push_back(job);
        }
    }

    pub fn enqueue_due(&mut self, job: Job, high: bool, ttl: i64) {
        let t = now();
        if self.fetched.get(&job).is_none_or(|last| t - *last >= ttl) {
            self.fetched.insert(job.clone(), t);
            self.enqueue(job, high);
        }
    }

    pub fn diagnostic(&mut self, scope: &str, message: impl Into<String>) {
        let message = message.into();
        if self.errors.get(scope) != Some(&message) {
            crate::log::write(crate::log::Level::Warn, "hyperliquid", format!("{scope}: {message}"));
        }
        self.errors.insert(scope.into(), message);
    }

    /// Install metadata and contexts. Returns true when the index mapping changed.
    pub fn install_market(&mut self, v: &Value, t: i64) -> Res<bool> {
        let a = v.as_array().filter(|a| a.len() == 2).ok_or("全市场响应结构无效")?;
        let instruments = parse_meta(&a[0], t)?;
        let ctx = a[1].as_array().ok_or("全市场响应缺少行情上下文")?;
        if instruments.len() != ctx.len() {
            let msg = format!(
                "universe 与 contexts 长度不一致: {} / {}",
                instruments.len(),
                ctx.len()
            );
            self.diagnostic("metadata", msg.clone());
            return Err(msg);
        }
        let mut contexts = HashMap::new();
        for (i, c) in instruments.iter().zip(ctx) {
            if is_main(i) {
                contexts.insert(
                    i.key.symbol.clone(),
                    Context::parse(c, t, "metaAndAssetCtxs", true)?,
                );
            }
        }
        let changed = !self.instruments.is_empty()
            && (self.instruments.len() != instruments.len()
                || self
                    .instruments
                    .iter()
                    .zip(&instruments)
                    .any(|(a, b)| a.key != b.key));
        let preserve_live = self.pac_synced && !changed;
        for i in instruments.iter().filter(|i| is_main(i)) {
            let old = self.index.get(&i.key.symbol).and_then(|n| self.instruments.get(*n));
            let kind = match old {
                None => Some("InstrumentDiscovered"),
                Some(o) if o.raw != i.raw || o.asset_index != i.asset_index => Some("InstrumentUpdated"),
                _ => None,
            };
            if let Some(kind) = kind {
                self.event(kind, Some(&i.key.symbol), None, "metaAndAssetCtxs", Value::Null);
            }
            self.pending.push(Write::Instrument(i.clone()));
        }
        self.index = instruments
            .iter()
            .enumerate()
            .map(|(n, i)| (i.key.symbol.clone(), n))
            .collect();
        let present: HashSet<String> = contexts.keys().cloned().collect();
        let extra = &self.markets.instruments;
        self.contexts
            .retain(|k, _| present.contains(k) || extra.contains_key(k));
        for (coin, c) in contexts {
            if !preserve_live || !self.contexts.contains_key(&coin) {
                self.contexts.insert(coin.clone(), c);
                self.dirty_contexts.insert(coin);
            } else if let Some(current) = self.contexts.get_mut(&coin) {
                let mut rest = serde_json::Map::new();
                for field in ["premium", "impactPxs"] {
                    rest.insert(field.into(), c.raw.get(field).cloned().unwrap_or(Value::Null));
                }
                let (received, source, snapshot) = (current.received, current.source.clone(), current.snapshot);
                current.merge(&Value::Object(rest), received, &source, snapshot)?;
                self.dirty_contexts.insert(coin);
            }
        }
        self.instruments = instruments;
        self.meta = a[0].clone();
        self.initialized = true;
        self.errors.remove("metadata");
        self.event(
            "AssetContextSnapshot",
            None,
            None,
            "metaAndAssetCtxs",
            json!({"count":self.contexts.len()}),
        );
        Ok(changed)
    }

    pub fn apply_pac(&mut self, data: &Value, t: i64) -> Res<()> {
        self.apply_hip3_pac(data, t);
        let decoded = decode(data)?;
        let pairs = decoded.as_array().ok_or("pac 数据不是数组")?;
        let mut main = None;
        for p in pairs {
            let a = p.as_array().filter(|a| a.len() == 2).ok_or("pac 市场项无效")?;
            if a[0].as_str() == Some("") {
                main = Some(a[1].as_array().ok_or("pac 主市场数据无效")?);
            }
        }
        let snapshot = !self.pac_synced;
        let Some(rows) = main else {
            return if snapshot {
                Err("pac 快照缺少主市场".into())
            } else {
                Ok(())
            };
        };
        if rows.len() != self.instruments.len() {
            self.pac_synced = false;
            self.force_reconnect = true;
            return Err(format!(
                "pac 与 universe 长度不一致: {} / {}",
                rows.len(),
                self.instruments.len()
            ));
        }
        let mut updates = Vec::new();
        for (i, row) in rows.iter().enumerate() {
            let ins = &self.instruments[i];
            if !is_main(ins) {
                continue;
            }
            let obj = row.as_object().ok_or("pac 合约数据不是对象")?;
            if obj.is_empty() && !snapshot {
                continue;
            }
            let coin = ins.key.symbol.clone();
            let c = if snapshot {
                let mut c = Context::parse(row, t, "pac", true)?;
                // These fields are supplied by REST and may be absent from the pac stream.
                if let Some(old) = self.contexts.get(&coin) {
                    let mut rest = serde_json::Map::new();
                    for field in ["premium", "impactPxs"] {
                        if !obj.contains_key(field) {
                            if let Some(v) = old.raw.get(field) {
                                rest.insert(field.into(), v.clone());
                            }
                        }
                    }
                    c.merge(&Value::Object(rest), t, "pac", true)?;
                }
                c
            } else {
                let mut c = self.contexts.get(&coin).cloned().unwrap_or_default();
                c.merge(row, t, "pac", false)?;
                c
            };
            updates.push((coin, c));
        }
        self.pac_synced = true;
        let count = updates.len();
        for (coin, c) in updates {
            let mark = c.get("markPx");
            self.contexts.insert(coin.clone(), c);
            self.dirty_contexts.insert(coin.clone());
            self.check_alerts(&coin, "mark", mark, t);
        }
        self.event(
            if snapshot {
                "AssetContextSnapshot"
            } else {
                "AssetContextUpdated"
            },
            None,
            None,
            "pac",
            json!({"count":count}),
        );
        self.errors.remove("pac");
        Ok(())
    }

    pub fn add_trades(&mut self, coin: &str, data: &Value, source: &str, persist: bool) -> Res<usize> {
        let market_key = self.known(coin)?.key.clone();
        let a = data.as_array().ok_or("逐笔成交响应不是数组")?;
        let mut parsed = Vec::with_capacity(a.len());
        for v in a {
            let mut tr = Trade::parse(v)?;
            if tr.key.symbol != coin {
                return Err("逐笔成交合约不匹配".into());
            }
            tr.key = market_key.clone();
            parsed.push(tr);
        }
        if market_key.market_type == "spot" {
            let t = now();
            for tr in &parsed {
                self.record_spot_trade(tr, t);
            }
        }
        if parsed.len() > 1 && parsed.first().unwrap().time > parsed.last().unwrap().time {
            parsed.reverse();
        }
        let ids = self.trade_ids.entry(coin.into()).or_default();
        let list = self.trades.entry(coin.into()).or_default();
        let mut added = Vec::new();
        for tr in parsed {
            if ids.insert(tr.id()) {
                let pos = list.partition_point(|x| x.time <= tr.time);
                list.insert(pos, tr.clone());
                added.push(tr);
            }
        }
        if list.len() > 3000 {
            let remove = list.len() - 3000;
            for old in list.drain(..remove) {
                ids.remove(&old.id());
            }
        }
        let count = added.len();
        if persist {
            for tr in &added {
                self.pending.push(Write::Trade(tr.clone()));
            }
            if count > 0 {
                let last = self.trades.get(coin).and_then(|l| l.last()).cloned();
                if let Some(last) = last {
                    self.event(
                        "TradeReceived",
                        Some(coin),
                        Some(last.time),
                        source,
                        json!({"count":count}),
                    );
                    if source == "ws:trades" {
                        // Only evaluate alerts against trades that are the newest received.
                        let newest = added.iter().max_by_key(|x| x.time);
                        if let Some(n) = newest {
                            if n.time == last.time {
                                self.check_alerts(coin, "last", Some(last.price), now());
                            }
                        }
                    }
                }
            }
        }
        Ok(count)
    }

    pub fn put_candle(&mut self, mut c: Candle, source: &str, persist: bool) {
        if let Some(i) = self.markets.instruments.get(&c.key.symbol) {
            c.key = i.key.clone();
        }
        let key = (c.key.symbol.clone(), c.interval.clone());
        let series = self.candles.entry(key).or_default();
        let previous = series.range(..c.open_time).next_back().map(|(t, p)| (*t, p.closed));
        merge_candle(series, c.clone(), source == "ws:candle");
        let stored = series.get(&c.open_time).cloned();
        if persist {
            if let Some((t, false)) = previous {
                if let Some(p) = series.get(&t) {
                    self.pending.push(Write::Candle(p.clone()));
                }
            }
            if let Some(c) = stored {
                self.pending.push(Write::Candle(c));
            }
        }
    }

    pub fn check_alerts(&mut self, coin: &str, basis: &str, price: Option<Decimal>, t: i64) {
        let Some(price) = price else { return };
        for a in &mut self.alerts {
            if a["status"] == "active" && a["symbol"] == coin && a["basis"] == basis {
                let Some(target) = get(a, "price") else { continue };
                let hit = match a["compare"].as_str() {
                    Some(">=") => price >= target,
                    Some("<=") => price <= target,
                    _ => false,
                };
                if hit {
                    a["status"] = json!("triggered");
                    a["triggeredPrice"] = ds(Some(price));
                    a["triggeredAt"] = json!(t);
                    a["pendingSave"] = json!(true);
                }
            }
        }
    }

    pub fn disconnected(&mut self, t: i64, reason: &str) {
        if self.disconnected_at.is_none() {
            self.disconnected_at = Some(t);
        }
        self.connection = "reconnecting".into();
        self.pac_synced = false;
        self.bbo.clear();
        self.trade_coverage.clear();
        self.reset_market_streams();
        for b in self.books.values_mut() {
            let mut next = (**b).clone();
            next.state = "OutOfSync".into();
            *b = Arc::new(next);
        }
        self.diagnostic("connection", reason);
        self.event(
            "ConnectionStateChanged",
            None,
            None,
            "websocket",
            json!({"state":"reconnecting","reason":reason,"since":t}),
        );
    }

    pub fn handle_ws(&mut self, msg: &Value, t: i64, record_book: bool) -> Res<()> {
        self.last_message = t;
        let channel = msg["channel"].as_str().unwrap_or("");
        let d = &msg["data"];
        match channel {
            "subscriptionResponse" => {
                self.acks += 1;
            }
            "pong" => {}
            "pac" => {
                if let Err(e) = self.apply_pac(d, t) {
                    self.diagnostic("pac", e.clone());
                    return Err(e);
                }
            }
            "sac" => {
                if let Err(e) = self.apply_sac(d, t) {
                    self.diagnostic("sac", e.clone());
                    return Err(e);
                }
            }
            "activeAssetCtx" | "activeSpotAssetCtx" => {
                let coin = text(d, "coin")?;
                if self.known(coin).is_ok() {
                    // Main perps and HIP-3/spot share this stream. normalize is a no-op for main perps.
                    let v = super::markets::normalize(&d["ctx"], self.is_spot(coin))?;
                    let mut c = self.contexts.get(coin).cloned().unwrap_or_default();
                    c.merge(&v, t, channel, false)?;
                    let mark = c.get("markPx");
                    self.contexts.insert(coin.into(), c);
                    self.dirty_contexts.insert(coin.into());
                    self.check_alerts(coin, "mark", mark, t);
                }
            }
            "l2Book" => {
                let coin = text(d, "coin")?;
                if self.markets.instruments.contains_key(coin) && self.subs.has("l2Book", coin, None) {
                    let mut b = Book::snapshot(d, t, "ws:l2Book")?;
                    b.bids.truncate(20);
                    b.asks.truncate(20);
                    let incremental = self.books.get(coin).is_some_and(|old| {
                        old.source == "ws:l2" && matches!(old.state.as_str(), "Snapshot" | "Synced")
                    });
                    if !incremental {
                        b.state = "RestSnapshot".into();
                        self.books.insert(coin.into(), Arc::new(b));
                    }
                }
            }
            "bbo" => {
                let coin = text(d, "coin")?;
                if self.subs.has("bbo", coin, None) && self.known(coin).is_ok() {
                    let b = Bbo::parse(d, t)?;
                    if self.bbo.get(coin).is_none_or(|old| b.time >= old.time) {
                        let time = b.time;
                        self.bbo.insert(coin.into(), b);
                        self.event("BboUpdated", Some(coin), Some(time), "ws:bbo", Value::Null);
                    }
                }
            }
            "trades" => {
                let a = d.as_array().ok_or("逐笔成交消息不是数组")?;
                let mut groups: BTreeMap<String, Vec<Value>> = BTreeMap::new();
                for tr in a {
                    groups
                        .entry(text(tr, "coin")?.into())
                        .or_default()
                        .push(tr.clone());
                }
                for (coin, list) in groups {
                    if self.subs.has("trades", &coin, None) && self.known(&coin).is_ok() {
                        self.add_trades(&coin, &Value::Array(list), "ws:trades", true)?;
                        if self.is_spot(&coin) {
                            let v = self
                                .markets
                                .volumes
                                .entry(coin.clone())
                                .or_insert_with(super::spot::SpotVolume::new);
                            v.coverage_start.get_or_insert(t);
                        }
                        self.trade_coverage.entry(coin).or_insert(t);
                    }
                }
            }
            "candle" => {
                let list: Vec<&Value> = if let Some(a) = d.as_array() {
                    a.iter().collect()
                } else {
                    vec![d]
                };
                for v in list {
                    let c = Candle::parse(v, t)?;
                    if self.subs.has("candle", &c.key.symbol, Some(&c.interval))
                        && self.known(&c.key.symbol).is_ok()
                    {
                        let coin = c.key.symbol.clone();
                        let time = c.open_time;
                        let interval = c.interval.clone();
                        self.put_candle(c, "ws:candle", true);
                        self.event(
                            "CandleUpdated",
                            Some(&coin),
                            Some(time),
                            "ws:candle",
                            json!({"interval":interval}),
                        );
                    }
                }
            }
            "l2" => {
                let decoded;
                let inner = if let Some(s) = d.get("s") {
                    s
                } else if let Some(u) = d.get("u") {
                    u
                } else if let Some(c) = d.get("c") {
                    match decode(c) {
                        Ok(v) => {
                            decoded = v;
                            &decoded
                        }
                        Err(e) => {
                            // The compressed message cannot identify its coin; resynchronize every active book.
                            let coins: Vec<String> = self.books.keys().cloned().collect();
                            for coin in coins {
                                self.book_failed(&coin, &e);
                            }
                            return Err(e);
                        }
                    }
                } else {
                    return Err("未知的 l2 消息".into());
                };
                let snapshot = d.get("s").is_some();
                let coin = text(inner, if snapshot { "coin" } else { "c" })?.to_string();
                if !self.subs.has("l2", &coin, None) || self.known(&coin).is_err() {
                    return Ok(());
                }
                let mut book = self
                    .books
                    .get(&coin)
                    .map(|b| (**b).clone())
                    .unwrap_or_else(|| Book::empty(&coin));
                match book.apply(d, t) {
                    Ok(()) => {
                        if self.markets.instruments.contains_key(&coin) {
                            book.bids.truncate(20);
                            book.asks.truncate(20);
                        }
                        let time = book.time;
                        self.books.insert(coin.clone(), Arc::new(book));
                        self.errors.remove(&format!("book:{coin}"));
                        if record_book {
                            self.book_seq += 1;
                            self.pending.push(Write::BookEvent {
                                key: self.market_key(&coin),
                                time,
                                seq: self.book_seq,
                                data: d.clone(),
                            });
                        }
                        self.event(
                            if snapshot {
                                "OrderBookSnapshot"
                            } else {
                                "OrderBookUpdated"
                            },
                            Some(&coin),
                            Some(time),
                            "ws:l2",
                            Value::Null,
                        );
                    }
                    Err(e) => self.book_failed(&coin, &e),
                }
            }
            "error" => {
                self.diagnostic("websocket", d.to_string());
            }
            _ => {}
        }
        Ok(())
    }

    pub fn book_failed(&mut self, coin: &str, e: &str) {
        let mut b = self
            .books
            .get(coin)
            .map(|b| (**b).clone())
            .unwrap_or_else(|| Book::empty(coin));
        b.state = "OutOfSync".into();
        self.books.insert(coin.into(), Arc::new(b));
        self.reset_books.insert(coin.into());
        self.diagnostic(&format!("book:{coin}"), e);
        self.event(
            "OrderBookOutOfSync",
            Some(coin),
            None,
            "ws:l2",
            json!({"error":e}),
        );
        self.enqueue(Job::Book(coin.into()), true);
    }

    pub fn sample_oi(&mut self, t: i64, interval: i64) {
        if !self.pac_synced || self.connection != "connected" {
            return;
        }
        let day = t.div_euclid(DAY) * DAY;
        let coins: Vec<String> = self
            .instruments
            .iter()
            .filter(|i| is_main(i) && i.is_delisted != Some(true))
            .map(|i| i.key.symbol.clone())
            .collect();
        let mut coins = coins;
        coins.extend(
            self.markets
                .instruments
                .values()
                .filter(|i| {
                    i.key.market_type == "hip3"
                        && i.is_delisted != Some(true)
                        && self
                            .markets
                            .dexes
                            .get(&i.key.dex)
                            .is_some_and(|d| d.active && d.synced)
                })
                .map(|i| i.key.symbol.clone()),
        );
        for coin in coins {
            let Some(c) = self.contexts.get(&coin) else { continue };
            if c.source == "sqlite" {
                continue;
            }
            let Some(oi) = c.get("openInterest") else { continue };
            self.pending.push(Write::Oi {
                key: self.market_key(&coin),
                time: t,
                oi: oi.to_string(),
                mark: c.get("markPx").map(|x| x.to_string()),
            });
            let state = self.oi.entry(coin).or_default();
            if state.day != day {
                state.day = day;
                state.first = Some((t, oi));
            } else if state.first.is_none() {
                state.first = Some((t, oi));
            }
            state.previous = state.latest;
            state.latest = Some((t, oi));
        }
        self.last_oi = t;
        let _ = interval;
    }

    pub fn rebuild_subscriptions(&mut self, limit: usize) -> Res<()> {
        // Build the complete desired set first so one owner's change cannot exceed the limit midway.
        let mut wanted: BTreeMap<String, (String, Value)> = BTreeMap::new();
        wanted.insert(
            "pac".into(),
            ("resident".into(), json!({"type":"pac"})),
        );
        let mut per_owner: BTreeMap<String, Vec<Value>> = BTreeMap::new();
        per_owner
            .entry("resident".into())
            .or_default()
            .push(json!({"type":"pac"}));
        for (owner, o) in &self.owners {
            let mut list = Vec::new();
            let mut needs_spot = o.spot;
            if let Some((coin, _)) = &o.detail {
                needs_spot |= self.is_spot(coin);
            }
            needs_spot |= o.visible.iter().any(|c| self.is_spot(c));
            if let Some((coin, interval)) = &o.detail {
                list.push(json!({"type":"l2","c":coin}));
                list.push(json!({"type":"trades","coin":coin}));
                if self.markets.instruments.contains_key(coin) {
                    list.push(json!({"type":"bbo","coin":coin}));
                }
                if !self.is_spot(coin) {
                    list.push(json!({"type":"activeAssetCtx","coin":coin}));
                }
                let wire = wire_interval(interval);
                list.push(json!({"type":"candle","coin":coin,"interval":wire}));
                if wire != "1d" {
                    list.push(json!({"type":"candle","coin":coin,"interval":"1d"}));
                }
            } else {
                for coin in &o.visible {
                    list.push(json!({"type":"bbo","coin":coin}));
                }
                // A limited set of visible HIP-3 and spot rows receives actual trades.
                for coin in o
                    .visible
                    .iter()
                    .filter(|c| self.markets.instruments.contains_key(*c))
                    .take(30)
                {
                    list.push(json!({"type":"trades","coin":coin}));
                }
            }
            if needs_spot {
                list.push(json!({"type":"sac"}));
            }
            per_owner.insert(owner.clone(), list);
        }
        // Alerts based on actual trades need a trade stream even when the detail page is closed.
        let alert_trades: Vec<Value> = self
            .alerts
            .iter()
            .filter(|a| a["status"] == "active" && a["basis"] == "last")
            .filter_map(|a| a["symbol"].as_str())
            .map(|coin| json!({"type":"trades","coin":coin}))
            .collect();
        per_owner.insert("alerts".into(), alert_trades);
        let spot_alerts = self.alerts.iter().any(|a| {
            a["status"] == "active"
                && a["basis"] == "mark"
                && a["symbol"].as_str().is_some_and(|c| self.is_spot(c))
        });
        if spot_alerts {
            per_owner
                .entry("alerts".into())
                .or_default()
                .push(json!({"type":"sac"}));
        }

        let count = |per_owner: &BTreeMap<String, Vec<Value>>| {
            let mut unique = HashSet::new();
            for list in per_owner.values() {
                for m in list {
                    unique.insert(Subscriptions::key(m));
                }
            }
            unique.len()
        };
        if count(&per_owner) > limit {
            // Preserve existing behavior when the limit is reached by dropping optional list trade streams.
            for (owner, o) in &self.owners {
                if o.detail.is_none() {
                    if let Some(list) = per_owner.get_mut(owner) {
                        list.retain(|m| {
                            !(m["type"] == "trades"
                                && m["coin"]
                                    .as_str()
                                    .is_some_and(|c| self.markets.instruments.contains_key(c)))
                        });
                    }
                }
            }
        }
        if count(&per_owner) > limit {
            return Err("WebSocket 订阅数量超过上限".into());
        }
        let t = now();
        let mut owners: HashSet<String> = per_owner.keys().cloned().collect();
        for e in self.subs.entries.values() {
            owners.extend(e.owners.iter().cloned());
        }
        // Release removed owners before adding new subscriptions.
        for owner in &owners {
            if !per_owner.contains_key(owner) {
                self.subs.set_owner(owner, vec![], t, usize::MAX)?;
            }
        }
        for (owner, list) in per_owner {
            self.subs.set_owner(&owner, list, t, usize::MAX)?;
        }
        Ok(())
    }
}

pub struct Engine {
    pub state: Mutex<State>,
    pub db: Mutex<Db>,
    pub api: Arc<dyn Transport>,
    pub rest: Option<Arc<RestClient>>,
    pub cfg: Config,
    pub wake: Condvar,
}

impl Engine {
    pub fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }
    pub fn db(&self) -> MutexGuard<'_, Db> {
        self.db.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn restore(&self) -> Res<()> {
        let db = self.db();
        let instruments = db.instruments()?;
        let contexts = db.contexts()?;
        let watch = db.list("hl_watchlist")?;
        let browse = db.list("hl_browse_history")?;
        let alerts = db.alerts()?;
        let mut settings = HashMap::new();
        for k in [
            "columns",
            "columnsHip3",
            "columnsSpot",
            "columnsWatch",
            "displayNames",
            "showDelisted",
            "meta",
        ] {
            if let Some(v) = db.setting(k)? {
                settings.insert(k.to_string(), v);
            }
        }
        let t = now();
        let day = t.div_euclid(DAY) * DAY;
        let meta = settings
            .get("meta")
            .cloned()
            .unwrap_or_else(|| json!({"universe":instruments}));
        let parsed = parse_meta(&meta, t).unwrap_or_default();
        let mut oi = HashMap::new();
        for i in &parsed {
            let (first, last) = db.oi_bounds(&i.key.symbol, day)?;
            let pair = |v: Value| Some((v["time"].as_i64()?, get(&v, "openInterest")?));
            oi.insert(
                i.key.symbol.clone(),
                OiState {
                    day,
                    first: first.and_then(pair),
                    previous: None,
                    latest: last.and_then(pair),
                },
            );
        }
        let mut markets = super::markets::Markets::default();
        let mut extra_contexts = Vec::new();
        let market_error = match db.restore_markets(&mut markets) {
            Ok(c) => {
                extra_contexts = c;
                None
            }
            Err(e) => Some(e),
        };
        drop(db);
        let mut s = self.lock();
        s.markets = markets;
        if let Some(e) = market_error {
            s.diagnostic("storage:markets", e);
        }
        s.index = parsed
            .iter()
            .enumerate()
            .map(|(n, i)| (i.key.symbol.clone(), n))
            .collect();
        s.instruments = parsed;
        s.meta = meta;
        s.contexts = contexts.into_iter().collect();
        for (coin, c) in extra_contexts {
            s.contexts.entry(coin).or_insert(c);
        }
        s.watchlist = watch;
        s.browse = browse;
        s.alerts = alerts;
        s.settings = settings;
        s.oi = oi;
        Ok(())
    }

    pub fn flush(&self) -> Res<()> {
        let mut db = self.db();
        let (mut batch, alerts) = {
            let mut s = self.lock();
            let mut batch = std::mem::take(&mut s.pending);
            let dirty: Vec<String> = s.dirty_contexts.drain().collect();
            for coin in dirty {
                if let Some(c) = s.contexts.get(&coin) {
                    batch.push(Write::Context(s.market_key(&coin), c.clone()));
                }
            }
            let alerts: Vec<Value> = s
                .alerts
                .iter()
                .filter(|a| a["pendingSave"] == true)
                .cloned()
                .collect();
            (batch, alerts)
        };
        // Coalesce repeated candle updates within one transaction, preserving order.
        let mut seen = HashSet::new();
        let mut keep = vec![true; batch.len()];
        for (i, w) in batch.iter().enumerate().rev() {
            if let Write::Candle(c) = w {
                let k = (c.key.symbol.clone(), c.interval.clone(), c.open_time);
                if !seen.insert(k) {
                    keep[i] = false;
                }
            }
        }
        let original = batch.clone();
        let mut i = 0;
        batch.retain(|_| {
            let k = keep[i];
            i += 1;
            k
        });
        let mut result = db.write(&batch);
        if result.is_ok() {
            for a in &alerts {
                if let (Some(id), Some(p), Some(t)) = (
                    a["id"].as_i64(),
                    a["triggeredPrice"].as_str(),
                    a["triggeredAt"].as_i64(),
                ) {
                    if let Err(e) = db.trigger_alert(id, p, t) {
                        result = Err(e);
                        break;
                    }
                }
            }
        }
        drop(db);
        let mut s = self.lock();
        match &result {
            Ok(()) => {
                s.errors.remove("storage");
                for a in &mut s.alerts {
                    if alerts.iter().any(|x| {
                        x["id"] == a["id"] && x["triggeredAt"] == a["triggeredAt"]
                    }) {
                        if let Some(o) = a.as_object_mut() {
                            o.remove("pendingSave");
                        }
                    }
                }
            }
            Err(e) => {
                let newer = std::mem::take(&mut s.pending);
                s.pending = original;
                s.pending.extend(newer);
                s.diagnostic("storage", e.clone());
            }
        }
        result
    }

    pub fn load_cache(&self, coin: &str, interval: &str) -> Res<()> {
        let wire = wire_interval(interval);
        let load_volume = {
            let s = self.lock();
            s.is_spot(coin) && !s.markets.volume_loaded.contains(coin)
        };
        if load_volume {
            let t = now();
            let history = self.db().spot_trades_since(coin, t - DAY)?;
            let mut s = self.lock();
            for tr in &history {
                s.record_spot_trade(tr, t);
            }
            s.markets.volume_loaded.insert(coin.into());
        }
        let (candles, trades, funding) = {
            let db = self.db();
            (
                db.candles(coin, wire, i64::MAX, 5000)?,
                db.trades(coin, 500)?,
                db.funding(coin, 0, i64::MAX)?,
            )
        };
        let mut s = self.lock();
        let key = (coin.to_string(), wire.to_string());
        let live = s.candles.remove(&key).unwrap_or_default();
        let mut merged = candles;
        for (_, c) in live {
            merge_candle(&mut merged, c, true);
        }
        s.candles.insert(key.clone(), merged);
        s.loaded.insert(key);
        let raw = Value::Array(trades.iter().rev().map(|t| t.raw.clone()).collect());
        if s.known(coin).is_ok() {
            // Cached trades are older; merge them without replacing newer live trades.
            let live = s.trades.remove(coin).unwrap_or_default();
            s.trade_ids.remove(coin);
            s.add_trades(coin, &raw, "sqlite", false)?;
            let live_raw = Value::Array(live.iter().map(|t| t.raw.clone()).collect());
            s.add_trades(coin, &live_raw, "sqlite", false)?;
        }
        let f = s.funding.entry(coin.into()).or_default();
        for item in funding {
            if let Some(t) = item["time"].as_i64() {
                f.entry(t).or_insert(item);
            }
        }
        Ok(())
    }

    pub fn refresh_market(&self) -> Res<bool> {
        let v = self.api.info(market_request())?;
        let mut s = self.lock();
        let changed = s.install_market(&v, now())?;
        let meta = s.meta.clone();
        s.errors.remove("refresh");
        drop(s);
        self.db().set_setting("meta", &meta)?;
        Ok(changed)
    }

    pub fn run_job(&self, job: &Job) -> Res<()> {
        match job {
            Job::Refresh => {
                if self.refresh_market()? {
                    self.lock().force_reconnect = true;
                }
            }
            Job::DiscoverHip3
            | Job::Hip3(_)
            | Job::Hip3Categories
            | Job::DiscoverSpot
            | Job::TokenDetails(_)
            | Job::Annotation(_)
            | Job::DexInfo(_) => self.run_market_job(job)?,
            Job::Cache(coin, interval) => self.load_cache(coin, interval)?,
            Job::Candles {
                coin,
                interval,
                older,
            } => {
                let wire = wire_interval(interval).to_string();
                let step = interval_ms(&wire).ok_or("不支持的周期")?;
                let key = (coin.clone(), wire.clone());
                if !self.lock().loaded.contains(&key) {
                    self.load_cache(coin, &wire)?;
                }
                let t = now();
                let (start, end) = {
                    let s = self.lock();
                    let series = s.candles.get(&key);
                    if *older {
                        let first = series
                            .and_then(|x| x.keys().next().copied())
                            .unwrap_or(t);
                        (first - step * 300, first - 1)
                    } else if wire == "1m" && interval == "timeshare" {
                        (t.div_euclid(DAY) * DAY, t)
                    } else if interval == "1M" {
                        let month = period_start("1M", t - 365 * 2 * DAY).unwrap_or(t - 730 * DAY);
                        (month, t)
                    } else {
                        let count = if wire == "1h" && interval == "3h" { 450 } else { 300 };
                        (t - step * count, t)
                    }
                };
                let candles = fetch_candles(self.api.as_ref(), coin, &wire, start.max(0), end)?;
                let mut s = self.lock();
                let count = candles.len();
                for c in candles {
                    s.put_candle(c, "candleSnapshot", true);
                }
                if *older {
                    // Load any additional older candles already stored locally.
                    drop(s);
                    let older_local = self.db().candles(coin, &wire, start.max(0), 300)?;
                    s = self.lock();
                    for (_, c) in older_local {
                        s.candles
                            .entry(key.clone())
                            .or_default()
                            .entry(c.open_time)
                            .or_insert(c);
                    }
                }
                s.event(
                    "CandleSnapshotLoaded",
                    Some(coin),
                    None,
                    "candleSnapshot",
                    json!({"interval":wire,"count":count}),
                );
            }
            Job::Trades(coin) => {
                let v = self.api.info(json!({"type":"recentTrades","coin":coin}))?;
                self.lock().add_trades(coin, &v, "recentTrades", true)?;
            }
            Job::Book(coin) => {
                let v = self.api.info(json!({"type":"l2Book","coin":coin}))?;
                let b = Book::snapshot(&v, now(), "l2Book")?;
                if b.coin != *coin {
                    return Err("盘口响应合约不匹配".into());
                }
                let mut s = self.lock();
                let ws_ready = s.books.get(coin).is_some_and(|old| {
                    old.source == "ws:l2" && old.state != "OutOfSync"
                });
                if !ws_ready && s.subs.has("l2", coin, None) {
                    let mut b = b;
                    // REST data is display-only until the WebSocket sends a fresh snapshot.
                    b.state = "RestSnapshot".into();
                    s.books.insert(coin.clone(), Arc::new(b));
                }
            }
            Job::Funding(coin) => {
                if self.lock().is_spot(coin) {
                    return Ok(());
                }
                let t = now();
                let rows = fetch_funding(self.api.as_ref(), coin, t - 7 * DAY, t)?;
                {
                    let mut s = self.lock();
                    let f = s.funding.entry(coin.clone()).or_default();
                    let mut writes = Vec::new();
                    for r in rows {
                        if let Some(time) = r["time"].as_i64() {
                            f.insert(time, r.clone());
                            writes.push(Write::Funding(r));
                        }
                    }
                    s.pending.extend(writes);
                    s.event("FundingHistoryLoaded", Some(coin), None, "fundingHistory", Value::Null);
                }
                let need_prediction = {
                    let mut s = self.lock();
                    if s.markets.instruments.contains_key(coin) {
                        return Ok(());
                    }
                    let job = Job::Refresh;
                    let _ = job;
                    let last = s
                        .settings
                        .get("predictedAt")
                        .and_then(Value::as_i64)
                        .unwrap_or(0);
                    t - last > 60_000 || s.predicted.is_null()
                };
                if need_prediction {
                    match self.api.info(json!({"type":"predictedFundings"})) {
                        Ok(v) => {
                            let mut s = self.lock();
                            s.predicted = v;
                            s.settings.insert("predictedAt".into(), json!(t));
                            s.errors.remove("predictedFundings");
                        }
                        Err(e) => self.lock().diagnostic("predictedFundings", e),
                    }
                }
            }
            Job::Stats(coin) => {
                let t = now();
                let day = t.div_euclid(DAY) * DAY;
                let week = period_start("1w", t).unwrap_or(day);
                let month = period_start("1M", t).unwrap_or(day);
                let start = (week.min(month) - DAY).min(day - 40 * DAY);
                let key = (coin.clone(), "1d".to_string());
                if !self.lock().loaded.contains(&key) {
                    self.load_cache(coin, "1d")?;
                }
                let candles = fetch_candles(self.api.as_ref(), coin, "1d", start, t)?;
                let mut s = self.lock();
                for c in candles {
                    s.put_candle(c, "candleSnapshot", true);
                }
            }
        }
        Ok(())
    }

    pub fn schedule(&self, job: Job, high: bool) {
        self.lock().enqueue(job, high);
        self.wake.notify_all();
    }
}

pub fn wire_interval(interval: &str) -> &str {
    match interval {
        "3h" => "1h",
        "10m" => "5m",
        "1M" => "1d",
        "timeshare" => "1m",
        other => other,
    }
}
