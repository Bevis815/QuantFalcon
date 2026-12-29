// SPDX-License-Identifier: GPL-3.0-only
//! Connection state machine for the independent quote transport.
//!
//! TCP connection completion, request transmission, login-response acceptance,
//! and quote readiness are separate states.

use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConnectionState {
    Disconnected,
    Connecting,
    TcpConnected,
    RequestSent,
    ResponseAccepted,
    Ready,
    Degraded,
    Failed,
}

impl ConnectionState {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Disconnected => "Disconnected",
            Self::Connecting => "Connecting",
            Self::TcpConnected => "TcpConnected",
            Self::RequestSent => "RequestSent",
            Self::ResponseAccepted => "ResponseAccepted",
            Self::Ready => "Ready",
            Self::Degraded => "Degraded",
            Self::Failed => "Failed",
        }
    }
}

impl fmt::Display for ConnectionState {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Where received bytes came from. Local fixtures never count as live quotes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DataOrigin {
    Live,
    LocalMock,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StateEvent {
    BeginConnect,
    TcpConnected,
    RequestSent,
    ResponseAccepted,
    /// A quote frame arrived after the login response was accepted.
    QuoteFrameReceived { origin: DataOrigin },
    ResponseRejected,
    ConnectionLost,
    ReceiveError,
    Disconnect,
    Reset,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TransitionError {
    pub from: ConnectionState,
    pub event: StateEvent,
    pub reason: &'static str,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChannelState {
    state: ConnectionState,
    origin: DataOrigin,
    quote_frames: u64,
}

impl ChannelState {
    pub fn new(origin: DataOrigin) -> Self {
        Self {
            state: ConnectionState::Disconnected,
            origin,
            quote_frames: 0,
        }
    }

    pub fn state(&self) -> ConnectionState {
        self.state
    }

    pub fn origin(&self) -> DataOrigin {
        self.origin
    }

    pub fn quote_frames(&self) -> u64 {
        self.quote_frames
    }

    /// True only for a live channel that accepted the server response and
    /// subsequently received a quote frame.
    pub fn quotes_ready(&self) -> bool {
        self.state == ConnectionState::Ready && self.origin == DataOrigin::Live
    }

    pub fn apply(&mut self, event: StateEvent) -> Result<ConnectionState, TransitionError> {
        use ConnectionState as S;
        use StateEvent as E;

        let next = match (self.state, event) {
            (S::Disconnected, E::BeginConnect) => S::Connecting,
            (S::Failed, E::BeginConnect) => S::Connecting,
            (S::Connecting, E::TcpConnected) => S::TcpConnected,
            (S::TcpConnected, E::RequestSent) => S::RequestSent,
            (S::RequestSent, E::ResponseAccepted) => S::ResponseAccepted,
            (S::RequestSent, E::ResponseRejected) => S::Failed,
            (S::ResponseAccepted, E::QuoteFrameReceived { origin })
            | (S::Ready, E::QuoteFrameReceived { origin })
            | (S::Degraded, E::QuoteFrameReceived { origin }) => {
                if origin != self.origin {
                    return Err(TransitionError {
                        from: self.state,
                        event,
                        reason: "frame origin differs from channel origin",
                    });
                }
                self.quote_frames += 1;
                if self.origin == DataOrigin::Live {
                    S::Ready
                } else {
                    // A local fixture can exercise framing, but it cannot
                    // make the channel report live quotes as ready.
                    S::ResponseAccepted
                }
            }
            (S::Ready, E::ReceiveError) | (S::ResponseAccepted, E::ReceiveError) => S::Degraded,
            (S::Ready, E::ConnectionLost)
            | (S::ResponseAccepted, E::ConnectionLost)
            | (S::Degraded, E::ConnectionLost) => S::Degraded,
            (S::Connecting, E::ConnectionLost)
            | (S::TcpConnected, E::ConnectionLost)
            | (S::RequestSent, E::ConnectionLost)
            | (S::Connecting, E::ReceiveError)
            | (S::TcpConnected, E::ReceiveError)
            | (S::RequestSent, E::ReceiveError) => S::Failed,
            (_, E::Disconnect) => S::Disconnected,
            (S::Failed, E::Reset) | (S::Degraded, E::Reset) | (S::Disconnected, E::Reset) => {
                S::Disconnected
            }
            _ => {
                return Err(TransitionError {
                    from: self.state,
                    event,
                    reason: "transition is not allowed",
                });
            }
        };

        if matches!(event, E::Disconnect | E::Reset | E::BeginConnect) {
            self.quote_frames = 0;
        }
        self.state = next;
        Ok(next)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn advance_to_request(state: &mut ChannelState) {
        state.apply(StateEvent::BeginConnect).unwrap();
        state.apply(StateEvent::TcpConnected).unwrap();
        state.apply(StateEvent::RequestSent).unwrap();
    }

    #[test]
    fn tcp_connection_is_not_login_success_or_quote_readiness() {
        let mut state = ChannelState::new(DataOrigin::Live);
        state.apply(StateEvent::BeginConnect).unwrap();
        assert_eq!(
            state.apply(StateEvent::TcpConnected).unwrap(),
            ConnectionState::TcpConnected
        );
        assert!(!state.quotes_ready());
        assert!(state.apply(StateEvent::ResponseAccepted).is_err());
        assert_eq!(state.state(), ConnectionState::TcpConnected);
    }

    #[test]
    fn accepted_response_still_waits_for_quote_frame() {
        let mut state = ChannelState::new(DataOrigin::Live);
        advance_to_request(&mut state);
        assert_eq!(
            state.apply(StateEvent::ResponseAccepted).unwrap(),
            ConnectionState::ResponseAccepted
        );
        assert!(!state.quotes_ready());
        state
            .apply(StateEvent::QuoteFrameReceived {
                origin: DataOrigin::Live,
            })
            .unwrap();
        assert_eq!(state.state(), ConnectionState::Ready);
        assert!(state.quotes_ready());
    }

    #[test]
    fn local_mock_never_reports_live_quotes_ready() {
        let mut state = ChannelState::new(DataOrigin::LocalMock);
        advance_to_request(&mut state);
        state.apply(StateEvent::ResponseAccepted).unwrap();
        state
            .apply(StateEvent::QuoteFrameReceived {
                origin: DataOrigin::LocalMock,
            })
            .unwrap();
        assert_eq!(state.state(), ConnectionState::ResponseAccepted);
        assert!(!state.quotes_ready());
    }

    #[test]
    fn rejected_response_fails_and_disconnect_returns_to_disconnected() {
        let mut state = ChannelState::new(DataOrigin::Live);
        advance_to_request(&mut state);
        assert_eq!(
            state.apply(StateEvent::ResponseRejected).unwrap(),
            ConnectionState::Failed
        );
        assert_eq!(
            state.apply(StateEvent::Disconnect).unwrap(),
            ConnectionState::Disconnected
        );
    }

    #[test]
    fn loss_after_ready_is_degraded() {
        let mut state = ChannelState::new(DataOrigin::Live);
        advance_to_request(&mut state);
        state.apply(StateEvent::ResponseAccepted).unwrap();
        state
            .apply(StateEvent::QuoteFrameReceived {
                origin: DataOrigin::Live,
            })
            .unwrap();
        assert_eq!(
            state.apply(StateEvent::ConnectionLost).unwrap(),
            ConnectionState::Degraded
        );
        assert!(!state.quotes_ready());
    }

    #[test]
    fn quote_frame_before_response_does_not_reach_ready() {
        let mut state = ChannelState::new(DataOrigin::Live);
        advance_to_request(&mut state);
        assert!(
            state
                .apply(StateEvent::QuoteFrameReceived {
                    origin: DataOrigin::Live
                })
                .is_err()
        );
        assert_eq!(state.state(), ConnectionState::RequestSent);
    }
}
