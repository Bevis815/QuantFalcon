// SPDX-License-Identifier: GPL-3.0-only
//! Read-only queries for agents. These queries never connect or create subscriptions.
use super::engine::Engine;
use super::model::*;
use super::view;
use serde_json::{Value, json};

pub const TOOLS: [&str; 7] = [
    "get_hyper_market_list",
    "get_hyper_quote",
    "get_hyper_order_book",
    "get_hyper_recent_trades",
    "get_hyper_klines",
    "get_hyper_funding",
    "get_hyper_market_metrics",
];

pub fn call(e: Option<&Engine>, q: &Value) -> Res<Value> {
    let name = text(q, "name")?;
    if name == "list_tools" {
        return Ok(json!(TOOLS.iter().map(|n| json!({
            "name":n,"readOnly":true,
            "description":match *n {
                "get_hyper_market_list"=>"filters, sort, descending, limit",
                "get_hyper_quote"=>"symbol",
                "get_hyper_order_book"=>"symbol, depth (1-20)",
                "get_hyper_recent_trades"=>"symbol, limit",
                "get_hyper_klines"=>"symbol, interval, limit",
                "get_hyper_funding"=>"symbol, start_time, end_time",
                _=>"symbol"
            }
        })).collect::<Vec<_>>()));
    }
    if !TOOLS.contains(&name) {
        return Err(format!("未知的只读工具: {name}"));
    }
    let e = e.ok_or("Hyperliquid 行情尚未打开")?;
    let a = &q["arguments"];
    let t = now();
    let limit = a["limit"].as_u64().unwrap_or(100).clamp(1, 5000) as usize;
    let units = json!({
        "price":"USD","quantity":"标的数量","notional":"USD",
        "time":"Unix milliseconds UTC","funding":"percent; fundingRaw is the original API decimal",
        "percentage":"percent","timeZone":"UTC"
    });

    if name == "get_hyper_market_list" {
        let mut filter = a.get("filters").cloned().unwrap_or_else(|| json!({}));
        if !filter.is_object() {
            return Err("filters 必须是对象".into());
        }
        if let Some(sort) = a.get("sort") {
            filter["sort"] = sort.clone();
        }
        if let Some(desc) = a.get("descending") {
            filter["descending"] = desc.clone();
        }
        let s = e.lock();
        let rows: Vec<Value> = view::list(&s, &e.cfg, &filter, t)
            .into_iter()
            .take(limit)
            .collect();
        return Ok(json!({"tool":name,"data":rows,"units":units,
            "quality":{"source":if s.pac_synced {"pac"} else {"metaAndAssetCtxs/sqlite"},
            "receivedAtMs":s.last_message,"isStale":!view::live(&s,t)}}));
    }

    let coin = text(a, "symbol")?;
    e.lock().known(coin)?;
    let (data, quality) = match name {
        "get_hyper_quote" => {
            let s = e.lock();
            let r = view::row(&s, &e.cfg, s.known(coin)?, t);
            let q = r["quality"].clone();
            (r, q)
        }
        "get_hyper_order_book" => {
            let s = e.lock();
            let depth = a["depth"].as_u64().unwrap_or(5).clamp(1, 20) as usize;
            match s.books.get(coin) {
                Some(b) => {
                    let mut q = view::quality(&s, t, b.received, Some(b.time), &b.source);
                    if !matches!(b.state.as_str(), "Snapshot" | "Synced") {
                        q["isStale"] = json!(true);
                    }
                    (b.json(depth), q)
                }
                None => (Value::Null, view::quality(&s, t, 0, None, "unavailable")),
            }
        }
        "get_hyper_recent_trades" => {
            let (memory, connected) = {
                let s = e.lock();
                (
                    s.trades.get(coin).cloned().unwrap_or_default(),
                    view::live(&s, t) && s.subs.has("trades", coin, None),
                )
            };
            let from_db = memory.is_empty();
            let mut trades = if from_db {
                let mut v = e.db().trades(coin, limit)?;
                v.reverse();
                v
            } else {
                memory
            };
            if trades.len() > limit {
                trades.drain(..trades.len() - limit);
            }
            let last = trades.last().map(|x| x.time);
            (
                json!(trades.iter().rev().map(Trade::json).collect::<Vec<_>>()),
                json!({"source":if from_db {"sqlite"} else {"hyperliquid trades"},
                "exchangeTimeMs":last,"receivedAtMs":t,"isStale":!connected}),
            )
        }
        "get_hyper_klines" => {
            let interval = a["interval"].as_str().unwrap_or("1d");
            if !INTERVALS.contains(&interval) && interval != "3h" {
                return Err("不支持的周期".into());
            }
            let mut candles = {
                let s = e.lock();
                view::chart_candles(&s, coin, interval, t)
            };
            let mut source = "hyperliquid candles";
            if candles.is_empty() {
                let wire = super::engine::wire_interval(interval);
                let stored = e.db().candles(
                    coin,
                    wire,
                    i64::MAX,
                    match interval {
                        "3h" => limit * 3,
                        "1M" => limit * 31,
                        _ => limit,
                    },
                )?;
                candles = if interval == "3h" {
                    aggregate_3h(&stored)
                } else if interval == "1M" {
                    aggregate_monthly(&stored)
                } else {
                    stored.into_values().collect()
                };
                source = "sqlite";
            }
            if candles.len() > limit {
                candles.drain(..candles.len() - limit);
            }
            let s = e.lock();
            let subscribed = s
                .subs
                .has("candle", coin, Some(super::engine::wire_interval(interval)));
            (
                json!(candles.iter().map(Candle::json).collect::<Vec<_>>()),
                json!({"source":source,"exchangeTimeMs":candles.last().map(|c|c.open_time),
                "receivedAtMs":t,"isStale":source=="sqlite" || !subscribed || !view::live(&s,t)}),
            )
        }
        "get_hyper_funding" if e.lock().is_spot(coin) => {
            return Err("现货交易对没有资金费率".into());
        }
        "get_hyper_funding" => {
            let start = a["start_time"].as_i64().unwrap_or(t - 7 * DAY);
            let end = a["end_time"].as_i64().unwrap_or(t);
            if start > end {
                return Err("开始时间不能晚于结束时间".into());
            }
            let stored = e.db().funding(coin, start, end)?;
            let s = e.lock();
            let mut map: std::collections::BTreeMap<i64, Value> = stored
                .into_iter()
                .filter_map(|v| Some((v["time"].as_i64()?, v)))
                .collect();
            if let Some(f) = s.funding.get(coin) {
                for (time, v) in f.range(start..=end) {
                    map.insert(*time, v.clone());
                }
            }
            let current = s.contexts.get(coin);
            (
                json!({"currentFundingRaw":current.map(|c|c.raw["funding"].clone()),
                "history":map.into_values().collect::<Vec<_>>(),
                "predicted":view::predicted(&s,coin)}),
                json!({"source":"fundingHistory/pac","receivedAtMs":current.map(|c|c.received),
                "isStale":!view::live(&s,t)}),
            )
        }
        "get_hyper_market_metrics" => {
            let s = e.lock();
            let r = view::row(&s, &e.cfg, s.known(coin)?, t);
            let trades = s.trades.get(coin).map(Vec::as_slice).unwrap_or(&[]);
            let q = r["quality"].clone();
            (
                json!({"quote":r,"trades":view::trade_metrics(trades),
                "definitions":{
                    "dailyOi":"当前持仓量减去 UTC 日初采集的持仓量",
                    "currentOi":"最近两次持仓采样之差",
                    "trend":"本地日线 ADX(14)",
                    "fastRise":"配置时间窗口内的成交价变化率",
                    "currentRise":"配置时间窗口内的成交价变化率"
                }}),
                q,
            )
        }
        _ => unreachable!(),
    };
    let key = e.lock().market_key(coin);
    let mut units = units;
    if key.market_type == "spot" {
        let s = e.lock();
        if let Some(i) = s.markets.instruments.get(coin) {
            units["price"] = i.raw["quoteToken"]["name"].clone();
            units["notional"] = i.raw["quoteToken"]["name"].clone();
            units["quantity"] = i.raw["baseToken"]["name"].clone();
        }
    } else if key.market_type == "hip3" {
        let s = e.lock();
        let collateral = s
            .markets
            .dexes
            .get(&key.dex)
            .and_then(|d| d.meta["collateralToken"].as_u64())
            .and_then(|n| u32::try_from(n).ok())
            .and_then(|n| s.markets.tokens.get(&n))
            .map(|t| t.name.clone());
        units["price"] = json!(collateral);
        units["notional"] = json!(collateral);
    }
    Ok(json!({"tool":name,"key":key.json(),"data":data,"units":units,"quality":quality}))
}
