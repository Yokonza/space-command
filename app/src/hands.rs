//! Every use of `core/src/protocol.rs` in the app is in this file, so a protocol change is fixed here.
//! Starts sc-hands.exe with a private pipe, restarts it when it dies, and turns its events into `Note`s.

use crate::app::Origin;
use async_trait::async_trait;
use sc_brain::desk::Desk;
use sc_brain::hands_client::HandsClient;
use sc_core::protocol::{Act, Area, Cmd, Doing, Event, HandsSettings, Reply, StopBy, Target, Win};
use sc_core::result::{Outcome, StepResult};
use sc_core::step::{Action, WindowAction};
use serde_json::Value;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::SeqCst};
use std::sync::{Arc, RwLock};
use std::time::Duration;
use tokio::io::AsyncWriteExt;

/// What Hands tells the app, without protocol types.
#[derive(Debug, Clone, PartialEq)]
pub enum Note {
    Ready,
    /// Hands stopped working; anything it was doing is unknown.
    Lost(String),
    /// Empty when the app itself asked Hands to stop.
    Stopped(&'static str),
    Resumed,
    /// The PC was locked (`true`) or unlocked.
    Locked(bool),
    Asking(String),
    Answered,
    TalkDown,
    TalkUp,
    EscTwice,
    Bar,
    KeyTaken(String),
    /// Where it is about to act, a label, and the whole window it acts in.
    Pointing([i32; 4], String, Option<[i32; 4]>),
    /// What it does right now, and the point on the screen when one is known.
    Doing(Doing, Option<[i32; 2]>),
    /// A later word about a PC order ("Discord did not open a window").
    Said(String),
    /// Number labels to show; empty takes them away.
    Numbers(Vec<(u32, [i32; 4])>),
}

pub const STOP_KEY: &str = "Stopped by the stop key.";

fn note(e: Event) -> Note {
    match e {
        Event::Stopped { by } => Note::Stopped(match by {
            StopBy::Key => STOP_KEY,
            StopBy::Mouse => "Stopped: you moved the mouse.",
            StopBy::Keyboard => "Stopped: you typed.",
            StopBy::Administrator => "Stopped: an administrator window came to the front.",
            StopBy::System => "Stopped: the screen locked, the PC went to sleep, or the screens changed.",
            // Our own Stop coming back: the app already knows.
            StopBy::App => "",
        }),
        Event::Resumed => Note::Resumed,
        Event::Locked { on } => Note::Locked(on),
        Event::Asking { title } => Note::Asking(title),
        Event::Answered { .. } => Note::Answered,
        Event::TalkDown => Note::TalkDown,
        Event::TalkUp => Note::TalkUp,
        Event::EscTwice => Note::EscTwice,
        Event::Bar => Note::Bar,
        Event::KeyTaken { key } => Note::KeyTaken(key),
        Event::Pointing { area, label, window } => Note::Pointing(area, label, window),
        Event::Activity { kind, at } => Note::Doing(kind, at),
        Event::Pc(d) => Note::Said(d.said),
        Event::Numbers { marks } => Note::Numbers(marks),
    }
}

pub type OnNote = Arc<dyn Fn(Note) + Send + Sync>;

pub struct Hands {
    client: RwLock<Option<Arc<HandsClient>>>,
    pid: AtomicU32,
    /// Called before an instant command, so our typing bar is out of the way.
    pub before_instant: RwLock<Option<Box<dyn Fn() + Send + Sync>>>,
    /// Called when a step or replay is over, so the control glow shows only while Hands acts.
    pub after_act: RwLock<Option<Box<dyn Fn() + Send + Sync>>>,
    /// The task that brought a routine's window forward, open until the run ends (`end_held`), so Hands gives the
    /// person's window back after the routine worked in it (f31; review 11, #6).
    held: std::sync::Mutex<Option<String>>,
    /// `keep_running`, so `end` can end it.
    keeper: std::sync::Mutex<Option<tokio::task::JoinHandle<()>>>,
    /// Called when an order has waited 1 s for Hands to start.
    pub on_wait: RwLock<Option<Box<dyn Fn() + Send + Sync>>>,
    /// Hands is on its way and has not the person's settings yet: an order waits (`client`). Off once it keeps dying.
    starting: AtomicBool,
    /// Every Stop; one during that wait ends the order that waits.
    stops: AtomicU32,
    /// The request that runs has used Hands.
    used: AtomicBool,
}

const NOT_RUNNING: &str = "Hands is not running right now. It is starting again.";
/// The longest an order waits for Hands to start.
const START_LIMIT: Duration = Duration::from_secs(30);

/// Where a run of a routine begins.
pub enum RunAt {
    /// Where this halted task of Hands stopped.
    Halted(String),
    /// A new task, at this step (from 1) or the first.
    Step(Option<u32>),
}

impl Hands {
    pub fn new() -> Arc<Self> {
        Arc::new(Self {
            client: RwLock::new(None),
            pid: AtomicU32::new(0),
            before_instant: RwLock::new(None),
            after_act: RwLock::new(None),
            held: Default::default(),
            keeper: Default::default(),
            on_wait: RwLock::new(None),
            starting: AtomicBool::new(false),
            stops: AtomicU32::new(0),
            used: AtomicBool::new(false),
        })
    }

    pub fn ready(&self) -> bool {
        self.client.read().expect("hands").is_some()
    }

    /// Hands for an order. While Hands starts, one that has not used it yet waits instead of failing. One that has may
    /// be done in part, so it never goes on in a new Hands.
    async fn client(&self) -> Result<Arc<HandsClient>, String> {
        let (stops, began) = (self.stops.load(SeqCst), tokio::time::Instant::now());
        let mut told = false;
        while self.starting() && !self.used.load(SeqCst) {
            tokio::time::sleep(Duration::from_millis(50)).await;
            if self.stops.load(SeqCst) != stops {
                return Err(sc_brain::model::CANCELLED.into());
            }
            if began.elapsed() >= START_LIMIT {
                return Err(NOT_RUNNING.into());
            }
            if !told && began.elapsed() >= Duration::from_secs(1) {
                told = true;
                if let Some(f) = self.on_wait.read().expect("hands").as_ref() {
                    f();
                }
            }
        }
        let c = self.now()?;
        self.used.store(true, SeqCst);
        Ok(c)
    }

    fn now(&self) -> Result<Arc<HandsClient>, String> {
        self.client.read().expect("hands").clone().ok_or_else(|| NOT_RUNNING.into())
    }

    pub fn starting(&self) -> bool {
        self.starting.load(SeqCst)
    }

    /// The next request begins: it has not used Hands yet.
    pub fn new_order(&self) {
        self.used.store(false, SeqCst);
    }

    /// Tests: a Hands of the test's own.
    #[cfg(test)]
    pub fn stand_in(&self, c: HandsClient) {
        *self.client.write().expect("hands") = Some(Arc::new(c));
    }

    /// sc-hands.exe next to our own program.
    pub fn exe() -> PathBuf {
        let me = std::env::current_exe().unwrap_or_default();
        me.with_file_name("sc-hands.exe")
    }

    /// Hands stops what it does and ends, and is not started again.
    pub async fn end(&self) {
        self.stop().await;
        let keeper = self.keeper.lock().expect("hands").take();
        if let Some(k) = keeper {
            k.abort();
            // Its Hands process ends with it (`kill_on_drop`).
            let _ = k.await;
        }
        *self.client.write().expect("hands") = None;
        self.starting.store(false, SeqCst);
    }

    /// `keep_running` in the background.
    pub fn start(self: &Arc<Self>, settings: Arc<dyn Fn() -> Value + Send + Sync>, on: OnNote) {
        self.starting.store(true, SeqCst);
        let k = tokio::spawn(self.clone().keep_running(settings, on));
        *self.keeper.lock().expect("hands") = Some(k);
    }

    /// Runs Hands for as long as the app lives. `settings` gives the current settings JSON at each start.
    async fn keep_running(self: Arc<Self>, settings: Arc<dyn Fn() -> Value + Send + Sync>, on: OnNote) {
        let mut quick_deaths = 0u32;
        loop {
            let started = std::time::Instant::now();
            match self.run_once(&settings, &on).await {
                Ok(()) => on(Note::Lost("Hands stopped. Starting it again.".into())),
                Err(e) => on(Note::Lost(e)),
            }
            quick_deaths = if started.elapsed() < Duration::from_secs(20) { quick_deaths + 1 } else { 0 };
            self.starting.store(quick_deaths < 3, SeqCst);
            *self.client.write().expect("hands") = None;
            self.pid.store(0, SeqCst);
            // The first restart is at once; one that keeps dying waits longer each time, up to 31 s.
            tokio::time::sleep(Duration::from_secs(u64::from(quick_deaths.saturating_sub(1).min(6)) * 5 + 1)).await;
        }
    }

    async fn run_once(&self, settings: &Arc<dyn Fn() -> Value + Send + Sync>, on: &OnNote) -> Result<(), String> {
        let exe = Self::exe();
        let name = format!("space-command-{}", secret(20));
        let key = secret(40);
        let mut child = tokio::process::Command::new(&exe)
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            // Ours alone (`light_pages`): programs Hands opens for the person would draw without the graphics card too.
            .env_remove("WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS")
            .creation_flags(0x0800_0000)
            .kill_on_drop(true)
            .spawn()
            .map_err(|e| format!("Could not start Hands ({}): {e}", exe.display()))?;
        let mut stdin = child.stdin.take().ok_or("Hands has no input.")?;
        stdin.write_all(format!("\\\\.\\pipe\\{name}\n{key}\n").as_bytes()).await.map_err(|e| e.to_string())?;
        drop(stdin);
        // Hands makes the pipe; it may take a moment.
        let mut tries = 0;
        let (client, mut events) = loop {
            match HandsClient::connect(&name, &key).await {
                Ok(c) => break c,
                Err(_) if tries < 300 => {
                    if let Ok(Some(s)) = child.try_wait() {
                        return Err(format!("Hands could not start ({s})."));
                    }
                    tries += 1;
                    tokio::time::sleep(Duration::from_millis(100)).await;
                }
                Err(e) => return Err(e),
            }
        };
        let client = Arc::new(client);
        self.pid.store(child.id().unwrap_or(0), SeqCst);
        *self.client.write().expect("hands") = Some(client.clone());
        let _ = self.settings(&settings()).await;
        self.starting.store(false, SeqCst);
        on(Note::Ready);
        loop {
            tokio::select! {
                e = events.recv() => match e {
                    Some(e) => on(note(e)),
                    None => break,
                },
                _ = child.wait() => break,
            }
        }
        let _ = child.kill().await;
        Ok(())
    }

    pub async fn settings(&self, s: &Value) -> Result<(), String> {
        let text = |p: &str| s.pointer(p).and_then(Value::as_str).unwrap_or_default().to_string();
        let hs = HandsSettings {
            stop_key: text("/keys/stop"),
            talk_key: text("/keys/talk"),
            bar_key: text("/keys/bar"),
            blocked_programs: s
                .pointer("/control/blocked")
                .and_then(Value::as_array)
                .map(|a| a.iter().filter_map(|v| v.as_str().map(String::from)).collect())
                .unwrap_or_default(),
            takeover: s.pointer("/control/takeover").and_then(Value::as_bool).unwrap_or(true),
            others_input: s.pointer("/control/others_input").and_then(Value::as_bool).unwrap_or(false),
            undo_in_memory: s["general"]["keep_history_days"] == 0,
            // Unknown values fall back to the safest: ask, never.
            mode: serde_json::from_value(s["control"]["mode"].clone()).unwrap_or_default(),
            send_screen: serde_json::from_value(s["privacy"]["send_screen"].clone()).unwrap_or_default(),
            pointer_ms: 40,
            // Audit row 30: setting `limits`, larger defaults when unset.
            limits: serde_json::from_value(s["limits"].clone()).unwrap_or_default(),
            trust: trust(s),
            folders: folder_rules(s),
        };
        self.now()?.call(Cmd::Settings(hs)).await.map(|_| ())
    }

    pub async fn stop(&self) {
        self.stops.fetch_add(1, SeqCst);
        if let Ok(c) = self.now() {
            let _ = c.call(Cmd::Stop).await;
        }
    }

    pub async fn resume(&self) {
        if let Ok(c) = self.now() {
            let _ = c.call(Cmd::Resume).await;
        }
    }

    pub async fn routines(&self) -> Result<Vec<String>, String> {
        match self.client().await?.call(Cmd::Routines).await? {
            Reply::Routines(v) => Ok(v),
            _ => Err("Hands gave an odd answer.".into()),
        }
    }

    pub async fn save_routine(&self, task: &str, name: &str, keep_texts: bool) -> Result<(), String> {
        self.client().await?.call(Cmd::SaveRoutine { task: task.into(), name: name.into(), keep_texts }).await.map(|_| ())
    }

    /// "Show me once": starts recording, or stops and answers `Reply::Recorded`.
    pub async fn record(&self, on: bool) -> Result<Reply, String> {
        self.client().await?.call(Cmd::Record { on, keep: true }).await
    }

    /// Ends any recording and drops its steps.
    pub async fn record_drop(&self) -> Result<Reply, String> {
        self.client().await?.call(Cmd::Record { on: false, keep: false }).await
    }

    /// Whether a recording is on, without ending it.
    pub async fn record_state(&self) -> Result<bool, String> {
        match self.client().await?.call(Cmd::RecordState).await? {
            Reply::Answer(on) => Ok(on),
            r => Err(format!("unexpected reply {r:?}")),
        }
    }

    pub async fn save_recording(&self, name: &str, fields: Vec<String>, keep: Vec<bool>) -> Result<(), String> {
        self.client().await?.call(Cmd::SaveRecording { name: name.into(), fields, keep }).await.map(|_| ())
    }

    pub async fn delete_routine(&self, name: &str) -> Result<(), String> {
        self.client().await?.call(Cmd::DeleteRoutine { name: name.into() }).await.map(|_| ())
    }

    /// The window a routine runs in (`place_of`), brought to the front when `bring`.
    pub async fn routine_window(
        &self,
        name: &str,
        place: Option<(String, String)>,
        stopped: Option<u64>,
        bring: bool,
    ) -> Result<Win, String> {
        let c = self.client().await?;
        let ws = match c.call(Cmd::Windows).await? {
            Reply::Windows(w) => w,
            _ => return Err("Hands gave an odd answer.".into()),
        };
        let w = place_of(&ws, name, place.as_ref(), stopped)?;
        if bring && !w.front {
            self.bring_forward(w.window, &w.title).await?;
        }
        Ok(w.clone())
    }

    /// Replays a saved routine in `window`, as a new task or going on with a halted one, which Hands
    /// takes up at the step it stopped at, looking again and never redoing a finished step. `texts` fill, in order,
    /// the texts the routine asks for. Ok(None) only when Hands says Done. Ok(Some): it stopped midway and its task
    /// stays open, so it can go on later; `end_task` closes it.
    #[allow(clippy::too_many_arguments)]
    pub async fn run_routine(
        &self,
        name: &str,
        max_steps: u32,
        window: u64,
        texts: Vec<String>,
        at: RunAt,
        origin: Origin,
        words: &str,
    ) -> Result<Option<Halt>, Fail> {
        let c = self.client().await?;
        let (task, from) = match at {
            RunAt::Halted(t) => (t, None),
            RunAt::Step(from) => {
                let task = format!("r{}", sc_core::new_id());
                self.begin(&task, name, max_steps, window, origin, words).await?;
                (task, from)
            }
        };
        let run =
            self.call(Cmd::Replay { task: task.clone(), routine: name.into(), window, texts, from }).await.map(|r| r.opened().0);
        let (why, planned) = match run {
            Ok(Reply::Replayed { last }) => (None, last),
            Ok(Reply::Halted { step, why }) => {
                let unsure = matches!(why, StepResult::Unknown(_));
                return Ok(Some(Halt { task, step, window, why: said(&why), unsure }));
            }
            Ok(Reply::Step(r)) => (Some(said(&r)), 0),
            Ok(other) => (Some(format!("{other:?}")), 0),
            Err(e) => (Some(e), 0),
        };
        let end = c.call(Cmd::End { task, planned }).await;
        // From here on it had begun: only Hands' "Done" is proof, and anything else may have done something.
        match (why, end) {
            (Some(w), _) => Err(format!("The routine stopped: {w}")),
            (None, Ok(Reply::Ended { outcome, .. })) => ended(name, outcome),
            (None, _) => Err("The routine ran, but Hands gave no final result, so I am not sure it all worked.".into()),
        }
        .map(|_| None)
        .map_err(|why| Fail { why, may_be_done: true })
    }

    /// Opens a task limited to `window`, its one window unless a step proves it opened another (F-04).
    pub async fn begin(
        &self,
        task: &str,
        name: &str,
        max_steps: u32,
        window: u64,
        origin: Origin,
        words: &str,
    ) -> Result<(), String> {
        let c = self.client().await?;
        for cmd in opening(task, name, max_steps, window, origin, words) {
            c.call(cmd).await?;
        }
        Ok(())
    }

    /// Closes a halted routine's task, so its receipt is kept.
    pub async fn end_task(&self, task: &str) {
        if let Ok(c) = self.now() {
            let _ = c.call(Cmd::End { task: task.into(), planned: 0 }).await;
        }
    }

    /// Brings a window to the front through a checked step, then makes sure it is there.
    async fn bring_forward(&self, window: u64, title: &str) -> Result<(), String> {
        let c = self.client().await?;
        let task = format!("f{}", sc_core::new_id());
        // The journal stays on disk: no window or document name in its title.
        let name = "Bring a window to the front".to_string();
        c.call(Cmd::Begin { task: task.clone(), name, max_steps: 1 }).await?;
        let front_step = Act::Do(Action::Window(WindowAction::Front));
        let step =
            Cmd::Step { task: task.clone(), n: 1, read: None, window, target: Target::Nothing, action: front_step, expect: None };
        let r = self.call(step).await;
        self.end_held().await;
        *self.held.lock().expect("held") = Some(task);
        let r = match (r, front(&c).await) {
            (Ok(_), Ok(f)) if f == window => Ok(()),
            (Err(e), _) => Err(format!("I could not bring \"{title}\" to the front ({e}), so I did nothing.")),
            _ => Err(format!("Windows did not let me bring \"{title}\" to the front, so I did nothing.")),
        };
        if r.is_err() {
            self.end_held().await;
        }
        r
    }

    /// Ends the task that brought a window forward for this run, once the run is over.
    pub async fn end_held(&self) {
        let task = self.held.lock().expect("held").take();
        if let (Some(task), Ok(c)) = (task, self.now()) {
            let _ = c.call(Cmd::End { task, planned: 1 }).await;
        }
    }

    /// For `--check`: windows Hands can see, and a picture of the main screen.
    pub async fn check(&self) -> Result<String, String> {
        let c = self.client().await?;
        let n = match c.call(Cmd::Windows).await? {
            Reply::Windows(w) => w.len(),
            _ => 0,
        };
        let pic = match c.call(Cmd::Shot { of: Area::Screen { monitor: 0 }, max_side: 320, png: false }).await {
            Ok(Reply::Shot { width, height, .. }) => format!("a {width}x{height} picture"),
            Ok(_) => "no picture".into(),
            Err(e) => format!("no picture ({e})"),
        };
        Ok(format!("sees {} and took {pic}", crate::net::counted(n, "window")))
    }
}

/// The open program `p` is the saved one. Hands names a program by its full path; a routine saved with only its file
/// name (an older record) matches that file name (r24d). A saved full path must match exactly.
fn same_program(saved: &str, p: &str) -> bool {
    p.eq_ignore_ascii_case(saved)
        || (!saved.contains(['\\', '/']) && p.rsplit(['\\', '/']).next().is_some_and(|f| f.eq_ignore_ascii_case(saved)))
}

/// Where a routine runs. Going on after a halt: the window it stopped in while that is open in the same program,
/// whatever its title says by now and however many look like it (r31h, bug 1). Else its own window (`place`: program, title). Routines saved
/// before they kept a window run in the one in front.
fn place_of<'a>(ws: &'a [Win], name: &str, place: Option<&(String, String)>, stopped: Option<u64>) -> Result<&'a Win, String> {
    let its = |w: &&Win| Some(w.window) == stopped && place.is_none_or(|(p, _)| same_program(p, &w.program));
    if let Some(w) = ws.iter().find(its) {
        return Ok(w);
    }
    match place {
        Some((program, title)) => pick_window(ws, program, title).map_err(|e| format!("{name}: {e}")),
        None if stopped.is_some() => Err(format!("The window {name} ran in is closed, so I did nothing.")),
        None => ws.iter().find(|w| w.front).ok_or("No window is in front.".into()),
    }
}

/// The routine's own window: same program and exactly the saved title. Only a leading "*"
/// unsaved mark is ignored ("*notes.txt - Notepad" is "notes.txt - Notepad"). Never a guess.
pub fn pick_window<'a>(ws: &'a [Win], program: &str, title: &str) -> Result<&'a Win, String> {
    fn plain(t: &str) -> &str {
        t.strip_prefix('*').unwrap_or(t)
    }
    let want = plain(title);
    let found: Vec<&Win> =
        ws.iter().filter(|w| !want.is_empty() && same_program(program, &w.program) && plain(&w.title) == want).collect();
    match found[..] {
        [w] => Ok(w),
        [] => Err(format!("I wanted the window \"{want}\", but no open window has that exact title. Open it, then ask again.")),
        _ => Err(format!(
            "{} windows look like \"{title}\", so I did not guess. Close the ones you do not mean, then ask again.",
            found.len()
        )),
    }
}

/// When it asks. Unknown values fall back to asking before every change.
pub fn trust(s: &Value) -> sc_core::rules::Trust {
    match s["control"]["access"] == "full" {
        // Full access (r25a): no approval questions; what the rules refuse stays refused.
        true => sc_core::rules::Trust::Full,
        false => serde_json::from_value(s["control"]["trust"].clone()).unwrap_or(sc_core::rules::Trust::Always),
    }
}

/// The commands that open a task in `window`, with who asked (`Origin::asked`).
fn opening(task: &str, name: &str, max_steps: u32, window: u64, origin: Origin, words: &str) -> Vec<Cmd> {
    let asked = origin.asked(task, words);
    let task = task.to_string();
    let begin = Cmd::Begin { task: task.clone(), name: name.into(), max_steps };
    let scope = Cmd::Scope { task, window: Some(window), reach: Default::default(), named: false };
    [Some(begin), asked, Some(scope)].into_iter().flatten().collect()
}

/// Why a routine did not end well. `may_be_done`: something of it may have happened, so it is never simply run again.
#[derive(Debug, Clone)]
pub struct Fail {
    pub why: String,
    pub may_be_done: bool,
}

/// A routine that stopped before step `step` (from 1) was proven, in `window`. Its Hands task is still open.
#[derive(Debug, Clone)]
pub struct Halt {
    pub task: String,
    pub step: u32,
    pub window: u64,
    pub why: String,
    /// It may have worked: only the task that did it can look again, so it is never done by another (A5).
    pub unsure: bool,
}

/// Why a step was not proven, in plain words.
fn said(r: &StepResult) -> String {
    match r {
        StepResult::Seen(_) => "it worked".into(),
        StepResult::DidNotHappen(w) | StepResult::Refused(w) => w.clone(),
        StepResult::Unknown(w) => format!("I cannot tell whether it worked ({w})"),
        StepResult::Expired => "nobody answered the question".into(),
        StepResult::Stopped => "it was stopped".into(),
    }
}

/// Hands' final word on a routine: only Done is done.
fn ended(name: &str, outcome: Outcome) -> Result<(), String> {
    let but = match outcome {
        Outcome::Done => return Ok(()),
        Outcome::PartlyDone => "only part of it worked",
        Outcome::Failed => "it did not work",
        Outcome::Stopped | Outcome::Expired => "it was stopped before the end",
        Outcome::Unknown => "I am not sure it worked",
    };
    Err(format!("{name} ended, but {but}."))
}

async fn front(c: &HandsClient) -> Result<u64, String> {
    match c.call(Cmd::Windows).await? {
        Reply::Windows(w) => w.iter().find(|w| w.front).map(|w| w.window).ok_or("No window is in front.".into()),
        _ => Err("Hands gave an odd answer.".into()),
    }
}

#[async_trait]
impl Desk for Hands {
    async fn call(&self, cmd: Cmd) -> Result<sc_core::protocol::Reply, String> {
        use sc_core::pc::{FieldOrder, Pc};
        let c = if matches!(cmd, Cmd::Stop) { self.now()? } else { self.client().await? };
        // Dictation and the marked text look for the box behind our bar too (r36o).
        if matches!(cmd.inner(), Cmd::Instant { .. } | Cmd::Pc(Pc::Field(FieldOrder::Start | FieldOrder::Marked))) {
            if let Some(f) = self.before_instant.read().expect("hands").as_ref() {
                f();
            }
            let pid = self.pid.load(SeqCst);
            // SAFETY: plain call; failure only means Hands cannot take the focus.
            let _ = unsafe { windows::Win32::UI::WindowsAndMessaging::AllowSetForegroundWindow(pid) };
        }
        // Typed and read text never reaches a log (Kimi review 8, #19).
        let debug = std::env::var_os("SC_DEBUG").is_some().then(|| sc_brain::planner::redact(&format!("{cmd:?}")));
        let acts = matches!(cmd, Cmd::Step { .. } | Cmd::Replay { .. });
        let r = c.call(cmd).await;
        if acts && let Some(f) = self.after_act.read().expect("hands").as_ref() {
            f();
        }
        if let Some(c) = debug {
            eprintln!("hands: {c} -> {}", sc_brain::planner::redact(&format!("{r:?}")));
        }
        r
    }
}

/// Letters and digits from the system's random generator.
pub fn secret(n: usize) -> String {
    const ABC: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789";
    let mut bytes = vec![0u8; n];
    // SAFETY: fills our own buffer.
    let ok = unsafe {
        windows::Win32::Security::Cryptography::BCryptGenRandom(
            None,
            &mut bytes,
            windows::Win32::Security::Cryptography::BCRYPT_USE_SYSTEM_PREFERRED_RNG,
        )
    };
    assert!(ok.is_ok(), "no random numbers");
    bytes.iter().map(|b| ABC[*b as usize % ABC.len()] as char).collect()
}

/// Settings `privacy.folders` (added), `privacy.always` and `privacy.never`, as one list for Hands and the finder.
pub fn folder_rules(s: &Value) -> Vec<(String, sc_core::rules::Access)> {
    let list = |k: &str| -> Vec<String> { serde_json::from_value(s["privacy"][k].clone()).unwrap_or_default() };
    sc_core::rules::folder_rules(&list("folders"), &list("always"), &list("never"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use sc_core::protocol::Reach;

    /// Seen in the test room: setup's first "Do it" came before Hands was up and was refused.
    #[tokio::test]
    async fn an_order_just_after_the_start_waits_for_hands_and_a_stop_ends_the_wait() {
        let h = Hands::new();
        assert!(h.call(Cmd::Windows).await.unwrap_err().contains("not running"), "nothing starts, so nothing to wait for");
        h.starting.store(true, SeqCst);
        let order = tokio::spawn({
            let h = h.clone();
            async move { h.call(Cmd::Windows).await }
        });
        tokio::time::sleep(Duration::from_millis(200)).await;
        assert!(!order.is_finished(), "refused while Hands starts");
        let names = tokio::time::timeout(Duration::from_millis(200), h.routines()).await;
        assert!(names.is_err(), "\"run Form\" right after the start went to the AI: its name was not known yet");
        h.stop().await;
        assert_eq!(order.await.unwrap().unwrap_err(), "Stopped.");
        let order = tokio::spawn({
            let h = h.clone();
            async move { h.call(Cmd::Windows).await }
        });
        tokio::time::sleep(Duration::from_millis(200)).await;
        let (ours, theirs) = tokio::io::duplex(1 << 16);
        tokio::spawn(async move {
            use tokio::io::{AsyncBufReadExt, BufReader};
            let (r, mut w) = tokio::io::split(theirs);
            let mut lines = BufReader::new(r).lines();
            while let Ok(Some(l)) = lines.next_line().await {
                let sc_core::protocol::Ask { id, .. } = serde_json::from_str(&l).unwrap();
                let t = sc_core::protocol::Tell::Reply { id, ok: Reply::Windows(vec![]) };
                w.write_all((serde_json::to_string(&t).unwrap() + "\n").as_bytes()).await.unwrap();
            }
        });
        h.stand_in(HandsClient::over(ours, "x").await.unwrap().0);
        h.starting.store(false, SeqCst);
        assert!(matches!(order.await.unwrap(), Ok(Reply::Windows(_))));
        // Hands ends while this request runs: it has used Hands, so it never goes on in the new one; the next one waits.
        *h.client.write().unwrap() = None;
        h.starting.store(true, SeqCst);
        assert_eq!(h.call(Cmd::Windows).await.unwrap_err(), NOT_RUNNING);
        h.new_order();
        assert!(tokio::time::timeout(Duration::from_millis(200), h.call(Cmd::Windows)).await.is_err(), "refused");
    }

    #[tokio::test(start_paused = true)]
    async fn an_order_says_that_it_waits_and_gives_up_after_the_limit() {
        let h = Hands::new();
        let told = Arc::new(AtomicU32::new(0));
        let t = told.clone();
        *h.on_wait.write().unwrap() = Some(Box::new(move || {
            t.fetch_add(1, SeqCst);
        }));
        h.starting.store(true, SeqCst);
        let began = tokio::time::Instant::now();
        assert!(tokio::time::timeout(Duration::from_millis(900), h.call(Cmd::Windows)).await.is_err());
        assert_eq!(told.load(SeqCst), 0, "a short wait says nothing");
        assert_eq!(h.call(Cmd::Windows).await.unwrap_err(), NOT_RUNNING);
        assert_eq!(told.load(SeqCst), 1);
        assert!(began.elapsed() < Duration::from_secs(32), "{:?}", began.elapsed());
    }

    #[test]
    fn a_routine_finds_its_own_window_not_the_one_in_front() {
        let w = |window, title: &str, program: &str, front| Win {
            window,
            title: title.into(),
            program: program.into(),
            front,
            administrator: false,
            area: [0, 0, 1, 1],
            ours: false,
        };
        let ws = [w(1, "Mail - Outlook", "outlook.exe", true), w(2, "*notes.txt - Notepad", "Notepad.exe", false)];
        assert_eq!(pick_window(&ws, "notepad.exe", "notes.txt - Notepad").map(|w| w.window), Ok(2));
        assert!(pick_window(&ws, "notepad.exe", "plan.txt - Notepad").is_err(), "another file is not its window");
        assert!(pick_window(&ws, "testwin.exe", "Mail - Outlook").is_err(), "another program is not its window");
        // r24d: Hands names a program by its full path; a routine saved with only its file name still finds it.
        let ws = [w(3, "SC Routine", r"e:\target\debug\testwin.exe", false), w(4, "SC Routine", r"e:\x\notwin.exe", false)];
        assert_eq!(pick_window(&ws, "testwin.exe", "SC Routine").map(|w| w.window), Ok(3));
        assert!(pick_window(&ws, r"c:\other\testwin.exe", "SC Routine").is_err(), "a saved full path must match exactly");
        assert!(pick_window(&ws, "win.exe", "SC Routine").is_err(), "a part of a name is not the name");
    }

    /// r31h, bug 1: going on uses the window it stopped in, also when its title changed or a second one looks like it.
    #[test]
    fn a_stopped_routine_goes_on_in_its_own_window() {
        let w = |window, title: &str, program: &str, front| Win {
            window,
            title: title.into(),
            program: program.into(),
            front,
            administrator: false,
            area: [0, 0, 1, 1],
            ours: false,
        };
        let place = ("form.exe".to_string(), "Form".to_string());
        let at = |ws: &[Win], place: Option<&(String, String)>, stopped| {
            place_of(ws, "Fill", place, stopped).map(|w| w.window).map_err(|e| e.to_string())
        };
        let ws = [w(1, "Form", r"C:\form.exe", false), w(2, "Form", r"C:\form.exe", true), w(3, "Mail", r"C:\mail.exe", false)];
        assert_eq!(at(&ws, Some(&place), Some(1)), Ok(1), "two look the same: the one it stopped in");
        assert!(at(&ws, Some(&place), None).unwrap_err().contains("2 windows"), "a new run still never guesses");
        let ws = [w(1, "Form (1 of 3 done)", r"C:\form.exe", false), w(2, "Form", r"C:\form.exe", true)];
        assert_eq!(at(&ws, Some(&place), Some(1)), Ok(1), "its title changed");
        assert_eq!(at(&ws, Some(&place), Some(9)), Ok(2), "closed and opened again: its saved window");
        let ws = [w(1, "Mail", r"C:\mail.exe", true), w(2, "Form", r"C:\form.exe", false)];
        assert_eq!(at(&ws, Some(&place), Some(1)), Ok(2), "Windows gave its number to another program");
        assert!(at(&ws, None, Some(9)).unwrap_err().contains("closed"));
        assert_eq!(at(&ws, None, None), Ok(1), "no saved window: the one in front");
    }

    /// Review 4, point 6: a unique exact title beats a longer one in front; two equal ones ask the person.
    #[test]
    fn a_routine_never_guesses_between_documents() {
        let w = |window, title: &str, front| Win {
            window,
            title: title.into(),
            program: "notepad.exe".into(),
            front,
            administrator: false,
            area: [0, 0, 1, 1],
            ours: false,
        };
        let ws = [w(1, "old notes.txt - Notepad", true), w(2, "*notes.txt - Notepad", false)];
        assert_eq!(pick_window(&ws, "notepad.exe", "notes.txt - Notepad").map(|w| w.window), Ok(2));
        let ws = [w(1, "notes.txt - Notepad", true), w(2, "notes.txt - Notepad", false)];
        assert!(pick_window(&ws, "notepad.exe", "notes.txt - Notepad").unwrap_err().contains("2 windows"));
        let ws = [w(1, "a notes.txt - Notepad", true), w(2, "b notes.txt - Notepad", false)];
        assert!(pick_window(&ws, "notepad.exe", "notes.txt - Notepad").is_err());
        // Review 5, point 6: one window that only holds the title is still not its window.
        let ws = [w(1, "old notes.txt - Notepad", true)];
        let e = pick_window(&ws, "notepad.exe", "notes.txt - Notepad").unwrap_err();
        assert!(e.contains("\"notes.txt - Notepad\""), "{e}");
        let ws = [w(1, "Notes.txt - Notepad", true)];
        assert!(pick_window(&ws, "notepad.exe", "notes.txt - Notepad").is_err(), "exact means exact case");
    }

    /// Review 4, point 8: only Done is a finished routine.
    #[test]
    fn a_routine_that_did_not_finish_is_not_done() {
        use sc_core::result::Outcome::*;
        assert_eq!(ended("Bench", Done), Ok(()));
        for o in [PartlyDone, Stopped, Failed, Expired, Unknown] {
            assert!(ended("Bench", o).unwrap_err().starts_with("Bench ended, but"), "{o:?}");
        }
    }

    /// F-04 and SEC-NEW-1: every task is limited to its window; only the person's run counts for Full access.
    #[test]
    fn a_task_opens_with_its_window_and_who_asked() {
        let kinds = |origin| {
            let cmds = opening("t", "Form", 5, 7, origin, "run the routine Form");
            cmds.iter()
                .map(|c| match c {
                    Cmd::Begin { .. } => "begin".to_string(),
                    Cmd::Asked { words, away, .. } => format!("asked {words} {away}"),
                    Cmd::Scope { window: Some(7), reach: Reach::Listed, named: false, .. } => "scope 7".into(),
                    other => format!("{other:?}"),
                })
                .collect::<Vec<_>>()
        };
        assert_eq!(kinds(Origin::Person), ["begin", "asked run the routine Form false", "scope 7"]);
        assert_eq!(kinds(Origin::Schedule), ["begin", "asked run the routine Form true", "scope 7"]);
        assert_eq!(kinds(Origin::Agent), ["begin", "scope 7"]);
    }

    #[test]
    fn secrets_are_long_and_differ() {
        let (a, b) = (secret(40), secret(40));
        assert_eq!(a.len(), 40);
        assert!(a != b && a.chars().all(|c| c.is_ascii_alphanumeric()));
    }

    #[test]
    fn stop_events_become_plain_words() {
        assert_eq!(note(Event::Stopped { by: StopBy::Mouse }), Note::Stopped("Stopped: you moved the mouse."));
        assert_eq!(note(Event::Bar), Note::Bar);
    }
}
