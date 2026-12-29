// SPDX-License-Identifier: GPL-3.0-only
//! Timeshare file parser.
//!
//! No nonempty local timeshare file was available to establish record length,
//! field offsets, compression, or encoding. Parsing therefore fails closed.

use super::minute::MinutePoint;
use crate::error::CoreError;

pub const LAYOUT_STATUS: &str = "UNKNOWN";

pub fn parse_timeshare(_bytes: &[u8]) -> Result<Vec<MinutePoint>, CoreError> {
    Err(CoreError::invalid(
        "timeshare",
        "本地分时历史文件的记录长度、字段偏移和编码仍为 UNKNOWN，不能解析，也不绘制虚构分时曲线。",
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unknown_layout_is_rejected_even_for_nonempty_bytes() {
        let error = parse_timeshare(&[1, 2, 3, 4]).unwrap_err().to_string();
        assert!(error.contains("UNKNOWN"));
    }

    #[test]
    fn empty_file_is_rejected() {
        assert!(parse_timeshare(&[]).is_err());
    }
}
