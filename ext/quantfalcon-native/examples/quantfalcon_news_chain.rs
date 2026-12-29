// SPDX-License-Identifier: GPL-3.0-only
//! Read-only probe: one news login, then every `name msg_hex subtype payload_hex` line of a job file.
use std::time::{Duration, Instant};
use quantfalcon_native::live_probe::news_client as news;

fn main() {
    let mut args = std::env::args().skip(1);
    let jobs = std::fs::read_to_string(args.next().expect("job file")).expect("job file");
    let out = std::path::PathBuf::from(args.next().expect("output directory"));
    std::fs::create_dir_all(&out).expect("output directory");
    news::start();
    let started = Instant::now();
    while !news::status().authenticated && started.elapsed() < Duration::from_secs(15) {
        std::thread::sleep(Duration::from_millis(100));
    }
    println!("{:?}", news::status().phase);
    for line in jobs.lines() {
        let parts: Vec<&str> = line.split_whitespace().collect();
        if parts.first() == Some(&"page") {
            use quantfalcon_native::live_probe::{fetch_events, fetch_info_chain, fetch_news, load_catalog};
            let _ = load_catalog();
            println!("==== {}", parts[1]);
            match fetch_info_chain(parts[1]) {
                Ok((data, decimals)) => {
                    println!("  profile {} chars, seats {:?} at {}, consensus {:?}", data.profile.chars().count(), data.seats, data.seat_time, data.consensus);
                    for row in &data.indicators {
                        println!("  {} | {} | {} | {}", row.name, row.value_text(row.previous, decimals), row.value_text(row.current, decimals), row.change_text(decimals));
                    }
                }
                Err(error) => println!("  data: {error}"),
            }
            for tab in [1, 2] {
                match fetch_news(parts[1], tab) {
                    Ok(rows) => {
                        println!("  tab {tab}: {} rows", rows.len());
                        for row in rows.iter().take(3) {
                            println!("    {} {} {}", row.time, row.id, row.title);
                        }
                    }
                    Err(error) => println!("  tab {tab}: {error}"),
                }
            }
            match fetch_events(parts[1]) {
                Ok(rows) => {
                    println!("  events {}", rows.len());
                    for row in rows.iter().take(2) {
                        println!("    {} [{}] {} / {}", row.time, row.id, row.title, row.short_info);
                    }
                }
                Err(error) => println!("  events: {error}"),
            }
            continue;
        }
        if parts.first() == Some(&"search") {
            let kind = parts[1].parse().unwrap_or(0);
            let num = parts[2].parse().unwrap_or(100);
            let words = parts[3].split(';').map(str::to_owned).collect();
            match news::search(kind, num, words) {
                Ok(rows) => {
                    println!("{line}: {} rows", rows.len());
                    for row in rows.iter().filter(|row| row.title.contains("龙虎榜") || parts.len() > 4).take(6) {
                        println!("  {} {} {}", row.kind, row.time, row.title);
                    }
                }
                Err(error) => println!("{line}: {error}"),
            }
            continue;
        }
        let (Some(name), Some(msg), Some(subtype)) = (parts.first(), parts.get(1), parts.get(2)) else {
            continue;
        };
        let hex = parts.get(3).copied().unwrap_or("");
        let payload: Vec<u8> = (0..hex.len() / 2)
            .filter_map(|i| u8::from_str_radix(&hex[i * 2..i * 2 + 2], 16).ok())
            .collect();
        let msg = u16::from_str_radix(msg, 16).unwrap_or(0);
        match news::request_raw(msg, subtype.parse().unwrap_or(0), payload) {
            Ok(bytes) => {
                println!("{name}: {} bytes", bytes.len());
                let _ = std::fs::write(out.join(format!("{name}.bin")), bytes);
            }
            Err(error) => println!("{name}: {error}"),
        }
        std::thread::sleep(Duration::from_millis(60));
    }
    news::disconnect();
}
