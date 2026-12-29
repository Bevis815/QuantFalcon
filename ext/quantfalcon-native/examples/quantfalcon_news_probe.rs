// SPDX-License-Identifier: GPL-3.0-only
//! QuantFalcon 资讯服务器（8213）诊断探针：登录、推送分类、列表与正文。
//!
//! Usage:
//!   cargo run --offline --example quantfalcon_news_probe -- [--class 116] [--type 1] [--num 10] [--article]
//!
//! 只读：只发送资讯登录与列表/正文请求，不涉及交易。

use std::time::{Duration, Instant};
use quantfalcon_native::live_probe::news_client;

fn main() {
    let mut class_id: u16 = 116;
    let mut news_type: u8 = 1;
    let mut num: u32 = 10;
    let mut want_article = false;
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut index = 0;
    while index < args.len() {
        match args[index].as_str() {
            "--class" => {
                class_id = args.get(index + 1).and_then(|v| v.parse().ok()).unwrap_or(116);
                index += 2;
            }
            "--type" => {
                news_type = args.get(index + 1).and_then(|v| v.parse().ok()).unwrap_or(1);
                index += 2;
            }
            "--num" => {
                num = args.get(index + 1).and_then(|v| v.parse().ok()).unwrap_or(10);
                index += 2;
            }
            "--article" => {
                want_article = true;
                index += 1;
            }
            other => {
                eprintln!("unknown argument {other}");
                std::process::exit(2);
            }
        }
    }
    let endpoints = news_client::news_endpoints();
    println!("news endpoints: {}", endpoints.len());
    for (name, addr) in endpoints.iter().take(3) {
        println!("  {name} {addr}");
    }
    let started = news_client::start();
    println!(
        "start phase={} msg={}",
        started.phase.as_str(),
        started.message
    );
    let deadline = Instant::now() + Duration::from_secs(12);
    let mut last = started;
    while Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(100));
        let now = news_client::status();
        if now.phase != last.phase || now.message != last.message {
            println!(
                "phase={} msg={} endpoint={} frames={}",
                now.phase.as_str(),
                now.message,
                now.endpoint,
                now.frames_received
            );
            last = now.clone();
        }
        if matches!(
            now.phase,
            news_client::NewsPhase::Authenticated
                | news_client::NewsPhase::Rejected
                | news_client::NewsPhase::Failed
        ) {
            break;
        }
    }
    std::thread::sleep(Duration::from_millis(1500));
    let status = news_client::status();
    println!(
        "final phase={} frames={} push_classes={:?}",
        status.phase.as_str(),
        status.frames_received,
        status.push_classes
    );
    for line in status.recent.iter().rev().take(10) {
        println!("  {line}");
    }
    if status.phase == news_client::NewsPhase::Authenticated {
        match news_client::fetch_list(class_id, news_type, 1, num) {
            Ok(items) => {
                println!("list class={class_id} type={news_type} items={}", items.len());
                for item in items.iter().take(num as usize) {
                    println!(
                        "  id={} time={} kind={} title={}",
                        item.id, item.time, item.kind, item.title
                    );
                }
                if want_article {
                    if let Some(first) = items.first() {
                        match news_client::fetch_article(&first.id) {
                            Ok(article) => println!(
                                "article id={} title={} body_len={} body_head={:?}",
                                article.id,
                                article.title,
                                article.body.len(),
                                article.body.chars().take(120).collect::<String>()
                            ),
                            Err(error) => println!("article error: {error}"),
                        }
                    }
                }
            }
            Err(error) => println!("list error: {error}"),
        }
    }
    news_client::disconnect();
}
