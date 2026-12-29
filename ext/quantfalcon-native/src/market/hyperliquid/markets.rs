// SPDX-License-Identifier: GPL-3.0-only
//! HIP-3 and spot adapters sharing the existing Hyperliquid engine, subscriptions and storage.
use super::engine::*;
use super::hip3::{self, Hip3Dex};
use super::model::*;
use super::protocol::decode;
use super::rest_client::Transport;
use super::spot::{self, SpotToken, SpotVolume};
use super::storage::Write;
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap, HashSet};

pub const METADATA_TTL: i64 = 600_000;
const PERP_ONLY: [&str; 5] = ["funding", "premium", "openInterest", "oraclePx", "impactPxs"];

#[derive(Default)]
pub struct Markets {
    pub dexes: BTreeMap<String, Hip3Dex>,
    pub dex_order: Vec<String>,
    pub instruments: BTreeMap<String, Instrument>,
    pub tokens: BTreeMap<u32, SpotToken>,
    pub categories: HashMap<String, Value>,
    pub annotations: HashMap<String, Value>,
    pub details: HashMap<String, Value>,
    pub hip3_enabled: bool,
    pub spot_enabled: bool,
    pub hip3_loaded: bool,
    pub spot_loaded: bool,
    pub sac_synced: bool,
    pub sac_unknown: BTreeMap<String, Context>,
    pub volumes: HashMap<String, SpotVolume>,
    pub volume_loaded: HashSet<String>,
}

/// Preserve missing, null and zero values. Empty numeric strings are unavailable values.
pub fn normalize(v: &Value, is_spot: bool) -> Res<Value> {
    let obj = v.as_object().ok_or("行情上下文不是对象")?;
    let mut out = obj.clone();
    for k in CTX_FIELDS {
        if out.get(k).and_then(Value::as_str) == Some("") {
            out.insert(k.into(), Value::Null);
        }
    }
    if is_spot {
        for k in PERP_ONLY {
            out.remove(k);
        }
    }
    Ok(Value::Object(out))
}

pub fn is_extra(i: &Instrument) -> bool {
    i.key.market_type != "perp"
}

impl State {
    pub fn market_key(&self, coin: &str) -> MarketKey {
        if let Some(i) = self.markets.instruments.get(coin) {
            return i.key.clone();
        }
        if self
            .index
            .get(coin)
            .and_then(|n| self.instruments.get(*n))
            .is_some_and(is_main)
        {
            return MarketKey::main(coin);
        }
        MarketKey::infer(coin)
    }

    pub fn is_spot(&self, coin: &str) -> bool {
        self.markets
            .instruments
            .get(coin)
            .is_some_and(|i| i.key.market_type == "spot")
    }

    pub fn enable_market(&mut self, market: &str) {
        match market {
            "hip3" => {
                self.markets.hip3_enabled = true;
                self.enqueue_due(Job::DiscoverHip3, true, METADATA_TTL);
                self.enqueue_due(Job::Hip3Categories, false, METADATA_TTL);
            }
            "spot" => {
                self.markets.spot_enabled = true;
                self.enqueue_due(Job::DiscoverSpot, true, METADATA_TTL);
            }
            _ => {}
        }
    }

    pub fn enable_saved_markets(&mut self) {
        let coins: Vec<String> = self
            .watchlist
            .iter()
            .chain(self.browse.iter())
            .cloned()
            .chain(
                self.alerts
                    .iter()
                    .filter(|a| a["status"] == "active")
                    .filter_map(|a| a["symbol"].as_str().map(str::to_owned)),
            )
            .collect();
        let mut kinds = HashSet::new();
        for c in coins {
            kinds.insert(self.market_key(&c).market_type);
        }
        for k in kinds {
            self.enable_market(&k);
        }
    }

    fn collides(&self, key: &MarketKey) -> bool {
        if self
            .index
            .get(&key.symbol)
            .and_then(|n| self.instruments.get(*n))
            .is_some_and(is_main)
        {
            return true;
        }
        self.markets
            .instruments
            .get(&key.symbol)
            .is_some_and(|old| old.key != *key)
    }

    pub fn install_dexes(&mut self, v: &Value) -> Res<Vec<String>> {
        let dexes = hip3::parse_dexes(v)?;
        let names: Vec<String> = dexes.iter().map(|d| d.dex.clone()).collect();
        for (name, old) in self.markets.dexes.iter_mut() {
            if !names.contains(name) {
                old.active = false;
                old.synced = false;
                old.status = "removed".into();
            }
        }
        let removed: Vec<String> = self
            .markets
            .instruments
            .values()
            .filter(|i| i.key.market_type == "hip3" && !names.contains(&i.key.dex))
            .map(|i| i.key.symbol.clone())
            .collect();
        for coin in removed {
            if let Some(i) = self.markets.instruments.get_mut(&coin) {
                i.is_delisted = Some(true);
                self.pending.push(Write::Instrument(i.clone()));
            }
        }
        for mut d in dexes {
            if let Some(old) = self.markets.dexes.remove(&d.dex) {
                d.meta = old.meta;
                d.universe = old.universe;
                d.synced = old.synced;
                d.status = old.status;
            }
            self.pending.push(Write::Dex(d.clone()));
            self.markets.dexes.insert(d.dex.clone(), d);
        }
        for d in self.markets.dexes.values().filter(|d| !d.active) {
            self.pending.push(Write::Dex(d.clone()));
        }
        self.markets.dex_order = names.clone();
        self.markets.hip3_loaded = true;
        self.errors.remove("hip3");
        Ok(names)
    }

    pub fn install_hip3(&mut self, dex: &str, v: &Value, t: i64) -> Res<()> {
        let result = hip3::parse_market(dex, v, t).and_then(|(meta, instruments, contexts)| {
            for i in &instruments {
                if self.collides(&i.key) {
                    return Err(format!("HIP-3 合约标识与其他市场冲突: {}", i.key.symbol));
                }
            }
            Ok((meta, instruments, contexts))
        });
        let (meta, instruments, mut contexts) = match result {
            Ok(x) => x,
            Err(e) => {
                self.diagnostic(&format!("hip3:{dex}"), e.clone());
                return Err(e);
            }
        };
        let Some(previous) = self.markets.dexes.get(dex) else {
            return Err(format!("未知的 HIP-3 DEX: {dex}"));
        };
        let universe: Vec<String> = instruments.iter().map(|i| i.key.symbol.clone()).collect();
        let changed = previous.universe != universe;
        let preserve = previous.synced && !changed;
        let present: HashSet<String> = universe.iter().cloned().collect();

        let removed: Vec<String> = self
            .markets
            .instruments
            .values()
            .filter(|i| {
                i.key.market_type == "hip3"
                    && i.key.dex == dex
                    && !present.contains(&i.key.symbol)
            })
            .map(|i| i.key.symbol.clone())
            .collect();
        for coin in removed {
            if let Some(i) = self.markets.instruments.get_mut(&coin) {
                i.is_delisted = Some(true);
                self.pending.push(Write::Instrument(i.clone()));
            }
        }

        for i in instruments {
            let coin = i.key.symbol.clone();
            let discovered = !self.markets.instruments.contains_key(&coin);
            self.pending.push(Write::Instrument(i.clone()));
            self.markets.instruments.insert(coin.clone(), i);
            if discovered {
                self.event("InstrumentDiscovered", Some(&coin), None, "metaAndAssetCtxs", Value::Null);
            }
            if let Some(c) = contexts.remove(&coin) {
                if preserve && self.contexts.contains_key(&coin) {
                    if let Some(current) = self.contexts.get_mut(&coin) {
                        let mut rest = serde_json::Map::new();
                        for field in ["premium", "impactPxs"] {
                            if let Some(value) = c.raw.get(field) {
                                rest.insert(field.into(), value.clone());
                            }
                        }
                        let (received, source, snapshot) =
                            (current.received, current.source.clone(), current.snapshot);
                        current.merge(&Value::Object(rest), received, &source, snapshot)?;
                    }
                } else {
                    self.contexts.insert(coin.clone(), c);
                }
                self.dirty_contexts.insert(coin);
            }
        }
        if let Some(d) = self.markets.dexes.get_mut(dex) {
            d.meta = meta;
            d.universe = universe;
            d.status = if d.universe.is_empty() {
                "empty".into()
            } else {
                "ready".into()
            };
            if changed {
                d.synced = false;
            }
            self.pending.push(Write::Dex(d.clone()));
        }
        self.errors.remove(&format!("hip3:{dex}"));
        Ok(())
    }

    pub fn install_spot(&mut self, v: &Value, t: i64) -> Res<()> {
        let market = match spot::parse_market(v, t) {
            Ok(m) => m,
            Err(e) => {
                self.diagnostic("spot", e.clone());
                return Err(e);
            }
        };
        let mut warnings = market.warnings;
        let mut present = HashSet::new();
        let mut contexts = market.contexts;
        for i in &market.instruments {
            if self.collides(&i.key) {
                warnings.push(format!("现货交易对标识与其他市场冲突: {}", i.key.symbol));
                continue;
            }
            present.insert(i.key.symbol.clone());
        }
        let removed: Vec<String> = self
            .markets
            .instruments
            .values()
            .filter(|i| i.key.market_type == "spot" && !present.contains(&i.key.symbol))
            .map(|i| i.key.symbol.clone())
            .collect();
        for coin in removed {
            if let Some(i) = self.markets.instruments.get_mut(&coin) {
                i.is_delisted = Some(true);
                self.pending.push(Write::Instrument(i.clone()));
            }
        }
        for i in market.instruments {
            let coin = i.key.symbol.clone();
            if !present.contains(&coin) {
                continue;
            }
            let discovered = !self.markets.instruments.contains_key(&coin);
            let remapped = self.markets.instruments.get(&coin).is_some_and(|old| {
                old.asset_index != i.asset_index || old.raw["tokens"] != i.raw["tokens"]
            });
            self.pending.push(Write::Instrument(i.clone()));
            self.markets.instruments.insert(coin.clone(), i);
            if discovered {
                self.event("InstrumentDiscovered", Some(&coin), None, "spotMetaAndAssetCtxs", Value::Null);
            }
            if let Some(c) = contexts.remove(&coin) {
                if !self.markets.sac_synced || remapped || !self.contexts.contains_key(&coin) {
                    self.contexts.insert(coin.clone(), c);
                    self.dirty_contexts.insert(coin.clone());
                }
            }
            if let Some(cached) = self.markets.sac_unknown.remove(&coin) {
                self.contexts.insert(coin.clone(), cached);
                self.dirty_contexts.insert(coin);
            }
        }
        self.pending
            .push(Write::SpotTokens(market.tokens.values().cloned().collect()));
        self.markets.tokens = market.tokens;
        self.markets.spot_loaded = true;
        if warnings.is_empty() {
            self.errors.remove("spot");
        } else {
            self.diagnostic("spot", warnings.join("；"));
        }
        Ok(())
    }

    pub fn apply_hip3_pac(&mut self, data: &Value, t: i64) {
        if !self.markets.hip3_enabled {
            return;
        }
        let decoded = match decode(data) {
            Ok(v) => v,
            Err(_) => return,
        };
        let Some(pairs) = decoded.as_array() else {
            return;
        };
        let initial = !self.pac_synced;
        for p in pairs {
            let Some(a) = p.as_array().filter(|a| a.len() == 2) else {
                continue;
            };
            let Some(dex) = a[0].as_str() else { continue };
            if dex.is_empty() {
                continue;
            }
            let scope = format!("pac:{dex}");
            if !self.markets.dexes.get(dex).is_some_and(|d| d.active) {
                if self.markets.hip3_loaded {
                    self.diagnostic(&scope, format!("pac 收到未知 HIP-3 DEX: {dex}"));
                    self.enqueue_due(Job::DiscoverHip3, false, 60_000);
                }
                continue;
            }
            let Some(rows) = a[1].as_array() else {
                self.diagnostic(&scope, format!("pac {dex} 数据不是数组"));
                continue;
            };
            let d = &self.markets.dexes[dex];
            if d.meta.is_null() {
                continue;
            }
            if rows.is_empty() && !d.universe.is_empty() {
                if let Some(d) = self.markets.dexes.get_mut(dex) {
                    d.status = "noStreamData".into();
                }
                continue;
            }
            if rows.len() != d.universe.len() {
                let message = format!(
                    "pac {dex} 与 universe 长度不一致: {} / {}",
                    rows.len(),
                    d.universe.len()
                );
                if let Some(d) = self.markets.dexes.get_mut(dex) {
                    d.synced = false;
                    d.status = "outOfSync".into();
                }
                self.diagnostic(&scope, message);
                self.enqueue_due(Job::Hip3(dex.into()), false, 60_000);
                continue;
            }
            let snapshot = initial;
            let mut updates = Vec::new();
            let mut failure = None;
            for (n, row) in rows.iter().enumerate() {
                let coin = &d.universe[n];
                let Some(obj) = row.as_object() else {
                    failure = Some(format!("pac {dex} 第 {n} 项不是对象"));
                    break;
                };
                if obj.is_empty() && !snapshot {
                    continue;
                }
                let parsed = normalize(row, false).and_then(|v| {
                    if snapshot {
                        let mut c = Context::parse(&v, t, "pac", true)?;
                        if let Some(old) = self.contexts.get(coin) {
                            let mut rest = serde_json::Map::new();
                            for field in ["premium", "impactPxs"] {
                                if v.get(field).is_none() {
                                    if let Some(x) = old.raw.get(field) {
                                        rest.insert(field.into(), x.clone());
                                    }
                                }
                            }
                            c.merge(&Value::Object(rest), t, "pac", true)?;
                        }
                        Ok(c)
                    } else {
                        let mut c = self.contexts.get(coin).cloned().unwrap_or_default();
                        c.merge(&v, t, "pac", false)?;
                        Ok(c)
                    }
                });
                match parsed {
                    Ok(c) => updates.push((coin.clone(), c)),
                    Err(e) => {
                        failure = Some(format!("pac {dex} {coin}: {e}"));
                        break;
                    }
                }
            }
            if let Some(e) = failure {
                self.diagnostic(&scope, e);
                continue;
            }
            for (coin, c) in updates {
                let mark = c.get("markPx");
                self.contexts.insert(coin.clone(), c);
                self.dirty_contexts.insert(coin.clone());
                self.check_alerts(&coin, "mark", mark, t);
            }
            if let Some(d) = self.markets.dexes.get_mut(dex) {
                d.synced = true;
                d.status = if d.universe.is_empty() {
                    "empty".into()
                } else {
                    "ready".into()
                };
            }
            self.errors.remove(&scope);
        }
    }

    pub fn apply_sac(&mut self, data: &Value, t: i64) -> Res<()> {
        let decoded = decode(data)?;
        let obj = decoded.as_object().ok_or("sac 数据不是按 coin 分组的对象")?;
        let snapshot = !self.markets.sac_synced;
        let mut updates: Vec<(String, Context, bool)> = Vec::new();
        let mut failures = Vec::new();
        for (coin, value) in obj {
            let known = self.is_spot(coin);
            let parsed = normalize(value, true).and_then(|v| {
                if let Some(actual) = v.get("coin").and_then(Value::as_str) {
                    if actual != coin {
                        return Err(format!("sac coin 不匹配: {coin} / {actual}"));
                    }
                }
                if snapshot {
                    Context::parse(&v, t, "sac", true)
                } else {
                    let old = if known {
                        self.contexts.get(coin)
                    } else {
                        self.markets.sac_unknown.get(coin)
                    };
                    let mut c = old.cloned().unwrap_or_default();
                    c.merge(&v, t, "sac", false)?;
                    Ok(c)
                }
            });
            match parsed {
                Ok(c) => updates.push((coin.clone(), c, known)),
                Err(e) => failures.push(format!("{coin}: {e}")),
            }
        }
        if snapshot {
            self.markets.sac_unknown.clear();
            // A new snapshot replaces the previous session's baseline.
            for (coin, i) in &self.markets.instruments {
                if i.key.market_type == "spot" && !obj.contains_key(coin) {
                    if let Some(c) = self.contexts.get_mut(coin) {
                        c.source = "sqlite".into();
                    }
                }
            }
        }
        let mut unknown = 0;
        for (coin, c, known) in updates {
            if known {
                let mark = c.get("markPx");
                self.contexts.insert(coin.clone(), c);
                self.dirty_contexts.insert(coin.clone());
                self.check_alerts(&coin, "mark", mark, t);
            } else if self.markets.sac_unknown.len() < 10_000
                || self.markets.sac_unknown.contains_key(&coin)
            {
                unknown += 1;
                self.markets.sac_unknown.insert(coin, c);
            }
        }
        if snapshot && unknown > 0 {
            crate::log::write(
                crate::log::Level::Warn,
                "hyperliquid",
                format!("sac 缓存了 {unknown} 个未匹配现货交易对的标识"),
            );
        }
        self.markets.sac_synced = true;
        if failures.is_empty() {
            self.errors.remove("sac");
        } else {
            self.diagnostic("sac", failures.into_iter().take(3).collect::<Vec<_>>().join("；"));
        }
        self.event(
            if snapshot {
                "AssetContextSnapshot"
            } else {
                "AssetContextUpdated"
            },
            None,
            None,
            "sac",
            json!({"count":obj.len(),"unknown":unknown}),
        );
        Ok(())
    }

    pub fn reset_market_streams(&mut self) {
        self.markets.sac_synced = false;
        self.markets.sac_unknown.clear();
        for d in self.markets.dexes.values_mut() {
            d.synced = false;
        }
        for v in self.markets.volumes.values_mut() {
            v.coverage_start = None;
        }
    }

    pub fn record_spot_trade(&mut self, trade: &Trade, t: i64) {
        if trade.key.market_type == "spot" {
            self.markets
                .volumes
                .entry(trade.key.symbol.clone())
                .or_insert_with(SpotVolume::new)
                .add(trade, t);
        }
    }

    pub fn maintain_market_coverage(&mut self, t: i64) {
        let coins: Vec<String> = self.markets.volumes.keys().cloned().collect();
        for coin in coins {
            let subscribed = self.subs.has("trades", &coin, None);
            if let Some(v) = self.markets.volumes.get_mut(&coin) {
                if !subscribed {
                    v.coverage_start = None;
                }
                v.prune(t);
            }
        }
    }

    pub fn market_summary(&self) -> Value {
        let mut dexes: Vec<Value> = self
            .markets
            .dex_order
            .iter()
            .filter_map(|d| self.markets.dexes.get(d))
            .map(Hip3Dex::json)
            .collect();
        for (name, d) in &self.markets.dexes {
            if !self.markets.dex_order.contains(name) {
                dexes.push(d.json());
            }
        }
        let mut categories = std::collections::BTreeSet::new();
        let mut bases = std::collections::BTreeSet::new();
        let mut quotes = std::collections::BTreeSet::new();
        for i in self.markets.instruments.values() {
            if i.key.market_type == "hip3" {
                categories.insert(
                    self.category(&i.key.symbol)
                        .unwrap_or_else(|| "未分类".into()),
                );
            } else if i.key.market_type == "spot" {
                if let Some(b) = i.raw["baseToken"]["name"].as_str() {
                    bases.insert(b.to_string());
                }
                if let Some(q) = i.raw["quoteToken"]["name"].as_str() {
                    quotes.insert(q.to_string());
                }
            }
        }
        json!({
            "dexes":dexes,"categories":categories,"bases":bases,"quotes":quotes,
            "hip3Loaded":self.markets.hip3_loaded,"spotLoaded":self.markets.spot_loaded,
            "hip3Pending":self.queued.iter().chain(self.running.iter())
                .any(|j| matches!(j, Job::DiscoverHip3 | Job::Hip3(_))),
            "spotPending":self.queued.iter().chain(self.running.iter())
                .any(|j| matches!(j, Job::DiscoverSpot)),
            "sacSynced":self.markets.sac_synced,
            "sacUnknown":self.markets.sac_unknown.len()
        })
    }

    pub fn category(&self, coin: &str) -> Option<String> {
        self.markets
            .categories
            .get(coin)
            .and_then(Value::as_str)
            .or_else(|| {
                self.markets
                    .annotations
                    .get(coin)
                    .and_then(|a| a["category"].as_str())
            })
            .or_else(|| {
                self.markets
                    .details
                    .get(&format!("annotation:{coin}"))
                    .and_then(|a| a["category"].as_str())
            })
            .map(str::to_owned)
    }
}

impl Engine {
    pub fn run_market_job(&self, job: &Job) -> Res<()> {
        let api: &dyn Transport = self.api.as_ref();
        match job {
            Job::DiscoverHip3 => {
                let v = api.info(json!({"type":"perpDexs"}))?;
                let mut s = self.lock();
                let names = s.install_dexes(&v)?;
                for name in names {
                    s.fetched.insert(Job::Hip3(name.clone()), now());
                    s.enqueue(Job::Hip3(name), true);
                }
                self.wake.notify_all();
                Ok(())
            }
            Job::Hip3(dex) => {
                let v = api.info(json!({"type":"metaAndAssetCtxs","dex":dex}))?;
                self.lock().install_hip3(dex, &v, now())
            }
            Job::Hip3Categories => {
                let categories = api
                    .info(json!({"type":"perpCategories"}))
                    .and_then(|v| hip3::parse_pairs(&v));
                let annotations = api
                    .info(json!({"type":"perpConciseAnnotations"}))
                    .and_then(|v| hip3::parse_pairs(&v));
                let mut s = self.lock();
                let mut errors = Vec::new();
                match categories {
                    Ok(c) => s.markets.categories = c,
                    Err(e) => errors.push(format!("perpCategories: {e}")),
                }
                match annotations {
                    Ok(a) => s.markets.annotations = a,
                    Err(e) => errors.push(format!("perpConciseAnnotations: {e}")),
                }
                let saved = json!({
                    "categories":s.markets.categories,"annotations":s.markets.annotations
                });
                let categories: Vec<(String, Option<String>)> = s
                    .markets
                    .instruments
                    .values()
                    .filter(|i| i.key.market_type == "hip3")
                    .map(|i| (i.key.id(), s.category(&i.key.symbol)))
                    .collect();
                s.pending.push(Write::Categories(categories));
                drop(s);
                self.db().set_setting("hip3Categories", &saved)?;
                if errors.is_empty() {
                    Ok(())
                } else {
                    Err(errors.join("；"))
                }
            }
            Job::DiscoverSpot => {
                let v = api.info(json!({"type":"spotMetaAndAssetCtxs"}))?;
                self.lock().install_spot(&v, now())
            }
            Job::TokenDetails(token_id) => {
                let v = api.info(json!({"type":"tokenDetails","tokenId":token_id}))?;
                if !v.is_object() {
                    return Err("Token 详情响应无效".into());
                }
                // Keep public token metadata only.
                let mut out = serde_json::Map::new();
                for k in [
                    "name", "maxSupply", "totalSupply", "circulatingSupply", "szDecimals",
                    "weiDecimals", "deployTime", "futureEmissions",
                ] {
                    out.insert(k.into(), v.get(k).cloned().unwrap_or(Value::Null));
                }
                self.lock()
                    .markets
                    .details
                    .insert(format!("token:{token_id}"), Value::Object(out));
                Ok(())
            }
            Job::Annotation(coin) => {
                let v = api.info(json!({"type":"perpAnnotation","coin":coin}))?;
                self.lock()
                    .markets
                    .details
                    .insert(format!("annotation:{coin}"), v);
                Ok(())
            }
            Job::DexInfo(dex) => {
                let mut out = serde_json::Map::new();
                let mut errors = Vec::new();
                for kind in ["perpDexStatus", "perpDexLimits", "perpsAtOpenInterestCap"] {
                    match api.info(json!({"type":kind,"dex":dex})) {
                        Ok(v) => {
                            out.insert(kind.into(), v);
                        }
                        Err(e) => errors.push(format!("{kind}: {e}")),
                    }
                }
                self.lock()
                    .markets
                    .details
                    .insert(format!("dex:{dex}"), Value::Object(out));
                if errors.is_empty() {
                    Ok(())
                } else {
                    Err(errors.join("；"))
                }
            }
            _ => Err("未知的市场任务".into()),
        }
    }
}
