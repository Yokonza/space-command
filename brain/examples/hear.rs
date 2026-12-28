//! r35s: our own rules for `checks/small_bench.py`. One request per stdin line; one JSON line back: what the rules
//! and Hands' quick orders make of it, each order as the exam harness names it (verb, name, private, window).
use sc_core::pc::{Heard, Known, Pc, TabTo, What, heard};
use serde_json::json;
use std::io::BufRead;

fn squash(s: &str) -> String {
    s.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

/// As `brain/tests/r33p_local.rs` `said`.
fn said(p: &Pc) -> serde_json::Value {
    let name = |w: &What| match w {
        What::App(a) => squash(a),
        What::Site(a) => squash(a.trim_start_matches("https://").trim_start_matches("www.").split('.').next().unwrap_or("")),
        What::This => "this".into(),
        What::Browsers => "browsers".into(),
        What::Everything { .. } => "all".into(),
    };
    let (v, n) = match p {
        Pc::Open { what: What::Site(a), .. } if a.contains("results?search_query") || a.contains("search") => {
            ("search", squash(&a.rsplit(['=', '?', ':', '/']).next().unwrap_or("").replace("%20", " ")))
        }
        Pc::Open { what, .. } => ("open", name(what)),
        Pc::Close { what, force: true } => ("kill", name(what)),
        Pc::Close { what, .. } => ("close", name(what)),
        Pc::Window { what, .. } => ("window", name(what)),
        Pc::Tab { to: TabTo::CloseNamed(n) | TabTo::Named(n), .. } => ("tab", squash(n)),
        Pc::Tab { .. } => ("tab", String::new()),
        Pc::Power(_) => ("power", String::new()),
        Pc::Field(_) => ("text", String::new()),
    };
    let (private, window) = match p {
        Pc::Open { place, .. } => (place.private, place.window),
        _ => (false, false),
    };
    json!([v, n, private, window])
}

fn main() {
    let programs = "Discord|Google Chrome|Microsoft Edge|Adobe After Effects 2026|Codex|Claude|Spotify|Notepad|Paint|\
        Telegram Desktop|Visual Studio Code|Steam|Calculator|File Explorer|Settings|Task Manager|OBS Studio|Firefox";
    let k = Known {
        programs: programs.split('|').map(String::from).collect(),
        profiles: vec!["Chrome: Light8BB".into(), "Chrome: Work".into(), "Edge: Personal".into()],
        windows: vec![],
    };
    for line in std::io::stdin().lock().lines().map_while(Result::ok) {
        let instant = sc_hands::instant::parse(&line).map(|i| format!("{i:?}"));
        let (kind, orders, rest) = match heard(&line, &k, None) {
            None => ("none", vec![], String::new()),
            Some(Heard::Do(o)) => ("do", o, String::new()),
            Some(Heard::Then(o, r)) => ("then", o, r),
            Some(Heard::Ask(q)) => ("ask", vec![], format!("{q:?}")),
            Some(Heard::Which(a, b)) => ("which", vec![], format!("{a} or {b}?")),
            Some(Heard::Say(s)) => ("say", vec![], s),
        };
        let o: Vec<_> = orders.iter().map(said).collect();
        println!("{}", json!({"kind": kind, "orders": o, "rest": rest, "instant": instant}));
    }
}
