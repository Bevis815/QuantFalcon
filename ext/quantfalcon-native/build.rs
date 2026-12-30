// SPDX-License-Identifier: GPL-3.0-only
use std::{env, path::PathBuf};

fn main() {
    generate_local_values();
    let root = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").unwrap());
    let private = root.join("private");
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=private");
    println!("cargo:rustc-check-cfg=cfg(quantfalcon_private_login)");

    let files = ["request.rs", "news_login.rs", "tas_login.rs", "credentials.rs", "defaults.rs", "channel1.rs", "channel1_test1.rs", "credentials_test1.rs", "defaults_test1.rs", "news_login_test1.rs", "tas_login_test1.rs"];
    let present = files.iter().filter(|name| private.join(name).is_file()).count();
    if present == files.len() {
        for name in files {
            println!("cargo:rerun-if-changed={}", private.join(name).display());
        }
        println!("cargo:rustc-cfg=quantfalcon_private_login");
    } else if present != 0 {
        panic!("The local private login component is incomplete. Restore all private files.");
    }

    let data = root.join("../../private/historical_timeshare");
    println!("cargo:rerun-if-changed=../../private/historical_timeshare");
    println!("cargo:rustc-check-cfg=cfg(quantfalcon_local_data)");
    let data_files = ["j2701_local_cache_day10.bin", "j2701_local_cache_day7.bin", "j2701_local_cache_day8.bin", "j2701_local_cache_day9.bin", "j2701_local_day_metadata.bin", "j2701_local_reassembly_day7.bin"];
    let data_present = data_files.iter().all(|name| data.join(name).is_file());
    let mut generated = String::new();
    generated.push_str("macro_rules! local_fixture {\n");
    for name in data_files {
        let path = data.join(name);
        if data_present {
            println!("cargo:rerun-if-changed={}", path.display());
            generated.push_str(&format!(
                "    ({:?}) => {{ include_bytes!({:?}) as &[u8] }};\n",
                name,
                path.to_string_lossy()
            ));
        } else {
            generated.push_str(&format!("    ({:?}) => {{ &[] as &[u8] }};\n", name));
        }
    }
    generated.push_str("}\n");
    std::fs::write(
        PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("local_data.rs"),
        generated,
    ).unwrap();
    if data_present {
        println!("cargo:rustc-cfg=quantfalcon_local_data");
    }
}

fn generate_local_values() {
    let root = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").unwrap());
    let path = root.join("private/local_values.txt");
    println!("cargo:rerun-if-changed={}", path.display());
    let defaults: &[(&str, &str, bool)] = &[
        ("ENV_BILL_CONFIGURE", "QUANTFALCON_BILL_CONFIGURE", false),
        ("PATH_SYS_TRHTML_BILLANALYSIS_CONFIGURE_INI", "QuantFalcon\\sys\\TRHTML\\BillAnalysis\\configure.ini", false),
        ("ENV_CODETABLE_DIR", "QUANTFALCON_CODETABLE_DIR", false),
        ("PATH_MARKETDATA_CODETABLE", "QuantFalcon\\MarketData\\CodeTable", false),
        ("VALUE", "QuantFalcon指数", false),
        ("PATH_MARKETDATA_CODETABLE_5_DAT", "QuantFalcon\\MarketData\\CodeTable\\5.dat", false),
        ("PATH_MARKETDATA_CODETABLE_26_DAT", "QuantFalcon\\MarketData\\CodeTable\\26.dat", false),
        ("PATH_MARKETDATA_CODETABLE_29_DAT", "QuantFalcon\\MarketData\\CodeTable\\29.dat", false),
        ("VALUE_LOCAL_DATA_PROGRAM_EXE", "quantfalcon-data.exe", false),
        ("VALUE_LOCAL_DATA_PROGRAM_EXE_2", "未找到本地数据程序", false),
        ("ENV_DATA_DIR", "QUANTFALCON_DATA_DIR", false),
        ("PATH_DATA", "QuantFalcon\\Data", false),
        ("PATH_DATA_SHME_LASTDATE_JSON", "QuantFalcon\\Data\\SHME\\lastdate.json", false),
        ("VALUE_PLATFORM_FLAG", "IS_QUANTFALCON", false),
        ("VALUE_EMA_EXTENDED", "EMA_EXT", true),
        ("VALUE_REF_EXTENDED", "REF_EXT", true),
        ("VALUE_REF_EXTENDED_2", "REF_EXT 需要两个参数", false),
        ("VALUE_PLATFORM_FLAG_2", "IS_QUANTFALCON;", false),
        ("PATH_DATA_DCE_MIN5_00058201_DAT", "QuantFalcon\\Data\\DCE\\min5\\00058201.dat", false),
        ("PATH_DATA_DCE_DAY_00058201_DAT", "QuantFalcon\\Data\\DCE\\day\\00058201.dat", false),
        ("ENV_HOLIDAY_JSON", "QUANTFALCON_HOLIDAY_JSON", false),
        ("PATH_SYS_HOLIDAY_JSON", "QuantFalcon\\sys\\holiday.json", false),
        ("ENV_SYS_DIR", "QUANTFALCON_SYS_DIR", false),
        ("PATH_SYS", "QuantFalcon\\sys", false),
        ("LOCK_PREFIX", "quantfalcon-lock:", false),
        ("URL", "", false),
        ("VALUE_COMMODITY_CCI", "QuantFalcon_CCI中国商品指数", false),
        ("ENV_LIVE_AUTOSTART", "QUANTFALCON_LIVE_AUTOSTART", false),
        ("VALUE_APP_MARKETDATA_USERCREDENTIAL", "QuantFalcon/MarketData/UserCredential", false),
        ("ENV_NEWSCLASS", "QUANTFALCON_NEWSCLASS", false),
        ("PATH_NEWSCLASS_INI", "QuantFalcon\\newsclass.ini", false),
        ("PATH", "QuantFalcon", false),
        ("ENV_HOME", "QUANTFALCON_HOME", false),
        ("ENV_QUOTE_ADDR", "QUANTFALCON_QUOTE_ADDR", false),
        ("VALUE_SERVICE_INI", "quantfalcon.ini", false),
        ("VALUE_USER_ID_ISALL_1_PAGETYPE_FXS", "{\"id\":\"\",\"isall\":\"1\",\"pageType\":\"fxs\"}", false),
        ("VALUE_FOLDERS_MARKET", "Folders_QuantFalcon", false),
        ("VALUE_APP_SETTINGS", "quantfalcon-settings", false),
        ("VALUE_APP_SQLITE", "quantfalcon.sqlite", false),
        ("ENV_FSZS_JSON", "QUANTFALCON_FSZS_JSON", false),
        ("PATH_SYS_FSZS_JSON", "QuantFalcon\\sys\\fszs.json", false),
        ("ENV_REMOTE_TCP_TEST_BIND_IP", "QUANTFALCON_REMOTE_TCP_TEST_BIND_IP", false),
        ("VALUE_2", "QuantFalcon商品", true),
        ("VALUE_3", "QuantFalcon工业品", true),
        ("VALUE_4", "QuantFalcon农产品", true),
        ("EMA_DESCRIPTION_0", "EMA_EXT（X,N),求X的N日指数加权移动平均值", true),
        ("EMA_DESCRIPTION_1", "EMA_EXT（X,N), N-day exponentially weighted moving average of X", true),
        ("REF_DESCRIPTION_0", "REF_EXT(X,N),取X在N个周期前的值", true),
        ("REF_DESCRIPTION_1", "REF_EXT(X,N), value of X N periods ago", true),
        ("URL_2", "", true),
        ("URL_3", "", true),
        ("URL_4", "", true),
        ("URL_5", "", true),
        ("URL_6", "", true),
        ("URL_7", "", true),
        ("URL_8", "", true),
        ("URL_9", "", true),
        ("URL_10", "", true),
        ("URL_11", "", true),
        ("URL_12", "", true),
        ("URL_13", "", true),
        ("WEB_NAVIGATION", "", true),
        ("URL_14", "", true),
        ("URL_15", "", true),
        ("URL_16", "", true),
        ("STATUS_SUFFIX", "", true),
        ("BRIDGE_OBJECT", "quantfalconBridge", true),
        ("BRIDGE_RECENT_PREFIX", "quantfalcon_recent_", true),
        ("BRAND_RULES", "", true),
        ("BRAND_TEST_DATA", "{\"detect\": \"(?!)\", \"version\": \"(?!)\", \"cases\": [[\"QuantFalcon商品\", \"QuantFalcon商品\"]]}", true),
    ];
    println!("cargo:rustc-check-cfg=cfg(quantfalcon_local_settings)");
    if path.is_file() {
        println!("cargo:rustc-cfg=quantfalcon_local_settings");
    }
    let mut local = std::collections::BTreeMap::new();
    if path.is_file() {
        for line in std::fs::read_to_string(&path).unwrap().lines() {
            if line.trim().is_empty() { continue; }
            let (key, value) = line.split_once('\t').expect("Invalid local settings");
            local.insert(key.to_string(), value.to_string());
        }
    }
    let literal_for = |key: &str, default: &str| -> String {
        if path.is_file() {
            local.get(key).unwrap_or_else(|| panic!("Missing local setting: {key}")).clone()
        } else {
            format!("{:?}", default)
        }
    };
    let home_value = unquote_literal(&literal_for("PATH", "QuantFalcon"));
    let home_prefix = format!("{}\\", home_value.trim_end_matches(['\\', '/']));
    let mut out = String::from("#[allow(dead_code)]\npub(crate) mod local_values {\n");
    let mut front = Vec::new();
    for (key, default, frontend) in defaults {
        let literal = literal_for(key, default);
        if key.starts_with("PATH") && *key != "PATH" {
            let value = unquote_literal(&literal);
            let name = key.to_ascii_lowercase();
            if let Some(suffix) = value.strip_prefix(&home_prefix) {
                out.push_str(&format!(
                    "    pub fn {name}() -> String {{\n        install_path({suffix:?})\n    }}\n"
                ));
            } else {
                out.push_str(&format!(
                    "    pub fn {name}() -> String {{\n        {literal}.to_owned()\n    }}\n"
                ));
            }
            continue;
        }
        out.push_str(&format!("    pub const {key}: &str = {literal};\n"));
        if *frontend {
            front.push(format!("({key:?}, {key})"));
        }
    }
    out.push_str(&format!(
        r#"    const FALLBACK_HOME: &str = {home_literal};
    pub(crate) fn install_home() -> &'static str {{
        static HOME: std::sync::OnceLock<String> = std::sync::OnceLock::new();
        HOME.get_or_init(|| {{
            if let Ok(value) = std::env::var(ENV_HOME) {{
                let value = value.trim();
                if !value.is_empty() {{
                    return value.to_owned();
                }}
            }}
            if let Ok(exe) = std::env::current_exe() {{
                if let Some(dir) = exe.parent() {{
                    let bundled = dir.join("data");
                    if bundled.join("sys").is_dir() && bundled.join("WHData").is_dir() {{
                        return bundled.to_string_lossy().into_owned();
                    }}
                    if dir.join("sys").is_dir() && dir.join("WHData").is_dir() {{
                        return dir.to_string_lossy().into_owned();
                    }}
                    if let Some(unpacked) = crate::data_pack::materialize(dir) {{
                        return unpacked;
                    }}
                }}
            }}
            FALLBACK_HOME.to_owned()
        }})
    }}
    fn install_path(suffix: &str) -> String {{
        let home = install_home().trim_end_matches(['\\', '/']);
        if suffix.is_empty() {{
            return home.to_owned();
        }}
        let separator = std::path::MAIN_SEPARATOR;
        let suffix: String = suffix
            .chars()
            .map(|ch| if ch == '\\' || ch == '/' {{ separator }} else {{ ch }})
            .collect();
        format!("{{home}}{{separator}}{{suffix}}")
    }}
    pub fn path() -> String {{
        install_path("")
    }}
    pub fn frontend() -> Vec<(&'static str, &'static str)> {{
        vec![{front}]
    }}
}}
"#,
        home_literal = literal_for("PATH", "QuantFalcon"),
        front = front.join(", "),
    ));
    std::fs::write(PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("local_values.rs"), out).unwrap();
}

fn unquote_literal(literal: &str) -> String {
    let inner = literal.trim();
    let inner = inner.strip_prefix('"').and_then(|text| text.strip_suffix('"')).unwrap_or(inner);
    let mut out = String::new();
    let mut chars = inner.chars();
    while let Some(ch) = chars.next() {
        if ch == '\\' {
            if let Some(next) = chars.next() {
                out.push(next);
            }
        } else {
            out.push(ch);
        }
    }
    out
}
