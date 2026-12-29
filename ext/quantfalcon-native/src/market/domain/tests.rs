// SPDX-License-Identifier: GPL-3.0-only
use super::{admission::*, *};

fn dec(text: &str) -> Decimal {
    text.parse().unwrap()
}

fn value(text: &str) -> Option<Decimal> {
    Some(dec(text))
}

fn at(ms: i64) -> UtcMillis {
    UtcMillis::from_unix_millis(ms)
}

fn date() -> TradingDate {
    "2026-12-22".parse().unwrap()
}

fn key(exchange: &str) -> InstrumentKey {
    InstrumentKey {
        exchange: Exchange::new(exchange).unwrap(),
        symbol: Symbol::new("J2701").unwrap(),
    }
}

fn tick() -> Tick {
    Tick {
        instrument: key("DCE"),
        last_price: value("0"),
        volume: None,
        volume_kind: None,
        open_interest: None,
        bid: None,
        ask: None,
        exchange_timestamp: None,
        receive_timestamp: Some(at(0)),
    }
}

fn level(price: &str, quantity: Option<&str>) -> Option<Level> {
    Some(Level {
        price: dec(price),
        volume: quantity.map(dec),
    })
}

fn depth() -> DepthSnapshot {
    DepthSnapshot {
        instrument: key("DCE"),
        bids: [level("0", Some("0")), None, level("-1", None), None, None],
        asks: [level("0.00", Some("5")), level("1", None), None, None, None],
        exchange_timestamp: Some(at(-1)),
        receive_timestamp: Some(at(1)),
    }
}

fn stats() -> SessionStatistics {
    SessionStatistics {
        instrument: key("DCE"),
        trading_date: date(),
        open: None,
        high: None,
        low: None,
        close: None,
        previous_close: None,
        previous_settlement: None,
        settlement: None,
        cumulative_volume: value("0"),
        open_interest: None,
        exchange_timestamp: None,
        receive_timestamp: Some(at(2)),
    }
}

fn kline() -> Kline {
    Kline {
        instrument: key("DCE"),
        period: Period::Day,
        time: at(0),
        trading_date: None,
        open: value("1.2"),
        high: value("2"),
        low: value("0.00"),
        close: value("1.5"),
        volume: value("0"),
        open_interest: None,
    }
}

fn timeshare(time: UtcMillis) -> HistoricalTimeshare {
    HistoricalTimeshare {
        instrument: key("DCE"),
        trading_date: date(),
        points: vec![TimesharePoint {
            time,
            price: value("0"),
            average_price: None,
            volume: None,
            direction_flag: Some(DirectionFlag::Raw(1)),
        }],
        previous_settlement: None,
    }
}

fn make_session(provider: &str, generation: u64, auth: Authorization) -> ProviderSession {
    ProviderSession::new(
        SessionKey {
            provider_id: ProviderId::new(provider).unwrap(),
            generation: Generation(generation),
        },
        auth,
    )
}

fn ready(provider: &str, generation: u64, auth: Authorization) -> ProviderSession {
    let mut session = make_session(provider, generation, auth);
    session.confirm_application_ready().unwrap();
    session
}

fn origin(session: &ProviderSession, evidence: OriginEvidence, mode: DataMode) -> Provenance {
    Provenance::new(
        session.key().provider_id.clone(),
        mode,
        evidence,
        "unit:source-1",
        None,
    )
    .unwrap()
}

fn live(session: &ProviderSession) -> Provenance {
    origin(
        session,
        session.confirmed_live_push().unwrap(),
        DataMode::Native,
    )
}

fn stream(session: &ProviderSession) -> StreamKey {
    StreamKey {
        session: session.key().clone(),
        subscription_id: 1,
        sequence_scope: 2,
    }
}

fn event(
    stream: &StreamKey,
    provenance: &Provenance,
    order: u64,
    seq: Option<u64>,
) -> MarketDataEvent {
    MarketDataEvent {
        stream: stream.clone(),
        source_sequence: seq,
        receive_order: ReceiveOrder(order),
        update: Sourced::new(MarketDataUpdate::Tick(tick()), Some(provenance.clone())).unwrap(),
    }
}

#[test]
fn decimal_comparison_and_rendering_are_exact_at_the_limits() {
    assert_eq!(dec("1.20"), dec("+1.2"));
    assert!(dec("-9223372036854775808") < dec("-0.000000000000000001"));
    assert!(dec("922337203685477580.7") < dec("9223372036854775807"));
    assert_eq!(dec("-0.001").to_string(), "-0.001");
    for (mantissa, scale) in [(i64::MIN, 0), (i64::MIN, 18), (i64::MAX, 18), (0, 3)] {
        let num = Decimal::new(mantissa, scale).unwrap();
        let back: Decimal = num.to_string().parse().unwrap();
        assert_eq!((back.mantissa(), back.scale()), (mantissa, scale));
    }
}

#[test]
fn decimal_never_rounds_or_saturates() {
    assert_eq!(dec("1.20").checked_rescale(1).unwrap().to_string(), "1.2");
    assert_eq!(dec("1.20").checked_rescale(3).unwrap().mantissa(), 1200);
    assert_eq!(
        dec("1.23").checked_rescale(1),
        Err(DomainError::PrecisionLoss)
    );
    assert_eq!(
        dec("9223372036854775807").checked_rescale(1),
        Err(DomainError::Overflow)
    );
    assert_eq!(Decimal::new(0, 19), Err(DomainError::InvalidScale));
    assert_eq!(
        "0.1234567890123456789".parse::<Decimal>(),
        Err(DomainError::InvalidScale)
    );
    for input in [
        "NaN", "inf", "1e2", ".1", "1.", "1.2.3", "１", " 1", "-", "--1",
    ] {
        assert_eq!(
            input.parse::<Decimal>(),
            Err(DomainError::InvalidDecimal),
            "{input}"
        );
    }
    for input in ["9223372036854775808", "-9223372036854775809"] {
        assert_eq!(input.parse::<Decimal>(), Err(DomainError::Overflow));
    }
}

#[test]
fn directory_resolution_rejects_cross_exchange_ambiguity() {
    let dce = key(" dce ");
    let shfe = key("SHFE");
    assert_eq!(dce.exchange.as_str(), "DCE");
    assert_eq!(
        InstrumentKey::resolve(&dce.symbol, None, [&dce, &dce]),
        Ok(dce.clone())
    );
    assert_eq!(
        InstrumentKey::resolve(&dce.symbol, None, [&dce, &shfe]),
        Err(DomainError::AmbiguousInstrument)
    );
    assert_eq!(
        InstrumentKey::resolve(&dce.symbol, Some(&dce.exchange), [&shfe, &dce]),
        Ok(dce.clone())
    );
    assert_eq!(
        InstrumentKey::resolve(&Symbol::new("j2701").unwrap(), None, [&dce]),
        Err(DomainError::UnknownInstrument)
    );
    assert_eq!(
        Symbol::new("SP rb2701-rb2705").unwrap().as_str(),
        "SP rb2701-rb2705"
    );
    assert_eq!(
        Exchange::new("Bad Venue"),
        Err(DomainError::InvalidExchange)
    );
    assert_eq!(Symbol::new("焦炭2701"), Err(DomainError::InvalidSymbol));
    let instrument = Instrument {
        key: dce,
        name: None,
        product_code: None,
    };
    assert_eq!(instrument.validate(), Ok(()));
    assert_eq!(
        Instrument {
            name: Some(" ".into()),
            ..instrument
        }
        .validate(),
        Err(DomainError::InvalidMetadata)
    );
}

#[test]
fn utc_conversion_checks_offsets_date_boundaries_and_overflow() {
    let epoch: CivilDate = "1970-01-01".parse().unwrap();
    assert_eq!(
        UtcMillis::from_local(epoch, 0, 480)
            .unwrap()
            .as_unix_millis(),
        -28_800_000
    );
    assert_eq!(UtcMillis::from_unix_seconds(-1), Ok(at(-1000)));
    assert_eq!(at(-1).to_local(0).unwrap().0.to_string(), "1969-12-31");
    assert_eq!(at(-1).to_local(0).unwrap().1, 86_399_999);
    for text in [
        "0001-01-01",
        "1900-02-28",
        "2000-02-29",
        "2024-02-29",
        "9999-12-31",
    ] {
        let civil = text.parse().unwrap();
        for offset in [-720, 0, 480, 840] {
            assert_eq!(
                UtcMillis::from_local(civil, 86_399_999, offset)
                    .unwrap()
                    .to_local(offset),
                Ok((civil, 86_399_999))
            );
        }
    }
    for invalid in [
        "0000-01-01",
        "1900-02-29",
        "2026-2-03",
        "2026-04-31",
        "2026-00-15",
        "2026-03-00",
        "2026-é-01",
    ] {
        assert_eq!(
            invalid.parse::<TradingDate>(),
            Err(DomainError::InvalidDate)
        );
    }
    assert_eq!(
        UtcMillis::from_local(epoch, 86_400_000, 0),
        Err(DomainError::InvalidLocalTime)
    );
    assert_eq!(at(0).to_local(1440), Err(DomainError::InvalidUtcOffset));
    assert_eq!(at(i64::MAX).to_local(1), Err(DomainError::Overflow));
    assert_eq!(
        UtcMillis::from_unix_seconds(i64::MIN),
        Err(DomainError::Overflow)
    );
}

#[test]
fn trading_date_uses_explicit_windows_and_does_not_infer_weekends() {
    // TestData: an overnight session uses a different explicit trade date from its civil date.
    let night = UtcMillis::from_local("2026-12-18".parse().unwrap(), 21 * 3_600_000, 480).unwrap();
    let end = UtcMillis::from_local("2026-12-19".parse().unwrap(), 2 * 3_600_000, 480).unwrap();
    let window = TradingSessionWindow::new(date(), night, end).unwrap();
    assert_eq!(
        TradingSessionWindow::trading_date_at(night, &[window]),
        Ok(date())
    );
    assert_eq!(
        TradingSessionWindow::trading_date_at(end, &[window]),
        Err(DomainError::OutsideTradingSession)
    );
    assert_eq!(
        TradingSessionWindow::trading_date_at(night, &[]),
        Err(DomainError::OutsideTradingSession)
    );
    let wrong = TradingSessionWindow::new("2026-12-21".parse().unwrap(), night, end).unwrap();
    assert_eq!(
        TradingSessionWindow::trading_date_at(night, &[window, wrong]),
        Err(DomainError::AmbiguousTradingDate)
    );
    assert_eq!(
        TradingSessionWindow::new(date(), end, night),
        Err(DomainError::InvalidSessionWindow)
    );
    assert_eq!(timeshare(night).validate_sessions(&[window]), Ok(()));
    assert_eq!(
        timeshare(night).validate_sessions(&[wrong]),
        Err(DomainError::TradingDateMismatch)
    );
}

#[test]
fn tick_keeps_zero_distinct_from_absent_and_validates_volume_kind() {
    let mut record = tick();
    assert_eq!(record.validate(), Ok(()));
    record.last_price = None;
    assert_eq!(record.validate(), Err(DomainError::EmptyPayload));
    record.volume = value("0");
    assert_eq!(record.validate(), Err(DomainError::VolumeKindMismatch));
    record.volume_kind = Some(VolumeKind::Trade);
    assert_eq!(record.validate(), Ok(()));
    record.volume_kind = Some(VolumeKind::SessionCumulative);
    assert_eq!(record.validate(), Ok(()));
    record.volume = value("-0.01");
    assert_eq!(
        record.validate(),
        Err(DomainError::NegativeQuantity("tick.volume"))
    );
    record.volume = None;
    assert_eq!(record.validate(), Err(DomainError::VolumeKindMismatch));
}

#[test]
fn depth_keeps_empty_slots_validates_quantity_and_rejects_crossed_books() {
    let mut book = depth();
    assert_eq!(book.validate(), Ok(())); // Locked at zero, with a missing slot and a negative price.
    assert_eq!(book.bids[0].unwrap().volume, value("0"));
    assert_eq!(book.bids[2].unwrap().volume, None);
    book.bids[2] = level("0.000", Some("1"));
    assert_eq!(book.validate(), Err(DomainError::InvalidDepthOrder));
    book.bids[2] = level("-1", Some("-1"));
    assert_eq!(
        book.validate(),
        Err(DomainError::NegativeQuantity("level.volume"))
    );
    book.bids[2] = level("-1", None);
    book.asks[2] = level("0.50", None);
    assert_eq!(book.validate(), Err(DomainError::InvalidDepthOrder));
    book.asks[2] = None;
    book.bids[0] = level("0.1", None);
    assert_eq!(book.validate(), Err(DomainError::CrossedBook));
    book.bids = [None; 5];
    book.asks = [None; 5];
    assert_eq!(book.validate(), Err(DomainError::EmptyPayload));
}

#[test]
fn kline_and_session_statistics_validate_partial_ohlc_without_synthesizing_fields() {
    let mut bar = kline();
    assert_eq!(bar.validate(), Ok(()));
    bar.close = None;
    assert_eq!(bar.validate(), Ok(()));
    bar.open = value("2.001");
    assert_eq!(bar.validate(), Err(DomainError::InvalidOhlc));
    bar.open = None;
    bar.low = value("3");
    assert_eq!(bar.validate(), Err(DomainError::InvalidOhlc));
    bar.low = None;
    bar.period = Period::TimeShare;
    assert_eq!(bar.validate(), Err(DomainError::InvalidPeriod));
    bar.period = Period::Min1;
    bar.open_interest = value("-1");
    assert_eq!(
        bar.validate(),
        Err(DomainError::NegativeQuantity("kline.open_interest"))
    );
    let mut statistics = stats();
    assert_eq!(statistics.validate(), Ok(()));
    assert_eq!(statistics.previous_close, None);
    statistics.previous_settlement = value("12");
    statistics.low = value("1");
    statistics.close = value("0");
    assert_eq!(statistics.validate(), Err(DomainError::InvalidOhlc));
}

#[test]
fn historical_points_keep_raw_flags_and_reject_duplicate_or_descending_times() {
    let mut history = timeshare(at(10));
    assert_eq!(history.validate(), Ok(()));
    assert_eq!(
        history.points[0].direction_flag,
        Some(DirectionFlag::Raw(1))
    );
    assert_eq!(history.points[0].average_price, None);
    let mut later = history.points[0].clone();
    history.points.push(later.clone());
    assert_eq!(history.validate(), Err(DomainError::InvalidTimeshareOrder));
    later.time = at(9);
    history.points[1] = later.clone();
    assert_eq!(history.validate(), Err(DomainError::InvalidTimeshareOrder));
    later.time = at(11);
    later.volume = value("-0.1");
    history.points[1] = later;
    assert_eq!(
        history.validate(),
        Err(DomainError::NegativeQuantity("timeshare.volume"))
    );
}

#[test]
fn readiness_is_explicit_authorized_and_capability_scoped() {
    let mut unknown = make_session("fixture", 1, Authorization::Unverified);
    assert_eq!(
        unknown.confirm_application_ready(),
        Err(DomainError::Unauthorized)
    );
    assert_eq!(
        unknown.confirmed_live_push(),
        Err(DomainError::Unauthorized)
    );
    let mut pending = make_session("live-model", 1, Authorization::Live);
    assert_eq!(pending.readiness(), ProviderReadiness::AwaitingApplication);
    assert_eq!(
        pending.confirmed_live_push(),
        Err(DomainError::ProviderNotReady)
    ); // No transition from transport.
    pending.confirm_application_ready().unwrap();
    assert_eq!(pending.readiness(), ProviderReadiness::MarketDataReady);
    assert!(pending.confirmed_live_push().is_ok());
    assert_eq!(
        pending.matched_historical_response(),
        Err(DomainError::Unauthorized)
    );
    pending.close();
    assert_eq!(
        pending.confirm_application_ready(),
        Err(DomainError::InactiveGeneration)
    );
    let offline = ready("local", 1, Authorization::Offline);
    assert_eq!(
        offline.confirmed_live_push(),
        Err(DomainError::Unauthorized)
    );
    assert_eq!(
        offline.matched_historical_response(),
        Err(DomainError::Unauthorized)
    );
    let historical = ready("hist-model", 1, Authorization::Historical);
    assert!(historical.matched_historical_response().is_ok());
    assert_eq!(
        historical.confirmed_live_push(),
        Err(DomainError::Unauthorized)
    );
}

#[test]
fn provenance_is_derived_from_evidence_and_unverified_legacy_rows_are_rejected() {
    let provider = ready("model", 7, Authorization::LiveAndHistorical);
    let id = provider.key().provider_id.clone();
    let new =
        |mode, evidence, reference| Provenance::new(id.clone(), mode, evidence, reference, None);
    assert_eq!(
        Sourced::new(kline(), None),
        Err(DomainError::UnverifiedSource)
    );
    assert_eq!(
        new(DataMode::Native, OriginEvidence::TestFixture, "fixture"),
        Err(DomainError::InvalidSourceMode)
    );
    assert_eq!(
        new(
            DataMode::Fixture,
            provider.confirmed_live_push().unwrap(),
            "fixture"
        ),
        Err(DomainError::InvalidSourceMode)
    );
    assert_eq!(
        new(DataMode::Native, OriginEvidence::VerifiedLocalFile, " "),
        Err(DomainError::UnverifiedSource)
    );
    assert_eq!(
        new(DataMode::Native, OriginEvidence::VerifiedLocalFile, "file")
            .unwrap()
            .source(),
        MarketDataSource::LocalFile
    );
    assert_eq!(
        new(
            DataMode::Native,
            provider.matched_historical_response().unwrap(),
            "response"
        )
        .unwrap()
        .source(),
        MarketDataSource::HistoricalNetwork
    );
    assert_eq!(
        new(DataMode::Fixture, OriginEvidence::TestFixture, "fixture")
            .unwrap()
            .source(),
        MarketDataSource::TestData
    );
    let snapshot = new(
        DataMode::Native,
        OriginEvidence::VerifiedLocalHistoricalSnapshot,
        "snapshot",
    )
    .unwrap();
    assert_eq!(
        Sourced::new(timeshare(at(0)), Some(snapshot))
            .unwrap()
            .provenance()
            .source(),
        MarketDataSource::LocalHistoricalMemoryCache
    );
    assert_eq!(
        Provenance::new(
            ProviderId::new("different").unwrap(),
            DataMode::Native,
            provider.confirmed_live_push().unwrap(),
            "forged-binding",
            None
        ),
        Err(DomainError::ProviderMismatch)
    );
}

#[test]
fn quote_snapshot_retains_independent_statistics_and_rejects_cross_source_or_instrument_parts() {
    let provider = ready("model", 1, Authorization::Live);
    let provenance = live(&provider);
    let sourced_tick = || Sourced::new(tick(), Some(provenance.clone())).unwrap();
    let sourced_stats =
        |item: SessionStatistics| Sourced::new(item, Some(provenance.clone())).unwrap();
    let quote = Sourced::from_quote_parts(
        Some(sourced_tick()),
        Some(Sourced::new(depth(), Some(provenance.clone())).unwrap()),
        Some(sourced_stats(stats())),
        "snapshot:aggregate",
    )
    .unwrap();
    assert_eq!(
        quote.value().statistics.as_ref().unwrap().cumulative_volume,
        value("0")
    );
    assert_eq!(
        quote.value().statistics.as_ref().unwrap().receive_timestamp,
        Some(at(2))
    );
    assert_eq!(
        quote.value().tick.as_ref().unwrap().receive_timestamp,
        Some(at(0))
    );
    assert_eq!(quote.validate_realtime(&provider), Ok(()));
    assert_eq!(
        Sourced::from_quote_parts(None, None, None, "empty"),
        Err(DomainError::EmptyPayload)
    );
    let wrong = SessionStatistics {
        instrument: key("SHFE"),
        ..stats()
    };
    assert_eq!(
        Sourced::from_quote_parts(
            Some(sourced_tick()),
            None,
            Some(sourced_stats(wrong)),
            "mixed"
        ),
        Err(DomainError::MixedInstruments)
    );
    let replay = origin(
        &provider,
        provider.confirmed_live_push().unwrap(),
        DataMode::Replay { run_id: 1 },
    );
    let replay_stats = || Sourced::new(stats(), Some(replay.clone())).unwrap();
    assert_eq!(
        Sourced::from_quote_parts(Some(sourced_tick()), None, Some(replay_stats()), "mixed"),
        Err(DomainError::SourcePartitionMismatch)
    );
    let replay_quote =
        Sourced::from_quote_parts(None, None, Some(replay_stats()), "replay").unwrap();
    assert_eq!(
        replay_quote.provenance().source(),
        MarketDataSource::LivePush
    );
    assert_eq!(
        replay_quote.validate_realtime(&provider),
        Err(DomainError::NonRealtimeSource)
    );
    let timestamp_unknown = Sourced::new(
        Tick {
            receive_timestamp: None,
            ..tick()
        },
        Some(provenance),
    )
    .unwrap();
    let no_time =
        Sourced::from_quote_parts(Some(timestamp_unknown), None, None, "missing-time").unwrap();
    assert_eq!(
        no_time.validate_realtime(&provider),
        Err(DomainError::MissingReceiveTimestamp)
    );
    assert_eq!(
        quote.validate_realtime(&ready("model", 2, Authorization::Live)),
        Err(DomainError::InactiveGeneration)
    );
}

#[test]
fn gate_rejects_expired_session_and_wrong_stream_before_sequence_state_changes() {
    let old = ready("model", 1, Authorization::Live);
    let current = ready("model", 2, Authorization::Live);
    let stream_key = stream(&current);
    let provenance = live(&current);
    let mut gate = EventGate::new(
        stream_key.clone(),
        provenance.clone(),
        AdmissionLane::Realtime,
        SequencePolicy::Contiguous,
    );
    assert_eq!(
        gate.admit(&current, &event(&stream(&old), &live(&old), 100, Some(99))),
        Err(DomainError::InactiveGeneration)
    );
    let other = StreamKey {
        sequence_scope: 9,
        ..stream_key.clone()
    };
    assert_eq!(
        gate.admit(&current, &event(&other, &provenance, 100, Some(99))),
        Err(DomainError::WrongStream)
    );
    assert_eq!(
        gate.admit(&current, &event(&stream_key, &live(&old), 100, Some(99))),
        Err(DomainError::InactiveGeneration)
    );
    assert_eq!(
        gate.admit(&current, &event(&stream_key, &provenance, 1, Some(0))),
        Ok(SequenceObservation::First)
    );
}

#[test]
fn replay_and_fixture_events_never_reach_a_realtime_gate() {
    let producer = ready("live-model", 1, Authorization::Live);
    let offline = ready("replay", 1, Authorization::Offline);
    let live_provenance = live(&producer);
    let stream_key = stream(&producer);
    let mut gate = EventGate::new(
        stream_key.clone(),
        live_provenance,
        AdmissionLane::Realtime,
        SequencePolicy::Monotonic,
    );
    let fixture = origin(&producer, OriginEvidence::TestFixture, DataMode::Fixture);
    let replay = origin(
        &producer,
        producer.confirmed_live_push().unwrap(),
        DataMode::Replay { run_id: 4 },
    );
    for provenance in [&fixture, &replay] {
        assert_eq!(
            gate.admit(&producer, &event(&stream_key, provenance, 1, Some(0))),
            Err(DomainError::NonRealtimeSource)
        );
    }
    let replay_stream = stream(&offline);
    let mut replay_gate = EventGate::new(
        replay_stream.clone(),
        replay.clone(),
        AdmissionLane::NonRealtime,
        SequencePolicy::Monotonic,
    );
    assert_eq!(
        replay_gate.admit(&offline, &event(&replay_stream, &replay, 0, None)),
        Ok(SequenceObservation::Unsequenced)
    );
    let other_run = origin(
        &producer,
        producer.confirmed_live_push().unwrap(),
        DataMode::Replay { run_id: 5 },
    );
    assert_eq!(
        replay_gate.admit(&offline, &event(&replay_stream, &other_run, 1, None)),
        Err(DomainError::SourcePartitionMismatch)
    );
}

#[test]
fn history_and_runtime_snapshots_cannot_be_substituted_for_live_data() {
    let provider = ready("model", 1, Authorization::LiveAndHistorical);
    let live_provenance = live(&provider);
    assert_eq!(
        Sourced::new(kline(), Some(live_provenance.clone())),
        Err(DomainError::InvalidSourceForRecord)
    );
    assert_eq!(
        Sourced::new(timeshare(at(0)), Some(live_provenance.clone())),
        Err(DomainError::InvalidSourceForRecord)
    );
    let history = origin(
        &provider,
        provider.matched_historical_response().unwrap(),
        DataMode::Native,
    );
    let runtime = origin(
        &provider,
        OriginEvidence::VerifiedLocalHistoricalSnapshot,
        DataMode::Native,
    );
    let file = origin(
        &provider,
        OriginEvidence::VerifiedLocalFile,
        DataMode::Native,
    );
    let stream_key = stream(&provider);
    let mut gate = EventGate::new(
        stream_key.clone(),
        live_provenance,
        AdmissionLane::Realtime,
        SequencePolicy::Monotonic,
    );
    for provenance in [history, runtime, file] {
        assert_eq!(
            gate.admit(&provider, &event(&stream_key, &provenance, 1, Some(99))),
            Err(DomainError::NonRealtimeSource)
        );
        assert!(Sourced::new(timeshare(at(0)), Some(provenance)).is_ok());
    }
}

#[test]
fn gate_rejects_closed_generation_even_with_previously_minted_evidence() {
    let mut provider = ready("model", 1, Authorization::Live);
    let provenance = live(&provider);
    let stream_key = stream(&provider);
    let mut gate = EventGate::new(
        stream_key.clone(),
        provenance.clone(),
        AdmissionLane::Realtime,
        SequencePolicy::Monotonic,
    );
    assert!(
        gate.admit(&provider, &event(&stream_key, &provenance, 0, None))
            .is_ok()
    );
    provider.close();
    assert_eq!(
        gate.admit(&provider, &event(&stream_key, &provenance, 1, Some(1))),
        Err(DomainError::InactiveGeneration)
    );
}

#[test]
fn sequences_keep_none_and_zero_and_latch_only_a_contiguous_vendor_gap() {
    let provider = ready("model", 1, Authorization::Live);
    let stream_key = stream(&provider);
    let provenance = live(&provider);
    let mut gate = EventGate::new(
        stream_key.clone(),
        provenance.clone(),
        AdmissionLane::Realtime,
        SequencePolicy::Contiguous,
    );
    let mut admit =
        |order, sequence| gate.admit(&provider, &event(&stream_key, &provenance, order, sequence));
    assert_eq!(admit(0, None), Ok(SequenceObservation::Unsequenced));
    assert_eq!(admit(1, Some(0)), Ok(SequenceObservation::First));
    assert_eq!(admit(90, None), Ok(SequenceObservation::Unsequenced)); // Local jumps are not source gaps.
    assert_eq!(admit(91, Some(1)), Ok(SequenceObservation::Advanced));
    assert_eq!(
        admit(92, Some(1)),
        Err(DomainError::DuplicateSourceSequence(1))
    );
    assert_eq!(
        admit(92, Some(2)),
        Err(DomainError::NonIncreasingReceiveOrder)
    );
    assert_eq!(
        admit(93, Some(0)),
        Err(DomainError::RegressedSourceSequence {
            previous: 1,
            actual: 0
        })
    );
    assert_eq!(
        admit(94, Some(3)),
        Err(DomainError::SourceSequenceGap {
            expected: 2,
            actual: 3
        })
    );
    assert_eq!(admit(95, None), Err(DomainError::StreamRequiresRecovery));
    assert_eq!(admit(96, Some(2)), Err(DomainError::StreamRequiresRecovery));
    let mut monotonic = EventGate::new(
        stream_key.clone(),
        provenance.clone(),
        AdmissionLane::Realtime,
        SequencePolicy::Monotonic,
    );
    assert_eq!(
        monotonic.admit(&provider, &event(&stream_key, &provenance, 0, Some(1))),
        Ok(SequenceObservation::First)
    );
    assert_eq!(
        monotonic.admit(
            &provider,
            &event(&stream_key, &provenance, 1, Some(u64::MAX))
        ),
        Ok(SequenceObservation::Advanced)
    );
    assert_eq!(
        monotonic.admit(&provider, &event(&stream_key, &provenance, 2, Some(0))),
        Err(DomainError::RegressedSourceSequence {
            previous: u64::MAX,
            actual: 0
        })
    );
}
