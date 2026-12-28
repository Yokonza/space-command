//! r33g: the wordings of the last exam (exam4) that the rules leave to the AI, through a small local AI
//! (qwen3.5:4b) with the `pc` tool: how many end right, wrong and not done, and the time. Runs only when SC_OLLAMA
//! names our second Ollama (http://127.0.0.1:11435); else it skips.

use async_trait::async_trait;
use sc_brain::desk::FakeDesk;
use sc_brain::model::{Answer, Cancel, Model, OnText, Request};
use sc_brain::planner::{Budget, Mode, Planner};
use sc_brain::providers::{Api, Http};
use sc_brain::tools::{Kit, NoOneThere};
use sc_core::pc::{Heard, Known, Pc, TabTo, What, heard};
use sc_core::protocol::Cmd;
use serde_json::{Value, json};
use std::collections::{HashMap, VecDeque};
use std::sync::Arc;
use std::time::{Duration, Instant};

struct Small(Http);

#[async_trait]
impl Model for Small {
    fn name(&self) -> String {
        self.0.name()
    }
    fn small(&self) -> bool {
        true
    }
    async fn ask(&self, req: &Request, on: OnText<'_>, c: &Cancel) -> Result<Answer, String> {
        self.0.ask(req, on, c).await
    }
    fn most(&self, r: &Request) -> f64 {
        self.0.most(r)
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
            ("search", name(&What::Site(a.clone())))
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
        let (v, rest) = w.split_once(' ').unwrap_or((w, ""));
        let v = match (v, verb) {
            ("restart", "close" | "open") | ("play", "search") => verb,
            (v, _) => v,
        };
        v == verb && (name.is_empty() || squash(rest).contains(&name) || (name == "this" && rest.contains("this")))
    })
}

#[tokio::test]
async fn the_last_exams_rest_through_a_small_local_ai() {
    let Ok(base) = std::env::var("SC_OLLAMA") else { return };
    let k = known();
    let rows: Vec<(&str, &str)> = include_str!("../../core/src/pc/words/exam4.txt")
        .lines()
        .filter(|l| !l.starts_with('#'))
        .filter_map(|l| l.split_once(" | "))
        .filter(|(text, _)| matches!(heard(text, &k, None), None | Some(Heard::Then(..))))
        .collect();
    let (mut right, mut wrong, mut not_done, mut times) = (0, vec![], vec![], vec![]);
    for (text, want) in &rows {
        let d = Arc::new(FakeDesk::default());
        *d.pc.lock().unwrap() = Some(VecDeque::new());
        let kit = Arc::new(Kit::new(Arc::new(HashMap::new()), Arc::new(NoOneThere), Arc::new(|_: &str, _: &Value| Ok(()))));
        kit.pc.lock().unwrap().set_known(k.programs.clone(), k.profiles.clone());
        let p = Planner {
            model: Arc::new(Small(Http::new(Api::Ollama, &base, "qwen3.5:4b", None))),
            vision: None,
            desk: d.clone(),
            kit,
            mode: Mode::Act,
            budget: Budget::default(),
            pictures: false,
            cancel: Arc::new(Cancel::default()),
            settings: json!({"control": {"access": "standard"}}),
            history: Default::default(),
            origin: sc_brain::access::Origin::Person,
        };
        p.model.warm().await;
        let t = Instant::now();
        let rep = p.run(text, None, &mut |_| {}).await;
        times.push(t.elapsed());
        let sent: Vec<Pc> = d.sent().into_iter().filter_map(|c| if let Cmd::Pc(p) = c { Some(p) } else { None }).collect();
        let stepped = d.sent().iter().any(|c| matches!(c, Cmd::Step { .. }));
        let line = format!("{text} | want {want} | sent {sent:?} | said {:?}", rep.reply.chars().take(90).collect::<String>());
        let orders_wanted = *want != "AI" && !want.starts_with("ask ");
        match (orders_wanted, sent.is_empty()) {
            (false, true) if !stepped => right += 1,
            (false, _) => wrong.push(line),
            (true, true) => not_done.push(line),
            (true, false) if sent.iter().all(|p| fits(p, want)) => right += 1,
            (true, false) => wrong.push(line),
        }
    }
    times.sort();
    let mid = times.get(times.len() / 2).copied().unwrap_or(Duration::ZERO);
    let all: Duration = times.iter().sum();
    println!(
        "qwen3.5:4b on exam4's rest: {} rows | right {right} | wrong {} | not done {} | median {mid:?} | slowest {:?} | all {all:?}",
        rows.len(),
        wrong.len(),
        not_done.len(),
        times.last().copied().unwrap_or_default()
    );
    wrong.iter().for_each(|l| println!("WRONG {l}"));
    not_done.iter().for_each(|l| println!("NOT DONE {l}"));
}
