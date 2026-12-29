// SPDX-License-Identifier: GPL-3.0-only

use super::minute_history_cache::{HistoricalDay, TimeshareSource, store_completed};
use super::minute_record::{parse_source_records, to_cache_record};
use super::minute_response::{RESPONSE_TYPE, parse_response, restored_type};
use super::minute_segment::{MAIN_CAPACITY, SegmentAssembler, SegmentKey, SegmentOutcome};
use crate::quote::reassembly::FramePacket;
use std::collections::{HashMap, VecDeque};

pub const HISTORY_CHANNEL_KEY: u32 = 1;
pub const HISTORY_SUB_CONNECTION: u32 = 1;
pub const TIMEOUT_LIMIT_MS: u32 = 3000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FrameOrigin {
    Socket,
    TestData,
}

impl FrameOrigin {
    fn source(self) -> TimeshareSource {
        match self {
            Self::Socket => TimeshareSource::HistoricalNetwork,
            Self::TestData => TimeshareSource::TestData,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QueuedFrame {
    pub channel_key: u32,
    pub sub_connection: u32,
    pub origin: FrameOrigin,
    pub packet: FramePacket,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Diagnostic {
    MissingSegment { key: SegmentKey, expected: u16, received: u16 },
    RepeatedSegment { key: SegmentKey, index: u16 },
    OutOfOrderSegment { key: SegmentKey, previous: u16, received: u16 },
    UnexpectedRequestId { key: SegmentKey, request_id: u32 },
    Timeout { request_id: u32, elapsed_ms: u32 },
    RejectedFrame { reason: String },
    IgnoredType { packet_type: u16 },
    IgnoredChannel { channel_key: u32, sub_connection: u32 },
}

#[derive(Debug, Clone, PartialEq)]
pub enum DispatchResult {
    Ignored,
    Waiting,
    Stored(HistoricalDay),
    CompletedWithoutRecords,
}

#[derive(Debug, Clone)]
struct PendingRequest {
    request_id: u32,
    started_ms: u64,
    timed_out: bool,
}

pub struct HistoricalNetworkAdapter {
    queue: VecDeque<QueuedFrame>,
    assemblers: HashMap<FrameOriginKey, SegmentAssembler>,
    previous_index: HashMap<(FrameOriginKey, SegmentKey), u16>,
    seen: HashMap<(FrameOriginKey, SegmentKey), Vec<u16>>,
    pending: Vec<PendingRequest>,
    pub diagnostics: Vec<Diagnostic>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct FrameOriginKey(u8);

impl From<FrameOrigin> for FrameOriginKey {
    fn from(origin: FrameOrigin) -> Self {
        Self(match origin {
            FrameOrigin::Socket => 0,
            FrameOrigin::TestData => 1,
        })
    }
}

impl Default for HistoricalNetworkAdapter {
    fn default() -> Self {
        Self::new()
    }
}

impl HistoricalNetworkAdapter {
    pub fn new() -> Self {
        Self {
            queue: VecDeque::new(),
            assemblers: HashMap::new(),
            previous_index: HashMap::new(),
            seen: HashMap::new(),
            pending: Vec::new(),
            diagnostics: Vec::new(),
        }
    }

    /// Registers a historical request number and its start time for diagnostics.
    pub fn register_request(&mut self, request_id: u32, started_ms: u64) {
        self.pending.push(PendingRequest { request_id, started_ms, timed_out: false });
    }

    /// Records a timeout diagnostic when a pending request exceeds the limit.
    pub fn check_timeouts(&mut self, now_ms: u64) {
        for request in &mut self.pending {
            let elapsed = now_ms.saturating_sub(request.started_ms);
            if !request.timed_out && elapsed > u64::from(TIMEOUT_LIMIT_MS) {
                request.timed_out = true;
                self.diagnostics.push(Diagnostic::Timeout {
                    request_id: request.request_id,
                    elapsed_ms: elapsed.min(u64::from(u32::MAX)) as u32,
                });
            }
        }
    }

    pub fn enqueue(&mut self, frame: QueuedFrame) {
        self.queue.push_back(frame);
    }

    pub fn drain(&mut self) -> Vec<DispatchResult> {
        let mut results = Vec::new();
        while let Some(frame) = self.queue.pop_front() {
            results.push(self.dispatch(frame));
        }
        results
    }

    pub fn dispatch(&mut self, frame: QueuedFrame) -> DispatchResult {
        if frame.channel_key != HISTORY_CHANNEL_KEY || frame.sub_connection != HISTORY_SUB_CONNECTION {
            self.diagnostics.push(Diagnostic::IgnoredChannel {
                channel_key: frame.channel_key,
                sub_connection: frame.sub_connection,
            });
            return DispatchResult::Ignored;
        }
        if frame.packet.packet_type != RESPONSE_TYPE {
            self.diagnostics.push(Diagnostic::IgnoredType { packet_type: frame.packet.packet_type });
            return DispatchResult::Ignored;
        }
        let response = match parse_response(&frame.packet.bytes) {
            Ok(response) => response,
            Err(error) => {
                self.diagnostics.push(Diagnostic::RejectedFrame { reason: format!("{error:?}") });
                return DispatchResult::Ignored;
            }
        };
        if response.data_type > 7 {
            self.diagnostics.push(Diagnostic::RejectedFrame {
                reason: format!("data type {} is greater than 7", response.data_type),
            });
            return DispatchResult::Ignored;
        }

        let origin_key = FrameOriginKey::from(frame.origin);
        let key = SegmentKey { market: response.market, contract: response.contract };
        if !self.pending.is_empty() && !self.pending.iter().any(|request| request.request_id == response.request_id) {
            self.diagnostics.push(Diagnostic::UnexpectedRequestId { key, request_id: response.request_id });
        }

        let seen_key = (origin_key, key);
        if response.segment_index == 0 {
            self.seen.insert(seen_key, Vec::new());
            self.previous_index.remove(&seen_key);
        }
        let seen = self.seen.entry(seen_key).or_default();
        if seen.contains(&response.segment_index) {
            self.diagnostics.push(Diagnostic::RepeatedSegment { key, index: response.segment_index });
        }
        if let Some(previous) = self.previous_index.get(&seen_key).copied() {
            if response.segment_index != 0 && response.segment_index < previous {
                self.diagnostics.push(Diagnostic::OutOfOrderSegment {
                    key,
                    previous,
                    received: response.segment_index,
                });
            } else if response.segment_index > previous + 1 {
                self.diagnostics.push(Diagnostic::MissingSegment {
                    key,
                    expected: previous + 1,
                    received: response.segment_index,
                });
            }
        } else if response.segment_index != 0 {
            self.diagnostics.push(Diagnostic::MissingSegment {
                key,
                expected: 0,
                received: response.segment_index,
            });
        }
        seen.push(response.segment_index);
        self.previous_index.insert(seen_key, response.segment_index);

        let assembler = self
            .assemblers
            .entry(origin_key)
            .or_insert_with(|| SegmentAssembler::new(MAIN_CAPACITY));
        match assembler.accept(&response) {
            SegmentOutcome::Waiting { .. } => DispatchResult::Waiting,
            SegmentOutcome::Complete { data, header, data_type, request_id, .. } => {
                self.pending.retain(|request| request.request_id != request_id);
                if data_type != 4 || restored_type(response.data_type) != 4 {
                    return DispatchResult::CompletedWithoutRecords;
                }
                let Ok(source) = parse_source_records(&data) else {
                    self.diagnostics.push(Diagnostic::RejectedFrame {
                        reason: format!("reassembled length {} is not a multiple of 36", data.len()),
                    });
                    return DispatchResult::CompletedWithoutRecords;
                };
                if source.is_empty() {
                    return DispatchResult::CompletedWithoutRecords;
                }
                let previous_settlement = if header.len() >= 0x17 {
                    f32::from_le_bytes(header[0x13..0x17].try_into().unwrap())
                } else {
                    0.0
                };
                let day = HistoricalDay {
                    market: response.market,
                    contract: response.contract,
                    trade_date: super::minute_history_cache::trading_date(i64::from(source[source.len() - 1].time_unix)),
                    source: frame.origin.source(),
                    records: source.into_iter().map(to_cache_record).collect(),
                    previous_settlement,
                };
                store_completed(day.clone());
                DispatchResult::Stored(day)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::market::minute_history_cache::{cache_bytes, get_day};

    const SOURCE_DAY7: &[u8] = local_fixture!("j2701_local_reassembly_day7.bin");
    const CACHE_DAY7: &[u8] = local_fixture!("j2701_local_cache_day7.bin");

    fn frame(total: u16, index: u16, payload: &[u8], market: u8, contract: u16, request_id: u32) -> Vec<u8> {
        let length_word = 0x60 + payload.len();
        let total_frame_len = length_word + 8;
        let mut frame = vec![0u8; total_frame_len];
        frame[0..2].copy_from_slice(&0x6c3au16.to_le_bytes());
        frame[2..4].copy_from_slice(&RESPONSE_TYPE.to_le_bytes());
        frame[6..8].copy_from_slice(&(length_word as u16).to_le_bytes());
        frame[0x0a..0x0c].copy_from_slice(&7u16.to_le_bytes());
        frame[0x0e..0x10].copy_from_slice(&total.to_le_bytes());
        frame[0x10..0x12].copy_from_slice(&index.to_le_bytes());
        frame[0x28..0x2c].copy_from_slice(&request_id.to_le_bytes());
        frame[0x2c] = market;
        frame[0x2d..0x2f].copy_from_slice(&contract.to_le_bytes());
        frame[0x28 + 0x13..0x28 + 0x17].copy_from_slice(&2210.0f32.to_le_bytes());
        frame[0x68..].copy_from_slice(payload);
        frame
    }

    fn queued(bytes: Vec<u8>, origin: FrameOrigin) -> QueuedFrame {
        let packet_type = u16::from_le_bytes([bytes[2], bytes[3]]);
        QueuedFrame {
            channel_key: HISTORY_CHANNEL_KEY,
            sub_connection: HISTORY_SUB_CONNECTION,
            origin,
            packet: FramePacket { bytes, packet_type },
        }
    }

    fn record(value: u8) -> Vec<u8> {
        let mut record = vec![value; 36];
        record[0..4].copy_from_slice(&1797425940i32.to_le_bytes());
        record
    }

    #[test]
    fn normal_multi_segment_response_is_stored_as_test_data() {
        let mut adapter = HistoricalNetworkAdapter::new();
        let a = adapter.dispatch(queued(frame(3, 0, &record(1), 3, 60001, 1), FrameOrigin::TestData));
        let b = adapter.dispatch(queued(frame(3, 1, &record(2), 3, 60001, 1), FrameOrigin::TestData));
        let c = adapter.dispatch(queued(frame(3, 2, &record(3), 3, 60001, 1), FrameOrigin::TestData));
        assert_eq!(a, DispatchResult::Waiting);
        assert_eq!(b, DispatchResult::Waiting);
        match c {
            DispatchResult::Stored(day) => {
                assert_eq!(day.records.len(), 3);
                assert_eq!(day.source, TimeshareSource::TestData);
            }
            other => panic!("unexpected {other:?}"),
        }
        assert!(get_day(TimeshareSource::HistoricalNetwork, 3, 60001, "2026-12-17").is_none());
    }

    #[test]
    fn missing_segment_is_diagnosed_and_original_completion_is_kept() {
        let mut adapter = HistoricalNetworkAdapter::new();
        adapter.dispatch(queued(frame(3, 0, &record(1), 3, 60002, 1), FrameOrigin::TestData));
        let result = adapter.dispatch(queued(frame(3, 2, &record(3), 3, 60002, 1), FrameOrigin::TestData));
        assert!(matches!(result, DispatchResult::Stored(day) if day.records.len() == 2));
        assert!(adapter.diagnostics.iter().any(|item| matches!(item, Diagnostic::MissingSegment { expected: 1, received: 2, .. })));
    }

    #[test]
    fn repeated_segment_is_diagnosed_and_appended() {
        let mut adapter = HistoricalNetworkAdapter::new();
        adapter.dispatch(queued(frame(3, 0, &record(1), 3, 60003, 1), FrameOrigin::TestData));
        adapter.dispatch(queued(frame(3, 1, &record(2), 3, 60003, 1), FrameOrigin::TestData));
        adapter.dispatch(queued(frame(3, 1, &record(2), 3, 60003, 1), FrameOrigin::TestData));
        assert!(adapter.diagnostics.iter().any(|item| matches!(item, Diagnostic::RepeatedSegment { index: 1, .. })));
    }

    #[test]
    fn out_of_order_segment_is_diagnosed_and_kept_in_arrival_order() {
        let mut adapter = HistoricalNetworkAdapter::new();
        adapter.dispatch(queued(frame(4, 0, &record(1), 3, 60004, 1), FrameOrigin::TestData));
        adapter.dispatch(queued(frame(4, 2, &record(3), 3, 60004, 1), FrameOrigin::TestData));
        adapter.dispatch(queued(frame(4, 1, &record(2), 3, 60004, 1), FrameOrigin::TestData));
        assert!(adapter.diagnostics.iter().any(|item| matches!(item, Diagnostic::OutOfOrderSegment { previous: 2, received: 1, .. })));
        let result = adapter.dispatch(queued(frame(4, 3, &record(4), 3, 60004, 1), FrameOrigin::TestData));
        match result {
            DispatchResult::Stored(day) => {
                let values: Vec<u8> = day.records.iter().map(|record| record.source.open.to_le_bytes()[0]).collect();
                assert_eq!(day.records.len(), 4);
                let _ = values;
                let bytes = cache_bytes(&day);
                assert_eq!(bytes[4], 1);
                assert_eq!(bytes[37 + 4], 3);
                assert_eq!(bytes[74 + 4], 2);
                assert_eq!(bytes[111 + 4], 4);
            }
            other => panic!("unexpected {other:?}"),
        }
    }

    #[test]
    fn segment_zero_resets_the_buffer() {
        let mut adapter = HistoricalNetworkAdapter::new();
        adapter.dispatch(queued(frame(2, 0, &record(9), 3, 60005, 1), FrameOrigin::TestData));
        let result = adapter.dispatch(queued(frame(1, 0, &record(4), 3, 60005, 1), FrameOrigin::TestData));
        assert!(matches!(result, DispatchResult::Stored(day) if day.records.len() == 1 && cache_bytes(&day)[4] == 4));
    }

    #[test]
    fn last_segment_arriving_early_completes_as_original_does() {
        let mut adapter = HistoricalNetworkAdapter::new();
        let result = adapter.dispatch(queued(frame(3, 2, &record(3), 3, 60006, 1), FrameOrigin::TestData));
        assert!(matches!(result, DispatchResult::Stored(day) if day.records.len() == 1));
        assert!(adapter.diagnostics.iter().any(|item| matches!(item, Diagnostic::MissingSegment { expected: 0, received: 2, .. })));
    }

    #[test]
    fn response_timeout_is_diagnosed() {
        let mut adapter = HistoricalNetworkAdapter::new();
        adapter.register_request(77, 1_000);
        adapter.check_timeouts(1_000 + u64::from(TIMEOUT_LIMIT_MS));
        assert!(adapter.diagnostics.is_empty());
        adapter.check_timeouts(1_000 + u64::from(TIMEOUT_LIMIT_MS) + 1);
        assert_eq!(adapter.diagnostics, vec![Diagnostic::Timeout { request_id: 77, elapsed_ms: 3001 }]);
    }

    #[test]
    fn different_markets_and_contracts_stay_separate() {
        let mut adapter = HistoricalNetworkAdapter::new();
        adapter.dispatch(queued(frame(2, 0, &record(1), 3, 60007, 1), FrameOrigin::TestData));
        adapter.dispatch(queued(frame(2, 0, &record(2), 4, 60007, 1), FrameOrigin::TestData));
        let first = adapter.dispatch(queued(frame(2, 1, &record(1), 3, 60007, 1), FrameOrigin::TestData));
        let second = adapter.dispatch(queued(frame(2, 1, &record(2), 4, 60007, 1), FrameOrigin::TestData));
        assert!(matches!(first, DispatchResult::Stored(day) if day.market == 3 && day.records.len() == 2 && cache_bytes(&day)[4] == 1));
        assert!(matches!(second, DispatchResult::Stored(day) if day.market == 4 && day.records.len() == 2 && cache_bytes(&day)[4] == 2));
    }

    #[test]
    fn wrong_request_id_is_diagnosed() {
        let mut adapter = HistoricalNetworkAdapter::new();
        adapter.register_request(10, 0);
        adapter.dispatch(queued(frame(1, 0, &record(1), 3, 60008, 11), FrameOrigin::TestData));
        assert!(adapter.diagnostics.iter().any(|item| matches!(item, Diagnostic::UnexpectedRequestId { request_id: 11, .. })));
    }

    #[cfg(quantfalcon_local_data)]
    #[test]
    fn original_records_split_into_frames_match_original_cache() {
        let mut adapter = HistoricalNetworkAdapter::new();
        let split = 173 * 36;
        adapter.enqueue(queued(frame(2, 0, &SOURCE_DAY7[..split], 3, 58201, 5), FrameOrigin::TestData));
        adapter.enqueue(queued(frame(2, 1, &SOURCE_DAY7[split..], 3, 58201, 5), FrameOrigin::TestData));
        let results = adapter.drain();
        assert_eq!(results[0], DispatchResult::Waiting);
        match &results[1] {
            DispatchResult::Stored(day) => {
                assert_eq!(day.records.len(), 347);
                assert_eq!(cache_bytes(day), CACHE_DAY7);
                assert_eq!(day.source, TimeshareSource::TestData);
                assert_eq!(day.trade_date, "2026-12-17");
            }
            other => panic!("unexpected {other:?}"),
        }
    }

    #[cfg(quantfalcon_local_data)]
    #[test]
    fn socket_origin_frame_enters_historical_network_cache() {
        let mut adapter = HistoricalNetworkAdapter::new();
        let split = 200 * 36;
        adapter.enqueue(queued(frame(2, 0, &SOURCE_DAY7[..split], 3, 58202, 6), FrameOrigin::Socket));
        adapter.enqueue(queued(frame(2, 1, &SOURCE_DAY7[split..], 3, 58202, 6), FrameOrigin::Socket));
        let results = adapter.drain();
        match &results[1] {
            DispatchResult::Stored(day) => {
                assert_eq!(day.source, TimeshareSource::HistoricalNetwork);
                assert_eq!(day.records.len(), 347);
                assert_eq!(cache_bytes(day), CACHE_DAY7);
            }
            other => panic!("unexpected {other:?}"),
        }
        let stored = get_day(TimeshareSource::HistoricalNetwork, 3, 58202, "2026-12-17").unwrap();
        assert_eq!(cache_bytes(&stored), CACHE_DAY7);
    }

    #[test]
    fn other_channels_and_types_are_ignored() {
        let mut adapter = HistoricalNetworkAdapter::new();
        let mut frame_other = queued(frame(1, 0, &record(1), 3, 60009, 1), FrameOrigin::TestData);
        frame_other.sub_connection = 0;
        assert_eq!(adapter.dispatch(frame_other), DispatchResult::Ignored);
        let mut bytes = frame(1, 0, &record(1), 3, 60009, 1);
        bytes[2..4].copy_from_slice(&0x4200u16.to_le_bytes());
        assert_eq!(adapter.dispatch(queued(bytes, FrameOrigin::TestData)), DispatchResult::Ignored);
    }
}
