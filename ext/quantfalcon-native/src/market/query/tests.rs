// SPDX-License-Identifier: GPL-3.0-only
use super::directory::DirectoryEntry;
use super::*;
use crate::market::domain::admission::{Generation, Sourced};
use std::path::PathBuf;

pub(super) static QUERY_LOCK: Mutex<()> = Mutex::new(());

fn publish_quote(
    provider: &str,
    snapshot: Sourced<QuoteSnapshot>,
) -> Result<(), QueryError> {
    publish_quote_with_handle(
        current_handle(provider).expect("provider session"),
        provider,
        snapshot,
    )
}

fn publish_quote_with_handle(
    session: SessionHandle,
    provider: &str,
    snapshot: Sourced<QuoteSnapshot>,
) -> Result<(), QueryError> {
    let instrument = snapshot.value().instrument.clone();
    publish_event(ProviderEvent {
        session,
        provider: provider.to_owned(),
        instrument,
        snapshot,
    })
}

struct Fixture {
    _query: std::sync::MutexGuard<'static, ()>,
    _storage: std::sync::MutexGuard<'static, ()>,
    dir: PathBuf,
}

impl Fixture {
    fn new(name: &str) -> Self {
        let query = QUERY_LOCK.lock().unwrap_or_else(|error| error.into_inner());
        let storage_guard = storage::test_guard();
        let dir = std::env::temp_dir().join(format!("quantfalcon-query-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        storage::reset_for_tests();
        storage::use_dir_for_tests(dir.clone());
        quote::reset_for_tests();
        reset_for_tests();
        set_directory_for_tests(vec![
            entry("DCE", "J2701", "焦炭2701"),
            entry("SHFE", "RB2701", "螺纹钢2701"),
            entry("SHFE", "DUP01", "重复一"),
            entry("DCE", "DUP01", "重复二"),
        ]);
        Self {
            _query: query,
            _storage: storage_guard,
            dir,
        }
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        quote::reset_for_tests();
        reset_for_tests();
        storage::reset_for_tests();
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn entry(exchange: &str, symbol: &str, name: &str) -> DirectoryEntry {
    DirectoryEntry {
        exchange: exchange.into(),
        symbol: symbol.into(),
        name: name.into(),
        decimal: 1,
        min_price: None,
    }
}

fn key(exchange: &str, symbol: &str) -> InstrumentKey {
    InstrumentKey {
        exchange: Exchange::new(exchange).unwrap(),
        symbol: Symbol::new(symbol).unwrap(),
    }
}

fn snapshot(exchange: &str, symbol: &str, price: &str, provenance: Provenance) -> Sourced<QuoteSnapshot> {
    let instrument = key(exchange, symbol);
    let tick = Tick {
        instrument: instrument.clone(),
        last_price: Some(Decimal::from_str(price).unwrap()),
        volume: Some(Decimal::from_str("3").unwrap()),
        volume_kind: Some(VolumeKind::SessionCumulative),
        open_interest: Some(Decimal::from_str("8").unwrap()),
        bid: None,
        ask: None,
        exchange_timestamp: Some(UtcMillis::from_unix_millis(1_000)),
        receive_timestamp: Some(UtcMillis::from_unix_millis(1_001)),
    };
    let tick = Sourced::new(tick, Some(provenance)).unwrap();
    Sourced::from_quote_parts(Some(tick), None, None, "query-test-aggregate").unwrap()
}

fn last_price(result: &QueryResult<Value>) -> Option<String> {
    let value = match result {
        QueryResult::Data { value, .. } | QueryResult::Unverified { value, .. } => value,
        _ => return None,
    };
    value["tick"]["last_price"]
        .as_str()
        .or_else(|| value["last"].as_str())
        .map(str::to_owned)
}

#[cfg(quantfalcon_local_data)]
#[test]
fn historical_kline_query_keeps_local_file_source_and_sqlite_is_unverified() {
    let _fixture = Fixture::new("history");
    let sqlite = get_klines("J2701", Some("DCE"), "日线");
    if let QueryResult::Unverified { .. } = sqlite {
        panic!("empty sqlite should not be unverified");
    }
    storage::insert_bar(
        "J2701",
        "day",
        &storage::StoredBar {
            time_unix: 1_717_657_200,
            open: 2325.0,
            high: 2345.0,
            low: 2293.5,
            close: 2325.5,
            volume: 606.0,
            open_interest: Some(0.0),
        },
    )
    .unwrap();
    match get_klines("j2701", Some("DCE"), "day") {
        QueryResult::Unverified {
            value,
            location,
            reason,
        } => {
            assert!(location.contains("SQLite"));
            assert!(reason.contains("未核实"));
            assert_eq!(value["bars"].as_array().unwrap().len(), 1);
            assert_eq!(value["bars"][0]["close"], "2325.5");
        }
        other => panic!("SQLite bars must be unverified: {other:?}"),
    }

    let timeshare = get_historical_timeshare("J2701", Some("DCE"), "2026-12-22");
    match timeshare {
        QueryResult::Data { value, source, .. } => {
            assert_eq!(source, "LocalHistoricalMemoryCache");
            assert_eq!(value["points"].as_array().unwrap().len(), 347);
        }
        other => panic!("verified original snapshot expected: {other:?}"),
    }
    match get_historical_timeshare("RB2701", Some("SHFE"), "2026-12-22") {
        QueryResult::NoData { .. } => {}
        other => panic!("other contracts must not receive invented timeshare: {other:?}"),
    }
    let dto = crate::Core::market_query_historical_timeshare(
        "J2701".into(),
        "DCE".into(),
        "2026-12-22".into(),
    );
    assert_eq!(dto.result, "Data");
    assert_eq!(dto.source, "LocalHistoricalMemoryCache");
}

#[test]
fn local_file_history_is_labeled_local_file_when_sqlite_is_empty() {
    let _fixture = Fixture::new("file");
    let path = PathBuf::from(crate::local_values::path_data_dce_day_00058201_dat());
    let result = get_klines("J2701", Some("DCE"), "day");
    match result {
        QueryResult::Data { source, value, .. } => {
            assert_eq!(source, "LocalFile");
            assert!(!value["bars"].as_array().unwrap().is_empty());
        }
        QueryResult::NoData { .. } if !path.is_file() => {}
        other => panic!("unexpected history result: {other:?}"),
    }
    storage::insert_tick(&storage::StoredTick {
        symbol: "RB2701".into(),
        time_unix_ms: 1_000,
        price: 3500.0,
        volume: 2.0,
        side: None,
    })
    .unwrap();
    match get_quote("RB2701", Some("SHFE"), None, QuoteSelection::Realtime) {
        QueryResult::Unverified { location, reason, .. } => {
            assert_eq!(location, "SQLite ticks");
            assert!(reason.contains("未核实"));
        }
        other => panic!("SQLite ticks must be unverified: {other:?}"),
    }
}

#[test]
fn empty_realtime_quote_is_not_reported_as_data_and_ui_exports_stay_blank() {
    let _fixture = Fixture::new("empty");
    quote::add_watch("RB2701").unwrap();
    match get_quote("RB2701", Some("SHFE"), None, QuoteSelection::Realtime) {
        QueryResult::Error(error) => assert_eq!(error.code, QueryErrorCode::NoProvider),
        other => panic!("no provider must be explicit: {other:?}"),
    }
    let rows = crate::Core::quote_rows();
    let row = rows.iter().find(|row| row.symbol == "RB2701").unwrap();
    assert_eq!(row.last, "—");
    assert_eq!(row.bid, "—");
    assert_eq!(row.ask, "—");
    let panel = crate::Core::quantfalcon_market_outputs();
    assert!(panel.is_empty());
    assert!(!crate::Core::quantfalcon_market_status().real_market_connected);
}

#[test]
fn legacy_quote_cache_is_unverified() {
    let _fixture = Fixture::new("legacy");
    quote::add_watch("RB2701").unwrap();
    quote::ingest_quote("RB2701", Some(3500.0), Some(3499.0), Some(3501.0), None).unwrap();
    match get_quote("RB2701", Some("SHFE"), None, QuoteSelection::Realtime) {
        QueryResult::Unverified {
            value,
            location,
            reason,
        } => {
            assert_eq!(location, "quote::STATE.cache");
            assert!(reason.contains("来源未核实"));
            assert_eq!(value["last"], "3500");
            assert_eq!(value["legacy_source"], "cache");
        }
        other => panic!("legacy cache must be unverified: {other:?}"),
    }
    let dto = crate::Core::market_query_quote(
        "RB2701".into(),
        "SHFE".into(),
        String::new(),
        "Realtime".into(),
    );
    assert_eq!(dto.result, "Unverified");
    assert_eq!(dto.source, "Unverified");
}

#[test]
fn test_data_does_not_enter_live_push() {
    let _fixture = Fixture::new("testdata");
    register_provider("fixture", Authorization::Live, true).unwrap();
    let provenance = fixture_provenance("fixture", DataMode::Fixture).unwrap();
    publish_quote("fixture", snapshot("SHFE", "RB2701", "10", provenance)).unwrap();
    match get_quote("RB2701", Some("SHFE"), Some("fixture"), QuoteSelection::Realtime) {
        QueryResult::NoData { .. } => {}
        other => panic!("TestData entered realtime query: {other:?}"),
    }
    match get_quote("RB2701", Some("SHFE"), Some("fixture"), QuoteSelection::TestData) {
        QueryResult::Data { source, mode, .. } => {
            assert_eq!(source, "TestData");
            assert_eq!(mode, "Fixture");
        }
        other => panic!("explicit test query should show TestData: {other:?}"),
    }
}

#[test]
fn replay_does_not_enter_realtime_snapshot() {
    let _fixture = Fixture::new("replay");
    register_provider("replay-source", Authorization::Live, true).unwrap();
    let provenance = live_provenance("replay-source", DataMode::Replay { run_id: 7 }, "replay").unwrap();
    publish_quote("replay-source",
        snapshot("SHFE", "RB2701", "11", provenance),
    )
    .unwrap();
    match get_quote(
        "RB2701",
        Some("SHFE"),
        Some("replay-source"),
        QuoteSelection::Realtime,
    ) {
        QueryResult::NoData { .. } => {}
        other => panic!("replay entered realtime snapshot: {other:?}"),
    }
    match get_quote(
        "RB2701",
        Some("SHFE"),
        Some("replay-source"),
        QuoteSelection::Replay,
    ) {
        QueryResult::Data { source, mode, .. } => {
            assert_eq!(source, "LivePush");
            assert_eq!(mode, "Replay:7");
        }
        other => panic!("replay query should retain replay mode: {other:?}"),
    }
}

#[test]
fn same_symbol_on_different_exchanges_is_ambiguous_and_isolated() {
    let _fixture = Fixture::new("exchange");
    match resolve_instrument("DUP01", None) {
        Err(error) => assert_eq!(error.code, QueryErrorCode::AmbiguousInstrument),
        Ok(key) => panic!("ambiguous symbol resolved to {key:?}"),
    }
    assert_eq!(
        crate::Core::market_query_quote("DUP01".into(), String::new(), String::new(), String::new())
            .error_code,
        "AmbiguousInstrument"
    );
    register_provider("p", Authorization::Live, true).unwrap();
    let provenance = live_provenance("p", DataMode::Native, "live").unwrap();
    publish_quote("p", snapshot("SHFE", "DUP01", "21", provenance.clone())).unwrap();
    publish_quote("p", snapshot("DCE", "DUP01", "22", provenance)).unwrap();
    assert_eq!(
        last_price(&get_quote("DUP01", Some("SHFE"), Some("p"), QuoteSelection::Realtime)),
        Some("21".into())
    );
    assert_eq!(
        last_price(&get_quote("DUP01", Some("DCE"), Some("p"), QuoteSelection::Realtime)),
        Some("22".into())
    );
}

#[test]
fn providers_are_isolated() {
    let _fixture = Fixture::new("providers");
    register_provider("alpha", Authorization::Live, true).unwrap();
    register_provider("beta", Authorization::Live, true).unwrap();
    publish_quote("alpha",
        snapshot(
            "SHFE",
            "RB2701",
            "31",
            live_provenance("alpha", DataMode::Native, "a").unwrap(),
        ),
    )
    .unwrap();
    publish_quote("beta",
        snapshot(
            "SHFE",
            "RB2701",
            "32",
            live_provenance("beta", DataMode::Native, "b").unwrap(),
        ),
    )
    .unwrap();
    assert_eq!(
        last_price(&get_quote("RB2701", Some("SHFE"), Some("alpha"), QuoteSelection::Realtime)),
        Some("31".into())
    );
    assert_eq!(
        last_price(&get_quote("RB2701", Some("SHFE"), Some("beta"), QuoteSelection::Realtime)),
        Some("32".into())
    );
    match get_quote("RB2701", Some("SHFE"), None, QuoteSelection::Realtime) {
        QueryResult::Error(error) => assert_eq!(error.code, QueryErrorCode::ProviderMismatch),
        other => panic!("unspecified provider must not mix providers: {other:?}"),
    }
    let foreign = snapshot(
        "SHFE",
        "RB2701",
        "99",
        live_provenance("beta", DataMode::Native, "foreign").unwrap(),
    );
    assert_eq!(
        publish_quote("alpha", foreign).unwrap_err().code,
        QueryErrorCode::ProviderMismatch
    );
}

#[test]
fn old_generation_cannot_overwrite_new_session() {
    let _fixture = Fixture::new("generation");
    let old_handle = register_provider("session", Authorization::Live, true).unwrap();
    let old = snapshot(
        "SHFE",
        "RB2701",
        "41",
        live_provenance("session", DataMode::Native, "old").unwrap(),
    );
    let new_handle = reconnect_provider("session", Authorization::Live, true).unwrap();
    assert!(new_handle.generation() > old_handle.generation());
    publish_quote("session",
        snapshot(
            "SHFE",
            "RB2701",
            "42",
            live_provenance("session", DataMode::Native, "new").unwrap(),
        ),
    )
    .unwrap();
    assert_eq!(
        publish_quote_with_handle(old_handle.clone(), "session", old).unwrap_err().code,
        QueryErrorCode::InactiveGeneration
    );
    assert_eq!(
        register_provider("session", Authorization::Live, true)
            .unwrap()
            .generation(),
        new_handle.generation()
    );
    assert_eq!(
        last_price(&get_quote("RB2701", Some("SHFE"), Some("session"), QuoteSelection::Realtime)),
        Some("42".into())
    );
    let _ = Generation(2);
}

#[cfg(quantfalcon_local_data)]
#[test]
fn disconnect_invalidates_realtime_snapshot_and_keeps_history() {
    let _fixture = Fixture::new("disconnect");
    register_provider("live", Authorization::Live, true).unwrap();
    publish_quote("live",
        snapshot(
            "SHFE",
            "RB2701",
            "51",
            live_provenance("live", DataMode::Native, "live").unwrap(),
        ),
    )
    .unwrap();
    assert_eq!(
        last_price(&get_quote("RB2701", Some("SHFE"), Some("live"), QuoteSelection::Realtime)),
        Some("51".into())
    );
    disconnect_provider("live");
    match get_quote("RB2701", Some("SHFE"), Some("live"), QuoteSelection::Realtime) {
        QueryResult::Error(error) => assert_eq!(error.code, QueryErrorCode::NotConnected),
        other => panic!("disconnected snapshot remained visible: {other:?}"),
    }
    match get_historical_timeshare("J2701", Some("DCE"), "2026-12-21") {
        QueryResult::Data { source, .. } => assert_eq!(source, "LocalHistoricalMemoryCache"),
        other => panic!("history changed after disconnect: {other:?}"),
    }
}

#[test]
fn repeated_queries_do_not_create_subscriptions() {
    let _fixture = Fixture::new("subscriptions");
    for _ in 0..3 {
        let _ = get_quote("RB2701", Some("SHFE"), None, QuoteSelection::Realtime);
        let _ = get_klines("J2701", Some("DCE"), "day");
        let _ = get_historical_timeshare("J2701", Some("DCE"), "2026-12-22");
        let _ = get_metadata("J2701", Some("DCE"));
        let _ = get_status();
        let _ = crate::Core::market_query_status();
    }
    assert_eq!(subscription_requests(), 0);
    assert!(crate::Core::quantfalcon_market_status().subscriptions.is_empty());
}

#[test]
fn no_data_and_unauthorized_are_distinct() {
    let _fixture = Fixture::new("states");
    register_provider("ready", Authorization::Live, true).unwrap();
    match get_quote("RB2701", Some("SHFE"), Some("ready"), QuoteSelection::Realtime) {
        QueryResult::NoData { .. } => {}
        other => panic!("ready provider without records should be NoData: {other:?}"),
    }
    register_provider("denied", Authorization::Unverified, false).unwrap();
    match get_quote("RB2701", Some("SHFE"), Some("denied"), QuoteSelection::Realtime) {
        QueryResult::Error(error) => assert_eq!(error.code, QueryErrorCode::Unauthorized),
        other => panic!("unauthorized provider must be an error: {other:?}"),
    }
    match get_quote("RB2701", Some("SHFE"), Some("missing"), QuoteSelection::Realtime) {
        QueryResult::Error(error) => assert_eq!(error.code, QueryErrorCode::NoProvider),
        other => panic!("missing provider must be an error: {other:?}"),
    }
    register_provider("offline", Authorization::Live, false).unwrap();
    match get_quote("RB2701", Some("SHFE"), Some("offline"), QuoteSelection::Realtime) {
        QueryResult::Error(error) => assert_eq!(error.code, QueryErrorCode::NotConnected),
        other => panic!("provider that is not ready must be NotConnected: {other:?}"),
    }
    assert!(matches!(
        get_klines("J2701", Some("DCE"), "unknown-period"),
        QueryResult::Error(QueryError {
            code: QueryErrorCode::InvalidArgument,
            ..
        })
    ));
    assert_eq!(
        crate::Core::market_query_metadata("J2701".into(), "DCE".into()).result,
        "Data"
    );
}

#[cfg(quantfalcon_local_data)]
#[test]
fn historical_network_label_without_evidence_is_unverified() {
    let _fixture = Fixture::new("network-label");
    minute_history_cache::put_day(minute_history_cache::HistoricalDay {
        market: 3,
        contract: 58201,
        trade_date: "2026-12-16".into(),
        source: TimeshareSource::HistoricalNetwork,
        records: minute_history_cache::load_local_snapshot()[0].records.clone(),
        previous_settlement: 1.0,
    });
    match get_historical_timeshare("J2701", Some("DCE"), "2026-12-16") {
        QueryResult::Unverified { location, .. } => {
            assert!(location.contains("HistoricalNetwork"));
        }
        other => panic!("socket label alone must not verify HistoricalNetwork: {other:?}"),
    }
}

#[test]
fn engine_issues_generation_and_rejects_wrong_generation() {
    let _fixture = Fixture::new("fix-wrong-generation");
    let first = register_provider("authority", Authorization::Live, true).unwrap();
    assert_eq!(first.generation(), 1);
    let again = register_provider("authority", Authorization::Live, true).unwrap();
    assert_eq!(again.generation(), first.generation());

    let second = reconnect_provider("authority", Authorization::Live, true).unwrap();
    assert_eq!(second.generation(), 2);
    let provenance = live_provenance_for(&second, DataMode::Native, "current").unwrap();
    assert_eq!(
        publish_quote_with_handle(
            first,
            "authority",
            snapshot("SHFE", "RB2701", "51", provenance),
        )
        .unwrap_err()
        .code,
        QueryErrorCode::InactiveGeneration
    );
    assert_eq!(stored_quote_count("authority"), 0);
}

#[test]
fn old_generation_provenance_cannot_write_new_session() {
    let _fixture = Fixture::new("fix-old-provenance");
    let old_handle = register_provider("evidence", Authorization::Live, true).unwrap();
    let old_provenance = live_provenance_for(&old_handle, DataMode::Native, "old-evidence").unwrap();
    assert_eq!(
        old_provenance.network_session().unwrap().generation.0,
        old_handle.generation()
    );
    let new_handle = reconnect_provider("evidence", Authorization::Live, true).unwrap();
    let error = publish_quote_with_handle(
        new_handle.clone(),
        "evidence",
        snapshot("SHFE", "RB2701", "61", old_provenance),
    )
    .unwrap_err();
    assert_eq!(error.code, QueryErrorCode::InactiveGeneration);
    assert_eq!(stored_quote_count("evidence"), 0);

    let provenance = live_provenance_for(&new_handle, DataMode::Native, "new-evidence").unwrap();
    assert_eq!(
        provenance.network_session().unwrap().generation.0,
        new_handle.generation()
    );
    publish_quote_with_handle(
        new_handle,
        "evidence",
        snapshot("SHFE", "RB2701", "62", provenance),
    )
    .unwrap();
    assert_eq!(
        last_price(&get_quote(
            "RB2701",
            Some("SHFE"),
            Some("evidence"),
            QuoteSelection::Realtime
        )),
        Some("62".into())
    );
}

#[test]
fn provider_and_instrument_mismatch_are_rejected() {
    let _fixture = Fixture::new("fix-mismatch");
    let alpha = register_provider("alpha-fix", Authorization::Live, true).unwrap();
    let beta = register_provider("beta-fix", Authorization::Live, true).unwrap();
    let beta_provenance = live_provenance_for(&beta, DataMode::Native, "beta").unwrap();
    assert_eq!(
        publish_quote_with_handle(
            beta,
            "alpha-fix",
            snapshot("SHFE", "RB2701", "71", beta_provenance.clone()),
        )
        .unwrap_err()
        .code,
        QueryErrorCode::ProviderMismatch
    );
    assert_eq!(
        publish_quote_with_handle(
            alpha.clone(),
            "alpha-fix",
            snapshot("SHFE", "RB2701", "72", beta_provenance),
        )
        .unwrap_err()
        .code,
        QueryErrorCode::ProviderMismatch
    );

    let provenance = live_provenance_for(&alpha, DataMode::Native, "alpha").unwrap();
    let quote = snapshot("SHFE", "RB2701", "73", provenance);
    assert_eq!(
        publish_event(ProviderEvent {
            session: alpha,
            provider: "alpha-fix".into(),
            instrument: key("DCE", "J2701"),
            snapshot: quote,
        })
        .unwrap_err()
        .code,
        QueryErrorCode::InvalidData
    );
    assert_eq!(stored_quote_count("alpha-fix"), 0);
}

#[test]
fn late_event_after_disconnect_is_rejected_and_generation_is_revoked_first() {
    let _fixture = Fixture::new("fix-disconnect");
    let handle = register_provider("late", Authorization::Live, true).unwrap();
    let provenance = live_provenance_for(&handle, DataMode::Native, "before-disconnect").unwrap();
    publish_quote_with_handle(
        handle.clone(),
        "late",
        snapshot("SHFE", "RB2701", "81", provenance.clone()),
    )
    .unwrap();
    disconnect_provider("late");
    assert_eq!(
        disconnect_steps(),
        vec!["revoke_generation", "clear_snapshots"]
    );
    assert_eq!(stored_quote_count("late"), 0);
    assert_eq!(
        publish_quote_with_handle(
            handle.clone(),
            "late",
            snapshot("SHFE", "RB2701", "82", provenance),
        )
        .unwrap_err()
        .code,
        QueryErrorCode::InactiveGeneration
    );
    assert_eq!(
        live_provenance_for(&handle, DataMode::Native, "after-disconnect")
            .unwrap_err()
            .code,
        QueryErrorCode::InactiveGeneration
    );
    assert_eq!(stored_quote_count("late"), 0);
    match get_quote("RB2701", Some("SHFE"), Some("late"), QuoteSelection::Realtime) {
        QueryResult::Error(error) => assert_eq!(error.code, QueryErrorCode::NotConnected),
        other => panic!("disconnected provider must not return realtime data: {other:?}"),
    }
}

#[test]
fn old_callback_after_reconnect_is_rejected_and_new_generation_writes() {
    let _fixture = Fixture::new("fix-reconnect");
    let old_handle = register_provider("callback", Authorization::Live, true).unwrap();
    let old_provenance = live_provenance_for(&old_handle, DataMode::Native, "old-callback").unwrap();
    disconnect_provider("callback");
    let new_handle = reconnect_provider("callback", Authorization::Live, true).unwrap();
    assert!(new_handle.generation() > old_handle.generation());

    assert_eq!(
        publish_quote_with_handle(
            old_handle,
            "callback",
            snapshot("SHFE", "RB2701", "91", old_provenance),
        )
        .unwrap_err()
        .code,
        QueryErrorCode::InactiveGeneration
    );
    let provenance = live_provenance_for(&new_handle, DataMode::Native, "new-callback").unwrap();
    publish_quote_with_handle(
        new_handle,
        "callback",
        snapshot("SHFE", "RB2701", "92", provenance),
    )
    .unwrap();
    assert_eq!(stored_quote_count("callback"), 1);
    assert_eq!(
        last_price(&get_quote(
            "RB2701",
            Some("SHFE"),
            Some("callback"),
            QuoteSelection::Realtime
        )),
        Some("92".into())
    );
}

#[test]
fn replay_and_test_data_stay_outside_live_push() {
    let _fixture = Fixture::new("fix-isolation");
    let handle = register_provider("isolated", Authorization::Live, true).unwrap();
    let replay = live_provenance_for(&handle, DataMode::Replay { run_id: 7 }, "replay").unwrap();
    publish_quote_with_handle(
        handle.clone(),
        "isolated",
        snapshot("SHFE", "RB2701", "101", replay),
    )
    .unwrap();
    let fixture = fixture_provenance("isolated", DataMode::Fixture).unwrap();
    publish_quote_with_handle(
        handle,
        "isolated",
        snapshot("SHFE", "RB2701", "102", fixture),
    )
    .unwrap();

    match get_quote("RB2701", Some("SHFE"), Some("isolated"), QuoteSelection::Realtime) {
        QueryResult::NoData { .. } => {}
        other => panic!("Replay or TestData entered LivePush realtime query: {other:?}"),
    }
    match get_quote("RB2701", Some("SHFE"), Some("isolated"), QuoteSelection::Replay) {
        QueryResult::Data { mode, .. } => assert_eq!(mode, "Replay:7"),
        other => panic!("replay query lost replay data: {other:?}"),
    }
    match get_quote("RB2701", Some("SHFE"), Some("isolated"), QuoteSelection::TestData) {
        QueryResult::Data { source, mode, .. } => {
            assert_eq!(source, "TestData");
            assert_eq!(mode, "Fixture");
        }
        other => panic!("test query lost TestData: {other:?}"),
    }
}
