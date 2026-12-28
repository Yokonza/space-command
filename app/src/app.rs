//! The app's heart: state, the request flow (talk -> voice -> brain -> Hands -> reply -> speech),
//! pause and stop, connections, downloads, history, routines and memory. No Tauri here: windows
//! and events reach the UI through `Ui`, so `--run` and `--check` use the same code.

use crate::hands::{Hands, Note};
use crate::net;
use crate::store::{self, AppState, Conn, Done, History, Saved, StepLine};
use crate::voice::Voice;
use sc_brain::desk::Desk;
use sc_brain::memory::Memory;
use sc_brain::model::{Cancel, Model};
use sc_brain::mood::{Moment, Reactor};
use sc_brain::planner::{Budget, Mode, Planner, Update};
use sc_brain::receipt::Check;
use sc_brain::tools::{Approver, HandsApprover, Kit};
use sc_core::protocol::{Cmd, Reply};
use sc_core::result::Outcome;
use sc_hands::routine::{Field, Routine};
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::SeqCst};
use std::sync::{Arc, Mutex, Weak};
use std::time::{Duration, Instant};

mod ai;
mod aisetup;
mod connections;
mod dictate;
pub(crate) use connections::fresh_path;
mod guide;
mod history;
mod lang;
mod live;
mod marks;
mod memory;
mod models;
mod own;
mod repair;
pub(crate) use repair::found;
mod request;
mod routines;
mod rows;
mod run;
mod settings;
mod talk;
#[cfg(test)]
mod tests;

use ai::*;
use connections::*;
use request::*;
use settings::*;

/// What the app needs from the windows. The Tauri side implements it; `--run` prints instead.
pub trait Ui: Send + Sync {
    fn emit(&self, event: &str, payload: Value);
    /// An event for the overlay alone, which was being made when it came.
    fn again(&self, _event: &str, _payload: Value) {}
    /// The person stopped the work: what of it still waits to be shown is dropped.
    fn stopped(&self) {}
    fn show_main(&self, page: &str);
    fn show_bar(&self, on: bool);
    fn show_overlay(&self, on: bool);
    /// The tray menu shows pause and hide; refresh it after a change.
    fn refresh(&self, s: &AppState);
    /// A Windows notification, for when the person may not be looking (see `notice`).
    fn notify(&self, _title: &str, _text: &str) {}
    /// Ends Space Command fully, as Quit in the tray does (two taps of the talk key, r33c).
    fn quit(&self) {}
}

pub struct App {
    saved: Mutex<Saved>,
    pub hands: Arc<Hands>,
    pub voice: Box<dyn Voice>,
    pub ui: Box<dyn Ui>,
    pub(crate) history: History,
    cancel: Mutex<Option<Arc<Cancel>>>,
    talking: AtomicBool,
    /// This listening began during first run: its words are the microphone test and only show (review 19 #5).
    trial: AtomicBool,
    /// The talk key's taps and which requests were spoken (r33c, talk.rs).
    keyed: Mutex<talk::Keyed>,
    /// Hands died while a request was running: its result is unknown.
    lost: AtomicBool,
    /// The conversation so far, and the brain (with its connection) that heard it.
    turns: Mutex<(String, sc_brain::planner::History)>,
    /// The same for requests of other agents (A3): they never hear what the person said, nor end that conversation.
    agent_turns: Mutex<(String, sc_brain::planner::History)>,
    again: Mutex<repair::Again>,
    /// The steps of the last "Show me once" for review, until saved or discarded. In memory only: they hold typed text.
    shown: Mutex<Option<Value>>,
    /// When the last spoken reply started, to know how much the person heard before cutting in.
    speaking: Mutex<Option<Instant>>,
    /// How often the person cut into speech, and how many letters they heard the last time.
    /// A request that sees the count change says nothing more and keeps only what was heard.
    cut: Mutex<(u64, usize)>,
    /// News nobody is waiting for at this moment, said once the running task ends.
    held: Mutex<Vec<String>>,
    /// The memory line saved last by words ("remember that ..."), so "forget that" can take it back.
    kept: Mutex<Option<String>>,
    kit: tokio::sync::Mutex<Option<Arc<Kit>>>,
    /// The one index of the notes, for the AI and the Memory page alike (review 8b, #11).
    notes: Mutex<Option<Arc<Memory>>>,
    downloads: Mutex<HashMap<String, Arc<AtomicBool>>>,
    /// The setup of an AI that runs; a new one ends it.
    setting_up: Mutex<Arc<Cancel>>,
    /// The last check found no models folder: look again when a model is needed.
    models_away: AtomicBool,
    /// Models that would not load and were summed once more for it this run.
    looked: Mutex<std::collections::HashSet<String>>,
    /// History lines the start-up prune could not read, kept in this file beside it; told once (r32k).
    history_aside: Mutex<Option<PathBuf>>,
    /// The wake word, waiting while on (r25f), with the settings it started from.
    wake: Mutex<Option<(String, Option<sc_voice::wake::Waiting>)>>,
    /// The talk key was pressed during a wake turn: that turn is the key's now, not the silence timer's.
    key_took: AtomicBool,
    /// Some while the PC is locked (SEC-008): whether hands-free was listening, so unlock starts it again.
    locked: Mutex<Option<bool>>,
    mood: Mutex<Reactor>,
    /// Counts `mood` events, so a delayed mood can tell whether another one came first.
    moods: AtomicU64,
    /// Counts `halt`s, so words heard before a Stop never become a request after it (review 8, B19).
    halts: AtomicU64,
    /// The turn (`cancel`) is another agent's. Changed only under `cancel`'s lock.
    agents: AtomicBool,
    /// Ends the person's quick orders that run beside another request; a new one after each stop.
    beside: Mutex<Arc<Cancel>>,
    /// What was asked and answered beside a request: the next request's conversation has it.
    said_beside: Mutex<Vec<(String, String)>>,
    /// The title of the window the running request works in; empty when it has none.
    works_in: Mutex<String>,
    /// Those orders run one after another, as said.
    one_beside: tokio::sync::Mutex<()>,
    /// The brain for the chosen role, kept so a signed-in agent's spare process stays ready.
    model: Mutex<Option<(String, Arc<dyn Model>)>>,
    /// Requests said while another one runs, each with where its reply goes. Lock `cancel` first, then this.
    queue: Mutex<VecDeque<(String, Option<Answer>, Origin)>>,
    /// When a stop last named a shutdown that still waits (`about_shutdown`).
    told_waits: Mutex<Option<Instant>>,
    /// The words of the request that runs, as they came.
    asked: Mutex<String>,
    /// The newest `task` event, sent again when the queue changes.
    last_task: Mutex<Option<Value>>,
    /// An `activity` was told and not ended yet.
    acting: AtomicBool,
    /// r36c: the settings the last request changed by a fixed phrase, with their old values, for "undo that".
    undo_setting: Mutex<Option<Vec<(&'static str, Value)>>>,
    /// What is heard goes as text into the person's box (r36o).
    dictation: Mutex<dictate::Dictation>,
    /// The live voice's open call (r36l).
    live: Mutex<Option<live::Call>>,
    /// Stops every watch; replaced by a fresh one after each stop.
    watches: Mutex<Arc<Cancel>>,
    /// Stops the guide that is teaching; a new request or a stop ends it.
    teaching: Mutex<Arc<Cancel>>,
    /// Stops the watch on the marks shown now (r33w), and those marks: "circle it" means the first.
    marking: Mutex<Arc<Cancel>>,
    marked: Mutex<Vec<Value>>,
    /// A routine run that stopped midway: name, the texts it was given (memory only), and where it stopped.
    halted: Mutex<Option<routines::StoppedRun>>,
    /// The table a routine runs for (A8).
    rows: Mutex<rows::Rows>,
    /// Stops background agent jobs. Kept here, not in the Kit, so a replaced Kit's jobs still stop.
    jobs: sc_brain::tools::Jobs,
    me: Weak<App>,
    /// Settings, history and routine windows live here (tests give each App its own).
    dir: PathBuf,
}

/// Where one request's final reply, or why it failed, goes.
pub type Answer = tokio::sync::oneshot::Sender<Result<String, String>>;

/// Where a request came from (the Brain decides what each may do). Only the person's own words change money limits.
pub use sc_brain::access::Origin;

/// What Windows tells the person, when notifications are on: a request that ran over 20 s ended
/// (`ran`: its status and time), or Hands asks for approval (`ran` None). Only the title, never the reply.
/// While the PC is locked the lock screen may show it, so no title at all (F-11).
fn notice(on: bool, locked: bool, ran: Option<(&str, Duration)>, title: &str) -> Option<(&'static str, String)> {
    match ran {
        _ if !on => None,
        None if locked => Some(("Space Command needs you", String::new())),
        None => Some(("Space Command needs you", title.into())),
        Some((_, took)) if took <= Duration::from_secs(20) => None,
        Some(_) if locked => Some(("Space Command finished", String::new())),
        Some((status, _)) => {
            let word = match status {
                "done" => "Done",
                "stopped" => "Stopped",
                _ => "Could not finish",
            };
            Some(("Space Command", format!("{word}: {title}")))
        }
    }
}

pub fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

fn ms(t: Instant) -> u64 {
    t.elapsed().as_millis() as u64
}

/// Where Hands keeps routines and journals.
fn hands_dir(dir: &Path) -> PathBuf {
    std::env::var_os("SC_HANDS_DATA").map(PathBuf::from).unwrap_or_else(|| dir.to_path_buf())
}

impl App {
    pub fn new(ui: Box<dyn Ui>, voice: Box<dyn Voice>) -> Arc<App> {
        Self::at(store::dir(), ui, voice)
    }

    /// An App whose files live in `dir`.
    pub fn at(dir: PathBuf, ui: Box<dyn Ui>, voice: Box<dyn Voice>) -> Arc<App> {
        let mut saved = Saved::load(&dir.join("settings.json"));
        saved.state.locale = crate::win::locale();
        let models = net::models_dir(saved.models_dir.as_deref());
        // A folder on a drive that is gone says nothing about its models: they stay as they were (r31h bug 5).
        if models.is_dir() {
            saved.state.downloads.retain(|id, _| {
                net::catalog().downloads.iter().find(|d| d.id == *id).is_some_and(|d| net::installed(d, &models).is_ok())
            });
        }
        // Not ready until `check_models` has checked it this run (review 5, point 11), unless it was checked before and
        // has not changed: a person who chooses it right after a start is not told to wait (28 Dec).
        for (id, x) in &mut saved.state.downloads {
            let same = net::catalog().downloads.iter().any(|d| d.id == *id && net::checked(d, &models));
            x.status = if same { "ready" } else { "installing" }.into();
        }
        sc_brain::instructions::folder(&dir);
        let history = History::at(dir.join("history.jsonl"));
        let days = saved.state.settings["general"]["keep_history_days"].as_u64().unwrap_or(30);
        // A held or damaged settings file says nothing about how long to keep history: prune nothing (review 19 #4,
        // r32k: the person's 90 days are not the default 30).
        let mut history_aside = None;
        let prune = !saved.held && saved.damaged.is_none();
        if prune {
            history_aside = history.prune(days).ok().flatten();
            store::prune_journals(&hands_dir(&dir), days);
        }
        let app = Arc::new_cyclic(|me| App {
            saved: Mutex::new(saved),
            hands: Hands::new(),
            voice,
            ui,
            history,
            cancel: Mutex::new(None),
            talking: AtomicBool::new(false),
            trial: AtomicBool::new(false),
            keyed: Mutex::default(),
            lost: AtomicBool::new(false),
            turns: Mutex::default(),
            agent_turns: Mutex::default(),
            again: Mutex::default(),
            shown: Mutex::default(),
            speaking: Mutex::default(),
            cut: Mutex::default(),
            held: Mutex::default(),
            kept: Mutex::default(),
            kit: tokio::sync::Mutex::new(None),
            notes: Mutex::default(),
            downloads: Mutex::default(),
            setting_up: Mutex::default(),
            models_away: AtomicBool::new(false),
            looked: Mutex::default(),
            history_aside: Mutex::new(history_aside),
            wake: Mutex::default(),
            key_took: AtomicBool::new(false),
            locked: Mutex::new(None),
            mood: Mutex::default(),
            moods: AtomicU64::new(0),
            halts: AtomicU64::new(0),
            agents: AtomicBool::new(false),
            beside: Mutex::default(),
            said_beside: Mutex::default(),
            works_in: Mutex::default(),
            one_beside: Default::default(),
            model: Mutex::default(),
            queue: Mutex::default(),
            told_waits: Mutex::default(),
            asked: Mutex::default(),
            last_task: Mutex::default(),
            acting: AtomicBool::new(false),
            undo_setting: Mutex::default(),
            dictation: Mutex::default(),
            live: Mutex::default(),
            watches: Mutex::default(),
            teaching: Mutex::default(),
            marking: Mutex::default(),
            marked: Mutex::default(),
            halted: Mutex::new(routines::stopped_before(&dir)),
            rows: Mutex::default(),
            jobs: Default::default(),
            me: me.clone(),
            dir,
        });
        if prune {
            let _ = app.prune_rows(days);
        }
        let me = Arc::downgrade(&app);
        app.voice.tell(Box::new(move |t| {
            if let Some(app) = me.upgrade() {
                app.toast(t, "warn");
            }
        }));
        // Voice models load in the background once the chosen ones are checked.
        app.voice_configure();
        app
    }

    pub(crate) fn me(&self) -> Arc<App> {
        self.me.upgrade().expect("app")
    }

    /// The conversation a request from `origin` belongs to.
    fn turns_of(&self, origin: Origin) -> &Mutex<(String, sc_brain::planner::History)> {
        if origin == Origin::Agent { &self.agent_turns } else { &self.turns }
    }

    pub fn state(&self) -> AppState {
        lock(&self.saved).state.clone()
    }

    pub fn settings(&self) -> Value {
        lock(&self.saved).state.settings.clone()
    }

    fn get(&self, ptr: &str) -> Value {
        lock(&self.saved).state.settings.pointer(ptr).cloned().unwrap_or(Value::Null)
    }

    /// Saves, tells the UI and refreshes the tray.
    fn changed(&self) {
        let (s, err) = {
            let saved = lock(&self.saved);
            (saved.state.clone(), saved.save(&self.dir.join("settings.json")).err())
        };
        if let Some(e) = err {
            self.toast(&format!("Could not save settings: {}", crate::store::plain_io(&e)), "error");
        }
        self.ui.refresh(&s);
        self.ui.emit("state", serde_json::to_value(&s).unwrap_or_default());
        self.voice_configure();
        self.wake_sync();
    }

    pub fn main_size(&self) -> Option<[f64; 2]> {
        lock(&self.saved).main_size
    }

    pub fn remember_size(&self, size: [f64; 2]) {
        let mut s = lock(&self.saved);
        if s.main_size != Some(size) {
            s.main_size = Some(size);
            let _ = s.save(&self.dir.join("settings.json"));
        }
    }

    fn edit<R>(&self, f: impl FnOnce(&mut Saved) -> R) -> R {
        let r = f(&mut lock(&self.saved));
        self.changed();
        r
    }

    pub(crate) fn emit(&self, event: &str, payload: Value) {
        self.ui.emit(event, payload);
    }

    pub(crate) fn data_dir(&self) -> &Path {
        &self.dir
    }

    pub fn toast(&self, text: &str, kind: &str) {
        self.ui.emit("toast", json!({"text": text, "kind": kind}));
    }

    /// A due reminder or a missed job: the main window may be closed or covered, so Windows says it too. No words of the
    /// person on a locked screen (F-11).
    pub(crate) fn toast_everywhere(&self, text: &str, kind: &str) {
        self.toast(text, kind);
        if self.get("/general/notifications") != false {
            self.ui.notify("Space Command", if self.locked() { "A reminder is due." } else { text });
        }
    }

    fn mood(&self, mood: &str) {
        self.moods.fetch_add(1, SeqCst);
        self.ui.emit("mood", json!({"mood": mood}));
    }

    /// True when the face shows a reaction now.
    fn react(&self, m: Moment) -> bool {
        let r = lock(&self.mood).react(m, Instant::now());
        if let Some(r) = &r {
            self.ui.emit("mood", json!({"mood": r.mood, "until_ms": r.ms}));
        }
        r.is_some()
    }

    // ------------------------------------------------------------ settings

    pub fn start_hands(&self) {
        let me = self.me.clone();
        let settings: Arc<dyn Fn() -> Value + Send + Sync> =
            Arc::new(move || me.upgrade().map(|a| a.settings()).unwrap_or_default());
        let me = self.me.clone();
        let on: crate::hands::OnNote = Arc::new(move |n| {
            let Some(a) = me.upgrade() else { return };
            match n {
                // At once: as tasks of their own, many in a second could change places.
                Note::Doing(kind, at) => a.activity(json!(kind), at),
                n => drop(tokio::spawn(async move { a.on_note(n).await })),
            }
        });
        let ui_me = self.me.clone();
        *self.hands.before_instant.write().expect("hands") = Some(Box::new(move || {
            if let Some(a) = ui_me.upgrade() {
                a.ui.show_bar(false);
            }
        }));
        let act_me = self.me.clone();
        *self.hands.after_act.write().expect("hands") = Some(Box::new(move || {
            if let Some(a) = act_me.upgrade() {
                a.step_over();
            }
        }));
        let wait_me = self.me.clone();
        *self.hands.on_wait.write().expect("hands") = Some(Box::new(move || {
            // A page that only reads waits too, and says nothing.
            if let Some(a) = wait_me.upgrade().filter(|a| lock(&a.cancel).is_some()) {
                a.say_starting();
            }
        }));
        self.hands.start(settings, on);
    }

    async fn on_note(&self, n: Note) {
        let paused = lock(&self.saved).state.paused;
        match n {
            Note::Ready if paused => self.hands.stop().await,
            Note::Ready => {}
            Note::Lost(why) => {
                // A request that was acting now has an unknown result; the brain marks its step unknown.
                if lock(&self.cancel).is_some() {
                    self.lost.store(true, SeqCst);
                    self.toast(&format!("{why} The last step's result is unknown."), "warn");
                }
                self.control_off();
            }
            // Our own Stop coming back: the app stopped everything when it sent it. A late echo (it can come after
            // Resume) would stop the person's next request (r32g).
            Note::Stopped("") => {}
            // Everything stands still already; only a shutdown may wait.
            Note::Stopped(crate::hands::STOP_KEY) if paused => {
                self.about_shutdown(false, false);
            }
            Note::Stopped(why) => {
                let ended = self.work_runs() || self.talking.load(SeqCst);
                self.halt();
                self.toast(why, "info");
                self.mood("idle");
                if !paused {
                    self.resume_hands().await;
                }
                // The mouse or the keyboard only takes over: no stop of a shutdown.
                if why == crate::hands::STOP_KEY {
                    self.about_shutdown(ended, false);
                }
            }
            Note::Resumed => {}
            // SEC-008: locked, the microphone closes and nothing is heard, asked or spoken until unlock.
            Note::Locked(true) if !self.locked() => {
                let listening = self.talking.load(SeqCst) && self.get("/voice/mode") == "hands_free";
                *lock(&self.locked) = Some(listening);
                // Words heard before the lock never become a request after it.
                self.halts.fetch_add(1, SeqCst);
                self.live_stop();
                self.dictate_last("");
                self.voice.stop();
                self.talking.store(false, SeqCst);
                self.wake_sync();
                self.mood("idle");
            }
            Note::Locked(true) => {}
            Note::Locked(false) => {
                let listening = lock(&self.locked).take();
                self.wake_sync();
                if listening == Some(true) {
                    let _ = self.talk(true).await;
                }
            }
            Note::Asking(title) => {
                self.ui.emit("asking", json!({"title": title}));
                self.mood("asking");
                if let Some((t, x)) = notice(self.get("/general/notifications") != false, self.locked(), None, &title) {
                    self.ui.notify(t, &x);
                }
            }
            Note::Answered => self.ui.emit("asking", Value::Null),
            Note::TalkDown | Note::TalkUp => self.talk_key(n == Note::TalkDown).await,
            Note::EscTwice if self.busy() => self.esc_stop().await,
            Note::EscTwice => {}
            Note::Bar => self.open_bar(),
            Note::KeyTaken(key) => {
                self.toast(&format!("Another program already uses {key}. Choose another shortcut in Settings."), "warn")
            }
            Note::Said(text) => self.toast(&text, "warn"),
            Note::Pointing(area, label, window) => {
                self.ui.emit("control", json!({"on": true, "label": label, "area": area, "window": window}));
                if !lock(&self.saved).state.controlling {
                    self.edit(|s| s.state.controlling = true);
                }
            }
            Note::Doing(kind, at) => self.activity(json!(kind), at),
            Note::Numbers(marks) => {
                let list: Vec<Value> = marks.iter().map(|(n, a)| json!({"n": n, "area": a})).collect();
                self.ui.emit("numbers", if list.is_empty() { Value::Null } else { json!(list) });
            }
        }
    }

    /// What it does right now, from Hands and the brain; "none" once, when the work ends.
    fn activity(&self, kind: Value, at: Option<[i32; 2]>) {
        let on = kind != "none";
        if self.acting.swap(on, SeqCst) || on {
            self.ui.emit("activity", json!({"kind": kind, "at": at}));
        }
    }

    /// The work ended: by itself, by Stop, with an error, or because Hands is gone.
    fn control_off(&self) {
        self.step_over();
        self.activity(json!("none"), None);
    }

    /// One step ended. Outside an order (another agent's step) that is the end of the work too.
    fn step_over(&self) {
        if lock(&self.cancel).is_none() {
            self.activity(json!("none"), None);
        }
        self.ui.emit("control", json!({"on": false, "label": "", "area": null}));
        if lock(&self.saved).state.controlling {
            self.edit(|s| s.state.controlling = false);
        }
    }

    // ------------------------------------------------------------ pause, stop, hide

    fn cancel_task(&self) {
        if let Some(c) = lock(&self.cancel).as_ref() {
            c.cancel();
        }
    }

    /// Normal Quit: waiting requests are dropped, the running one is stopped, then the brain ends the
    /// processes it started. The forced exit and Windows' job are only the fallback.
    pub async fn quit(&self) {
        self.halt();
        let m = lock(&self.model).as_ref().map(|(_, m)| m.clone());
        if let Some(m) = m {
            m.stop().await;
        }
        // Only what we started: an Ollama of ours ends with the job, a server the person runs stays.
        crate::runtime::lmstudio::stop();
        crate::runtime::server::stop().await;
    }

    pub async fn stop(&self) {
        self.halt();
        self.hands.stop().await;
        if !lock(&self.saved).state.paused {
            self.resume_hands().await;
        }
        self.control_off();
        self.mood("idle");
    }

    /// The person's own Stop: the button, the tray, the key, the word. `stop` alone also runs when an agent goes away or
    /// the AI stops something, and that never touches a shutdown the person asked for.
    pub async fn person_stops(&self, aloud: bool) -> Option<String> {
        // A pause ended all work already; what is left of it only clears up.
        let ended = !self.state().paused && (self.work_runs() || self.talking.load(SeqCst));
        self.stop().await;
        self.about_shutdown(ended, aloud)
    }

    /// A request, dictation, a watched window, a guide or an agent's job is on. The voice alone is not: "stop" said into
    /// "Okay: shut down in 20 minutes" means the shutdown.
    pub(super) fn work_runs(&self) -> bool {
        lock(&self.cancel).is_some() || self.beside_runs()
    }

    /// The same without the request itself.
    fn beside_runs(&self) -> bool {
        // Whatever still runs holds a copy of its stop.
        let held = |s: &Mutex<Arc<Cancel>>| Arc::strong_count(&lock(s)) > 1;
        self.dictation_waits()
            || [&self.watches, &self.teaching, &self.beside].into_iter().any(held)
            || held(&self.jobs)
    }

    /// After a stop of the person's: a shutdown that waits is taken back, or named when the stop `ended` something else.
    /// A second stop within a minute takes it back whatever runs.
    pub(super) fn about_shutdown(&self, ended: bool, aloud: bool) -> Option<String> {
        let mut told = lock(&self.told_waits);
        let again = told.take().is_some_and(|t| t.elapsed() < Duration::from_secs(60));
        let (said, waits) = crate::schedule::stopped(self, ended && !again)?;
        *told = waits.then(Instant::now);
        drop(told);
        self.toast(&said, if waits { "warn" } else { "ok" }); // the main window
        self.ui.emit("reply", json!({"id": format!("stop{}", sc_core::new_id()), "text": said, "done": true})); // the character
        if aloud && self.get("/voice/speak_replies") == true {
            let _ = self.speak(&said);
        }
        Some(said)
    }

    /// The typing bar, from its key or a click on the logo.
    pub fn open_bar(&self) {
        if lock(&self.saved).state.paused {
            return self.toast("Space Command is paused. Resume it from the tray.", "info");
        }
        self.ui.show_bar(true);
        self.warm();
    }

    /// The one way work ends (Stop button, Stop key, a spoken "stop", pause, Quit): the queue, watches,
    /// teaching, background agent jobs, the running task and the microphone (review 8, B18).
    fn halt(&self) {
        self.halts.fetch_add(1, SeqCst);
        self.ui.stopped();
        self.live_stop();
        self.dictation_stops();
        lock(&self.queue).clear();
        self.forget_voiced();
        // The request first: guides and jobs it starts check its stop after taking theirs (review 8b).
        self.cancel_task();
        std::mem::take(&mut *lock(&self.beside)).cancel();
        std::mem::take(&mut *lock(&self.watches)).cancel();
        std::mem::take(&mut *lock(&self.teaching)).cancel();
        std::mem::take(&mut *lock(&self.jobs)).cancel();
        self.voice.stop();
        self.talking.store(false, SeqCst);
    }

    /// Paused: nothing listens or acts until resumed.
    pub async fn pause(&self, on: bool) {
        self.edit(|s| s.state.paused = on);
        if on {
            self.halt();
            self.hands.stop().await;
            self.control_off();
            self.mood("paused");
        } else {
            self.resume_hands().await;
            self.mood("idle");
        }
    }

    /// Hidden: the character goes away, everything still works.
    pub fn hide_character(&self, on: bool) {
        self.edit(|s| s.state.hidden = on);
        self.ui.show_overlay(!on);
    }

    // ------------------------------------------------------------ voice

    pub(crate) fn locked(&self) -> bool {
        lock(&self.locked).is_some()
    }

    /// Tells the person once the windows are up, if their settings file could not be read.
    pub fn after_start(&self) {
        crate::schedule::start(self.me());
        if lock(&self.saved).held {
            let file = self.dir.join("settings.json");
            self.toast(
                &format!("Your settings file could not be read, so defaults are used for now and nothing is saved over it. Changes last until Space Command closes. The file is {}.", file.display()),
                "warn",
            );
        }
        if let Some(copy) = lock(&self.history_aside).take() {
            self.toast(&format!("Some lines of your history could not be read. They are kept at {}.", copy.display()), "warn");
        }
        if let Some(copy) = lock(&self.saved).damaged.take() {
            self.toast(
                &format!("Your settings could not be read, so defaults are used. The old file is kept at {}.", copy.display()),
                "warn",
            );
        }
    }
}
