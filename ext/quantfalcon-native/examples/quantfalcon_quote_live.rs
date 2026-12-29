// SPDX-License-Identifier: GPL-3.0-only

use std::path::PathBuf;
use std::process::ExitCode;
use std::time::{Duration, Instant};
use quantfalcon_native::live_probe::{
    LivePhase, LiveSession, LiveStatus, SavedLogin, autologin_state, default_install_dir,
    load_catalog, load_saved_login, login_direct_enabled, resolve_endpoint,
};

struct Args {
    account: Option<String>,
    password: Option<String>,
    auto: bool,
    state_only: bool,
    home: Option<PathBuf>,
    symbols: Vec<String>,
    seconds: u64,
    addr: Option<String>,
}

fn parse_args() -> Result<Args, String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut account = None;
    let mut password = None;
    let mut auto = false;
    let mut state_only = false;
    let mut home = None;
    let mut symbols = Vec::new();
    let mut seconds = 12u64;
    let mut addr = None;
    let mut index = 0;
    while index < args.len() {
        let flag = args[index].as_str();
        if flag == "--auto" {
            auto = true;
            index += 1;
            continue;
        }
        if flag == "--state" {
            state_only = true;
            index += 1;
            continue;
        }
        let value = args
            .get(index + 1)
            .ok_or_else(|| format!("missing value for {flag}"))?;
        match flag {
            "--account" => account = Some(value.clone()),
            "--password" => password = Some(value.clone()),
            "--home" => home = Some(PathBuf::from(value)),
            "--symbols" => {
                symbols = value
                    .split(',')
                    .map(|s| s.trim().to_owned())
                    .filter(|s| !s.is_empty())
                    .collect()
            }
            "--seconds" => seconds = value.parse().map_err(|_| "invalid --seconds")?,
            "--addr" => addr = Some(value.clone()),
            other => return Err(format!("unknown argument {other}")),
        }
        index += 2;
    }
    if !auto && !state_only && (account.is_none() || password.is_none()) {
        return Err("--account and --password are required unless --auto is set".into());
    }
    Ok(Args {
        account,
        password,
        auto,
        state_only,
        home,
        symbols,
        seconds,
        addr,
    })
}

fn print_status(prefix: &str, status: &LiveStatus) {
    println!(
        "[{prefix}] phase={} phase_name={} authenticated={} frames={} quote_frames={} message={}",
        status.phase as u8,
        status.phase.as_str(),
        status.authenticated,
        status.frames_received,
        status.quote_frames,
        status.message
    );
    for line in &status.recent {
        println!("    frame: {line}");
    }
    for row in &status.subscriptions {
        println!(
            "    subscription {} market={} name_id={} state={}",
            row.symbol, row.market, row.name_id, row.state
        );
    }
    for quote in status.quotes.values() {
        let dynamic: Vec<String> = quote
            .dynamic
            .iter()
            .map(|(kind, value)| format!("{kind:02x}={value}"))
            .collect();
        println!(
            "    quote {} last={:?} bid={:?} ask={:?} vol={:?} oi={:?} bid2={:?} ask2={:?} avg={:?} prev_settle={:?} dynamic=[{}] five_level={} extended={}",
            quote.symbol,
            quote.last,
            quote.bid,
            quote.ask,
            quote.volume,
            quote.open_interest,
            quote.bid2,
            quote.ask2,
            quote.average_price,
            quote.previous_settlement,
            dynamic.join(" "),
            quote.five_level.len(),
            quote.extended.len()
        );
        let extended: Vec<String> = quote
            .extended
            .iter()
            .map(|(key, value)| format!("{key:x}={value}"))
            .collect();
        println!("    extended [{}]", extended.join(" "));
        println!("    five_level bids={:?} asks={:?}", quote.five_level_bids(), quote.five_level_asks());
    }
}

fn wait_for(
    session: &LiveSession,
    timeout: Duration,
    predicate: impl Fn(&LiveStatus) -> bool,
) -> Option<LiveStatus> {
    let deadline = Instant::now() + timeout;
    loop {
        let status = session.status();
        if predicate(&status) {
            return Some(status);
        }
        if Instant::now() >= deadline {
            return None;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

fn main() -> ExitCode {
    let args = match parse_args() {
        Ok(args) => args,
        Err(error) => {
            eprintln!("{error}");
            return ExitCode::from(2);
        }
    };
    let home = args.home.clone().unwrap_or_else(default_install_dir);
    if args.state_only {
        println!("home: {}", home.display());
        println!("autologin state: {}", autologin_state(&home));
        return ExitCode::SUCCESS;
    }
    let endpoint = match &args.addr {
        Some(text) => match text.parse() {
            Ok(addr) => addr,
            Err(_) => {
                eprintln!("invalid --addr, expected ip:port");
                return ExitCode::from(2);
            }
        },
        None => resolve_endpoint(),
    };

    let saved: Option<SavedLogin> = if args.auto {
        println!("home: {}", home.display());
        println!(
            "autologin state: {} · LoginDirect={}",
            autologin_state(&home),
            u8::from(login_direct_enabled(&home))
        );
        match load_saved_login(&home) {
            Some(saved) => {
                println!(
                    "saved login: source={} account_len={} password_len={}",
                    saved.source(),
                    saved.account().len(),
                    saved.password().len()
                );
                Some(saved)
            }
            None => {
                eprintln!("no saved QuantFalcon quote login found");
                return ExitCode::from(2);
            }
        }
    } else {
        None
    };
    let account = saved
        .as_ref()
        .map(|value| value.account().to_owned())
        .or(args.account)
        .unwrap_or_default();
    let password = saved
        .as_ref()
        .map(|value| value.password().to_owned())
        .or(args.password)
        .unwrap_or_default();

    if !args.symbols.is_empty() {
        match load_catalog() {
            Ok(count) => println!("code table contracts: {count}"),
            Err(error) => eprintln!("code table load failed: {error}"),
        }
    }
    println!("endpoint: {endpoint}");
    let mut session = LiveSession::new();
    session.connect(endpoint);
    let Some(status) = wait_for(&session, Duration::from_secs(12), |status| {
        status.phase == LivePhase::AwaitingLogin || status.phase == LivePhase::Failed
    }) else {
        println!("TCP connect timed out");
        session.shutdown();
        return ExitCode::from(1);
    };
    print_status("connect", &status);
    if status.phase == LivePhase::Failed {
        session.shutdown();
        return ExitCode::from(1);
    }

    if let Err(error) = session.login(&account, &password) {
        eprintln!("{error}");
        session.shutdown();
        return ExitCode::from(2);
    }
    drop(password);
    drop(saved);
    let Some(status) = wait_for(&session, Duration::from_secs(12), |status| {
        matches!(
            status.phase,
            LivePhase::Authenticated | LivePhase::Rejected | LivePhase::Failed
        )
    }) else {
        println!("no login response within 12s");
        print_status("login-timeout", &session.status());
        session.shutdown();
        return ExitCode::from(1);
    };
    print_status("login", &status);
    if !status.authenticated {
        session.shutdown();
        return ExitCode::from(1);
    }

    for symbol in &args.symbols {
        match session.subscribe(symbol) {
            Ok(()) => println!("subscribe requested: {symbol}"),
            Err(error) => eprintln!("subscribe {symbol}: {error}"),
        }
    }
    let deadline = Instant::now() + Duration::from_secs(args.seconds);
    while Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(1000));
        let status = session.status();
        println!(
            "tick phase={} frames={} quote_frames={} last_frame={}",
            status.phase.as_str(),
            status.frames_received,
            status.quote_frames,
            status.last_frame
        );
    }
    print_status("final", &session.status());
    session.shutdown();
    ExitCode::SUCCESS
}
