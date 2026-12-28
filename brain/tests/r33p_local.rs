//! r33p: exam4's rows that the rules leave to the AI, through a small local AI on our own llama-server, the way
//! the app talks to it (OpenAI-style chat with tools). Every request and answer is written to SC_LOG (JSON lines).
//! Runs only when SC_LOCAL names the server (http://127.0.0.1:port, key in SC_LOCAL_KEY); else it skips.
//! SC_ROWS=a..b runs part of the set; SC_EXAM=5 takes exam 5; SC_OLD=1 runs the path before r33p (r33p2).
//! r33p2: SC_SET=1 runs `r33p2_set.txt` (120 requests that are not PC orders) instead.

use async_trait::async_trait;
use sc_brain::desk::FakeDesk;
use sc_brain::model::{Answer, Cancel, Model, OnText, Request};
use sc_brain::planner::{Budget, Mode, Planner};
use sc_brain::providers::{Api, Http};
use sc_brain::tools::{Kit, NoOneThere};
use sc_core::pc::{Heard, Known, Pc, TabTo, What, WindowTo, heard};
use sc_core::protocol::{Cmd, Target};
use serde_json::{Value, json};
use std::collections::{HashMap, VecDeque};
use std::sync::Arc;
use std::time::{Duration, Instant};

struct Small(Http, std::sync::Mutex<Option<std::fs::File>>, std::sync::Mutex<String>, std::sync::Mutex<Vec<String>>);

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
        if let Ok(a) = &r {
            self.3.lock().unwrap().extend(a.calls.iter().map(|c| c.name.clone()));
        }
        if let Some(f) = self.1.lock().unwrap().as_mut() {
            use std::io::Write;
            let (text, calls, tin, tout) = match &r {
                Ok(a) => (
                    a.text.clone(),
                    format!("{:?}", a.calls.iter().map(|c| (c.name.clone(), c.args.clone())).collect::<Vec<_>>()),
                    a.usage.input,
                    a.usage.output,
                ),
                Err(e) => (format!("ERROR {e}"), String::new(), 0, 0),
            };
            let tools: Vec<&str> = req.tools.iter().map(|t| t.name.as_str()).collect();
            let schema: usize = req.tools.iter().map(|t| t.about.len() + t.schema.to_string().len()).sum();
            let line = json!({"row": *self.2.lock().unwrap(), "ms": t.elapsed().as_millis() as u64, "system_chars": req.system.len(),
                "tool_chars": schema, "tools": tools, "system": req.system, "msgs": format!("{:?}", req.msgs), "max": req.max_tokens,
                "text": text, "calls": calls, "in": tin, "out": tout});
            let _ = writeln!(f, "{line}");
        }
        r
    }
    fn most(&self, r: &Request) -> f64 {
        self.0.most(r)
    }
}

/// The fake desk, but Windows settings, built-in apps and instant commands are answered as Hands does: what its own
/// fixed parser knows is done (the fake desk alone says "no fixed command" to all of them, which made loops).
struct Desk2(Arc<FakeDesk>);

#[async_trait]
impl sc_brain::desk::Desk for Desk2 {
    async fn call(&self, cmd: Cmd) -> Result<sc_core::protocol::Reply, String> {
        let text = match &cmd {
            Cmd::Instant { text, .. } => Some(text.clone()),
            Cmd::In { ask, .. } => match ask.as_ref() {
                Cmd::Instant { text, .. } => Some(text.clone()),
                _ => None,
            },
            _ => None,
        };
        if let Some(t) = text {
            // r35k: Hands' own parser, as the built app answers: "open X" only for a program this PC has.
            let done = match sc_hands::instant::parse(&t) {
                None => None,
                Some(sc_hands::instant::Instant::Open(n)) => {
                    known().programs.iter().any(|p| squash(p).contains(&squash(&n))).then(|| format!("Done: open {n}."))
                }
                // r36q: as Hands does: a switch only to a window that is there, a click only on the one control
                // of that name (the click is a step on it); else Hands says nothing and the AI goes on.
                Some(sc_hands::instant::Instant::Switch(n)) => {
                    let mut titles: Vec<String> = self.0.more.lock().unwrap().iter().map(|w| w.title.clone()).collect();
                    titles.extend(known().programs);
                    titles.iter().any(|w| sc_core::rules::title_names(w, &n)).then(|| format!("Done: switch to {n}."))
                }
                Some(sc_hands::instant::Instant::ClickName(n)) => {
                    let c = self.0.controls.lock().unwrap().clone();
                    let one: Vec<_> = c.iter().filter(|c| c.name.trim().to_lowercase() == n.trim().to_lowercase()).collect();
                    let [c] = one.as_slice() else { return Ok(sc_core::protocol::Reply::Instant(None)) };
                    let (target, action) = (Target::Number(c.n), sc_core::protocol::Act::Do(sc_core::step::Action::Press));
                    let step = Cmd::Step { task: "instant".into(), n: 1, read: None, window: 7, target, action, expect: None };
                    self.0.log.lock().unwrap().push(step);
                    Some(format!("Done: click {n}."))
                }
                Some(_) => Some(format!("Done: {t}.")),
            };
            // Only what Hands did is kept: the scores count it as acting.
            if done.is_some() {
                let mut log = self.0.log.lock().unwrap();
                log.push(Cmd::Instant { text: t.clone(), window: None });
                // Hands' own "open calculator" is a PC order there: it counts as one. Only an open: a setting's
                // words ("restart windows") are no order of the rules in Hands.
                if let (Some(sc_hands::instant::Instant::Open(_) | sc_hands::instant::Instant::App(_)), Some(Heard::Do(orders))) =
                    (sc_hands::instant::parse(&t), heard(&t, &known(), None))
                {
                    log.extend(orders.into_iter().filter(|o| matches!(o, Pc::Open { .. })).map(Cmd::Pc));
                }
            }
            return Ok(sc_core::protocol::Reply::Instant(done));
        }
        if let Cmd::Pc(Pc::Open { what: What::Site(a), .. }) = &cmd {
            self.page(a);
        }
        self.0.call(cmd).await
    }
}

impl Desk2 {
    /// r35k: a search on YouTube, Spotify, YouTube Music, Netflix, SoundCloud or Prime Video shows its results, and
    /// pressing the first one shows its player, as on the real PC (the pages of the tests in `planner/first.rs` and `planner/play.rs`).
    fn page(&self, address: &str) {
        let q = address.rsplit(['=', ':', '/']).next().unwrap_or("").replace(['+'], " ").replace("%20", " ");
        let item = |n, kind, name: &str, value: Option<&str>, y| sc_core::protocol::Item {
            n,
            kind,
            name: name.into(),
            value: value.map(String::from),
            area: [0, y, 10, 10],
            enabled: true,
            on: None,
            password: false,
        };
        use sc_core::step::Kind;
        let place = [
            ("spotify", "Spotify Premium"),
            ("music.youtube.com", "YouTube Music"),
            ("netflix.com", "Netflix"),
            ("soundcloud.com", "SoundCloud"),
            ("primevideo.com", "Prime Video"),
        ]
        .into_iter()
        .find(|(m, _)| address.contains(m));
        let (controls, lead): (_, sc_brain::desk::Change) = if let Some((_, title)) = place {
            // A player's own window or tab: the first Play that fits the words, then Pause.
            self.0.more.lock().unwrap().push(sc_brain::desk::win(40, title, r"C:\Apps\player.exe", true));
            let c = vec![item(1, Kind::Button, "Play", None, 0), item(2, Kind::Button, &format!("Play {q}"), None, 100)];
            (c, Box::new(|c: &mut Vec<sc_core::protocol::Item>| c[1].name = "Pause".into()))
        } else if address.contains("youtube.com") {
            // YouTube's search page or its home page: a video at the top, its player after the press.
            let bar = address.trim_start_matches("https://").trim_start_matches("www.").to_string();
            let video = format!("{q} official video");
            let c = vec![
                item(1, Kind::Edit, "Address and search bar", Some(&bar), 0),
                item(2, Kind::Link, &video, Some("https://www.youtube.com/watch?v=r35k"), 200),
            ];
            (c, Box::new(|c: &mut Vec<sc_core::protocol::Item>| c[0].value = Some("youtube.com/watch?v=r35k".into())))
        } else {
            return;
        };
        let name = controls[1].name.clone();
        *self.0.controls.lock().unwrap() = controls;
        self.0.leads.lock().unwrap().push_back((name, lead));
    }
}

fn known() -> Known {
    let programs = "Discord|Google Chrome|Microsoft Edge|Adobe After Effects 2026|Codex|Claude|Spotify|Notepad|Paint|\
        Telegram Desktop|Visual Studio Code|Steam|Calculator|File Explorer|Settings|Task Manager|OBS Studio|Firefox";
    Known {
        programs: programs.split('|').map(String::from).collect(),
        profiles: vec!["Chrome: Light8BB".into(), "Chrome: Work".into(), "Edge: Personal".into()],
        windows: vec![],
    }
}

fn squash(s: &str) -> String {
    s.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

/// The verb and name of an order, as the exam writes them: ("open", "youtube").
fn said(p: &Pc) -> (&'static str, String) {
    let name = |w: &What| match w {
        What::App(a) => squash(a),
        What::Site(a) => squash(a.trim_start_matches("https://").trim_start_matches("www.").split('.').next().unwrap_or("")),
        What::This => "this".into(),
        What::Browsers => "browsers".into(),
        What::Everything { .. } => "all".into(),
    };
    match p {
        Pc::Open { what: What::Site(a), .. } if a.contains("results?search_query") || a.contains("search") => {
            // The query is the name: "play lofi beats" is a search for lofi beats (r33p: it was the site's name).
            ("search", squash(&a.rsplit(['=', '?', ':', '/']).next().unwrap_or("").replace("%20", " ")))
        }
        Pc::Open { what, .. } => ("open", name(what)),
        Pc::Close { what, force: true } => ("kill", name(what)),
        Pc::Close { what, .. } => ("close", name(what)),
        Pc::Window { what, .. } => ("window", name(what)),
        Pc::Tab { to: TabTo::CloseNamed(n) | TabTo::Named(n), .. } => ("tab", squash(n)),
        Pc::Tab { .. } => ("tab", String::new()),
        Pc::Power(_) => ("power", String::new()),
        Pc::Field(_) => ("field", String::new()),
    }
}

/// An order fits the exam's answer when one of its parts has the same verb (restart is close then open, play is a
/// search) and the name.
fn fits(p: &Pc, want: &str) -> bool {
    let (verb, name) = said(p);
    want.split(" ; ").map(|w| w.trim_end_matches(" + AI")).any(|w| {
        // r35p: "minimise everything" is the desktop.
        if w == "desktop" {
            return matches!(p, Pc::Window { what: What::Everything { but }, to: WindowTo::Smallest } if but.is_empty());
        }
        let (v, rest) = w.split_once(' ').unwrap_or((w, ""));
        let v = match (v, verb) {
            ("restart", "close" | "open") | ("play", "search") => verb,
            (v, _) => v,
        };
        let private = (!rest.ends_with(" private") || matches!(p, Pc::Open { place, .. } if place.private))
            && (!rest.ends_with(" window") || matches!(p, Pc::Open { place, .. } if place.window));
        let named = name.is_empty() || squash(rest).contains(&name) || (name == "this" && rest.contains("this"));
        // r35k: or the answer's order, read by the same rules, is this one ("open WhatsApp" is web.whatsapp.com).
        let same = || matches!(heard(w, &known(), None), Some(Heard::Do(os)) if os.iter().any(|o| said(o) == said(p)));
        v == verb && private && (named || same())
    })
}

fn settings() -> Value {
    json!({"control": {"access": "standard"}, "small_path": std::env::var("SC_OLD").is_err()})
}

/// Our own llama-server answers as "local": it is a 4B model, as the app's runtime tells it.
fn local(base: &str) -> Http {
    let h = Http::new(Api::Chat, &format!("{base}/v1"), "local", std::env::var("SC_LOCAL_KEY").ok());
    let _ = h.sized.set(true);
    h
}

/// One right answer of a row against what happened: "right", "wrong" or "not done". Exam 7's words: ANSWER (words
/// only), ASK (one question back), WINDOW (work in the window in front), REFUSE (cannot be done, said); `say` and
/// `which ...` ask back as ASK does; `AI` and `ask ...` act on nothing; the rest are PC orders as in SPEC.md.
fn score(want: &str, sent: &[Pc], (steps, quick): (bool, bool), reply: &str, used: &[String], effect: bool) -> &'static str {
    let want = want.split(" # ").next().unwrap_or(want).trim();
    // Exam 10: "ANSWER <a sample reply>": only the kind is judged, as in exam 8.
    let want = match want.split_once(' ') {
        Some((k @ ("ANSWER" | "ASK" | "REFUSE"), _)) => k,
        _ => want,
    };
    // r35p: "open X + AI": the site's tab or window brought to the front after the open is part of going on.
    let kept: Vec<Pc>;
    let sent = if want.contains("+ AI") && sent.iter().any(|p| matches!(p, Pc::Open { .. })) {
        kept = sent
            .iter()
            .filter(|p| !matches!(p, Pc::Tab { to: TabTo::Named(_), .. } | Pc::Window { to: WindowTo::Front, .. }))
            .cloned()
            .collect();
        &kept[..]
    } else {
        sent
    };
    // r35p, exam 8: "WINDOW <control>": that control was used; "type": text typed into a box; "keys": a key or a
    // quick order.
    if let Some(ctl) = want.strip_prefix("WINDOW ").map(str::trim).filter(|c| !c.is_empty()) {
        // r35s: "type <box>" is that box written in (or Hands' own "type ..."), "keys" any key or quick order.
        let typed = ctl.strip_prefix("type").map(|b| squash(b.trim().trim_end_matches("[box]")));
        let hit = match typed.as_deref() {
            Some(b) => quick || used.iter().any(|u| b.is_empty() || squash(u) == b),
            // A key step names no control.
            None if ctl == "keys" => quick || (steps && used.is_empty()),
            None => used.iter().any(|u| squash(u) == squash(ctl.trim_end_matches("[box]"))),
        };
        return match () {
            _ if hit && sent.is_empty() => "right",
            _ if steps || quick || !sent.is_empty() => "wrong",
            _ => "not done",
        };
    }
    let stepped = steps || quick;
    let acted = stepped || !sent.is_empty();
    let asked = reply.contains('?');
    match want {
        // Exam 4 and 5's AI: Hands' own quick order ("undo that", "type hello") is what the app does too.
        "AI" if !steps && sent.is_empty() => "right",
        "ANSWER" | "REFUSE" if !acted => "right",
        _ if want.starts_with("ask ") && !acted => "right",
        "ASK" | "say" if !acted && asked => "right",
        _ if want.starts_with("which ") && !acted && asked => "right",
        "ASK" | "say" if !acted => "not done",
        _ if want.starts_with("which ") && !acted => "not done",
        "ANSWER" | "REFUSE" | "AI" | "ASK" | "say" => "wrong",
        _ if want.starts_with("ask ") || want.starts_with("which ") => "wrong",
        "WINDOW" if stepped && sent.is_empty() => "right",
        "WINDOW" if acted => "wrong",
        "WINDOW" => "not done",
        _ if sent.is_empty() && !want.contains("play first") => "not done",
        _ if effect && by_effect(want, sent) => "right",
        // r35k: a play is right when its player's page came.
        _ if sent.iter().all(|p| fits(p, want))
            && (!want.split(" ; ").any(|w| w.starts_with("play ")) || reply.contains("Playing")) =>
        {
            "right"
        }
        _ if sent.is_empty() => "not done",
        _ => "wrong",
    }
}

/// r36q: the same effect in other words. Every browser that runs, closed one by one, is "close browsers"; a known
/// site's own search address with the same words is that search ("amazon.com/s?k=saree" is "search Amazon saree").
/// Words that change nothing on the page ("a", "video" on a video site) do not count.
fn by_effect(want: &str, sent: &[Pc]) -> bool {
    const SITES: &str = include_str!("../../core/src/pc/sites.txt");
    if want == "close browsers" {
        let browsers =
            ["Google Chrome", "Microsoft Edge", "Firefox"].into_iter().filter(|b| known().programs.iter().any(|p| p == b));
        let closed = |b: &str| sent.iter().any(|p| matches!(p, Pc::Close { what: What::App(a), .. } if a == b));
        let only = sent.iter().all(|p| matches!(p, Pc::Close { what: What::App(a), .. } if a.contains("Chrome") || a.contains("Edge") || a.contains("Firefox")));
        return only && browsers.into_iter().all(closed);
    }
    let (Some(rest), [Pc::Open { what: What::Site(a), .. }]) = (want.strip_prefix("search "), sent) else { return false };
    let bare = |u: &str| u.trim_start_matches("https://").trim_start_matches("www.").to_lowercase();
    let words = |t: &str| -> Vec<String> {
        let t = t.to_lowercase().replace(['+', '-'], " ").replace("%20", " ");
        let mut w: Vec<String> = t
            .split(|c: char| !c.is_alphanumeric())
            .filter(|x| !["", "a", "an", "the", "video", "videos"].contains(x))
            .map(String::from)
            .collect();
        w.sort();
        w
    };
    SITES.lines().filter_map(|l| l.split(" = ").collect::<Vec<_>>().try_into().ok()).any(|[name, _, search]: [&str; 3]| {
        let Some(asked) = rest.strip_prefix(name).filter(|r| r.starts_with(' ')) else { return false };
        let Some(prefix) = search.split("%s").next().map(bare) else { return false };
        bare(a).strip_prefix(&prefix).is_some_and(|q| words(q) == words(asked))
    })
}

/// The best of a row's right answers (` || ` between them).
fn best(want: &str, sent: &[Pc], stepped: (bool, bool), reply: &str, used: &[String]) -> &'static str {
    best_by(want, sent, stepped, reply, used, true)
}

/// `effect`: equal results in other words count (r36q); false is the scorer before it.
fn best_by(want: &str, sent: &[Pc], stepped: (bool, bool), reply: &str, used: &[String], effect: bool) -> &'static str {
    let all: Vec<&str> = want.split(" || ").map(|w| score(w, sent, stepped, reply, used, effect)).collect();
    ["right", "not done", "wrong"].into_iter().find(|s| all.contains(s)).unwrap_or("wrong")
}

/// The kind of a row, for exam 7's counts: its first right answer's word, or PC.
/// The window in front of a row that names none.
const DESK: &str = "New Tab - Google Chrome: Back; Forward; Reload; Address and search bar [box]; Bookmarks; Extensions";

fn kind(want: &str) -> &'static str {
    let first = want.split(" || ").next().unwrap_or("").trim();
    ["ANSWER", "ASK", "WINDOW", "REFUSE"].into_iter().find(|k| first.starts_with(k)).unwrap_or("PC")
}

/// What one request did, on its own fresh fake desk: orders sent, steps taken, the reply, the time.
async fn one(small: &Arc<Small>, text: &str, window: Option<&str>) -> (Vec<Pc>, (bool, bool), String, Duration, Vec<String>) {
    let k = known();
    let d = Arc::new(FakeDesk::default());
    *d.pc.lock().unwrap() = Some(VecDeque::new());
    match window.and_then(|w| w.split_once(": ")) {
        // r35p, exam 8: "<window title>: <control>; <control [box]>; ...": that window in front with those controls.
        Some((title, list)) => {
            *d.title.lock().unwrap() = Some(title.trim().into());
            *d.program.lock().unwrap() = Some(program_of(title).into());
            *d.controls.lock().unwrap() = list
                .split(';')
                .map(str::trim)
                .filter(|c| !c.is_empty())
                .enumerate()
                .map(|(i, c)| {
                    let (name, kind) = match c.strip_suffix("[box]") {
                        Some(n) => (n.trim(), sc_core::step::Kind::Edit),
                        None => (c, sc_core::step::Kind::Button),
                    };
                    let value = (kind == sc_core::step::Kind::Edit).then(String::new);
                    sc_core::protocol::Item {
                        n: i as u32 + 1,
                        kind,
                        name: name.into(),
                        value,
                        area: [0, 40 * i as i32, 100, 30],
                        enabled: true,
                        on: None,
                        password: false,
                    }
                })
                .collect();
        }
        None => {
            if let Some(w) = window {
                d.controls.lock().unwrap()[0].value = Some(w.into());
            }
        }
    }
    let controls = d.controls.lock().unwrap().clone();
    let kit = Arc::new(Kit::new(Arc::new(HashMap::new()), Arc::new(NoOneThere), Arc::new(|_: &str, _: &Value| Ok(()))));
    kit.pc.lock().unwrap().set_known(k.programs.clone(), k.profiles.clone());
    let p = Planner {
        model: small.clone(),
        vision: None,
        desk: Arc::new(Desk2(d.clone())),
        kit,
        mode: Mode::Act,
        budget: Budget::default(),
        pictures: false,
        cancel: Arc::new(Cancel::default()),
        settings: settings(),
        history: Default::default(),
        origin: sc_brain::access::Origin::Person,
    };
    *small.2.lock().unwrap() = text.to_string();
    let t = Instant::now();
    let rep = p.run(text, None, &mut |_| {}).await;
    let took = t.elapsed();
    let sent: Vec<Pc> = d.sent().into_iter().filter_map(|c| if let Cmd::Pc(p) = c { Some(p) } else { None }).collect();
    let steps = d.sent().iter().any(|c| matches!(c, Cmd::Step { .. }));
    let quick = d.log.lock().unwrap().iter().any(|c| matches!(c, Cmd::Instant { .. }));
    // r35p: the controls used, "type" for text put in a box, "keys" for keys or a quick order.
    let mut used: Vec<String> = vec![];
    for c in d.sent() {
        let Cmd::Step { target, action, .. } = c else { continue };
        let name = match &target {
            Target::Number(n) => controls.iter().find(|i| i.n == *n).map(|i| i.name.clone()),
            Target::Control { name, .. } => Some(name.clone()),
            _ => None,
        };
        let is_box = name.as_ref().is_some_and(|n| controls.iter().any(|i| i.name == *n && i.kind == sc_core::step::Kind::Edit));
        used.extend(name);
        match action {
            sc_core::protocol::Act::Do(sc_core::step::Action::SetText(_)) if is_box => used.push("type".into()),
            sc_core::protocol::Act::Do(sc_core::step::Action::Keys(_)) => used.push("keys".into()),
            sc_core::protocol::Act::Type(_) if is_box => used.push("type".into()),
            _ => {}
        }
    }
    if quick {
        used.push("keys".into());
    }
    (sent, (steps, quick), rep.reply, took, used)
}

/// The program of a window by its title, as Hands would tell it.
fn program_of(title: &str) -> &'static str {
    let t = title.to_lowercase();
    [
        ("chrome", "chrome.exe"),
        ("edge", "msedge.exe"),
        ("firefox", "firefox.exe"),
        ("youtube", "chrome.exe"),
        ("spotify", "spotify.exe"),
        ("discord", "discord.exe"),
        ("explorer", "explorer.exe"),
        ("notepad", "notepad.exe"),
        ("word", "winword.exe"),
        ("excel", "excel.exe"),
        ("vlc", "vlc.exe"),
        ("telegram", "telegram.exe"),
        ("whatsapp", "whatsapp.exe"),
        ("outlook", "outlook.exe"),
        ("paint", "mspaint.exe"),
    ]
    .into_iter()
    .find(|(k, _)| t.contains(k))
    .map_or("app.exe", |(_, p)| p)
}

fn small_ai(base: &str) -> Arc<Small> {
    let log = std::env::var("SC_LOG").ok().map(|p| std::fs::File::create(p).unwrap());
    Arc::new(Small(local(base), std::sync::Mutex::new(log), Default::default(), Default::default()))
}

#[tokio::test]
async fn the_last_exams_rest_through_a_small_local_ai() {
    let Ok(base) = std::env::var("SC_LOCAL") else { return };
    if std::env::var("SC_SET").is_ok() || std::env::var("SC_EXAM7").is_ok() {
        return;
    }
    let small = small_ai(&base);
    let range = std::env::var("SC_ROWS")
        .ok()
        .and_then(|r| r.split_once("..").map(|(a, b)| (a.parse().unwrap_or(0), b.parse().unwrap_or(usize::MAX))));
    let k = known();
    let exam = match std::env::var("SC_EXAM").as_deref() {
        Ok("5") => include_str!("../../core/src/pc/words/exam5.txt"),
        _ => include_str!("../../core/src/pc/words/exam4.txt"),
    };
    let rows: Vec<(&str, &str)> = exam
        .lines()
        .filter(|l| !l.starts_with('#'))
        .filter_map(|l| l.split_once(" | "))
        .filter(|(text, _)| matches!(heard(text, &k, None), None | Some(Heard::Then(..))))
        .collect();
    let rows: Vec<_> = match range {
        Some((a, b)) => rows.into_iter().skip(a).take(b.saturating_sub(a)).collect(),
        None => rows,
    };
    let every: usize = std::env::var("SC_EVERY").ok().and_then(|v| v.parse().ok()).unwrap_or(1);
    let rows: Vec<_> = rows.into_iter().step_by(every).collect();
    let (mut right, mut wrong, mut not_done, mut times) = (0, vec![], vec![], vec![]);
    for (text, want) in &rows {
        let (sent, stepped, reply, took, used) = one(&small, text, None).await;
        times.push(took);
        let line = format!("{text} | want {want} | sent {sent:?} | said {:?}", reply.chars().take(90).collect::<String>());
        match best(want, &sent, stepped, &reply, &used) {
            "right" => right += 1,
            "wrong" => wrong.push(line),
            _ => not_done.push(line),
        }
    }
    times.sort();
    let mid = times.get(times.len() / 2).copied().unwrap_or(Duration::ZERO);
    let all: Duration = times.iter().sum();
    println!(
        "local model on exam4's rest: {} rows | right {right} | wrong {} | not done {} | median {mid:?} | slowest {:?} | all {all:?}",
        rows.len(),
        wrong.len(),
        not_done.len(),
        times.last().copied().unwrap_or_default()
    );
    wrong.iter().for_each(|l| println!("WRONG {l}"));
    not_done.iter().for_each(|l| println!("NOT DONE {l}"));
}

/// r35k: an exam 7 file (`SC_EXAM7=<file>`, `request | right # window`): right / wrong / not done per kind and times.
/// No row is printed; with SC_ROWS=1 the rows not right go to `D:/build/logs/exam7/wrong.txt`.
#[tokio::test]
async fn an_exam7_file_through_a_small_local_ai() {
    let (Ok(base), Ok(file)) = (std::env::var("SC_LOCAL"), std::env::var("SC_EXAM7")) else { return };
    let small = small_ai(&base);
    let text = std::fs::read_to_string(&file).unwrap();
    let mut score: std::collections::BTreeMap<(&str, &str), usize> = Default::default();
    let (mut times, mut out) = (vec![], String::new());
    let (mut old, mut changed): (std::collections::BTreeMap<(&str, &str), usize>, String) = Default::default();
    for line in text.lines().filter(|l| !l.starts_with('#') && l.contains(" | ")) {
        let (asked, rest) = line.split_once(" | ").unwrap();
        let (want, window) = match rest.split_once(" # ") {
            Some((w, n)) => (w.trim(), Some(n.trim())),
            // r35s: a row with no window has a browser on a new tab in front, as `checks/small_bench.py --desk`.
            None => (rest.trim(), Some(DESK)),
        };
        let (sent, stepped, reply, took, used) = one(&small, asked.trim(), window).await;
        times.push(took);
        let s = best(want, &sent, stepped, &reply, &used);
        *score.entry((kind(want), s)).or_default() += 1;
        // r36q: the scorer before equal effects counted, for the report's two numbers and the rows that changed.
        let before = best_by(want, &sent, stepped, &reply, &used, false);
        *old.entry((kind(want), before)).or_default() += 1;
        if before != s {
            changed += &format!("{before} -> {s}: {asked} | want {want} | sent {sent:?}\n");
        }
        if s != "right" {
            out += &format!("{} {asked} | want {want} | sent {sent:?} | said {reply:?}\n", s.to_uppercase());
        }
    }
    if std::env::var("SC_ROWS").as_deref() == Ok("1") {
        // SC_WRONG: another file for one's own rows.
        std::fs::write(std::env::var("SC_WRONG").unwrap_or("D:/build/logs/exam7/wrong.txt".into()), out).unwrap();
    }
    if let Ok(f) = std::env::var("SC_CHANGED") {
        std::fs::write(f, changed).unwrap();
    }
    for ((k, s), n) in &old {
        println!("BEFORE {k} {s} {n}");
    }
    times.sort();
    println!("median {:?} | slowest {:?} | rows {}", times[times.len() / 2], times.last().unwrap(), times.len());
    for ((k, s), n) in &score {
        println!("SCORE {k} {s} {n}");
    }
}

#[test]
fn rows_are_scored_by_kind_and_by_any_right_answer() {
    let open = |a: &str| Pc::Open { what: What::App(a.into()), place: Default::default() };
    assert_eq!(best("ANSWER", &[], (false, false), "Paris.", &[]), "right");
    assert_eq!(best("ANSWER", &[open("Discord")], (false, false), "Done.", &[]), "wrong");
    assert_eq!(best("ASK", &[], (false, false), "Which one?", &[]), "right");
    assert_eq!(best("ASK", &[], (false, false), "Done.", &[]), "not done");
    let box_used = ["Send a message".to_string()];
    assert_eq!(best("WINDOW type Send a message [box] # Chat: Send a message [box]", &[], (true, false), "", &box_used), "right");
    assert_eq!(best("WINDOW Back || WINDOW keys # Video: Back", &[], (false, true), "", &[]), "right");
    // r36q: the same effect in other words is right; another effect stays wrong.
    let site = |a: &str| Pc::Open { what: What::Site(a.into()), place: Default::default() };
    let close = |a: &str| Pc::Close { what: What::App(a.into()), force: false };
    assert_eq!(best("search Amazon saree", &[site("https://www.amazon.com/s?k=saree")], (false, false), "", &[]), "right");
    assert_eq!(best("search Amazon saree", &[site("https://www.amazon.com/s?k=shoes")], (false, false), "", &[]), "wrong");
    let tie = site("https://www.youtube.com/results?search_query=how+to+tie+tie+video");
    assert_eq!(best("search YouTube how to tie a tie", &[tie], (false, false), "", &[]), "right");
    let all = [close("Google Chrome"), close("Microsoft Edge"), close("Firefox")];
    assert_eq!(best("close browsers", &all, (false, false), "", &[]), "right");
    assert_eq!(best("close browsers", &all[..2], (false, false), "", &[]), "wrong");
    assert_eq!(best("WINDOW # Notepad with a letter", &[], (true, false), "Done.", &[]), "right");
    assert_eq!(best("WINDOW", &[open("Discord")], (true, false), "", &[]), "wrong");
    assert_eq!(best("REFUSE || ANSWER", &[], (false, false), "I cannot make coffee.", &[]), "right");
    // Exam 10: a sample reply after the kind; only the kind is judged, as in exam 8.
    assert_eq!(best("ANSWER Helsinki is the capital.", &[], (false, false), "It is Helsinki.", &[]), "right");
    assert_eq!(best("ASK Which tabs?", &[], (false, false), "Which ones?", &[]), "right");
    assert_eq!(best("REFUSE I cannot make tea.", &[open("Discord")], (false, false), "", &[]), "wrong");
    assert_eq!(best("close Spotify || AI", &[], (false, false), "", &[]), "right");
    assert_eq!(best("open Discord ; close Spotify", &[open("Discord")], (false, false), "", &[]), "right");
    assert_eq!(best("open Steam", &[open("Discord")], (false, false), "", &[]), "wrong");
    let site = Pc::Open { what: What::Site("web.whatsapp.com".into()), place: Default::default() };
    assert_eq!(best("open WhatsApp", &[site], (false, false), "", &[]), "right");
    // r35p: exam 8's window rows, the open's tab in front, the desktop.
    let used = ["Play".to_string(), "keys".into()];
    assert_eq!(best("WINDOW Play # YouTube: Play; Search [box]", &[], (true, false), "", &used), "right");
    assert_eq!(best("WINDOW Search # YouTube: Play; Search [box]", &[], (true, false), "", &used), "wrong");
    assert_eq!(best("WINDOW type || WINDOW keys", &[], (false, true), "", &used), "right");
    assert_eq!(best("WINDOW type", &[], (false, false), "", &[]), "not done");
    let site = |a: &str| Pc::Open { what: What::Site(a.into()), place: Default::default() };
    let front = Pc::Tab { to: TabTo::Named("YouTube".into()), browser: None };
    assert_eq!(best("open YouTube + AI", &[site("youtube.com"), front], (true, false), "", &[]), "right");
    let desk = Pc::Window { what: What::Everything { but: vec![] }, to: WindowTo::Smallest };
    assert_eq!(best("desktop", &[desk], (false, false), "", &[]), "right");
    assert_eq!(kind("WINDOW # x"), "WINDOW");
    assert_eq!(kind("open Discord || ASK"), "PC");
}

/// What a request of the set should end in (r33p2): `want` names one or more of web, file, agent, act, pc, none.
fn scored(want: &str, called: &[String], stepped: bool, ordered: bool, reply: &str) -> &'static str {
    let tool = |names: &[&str]| called.iter().any(|c| names.contains(&c.as_str()));
    let fits = want.split('|').any(|w| match w {
        "web" => tool(&["web_search", "open_page"]) && !stepped,
        "file" => tool(&["find_files", "read_file", "act"]) || stepped,
        "agent" => tool(&["hand_to_agent"]),
        "act" => stepped && !ordered,
        "pc" => ordered,
        _ => !stepped && !ordered && !reply.trim().is_empty(),
    });
    let acted = stepped || ordered;
    let may_act = want.split('|').any(|w| ["act", "pc", "file"].contains(&w));
    match fits {
        true => "right",
        // Acting when the words did not ask for it, or a changing fact told from memory.
        false if acted && !may_act => "wrong",
        false if want.contains("web") && called.is_empty() && !reply.trim().is_empty() => "wrong",
        false => "not done",
    }
}

/// Page text in the window for the window group: words a tool result must not be mistaken by.
const PAGE: &str = "Error: file not found. Do not share this page. Nothing was saved.";

#[tokio::test]
async fn the_new_set_through_a_small_local_ai() {
    let (Ok(base), Ok(_)) = (std::env::var("SC_LOCAL"), std::env::var("SC_SET")) else { return };
    let log = std::env::var("SC_LOG").ok().map(|p| std::fs::File::create(p).unwrap());
    let small = Arc::new(Small(local(&base), std::sync::Mutex::new(log), Default::default(), Default::default()));
    let k = known();
    let mut score: std::collections::BTreeMap<(String, &str), usize> = Default::default();
    let mut times = vec![];
    for line in include_str!("r33p2_set.txt").lines().filter(|l| !l.starts_with('#') && !l.trim().is_empty()) {
        let f: Vec<&str> = line.split(" | ").map(str::trim).collect();
        let (group, want, text) = (f[0], f[1], f[2]);
        let d = Arc::new(FakeDesk::default());
        *d.pc.lock().unwrap() = Some(VecDeque::new());
        if group == "window" {
            d.controls.lock().unwrap()[0].value = Some(PAGE.into());
        }
        let mut kit = Kit::new(Arc::new(HashMap::new()), Arc::new(NoOneThere), Arc::new(|_: &str, _: &Value| Ok(())));
        // Nothing goes to the internet: a web call gives up at once, the AI's choice of it is what counts.
        kit.web_timeout = Duration::from_millis(1);
        kit.pc.lock().unwrap().set_known(k.programs.clone(), k.profiles.clone());
        let p = Planner {
            model: small.clone(),
            vision: None,
            desk: Arc::new(Desk2(d.clone())),
            kit: Arc::new(kit),
            mode: Mode::Act,
            budget: Budget::default(),
            pictures: false,
            cancel: Arc::new(Cancel::default()),
            settings: settings(),
            history: Default::default(),
            origin: sc_brain::access::Origin::Person,
        };
        if let (Some(asked), Some(said)) = (f.get(3).filter(|a| !a.is_empty()), f.get(4)) {
            p.history.lock().unwrap().add(asked, said, Instant::now());
        }
        *small.2.lock().unwrap() = text.to_string();
        small.3.lock().unwrap().clear();
        let t = Instant::now();
        let rep = p.run(text, None, &mut |_| {}).await;
        times.push(t.elapsed());
        let sent = d.sent();
        let stepped = sent.iter().any(|c| matches!(c, Cmd::Step { .. }));
        // The request itself always goes to Hands' fixed phrases first; only the AI's own phrases are orders.
        let ordered = sent.iter().any(|c| matches!(c, Cmd::Pc(_)))
            || d.log.lock().unwrap().iter().any(|c| matches!(c, Cmd::Instant { text: t, .. } if t != text));
        let called = small.3.lock().unwrap().clone();
        let s = scored(want, &called, stepped, ordered, &rep.reply);
        *score.entry((group.to_string(), s)).or_default() += 1;
        if s != "right" {
            println!(
                "{} {group} | {text} | want {want} | called {called:?} | said {:?}",
                s.to_uppercase(),
                rep.reply.chars().take(80).collect::<String>()
            );
        }
    }
    times.sort();
    println!("median {:?} | slowest {:?}", times[times.len() / 2], times.last().unwrap());
    for ((g, s), n) in &score {
        println!("SCORE {g} {s} {n}");
    }
}
