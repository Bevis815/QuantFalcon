// SPDX-License-Identifier: GPL-3.0-only
use super::engine::*;
use super::model::*;
use super::rest_client::Config;
use rust_decimal::Decimal;
use serde_json::{Value, json};
use std::cmp::Ordering;

pub fn window_change(s: &State, coin: &str, t: i64, window: i64, tolerance: i64) -> (Option<Decimal>, Value) {
    let Some(trades) = s.trades.get(coin) else {
        return (None, Value::Null);
    };
    let target = t - window;
    let Some(coverage) = s.trade_coverage.get(coin).copied() else {
        return (None, Value::Null);
    };
    if coverage > target {
        return (None, Value::Null);
    }
    let Some(last) = trades.last() else {
        return (None, Value::Null);
    };
    let idx = trades.partition_point(|x| x.time <= target);
    if idx == 0 {
        return (None, Value::Null);
    }
    let base = &trades[idx - 1];
    let delta = target - base.time;
    let info = json!({"sampleTime":base.time,"sampleDeltaMs":delta,"windowMs":window});
    if delta > tolerance || base.time < coverage {
        return (None, info);
    }
    (change_pct(Some(last.price), Some(base.price)), info)
}

pub fn adx(candles: &[Candle], period: usize) -> Option<Decimal> {
    if period == 0 || candles.len() < period * 2 {
        return None;
    }
    let p = Decimal::from(period as u32);
    let hundred = Decimal::from(100);
    let mut tr = Decimal::ZERO;
    let mut plus = Decimal::ZERO;
    let mut minus = Decimal::ZERO;
    let mut dxs: Vec<Decimal> = Vec::new();
    for i in 1..candles.len() {
        let c = &candles[i];
        let prev = &candles[i - 1];
        let high = c.high.checked_sub(c.low)?;
        let true_range = high
            .max(c.high.checked_sub(prev.close)?.abs())
            .max(c.low.checked_sub(prev.close)?.abs());
        let up = c.high.checked_sub(prev.high)?;
        let down = prev.low.checked_sub(c.low)?;
        let pdm = if up > down && up > Decimal::ZERO { up } else { Decimal::ZERO };
        let mdm = if down > up && down > Decimal::ZERO { down } else { Decimal::ZERO };
        if i <= period {
            tr = tr.checked_add(true_range)?;
            plus = plus.checked_add(pdm)?;
            minus = minus.checked_add(mdm)?;
            if i < period {
                continue;
            }
        } else {
            tr = tr.checked_sub(tr.checked_div(p)?)?.checked_add(true_range)?;
            plus = plus.checked_sub(plus.checked_div(p)?)?.checked_add(pdm)?;
            minus = minus.checked_sub(minus.checked_div(p)?)?.checked_add(mdm)?;
        }
        let dx = if tr.is_zero() {
            Decimal::ZERO
        } else {
            let pdi = plus.checked_mul(hundred)?.checked_div(tr)?;
            let mdi = minus.checked_mul(hundred)?.checked_div(tr)?;
            let sum = pdi.checked_add(mdi)?;
            if sum.is_zero() {
                Decimal::ZERO
            } else {
                pdi.checked_sub(mdi)?.abs().checked_mul(hundred)?.checked_div(sum)?
            }
        };
        dxs.push(dx);
    }
    if dxs.len() < period {
        return None;
    }
    let mut value = dxs[..period]
        .iter()
        .try_fold(Decimal::ZERO, |a, b| a.checked_add(*b))?
        .checked_div(p)?;
    for dx in &dxs[period..] {
        value = value
            .checked_mul(Decimal::from((period - 1) as u32))?
            .checked_add(*dx)?
            .checked_div(p)?;
    }
    Some(value)
}

pub fn live(s: &State, t: i64) -> bool {
    s.connection == "connected" && s.pac_synced && t - s.last_message <= 60_000
}

pub fn quality(s: &State, t: i64, received: i64, exchange: Option<i64>, source: &str) -> Value {
    json!({"exchangeTimeMs":exchange,"receivedAtMs":if received>0 {Some(received)} else {None},
    "source":source,"isStale":!live(s,t) || received==0 || source=="sqlite"})
}

pub fn chart_candles(s: &State, coin: &str, interval: &str, t: i64) -> Vec<Candle> {
    let Some(series) = s.candles.get(&(coin.into(), wire_interval(interval).into())) else {
        return vec![];
    };
    let mut out: Vec<Candle> = if interval == "3h" || interval == "10m" {
        let (mut out, span, unit, source) = if interval == "10m" {
            (aggregate_10m(series), 600_000, 300_000, "5m")
        } else {
            (aggregate_3h(series), 3 * HOUR, HOUR, "1h")
        };
        let start = t.div_euclid(span) * span;
        let current: Vec<&Candle> = series
            .range(start..start + span)
            .map(|(_, c)| c)
            .filter(|c| c.interval == source)
            .collect();
        // Show the forming period when every elapsed source candle is present.
        let elapsed = ((t - start) / unit + 1) as usize;
        if elapsed < (span / unit) as usize
            && current.len() == elapsed
            && current.iter().enumerate().all(|(i, c)| {
                c.open_time == start + i as i64 * unit && c.key == current[0].key
            })
        {
            let volume = current
                .iter()
                .try_fold(Decimal::ZERO, |a, c| a.checked_add(c.volume));
            if let Some(volume) = volume {
                let mut c = current[0].clone();
                c.interval = interval.into();
                c.close_time = start + span - 1;
                c.high = current.iter().map(|x| x.high).max().unwrap();
                c.low = current.iter().map(|x| x.low).min().unwrap();
                c.close = current[current.len() - 1].close;
                c.volume = volume;
                c.count = current.iter().map(|x| x.count).sum();
                c.closed = false;
                c.raw = Value::Array(current.iter().map(|x| x.raw.clone()).collect());
                out.push(c);
            }
        }
        out
    } else if interval == "1M" {
        aggregate_monthly(series)
    } else if interval == "timeshare" {
        let day = t.div_euclid(DAY) * DAY;
        series.range(day..day + DAY).map(|(_, c)| c.clone()).collect()
    } else {
        series.values().cloned().collect()
    };
    for c in &mut out {
        if c.close_time < t {
            c.closed = true;
        }
    }
    out
}

pub fn row(s: &State, cfg: &Config, ins: &Instrument, t: i64) -> Value {
    let coin = ins.key.symbol.as_str();
    let empty = Context::default();
    let c = s.contexts.get(coin).unwrap_or(&empty);
    let mark = c.get("markPx");
    let prev = c.get("prevDayPx");
    let day = t.div_euclid(DAY) * DAY;
    let daily = s.candles.get(&(coin.to_string(), "1d".to_string()));
    let current = daily.and_then(|d| d.get(&day));
    let previous_close = daily
        .and_then(|d| d.get(&(day - DAY)))
        .filter(|c| c.close_time < t)
        .map(|c| c.close);
    let baseline = |interval: &str| -> Option<Decimal> {
        let start = period_start(interval, t)?;
        daily?.get(&(start - DAY)).map(|c| c.close)
    };
    let oi = c.get("openInterest");
    let oi_state = s.oi.get(coin);
    let daily_oi = oi_state.and_then(|o| {
        if o.day != day {
            return None;
        }
        let (time, value) = o.first?;
        if time < day || time - day > cfg.oi_interval_ms.min(60_000) {
            return None;
        }
        sub(oi, Some(value))
    });
    let current_oi = oi_state.and_then(|o| sub(Some(o.latest?.1), Some(o.previous?.1)));
    let (fast, fast_info) = window_change(s, coin, t, cfg.fast_window_ms, cfg.sample_tolerance_ms);
    let (speed, speed_info) = window_change(s, coin, t, cfg.current_window_ms, cfg.sample_tolerance_ms);
    let bbo = s.bbo.get(coin);
    let last = s.trades.get(coin).and_then(|x| x.last());
    let trend = daily.and_then(|d| {
        let v: Vec<Candle> = d.values().rev().take(100).rev().cloned().collect();
        adx(&v, 14)
    });
    let name = s
        .settings
        .get("displayNames")
        .and_then(|m| m.get(coin))
        .and_then(Value::as_str)
        .unwrap_or(coin);
    let open = current.map(|c| c.open);
    let high = current.map(|c| c.high);
    let low = current.map(|c| c.low);
    let mut out = json!({
        "key":ins.key.id(),"symbol":coin,"name":name,"exchange":"Hyperliquid",
        "assetIndex":ins.asset_index,"szDecimals":ins.sz_decimals,"maxLeverage":ins.max_leverage,
        "isDelisted":ins.is_delisted,
        "last":ds(mark),"priceBasis":"markPx",
        "lastTrade":ds(last.map(|x|x.price)),"lastTradeTime":last.map(|x|x.time),
        "markPx":ds(mark),"midPx":ds(c.get("midPx")),"oraclePx":ds(c.get("oraclePx")),
        "prevDayPx":ds(prev),"change":ds(sub(mark,prev)),"changePct":ds(change_pct(mark,prev)),
        "dayBaseVlm":ds(c.get("dayBaseVlm")),"dayNtlVlm":ds(c.get("dayNtlVlm")),
        "openInterest":ds(oi),"oiNotional":ds(mul(oi,mark)),
        "funding":ds(pct(c.get("funding"))),"fundingRaw":c.raw.get("funding").cloned().unwrap_or(Value::Null),
        "premium":ds(pct(c.get("premium"))),
        "bid":ds(bbo.and_then(|b|b.bid.as_ref()).map(|l|l.price)),
        "bidSize":ds(bbo.and_then(|b|b.bid.as_ref()).map(|l|l.size)),
        "ask":ds(bbo.and_then(|b|b.ask.as_ref()).map(|l|l.price)),
        "askSize":ds(bbo.and_then(|b|b.ask.as_ref()).map(|l|l.size)),
        "open":ds(open),"high":ds(high),"low":ds(low),"previousClose":ds(previous_close)
    });
    let extra = json!({
        "weekChange":ds(change_pct(mark,baseline("1w"))),"monthChange":ds(change_pct(mark,baseline("1M"))),
        "amplitude":ds(if open.is_some_and(|o|o>Decimal::ZERO){pct(div(sub(high,low),open))}else{None}),
        "trend":ds(trend),"dailyOi":ds(daily_oi),"currentOi":ds(current_oi),
        "oiSampleTime":oi_state.and_then(|o|o.latest).map(|x|x.0),
        "oiPreviousSampleTime":oi_state.and_then(|o|o.previous).map(|x|x.0),
        "oiDayBaselineTime":oi_state.and_then(|o|o.first).map(|x|x.0),
        "speculation":ds(if oi.is_some_and(|o|o>Decimal::ZERO){div(c.get("dayBaseVlm"),oi)}else{None}),
        "fastRise":ds(fast),"currentRise":ds(speed),"fastRiseSample":fast_info,"currentRiseSample":speed_info,
        "watch":s.watchlist.iter().any(|w|w==coin),
        "quality":quality(s,t,c.received,c.exchange_time,&c.source)
    });
    if let (Some(a), Value::Object(b)) = (out.as_object_mut(), extra) {
        a.extend(b);
    }
    if ins.key.market_type != "perp" {
        extend_market_row(s, ins, t, &mut out);
    }
    out
}

fn extend_market_row(s: &State, ins: &Instrument, t: i64, out: &mut Value) {
    let coin = ins.key.symbol.as_str();
    let custom = s
        .settings
        .get("displayNames")
        .and_then(|m| m.get(coin))
        .and_then(Value::as_str);
    let c = s.contexts.get(coin);
    let last = s.trades.get(coin).and_then(|x| x.last());
    out["marketType"] = json!(ins.key.market_type);
    out["apiCoin"] = json!(coin);
    out["dex"] = json!(ins.key.dex);
    out["lastTradeSize"] = ds(last.map(|x| x.size));

    let mut bid = s.bbo.get(coin).and_then(|b| b.bid.as_ref()).map(|l| l.price);
    let mut ask = s.bbo.get(coin).and_then(|b| b.ask.as_ref()).map(|l| l.price);
    if !s.bbo.contains_key(coin) {
        if let Some(b) = s.books.get(coin) {
            if matches!(b.state.as_str(), "Snapshot" | "Synced") {
                bid = b.bids.first().map(|l| l.price);
                ask = b.asks.first().map(|l| l.price);
                out["bid"] = ds(bid);
                out["ask"] = ds(ask);
                out["bidSize"] = ds(b.bids.first().map(|l| l.size));
                out["askSize"] = ds(b.asks.first().map(|l| l.size));
            }
        }
    }
    out["spread"] = ds(sub(ask, bid));
    out["status"] = json!(if ins.is_delisted == Some(true) {
        "已下架"
    } else {
        "正常"
    });

    if ins.key.market_type == "hip3" {
        let short = super::hip3::short_name(&ins.key.dex, coin);
        let annotation = s
            .markets
            .details
            .get(&format!("annotation:{coin}"))
            .or_else(|| s.markets.annotations.get(coin));
        let display = custom.unwrap_or(short);
        out["market"] = json!("HIP-3");
        out["name"] = json!(display);
        out["shortName"] = json!(short);
        out["dexName"] = json!(
            s.markets
                .dexes
                .get(&ins.key.dex)
                .and_then(|d| d.full_name.clone())
                .unwrap_or_else(|| ins.key.dex.clone())
        );
        out["category"] = json!(s.category(coin).unwrap_or_else(|| "未分类".into()));
        out["description"] = annotation
            .map(|a| a["description"].clone())
            .unwrap_or(Value::Null);
        out["keywords"] = s
            .markets
            .annotations
            .get(coin)
            .and_then(|a| a.get("keywords"))
            .cloned()
            .or_else(|| annotation.and_then(|a| a.get("keywords")).cloned())
            .unwrap_or(Value::Null);
        out["priceSource"] = json!("标记价");
        let collateral = s
            .markets
            .dexes
            .get(&ins.key.dex)
            .and_then(|d| d.meta["collateralToken"].as_u64());
        out["collateralName"] = json!(
            collateral
                .and_then(|n| u32::try_from(n).ok())
                .and_then(|n| s.markets.tokens.get(&n))
                .map(|t| t.name.clone())
        );
        let synced = s
            .markets
            .dexes
            .get(&ins.key.dex)
            .is_some_and(|d| d.active && d.synced);
        if !synced {
            out["quality"]["isStale"] = json!(true);
        }
    } else if ins.key.market_type == "spot" {
        let base = &ins.raw["baseToken"];
        let quote = &ins.raw["quoteToken"];
        let display = ins.raw["displaySymbol"].as_str().unwrap_or(coin);
        out["market"] = json!("SPOT");
        out["name"] = json!(custom.unwrap_or(display));
        out["displaySymbol"] = json!(display);
        out["pairIndex"] = json!(ins.asset_index);
        out["base"] = base["name"].clone();
        out["quote"] = quote["name"].clone();
        out["baseTokenIndex"] = base["tokenIndex"].clone();
        out["quoteTokenIndex"] = quote["tokenIndex"].clone();
        out["baseTokenId"] = base["tokenId"].clone();
        out["quoteTokenId"] = quote["tokenId"].clone();
        out["precision"] = json!(format!(
            "{}/{}",
            base["szDecimals"].as_u64().map(|v| v.to_string()).unwrap_or_else(|| "--".into()),
            quote["szDecimals"].as_u64().map(|v| v.to_string()).unwrap_or_else(|| "--".into())
        ));
        out["canonical"] = json!(match ins.raw["isCanonical"].as_bool() {
            Some(true) => "规范",
            Some(false) => "非规范",
            None => "--",
        });

        let mid = c.and_then(|c| c.get("midPx"));
        let spot_price = c.and_then(|c| c.get("markPx"));
        let (current, basis, source) = if let Some(tr) = last {
            (Some(tr.price), "lastTrade", "最新成交")
        } else if mid.is_some() {
            (mid, "midPx", "中间价")
        } else if spot_price.is_some() {
            (spot_price, "spotMarkPx", "现货参考价")
        } else {
            (None, "", "--")
        };
        let prev = c.and_then(|c| c.get("prevDayPx"));
        out["last"] = ds(current);
        out["priceBasis"] = json!(basis);
        out["priceSource"] = json!(source);
        out["change"] = ds(sub(current, prev));
        out["changePct"] = ds(change_pct(current, prev));
        out["spotPrice"] = ds(spot_price);
        out["markPx"] = Value::Null;
        for field in [
            "oraclePx",
            "openInterest",
            "oiNotional",
            "funding",
            "fundingRaw",
            "premium",
            "maxLeverage",
            "dailyOi",
            "currentOi",
            "speculation",
        ] {
            out[field] = Value::Null;
        }

        let daily = s.candles.get(&(coin.to_string(), "1d".to_string()));
        for (field, interval) in [("weekChange", "1w"), ("monthChange", "1M")] {
            let baseline = period_start(interval, t)
                .and_then(|start| daily.and_then(|d| d.get(&(start - DAY))))
                .map(|c| c.close);
            out[field] = ds(change_pct(current, baseline));
        }
        out["exchangeDayBaseVlm"] = ds(c.and_then(|c| c.get("dayBaseVlm")));
        let volume = s
            .markets
            .volumes
            .get(coin)
            .map(|v| v.json(t))
            .unwrap_or_else(|| super::spot::SpotVolume::new().json(t));
        out["dayBaseVlm"] = volume["volume"].clone();
        out["volumeCoverageSeconds"] = volume["coverageSeconds"].clone();
        out["volumeComplete"] = volume["complete"].clone();
        out["circulatingSupply"] = c
            .and_then(|c| c.raw.get("circulatingSupply"))
            .cloned()
            .unwrap_or(Value::Null);
        out["totalSupply"] = c
            .and_then(|c| c.raw.get("totalSupply"))
            .cloned()
            .unwrap_or(Value::Null);
        if !s.markets.sac_synced {
            out["quality"]["isStale"] = json!(true);
        }
    }
}

pub fn list(s: &State, cfg: &Config, q: &Value, t: i64) -> Vec<Value> {
    let search = q["search"].as_str().unwrap_or("").to_lowercase();
    let mode = q["mode"].as_str().unwrap_or("perp");
    let include_delisted = q["includeDelisted"]
        .as_bool()
        .unwrap_or_else(|| s.settings.get("showDelisted").and_then(Value::as_bool).unwrap_or(false));
    let filter = |field: &str| q[field].as_str().unwrap_or("");
    let watch_only = q["watchOnly"].as_bool().unwrap_or(false);
    let candidates: Vec<&Instrument> = match mode {
        "hip3" | "spot" => s
            .markets
            .instruments
            .values()
            .filter(|i| i.key.market_type == mode)
            .collect(),
        "watch" | "browse" => s
            .instruments
            .iter()
            .filter(|i| is_main(i))
            .chain(s.markets.instruments.values())
            .collect(),
        _ => s.instruments.iter().filter(|i| is_main(i)).collect(),
    };
    let mut candidates = candidates;
    if mode == "spot" {
        candidates.sort_by_key(|i| i.asset_index);
    } else if mode == "hip3" {
        let order: std::collections::HashMap<&str, usize> = s
            .markets
            .dex_order
            .iter()
            .enumerate()
            .map(|(n, d)| (d.as_str(), n))
            .collect();
        candidates.sort_by_key(|i| {
            (
                order.get(i.key.dex.as_str()).copied().unwrap_or(usize::MAX),
                i.asset_index,
            )
        });
    }
    let mut rows: Vec<Value> = candidates
        .into_iter()
        .filter(|i| match mode {
            "watch" => s.watchlist.contains(&i.key.symbol),
            "browse" => s.browse.contains(&i.key.symbol),
            _ => include_delisted || i.is_delisted != Some(true),
        })
        .filter(|i| !watch_only || s.watchlist.contains(&i.key.symbol))
        .map(|i| row(s, cfg, i, t))
        .filter(|r| {
            let matches = |request: &str, field: &str| {
                let wanted = filter(request);
                wanted.is_empty() || r[field].as_str() == Some(wanted)
            };
            matches("dex", "dex")
                && matches("category", "category")
                && matches("base", "base")
                && matches("quote", "quote")
                && matches("canonical", "canonical")
                && matches("marketType", "marketType")
        })
        .filter(|r| {
            search.is_empty()
                || r["symbol"].as_str().unwrap_or("").to_lowercase().contains(&search)
                || r["name"].as_str().unwrap_or("").to_lowercase().contains(&search)
                || (r.get("marketType").is_some()
                    && ["displaySymbol", "shortName", "dexName", "category", "base", "quote", "description"]
                        .iter()
                        .any(|f| r[*f].as_str().unwrap_or("").to_lowercase().contains(&search)))
                || r["keywords"].as_array().is_some_and(|a| {
                    a.iter()
                        .any(|k| k.as_str().unwrap_or("").to_lowercase().contains(&search))
                })
        })
        .filter(|r| {
            let check = |field: &str, bound: &str, min: bool| -> bool {
                let Some(b) = q[bound].as_str().filter(|x| !x.is_empty()).and_then(|x| dec(x).ok()) else {
                    return true;
                };
                get(r, field).is_some_and(|v| if min { v >= b } else { v <= b })
            };
            check("changePct", "minChangePct", true)
                && check("changePct", "maxChangePct", false)
                && check("dayNtlVlm", "minVolume", true)
        })
        .collect();
    if mode == "browse" {
        rows.sort_by_key(|r| {
            s.browse
                .iter()
                .position(|c| Some(c.as_str()) == r["symbol"].as_str())
                .unwrap_or(usize::MAX)
        });
    }
    if let Some(sort) = q["sort"].as_str().filter(|x| !x.is_empty()) {
        let desc = q["descending"].as_bool().unwrap_or(false);
        rows.sort_by(|a, b| {
            let av = &a[sort];
            let bv = &b[sort];
            if av.is_null() || bv.is_null() {
                return match (av.is_null(), bv.is_null()) {
                    (true, true) => Ordering::Equal,
                    (true, false) => Ordering::Greater,
                    _ => Ordering::Less,
                };
            }
            let order = if matches!(
                sort,
                "symbol"
                    | "name"
                    | "exchange"
                    | "dex"
                    | "market"
                    | "category"
                    | "base"
                    | "quote"
                    | "canonical"
                    | "priceSource"
                    | "precision"
                    | "status"
            ) {
                av.as_str().unwrap_or("").cmp(bv.as_str().unwrap_or(""))
            } else {
                let parse = |v: &Value| {
                    v.as_str()
                        .and_then(|x| dec(x).ok())
                        .or_else(|| v.as_i64().map(Decimal::from))
                };
                match (parse(av), parse(bv)) {
                    (Some(x), Some(y)) => x.cmp(&y),
                    _ => Ordering::Equal,
                }
            };
            if desc { order.reverse() } else { order }
        });
    }
    rows
}

pub fn trade_metrics(trades: &[Trade]) -> Value {
    let mut buy = Some(Decimal::ZERO);
    let mut sell = Some(Decimal::ZERO);
    let mut buy_n = Some(Decimal::ZERO);
    let mut sell_n = Some(Decimal::ZERO);
    for tr in trades {
        let n = tr.price.checked_mul(tr.size);
        match tr.side.as_str() {
            "B" => {
                buy = buy.zip(Some(tr.size)).and_then(|(a, b)| a.checked_add(b));
                buy_n = buy_n.zip(n).and_then(|(a, b)| a.checked_add(b));
            }
            "A" => {
                sell = sell.zip(Some(tr.size)).and_then(|(a, b)| a.checked_add(b));
                sell_n = sell_n.zip(n).and_then(|(a, b)| a.checked_add(b));
            }
            _ => {}
        }
    }
    json!({"buyVolume":ds(buy),"sellVolume":ds(sell),"buyNotional":ds(buy_n),"sellNotional":ds(sell_n),
    "count":trades.len(),"from":trades.first().map(|t|t.time),"to":trades.last().map(|t|t.time),
    "scope":"本地已采集的逐笔成交"})
}

pub fn predicted(s: &State, coin: &str) -> Value {
    let Some(a) = s.predicted.as_array() else {
        return json!([]);
    };
    for item in a {
        if item[0].as_str() == Some(coin) {
            let rows: Vec<Value> = item[1]
                .as_array()
                .map(|venues| {
                    venues
                        .iter()
                        .map(|v| {
                            json!({"venue":v[0],"fundingRate":v[1]["fundingRate"],
                            "fundingPct":ds(pct(get(&v[1],"fundingRate"))),
                            "nextFundingTime":v[1]["nextFundingTime"],
                            "fundingIntervalHours":v[1]["fundingIntervalHours"]})
                        })
                        .collect()
                })
                .unwrap_or_default();
            return Value::Array(rows);
        }
    }
    json!([])
}

type IndicatorInput = (i64, Decimal, Decimal, Decimal);

struct DetailIndicators {
    coin: String,
    interval: String,
    input: Vec<IndicatorInput>,
    ma: Vec<Value>,
    trend: Value,
}

thread_local! {
    static DETAIL_INDICATORS: std::cell::RefCell<Vec<DetailIndicators>> = const { std::cell::RefCell::new(Vec::new()) };
}

fn detail_indicators(coin: &str, interval: &str, candles: &[Candle]) -> (Vec<Value>, Value) {
    let input: Vec<IndicatorInput> = candles
        .iter()
        .map(|c| (c.open_time, c.high, c.low, c.close))
        .collect();
    if let Some(cached) = DETAIL_INDICATORS.with(|cache| {
        cache
            .borrow()
            .iter()
            .find(|c| c.coin == coin && c.interval == interval && c.input == input)
            .map(|c| (c.ma.clone(), c.trend.clone()))
    }) {
        return cached;
    }
    let mut sum: Option<Decimal> = None;
    let ma: Vec<Value> = (0..candles.len())
        .map(|i| {
            if i < 19 {
                Value::Null
            } else {
                sum = if i == 19 {
                    candles[..=i]
                        .iter()
                        .try_fold(Decimal::ZERO, |a, c| a.checked_add(c.close))
                } else {
                    sum.and_then(|s| s.checked_sub(candles[i - 20].close))
                        .and_then(|s| s.checked_add(candles[i].close))
                };
                ds(div(sum, Some(Decimal::from(20))))
            }
        })
        .collect();
    let trend = ds(adx(candles, 14));
    DETAIL_INDICATORS.with(|cache| {
        let mut cache = cache.borrow_mut();
        cache.retain(|c| !(c.coin == coin && c.interval == interval));
        if cache.len() >= 4 {
            cache.remove(0);
        }
        cache.push(DetailIndicators {
            coin: coin.into(),
            interval: interval.into(),
            input,
            ma: ma.clone(),
            trend: trend.clone(),
        });
    });
    (ma, trend)
}

pub fn detail(s: &State, cfg: &Config, coin: &str, interval: &str, t: i64) -> Res<Value> {
    let ins = s.known(coin)?;
    let market_meta = if ins.key.market_type == "hip3" {
        s.markets
            .dexes
            .get(&ins.key.dex)
            .map(|d| &d.meta)
            .unwrap_or(&Value::Null)
    } else if ins.key.market_type == "spot" {
        &Value::Null
    } else {
        &s.meta
    };
    let candles = chart_candles(s, coin, interval, t);
    let trades = s.trades.get(coin).cloned().unwrap_or_default();
    let margin = ins.margin_table_id.and_then(|id| {
        market_meta["marginTables"]
            .as_array()?
            .iter()
            .find(|m| m[0].as_u64() == Some(id as u64))
            .map(|m| m[1].clone())
            // Ids below 50 are reserved for single-tier tables whose leverage equals the id; meta omits them.
            .or_else(|| {
                (1..50).contains(&id).then(|| {
                    json!({"description":"","marginTiers":[{"lowerBound":"0.0","maxLeverage":id}]})
                })
            })
    });
    let mut cumulative_v = Decimal::ZERO;
    let mut cumulative_n = Decimal::ZERO;
    let averages: Vec<Value> = if interval == "timeshare" {
        candles
            .iter()
            .map(|c| {
                let typical = c
                    .high
                    .checked_add(c.low)
                    .and_then(|x| x.checked_add(c.close))
                    .and_then(|x| x.checked_div(Decimal::from(3)));
                if let (Some(v), Some(n)) = (
                    cumulative_v.checked_add(c.volume),
                    typical
                        .and_then(|p| p.checked_mul(c.volume))
                        .and_then(|n| cumulative_n.checked_add(n)),
                ) {
                    cumulative_v = v;
                    cumulative_n = n;
                }
                ds(div(Some(cumulative_n), Some(cumulative_v)))
            })
            .collect()
    } else {
        vec![]
    };
    let (ma, trend) = detail_indicators(coin, interval, &candles);
    let last = trades.last().map(|x| x.price);
    let prev = s.contexts.get(coin).and_then(|c| c.get("prevDayPx"));
    let book = s.books.get(coin).map(|b| {
        let mut v = b.json(5);
        v["isStale"] = json!(!live(s, t) || !matches!(b.state.as_str(), "Snapshot" | "Synced"));
        v
    });
    let funding: Vec<Value> = s
        .funding
        .get(coin)
        .map(|f| {
            f.values()
                .rev()
                .take(168)
                .rev()
                .map(|v| {
                    json!({"time":v["time"],"fundingRate":v["fundingRate"],
                    "fundingPct":ds(pct(get(v,"fundingRate"))),"premium":v["premium"]})
                })
                .collect()
        })
        .unwrap_or_default();
    let loading = s
        .queued
        .iter()
        .chain(s.running.iter())
        .any(|j| matches!(j, Job::Candles{coin:c,..} if c==coin));
    let mut result = json!({
        "instrument":ins.json(),"quote":row(s,cfg,ins,t),
        "lastTradeChange":ds(sub(last,prev)),"lastTradeChangePct":ds(change_pct(last,prev)),
        "interval":interval,"candles":candles.iter().map(Candle::json).collect::<Vec<_>>(),
        "ma20":ma,"averages":averages,"adx14":trend,
        "book":book,"trades":trades.iter().rev().take(100).map(Trade::json).collect::<Vec<_>>(),
        "tradeMetrics":trade_metrics(&trades),"funding":funding,"predictedFundings":predicted(s,coin),
        "marginTable":margin,"collateralToken":market_meta["collateralToken"],
        "loading":loading
    });
    if ins.key.market_type != "spot" {
        let ctx = s.contexts.get(coin);
        let mark = ctx.and_then(|c| c.get("markPx"));
        let oracle = ctx.and_then(|c| c.get("oraclePx"));
        result["impactPxs"] = ctx
            .map(|c| c.json()["impactPxs"].clone())
            .unwrap_or(Value::Null);
        result["markOracleDiff"] = ds(sub(mark, oracle));
        result["markOracleDiffPct"] = ds(change_pct(mark, oracle));
        result["avgPx"] = ds(ctx.and_then(|c| c.average_price()));
        result["predictedAtMs"] = s.settings.get("predictedAt").cloned().unwrap_or(Value::Null);
        result["exchangeMidPx"] = result["quote"]["midPx"].clone();
        result["bookMidPx"] = s
            .books
            .get(coin)
            .filter(|b| matches!(b.state.as_str(), "Snapshot" | "Synced" | "RestSnapshot"))
            .and_then(|b| {
                let bid = b.bids.first()?.price;
                let ask = b.asks.first()?.price;
                Some(ds(add(bid, ask).and_then(|sum| sum.checked_div(Decimal::from(2)))))
            })
            .unwrap_or(Value::Null);
        let received = ctx.map(|c| c.received).unwrap_or(0);
        let source = ctx.map(|c| c.source.as_str()).unwrap_or("");
        result["infoUpdatedAtMs"] = if received > 0 {
            json!(received)
        } else {
            Value::Null
        };
        result["infoQuality"] = quality(s, t, received, ctx.and_then(|c| c.exchange_time), source);
        result["collateralName"] = json!(
            market_meta["collateralToken"]
                .as_u64()
                .and_then(|n| u32::try_from(n).ok())
                .and_then(|n| s.markets.tokens.get(&n))
                .map(|token| token.name.clone())
        );
    }
    if ins.key.market_type != "perp" {
        if let Some(b) = s.books.get(coin) {
            let mut full = b.json(20);
            full["isStale"] = result["book"]["isStale"].clone();
            result["fullBook"] = full;
        }
        if ins.key.market_type == "hip3" {
            let d = s.markets.dexes.get(&ins.key.dex);
            result["dexInfo"] = d.map(|d| d.json()).unwrap_or(Value::Null);
            result["dexDetails"] = s
                .markets
                .details
                .get(&format!("dex:{}", ins.key.dex))
                .cloned()
                .unwrap_or(Value::Null);
            result["predictedFundings"] = json!([]);
            result["instrument"]["marginMode"] = json!(ins.margin_mode);
            let lookup = |field: &str| -> Value {
                d.and_then(|d| d.raw[field].as_array())
                    .and_then(|a| a.iter().find(|p| p[0].as_str() == Some(coin)))
                    .map(|p| p[1].clone())
                    .unwrap_or(Value::Null)
            };
            result["fundingMultiplier"] = lookup("assetToFundingMultiplier");
            result["streamingOiCap"] = lookup("assetToStreamingOiCap");
            result["impactPxs"] = s
                .contexts
                .get(coin)
                .map(|c| c.json()["impactPxs"].clone())
                .unwrap_or(Value::Null);
        } else {
            result["baseToken"] = ins.raw["baseToken"].clone();
            result["quoteToken"] = ins.raw["quoteToken"].clone();
            result["tokenDetails"] = ins.raw["baseToken"]["tokenId"]
                .as_str()
                .and_then(|id| s.markets.details.get(&format!("token:{id}")))
                .cloned()
                .unwrap_or(Value::Null);
            result["instrument"]["marginMode"] = Value::Null;
            result["funding"] = json!([]);
            result["predictedFundings"] = json!([]);
        }
    }
    Ok(result)
}
