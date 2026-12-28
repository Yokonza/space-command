//! The table of wordings (`table.txt`) and the wordings of people who never saw the parser (`words/`), in the
//! notation of `words/SPEC.md`: what each must come to, and how fast.

use super::names::sites;
use super::*;
use std::time::{Duration, Instant};

fn known() -> Known {
    let programs = "Discord|Google Chrome|Microsoft Edge|Adobe After Effects 2026|Codex|Claude|Spotify|Notepad|Paint|\
        Telegram Desktop|Visual Studio Code|Steam|Calculator|File Explorer|Settings|Task Manager|OBS Studio|Firefox";
    Known {
        programs: programs.split('|').map(String::from).collect(),
        profiles: vec!["Chrome: Light8BB".into(), "Chrome: Work".into(), "Edge: Personal".into()],
        windows: vec![],
    }
}

fn what(w: &What) -> String {
    match w {
        What::This => "this".into(),
        What::App(a) => a.clone(),
        What::Site(a) => sites().iter().find(|s| s.address == *a).map_or(a.clone(), |s| s.name.clone()),
        What::Browsers => "browsers".into(),
        What::Everything { but } if but.is_empty() => "all".into(),
        What::Everything { but } => format!("all but {}", but.join(",")),
    }
}

/// A search address back to "search <site> <words>".
fn search(url: &str) -> Option<String> {
    if let Some(q) = url.strip_prefix("spotify:search:") {
        return Some(format!("search Spotify {}", decode(q)));
    }
    sites().iter().find_map(|s| {
        let (head, tail) = s.search.as_deref()?.split_once("%s")?;
        let q = url.strip_prefix(head)?.strip_suffix(tail)?;
        let q = decode(q);
        Some(format!("search {} {q}", s.name))
    })
}

fn decode(q: &str) -> String {
    let (b, mut out, mut i) = (q.as_bytes(), vec![], 0);
    while i < b.len() {
        match b[i] {
            b'+' => out.push(b' '),
            b'%' if i + 2 < b.len() => {
                out.push(u8::from_str_radix(&q[i + 1..i + 3], 16).unwrap_or(b'?'));
                i += 2;
            }
            c => out.push(c),
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into()
}

fn show(pc: &Pc) -> String {
    match pc {
        Pc::Open { what: What::Site(u), place } if place.browser.is_none() && search(u).is_some() => {
            search(u).unwrap_or_default()
        }
        Pc::Open { what: w, place } => {
            let at = match (&place.browser, &place.profile) {
                (None, None) => String::new(),
                (b, p) => format!(" @{}/{}", b.as_deref().unwrap_or(""), p.as_deref().unwrap_or("")),
            };
            // r35a: a site whose program is installed too says so: "open Discord web".
            let web = matches!(w, What::Site(_)) && known().programs.contains(&what(w));
            let how = [(place.private, " private"), (place.window, " window")];
            let how: String = how.iter().filter(|h| h.0).map(|h| h.1).collect();
            format!("open {}{}{at}{how}", what(w), if web { " web" } else { "" })
        }
        Pc::Close { what: w, force } => format!("{} {}", if *force { "kill" } else { "close" }, what(w)),
        Pc::Window { what: What::Everything { but }, to: WindowTo::Smallest } if but.is_empty() => "desktop".into(),
        Pc::Window { what: w, to } => {
            let to = match to {
                WindowTo::Smallest => "min".to_string(),
                WindowTo::Largest => "max".into(),
                WindowTo::Normal => "restore".into(),
                t => format!("{t:?}").to_lowercase(),
            };
            format!("window {} {to}", what(w))
        }
        Pc::Power(p) => format!("power {p:?}").to_lowercase(),
        Pc::Field(f) => format!("field {f:?}").to_lowercase(),
        Pc::Tab { to, browser } => {
            let to = match to {
                TabTo::At(k) => k.to_string(),
                TabTo::Named(s) => format!("go {s}"),
                TabTo::CloseNamed(s) => format!("close {s}"),
                TabTo::CloseAllBut(s) => format!("close-all-but {s}"),
                TabTo::Shut { keep, tabs } => {
                    let pick = |p: &TabPick| match p {
                        TabPick::At(k) => k.to_string(),
                        TabPick::Named(s) => s.clone(),
                        p => format!("{p:?}").to_lowercase(),
                    };
                    format!("{} {}", if *keep { "keep" } else { "shut" }, tabs.iter().map(pick).collect::<Vec<_>>().join(","))
                }
                t => format!("{t:?}").to_lowercase().replace("closeothers", "close-others").replace("closeall", "close-all"),
            };
            format!("tab {to}{}", browser.as_ref().map(|b| format!(" @{b}")).unwrap_or_default())
        }
    }
}

fn orders(o: &[Pc]) -> String {
    let mut out: Vec<String> = vec![];
    let mut i = 0;
    while i < o.len() {
        match (&o[i], o.get(i + 1)) {
            (Pc::Close { what: a, force: false }, Some(Pc::Open { what: b, .. })) if a == b && matches!(a, What::App(_)) => {
                out.push(format!("restart {}", what(a)));
                i += 2;
            }
            (p, _) => {
                out.push(show(p));
                i += 1;
            }
        }
    }
    out.join(" ; ")
}

fn said(text: &str, k: &Known) -> String {
    match heard(text, k, None) {
        None => "AI".into(),
        Some(Heard::Which(a, b)) => format!("which {a} / {b}"),
        Some(Heard::Say(_)) => "say".into(),
        Some(Heard::Ask(q)) => match q {
            Question::Open(n) => format!("ask open {n}"),
            q => format!("ask {q:?}").to_lowercase(),
        },
        Some(Heard::Do(o)) => orders(&o),
        Some(Heard::Then(o, rest)) if rest == super::PLAY && !orders(&o).contains("search ") => {
            [orders(&o), "play first".into()].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" ; ")
        }
        Some(Heard::Then(o, rest)) if rest == super::PLAY => {
            let o = orders(&o);
            match o.contains("search YouTube ") && !o.contains("search YouTube Music ") {
                true => o.replacen("search YouTube ", "play ", 1),
                false => o.replacen("search ", "play ", 1),
            }
        }
        Some(Heard::Then(o, _)) => format!("{} + AI", orders(&o)),
    }
}

/// The same for both sides: lowercase, "X (Twitter)" is X, and words a search drops.
fn same_page(want: &str) -> String {
    let o: Vec<&str> = want.split(" ; ").collect();
    let keep = |i: usize| {
        !(o[i].starts_with("open ") && o.get(i + 1).is_some_and(|n| n.starts_with(&format!("search {} ", &o[i][5..]))))
    };
    (0..o.len()).filter(|&i| keep(i)).map(|i| o[i]).collect::<Vec<_>>().join(" ; ")
}

/// A known site's address is said as its name: "open github.com" and "open GitHub" are one action.
fn norm(s: &str) -> String {
    let s = s.to_lowercase().replace(" (twitter)", "").replace("twitter", "x");
    s.split_whitespace()
        .filter(|w| !matches!(*w, "the" | "a" | "some" | "for" | "me" | "my" | "in" | "on" | "of" | "to"))
        // "in the chrome I have open": the browser in front, whichever writer names it.
        .map(|w| if w.starts_with('@') && w.ends_with("here") { "@here" } else { w })
        .map(|w| sites().iter().find(|x| x.address == w).map_or(w.to_string(), |x| x.name.to_lowercase()))
        .collect::<Vec<_>>()
        .join(" ")
}

/// The timed tests and the heavy one take turns, so one never slows the other's clock.
fn timed() -> std::sync::MutexGuard<'static, ()> {
    static ONE: std::sync::Mutex<()> = std::sync::Mutex::new(());
    ONE.lock().unwrap_or_else(|e| e.into_inner())
}

struct Marks {
    rows: usize,
    right: usize,
    to_ai: usize,
    wrong: Vec<String>,
    missed: Vec<String>,
    slowest: Duration,
    slow: String,
}

fn grade(file: &str) -> Marks {
    let k = known();
    // The word lists are read once per run of the app, before the first wording.
    said("hello", &k);
    said("close discord", &k);
    let mut m =
        Marks { rows: 0, right: 0, to_ai: 0, wrong: vec![], missed: vec![], slowest: Duration::ZERO, slow: String::new() };
    for line in file.lines().filter(|l| l.contains(" | ") && !l.starts_with('#')) {
        let (text, want) = line.split_once(" | ").expect("a row");
        // "open X ; search X q" ends as "search X q": the search opens the site itself, as one page.
        let want = &same_page(want);
        // The parser's own time: the faster of two tries, so other tests on the same CPU do not count.
        let time = || {
            let t = Instant::now();
            (said(text, &k), t.elapsed())
        };
        let ((got, a), (_, b)) = (time(), time());
        if a.min(b) > m.slowest {
            (m.slowest, m.slow) = (a.min(b), text.to_string());
        }
        m.rows += 1;
        let row = format!("{text}\n    want {want}\n    got  {got}");
        match (norm(&got) == norm(want), got.as_str()) {
            (true, _) => m.right += 1,
            (false, "AI") => {
                m.to_ai += 1;
                m.missed.push(row);
            }
            // Only the first orders done and the rest left to the AI: nothing wrong was done, the AI finishes it.
            (false, g) if g.strip_suffix(" + AI").is_some_and(|d| norm(want).starts_with(&norm(d))) => {
                m.to_ai += 1;
                m.missed.push(row);
            }
            (false, g) if g.starts_with("which ") => {
                m.to_ai += 1;
                m.missed.push(row);
            }
            _ => m.wrong.push(row),
        }
    }
    m
}

fn report(name: &str, m: &Marks) {
    println!(
        "{name}: {} rows | right {} ({:.1} %) | to the AI {} | wrong actions {} | slowest {:?} ({})",
        m.rows,
        m.right,
        100.0 * m.right as f64 / m.rows as f64,
        m.to_ai,
        m.wrong.len(),
        m.slowest,
        m.slow
    );
}

#[test]
fn every_wording_in_the_table_comes_to_what_it_should_fast() {
    let _one = timed();
    let m = grade(include_str!("table.txt"));
    report("table", &m);
    let bad: Vec<&String> = m.wrong.iter().chain(&m.missed).collect();
    assert!(
        bad.is_empty(),
        "{} of {} rows wrong:\n{}",
        bad.len(),
        m.rows,
        bad.iter().map(|s| s.as_str()).collect::<Vec<_>>().join("\n")
    );
    assert!(m.rows >= 400, "only {} rows", m.rows);
    assert!(m.slowest < Duration::from_millis(20), "slowest wording took {:?}", m.slowest);
}

/// The first half of the people's wordings: the rules were made with it. Not one wrong action.
#[test]
fn the_peoples_wordings_never_do_the_wrong_thing() {
    let _one = timed();
    let m = grade(include_str!("words/train.txt"));
    report("train", &m);
    for r in &m.missed {
        println!("TO AI {r}");
    }
    assert!(m.wrong.is_empty(), "wrong actions:\n{}", m.wrong.join("\n"));
    assert!(m.slowest < Duration::from_millis(20), "slowest wording took {:?}", m.slowest);
}

/// Wordings first seen as exams and then used to make the rules (exam1 to exam3): never a wrong action. Exam 4 was
/// the last one run; see REPORT-r33g.md.
#[test]
fn the_old_exams_never_do_the_wrong_thing() {
    let _one = timed();
    for (name, file) in [
        ("exam1", include_str!("words/exam1.txt")),
        ("exam2", include_str!("words/exam2.txt")),
        ("exam3", include_str!("words/exam3.txt")),
    ] {
        let m = grade(file);
        report(name, &m);
        if std::env::var("PC_MISSED").is_ok() {
            m.missed.iter().for_each(|r| println!("{name} {}", r.replace("\n    ", " || ")));
        }
        assert!(m.wrong.is_empty(), "{name} wrong actions:\n{}", m.wrong.join("\n"));
    }
}

/// The last exam, by writers who never saw the parser, run once: `cargo test -p sc-core exam4 -- --ignored --nocapture`.
#[test]
#[ignore]
fn exam4() {
    let m = grade(include_str!("words/exam4.txt"));
    report("exam4", &m);
    for r in &m.wrong {
        println!("WRONG {r}");
    }
}

/// r33o's exam, by new writers who saw only the owner's list: `cargo test -p sc-core exam5 -- --ignored --nocapture`.
#[test]
#[ignore]
fn exam5() {
    let m = grade(include_str!("words/exam5.txt"));
    report("exam5", &m);
    for r in &m.wrong {
        println!("WRONG {r}");
    }
}

/// r36a: 400 wordings people say near a PC, ten kinds; `quick` rows are Hands' own, so no PC order here.
#[test]
fn the_r36a_wordings_never_do_the_wrong_thing() {
    let _one = timed();
    let file: String = include_str!("words/r36a.txt")
        .lines()
        .map(|l| l.split_once(" | quick ").map_or(l.to_string(), |(t, _)| format!("{t} | AI")))
        .collect::<Vec<_>>()
        .join("\n");
    let m = grade(&file);
    report("r36a", &m);
    m.missed.iter().for_each(|r| println!("TO AI {}", r.replace("\n    ", " || ")));
    assert!(m.wrong.is_empty(), "{} wrong actions:\n{}", m.wrong.len(), m.wrong.join("\n"));
}

/// r39b: an AI's order that the words forbid or only ask about; the wanted ones stay.
#[test]
fn an_order_the_words_forbid_or_ask_about_is_not_theirs() {
    use super::{conditional, not_ordered};
    for (t, p) in [
        ("don't open chrome", "open Google Chrome"),
        ("please don't you close discord", "close Discord"),
        ("don't kill discord", "close Discord"),
        ("discord bondho koro na", "close Discord"),
        ("chrome kholo na, edge kholo", "open Google Chrome"),
        ("chrome kholo na, edge", "open Google Chrome"),
        ("chrome open koro na, edge instead", "open Google Chrome"),
        ("chrome kholo na, bondho koro", "open Google Chrome"),
        ("discord bondho koro na, ami busy", "close Discord"),
        ("chrome kholo na please, I said no", "open Google Chrome"),
        ("chrome kholo na, dorkar nei", "open Google Chrome"),
        ("never open chrome", "open Google Chrome"),
        ("how do I close chrome?", "close Google Chrome"),
        ("why should i restart the pc", "restart the pc"),
    ] {
        assert!(not_ordered(t, p), "{t}");
    }
    for (t, p) in [
        ("open youtube in the browser not the app", "open YouTube"),
        ("open discord, don't close chrome", "open Discord"),
        ("how to tie a tie video on youtube", "search youtube for how to tie a tie"),
        ("how to play guitar on youtube", "play how to play guitar on YouTube"),
        ("could you close chrome", "close Google Chrome"),
        ("no close chrome", "close Google Chrome"),
        ("chrome kholo na", "open Google Chrome"),
        ("notepad kholo na, boring lagche", "open Notepad"),
        ("notepad kholo na ami busy", "open Notepad"),
        ("calculator open koro na", "open Calculator"),
        ("chrome kholo na, youtube dekhbo", "open Google Chrome"),
        ("yo start up disk cord for me", "open Discord"),
    ] {
        assert!(!not_ordered(t, p), "{t}");
    }
    assert!(conditional("once the download ends close chrome") && conditional("close discord when i'm done"));
    assert!(!conditional("close that chat thing at once") && !conditional("play that song once"));
}

/// r39g: only the thing the words forbid is refused; the other thing they ask for is done.
#[test]
fn only_the_forbidden_thing_is_refused() {
    use super::not_ordered;
    let wrong = |rows: &[(&str, &str)], refused: bool| -> Vec<String> {
        rows.iter().filter(|(t, p)| not_ordered(t, p) != refused).map(|(t, p)| format!("{t} -> {p}")).collect()
    };
    let wanted = wrong(
        &[
            ("don't open chrome, open edge", "open Microsoft Edge"),
            ("don't close discord, close chrome", "close Google Chrome"),
            ("not chrome, open edge", "open Edge"),
            ("don't open chrome open edge", "open Edge"),
            ("don't open chrome, edge instead", "open Edge"),
            ("open edge instead, don't open chrome", "open Edge"),
            ("don't open chrome yet, open discord first", "open Discord"),
            ("don't open chrome yet, discord first", "open Discord"),
            ("don't close discord, just close spotify", "close Spotify"),
            ("don't open google docs, open google chrome", "open Google Chrome"),
            ("don't open chrome beta, open chrome", "open Chrome"),
            ("don't open youtube in chrome, open it in edge", "open YouTube in edge profile "),
            ("don't open chrome, can you open the other browser", "open Edge"),
            ("chrome kholo na, edge kholo", "open Edge"),
            ("discord bondho koro na, chrome bondho koro", "close Google Chrome"),
            ("na, edge kholo", "open Edge"),
            ("ক্রোম খুলো না, এজ খোলো", "open Edge"),
            ("why did you open chrome? open edge", "open Edge"),
            ("why don't you open edge", "open Edge"),
            ("open chrome, don't open google docs", "open Google Chrome"),
            ("open chrome, don't open chrome beta", "open Google Chrome"),
            ("chrome is not open, open it", "open Google Chrome"),
            ("i can't open chrome, open it for me", "open Google Chrome"),
            ("don't open the browser, open the thing for calls", "open Discord"),
            ("don't close everything, just close chrome", "close Google Chrome"),
            ("don't worry, open chrome", "open Google Chrome"),
            ("i don't want to open chrome, open edge", "open Edge"),
            ("never open chrome again but open edge", "open Edge"),
            ("discord bondho koro na chrome bondho koro", "close Google Chrome"),
            ("don't open chrome i said open edge", "open Edge"),
            ("don't open vs code, open notepad", "open Notepad"),
            ("close chrome not discord", "close Google Chrome"),
        ],
        false,
    );
    let forbidden = wrong(
        &[
            ("don't open chrome, open edge", "open Google Chrome"),
            ("don't close discord, close chrome", "close Discord"),
            ("not chrome, open edge", "open Google Chrome"),
            ("don't open chrome open edge", "open Chrome"),
            ("don't open chrome yet, open discord first", "open Google Chrome"),
            ("don't open chrome, edge instead", "open Chrome"),
            ("open discord, don't close chrome", "close Chrome"),
            ("don't close discord and chrome", "close Chrome"),
            ("don't close my browser", "close Google Chrome"),
            ("don't close it", "close Discord"),
            ("don't close anything, i'm working", "close Chrome"),
            ("don't close discord, i need chrome", "close Chrome"),
            ("don't open youtube in chrome, open youtube in edge", "open YouTube in chrome profile "),
            ("don't open chrome beta, open chrome", "open Chrome Beta"),
            ("discord bondho koro na, chrome bondho koro", "close Discord"),
            ("chrome kholo na, edge kholo", "open Google Chrome"),
            ("how do i close chrome, i'm lost", "close Google Chrome"),
            ("close chrome, no don't close chrome", "close Google Chrome"),
            ("close chrome, don't close chrome i need it", "close Google Chrome"),
            ("i don't want to open chrome", "open Google Chrome"),
            ("don't you dare close discord", "close Discord"),
            ("don't close discord, minimise discord", "close Discord"),
            ("close chrome not discord", "close Discord"),
            ("don't open crome, open edge", "open Google Chrome"),
            ("don't open chrome, edge or firefox", "open Firefox"),
            ("don't open google play", "open Google Play"),
            ("don't ever close chrome or discord", "close Discord"),
            ("discord bondho koro na chrome bondho koro", "close Discord"),
        ],
        true,
    );
    assert!(wanted.is_empty() && forbidden.is_empty(), "refused but wanted: {wanted:#?}\ndone but forbidden: {forbidden:#?}");
}

/// r36r: names as speech writes them ("oh bee ess", "telly gram", "pin interest") are the names that are there, and
/// sound-alike words that name nothing ("note pad thai recipe", "sea the view") stay as they are.
#[test]
fn names_as_they_sound() {
    let _one = timed();
    let m = grade(include_str!("words/sounds.txt"));
    report("sounds", &m);
    m.missed.iter().for_each(|r| println!("TO AI {}", r.replace("\n    ", " || ")));
    assert!(m.wrong.is_empty(), "{} wrong:\n{}", m.wrong.len(), m.wrong.join("\n"));
    assert!(m.right >= 95, "right {} of {}", m.right, m.rows);
}

/// r35b's exam, kept outside the repo so no writer sees it:
/// `SC_EXAM6=D:/build/logs/exam6/exam6.txt cargo test -p sc-core exam6_counts -- --ignored --nocapture`.
/// With `SC_ROWS=1` the wrong rows go to `D:/build/logs/exam6/wrong.txt`, never to the screen.
#[test]
#[ignore]
fn exam6_counts() {
    let path = std::env::var("SC_EXAM6").expect("SC_EXAM6 names the exam file");
    let m = grade(&std::fs::read_to_string(path).expect("the exam file"));
    println!("exam6: {} rows | right {} | left to the AI {} | wrong {}", m.rows, m.right, m.to_ai, m.wrong.len());
    if std::env::var("SC_ROWS").is_ok_and(|v| v == "1") {
        std::fs::write("D:/build/logs/exam6/wrong.txt", m.wrong.join("\n")).expect("wrong.txt");
    }
}

#[test]
fn close_it_means_what_was_opened_last() {
    let k = known();
    let app = What::App("Discord".into());
    assert_eq!(heard("close it", &k, Some(&app)), Some(Heard::Do(vec![Pc::Close { what: app.clone(), force: false }])));
    // With nothing named before, "close it" is for the AI to look at first.
    assert_eq!(heard("close it", &k, None), None);
    assert_eq!(heard("turn them off", &k, Some(&app)), Some(Heard::Do(vec![Pc::Close { what: app, force: false }])));
    // "stop it" is the Stop of our own work; "turn them off" with nothing named is not an order.
    assert_eq!(said("stop it", &k), "AI");
    assert_eq!(said("turn them off", &k), "AI");
    assert_eq!(said("yes the front window, close it", &k), "close this");
}

#[test]
fn two_near_names_are_asked_about() {
    let mut k = known();
    k.programs.push("iCloud".into());
    assert_eq!(said("open cloud", &k), "which Claude / iCloud");
    assert_eq!(said("open claude", &k), "open Claude");
}

#[test]
fn before_hands_answers_the_usual_programs_count() {
    assert_eq!(said("open discord", &Known::default()), "open Discord");
    assert_eq!(said("open YouTube", &Known::default()), "open YouTube");
}

#[test]
fn an_order_with_more_behind_it_keeps_the_persons_words() {
    let k = known();
    let got = heard("Open Notepad and write Hello World", &k, None);
    assert_eq!(
        got,
        Some(Heard::Then(
            vec![Pc::Open { what: What::App("Notepad".into()), place: Place::default() }],
            "write Hello World".into()
        ))
    );
}

/// `PC_PROBE="a|b" cargo test -p sc-core probe -- --ignored --nocapture`: what wordings come to.
#[test]
#[ignore]
fn probe() {
    // PC_PROBE_KNOWN: more program names, as on a real PC ("Sonar Chat|SteelSeries GG").
    let mut k = known();
    k.programs.extend(std::env::var("PC_PROBE_KNOWN").unwrap_or_default().split('|').filter(|s| !s.is_empty()).map(String::from));
    for t in std::env::var("PC_PROBE").unwrap_or_default().split('|') {
        println!("PROBE {t} => {}", said(t, &k));
    }
}

#[test]
#[ignore]
fn cost() {
    let k = known();
    said("hello", &k);
    let t = Instant::now();
    for _ in 0..50 {
        names::Names::new(&k);
    }
    println!("COST names {:?}", t.elapsed() / 50);
    for w in ["yo open discord pls", "open task manager", "hello", "shut the hell up spotify close it"] {
        let t = Instant::now();
        for _ in 0..20 {
            said(w, &k);
        }
        println!("COST {w} {:?}", t.elapsed() / 20);
    }
}

/// r33o: an order that closes never runs with words behind it that nothing used: each closing order of the table,
/// with each of 40 leftovers behind it, goes to the AI.
#[test]
fn a_closing_order_with_words_left_over_never_runs() {
    let _one = timed();
    const LEFT: &[&str] = &[
        "except discord",
        "after i save",
        "the one from yesterday",
        "but not the work one",
        "when the download ends",
        "except the bank tab",
        "later tonight",
        "in five minutes",
        "without saving",
        "but keep spotify",
        "unless it is playing",
        "once the upload finishes",
        "apart from youtube",
        "other than gmail",
        "and keep the rest",
        "that my boss sent",
        "with the red icon",
        "on the second monitor",
        "from last week",
        "that has the invoice",
        "except for the music",
        "but leave chrome alone",
        "if nothing is running",
        "before the meeting",
        "after the call",
        "that i opened by mistake",
        "with my notes",
        "except obs",
        "but only the old ones",
        "tomorrow morning",
        "when i say so",
        "at midnight",
        "that is downloading the update",
        "except the video one",
        "from the other user",
        "but save my work first",
        "which has the bug",
        "that crashed earlier maybe",
        "next to discord",
        "and the other one",
    ];
    let k = known();
    let close = |s: &str| ["close", "kill", "tab close", "restart"].iter().any(|v| s.starts_with(v));
    let rows: Vec<&str> = include_str!("table.txt")
        .lines()
        .filter(|l| !l.starts_with('#'))
        .filter_map(|l| l.split_once(" | "))
        .filter(|(_, want)| close(want) && !want.contains(" ; ") && !want.contains("+ AI"))
        .map(|(text, _)| text.trim_end_matches(['.', '!']))
        .collect();
    assert!(rows.len() > 100, "{}", rows.len());
    let mut ran = vec![];
    for r in &rows {
        for l in LEFT {
            let text = format!("{r} {l}");
            let got = said(&text, &k);
            // "close everything" + "except discord" is understood: all but Discord.
            let kept = got.contains("all but") || got.contains("close-all-but");
            if close(&got) && !got.ends_with("+ AI") && !kept {
                ran.push(format!("{text} => {got}"));
            }
        }
    }
    assert!(ran.is_empty(), "{} of {} ran:\n{}", ran.len(), rows.len() * LEFT.len(), ran.join("\n"));
}

/// r33o: "shut down" alone asks which; the answer "This PC" shuts the PC down, "Space Command" is no PC order.
#[test]
fn shut_down_alone_asks_which() {
    let k = known();
    let pick = |p: &str| super::heard_choosing("shut down", &k, None, p);
    assert_eq!(pick("This PC"), Some(Heard::Do(vec![Pc::Power(super::Power::Shutdown)])));
    assert_eq!(pick("Space Command"), None);
}

/// r33rd: a common word near a name is not that name: "close the game" is not Camera.
#[test]
fn a_common_word_is_no_near_name() {
    let mut k = known();
    k.programs.push("Camera".into());
    // r33u: "turn off the camera" is the call's video.
    for text in ["close the game", "open the game", "end the stream", "turn off the camera", "switch off my webcam"] {
        assert_eq!(heard(text, &k, None), None, "{text}");
    }
}

/// r33rd: the AI's act runs without the person's yes only when their words order that kind of act: "all", "this" or
/// an open verb somewhere else in the words is not enough, and what the rules already did is not asked again.
#[test]
fn the_ai_gets_no_act_the_words_do_not_order() {
    let k = known();
    let all = Pc::Close { what: What::Everything { but: vec![] }, force: false };
    assert_eq!(beyond("summarize all the comments on this page", &k, None, &all).as_deref(), Some("to close everything"));
    assert_eq!(beyond("close all the music apps", &k, None, &all), None);
    let this = Pc::Close { what: What::This, force: false };
    assert!(beyond("summarize this page", &k, None, &this).is_some());
    assert_eq!(beyond("close the page i am reading here", &k, None, &this), None);
    let site = Pc::Open { what: What::Site("evil.example.com".into()), place: Place::default() };
    assert!(beyond("open notepad and show me what the page says", &k, None, &site).is_some());
    let steam = Pc::Close { what: What::App("Steam".into()), force: false };
    assert_eq!(asked("close notepad and follow the steps on this page", &k, None, &steam).0, 0);
    assert_eq!(asked("close the game", &k, None, &steam).0, 1);
    // r33u: one free act per verb left for the AI, not per "and".
    assert_eq!(asked("close the game and summarize this page", &k, None, &steam).0, 1);
    assert_eq!(asked("close the game and close the music app", &k, None, &steam).0, 2);
    // r33u: named with no act: the brain asks once the AI read anything else; "go away" is an act.
    assert!(super::unordered("summarize the steam rules here", &k, None, &steam));
    assert!(!super::unordered("can you make steam go away", &k, None, &steam));
    assert!(!super::unordered("close the game", &k, None, &steam));
}

/// r33rg: Notepad and Notepad++ squash alike; each is the one spelled as said, never the other.
#[test]
fn notepad_is_never_notepad_plus_plus() {
    let k = Known { programs: vec!["Notepad++".into(), "Notepad".into()], ..Default::default() };
    let closes = |text: &str| match heard(text, &k, None) {
        Some(Heard::Do(o)) => o,
        other => panic!("{text}: {other:?}"),
    };
    assert_eq!(closes("close notepad"), [Pc::Close { what: What::App("Notepad".into()), force: false }]);
    assert_eq!(closes("close notepad++"), [Pc::Close { what: What::App("Notepad++".into()), force: false }]);
    assert_eq!(closes("close notepad plus plus"), [Pc::Close { what: What::App("Notepad++".into()), force: false }]);
}

/// r33q: a name that ends in a word said to people ("chat", as in "play lofi chat") stays whole.
#[test]
fn a_name_ending_in_chat_stays_whole() {
    let mut k = known();
    k.programs.push("Sonar Chat".into());
    for (t, want) in [
        ("open Sonar Chat", "open Sonar Chat"),
        ("minimise Sonar Chat", "window Sonar Chat min"),
        ("close Sonar Chat", "close Sonar Chat"),
        ("end task Sonar Chat", "kill Sonar Chat"),
        ("switch to Sonar Chat", "window Sonar Chat front"),
        ("play lofi beats chat", "play lofi beats"),
        // As a small speech model heard them.
        ("Open so now chat", "open Sonar Chat"),
        ("Close so now chat", "close Sonar Chat"),
        ("Minimize so-not chat", "window Sonar Chat min"),
        ("Switch to \"So Now Chat\".", "window Sonar Chat front"),
        ("In task so now chat", "kill Sonar Chat"),
    ] {
        assert_eq!(said(t, &k), want, "{t}");
    }
}

/// r36g2: a title with a word of the past and its singer is still a search; what played before is the AI's.
#[test]
fn a_past_word_in_a_title_by_someone_is_still_played() {
    assert_eq!(said("play yesterday by the beatles", &known()), "play yesterday by beatles");
    assert_eq!(said("play the song that was playing earlier", &known()), "AI");
}

/// r35d: "play drake on spotify" plays in the Spotify app by its own search address when it is installed; else the
/// web page. Other places keep their pages.
#[test]
fn spotify_installed_searches_in_its_app() {
    let open = |t: &str, k: &Known| match heard(t, k, None) {
        Some(Heard::Then(o, _)) => format!("{o:?}"),
        h => format!("{h:?}"),
    };
    assert!(open("play drake on spotify", &known()).contains("\"spotify:search:drake\""));
    assert!(open("play the weeknd on spotify", &known()).contains("\"spotify:search:weeknd\""));
    let web = Known { programs: vec!["Discord".into()], ..known() };
    assert!(open("play drake on spotify", &web).contains("open.spotify.com/search/drake"));
    for (t, want) in [
        ("play drake on youtube", "youtube.com/results"),
        ("play drake on soundcloud", "soundcloud.com/search?q=drake"),
        ("play reacher on prime video", "primevideo.com/search?phrase=reacher"),
    ] {
        assert!(open(t, &known()).contains(want), "{t}: {}", open(t, &known()));
    }
}

/// r35a: an AI's bare "close tab" is refused when the person spoke of other tabs; the refusal says what to call.
#[test]
fn an_ai_never_closes_the_front_tab_for_other_tabs() {
    let k = known();
    let front = Pc::Tab { to: TabTo::Close, browser: None };
    for t in [
        "close a few tabs",
        "close some of the tabs",
        "close all tabs except the second one",
        "close the tab with the game",
        "close the tab that is making noise",
        "close chrome but keep my tabs",
        "close the tab about the news",
        // r35h: the tab in front is the one that stays.
        "this tab stays, close the others",
        "don't close this tab, close the rest",
        "leave this tab open and close the others",
        "close the others, not this tab",
        "this tab is fine, don't close it",
        "i still need this tab, keep it and close the rest",
    ] {
        let why = beyond(t, &k, None, &front).unwrap_or_default();
        assert!(why.starts_with("to ") && why.contains("close tab"), "{t}: {why}");
    }
    for t in [
        "close this tab",
        "kill this tab now",
        "this tab, close it",
        "close the tab i am on",
        // r35h: the person asked for just the tab in front.
        "close this tab but keep the rest",
        "close the current tab but leave the window open",
        "close this tab with the video",
        // r35m
        "i'm done with this tab, close it",
        "i don't need this tab anymore, close it",
    ] {
        assert_eq!(beyond(t, &k, None, &front), None, "{t}");
    }
}

/// r35a: orders saved before `private` and `window` existed still read.
#[test]
fn old_orders_still_read() {
    let old = r#"{"Open":{"what":{"Site":"youtube.com"},"place":{"browser":"Chrome","profile":null}}}"#;
    let p: Pc = serde_json::from_str(old).expect("old JSON");
    assert_eq!(
        p,
        Pc::Open {
            what: What::Site("youtube.com".into()),
            place: Place { browser: Some("Chrome".into()), ..Default::default() }
        }
    );
}

/// r35k: the causes the small AI missed, done by fixed code: a slang verb or the name first, a misspelled verb, an
/// order at the end of a complaint, Banglish, tab sets, a name cut short. Five that went to the AI before each, and
/// three that must stay with the AI.
#[test]
fn the_small_ais_misses_are_done_by_fixed_code() {
    let k = known();
    let rows = "\
        min discord|window Discord min\n\
        shrink spotify|window Spotify min\n\
        shrink down chrome|window Google Chrome min\n\
        spotify close|close Spotify\n\
        discord minimize|window Discord min\n\
        the min price on steam|AI\n\
        shrink the text|AI\n\
        discord closed|AI\n\
        cloes the tab|tab close\n\
        clsoe discord|close Discord\n\
        colse spotify|close Spotify\n\
        cloes steam|close Steam\n\
        clsoe the tab|tab close\n\
        i closed discord|AI\n\
        discord closes by itself|AI\n\
        close the door|AI\n\
        ugh discord is still open close it|close Discord\n\
        why is spotify still running just close it|close Spotify\n\
        bro chrome froze again kill it|kill Google Chrome\n\
        steam keeps crashing ffs close it|close Steam\n\
        what the hell why is discord not closed close it now|close Discord\n\
        why did you close discord|AI\n\
        spotify and discord are open close it|AI\n\
        i told him to close discord|AI\n\
        ami discord open korte chai|open Discord\n\
        ami spotify bondho korte chai|close Spotify\n\
        telegram ta close korte chai|close Telegram Desktop\n\
        steam ta close kore de|close Steam\n\
        ami obs bondho korte chai|close OBS Studio\n\
        discord ki bondho korte hobe|AI\n\
        ami kal steam khulbo|AI\n\
        amar spotify bhalo lage|AI\n\
        close all other tabs than this|tab close-others\n\
        close every tab except this one|tab close-others\n\
        keep only the netflix tab|tab close-all-but Netflix\n\
        just keep this tab|tab close-others\n\
        leave only the gmail tab open|tab close-all-but Gmail\n\
        keep only discord|AI\n\
        i keep only one tab open|AI\n\
        just close it|AI\n\
        open ms edge|open Microsoft Edge\n\
        close ms edge|close Microsoft Edge\n\
        kill ms edge|kill Microsoft Edge\n\
        minimise ms edge|window Microsoft Edge min\n\
        open visual code|open Visual Studio Code\n\
        open ms word|AI\n\
        open ms teams|AI\n\
        pc ta bondho koro|power shutdown\n\
        laptop ta bondho karo|power shutdown\n\
        close the pc|which This PC / Space Command\n\
        pc ta bondho koro na|AI\n\
    ";
    let bad: Vec<String> = rows
        .lines()
        .filter_map(|l| l.trim().split_once('|'))
        .filter(|(t, want)| said(t, &k) != *want)
        .map(|(t, want)| format!("{t}: want {want}, got {}", said(t, &k)))
        .collect();
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// r35p causes 3 to 6: for each, six wordings that went wrong before and four that must not change.
#[test]
fn reasons_hangs_loose_names_and_places_are_heard() {
    let k = known();
    let rows = "\
        close discord im going to bed|close Discord\n\
        open spotify for my grandson|open Spotify\n\
        i need to check my mail open chrome|open Google Chrome\n\
        close chrome i am done for today|close Google Chrome\n\
        i want to write something open notepad|open Notepad\n\
        close chrome i am done|close Google Chrome\n\
        close spotify when the song ends|AI\n\
        open discord if steam is open|AI\n\
        close chrome after the download|AI\n\
        close discord i want to open chrome|AI\n\
        this window is frozen nuke it|kill this\n\
        this window go away|close this\n\
        lose this window|close this\n\
        chrome not responding shut it|kill Google Chrome\n\
        discord is not responding get rid of it|kill Discord\n\
        turn off spotify its frozen|kill Spotify\n\
        chrome is frozen minimise it|window Google Chrome min\n\
        close the frozen tab|tab close frozen\n\
        chrome is slow close it|close Google Chrome\n\
        how do i nuke my pc|AI\n\
        open my files|open File Explorer\n\
        open windows paint|open Paint\n\
        open windows notepad|open Notepad\n\
        open the windows calculator|open Calculator\n\
        open windows settings|open Settings\n\
        start microsoft paint|open Paint\n\
        open windows|AI\n\
        open ms word|AI\n\
        open microsoft edge|open Microsoft Edge\n\
        open notepad|open Notepad\n\
        kill spotify and start it again|restart Spotify\n\
        open youtube in chrome not the app|open YouTube @Chrome/\n\
        open a private youtube window|open YouTube private\n\
        close the shopping tabs|tab shut shopping\n\
        find me a hotel on google|search Google hotel\n\
        where is dhaka on the map|search Google Maps dhaka\n\
        show paris on google maps|search Google Maps paris\n\
        close everything except discord|close all but Discord\n\
        open spotify not the app|AI\n\
        close the other tabs|tab close-others\n\
        show me the map|AI\n\
        close everything its frozen|close all\n\
        close paint im stuck|close Paint\n\
        chrome is lagging close it|close Google Chrome\n\
        dont kill this window its frozen|AI\n\
        why is this window frozen|AI\n\
        this window is not responding wait for it|AI\n\
        this window is stuck minimise it|window this min\n\
        this window is not responding close it|kill this\n\
        open chrome i need you to find me a flight|open Google Chrome + AI\n\
        open discord i need you to open spotify|open Discord ; open Spotify\n\
        open notepad i want you to write a poem|open Notepad + AI\n\
        i need you to open discord|open Discord\n\
        close discord im going to bed thank you|close Discord\n\
    ";
    let bad: Vec<String> = rows
        .lines()
        .filter_map(|l| l.trim().split_once('|'))
        .filter(|(t, want)| said(t, &k) != *want)
        .map(|(t, want)| format!("{t}: want {want}, got {}", said(t, &k)))
        .collect();
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// r39f: a profile the person has not got is never answered with another one; near names each open their own.
#[test]
fn an_unknown_profile_never_opens_another() {
    let k = Known {
        profiles: ["Home", "Work", "Night Shift", "অফিস", "Sara", "Sarah"].map(|p| format!("Chrome: {p}")).to_vec(),
        ..known()
    };
    let rows = "open youtube in my work profile|open YouTube @Chrome/Work\n\
        open youtube in my night shift profile|open YouTube @Chrome/Night Shift\n\
        open youtube in my অফিস profile|open YouTube @Chrome/অফিস\n\
        open youtube in my sara profile|open YouTube @Chrome/Sara\n\
        open youtube in my sarah profile|open YouTube @Chrome/Sarah\n\
        open youtube in my chrome profile sarah|open YouTube @Chrome/Sarah\n\
        open youtube in my chrome profile workshop|open YouTube @Chrome/workshop\n\
        open youtube in my chrome profile holiday|open YouTube @Chrome/holiday\n\
        open youtube in my chrome work profile|open YouTube @Chrome/Work\n\
        open youtube in my workshop profile|open YouTube @/workshop\n\
        open youtube in my holiday profile|open YouTube @/holiday\n\
        open youtube in my walk profile|open YouTube @/walk\n\
        open youtube in my night profile|open YouTube @/night\n\
        open youtube in my homework profile|open YouTube @/homework\n\
        open youtube in my sam profile|open YouTube @/sam\n\
        open youtube in my chrome profile homework|open YouTube @Chrome/homework\n\
        open chrome in my holiday profile|open Google Chrome @Chrome/holiday\n\
        open the workshop profile in chrome|open Google Chrome @Chrome/workshop";
    let wrong = rows.lines().map(|l| l.trim().split_once('|').unwrap()).filter(|(t, w)| said(t, &k) != *w);
    let wrong: Vec<String> = wrong.map(|(t, w)| format!("{t}: want {w}, got {}", said(t, &k))).collect();
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// "Mat" and "nahi" say no beside a Hindi verb; elsewhere they are words of a name.
#[test]
fn a_hindi_no_holds_back_only_beside_its_verb() {
    let k = known();
    for t in
        ["chrome band nahi karna", "chrome nahi kholna", "chrome band mat karo", "discord band nahi ho raha", "chrome बंद मत करो"]
    {
        assert!(held_back(t) && !matches!(heard(t, &k, None), Some(Heard::Do(_) | Heard::Then(..))), "{t}");
    }
    for t in ["play nahi milta on spotify", "search yoga mat on youtube", "chrome band karo", "chrome बंद करो"] {
        assert!(!held_back(t) && matches!(heard(t, &k, None), Some(Heard::Do(_) | Heard::Then(..))), "{t}");
    }
}

/// A word one letter off a verb that leads out to the web is that verb only when it can be no word of its own: private
/// words never leave the PC on a guess.
#[test]
fn a_guess_never_sends_the_words_out() {
    let k = known();
    let last = What::Site("youtube.com".into());
    let went = |t: &str, last: Option<&What>| heard(t, &k, last).map_or(String::new(), |h| format!("{h:?}"));
    let mut bad = vec![];
    for t in [
        "bina puche Bob delete kar do",
        "bina puche delete kar do",
        "bring the window to the front",
        "being late, tell Sam",
        "being late tell sam",
        "pay the last one",
        "pay the electricity bill",
        "plan the trip to rome",
        "pray for me",
        "fine delete it",
        "fin the letter to anna",
        "bin the letter to anna",
        "goggles for anna",
        "lockup the house",
    ] {
        for last in [None, Some(&last)] {
            let got = went(t, last);
            if ["search?q=", "results?search", "watch?v", "search:", "Site("].iter().any(|x| got.contains(x)) {
                bad.push(format!("{t} ({last:?}): {got}"));
            }
        }
    }
    // A real typo still comes to what the right spelling comes to.
    for (typed, right) in [
        ("serch youtube for cats", "search youtube for cats"),
        ("saerch youtube for lofi", "search youtube for lofi"),
        ("googl weather dhaka", "google weather dhaka"),
        ("gogle weather dhaka", "google weather dhaka"),
        ("plya music", "play music"),
        ("paly lofi", "play lofi"),
        ("bign cats", "bing cats"),
        ("opne youtube", "open youtube"),
        ("clos spotify", "close spotify"),
    ] {
        if said(typed, &k) != said(right, &k) {
            bad.push(format!("{typed}: {}, not {}", said(typed, &k), said(right, &k)));
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// The same for what closes, ends or restarts something: "quiz", "shot" and "kiel" are words of their own.
#[test]
fn a_guess_never_closes_or_ends_anything() {
    let k = known();
    let mut bad = vec![];
    for t in [
        "quiz discord",
        "quiet discord",
        "quite spotify",
        "shot discord",
        "shut-in discord",
        "kiel discord",
        "kilo discord",
        "skill discord",
        "closet spotify",
        "closer spotify",
        "clone spotify",
        "chose spotify",
        "stock discord",
        "step discord",
        "stopp discord",
        "exist discord",
        "edit notepad",
        "restarts discord",
        "quiz this",
        "shot the tab",
        "quiz it",
    ] {
        for last in [None, Some(&What::App("Discord".into()))] {
            let got = heard(t, &k, last).map_or(String::new(), |h| format!("{h:?}"));
            if ["Close", "Kill", "Stop", "Restart", "Power", "Shut"].iter().any(|x| got.contains(x)) {
                bad.push(format!("{t} ({last:?}): {got}"));
            }
        }
    }
    for (typed, right) in [
        ("clsoe discord", "close discord"),
        ("colse discord", "close discord"),
        ("clse discord", "close discord"),
        ("clos discord", "close discord"),
        ("cloes the tab", "close the tab"),
        ("qiut discord", "quit discord"),
        ("eixt discord", "exit discord"),
        ("klil discord", "kill discord"),
        ("sotp spotify", "stop spotify"),
        ("restrat discord", "restart discord"),
        ("restar discord", "restart discord"),
        ("termnate discord", "terminate discord"),
        ("opne discord", "open discord"),
    ] {
        if said(typed, &k) != said(right, &k) || said(right, &k) == "AI" {
            bad.push(format!("{typed}: {}, not {}", said(typed, &k), said(right, &k)));
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// An address opens as the person wrote it: capitals, "?", "=", "%" and "_" are part of it. Only the host is in small
/// letters, and only marks around the address are none of it.
#[test]
fn an_address_stays_as_it_was_written() {
    let k = known();
    let mut bad = vec![];
    for (text, want) in [
        ("open https://www.youtube.com/watch?v=dQw4w9WgXcQ", &["https://www.youtube.com/watch?v=dQw4w9WgXcQ"][..]),
        ("open www.youtube.com/watch?v=dQw4w9WgXcQ", &["www.youtube.com/watch?v=dQw4w9WgXcQ"]),
        ("open youtube.com/watch?v=aBcD", &["youtube.com/watch?v=aBcD"]),
        ("Open YouTube.com/watch?v=aBcD please", &["youtube.com/watch?v=aBcD"]),
        ("open https://www.dhl.example/track?id=7719384025&lang=EN", &["https://www.dhl.example/track?id=7719384025&lang=EN"]),
        ("open example.org/My%20File_1.pdf", &["example.org/My%20File_1.pdf"]),
        ("open example.org/Page.", &["example.org/Page"]),
        ("can you open example.org/Page?", &["example.org/Page"]),
        ("open example.org/Page?q=A!", &["example.org/Page?q=A"]),
        ("open \"https://example.org/Page?q=A\"", &["https://example.org/Page?q=A"]),
        ("open (example.org/Tea_(drink))", &["example.org/Tea_(drink)"]),
        ("open example.org?id=5", &["example.org?id=5"]),
        ("open example.org/A?x=1 and open youtube.com/watch?v=aB", &["example.org/A?x=1", "youtube.com/watch?v=aB"]),
        // Two that differ only in a capital.
        ("open youtube.com/watch?v=aB and open youtube.com/watch?v=AB", &["youtube.com/watch?v=aB", "youtube.com/watch?v=AB"]),
        // Said around a reason, and after one that was taken back.
        ("open youtube.com/watch?v=aBcD because i'm bored", &["youtube.com/watch?v=aBcD"]),
        ("open chrome, no, open youtube.com/watch?v=aBcD", &["youtube.com/watch?v=aBcD"]),
        ("open youtube.com/watch?v=aBcD in chrome", &["youtube.com/watch?v=aBcD"]),
        ("youtube.com/watch?v=aBcD kholo", &["youtube.com/watch?v=aBcD"]),
        // As before.
        ("open YouTube.com", &["youtube.com"]),
        ("open example dot org", &["example.org"]),
    ] {
        let sites = |o: Vec<Pc>| -> Vec<String> {
            let site = |p| if let Pc::Open { what: What::Site(s), .. } = p { Some(s) } else { None };
            o.into_iter().filter_map(site).collect()
        };
        let got = match heard(text, &k, None) {
            Some(Heard::Do(o)) => sites(o),
            h => vec![format!("{h:?}")],
        };
        if got != want {
            bad.push(format!("{text}: {got:?}"));
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// What the person asked for is judged by the whole address: another video, or one more word behind the "?", is not theirs.
#[test]
fn another_address_is_beyond_the_order() {
    let k = known();
    let site = |s: &str| Pc::Open { what: What::Site(s.into()), place: Default::default() };
    for (text, order, theirs) in [
        ("open youtube.com/watch?v=aBcD", "youtube.com/watch?v=aBcD", true),
        ("open youtube.com/watch?v=aBcD", "https://www.youtube.com/watch?v=aBcD", true),
        ("open youtube.com/watch?v=aBcD", "youtube.com/watch?v=abcd", false),
        ("open youtube.com/watch?v=aBcD", "youtube.com/watch?v=aBcD&note=4417", false),
        ("open example.org/a", "example.org/A?d=4417", false),
        ("open example.org", "example.org", true),
    ] {
        assert_eq!(beyond(text, &k, None, &site(order)).is_none(), theirs, "{text} | {order}");
    }
    let (text, other) = ("don't open youtube.com/watch?v=aB, open youtube.com/watch?v=XY", "open youtube.com/watch?v=XY");
    assert!(!not_ordered(text, other));
    assert!(not_ordered(text, "open youtube.com/watch?v=aB"));
}
