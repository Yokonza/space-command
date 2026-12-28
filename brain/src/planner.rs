//! The planner loop (plan, sections 2 and 3): request + numbered controls (+ a picture only when
//! asked) -> several checked steps in one reply -> Hands runs them -> only what changed goes back.

use crate::access::{May, Origin};
use crate::desk::Desk;
use crate::effects::{Did, Effect, calls, says};
use crate::hands_client::TIMED_OUT;
use crate::model::{Answer, Cancel, Model, Msg, Part, Request, Tool};
use crate::tools::{Kit, info};
use sc_core::protocol::{Act, Area, Button, Capture, Cmd, Found, Item, NewWindow, Reach, Reply, Target};
use sc_core::result::{Outcome, Proof, SENT_ONLY, StepResult};
use sc_core::session::Limits;
use sc_core::step::{Action, Expect, FileOp, Kind};
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::VecDeque;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

mod about;
mod again;
mod answer;
mod calls;
mod ledger;
use calls::Called;
mod by_parts;
mod decide;
mod direct;
mod facts;
mod first;
mod follow;
mod look;
mod marked;
mod messages;
pub(crate) use messages::whose;
pub(crate) use messages::writes_to;
mod missing;
mod moved;
mod nth;
mod parts;
mod pc;
mod pc_ask;
mod person;
mod plan;
mod play;
pub use pc::{PcMind, known_names, plain};
mod privacy;
mod prompt;
mod proven;
mod said;
mod screen;
mod small;
mod step;
mod steps;
mod task;
mod twins;
mod typo;
mod waits;
pub use again::{Ended, Past};
pub use answer::*;
use privacy::*;
pub use prompt::*;
pub use screen::*;
use task::{DoneFirst, Running};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// Answers only. Never touches the desktop.
    Ask,
    /// Shows where to click; the person acts.
    Guide,
    Act,
}

#[derive(Debug, Clone, Copy)]
pub struct Budget {
    pub max_steps: u32,
    /// AI replies per task.
    pub max_calls: u32,
    pub task_usd: f64,
}

impl Default for Budget {
    fn default() -> Self {
        Self { max_steps: 60, max_calls: 30, task_usd: 0.50 }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Update {
    /// A piece of the spoken reply, as soon as it arrives.
    Say(String),
    /// A stage and the time since the request.
    Stage(String, Duration),
    /// Guide mode: the steps the person should take, and the window the AI planned them in (the guide reads only it).
    Guide {
        steps: Value,
        window: Option<u64>,
    },
    Setting(String, Value),
    /// Watch this window and tell the person when it changes, or when `until` shows or goes.
    Watch {
        window: u64,
        title: String,
        until: String,
    },
    /// A step Hands ran, in words ("Press Save"). `proven`: Hands saw its result, not only that it was sent.
    Step {
        what: String,
        proven: bool,
    },
    /// The `schedule` tool's call ({do, when, what, remind}), already allowed: the app adds, lists or cancels, tells
    /// the person, and sets what happened ("Okay: ...", or why not) for the AI.
    Schedule(Value, Arc<OnceLock<String>>),
    /// f28: the window the task is bound to, by its title (a browser's title is its tab's), for a small label.
    Target(String),
    /// 0.0.5: what it is doing now: "thinking", "reading", "searching", and "none" at the end. Typing and clicks come from Hands.
    Activity(&'static str),
}

/// One Hands task of an order.
#[derive(Debug, Clone, PartialEq)]
pub struct Ran {
    pub task: String,
    pub receipt: String,
    /// How this part ended; the report's own `outcome` is the whole order's.
    pub outcome: Outcome,
}

#[derive(Debug, Default)]
pub struct Report {
    pub reply: String,
    /// B6: the bare value a question found in the window, for the order after it ("... and put it in the note"). Empty: it
    /// was looked for and is not there. It is only ever written as text, never read as words of the person.
    pub value: Option<String>,
    pub outcome: Option<Outcome>,
    /// B6: the AI wanted a step for a mere question and it was not done; the step, when it can be offered.
    offer: Option<Option<facts::Offer>>,
    /// What Hands did, for the person. Of an order done in parts: every part's.
    pub receipt: Option<String>,
    /// r42: each Hands task of the order with its receipt, in the order they ran.
    pub parts: Vec<Ran>,
    pub cost: f64,
    pub calls: u32,
    pub steps: u32,
    /// Logical steps proven so far. A try that failed keeps its number for the next try.
    proven: u32,
    /// The last step was sent and is not proven.
    open: bool,
    /// Why it stopped early, in plain words.
    pub halted: Option<String>,
    /// It stopped because no AI answered at all, or the small one did not understand the order: code may still do what it
    /// read itself. Any other stop holds.
    no_plan: bool,
    /// The Hands task, when one began. A finished task can become a routine.
    pub task: Option<String>,
    /// Stopped after tries that changed nothing. Not a failure when the job was already done.
    stalled: bool,
    /// A step acted in a password, mail or chat window: a routine made from it keeps no typed text.
    pub private: bool,
    /// Steps that did not happen in this task.
    failures: u32,
    /// Steps in a row that found their row moved, so nothing was done.
    moved: u32,
    /// The control of the last such step and what stood beside it, until a step on it went through.
    was: Option<moved::Was>,
    /// The row the AI pressed to open the chat of a person of the order.
    pressed: Option<messages::Row>,
    /// The AI's Enter or Send was held back because nothing on the screen says whose chat is open.
    unread: bool,
    /// When the first step went to Hands.
    first_step: Option<Instant>,
    /// (program, title) of the window the first step acted in: a routine made from it goes back there.
    pub window: Option<(String, String)>,
    /// Steps that ran and whether each is proven; those after `told` are not yet given to `on`.
    ran: Vec<(String, bool)>,
    told: usize,
    /// Every step Hands answered for, with its proof: what the reply says was done comes from here.
    did: Vec<Did>,
    /// Controls and keys that were pressed once and whose effect nobody saw.
    unseen: Vec<String>,
    /// A large AI was told that a step of the order hangs on a condition.
    told_if: bool,
    /// The condition a message waits for, once the AI's Enter or Send was held for it, and whether the AI looked since. An
    /// empty one: the AI did not try.
    sends_if: Option<SendsIf>,
    /// r42: the parts of the order as the AI named them, once asked.
    named: Option<Vec<parts::Part>>,
    /// The parts were asked for and none got a step, so an earlier answer of the AI decides: true when it named no step at all.
    unlisted: Option<bool>,
    /// Each effect asked for, what was seen and whether it was checked: the receipt's list.
    pub checks: Vec<crate::receipt::Check>,
    /// Idea 11: no guess for an unsure step passed the check; these guide steps show the person each one.
    which: Option<Value>,
}

/// A message that waits for a condition of the person.
#[derive(Debug)]
struct SendsIf {
    why: String,
    looked: bool,
    /// The AI looked and pressed again.
    released: bool,
    /// What "send it" sends. Err: the window does not say whose chat it is, so the person is asked.
    waits: Result<again::Held, Box<again::Unsent>>,
}

impl Report {
    /// r38b: a request that ran no step is done only when it was answered: "asked" for a question back, "not done" for
    /// "I could not ...". None: something ran or stopped it (`outcome`, `halted` say it), or it was answered.
    pub fn verdict(&self) -> Option<&'static str> {
        match self.reply.trim() {
            _ if self.halted.is_some() || self.ran.iter().any(|r| r.1) => None,
            r if r.ends_with('?') => Some("asked"),
            r if facts::says_not(r) => Some("not done"),
            _ => None,
        }
    }
}

/// The last picture the model saw, for `zoom`.
#[derive(Clone)]
struct Pic {
    shot: String,
    source: [i32; 4],
    width: u32,
    height: u32,
    /// r33w: calls to the seeing AI not yet told as stages (`Running::tell_seen`).
    seen: Vec<String>,
}

/// The screen pixel under the centre of picture pixel `x, y`, each axis on its own (protocol formula).
pub fn picture_to_screen(source: [i32; 4], width: u32, height: u32, x: u32, y: u32) -> [i32; 2] {
    let axis = |lo: i32, hi: i32, n: u32, p: u32| lo + ((2 * p as i64 + 1) * (hi - lo) as i64 / (2 * n as i64)) as i32;
    [axis(source[0], source[2], width, x), axis(source[1], source[3], height, y)]
}

/// A `side` x `side` screen square around picture point `x, y`, kept inside the picture's source.
pub fn zoom_area(source: [i32; 4], width: u32, height: u32, x: u32, y: u32, side: i32) -> Option<[i32; 4]> {
    if x >= width || y >= height {
        return None;
    }
    let [cx, cy] = picture_to_screen(source, width, height, x, y);
    let axis = |c: i32, lo: i32, hi: i32| {
        let start = (c - side / 2).clamp(lo, (hi - side).max(lo));
        (start, (start + side).min(hi))
    };
    let ((l, r), (t, b)) = (axis(cx, source[0], source[2]), axis(cy, source[1], source[3]));
    Some([l, t, r, b])
}

/// Older pictures leave the conversation; only the newest is sent again.
fn drop_old_pictures(msgs: &mut [Msg]) {
    for m in msgs {
        if let Msg::User(parts) = m {
            for p in parts.iter_mut().filter(|p| matches!(p, Part::Image { .. })) {
                *p = Part::Text("(an older picture was removed)".into());
            }
        }
    }
}

const PRIVATE_HELD: &str = "Not run: it would type or send text from the person's screen, notes, clipboard or files, and they did not ask for that or agree. Do not try another way. Answer without it.";
const PRIVATE_LEFT: &str = "Not run: it would type or send text of the person's screen, notes, clipboard or files, and they did not name this place for it. Do not try another way. Go on without it, and tell the person in one short sentence what you left out and why.";
const UNCHECKED: &str = "The steps ran, but I could not check the result. Please check.";
const END_LOST: &str = "I could not get the final result from Hands, so I am not sure it worked.";

/// Work started while the person is still talking: only the model warms. No window is read before the
/// request's target is known (review 8b).
pub struct Warm(());

/// The last turns, so "now do the same for the other one" works. Old screens are not kept.
pub struct History {
    turns: VecDeque<(String, String)>,
    /// r31j: an earlier turn showed the AI outside text, so its replies may carry it.
    outside: bool,
    last: Option<Instant>,
    /// r38a: the last order done, as data, for "do it again in sc notes".
    last_order: Option<follow::Last>,
    /// r39k: the person's words just before, whatever came of them, for "do it again".
    last_words: Option<(String, Instant)>,
    /// B6: what "do it" means now: the step a question did not get.
    offer: Option<facts::Offer>,
    /// Several controls of one name, and which one was asked.
    which: Option<twins::Which>,
    /// Messages that wait for the person to say which of several people is meant.
    who: Option<again::Who>,
    /// The message that waits for "send it".
    held: Option<again::Held>,
    /// A message waits, and the window did not say for whom.
    nobody: Option<Box<again::Unsent>>,
    /// The person's last tasks (`again.rs`), from the history file before each request.
    tasks: VecDeque<Past>,
    /// Rough cap: about 4 characters per token.
    pub max_tokens: usize,
}

impl Default for History {
    fn default() -> Self {
        Self {
            turns: VecDeque::new(),
            outside: false,
            last: None,
            last_order: None,
            last_words: None,
            offer: None,
            which: None,
            who: None,
            held: None,
            nobody: None,
            tasks: VecDeque::new(),
            max_tokens: 1500,
        }
    }
}

impl History {
    pub const QUIET: Duration = Duration::from_secs(600);

    pub fn clear(&mut self) {
        self.tasks.clear();
        self.quiet();
    }

    fn quiet(&mut self) {
        self.turns.clear();
        self.outside = false;
        self.order_over();
    }

    /// A request answered without the planner came in between (a routine, a schedule, a limit): "again" is not about
    /// the order before it (r39g).
    pub fn order_over(&mut self) {
        (self.last_order, self.last_words) = (None, None);
        self.who = None;
    }

    /// Earlier turns as messages; forgotten after 10 quiet minutes.
    pub fn msgs(&mut self, now: Instant) -> Vec<Msg> {
        if self.last.is_some_and(|t| now.duration_since(t) > Self::QUIET) {
            self.quiet();
        }
        self.turns
            .iter()
            .flat_map(|(asked, said)| {
                [Msg::User(vec![Part::Text(asked.clone())]), Msg::Assistant { text: said.clone(), calls: vec![], raw: None }]
            })
            .collect()
    }

    /// The person cut in: keep only the part of the last reply that was heard, ending at a word.
    pub fn heard(&mut self, chars: usize) {
        if let Some((_, said)) = self.turns.back_mut()
            && said.chars().count() > chars
        {
            let cut: String = said.chars().take(chars).collect();
            let cut = cut.rsplit_once(' ').map_or("", |(a, _)| a).trim_end();
            *said = format!("{cut} [the person cut in here and did not hear the rest]");
        }
    }

    /// Adds one turn and drops the oldest until it fits.
    pub fn add(&mut self, asked: &str, said: &str, now: Instant) {
        let cut = |s: &str| s.chars().take(600).collect::<String>();
        self.turns.push_back((cut(asked), cut(said)));
        self.last = Some(now);
        while self.turns.iter().map(|(a, b)| (a.len() + b.len()) / 4).sum::<usize>() > self.max_tokens {
            self.turns.pop_front();
        }
    }
}

const FORGET: &[&str] = &["start over", "new topic", "forget that", "forget this", "new task"];
const RECALL: &[&str] = &["what do you remember", "what do you know about me", "what have you saved", "what did you save"];

/// A saved line for the person: "[project] uses Rust" is "uses Rust (this project)".
fn scoped(fact: &str) -> String {
    match fact.split_once("] ") {
        Some((t @ ("[project" | "[task"), x)) => format!("{x} (this {})", &t[1..]),
        _ => fact.to_string(),
    }
}

/// The human rule for the first and second failure in one task.
fn after_failure(n: u32) -> &'static str {
    if n <= 1 {
        "\nTry another way once, without asking the person."
    } else {
        "\nThis failed twice. Keep what is done and tell the person in one short sentence what did not work. Do not start over or repeat the request."
    }
}

/// Questions already put to the person: never again word for word.
fn asked_before(msgs: &[Msg]) -> String {
    let qs: Vec<String> = msgs
        .iter()
        .filter_map(|m| if let Msg::Assistant { text, .. } = m { Some(text) } else { None })
        .flat_map(|t| t.split_inclusive(['.', '!', '?']).filter(|s| s.ends_with('?')).map(|s| format!("\"{}\"", s.trim())))
        .collect();
    match qs.is_empty() {
        true => String::new(),
        false => format!(
            "\nYou already asked: {}. Never ask that again in the same words. If it is still unclear, take the likeliest of the two or three choices and do it.",
            qs.join(", ")
        ),
    }
}

/// What the person sees while nothing is said yet: one specific, true line for the current stage,
/// never "um" or a bare "Thinking". `last_step`: the newest step Hands ran, in words.
pub fn status_line(stage: &str, request: &str, last_step: Option<&str>) -> String {
    if stage == "finished" {
        return "Finishing".into();
    }
    if stage.starts_with("tools of reply") || stage.starts_with("first step sent") {
        return match last_step {
            Some(w) => {
                let mut c = w.chars();
                format!(
                    "Checking what {} did",
                    c.next().map(|f| f.to_lowercase().chain(c).collect::<String>()).unwrap_or_default()
                )
            }
            None => "Checking what changed".into(),
        };
    }
    let words: Vec<&str> = request.split_whitespace().collect();
    let lower: Vec<String> = words.iter().map(|w| w.to_lowercase()).collect();
    // The thing after the verb, up to punctuation or the next part of the request.
    let thing = |from: usize| {
        let mut out = vec![];
        for w in words.iter().skip(from) {
            let bare = w.trim_end_matches([',', '.', ':', ';', '!', '?']);
            if ["and", "then", "in", "on", "to", "with"].contains(&bare.to_lowercase().as_str()) || out.len() == 4 {
                break;
            }
            if !(out.is_empty() && ["the", "a", "an"].contains(&bare.to_lowercase().as_str())) {
                out.push(bare);
            }
            if bare.len() < w.len() {
                break;
            }
        }
        out.join(" ")
    };
    for (i, w) in lower.iter().enumerate() {
        let x = thing(i + 1);
        if x.is_empty() {
            continue;
        }
        let kind = |k: &str| {
            if x.to_lowercase().ends_with(k) { format!("Looking for the {x}") } else { format!("Looking for the {x} {k}") }
        };
        match w.as_str() {
            "press" | "click" | "tap" | "hit" => return kind("button"),
            "open" | "find" | "select" | "choose" => return format!("Looking for {x}"),
            "in" if i > 0 && lower[i - 1] == "fill" => return kind("box"),
            _ => {}
        }
    }
    let short: Vec<&str> = words.iter().take(6).copied().collect();
    format!("Working on \"{}\"", short.join(" ").trim_end_matches(['.', '!', '?']))
}

/// The reply without the end of the AI's answer format: "I did not do that. ]". A bracket that was opened in it, or that
/// follows no whole sentence, is the reply's own.
fn no_stray_end(reply: &str) -> &str {
    let mut r = reply;
    for (close, open) in [(']', '['), ('}', '{'), (']', '['), ('}', '{')] {
        let t = r.trim_end();
        let left = t.trim_end_matches([']', '}', ' ', '\n']);
        if t.ends_with(close) && t.matches(close).count() > t.matches(open).count() && left.ends_with(['.', '!', '?', '।', '…'])
        {
            r = t[..t.len() - 1].trim_end();
        }
    }
    r
}

/// The reply says what happened, without "I have successfully".
fn plain_reply(reply: &str) -> String {
    let reply = no_stray_end(reply);
    let t = reply.trim_start();
    for p in ["I have successfully ", "I've successfully ", "I successfully ", "Successfully "] {
        if let Some(rest) = t.strip_prefix(p) {
            let mut c = rest.chars();
            return c.next().map(|f| f.to_uppercase().chain(c).collect()).unwrap_or_default();
        }
    }
    reply.to_string()
}

pub struct Planner {
    pub model: Arc<dyn Model>,
    /// Sees the pictures for the brain and describes them in words, when the person chose one.
    pub vision: Option<Arc<dyn Model>>,
    pub desk: Arc<dyn Desk>,
    pub kit: Arc<Kit>,
    pub mode: Mode,
    pub budget: Budget,
    /// Privacy setting: may a picture of the window be sent to the AI?
    pub pictures: bool,
    pub cancel: Arc<Cancel>,
    /// Current settings JSON, for instant changes like "bigger text".
    pub settings: Value,
    pub history: Mutex<History>,
    /// Who asked (ARCH-001): the person's words reach Hands as theirs (`Cmd::Asked`, the unscoped `Instant`), a
    /// scheduled job's as theirs while they are away, another agent's never. The Kit's tools go by it too.
    pub origin: Origin,
}

#[derive(Deserialize)]
struct StepIn {
    target: Target,
    action: Act,
    #[serde(default)]
    expect: Option<Expect>,
    /// Idea 11: up to 2 other guesses for an unsure target, best first (numbers, targets or picture `x`, `y`),
    /// and the words the right one shows or is near.
    #[serde(default)]
    or: Value,
    #[serde(default)]
    aim: Option<String>,
    /// r41: what is meant, in words, when it has no number: found in the picture (`Planner::seen_places`).
    #[serde(default)]
    on: Option<String>,
}

/// What the steps of one act call did so far.
struct Run {
    n: usize,
    said: String,
    checked: bool,
    /// What plain presses did, in words, when Hands could only say they were sent.
    did: Vec<String>,
    /// Steps that happened, in words, for when the rest of the reply turns out broken.
    done: Vec<String>,
    /// A surprise: the remaining steps are not run.
    over: bool,
    /// The call already ended while it was being written.
    halt: Option<Flow>,
    /// Results the AI said its steps would show.
    expected: Vec<Expect>,
    /// The last picture, for guesses given as points on it.
    pic: Option<Pic>,
    /// The place (and window) the person named for their private text: looked at again before each text step.
    to: Option<(Vec<String>, Vec<String>)>,
    /// An open step ran (review 15, #1): `Some(w)` when Hands proved window `w` is the one it opened, the only window
    /// the task then follows (review 18, #1); `Some(None)` when it ran but no window was proven.
    opened: Option<Option<NewWindow>>,
    /// A step that ran may have shown another page (review 16, #3): never one only proposed, or one that did not happen.
    turned: bool,
    /// Our own code sends a message, and has looked at whose chat it is.
    ours: bool,
}

impl Default for Run {
    fn default() -> Self {
        Self {
            n: 0,
            said: String::new(),
            checked: true,
            did: vec![],
            done: vec![],
            over: false,
            halt: None,
            expected: vec![],
            pic: None,
            to: None,
            opened: None,
            turned: false,
            ours: false,
        }
    }
}

enum Flow {
    Go(String),
    /// Stop the task after telling the model nothing more.
    Halt(String),
    /// Every step was checked and the model already gave its closing sentence: no further AI reply needed.
    /// `opened` and `turned` as in `Run`, for the reading after it.
    Finished {
        say: String,
        said: String,
        opened: Option<Option<NewWindow>>,
        turned: bool,
    },
}

pub use crate::diff::changes;

impl Planner {
    /// Call when the person starts talking: warms the model meanwhile.
    pub fn warm(&self) -> Warm {
        let model = self.model.clone();
        tokio::spawn(async move { model.warm().await });
        Warm(())
    }

    pub fn clear_history(&self) {
        self.history.lock().expect("history").clear();
        self.kit.end_thread();
    }

    /// One request. Earlier turns are kept for follow-ups like "now do the same for the other one".
    pub async fn run(&self, request: &str, _warm: Option<Warm>, on: &mut (dyn FnMut(Update) + Send)) -> Report {
        let report = self.run_order(request, on).await;
        on(Update::Activity("none"));
        report
    }

    async fn run_order(&self, request: &str, on: &mut (dyn FnMut(Update) + Send)) -> Report {
        // Any other words end an offer.
        let offer = self.history.lock().expect("history").offer.take();
        if let Some(offer) = offer.filter(|o| {
            let word = answer::asked_press(request).unwrap_or_else(|| request.to_string());
            let its = facts::words_of(&word) == facts::words_of(&o.name) && o.chosen;
            self.origin == Origin::Person
                && self.mode == Mode::Act
                && o.fresh(Instant::now())
                && (facts::says_yes(request) || its)
        }) {
            let report = self.do_offered(request, offer, on).await;
            self.history.lock().expect("history").add(request, &report.reply, Instant::now());
            return report;
        }
        // "Mia" after "Tell me whom it is for".
        if let Some((left, name)) = self.names_whom(request) {
            let report = self.send_to(left, messages::Message::to(name), on).await;
            self.history.lock().expect("history").add(request, &report.reply, Instant::now());
            return report;
        }
        if let Some(report) = self.answered(request, on).await {
            self.history.lock().expect("history").add(request, &report.reply, Instant::now());
            return report;
        }
        if let Some(held) = self.sends_held(request) {
            let report = match held {
                Ok(held) => self.send_held(held, on).await,
                Err(why) => {
                    on(Update::Say(why.clone()));
                    Report { reply: why, ..Default::default() }
                }
            };
            self.history.lock().expect("history").add(request, &report.reply, Instant::now());
            return report;
        }
        // "Mia Khan" after "Which one: Mia Khan or Mia Rahman?": that message, for this one person.
        match self.chose(request) {
            Some(again::Chose::Again(q)) => {
                on(Update::Say(q.clone()));
                self.history.lock().expect("history").add(request, &q, Instant::now());
                return Report { reply: q, ..Default::default() };
            }
            Some(again::Chose::One(who, name)) => {
                let report = self.send_chosen(*who, name, on).await;
                self.history.lock().expect("history").add(request, &report.reply, Instant::now());
                return report;
            }
            None => {}
        }
        // "Good morning! Would you ...", "Oh dear, that was not right. Please put it back": the order in it.
        let request: &str = &match self.origin {
            Origin::Person => about::order_in(request),
            _ => request.to_string(),
        };
        let stop = self.settings["keys"]["stop"].as_str().unwrap_or("");
        let asked = self.history.lock().expect("history").turns.back().is_some_and(|t| t.1.trim_end().ends_with('?'));
        if self.origin == Origin::Person
            && let Some(reply) =
                about::answer(request, self.model.absent().is_some(), asked, self.origin.full(&self.settings), stop, || {
                    self.kit.own.as_ref()?.sends()
                })
                .or_else(|| {
                    let works = asked || self.power_waits() || self.kit.own.as_ref().is_some_and(|o| o.runs());
                    about::idle(request).filter(|_| !works)
                })
        {
            on(Update::Say(reply.clone()));
            return Report { reply, ..Default::default() };
        }
        // Space Command's own strings first ("switch to dark theme"); what else was asked goes on.
        let own = match &self.kit.own {
            Some(own) => crate::own::hear(own.as_ref(), request, &self.settings, self.origin).await,
            None => None,
        };
        if let Some(h) = &own {
            on(Update::Say(h.said.clone()));
            if h.rest.is_empty() || !h.ok {
                let halted = (!h.ok).then(|| h.said.clone());
                return Report { reply: h.said.clone(), halted, ..Default::default() };
            }
            on(Update::Say(" ".into()));
        }
        let request = own.as_ref().map_or(request, |h| h.rest.as_str());
        let mut first = own.as_ref().map_or(String::new(), |h| h.said.clone());
        if self.origin == Origin::Person && again::twice(request, &self.history.lock().expect("history").tasks) {
            first = format!("{first} The first one may have gone out too.").trim().to_string();
            on(Update::Say("The first one may have gone out too. ".into()));
        }
        // Words about the app that code could not read: the AI picks from its strings in one short call.
        let mut paid = (0, 0.0);
        if own.is_none()
            && self.origin == Origin::Person
            && let Some(app) = &self.kit.own
            && let Some((req, picks)) = crate::own::question(app.as_ref(), request, &self.settings).await
            && self.model.most(&req) <= self.budget.task_usd
            && self.model.load(&self.cancel, &mut |_| {}).await.is_ok()
        {
            on(Update::Stage(sent_stage(&req), Duration::ZERO));
            let answer = self.model.ask(&req, &mut |_| {}, &self.cancel).await;
            paid = (1, answer.as_ref().map_or_else(|why| self.model.failed_cost(&req, why), |a| a.cost.unwrap_or(0.0)));
            if let Ok(a) = answer
                && !self.cancel.is_on()
                && let Some(h) = picks.done(app.as_ref(), &a.text).await
            {
                on(Update::Say(h.said.clone()));
                let halted = (!h.ok).then(|| h.said.clone());
                return Report { reply: h.said, halted, calls: paid.0, cost: paid.1, ..Default::default() };
            }
        }
        // "do the same on Instagram": the last task's own words, with that changed.
        let back = {
            let h = self.history.lock().expect("history");
            let fresh = h.last_words.as_ref().is_some_and(|w| w.1.elapsed() < History::QUIET) || h.last_order.is_some();
            let tasks = again::with_now(request, &h.tasks, h.last_words.as_ref());
            again::back(request, &tasks, &known_names(), fresh).filter(|_| self.origin == Origin::Person)
        };
        let request = match &back {
            Some(again::Back::Say(reply)) => {
                on(Update::Say(reply.clone()));
                return Report { reply: reply.clone(), ..Default::default() };
            }
            Some(again::Back::Order(o)) => o,
            None => request,
        };
        let (request, follow, before) = &self.repeated(&crate::effects::bare(request));
        let words = request.trim().trim_end_matches(['.', '!', '?']).to_lowercase();
        if let Some(m) = self.kit.memory.as_ref().filter(|_| RECALL.contains(&words.as_str())) {
            let facts = m.inbox();
            let reply = if facts.is_empty() {
                "I have not saved anything yet.".to_string()
            } else {
                format!("I remember: {}.", facts.iter().map(|f| scoped(f)).collect::<Vec<_>>().join("; "))
            };
            on(Update::Say(reply.clone()));
            return Report { reply, ..Default::default() };
        }
        // "Forget that" right after a save takes back that one fact.
        if words == "forget that"
            && let (Some(m), Some(fact)) = (self.kit.memory.as_ref(), self.kit.last_saved.lock().expect("saved").take())
        {
            let reply = match m.forget(&fact) {
                Ok(true) => format!("Forgotten: {}.", scoped(&fact)),
                Ok(false) => "That was already gone from your notes.".to_string(),
                Err(e) => e.to_string(),
            };
            on(Update::Say(reply.clone()));
            return Report { reply, ..Default::default() };
        }
        if FORGET.contains(&words.as_str()) {
            self.clear_history();
            let reply = "Okay, starting fresh.".to_string();
            on(Update::Say(reply.clone()));
            return Report { reply, ..Default::default() };
        }
        // r35d: what only the person knows is asked from code, and the answer finishes that order.
        let request = &match self.missing(request, on) {
            Ok(r) => r,
            Err(reply) => {
                on(Update::Say(reply.clone()));
                self.history.lock().expect("history").add(request, &reply, Instant::now());
                return Report { reply, ..Default::default() };
            }
        };
        let mut held = None;
        let orders = self.finally(request).await;
        let mut report = self.run_each(&orders, (follow.clone(), before.as_deref()), &mut held, on).await;
        // The switch's own task ends with the request: Hands gives the person's window back if later work used it.
        if let Some(task) = held {
            let _ = self.hands(Cmd::End { task, planned: 1 }).await;
        }
        report.calls += paid.0;
        report.cost += paid.1;
        report.reply = plain_reply(&report.reply);
        let sends_if = report.sends_if.take();
        // "send it" is about the last thing done, so work after it ends it.
        if sends_if.is_some() || report.steps > 0 {
            let mut h = self.history.lock().expect("history");
            (h.held, h.nobody) = (None, None);
        }
        if let Some(w) = sends_if.as_ref().filter(|w| w.released && report.did.iter().any(messages::sends)) {
            let went = |h: &again::Held| again::Held { off: Some(h.message.text.clone()), at: Instant::now(), ..h.clone() };
            self.history.lock().expect("history").held = w.waits.as_ref().ok().map(went);
        } else if let Some(w) = sends_if {
            // Nobody tried to send it, so there is nothing to say of that.
            let quiet = w.why.is_empty();
            let how = if w.waits.is_ok() { "Say \"send it\" when it is time." } else { "Tell me again when it is time." };
            let more = format!("Not sent: you said \"{}\". {how}", clean(&w.why));
            let mut h = self.history.lock().expect("history");
            match w.waits {
                Ok(held) => h.held = (self.origin == Origin::Person).then_some(held),
                Err(left) => h.nobody = Some(left),
            }
            drop(h);
            if !quiet {
                on(Update::Say(format!(" {more}")));
                report.reply = format!("{} {more}", report.reply.trim()).trim().to_string();
            }
        }
        // The answer first; then how to have the step done that the AI wanted for a mere question.
        let offer = report.offer.take().filter(|_| report.halted.is_none());
        if offer.as_ref().is_some_and(|o| o.is_some() || report.reply.trim().is_empty()) {
            let offer = offer.flatten();
            let more = offer.as_ref().map_or("You only asked, so I did nothing.".into(), facts::Offer::said);
            on(Update::Say(format!(" {more}")));
            report.reply = format!("{} {more}", report.reply.trim()).trim().to_string();
            self.history.lock().expect("history").offer = offer;
        }
        let mut said = report.reply.clone();
        if report.steps > 0 {
            said.push_str(&format!(" [Ran {} steps. Outcome: {:?}.]", report.steps, report.outcome));
        }
        let mut h = self.history.lock().expect("history");
        h.last_words = follow::repeatable(self.origin, before.as_ref().unwrap_or(request)).map(|w| (w, Instant::now()));
        h.add(request, &said, Instant::now());
        h.outside |= self.kit.shown();
        drop(h);
        if !first.is_empty() {
            report.reply = format!("{first} {}", report.reply).trim().to_string();
        }
        report
    }
}

#[cfg(test)]
mod tests;
