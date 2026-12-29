// SPDX-License-Identifier: GPL-3.0-only
//! Local SQLite store. Watchlist rows persist here. Tick and bar tables exist
//! for a future authorized feed; this module never invents prices.

use crate::error::CoreError;
use rusqlite::{params, Connection};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

const DB_NAME: &str = crate::local_values::VALUE_APP_SQLITE;

struct Store {
    path: Option<PathBuf>,
    conn: Option<Connection>,
    memory_watchlist: Vec<String>,
    memory_layout: Option<String>,
}

static STORE: Mutex<Store> = Mutex::new(Store {
    path: None,
    conn: None,
    memory_watchlist: Vec::new(),
    memory_layout: None,
});

#[cfg(test)]
static TEST_DIR: Mutex<Option<PathBuf>> = Mutex::new(None);

#[cfg(test)]
static TEST_LOCK: Mutex<()> = Mutex::new(());

#[cfg(test)]
pub fn test_guard() -> std::sync::MutexGuard<'static, ()> {
    TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner())
}

static BOUND_DIR: Mutex<Option<PathBuf>> = Mutex::new(None);

fn lock() -> std::sync::MutexGuard<'static, Store> {
    STORE.lock().unwrap_or_else(|e| e.into_inner())
}

/// Remembers the app data directory before a blocking SQLite task starts.
pub fn bind_runtime_dir(dir: Option<PathBuf>) {
    *BOUND_DIR.lock().unwrap_or_else(|e| e.into_inner()) = dir;
}

pub fn runtime_dir() -> Option<PathBuf> {
    configured_dir()
}

fn configured_dir() -> Option<PathBuf> {
    #[cfg(test)]
    {
        if let Some(dir) = TEST_DIR.lock().unwrap_or_else(|e| e.into_inner()).clone() {
            return Some(dir);
        }
    }
    if let Some(dir) = BOUND_DIR.lock().unwrap_or_else(|e| e.into_inner()).clone() {
        return Some(dir);
    }
    nsh_core::data_dir()
}

pub(crate) fn db_path(dir: &Path) -> PathBuf {
    dir.join(DB_NAME)
}

fn open_db(path: &Path) -> Result<Connection, CoreError> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|err| CoreError::storage(err.to_string()))?;
    }
    let conn = Connection::open(path).map_err(|err| CoreError::storage(err.to_string()))?;
    conn.execute_batch(
        "
        PRAGMA foreign_keys = ON;
        CREATE TABLE IF NOT EXISTS watchlist (
            symbol TEXT PRIMARY KEY,
            sort_order INTEGER NOT NULL,
            added_unix INTEGER NOT NULL
        );
        CREATE TABLE IF NOT EXISTS ticks (
            symbol TEXT NOT NULL,
            time_unix_ms INTEGER NOT NULL,
            price REAL NOT NULL,
            volume REAL NOT NULL,
            side TEXT,
            PRIMARY KEY (symbol, time_unix_ms, price, volume)
        );
        CREATE TABLE IF NOT EXISTS ui_state (
            key TEXT PRIMARY KEY,
            value TEXT NOT NULL
        );
        CREATE TABLE IF NOT EXISTS bars (
            symbol TEXT NOT NULL,
            period TEXT NOT NULL,
            time_unix INTEGER NOT NULL,
            open REAL NOT NULL,
            high REAL NOT NULL,
            low REAL NOT NULL,
            close REAL NOT NULL,
            volume REAL NOT NULL,
            open_interest REAL,
            PRIMARY KEY (symbol, period, time_unix)
        );
        CREATE TABLE IF NOT EXISTS drawings (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            symbol TEXT NOT NULL,
            kind TEXT NOT NULL,
            price REAL NOT NULL,
            price2 REAL NOT NULL,
            time_unix INTEGER NOT NULL,
            time_unix2 INTEGER NOT NULL
        );
        CREATE TABLE IF NOT EXISTS local_conditions (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            symbol TEXT NOT NULL,
            side TEXT NOT NULL,
            compare TEXT NOT NULL,
            trigger_price REAL NOT NULL,
            quantity INTEGER NOT NULL,
            status TEXT NOT NULL
        );
        CREATE TABLE IF NOT EXISTS price_warnings (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            symbol TEXT NOT NULL,
            compare TEXT NOT NULL,
            trigger_price REAL NOT NULL,
            status TEXT NOT NULL,
            triggered_price REAL
        );
        ",
    )
    .map_err(|err| CoreError::storage(err.to_string()))?;
    migrate_drawings(&conn)?;
    Ok(conn)
}

fn migrate_drawings(conn: &Connection) -> Result<(), CoreError> {
    let columns = |conn: &Connection| -> Result<Vec<String>, CoreError> {
        let mut stmt = conn
            .prepare("PRAGMA table_info(drawings)")
            .map_err(|err| CoreError::storage(err.to_string()))?;
        let rows = stmt
            .query_map([], |row| row.get::<_, String>(1))
            .map_err(|err| CoreError::storage(err.to_string()))?;
        let mut names = Vec::new();
        for row in rows {
            names.push(row.map_err(|err| CoreError::storage(err.to_string()))?);
        }
        Ok(names)
    };
    let names = columns(conn)?;
    let add = |conn: &Connection, sql: &str| -> Result<(), CoreError> {
        conn.execute(sql, [])
            .map_err(|err| CoreError::storage(err.to_string()))?;
        Ok(())
    };
    if !names.iter().any(|name| name == "price3") {
        add(conn, "ALTER TABLE drawings ADD COLUMN price3 REAL NOT NULL DEFAULT 0")?;
    }
    if !names.iter().any(|name| name == "time_unix3") {
        add(
            conn,
            "ALTER TABLE drawings ADD COLUMN time_unix3 INTEGER NOT NULL DEFAULT 0",
        )?;
    }
    if !names.iter().any(|name| name == "text") {
        add(
            conn,
            "ALTER TABLE drawings ADD COLUMN text TEXT NOT NULL DEFAULT ''",
        )?;
    }
    if !names.iter().any(|name| name == "color") {
        add(
            conn,
            "ALTER TABLE drawings ADD COLUMN color TEXT NOT NULL DEFAULT ''",
        )?;
    }
    Ok(())
}

fn ensure_open(store: &mut Store) -> Result<(), CoreError> {
    let Some(dir) = configured_dir() else {
        store.path = None;
        store.conn = None;
        return Ok(());
    };
    let path = db_path(&dir);
    if store.path.as_ref() == Some(&path) && store.conn.is_some() {
        return Ok(());
    }
    let conn = open_db(&path)?;
    migrate_bars(&conn)?;
    store.conn = Some(conn);
    store.path = Some(path);
    Ok(())
}

fn migrate_bars(conn: &Connection) -> Result<(), CoreError> {
    let mut stmt = conn
        .prepare("PRAGMA table_info(bars)")
        .map_err(|err| CoreError::storage(err.to_string()))?;
    let names = stmt
        .query_map([], |row| row.get::<_, String>(1))
        .map_err(|err| CoreError::storage(err.to_string()))?;
    let mut has_interest = false;
    for name in names {
        if name.map_err(|err| CoreError::storage(err.to_string()))? == "open_interest" {
            has_interest = true;
        }
    }
    if !has_interest {
        conn.execute("ALTER TABLE bars ADD COLUMN open_interest REAL", [])
            .map_err(|err| CoreError::storage(err.to_string()))?;
    }
    Ok(())
}

/// Human-readable storage state for the shell. Does not open the database.
pub fn storage_status() -> &'static str {
    if configured_dir().is_some() {
        "sqlite"
    } else {
        "memory; sqlite waits for the app data directory"
    }
}

pub fn load_watchlist() -> Result<Vec<String>, CoreError> {
    let mut store = lock();
    ensure_open(&mut store)?;
    let symbols = {
        let Some(conn) = store.conn.as_ref() else {
            return Ok(store.memory_watchlist.clone());
        };
        let mut stmt = conn
            .prepare("SELECT symbol FROM watchlist ORDER BY sort_order ASC, symbol ASC")
            .map_err(|err| CoreError::storage(err.to_string()))?;
        let rows = stmt
            .query_map([], |row| row.get::<_, String>(0))
            .map_err(|err| CoreError::storage(err.to_string()))?;
        let mut symbols = Vec::new();
        for row in rows {
            symbols.push(row.map_err(|err| CoreError::storage(err.to_string()))?);
        }
        symbols
    };
    store.memory_watchlist = symbols.clone();
    Ok(symbols)
}

pub fn save_watchlist(symbols: &[String]) -> Result<(), CoreError> {
    let mut store = lock();
    ensure_open(&mut store)?;
    store.memory_watchlist = symbols.to_vec();
    let Some(conn) = store.conn.as_mut() else {
        return Ok(());
    };
    let tx = conn
        .transaction()
        .map_err(|err| CoreError::storage(err.to_string()))?;
    tx.execute("DELETE FROM watchlist", [])
        .map_err(|err| CoreError::storage(err.to_string()))?;
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    for (index, symbol) in symbols.iter().enumerate() {
        tx.execute(
            "INSERT INTO watchlist (symbol, sort_order, added_unix) VALUES (?1, ?2, ?3)",
            params![symbol, index as i64, now],
        )
        .map_err(|err| CoreError::storage(err.to_string()))?;
    }
    tx.commit()
        .map_err(|err| CoreError::storage(err.to_string()))?;
    Ok(())
}

/// Values kept for the session when no database is open.
static MEMORY_UI_STATE: Mutex<std::collections::BTreeMap<String, String>> =
    Mutex::new(std::collections::BTreeMap::new());

/// One saved interface value, or empty when none has been stored.
pub fn load_ui_state(key: &str) -> Result<String, CoreError> {
    let mut store = lock();
    ensure_open(&mut store)?;
    let Some(conn) = store.conn.as_ref() else {
        let memory = MEMORY_UI_STATE.lock().unwrap_or_else(|e| e.into_inner());
        return Ok(memory.get(key).cloned().unwrap_or_default());
    };
    match conn.query_row(
        "SELECT value FROM ui_state WHERE key = ?1",
        params![key],
        |row| row.get::<_, String>(0),
    ) {
        Ok(value) => Ok(value),
        Err(rusqlite::Error::QueryReturnedNoRows) => Ok(String::new()),
        Err(err) => Err(CoreError::storage(err.to_string())),
    }
}

pub fn save_ui_state(key: &str, value: &str) -> Result<(), CoreError> {
    let mut store = lock();
    ensure_open(&mut store)?;
    let Some(conn) = store.conn.as_ref() else {
        MEMORY_UI_STATE
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(key.to_string(), value.to_string());
        return Ok(());
    };
    conn.execute(
        "INSERT OR REPLACE INTO ui_state (key, value) VALUES (?1, ?2)",
        params![key, value],
    )
    .map_err(|err| CoreError::storage(err.to_string()))?;
    Ok(())
}

const LAYOUT_KEY: &str = "dock_layout";

/// Saved dock layout JSON, or empty when none has been stored.
pub fn load_dock_layout() -> Result<String, CoreError> {
    let mut store = lock();
    ensure_open(&mut store)?;
    let value = {
        let Some(conn) = store.conn.as_ref() else {
            return Ok(store.memory_layout.clone().unwrap_or_default());
        };
        let mut stmt = conn
            .prepare("SELECT value FROM ui_state WHERE key = ?1")
            .map_err(|err| CoreError::storage(err.to_string()))?;
        let mut rows = stmt
            .query(params![LAYOUT_KEY])
            .map_err(|err| CoreError::storage(err.to_string()))?;
        match rows
            .next()
            .map_err(|err| CoreError::storage(err.to_string()))?
        {
            Some(row) => row
                .get::<_, String>(0)
                .map_err(|err| CoreError::storage(err.to_string()))?,
            None => String::new(),
        }
    };
    store.memory_layout = if value.is_empty() {
        None
    } else {
        Some(value.clone())
    };
    Ok(value)
}

/// Persists a dock layout that already passed panel validation.
pub fn save_dock_layout(json: &str) -> Result<(), CoreError> {
    let mut store = lock();
    ensure_open(&mut store)?;
    store.memory_layout = Some(json.to_string());
    let Some(conn) = store.conn.as_ref() else {
        return Ok(());
    };
    conn.execute(
        "INSERT OR REPLACE INTO ui_state (key, value) VALUES (?1, ?2)",
        params![LAYOUT_KEY, json],
    )
    .map_err(|err| CoreError::storage(err.to_string()))?;
    Ok(())
}

/// Drops the saved dock layout so the shell can restore its default.
pub fn clear_dock_layout() -> Result<(), CoreError> {
    let mut store = lock();
    ensure_open(&mut store)?;
    store.memory_layout = None;
    let Some(conn) = store.conn.as_ref() else {
        return Ok(());
    };
    conn.execute("DELETE FROM ui_state WHERE key = ?1", params![LAYOUT_KEY])
        .map_err(|err| CoreError::storage(err.to_string()))?;
    Ok(())
}

/// Inserts a drawing when SQLite is open. `Ok(None)` means the caller should keep it in memory.
pub fn insert_drawing(drawing: &crate::drawings::Drawing) -> Result<Option<i64>, CoreError> {
    let mut store = lock();
    ensure_open(&mut store)?;
    let Some(conn) = store.conn.as_ref() else {
        return Ok(None);
    };
    conn.execute(
        "INSERT INTO drawings (symbol, kind, price, price2, price3, time_unix, time_unix2, time_unix3, text, color)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
        params![
            drawing.symbol,
            drawing.kind,
            drawing.price,
            drawing.price2,
            drawing.price3,
            drawing.time_unix,
            drawing.time_unix2,
            drawing.time_unix3,
            drawing.text,
            drawing.color
        ],
    )
    .map_err(|err| CoreError::storage(err.to_string()))?;
    Ok(Some(conn.last_insert_rowid()))
}

/// Tables a settings backup may contain.
const BACKUP_TABLES: [&str; 3] = ["watchlist", "drawings", "price_warnings"];
/// Tables that only cache data the market server can send again.
const CACHE_TABLES: [&str; 2] = ["bars", "ticks"];

fn allowed<'a>(table: &str, names: &[&'a str]) -> Result<&'a str, CoreError> {
    names
        .iter()
        .find(|name| **name == table)
        .copied()
        .ok_or_else(|| CoreError::invalid("storage", "不支持的数据表"))
}

fn table_columns(conn: &Connection, table: &str) -> Result<Vec<String>, CoreError> {
    let failed = |err: rusqlite::Error| CoreError::storage(err.to_string());
    let mut stmt = conn.prepare(&format!("PRAGMA table_info({table})")).map_err(failed)?;
    let rows = stmt.query_map([], |row| row.get::<_, String>(1)).map_err(failed)?;
    rows.collect::<Result<_, _>>().map_err(failed)
}

/// Every row of one backup table as JSON objects.
pub fn dump_table(table: &str) -> Result<Vec<serde_json::Value>, CoreError> {
    use rusqlite::types::ValueRef;
    use serde_json::Value;
    let table = allowed(table, &BACKUP_TABLES)?;
    let failed = |err: rusqlite::Error| CoreError::storage(err.to_string());
    let mut store = lock();
    ensure_open(&mut store)?;
    let Some(conn) = store.conn.as_ref() else {
        return Ok(Vec::new());
    };
    let columns = table_columns(conn, table)?;
    let mut stmt = conn.prepare(&format!("SELECT {} FROM {table}", columns.join(", "))).map_err(failed)?;
    let rows = stmt
        .query_map([], |row| {
            let mut object = serde_json::Map::new();
            for (index, column) in columns.iter().enumerate() {
                let value = match row.get_ref(index)? {
                    ValueRef::Integer(value) => Value::from(value),
                    ValueRef::Real(value) => Value::from(value),
                    ValueRef::Text(value) => Value::from(String::from_utf8_lossy(value).into_owned()),
                    ValueRef::Null | ValueRef::Blob(_) => Value::Null,
                };
                object.insert(column.clone(), value);
            }
            Ok(Value::Object(object))
        })
        .map_err(failed)?;
    rows.collect::<Result<_, _>>().map_err(failed)
}

/// Replaces the named backup tables in one transaction. A bad row leaves all of them unchanged.
pub fn restore_tables(tables: &[(String, Vec<serde_json::Value>)]) -> Result<(), CoreError> {
    use rusqlite::types::Value as Sql;
    use serde_json::Value;
    if tables.is_empty() {
        return Ok(());
    }
    let failed = |err: rusqlite::Error| CoreError::storage(err.to_string());
    let mut store = lock();
    ensure_open(&mut store)?;
    let Some(conn) = store.conn.as_mut() else {
        return Err(CoreError::storage("本地数据库未打开"));
    };
    let tx = conn.transaction().map_err(failed)?;
    for (table, rows) in tables {
        let table = allowed(table, &BACKUP_TABLES)?;
        let known = table_columns(&tx, table)?;
        tx.execute(&format!("DELETE FROM {table}"), []).map_err(failed)?;
        for row in rows {
            let object = row
                .as_object()
                .ok_or_else(|| CoreError::invalid("storage", "备份数据格式不正确"))?;
            let columns: Vec<&String> = known.iter().filter(|name| object.contains_key(*name)).collect();
            let values: Vec<Sql> = columns
                .iter()
                .map(|name| match &object[*name] {
                    Value::Number(value) => match value.as_i64() {
                        Some(value) => Sql::Integer(value),
                        None => Sql::Real(value.as_f64().unwrap_or_default()),
                    },
                    Value::String(value) => Sql::Text(value.clone()),
                    Value::Bool(value) => Sql::Integer(i64::from(*value)),
                    _ => Sql::Null,
                })
                .collect();
            if columns.is_empty() {
                return Err(CoreError::invalid("storage", "备份数据格式不正确"));
            }
            let names = columns.iter().map(|name| name.as_str()).collect::<Vec<_>>().join(", ");
            let marks = vec!["?"; columns.len()].join(", ");
            tx.execute(
                &format!("INSERT INTO {table} ({names}) VALUES ({marks})"),
                rusqlite::params_from_iter(values),
            )
            .map_err(failed)?;
        }
    }
    tx.commit().map_err(failed)
}

/// Deletes one cache table and gives its space back. Returns the number of rows removed.
pub fn clean_cache(table: &str) -> Result<u32, CoreError> {
    let table = allowed(table, &CACHE_TABLES)?;
    let failed = |err: rusqlite::Error| CoreError::storage(err.to_string());
    let mut store = lock();
    ensure_open(&mut store)?;
    let Some(conn) = store.conn.as_ref() else {
        return Ok(0);
    };
    let removed = conn.execute(&format!("DELETE FROM {table}"), []).map_err(failed)?;
    conn.execute_batch("VACUUM").map_err(failed)?;
    Ok(u32::try_from(removed).unwrap_or(u32::MAX))
}

/// Drawings of every contract. `Ok(None)` means SQLite is not open.
pub fn load_all_drawings() -> Result<Option<Vec<crate::drawings::Drawing>>, CoreError> {
    let failed = |err: rusqlite::Error| CoreError::storage(err.to_string());
    let mut store = lock();
    ensure_open(&mut store)?;
    let Some(conn) = store.conn.as_ref() else {
        return Ok(None);
    };
    let mut stmt = conn
        .prepare(
            "SELECT id, symbol, kind, price, price2, price3, time_unix, time_unix2, time_unix3, text, color
             FROM drawings ORDER BY symbol ASC, id ASC",
        )
        .map_err(failed)?;
    let rows = stmt.query_map([], drawing_row).map_err(failed)?;
    rows.collect::<Result<Vec<_>, _>>().map(Some).map_err(failed)
}

fn drawing_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<crate::drawings::Drawing> {
    Ok(crate::drawings::Drawing {
        id: row.get(0)?,
        symbol: row.get(1)?,
        kind: row.get(2)?,
        price: row.get(3)?,
        price2: row.get(4)?,
        price3: row.get(5)?,
        time_unix: row.get(6)?,
        time_unix2: row.get(7)?,
        time_unix3: row.get(8)?,
        text: row.get(9)?,
        color: row.get(10)?,
    })
}

/// Loads drawings for one symbol. `Ok(None)` means SQLite is not open.
pub fn load_drawings(symbol: &str) -> Result<Option<Vec<crate::drawings::Drawing>>, CoreError> {
    let mut store = lock();
    ensure_open(&mut store)?;
    let Some(conn) = store.conn.as_ref() else {
        return Ok(None);
    };
    let mut stmt = conn
        .prepare(
            "SELECT id, symbol, kind, price, price2, price3, time_unix, time_unix2, time_unix3, text, color
             FROM drawings WHERE symbol = ?1 ORDER BY id ASC",
        )
        .map_err(|err| CoreError::storage(err.to_string()))?;
    let rows = stmt
        .query_map(params![symbol], drawing_row)
        .map_err(|err| CoreError::storage(err.to_string()))?;
    let mut drawings = Vec::new();
    for row in rows {
        drawings.push(row.map_err(|err| CoreError::storage(err.to_string()))?);
    }
    Ok(Some(drawings))
}

pub fn update_drawing_props(
    symbol: &str,
    id: i64,
    color: &str,
    text: &str,
) -> Result<Option<()>, CoreError> {
    let mut store = lock();
    ensure_open(&mut store)?;
    let Some(conn) = store.conn.as_ref() else {
        return Ok(None);
    };
    if color.is_empty() && text.is_empty() {
        return Ok(Some(()));
    }
    if !color.is_empty() && !text.is_empty() {
        conn.execute(
            "UPDATE drawings SET color = ?1, text = ?2 WHERE symbol = ?3 AND id = ?4",
            params![color, text, symbol, id],
        )
        .map_err(|err| CoreError::storage(err.to_string()))?;
    } else if !color.is_empty() {
        conn.execute(
            "UPDATE drawings SET color = ?1 WHERE symbol = ?2 AND id = ?3",
            params![color, symbol, id],
        )
        .map_err(|err| CoreError::storage(err.to_string()))?;
    } else {
        conn.execute(
            "UPDATE drawings SET text = ?1 WHERE symbol = ?2 AND id = ?3",
            params![text, symbol, id],
        )
        .map_err(|err| CoreError::storage(err.to_string()))?;
    }
    Ok(Some(()))
}

pub fn update_drawing_anchors(
    symbol: &str,
    id: i64,
    time_unix: Option<i64>,
    price: Option<f64>,
    time_unix2: Option<i64>,
    price2: Option<f64>,
    time_unix3: Option<i64>,
    price3: Option<f64>,
) -> Result<Option<()>, CoreError> {
    let mut store = lock();
    ensure_open(&mut store)?;
    let Some(conn) = store.conn.as_ref() else {
        return Ok(None);
    };
    let mut stmt = conn
        .prepare(
            "SELECT price, price2, price3, time_unix, time_unix2, time_unix3
             FROM drawings WHERE symbol = ?1 AND id = ?2",
        )
        .map_err(|err| CoreError::storage(err.to_string()))?;
    let mut rows = stmt
        .query(params![symbol, id])
        .map_err(|err| CoreError::storage(err.to_string()))?;
    let Some(row) = rows.next().map_err(|err| CoreError::storage(err.to_string()))? else {
        return Ok(Some(()));
    };
    let price = price.unwrap_or(row.get(0).map_err(|err| CoreError::storage(err.to_string()))?);
    let price2 = price2.unwrap_or(row.get(1).map_err(|err| CoreError::storage(err.to_string()))?);
    let price3 = price3.unwrap_or(row.get(2).map_err(|err| CoreError::storage(err.to_string()))?);
    let time_unix =
        time_unix.unwrap_or(row.get(3).map_err(|err| CoreError::storage(err.to_string()))?);
    let time_unix2 =
        time_unix2.unwrap_or(row.get(4).map_err(|err| CoreError::storage(err.to_string()))?);
    let time_unix3 =
        time_unix3.unwrap_or(row.get(5).map_err(|err| CoreError::storage(err.to_string()))?);
    drop(rows);
    drop(stmt);
    conn.execute(
        "UPDATE drawings SET price = ?1, price2 = ?2, price3 = ?3,
         time_unix = ?4, time_unix2 = ?5, time_unix3 = ?6
         WHERE symbol = ?7 AND id = ?8",
        params![
            price, price2, price3, time_unix, time_unix2, time_unix3, symbol, id
        ],
    )
    .map_err(|err| CoreError::storage(err.to_string()))?;
    Ok(Some(()))
}

pub fn delete_drawing(symbol: &str, id: i64) -> Result<Option<()>, CoreError> {
    let mut store = lock();
    ensure_open(&mut store)?;
    let Some(conn) = store.conn.as_ref() else {
        return Ok(None);
    };
    conn.execute(
        "DELETE FROM drawings WHERE symbol = ?1 AND id = ?2",
        params![symbol, id],
    )
    .map_err(|err| CoreError::storage(err.to_string()))?;
    Ok(Some(()))
}

pub fn clear_drawings(symbol: &str) -> Result<Option<()>, CoreError> {
    let mut store = lock();
    ensure_open(&mut store)?;
    let Some(conn) = store.conn.as_ref() else {
        return Ok(None);
    };
    conn.execute("DELETE FROM drawings WHERE symbol = ?1", params![symbol])
        .map_err(|err| CoreError::storage(err.to_string()))?;
    Ok(Some(()))
}

pub fn insert_local_condition(
    row: &crate::local_condition::LocalCondition,
) -> Result<Option<i64>, CoreError> {
    let mut store = lock();
    ensure_open(&mut store)?;
    let Some(conn) = store.conn.as_ref() else {
        return Ok(None);
    };
    conn.execute(
        "INSERT INTO local_conditions (symbol, side, compare, trigger_price, quantity, status)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![
            row.symbol,
            row.side,
            row.compare,
            row.trigger_price,
            row.quantity as i64,
            row.status
        ],
    )
    .map_err(|err| CoreError::storage(err.to_string()))?;
    Ok(Some(conn.last_insert_rowid()))
}

pub fn load_local_conditions() -> Result<Option<Vec<crate::local_condition::LocalCondition>>, CoreError>
{
    let mut store = lock();
    ensure_open(&mut store)?;
    let Some(conn) = store.conn.as_ref() else {
        return Ok(None);
    };
    let mut stmt = conn
        .prepare(
            "SELECT id, symbol, side, compare, trigger_price, quantity, status
             FROM local_conditions ORDER BY id ASC",
        )
        .map_err(|err| CoreError::storage(err.to_string()))?;
    let rows = stmt
        .query_map([], |row| {
            Ok(crate::local_condition::LocalCondition {
                id: row.get(0)?,
                symbol: row.get(1)?,
                side: row.get(2)?,
                compare: row.get(3)?,
                trigger_price: row.get(4)?,
                quantity: row.get::<_, i64>(5)? as u32,
                status: row.get(6)?,
            })
        })
        .map_err(|err| CoreError::storage(err.to_string()))?;
    let mut conditions = Vec::new();
    for row in rows {
        conditions.push(row.map_err(|err| CoreError::storage(err.to_string()))?);
    }
    Ok(Some(conditions))
}

pub fn delete_local_condition(id: i64) -> Result<Option<()>, CoreError> {
    let mut store = lock();
    ensure_open(&mut store)?;
    let Some(conn) = store.conn.as_ref() else {
        return Ok(None);
    };
    conn.execute("DELETE FROM local_conditions WHERE id = ?1", params![id])
        .map_err(|err| CoreError::storage(err.to_string()))?;
    Ok(Some(()))
}

pub fn insert_price_warning(
    row: &crate::price_warning::LocalPriceWarning,
) -> Result<Option<i64>, CoreError> {
    let mut store = lock();
    ensure_open(&mut store)?;
    let Some(conn) = store.conn.as_ref() else {
        return Ok(None);
    };
    conn.execute(
        "INSERT INTO price_warnings (symbol, compare, trigger_price, status, triggered_price)
         VALUES (?1, ?2, ?3, ?4, ?5)",
        params![
            row.symbol,
            row.compare,
            row.trigger_price,
            row.status,
            row.triggered_price
        ],
    )
    .map_err(|err| CoreError::storage(err.to_string()))?;
    Ok(Some(conn.last_insert_rowid()))
}

pub fn load_price_warnings(
) -> Result<Option<Vec<crate::price_warning::LocalPriceWarning>>, CoreError> {
    let mut store = lock();
    ensure_open(&mut store)?;
    let Some(conn) = store.conn.as_ref() else {
        return Ok(None);
    };
    let mut stmt = conn
        .prepare(
            "SELECT id, symbol, compare, trigger_price, status, triggered_price
             FROM price_warnings ORDER BY id ASC",
        )
        .map_err(|err| CoreError::storage(err.to_string()))?;
    let rows = stmt
        .query_map([], |row| {
            Ok(crate::price_warning::LocalPriceWarning {
                id: row.get(0)?,
                symbol: row.get(1)?,
                compare: row.get(2)?,
                trigger_price: row.get(3)?,
                status: row.get(4)?,
                triggered_price: row.get(5)?,
            })
        })
        .map_err(|err| CoreError::storage(err.to_string()))?;
    let mut warnings = Vec::new();
    for row in rows {
        warnings.push(row.map_err(|err| CoreError::storage(err.to_string()))?);
    }
    Ok(Some(warnings))
}

pub fn delete_price_warning(id: i64) -> Result<Option<()>, CoreError> {
    let mut store = lock();
    ensure_open(&mut store)?;
    let Some(conn) = store.conn.as_ref() else {
        return Ok(None);
    };
    conn.execute("DELETE FROM price_warnings WHERE id = ?1", params![id])
        .map_err(|err| CoreError::storage(err.to_string()))?;
    Ok(Some(()))
}

pub fn update_price_warning(
    id: i64,
    status: &str,
    triggered_price: Option<f64>,
) -> Result<Option<()>, CoreError> {
    let mut store = lock();
    ensure_open(&mut store)?;
    let Some(conn) = store.conn.as_ref() else {
        return Ok(None);
    };
    conn.execute(
        "UPDATE price_warnings SET status = ?1, triggered_price = ?2 WHERE id = ?3",
        params![status, triggered_price, id],
    )
    .map_err(|err| CoreError::storage(err.to_string()))?;
    Ok(Some(()))
}

#[derive(Debug, Clone, PartialEq)]
pub struct StoredTick {
    pub symbol: String,
    pub time_unix_ms: i64,
    pub price: f64,
    pub volume: f64,
    pub side: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct StoredBar {
    pub time_unix: i64,
    pub open: f64,
    pub high: f64,
    pub low: f64,
    pub close: f64,
    pub volume: f64,
    pub open_interest: Option<f64>,
}

/// Writes one tick that an authorized feed already produced. Tests may call this
/// with fixture rows; the UI has no path that invents ticks.
pub fn insert_tick(tick: &StoredTick) -> Result<(), CoreError> {
    let mut store = lock();
    ensure_open(&mut store)?;
    let Some(conn) = store.conn.as_ref() else {
        return Err(CoreError::storage(
            "tick cache needs the app data directory",
        ));
    };
    conn.execute(
        "INSERT OR REPLACE INTO ticks (symbol, time_unix_ms, price, volume, side)
         VALUES (?1, ?2, ?3, ?4, ?5)",
        params![
            tick.symbol,
            tick.time_unix_ms,
            tick.price,
            tick.volume,
            tick.side
        ],
    )
    .map_err(|err| CoreError::storage(err.to_string()))?;
    Ok(())
}

pub fn load_ticks(symbol: &str) -> Result<Vec<StoredTick>, CoreError> {
    let mut store = lock();
    ensure_open(&mut store)?;
    let Some(conn) = store.conn.as_ref() else {
        return Ok(Vec::new());
    };
    let mut stmt = conn
        .prepare(
            "SELECT symbol, time_unix_ms, price, volume, side
             FROM ticks WHERE symbol = ?1 ORDER BY time_unix_ms ASC",
        )
        .map_err(|err| CoreError::storage(err.to_string()))?;
    let rows = stmt
        .query_map(params![symbol], |row| {
            Ok(StoredTick {
                symbol: row.get(0)?,
                time_unix_ms: row.get(1)?,
                price: row.get(2)?,
                volume: row.get(3)?,
                side: row.get(4)?,
            })
        })
        .map_err(|err| CoreError::storage(err.to_string()))?;
    let mut ticks = Vec::new();
    for row in rows {
        ticks.push(row.map_err(|err| CoreError::storage(err.to_string()))?);
    }
    Ok(ticks)
}

pub fn insert_bar(symbol: &str, period: &str, bar: &StoredBar) -> Result<(), CoreError> {
    insert_bars(symbol, period, std::slice::from_ref(bar))
}

pub fn insert_bars(symbol: &str, period: &str, bars: &[StoredBar]) -> Result<(), CoreError> {
    let mut store = lock();
    ensure_open(&mut store)?;
    let Some(conn) = store.conn.as_mut() else {
        return Err(CoreError::storage(
            "bar cache needs the app data directory",
        ));
    };
    let tx = conn
        .transaction()
        .map_err(|err| CoreError::storage(err.to_string()))?;
    {
        let mut stmt = tx
            .prepare(
                "INSERT OR REPLACE INTO bars
                 (symbol, period, time_unix, open, high, low, close, volume, open_interest)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            )
            .map_err(|err| CoreError::storage(err.to_string()))?;
        for bar in bars {
            stmt.execute(params![
                symbol,
                period,
                bar.time_unix,
                bar.open,
                bar.high,
                bar.low,
                bar.close,
                bar.volume,
                bar.open_interest
            ])
            .map_err(|err| CoreError::storage(err.to_string()))?;
        }
    }
    tx.commit()
        .map_err(|err| CoreError::storage(err.to_string()))?;
    Ok(())
}

pub fn load_bars(symbol: &str, period: &str) -> Result<Vec<StoredBar>, CoreError> {
    let mut store = lock();
    ensure_open(&mut store)?;
    let Some(conn) = store.conn.as_ref() else {
        return Ok(Vec::new());
    };
    let mut stmt = conn
        .prepare(
            "SELECT time_unix, open, high, low, close, volume, open_interest
             FROM bars WHERE symbol = ?1 AND period = ?2 ORDER BY time_unix ASC",
        )
        .map_err(|err| CoreError::storage(err.to_string()))?;
    let rows = stmt
        .query_map(params![symbol, period], |row| {
            Ok(StoredBar {
                time_unix: row.get(0)?,
                open: row.get(1)?,
                high: row.get(2)?,
                low: row.get(3)?,
                close: row.get(4)?,
                volume: row.get(5)?,
                open_interest: row.get(6)?,
            })
        })
        .map_err(|err| CoreError::storage(err.to_string()))?;
    let mut bars = Vec::new();
    for row in rows {
        bars.push(row.map_err(|err| CoreError::storage(err.to_string()))?);
    }
    Ok(bars)
}

#[cfg(test)]
pub fn use_dir_for_tests(dir: PathBuf) {
    let mut store = lock();
    store.conn = None;
    store.path = None;
    store.memory_watchlist.clear();
    store.memory_layout = None;
    *TEST_DIR.lock().unwrap_or_else(|e| e.into_inner()) = Some(dir);
}

#[cfg(test)]
pub fn reset_for_tests() {
    let mut store = lock();
    store.conn = None;
    store.path = None;
    store.memory_watchlist.clear();
    store.memory_layout = None;
    *TEST_DIR.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "quantfalcon-{name}-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn watchlist_survives_reopen() {
        let _guard = test_guard();
        let dir = temp_dir("watch");
        use_dir_for_tests(dir.clone());
        save_watchlist(&["RB2505".into(), "AU2506".into()]).unwrap();
        reset_for_tests();
        use_dir_for_tests(dir.clone());
        let loaded = load_watchlist().unwrap();
        assert_eq!(loaded, vec!["RB2505".to_string(), "AU2506".to_string()]);
        let _ = std::fs::remove_dir_all(dir);
        reset_for_tests();
    }

    #[test]
    fn ui_state_survives_reopen() {
        let _guard = test_guard();
        let dir = temp_dir("ui-state");
        use_dir_for_tests(dir.clone());
        assert_eq!(load_ui_state("heights").unwrap(), "");
        save_ui_state("heights", "[168,188]").unwrap();
        save_ui_state("heights", "[168,116]").unwrap();
        reset_for_tests();
        use_dir_for_tests(dir.clone());
        assert_eq!(load_ui_state("heights").unwrap(), "[168,116]");
        let _ = std::fs::remove_dir_all(dir);
        reset_for_tests();
    }

    #[test]
    fn empty_tick_and_bar_tables_stay_empty() {
        let _guard = test_guard();
        let dir = temp_dir("empty");
        use_dir_for_tests(dir.clone());
        assert!(load_ticks("RB2505").unwrap().is_empty());
        assert!(load_bars("RB2505", "day").unwrap().is_empty());
        let _ = std::fs::remove_dir_all(dir);
        reset_for_tests();
    }
}
