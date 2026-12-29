// SPDX-License-Identifier: GPL-3.0-only

use crate::error::CoreError;
use crate::storage;
use serde_json::{Map, Value};
use std::sync::Mutex;

const BACKUP_FORMAT: &str = crate::local_values::VALUE_APP_SETTINGS;

/// Settings written by the interface share this prefix in `ui_state`.
fn setting_key(key: &str) -> Result<String, CoreError> {
    let key = key.trim();
    if key.is_empty() || !key.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
        return Err(CoreError::invalid("settings", "设置名称无效"));
    }
    Ok(format!("set:{key}"))
}

pub fn load(key: &str) -> Result<String, CoreError> {
    storage::load_ui_state(&setting_key(key)?)
}

pub fn save(key: &str, value: &str) -> Result<(), CoreError> {
    storage::save_ui_state(&setting_key(key)?, value)
}

/// Backup text holding the named settings and tables.
pub fn export(settings: &[String], tables: &[String]) -> Result<String, CoreError> {
    let mut ui = Map::new();
    for key in settings {
        let value = load(key)?;
        if !value.is_empty() {
            ui.insert(key.clone(), Value::String(value));
        }
    }
    let mut data = Map::new();
    for table in tables {
        data.insert(table.clone(), Value::Array(storage::dump_table(table)?));
    }
    let mut root = Map::new();
    root.insert("format".into(), BACKUP_FORMAT.into());
    root.insert("version".into(), 1.into());
    root.insert("settings".into(), Value::Object(ui));
    root.insert("tables".into(), Value::Object(data));
    serde_json::to_string_pretty(&Value::Object(root)).map_err(|err| CoreError::storage(err.to_string()))
}

/// Restores the named parts that the backup contains. Returns what was restored.
pub fn import(text: &str, settings: &[String], tables: &[String]) -> Result<Vec<String>, CoreError> {
    let root: Value = serde_json::from_str(text.trim_start_matches('\u{feff}'))
        .map_err(|_| CoreError::invalid("settings", "备份文件不是有效的 JSON"))?;
    if root.get("format").and_then(Value::as_str) != Some(BACKUP_FORMAT) {
        return Err(CoreError::invalid("settings", "这不是本程序导出的个性化设置"));
    }
    let mut restored = Vec::new();
    let mut chosen = Vec::new();
    for table in tables {
        if let Some(rows) = root["tables"].get(table).and_then(Value::as_array) {
            chosen.push((table.clone(), rows.clone()));
        }
    }
    storage::restore_tables(&chosen)?;
    restored.extend(chosen.into_iter().map(|(table, _)| table));
    for key in settings {
        if let Some(value) = root["settings"].get(key).and_then(Value::as_str) {
            save(key, value)?;
            restored.push(key.clone());
        }
    }
    Ok(restored)
}

/// Busy share of all processors since the previous call. `None` on the first call.
pub fn cpu_percent() -> Option<f64> {
    static LAST: Mutex<Option<(u64, u64)>> = Mutex::new(None);
    let now = system_times()?;
    let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
    let previous = last.replace(now)?;
    busy_percent(previous, now)
}

/// `(idle, total)` counters; `total` already includes idle time.
fn busy_percent(before: (u64, u64), after: (u64, u64)) -> Option<f64> {
    let idle = after.0.checked_sub(before.0)?;
    let total = after.1.checked_sub(before.1)?;
    if total == 0 {
        return None;
    }
    Some((100.0 * (1.0 - idle as f64 / total as f64)).clamp(0.0, 100.0))
}

#[cfg(windows)]
fn system_times() -> Option<(u64, u64)> {
    use windows_sys::Win32::Foundation::FILETIME;
    use windows_sys::Win32::System::Threading::GetSystemTimes;
    let zero = FILETIME { dwLowDateTime: 0, dwHighDateTime: 0 };
    let (mut idle, mut kernel, mut user) = (zero, zero, zero);
    if unsafe { GetSystemTimes(&mut idle, &mut kernel, &mut user) } == 0 {
        return None;
    }
    let ticks = |t: FILETIME| (u64::from(t.dwHighDateTime) << 32) | u64::from(t.dwLowDateTime);
    Some((ticks(idle), ticks(kernel) + ticks(user)))
}

#[cfg(not(windows))]
fn system_times() -> Option<(u64, u64)> {
    None
}

const SOUNDS: &[(&str, &[u8])] = &[
    ("Blocked.wav", include_bytes!("../sound/Blocked.wav")),
    ("err.wav", include_bytes!("../sound/err.wav")),
    ("linkerr.wav", include_bytes!("../sound/linkerr.wav")),
    ("linktradeerr.wav", include_bytes!("../sound/linktradeerr.wav")),
    ("match.wav", include_bytes!("../sound/match.wav")),
    ("msg.wav", include_bytes!("../sound/msg.wav")),
    ("notify.wav", include_bytes!("../sound/notify.wav")),
    ("type.wav", include_bytes!("../sound/type.wav")),
    ("warn.wav", include_bytes!("../sound/warn.wav")),
    ("default.wav", include_bytes!("../sound/default.wav")),
];

/// Names of the packed sounds.
pub fn sounds() -> Vec<String> {
    SOUNDS.iter().map(|(name, _)| (*name).to_owned()).collect()
}

/// Plays one of [`sounds`] without waiting for it to end.
pub fn play_sound(name: &str) -> bool {
    let Some((_, wave)) = SOUNDS.iter().find(|(item, _)| *item == name) else {
        return false;
    };
    #[cfg(windows)]
    {
        use windows_sys::Win32::Media::Audio::{PlaySoundW, SND_ASYNC, SND_MEMORY, SND_NODEFAULT};
        // The bytes are part of the program, so they outlive the asynchronous playback.
        unsafe { PlaySoundW(wave.as_ptr().cast(), std::ptr::null_mut(), SND_MEMORY | SND_ASYNC | SND_NODEFAULT) != 0 }
    }
    #[cfg(not(windows))]
    {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("quantfalcon-settings-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn backup_restores_only_the_chosen_parts() {
        let _guard = storage::test_guard();
        let source = temp_dir("a");
        storage::use_dir_for_tests(source.clone());
        storage::save_watchlist(&["rb2705".into(), "IF2701".into()]).unwrap();
        save("options", "{\"grid\":true}").unwrap();
        save("radar", "[1]").unwrap();
        let text = export(
            &["options".into(), "radar".into()],
            &["watchlist".into(), "drawings".into()],
        )
        .unwrap();

        let target = temp_dir("b");
        storage::use_dir_for_tests(target.clone());
        save("radar", "kept").unwrap();
        let restored = import(&text, &["options".into()], &["watchlist".into()]).unwrap();
        assert_eq!(restored, ["watchlist", "options"]);
        assert_eq!(storage::load_watchlist().unwrap(), ["rb2705", "IF2701"]);
        assert_eq!(load("options").unwrap(), "{\"grid\":true}");
        assert_eq!(load("radar").unwrap(), "kept");
        assert!(import("{}", &[], &[]).is_err());
        assert!(export(&[], &["ui_state".into()]).is_err());
        storage::reset_for_tests();
        let _ = std::fs::remove_dir_all(source);
        let _ = std::fs::remove_dir_all(target);
    }

    #[test]
    fn setting_names_cannot_reach_other_keys() {
        assert!(setting_key("dock layout").is_err());
        assert!(setting_key("").is_err());
        assert_eq!(setting_key("quote_node").unwrap(), "set:quote_node");
    }

    #[test]
    fn busy_share_ignores_idle_time() {
        assert_eq!(busy_percent((0, 0), (25, 100)), Some(75.0));
        assert_eq!(busy_percent((5, 10), (5, 10)), None);
        assert_eq!(busy_percent((9, 10), (5, 20)), None);
    }

    #[test]
    fn only_listed_sounds_play() {
        assert!(!play_sound("..\\quantfalcon.ini"));
        assert!(!play_sound(""));
    }
}
