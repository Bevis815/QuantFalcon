// SPDX-License-Identifier: GPL-3.0-only
//! In-process log ring. Disk logging is a later storage task.

use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

const MAX_LINES: usize = 200;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Level {
    Info,
    Warn,
    Error,
}

impl Level {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Info => "info",
            Self::Warn => "warn",
            Self::Error => "error",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LogLine {
    pub unix_ms: u128,
    pub level: Level,
    pub module: String,
    pub message: String,
}

static LOG: Mutex<Vec<LogLine>> = Mutex::new(Vec::new());

pub fn write(level: Level, module: &str, message: impl Into<String>) {
    let line = LogLine {
        unix_ms: SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis())
            .unwrap_or(0),
        level,
        module: module.to_owned(),
        message: message.into(),
    };
    eprintln!("[{}] {}: {}", line.level.as_str(), line.module, line.message);
    let mut guard = LOG.lock().unwrap_or_else(|e| e.into_inner());
    if guard.len() >= MAX_LINES {
        guard.remove(0);
    }
    guard.push(line);
}

pub fn recent() -> Vec<LogLine> {
    LOG.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

#[cfg(test)]
pub fn clear() {
    LOG.lock().unwrap_or_else(|e| e.into_inner()).clear();
}

/// Clears the in-memory log ring.
pub fn clear_all() {
    LOG.lock().unwrap_or_else(|e| e.into_inner()).clear();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ring_keeps_the_latest_lines() {
        clear();
        write(Level::Info, "core", "started");
        let lines = recent();
        assert!(lines.iter().any(|line| line.message == "started"));
    }
}
