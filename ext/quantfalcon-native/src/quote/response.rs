// SPDX-License-Identifier: GPL-3.0-only

use crate::quote::reassembly::FramePacket;

pub const LOGIN_STATUS_OFFSET: usize = 6 + 0xc5f;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResponseClass {
    /// Classifier returned 0 for the login response layout.
    LoginAccepted,
    /// Classifier returned a nonzero value that the group treats as failure.
    Rejected { code: i32 },
    ForwardToFrameCallback,
    /// The frame is too short to contain the field the classifier reads.
    Truncated,
}

fn jump_result(kind: u8) -> Option<i32> {
    match kind {
        0x07 | 0x14 => Some(0),
        0x08 | 0xa0 => Some(1),
        0x13 => Some(4),
        0x49 => Some(5),
        0x58 => Some(2),
        0xe6 => None,
        _ => Some(6),
    }
}

pub fn classify_response(frame: &[u8]) -> ResponseClass {
    if frame.len() < 2 {
        return ResponseClass::Truncated;
    }
    let kind = frame[1];
    if let Some(code) = jump_result(kind) {
        return match code {
            0 => ResponseClass::LoginAccepted,
            6 => ResponseClass::ForwardToFrameCallback,
            other => ResponseClass::Rejected { code: other },
        };
    }
    if frame.len() < 6 {
        return ResponseClass::Truncated;
    }
    if u16::from_le_bytes([frame[4], frame[5]]) != 0x4108 {
        return ResponseClass::Rejected { code: 1 };
    }
    if frame.len() < LOGIN_STATUS_OFFSET + 4 {
        return ResponseClass::Truncated;
    }
    let status = i32::from_le_bytes([
        frame[LOGIN_STATUS_OFFSET],
        frame[LOGIN_STATUS_OFFSET + 1],
        frame[LOGIN_STATUS_OFFSET + 2],
        frame[LOGIN_STATUS_OFFSET + 3],
    ]);
    if status == 0 {
        ResponseClass::LoginAccepted
    } else {
        ResponseClass::Rejected { code: 1 }
    }
}

pub fn is_login_response_accepted(packet: &FramePacket) -> bool {
    let frame = &packet.bytes;
    frame.len() >= 6
        && frame[0] == 0x3a
        && frame[1] == 0xe6
        && u16::from_le_bytes([frame[4], frame[5]]) == 0x4108
        && classify_response(frame) == ResponseClass::LoginAccepted
}

pub fn is_quote_frame(packet: &FramePacket) -> bool {
    packet.bytes.len() >= 4
        && packet.bytes[0] == 0x3a
        && packet.bytes[1] == 0x6c
        && packet.word_at_2() == Some(0x8000)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GroupAction {
    /// Return 0: mark this channel accepted, then check all channels.
    ChannelAccepted,
    ForwardFrame,
    /// Other nonzero result: disconnect and report that result.
    Disconnect { code: i32 },
    /// Group state is already 3, or group flag `+0x50` is 0: forward directly.
    ForwardWithoutClassification,
}

pub fn group_action(group_state: i32, group_flag: u8, classifier_result: i32) -> GroupAction {
    if group_state == 3 || group_flag == 0 {
        return GroupAction::ForwardWithoutClassification;
    }
    match classifier_result {
        0 => GroupAction::ChannelAccepted,
        6 => GroupAction::ForwardFrame,
        code => GroupAction::Disconnect { code },
    }
}

pub fn group_state_after_result(previous: i32, result: i32) -> i32 {
    if result == 0 { 3 } else { previous }
}

pub fn all_channels_complete(channels: &[(i32, bool)]) -> bool {
    channels
        .iter()
        .all(|(io_state, accepted_flag)| *io_state == 3 && *accepted_flag)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn login_frame(status: i32) -> FramePacket {
        let mut bytes = vec![0u8; 3846];
        bytes[..6].copy_from_slice(&[0x3a, 0xe6, 0x02, 0x0f, 0x08, 0x41]);
        bytes[LOGIN_STATUS_OFFSET..LOGIN_STATUS_OFFSET + 4].copy_from_slice(&status.to_le_bytes());
        FramePacket {
            bytes,
            packet_type: 0xe6,
        }
    }

    #[test]
    fn login_response_with_zero_status_is_accepted() {
        let packet = login_frame(0);
        assert_eq!(classify_response(&packet.bytes), ResponseClass::LoginAccepted);
        assert!(is_login_response_accepted(&packet));
    }

    #[test]
    fn login_response_with_failure_status_is_rejected() {
        let packet = login_frame(1);
        assert_eq!(
            classify_response(&packet.bytes),
            ResponseClass::Rejected { code: 1 }
        );
        assert!(!is_login_response_accepted(&packet));
    }

    #[test]
    fn wrong_login_word_is_rejected() {
        let mut packet = login_frame(0);
        packet.bytes[4] = 0;
        assert!(!is_login_response_accepted(&packet));
    }

    #[test]
    fn short_login_response_is_not_accepted() {
        let packet = login_frame(0);
        assert_eq!(
            classify_response(&packet.bytes[..100]),
            ResponseClass::Truncated
        );
    }

    #[test]
    fn quote_frame_is_forwarded_and_recognized_by_type() {
        let packet = FramePacket {
            bytes: vec![0x3a, 0x6c, 0x00, 0x80, 0x00, 0xbf],
            packet_type: 0x8000,
        };
        assert_eq!(
            classify_response(&packet.bytes),
            ResponseClass::ForwardToFrameCallback
        );
        assert!(is_quote_frame(&packet));
        assert!(!is_login_response_accepted(&packet));
    }

    #[test]
    fn group_actions_follow_classifier_results() {
        assert_eq!(group_action(0, 1, 0), GroupAction::ChannelAccepted);
        assert_eq!(group_action(0, 1, 6), GroupAction::ForwardFrame);
        assert_eq!(group_action(0, 1, 1), GroupAction::Disconnect { code: 1 });
        assert_eq!(group_action(0, 1, 4), GroupAction::Disconnect { code: 4 });
        assert_eq!(
            group_action(3, 1, 1),
            GroupAction::ForwardWithoutClassification
        );
        assert_eq!(
            group_action(0, 0, 1),
            GroupAction::ForwardWithoutClassification
        );
    }

    #[test]
    fn group_state_three_requires_zero_result() {
        assert_eq!(group_state_after_result(0, 0), 3);
        assert_eq!(group_state_after_result(0, 1), 0);
        assert_eq!(group_state_after_result(0, -1), 0);
    }

    #[test]
    fn dual_channel_completion_requires_both_channels() {
        assert!(!all_channels_complete(&[(3, true), (3, false)]));
        assert!(!all_channels_complete(&[(3, true), (0, true)]));
        assert!(all_channels_complete(&[(3, true), (3, true)]));
    }

    #[test]
    fn other_zero_return_is_not_login_acceptance() {
        let packet = FramePacket {
            bytes: vec![0x3a, 0x07, 0, 0, 0, 0],
            packet_type: 7,
        };
        assert_eq!(classify_response(&packet.bytes), ResponseClass::LoginAccepted);
        assert!(!is_login_response_accepted(&packet));
    }
}
