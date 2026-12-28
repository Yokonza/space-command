//! r39o: the parts of a plain order alone, for `checks/weak.py` (a pretended weak PC). Counts and times only.
//!   weak parse <file>...            every order in the files through the quick parsers, 5 rounds after one for warmth
//!   weak hands <sc-hands.exe> <testwin.exe> <folder>   Hands' start, then the first and later readings of our test window
use sc_brain::desk::Desk;
use sc_brain::hands_client::HandsClient;
use sc_core::pc::{Known, heard};
use sc_core::protocol::{Cmd, Reply};
use std::hint::black_box;
use std::io::{BufRead, Write};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

fn ms(t: Instant) -> f64 {
    t.elapsed().as_secs_f64() * 1000.0
}

fn parse(files: &[String]) {
    // As a used PC has: 300 programs, a few profiles and windows.
    let real = "Discord|Google Chrome|Microsoft Edge|Adobe After Effects 2026|Spotify|Notepad|Paint|Telegram Desktop|Calculator|Settings";
    let programs =
        real.split('|').map(String::from).chain((0..290).map(|i| format!("Vendor{} Studio Tool {i}", i % 40))).collect();
    let windows = ["SC Notes", "Calculator", "Mail - Work - Microsoft Edge"].map(String::from).to_vec();
    let k = Known { programs, profiles: vec!["Chrome: Work".into(), "Edge: Personal".into()], windows };
    let text: String = files.iter().map(|f| std::fs::read_to_string(f).expect("orders")).collect();
    // `n | words | what comes of them`, or a plain line.
    let orders: Vec<&str> = text
        .lines()
        .filter(|l| !l.starts_with('#') && !l.trim().is_empty())
        .map(|l| l.split('|').map(str::trim).find(|p| p.contains(' ') || p.parse::<u32>().is_err()).unwrap_or(l))
        .collect();
    let t = Instant::now();
    black_box((heard(orders[0], &k, None), sc_hands::instant::parse(orders[0])));
    let first = ms(t);
    let mut each = vec![(0.0, ""); orders.len()];
    let all = Instant::now();
    for _ in 0..5 {
        for (o, e) in orders.iter().zip(&mut each) {
            let t = Instant::now();
            black_box((heard(o, &k, None), sc_hands::instant::parse(o)));
            e.0 += ms(t) / 5.0;
            e.1 = o;
        }
    }
    let mean = ms(all) / 5.0 / orders.len() as f64;
    each.sort_by(|a, b| a.0.total_cmp(&b.0));
    let last = each[each.len() - 1];
    println!(
        "orders {} first_ms {first:.2} middle_ms {:.2} mean_ms {mean:.2} slowest_ms {:.2} ({})",
        orders.len(),
        each[each.len() / 2].0,
        last.0,
        last.1
    );
}

async fn hands(exe: &str, testwin: &str, folder: &str) -> Result<(), String> {
    let mut win = Command::new(testwin)
        .args(["SC weak", folder, "--many", "200"])
        .stdout(Stdio::piped())
        .spawn()
        .map_err(|e| e.to_string())?;
    let mut line = String::new();
    std::io::BufReader::new(win.stdout.take().unwrap()).read_line(&mut line).map_err(|e| e.to_string())?;
    let window: u64 = line.trim().parse().map_err(|_| "no window")?;
    let (name, key) = (format!("space-command-{:0>20}", std::process::id()), "k".repeat(40));
    let t = Instant::now();
    let mut child = Command::new(exe).stdin(Stdio::piped()).stdout(Stdio::null()).spawn().map_err(|e| e.to_string())?;
    child.stdin.take().unwrap().write_all(format!("\\\\.\\pipe\\{name}\n{key}\n").as_bytes()).map_err(|e| e.to_string())?;
    let (c, _events) = loop {
        match HandsClient::connect(&name, &key).await {
            Ok(c) => break c,
            Err(e) if t.elapsed() > Duration::from_secs(30) => {
                let _ = win.kill();
                return Err(e);
            }
            Err(_) => tokio::time::sleep(Duration::from_millis(5)).await,
        }
    };
    let start = ms(t);
    // As the app does at once; before it Hands may read nothing. No keys, no acting.
    let set = serde_json::json!({"stop_key": "", "talk_key": "", "bar_key": "", "blocked_programs": [], "takeover": false, "send_screen": "window"});
    c.call(Cmd::Settings(serde_json::from_value(set).unwrap())).await?;
    let mut reads = vec![];
    let mut n = 0;
    for _ in 0..6 {
        let t = Instant::now();
        match c.call(Cmd::Read { window: Some(window) }).await? {
            Reply::Controls { controls, .. } => n = controls.len(),
            r => return Err(format!("odd answer: {r:?}").chars().take(200).collect()),
        }
        reads.push(ms(t));
    }
    println!("start_ms {start:.0} first_read_ms {:.0} later_read_ms {:.0} controls {n}", reads[0], reads[3]);
    let (_, _) = (child.kill(), win.kill());
    Ok(())
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    match a[0].as_str() {
        "parse" => parse(&a[1..]),
        _ => {
            let r = tokio::runtime::Runtime::new().unwrap().block_on(hands(&a[1], &a[2], &a[3]));
            if let Err(e) = r {
                println!("failed: {e}");
                std::process::exit(1);
            }
        }
    }
}
