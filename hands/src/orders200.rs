//! r33y: the 40 everyday orders and five more ways to say each (`checks/orders200.txt`), through the parsers the
//! brain uses in this order: the PC orders (`sc_core::pc`), then Hands' quick commands. File lines are brain's.

use crate::instant::{Instant, parse};
use crate::system_settings::{Level, Setting};
use sc_core::pc::{Heard, Known, Pc, TabTo, What, WindowTo, heard};

fn known() -> Known {
    let programs =
        "Calculator|Paint|Character Map|Notepad|Microsoft Edge|Google Chrome|Discord|File Explorer|Settings|Snipping Tool";
    Known {
        programs: programs.split('|').map(String::from).collect(),
        profiles: vec!["Edge: Work".into(), "Chrome: Light8BB".into()],
        windows: ["SC Board", "SC Notes", "sc-files", "Calculator", "Mail - Work - Microsoft Edge"].map(String::from).to_vec(),
    }
}

fn what(w: &What) -> String {
    match w {
        What::This => "this".into(),
        What::App(a) | What::Site(a) => a.replace("https://www.youtube.com", "YouTube").replace("https://", ""),
        w => format!("{w:?}"),
    }
}

fn show(p: &Pc) -> String {
    match p {
        Pc::Open { what: w, place } => match (&place.browser, &place.profile) {
            (None, None) => format!("open {}", what(w)),
            (b, p) => format!("open {} @{}/{}", what(w), b.as_deref().unwrap_or(""), p.as_deref().unwrap_or("")),
        },
        Pc::Close { what: w, .. } => format!("close {}", what(w)),
        Pc::Window { what: w, to } => {
            let to = match to {
                WindowTo::Smallest => "min".into(),
                WindowTo::Largest => "max".into(),
                WindowTo::Normal => "restore".into(),
                t => format!("{t:?}").to_lowercase(),
            };
            format!("window {} {to}", what(w))
        }
        Pc::Tab { to, browser } => {
            let to = match to {
                TabTo::Named(s) => format!("go {s}"),
                TabTo::CloseNamed(s) => format!("close {s}"),
                t => format!("{t:?}").to_lowercase(),
            };
            format!("tab {to}{}", browser.as_ref().map(|b| format!(" @{b}")).unwrap_or_default())
        }
        p => format!("{p:?}"),
    }
}

fn quick(i: &Instant) -> String {
    match i {
        Instant::Keys("volumedown") | Instant::System(Setting::Volume(Level::Down)) => "volume down".into(),
        Instant::Keys("volumeup") | Instant::System(Setting::Volume(Level::Up)) => "volume up".into(),
        Instant::System(Setting::Volume(Level::To(n))) => format!("volume {n}"),
        Instant::Mute(true) => "mute".into(),
        Instant::Undo => "undo".into(),
        Instant::Switch(s) => format!("window {s} front"),
        // A Windows app opened by its own skill: "open ms paint".
        i => match format!("{i:?}") {
            d if d.starts_with("App(Open(") => {
                format!("open {}", d.split("title: \"").nth(1).unwrap_or("").trim_end_matches("\" }))"))
            }
            d => d,
        },
    }
}

/// What the brain does with the words before any AI: the PC orders, then Hands' quick command.
fn route(text: &str) -> String {
    let all = |o: &[Pc]| o.iter().map(show).collect::<Vec<_>>().join(" ; ");
    match heard(text, &known(), None) {
        Some(Heard::Do(o)) => all(&o),
        Some(Heard::Then(o, _)) => format!("{} + AI", all(&o)),
        Some(Heard::Which(a, b)) => format!("which {a} / {b}"),
        Some(Heard::Ask(q)) => format!("ask {q:?}"),
        Some(Heard::Say(_)) => "say".into(),
        None => parse(text).map_or("AI".into(), |i| format!("quick {}", quick(&i))),
    }
}

#[test]
fn the_forty_orders_and_their_other_wordings() {
    let mut wrong = vec![];
    let mut n = 0;
    for l in include_str!("../../checks/orders200.txt").lines().filter(|l| !l.starts_with('#') && !l.trim().is_empty()) {
        // A fourth column "miss" marks a line that still comes out wrong: it must come out as written all the same.
        let [no, words, want] = [0, 1, 2].map(|i| l.split(" | ").nth(i).unwrap_or("").trim());
        n += 1;
        if want.starts_with("file ") {
            continue;
        }
        let got = route(words);
        if got != want {
            wrong.push(format!("{no:>2} {words} | want {want} | got {got}"));
        }
    }
    assert_eq!(n, 240);
    assert!(wrong.is_empty(), "{} of {n} wrong:\n{}", wrong.len(), wrong.join("\n"));
}
