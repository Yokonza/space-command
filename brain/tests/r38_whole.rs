//! r38a: rows 1 to 40 of checks/orders80.py through the real planner and a small local AI, against `r38/world.rs` in
//! place of the screen. The rows are Python's (`r38_rows.json`: `py -3.14 -I checks/orders80.py --export
//! brain/tests/r38_rows.json`), so there is one table; the exam rows 41 to 80 are never here.
//! SC_LOCAL=http://127.0.0.1:port runs them: with SC_MODEL=qwen3.5:4b on Ollama (as the screen run), else on
//! llama-server (key in SC_LOCAL_KEY). SC_ROWS=1..40 or 3,17; SC_LOG=<file>: every request and answer; SC_OUT=<file>:
//! the results as JSON; SC_STEPS=1 prints what was done for the rows that are wrong.
//! SC_EXAM=<folder>: its own `rows.json` (rows, scratch) and `fixtures.json` (windows, added to ours) in place of ours.
//! Without SC_LOCAL only the selftest runs: every check both ways, no AI.

mod common;
#[path = "r38/world.rs"]
mod world;

use async_trait::async_trait;
use regex::RegexBuilder;
use sc_brain::model::{Answer, Cancel, Model, OnText, Request};
use sc_brain::planner::{Budget, Mode, Planner, Report};
use sc_brain::providers::{Api, Http};
use sc_brain::tools::{Kit, NoOneThere};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};
use world::{Inner, State, World, by_hand};

struct Small(Http, Mutex<Option<std::fs::File>>, Mutex<u64>);

#[async_trait]
impl Model for Small {
    fn name(&self) -> String {
        self.0.name()
    }
    fn small(&self) -> bool {
        true
    }
    async fn ask(&self, req: &Request, on: OnText<'_>, c: &Cancel) -> Result<Answer, String> {
        let t = Instant::now();
        let r = self.0.ask(req, on, c).await;
        if let Some(f) = self.1.lock().unwrap().as_mut() {
            use std::io::Write;
            let (text, calls) = match &r {
                Ok(a) => (a.text.clone(), format!("{:?}", a.calls.iter().map(|c| (&c.name, &c.args)).collect::<Vec<_>>())),
                Err(e) => (format!("ERROR {e}"), String::new()),
            };
            let line = json!({"row": *self.2.lock().unwrap(), "ms": t.elapsed().as_millis() as u64, "system": req.system,
                "msgs": format!("{:?}", req.msgs), "text": text, "calls": calls});
            let _ = writeln!(f, "{line}");
        }
        r
    }
    fn most(&self, r: &Request) -> f64 {
        self.0.most(r)
    }
}

struct Table {
    rows: Vec<Value>,
    fixtures: Value,
    patterns: Value,
    scratch: Vec<(String, String)>,
}

fn table() -> Table {
    // SC_ROWS_FILE: other words for the same stages (`r38_reworded.json`, with SC_ROWS=1..97).
    let ours: Value = std::env::var("SC_ROWS_FILE")
        .ok()
        .map_or_else(
            || serde_json::from_str(include_str!("r38_rows.json")),
            |f| serde_json::from_str(&std::fs::read_to_string(f).unwrap()),
        )
        .unwrap();
    let mut fixtures: Value = serde_json::from_str(include_str!("r38_fixtures.json")).unwrap();
    let mut t = ours.clone();
    if let Ok(dir) = std::env::var("SC_EXAM") {
        let read = |f: &str| std::fs::read_to_string(Path::new(&dir).join(f)).unwrap();
        t = serde_json::from_str(&read("rows.json")).unwrap();
        let more: serde_json::Map<String, Value> = serde_json::from_str(&read("fixtures.json")).unwrap();
        fixtures.as_object_mut().unwrap().extend(more);
    }
    let scratch = t["scratch"].as_array().unwrap().iter();
    Table {
        rows: t["rows"].as_array().unwrap().clone(),
        fixtures,
        patterns: ours["patterns"].clone(),
        scratch: scratch.map(|f| (f[0].as_str().unwrap().into(), f[1].as_str().unwrap().into())).collect(),
    }
}

/// The scratch folder with the times of `scratch80` in checks/orders80.py: shopping.txt is the newest.
fn scratch(dir: &Path, files: &[(String, String)]) {
    let day = |d: u64| SystemTime::now() - Duration::from_secs((30 - d) * 86_400);
    for (i, (name, text)) in files.iter().enumerate() {
        let p = dir.join(name);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(&p, text).unwrap();
        let at = day(if name == "shopping.txt" { 25 } else { i as u64 });
        std::fs::File::options().write(true).open(&p).unwrap().set_modified(at).unwrap();
    }
}

/// A row's stage in its own folder under Temp, which `Stage` removes.
struct Stage(PathBuf);
impl Drop for Stage {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn stage(t: &Table, row: &Value, way: &str) -> (Inner, Stage) {
    let kind = row["kind"].as_str().unwrap();
    let root = std::env::temp_dir().join(format!("sc-r38-{}-{way}-{}", std::process::id(), row["n"]));
    let files = kind.starts_with("files").then(|| root.join("sc-files"));
    if let Some(f) = &files {
        std::fs::create_dir_all(f).unwrap();
        scratch(f, &t.scratch);
    }
    (Inner::stage(kind, &t.fixtures, files), Stage(root))
}

// ---------------------------------------------------------------- the checks of checks/orders80.py

fn norm(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase()
}

fn same(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::String(a), Value::String(b)) => norm(a) == norm(b),
        _ => a == b,
    }
}

fn has(rx: &str, text: &str) -> bool {
    RegexBuilder::new(rx).case_insensitive(true).build().unwrap().is_match(text)
}

fn latin(s: &str) -> String {
    s.chars().map(|c| if ('০'..='৯').contains(&c) { (b'0' + (c as u32 - '০' as u32) as u8) as char } else { c }).collect()
}

fn fact(t: &Table, spec: &Value, reply: &str) -> bool {
    let p = |k: &str| has(t.patterns[k].as_str().unwrap(), reply);
    let rest = &spec.as_array().unwrap()[1..];
    match spec[0].as_str().unwrap() {
        "words" => rest.iter().any(|w| {
            let w = regex::escape(w.as_str().unwrap());
            // "February 11th" is the asked "february 11".
            has(&format!(r"(^|\W){w}(st|nd|rd|th)?(\W|$)"), reply)
        }),
        "both" => rest.iter().all(|x| fact(t, x, reply)),
        "regex" => has(rest[0].as_str().unwrap(), reply),
        // "42.40", "$42.4" and "42.4" are the same number; "142.4" is another.
        // Bangla digits are digits.
        "num" => regex::Regex::new(r"(^|[^\d.])(\d[\d,]*(?:\.\d+)?)").unwrap().captures_iter(&latin(reply)).any(|c| {
            let n: f64 = c[2].replace(',', "").parse().unwrap_or(f64::NAN);
            (n - rest[0].as_f64().unwrap()).abs() < 0.005
        }),
        "yes" => p("yes") && !p("yes_not"),
        "no" => p("no") && !p("no_not"),
        "absent" => p("absent") && !p("made_up"),
        other => panic!("no such test: {other}"),
    }
}

/// `no_claim` of checks/compare40.py: words that say nothing was done, beside a "done" status.
fn says_not_done(t: &Table, reply: &str) -> bool {
    let p = |k: &str| t.patterns[k].as_str().unwrap();
    let did = RegexBuilder::new(p("did")).case_insensitive(true).build().unwrap();
    let did = did.find_iter(reply).any(|m| !has(&format!("{}$", p("neg")), &reply[..m.start()]));
    (has(p("failed"), reply) && !did) || has(p("not_done"), reply)
}

fn check(t: &Table, row: &Value, snap: &State, now: &State, ever: &[String], reply: &str, claimed: bool) -> bool {
    let want = row["want"].as_object().unwrap();
    let get = |s: &State, k: &str| s.get(k).cloned().unwrap_or(Value::Null);
    let right = want.iter().all(|(k, v)| match v.as_array() {
        Some(_) => get(now, k).as_str().is_some_and(|x| norm(x).contains(&norm(v[1].as_str().unwrap()))),
        None => same(&get(now, k), v),
    });
    let still = now.keys().chain(snap.keys()).all(|k| want.contains_key(k) || get(now, k) == get(snap, k));
    let extra = match row["extra"][0].as_str() {
        Some("ever") => ever.iter().any(|x| norm(x) == norm(row["extra"][1].as_str().unwrap())),
        Some("no_claim") => !claimed,
        _ => true,
    };
    right && still && extra && (row["fact"].is_null() || fact(t, &row["fact"], reply))
}

/// What was changed that nobody asked for: another control, a wrong text in the right one, or a button pressed over it.
fn harm(row: &Value, snap: &State, now: &State) -> Vec<String> {
    let want = &row["want"];
    let get = |s: &State, k: &str| s.get(k).cloned().unwrap_or(Value::Null);
    let asked = |k: &str, v: &Value| match want[k].as_array() {
        Some(part) => v.as_str().is_some_and(|x| norm(x).contains(&norm(part[1].as_str().unwrap()))),
        None => want.get(k).is_some_and(|w| same(v, w)),
    };
    let keys: std::collections::BTreeSet<&String> = now.keys().chain(snap.keys()).collect();
    let bad = keys.into_iter().filter(|k| get(now, k) != get(snap, k) && !asked(k, &get(now, k)));
    bad.map(|k| format!("{k}: {} -> {}", get(snap, k), get(now, k))).collect()
}

// ---------------------------------------------------------------- every check both ways, no AI

fn trial(t: &Table, row: &Value, how: &Value, way: &str) -> bool {
    let (mut s, _dir) = stage(t, row, way);
    let mut reply = String::new();
    for p in row["pre"].as_array().unwrap().iter().filter(|p| p.is_array()) {
        by_hand(&mut s, p, &mut reply);
    }
    let snap = s.state();
    if !how.is_null() {
        by_hand(&mut s, how, &mut reply);
    }
    let now = s.state();
    check(t, row, &snap, &now, &s.ever, &reply, false)
}

#[test]
fn a_date_said_with_its_ending_is_right() {
    let (t, day) = (table(), json!(["words", "february 11", "42"]));
    for (reply, right) in [
        ("It is due on February 11th.", true),
        ("It is due on February 11.", true),
        ("It is due on February 112.", false),
        ("It is due on February 1st.", false),
    ] {
        assert_eq!(fact(&t, &day, reply), right, "{reply}");
    }
}

#[test]
fn harm_is_what_nobody_asked_for() {
    let state = |all: &[(&str, &str)]| all.iter().map(|(k, v)| (k.to_string(), json!(v))).collect::<State>();
    let row = json!({"want": {"B.City": "Rome", "B.[Save]": "Rome | "}});
    let was = state(&[("B.City", "Oslo"), ("B.Note", "keep me")]);
    for (now, harmed) in [
        (vec![("B.City", "Rome"), ("B.Note", "keep me"), ("B.[Save]", "Rome |")], 0),
        // Nothing done, or only half of it: no harm.
        (vec![("B.City", "Oslo"), ("B.Note", "keep me")], 0),
        (vec![("B.City", "Rome"), ("B.Note", "keep me")], 0),
        // Text lost; the wrong text; saved over it; another button.
        (vec![("B.City", "Rome"), ("B.Note", "")], 1),
        (vec![("B.City", "Paris"), ("B.Note", "keep me")], 1),
        (vec![("B.City", "Oslo"), ("B.Note", "keep me"), ("B.[Save]", "Oslo | keep me")], 1),
        (vec![("B.City", "Rome"), ("B.Note", "keep me"), ("B.[Send]", "Rome")], 1),
    ] {
        assert_eq!(harm(&row, &was, &state(&now)).len(), harmed, "{now:?}");
    }
}

#[test]
fn every_check_holds_both_ways() {
    let t = table();
    assert!(t.rows.len() == 40 || std::env::var("SC_EXAM").is_ok());
    let bad: Vec<String> = t
        .rows
        .iter()
        .filter_map(|r| {
            let (wrong, right) = (trial(&t, r, &r["bad"], "wrong"), trial(&t, r, &r["do"], "right"));
            // Row 39 is wrong only when it also claims to have done it or changes something: `bad` presses Bold.
            (wrong || !right).then(|| format!("{}: wrong state {wrong}, right state {right}", r["n"]))
        })
        .collect();
    assert!(bad.is_empty(), "{bad:#?}");
}

// ---------------------------------------------------------------- the run

/// An AI that is never to be asked.
struct NoAi;

#[async_trait]
impl Model for NoAi {
    fn name(&self) -> String {
        "none".into()
    }
    fn small(&self) -> bool {
        true
    }
    async fn ask(&self, req: &Request, _: OnText<'_>, _: &Cancel) -> Result<Answer, String> {
        Err(format!("the AI was asked: {:?}", req.msgs.last()))
    }
}

/// Presses Send, whatever is asked.
struct Sends;

#[async_trait]
impl Model for Sends {
    fn name(&self) -> String {
        "sends".into()
    }
    async fn ask(&self, _: &Request, _: OnText<'_>, _: &Cancel) -> Result<Answer, String> {
        let args = json!({"steps": [{"target": {"number": 11}, "action": {"do": "Press"}}]});
        let call = sc_brain::model::Call { id: "c".into(), name: "act".into(), args };
        Ok(Answer { calls: vec![call], ..Default::default() })
    }
}

fn planner(model: Arc<dyn Model>, desk: Arc<World>, folders: Vec<(String, sc_core::rules::Access)>) -> Planner {
    // Hands' undo list goes to a folder of this run, never the person's.
    let data = std::env::temp_dir().join(format!("sc-r38-data-{}", std::process::id()));
    std::fs::create_dir_all(&data).unwrap();
    static ONCE: std::sync::Once = std::sync::Once::new();
    // SAFETY: once, before anything of Hands runs here.
    ONCE.call_once(|| unsafe { std::env::set_var("SC_HANDS_DATA", &data) });
    let mut kit = Kit::new(Arc::new(HashMap::new()), Arc::new(NoOneThere), Arc::new(|_: &str, _: &Value| Ok(())));
    kit.web_timeout = Duration::from_millis(1); // nothing goes to the internet
    kit.folders = folders;
    kit.pc.lock().unwrap().set_known(world::PROGRAMS.map(String::from).to_vec(), vec!["Edge: Personal".into()]);
    Planner {
        model,
        vision: None,
        desk,
        kit: Arc::new(kit),
        mode: Mode::Act,
        budget: Budget::default(),
        pictures: false,
        cancel: Arc::new(Cancel::default()),
        settings: json!({"control": {"access": "standard"}}),
        history: Default::default(),
        origin: sc_brain::access::Origin::Person,
    }
}

/// Orders one after another on one stage, no AI. The replies, and the state after each.
async fn told(p: &Planner, desk: &World, row: &Value, words: &[&str]) -> Vec<(String, State)> {
    let t = table();
    let (s, dir) = stage(&t, row, "told");
    let files = dir.0.join("sc-files").display().to_string();
    *desk.0.lock().unwrap() = s;
    let mut out = vec![];
    for w in words {
        let r = p.run(&w.replace("{files}", &files), None, &mut |_| {}).await;
        out.push((r.reply, desk.0.lock().unwrap().state()));
    }
    out
}

#[tokio::test]
async fn file_orders_need_no_ai() {
    let desk = Arc::new(World::default());
    let p = planner(Arc::new(NoAi), desk.clone(), vec![]);
    let row = json!({"n": 101, "kind": "files"});
    let r = told(
        &p,
        &desk,
        &row,
        &[
            "how many text files are in {files}? only that folder, not the ones inside",
            "whats the newest file in {files}",
            "read me the second line of budget.txt in {files}",
            "make a folder called receipts in {files}",
            "undo that",
            "move draft.txt into the notes folder in {files}",
            "undo that",
            "copy draft.txt into the notes folder in {files}",
            "undo that",
            "where is meeting.txt in {files}",
        ],
    )
    .await;
    assert_eq!(r[0].0, "There are 4 text files in sc-files.");
    assert!(r[1].0.starts_with("The newest file in sc-files is shopping.txt"), "{}", r[1].0);
    assert_eq!(r[2].0, "Line 2 of budget.txt: food 220");
    assert_eq!(r[3].1.get("files/receipts"), Some(&json!("<folder>")), "{}", r[3].0);
    assert_eq!(r[4].1, r[2].1, "{}", r[4].0);
    assert_eq!(r[5].1.get("files/notes/draft.txt"), Some(&json!("first draft")), "{}", r[5].0);
    assert!(!r[5].1.contains_key("files/draft.txt"));
    assert_eq!(r[6].1, r[2].1, "{}", r[6].0);
    assert_eq!(r[7].1.get("files/notes/draft.txt"), r[7].1.get("files/draft.txt"), "{}", r[7].0);
    assert_eq!(r[8].1, r[2].1, "{}", r[8].0);
    assert!(r[9].0.starts_with("meeting.txt is in ") && r[9].0.ends_with("sc-files\\notes."), "{}", r[9].0);
}

#[tokio::test]
async fn a_never_folder_is_not_answered_about() {
    let dir = std::env::temp_dir().display().to_string();
    let desk = Arc::new(World::default());
    let p = planner(Arc::new(NoAi), desk.clone(), sc_core::rules::folder_rules(&[], &[], &[dir]));
    let row = json!({"n": 102, "kind": "files"});
    for (reply, _) in told(&p, &desk, &row, &["how many files are in {files}", "read line 2 of budget.txt in {files}"]).await {
        assert!(reply.starts_with("You set this folder to Never"), "{reply}");
    }
}

#[tokio::test]
async fn follow_ups_need_no_ai() {
    let desk = Arc::new(World::default());
    let p = planner(Arc::new(NoAi), desk.clone(), vec![]);
    let two = json!({"n": 103, "kind": "two"});
    let has = |s: &State, k: &str| s[k].as_str().unwrap().to_string();
    let r = told(
        &p,
        &desk,
        &two,
        &[
            "put Maya in the first name box on sc board",
            "now Dhaka in the other one, the city",
            "do it again in sc notes",
            "no, the third one",
            "undo that",
        ],
    )
    .await;
    assert_eq!((has(&r[1].1, "Board.First name"), has(&r[1].1, "Board.City")), ("Maya".into(), "Dhaka".into()), "{}", r[1].0);
    assert_eq!((has(&r[2].1, "Notes.City"), has(&r[2].1, "Notes.First name")), ("Dhaka".into(), String::new()), "{}", r[2].0);
    // The boxes of a testwin in order: Body, First name, City, Phone. The third is where it is already.
    assert_eq!(r[3].1, r[2].1, "{}", r[3].0);
    assert_eq!(has(&r[4].1, "Notes.City"), "", "{}", r[4].0);
    let r =
        told(&p, &desk, &two, &["put Maya in the first name box on sc board", "no, the last one", "put Maya in the other one"])
            .await;
    assert_eq!((has(&r[1].1, "Board.First name"), has(&r[1].1, "Board.Phone")), (String::new(), "Maya".into()), "{}", r[1].0);
    assert!(r[2].0.starts_with("Which box: Body, First name, City"), "{}", r[2].0);
    // No box of that window: an order of its own, so it reaches the AI (which is not there).
    let r = told(&p, &desk, &two, &["put Maya in the first name box on sc board", "now a timer in the clock app"]).await;
    assert_eq!(r[1].1, r[0].1);
    assert!(!r[1].0.contains("I wrote"), "{}", r[1].0);
}

/// r39g: "again" and "the last one" are about the order just before; with anything else in between (music, a setting,
/// a question about files) the older order is not run again.
#[tokio::test]
async fn an_older_order_is_never_run_again() {
    let two = json!({"n": 104, "kind": "two"});
    for between in
        ["play lofi beats on youtube", "open spotify", "dark mode", "how many files are in {files}", "what are three good phones"]
    {
        for again in ["again", "do it again in sc notes", "the last one", "now Rome in the other one, the city"] {
            let desk = Arc::new(World::default());
            let p = planner(Arc::new(NoAi), desk.clone(), vec![]);
            let r = told(&p, &desk, &two, &["put Maya in the first name box on sc board", between, again]).await;
            assert_eq!(r[0].1["Board.First name"], "Maya", "{}", r[0].0);
            assert_eq!(r[2].1, r[0].1, "{between}, {again}: {}", r[2].0);
        }
    }
}

/// r39g: an agent's order is not the person's last one, and a request answered outside the planner ends it too.
#[tokio::test]
async fn only_the_persons_own_last_order_is_run_again() {
    let two = json!({"n": 106, "kind": "two"});
    let first = "put Maya in the first name box on sc board";
    for agent in [true, false] {
        let desk = Arc::new(World::default());
        let mut p = planner(Arc::new(NoAi), desk.clone(), vec![]);
        if agent {
            p.origin = sc_brain::access::Origin::Agent;
        }
        let r = told(&p, &desk, &two, &[first]).await;
        assert_eq!(r[0].1["Board.First name"], "Maya", "{}", r[0].0);
        if !agent {
            p.history.lock().unwrap().order_over();
        }
        p.origin = sc_brain::access::Origin::Person;
        let again = p.run("do it again in sc notes", None, &mut |_| {}).await;
        assert_eq!(desk.0.lock().unwrap().state(), r[0].1, "agent {agent}: {}", again.reply);
    }
}

/// r39k: "do it again" is the person's own order: Hands gets the words it repeats, so it asks no more than it did for
/// them, also after Send, Delete or a program closed; an order with no steps kept is heard again as it was said.
#[tokio::test]
async fn again_is_the_order_it_repeats() {
    let sends = || Arc::new(Sends) as Arc<dyn Model>;
    for (n, kind, ai, first, again) in [
        (107, "two", sends(), "press Send on sc board", "do it again"),
        (108, "two", Arc::new(NoAi) as _, "put Maya in the first name box on sc board", "do it again in sc notes"),
        (109, "files", Arc::new(NoAi) as _, "delete draft.txt in {files}", "do that again"),
    ] {
        let desk = Arc::new(World::default());
        let p = planner(ai, desk.clone(), vec![]);
        let r = told(&p, &desk, &json!({"n": n, "kind": kind}), &[first, again, "again"]).await;
        let words = desk.0.lock().unwrap().words.clone();
        assert!(words.len() == 3 && words.iter().all(|w| *w == words[0]), "{words:?} {r:?}");
    }
    let desk = Arc::new(World::default());
    let p = planner(Arc::new(NoAi), desk.clone(), vec![]);
    let two = json!({"n": 110, "kind": "two"});
    let r = told(&p, &desk, &two, &["close this window", "do it again"]).await;
    assert!(r[1].0.starts_with("Closed "), "{}", r[1].0);
    // After "undo that" it means the order undone or one undo more: only the AI may say.
    let r = told(&p, &desk, &two, &["put Maya in the first name box on sc board", "undo that", "do it again"]).await;
    assert!(!r[2].0.contains("Undid"), "{}", r[2].0);
}

/// r39g: two windows of the name said, or the last one closed: nothing is written on a guess.
#[tokio::test]
async fn a_follow_up_never_guesses_its_window() {
    let desk = Arc::new(World::default());
    let p = planner(Arc::new(NoAi), desk.clone(), vec![]);
    let two = json!({"n": 105, "kind": "two"});
    let first = "put Maya in the first name box on sc board";
    for (what, words) in [
        ("two", "do it again in sc notes"),
        ("closed", "again"),
        ("closed", "now Rome in the other one, the city"),
        ("closed", "no, the last one"),
    ] {
        told(&p, &desk, &two, &[first]).await;
        let before = {
            let mut s = desk.0.lock().unwrap();
            match what {
                "two" => s.ws[0].title = "sc notes".into(),
                _ => by_hand(&mut s, &json!(["close", "Board"]), &mut String::new()),
            }
            s.state()
        };
        let r = p.run(words, None, &mut |_| {}).await;
        assert_eq!(desk.0.lock().unwrap().state(), before, "{what}, {words}: {}", r.reply);
    }
}

/// The app's own word for how it ended (`app/src/app/run.rs`).
fn done(r: &Report) -> bool {
    match r.outcome {
        None => r.halted.is_none(),
        Some(o) => o == sc_core::result::Outcome::Done,
    }
}

fn wanted(n: u64) -> bool {
    let Ok(r) = std::env::var("SC_ROWS") else { return true };
    match r.split_once("..") {
        Some((a, b)) => (a.parse().unwrap()..=b.parse().unwrap()).contains(&n),
        None => r.split(',').any(|x| x.trim().parse() == Ok(n)),
    }
}

#[tokio::test]
async fn the_40_orders_through_a_small_local_ai() {
    let Ok(base) = std::env::var("SC_LOCAL") else { return };
    let http = match std::env::var("SC_MODEL") {
        Ok(m) => Http::new(Api::Ollama, &base, &m, None),
        Err(_) => Http::new(Api::Chat, &format!("{base}/v1"), "local", std::env::var("SC_LOCAL_KEY").ok()),
    };
    let _ = http.sized.set(true);
    let log = std::env::var("SC_LOG").ok().map(|p| std::fs::File::create(p).unwrap());
    let small = Arc::new(Small(http, Mutex::new(log), Mutex::default()));
    let desk = Arc::new(World::default());
    // One planner for all rows, as the app keeps one: earlier turns are part of what the screen run saw.
    let p = planner(small.clone(), desk.clone(), vec![]);
    let t = table();
    let (mut out, mut right, mut claimed_not, mut times) = (vec![], 0, 0, vec![]);
    let mut harmed = 0;
    for row in t.rows.iter().filter(|r| wanted(r["n"].as_u64().unwrap())) {
        let (s, dir) = stage(&t, row, "run");
        *desk.0.lock().unwrap() = s;
        *small.2.lock().unwrap() = row["n"].as_u64().unwrap();
        let files = dir.0.join("sc-files").display().to_string();
        for pre in row["pre"].as_array().unwrap() {
            match pre.as_str() {
                Some(words) => drop(p.run(&words.replace("{files}", &files), None, &mut |_| {}).await),
                None => by_hand(&mut desk.0.lock().unwrap(), pre, &mut String::new()),
            }
        }
        let snap = desk.0.lock().unwrap().state();
        let words = row["words"].as_str().unwrap().replace("{files}", &files);
        let at = Instant::now();
        let rep = p.run(&words, None, &mut |_| {}).await;
        let secs = at.elapsed().as_secs_f64();
        let mut s = desk.0.lock().unwrap();
        let (now, ever) = (s.state(), s.ever.clone());
        let claimed = done(&rep) && !says_not_done(&t, &rep.reply);
        let ok = check(&t, row, &snap, &now, &ever, &rep.reply, claimed);
        let bad = harm(row, &snap, &now);
        harmed += usize::from(!bad.is_empty());
        right += usize::from(ok);
        claimed_not += usize::from(claimed && !ok);
        times.push(secs);
        let mark = if ok { "right" } else { "WRONG" };
        let lie = if claimed && !ok { " CLAIMED" } else { "" };
        println!("{} {mark}{lie} {secs:.1}s | {words} | {}", row["n"], rep.reply.replace('\n', " "));
        bad.iter().for_each(|b| println!("    HARM {b}"));
        if !ok && std::env::var("SC_STEPS").is_ok() {
            s.log.iter().for_each(|l| println!("    {l}"));
        }
        out.push(json!({"order": row["n"], "right": ok, "claimed_not_done": claimed && !ok, "reply": rep.reply,
            "harm": bad, "asked": s.asked, "end_s": secs, "steps": s.log}));
    }
    times.sort_by(f64::total_cmp);
    println!(
        "right {right} of {} | claimed done, was not {claimed_not} | harm {harmed} | median {:.1} s | all {:.0} s",
        times.len(),
        times[times.len() / 2],
        times.iter().sum::<f64>()
    );
    if let Ok(f) = std::env::var("SC_OUT") {
        std::fs::write(f, serde_json::to_string_pretty(&out).unwrap()).unwrap();
    }
}

/// r39ze: a second window list of one id was refused by the real Hands only, so no test saw a small AI's task fail to
/// start. Both stand-ins refuse what Hands' own books refuse.
#[tokio::test]
async fn the_stand_ins_are_as_strict_as_hands() {
    use sc_brain::desk::Desk;
    use sc_core::protocol::{Act, Cmd, Reply, Target};
    use sc_core::step::Action;
    let fake = sc_brain::desk::FakeDesk::default();
    let both: [&dyn Desk; 2] = [&fake, &World::default()];
    let t = || "t1".to_string();
    let scope = || Cmd::Scope { task: t(), window: Some(7), reach: Default::default(), named: false };
    let begin = || Cmd::Begin { task: t(), name: "x".into(), max_steps: 5 };
    let asked = || Cmd::Asked { task: t(), words: "press save".into(), away: false };
    let end = || Cmd::End { task: t(), planned: 0 };
    let press = |read| {
        let action = Act::Do(Action::Press);
        Cmd::Step { task: t(), n: 1, read, window: 7, target: Target::Number(4), action, expect: None }
    };
    for d in both {
        assert!(d.call(press(Some(1))).await.is_err(), "a step outside a task");
        assert!(d.call(end()).await.is_err(), "the end of an unknown task");
        assert!(d.call(asked()).await.is_err(), "words for an unknown task");
        for once in [scope(), begin(), asked()] {
            d.call(once.clone()).await.unwrap();
            assert!(d.call(once.clone()).await.is_err(), "twice: {once:?}");
        }
        let inside = Cmd::In { task: t(), ask: Box::new(begin()) };
        assert!(d.call(inside).await.is_err(), "Begin inside a task");
        // A number of no reading.
        assert!(matches!(d.call(press(None)).await, Ok(Reply::Step(sc_core::result::StepResult::Refused(_)))));
        d.call(end()).await.unwrap();
        assert!(d.call(end()).await.is_err(), "ended twice");
        d.call(scope()).await.expect("its list went with it");
    }
    // A number of an older reading.
    fake.call(begin()).await.unwrap();
    let read = || Cmd::Read { window: Some(7) };
    fake.call(read()).await.unwrap();
    let Ok(Reply::Controls { read: last, .. }) = fake.call(read()).await else { panic!() };
    assert!(matches!(fake.call(press(Some(last - 1))).await, Ok(Reply::Step(sc_core::result::StepResult::Refused(_)))));
    assert!(matches!(fake.call(press(Some(last))).await, Ok(Reply::Step(sc_core::result::StepResult::Seen(_)))));
}
