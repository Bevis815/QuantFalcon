// SPDX-License-Identifier: GPL-3.0-only
//! Starts the existing market-data sessions together while the splash screen is shown.

use crate::market::quantfalcon::bridge;
use crate::quote::{live::LivePhase, news::NewsPhase};
use nsh_core::prelude::*;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{LazyLock, Mutex};

#[derive(Clone)]
pub(crate) struct QuoteSnapshot {
    pub phase: LivePhase,
    pub channels: [&'static str; 3],
    pub tas_phase: String,
    pub loopback: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, JsObject)]
pub struct StartupSessionDto {
    pub id: String,
    pub label: String,
    /// pending, authenticated, failed, rejected, skipped
    pub state: String,
}

static QUOTE_STARTING: AtomicBool = AtomicBool::new(false);
static NEWS_STARTING: AtomicBool = AtomicBool::new(false);
static QUOTE_ERROR: AtomicBool = AtomicBool::new(false);
static NEWS_ERROR: AtomicBool = AtomicBool::new(false);
static LAST_QUOTE: LazyLock<Mutex<Option<QuoteSnapshot>>> = LazyLock::new(|| Mutex::new(None));
static LAST_NEWS: LazyLock<Mutex<NewsPhase>> = LazyLock::new(|| Mutex::new(NewsPhase::default()));

fn spawn(
    name: &str,
    running: &'static AtomicBool,
    error: &'static AtomicBool,
    action: impl FnOnce() + Send + 'static,
) {
    if running.swap(true, Ordering::SeqCst) {
        return;
    }
    error.store(false, Ordering::SeqCst);
    let result = std::thread::Builder::new().name(name.into()).spawn(move || {
        if std::panic::catch_unwind(std::panic::AssertUnwindSafe(action)).is_err() {
            error.store(true, Ordering::SeqCst);
        }
        running.store(false, Ordering::SeqCst);
    });
    if result.is_err() {
        error.store(true, Ordering::SeqCst);
        running.store(false, Ordering::SeqCst);
    }
}

pub fn start() {
    if !bridge::autostart_allowed() {
        return;
    }
    spawn("startup-news", &NEWS_STARTING, &NEWS_ERROR, || {
        crate::quote::news::start();
    });
    spawn("startup-quotes", &QUOTE_STARTING, &QUOTE_ERROR, || {
        bridge::ensure_login();
    });
}

fn item(id: &str, label: &str, state: &str) -> StartupSessionDto {
    StartupSessionDto {
        id: id.into(),
        label: label.into(),
        state: state.into(),
    }
}

pub fn status() -> Vec<StartupSessionDto> {
    if !bridge::autostart_allowed() {
        return build(None, NewsPhase::Disconnected, true, false, false, true, true);
    }
    let quote = {
        let mut last = LAST_QUOTE.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(current) = bridge::startup_snapshot() {
            *last = current;
        }
        last.clone()
    };
    let news = {
        let mut last = LAST_NEWS.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(current) = crate::quote::news::try_status_phase() {
            *last = current;
        }
        *last
    };
    let quote_starting = QUOTE_STARTING.load(Ordering::SeqCst);
    let news_starting = NEWS_STARTING.load(Ordering::SeqCst);
    let mut result = build(
        quote.as_ref(),
        news,
        false,
        quote_starting,
        news_starting,
        !crate::quote::live::option_servers_configured(),
        crate::quote::tas::tas_endpoints().is_empty(),
    );
    if QUOTE_ERROR.load(Ordering::SeqCst) {
        for session in result.iter_mut().filter(|s| s.id != "news" && s.state == "pending") {
            session.state = "failed".into();
        }
    }
    if NEWS_ERROR.load(Ordering::SeqCst) {
        if let Some(session) = result.iter_mut().find(|s| s.id == "news" && s.state == "pending") {
            session.state = "failed".into();
        }
    }
    result
}

fn build(
    quote: Option<&QuoteSnapshot>,
    news: NewsPhase,
    disabled: bool,
    quote_starting: bool,
    news_starting: bool,
    no_options: bool,
    no_tas: bool,
) -> Vec<StartupSessionDto> {
    let mut states = ["pending"; 5];
    if disabled {
        states = ["skipped"; 5];
    } else {
        if let Some(q) = quote {
            states[0] = q.channels[0];
            states[1] = q.channels[1];
            states[2] = q.channels[2];
            let main_failed = matches!(q.phase, LivePhase::Failed | LivePhase::Rejected);
            if q.phase == LivePhase::Authenticated {
                states[0] = "authenticated";
                states[1] = "authenticated";
            }
            if main_failed {
                let failure = if q.phase == LivePhase::Rejected { "rejected" } else { "failed" };
                for state in states.iter_mut().take(3) {
                    *state = failure;
                }
                states[3] = failure;
            } else {
                states[3] = match q.tas_phase.as_str() {
                    "Authenticated" => "authenticated",
                    "Rejected" => "rejected",
                    _ => "pending",
                };
            }
            if q.phase == LivePhase::Authenticated {
                if no_options || q.loopback {
                    states[2] = "skipped";
                }
                if no_tas || q.loopback {
                    states[3] = "skipped";
                }
            }
            if q.phase == LivePhase::Disconnected && !quote_starting {
                for i in [0, 1, 2, 3] {
                    states[i] = "failed";
                }
            }
        } else if !quote_starting {
            for i in [0, 1, 2, 3] {
                states[i] = "failed";
            }
        }
        if quote_starting {
            for i in [0, 1, 2, 3] {
                if matches!(states[i], "failed" | "rejected") {
                    states[i] = "pending";
                }
            }
        }
        states[4] = match news {
            NewsPhase::Authenticated => "authenticated",
            NewsPhase::Connecting | NewsPhase::LoggingIn => "pending",
            NewsPhase::Rejected => "rejected",
            NewsPhase::Failed | NewsPhase::Disconnected => "failed",
        };
        if news_starting && states[4] != "authenticated" {
            states[4] = "pending";
        }
    }
    vec![
        item("quote", "实时行情", states[0]),
        item("history", "历史行情", states[1]),
        item("option", "期权行情", states[2]),
        item("tas", "TAS 数据", states[3]),
        item("news", "资讯服务", states[4]),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reports_each_data_session_independently() {
        let quote = QuoteSnapshot {
            phase: LivePhase::Authenticated,
            channels: ["authenticated", "authenticated", "pending"],
            tas_phase: "Rejected".into(),
            loopback: false,
        };
        let rows = build(Some(&quote), NewsPhase::Authenticated, false, false, false, false, false);
        let states: Vec<_> = rows.iter().map(|r| r.state.as_str()).collect();
        assert_eq!(states, ["authenticated", "authenticated", "pending", "rejected", "authenticated"]);
        let retrying = QuoteSnapshot {
            phase: LivePhase::Authenticated,
            channels: ["authenticated", "authenticated", "pending"],
            tas_phase: "Disconnected".into(),
            loopback: false,
        };
        let rows = build(Some(&retrying), NewsPhase::Authenticated, false, false, false, false, false);
        assert_eq!(rows[3].state, "pending");
    }

    #[test]
    fn disabled_and_unconfigured_sessions_are_not_reported_as_logged_in() {
        let rows = build(None, NewsPhase::Disconnected, true, false, false, false, false);
        assert!(rows.iter().all(|r| r.state == "skipped"));
        let quote = QuoteSnapshot {
            phase: LivePhase::Authenticated,
            channels: ["authenticated", "authenticated", "pending"],
            tas_phase: String::new(),
            loopback: false,
        };
        let rows = build(Some(&quote), NewsPhase::Failed, false, false, false, true, true);
        assert_eq!(rows[2].state, "skipped");
        assert_eq!(rows[3].state, "skipped");
        assert_eq!(rows[4].state, "failed");
    }
}
