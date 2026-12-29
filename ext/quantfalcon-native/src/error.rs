// SPDX-License-Identifier: GPL-3.0-only
//! Shared error type for every business module.

use std::fmt;

/// Stable error codes the UI and tests can match.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CoreError {
    NotImplemented { module: &'static str, operation: &'static str },
    /// Input failed a local rule.
    InvalidInput { module: &'static str, message: String },
    /// A required feed, gateway or file is not connected.
    NotConnected { module: &'static str, message: String },
    /// Real trading is blocked until the user authorizes it.
    LiveTradingDisabled,
    /// Local SQLite or the app data directory failed.
    Storage { message: String },
}

impl CoreError {
    pub fn not_implemented(module: &'static str, operation: &'static str) -> Self {
        Self::NotImplemented { module, operation }
    }

    pub fn invalid(module: &'static str, message: impl Into<String>) -> Self {
        Self::InvalidInput {
            module,
            message: message.into(),
        }
    }

    pub fn not_connected(module: &'static str, message: impl Into<String>) -> Self {
        Self::NotConnected {
            module,
            message: message.into(),
        }
    }

    pub fn storage(message: impl Into<String>) -> Self {
        Self::Storage {
            message: message.into(),
        }
    }
}

impl fmt::Display for CoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotImplemented { module, operation } => {
                write!(f, "{module}.{operation} is not implemented")
            }
            Self::InvalidInput { module, message } => write!(f, "{module}: {message}"),
            Self::NotConnected { module, message } => write!(f, "{module}: {message}"),
            Self::LiveTradingDisabled => {
                write!(f, "live trading is disabled; paper mode is the default")
            }
            Self::Storage { message } => write!(f, "storage: {message}"),
        }
    }
}

impl std::error::Error for CoreError {}
