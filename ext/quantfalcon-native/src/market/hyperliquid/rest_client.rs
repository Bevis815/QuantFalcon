// SPDX-License-Identifier: GPL-3.0-only
use super::model::*;
use serde_json::{Value, json};
use std::collections::{BTreeMap, VecDeque};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

#[derive(Clone, Debug)]
pub struct Config {
    pub oi_interval_ms: i64,
    pub fast_window_ms: i64,
    pub current_window_ms: i64,
    pub sample_tolerance_ms: i64,
    pub rest_weight_per_minute: usize,
    pub max_subscriptions: usize,
    pub ws_messages_per_minute: usize,
    pub ws_connections_per_minute: usize,
    pub retention_days: i64,
    pub record_book_events: bool,
    pub timeout_ms: u64,
}
impl Config {
    pub fn load() -> Self {
        fn n(name: &str, default: i64, min: i64, max: i64) -> i64 {
            std::env::var(format!("QUANTFALCON_HL_{name}"))
                .ok()
                .and_then(|v| v.parse::<i64>().ok())
                .filter(|v| *v >= min && *v <= max)
                .unwrap_or(default)
        }
        Self {
            oi_interval_ms: n("OI_SECONDS", 60, 1, 3600) * 1000,
            fast_window_ms: n("FAST_SECONDS", 60, 1, 86400) * 1000,
            current_window_ms: n("CURRENT_SECONDS", 300, 1, 86400) * 1000,
            sample_tolerance_ms: n("SAMPLE_TOLERANCE_SECONDS", 60, 1, 86400) * 1000,
            rest_weight_per_minute: n("REST_WEIGHT", 1200, 100, 1200) as usize,
            max_subscriptions: n("MAX_SUBSCRIPTIONS", 1000, 10, 1000) as usize,
            ws_messages_per_minute: n("WS_MESSAGES", 2000, 10, 2000) as usize,
            ws_connections_per_minute: n("WS_CONNECTIONS", 30, 1, 30) as usize,
            retention_days: n("RETENTION_DAYS", 30, 1, 3650),
            record_book_events: n("RECORD_BOOK_EVENTS", 0, 0, 1) == 1,
            timeout_ms: n("TIMEOUT_MS", 10000, 1000, 60000) as u64,
        }
    }
    pub fn json(&self) -> Value {
        json!({"oiIntervalMs":self.oi_interval_ms,"fastWindowMs":self.fast_window_ms,
        "currentWindowMs":self.current_window_ms,"sampleToleranceMs":self.sample_tolerance_ms,
        "restWeightPerMinute":self.rest_weight_per_minute,"maxSubscriptions":self.max_subscriptions,
        "retentionDays":self.retention_days,"recordBookEvents":self.record_book_events})
    }
}

pub fn jitter(max: u64) -> u64 {
    static SEED: AtomicU64 = AtomicU64::new(0);
    let x = SEED.fetch_add(0x9e3779b97f4a7c15, Ordering::Relaxed) ^ (now() as u64);
    let mut z = x.wrapping_add(0x9e3779b97f4a7c15);
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d049bb133111eb);
    (z ^ (z >> 31)) % (max + 1)
}

pub fn backoff(attempt: u32) -> Duration {
    let base = (500u64 << attempt.min(6)).min(30_000);
    Duration::from_millis((base + jitter(base / 4)).min(30_000))
}

#[derive(Default)]
pub struct Window {
    entries: VecDeque<(Instant, usize)>,
}
impl Window {
    fn prune(&mut self) {
        while self
            .entries
            .front()
            .is_some_and(|(t, _)| t.elapsed() >= Duration::from_secs(60))
        {
            self.entries.pop_front();
        }
    }
    pub fn used(&mut self) -> usize {
        self.prune();
        self.entries.iter().map(|x| x.1).sum()
    }
    pub fn take(&mut self, weight: usize, limit: usize) -> bool {
        if self.used() + weight > limit {
            return false;
        }
        self.record(weight);
        true
    }
    pub fn record(&mut self, weight: usize) {
        if weight > 0 {
            self.entries.push_back((Instant::now(), weight));
        }
    }
}

pub fn base_weight(kind: &str) -> usize {
    match kind {
        "l2Book" | "allMids" => 2,
        _ => 20,
    }
}
pub fn extra_weight(kind: &str, count: usize) -> usize {
    match kind {
        "candleSnapshot" => count / 60,
        "recentTrades" | "fundingHistory" => count / 20,
        _ => 0,
    }
}

pub trait Transport: Send + Sync {
    fn info(&self, body: Value) -> Res<Value>;
}

pub struct RestClient {
    agent: ureq::Agent,
    url: String,
    limit: usize,
    window: Mutex<Window>,
    usage: Mutex<BTreeMap<String, usize>>,
}

impl RestClient {
    pub fn new(cfg: &Config) -> Self {
        let tls = ureq::tls::TlsConfig::builder()
            .provider(ureq::tls::TlsProvider::NativeTls)
            .root_certs(ureq::tls::RootCerts::PlatformVerifier)
            .build();
        let config = ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_millis(cfg.timeout_ms)))
            .http_status_as_error(false)
            .max_redirects(0)
            .tls_config(tls)
            .build();
        Self {
            agent: config.into(),
            url: "https://api.hyperliquid.xyz/info".into(),
            limit: cfg.rest_weight_per_minute,
            window: Mutex::new(Window::default()),
            usage: Mutex::new(BTreeMap::new()),
        }
    }
    pub fn usage(&self) -> Value {
        let used = self.window.lock().unwrap_or_else(|e| e.into_inner()).used();
        json!({"used":used,"limit":self.limit,"byType":*self.usage.lock().unwrap_or_else(|e|e.into_inner())})
    }
    fn account(&self, kind: &str, weight: usize) {
        *self
            .usage
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .entry(kind.into())
            .or_default() += weight;
    }
}

impl Transport for RestClient {
    fn info(&self, body: Value) -> Res<Value> {
        let kind = text(&body, "type")?.to_string();
        if !matches!(
            kind.as_str(),
            "metaAndAssetCtxs"
                | "meta"
                | "l2Book"
                | "candleSnapshot"
                | "recentTrades"
                | "fundingHistory"
                | "predictedFundings"
                | "perpDexs"
                | "allPerpMetas"
                | "perpCategories"
                | "perpConciseAnnotations"
                | "perpAnnotation"
                | "perpsAtOpenInterestCap"
                | "perpDexStatus"
                | "perpDexLimits"
                | "spotMeta"
                | "spotMetaAndAssetCtxs"
                | "tokenDetails"
        ) {
            return Err(format!("Hyperliquid 只读行情不允许请求 {kind}"));
        }
        let base = base_weight(&kind);
        let mut last = String::new();
        for attempt in 0..3 {
            let started = Instant::now();
            loop {
                if self
                    .window
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .take(base, self.limit)
                {
                    break;
                }
                if started.elapsed() > Duration::from_secs(65) {
                    return Err("Hyperliquid REST 请求等待限流超时".into());
                }
                std::thread::sleep(Duration::from_millis(200));
            }
            self.account(&kind, base);
            let response = self
                .agent
                .post(&self.url)
                .header("Content-Type", "application/json")
                .send(body.to_string());
            let mut retry_after = None;
            match response {
                Ok(mut r) => {
                    let status = r.status().as_u16();
                    if status == 200 {
                        let raw = r
                            .body_mut()
                            .with_config()
                            .limit(16 * 1024 * 1024)
                            .read_to_string()
                            .map_err(err)?;
                        let v: Value = serde_json::from_str(&raw).map_err(err)?;
                        let extra = extra_weight(&kind, v.as_array().map_or(0, Vec::len));
                        self.window
                            .lock()
                            .unwrap_or_else(|e| e.into_inner())
                            .record(extra);
                        self.account(&kind, extra);
                        return Ok(v);
                    }
                    last = format!("{kind}: HTTP {status}");
                    if status != 429 && status != 408 && status < 500 {
                        return Err(last);
                    }
                    retry_after = r
                        .headers()
                        .get("retry-after")
                        .and_then(|h| h.to_str().ok())
                        .and_then(|h| h.parse::<u64>().ok());
                }
                Err(e) => last = format!("{kind}: {e}"),
            }
            if attempt < 2 {
                let delay = backoff(attempt).max(Duration::from_secs(retry_after.unwrap_or(0).min(30)));
                std::thread::sleep(delay);
            }
        }
        Err(last)
    }
}

pub fn market_request() -> Value {
    json!({"type":"metaAndAssetCtxs","dex":""})
}

pub fn fetch_candles(
    api: &dyn Transport,
    coin: &str,
    interval: &str,
    start: i64,
    end: i64,
) -> Res<Vec<Candle>> {
    let step = interval_ms(interval).ok_or("不支持的周期")?;
    if !INTERVALS.contains(&interval) {
        return Err("不支持的官方周期".into());
    }
    let mut cursor = start;
    let mut out = BTreeMap::new();
    while cursor <= end {
        let window_end = end.min(cursor.saturating_add(step * 499));
        let v = api.info(json!({"type":"candleSnapshot","req":{"coin":coin,"interval":interval,"startTime":cursor,"endTime":window_end}}))?;
        let a = v.as_array().ok_or("K 线响应不是数组")?;
        let t = now();
        let mut latest = None;
        for item in a {
            let c = Candle::parse(item, t)?;
            if c.key.symbol != coin || c.interval != interval {
                return Err("K 线响应与请求的合约或周期不匹配".into());
            }
            latest = Some(latest.map_or(c.open_time, |x: i64| x.max(c.open_time)));
            out.insert(c.open_time, c);
        }
        // If the server truncated the window, continue from the last returned candle.
        match latest {
            Some(last) if a.len() >= 5000 && last < window_end && last >= cursor => {
                cursor = last + 1;
            }
            _ => cursor = window_end.saturating_add(1),
        }
    }
    Ok(out.into_values().collect())
}

pub fn fetch_funding(api: &dyn Transport, coin: &str, start: i64, end: i64) -> Res<Vec<Value>> {
    let mut cursor = start;
    let mut out: BTreeMap<i64, Value> = BTreeMap::new();
    for _ in 0..20 {
        if cursor > end {
            break;
        }
        let v = api.info(json!({"type":"fundingHistory","coin":coin,"startTime":cursor,"endTime":end}))?;
        let a = v.as_array().ok_or("资金费率响应不是数组")?;
        if a.is_empty() {
            break;
        }
        let mut last = cursor - 1;
        for f in a {
            if text(f, "coin")? != coin {
                return Err("资金费率合约不匹配".into());
            }
            req_dec(f, "fundingRate")?;
            opt(&f["premium"])?;
            let t = int(f, "time")?;
            last = last.max(t);
            if t >= start && t <= end {
                out.insert(t, f.clone());
            }
        }
        if a.len() < 500 || last < cursor {
            break;
        }
        cursor = last + 1;
    }
    Ok(out.into_values().collect())
}
