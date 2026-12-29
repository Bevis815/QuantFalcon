// SPDX-License-Identifier: GPL-3.0-only
// Fallback used when the local login implementation is unavailable.

pub const CLIENT_VERSION: &str = env!("CARGO_PKG_VERSION");
pub const CLIENT_KIND: u32 = 0;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RequestUnavailable {
    InvalidChannel,
    MissingCredential,
    InvalidMachineField(&'static str),
    LocalImplementationMissing,
}

pub fn build_login_request(
    channel: u16,
    _mode: u8,
    _random: u32,
    account: &str,
    password: &str,
    _machine: &super::fingerprint::MachineFingerprint,
) -> Result<Vec<u8>, RequestUnavailable> {
    if channel > 1 {
        return Err(RequestUnavailable::InvalidChannel);
    }
    if account.trim().is_empty() || password.is_empty() {
        return Err(RequestUnavailable::MissingCredential);
    }
    Err(RequestUnavailable::LocalImplementationMissing)
}
