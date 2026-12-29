// SPDX-License-Identifier: GPL-3.0-only
use super::*;
use crate::market::query::{
    QuoteSelection, get_quote, register_provider,
};
use crate::market::domain::admission::Authorization;
use std::path::PathBuf;

static LOCK: Mutex<()> = Mutex::new(());

struct Fixture {
    _lock: std::sync::MutexGuard<'static, ()>,
    _query: std::sync::MutexGuard<'static, ()>,
    _storage: std::sync::MutexGuard<'static, ()>,
    dir: PathBuf,
    provider: HistoricalProvider,
    session: SessionHandle,
}

impl Fixture {
    fn new(name: &str) -> Self {
        let lock = LOCK.lock().unwrap_or_else(|error| error.into_inner());
        let query = super::super::tests_lock();
        let storage_guard = storage::test_guard();
        let dir = std::env::temp_dir().join(format!("quantfalcon-historical-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        storage::reset_for_tests();
        storage::use_dir_for_tests(dir.clone());
        super::super::reset_for_tests();
        reset_isolated_for_tests();
        super::super::set_directory_for_tests(vec![
            entry("DCE", "J2701", "焦炭2701"),
            entry("SHFE", "RB2701", "螺纹钢2701"),
            entry("SHFE", "DUP01", "重复一"),
            entry("DCE", "DUP01", "重复二"),
        ]);
        let provider = HistoricalProvider::new();
        let session = provider.connect().unwrap();
        Self {
            _lock: lock,
            _query: query,
            _storage: storage_guard,
            dir,
            provider,
            session,
        }
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        self.provider.disconnect();
        reset_isolated_for_tests();
        super::super::reset_for_tests();
        storage::reset_for_tests();
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn entry(exchange: &str, symbol: &str, name: &str) -> super::super::directory::DirectoryEntry {
    super::super::directory::DirectoryEntry {
        exchange: exchange.into(),
        symbol: symbol.into(),
        name: name.into(),
        decimal: 1,
        min_price: None,
    }
}

fn bar(time: i64, close: f64) -> storage::StoredBar {
    storage::StoredBar {
        time_unix: time,
        open: close,
        high: close + 1.0,
        low: close - 1.0,
        close,
        volume: 10.0,
        open_interest: Some(0.0),
    }
}

fn timeshare(symbol: &str, exchange: &str, date: &str, selection: HistoricalSelection) -> TimeshareQuery {
    TimeshareQuery {
        symbol: symbol.into(),
        exchange: Some(exchange.into()),
        trading_date: date.into(),
        selection,
    }
}

fn error_code(result: &QueryResult<Value>) -> Option<QueryErrorCode> {
    match result {
        QueryResult::Error(error) => Some(error.code),
        _ => None,
    }
}

#[test]
fn historical_provider_opens_and_closes() {
    let fixture = Fixture::new("lifecycle");
    assert_eq!(fixture.provider.status()["state"], "Ready");
    let first = fixture.session.generation();
    fixture.provider.disconnect();
    assert_eq!(fixture.provider.status()["state"], "Closed");
    assert!(fixture.provider.status()["generation"].is_null());
    let reopened = fixture.provider.connect().unwrap();
    assert!(reopened.generation() > first);
    assert_eq!(fixture.provider.status()["state"], "Ready");
}

#[cfg(quantfalcon_local_data)]
#[test]
fn provider_status_reports_dataset_state() {
    let fixture = Fixture::new("status");
    let status = fixture.provider.status();
    assert_eq!(status["provider_id"], PROVIDER_ID);
    assert_eq!(status["kind"], "HistoricalProvider");
    assert_eq!(status["dataset_state"], "Readable");
    assert_eq!(status["network_access"], false);
    assert_eq!(status["realtime_subscription"], false);
    assert!(status["ready_meaning"].as_str().unwrap().contains("不表示所有合约"));
    let days = status["datasets"]["local_historical_timeshare"].as_array().unwrap();
    assert_eq!(days.len(), 4);
    assert!(days.iter().all(|day| day["points"] == 347));
    assert_eq!(
        status["capabilities"]["klines"],
        json!(["min1", "min3", "min5", "min15", "min60", "day"])
    );
    fixture.provider.disconnect();
    assert_eq!(fixture.provider.status()["dataset_state"], "Unavailable");
}

#[test]
fn local_file_klines_are_local_file_and_support_range_and_paging() {
    let fixture = Fixture::new("local-file");
    let path = PathBuf::from(crate::local_values::path_data_dce_day_00058201_dat());
    let result = fixture.provider.get_klines(
        &fixture.session,
        &KlineQuery::new("J2701", Some("DCE"), "day"),
    );
    let all = match result {
        QueryResult::Data { value, source, mode, provider } => {
            assert_eq!(source, "LocalFile");
            assert_eq!(mode, "Native");
            assert_eq!(provider, PROVIDER_ID);
            assert_eq!(value["isolation"]["data_source"], "LocalFile");
            assert_eq!(value["isolation"]["period"], "day");
            assert_eq!(value["coverage"]["missing_dates_filled"], false);
            value
        }
        QueryResult::NoData { .. } if !path.is_file() => return,
        other => panic!("local file klines expected: {other:?}"),
    };
    let bars = all["bars"].as_array().unwrap();
    assert!(bars.len() > 2);
    let first: i64 = bars[0]["time_unix_seconds"].as_str().unwrap().parse().unwrap();
    let second: i64 = bars[1]["time_unix_seconds"].as_str().unwrap().parse().unwrap();
    let third: i64 = bars[2]["time_unix_seconds"].as_str().unwrap().parse().unwrap();

    let mut query = KlineQuery::new("J2701", Some("DCE"), "day");
    query.start = Some(first);
    query.end = Some(third);
    query.limit = Some(1);
    match fixture.provider.get_klines(&fixture.session, &query) {
        QueryResult::Data { value, source, .. } => {
            assert_eq!(source, "LocalFile");
            assert_eq!(value["bars"].as_array().unwrap().len(), 1);
            assert_eq!(value["coverage"]["matched_count"], 2);
            assert_eq!(value["coverage"]["returned_count"], 1);
            assert_eq!(value["coverage"]["has_more"], true);
            assert_eq!(value["coverage"]["requested_start"], first.to_string());
            assert_eq!(value["coverage"]["range"], "[from, to)");
            assert_eq!(value["bars"][0]["time_unix_seconds"], first.to_string());
        }
        other => panic!("range query expected data: {other:?}"),
    }
    query.offset = 1;
    match fixture.provider.get_klines(&fixture.session, &query) {
        QueryResult::Data { value, .. } => {
            assert_eq!(value["bars"][0]["time_unix_seconds"], second.to_string());
            assert_eq!(value["coverage"]["has_more"], false);
        }
        other => panic!("second page expected data: {other:?}"),
    }
    query.start = Some(second + 10_000_000_000);
    query.end = None;
    assert!(matches!(
        fixture.provider.get_klines(&fixture.session, &query),
        QueryResult::NoData { .. }
    ));

    for period in ["min30", "week", "month"] {
        assert_eq!(
            error_code(&fixture.provider.get_klines(
                &fixture.session,
                &KlineQuery::new("J2701", Some("DCE"), period)
            )),
            Some(QueryErrorCode::UnsupportedCapability)
        );
    }
    assert_eq!(
        error_code(&fixture.provider.get_klines(
            &fixture.session,
            &KlineQuery::new("J2701", Some("DCE"), "timeshare")
        )),
        Some(QueryErrorCode::UnsupportedCapability)
    );
}

#[test]
fn sqlite_klines_without_provenance_are_unverified() {
    let fixture = Fixture::new("sqlite-bars");
    storage::insert_bars(
        "RB2701",
        "day",
        &[bar(1_717_657_200, 3500.0), bar(1_717_743_600, 3510.0), bar(1_717_830_000, 3520.0)],
    )
    .unwrap();
    storage::insert_bar("RB2701", "min5", &bar(1_717_657_200, 3490.0)).unwrap();

    let mut query = KlineQuery::new("RB2701", Some("SHFE"), "day");
    query.offset = 1;
    query.limit = Some(1);
    match fixture.provider.get_klines(&fixture.session, &query) {
        QueryResult::Unverified { value, location, reason } => {
            assert!(location.contains("SQLite"));
            assert!(reason.contains("不表示 LocalFile"));
            assert_eq!(value["bars"].as_array().unwrap().len(), 1);
            assert_eq!(value["bars"][0]["close"], "3510");
            assert_eq!(value["isolation"]["data_source"], "Unverified");
            assert_eq!(value["coverage"]["matched_count"], 3);
            assert_eq!(value["coverage"]["has_more"], true);
            let fields = value["isolation"]["unverified_fields"].as_array().unwrap();
            assert!(fields.iter().any(|field| field == "DataSource"));
        }
        other => panic!("SQLite klines must be unverified: {other:?}"),
    }
    match fixture.provider.get_klines(
        &fixture.session,
        &KlineQuery::new("RB2701", Some("SHFE"), "min5"),
    ) {
        QueryResult::Unverified { value, .. } => {
            assert_eq!(value["period"], "min5");
            assert_eq!(value["bars"][0]["close"], "3490");
        }
        other => panic!("period filter failed: {other:?}"),
    }
}

#[test]
fn sqlite_ticks_without_provenance_are_unverified() {
    let fixture = Fixture::new("sqlite-ticks");
    let query = TickQuery {
        symbol: "RB2701".into(),
        exchange: Some("SHFE".into()),
        start_ms: None,
        end_ms: None,
        offset: 0,
        limit: None,
        selection: HistoricalSelection::Default,
    };
    assert!(matches!(
        fixture.provider.get_historical_ticks(&fixture.session, &query),
        QueryResult::NoData { .. }
    ));
    for (time, price) in [(1_000, 3500.0), (2_000, 3501.0)] {
        storage::insert_tick(&storage::StoredTick {
            symbol: "RB2701".into(),
            time_unix_ms: time,
            price,
            volume: 2.0,
            side: Some("B".into()),
        })
        .unwrap();
    }
    match fixture.provider.get_historical_ticks(&fixture.session, &query) {
        QueryResult::Unverified { value, location, .. } => {
            assert_eq!(location, "SQLite ticks");
            assert_eq!(value["ticks"].as_array().unwrap().len(), 2);
            assert_eq!(value["ticks"][1]["price"], "3501");
            assert_eq!(value["isolation"]["data_source"], "Unverified");
            assert_eq!(value["kind"], "HistoricalTick");
        }
        other => panic!("SQLite ticks must be unverified: {other:?}"),
    }
    let mut ranged = query.clone();
    ranged.start_ms = Some(1_500);
    match fixture.provider.get_historical_ticks(&fixture.session, &ranged) {
        QueryResult::Unverified { value, .. } => {
            assert_eq!(value["ticks"].as_array().unwrap().len(), 1);
            assert_eq!(value["ticks"][0]["time_unix_ms"], "2000");
        }
        other => panic!("tick range failed: {other:?}"),
    }
}

#[cfg(quantfalcon_local_data)]
#[test]
fn j2701_local_historical_snapshot_keeps_source_and_347_points() {
    let fixture = Fixture::new("snapshot");
    match fixture.provider.get_historical_timeshare(
        &fixture.session,
        &timeshare("J2701", "DCE", "2026-12-22", HistoricalSelection::Default),
    ) {
        QueryResult::Data { value, source, mode, provider } => {
            assert_eq!(source, "LocalHistoricalMemoryCache");
            assert_eq!(mode, "Native");
            assert_eq!(provider, PROVIDER_ID);
            assert_eq!(value["trading_date"], "2026-12-22");
            assert_eq!(value["kind"], "HistoricalTimeshare");
            let points = value["points"].as_array().unwrap();
            assert_eq!(points.len(), 347);
            for point in points {
                assert!(point["price"].is_string());
                assert!(point["average_price"].is_string());
                assert!(point["volume"].is_string());
                assert!(point["direction_flag"].as_str().unwrap().starts_with("Raw("));
            }
            assert_eq!(value["previous_settlement"], "2111");
            assert_eq!(value["isolation"]["trading_date"], "2026-12-22");
        }
        other => panic!("original snapshot expected: {other:?}"),
    }
}

#[test]
fn other_contracts_and_missing_dates_return_no_data() {
    let fixture = Fixture::new("nodata");
    assert!(matches!(
        fixture.provider.get_historical_timeshare(
            &fixture.session,
            &timeshare("RB2701", "SHFE", "2026-12-22", HistoricalSelection::Default)
        ),
        QueryResult::NoData { .. }
    ));
    assert!(matches!(
        fixture.provider.get_historical_timeshare(
            &fixture.session,
            &timeshare("J2701", "DCE", "2020-01-02", HistoricalSelection::Default)
        ),
        QueryResult::NoData { .. }
    ));
    assert!(matches!(
        fixture.provider.get_klines(
            &fixture.session,
            &KlineQuery::new("RB2701", Some("SHFE"), "min1")
        ),
        QueryResult::NoData { .. }
    ));
}

#[test]
fn contracts_on_different_exchanges_are_isolated() {
    let fixture = Fixture::new("exchange");
    assert_eq!(
        error_code(&fixture.provider.get_klines(
            &fixture.session,
            &KlineQuery::new("DUP01", None, "day")
        )),
        Some(QueryErrorCode::AmbiguousInstrument)
    );
    storage::insert_bar("DUP01", "day", &bar(1_717_657_200, 100.0)).unwrap();
    for exchange in ["SHFE", "DCE"] {
        match fixture.provider.get_klines(
            &fixture.session,
            &KlineQuery::new("DUP01", Some(exchange), "day"),
        ) {
            QueryResult::Unverified { value, .. } => {
                let fields = value["isolation"]["unverified_fields"].as_array().unwrap();
                assert!(fields.iter().any(|field| field == "Exchange"));
                assert_eq!(value["isolation"]["exchange"], exchange);
            }
            other => panic!("legacy row must stay unverified: {other:?}"),
        }
    }
    assert_eq!(
        error_code(&fixture.provider.get_historical_timeshare(
            &fixture.session,
            &timeshare("DUP01", "", "2026-12-22", HistoricalSelection::Default)
        )),
        Some(QueryErrorCode::AmbiguousInstrument)
    );
    assert!(matches!(
        fixture.provider.get_historical_timeshare(
            &fixture.session,
            &timeshare("J2701", "SHFE", "2026-12-22", HistoricalSelection::Default)
        ),
        QueryResult::Error(_) | QueryResult::NoData { .. }
    ));

    put_isolated_for_tests(
        "kline", "SHFE", "DUP01", "replay-shfe", "LivePush",
        DataMode::Replay { run_id: 3 }, "2026-12-22", "day",
        json!({"close": "11"}),
    );
    put_isolated_for_tests(
        "kline", "DCE", "DUP01", "replay-dce", "LivePush",
        DataMode::Replay { run_id: 3 }, "2026-12-22", "day",
        json!({"close": "22"}),
    );
    for (exchange, close, provider) in [("SHFE", "11", "replay-shfe"), ("DCE", "22", "replay-dce")] {
        let mut query = KlineQuery::new("DUP01", Some(exchange), "day");
        query.selection = HistoricalSelection::Replay;
        match fixture.provider.get_klines(&fixture.session, &query) {
            QueryResult::Data { value, provider: found, mode, source } => {
                assert_eq!(value["close"], close);
                assert_eq!(found, provider);
                assert_eq!(mode, "Replay:3");
                assert_eq!(source, "LivePush");
            }
            other => panic!("isolated replay expected: {other:?}"),
        }
    }
}

#[cfg(quantfalcon_local_data)]
#[test]
fn historical_timeshare_is_isolated_by_trading_date() {
    let fixture = Fixture::new("dates");
    let mut first_times = Vec::new();
    for date in ["2026-12-17", "2026-12-18", "2026-12-21", "2026-12-22"] {
        match fixture.provider.get_historical_timeshare(
            &fixture.session,
            &timeshare("J2701", "DCE", date, HistoricalSelection::Default),
        ) {
            QueryResult::Data { value, source, .. } => {
                assert_eq!(source, "LocalHistoricalMemoryCache");
                assert_eq!(value["trading_date"], date);
                let points = value["points"].as_array().unwrap();
                assert_eq!(points.len(), 347);
                first_times.push(points[0]["time_unix_seconds"].as_str().unwrap().to_owned());
            }
            other => panic!("{date} snapshot expected: {other:?}"),
        }
    }
    let unique: BTreeSet<_> = first_times.iter().collect();
    assert_eq!(unique.len(), 4);

    minute_history_cache::put_day(minute_history_cache::HistoricalDay {
        market: 3,
        contract: 58201,
        trade_date: "2026-12-16".into(),
        source: TimeshareSource::HistoricalNetwork,
        records: minute_history_cache::load_local_snapshot()[0].records.clone(),
        previous_settlement: 1.0,
    });
    match fixture.provider.get_historical_timeshare(
        &fixture.session,
        &timeshare("J2701", "DCE", "2026-12-16", HistoricalSelection::Default),
    ) {
        QueryResult::Unverified { location, value, .. } => {
            assert!(location.contains("HistoricalNetwork"));
            assert_eq!(value["trading_date"], "2026-12-16");
        }
        other => panic!("HistoricalNetwork label without evidence must be unverified: {other:?}"),
    }
}

#[cfg(quantfalcon_local_data)]
#[test]
fn historical_data_does_not_enter_realtime_snapshot() {
    let fixture = Fixture::new("realtime");
    storage::insert_bar("J2701", "day", &bar(1_717_657_200, 2325.5)).unwrap();
    assert!(matches!(
        fixture.provider.get_historical_timeshare(
            &fixture.session,
            &timeshare("J2701", "DCE", "2026-12-22", HistoricalSelection::Default)
        ),
        QueryResult::Data { .. }
    ));
    match get_quote("J2701", Some("DCE"), None, QuoteSelection::Realtime) {
        QueryResult::Error(error) => assert_eq!(error.code, QueryErrorCode::NoProvider),
        QueryResult::NoData { .. } | QueryResult::Unverified { .. } => {}
        other => panic!("historical data entered realtime snapshot: {other:?}"),
    }
    register_provider("live-check", Authorization::Live, true).unwrap();
    match get_quote("J2701", Some("DCE"), Some("live-check"), QuoteSelection::Realtime) {
        QueryResult::NoData { .. } => {}
        other => panic!("historical data entered provider realtime snapshot: {other:?}"),
    }
    let status = crate::market::query::get_status();
    assert_eq!(status["realtime_connected"], false);
    let providers = status["providers"].as_array().unwrap();
    assert!(providers.iter().all(|provider| provider["provider_id"] != PROVIDER_ID));
}

#[cfg(quantfalcon_local_data)]
#[test]
fn replay_and_test_data_are_excluded_from_default_history() {
    let fixture = Fixture::new("isolation");
    put_isolated_for_tests(
        "kline", "SHFE", "RB2701", "fixture-provider", "TestData",
        DataMode::Fixture, "2026-12-22", "day",
        json!({"bars": [{"close": "1"}]}),
    );
    put_isolated_for_tests(
        "timeshare", "SHFE", "RB2701", "replay-provider", "LocalFile",
        DataMode::Replay { run_id: 9 }, "2026-12-22", "timeshare",
        json!({"points": [{"price": "2"}]}),
    );
    assert!(matches!(
        fixture.provider.get_klines(
            &fixture.session,
            &KlineQuery::new("RB2701", Some("SHFE"), "min1")
        ),
        QueryResult::NoData { .. }
    ));
    let mut default_day = KlineQuery::new("RB2701", Some("SHFE"), "day");
    default_day.selection = HistoricalSelection::Default;
    assert!(!matches!(
        fixture.provider.get_klines(&fixture.session, &default_day),
        QueryResult::Data { source, .. } if source == "TestData"
    ));
    assert!(matches!(
        fixture.provider.get_historical_timeshare(
            &fixture.session,
            &timeshare("RB2701", "SHFE", "2026-12-22", HistoricalSelection::Default)
        ),
        QueryResult::NoData { .. }
    ));

    let mut test_query = KlineQuery::new("RB2701", Some("SHFE"), "day");
    test_query.selection = HistoricalSelection::TestData;
    match fixture.provider.get_klines(&fixture.session, &test_query) {
        QueryResult::Data { source, mode, provider, .. } => {
            assert_eq!(source, "TestData");
            assert_eq!(mode, "Fixture");
            assert_eq!(provider, "fixture-provider");
        }
        other => panic!("explicit TestData query expected: {other:?}"),
    }
    match fixture.provider.get_historical_timeshare(
        &fixture.session,
        &timeshare("RB2701", "SHFE", "2026-12-22", HistoricalSelection::Replay),
    ) {
        QueryResult::Data { source, mode, provider, .. } => {
            assert_eq!(source, "LocalFile");
            assert_eq!(mode, "Replay:9");
            assert_eq!(provider, "replay-provider");
        }
        other => panic!("explicit Replay query expected: {other:?}"),
    }

    minute_history_cache::put_day(minute_history_cache::HistoricalDay {
        market: 3,
        contract: 58201,
        trade_date: "2026-12-15".into(),
        source: TimeshareSource::TestData,
        records: minute_history_cache::load_local_snapshot()[0].records.clone(),
        previous_settlement: 1.0,
    });
    assert!(matches!(
        fixture.provider.get_historical_timeshare(
            &fixture.session,
            &timeshare("J2701", "DCE", "2026-12-15", HistoricalSelection::Default)
        ),
        QueryResult::NoData { .. }
    ));
}

fn times(value: &Value, array: &str, field: &str) -> Vec<String> {
    value[array]
        .as_array()
        .unwrap()
        .iter()
        .map(|item| item[field].as_str().unwrap().to_owned())
        .collect()
}

fn payload(dto: &crate::market::query::bridge::MarketQueryDto) -> Value {
    serde_json::from_str(&dto.payload_json).unwrap_or(Value::Null)
}

#[test]
fn adjacent_time_ranges_have_no_duplicates_or_gaps() {
    let fixture = Fixture::new("adjacent");
    storage::insert_bars(
        "DUP01",
        "day",
        &[
            bar(1_000, 10.0),
            bar(2_000, 11.0),
            bar(3_000, 12.0),
            bar(4_000, 13.0),
            bar(5_000, 14.0),
        ],
    )
    .unwrap();
    let read = |from: Option<i64>, to: Option<i64>| {
        let mut query = KlineQuery::new("DUP01", Some("SHFE"), "day");
        query.start = from;
        query.end = to;
        match fixture.provider.get_klines(&fixture.session, &query) {
            QueryResult::Unverified { value, .. } => {
                assert_eq!(value["coverage"]["range"], "[from, to)");
                times(&value, "bars", "time_unix_seconds")
            }
            other => panic!("range expected unverified sqlite rows: {other:?}"),
        }
    };
    let all = read(None, None);
    assert_eq!(all, ["1000", "2000", "3000", "4000", "5000"]);
    let left = read(Some(1_000), Some(3_000));
    let middle = read(Some(3_000), Some(5_000));
    let right = read(Some(5_000), None);
    assert_eq!(left, ["1000", "2000"]);
    assert_eq!(middle, ["3000", "4000"]);
    assert_eq!(right, ["5000"]);
    let mut joined = left.clone();
    joined.extend(middle.clone());
    joined.extend(right.clone());
    assert_eq!(joined, all);
    let mut empty = KlineQuery::new("DUP01", Some("SHFE"), "day");
    empty.start = Some(3_000);
    empty.end = Some(3_000);
    assert!(matches!(
        fixture.provider.get_klines(&fixture.session, &empty),
        QueryResult::NoData { .. }
    ));

    let dto_left = crate::Core::market_query_klines_range(
        "DUP01".into(), "SHFE".into(), "day".into(),
        "1000".into(), "3000".into(), String::new(), String::new(), String::new(),
    );
    let dto_right = crate::Core::market_query_klines_range(
        "DUP01".into(), "SHFE".into(), "day".into(),
        "3000".into(), "5000".into(), String::new(), String::new(), String::new(),
    );
    assert_eq!(dto_left.result, "Unverified");
    assert_eq!(times(&payload(&dto_left), "bars", "time_unix_seconds"), ["1000", "2000"]);
    assert_eq!(times(&payload(&dto_right), "bars", "time_unix_seconds"), ["3000", "4000"]);

    let mut page = KlineQuery::new("DUP01", Some("SHFE"), "day");
    page.limit = Some(2);
    let mut paged = Vec::new();
    for offset in [0, 2, 4] {
        page.offset = offset;
        if let QueryResult::Unverified { value, .. } = fixture.provider.get_klines(&fixture.session, &page) {
            paged.extend(times(&value, "bars", "time_unix_seconds"));
        }
    }
    assert_eq!(paged, all);
}

#[test]
fn nsh_reads_j2701_history_through_historical_provider() {
    let _fixture = Fixture::new("nsh");
    let day = crate::Core::market_query_klines("J2701".into(), "DCE".into(), "日线".into());
    let day_path = PathBuf::from(crate::local_values::path_data_dce_day_00058201_dat());
    if std::path::Path::new(&day_path).is_file() {
        assert_eq!(day.result, "Data");
        assert_eq!(day.source, "LocalFile");
        assert_eq!(day.provider, PROVIDER_ID);
        assert_eq!(payload(&day)["bars"].as_array().unwrap().len(), 600);
        assert_eq!(payload(&day)["isolation"]["period"], "day");
    }
    let min5 = crate::Core::market_query_klines("J2701".into(), "DCE".into(), "5分钟".into());
    let min5_path = PathBuf::from(crate::local_values::path_data_dce_min5_00058201_dat());
    if std::path::Path::new(&min5_path).is_file() {
        assert_eq!(min5.result, "Data");
        assert_eq!(min5.source, "LocalFile");
        assert_eq!(payload(&min5)["bars"].as_array().unwrap().len(), 6000);
        assert_eq!(payload(&min5)["period"], "min5");
    }
    for date in ["2026-12-17", "2026-12-18", "2026-12-21", "2026-12-22"] {
        let dto = crate::Core::market_query_historical_timeshare("J2701".into(), "DCE".into(), date.into());
        assert_eq!(dto.result, "Data");
        assert_eq!(dto.source, "LocalHistoricalMemoryCache");
        let value = payload(&dto);
        assert_eq!(value["trading_date"], date);
        let points = value["points"].as_array().unwrap();
        assert_eq!(points.len(), 347);
        assert!(points.iter().all(|point| point["direction_flag"].as_str().unwrap().starts_with("Raw(")));
    }
    let status = crate::Core::market_query_historical_status();
    assert_eq!(status.provider, PROVIDER_ID);
    assert_eq!(payload(&status)["state"], "Ready");
    let facade = crate::Core::market_query_status();
    assert_eq!(payload(&facade)["historical_provider"]["provider_id"], PROVIDER_ID);
    assert_eq!(payload(&facade)["subscription_requests"], 0);
}

#[test]
fn nsh_reports_no_data_unverified_and_tick_history() {
    let _fixture = Fixture::new("nsh-states");
    let missing = crate::Core::market_query_historical_timeshare("RB2701".into(), "SHFE".into(), "2026-12-22".into());
    assert_eq!(missing.result, "NoData");
    let missing_kline = crate::Core::market_query_klines("RB2701".into(), "SHFE".into(), "min1".into());
    assert_eq!(missing_kline.result, "NoData");

    storage::insert_bar("RB2701", "day", &bar(1_717_657_200, 3500.0)).unwrap();
    let sqlite = crate::Core::market_query_klines("RB2701".into(), "SHFE".into(), "day".into());
    assert_eq!(sqlite.result, "Unverified");
    assert_eq!(sqlite.source, "Unverified");
    assert!(sqlite.location.contains("SQLite"));

    let empty_ticks = crate::Core::market_query_historical_ticks(
        "RB2701".into(), "SHFE".into(), String::new(), String::new(), String::new(), String::new(), String::new(),
    );
    assert_eq!(empty_ticks.result, "NoData");
    storage::insert_tick(&storage::StoredTick {
        symbol: "RB2701".into(),
        time_unix_ms: 1_000,
        price: 3500.0,
        volume: 1.0,
        side: None,
    })
    .unwrap();
    let ticks = crate::Core::market_query_historical_ticks(
        "RB2701".into(), "SHFE".into(), String::new(), String::new(), String::new(), String::new(), String::new(),
    );
    assert_eq!(ticks.result, "Unverified");
    assert_eq!(payload(&ticks)["ticks"].as_array().unwrap().len(), 1);
}

#[cfg(quantfalcon_local_data)]
#[test]
fn nsh_query_cancellation_and_provider_close() {
    let _fixture = Fixture::new("nsh-cancel");
    crate::Core::market_query_cancel("cancel-kline".into());
    let cancelled = crate::Core::market_query_klines_range(
        "J2701".into(), "DCE".into(), "day".into(),
        String::new(), String::new(), String::new(), String::new(), "cancel-kline".into(),
    );
    assert_eq!(cancelled.result, "Error");
    assert_eq!(cancelled.error_code, "Cancelled");

    crate::Core::market_query_cancel("cancel-timeshare".into());
    let cancelled_timeshare = crate::Core::market_query_historical_timeshare_request(
        "J2701".into(), "DCE".into(), "2026-12-22".into(), "cancel-timeshare".into(),
    );
    assert_eq!(cancelled_timeshare.error_code, "Cancelled");

    let closed = crate::Core::market_historical_provider_disconnect();
    assert_eq!(payload(&closed)["state"], "Closed");
    assert!(payload(&closed)["generation"].is_null());
    for dto in [
        crate::Core::market_query_klines("J2701".into(), "DCE".into(), "day".into()),
        crate::Core::market_query_historical_timeshare("J2701".into(), "DCE".into(), "2026-12-22".into()),
        crate::Core::market_query_historical_ticks(
            "J2701".into(), "DCE".into(), String::new(), String::new(), String::new(), String::new(), String::new(),
        ),
    ] {
        assert_eq!(dto.result, "Error");
        assert_eq!(dto.error_code, "NotConnected");
    }
    let reopened = crate::Core::market_historical_provider_connect();
    assert_eq!(payload(&reopened)["state"], "Ready");
    let again = crate::Core::market_query_historical_timeshare("J2701".into(), "DCE".into(), "2026-12-22".into());
    assert_eq!(again.result, "Data");
    assert_eq!(again.source, "LocalHistoricalMemoryCache");
}

#[test]
fn repeated_nsh_history_queries_do_not_subscribe() {
    let _fixture = Fixture::new("nsh-subscriptions");
    for _ in 0..3 {
        let _ = crate::Core::market_query_klines("J2701".into(), "DCE".into(), "day".into());
        let _ = crate::Core::market_query_historical_timeshare("J2701".into(), "DCE".into(), "2026-12-22".into());
        let _ = crate::Core::market_query_historical_status();
        let _ = crate::Core::market_query_quote("J2701".into(), "DCE".into(), String::new(), "Realtime".into());
    }
    assert_eq!(super::super::subscription_requests(), 0);
    assert!(crate::Core::quantfalcon_market_status().subscriptions.is_empty());
    let indicators = crate::Core::market_query_kline_indicators("J2701".into(), "DCE".into(), "day".into());
    let indicators_path = PathBuf::from(crate::local_values::path_data_dce_day_00058201_dat());
    if std::path::Path::new(&indicators_path).is_file() {
        assert_eq!(indicators.len(), 600);
    }
}

#[cfg(quantfalcon_local_data)]
#[test]
fn closed_provider_cannot_read_old_session_data() {
    let fixture = Fixture::new("closed");
    let old = fixture.session.clone();
    let query = timeshare("J2701", "DCE", "2026-12-22", HistoricalSelection::Default);
    assert!(matches!(
        fixture.provider.get_historical_timeshare(&old, &query),
        QueryResult::Data { .. }
    ));
    fixture.provider.disconnect();
    assert_eq!(
        error_code(&fixture.provider.get_historical_timeshare(&old, &query)),
        Some(QueryErrorCode::NotConnected)
    );
    assert_eq!(
        error_code(&fixture.provider.get_klines(&old, &KlineQuery::new("J2701", Some("DCE"), "day"))),
        Some(QueryErrorCode::NotConnected)
    );
    let ticks = TickQuery {
        symbol: "RB2701".into(),
        exchange: Some("SHFE".into()),
        start_ms: None,
        end_ms: None,
        offset: 0,
        limit: None,
        selection: HistoricalSelection::Default,
    };
    assert_eq!(
        error_code(&fixture.provider.get_historical_ticks(&old, &ticks)),
        Some(QueryErrorCode::NotConnected)
    );

    let reopened = fixture.provider.connect().unwrap();
    assert_eq!(
        error_code(&fixture.provider.get_historical_timeshare(&old, &query)),
        Some(QueryErrorCode::InactiveGeneration)
    );
    assert!(matches!(
        fixture.provider.get_historical_timeshare(&reopened, &query),
        QueryResult::Data { .. }
    ));

    let foreign = register_provider("other-provider", Authorization::Live, true).unwrap();
    assert_eq!(
        error_code(&fixture.provider.get_historical_timeshare(&foreign, &query)),
        Some(QueryErrorCode::ProviderMismatch)
    );
}
