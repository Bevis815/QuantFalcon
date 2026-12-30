// SPDX-License-Identifier: GPL-3.0-only
//! Read-only Hyperliquid main-market perpetual data provider.
#![allow(dead_code)]

pub(crate) mod engine;
pub(crate) mod hip3;
pub(crate) mod history;
pub(crate) mod market_storage;
pub(crate) mod markets;
pub(crate) mod model;
pub(crate) mod protocol;
pub(crate) mod rest_client;
pub(crate) mod runtime;
pub(crate) mod spot;
pub(crate) mod storage;
pub(crate) mod tools;
pub(crate) mod view;

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_v2;

use engine::*;
use model::*;
use serde_json::{Value, json};
use std::path::PathBuf;
use std::sync::{Arc, Condvar, Mutex, OnceLock};

static ENGINE: OnceLock<Mutex<Option<Arc<Engine>>>> = OnceLock::new();

fn engine(dir: Option<PathBuf>, create: bool) -> Res<Option<Arc<Engine>>> {
    let mut slot = ENGINE
        .get_or_init(|| Mutex::new(None))
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    if let Some(e) = slot.as_ref() {
        return Ok(Some(e.clone()));
    }
    if !create {
        return Ok(None);
    }
    let dir = dir.ok_or("应用数据目录不可用")?;
    let cfg = rest_client::Config::load();
    let db = storage::Db::open(&crate::storage::db_path(&dir))?;
    let rest = Arc::new(rest_client::RestClient::new(&cfg));
    let e = Arc::new(Engine {
        state: Mutex::new(State::new()),
        db: Mutex::new(db),
        api: rest.clone(),
        rest: Some(rest),
        cfg,
        wake: Condvar::new(),
    });
    if let Err(error) = e.restore() {
        e.lock().diagnostic("storage", error);
    }
    runtime::start(e.clone());
    *slot = Some(e.clone());
    Ok(Some(e))
}

pub fn request(dir: Option<PathBuf>, action: &str, payload: &str) -> Res<String> {
    let q: Value = if payload.trim().is_empty() {
        json!({})
    } else {
        serde_json::from_str(payload).map_err(err)?
    };
    if action == "tool" {
        let e = engine(dir, false)?;
        return tools::call(e.as_deref(), &q).map(|v| v.to_string());
    }
    if action == "release" {
        if let Some(e) = engine(dir, false)? {
            dispatch(&e, action, &q)?;
        }
        return Ok("null".into());
    }
    let e = engine(dir, true)?.ok_or("Hyperliquid 未启动")?;
    dispatch(&e, action, &q).map(|v| v.to_string())
}

pub fn dispatch(e: &Engine, action: &str, q: &Value) -> Res<Value> {
    let t = now();
    match action {
        "view" => view_action(e, q, t),
        "fundingHistory" => history::funding(e, q, t),
        "oiHistory" => history::open_interest(e, q, t),
        "catalog" => {
            let mut s = e.lock();
            if q["discover"].as_bool().unwrap_or(false) {
                s.enable_market("hip3");
                s.enable_market("spot");
                e.wake.notify_all();
            }
            let include_delisted = s
                .settings
                .get("showDelisted")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let scope = q["marketType"].as_str();
            let rows: Vec<Value> = s
                .instruments
                .iter()
                .filter(|i| is_main(i))
                .chain(s.markets.instruments.values())
                .filter(|i| scope.is_none_or(|k| i.key.market_type == k))
                .filter(|i| include_delisted || i.is_delisted != Some(true))
                .map(|i| {
                    let symbol = i.key.symbol.as_str();
                    let default = match i.key.market_type.as_str() {
                        "spot" => i.raw["displaySymbol"].as_str().unwrap_or(symbol),
                        "hip3" => hip3::short_name(&i.key.dex, symbol),
                        _ => symbol,
                    };
                    let name = s
                        .settings
                        .get("displayNames")
                        .and_then(|m| m.get(symbol))
                        .and_then(Value::as_str)
                        .unwrap_or(default);
                    let mut row = json!({"symbol":symbol,"name":name});
                    if i.key.market_type != "perp" {
                        row["marketType"] = json!(i.key.market_type);
                        row["key"] = json!(i.key.id());
                    }
                    row
                })
                .collect();
            let pending = s
                .queued
                .iter()
                .chain(s.running.iter())
                .any(|j| matches!(j, Job::DiscoverHip3 | Job::Hip3(_) | Job::DiscoverSpot));
            Ok(json!({"rows":rows,"initialized":s.initialized,"marketsPending":pending}))
        }
        "release" => {
            let owner = text(q, "owner")?;
            let mut s = e.lock();
            s.owners.remove(owner);
            s.rebuild_subscriptions(e.cfg.max_subscriptions)?;
            s.subs.expire(t, 1500);
            Ok(Value::Null)
        }
        "watch" => {
            let coin = text(q, "symbol")?;
            e.lock().known(coin)?;
            let enabled = q["enabled"].as_bool().ok_or("缺少 enabled")?;
            let db = e.db();
            db.set_watch(coin, enabled)?;
            let list = db.list("hl_watchlist")?;
            e.lock().watchlist = list.clone();
            Ok(json!(list))
        }
        "addAlert" => {
            let coin = text(q, "symbol")?;
            e.lock().known(coin)?;
            let db = e.db();
            db.add_alert(coin, text(q, "basis")?, text(q, "compare")?, text(q, "price")?)?;
            sync_alerts(e, &db)?;
            Ok(Value::Null)
        }
        "deleteAlert" => {
            let id = int(q, "id")?;
            let db = e.db();
            db.delete_alert(id)?;
            sync_alerts(e, &db)?;
            Ok(Value::Null)
        }
        "setting" => {
            let key = text(q, "key")?;
            let value = q["value"].clone();
            match key {
                "columns" | "columnsHip3" | "columnsSpot" | "columnsWatch" => {
                    if !value["order"].is_array() || !value["hidden"].is_array() {
                        return Err("列配置无效".into());
                    }
                }
                "showDelisted" => {
                    if !value.is_boolean() {
                        return Err("下架合约配置无效".into());
                    }
                }
                "displayNames" => {
                    let m = value.as_object().ok_or("名称映射无效")?;
                    if m.values().any(|v| !v.is_string()) {
                        return Err("显示名称必须是文本".into());
                    }
                }
                _ => return Err("未知配置项".into()),
            }
            let db = e.db();
            db.set_setting(key, &value)?;
            e.lock().settings.insert(key.into(), value);
            Ok(Value::Null)
        }
        "older" => {
            let coin = text(q, "symbol")?;
            let interval = valid_interval(text(q, "interval")?)?;
            let mut s = e.lock();
            s.known(coin)?;
            s.enqueue(
                Job::Candles {
                    coin: coin.into(),
                    interval: interval.into(),
                    older: true,
                },
                true,
            );
            drop(s);
            e.wake.notify_all();
            Ok(Value::Null)
        }
        "indicators" => {
            let coin = text(q, "symbol")?;
            let interval = valid_interval(text(q, "interval")?)?;
            let candles = {
                let s = e.lock();
                s.known(coin)?;
                view::chart_candles(&s, coin, interval, t)
            };
            let oi = e.db().oi(coin, t - DAY, 1440)?;
            let mut oi_at = 0;
            let mut oi_value = 0.0;
            let number = |d: rust_decimal::Decimal| d.to_string().parse::<f64>().unwrap_or(f64::NAN);
            let bars: Vec<crate::kline::Bar> = candles
                .iter()
                .map(|c| {
                    while oi_at < oi.len() && oi[oi_at]["time"].as_i64().unwrap_or(0) <= c.close_time {
                        oi_value = oi[oi_at]["openInterest"]
                            .as_str()
                            .and_then(|v| v.parse::<f64>().ok())
                            .unwrap_or(0.0);
                        oi_at += 1;
                    }
                    crate::kline::Bar {
                        time_unix: c.open_time / 1000,
                        open: number(c.open),
                        high: number(c.high),
                        low: number(c.low),
                        close: number(c.close),
                        volume: number(c.volume),
                        open_interest: oi_value,
                        settlement: 0.0,
                    }
                })
                .collect();
            use crate::kline::Period as P;
            let period = match interval {
                "timeshare" | "1m" => P::Min1,
                "3m" => P::Min3,
                "5m" => P::Min5,
                "10m" => P::Min10,
                "15m" => P::Min15,
                "30m" => P::Min30,
                "1h" => P::Min60,
                "2h" => P::Hour2,
                "3h" => P::Hour3,
                "4h" | "8h" | "12h" => P::Hour4,
                "1w" => P::Week,
                "1M" => P::Month,
                _ => P::Day,
            };
            let requested = q["indicators"].as_array().ok_or("缺少指标列表")?;
            let mut results = serde_json::Map::new();
            for item in requested {
                let name = text(item, "name")?;
                let result = (|| -> Res<Vec<Value>> {
                    let entry = crate::formula_library::load_entry(text(item, "category")?, text(item, "file")?)
                        .ok_or_else(|| format!("{name} 不在本地公式库。"))?;
                    if entry.encrypted {
                        return Err(format!("{name} 是加密公式，源码不可读。"));
                    }
                    let params: Vec<(String, f64)> = entry
                        .params
                        .iter()
                        .map(|p| {
                            let value = item["params"]
                                .as_array()
                                .and_then(|rows| rows.iter().find(|r| r["name"].as_str() == Some(p.name.as_str())))
                                .and_then(|r| r["default"].as_f64())
                                .unwrap_or(p.default);
                            (p.name.clone(), value)
                        })
                        .collect();
                    let symbol = format!("HYPERLIQUID_{coin}");
                    let lines = crate::formula::execute_on_bars_params(&entry.code, &bars, period, &symbol, &params)
                        .map_err(err)?;
                    Ok(lines
                        .into_iter()
                        .map(|line| {
                            let segments: Vec<f64> = line
                                .segments
                                .into_iter()
                                .flat_map(|(x1, y1, x2, y2)| [x1 as f64, y1, x2 as f64, y2])
                                .collect();
                            json!({
                                "name":line.name,"last":"",
                                "values":line.values,
                                "texts":line.texts.into_iter().map(Option::unwrap_or_default).collect::<Vec<_>>(),
                                "color":line.color,"style":line.style,"width":line.width,
                                "nodraw":line.nodraw,"output":line.output,
                                "stickFrom":line.stick_from,"stickTo":line.stick_to,
                                "colors":line.colors,"segments":segments
                            })
                        })
                        .collect())
                })();
                results.insert(
                    name.to_string(),
                    match result {
                        Ok(lines) => json!({"lines":lines}),
                        Err(error) => json!({"error":error}),
                    },
                );
            }
            Ok(json!({
                "times":candles.iter().map(|c| c.open_time).collect::<Vec<_>>(),
                "results":results
            }))
        }
        "refresh" => {
            if q.get("symbol").is_some() {
                let coin = text(q, "symbol")?;
                let interval = valid_interval(text(q, "interval")?)?;
                let mut s = e.lock();
                s.known(coin)?;
                s.enqueue(
                    Job::Candles {
                        coin: coin.into(),
                        interval: interval.into(),
                        older: false,
                    },
                    true,
                );
                s.enqueue(Job::Book(coin.into()), true);
                s.enqueue(Job::Trades(coin.into()), true);
                drop(s);
                e.wake.notify_all();
            }
            let mode = q["mode"].as_str().unwrap_or("");
            let detail_kind = q["symbol"]
                .as_str()
                .map(|c| e.lock().market_key(c).market_type)
                .unwrap_or_default();
            {
                let mut s = e.lock();
                let mut refresh = Vec::new();
                if mode == "hip3" || detail_kind == "hip3" {
                    refresh.push("hip3");
                }
                if mode == "spot" || detail_kind == "spot" {
                    refresh.push("spot");
                }
                if matches!(mode, "watch" | "browse") {
                    if s.markets.hip3_enabled {
                        refresh.push("hip3");
                    }
                    if s.markets.spot_enabled {
                        refresh.push("spot");
                    }
                }
                for kind in refresh {
                    if kind == "hip3" {
                        s.fetched.remove(&Job::DiscoverHip3);
                        s.fetched.remove(&Job::Hip3Categories);
                    } else {
                        s.fetched.remove(&Job::DiscoverSpot);
                    }
                    s.enable_market(kind);
                }
            }
            e.schedule(Job::Refresh, true);
            Ok(Value::Null)
        }
        _ => Err(format!("未知的 Hyperliquid 操作: {action}")),
    }
}

fn sync_alerts(e: &Engine, db: &storage::Db) -> Res<()> {
    let stored = db.alerts()?;
    let mut s = e.lock();
    let mut merged = stored;
    for a in &mut merged {
        if let Some(old) = s
            .alerts
            .iter()
            .find(|o| o["id"] == a["id"] && o["pendingSave"] == true)
        {
            *a = old.clone();
        }
    }
    s.alerts = merged;
    s.rebuild_subscriptions(e.cfg.max_subscriptions)
}

fn valid_interval(i: &str) -> Res<&str> {
    if INTERVALS.contains(&i) || i == "3h" || i == "10m" || i == "timeshare" {
        Ok(i)
    } else {
        Err(format!("不支持的周期: {i}"))
    }
}

fn view_action(e: &Engine, q: &Value, t: i64) -> Res<Value> {
    let owner = text(q, "owner")?;
    let mode = q["mode"].as_str().unwrap_or("perp");
    let detail = q["detail"].as_str().filter(|c| !c.is_empty());
    let interval = valid_interval(q["interval"].as_str().unwrap_or("15m"))?;
    let mut browse_changed = false;

    {
        let mut s = e.lock();
        {
            if matches!(mode, "hip3" | "spot") {
                s.enable_market(mode);
            }
            if matches!(mode, "watch" | "browse") {
                s.enable_saved_markets();
            }
            if let Some(coin) = detail {
                let kind = s.market_key(coin).market_type;
                if kind != "perp" {
                    s.enable_market(&kind);
                }
            }
            let mut o = Owner {
                seen: t,
                spot: mode == "spot",
                ..Default::default()
            };
            if let Some(coin) = detail {
                s.known(coin)?;
                o.detail = Some((coin.into(), interval.into()));
                let previous = s.owners.get(owner).and_then(|p| p.detail.clone());
                if previous.as_ref().map(|p| p.0.as_str()) != Some(coin) {
                    browse_changed = true;
                }
                s.enqueue_due(
                    Job::Candles {
                        coin: coin.into(),
                        interval: interval.into(),
                        older: false,
                    },
                    true,
                    300_000,
                );
                s.enqueue_due(Job::Stats(coin.into()), false, 300_000);
                s.enqueue_due(Job::Trades(coin.into()), true, 300_000);
                let key = s.market_key(coin);
                if key.market_type != "spot" {
                    s.enqueue_due(Job::Funding(coin.into()), true, 300_000);
                }
                if key.market_type == "hip3" {
                    s.enqueue_due(Job::Annotation(coin.into()), false, markets::METADATA_TTL);
                    s.enqueue_due(Job::DexInfo(key.dex.clone()), false, markets::METADATA_TTL);
                    // Collateral token names come from spot token metadata.
                    s.enable_market("spot");
                } else if key.market_type == "perp" {
                    s.enable_market("spot");
                } else if key.market_type == "spot" {
                    let token = s
                        .markets
                        .instruments
                        .get(coin)
                        .and_then(|i| i.raw["baseToken"]["tokenId"].as_str())
                        .filter(|id| !id.is_empty())
                        .map(str::to_owned);
                    if let Some(token) = token {
                        s.enqueue_due(Job::TokenDetails(token), false, markets::METADATA_TTL);
                    }
                }
            } else {
                let mut visible = Vec::new();
                if let Some(a) = q["visible"].as_array() {
                    for c in a.iter().take(100) {
                        if let Some(c) = c.as_str() {
                            if s.known(c).is_ok() && !visible.iter().any(|x| x == c) {
                                visible.push(c.to_string());
                            }
                        }
                    }
                }
                if q["stats"].as_bool().unwrap_or(false) {
                    for c in &visible {
                        s.enqueue_due(Job::Stats(c.clone()), false, 300_000);
                    }
                }
                o.stats = q["stats"].as_bool().unwrap_or(false);
                o.visible = visible;
            }
            s.owners.insert(owner.into(), o);
        }
        let rebuilt = s.rebuild_subscriptions(e.cfg.max_subscriptions);
        s.subs.expire(t, 1500);
        if let Err(error) = rebuilt {
            s.owners.remove(owner);
            let _ = s.rebuild_subscriptions(e.cfg.max_subscriptions);
            return Err(error);
        }
    }
    e.wake.notify_all();

    if browse_changed {
        let coin = detail.unwrap();
        let db = e.db();
        db.browse(coin)?;
        let list = db.list("hl_browse_history")?;
        e.lock().browse = list;
    }

    let oi = if let Some(coin) = detail {
        let spot = e.lock().is_spot(coin);
        if spot {
            Some(vec![])
        } else {
            Some(e.db().oi(coin, t - DAY, 1440)?)
        }
    } else {
        None
    };
    let s = e.lock();
    let rows = if detail.is_some() {
        vec![]
    } else {
        view::list(&s, &e.cfg, q, t)
    };
    let mut d = match detail {
        Some(coin) => view::detail(&s, &e.cfg, coin, interval, t)?,
        _ => Value::Null,
    };
    if let (Some(obj), Some(oi)) = (d.as_object_mut(), oi) {
        obj.insert("oiHistory".into(), json!(oi));
    }
    let subscriptions: Vec<Value> = s
        .subs
        .entries
        .values()
        .map(|x| json!({"subscription":x.message,"references":x.owners.len()}))
        .collect();
    Ok(json!({
        "rows":rows,"detail":d,
        "connection":s.connection,"live":view::live(&s,t),
        "initialized":s.initialized,
        "errors":s.errors,
        "alerts":s.alerts,"browse":s.browse,"watchlist":s.watchlist,
        "columns":s.settings.get("columns").cloned().unwrap_or(Value::Null),
        "marketColumns":{
            "hip3":s.settings.get("columnsHip3").cloned().unwrap_or(Value::Null),
            "spot":s.settings.get("columnsSpot").cloned().unwrap_or(Value::Null),
            "watch":s.settings.get("columnsWatch").cloned().unwrap_or(Value::Null)
        },
        "markets":s.market_summary(),
        "showDelisted":s.settings.get("showDelisted").and_then(Value::as_bool).unwrap_or(false),
        "displayNames":s.settings.get("displayNames").cloned().unwrap_or(json!({})),
        "config":e.cfg.json(),
        "subscriptions":subscriptions,
        "reconnects":s.reconnects,
        "rateLimit":e.rest.as_ref().map(|r|r.usage()),
        "serverTime":t
    }))
}
