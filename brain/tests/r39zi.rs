//! r39zi: each kind of order from the starts of a real PC that our stand-in never had: no window open, Space Command's
//! own window in front, a window in front that cannot be read, and one the owner blocked.

use async_trait::async_trait;
use sc_brain::desk::{Desk, FakeDesk, win};
use sc_brain::model::{Answer, Call, Cancel, Model, OnText, Request};
use sc_brain::planner::{Budget, Mode, Planner, Report, Update};
use sc_brain::tools::{Kit, NoOneThere};
use sc_core::protocol::{Act, Cmd, Reply};
use sc_core::step::{Action, WindowAction};
use serde_json::{Value, json};
use std::collections::{HashMap, VecDeque};
use std::sync::atomic::Ordering::SeqCst;
use std::sync::{Arc, Mutex};

#[derive(Clone, Copy, Debug, PartialEq)]
enum Start {
    Nothing,
    Ours,
    Unreadable,
    Blocked,
}
use Start::*;

/// Paint (9) is in front and Notepad (7) behind, as each start has them. Hands' own answers for the rest.
struct Real(Arc<FakeDesk>, Start);

impl Real {
    fn shown(&self, r: Reply) -> Reply {
        let Reply::Windows(mut ws) = r else { return r };
        ws.sort_by_key(|w| w.window != 9);
        for w in ws.iter_mut().filter(|w| w.window == 9) {
            match self.1 {
                Blocked => w.title = "a blocked window of mspaint.exe".into(),
                Unreadable => w.administrator = true,
                _ => {}
            }
        }
        Reply::Windows(if self.1 == Nothing { vec![] } else { ws })
    }

    fn refused(&self, cmd: &Cmd) -> Option<String> {
        let Cmd::Read { window } = cmd else { return None };
        match (self.1, window) {
            (Nothing, _) | (_, None) => Some("name the window to use".into()),
            (Unreadable, Some(9)) => Some("the window did not answer".into()),
            (Blocked, Some(9)) => Some("this window is private: you blocked its program, or a password is being typed".into()),
            _ => None,
        }
    }
}

#[async_trait]
impl Desk for Real {
    async fn call(&self, cmd: Cmd) -> Result<Reply, String> {
        let inner = if let Cmd::In { ask, .. } = &cmd { ask } else { &cmd };
        // A window brought to the front takes our own window's place.
        if matches!(inner, Cmd::Step { action: Act::Do(Action::Window(WindowAction::Front)), .. }) {
            self.0.ours_in_front.store(false, SeqCst);
        }
        if let Some(why) = self.refused(inner) {
            return Err(why);
        }
        if let Cmd::Instant { text, .. } = inner
            && text.contains("volume")
        {
            let _ = self.0.call(cmd.clone()).await;
            return Ok(Reply::Instant(Some("Volume is 30.".into())));
        }
        Ok(self.shown(self.0.call(cmd).await?))
    }
}

struct Small(Mutex<VecDeque<Answer>>);

#[async_trait]
impl Model for Small {
    fn name(&self) -> String {
        "small".into()
    }
    fn small(&self) -> bool {
        true
    }
    async fn ask(&self, _: &Request, _: OnText<'_>, _: &Cancel) -> Result<Answer, String> {
        self.0.lock().unwrap().pop_front().ok_or("asked once too often".into())
    }
    fn most(&self, _: &Request) -> f64 {
        0.0
    }
}

fn say(text: impl Into<String>) -> Answer {
    Answer { text: text.into(), cost: Some(0.0), ..Default::default() }
}

fn call(name: &str, args: Value) -> Answer {
    Answer { calls: vec![Call { id: "1".into(), name: name.into(), args }], ..say("") }
}

/// The order said from this start: the report, what Hands was sent, and the schedules asked for.
async fn run(start: Start, said: &str, answers: Vec<Answer>) -> (Report, Vec<Cmd>, usize) {
    run_as(sc_brain::access::Origin::Person, "standard", start, said, answers).await
}

async fn run_as(
    origin: sc_brain::access::Origin,
    access: &str,
    start: Start,
    said: &str,
    answers: Vec<Answer>,
) -> (Report, Vec<Cmd>, usize) {
    let d = Arc::new(FakeDesk::default());
    *d.pc.lock().unwrap() = Some(VecDeque::new());
    d.paint_in_front.store(true, SeqCst);
    d.ours_in_front.store(start == Ours, SeqCst);
    d.more.lock().unwrap().extend((start == Ours).then(|| win(40, "Radio", "radio.exe", false)));
    let kit = Kit::new(Arc::new(HashMap::new()), Arc::new(NoOneThere), Arc::new(|_: &str, _: &Value| Ok(())));
    kit.pc.lock().unwrap().set_known(["Notepad", "Discord", "Paint"].map(String::from).to_vec(), vec![]);
    let p = Planner {
        model: Arc::new(Small(Mutex::new(answers.into()))),
        vision: None,
        desk: Arc::new(Real(d.clone(), start)),
        kit: Arc::new(kit),
        mode: Mode::Act,
        budget: Budget::default(),
        pictures: false,
        cancel: Arc::new(Cancel::default()),
        settings: json!({"control": {"access": access}}),
        history: Default::default(),
        origin,
    };
    let mut schedules = 0;
    let rep = p
        .run(said, None, &mut |u| {
            if let Update::Schedule(_, done) = u {
                schedules += 1;
                let _ = done.set("Saved.".into());
            }
        })
        .await;
    (rep, d.sent(), schedules)
}

/// The small AI's word that the question is not about the window.
fn not_here() -> Answer {
    say(json!({"from": "", "found": "other", "answer": "", "value": "", "sum": ""}).to_string())
}

/// 0.0.5: the window behind our bar was read, then the AI chose a search. In Full it runs when the site and every word of it
/// are the person's own: nothing of the window can be in it. One word from anywhere else, and it is left out as before.
#[tokio::test]
async fn a_search_of_their_own_words_runs_in_full() {
    use sc_brain::access::Origin;
    let said = "what does youtube have on rye bread";
    for (origin, access, site, words, runs) in [
        (Origin::Person, "full", "YouTube", "rye bread", 1),
        (Origin::Person, "full", "YouTube", "bread", 1),
        // "Pencil" stands in the window only.
        (Origin::Person, "full", "YouTube", "rye bread Pencil", 0),
        (Origin::Person, "full", "Reddit", "rye bread", 0),
        (Origin::Person, "standard", "YouTube", "rye bread", 0),
        (Origin::Schedule, "full", "YouTube", "rye bread", 0),
        (Origin::Agent, "full", "YouTube", "rye bread", 0),
    ] {
        let search = json!({"outcome": "do", "orders": [{"action": "search", "target": site, "words": words}]});
        let (r, sent, _) = run_as(origin, access, Ours, said, vec![not_here(), say(search.to_string()), say("There.")]).await;
        assert!(sent.iter().any(|c| matches!(c, Cmd::Read { .. })), "the window was read");
        assert_eq!(pc(&sent), runs, "{origin:?} {access} {site} {words}: {} {:?}", r.reply, r.halted);
    }
}

type Check = fn(&Report, &[Cmd], usize) -> bool;

fn pc(sent: &[Cmd]) -> usize {
    sent.iter().filter(|c| matches!(c, Cmd::Pc(_))).count()
}

fn on_disk(sent: &[Cmd]) -> usize {
    sent.iter().filter(|c| matches!(c, Cmd::Step { action: Act::Do(Action::File(_)), .. })).count()
}

/// The file orders name a folder of their own, so nothing real is near.
fn folder() -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!("sc-r39zi-{}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    std::fs::write(d.join("a.txt"), "one").unwrap();
    d
}

#[tokio::test]
async fn an_order_that_needs_no_window_is_done_from_every_start() {
    let dir = folder();
    let (file, new) = (dir.join("a.txt").display().to_string(), dir.join("n.txt").display().to_string());
    let decided = |v: Value| say(v.to_string());
    let more = || say(json!({"outcome": "more"}).to_string());
    let search = json!({"outcome": "do", "orders": [{"action": "search", "target": "YouTube", "words": "bread"}]});
    let other = say(json!({"steps": [{"do": "other"}]}).to_string());
    let called = say(json!({"steps": [{"do": "rename", "file": "a.txt", "name": "b.txt"}]}).to_string());
    let rows: Vec<(String, Vec<Answer>, Check)> = vec![
        (format!("rename {file} to b.txt"), vec![], |_, s, _| on_disk(s) == 1),
        (format!("delete {file}"), vec![], |_, s, _| on_disk(s) == 1),
        (
            format!("make a file {new} that says milk"),
            vec![other, more(), call("write_file", json!({"path": new, "text": "milk"})), say("Written.")],
            |_, s, _| on_disk(s) == 1,
        ),
        (format!("from today a.txt in {} is called b.txt", dir.display()), vec![called.clone()], |_, s, _| on_disk(s) == 1),
        (format!("open discord and rename {file} to b.txt"), vec![called], |_, s, _| pc(s) == 1 && on_disk(s) == 1),
        (format!("rename {file} to b.txt and open discord"), vec![], |_, s, _| pc(s) == 1 && on_disk(s) == 1),
        (
            format!("rename {file} to b.txt and remind me to call Sam at 5"),
            vec![more(), call("schedule", json!({"what": "call Sam", "when": "17:00"})), say("I will remind you at 5.")],
            |_, s, n| n == 1 && on_disk(s) == 1,
        ),
        ("search youtube for bread".into(), vec![], |_, s, _| pc(s) == 1),
        ("what does youtube have on bread".into(), vec![decided(search), say("There.")], |_, s, _| pc(s) == 1),
        ("open discord".into(), vec![], |_, s, _| pc(s) == 1),
        ("close discord".into(), vec![], |_, s, _| pc(s) == 1),
        ("show the desktop".into(), vec![], |_, s, _| pc(s) == 1),
        ("set the volume to 30".into(), vec![], |r, _, _| r.reply.contains("30")),
        (
            "remind me to call Sam at 5".into(),
            vec![more(), call("schedule", json!({"what": "call Sam", "when": "17:00"})), say("I will remind you at 5.")],
            |_, _, n| n == 1,
        ),
        (
            "put lunch with Sam on my calendar on Friday at 1".into(),
            vec![more(), say("Your calendar is not connected.")],
            |r, _, _| r.reply.contains("not connected"),
        ),
        ("add milk to my shopping list".into(), vec![more(), say("Which list do you mean?")], |r, _, _| {
            r.reply.contains("Which list")
        }),
        (
            "how tall is mount everest".into(),
            vec![say(json!({"outcome": "answer"}).to_string()), say("It is 8849 m tall.")],
            |r, _, _| r.reply.contains("8849"),
        ),
        (
            "what is the weather this week".into(),
            vec![say(json!({"outcome": "answer"}).to_string()), say("Mostly rain.")],
            |r, _, _| r.reply.contains("rain"),
        ),
        ("open discord and search youtube for bread".into(), vec![], |_, s, _| pc(s) == 2),
    ];
    let mut bad = vec![];
    for (said, answers, ok) in &rows {
        for start in [Nothing, Ours, Unreadable, Blocked] {
            let (mut answers, mut access) = (answers.clone(), "standard");
            // Behind our own bar the window is read, so the small AI is first asked whether the question is about it. After
            // that its own search asks in Standard; in Full it runs, see `a_search_of_their_own_words_runs_in_full`.
            if start == Ours && (said.starts_with("what does youtube") || said.starts_with("how tall")) {
                answers.insert(0, not_here());
                access = if said.starts_with("how tall") { "standard" } else { "full" };
            }
            let (r, sent, n) = run_as(sc_brain::access::Origin::Person, access, start, said, answers).await;
            // "I cannot check that this is what you asked" comes with any window in front too: no fault of the start.
            let halted = r.halted.as_ref().is_some_and(|h| !h.contains("cannot check"));
            if halted || !ok(&r, &sent, n) {
                bad.push(format!("{start:?} | {said} | {:?} | {}", r.halted, r.reply));
            }
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
    assert!(bad.is_empty(), "{} not done:\n{}", bad.len(), bad.join("\n"));
}

#[tokio::test]
async fn an_order_that_names_a_window_goes_to_it() {
    let mut bad = vec![];
    let write = [
        json!({"outcome": "window", "control": "Text editor [box]", "text": "hello"}),
        json!({"steps": [{"do": "write", "control": "Text editor", "text": "hello"}]}),
    ];
    let write: Vec<Answer> = write.iter().map(|v| say(v.to_string())).collect();
    for start in [Ours, Unreadable, Blocked] {
        let (r, sent, _) = run(start, "write hello in notepad", write.clone()).await;
        let wrote = |c: &Cmd| matches!(c, Cmd::Step { window: 7, action: Act::Do(Action::SetText(t)), .. } if t == "hello");
        let wrote = sent.iter().any(wrote);
        if r.halted.is_some() || !wrote {
            bad.push(format!("{start:?} write | {:?} | {}", r.halted, r.reply));
        }
        let (r, sent, _) = run(start, "what buttons does the notepad window have", vec![say("It has a Save button."); 2]).await;
        let read = sent.iter().any(|c| matches!(c, Cmd::Read { window: Some(7) }));
        if r.halted.is_some() || !read || !r.reply.contains("Save") {
            bad.push(format!("{start:?} question | {:?} | {}", r.halted, r.reply));
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// Words about "this" say it cannot be seen; from our own bar it is the window behind it.
#[tokio::test]
async fn only_a_question_about_this_says_it_cannot_see_it() {
    for said in ["what does this say", "what does this error mean", "summarise this", "press Pencil"] {
        for start in [Nothing, Unreadable, Blocked] {
            let (r, _, _) = run(start, said, vec![say("It says all is well.")]).await;
            assert!(r.reply.starts_with("I cannot read the screen"), "{start:?} | {said} | {}", r.reply);
        }
        let (r, sent, _) = run(Ours, said, vec![say("It shows a Pencil."), say("It shows a Pencil.")]).await;
        assert!(r.halted.is_none() && sent.iter().any(|c| matches!(c, Cmd::Read { window: Some(9) })), "{said}: {}", r.reply);
    }
}
