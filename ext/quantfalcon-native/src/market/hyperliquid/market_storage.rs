// SPDX-License-Identifier: GPL-3.0-only
use super::hip3;
use super::model::*;
use super::spot;
use super::storage::{Db, Write};
use rusqlite::{OptionalExtension, Transaction, params};
use serde_json::{Value, json};
use std::collections::HashMap;

pub const SCHEMA: &str = r#"
CREATE TABLE IF NOT EXISTS hl_perp_dexes (
 dex TEXT PRIMARY KEY, full_name TEXT, deployer TEXT, oracle_updater TEXT, fee_recipient TEXT,
 raw_json TEXT NOT NULL, meta_json TEXT, active INTEGER NOT NULL, updated_at INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS hl_hip3_instruments (
 market_key TEXT PRIMARY KEY, exchange TEXT NOT NULL, dex TEXT NOT NULL, coin TEXT NOT NULL,
 display_symbol TEXT NOT NULL, sz_decimals INTEGER NOT NULL, max_leverage INTEGER,
 margin_table_id INTEGER, margin_mode TEXT, is_delisted INTEGER, category TEXT, description TEXT,
 raw_json TEXT NOT NULL, updated_at INTEGER NOT NULL, UNIQUE(exchange,dex,coin));
CREATE TABLE IF NOT EXISTS hl_spot_tokens (
 token_index INTEGER PRIMARY KEY, name TEXT NOT NULL, sz_decimals INTEGER NOT NULL,
 wei_decimals INTEGER NOT NULL, token_id TEXT, is_canonical INTEGER, evm_contract TEXT,
 full_name TEXT, raw_json TEXT NOT NULL, updated_at INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS hl_spot_pairs (
 spot_pair_index INTEGER PRIMARY KEY, api_coin TEXT NOT NULL UNIQUE, display_symbol TEXT NOT NULL,
 base_token_index INTEGER NOT NULL, quote_token_index INTEGER NOT NULL, is_canonical INTEGER,
 raw_json TEXT NOT NULL, updated_at INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS hl_spot_pair_history (
 spot_pair_index INTEGER NOT NULL, api_coin TEXT NOT NULL, base_token_index INTEGER,
 quote_token_index INTEGER, display_symbol TEXT NOT NULL, raw_json TEXT NOT NULL,
 first_seen INTEGER NOT NULL, last_seen INTEGER NOT NULL,
 PRIMARY KEY(spot_pair_index,api_coin,display_symbol));
CREATE TABLE IF NOT EXISTS hl_market_contexts (
 market_key TEXT PRIMARY KEY, mark_px TEXT, mid_px TEXT, oracle_px TEXT, prev_day_px TEXT,
 day_ntl_vlm TEXT, day_base_vlm TEXT, funding TEXT, premium TEXT, open_interest TEXT,
 updated_at_ms INTEGER NOT NULL, raw_json TEXT);
"#;

fn parse(s: Option<String>) -> Value {
    s.and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or(Value::Null)
}

pub fn write(tx: &Transaction<'_>, w: &Write) -> Res<()> {
    match w {
        Write::Dex(d) => {
            tx.prepare_cached(
                "INSERT INTO hl_perp_dexes(dex,full_name,deployer,oracle_updater,fee_recipient,raw_json,meta_json,active,updated_at)
                 VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9)
                 ON CONFLICT(dex) DO UPDATE SET full_name=excluded.full_name,deployer=excluded.deployer,
                 oracle_updater=excluded.oracle_updater,fee_recipient=excluded.fee_recipient,
                 raw_json=excluded.raw_json,meta_json=excluded.meta_json,active=excluded.active,updated_at=excluded.updated_at",
            )
            .and_then(|mut q| {
                q.execute(params![
                    d.dex,
                    d.full_name,
                    d.deployer,
                    d.oracle_updater,
                    d.fee_recipient,
                    d.raw.to_string(),
                    d.meta.to_string(),
                    d.active,
                    now()
                ])
            })
            .map_err(err)?;
        }
        Write::Instrument(i) if i.key.market_type == "hip3" => {
            tx.prepare_cached(
                "INSERT INTO hl_hip3_instruments(market_key,exchange,dex,coin,display_symbol,sz_decimals,max_leverage,margin_table_id,margin_mode,is_delisted,raw_json,updated_at)
                 VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12)
                 ON CONFLICT(market_key) DO UPDATE SET display_symbol=excluded.display_symbol,
                 sz_decimals=excluded.sz_decimals,max_leverage=excluded.max_leverage,
                 margin_table_id=excluded.margin_table_id,margin_mode=excluded.margin_mode,
                 is_delisted=excluded.is_delisted,raw_json=excluded.raw_json,updated_at=excluded.updated_at",
            )
            .and_then(|mut q| {
                q.execute(params![
                    i.key.id(),
                    i.key.exchange,
                    i.key.dex,
                    i.key.symbol,
                    hip3::short_name(&i.key.dex, &i.key.symbol),
                    i.sz_decimals,
                    i.max_leverage,
                    i.margin_table_id,
                    i.margin_mode,
                    i.is_delisted,
                    i.raw.to_string(),
                    now()
                ])
            })
            .map_err(err)?;
        }
        Write::Instrument(i) if i.key.market_type == "spot" => {
            let display = i.raw["displaySymbol"]
                .as_str()
                .unwrap_or(&i.key.symbol)
                .to_string();
            let base = i.raw["tokens"][0].as_i64();
            let quote = i.raw["tokens"][1].as_i64();
            let t = now();
            tx.execute(
                "INSERT INTO hl_spot_pair_history(spot_pair_index,api_coin,display_symbol,base_token_index,quote_token_index,raw_json,first_seen,last_seen)
                 VALUES(?1,?2,?3,?4,?5,?6,?7,?7)
                 ON CONFLICT(spot_pair_index,api_coin,display_symbol) DO UPDATE SET last_seen=excluded.last_seen,raw_json=excluded.raw_json",
                params![i.asset_index, i.key.symbol, display, base, quote, i.raw.to_string(), t],
            )
            .map_err(err)?;
            // Keep the previous mapping in history when the exchange remaps a pair index.
            tx.execute(
                "DELETE FROM hl_spot_pairs WHERE (spot_pair_index=?1 AND api_coin<>?2) OR (api_coin=?2 AND spot_pair_index<>?1)",
                params![i.asset_index, i.key.symbol],
            )
            .map_err(err)?;
            tx.prepare_cached(
                "INSERT INTO hl_spot_pairs(spot_pair_index,api_coin,display_symbol,base_token_index,quote_token_index,is_canonical,raw_json,updated_at)
                 VALUES(?1,?2,?3,?4,?5,?6,?7,?8)
                 ON CONFLICT(spot_pair_index) DO UPDATE SET display_symbol=excluded.display_symbol,
                 base_token_index=excluded.base_token_index,quote_token_index=excluded.quote_token_index,
                 is_canonical=excluded.is_canonical,raw_json=excluded.raw_json,updated_at=excluded.updated_at",
            )
            .and_then(|mut q| {
                q.execute(params![
                    i.asset_index,
                    i.key.symbol,
                    display,
                    base,
                    quote,
                    i.raw["isCanonical"].as_bool(),
                    i.raw.to_string(),
                    t
                ])
            })
            .map_err(err)?;
        }
        Write::SpotTokens(tokens) => {
            for token in tokens {
                tx.prepare_cached(
                    "INSERT OR REPLACE INTO hl_spot_tokens(token_index,name,sz_decimals,wei_decimals,token_id,is_canonical,evm_contract,full_name,raw_json,updated_at)
                     VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10)",
                )
                .and_then(|mut q| {
                    q.execute(params![
                        token.token_index,
                        token.name,
                        token.sz_decimals,
                        token.wei_decimals,
                        token.token_id,
                        token.is_canonical,
                        token
                            .raw
                            .get("evmContract")
                            .filter(|v| !v.is_null())
                            .map(Value::to_string),
                        token.full_name,
                        token.raw.to_string(),
                        now()
                    ])
                })
                .map_err(err)?;
            }
        }
        Write::Context(k, c) if k.market_type != "perp" => {
            let raw = |f: &str| c.raw[f].as_str().map(str::to_owned);
            let spot = k.market_type == "spot";
            let perp = |f: &str| if spot { None } else { raw(f) };
            tx.prepare_cached(
                "INSERT OR REPLACE INTO hl_market_contexts(market_key,mark_px,mid_px,oracle_px,prev_day_px,day_ntl_vlm,day_base_vlm,funding,premium,open_interest,updated_at_ms,raw_json)
                 VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12)",
            )
            .and_then(|mut q| {
                q.execute(params![
                    k.id(),
                    raw("markPx"),
                    raw("midPx"),
                    perp("oraclePx"),
                    raw("prevDayPx"),
                    raw("dayNtlVlm"),
                    raw("dayBaseVlm"),
                    perp("funding"),
                    perp("premium"),
                    perp("openInterest"),
                    c.received,
                    c.raw.to_string()
                ])
            })
            .map_err(err)?;
        }
        Write::Categories(categories) => {
            for (key, category) in categories {
                tx.prepare_cached("UPDATE hl_hip3_instruments SET category=?2 WHERE market_key=?1")
                    .and_then(|mut q| q.execute(params![key, category]))
                    .map_err(err)?;
            }
        }
        _ => {}
    }
    Ok(())
}

impl Db {
    pub fn key(&self, coin: &str) -> MarketKey {
        self.keys
            .borrow()
            .get(coin)
            .cloned()
            .unwrap_or_else(|| MarketKey::infer(coin))
    }

    pub fn storage_dex(&self, coin: &str) -> String {
        self.key(coin).storage_dex()
    }

    pub fn register_keys(&self, batch: &[Write]) {
        let mut keys = self.keys.borrow_mut();
        for w in batch {
            if let Write::Instrument(i) = w {
                if i.key.market_type != "perp" {
                    keys.insert(i.key.symbol.clone(), i.key.clone());
                }
            }
        }
    }

    pub fn load_keys(&self) -> Res<()> {
        let mut q = self
            .conn
            .prepare("SELECT dex,symbol FROM hl_instruments WHERE exchange='hyperliquid' AND dex<>''")
            .map_err(err)?;
        let rows = q
            .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))
            .map_err(err)?;
        let mut map = HashMap::new();
        for r in rows {
            let (dex, symbol) = r.map_err(err)?;
            let key = if dex == "@spot" {
                MarketKey::spot(&symbol)
            } else {
                MarketKey::hip3(dex.strip_prefix("hip3|").unwrap_or(&dex), &symbol)
            };
            map.insert(symbol, key);
        }
        *self.keys.borrow_mut() = map;
        Ok(())
    }

    pub fn restore_markets(&self, m: &mut super::markets::Markets) -> Res<Vec<(String, Context)>> {
        let t = now();
        {
            let mut q = self
                .conn
                .prepare("SELECT raw_json,meta_json,active FROM hl_perp_dexes ORDER BY rowid")
                .map_err(err)?;
            let rows = q
                .query_map([], |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, Option<String>>(1)?,
                        r.get::<_, bool>(2)?,
                    ))
                })
                .map_err(err)?;
            for r in rows {
                let (raw, meta, active) = r.map_err(err)?;
                let raw = parse(Some(raw));
                if let Ok(mut list) = hip3::parse_dexes(&json!([raw])) {
                    if let Some(mut d) = list.pop() {
                        d.meta = parse(meta);
                        d.universe = d.meta["universe"]
                            .as_array()
                            .map(|a| {
                                a.iter()
                                    .filter_map(|u| u["name"].as_str().map(str::to_owned))
                                    .collect()
                            })
                            .unwrap_or_default();
                        d.active = active;
                        d.status = if active { "cached" } else { "removed" }.into();
                        if active {
                            m.dex_order.push(d.dex.clone());
                        }
                        m.dexes.insert(d.dex.clone(), d);
                    }
                }
            }
        }
        {
            let mut q = self
                .conn
                .prepare("SELECT dex,symbol,is_delisted,raw_json,updated_at_ms FROM hl_instruments WHERE exchange='hyperliquid' AND dex<>'' ORDER BY rowid")
                .map_err(err)?;
            let rows = q
                .query_map([], |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, Option<bool>>(2)?,
                        r.get::<_, Option<String>>(3)?,
                        r.get::<_, i64>(4)?,
                    ))
                })
                .map_err(err)?;
            for r in rows {
                let (dex, symbol, delisted, raw, updated) = r.map_err(err)?;
                let raw = parse(raw);
                let key = self.key(&symbol);
                let instrument = if dex == "@spot" {
                    spot::restore_pair(&raw, updated).ok()
                } else {
                    parse_meta(&json!({"universe":[raw]}), updated)
                        .ok()
                        .and_then(|mut v| v.pop())
                        .map(|mut i| {
                            i.key = key.clone();
                            i.asset_index = m
                                .dexes
                                .get(&key.dex)
                                .and_then(|d| d.universe.iter().position(|c| c == &symbol))
                                .unwrap_or(0) as u32;
                            i
                        })
                };
                if let Some(mut i) = instrument {
                    i.is_delisted = delisted;
                    m.instruments.insert(symbol, i);
                }
            }
        }
        {
            let mut q = self
                .conn
                .prepare("SELECT raw_json FROM hl_spot_tokens ORDER BY token_index")
                .map_err(err)?;
            let rows = q
                .query_map([], |r| r.get::<_, String>(0))
                .map_err(err)?;
            for r in rows {
                let raw = parse(Some(r.map_err(err)?));
                let Some(index) = raw["index"].as_u64().and_then(|n| u32::try_from(n).ok()) else {
                    continue;
                };
                m.tokens.insert(
                    index,
                    spot::SpotToken {
                        token_index: index,
                        name: raw["name"].as_str().unwrap_or("").into(),
                        sz_decimals: raw["szDecimals"].as_u64().unwrap_or(0) as u32,
                        wei_decimals: raw["weiDecimals"].as_u64().unwrap_or(0) as u32,
                        token_id: raw["tokenId"].as_str().unwrap_or("").into(),
                        is_canonical: raw["isCanonical"].as_bool().unwrap_or(false),
                        full_name: raw["fullName"].as_str().map(str::to_owned),
                        raw,
                    },
                );
            }
        }
        if let Some(saved) = self.setting("hip3Categories")? {
            for (field, target) in [
                ("categories", &mut m.categories),
                ("annotations", &mut m.annotations),
            ] {
                if let Some(obj) = saved[field].as_object() {
                    *target = obj.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
                }
            }
        }
        let mut contexts = Vec::new();
        let mut q = self
            .conn
            .prepare("SELECT market_key,raw_json,updated_at_ms FROM hl_market_contexts")
            .map_err(err)?;
        let rows = q
            .query_map([], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, Option<String>>(1)?,
                    r.get::<_, i64>(2)?,
                ))
            })
            .map_err(err)?;
        let by_id: HashMap<String, &str> = m
            .instruments
            .iter()
            .map(|(coin, i)| (i.key.id(), coin.as_str()))
            .collect();
        for r in rows {
            let (id, raw, received) = r.map_err(err)?;
            if let Some(coin) = by_id.get(&id) {
                let raw = parse(raw);
                if let Ok(c) = Context::parse(&raw, received, "sqlite", true) {
                    contexts.push(((*coin).to_string(), c));
                }
            }
        }
        let _ = t;
        Ok(contexts)
    }

    pub fn spot_trades_since(&self, coin: &str, from: i64) -> Res<Vec<Trade>> {
        let dex = self.storage_dex(coin);
        let mut q = self
            .conn
            .prepare_cached(
                "SELECT time_ms,tid,side,price,size,hash FROM hl_trades WHERE exchange='hyperliquid' AND dex=?1 AND symbol=?2 AND time_ms>?3 ORDER BY time_ms",
            )
            .map_err(err)?;
        let rows = q
            .query_map(params![dex, coin, from], |r| {
                Ok(json!({
                    "coin":coin,"time":r.get::<_,i64>(0)?,"tid":r.get::<_,i64>(1)? as u64,
                    "side":r.get::<_,String>(2)?,"px":r.get::<_,String>(3)?,
                    "sz":r.get::<_,String>(4)?,"hash":r.get::<_,Option<String>>(5)?.unwrap_or_default()
                }))
            })
            .map_err(err)?;
        let mut out = Vec::new();
        for r in rows {
            let mut trade = Trade::parse(&r.map_err(err)?)?;
            trade.key = self.key(coin);
            out.push(trade);
        }
        Ok(out)
    }

    pub fn has_extra_instrument(&self, coin: &str) -> Res<bool> {
        self.conn
            .query_row(
                "SELECT 1 FROM hl_instruments WHERE exchange='hyperliquid' AND dex<>'' AND symbol=?1 LIMIT 1",
                [coin],
                |_| Ok(()),
            )
            .optional()
            .map(|v| v.is_some())
            .map_err(err)
    }
}
