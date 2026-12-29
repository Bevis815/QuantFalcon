// SPDX-License-Identifier: GPL-3.0-only
use super::engine::*;
use super::model::*;
use super::protocol::*;
use super::rest_client::*;
use super::storage::*;
use super::{dispatch, view};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use serde_json::{Value, json};
use std::io::Write as _;
use std::path::PathBuf;
use std::sync::{Arc, Condvar, Mutex};

fn fixture(name: &str) -> Value {
    let p = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("fixtures/hyperliquid/2026-12-28-v2")
        .join(format!("{name}.json"));
    let s = std::fs::read_to_string(&p).unwrap_or_else(|e| panic!("{}: {e}", p.display()));
    serde_json::from_str(&s).unwrap()
}

fn encode(v: &Value) -> Value {
    let mut e = flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::default());
    e.write_all(v.to_string().as_bytes()).unwrap();
    json!(STANDARD.encode(e.finish().unwrap()))
}

struct Api {
    calls: Mutex<Vec<Value>>,
}

impl Transport for Api {
    fn info(&self, body: Value) -> Res<Value> {
        self.calls.lock().unwrap().push(body.clone());
        let kind = body["type"].as_str().unwrap();
        let coin = body["coin"]
            .as_str()
            .or_else(|| body["req"]["coin"].as_str())
            .unwrap_or("");
        let market = if coin.contains(':') { "hip3" } else { "spot" };
        match kind {
            "perpDexs" => Ok(fixture("rest-perpDexs")),
            "metaAndAssetCtxs" => {
                let dex = body["dex"].as_str().unwrap();
                Ok(fixture(&format!("rest-hip3-{dex}-metaAndAssetCtxs")))
            }
            "perpCategories" => Ok(fixture("rest-perpCategories")),
            "perpConciseAnnotations" => Ok(fixture("rest-perpConciseAnnotations")),
            "spotMetaAndAssetCtxs" => Ok(fixture("rest-spotMetaAndAssetCtxs")),
            "candleSnapshot" => Ok(fixture(&format!("rest-{market}-candleSnapshot"))),
            "l2Book" => Ok(fixture(&format!("rest-{market}-l2Book"))),
            "recentTrades" => Ok(fixture(&format!("rest-{market}-recentTrades"))),
            "fundingHistory" => Ok(fixture("rest-hip3-fundingHistory")),
            "tokenDetails" => Ok(fixture("rest-spot-tokenDetails")),
            _ => Err(format!("unexpected request {kind}")),
        }
    }
}

fn engine(db: Db) -> (Engine, Arc<Api>) {
    let api = Arc::new(Api {
        calls: Mutex::new(vec![]),
    });
    let e = Engine {
        state: Mutex::new(State::new()),
        db: Mutex::new(db),
        api: api.clone(),
        rest: None,
        cfg: Config::load(),
        wake: Condvar::new(),
    };
    (e, api)
}

fn memory() -> (Engine, Arc<Api>) {
    engine(Db::init(rusqlite::Connection::open_in_memory().unwrap()).unwrap())
}

fn load(e: &Engine) {
    {
        let mut s = e.lock();
        s.markets.hip3_enabled = true;
        s.markets.spot_enabled = true;
    }
    e.run_job(&Job::DiscoverHip3).unwrap();
    let names = e.lock().markets.dex_order.clone();
    for name in names {
        e.run_job(&Job::Hip3(name)).unwrap();
    }
    e.run_job(&Job::Hip3Categories).unwrap();
    e.run_job(&Job::DiscoverSpot).unwrap();
}

#[test]
fn hip3_discovers_dexes_and_preserves_full_names() {
    let (e, api) = memory();
    load(&e);
    let s = e.lock();
    assert!(!s.markets.dexes.contains_key(""));
    assert_eq!(s.markets.dexes.len(), 10);
    let i = s.known("xyz:XYZ100").unwrap();
    assert_eq!(i.key.id(), "hyperliquid|hip3|xyz|xyz:XYZ100");
    assert_eq!(s.category("flx:COIN").as_deref(), Some("stocks"));
    assert_eq!(s.category("COIN"), None);
    let calls = api.calls.lock().unwrap();
    assert_eq!(
        calls
            .iter()
            .filter(|c| c["type"] == "metaAndAssetCtxs")
            .count(),
        10
    );
    assert!(s.instruments.is_empty());
}

#[test]
fn hip3_rejects_mismatched_contexts_and_keeps_cache() {
    let (e, _) = memory();
    load(&e);
    let mut s = e.lock();
    let before = s.contexts["xyz:XYZ100"].get("markPx");
    let mut bad = fixture("rest-hip3-xyz-metaAndAssetCtxs");
    bad[1].as_array_mut().unwrap().pop();
    assert!(s.install_hip3("xyz", &bad, now()).is_err());
    assert_eq!(s.contexts["xyz:XYZ100"].get("markPx"), before);
    assert!(s.errors.contains_key("hip3:xyz"));

    let empty = json!([{"universe":[]},[]]);
    let mut dexes = fixture("rest-perpDexs");
    dexes.as_array_mut().unwrap().push(json!({"name":"NewDex"}));
    s.install_dexes(&dexes).unwrap();
    s.install_hip3("NewDex", &empty, now()).unwrap();
    assert_eq!(s.markets.dexes["NewDex"].status, "empty");

    let odd = json!([
        {"universe":[{"name":"ODD","szDecimals":2}]},
        [{"markPx":"","midPx":null,"prevDayPx":"0","dayNtlVlm":"0"}]
    ]);
    s.install_hip3("NewDex", &odd, now()).unwrap();
    let i = s.known("ODD").unwrap();
    assert_eq!(i.key, MarketKey::hip3("NewDex", "ODD"));
    let r = view::row(&s, &e.cfg, i, now());
    assert!(r["markPx"].is_null());
    assert!(r["midPx"].is_null());
    assert_eq!(r["dayNtlVlm"], "0");
    assert!(r["changePct"].is_null());
}

#[test]
fn hip3_filters_delisted_and_isolates_watchlist() {
    let (e, _) = memory();
    load(&e);
    let active = view::list(&e.lock(), &e.cfg, &json!({"mode":"hip3"}), now());
    assert!(!active.is_empty());
    assert!(active.iter().all(|r| r["isDelisted"] != true));
    let all = view::list(
        &e.lock(),
        &e.cfg,
        &json!({"mode":"hip3","includeDelisted":true}),
        now(),
    );
    assert!(all.len() > active.len());
    let filtered = view::list(
        &e.lock(),
        &e.cfg,
        &json!({"mode":"hip3","dex":"xyz","category":"indices"}),
        now(),
    );
    assert!(!filtered.is_empty());
    assert!(
        filtered
            .iter()
            .all(|r| r["dex"] == "xyz" && r["category"] == "indices")
    );

    for coin in ["xyz:XYZ100", "abcd:USA500", "@107"] {
        dispatch(&e, "watch", &json!({"symbol":coin,"enabled":true})).unwrap();
    }
    let watch = view::list(&e.lock(), &e.cfg, &json!({"mode":"watch"}), now());
    assert_eq!(watch.len(), 3);
    assert!(
        watch
            .iter()
            .any(|r| r["symbol"] == "abcd:USA500" && r["isDelisted"] == true)
    );
    let only = view::list(
        &e.lock(),
        &e.cfg,
        &json!({"mode":"hip3","watchOnly":true}),
        now(),
    );
    assert_eq!(only.len(), 1);
    dispatch(&e, "watch", &json!({"symbol":"@107","enabled":false})).unwrap();
    assert_eq!(e.lock().watchlist.len(), 2);
}

#[test]
fn hip3_pac_replays_snapshots_and_merges_deltas() {
    let (e, _) = memory();
    load(&e);
    let mut s = e.lock();
    let messages = fixture("ws-pac");
    s.apply_hip3_pac(&messages[0]["data"], now());
    let decoded = decode(&messages[0]["data"]).unwrap();
    let xyz = decoded
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p[0] == "xyz")
        .unwrap();
    let first = s.markets.dexes["xyz"].universe[0].clone();
    assert_eq!(s.contexts[&first].get("markPx"), get(&xyz[1][0], "markPx"));
    s.pac_synced = true;

    let before = s.contexts[&first].clone();
    let len = s.markets.dexes["xyz"].universe.len();
    let mut delta = vec![json!({}); len];
    s.apply_hip3_pac(&encode(&json!([["xyz", delta.clone()]])), now());
    assert_eq!(s.contexts[&first].raw, before.raw);

    delta[0] = json!({"markPx":"123.45","midPx":null});
    s.apply_hip3_pac(&encode(&json!([["xyz", delta.clone()]])), now());
    assert_eq!(s.contexts[&first].get("markPx"), Some(dec("123.45").unwrap()));
    assert_eq!(s.contexts[&first].get("midPx"), None);
    assert_eq!(
        s.contexts[&first].get("openInterest"),
        before.get("openInterest")
    );

    // An invalid field isolates the whole DEX update.
    delta[0] = json!({"markPx":123});
    s.apply_hip3_pac(&encode(&json!([["xyz", delta]])), now());
    assert_eq!(s.contexts[&first].get("markPx"), Some(dec("123.45").unwrap()));
    assert!(s.errors.contains_key("pac:xyz"));

    s.apply_hip3_pac(&encode(&json!([["xyz",[]]])), now());
    assert_eq!(s.markets.dexes["xyz"].status, "noStreamData");
    assert!(s.contexts.contains_key(&first));

    s.reset_market_streams();
    s.pac_synced = false;
    let mut fresh = vec![json!({}); len];
    fresh[0] = json!({"markPx":"200"});
    s.apply_hip3_pac(&encode(&json!([["xyz", fresh]])), now());
    assert_eq!(s.contexts[&first].get("markPx"), Some(dec("200").unwrap()));
    assert_eq!(s.contexts[&first].get("openInterest"), None);
}

#[test]
fn spot_maps_tokens_pairs_and_contexts_separately() {
    let (e, _) = memory();
    load(&e);
    let s = e.lock();
    let hype = s.known("@107").unwrap();
    assert_eq!(hype.key.id(), "hyperliquid|spot|spot|@107");
    assert_eq!(hype.asset_index, 107);
    assert_eq!(hype.raw["baseToken"]["tokenIndex"], 150);
    assert_eq!(hype.raw["displaySymbol"], "HYPE/USDC");
    assert!(s.known("HYPE").is_err());
    assert!(s.known("PURR/USDC").is_ok());

    let raw = fixture("rest-spotMetaAndAssetCtxs");
    let ctx = raw[1]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["coin"] == "@107")
        .unwrap();
    assert_eq!(s.contexts["@107"].get("markPx"), get(ctx, "markPx"));
    assert_eq!(
        s.markets
            .instruments
            .values()
            .filter(|i| i.key.market_type == "spot")
            .count(),
        raw[0]["universe"].as_array().unwrap().len()
    );
    let r = view::row(&s, &e.cfg, hype, now());
    for field in ["funding", "openInterest", "oraclePx", "maxLeverage", "premium"] {
        assert!(r[field].is_null(), "{field}");
    }
    assert_eq!(r["priceBasis"], "midPx");
}

#[test]
fn spot_isolates_invalid_pairs_and_rejects_ambiguous_contexts() {
    let (e, _) = memory();
    load(&e);
    let mut s = e.lock();
    let mut v = fixture("rest-spotMetaAndAssetCtxs");
    let duplicate = v[0]["universe"][0].clone();
    v[0]["universe"].as_array_mut().unwrap().push(duplicate);
    v[0]["universe"][1]["tokens"] = json!([999999, 0]);
    s.install_spot(&v, now()).unwrap();
    assert!(s.errors.contains_key("spot"));
    assert_eq!(s.markets.instruments["PURR/USDC"].is_delisted, Some(true));
    assert_eq!(s.markets.instruments["@1"].is_delisted, Some(true));

    let ambiguous = json!([
        {"tokens":[],"universe":[{"name":"@0","index":0,"tokens":[0,0]}]},
        []
    ]);
    assert!(s.install_spot(&ambiguous, now()).is_err());
    assert!(s.known("@107").is_ok());
}

#[test]
fn spot_sac_replays_snapshots_and_caches_unknown_keys() {
    let (e, _) = memory();
    load(&e);
    let mut s = e.lock();
    let messages = fixture("ws-sac");
    s.handle_ws(&messages[0], now(), false).unwrap();
    assert!(s.markets.sac_synced);
    let decoded = decode(&messages[0]["data"]).unwrap();
    assert_eq!(
        s.contexts["@107"].get("markPx"),
        get(&decoded["@107"], "markPx")
    );
    assert!(!s.markets.sac_unknown.is_empty());
    assert!(!s.contexts.keys().any(|k| k.starts_with('#')));

    let before = s.contexts["@107"].clone();
    s.apply_sac(
        &encode(&json!({"@107":{"midPx":"12.5"},"@99999":{"markPx":"3"}})),
        now(),
    )
    .unwrap();
    assert_eq!(s.contexts["@107"].get("midPx"), Some(dec("12.5").unwrap()));
    assert_eq!(s.contexts["@107"].get("markPx"), before.get("markPx"));

    // A newly discovered pair receives its cached context.
    let mut meta = fixture("rest-spotMetaAndAssetCtxs");
    meta[0]["universe"]
        .as_array_mut()
        .unwrap()
        .push(json!({"name":"@99999","index":99999,"tokens":[1,0],"isCanonical":false}));
    s.install_spot(&meta, now()).unwrap();
    assert_eq!(s.contexts["@99999"].get("markPx"), Some(dec("3").unwrap()));

    s.disconnected(now(), "test");
    assert!(!s.markets.sac_synced);
    s.apply_sac(&encode(&json!({"@107":{"markPx":"10"}})), now())
        .unwrap();
    assert_eq!(s.contexts["@107"].get("markPx"), Some(dec("10").unwrap()));
    assert_eq!(s.contexts["@107"].get("midPx"), None);
}

#[test]
fn detail_subscriptions_and_books_work_for_both_markets() {
    let (e, _) = memory();
    load(&e);
    for (coin, mode) in [("xyz:XYZ100", "hip3"), ("@142", "spot")] {
        dispatch(
            &e,
            "view",
            &json!({"owner":"ui","mode":mode,"detail":coin,"interval":"1m"}),
        )
        .unwrap();
        let mut s = e.lock();
        assert!(s.subs.has("l2", coin, None));
        assert!(s.subs.has("trades", coin, None));
        assert!(s.subs.has("bbo", coin, None));
        assert!(s.subs.has("candle", coin, Some("1m")));
        if mode == "spot" {
            assert!(!s.subs.has("l2", "xyz:XYZ100", None));
            assert!(s.subs.entries.values().any(|x| x.message["type"] == "sac"));
        }
        let books = fixture(&format!("ws-{mode}-l2"));
        for m in books.as_array().unwrap() {
            s.handle_ws(m, now(), true).unwrap();
        }
        let b = &s.books[coin];
        assert_eq!(b.coin, coin);
        assert!(matches!(b.state.as_str(), "Snapshot" | "Synced"));
        assert!(b.bids.len() <= 20 && b.asks.len() <= 20);
        assert!(b.bids.windows(2).all(|w| w[0].price > w[1].price));
        assert!(b.asks.windows(2).all(|w| w[0].price < w[1].price));
        for channel in ["bbo", "trades", "candle"] {
            for m in fixture(&format!("ws-{mode}-{channel}")).as_array().unwrap() {
                s.handle_ws(m, now(), false).unwrap();
            }
        }
        assert!(s.bbo.contains_key(coin));
        assert!(!s.trades[coin].is_empty());
        assert!(s.candles.contains_key(&(coin.into(), "1m".into())));
        let d = view::detail(&s, &e.cfg, coin, "1m", now()).unwrap();
        assert_eq!(d["instrument"]["key"]["marketType"], mode);
    }
    dispatch(&e, "release", &json!({"owner":"ui"})).unwrap();
    let s = e.lock();
    assert!(!s.subs.has("l2", "@142", None));
    assert!(!s.subs.entries.values().any(|x| x.message["type"] == "sac"));
}

#[test]
fn spot_volume_deduplicates_and_reports_coverage() {
    let (e, _) = memory();
    load(&e);
    let mut s = e.lock();
    let t = now();
    let trade = |tid: u64, time: i64, side: &str, sz: &str| json!({"coin":"@142","px":"10","sz":sz,"side":side,"time":time,"tid":tid});
    let data = json!([
        trade(1, t - 1000, "B", "0.1"),
        trade(2, t - 500, "A", "0.2"),
        trade(3, t - DAY - 1, "A", "9")
    ]);
    s.add_trades("@142", &data, "recentTrades", true).unwrap();
    s.add_trades("@142", &data, "ws:trades", true).unwrap();
    let v = s.markets.volumes["@142"].json(t);
    assert_eq!(v["volume"], "0.3");
    assert_eq!(v["complete"], false);
    assert_eq!(s.trades["@142"][1].direction(), "TakerBuy");
    assert_eq!(s.trades["@142"][2].direction(), "TakerSell");

    s.markets.volumes.get_mut("@142").unwrap().coverage_start = Some(t - DAY);
    assert_eq!(s.markets.volumes["@142"].json(t)["complete"], true);
    s.disconnected(t, "test");
    assert_eq!(s.markets.volumes["@142"].json(t)["complete"], false);
}

#[test]
fn additional_markets_survive_sqlite_restart() {
    let dir = std::env::temp_dir().join(format!(
        "quantfalcon-hl-v2-test-{}-{}",
        std::process::id(),
        now()
    ));
    let path = dir.join("test.db");
    {
        let (e, api) = engine(Db::open(&path).unwrap());
        load(&e);
        for coin in ["xyz:XYZ100", "@142"] {
            dispatch(&e, "watch", &json!({"symbol":coin,"enabled":true})).unwrap();
            e.run_job(&Job::Candles {
                coin: coin.into(),
                interval: "1d".into(),
                older: false,
            })
            .unwrap();
            e.run_job(&Job::Trades(coin.into())).unwrap();
        }
        e.run_job(&Job::Funding("xyz:XYZ100".into())).unwrap();
        e.run_job(&Job::Funding("@142".into())).unwrap();
        let calls = api.calls.lock().unwrap();
        let funding: Vec<_> = calls
            .iter()
            .filter(|c| c["type"] == "fundingHistory")
            .collect();
        assert_eq!(funding.len(), 1);
        assert_eq!(funding[0]["coin"], "xyz:XYZ100");
        assert!(!calls.iter().any(|c| c["type"] == "predictedFundings"));
        drop(calls);
        e.flush().unwrap();
    }
    {
        let (e, _) = engine(Db::open(&path).unwrap());
        e.restore().unwrap();
        e.load_cache("xyz:XYZ100", "1d").unwrap();
        e.load_cache("@142", "1d").unwrap();
        let db = e.db();
        assert_eq!(db.list("hl_watchlist").unwrap(), vec!["xyz:XYZ100", "@142"]);
        assert!(!db.funding("xyz:XYZ100", 0, i64::MAX).unwrap().is_empty());
        let stored: Vec<(String, String)> = {
            let mut q = db
                .conn
                .prepare("SELECT DISTINCT dex,symbol FROM hl_klines ORDER BY symbol")
                .unwrap();
            q.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
                .unwrap()
                .map(Result::unwrap)
                .collect()
        };
        assert!(stored.contains(&("xyz".into(), "xyz:XYZ100".into())));
        assert!(stored.contains(&("@spot".into(), "@142".into())));
        let count: i64 = db
            .conn
            .query_row("SELECT COUNT(*) FROM hl_spot_pairs", [], |r| r.get(0))
            .unwrap();
        assert!(count > 0);
        drop(db);
        let s = e.lock();
        assert_eq!(s.known("@142").unwrap().raw["displaySymbol"], "UBTC/USDC");
        assert_eq!(s.category("xyz:XYZ100").as_deref(), Some("indices"));
        assert!(!s.candles[&("@142".into(), "1d".into())].is_empty());
        assert_eq!(
            s.trades["@142"][0].key,
            MarketKey::spot("@142")
        );
        assert_eq!(s.contexts["xyz:XYZ100"].source, "sqlite");
    }
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn market_keys_distinguish_market_types() {
    let keys = [
        MarketKey::main("BTC"),
        MarketKey::hip3("xyz", "xyz:BTC"),
        MarketKey::spot("BTC/USDC"),
    ];
    let set: std::collections::HashSet<_> = keys.iter().map(MarketKey::id).collect();
    assert_eq!(set.len(), 3);
    assert_eq!(MarketKey::infer("BTC"), keys[0]);
    assert_eq!(MarketKey::infer("xyz:BTC"), keys[1]);
    assert_eq!(MarketKey::infer("BTC/USDC"), keys[2]);
    assert_ne!(
        MarketKey::hip3("spot", "spot:BTC").storage_dex(),
        MarketKey::spot("@1").storage_dex()
    );
}
