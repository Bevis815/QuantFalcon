// SPDX-License-Identifier: GPL-3.0-only
use super::model::*;
use rusqlite::{Connection, OptionalExtension, params};
use serde_json::{Value, json};
use std::path::Path;

const SCHEMA: &str = r#"
CREATE TABLE IF NOT EXISTS hl_migrations (version INTEGER PRIMARY KEY, applied_at_ms INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS hl_instruments (
 exchange TEXT NOT NULL, dex TEXT NOT NULL DEFAULT '', symbol TEXT NOT NULL,
 asset_index INTEGER NOT NULL, sz_decimals INTEGER NOT NULL, max_leverage INTEGER,
 is_delisted INTEGER, margin_mode TEXT, margin_table_id INTEGER, raw_json TEXT,
 updated_at_ms INTEGER NOT NULL, UNIQUE(exchange,dex,symbol));
CREATE TABLE IF NOT EXISTS hl_asset_contexts (
 exchange TEXT NOT NULL, dex TEXT NOT NULL DEFAULT '', symbol TEXT NOT NULL,
 mark_px TEXT, mid_px TEXT, oracle_px TEXT, prev_day_px TEXT, day_base_vlm TEXT,
 day_ntl_vlm TEXT, open_interest TEXT, funding TEXT, premium TEXT,
 exchange_time_ms INTEGER, received_at_ms INTEGER NOT NULL, source TEXT NOT NULL, raw_json TEXT,
 UNIQUE(exchange,dex,symbol));
CREATE TABLE IF NOT EXISTS hl_klines (
 exchange TEXT NOT NULL, dex TEXT NOT NULL DEFAULT '', symbol TEXT NOT NULL, interval TEXT NOT NULL,
 open_time_ms INTEGER NOT NULL, close_time_ms INTEGER NOT NULL,
 open TEXT NOT NULL, high TEXT NOT NULL, low TEXT NOT NULL, close TEXT NOT NULL,
 volume TEXT NOT NULL, trade_count INTEGER NOT NULL, is_closed INTEGER NOT NULL,
 updated_at_ms INTEGER NOT NULL, raw_json TEXT,
 UNIQUE(exchange,dex,symbol,interval,open_time_ms));
CREATE TABLE IF NOT EXISTS hl_trades (
 exchange TEXT NOT NULL, dex TEXT NOT NULL DEFAULT '', symbol TEXT NOT NULL,
 time_ms INTEGER NOT NULL, tid INTEGER NOT NULL, side TEXT NOT NULL, price TEXT NOT NULL,
 size TEXT NOT NULL, hash TEXT, notional TEXT, raw_json TEXT,
 UNIQUE(exchange,dex,symbol,time_ms,tid));
CREATE TABLE IF NOT EXISTS hl_oi_snapshots (
 exchange TEXT NOT NULL, dex TEXT NOT NULL DEFAULT '', symbol TEXT NOT NULL,
 time_ms INTEGER NOT NULL, open_interest TEXT NOT NULL, mark_px TEXT, avg_px TEXT,
 UNIQUE(exchange,dex,symbol,time_ms));
CREATE TABLE IF NOT EXISTS hl_orderbook_snapshots (
 exchange TEXT NOT NULL, dex TEXT NOT NULL DEFAULT '', symbol TEXT NOT NULL,
 time_ms INTEGER NOT NULL, data_json TEXT NOT NULL,
 UNIQUE(exchange,dex,symbol,time_ms));
CREATE TABLE IF NOT EXISTS hl_orderbook_events (
 exchange TEXT NOT NULL, dex TEXT NOT NULL DEFAULT '', symbol TEXT NOT NULL,
 time_ms INTEGER NOT NULL, event_seq INTEGER NOT NULL, data_json TEXT NOT NULL,
 UNIQUE(exchange,dex,symbol,time_ms,event_seq));
CREATE TABLE IF NOT EXISTS hl_funding_history (
 exchange TEXT NOT NULL, dex TEXT NOT NULL DEFAULT '', symbol TEXT NOT NULL,
 time_ms INTEGER NOT NULL, funding_rate TEXT NOT NULL, premium TEXT, raw_json TEXT,
 UNIQUE(exchange,dex,symbol,time_ms));
CREATE TABLE IF NOT EXISTS hl_watchlist (
 exchange TEXT NOT NULL, dex TEXT NOT NULL DEFAULT '', symbol TEXT NOT NULL,
 added_at_ms INTEGER NOT NULL, UNIQUE(exchange,dex,symbol));
CREATE TABLE IF NOT EXISTS hl_price_alerts (
 id INTEGER PRIMARY KEY AUTOINCREMENT, exchange TEXT NOT NULL, dex TEXT NOT NULL DEFAULT '',
 symbol TEXT NOT NULL, basis TEXT NOT NULL, compare TEXT NOT NULL, trigger_price TEXT NOT NULL,
 status TEXT NOT NULL, triggered_price TEXT, triggered_at_ms INTEGER, created_at_ms INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS hl_browse_history (
 exchange TEXT NOT NULL, dex TEXT NOT NULL DEFAULT '', symbol TEXT NOT NULL,
 viewed_at_ms INTEGER NOT NULL, UNIQUE(exchange,dex,symbol));
CREATE TABLE IF NOT EXISTS hl_settings (key TEXT PRIMARY KEY, value TEXT NOT NULL);
CREATE INDEX IF NOT EXISTS hl_trades_time ON hl_trades(time_ms);
CREATE INDEX IF NOT EXISTS hl_oi_time ON hl_oi_snapshots(time_ms);
"#;

#[derive(Clone, Debug)]
pub enum Write {
    Instrument(Instrument),
    Context(MarketKey, Context),
    Candle(Candle),
    Trade(Trade),
    Oi {
        key: MarketKey,
        time: i64,
        oi: String,
        mark: Option<String>,
        average: Option<String>,
    },
    Book {
        key: MarketKey,
        time: i64,
        data: Value,
    },
    BookEvent {
        key: MarketKey,
        time: i64,
        seq: i64,
        data: Value,
    },
    Funding(Value),
    Dex(super::hip3::Hip3Dex),
    SpotTokens(Vec<super::spot::SpotToken>),
    Categories(Vec<(String, Option<String>)>),
}

pub struct Db {
    pub conn: Connection,
    pub keys: std::cell::RefCell<std::collections::HashMap<String, MarketKey>>,
}

fn s(d: Option<rust_decimal::Decimal>) -> Option<String> {
    d.map(|x| x.to_string())
}

impl Db {
    pub fn open(path: &Path) -> Res<Self> {
        if let Some(p) = path.parent() {
            std::fs::create_dir_all(p).map_err(err)?;
        }
        Self::init(Connection::open(path).map_err(err)?)
    }
    pub fn init(mut conn: Connection) -> Res<Self> {
        conn.busy_timeout(std::time::Duration::from_secs(5))
            .map_err(err)?;
        let tx = conn.transaction().map_err(err)?;
        tx.execute_batch(SCHEMA).map_err(err)?;
        tx.execute_batch(super::market_storage::SCHEMA).map_err(err)?;
        // Databases created before version 3 lack the average price; old samples keep it empty.
        let has_average = tx
            .prepare("SELECT 1 FROM pragma_table_info('hl_oi_snapshots') WHERE name='avg_px'")
            .and_then(|mut q| q.exists([]))
            .map_err(err)?;
        if !has_average {
            tx.execute("ALTER TABLE hl_oi_snapshots ADD COLUMN avg_px TEXT", [])
                .map_err(err)?;
        }
        tx.execute(
            "INSERT OR IGNORE INTO hl_migrations(version,applied_at_ms) VALUES(3,?1)",
            [now()],
        )
        .map_err(err)?;
        tx.execute(
            "INSERT OR IGNORE INTO hl_migrations(version,applied_at_ms) VALUES(2,?1)",
            [now()],
        )
        .map_err(err)?;
        tx.execute(
            "INSERT OR IGNORE INTO hl_migrations(version,applied_at_ms) VALUES(1,?1)",
            [now()],
        )
        .map_err(err)?;
        tx.commit().map_err(err)?;
        let db = Self {
            conn,
            keys: std::cell::RefCell::new(std::collections::HashMap::new()),
        };
        db.load_keys()?;
        Ok(db)
    }

    pub fn write(&mut self, batch: &[Write]) -> Res<()> {
        if batch.is_empty() {
            return Ok(());
        }
        let tx = self.conn.transaction().map_err(err)?;
        for w in batch {
            match w {
                Write::Instrument(i) => {
                    tx.prepare_cached("INSERT INTO hl_instruments(exchange,dex,symbol,asset_index,sz_decimals,max_leverage,is_delisted,margin_mode,margin_table_id,raw_json,updated_at_ms) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11)
                    ON CONFLICT(exchange,dex,symbol) DO UPDATE SET asset_index=excluded.asset_index,sz_decimals=excluded.sz_decimals,max_leverage=excluded.max_leverage,is_delisted=excluded.is_delisted,margin_mode=excluded.margin_mode,margin_table_id=excluded.margin_table_id,raw_json=excluded.raw_json,updated_at_ms=excluded.updated_at_ms")
                    .and_then(|mut q| q.execute(params![i.key.exchange,i.key.storage_dex(),i.key.symbol,i.asset_index,i.sz_decimals,i.max_leverage,i.is_delisted,i.margin_mode,i.margin_table_id,i.raw.to_string(),i.updated])).map_err(err)?;
                }
                Write::Context(k, c) => {
                    tx.prepare_cached("INSERT INTO hl_asset_contexts(exchange,dex,symbol,mark_px,mid_px,oracle_px,prev_day_px,day_base_vlm,day_ntl_vlm,open_interest,funding,premium,exchange_time_ms,received_at_ms,source,raw_json)
                    VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16)
                    ON CONFLICT(exchange,dex,symbol) DO UPDATE SET mark_px=excluded.mark_px,mid_px=excluded.mid_px,oracle_px=excluded.oracle_px,prev_day_px=excluded.prev_day_px,day_base_vlm=excluded.day_base_vlm,day_ntl_vlm=excluded.day_ntl_vlm,open_interest=excluded.open_interest,funding=excluded.funding,premium=excluded.premium,exchange_time_ms=excluded.exchange_time_ms,received_at_ms=excluded.received_at_ms,source=excluded.source,raw_json=excluded.raw_json")
                    .and_then(|mut q| {
                        let raw = |f: &str| c.raw[f].as_str().map(str::to_owned);
                        q.execute(params![k.exchange,k.storage_dex(),k.symbol,raw("markPx"),raw("midPx"),raw("oraclePx"),raw("prevDayPx"),raw("dayBaseVlm"),raw("dayNtlVlm"),raw("openInterest"),raw("funding"),raw("premium"),c.exchange_time,c.received,c.source,c.raw.to_string()])
                    }).map_err(err)?;
                }
                Write::Candle(c) => {
                    tx.prepare_cached("INSERT INTO hl_klines(exchange,dex,symbol,interval,open_time_ms,close_time_ms,open,high,low,close,volume,trade_count,is_closed,updated_at_ms,raw_json)
                    VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15)
                    ON CONFLICT(exchange,dex,symbol,interval,open_time_ms) DO UPDATE SET close_time_ms=excluded.close_time_ms,open=excluded.open,high=excluded.high,low=excluded.low,close=excluded.close,volume=excluded.volume,trade_count=excluded.trade_count,is_closed=MAX(hl_klines.is_closed,excluded.is_closed),updated_at_ms=excluded.updated_at_ms,raw_json=excluded.raw_json
                    WHERE excluded.trade_count >= hl_klines.trade_count")
                    .and_then(|mut q| q.execute(params![c.key.exchange,c.key.storage_dex(),c.key.symbol,c.interval,c.open_time,c.close_time,c.open.to_string(),c.high.to_string(),c.low.to_string(),c.close.to_string(),c.volume.to_string(),c.count as i64,c.closed,now(),c.raw.to_string()])).map_err(err)?;
                }
                Write::Trade(t) => {
                    tx.prepare_cached("INSERT OR IGNORE INTO hl_trades(exchange,dex,symbol,time_ms,tid,side,price,size,hash,notional,raw_json) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11)")
                    .and_then(|mut q| q.execute(params![t.key.exchange,t.key.storage_dex(),t.key.symbol,t.time,t.tid as i64,t.side,t.price.to_string(),t.size.to_string(),t.hash,s(t.price.checked_mul(t.size)),t.raw.to_string()])).map_err(err)?;
                }
                Write::Oi {
                    key,
                    time,
                    oi,
                    mark,
                    average,
                } => {
                    tx.prepare_cached("INSERT OR IGNORE INTO hl_oi_snapshots(exchange,dex,symbol,time_ms,open_interest,mark_px,avg_px) VALUES(?1,?2,?3,?4,?5,?6,?7)")
                    .and_then(|mut q| q.execute(params![key.exchange,key.storage_dex(),key.symbol,time,oi,mark,average])).map_err(err)?;
                }
                Write::Book { key, time, data } => {
                    tx.prepare_cached("INSERT OR REPLACE INTO hl_orderbook_snapshots(exchange,dex,symbol,time_ms,data_json) VALUES(?1,?2,?3,?4,?5)")
                    .and_then(|mut q| q.execute(params![key.exchange,key.storage_dex(),key.symbol,time,data.to_string()])).map_err(err)?;
                }
                Write::BookEvent {
                    key,
                    time,
                    seq,
                    data,
                } => {
                    tx.prepare_cached("INSERT OR IGNORE INTO hl_orderbook_events(exchange,dex,symbol,time_ms,event_seq,data_json) VALUES(?1,?2,?3,?4,?5,?6)")
                    .and_then(|mut q| q.execute(params![key.exchange,key.storage_dex(),key.symbol,time,seq,data.to_string()])).map_err(err)?;
                }
                Write::Funding(f) => {
                    tx.prepare_cached("INSERT OR REPLACE INTO hl_funding_history(exchange,dex,symbol,time_ms,funding_rate,premium,raw_json) VALUES('hyperliquid',?6,?1,?2,?3,?4,?5)")
                    .and_then(|mut q| q.execute(params![text_or_empty(f,"coin"),f["time"].as_i64(),f["fundingRate"].as_str(),f["premium"].as_str(),f.to_string(),MarketKey::infer(text_or_empty(f,"coin")).storage_dex()])).map_err(err)?;
                }
                Write::Dex(_) | Write::SpotTokens(_) | Write::Categories(_) => {}
            }
            super::market_storage::write(&tx, w)?;
        }
        tx.commit().map_err(err)?;
        self.register_keys(batch);
        Ok(())
    }

    fn rows<F>(&self, sql: &str, p: impl rusqlite::Params, mut f: F) -> Res<Vec<Value>>
    where
        F: FnMut(&rusqlite::Row<'_>) -> rusqlite::Result<Value>,
    {
        let mut q = self.conn.prepare_cached(sql).map_err(err)?;
        let rows = q.query_map(p, |r| f(r)).map_err(err)?;
        rows.collect::<Result<Vec<_>, _>>().map_err(err)
    }

    pub fn setting(&self, key: &str) -> Res<Option<Value>> {
        let v: Option<String> = self
            .conn
            .query_row("SELECT value FROM hl_settings WHERE key=?1", [key], |r| {
                r.get(0)
            })
            .optional()
            .map_err(err)?;
        v.map(|x| serde_json::from_str(&x).map_err(err)).transpose()
    }
    pub fn set_setting(&self, key: &str, value: &Value) -> Res<()> {
        self.conn
            .execute(
                "INSERT INTO hl_settings(key,value) VALUES(?1,?2) ON CONFLICT(key) DO UPDATE SET value=excluded.value",
                params![key, value.to_string()],
            )
            .map_err(err)?;
        Ok(())
    }

    pub fn instruments(&self) -> Res<Vec<Value>> {
        self.rows(
            "SELECT raw_json FROM hl_instruments WHERE exchange='hyperliquid' AND dex='' ORDER BY asset_index",
            [],
            |r| r.get::<_, String>(0).map(parse),
        )
    }
    pub fn contexts(&self) -> Res<Vec<(String, Context)>> {
        let rows = self.rows(
            "SELECT symbol,raw_json,received_at_ms FROM hl_asset_contexts WHERE exchange='hyperliquid' AND dex=''",
            [],
            |r| Ok(json!({"symbol":r.get::<_,String>(0)?,"raw":parse(r.get(1)?),"received":r.get::<_,i64>(2)?})),
        )?;
        rows.into_iter()
            .map(|r| {
                Ok((
                    text(&r, "symbol")?.to_string(),
                    Context::parse(&r["raw"], int(&r, "received")?, "sqlite", true)?,
                ))
            })
            .collect()
    }
    pub fn candles(&self, coin: &str, interval: &str, before: i64, limit: usize) -> Res<Series> {
        let rows = self.rows(
            "SELECT open,high,low,close,volume,open_time_ms,close_time_ms,trade_count,is_closed,raw_json FROM hl_klines WHERE exchange='hyperliquid' AND dex=?5 AND symbol=?1 AND interval=?2 AND open_time_ms<?3 ORDER BY open_time_ms DESC LIMIT ?4",
            params![coin, interval, before, limit as i64, self.storage_dex(coin)],
            |r| {
                Ok(json!({"s":coin,"i":interval,"o":r.get::<_,String>(0)?,"h":r.get::<_,String>(1)?,"l":r.get::<_,String>(2)?,"c":r.get::<_,String>(3)?,"v":r.get::<_,String>(4)?,"t":r.get::<_,i64>(5)?,"T":r.get::<_,i64>(6)?,"n":r.get::<_,i64>(7)?,"closed":r.get::<_,bool>(8)?,"raw":r.get::<_,Option<String>>(9)?}))
            },
        )?;
        let mut out = Series::new();
        let t = now();
        for r in rows {
            let mut c = Candle::parse(&r, t)?;
            c.key = self.key(coin);
            c.closed |= r["closed"].as_bool().unwrap_or(false);
            if let Some(raw) = r["raw"].as_str() {
                c.raw = parse(raw.to_string());
            }
            out.insert(c.open_time, c);
        }
        Ok(out)
    }
    pub fn trades(&self, coin: &str, limit: usize) -> Res<Vec<Trade>> {
        let rows = self.rows(
            "SELECT time_ms,tid,side,price,size,hash,raw_json FROM hl_trades WHERE exchange='hyperliquid' AND dex=?3 AND symbol=?1 ORDER BY time_ms DESC,rowid DESC LIMIT ?2",
            params![coin, limit as i64, self.storage_dex(coin)],
            |r| {
                let raw: Option<String> = r.get(6)?;
                let mut v = raw.map(parse).unwrap_or(Value::Null);
                if !v.is_object() {
                    v = json!({"coin":coin,"time":r.get::<_,i64>(0)?,"tid":r.get::<_,i64>(1)?,"side":r.get::<_,String>(2)?,"px":r.get::<_,String>(3)?,"sz":r.get::<_,String>(4)?,"hash":r.get::<_,Option<String>>(5)?.unwrap_or_default()});
                }
                Ok(v)
            },
        )?;
        rows.iter()
            .map(|r| {
                let mut trade = Trade::parse(r)?;
                trade.key = self.key(coin);
                Ok(trade)
            })
            .collect()
    }
    pub fn oi(&self, coin: &str, from: i64, limit: usize) -> Res<Vec<Value>> {
        let mut rows = self.rows(
            "SELECT time_ms,open_interest,mark_px FROM hl_oi_snapshots WHERE exchange='hyperliquid' AND dex=?4 AND symbol=?1 AND time_ms>=?2 ORDER BY time_ms DESC LIMIT ?3",
            params![coin, from, limit as i64, self.storage_dex(coin)],
            |r| Ok(json!({"time":r.get::<_,i64>(0)?,"openInterest":r.get::<_,String>(1)?,"markPx":r.get::<_,Option<String>>(2)?})),
        )?;
        rows.reverse();
        Ok(rows)
    }
    /// Last sample of each bucket in time order. SQLite takes the other columns from the MAX row.
    pub fn oi_series(&self, coin: &str, from: i64, bucket: i64) -> Res<Vec<Value>> {
        self.rows(
            "SELECT MAX(time_ms),open_interest,mark_px,avg_px FROM hl_oi_snapshots WHERE exchange='hyperliquid' AND dex=?4 AND symbol=?1 AND time_ms>=?2 GROUP BY time_ms/?3 ORDER BY 1",
            params![coin, from, bucket.max(1), self.storage_dex(coin)],
            oi_row,
        )
    }
    /// First and last sample times.
    pub fn oi_extent(&self, coin: &str) -> Res<(Option<i64>, Option<i64>)> {
        let edge = |order: &str| {
            self.conn
                .prepare_cached(&format!("SELECT time_ms FROM hl_oi_snapshots WHERE exchange='hyperliquid' AND dex=?2 AND symbol=?1 ORDER BY time_ms {order} LIMIT 1"))
                .and_then(|mut q| q.query_row(params![coin, self.storage_dex(coin)], |r| r.get(0)).optional())
                .map_err(err)
        };
        Ok((edge("ASC")?, edge("DESC")?))
    }
    /// Sample closest to a time, if one exists within the tolerance.
    pub fn oi_near(&self, coin: &str, target: i64, tolerance: i64) -> Res<Option<Value>> {
        self.conn
            .prepare_cached("SELECT time_ms,open_interest,mark_px,avg_px FROM hl_oi_snapshots WHERE exchange='hyperliquid' AND dex=?4 AND symbol=?1 AND time_ms BETWEEN ?2-?3 AND ?2+?3 ORDER BY ABS(time_ms-?2) LIMIT 1")
            .and_then(|mut q| q.query_row(params![coin, target, tolerance, self.storage_dex(coin)], oi_row).optional())
            .map_err(err)
    }
    pub fn oi_bounds(&self, coin: &str, day: i64) -> Res<(Option<Value>, Option<Value>)> {
        let read = |r: &rusqlite::Row<'_>| {
            Ok(json!({"time":r.get::<_,i64>(0)?,"openInterest":r.get::<_,String>(1)?}))
        };
        let first = self.conn.prepare_cached("SELECT time_ms,open_interest FROM hl_oi_snapshots WHERE exchange='hyperliquid' AND dex=?4 AND symbol=?1 AND time_ms>=?2 AND time_ms<?3 ORDER BY time_ms ASC LIMIT 1")
            .and_then(|mut q| q.query_row(params![coin,day,day+DAY,self.storage_dex(coin)],read).optional()).map_err(err)?;
        let last = self.conn.prepare_cached("SELECT time_ms,open_interest FROM hl_oi_snapshots WHERE exchange='hyperliquid' AND dex=?2 AND symbol=?1 ORDER BY time_ms DESC LIMIT 1")
            .and_then(|mut q| q.query_row(params![coin,self.storage_dex(coin)],read).optional()).map_err(err)?;
        Ok((first, last))
    }
    pub fn funding(&self, coin: &str, from: i64, to: i64) -> Res<Vec<Value>> {
        self.rows(
            "SELECT symbol,time_ms,funding_rate,premium FROM hl_funding_history WHERE exchange='hyperliquid' AND dex=?4 AND symbol=?1 AND time_ms>=?2 AND time_ms<=?3 ORDER BY time_ms",
            params![coin, from, to, self.storage_dex(coin)],
            |r| Ok(json!({"coin":r.get::<_,String>(0)?,"time":r.get::<_,i64>(1)?,"fundingRate":r.get::<_,String>(2)?,"premium":r.get::<_,Option<String>>(3)?})),
        )
    }
    pub fn list(&self, table: &str) -> Res<Vec<String>> {
        let sql = match table {
            "hl_watchlist" => "SELECT symbol FROM hl_watchlist WHERE exchange='hyperliquid' ORDER BY added_at_ms,rowid",
            "hl_browse_history" => "SELECT symbol FROM hl_browse_history WHERE exchange='hyperliquid' ORDER BY viewed_at_ms DESC,rowid DESC LIMIT 50",
            _ => return Err("未知列表".into()),
        };
        Ok(self
            .rows(sql, [], |r| r.get::<_, String>(0).map(Value::String))?
            .into_iter()
            .filter_map(|v| v.as_str().map(str::to_owned))
            .collect())
    }
    pub fn set_watch(&self, coin: &str, enabled: bool) -> Res<()> {
        let dex = self.storage_dex(coin);
        if enabled {
            self.conn.execute(
                "INSERT OR IGNORE INTO hl_watchlist(exchange,dex,symbol,added_at_ms) VALUES('hyperliquid',?3,?1,?2)",
                params![coin, now(), dex],
            )
        } else {
            self.conn.execute(
                "DELETE FROM hl_watchlist WHERE exchange='hyperliquid' AND dex=?2 AND symbol=?1",
                params![coin, dex],
            )
        }
        .map_err(err)?;
        Ok(())
    }
    pub fn browse(&self, coin: &str) -> Res<()> {
        self.conn.execute(
            "INSERT INTO hl_browse_history(exchange,dex,symbol,viewed_at_ms) VALUES('hyperliquid',?3,?1,?2) ON CONFLICT(exchange,dex,symbol) DO UPDATE SET viewed_at_ms=excluded.viewed_at_ms",
            params![coin, now(), self.storage_dex(coin)],
        ).map_err(err)?;
        Ok(())
    }
    pub fn alerts(&self) -> Res<Vec<Value>> {
        self.rows(
            "SELECT id,symbol,basis,compare,trigger_price,status,triggered_price,triggered_at_ms FROM hl_price_alerts ORDER BY id",
            [],
            |r| Ok(json!({"id":r.get::<_,i64>(0)?,"symbol":r.get::<_,String>(1)?,"basis":r.get::<_,String>(2)?,"compare":r.get::<_,String>(3)?,"price":r.get::<_,String>(4)?,"status":r.get::<_,String>(5)?,"triggeredPrice":r.get::<_,Option<String>>(6)?,"triggeredAt":r.get::<_,Option<i64>>(7)?})),
        )
    }
    pub fn add_alert(&self, coin: &str, basis: &str, compare: &str, price: &str) -> Res<()> {
        let p = dec(price)?;
        if p <= rust_decimal::Decimal::ZERO
            || !matches!(basis, "mark" | "last")
            || !matches!(compare, ">=" | "<=")
        {
            return Err("预警条件无效".into());
        }
        self.conn.execute(
            "INSERT INTO hl_price_alerts(exchange,dex,symbol,basis,compare,trigger_price,status,created_at_ms) VALUES('hyperliquid',?6,?1,?2,?3,?4,'active',?5)",
            params![coin,basis,compare,price,now(),self.storage_dex(coin)],
        ).map_err(err)?;
        Ok(())
    }
    pub fn delete_alert(&self, id: i64) -> Res<()> {
        self.conn
            .execute("DELETE FROM hl_price_alerts WHERE id=?1", [id])
            .map_err(err)?;
        Ok(())
    }
    pub fn trigger_alert(&self, id: i64, price: &str, t: i64) -> Res<()> {
        self.conn.execute(
            "UPDATE hl_price_alerts SET status='triggered',triggered_price=?2,triggered_at_ms=?3 WHERE id=?1 AND status='active'",
            params![id,price,t],
        ).map_err(err)?;
        Ok(())
    }
    pub fn prune(&self, t: i64, retention_days: i64) -> Res<()> {
        let cutoff = t - retention_days * DAY;
        // Open interest cannot be downloaded again, so old samples are thinned to one per hour
        // instead of deleted. Each run handles at most one day to keep the lock short.
        let hour = |time: i64| time.div_euclid(HOUR) * HOUR;
        let start = match self.setting("oiThinnedTo")?.and_then(|v| v.as_i64()) {
            Some(start) => start,
            None => self
                .conn
                .query_row("SELECT MIN(time_ms) FROM hl_oi_snapshots", [], |r| r.get::<_, Option<i64>>(0))
                .map_err(err)?
                .map_or(hour(cutoff), hour),
        };
        let end = hour(cutoff).min(start + DAY).max(start);
        self.conn
            .execute_batch(&format!(
                "BEGIN;
                 DELETE FROM hl_trades WHERE time_ms < {cutoff};
                 DELETE FROM hl_oi_snapshots WHERE time_ms >= {start} AND time_ms < {end} AND EXISTS (
                   SELECT 1 FROM hl_oi_snapshots AS later
                   WHERE later.exchange=hl_oi_snapshots.exchange AND later.dex=hl_oi_snapshots.dex
                     AND later.symbol=hl_oi_snapshots.symbol AND later.time_ms>hl_oi_snapshots.time_ms
                     AND later.time_ms<(hl_oi_snapshots.time_ms/{HOUR}+1)*{HOUR});
                 INSERT INTO hl_settings(key,value) VALUES('oiThinnedTo','{end}')
                   ON CONFLICT(key) DO UPDATE SET value=excluded.value;
                 DELETE FROM hl_orderbook_snapshots WHERE time_ms < {cutoff};
                 DELETE FROM hl_orderbook_events WHERE time_ms < {cutoff};
                 COMMIT;"
            ))
            .map_err(|e| {
                let _ = self.conn.execute_batch("ROLLBACK");
                e.to_string()
            })
    }
}

fn oi_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<Value> {
    Ok(json!({"time":r.get::<_,i64>(0)?,"openInterest":r.get::<_,String>(1)?,
    "markPx":r.get::<_,Option<String>>(2)?,"avgPx":r.get::<_,Option<String>>(3)?}))
}

fn parse(s: String) -> Value {
    serde_json::from_str(&s).unwrap_or(Value::Null)
}
fn text_or_empty<'a>(v: &'a Value, k: &str) -> &'a str {
    v[k].as_str().unwrap_or("")
}
