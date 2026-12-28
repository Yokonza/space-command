//! What App and Hands say to each other. One JSON object per line over a private pipe.
//! App asks; Hands answers with the same `id`. Hands may also send events at any time.

use crate::result::{Outcome, StepResult};
use crate::step::{Action, Expect, Kind};
use serde::{Deserialize, Serialize};

/// Longest line either side accepts.
pub const MAX_LINE: usize = 8 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Ask {
    pub id: u64,
    #[serde(flatten)]
    pub cmd: Cmd,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "cmd", rename_all = "snake_case")]
pub enum Cmd {
    /// Must be the first line. `secret` was given to Hands on its standard input at start.
    Hello {
        secret: String,
    },
    Windows,
    /// Numbered visible controls. `None` means the window in front.
    Read {
        window: Option<u64>,
    },
    /// Read-only search of one window by text (any part of a name or value, any case), also out of
    /// sight. `kind`: only this kind; `within`: only inside the container whose name holds this text;
    /// `max`: at most this many (1 to 20, default 10). In Act mode the first match out of sight is
    /// scrolled into view. Answer: `Reply::Found`.
    Find {
        window: Option<u64>,
        text: String,
        #[serde(default)]
        kind: Option<Kind>,
        #[serde(default)]
        within: Option<String>,
        #[serde(default)]
        max: Option<u32>,
    },
    /// A picture. Our own windows are never in it. `png`: a lossless crop, never scaled down.
    Shot {
        of: Area,
        max_side: u32,
        #[serde(default)]
        png: bool,
    },
    Begin {
        task: String,
        name: String,
        max_steps: u32,
    },
    /// `n` is the logical step: a retry keeps its number. `read` is the `Read` that a `Target::Number` comes from.
    Step {
        task: String,
        n: u32,
        read: Option<u64>,
        window: u64,
        target: Target,
        action: Act,
        expect: Option<Expect>,
    },
    /// Looks at the real state of an unknown step again. Never repeats it.
    LookAgain {
        task: String,
    },
    /// Closes the task and returns its outcome and receipt. `planned`: logical steps in the final plan.
    End {
        task: String,
        planned: u32,
    },
    SaveRoutine {
        task: String,
        name: String,
        keep_texts: bool,
    },
    Replay {
        task: String,
        routine: String,
        window: u64,
        texts: Vec<String>,
        /// Begins at this step (from 1, as in `Reply::Halted`), for a run that halted before a restart. A run still
        /// kept in Hands' memory goes on where it halted, whatever this says.
        #[serde(default)]
        from: Option<u32>,
    },
    Routines,
    /// Removes a saved routine. Answer: `Reply::Done`.
    DeleteRoutine {
        name: String,
    },
    /// The person's own order about the PC (r33b): open, close, windows, sites, tabs. Never asks. Answer: `Reply::Pc`.
    Pc(crate::pc::Pc),
    /// The names of programs and browser profiles on this PC, for the brain to know what the person may mean.
    /// Answer: `Reply::Known`.
    Known,
    /// "scroll down", "click 12", "open paint": matched by fixed code, no AI. `None` result: not an instant command.
    Instant {
        text: String,
        /// The task's own window: the command acts only there, never in the window in front (review 16, #1).
        /// `None`: the person's own command, which acts in the window in front.
        #[serde(default)]
        window: Option<u64>,
    },
    /// The person's own words for task `task` (r26a), sent once right after `Begin` by the planner, from the request
    /// only. Hands keeps them in memory with the task's approvals (`rules::rule_asked`), never in a journal. Answer:
    /// `Reply::Done`. Full access counts only for a task that has these words: one from another agent (MCP) never sends
    /// them, so it runs in Standard (SEC-NEW-1).
    Asked {
        task: String,
        words: String,
        /// The person is not at the PC: a job they scheduled. Its words still count as theirs, Full access does not.
        #[serde(default)]
        away: bool,
    },
    /// Show or hide number labels on the window in front.
    Numbers {
        show: bool,
    },
    /// Asks the person about something outside the desktop (an app connection that writes, a job for
    /// an agent). Same approval window, same 60 s. Answer: `Reply::Answer`.
    Confirm {
        title: String,
        detail: String,
    },
    /// "Show me once" (idea 8): records the person's own clicks and typing as controls, never pixels, until
    /// `on: false`, which answers `Reply::Recorded`; with `keep: false` it ends and drops the steps, answering
    /// `Reply::Done` even when nothing was recording. Password boxes are never recorded.
    Record {
        on: bool,
        keep: bool,
    },
    /// What "undo that" would take back now. Answer: `Reply::CanUndo`. The person's only: no agent gets it over MCP.
    CanUndo,
    /// "Delete my history": the undo list goes, from memory and disk. The person's only, as `CanUndo`.
    ForgetUndo,
    /// Whether a recording is on, without ending it. Answer: `Reply::Answer`.
    RecordState,
    /// Saves the last recording as a routine. `fields`: the person's name for each typed text; `keep`: which
    /// texts are saved. A text not kept is asked for at each run, like a private text of `SaveRoutine`.
    SaveRecording {
        name: String,
        fields: Vec<String>,
        keep: Vec<bool>,
    },
    /// Nothing may act until `Resume`. Works even when an app is frozen.
    Stop,
    Resume,
    Settings(HandsSettings),
    /// A screenshot the person asked for (r25b): saved as a PNG in Pictures\Space Command (`name`, else the time) and
    /// put on the clipboard. Our own windows never show; blocked programs are grey. Answer: `Reply::Captured`.
    Capture {
        area: Capture,
        #[serde(default)]
        name: Option<String>,
    },
    /// Opens the window list of task `task` (review 19): `window` is the one the person named or was working in when
    /// the task began; `None` gives an empty list, so the task can use no window until it proves one it opened.
    /// Only this and a window proven new by the task's own launch or open (`Reply::Opened`) are ever on it. From now
    /// on every `Step` and `Replay` of this task, and every command sent `In` it, may use only a window on the list,
    /// still owned by the same process; anything else is refused. `End` closes the list. Answer: `Reply::Done`.
    /// `reach` (r25a) widens the list: see `Reach`.
    Scope {
        task: String,
        window: Option<u64>,
        #[serde(default)]
        reach: Reach,
        /// The person named `window` (review of r26b, 3): only such a window counts as a terminal they asked for.
        #[serde(default)]
        named: bool,
    },
    /// `ask` (a `Read`, `Find`, `Shot`, `Instant` or `Windows`) sent for task `task`: it may use only the task's own
    /// windows (see `Scope`), never the one in front. A `Switch` brings forward only one of them; a `Shot` is of one of
    /// them, or of a region cut from the last picture of one; a `Windows` lists only them.
    In {
        task: String,
        ask: Box<Cmd>,
    },
}

impl Cmd {
    /// The command itself, out of any `In`.
    pub fn inner(&self) -> &Cmd {
        match self {
            Cmd::In { ask, .. } => ask.inner(),
            c => c,
        }
    }
}

/// What a `Capture` takes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Capture {
    /// Every monitor.
    Screen,
    /// One monitor; 0 is the primary one.
    Monitor(u32),
    /// A window by number, else by its title (one window only), else the one in front.
    Window {
        #[serde(default)]
        window: Option<u64>,
        #[serde(default)]
        title: Option<String>,
    },
    /// Screen pixels: left, top, width, height.
    Region { x: i32, y: i32, w: i32, h: i32 },
    /// The one control called `name` in a window (`None`: the one in front).
    Control {
        #[serde(default)]
        window: Option<u64>,
        name: String,
    },
    /// A half or quarter of the primary screen: "left half", "right half", "top half", "bottom half", "top left",
    /// "top right", "bottom left", "bottom right".
    Part(String),
}

/// How far a scoped task may reach (r25a). Blocked programs and password windows stay out in every level.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Reach {
    /// Only its listed windows (today's rule).
    #[default]
    Listed,
    /// Its listed windows, and pictures of the whole screen or any part of it: the person named the screen.
    Screen,
    /// Setting `control.access` "full": any window but blocked programs, and the whole screen.
    Any,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Area {
    Screen {
        monitor: u32,
    },
    Window(u64),
    /// Screen pixels: left, top, right, bottom.
    Region([i32; 4]),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Target {
    /// Number from the last `Read` of this window.
    Number(u32),
    Control {
        kind: Kind,
        name: String,
    },
    /// Pixels inside the picture `shot`. Hands turns them into a screen position and checks
    /// what is really there before acting.
    Point {
        shot: String,
        x: i32,
        y: i32,
    },
    Nothing,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Act {
    /// The checked actions of `step.rs`.
    Do(Action),
    /// Real mouse and keyboard, for apps that show no controls. Same rules and approvals.
    Click {
        button: Button,
        times: u8,
    },
    Hover,
    Drag {
        to: Box<Target>,
    },
    /// Writes the whole text of another control, read by Hands right before, into the step's own target: over what is
    /// there, or at its end with `append`. `window`, `read` and `target` say where it comes from. It needs no `expect`:
    /// Hands proves that both are the same.
    Copy {
        window: u64,
        read: Option<u64>,
        target: Box<Target>,
        append: bool,
    },
    Type(String),
    Wheel {
        clicks: i32,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Button {
    Left,
    Right,
    Middle,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HandsSettings {
    /// Example "ctrl+alt+space". Empty means off.
    pub stop_key: String,
    pub talk_key: String,
    pub bar_key: String,
    pub blocked_programs: Vec<String>,
    /// Moving the mouse or typing pauses Space Command.
    pub takeover: bool,
    /// Setting `control.others_input`: another program that moves the mouse or types (remote control, a macro tool)
    /// does not pause a task.
    #[serde(default)]
    pub others_input: bool,
    /// The undo list is kept in memory only, nothing of it on disk: true when history is Off.
    #[serde(default)]
    pub undo_in_memory: bool,
    /// Only `act` may act. Hands enforces it.
    #[serde(default)]
    pub mode: Mode,
    /// The most a picture may show. Hands enforces it.
    #[serde(default)]
    pub send_screen: SendScreen,
    /// How long the pointer glides to a point.
    #[serde(default = "pointer_ms")]
    pub pointer_ms: u32,
    /// Setting `control.trust`. Hands enforces it.
    #[serde(default)]
    pub trust: crate::rules::Trust,
    /// Settings `privacy.folders`, `privacy.always`, `privacy.never` (`rules::folder_rules`). Hands enforces them.
    #[serde(default)]
    pub folders: Vec<(String, crate::rules::Access)>,
    /// Setting `limits` (audit row 30).
    #[serde(default)]
    pub limits: HandsLimits,
}
fn pointer_ms() -> u32 {
    40
}

/// Settings `limits.hold_s` and `limits.controls` (audit row 30): the longest a key or button is held, and the most
/// controls one read lists.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct HandsLimits {
    pub hold_s: u32,
    pub controls: u32,
}
impl Default for HandsLimits {
    fn default() -> Self {
        Self { hold_s: 60, controls: 10_000 }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Mode {
    #[default]
    Ask,
    Guide,
    Act,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SendScreen {
    #[default]
    Never,
    Window,
    Screen,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Tell {
    Reply { id: u64, ok: Reply },
    Failed { id: u64, why: String },
    Event(Event),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Reply {
    Done,
    Windows(Vec<Win>),
    /// `read` names this reading. A `Target::Number` from an older reading is refused.
    Controls {
        read: u64,
        window: u64,
        title: String,
        program: String,
        controls: Vec<Item>,
    },
    /// `image` in base64, of type `mime`. `source` is the exact screen rectangle (left, top, right, bottom).
    /// Picture pixel centre to screen, each axis on its own: `left + (x + 0.5) * (right - left) / width`.
    Shot {
        shot: String,
        window: Option<u64>,
        image: String,
        mime: String,
        width: u32,
        height: u32,
        source: [i32; 4],
        taken_ms: u64,
    },
    /// `read` is a fresh `Read` of the window, taken after any scroll: a match with `n` > 0 is in it.
    /// `more`: there were more matches than listed.
    Found {
        read: u64,
        window: u64,
        matches: Vec<Found>,
        more: bool,
    },
    Step(StepResult),
    /// `true`: the step did happen. `false`: still not known. Either way it is never repeated.
    Settled(bool),
    /// The whole routine ran. `last`: the number of its last logical step.
    Replayed {
        last: u32,
    },
    /// A routine stopped before its step `step` (from 1) was proven. The task stays open: the same `Replay`
    /// on it goes on from that step after looking again, never redoing a finished one. `End` gives the receipt.
    Halted {
        step: u32,
        why: StepResult,
    },
    Answer(bool),
    Ended {
        outcome: Outcome,
        receipt: String,
    },
    Routines(Vec<String>),
    Pc(crate::pc::PcDone),
    /// Programs by name, and browser profiles as "Chrome: Work".
    Known {
        programs: Vec<String>,
        profiles: Vec<String>,
    },
    Instant(Option<String>),
    /// The answer to `CanUndo`. `what`: as the person reads it ("renamed a.txt to b.txt"); None: nothing comes back now.
    /// `at`: when it was done, in seconds since 1970, to tell a newer one apart.
    CanUndo {
        what: Option<String>,
        at: u64,
    },
    /// A `Capture` was saved at `path` and put on the clipboard; its size in pixels.
    Captured {
        path: String,
        width: u32,
        height: u32,
    },
    /// The answer to a `Step` or `Instant` that opened or switched to a window Hands proved (review 18, #1): `reply`
    /// is its usual `Step` or `Instant` answer, `window` that exact window. Only a launch whose window was not there
    /// before (or whose process started after it), a link in a new window or our own Edge, or a checked switch gives
    /// one. A task follows only this window, never the one in front; without it the task stays where it was.
    Opened {
        window: NewWindow,
        reply: Box<Reply>,
    },
    /// The answer to a `RunCommand` step (r26b): `reply` is its `Step` answer; `code` the exit code (None: stopped
    /// before it ended), `output` what it printed (at most 20,000 characters), `saved` the file with all of it when
    /// it was longer.
    Ran {
        code: Option<i32>,
        output: String,
        saved: Option<String>,
        reply: Box<Reply>,
    },
    /// A recording: one plain line per step, each typed text in order (the fields), what was not recorded and
    /// why, and the window it was shown in (program, title).
    Recorded {
        steps: Vec<String>,
        fields: Vec<String>,
        left_out: Vec<String>,
        window: Option<(String, String)>,
    },
}

/// A window Hands proved a step opened or switched to: its number, its process and when that process started
/// (Windows file time), so a reused number is told apart.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct NewWindow {
    pub window: u64,
    pub process: u32,
    pub created: u64,
}

impl Reply {
    /// The usual answer inside an `Opened`, and the window it proved.
    pub fn opened(self) -> (Reply, Option<NewWindow>) {
        match self {
            Reply::Opened { window, reply } => (*reply, Some(window)),
            r => (r, None),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Win {
    pub window: u64,
    pub title: String,
    pub program: String,
    pub front: bool,
    pub administrator: bool,
    pub area: [i32; 4],
    /// True only for a window of a program Hands itself started (our own Edge for web pages). Older senders omit it.
    #[serde(default)]
    pub ours: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Item {
    pub n: u32,
    pub kind: Kind,
    pub name: String,
    /// Never filled in for password fields.
    pub value: Option<String>,
    pub area: [i32; 4],
    pub enabled: bool,
    pub on: Option<bool>,
    /// Only the person may type here.
    #[serde(default)]
    pub password: bool,
}

/// One search match. `n` 0: not in the reading (out of sight); act on it by kind and name instead.
/// `cells`: the texts of its row (a table row, or the controls beside it), at most 12 of 200 characters.
/// `shown`: on screen now.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Found {
    #[serde(flatten)]
    pub item: Item,
    pub cells: Vec<String>,
    pub shown: bool,
}

/// What the person sees a step do (`Event::Activity`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Doing {
    Typing,
    Clicking,
    Scrolling,
    Opening,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Event {
    /// A later word about a PC order: the program started did not show a window (r33b).
    Pc(crate::pc::PcDone),
    /// The stop key, or the person took the mouse or keyboard.
    Stopped {
        by: StopBy,
    },
    Resumed,
    /// The PC was locked or unlocked: nobody may be heard or shown anything private while it is locked (SEC-008).
    Locked {
        on: bool,
    },
    /// The approval window is open or closed. Hands draws it itself.
    Asking {
        title: String,
    },
    Answered {
        yes: bool,
    },
    TalkDown,
    TalkUp,
    /// The person pressed Escape twice within a second.
    EscTwice,
    Bar,
    /// A shortcut is already used by another program.
    KeyTaken {
        key: String,
    },
    /// For the overlay: where it is about to act, in screen pixels.
    Pointing {
        area: [i32; 4],
        label: String,
        /// The whole window it acts in, so the overlay can draw a line round it. Older senders omit it.
        #[serde(default)]
        window: Option<[i32; 4]>,
    },
    /// What a step does right now, sent just before it. `at`: the point on the screen in pixels, when one is known.
    Activity {
        kind: Doing,
        #[serde(default)]
        at: Option<[i32; 2]>,
    },
    /// Number labels on the controls of the window in front, in screen pixels `[left, top, right, bottom]`.
    /// Empty: take them away.
    Numbers {
        marks: Vec<(u32, [i32; 4])>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StopBy {
    Key,
    Mouse,
    Keyboard,
    App,
    /// An administrator window came to the front.
    Administrator,
    /// The screen locked, the PC went to sleep, or the screens changed.
    System,
}
