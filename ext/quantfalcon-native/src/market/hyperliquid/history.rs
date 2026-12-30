// SPDX-License-Identifier: GPL-3.0-only
//! History queries behind the funding-rate and open-interest pages.
//!
//! Funding rows come only from `fundingHistory`; open-interest rows come only from
//! snapshots sampled on this machine, because Hyperliquid publishes no open-interest
//! history. Missing periods stay missing and are never interpolated.
use super::engine::{Engine, Job, State};
use super::model::*;
use super::rest_client::fetch_funding;
use super::storage::Write;
use serde_json::{Value, json};

/// Time covered by one step further back in the "all" range.
const OLDER_WINDOW: i64 = 1500 * HOUR;
/// The regular funding job always covers this many days.
pub const RECENT_FUNDING_DAYS: i64 = 7;
/// A 24-hour baseline sample must lie this close to the requested time.
const BASELINE_TOLERANCE: i64 = 10 * 60_000;

/// Continuous period for which funding history was fetched in this session.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FundingSpan {
    pub from: i64,
    pub to: i64,
    /// Time of the first record the exchange has for the contract.
    pub origin: Option<i64>,
}

impl FundingSpan {
    /// Join an adjacent period. A disconnected one replaces the span only when it is newer.
    pub fn extend(&mut self, from: i64, to: i64) {
        let connected =
            self.to != 0 && from <= self.to.saturating_add(1) && to >= self.from.saturating_sub(1);
        if connected {
            self.from = self.from.min(from);
            self.to = self.to.max(to);
        } else if to > self.to {
            self.from = from;
            self.to = to;
        }
    }
    pub fn complete(&self) -> bool {
        self.to != 0 && self.origin.is_some_and(|o| self.from <= o)
    }
}

/// Days of a range, or `None` for the whole history.
fn range_days(range: &str) -> Res<Option<i64>> {
    match range {
        "1d" => Ok(Some(1)),
        "7d" => Ok(Some(7)),
        "30d" => Ok(Some(30)),
        "all" => Ok(None),
        _ => Err(format!("不支持的时间范围: {range}")),
    }
}

impl State {
    pub fn store_funding(&mut self, coin: &str, rows: Vec<Value>, from: i64, to: i64) {
        let stored = self.funding.entry(coin.into()).or_default();
        for row in rows {
            if let Some(time) = row["time"].as_i64() {
                stored.insert(time, row.clone());
                self.pending.push(Write::Funding(row));
            }
        }
        self.funding_spans.entry(coin.into()).or_default().extend(from, to);
        self.event("FundingHistoryLoaded", Some(coin), None, "fundingHistory", Value::Null);
    }

    fn has_job(&self, test: impl Fn(&Job) -> bool) -> bool {
        self.queued.iter().chain(self.running.iter()).any(test)
    }
}

impl Engine {
    /// Fetch the part of a range that is not covered yet, or one step back for `None`.
    pub fn fill_funding(&self, coin: &str, days: Option<i64>) -> Res<()> {
        let t = now();
        let span = self.lock().funding_spans.get(coin).copied().unwrap_or_default();
        let end = if span.to == 0 { t } else { span.from - 1 };
        let start = match days {
            Some(days) => t - days * DAY,
            None => {
                let origin = match span.origin {
                    Some(origin) => origin,
                    None => {
                        let first = self
                            .api
                            .info(json!({"type":"fundingHistory","coin":coin,"startTime":0}))?;
                        let first = first.as_array().ok_or("资金费率响应不是数组")?;
                        let origin = match first.first() {
                            Some(row) if text(row, "coin")? != coin => {
                                return Err("资金费率合约不匹配".into());
                            }
                            Some(row) => int(row, "time")?,
                            None => t,
                        };
                        self.lock().funding_spans.entry(coin.into()).or_default().origin = Some(origin);
                        origin
                    }
                };
                (end - OLDER_WINDOW).max(origin)
            }
        };
        if start > end {
            return Ok(());
        }
        let rows = fetch_funding(self.api.as_ref(), coin, start, end)?;
        self.lock().store_funding(coin, rows, start, end);
        Ok(())
    }

    pub fn refresh_predicted(&self) {
        let t = now();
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

/// Newest first. The interval is the time since the previous settlement, since it changed over the years.
fn funding_rows(s: &State, coin: &str, from: i64) -> Vec<Value> {
    let Some(map) = s.funding.get(coin) else {
        return vec![];
    };
    let span = s.funding_spans.get(coin).copied().unwrap_or_default();
    let mut previous = map
        .range(..from)
        .next_back()
        .map(|(time, _)| *time)
        .filter(|time| span.to != 0 && *time >= span.from);
    let mut rows: Vec<Value> = map
        .range(from..)
        .map(|(time, v)| {
            let hours = previous
                .map(|p| (time - p + HOUR / 2) / HOUR)
                .filter(|hours| *hours > 0);
            previous = Some(*time);
            json!({"time":time,"fundingRate":v["fundingRate"],"fundingPct":ds(pct(get(v,"fundingRate"))),
            "premium":v["premium"],"premiumPct":ds(pct(get(v,"premium"))),"intervalHours":hours})
        })
        .collect();
    rows.reverse();
    rows
}

pub fn funding(e: &Engine, q: &Value, t: i64) -> Res<Value> {
    let coin = text(q, "symbol")?;
    let range = text(q, "range")?;
    let days = range_days(range)?;
    let older = q["older"].as_bool().unwrap_or(false);
    let mut s = e.lock();
    s.known(coin)?;
    if s.is_spot(coin) {
        return Err("现货交易对没有资金费率".into());
    }
    let span = s.funding_spans.get(coin).copied().unwrap_or_default();
    let recent = s.has_job(|j| matches!(j, Job::Funding(c) if c == coin));
    let job = Job::FundingRange(coin.into(), days);
    match days {
        Some(days) => {
            let covered = span.to != 0 && span.from <= t - days * DAY + HOUR;
            if !covered && !(recent && days <= RECENT_FUNDING_DAYS) {
                s.enqueue_due(job, true, 15_000);
            }
        }
        None if older && !span.complete() => s.enqueue(job, true),
        None if span.origin.is_none() => s.enqueue_due(job, true, 15_000),
        None => {}
    }
    let predicted_at = s.settings.get("predictedAt").and_then(Value::as_i64).unwrap_or(0);
    if !recent && s.market_key(coin).market_type == "perp" && t - predicted_at >= 60_000 {
        s.enqueue_due(Job::Predicted, true, 15_000);
    }

    let from = days.map_or(0, |days| t - days * DAY).max(span.from);
    let rows = funding_rows(&s, coin, from);
    let loading = s.has_job(|j| match j {
        Job::FundingRange(c, _) => c == coin,
        Job::Funding(c) => c == coin && span.to == 0,
        _ => false,
    });
    let error = s
        .errors
        .get(&format!("funding-history:{coin}"))
        .or_else(|| s.errors.get(&format!("funding:{coin}")))
        .cloned();
    drop(s);
    e.wake.notify_all();

    let edge = |row: Option<&Value>| row.and_then(|r| r["time"].as_i64()).unwrap_or(0);
    let revision = format!(
        "{coin}|{range}|{}|{}|{}|{}",
        rows.len(),
        edge(rows.first()),
        edge(rows.last()),
        span.from
    );
    let unchanged = q["revision"].as_str() == Some(revision.as_str());
    Ok(json!({
        "symbol":coin,"range":range,"revision":revision,
        "rows":if unchanged {Value::Null} else {Value::Array(rows)},
        "loading":loading,"complete":span.complete(),"error":error,
        "updatedAtMs":if span.to > 0 {Some(span.to)} else {None}
    }))
}

pub fn open_interest(e: &Engine, q: &Value, t: i64) -> Res<Value> {
    let coin = text(q, "symbol")?;
    let range = text(q, "range")?;
    let days = range_days(range)?;
    let (current, received) = {
        let s = e.lock();
        s.known(coin)?;
        if s.is_spot(coin) {
            return Err("现货交易对没有未平仓量".into());
        }
        let context = s.contexts.get(coin);
        (
            context.and_then(|c| c.get("openInterest")),
            context.map_or(0, |c| c.received),
        )
    };
    // One day shows every sample; longer ranges show the last sample of each hour.
    let sample = e.cfg.oi_interval_ms;
    let (step, bucket) = match days {
        Some(1) if sample >= 60_000 => (sample, 1),
        Some(1) => (60_000, 60_000),
        _ => (HOUR.max(sample), HOUR),
    };
    let from = days.map_or(0, |days| t - days * DAY);

    let db = e.db();
    let (first, latest) = db.oi_extent(coin)?;
    let baseline = if received > 0 {
        db.oi_near(coin, received - DAY, BASELINE_TOLERANCE)?
    } else {
        None
    };
    // The minute keeps rows leaving the range from staying on screen between samples.
    let revision = format!(
        "{coin}|{range}|{}|{}|{}",
        first.unwrap_or(0),
        latest.unwrap_or(0),
        t / 60_000
    );
    let rows = if q["revision"].as_str() == Some(revision.as_str()) {
        None
    } else {
        Some(db.oi_series(coin, from, bucket)?)
    };
    drop(db);

    let rows = rows.map(|samples| {
        let mut previous: Option<&Value> = None;
        let mut rows: Vec<Value> = samples
            .iter()
            .map(|v| {
                let oi = get(v, "openInterest");
                let elapsed = previous.map(|p| v["time"].as_i64().unwrap_or(0) - p["time"].as_i64().unwrap_or(0));
                let row = json!({
                    "time":v["time"],"openInterest":ds(oi),"markPx":ds(get(v,"markPx")),
                    "avgPx":ds(get(v,"avgPx")),"notional":ds(mul(oi,get(v,"markPx"))),
                    "changePct":ds(change_pct(oi,previous.and_then(|p|get(p,"openInterest")))),
                    "gap":elapsed.is_some_and(|ms| ms > step * 5 / 2)
                });
                previous = Some(v);
                row
            })
            .collect();
        rows.reverse();
        rows
    });
    let base = baseline.as_ref().and_then(|v| get(v, "openInterest"));
    Ok(json!({
        "symbol":coin,"range":range,"revision":revision,"rows":rows,
        "sampleMs":sample,"firstMs":first,"latestMs":latest,
        "change24h":ds(sub(current,base)),"change24hPct":ds(change_pct(current,base)),
        "baselineMs":baseline.as_ref().map(|v|v["time"].clone())
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spans_join_only_adjacent_periods() {
        let mut span = FundingSpan::default();
        span.extend(100, 200);
        assert_eq!((span.from, span.to), (100, 200));
        span.extend(50, 99);
        assert_eq!((span.from, span.to), (50, 200));
        // An older disconnected period must not hide the hole between them.
        span.extend(1, 20);
        assert_eq!((span.from, span.to), (50, 200));
        span.extend(500, 600);
        assert_eq!((span.from, span.to), (500, 600));
        assert!(!span.complete());
        span.origin = Some(500);
        assert!(span.complete());
    }

    #[test]
    fn ranges_reject_unknown_names() {
        assert_eq!(range_days("7d").unwrap(), Some(7));
        assert_eq!(range_days("all").unwrap(), None);
        assert!(range_days("90d").is_err());
    }
}
