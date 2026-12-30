// SPDX-License-Identifier: GPL-3.0-only
use super::engine::*;
use super::model::*;
use super::protocol::*;
use super::rest_client::*;
use super::storage::*;
use super::{dispatch, tools, view};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use rust_decimal::Decimal;
use serde_json::{Value, json};
use std::collections::{BTreeSet, HashMap};
use std::io::Write as _;
use std::path::PathBuf;
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

const CAPTURED: i64 = 1_798_445_670_000;

fn fixture_interval(i: &str) -> &str {
    if i == "1M" { "monthly" } else { i }
}

fn fixture(name: &str) -> Value {
    let p = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("fixtures/hyperliquid/2026-12-28")
        .join(format!("{name}.json"));
    let s = std::fs::read_to_string(&p).unwrap_or_else(|e| panic!("{}: {e}", p.display()));
    serde_json::from_str(&s).unwrap()
}

fn encode(v: &Value) -> Value {
    let mut e = flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::default());
    e.write_all(v.to_string().as_bytes()).unwrap();
    json!(STANDARD.encode(e.finish().unwrap()))
}

fn d(s: &str) -> Decimal {
    dec(s).unwrap()
}

struct FixtureApi {
    live: bool,
    calls: Mutex<Vec<Value>>,
}

impl Transport for FixtureApi {
    fn info(&self, body: Value) -> Res<Value> {
        self.calls.lock().unwrap().push(body.clone());
        let kind = body["type"].as_str().unwrap();
        match kind {
            "metaAndAssetCtxs" => {
                assert_eq!(body["dex"], "");
                Ok(fixture("rest-metaAndAssetCtxs"))
            }
            "candleSnapshot" => {
                let i = fixture_interval(body["req"]["interval"].as_str().unwrap());
                let p = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                    .join(format!("fixtures/hyperliquid/2026-12-28/rest-candleSnapshot-{i}.json"));
                if p.exists() {
                    let mut v = fixture(&format!("rest-candleSnapshot-{i}"));
                    if self.live {
                        for c in v.as_array_mut().unwrap() {
                            c["s"] = body["req"]["coin"].clone();
                        }
                    }
                    Ok(v)
                } else {
                    Ok(json!([]))
                }
            }
            "l2Book" => Ok(fixture("rest-l2Book")),
            "recentTrades" => Ok(fixture("rest-recentTrades")),
            "fundingHistory" => Ok(fixture("rest-fundingHistory")),
            "predictedFundings" => Ok(fixture("rest-predictedFundings")),
            _ => Err(format!("unexpected request {kind}")),
        }
    }
}

fn make_engine(db: Db) -> Engine {
    let api = Arc::new(FixtureApi {
        live: false,
        calls: Mutex::new(vec![]),
    });
    let e = Engine {
        state: Mutex::new(State::new()),
        db: Mutex::new(db),
        api,
        rest: None,
        cfg: Config::load(),
        wake: Condvar::new(),
    };
    e.refresh_market().unwrap();
    e
}

fn memory_engine() -> Engine {
    make_engine(Db::init(rusqlite::Connection::open_in_memory().unwrap()).unwrap())
}

fn market() -> State {
    let mut s = State::new();
    s.install_market(&fixture("rest-metaAndAssetCtxs"), CAPTURED).unwrap();
    s
}

fn open(e: &Engine, owner: &str, coin: &str, interval: &str) -> Value {
    dispatch(e, "view", &json!({"owner":owner,"detail":coin,"interval":interval})).unwrap()
}

#[test]
fn metadata_maps_by_index_and_filters_delisted() {
    let mut s = market();
    let v = fixture("rest-metaAndAssetCtxs");
    let u = v[0]["universe"].as_array().unwrap();
    assert_eq!(s.instruments.len(), u.len());
    for (i, item) in u.iter().enumerate() {
        let name = item["name"].as_str().unwrap();
        assert_eq!(s.instruments[i].key.symbol, name);
        assert_eq!(s.instruments[i].asset_index as usize, i);
        assert_eq!(s.contexts[name].get("markPx"), get(&v[1][i], "markPx"));
    }
    let cfg = Config::load();
    let rows = view::list(&s, &cfg, &json!({}), CAPTURED);
    let delisted = u.iter().filter(|x| x["isDelisted"] == true).count();
    assert_eq!(rows.len(), u.len() - delisted);
    assert_eq!(
        view::list(&s, &cfg, &json!({"includeDelisted":true}), CAPTURED).len(),
        u.len()
    );

    let mut bad = v.clone();
    bad[1].as_array_mut().unwrap().pop();
    assert!(s.install_market(&bad, CAPTURED).is_err());
    assert!(s.errors.contains_key("metadata"));
    assert_eq!(s.instruments.len(), u.len());

    let small = json!([
        {"universe":[
            {"name":"kPEPE","szDecimals":0,"maxLeverage":10},
            {"name":"xyz:TSLA","szDecimals":2,"maxLeverage":5},
            {"name":"OLD","szDecimals":1,"maxLeverage":3,"isDelisted":true}
        ]},
        [{"markPx":"1.5","prevDayPx":"0","midPx":null,"premium":null},{"markPx":"2"},{"markPx":"3"}]
    ]);
    assert!(s.install_market(&small, CAPTURED).unwrap());
    let rows = view::list(&s, &cfg, &json!({}), CAPTURED);
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0]["symbol"], "kPEPE");
    assert_eq!(rows[0]["key"], "hyperliquid|perp||kPEPE");
    assert!(rows[0]["dayBaseVlm"].is_null());
    assert!(rows[0]["speculation"].is_null());
    assert!(rows[0]["changePct"].is_null());
    assert!(rows[0]["midPx"].is_null());
    assert_eq!(s.instruments[0].is_delisted, None);
    assert!(s.known("xyz:TSLA").is_err());
    assert!(s.known("KPEPE").is_err());
}

#[test]
fn decimals_preserve_precision() {
    let x = "2844644903.6811676025";
    assert_eq!(d(x).to_string(), x);
    assert_eq!(d("0.1") + d("0.2"), d("0.3"));
    for bad in ["", "NaN", "inf", "1e3", "1.", ".5", "1.2.3"] {
        assert!(dec(bad).is_err(), "{bad}");
    }
    assert_eq!(change_pct(Some(d("110")), Some(d("100"))), Some(d("10")));
    assert_eq!(change_pct(Some(d("110")), Some(d("0"))), None);
    assert_eq!(change_pct(Some(d("110")), Some(d("-1"))), None);
}

#[test]
fn pac_replays_mainnet_snapshot_and_deltas() {
    let mut s = market();
    let msgs = fixture("ws-pac");
    let mut expected: HashMap<String, Value> = HashMap::new();
    for (coin, c) in &s.contexts {
        let mut e = json!({});
        for field in ["premium", "impactPxs"] {
            if let Some(v) = c.raw.get(field) {
                e[field] = v.clone();
            }
        }
        expected.insert(coin.clone(), e);
    }
    for (n, m) in msgs.as_array().unwrap().iter().enumerate() {
        let decoded = decode(&m["data"]).unwrap();
        let main = decoded
            .as_array()
            .unwrap()
            .iter()
            .find(|p| p[0] == "")
            .unwrap()[1]
            .as_array()
            .unwrap()
            .clone();
        for (i, row) in main.iter().enumerate() {
            let e = expected
                .entry(s.instruments[i].key.symbol.clone())
                .or_insert_with(|| json!({}));
            for (k, v) in row.as_object().unwrap() {
                e[k] = v.clone();
            }
        }
        s.handle_ws(m, CAPTURED + n as i64, false).unwrap();
        assert!(s.pac_synced);
        for (coin, e) in &expected {
            assert_eq!(&s.contexts[coin].raw, e, "{coin}");
        }
    }
    assert!(s.contexts.keys().all(|k| !k.contains(':')));

    let mut delta = vec![json!({}); s.instruments.len()];
    let btc = s.index["BTC"];
    let eth = s.index["ETH"];
    let before_eth = s.contexts["ETH"].raw.clone();
    let before_btc = s.contexts["BTC"].raw.clone();
    delta[btc] = json!({"markPx":"50000.123","midPx":null});
    s.apply_pac(
        &encode(&json!([["xyz",[{"markPx":"1"}]],["",delta]])),
        CAPTURED + 10,
    )
    .unwrap();
    assert_eq!(s.contexts["BTC"].get("markPx"), Some(d("50000.123")));
    assert_eq!(s.contexts["BTC"].get("midPx"), None);
    assert_eq!(s.contexts["BTC"].raw["funding"], before_btc["funding"]);
    assert_eq!(s.contexts[&s.instruments[eth].key.symbol].raw, before_eth);

    s.disconnected(CAPTURED + 20, "test");
    assert!(!s.pac_synced);
    s.handle_ws(&msgs[0], CAPTURED + 30, false).unwrap();
    let first = decode(&msgs[0]["data"]).unwrap();
    let main = first.as_array().unwrap().iter().find(|p| p[0] == "").unwrap();
    let mut restored = main[1][btc].clone();
    let rest = fixture("rest-metaAndAssetCtxs");
    for field in ["premium", "impactPxs"] {
        restored[field] = rest[1][btc][field].clone();
    }
    assert_eq!(s.contexts["BTC"].raw, restored);

    assert!(s.apply_pac(&encode(&json!([["", []]])), CAPTURED + 40).is_err());
    assert!(s.force_reconnect);
}

#[test]
fn official_compression_sample_decodes() {
    let sample = json!("q1ZyCnFWsqpWyk0syg6oULJSsjQ3NTDQM1Wq1VFyDfFAkTI2MzXQMwJLVVRWWfmFuTiiyBuamOoZKdXWAgA=");
    assert_eq!(
        decode(&sample).unwrap(),
        json!({"BTC":{"markPx":"97500.5"},"ETH":{"markPx":"3650.25"},"xyz:NVDA":{"markPx":"145.2"}})
    );
    assert!(decode(&json!("not base64!")).is_err());
    assert!(decode(&json!({})).is_err());
}

#[test]
fn order_book_replays_compressed_and_plain_diffs() {
    let msgs = fixture("ws-l2");
    let mut b = Book::empty("BTC");
    let mut bids = std::collections::BTreeMap::new();
    let mut asks = std::collections::BTreeMap::new();
    for m in msgs.as_array().unwrap() {
        let data = &m["data"];
        b.apply(data, CAPTURED).unwrap();
        if let Some(s) = data.get("s") {
            for (side, map) in [(0, &mut bids), (1, &mut asks)] {
                map.clear();
                for l in s["levels"][side].as_array().unwrap() {
                    map.insert(get(l, "px").unwrap(), get(l, "sz").unwrap());
                }
            }
        } else {
            let diff = if let Some(c) = data.get("c") {
                decode(c).unwrap()
            } else {
                data["u"].clone()
            };
            for (side, map) in [(0, &mut bids), (1, &mut asks)] {
                let mut keys: Vec<Decimal> = map.keys().copied().collect();
                if side == 0 {
                    keys.reverse();
                }
                for r in diff["r"][side].as_array().unwrap() {
                    map.remove(&keys[r.as_u64().unwrap() as usize]);
                }
                for l in diff["l"][side].as_array().unwrap() {
                    map.insert(get(l, "p").unwrap(), get(l, "s").unwrap());
                }
            }
        }
        let actual_b: Vec<_> = b.bids.iter().map(|l| (l.price, l.size)).collect();
        let actual_a: Vec<_> = b.asks.iter().map(|l| (l.price, l.size)).collect();
        assert_eq!(actual_b, bids.iter().rev().map(|(p, s)| (*p, *s)).collect::<Vec<_>>());
        assert_eq!(actual_a, asks.iter().map(|(p, s)| (*p, *s)).collect::<Vec<_>>());
    }
    assert!(b.bids.iter().any(|l| l.count.is_none()));

    let snap = json!({"s":{"coin":"BTC","time":100,"levels":[
        [{"px":"99","sz":"1","n":1},{"px":"98","sz":"2","n":2},{"px":"97","sz":"3","n":3}],
        [{"px":"101","sz":"1","n":4},{"px":"102","sz":"2","n":5}]
    ]}});
    let mut b = Book::empty("BTC");
    b.apply(&snap, 100).unwrap();
    let diff = json!({"c":"BTC","t":101,"r":[[0,2],[1]],
        "l":[[{"p":"98","s":"4"},{"p":"100","s":"1"}],[]]});
    let mut compressed = b.clone();
    b.apply(&json!({"u":diff.clone()}), 101).unwrap();
    compressed.apply(&json!({"c":encode(&diff)}), 101).unwrap();
    assert_eq!(b.bids, compressed.bids);
    let prices: Vec<_> = b.bids.iter().map(|l| l.price).collect();
    assert_eq!(prices, vec![d("100"), d("98")]);
    assert_eq!(b.bids[1].count, None);
    assert_eq!(b.bids[1].previous_count, Some(2));
    assert_eq!(b.asks.len(), 1);
    assert_eq!(b.asks[0].count, Some(4));

    let invalid = json!({"u":{"c":"BTC","t":102,"r":[[9],[]],"l":[[],[]]}});
    assert!(b.apply(&invalid, 102).is_err());
    assert_eq!(b.state, "OutOfSync");
    assert_eq!(b.bids.len(), 2);
    b.apply(&snap, 103).unwrap();
    assert_eq!(b.state, "Snapshot");

    let mut rest = Book::snapshot(&fixture("rest-l2Book"), CAPTURED, "l2Book").unwrap();
    assert!(rest.apply(&msgs[1]["data"], CAPTURED).is_err());
}

#[test]
fn bbo_accepts_empty_sides() {
    for m in fixture("ws-bbo").as_array().unwrap() {
        let b = Bbo::parse(&m["data"], CAPTURED).unwrap();
        assert!(b.bid.is_some() || b.ask.is_some());
    }
    let b = Bbo::parse(&json!({"coin":"BTC","time":1,"bbo":[null,null]}), 1).unwrap();
    assert!(b.bid.is_none() && b.ask.is_none());
}

#[test]
fn trades_deduplicate_and_keep_direction() {
    let mut s = market();
    let rest = fixture("rest-recentTrades");
    let mut ids = BTreeSet::new();
    for t in rest.as_array().unwrap() {
        ids.insert((t["time"].as_i64().unwrap(), t["tid"].as_u64().unwrap()));
    }
    s.add_trades("BTC", &rest, "recentTrades", true).unwrap();
    for m in fixture("ws-trades").as_array().unwrap() {
        for t in m["data"].as_array().unwrap() {
            ids.insert((t["time"].as_i64().unwrap(), t["tid"].as_u64().unwrap()));
        }
        s.add_trades("BTC", &m["data"], "ws:trades", true).unwrap();
    }
    assert_eq!(s.trades["BTC"].len(), ids.len());
    assert_eq!(s.add_trades("BTC", &rest, "recentTrades", true).unwrap(), 0);
    assert!(s.trades["BTC"].windows(2).all(|w| w[0].time <= w[1].time));

    let mut a = rest[0].clone();
    a["side"] = json!("A");
    a["px"] = json!("10.1");
    a["sz"] = json!("2");
    let mut b = a.clone();
    b["side"] = json!("B");
    b["tid"] = json!(1);
    let a = Trade::parse(&a).unwrap();
    let b = Trade::parse(&b).unwrap();
    assert_eq!(a.direction(), "TakerSell");
    assert_eq!(b.direction(), "TakerBuy");
    let m = view::trade_metrics(&[a, b]);
    assert_eq!(m["buyNotional"], "20.2");
    assert_eq!(m["sellVolume"], "2");
    assert!(s.add_trades("ETH", &rest, "recentTrades", true).is_err());
}

fn hourly(h: i64, close: &str) -> Candle {
    let t = h * HOUR;
    Candle::parse(
        &json!({"t":t,"T":t+HOUR-1,"s":"BTC","i":"1h","o":"100","c":close,
        "h":"120","l":"80","v":"0.1","n":1}),
        t + 1,
    )
    .unwrap()
}

#[test]
fn candles_support_all_intervals_and_utc_boundaries() {
    for i in INTERVALS {
        let v = fixture(&format!("rest-candleSnapshot-{}", fixture_interval(i)));
        let a = v.as_array().unwrap();
        assert!(!a.is_empty(), "{i}");
        for c in a {
            let c = Candle::parse(c, CAPTURED).unwrap();
            assert_eq!(c.interval, i);
            // Native weekly and multi-day candles retain the boundaries supplied by Hyperliquid.
            if !matches!(i, "3d" | "1w" | "1M") {
                assert_eq!(period_start(i, c.open_time), Some(c.open_time), "{i}");
            } else {
                assert_eq!(c.open_time.rem_euclid(DAY), 0, "{i}");
            }
        }
    }
    let ms = |s: &str| chrono::DateTime::parse_from_rfc3339(s).unwrap().timestamp_millis();
    assert_eq!(
        period_start("1M", ms("2028-02-29T23:59:59Z")),
        Some(ms("2028-02-01T00:00:00Z"))
    );
    assert_eq!(
        period_start("1M", ms("2028-03-01T00:00:00Z")),
        Some(ms("2028-03-01T00:00:00Z"))
    );
    assert_eq!(
        period_start("1w", ms("2026-12-28T08:00:00Z")),
        Some(ms("2026-12-28T00:00:00Z"))
    );
    assert_eq!(
        period_start("1d", ms("2026-12-28T07:59:59+08:00")),
        Some(ms("2026-12-27T00:00:00Z"))
    );
}

#[test]
fn candles_merge_and_aggregate_only_contiguous_hours() {
    let mut series = Series::new();
    merge_candle(&mut series, hourly(0, "101"), false);
    let mut update = hourly(0, "105");
    update.count = 2;
    merge_candle(&mut series, update, true);
    merge_candle(&mut series, hourly(0, "101"), false);
    assert_eq!(series.len(), 1);
    assert_eq!(series[&0].close, d("105"));
    merge_candle(&mut series, hourly(1, "110"), true);
    assert!(series[&0].closed);
    assert!(aggregate_3h(&series).is_empty());
    merge_candle(&mut series, hourly(3, "110"), true);
    assert!(aggregate_3h(&series).is_empty());
    merge_candle(&mut series, hourly(2, "115"), false);
    let a = aggregate_3h(&series);
    assert_eq!(a.len(), 1);
    assert_eq!(a[0].open, d("100"));
    assert_eq!(a[0].close, d("115"));
    assert_eq!(a[0].volume, d("0.3"));
    assert_eq!(a[0].count, 4);

    let mut misaligned = Series::new();
    for h in [1, 2, 3] {
        merge_candle(&mut misaligned, hourly(h, "100"), false);
    }
    assert!(aggregate_3h(&misaligned).is_empty());
}

#[test]
fn monthly_candles_follow_utc_calendar() {
    let ms = |s: &str| chrono::DateTime::parse_from_rfc3339(s).unwrap().timestamp_millis();
    let start = ms("2028-02-01T00:00:00Z");
    let mut series = Series::new();
    for i in 0..30 {
        let t = start + i * DAY;
        let c = Candle::parse(
            &json!({"t":t,"T":t+DAY-1,"s":"BTC","i":"1d","o":"100","c":"110",
            "h":"120","l":"90","v":"1.5","n":2}),
            start + 30 * DAY,
        ).unwrap();
        series.insert(t, c);
    }
    let months = aggregate_monthly(&series);
    assert_eq!(months.len(), 2);
    assert_eq!(months[0].open_time, start);
    assert_eq!(months[0].close_time, ms("2028-03-01T00:00:00Z") - 1);
    assert_eq!(months[0].volume, d("43.5"));
    assert!(months[0].closed);
    assert_eq!(months[1].open_time, ms("2028-03-01T00:00:00Z"));
    assert!(!months[1].closed);
    series.remove(&(start + DAY));
    assert_eq!(aggregate_monthly(&series).len(), 1);
}

#[test]
fn daily_reference_prices_remain_separate() {
    let mut s = market();
    let daily = fixture("rest-candleSnapshot-1d");
    for c in daily.as_array().unwrap() {
        s.put_candle(Candle::parse(c, CAPTURED).unwrap(), "candleSnapshot", false);
    }
    let r = view::row(&s, &Config::load(), s.known("BTC").unwrap(), CAPTURED);
    let a = daily.as_array().unwrap();
    let n = a.len();
    assert_eq!(get(&r, "previousClose"), get(&a[n - 2], "c"));
    assert_eq!(get(&r, "prevDayPx"), s.contexts["BTC"].get("prevDayPx"));
    assert_eq!(get(&r, "open"), get(&a[n - 1], "o"));
    assert_eq!(r["priceBasis"], "markPx");
    assert_eq!(r["last"], r["markPx"]);
    assert_eq!(
        get(&r, "change"),
        sub(s.contexts["BTC"].get("markPx"), s.contexts["BTC"].get("prevDayPx"))
    );
}

#[test]
fn open_interest_requires_utc_day_start_sample() {
    let mut s = market();
    s.connection = "connected".into();
    s.pac_synced = true;
    let cfg = Config::load();
    let day = CAPTURED.div_euclid(DAY) * DAY;
    s.sample_oi(CAPTURED, 60_000);
    let read = |s: &State, t| view::row(s, &cfg, s.known("BTC").unwrap(), t);
    assert!(read(&s, CAPTURED)["dailyOi"].is_null());

    let next = day + DAY;
    let base = s.contexts["BTC"].get("openInterest").unwrap();
    s.sample_oi(next + 1000, 60_000);
    s.contexts
        .get_mut("BTC")
        .unwrap()
        .merge(&json!({"openInterest":(base + d("5")).to_string()}), next + 2000, "pac", false)
        .unwrap();
    s.sample_oi(next + 61_000, 60_000);
    let r = read(&s, next + 61_000);
    assert_eq!(r["dailyOi"], "5");
    assert_eq!(r["currentOi"], "5");
}

#[test]
fn trade_windows_report_missing_history() {
    let mut s = market();
    let t = CAPTURED;
    let trade = |time: i64, px: &str, tid: u64| {
        json!({"coin":"BTC","side":"B","px":px,"sz":"1","time":time,"tid":tid,"hash":"0x0"})
    };
    s.add_trades(
        "BTC",
        &json!([trade(t - 65_000, "100", 1), trade(t, "110", 2)]),
        "ws:trades",
        true,
    )
    .unwrap();
    assert!(view::window_change(&s, "BTC", t, 60_000, 60_000).0.is_none());
    s.trade_coverage.insert("BTC".into(), t - 70_000);
    let (v, info) = view::window_change(&s, "BTC", t, 60_000, 60_000);
    assert_eq!(v, Some(d("10")));
    assert_eq!(info["sampleDeltaMs"], 5000);
    assert!(view::window_change(&s, "BTC", t, 60_000, 1000).0.is_none());
    assert!(view::window_change(&s, "BTC", t, 300_000, 60_000).0.is_none());
}

#[test]
fn subscriptions_are_shared_and_released() {
    let e = memory_engine();
    for m in fixture("ws-subscriptionResponse").as_array().unwrap() {
        e.lock().handle_ws(m, CAPTURED, false).unwrap();
    }
    assert_eq!(e.lock().acks, 6);

    dispatch(&e, "view", &json!({"owner":"a","visible":["BTC","ETH"]})).unwrap();
    {
        let s = e.lock();
        assert!(s.subs.has("bbo", "BTC", None));
        assert!(s.subs.has("bbo", "ETH", None));
        assert!(!s.subs.has("trades", "BTC", None));
        assert!(!s.subs.has("l2", "BTC", None));
        assert_eq!(s.subs.entries.len(), 3);
    }
    open(&e, "a", "BTC", "15m");
    open(&e, "b", "BTC", "15m");
    for m in fixture("ws-l2").as_array().unwrap() {
        e.lock().handle_ws(m, CAPTURED, true).unwrap();
    }
    for m in fixture("ws-candle").as_array().unwrap() {
        e.lock().handle_ws(m, CAPTURED, false).unwrap();
    }
    assert_eq!(e.lock().books["BTC"].state, "Synced");
    assert!(!e.lock().candles.contains_key(&("BTC".into(), "1m".into())));

    dispatch(&e, "release", &json!({"owner":"a"})).unwrap();
    assert!(e.lock().subs.has("trades", "BTC", None));
    open(&e, "b", "ETH", "3h");
    {
        let s = e.lock();
        assert!(!s.subs.has("l2", "BTC", None));
        assert!(!s.subs.has("candle", "BTC", Some("15m")));
        assert!(s.subs.has("l2", "ETH", None));
        assert!(s.subs.has("candle", "ETH", Some("1h")));
    }
    open(&e, "b", "ETH", "timeshare");
    assert!(e.lock().subs.has("candle", "ETH", Some("1m")));
    dispatch(&e, "release", &json!({"owner":"b"})).unwrap();
    let mut s = e.lock();
    s.subs.expire(now() + 2000, 1500);
    assert_eq!(s.subs.entries.len(), 1);
    assert!(s.subs.entries.values().any(|x| x.message["type"] == "pac"));
}

#[test]
fn reconnect_invalidates_books_and_backfills_candles() {
    let e = memory_engine();
    open(&e, "a", "BTC", "1d");
    let job = Job::Candles {
        coin: "BTC".into(),
        interval: "1d".into(),
        older: false,
    };
    e.run_job(&job).unwrap();
    let count = e.lock().candles[&("BTC".into(), "1d".into())].len();
    let books = fixture("ws-l2");
    for m in books.as_array().unwrap() {
        e.lock().handle_ws(m, CAPTURED, false).unwrap();
    }
    e.lock().handle_ws(&fixture("ws-pac")[0], now(), false).unwrap();
    {
        let mut s = e.lock();
        s.disconnected(now(), "test disconnect");
        assert_eq!(s.books["BTC"].state, "OutOfSync");
        assert!(!view::live(&s, now()));
        assert!(s.subs.has("l2", "BTC", None));
    }
    e.run_job(&Job::Book("BTC".into())).unwrap();
    assert_eq!(e.lock().books["BTC"].state, "RestSnapshot");
    e.run_job(&job).unwrap();
    assert_eq!(e.lock().candles[&("BTC".into(), "1d".into())].len(), count);
    {
        let mut s = e.lock();
        s.connection = "connected".into();
        s.handle_ws(&fixture("ws-pac")[0], now(), false).unwrap();
        s.handle_ws(&books[0], now(), false).unwrap();
        assert!(view::live(&s, now()));
        assert_eq!(s.books["BTC"].state, "Snapshot");
    }
}

struct FundingPages {
    calls: Mutex<Vec<i64>>,
}
impl Transport for FundingPages {
    fn info(&self, body: Value) -> Res<Value> {
        let start = body["startTime"].as_i64().unwrap();
        self.calls.lock().unwrap().push(start);
        let end = (start + 499).min(600);
        let mut rows: Vec<Value> = (start..=end)
            .map(|t| json!({"coin":"BTC","fundingRate":"0.0001","premium":null,"time":t}))
            .collect();
        if start > 0 {
            rows.insert(
                0,
                json!({"coin":"BTC","fundingRate":"0.0001","premium":null,"time":start-1}),
            );
            rows.truncate(500);
        }
        Ok(Value::Array(rows))
    }
}

#[test]
fn funding_pagination_and_rate_limits() {
    let api = FundingPages {
        calls: Mutex::new(vec![]),
    };
    let rows = fetch_funding(&api, "BTC", 0, 600).unwrap();
    assert_eq!(rows.len(), 601);
    let times: Vec<_> = rows.iter().map(|r| r["time"].as_i64().unwrap()).collect();
    assert_eq!(times, (0..=600).collect::<Vec<_>>());
    assert!(api.calls.lock().unwrap().len() >= 2);

    let mut w = Window::default();
    assert!(w.take(20, 22));
    assert!(w.take(2, 22));
    assert!(!w.take(1, 22));
    assert_eq!(w.used(), 22);
    assert_eq!(base_weight("l2Book"), 2);
    assert_eq!(extra_weight("candleSnapshot", 120), 2);
    assert_eq!(extra_weight("recentTrades", 40), 2);
    assert!(backoff(0) >= Duration::from_millis(500));
    assert!(backoff(20) <= Duration::from_secs(30));

    let client = RestClient::new(&Config::load());
    assert!(client.info(json!({"type":"clearinghouseState"})).is_err());
    assert!(client.info(json!({"type":"order"})).is_err());
}

#[test]
fn sqlite_survives_restart_without_duplicates() {
    let dir = std::env::temp_dir().join(format!(
        "quantfalcon-hl-test-{}-{}",
        std::process::id(),
        now()
    ));
    let path = dir.join("test.db");
    {
        let e = make_engine(Db::open(&path).unwrap());
        dispatch(&e, "watch", &json!({"symbol":"BTC","enabled":true})).unwrap();
        dispatch(&e, "watch", &json!({"symbol":"BTC","enabled":true})).unwrap();
        dispatch(
            &e,
            "addAlert",
            &json!({"symbol":"BTC","basis":"mark","compare":">=","price":"1"}),
        )
        .unwrap();
        dispatch(
            &e,
            "setting",
            &json!({"key":"displayNames","value":{"BTC":"比特币"}}),
        )
        .unwrap();
        open(&e, "a", "BTC", "1d");
        for _ in 0..2 {
            e.run_job(&Job::Candles {
                coin: "BTC".into(),
                interval: "1d".into(),
                older: false,
            })
            .unwrap();
            e.run_job(&Job::Trades("BTC".into())).unwrap();
            e.flush().unwrap();
        }
        {
            let mut s = e.lock();
            s.connection = "connected".into();
            s.handle_ws(&fixture("ws-pac")[0], now(), false).unwrap();
            s.sample_oi(now(), 60_000);
            for f in fixture("rest-fundingHistory").as_array().unwrap() {
                s.pending.push(Write::Funding(f.clone()));
                s.pending.push(Write::Funding(f.clone()));
            }
        }
        e.flush().unwrap();
    }
    {
        let api = Arc::new(FixtureApi {
            live: false,
            calls: Mutex::new(vec![]),
        });
        let e = Engine {
            state: Mutex::new(State::new()),
            db: Mutex::new(Db::open(&path).unwrap()),
            api,
            rest: None,
            cfg: Config::load(),
            wake: Condvar::new(),
        };
        e.restore().unwrap();
        e.load_cache("BTC", "1d").unwrap();
        let s = e.lock();
        assert_eq!(s.watchlist, vec!["BTC".to_string()]);
        assert_eq!(s.browse, vec!["BTC".to_string()]);
        assert_eq!(s.alerts[0]["status"], "triggered");
        assert_eq!(s.settings["displayNames"]["BTC"], "比特币");
        assert_eq!(
            s.candles[&("BTC".into(), "1d".into())].len(),
            fixture("rest-candleSnapshot-1d").as_array().unwrap().len()
        );
        assert_eq!(
            s.trades["BTC"].len(),
            fixture("rest-recentTrades").as_array().unwrap().len()
        );
        assert_eq!(
            s.funding["BTC"].len(),
            fixture("rest-fundingHistory").as_array().unwrap().len()
        );
        assert_eq!(s.contexts["BTC"].source, "sqlite");
        assert_eq!(
            s.contexts["BTC"].get("dayNtlVlm").map(|x| x.normalize()),
            decode(&fixture("ws-pac")[0]["data"]).unwrap()[0][1][s.index["BTC"]]["dayNtlVlm"]
                .as_str()
                .map(|x| d(x).normalize())
        );
        drop(s);
        let db = e.db();
        let kind: String = db
            .conn
            .query_row(
                "SELECT typeof(close) FROM hl_klines LIMIT 1",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(kind, "text");
        assert_eq!(db.oi("BTC", 0, 10).unwrap().len(), 1);
    }
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn agent_tools_are_read_only_and_include_quality() {
    let e = memory_engine();
    open(&e, "a", "BTC", "1d");
    for m in fixture("ws-l2").as_array().unwrap() {
        e.lock().handle_ws(m, CAPTURED, false).unwrap();
    }
    e.run_job(&Job::Trades("BTC".into())).unwrap();
    e.run_job(&Job::Candles {
        coin: "BTC".into(),
        interval: "1d".into(),
        older: false,
    })
    .unwrap();
    {
        let mut s = e.lock();
        s.predicted = fixture("rest-predictedFundings");
        for f in fixture("rest-fundingHistory").as_array().unwrap() {
            s.funding
                .entry("BTC".into())
                .or_default()
                .insert(f["time"].as_i64().unwrap(), f.clone());
        }
    }
    let before = e.lock().subs.entries.len();
    let call = |name: &str, args: Value| tools::call(Some(&e), &json!({"name":name,"arguments":args}));
    for name in tools::TOOLS {
        let v = call(
            name,
            json!({"symbol":"BTC","interval":"1d","start_time":0,"end_time":i64::MAX}),
        )
        .unwrap_or_else(|e| panic!("{name}: {e}"));
        assert!(v["units"].is_object(), "{name}");
        assert!(v["quality"]["isStale"].is_boolean(), "{name}");
        assert!(v["quality"]["source"].is_string(), "{name}");
    }
    let book = call("get_hyper_order_book", json!({"symbol":"BTC","depth":5})).unwrap();
    assert_eq!(book["data"]["bids"].as_array().unwrap().len(), 5);
    let trades = call("get_hyper_market_metrics", json!({"symbol":"BTC"})).unwrap();
    assert!(trades["data"]["trades"]["buyVolume"].is_string());
    let funding = call(
        "get_hyper_funding",
        json!({"symbol":"BTC","start_time":0,"end_time":i64::MAX}),
    )
    .unwrap();
    assert!(!funding["data"]["history"].as_array().unwrap().is_empty());
    assert!(!funding["data"]["predicted"].as_array().unwrap().is_empty());
    assert!(call("place_order", json!({"symbol":"BTC"})).is_err());
    assert!(tools::call(None, &json!({"name":"get_hyper_quote","arguments":{"symbol":"BTC"}})).is_err());
    assert_eq!(e.lock().subs.entries.len(), before);
}

fn wait_for(label: &str, seconds: u64, mut f: impl FnMut() -> bool) {
    let start = std::time::Instant::now();
    while start.elapsed() < Duration::from_secs(seconds) {
        if f() {
            return;
        }
        std::thread::sleep(Duration::from_millis(250));
    }
    panic!("timed out waiting for {label}");
}

#[test]
#[ignore = "requires access to Hyperliquid mainnet"]
fn live_mainnet_stream_and_reconnect() {
    let cfg = Config::load();
    let rest = Arc::new(RestClient::new(&cfg));
    let e = Arc::new(Engine {
        state: Mutex::new(State::new()),
        db: Mutex::new(Db::init(rusqlite::Connection::open_in_memory().unwrap()).unwrap()),
        api: rest.clone(),
        rest: Some(rest),
        cfg,
        wake: Condvar::new(),
    });
    super::runtime::start(e.clone());
    wait_for("initial pac", 40, || e.lock().pac_synced);
    dispatch(&e, "view", &json!({"owner":"live","visible":["BTC","ETH"]})).unwrap();
    wait_for("visible bbo", 30, || {
        let s = e.lock();
        s.bbo.contains_key("BTC") && s.bbo.contains_key("ETH")
    });
    open(&e, "live", "BTC", "5m");
    let ready = || {
        let s = e.lock();
        s.books
            .get("BTC")
            .is_some_and(|b| b.source == "ws:l2" && b.state == "Synced")
            && s.trades.get("BTC").is_some_and(|t| !t.is_empty())
            && s.candles
                .get(&("BTC".into(), "5m".into()))
                .is_some_and(|c| c.len() > 10)
    };
    wait_for("detail data", 40, ready);
    let generation = e.lock().generation;
    e.lock().force_reconnect = true;
    wait_for("reconnected detail", 60, || {
        let s = e.lock();
        let connected = s.generation > generation && s.pac_synced;
        drop(s);
        connected && ready()
    });
    let v = open(&e, "live", "BTC", "5m");
    println!(
        "live: instruments={}, reconnects={}, errors={}",
        e.lock().instruments.len(),
        v["reconnects"],
        v["errors"]
    );
    dispatch(&e, "release", &json!({"owner":"live"})).unwrap();
    assert!(!e.lock().subs.has("l2", "BTC", None));
    e.flush().unwrap();
    assert!(!e.db().candles("BTC", "5m", i64::MAX, 10).unwrap().is_empty());
}

fn universe_index(name: &str) -> usize {
    fixture("rest-metaAndAssetCtxs")[0]["universe"]
        .as_array()
        .unwrap()
        .iter()
        .position(|u| u["name"] == name)
        .unwrap()
}

#[test]
fn contract_info_meta_and_contexts_align_for_btc_and_avax() {
    let meta = fixture("rest-meta");
    let parsed = parse_meta(&meta, CAPTURED).unwrap();
    let btc = parsed.iter().find(|i| i.key.symbol == "BTC").unwrap();
    let avax = parsed.iter().find(|i| i.key.symbol == "AVAX").unwrap();
    assert_eq!(btc.sz_decimals, 5);
    assert_eq!(btc.max_leverage, Some(40));
    assert_eq!(btc.margin_table_id, Some(56));
    assert_eq!(avax.sz_decimals, 2);
    assert_eq!(avax.max_leverage, Some(10));
    assert_eq!(avax.margin_table_id, Some(52));
    assert_eq!(meta["collateralToken"], 0);

    let payload = fixture("rest-metaAndAssetCtxs");
    let s = market();
    let cfg = Config::load();
    for coin in ["BTC", "AVAX"] {
        let i = universe_index(coin);
        let ctx = &payload[1][i];
        assert_eq!(s.contexts[coin].raw["markPx"], ctx["markPx"]);
        assert_eq!(s.contexts[coin].raw["oraclePx"], ctx["oraclePx"]);
        assert_eq!(s.contexts[coin].raw["funding"], ctx["funding"]);
        let detail = view::detail(&s, &cfg, coin, "15m", CAPTURED).unwrap();
        assert_eq!(detail["quote"]["markPx"], ds(get(ctx, "markPx")));
        assert_eq!(detail["quote"]["oraclePx"], ds(get(ctx, "oraclePx")));
        assert_eq!(detail["quote"]["midPx"], ds(get(ctx, "midPx")));
        assert_eq!(detail["quote"]["fundingRaw"], ctx["funding"]);
        assert_eq!(detail["quote"]["openInterest"], ds(get(ctx, "openInterest")));
        assert_eq!(detail["quote"]["dayNtlVlm"], ds(get(ctx, "dayNtlVlm")));
        assert_eq!(detail["quote"]["prevDayPx"], ds(get(ctx, "prevDayPx")));
        assert_eq!(detail["impactPxs"], s.contexts[coin].json()["impactPxs"]);
        assert_eq!(detail["exchangeMidPx"], ds(get(ctx, "midPx")));
        assert!(detail["quote"]["lastTrade"].is_null());
        assert_eq!(detail["quote"]["priceBasis"], "markPx");
        assert_eq!(detail["quote"]["last"], ds(get(ctx, "markPx")));
        let table_id = payload[0]["universe"][i]["marginTableId"].as_u64().unwrap();
        let table = payload[0]["marginTables"]
            .as_array()
            .unwrap()
            .iter()
            .find(|row| row[0].as_u64() == Some(table_id))
            .unwrap()[1]
            .clone();
        assert_eq!(detail["marginTable"], table);
        assert_eq!(detail["collateralToken"], 0);
    }
    let avax_detail = view::detail(&s, &cfg, "AVAX", "15m", CAPTURED).unwrap();
    assert_eq!(avax_detail["instrument"]["maxLeverage"], 10);
    assert_eq!(
        avax_detail["marginTable"]["marginTiers"][0]["maxLeverage"],
        10
    );
    assert_eq!(
        avax_detail["marginTable"]["marginTiers"][1]["lowerBound"],
        "20000000.0"
    );
    let btc_detail = view::detail(&s, &cfg, "BTC", "15m", CAPTURED).unwrap();
    assert_eq!(btc_detail["instrument"]["maxLeverage"], 40);
    assert_eq!(
        btc_detail["marginTable"]["marginTiers"][0]["maxLeverage"],
        40
    );
}

#[test]
fn contract_info_keeps_last_trade_distinct_from_mark() {
    let mut s = market();
    let cfg = Config::load();
    let rest = fixture("rest-recentTrades");
    s.add_trades("BTC", &rest, "recentTrades", false).unwrap();
    let last = s.trades["BTC"].last().unwrap().price;
    let detail = view::detail(&s, &cfg, "BTC", "15m", CAPTURED).unwrap();
    assert_eq!(detail["quote"]["lastTrade"], ds(Some(last)));
    assert_eq!(detail["quote"]["markPx"], ds(s.contexts["BTC"].get("markPx")));
    assert_eq!(detail["quote"]["last"], detail["quote"]["markPx"]);
    assert_eq!(detail["quote"]["priceBasis"], "markPx");
    assert!(detail["quote"]["lastTradeTime"].is_number());
}

#[test]
fn contract_info_missing_fields_stay_null() {
    let mut s = market();
    let cfg = Config::load();
    s.contexts.get_mut("BTC").unwrap().merge(
        &json!({"markPx":null,"oraclePx":null,"midPx":null,"funding":null,"openInterest":null,"impactPxs":null}),
        CAPTURED + 1,
        "test",
        false,
    ).unwrap();
    let detail = view::detail(&s, &cfg, "BTC", "15m", CAPTURED + 1).unwrap();
    for key in ["markPx", "oraclePx", "midPx", "openInterest", "oiNotional", "change", "changePct"] {
        assert!(detail["quote"][key].is_null(), "{key}");
    }
    assert!(detail["quote"]["fundingRaw"].is_null());
    assert!(detail["impactPxs"].is_null());
    assert!(detail["markOracleDiff"].is_null());
    assert!(detail["quote"]["lastTrade"].is_null());
}

#[test]
fn contract_info_active_asset_ctx_updates_main_perp_funding() {
    let mut s = market();
    let cfg = Config::load();
    let before = s.contexts["BTC"].get("funding");
    s.handle_ws(
        &json!({
            "channel":"activeAssetCtx",
            "data":{"coin":"BTC","ctx":{
                "funding":"0.0002","openInterest":s.contexts["BTC"].raw["openInterest"],
                "markPx":s.contexts["BTC"].raw["markPx"],"oraclePx":s.contexts["BTC"].raw["oraclePx"],
                "midPx":s.contexts["BTC"].raw["midPx"],"prevDayPx":s.contexts["BTC"].raw["prevDayPx"],
                "dayNtlVlm":s.contexts["BTC"].raw["dayNtlVlm"],"premium":s.contexts["BTC"].raw["premium"]
            }}
        }),
        CAPTURED + 5,
        false,
    )
    .unwrap();
    assert_ne!(s.contexts["BTC"].get("funding"), before);
    assert_eq!(s.contexts["BTC"].raw["funding"], "0.0002");
    let detail = view::detail(&s, &cfg, "BTC", "15m", CAPTURED + 5).unwrap();
    assert_eq!(detail["quote"]["fundingRaw"], "0.0002");
    assert_eq!(detail["infoUpdatedAtMs"], CAPTURED + 5);
}

#[test]
fn contract_info_detail_subscribes_trades_and_active_asset_ctx() {
    let e = memory_engine();
    open(&e, "info", "BTC", "15m");
    {
        let s = e.lock();
        assert!(s.subs.has("trades", "BTC", None));
        assert!(s.subs.has("activeAssetCtx", "BTC", None));
        assert!(s.subs.has("l2", "BTC", None));
    }
    open(&e, "info", "AVAX", "15m");
    let s = e.lock();
    assert!(s.subs.has("trades", "AVAX", None));
    assert!(s.subs.has("activeAssetCtx", "AVAX", None));
    assert!(!s.subs.has("activeAssetCtx", "BTC", None));
    assert!(!s.subs.has("trades", "BTC", None));
}

#[test]
fn contract_info_display_name_setting_is_preserved() {
    let e = memory_engine();
    dispatch(
        &e,
        "setting",
        &json!({"key":"displayNames","value":{"BTC":"自定义BTC"}}),
    )
    .unwrap();
    let v = open(&e, "info", "BTC", "15m");
    assert_eq!(v["detail"]["quote"]["name"], "自定义BTC");
    assert_eq!(v["displayNames"]["BTC"], "自定义BTC");
}

/// Settles every 8 hours for the first ten records, then hourly, like the oldest real contracts.
struct FundingTimeline {
    times: Vec<i64>,
    calls: Mutex<Vec<Value>>,
}
impl Transport for FundingTimeline {
    fn info(&self, body: Value) -> Res<Value> {
        self.calls.lock().unwrap().push(body.clone());
        match body["type"].as_str().unwrap() {
            "metaAndAssetCtxs" => Ok(fixture("rest-metaAndAssetCtxs")),
            "predictedFundings" => Ok(fixture("rest-predictedFundings")),
            "fundingHistory" => {
                let start = body["startTime"].as_i64().unwrap();
                let end = body["endTime"].as_i64().unwrap_or(i64::MAX);
                Ok(self
                    .times
                    .iter()
                    .filter(|t| **t >= start && **t <= end)
                    .take(500)
                    .map(|t| json!({"coin":body["coin"],"fundingRate":"0.0000125","premium":"-0.0004","time":t}))
                    .collect())
            }
            kind => Err(format!("unexpected request {kind}")),
        }
    }
}

fn timeline_engine() -> (Engine, Arc<FundingTimeline>) {
    let last = now().div_euclid(HOUR) * HOUR;
    let hourly_from = last - 1999 * HOUR;
    let times = (0..10)
        .map(|i| hourly_from - (10 - i) * 8 * HOUR)
        .chain((0..2000).map(|i| hourly_from + i * HOUR))
        .collect();
    let api = Arc::new(FundingTimeline {
        times,
        calls: Mutex::new(vec![]),
    });
    let e = Engine {
        state: Mutex::new(State::new()),
        db: Mutex::new(Db::init(rusqlite::Connection::open_in_memory().unwrap()).unwrap()),
        api: api.clone(),
        rest: None,
        cfg: Config::load(),
        wake: Condvar::new(),
    };
    e.refresh_market().unwrap();
    (e, api)
}

#[test]
fn funding_history_loads_ranges_on_demand_and_reaches_the_first_record() {
    let (e, api) = timeline_engine();
    let ask = |range: &str, older: bool| {
        dispatch(&e, "fundingHistory", &json!({"symbol":"BTC","range":range,"older":older})).unwrap()
    };
    let v = ask("30d", false);
    assert_eq!(v["loading"], true);
    assert_eq!(v["rows"], json!([]));
    e.run_job(&Job::FundingRange("BTC".into(), Some(30))).unwrap();

    let v = ask("30d", false);
    let rows = v["rows"].as_array().unwrap();
    assert!((719..=720).contains(&rows.len()), "{}", rows.len());
    assert!(rows.windows(2).all(|w| w[0]["time"].as_i64() > w[1]["time"].as_i64()));
    assert_eq!(rows[0]["time"], *api.times.last().unwrap());
    assert_eq!(rows[0]["fundingRate"], "0.0000125");
    assert_eq!(rows[0]["fundingPct"], "0.00125");
    assert_eq!(rows[0]["premiumPct"], "-0.04");
    assert_eq!(rows[0]["intervalHours"], 1);
    let day = ask("1d", false);
    assert!((23..=24).contains(&day["rows"].as_array().unwrap().len()));
    let same = dispatch(
        &e,
        "fundingHistory",
        &json!({"symbol":"BTC","range":"1d","revision":day["revision"]}),
    )
    .unwrap();
    assert!(same["rows"].is_null());

    for _ in 0..4 {
        e.run_job(&Job::FundingRange("BTC".into(), None)).unwrap();
    }
    let all = ask("all", true);
    assert_eq!(all["complete"], true);
    let rows = all["rows"].as_array().unwrap();
    assert_eq!(rows.len(), api.times.len());
    assert!(rows.last().unwrap()["intervalHours"].is_null());
    assert_eq!(rows[rows.len() - 2]["intervalHours"], 8);
    // Reaching the first record stops further requests.
    let calls = api.calls.lock().unwrap().len();
    e.run_job(&Job::FundingRange("BTC".into(), None)).unwrap();
    assert_eq!(api.calls.lock().unwrap().len(), calls);

    assert!(dispatch(&e, "fundingHistory", &json!({"symbol":"BTC","range":"90d"})).is_err());
    assert!(dispatch(&e, "fundingHistory", &json!({"symbol":"NOPE","range":"1d"})).is_err());
}

fn write_oi(e: &Engine, coin: &str, samples: &[(i64, &str, &str)]) {
    let mut s = e.lock();
    let key = s.market_key(coin);
    for (time, oi, mark) in samples {
        s.pending.push(Write::Oi {
            key: key.clone(),
            time: *time,
            oi: (*oi).into(),
            mark: Some((*mark).into()),
            average: None,
        });
    }
    drop(s);
    e.flush().unwrap();
}

#[test]
fn oi_history_uses_local_samples_and_marks_gaps() {
    let e = memory_engine();
    let ask = |range: &str| dispatch(&e, "oiHistory", &json!({"symbol":"BTC","range":range})).unwrap();
    let empty = ask("1d");
    assert_eq!(empty["rows"], json!([]));
    assert!(empty["firstMs"].is_null() && empty["change24h"].is_null());

    let received = e.lock().contexts["BTC"].received;
    let current = e.lock().contexts["BTC"].get("openInterest").unwrap();
    write_oi(
        &e,
        "BTC",
        &[
            (received - DAY - 60_000, "100", "2"),
            (received - 600_000, "200", "3"),
            (received - 540_000, "220", "3"),
            (received - 60_000, "110", "4"),
        ],
    );
    let v = ask("1d");
    let rows = v["rows"].as_array().unwrap();
    assert_eq!(rows.len(), 3);
    assert_eq!(rows[0]["openInterest"], "110");
    assert_eq!(rows[0]["notional"], "440");
    assert_eq!(rows[0]["changePct"], "-50");
    assert_eq!(rows[0]["gap"], true);
    assert_eq!(rows[1]["changePct"], "10");
    assert_eq!(rows[1]["gap"], false);
    assert!(rows[2]["changePct"].is_null());
    assert!(rows[2]["avgPx"].is_null());
    assert_eq!(v["firstMs"], received - DAY - 60_000);
    assert_eq!(v["change24h"], ds(Some(current - d("100"))));
    assert_eq!(v["change24hPct"], ds(change_pct(Some(current), Some(d("100")))));

    // Longer ranges keep the last sample of each hour.
    let hours: BTreeSet<_> = [DAY + 60_000, 600_000, 540_000, 60_000]
        .iter()
        .map(|age| (received - age).div_euclid(HOUR))
        .collect();
    let week = ask("7d");
    let rows = week["rows"].as_array().unwrap();
    assert_eq!(rows.len(), hours.len());
    assert_eq!(rows[0]["openInterest"], "110");
}

#[test]
fn oi_day_change_needs_a_sample_near_the_baseline() {
    let e = memory_engine();
    let received = e.lock().contexts["BTC"].received;
    write_oi(&e, "BTC", &[(received - DAY + 11 * 60_000, "100", "2")]);
    let v = dispatch(&e, "oiHistory", &json!({"symbol":"BTC","range":"1d"})).unwrap();
    assert!(v["change24h"].is_null() && v["change24hPct"].is_null());
}

#[test]
fn oi_samples_store_average_price_and_old_databases_migrate() {
    let conn = rusqlite::Connection::open_in_memory().unwrap();
    conn.execute_batch(
        "CREATE TABLE hl_oi_snapshots (exchange TEXT NOT NULL, dex TEXT NOT NULL, symbol TEXT NOT NULL,
         time_ms INTEGER NOT NULL, open_interest TEXT NOT NULL, mark_px TEXT,
         PRIMARY KEY(exchange,dex,symbol,time_ms));
         INSERT INTO hl_oi_snapshots VALUES('hyperliquid','','BTC',1000,'5','7');",
    )
    .unwrap();
    let e = make_engine(Db::init(conn).unwrap());
    let old = e.db().oi_series("BTC", 0, 1).unwrap();
    assert_eq!(old.len(), 1);
    assert_eq!(old[0]["openInterest"], "5");
    assert!(old[0]["avgPx"].is_null());

    let expected = {
        let mut s = e.lock();
        s.connection = "connected".into();
        s.handle_ws(&fixture("ws-pac")[0], now(), false).unwrap();
        s.sample_oi(now(), 60_000);
        s.contexts["BTC"].average_price().unwrap()
    };
    e.flush().unwrap();
    let rows = e.db().oi_series("BTC", 0, 1).unwrap();
    assert_eq!(rows.len(), 2);
    assert_eq!(get(&rows[1], "avgPx"), Some(expected));
}

#[test]
fn old_oi_samples_are_thinned_to_one_per_hour() {
    let e = memory_engine();
    let old = now().div_euclid(HOUR) * HOUR - 40 * DAY;
    let recent = now() - DAY;
    write_oi(
        &e,
        "BTC",
        &[
            (old, "1", "1"),
            (old + 60_000, "2", "1"),
            (old + HOUR - 1, "3", "1"),
            (old + HOUR, "4", "1"),
            (recent, "5", "1"),
            (recent + 1, "6", "1"),
        ],
    );
    write_oi(&e, "ETH", &[(old, "9", "1")]);
    let read = |coin: &str| -> Vec<String> {
        e.db()
            .oi_series(coin, 0, 1)
            .unwrap()
            .iter()
            .map(|v| v["openInterest"].as_str().unwrap().to_string())
            .collect()
    };
    for _ in 0..2 {
        e.db().prune(now(), 30).unwrap();
        assert_eq!(read("BTC"), ["3", "4", "5", "6"]);
        assert_eq!(read("ETH"), ["9"]);
    }
}

#[test]
fn margin_table_ids_below_fifty_are_single_tier() {
    let s = market();
    let payload = fixture("rest-metaAndAssetCtxs");
    let single = payload[0]["universe"]
        .as_array()
        .unwrap()
        .iter()
        .find(|u| u["marginTableId"].as_u64().is_some_and(|id| id < 50))
        .unwrap();
    let detail = view::detail(&s, &Config::load(), single["name"].as_str().unwrap(), "15m", CAPTURED).unwrap();
    let tiers = detail["marginTable"]["marginTiers"].as_array().unwrap();
    assert_eq!(tiers.len(), 1);
    assert_eq!(tiers[0]["lowerBound"], "0.0");
    assert_eq!(tiers[0]["maxLeverage"], single["maxLeverage"]);
}
