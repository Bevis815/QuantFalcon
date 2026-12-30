// SPDX-License-Identifier: GPL-3.0-only
use super::engine::*;
use super::model::*;
use super::protocol::Subscriptions;
use super::rest_client::*;
use super::storage::Write;
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap};
use std::net::{TcpStream, ToSocketAddrs};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tungstenite::{Message, WebSocket};

type Socket = WebSocket<native_tls::TlsStream<TcpStream>>;

fn connect() -> Res<Socket> {
    let host = "api.hyperliquid.xyz";
    let addrs = (host, 443).to_socket_addrs().map_err(err)?;
    let mut last = String::from("无法解析 Hyperliquid 地址");
    let mut tcp = None;
    for addr in addrs {
        match TcpStream::connect_timeout(&addr, Duration::from_secs(8)) {
            Ok(s) => {
                tcp = Some(s);
                break;
            }
            Err(e) => last = e.to_string(),
        }
    }
    let tcp = tcp.ok_or(last)?;
    tcp.set_read_timeout(Some(Duration::from_secs(8))).map_err(err)?;
    tcp.set_write_timeout(Some(Duration::from_secs(8))).map_err(err)?;
    let _ = tcp.set_nodelay(true);
    let tls = native_tls::TlsConnector::new()
        .map_err(err)?
        .connect(host, tcp)
        .map_err(err)?;
    let (socket, _) = tungstenite::client("wss://api.hyperliquid.xyz/ws", tls).map_err(err)?;
    socket
        .get_ref()
        .get_ref()
        .set_read_timeout(Some(Duration::from_millis(150)))
        .map_err(err)?;
    Ok(socket)
}

pub fn start(e: Arc<Engine>) {
    {
        let mut s = e.lock();
        let limit = e.cfg.max_subscriptions;
        let alert_kinds: Vec<String> = s
            .alerts
            .iter()
            .filter(|a| a["status"] == "active")
            .filter_map(|a| a["symbol"].as_str())
            .map(|c| s.market_key(c).market_type)
            .filter(|k| k != "perp")
            .collect();
        for kind in alert_kinds {
            s.enable_market(&kind);
        }
        let _ = s.rebuild_subscriptions(limit);
    }
    let a = e.clone();
    std::thread::Builder::new()
        .name("hyperliquid-ws".into())
        .spawn(move || websocket_loop(a))
        .expect("start Hyperliquid websocket thread");

    // Two REST workers keep detail requests responsive while visible-row statistics load.
    for n in 0..2 {
        let a = e.clone();
        std::thread::Builder::new()
            .name(format!("hyperliquid-rest-{n}"))
            .spawn(move || worker(a, n))
            .expect("start Hyperliquid REST thread");
    }
    std::thread::Builder::new()
        .name("hyperliquid-storage".into())
        .spawn(move || maintenance(e))
        .expect("start Hyperliquid storage thread");
}

fn job_scope(job: &Job) -> String {
    match job {
        Job::Refresh => "refresh".into(),
        Job::Cache(c, _) => format!("cache:{c}"),
        Job::Candles { coin, interval, .. } => format!("candles:{coin}:{interval}"),
        Job::Trades(c) => format!("trades:{c}"),
        Job::Book(c) => format!("book-rest:{c}"),
        Job::Funding(c) => format!("funding:{c}"),
        Job::FundingRange(c, _) => format!("funding-history:{c}"),
        Job::Predicted => "predicted".into(),
        Job::Stats(c) => format!("stats:{c}"),
        Job::DiscoverHip3 => "hip3".into(),
        Job::Hip3(d) => format!("hip3:{d}"),
        Job::Hip3Categories => "hip3:categories".into(),
        Job::DiscoverSpot => "spot".into(),
        Job::TokenDetails(t) => format!("token:{t}"),
        Job::Annotation(c) => format!("annotation:{c}"),
        Job::DexInfo(d) => format!("dex:{d}"),
    }
}

fn worker(e: Arc<Engine>, n: usize) {
    loop {
        let job = {
            let mut s = e.lock();
            loop {
                let job = s.high.pop_front().or_else(|| {
                    // Reserve worker 0 for high-priority work when possible.
                    if n == 1 || s.running.is_empty() {
                        s.low.pop_front()
                    } else {
                        None
                    }
                });
                if let Some(job) = job {
                    s.queued.remove(&job);
                    s.running.insert(job.clone());
                    break job;
                }
                s = e
                    .wake
                    .wait_timeout(s, Duration::from_millis(500))
                    .unwrap_or_else(|e| e.into_inner())
                    .0;
            }
        };
        // Skip background statistics for rows that are no longer visible.
        let skip = {
            let s = e.lock();
            match &job {
                Job::Stats(c) => !s.owners.values().any(|o| {
                    o.visible.contains(c)
                        || o.detail.as_ref().is_some_and(|(d, _)| d == c)
                }),
                _ => false,
            }
        };
        let result = if skip { Ok(()) } else { e.run_job(&job) };
        let mut s = e.lock();
        s.running.remove(&job);
        let scope = job_scope(&job);
        if skip {
            s.fetched.remove(&job);
        } else {
            match result {
                Ok(()) => {
                    s.errors.remove(&scope);
                }
                Err(error) => s.diagnostic(&scope, error),
            }
        }
    }
}

fn maintenance(e: Arc<Engine>) {
    let mut last_refresh = now();
    let mut last_prune = 0;
    let mut last_book = 0;
    loop {
        std::thread::sleep(Duration::from_secs(1));
        let t = now();
        {
            let mut s = e.lock();
            let expired: Vec<String> = s
                .owners
                .iter()
                .filter(|(_, o)| t - o.seen > 15_000)
                .map(|(k, _)| k.clone())
                .collect();
            if !expired.is_empty() {
                for k in expired {
                    s.owners.remove(&k);
                }
                let _ = s.rebuild_subscriptions(e.cfg.max_subscriptions);
            }
            s.subs.expire(t, 1500);
            s.maintain_market_coverage(t);
            if s.last_oi == 0 || t - s.last_oi >= e.cfg.oi_interval_ms {
                s.sample_oi(t, e.cfg.oi_interval_ms);
            }
            if t - last_book >= 60_000 {
                last_book = t;
                let books: Vec<Write> = s
                    .books
                    .iter()
                    .filter(|(_, b)| {
                        matches!(b.state.as_str(), "Snapshot" | "Synced")
                            && s.subs.has("l2", &b.coin, None)
                    })
                    .map(|(c, b)| Write::Book {
                        key: s.market_key(c),
                        time: b.time,
                        data: b.json(20),
                    })
                    .collect();
                s.pending.extend(books);
            }
            if s.initialized && t - last_refresh >= 60_000 {
                last_refresh = t;
                s.enqueue(Job::Refresh, false);
            }
            // Bound memory used by contracts that are no longer displayed.
            let active: std::collections::HashSet<String> = s
                .owners
                .values()
                .flat_map(|o| {
                    o.visible
                        .iter()
                        .cloned()
                        .chain(o.detail.iter().map(|d| d.0.clone()))
                })
                .collect();
            if s.candles.len() > 120 {
                let remove: Vec<_> = s
                    .candles
                    .keys()
                    .filter(|(c, _)| !active.contains(c))
                    .cloned()
                    .collect();
                for k in remove {
                    s.candles.remove(&k);
                    s.loaded.remove(&k);
                    s.fetched.retain(|j, _| match j {
                        Job::Stats(c) => c != &k.0,
                        Job::Candles { coin, interval, .. } => {
                            !(coin == &k.0 && wire_interval(interval) == k.1)
                        }
                        _ => true,
                    });
                }
            }
            let State {
                books,
                bbo,
                subs,
                ..
            } = &mut *s;
            books.retain(|c, _| subs.has("l2", c, None));
            bbo.retain(|c, _| subs.has("bbo", c, None));
        }
        e.wake.notify_all();
        let _ = e.flush();
        if t - last_prune >= HOUR {
            last_prune = t;
            if let Err(error) = e.db().prune(t, e.cfg.retention_days) {
                e.lock().diagnostic("storage", error);
            }
        }
    }
}

fn websocket_loop(e: Arc<Engine>) {
    let mut attempt = 0u32;
    let mut connections = Window::default();
    let mut first = true;
    loop {
        let refresh = e.refresh_market();
        if let Err(error) = refresh {
            let mut s = e.lock();
            s.diagnostic("refresh", error.clone());
            if !s.initialized {
                s.connection = "reconnecting".into();
                drop(s);
                std::thread::sleep(backoff(attempt));
                attempt = attempt.saturating_add(1);
                continue;
            }
            // Cached metadata may be outdated; wait for a successful refresh before mapping pac.
            drop(s);
            std::thread::sleep(backoff(attempt));
            attempt = attempt.saturating_add(1);
            continue;
        }
        while !connections.take(1, e.cfg.ws_connections_per_minute) {
            std::thread::sleep(Duration::from_secs(1));
        }
        {
            let mut s = e.lock();
            s.connection = "connecting".into();
            s.pac_synced = false;
            s.force_reconnect = false;
            s.reset_market_streams();
        }
        let started = Instant::now();
        let result = connect().and_then(|mut socket| {
            {
                let mut s = e.lock();
                s.connection = "connected".into();
                s.generation += 1;
                s.last_message = now();
                s.errors.remove("connection");
                if !first {
                    s.reconnects += 1;
                }
                let generation = s.generation;
                s.event(
                    "ConnectionStateChanged",
                    None,
                    None,
                    "websocket",
                    json!({"state":"connected","generation":generation}),
                );
            }
            let reconnect = !first;
            first = false;
            let r = session(&e, &mut socket, reconnect);
            let _ = socket.close(None);
            r
        });
        let reason = result.err().unwrap_or_else(|| "连接已关闭".into());
        {
            let mut s = e.lock();
            s.disconnected(now(), &reason);
        }
        if started.elapsed() > Duration::from_secs(30) {
            attempt = 0;
        }
        std::thread::sleep(backoff(attempt));
        attempt = attempt.saturating_add(1);
    }
}

fn send(socket: &mut Socket, messages: &mut Window, limit: usize, method: &str, sub: &Value) -> Res<bool> {
    if !messages.take(1, limit) {
        return Ok(false);
    }
    socket
        .send(Message::Text(
            json!({"method":method,"subscription":sub}).to_string().into(),
        ))
        .map_err(err)?;
    Ok(true)
}

fn session(e: &Arc<Engine>, socket: &mut Socket, reconnect: bool) -> Res<()> {
    let mut active: BTreeMap<String, Value> = BTreeMap::new();
    let mut messages = Window::default();
    let mut last_ping = now();
    let mut delayed: HashMap<String, i64> = HashMap::new();
    let mut recovered = !reconnect;
    let connected_at = now();

    loop {
        let t = now();
        let (desired, resets) = {
            let mut s = e.lock();
            if s.force_reconnect {
                s.force_reconnect = false;
                return Err("合约列表或行情映射发生变化，重新同步".into());
            }
            if t - s.last_message > 60_000 {
                return Err("WebSocket 心跳超时".into());
            }
            if !s.pac_synced && t - connected_at > 20_000 {
                return Err("等待 pac 全量快照超时".into());
            }
            s.subs.expire(t, 1500);
            let desired: BTreeMap<String, Value> = s
                .subs
                .entries
                .iter()
                .map(|(k, v)| (k.clone(), v.message.clone()))
                .collect();
            let resets: Vec<String> = s.reset_books.drain().collect();
            (desired, resets)
        };

        for coin in resets {
            let m = json!({"type":"l2","c":coin});
            let k = Subscriptions::key(&m);
            if active.contains_key(&k) {
                if send(socket, &mut messages, e.cfg.ws_messages_per_minute, "unsubscribe", &m)? {
                    active.remove(&k);
                    delayed.insert(k, t + 1000);
                } else {
                    e.lock().reset_books.insert(coin);
                }
            }
        }

        // Unsubscribe before subscribing, especially when switching candle intervals.
        let removed: Vec<String> = active
            .keys()
            .filter(|k| !desired.contains_key(*k))
            .cloned()
            .collect();
        for k in removed {
            let m = active[&k].clone();
            if send(socket, &mut messages, e.cfg.ws_messages_per_minute, "unsubscribe", &m)? {
                active.remove(&k);
                if m["type"] == "sac" {
                    e.lock().markets.sac_synced = false;
                }
                if m["type"] == "trades" {
                    if let Some(c) = m["coin"].as_str() {
                        if let Some(v) = e.lock().markets.volumes.get_mut(c) {
                            v.coverage_start = None;
                        }
                    }
                }
                if m["type"] == "l2" {
                    if let Some(c) = m["c"].as_str() {
                        let mut s = e.lock();
                        s.books.remove(c);
                    }
                }
            }
        }

        let mut ordered: Vec<(&String, &Value)> = desired.iter().collect();
        ordered.sort_by_key(|(_, m)| if m["type"] == "pac" { 0 } else { 1 });
        for (k, m) in ordered {
            if active.contains_key(k) || delayed.get(k).is_some_and(|until| t < *until) {
                continue;
            }
            if send(socket, &mut messages, e.cfg.ws_messages_per_minute, "subscribe", m)? {
                active.insert(k.clone(), m.clone());
                delayed.remove(k);
                let mut s = e.lock();
                if m["type"] == "sac" {
                    s.markets.sac_synced = false;
                }
                if m["type"] == "l2" {
                    if let Some(c) = m["c"].as_str() {
                        // A new subscription must begin with its own snapshot.
                        if let Some(b) = s.books.get(c).cloned() {
                            if b.source == "ws:l2" {
                                let mut b = (*b).clone();
                                b.state = "OutOfSync".into();
                                s.books.insert(c.into(), Arc::new(b));
                            }
                        }
                    }
                }
            } else {
                break;
            }
        }

        if !recovered && e.lock().pac_synced {
            recovered = true;
            let mut s = e.lock();
            let details: Vec<(String, String)> = s
                .owners
                .values()
                .filter_map(|o| o.detail.clone())
                .collect();
            for (coin, interval) in details {
                s.enqueue(
                    Job::Candles {
                        coin: coin.clone(),
                        interval,
                        older: false,
                    },
                    true,
                );
                s.enqueue(
                    Job::Candles {
                        coin: coin.clone(),
                        interval: "1d".into(),
                        older: false,
                    },
                    true,
                );
                s.enqueue(Job::Trades(coin), true);
            }
            s.fetched.retain(|j, _| !matches!(j, Job::Stats(_)));
            s.resubscribed = active.len();
            let since = s.disconnected_at.take();
            s.event(
                "DataGapDetected",
                None,
                None,
                "websocket",
                json!({"from":since,"to":t,"resubscribed":active.len(),
                "recovery":"K线已请求补齐；断线期间的完整逐笔成交无法保证恢复"}),
            );
            e.wake.notify_all();
        } else if recovered && e.lock().pac_synced {
            let mut s = e.lock();
            if s.disconnected_at.is_some() {
                s.disconnected_at = None;
            }
        }

        if t - last_ping >= 20_000 {
            if messages.take(1, e.cfg.ws_messages_per_minute) {
                socket
                    .send(Message::Text(json!({"method":"ping"}).to_string().into()))
                    .map_err(err)?;
                last_ping = t;
            }
        }

        match socket.read() {
            Ok(Message::Text(text)) => {
                let msg: Value = serde_json::from_str(text.as_str()).map_err(err)?;
                let mut s = e.lock();
                if let Err(error) = s.handle_ws(&msg, now(), e.cfg.record_book_events) {
                    if msg["channel"] == "pac" {
                        return Err(error);
                    }
                    s.diagnostic("websocket", error);
                }
                if !s.high.is_empty() {
                    e.wake.notify_all();
                }
            }
            Ok(Message::Binary(bytes)) => {
                let msg: Value = serde_json::from_slice(&bytes).map_err(err)?;
                let mut s = e.lock();
                if let Err(error) = s.handle_ws(&msg, now(), e.cfg.record_book_events) {
                    if msg["channel"] == "pac" {
                        return Err(error);
                    }
                    s.diagnostic("websocket", error);
                }
            }
            Ok(Message::Close(_)) => return Err("服务器关闭了 WebSocket 连接".into()),
            Ok(_) => {
                e.lock().last_message = now();
            }
            Err(tungstenite::Error::Io(error))
                if matches!(
                    error.kind(),
                    std::io::ErrorKind::WouldBlock
                        | std::io::ErrorKind::TimedOut
                        | std::io::ErrorKind::Interrupted
                ) => {}
            Err(error) => return Err(error.to_string()),
        }
    }
}
