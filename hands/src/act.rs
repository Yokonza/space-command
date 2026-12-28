//! Does one step and proves it (plan, "The life of one step").
//!
//! find → rules and approval → write to disk → find again → act → check the real result.

use crate::command::Ran;
use crate::input::{self, Cut, Restore};
use crate::reader::{Control, PageId, Patience, Place, ReadError, Reader, Ui, Where, root_at, window_title};
use crate::watch::Watch;

mod control;
mod files;
pub(crate) use files::recycle as recycle_path;
mod front;
mod open;
mod tries;
mod typing;

use control::*;
use front::*;
pub(crate) use front::{bring_front, focus_of, keys_reach};
/// For screen tests: a window of theirs in front, as if it came by itself.
pub fn front_for_tests(window: u64) -> bool {
    bring_front(window)
}
use open::*;
use sc_core::approval::{Approvals, Gate, Question};
use sc_core::journal::Journal;
use sc_core::protocol::{Button, Doing};
use sc_core::result::{Outcome, Proof, SENT_ONLY, StepResult};
use sc_core::rules::{Asked, Rule, gives, needs, only_seen, rule};
use sc_core::session::{Control as Stop, Ticket};
use sc_core::step::{Action, Expect, Kind, Seen, Step, WindowAction};
use std::collections::{HashMap, HashSet};
use std::io;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering::SeqCst};
use std::sync::{Arc, Mutex};
use std::thread::sleep;
use std::time::{Duration, Instant};
pub use tries::{LOOKS, Tries};
use typing::*;
pub(crate) use typing::{may_be_cut, same_text, still_ours, text_of, text_or_name};
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{BSTR, HSTRING, Interface};

const READ_LIMIT: Duration = Duration::from_secs(2);
const OTHER_PAGE: &str = "another tab or page came in front just before acting";
/// The planner knows this one by its words: it brings the window back, checks it again and tries once more.
pub(crate) const OTHER_FRONT: &str = "another window is in front, so nothing was sent";
/// Nothing on the page names whose chat it is, so this stays refused until something does.
const LATE_NAME: &str = "the chat's name showed only after the text, so nothing was sent";
/// The same with no heading over the messages: another chat may show, or the right one was open already.
const NOT_KNOWN: &str = "I cannot tell whose chat is open, so nothing was written";
/// The chat ordered did not come (yet): a later order looks again. The planner knows this one by its words too.
const NOT_OPEN: &str = "that chat did not open: the one before it still shows, so nothing was written";
const OTHER_TITLE: &str = "the window's title changed just before acting";
const OTHER_TEXTS: &str = "the window's texts changed after you said yes, so I did nothing. I will ask again";
/// How long the page a step opened may still change its title and address.
const SETTLES: Duration = Duration::from_millis(1500);
/// When the last step's Windows call or input went out: splits acting from proving in `Task::parts`.
pub(crate) static SENT: std::sync::Mutex<Option<Instant>> = std::sync::Mutex::new(None);
/// How long a step waits for an app that is only busy (a build, a game, an update) before it says it does not answer.
const BUSY: Duration = Duration::from_secs(30);

/// "Waiting for Notepad", on the app's window, while it does not answer.
fn tell_waiting(pointing: &Option<Pointing>, window: u64, still: bool) {
    if let Some(tell) = pointing {
        let area = crate::shot::area_rect(&sc_core::protocol::Area::Window(window)).unwrap_or_default();
        tell(area, window, &waiting_for(window, still));
    }
}

pub(crate) fn waiting_for(window: u64, still: bool) -> String {
    let title = window_title(window);
    let app = title.rsplit(" - ").next().filter(|a| !a.trim().is_empty()).unwrap_or("the app").trim().to_string();
    if still { format!("Still waiting for {app}. Stop ends it") } else { format!("Waiting for {app}") }
}

/// Shared with the worker. Either the worker starts, or we cancel: never both. So a frozen app
/// that wakes up later can never act after we gave up.
#[derive(Default)]
struct Once(AtomicU8);
impl Once {
    fn claim(&self, by: u8) -> bool {
        self.0.compare_exchange(0, by, SeqCst, SeqCst).is_ok()
    }
    /// The last check before the action is sent.
    fn start(&self, allowed: bool) -> Result<(), StepResult> {
        if !allowed {
            return Err(StepResult::Stopped);
        }
        self.claim(1).then_some(()).ok_or(StepResult::DidNotHappen("it took too long and was cancelled".into()))
    }
    /// The action was let go: its way belongs in the journal.
    fn started(&self) -> bool {
        self.0.load(SeqCst) == 1
    }
    /// True means: certainly not sent, and it never will be.
    fn cancel(&self) -> bool {
        self.claim(2)
    }
}

/// Asks the person. Returns true only for a clear yes.
pub type Ask<'a> = &'a mut dyn FnMut(&Question) -> bool;

/// One proven step, which can become part of a routine.
#[derive(Debug, Clone)]
pub struct Did {
    pub place: Where,
    pub seen: Seen,
    pub step: Step,
}

/// What the step before opened in the window, by name ("N1E6"). Two chats can have a box of one name, so a text for the
/// one is not written once the page's headings changed to another's.
#[derive(Debug, Clone)]
struct Opened {
    name: String,
    kind: Kind,
    /// The text goes into a chat's box. Any other box and its Send lose nothing when a heading changes.
    chat: bool,
    /// What the page called itself before the press: its headings and the parts of its title. None: not known.
    before: Option<Vec<String>>,
    /// What stood there before, when the step was one that opens a chat.
    old: Option<Arc<Old>>,
    /// The chat this task wrote in last, when the same row had opened it.
    known: Option<Arc<Old>>,
    /// The person's order.
    asked: String,
    /// The chat the text goes into, as it was right before.
    shows: Arc<Mutex<Option<Old>>>,
    /// The page's headings when the text was ordered, then right before it was written. Filled by the reads those make.
    heads: Arc<Mutex<Option<Vec<String>>>>,
    /// A heading in the chat's own part of the window named it right before the text was written.
    stood: Arc<AtomicBool>,
    /// The title or a heading must name it: a second try, and every one after a refused Enter or Send.
    must: bool,
    /// `person_input` when the text was ordered.
    person: u64,
}
/// A page at one moment, right before a step that may open a chat or before a text: its headings, and the names of all
/// that stood in lists.
#[derive(Debug)]
struct Old {
    heads: Vec<String>,
    listed: HashSet<String>,
}
impl Old {
    /// The same chat shows now: the headings are the same, and so are most messages (new ones may have come).
    fn shows(&self, heads: &[String], part: &[(String, bool)]) -> bool {
        let rows = part.iter().filter(|(n, listed)| *listed && !n.is_empty());
        let (all, same) = rows.fold((0, 0), |(a, s), (n, _)| (a + 1, s + self.listed.contains(n) as usize));
        self.heads == heads && same > 0 && same * 2 >= all
    }
}
/// A row or a search for a person: what may bring another chat. No button ("Reply", "Emoji") and no Enter in a chat.
fn opens(place: &Where, action: &Action) -> bool {
    match (action, place) {
        (Action::Press | Action::Select, Where::Control(p)) => matches!(p.kind, Kind::Link | Kind::ListItem | Kind::TreeItem),
        (Action::Keys(_), Where::Control(p)) => text_box(p.kind) && !chat_box(&p.name),
        _ => false,
    }
}
impl Opened {
    /// The page names what was opened. `rows`: the page's other controls of that kind, asked for only when a name is
    /// followed by plain words: "N1E6" fits the row "N1E6 fans" less well than the row "N1E6, Online".
    fn shown(&self, title: &str, heads: &[String], rows: impl FnOnce() -> Vec<String>) -> bool {
        let parts = || title_parts(title).chain(heads.iter().map(String::as_str));
        // A heading that stood there before ("Messages", "Online") names no chat, unless it is the whole name.
        let new = |p: &str| self.before.as_ref().is_some_and(|b| !b.iter().any(|b| plain(b) == plain(p)));
        let fit = |p: &str| name_fits(p, &self.name).filter(|f| *f == 0 || new(p));
        match parts().filter_map(|p| Some((fit(p)?, p))).min_by_key(|(f, _)| *f) {
            None => false,
            Some((0 | 1, _)) => true,
            Some((f, p)) => !rows().iter().any(|r| name_fits(p, r).is_some_and(|x| x < f)),
        }
    }

    /// The chat from before still shows, and nothing tells that it is the one ordered. `part`: the names in the box's
    /// part of the window, and whether in a list. Not when what was pressed stands there itself (a link in a message), nor
    /// in the chat this task wrote in for the same row.
    // shortcut: an old chat without one message in sight is not known, nor one in a box whose part of the window is not.
    fn still_old(&self, heads: &[String], part: &[(String, bool)]) -> bool {
        self.old.as_ref().is_some_and(|o| o.shows(heads, part))
            && !self.known.as_ref().is_some_and(|o| o.shows(heads, part))
            && !part.iter().any(|(n, _)| *n == self.name)
    }

    /// The chat was open already when its row was pressed: one of these names stood there before, the row starts with
    /// it ("Mia" and "Mia Active now", not the "Online" of "Jump, Online"), and the order means it, or where that is not
    /// clear no other row fits it as well.
    // shortcut: an order that does not say the rest of the name ("message my sister") cannot tell "Mia" from a "Mia
    // Lopez" whose row alone is in sight.
    fn hers(&self, names: &[String], rows: &[String]) -> bool {
        names.iter().any(|n| {
            name_fits(n, &self.name).is_some_and(|f| {
                let other = |r: &String| plain(r) != plain(&self.name) && name_fits(n, r).is_some_and(|x| x <= f);
                // A name typed into a search has no other words in it.
                (f == 0 || self.kind != Kind::Other)
                    && plain(&self.name).starts_with(&plain(n))
                    && self.meant(n).unwrap_or_else(|| !rows.iter().any(other))
            })
        })
    }

    /// Whether the order means just this name, which the row starts with: yes for "message mia hi", no for "message mia
    /// lopez hi" and the row "Mia Lopez Active now". None: it does not say the name, or it goes on as the row does in
    /// small letters, which may be the name ("N1E6 fans") or the row's last message ("Mia hey 6d").
    fn meant(&self, name: &str) -> Option<bool> {
        let words =
            |s: &str| s.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(String::from).collect::<Vec<_>>();
        let (row, asked, n) = (words(&self.name), words(&self.asked.to_lowercase()), words(name).len());
        let says = |k: usize| {
            let start = row.get(..k).map(|r| words(&r.join(" ").to_lowercase()));
            start.is_some_and(|s| !s.is_empty() && asked.windows(k).any(|w| *w == s[..]))
        };
        match (says(n), says(n + 1)) {
            (false, _) => None,
            (true, false) => Some(true),
            (true, true) if row[n].starts_with(char::is_lowercase) => None,
            (true, true) => Some(false),
        }
    }

    /// `shown`, where the title alone is not enough once a heading over the chat named it before the text: a title can
    /// also name who wrote last. `named`: such a heading names it now.
    fn still_shown(&self, named: bool, title: &str, heads: &[String], rows: impl FnOnce() -> Vec<String>) -> bool {
        self.shown(title, heads, rows) && (named || !self.stood.load(SeqCst))
    }
}
/// "Message @N1E6", "Type a message", "Nachricht schreiben", and Messenger's "Aa".
// shortcut: the word in the languages of our own window; a chat box named in another way is written without this check.
fn chat_box(name: &str) -> bool {
    const WORDS: [&str; 24] = [
        "message",
        "nachricht",
        "mensaje",
        "mensagem",
        "messaggio",
        "сообщени",
        "повідомлен",
        "wiadomo",
        "mesaj",
        "メッセージ",
        "消息",
        "訊息",
        "메시지",
        "رسالة",
        "संदेश",
        "मैसेज",
        "মেসেজ",
        "বার্তা",
        "tin nhắn",
        "pesan",
        "ข้อความ",
        "پیغام",
        "讯息",
        "信息",
    ];
    let name = name.trim().to_lowercase();
    name == "aa" || WORDS.iter().any(|w| name.contains(w))
}
fn title_parts(title: &str) -> impl Iterator<Item = &str> {
    title.split(['|', '\u{2022}', '\u{b7}', '\u{2013}', '\u{2014}', '(', ')']).flat_map(|p| p.split(" - "))
}
fn plain(s: &str) -> String {
    s.trim().trim_start_matches(['@', '#']).trim().to_lowercase()
}
/// How well what a page calls itself fits the row that was pressed. 0: the same. 1: the row has it first or last, parted
/// by a mark ("N1E6 (direct message)", "2 unread messages, N1E6"). 2: first, with more words ("Rina Active now hello").
fn name_fits(part: &str, row: &str) -> Option<u8> {
    let (part, row) = (plain(part), plain(row));
    if part == row {
        return (!part.is_empty()).then_some(0);
    }
    if part.chars().count() < 2 {
        return None;
    }
    let mark = |c: char| !c.is_alphanumeric() && !c.is_whitespace();
    let joins = |c: char| c.is_alphanumeric() || ['-', '_', '.', '\'', '\u{2019}'].contains(&c);
    if let Some(rest) = row.strip_prefix(&part).filter(|r| !r.starts_with(joins)) {
        return Some(if rest.trim_start().starts_with(mark) { 1 } else { 2 });
    }
    row.strip_suffix(&part).is_some_and(|r| !r.ends_with(joins) && r.trim_end().ends_with(mark)).then_some(1)
}

/// What a launch was meant to open: its program when known, else its name in Start; and, taken just before the
/// launch, the windows open then and the time (review 16, #2).
#[derive(Debug, Clone, Default)]
struct Meant {
    program: Option<String>,
    name: String,
    before: Vec<u64>,
    since: u64,
}
impl Meant {
    /// Is `w` a window of it that the launch made: not open before, or of a process started since?
    fn is(&self, w: u64) -> bool {
        let pid = crate::reader::window_process(w);
        let fresh = !self.before.contains(&w) || started(pid).is_some_and(|t| t >= self.since);
        fresh
            && match &self.program {
                Some(p) => crate::reader::program_of(pid).0 == *p,
                None => window_title(w).to_lowercase().contains(&self.name.to_lowercase()),
            }
    }
    /// Is a visible window of it open now?
    fn open(&self) -> bool {
        top_windows().into_iter().any(|w| unsafe { IsWindowVisible(HWND(w as *mut _)) }.as_bool() && self.is(w))
    }
}

/// A step that was sent but is proven less than its rule needs (review 2): its journal line,
/// logical number, what proof it needs, what a launch was meant to open, its replay run and
/// position, and where it belongs among the proven steps.
#[derive(Clone)]
struct Pending {
    n: u32,
    logical: u32,
    did: Did,
    need: Proof,
    app: Option<Meant>,
    tag: Option<(u64, usize)>,
    at: usize,
    /// What its window looked like before it, for a step whose effect can only be seen.
    look: Option<Look>,
}

/// Tells the overlay where Hands is about to act: screen area and a short label.
/// Where a step is about to act, the window it acts in, and a label.
pub type Pointing = Box<dyn Fn([i32; 4], u64, &str) + Send>;
/// Gets what a step does next and the point on the screen where (`Event::Activity`).
pub type Activity = Box<dyn Fn(Doing, Option<[i32; 2]>) + Send>;
/// Gets the window's title, returns true only for a clear yes.
pub type AskFront = Box<dyn FnMut(&str) -> bool + Send>;

pub(crate) struct Guards<'a> {
    pub stop: &'a Stop,
    /// The task's stop number, for the server's tests.
    #[cfg(test)]
    pub generation: u64,
    pub approvals: &'a mut Approvals,
    pub journal: &'a mut Journal,
}

pub struct Task {
    reader: Reader,
    stop: Arc<Stop>,
    /// The stop number when the task began. Any later stop ends the task (review 8).
    generation: u64,
    pub approvals: Approvals,
    journal: Journal,
    limits: Tries,
    /// How long to wait for the expected result.
    pub wait: Duration,
    did: Vec<Did>,
    unknown: Option<Pending>,
    /// Sent, but proven less than its rule needs. Serious steps wait until it is looked at again.
    unproven: Option<Pending>,
    presses: Presses,
    /// What was copied from where to where (`Act::Copy`), without the texts.
    copies: Vec<String>,
    /// What the window looked like before the step now running, when its effect must be seen.
    look: Option<Look>,
    /// The last told result of each logical step, so a step delivered twice never runs twice.
    tries: HashMap<u32, (Where, Step, StepResult)>,
    /// Replay run and position of the step being done, set by `Replay`.
    pub(crate) tag: Option<(u64, usize)>,
    /// The window the last launch or link step proved it opened (review 18, #1). Taken by the server.
    pub(crate) opened: Option<u64>,
    /// The task's own windows (review 19): a browser's new title proves a link only in one of these.
    pub(crate) allowed: Vec<u64>,
    /// The last try: logical step, where, what, and whether it was good. A retry keeps its number.
    last: Option<(u32, Where, Step, bool)>,
    current: u32,
    /// How long the pointer takes to glide to a point (Careful, Normal, Fast).
    pub move_time: Duration,
    /// The person's Never touch list (`rules::never_touch`).
    pub blocked: Vec<String>,
    /// The person's own words came while they were at the PC, so Full access counts (SEC-NEW-1).
    pub person_here: bool,
    /// The person set what it may see to Nothing: no step may act on a control found by reading.
    pub blind: bool,
    /// r37a: its proven steps that change a control go on the undo stack (a quick command keeps its own).
    pub keeps_undo: bool,
    pub pointing: Option<Pointing>,
    pub activity: Option<Activity>,
    /// The last step's parts: find, check (rules, approval, journal), act, prove.
    pub parts: [Duration; 4],
    /// Asks the person before a step takes the front from their own window (review 9, section 6, item 3).
    /// None: never asks (tests and callers with the target already in front).
    pub ask_front: Option<AskFront>,
    /// Their answer, once per task and only for the window it was given for.
    front_ok: Option<(u64, bool)>,
    /// What the step before opened, while a text is written right after it.
    chat: Option<Opened>,
    /// What the page called itself before the last press. None: not known.
    called: Option<Vec<String>>,
    /// The page before the last press or keys, when those may have opened a chat.
    old: Option<Arc<Old>>,
    /// The row that opened the chat of the last text, and that chat then. Gone once another row is pressed.
    known: Option<(String, Arc<Old>)>,
    /// The chat the last text went into, with the page's headings then: Enter or Send right after it is for that one.
    wrote: Option<Opened>,
    /// The person's place taken by a yes'd window step: (place, their input count then, window, used by a later step).
    back: Option<(Had, u64, u64, bool)>,
    /// The person's own window: in front at task start or after their last real input (count, window).
    person: (u64, u64),
}

/// What a person sees a step do. None: nothing to see (a file step, a command, a window made small).
fn doing(action: &Action) -> Option<Doing> {
    Some(match action {
        Action::Press
        | Action::Select
        | Action::SetSwitch(_)
        | Action::Click { .. }
        | Action::Drag { .. }
        | Action::HoldButton { .. } => Doing::Clicking,
        Action::SetText(_)
        | Action::Append(_)
        | Action::Type(_)
        | Action::Keys(_)
        | Action::HoldKeys { .. }
        | Action::Rename { .. } => Doing::Typing,
        Action::Scroll { .. } | Action::Wheel { .. } => Doing::Scrolling,
        Action::OpenApp { .. } | Action::OpenLink { .. } => Doing::Opening,
        Action::Hover { .. } | Action::Window(_) | Action::File(_) | Action::RunCommand { .. } => return None,
    })
}

fn inside(p: [i32; 2], a: [i32; 4]) -> bool {
    (a[0]..a[2]).contains(&p[0]) && (a[1]..a[3]).contains(&p[1])
}

/// The text cursor of the window in front, when its program has one of Windows' own.
fn caret() -> Option<[i32; 2]> {
    let mut g = GUITHREADINFO { cbSize: size_of::<GUITHREADINFO>() as u32, ..Default::default() };
    unsafe { GetGUIThreadInfo(GetWindowThreadProcessId(GetForegroundWindow(), None), &mut g) }.ok()?;
    let mut p = windows::Win32::Foundation::POINT { x: g.rcCaret.left, y: (g.rcCaret.top + g.rcCaret.bottom) / 2 };
    let known =
        !g.hwndCaret.is_invalid() && unsafe { windows::Win32::Graphics::Gdi::ClientToScreen(g.hwndCaret, &mut p) }.as_bool();
    known.then_some([p.x, p.y])
}

fn text_box(kind: Kind) -> bool {
    matches!(kind, Kind::Edit | Kind::Document | Kind::ComboBox)
}

/// Rules and approval look at `place`. Input must land exactly there, whoever built the step.
fn same_place(place: &Where, action: &Action) -> bool {
    match action {
        Action::Click { at, .. } | Action::Hover { at } | Action::Wheel { at, .. } | Action::HoldButton { at, .. } => {
            *place == Where::Point(*at)
        }
        Action::Drag { from, .. } => *place == Where::Point(*from),
        Action::Type(_) | Action::Keys(_) | Action::HoldKeys { .. } => *place == Where::Focus,
        _ => *place != Where::Focus,
    }
}

enum Sent {
    /// Decided without looking for proof: nothing was sent, or it was cut part way.
    Not(StepResult),
    Yes(Option<Proof>),
}

/// What the window showed around a serious step, and which window was in front.
type Context = (Vec<(&'static str, String)>, u64);

impl Task {
    pub fn new(stop: Arc<Stop>, journal: Journal, max_steps: u32) -> Self {
        Self {
            reader: Reader::new(),
            generation: stop.generation(),
            stop,
            approvals: Approvals::default(),
            journal,
            limits: Tries::new(max_steps),
            wait: Duration::from_secs(3),
            did: vec![],
            unknown: None,
            unproven: None,
            presses: Presses::default(),
            copies: vec![],
            look: None,
            tries: HashMap::new(),
            tag: None,
            opened: None,
            allowed: vec![],
            last: None,
            current: 0,
            move_time: Duration::from_millis(40),
            blocked: vec![],
            person_here: false,
            blind: false,
            keeps_undo: true,
            pointing: None,
            activity: None,
            parts: Default::default(),
            ask_front: None,
            front_ok: None,
            chat: None,
            wrote: None,
            called: None,
            old: None,
            known: None,
            back: None,
            person: (crate::hooks::person_input(), front_and_pointer().0),
        }
    }
    pub fn outcome(&self) -> Outcome {
        self.journal.outcome()
    }
    pub fn receipt(&self) -> String {
        let copies: String = self.copies.iter().map(|c| format!("{c}\n")).collect();
        crate::journal_undo::receipt(self.journal.receipt() + &copies, &self.did)
    }
    /// For steps on pages we opened (page.rs): the same stop, approvals, journal and step number.
    pub(crate) fn guards(&mut self) -> Guards<'_> {
        Guards {
            stop: &self.stop,
            #[cfg(test)]
            generation: self.generation,
            approvals: &mut self.approvals,
            journal: &mut self.journal,
        }
    }
    fn person_front(&mut self) -> u64 {
        let n = crate::hooks::person_input();
        if n != self.person.0 {
            self.person = (n, front_and_pointer().0);
        }
        self.person.1
    }
    /// The task now counts from stop number `generation`, the one its request was accepted under, never a newer one
    /// (review 9c, #5; review 12, #1). Work queued before
    /// the stop is still thrown away by the server, and steps already proven are never done again.
    pub(crate) fn renew(&mut self, generation: u64) {
        self.generation = generation;
    }
    /// The highest logical step number used so far.
    pub fn last_number(&self) -> u32 {
        self.last.as_ref().map_or(0, |(n, ..)| *n)
    }
    /// Sets the final plan's number of logical steps.
    pub fn plan(&mut self, planned: usize) -> io::Result<()> {
        self.journal.set_planned(planned)
    }
    /// Everything in the window, or nothing when it cannot all be read.
    pub(crate) fn controls(&mut self, window: u64) -> Option<Vec<Control>> {
        self.reader.read_counted(window, READ_LIMIT).ok().filter(|(all, n)| all.len() == *n).map(|(all, _)| all)
    }

    /// The steps that were proven, in order. Steps skipped because the result was already there are not in it.
    pub fn did(&self) -> &[Did] {
        &self.did
    }

    /// An error means the journal could not be written. Nothing more may be done then.
    /// Each call is a new logical step, unless it repeats a step that did not work.
    pub fn step(&mut self, window: u64, place: &Place, step: &Step, ask: Ask) -> io::Result<StepResult> {
        self.step_if(None, window, &Where::Control(place.clone()), step, ask, &|_| true)
    }
    /// Like `step`, for a control, a screen point, the focus or the whole window.
    /// The task ended (Cmd::End): if a yes'd window step took the front from the person and later steps worked in that
    /// window, their window, focus and pointer come back, unless they used mouse or keys since (f31). A Switch or Try
    /// it the person asked for is the whole task, with no later step in it, so it stays (review 10, #3).
    pub fn task_ended(&mut self) {
        if let Some((had, input, _, true)) = self.back.take()
            && crate::hooks::person_input() == input
        {
            had.give_back();
        }
    }

    /// A step that is not a window step worked in `window`, in this task or another of the same request: a yes'd
    /// window step there was used, so its place is given back at this task's end.
    pub fn worked_in(&mut self, window: u64) {
        if let Some(b) = self.back.as_mut().filter(|b| b.2 == window) {
            b.3 = true;
        }
    }

    pub fn act(&mut self, window: u64, at: &Where, step: &Step, ask: Ask) -> io::Result<StepResult> {
        self.step_if(None, window, at, step, ask, &|_| true)
    }
    /// Like `act`, for logical step `n` of the plan.
    pub fn act_n(&mut self, n: u32, window: u64, at: &Where, step: &Step, ask: Ask) -> io::Result<StepResult> {
        self.step_if(Some(n), window, at, step, ask, &|_| true)
    }
    /// The replay run and position of a step still waiting for proof that blocks a replay:
    /// `Some(None)` when it is not from a replay.
    pub(crate) fn waiting(&self) -> Option<Option<(u64, usize)>> {
        match (&self.unknown, &self.unproven) {
            (Some(p), _) => Some(p.tag),
            (None, Some(p)) if p.tag.is_some() => Some(p.tag),
            _ => None,
        }
    }

    /// A step delivered again: the same action gets its earlier answer, another action is
    /// refused. After a failure the number is free for a new try (review 2).
    fn remembered(&self, n: u32, place: &Where, step: &Step) -> Option<StepResult> {
        let (p, s, r) = self.tries.get(&n)?;
        if matches!(r, StepResult::DidNotHappen(_) | StepResult::Refused(_) | StepResult::Expired | StepResult::Stopped) {
            return None;
        }
        Some(match p == place && s == step {
            true => r.clone(),
            false => StepResult::Refused(format!("step {n} was already done with another action")),
        })
    }
    fn pending(&self, n: u32, did: Did, need: Proof, app: Option<Meant>) -> Pending {
        Pending { n, logical: self.current, did, need, app, tag: self.tag, at: self.did.len(), look: self.look.clone() }
    }

    fn logical(&self, n: Option<u32>, place: &Where, step: &Step) -> u32 {
        n.unwrap_or_else(|| match &self.last {
            Some((l, p, s, false)) if p == place && s == step => *l,
            Some((l, ..)) => l + 1,
            None => 1,
        })
    }

    /// Refuses everything once the person pressed stop after this task began.
    fn ended(&self) -> Option<StepResult> {
        (self.stop.generation() != self.generation)
            .then(|| StepResult::Refused("you pressed stop, so this task has ended. Start a new one".into()))
    }

    /// Like `step`, but does nothing unless the control found is the one that was meant.
    pub(crate) fn step_if(
        &mut self,
        n: Option<u32>,
        window: u64,
        place: &Where,
        step: &Step,
        ask: Ask,
        meant: &dyn Fn(&Seen) -> bool,
    ) -> io::Result<StepResult> {
        // A replay's key names the control it was shown on, and "Enter in the message box" its box: it gets the focus
        // first (`act_and_prove`).
        let aimed =
            matches!((place, &step.action), (Where::Control(p), Action::Keys(_)) if self.tag.is_some() || text_box(p.kind));
        if !aimed && !same_place(place, &step.action) {
            return Ok(StepResult::Refused("this step names one place but acts on another".into()));
        }
        self.counted(n, place, step, |t, ticket| {
            let in_box = t.just_written(window, place, step);
            let place = in_box.as_ref().unwrap_or(place);
            let (person, last) = (crate::hooks::person_input(), SENT.lock().map_or(None, |s| *s));
            let soon = || last.is_some_and(|l| l.elapsed() < SETTLES);
            let writes = matches!(step.action, Action::SetText(_) | Action::Append(_));
            let wrote = t.wrote.take().filter(|_| t.did.last().is_some_and(|d| d.seen.window == window));
            t.chat = match writes {
                // Whether its chat came is asked however long ago the row was pressed: an AI thinks in between.
                true => t
                    .opened_before(window, matches!(place, Where::Control(p) if chat_box(&p.name)))
                    .filter(|o| soon() || o.chat && o.old.is_some()),
                false => wrote,
            };
            let r = t.one(window, place, step, &mut *ask, meant, ticket);
            let mut opened = t.chat.take();
            let r = r?;
            // A chat opened by the step before names its window a moment later, and nothing was sent: the box is found
            // and checked once more, and now the page must name that chat. Never once the person did something.
            let ours = writes && soon() && person == crate::hooks::person_input();
            let r = match (&r, &opened) {
                (StepResult::DidNotHappen(why), Some(o)) if ours && [OTHER_PAGE, OTHER_TITLE].contains(&why.as_str()) => {
                    t.chat = Some(Opened { must: true, ..o.clone() });
                    let r = t.one(window, place, step, ask, meant, ticket);
                    opened = t.chat.take();
                    r?
                }
                // The same for its Enter or Send. All four are said before any key or click goes out.
                (StepResult::DidNotHappen(why), Some(o))
                    if !writes && o.chat && [OTHER_PAGE, OTHER_TITLE, OTHER_TEXTS, LATE_NAME].contains(&why.as_str()) =>
                {
                    let o = Opened { must: true, ..o.clone() };
                    let r = match t.still_for(window, &o) {
                        true => {
                            t.chat = Some(o.clone());
                            let r = t.one(window, place, step, ask, meant, ticket);
                            t.chat = None;
                            r?
                        }
                        false => r,
                    };
                    opened = Some(o);
                    r
                }
                _ => r,
            };
            if let (StepResult::Seen(_), true, Some(o)) = (&r, writes, &opened)
                && let Some(shows) = o.shows.lock().ok().and_then(|mut s| s.take())
            {
                t.known = Some((o.name.clone(), Arc::new(shows)));
            }
            t.wrote = match (&r, opened) {
                (StepResult::Seen(_), Some(o)) if writes && o.chat => Some(Opened { must: false, person, ..o }),
                // Nothing was sent: the text still waits for that chat.
                (StepResult::DidNotHappen(_) | StepResult::Refused(_), o) if !writes => o,
                _ => None,
            };
            Ok(r)
        })
    }

    /// The row, link or button the step before pressed in this window, or the name it searched for with Enter.
    fn opened_before(&mut self, window: u64, chat: bool) -> Option<Opened> {
        let mut before = self.did.iter().rev().take_while(|d| d.seen.window == window);
        let last = before.next()?;
        let old = self.old.clone().filter(|_| opens(&last.place, &last.step.action));
        let (name, kind, before) = match (&last.step.action, &last.place) {
            (Action::Press | Action::Select, Where::Control(p)) => (p.name.clone(), p.kind, self.called.clone()),
            (Action::Keys(_), _) => match &before.next()?.step.action {
                Action::SetText(t) => (t.clone(), Kind::Other, None),
                _ => return None,
            },
            _ => return None,
        };
        Some(Opened {
            known: self.known.clone().filter(|(n, _)| *n == name).map(|(_, o)| o),
            asked: self.approvals.asked.0.clone(),
            shows: Default::default(),
            name,
            kind,
            chat,
            before,
            old,
            heads: Default::default(),
            stood: Default::default(),
            must: false,
            person: 0,
        })
    }

    /// The text just written still stands alone in its box, the person did nothing since, and the page names its chat,
    /// now or within a second.
    fn still_for(&mut self, window: u64, o: &Opened) -> bool {
        let Some(Did { place, seen, step }) = self.did.last().cloned() else { return false };
        let (Action::SetText(text) | Action::Append(text)) = step.action else { return false };
        let (person, o) = (o.person, o.clone());
        let until = Instant::now() + Duration::from_secs(1);
        let look = move |ui: &Ui| loop {
            let (now, e) = ui.locate(window, &place)?;
            let same =
                (now.seen.process, &now.seen.program, &now.seen.runtime_id) == (seen.process, &seen.program, &seen.runtime_id);
            if !same || !text_of(&e, now.seen.kind)?.is_some_and(|t| same_text(&t, &text, &now.seen.name)) {
                return Ok(false);
            }
            let heads = ui.headings_now(window);
            if o.shown(&window_title(window), &heads, || ui.names_found(window, o.kind)) {
                return Ok(true);
            }
            if Instant::now() > until {
                return Ok(false);
            }
            sleep(Duration::from_millis(25));
        };
        self.reader.run(READ_LIMIT + Duration::from_secs(1), look).unwrap_or(false) && person == crate::hooks::person_input()
    }

    /// Keys for the box in use, right after this task wrote in a box of this window, while the window is not in front
    /// (the person's own came back after the writing): they mean that box, which then gets the focus again.
    fn just_written(&self, window: u64, place: &Where, step: &Step) -> Option<Where> {
        let last = self.did.last().filter(|d| {
            *place == Where::Focus
                && matches!(step.action, Action::Keys(_))
                && d.seen.window == window
                && matches!(d.step.action, Action::SetText(_) | Action::Append(_))
                && !in_front(window)
        })?;
        matches!(&last.place, Where::Control(p) if text_box(p.kind)).then(|| last.place.clone())
    }

    /// Every step, DOM steps too (review 14, #3): one delivered twice runs once, none runs while one is unknown, and
    /// each counts toward the limits.
    pub(crate) fn counted(
        &mut self,
        n: Option<u32>,
        place: &Where,
        step: &Step,
        run: impl FnOnce(&mut Self, Ticket) -> io::Result<StepResult>,
    ) -> io::Result<StepResult> {
        let n = self.logical(n, place, step);
        if let Some(r) = self.remembered(n, place, step) {
            return Ok(r);
        }
        if let Some(r) = self.ended() {
            return Ok(r);
        }
        if self.unknown.is_some() {
            let ordered = step.action == Action::Press
                && matches!(place, Where::Control(p) if self.approvals.asked.orders_control(&p.name));
            if !ordered || !self.comes()? {
                let why = self.missing(place).filter(|_| ordered);
                return Ok(StepResult::Refused(why.unwrap_or("the step before this is still unknown, check it first".into())));
            }
        }
        let Some(ticket) = self.stop.ticket() else {
            return Ok(StepResult::Stopped);
        };
        if let Err(why) = self.limits.start(n, place, step) {
            return Ok(StepResult::Refused(why.into()));
        }
        (self.current, self.look) = (n, None);
        let result = run(self, ticket)?;
        self.limits.ended(n, place, step, &result);
        self.last = Some((self.current, place.clone(), step.clone(), matches!(result, StepResult::Seen(_))));
        self.tries.insert(n, (place.clone(), step.clone(), result.clone()));
        Ok(result)
    }

    fn one(
        &mut self,
        window: u64,
        place: &Where,
        step: &Step,
        ask: Ask,
        meant: &dyn Fn(&Seen) -> bool,
        ticket: Ticket,
    ) -> io::Result<StepResult> {
        // 1. Find the control, look whether the expected result is already there, and for a
        //    serious step read what the window shows (review 3).
        let start = Instant::now();
        let mut found = self.find(window, place, step, ticket);
        if let Ok((c, ..)) = &found
            && self.unproven.is_some()
            && self.ordered(step, &c.seen)
        {
            // What the step before does may still change the window, so the control is found fresh after the wait.
            self.comes()?;
            found = self.find(window, place, step, ticket);
        }
        let (Control { seen, enabled, area, value, on, .. }, already, context, page) = match found {
            Ok((c, already, context, look, page)) => {
                self.look = look;
                (c, already, context, page)
            }
            Err(ReadError::Stopped) => return self.note(step, &unseen(window, place), StepResult::Stopped),
            Err(e) => return self.note(step, &unseen(window, place), StepResult::DidNotHappen(say(&e))),
        };
        let found = Instant::now();
        if let Some(no) = self.not_meant(window, step, &seen, &mut *ask, meant)? {
            return Ok(no);
        }
        if let Some(no) = self.nothing_to_do(step, &seen, already, enabled)? {
            return Ok(no);
        }

        // 2. Rules and approval.
        if let Some(no) = self.approved(step, &seen, context.as_ref(), ask, ticket)? {
            return Ok(no);
        }
        self.point_at(window, place, area, &seen);

        // 3. On disk before anything happens. If this fails, we do not act.
        let need = needs(step, &seen);
        let n = self.journal.begin_n(self.current, step, &seen, need)?;

        self.tell_doing(&step.action, place, [area.left, area.top, area.right, area.bottom]);
        // 4 and 5. Find it again, act, and wait for the real result.
        let checked = Instant::now();
        let (result, theirs) = self.act_beside(n, window, place, step, &seen, (context, page), ticket)?;
        let (end, sent) = (Instant::now(), SENT.lock().map(|s| *s).unwrap_or_default());
        let sent = sent.filter(|s| *s > checked && *s <= end).unwrap_or(end);
        self.parts = [found - start, checked - found, sent - checked, end - sent];
        self.give_place_back(step, window, theirs, &result);
        // Remember first: if the disk fails now, the next step must still be blocked.
        let back = self.keeps_undo.then(|| undo_of(&step.action, &seen, value, on)).flatten();
        let told = self.keep(n, Did { place: place.clone().found(), seen, step: step.clone() }, need, &result);
        if let (Some(back), true, Where::Control(p)) = (back, can_be_undone(&told), place) {
            let undo = crate::journal_undo::Undo::Control {
                window,
                who: crate::server::identity(window),
                place: p.clone().found(),
                back,
            };
            crate::journal_undo::push(format!("changed \"{}\"", p.name), undo);
        }
        self.journal.end(n, result)?;
        Ok(told)
    }

    /// Steps 4 and 5: acts in the window, asking first when it needs the front from the person's own window, and
    /// returns the result with what the person had in front.
    #[allow(clippy::too_many_arguments)]
    fn act_beside(
        &mut self,
        n: u32,
        window: u64,
        place: &Where,
        step: &Step,
        seen: &Seen,
        (context, page): (Option<Context>, Option<PageId>),
        ticket: Ticket,
    ) -> io::Result<(StepResult, TheirPlace)> {
        // A step that needs the front while the person's own window is in front asks first, once per task and window
        // (review 9, section 6, item 3). Their window is the one in front at task start or after their last real input.
        // Anything else in front (the target, our app) is not theirs to lose, so no question.
        let person = self.person_front();
        let mut had = Had::of(front_and_pointer().0);
        let theirs = asks_front(self.ask_front.is_some(), had.front, person, window, ours(person), &self.allowed);
        let (once, before, touched, sent) = loop {
            let may = !theirs || self.front_ok == Some((window, true));
            let once = Arc::new(Once::default());
            let (before, touched) = (front_and_pointer(), crate::hooks::person_input());
            let stop = self.stop.clone();
            let (allowed, waiting) = (move || stop.allows(ticket), |still| tell_waiting(&self.pointing, window, still));
            let patience = Patience { most: BUSY, allowed: &allowed, waiting: &waiting };
            let sent = self.reader.run_patient(self.wait + READ_LIMIT, &patience, {
                let (once, stop, wait, glide) = (once.clone(), self.stop.clone(), self.wait, self.move_time);
                let (opened, place, step, agreed, context, page) =
                    (self.chat.clone(), place.clone(), step.clone(), seen.clone(), context.clone(), page.clone());
                move |ui| {
                    take_way();
                    MAY_FRONT.set(may);
                    NEEDS_FRONT.set(false);
                    act_and_prove(
                        ui,
                        window,
                        &place,
                        &step,
                        (&agreed, context, page, opened),
                        &once,
                        &|| stop.allows(ticket),
                        (wait, glide),
                    )
                    .map(|s| (s, take_way(), NEEDS_FRONT.take()))
                }
            });
            if let (Ok((_, _, true)), Some(ask)) = (&sent, self.ask_front.as_mut())
                && self.front_ok.is_none_or(|(w, _)| w != window)
            {
                let yes = ask(&window_title(window));
                self.front_ok = Some((window, yes));
                // Answering is not a new choice of window.
                self.person.0 = crate::hooks::person_input();
                // Where they left the pointer to answer is where it goes back to.
                had.pointer = input::cursor();
                if yes && self.stop.allows(ticket) {
                    continue;
                }
            }
            break (once, before, touched, sent.map(|(s, way, _)| (s, way)));
        };
        let kept = front_and_pointer() == before;
        let (sent, way) = match sent {
            Ok((s, way)) => (Ok(s), way),
            Err(e) => (Err(e), "unknown: the app stopped answering".into()),
        };
        if once.started() {
            self.journal.way(n, &way, kept)?;
        }
        let result = result_of(sent, &once);
        Ok((result, TheirPlace { had, theirs, touched }))
    }

    /// Gives the person's place back after a step, or keeps it for the end of the task.
    fn give_place_back(&mut self, step: &Step, window: u64, their: TheirPlace, result: &StepResult) {
        let TheirPlace { had, theirs, touched } = their;
        // A step that took the front from the person's window gives it back once its result is decided, unless the
        // person used mouse or keys meanwhile. Only real input counts: on some PCs a program moves the system's
        // last-input clock with no input at all (release rehearsal f29).
        // Their focused control and the pointer come back too (review 9, section 6, item 3).
        // A window step (Front, Maximise) keeps what it did: a Switch or Try it the person asked for is the result itself
        // (review 10, #3). Only a yes'd one that later steps of this task worked in is given back, at Cmd::End (f31).
        let about_window = matches!(step.action, Action::Window(_));
        let mine = crate::hooks::person_input() == touched;
        if about_window && theirs && mine && matches!(result, StepResult::Seen(_)) && !in_front(had.front) {
            self.back = Some((had, touched, window, false));
        } else {
            if !about_window {
                self.worked_in(window);
            }
            if had.front != 0 && had.front != window && !about_window && mine {
                had.give_back();
            }
        }
    }

    /// Step 1: the control, whether the expected result is already there, and for a serious step what the window shows.
    #[allow(clippy::type_complexity)]
    fn find(
        &mut self,
        window: u64,
        place: &Where,
        step: &Step,
        ticket: Ticket,
    ) -> Result<(Control, bool, Option<Context>, Option<Look>, Option<PageId>), ReadError> {
        let stop = self.stop.clone();
        let (allowed, waiting) = (move || stop.allows(ticket), |still| tell_waiting(&self.pointing, window, still));
        let patience = Patience { most: BUSY, allowed: &allowed, waiting: &waiting };
        let (found, called, old) = self.reader.run_patient(READ_LIMIT, &patience, {
            let (place, step) = (place.clone(), step.clone());
            let chat = self.chat.clone().filter(|o| o.chat);
            move |ui| {
                // A control the step before is still bringing in (a dialog that grows) gets a moment to appear.
                let until = Instant::now() + Duration::from_millis(800);
                let (control, element) = loop {
                    let found = ui.locate(window, &place);
                    // The first look at the page, not one after a wait: it may change meanwhile.
                    if let Some(o) = &chat
                        && o.heads.lock().is_ok_and(|h| h.is_none())
                    {
                        let heads = ui.headings_found(window).unwrap_or_else(|| ui.headings(window));
                        let _ = o.heads.lock().map(|mut h| *h = Some(heads));
                    }
                    match found {
                        Err(ReadError::NotFound) if matches!(place, Where::Control(_)) && Instant::now() < until => {
                            std::thread::sleep(Duration::from_millis(25))
                        }
                        r => break r?,
                    }
                };
                let title = &control.seen.window_title;
                let called = ui
                    .headings_found(window)
                    .map(|h| h.into_iter().chain(title_parts(title).map(String::from)).collect::<Vec<_>>());
                let old = || Some(Arc::new(Old { heads: ui.headings_found(window)?, listed: ui.listed_found(window)? }));
                let old = opens(&place, &step.action).then(old).flatten();
                let r = rule(&step, &control.seen);
                let already =
                    !matches!(r, Rule::Never { .. }) && holds(ui, window, &element, &control.seen, &step.expect).unwrap_or(false);
                let id = &control.seen.runtime_id;
                let (context, look) = match serious(&r, &step.action) {
                    true => context(ui, window, by_input(&step.action), id).map(|(c, l)| (Some(c), Some(l)))?,
                    // r41: how the window looks before a step that must be seen to do something.
                    false if only_seen(&step.action) && needs(&step, &control.seen) > Proof::Sent => {
                        (None, context(ui, window, false, id).ok().map(|c| c.1))
                    }
                    false => (None, None),
                };
                // A browser page that changes its own title stays the same page: its tab and address tell (f28).
                let page = open::any_browser(window).then(|| ui.page_id(window));
                Ok(((control, already, context, look, page), called, old))
            }
        })?;
        if matches!(step.action, Action::Press | Action::Select) {
            self.called = called;
        }
        if matches!(step.action, Action::Press | Action::Select | Action::Keys(_)) {
            self.old = old;
        }
        if opens(place, &step.action) && !matches!((place, &self.known), (Where::Control(p), Some((n, _))) if p.name == *n) {
            self.known = None;
        }
        Ok(found)
    }

    /// The control is private, not the one that was saved, or a drag ends where it may not: the step's result.
    fn not_meant(
        &mut self,
        window: u64,
        step: &Step,
        seen: &Seen,
        ask: Ask,
        meant: &dyn Fn(&Seen) -> bool,
    ) -> io::Result<Option<StepResult>> {
        if let Some(why) = self.private(seen, false) {
            return self.note(step, seen, StepResult::Refused(why)).map(Some);
        }
        if !meant(seen) {
            return self.note(step, seen, StepResult::DidNotHappen(NOT_SAVED.into())).map(Some);
        }
        // The rules saw where a drag starts. Where it ends can be a bin or a Send area.
        if let Action::Drag { to, .. } = step.action {
            let end = self.reader.run(READ_LIMIT, move |ui| ui.locate(window, &Where::Point(to)).map(|(c, _)| c.seen));
            match end {
                Ok(end) => {
                    if let Some(no) = self.drop_on(step, &end, ask)? {
                        return Ok(Some(no));
                    }
                }
                Err(e) => return self.note(step, seen, StepResult::DidNotHappen(say(&e))).map(Some),
            }
        }
        Ok(None)
    }

    /// The result is already there, the control is greyed out, or the step waits for a look: nothing is sent.
    fn nothing_to_do(&mut self, step: &Step, seen: &Seen, already: bool, enabled: bool) -> io::Result<Option<StepResult>> {
        if already {
            // Only a step that is safe to repeat may count as done without acting (review 1).
            // It is never added to `did`, so it never ends up in a routine.
            let repeatable = matches!(step.action, Action::SetText(_) | Action::SetSwitch(_) | Action::Select);
            if !repeatable || gives(&step.expect) < Proof::ResultChecked {
                let why = "the expected result was already there, so this step could prove nothing";
                return self.note(step, seen, StepResult::DidNotHappen(why.into())).map(Some);
            }
            return self.note(step, seen, StepResult::Seen(gives(&step.expect))).map(Some);
        }
        if !enabled {
            return self.note(step, seen, StepResult::DidNotHappen(greyed(&step.action).into())).map(Some);
        }
        if let Some(why) = self.waits(step, seen) {
            return self.note(step, seen, StepResult::Refused(why)).map(Some);
        }
        Ok(None)
    }

    /// Step 2: the rules let it go, asking the person when they say so, and no Stop came meanwhile. Else its result.
    fn approved(
        &mut self,
        step: &Step,
        seen: &Seen,
        context: Option<&Context>,
        ask: Ask,
        ticket: Ticket,
    ) -> io::Result<Option<StepResult>> {
        let shown = context.map(|(c, _)| c.as_slice());
        match self.approvals.check_in(step, seen, shown, Instant::now()) {
            Gate::Go => {}
            Gate::Refused(why) => return self.note(step, seen, StepResult::Refused(why.into())).map(Some),
            Gate::Ask(q) => {
                let yes = ask(&q);
                let now = Instant::now();
                if !self.approvals.answer(q.id, yes, now) {
                    let no = StepResult::Refused("you did not say yes".into());
                    return self.note(step, seen, if yes { StepResult::Expired } else { no }).map(Some);
                }
                if self.approvals.check_in(step, seen, shown, now) != Gate::Go {
                    return self.note(step, seen, StepResult::Expired).map(Some);
                }
            }
        }
        if !self.stop.allows(ticket) || self.ended().is_some() {
            self.approvals.cancel();
            return self.note(step, seen, StepResult::Stopped).map(Some);
        }
        Ok(None)
    }

    /// What the step does now and where, for the character: right before it, also when no pointer moves.
    pub(crate) fn tell_doing(&self, action: &Action, place: &Where, area: [i32; 4]) {
        if let (Some(tell), Some(what)) = (&self.activity, doing(action)) {
            let caret = || caret().filter(|p| what == Doing::Typing && inside(*p, area));
            let middle = || (area[2] > area[0]).then(|| [(area[0] + area[2]) / 2, (area[1] + area[3]) / 2]);
            tell(what, if let Where::Point(p) = place { Some(*p) } else { caret().or_else(middle) });
        }
    }

    /// Shows the person where the step is about to act.
    fn point_at(&self, window: u64, place: &Where, area: crate::reader::Area, seen: &Seen) {
        if let Some(tell) = &self.pointing {
            let box_at = |p: &[i32; 2]| [p[0] - 12, p[1] - 12, p[0] + 12, p[1] + 12];
            let at = match place {
                Where::Point(p) => box_at(p),
                _ => [area.left, area.top, area.right, area.bottom],
            };
            tell(at, window, if seen.name.is_empty() { "here" } else { &seen.name });
        }
    }

    /// Notes a copy for the receipt, when the step went through (there are more proven steps than `before`).
    pub(crate) fn copied_since(&mut self, before: usize, from: &str) {
        if let Some(d) = self.did.get(before..).and_then(|new| new.last()) {
            self.copies.push(format!("copied {from} to {} in {}", d.seen.name, d.seen.window_title));
        }
    }

    /// What a result leaves behind, for journal entry `n`: a proven step joins `did`; one proven less than it needs,
    /// or unknown, waits to be looked at again. Returns what the AI is told.
    pub(crate) fn keep(&mut self, n: u32, did: Did, need: Proof, result: &StepResult) -> StepResult {
        self.presses.keep(n, &did, need, result, &self.approvals.asked);
        match result {
            StepResult::Seen(p) if *p >= need => {
                if let Some(what) = crate::journal_undo::cannot(&did.step, &did.seen) {
                    crate::journal_undo::push(what, crate::journal_undo::Undo::Cannot);
                }
                self.did.push(did);
                result.clone()
            }
            // Weaker proof than the rule needs (review 2): ordinary steps may go on, serious ones wait.
            StepResult::Seen(p) => {
                self.unproven = Some(self.pending(n, did, need, None));
                StepResult::Unknown(format!("{SENT_ONLY}: only \"{p:?}\" was seen, and this step needs \"{need:?}\""))
            }
            StepResult::Unknown(_) => {
                self.unknown = Some(self.pending(n, did, need, None));
                result.clone()
            }
            _ => result.clone(),
        }
    }

    /// A quick order promises no result, so none was looked for: it was sent, never "I saw no change" (22 Dec).
    pub(crate) fn only_sent(&self, r: StepResult) -> StepResult {
        match r {
            StepResult::Unknown(_) if self.unproven.is_some() => StepResult::Seen(Proof::Sent),
            r => r,
        }
    }

    /// The person went on after a replay stopped: its own sent but unproven step no longer holds up the next.
    pub(crate) fn went_on(&mut self) {
        self.unproven = None;
    }

    /// A serious step waits while the step before was sent but not proven. One the person ordered is held only by a
    /// result that was promised and did not come; `comes` gave it time first.
    pub(crate) fn waits(&self, step: &Step, seen: &Seen) -> Option<String> {
        if let Some(why) = self.pressed_already(step, seen) {
            return Some(why);
        }
        if self.unproven.is_none() || !matches!(rule(step, seen), Rule::AlwaysAsk { .. }) {
            return None;
        }
        if self.ordered(step, seen) {
            return self.missing(&Where::Control(Place::named(seen.kind, &seen.name)));
        }
        Some("the step before was sent but not proven, so I will not do a serious step now. Look again first".into())
    }

    fn pressed_already(&self, step: &Step, seen: &Seen) -> Option<String> {
        // What the person taught is theirs: a replay presses Send once for each row.
        (self.tag.is_none() && self.presses.repeats(step, seen, &self.approvals.asked.0)).then(|| {
            let name = if seen.name.trim().is_empty() { "that button" } else { seen.name.trim() };
            format!(
                "I pressed {name} already and could not see whether it worked, so I did not press it again. Say \"press {name} again\" and I will"
            )
        })
    }

    /// A serious step that the person's own words name, or any under Full access, which counts only for the person at
    /// the PC (`task_trust`). There not after an open step that was serious itself: a second Enter could send twice.
    pub(crate) fn ordered(&self, step: &Step, seen: &Seen) -> bool {
        let serious = |step: &Step, seen: &Seen| matches!(rule(step, seen), Rule::AlwaysAsk { .. });
        let full = self.approvals.trust == sc_core::rules::Trust::Full
            && !self.unproven.as_ref().is_some_and(|p| serious(&p.did.step, &p.did.seen));
        serious(step, seen) && (full || self.approvals.asked.names_step(step, seen))
    }

    /// Gives the open step before time to show its result: a moment, or 3 s when it promised one.
    pub(crate) fn comes(&mut self) -> io::Result<bool> {
        let Some(p) = self.unknown.as_ref().or(self.unproven.as_ref()) else { return Ok(true) };
        let most = if p.did.step.expect == Expect::Nothing { 600 } else { 3000 };
        let until = Instant::now() + Duration::from_millis(most);
        loop {
            if self.look_again()? {
                return Ok(true);
            }
            if self.ended().is_some() || Instant::now() >= until {
                return Ok(false);
            }
            sleep(Duration::from_millis(100));
        }
    }

    /// What the open step before promised and did not bring, and how the person gets the step at `place` all the same.
    fn missing(&self, place: &Where) -> Option<String> {
        let what = match &self.unknown.as_ref().or(self.unproven.as_ref())?.did.step.expect {
            Expect::Nothing => return None,
            Expect::TextIs(_) => "the new text in its box".into(),
            Expect::SwitchIs(_) => "the switch".into(),
            Expect::FileIs { path, .. } => {
                format!("the file {} with its text", path.file_name().unwrap_or_default().to_string_lossy())
            }
            Expect::Shows { text, .. } => format!("\"{text}\""),
            Expect::WindowCloses => "the closing of the window".into(),
            Expect::ControlAppears { name } => format!("\"{name}\""),
        };
        let Where::Control(p) = place else { return None };
        let name = p.name.trim();
        Some(format!(
            "{what} did not come after the step before, also not in 3 seconds, so I did not press {name}. Say \"press {name} anyway\" and I will"
        ))
    }

    /// The person's privacy settings as they are now: their Never touch list, and with `read` (the control was found
    /// by reading the window) what it may see set to Nothing (review 14, #2).
    pub(crate) fn private(&self, seen: &Seen, read: bool) -> Option<String> {
        if let Some(entry) = sc_core::rules::never_touch(&self.blocked, &seen.program, &seen.window_title) {
            return Some(sc_core::rules::never_touch_refusal(entry));
        }
        (read && self.blind).then(|| "you set what it may see to Nothing, so no window is read".into())
    }

    /// Where a drag ends (a bin, a Send area) goes through the rules and the person too (audit row 27): it asks in
    /// Standard, goes in Full access, and a refused place stays refused.
    fn drop_on(&mut self, step: &Step, end: &Seen, ask: Ask) -> io::Result<Option<StepResult>> {
        self.agree(step, end, ask)
    }

    /// The rules and, when they ask, the person: `Some(result)` when the step must not go ahead (journaled).
    fn agree(&mut self, step: &Step, seen: &Seen, ask: Ask) -> io::Result<Option<StepResult>> {
        match self.approvals.check(step, seen, Instant::now()) {
            Gate::Go => Ok(None),
            Gate::Refused(why) => self.note(step, seen, StepResult::Refused(why.into())).map(Some),
            Gate::Ask(q) => {
                let yes = ask(&q);
                let now = Instant::now();
                if !self.approvals.answer(q.id, yes, now) {
                    let no = StepResult::Refused("you did not say yes".into());
                    return self.note(step, seen, if yes { StepResult::Expired } else { no }).map(Some);
                }
                // Use the yes now, so it covers this step only (review 8, bug 14).
                if self.approvals.check(step, seen, now) != Gate::Go {
                    return self.note(step, seen, StepResult::Expired).map(Some);
                }
                Ok(None)
            }
        }
    }

    /// A step that never ran: one journal line (review 4).
    fn note(&mut self, step: &Step, seen: &Seen, result: StepResult) -> io::Result<StepResult> {
        self.journal.skip(self.current, step, seen, needs(step, seen), result.clone())?;
        Ok(result)
    }

    /// Is the expected result of a step there now?
    fn there(&mut self, did: &Did) -> bool {
        let window = did.seen.window;
        match did.step.expect.clone() {
            // These can be checked even when the app is gone.
            Expect::FileIs { path, text } => file_is(&path, &text),
            Expect::WindowCloses => closed(window),
            expect => {
                let (place, process) = (did.place.clone(), did.seen.process);
                let look = move |ui: &Ui| {
                    let (control, element) = ui.locate(window, &place)?;
                    Ok(control.seen.process == process && holds(ui, window, &element, &control.seen, &expect)?)
                };
                self.reader.run(READ_LIMIT, look).unwrap_or(false)
            }
        }
    }

    /// The window is gone, or something a person works with in it changed since this step (r41, `Look`).
    fn changed(&mut self, p: &Pending) -> bool {
        let (window, id, Some(was)) = (p.did.seen.window, p.did.seen.runtime_id.clone(), &p.look) else { return false };
        let keys = matches!(p.did.step.action, Action::Keys(_));
        closed(window)
            || self.reader.run(READ_LIMIT, move |ui| context(ui, window, false, &id)).is_ok_and(|(_, now)| was.moved(&now, keys))
    }

    /// Looks at the real state of an unknown, else an unproven, step again (A15). Never repeats it.
    /// True only when that step is now proven as its rule needs, in the journal too (review 2).
    /// False when nothing was outstanding.
    pub fn look_again(&mut self) -> io::Result<bool> {
        let unknown = self.unknown.is_some();
        let Some(p) = (if unknown { self.unknown.clone() } else { self.unproven.clone() }) else { return Ok(false) };
        // Only a step that promised nothing: "Failed" in place of the promised "Sent" is a change too. And only one that
        // went through whole: half a typed text changes its field as well.
        let seen = !unknown && p.look.is_some() && p.did.step.expect == Expect::Nothing;
        let proof = match (&p.app, &p.did.step.action) {
            (Some(_), _) => Proof::ScreenChanged,
            // A link that was not seen opening cannot be checked later.
            (None, Action::OpenApp { .. } | Action::OpenLink { .. }) => return Ok(false),
            // r41: a press or a key that promised nothing is proven by what it changed in its window.
            (None, _) if seen => Proof::ScreenChanged,
            (None, _) => gives(&p.did.step.expect),
        };
        if proof < p.need || !p.app.as_ref().map_or_else(|| self.there(&p.did) || seen && self.changed(&p), Meant::open) {
            return Ok(false);
        }
        self.journal.settle(p.n, proof)?;
        self.presses.open.retain(|(n, ..)| *n != p.n);
        *(if unknown { &mut self.unknown } else { &mut self.unproven }) = None;
        self.tries.insert(p.logical, (p.did.place.clone(), p.did.step.clone(), StepResult::Seen(proof)));
        // A settled step counts as proven, so an identical next step gets its own number (review 3, point 5).
        if let Some(last) = self.last.as_mut().filter(|l| l.0 == p.logical) {
            last.3 = true;
        }
        if p.app.is_none() {
            self.did.insert(p.at.min(self.did.len()), p.did);
        }
        Ok(true)
    }
}

/// Whether a new window title still shows what the person meant (f28, SC01). One tab and address can hold many
/// threads or chats (Gmail keeps them after '#'), so a step that always asks takes only a new count or sign.
fn title_kept(then: &str, now: &str, page_kept: Option<bool>, browser: bool, light: bool) -> bool {
    then == now
        || match page_kept {
            Some(false) => false,
            Some(true) => light || same_title(then, now),
            None if !browser => light || same_title(then, now),
            None => same_title(then, now),
        }
}

/// Two titles of one page: equal but for a leading count such as "(3) " or a sign such as "▶ " or "● ".
fn same_title(a: &str, b: &str) -> bool {
    fn bare(mut t: &str) -> &str {
        loop {
            let was = t;
            if let Some((n, rest)) = t.strip_prefix('(').and_then(|r| r.split_once(") "))
                && !n.is_empty()
                && n.trim_end_matches('+').chars().all(|c| c.is_ascii_digit())
            {
                t = rest;
            }
            t = t.trim_start_matches(|c: char| c.is_whitespace() || !(c.is_alphanumeric() || c.is_ascii_punctuation()));
            if t == was {
                return t;
            }
        }
    }
    bare(a) == bare(b)
}

/// Presses a control that can send, delete, pay or confirm, by mouse, by Windows or by a key on it.
fn presses(step: &Step, seen: &Seen) -> bool {
    let press = match &step.action {
        Action::Press | Action::Click { .. } => true,
        Action::Keys(k) => seen.kind == Kind::Button && ["enter", "space"].contains(&k.trim().to_lowercase().as_str()),
        _ => false,
    };
    press && matches!(rule(step, seen), Rule::AlwaysAsk { .. })
}

/// Serious controls pressed with nothing to show for it, and what the task named in each window. The same order presses
/// one again only for someone or something new: "send hi to Anna, Ben and Cara" is three presses of one Send.
/// Two limits are meant: a second reply in the AI's own words to the same person, and a link "Ben Miller" when the
/// person said "Ben", count as nothing new. A question too many is better than a mail sent twice.
#[derive(Default)]
struct Presses {
    /// Window, and what was written or chosen there, each once.
    named: Vec<(u64, String)>,
    /// Journal entry, how many `named` its window had by then, and the control.
    open: Vec<(u32, usize, Seen)>,
}

impl Presses {
    fn named_in(&self, window: u64) -> usize {
        self.named.iter().filter(|(w, _)| *w == window).count()
    }

    /// A text the AI made up is nothing new, or a mail written twice would go twice.
    fn keep(&mut self, n: u32, did: &Did, need: Proof, result: &StepResult, asked: &Asked) {
        let open = match result {
            StepResult::Unknown(_) => true,
            StepResult::Seen(p) => *p < need,
            _ => return,
        };
        let seen = &did.seen;
        let choice = matches!(seen.kind, Kind::ListItem | Kind::TreeItem | Kind::Tab | Kind::RadioButton)
            || matches!(seen.kind, Kind::Button | Kind::Link) && asked.wrote(&seen.name);
        let text = match &did.step.action {
            Action::SetText(t) | Action::Append(t) | Action::Type(t) => {
                Some(t.trim()).filter(|t| recipient(&seen.name, t) || asked.wrote(t))
            }
            Action::Select => Some(""),
            Action::Press | Action::Click { .. } if choice => Some(""),
            _ => None,
        };
        if let Some(text) = text {
            let named = (seen.window, format!("{}\n{text}", seen.name.trim()));
            if !self.named.contains(&named) {
                self.named.push(named);
            }
        }
        if open && presses(&did.step, seen) {
            self.open.push((n, self.named_in(seen.window), seen.clone()));
        }
    }

    /// As often as the words say since the last new name or text.
    fn repeats(&self, step: &Step, seen: &Seen, words: &str) -> bool {
        let name = seen.name.trim();
        // A page builds its buttons anew, so the name counts; one without a name is known only by its number.
        let same = |s: &Seen| {
            s.window == seen.window
                && s.process == seen.process
                && s.name.trim() == name
                && (!name.is_empty() || s.runtime_id == seen.runtime_id)
        };
        let now = self.named_in(seen.window);
        presses(step, seen) && self.open.iter().filter(|(_, at, s)| *at == now && same(s)).count() >= times(words, name)
    }
}

/// How often the person's words have `name` pressed: "press Send twice", "press Send 3 times", "press Send ... press
/// Send". At least once, and other uses of the word ("send the mail and press Send") count for nothing.
fn times(words: &str, name: &str) -> usize {
    let split = |s: &str| -> Vec<String> {
        s.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(String::from).collect()
    };
    let (said, name) = (split(words), split(name));
    let mut all = 0;
    for i in 0..said.len() {
        let at = if said[..i].ends_with(&["the".into()]) { i - 1 } else { i };
        let verb = at > 0 && ["press", "click", "hit", "tap"].contains(&said[at - 1].as_str());
        if name.is_empty() || !verb || !said[i..].starts_with(&name) {
            continue;
        }
        let rest = said[i + name.len()..].iter().map(String::as_str).filter(|w| *w != "button").take(2).collect::<Vec<_>>();
        all += match rest[..] {
            ["twice", ..] | ["two", "times"] => 2,
            ["three", "times"] => 3,
            [n, "times"] => n.parse().unwrap_or(1),
            _ => 1,
        };
    }
    all.max(1)
}

/// A step that can send, delete, pay or confirm, where what the window shows matters (review 3).
fn serious(r: &Rule, action: &Action) -> bool {
    matches!(r, Rule::AlwaysAsk { .. })
        && matches!(
            action,
            Action::Press
                | Action::Select
                | Action::SetSwitch(_)
                | Action::Keys(_)
                | Action::Click { .. }
                | Action::Drag { .. }
                | Action::HoldKeys { .. }
                | Action::HoldButton { .. }
        )
}

/// The text fields and file names of a window, and the window in front. Never passwords.
/// The window in front matters only to input that goes to it; UI Automation presses do not (routine flake).
fn by_input(a: &Action) -> bool {
    matches!(
        a,
        Action::Keys(_) | Action::Click { .. } | Action::Drag { .. } | Action::HoldKeys { .. } | Action::HoldButton { .. }
    )
}

/// What a press or a key can change in a window: the buttons, boxes and switches there before it, each as one number,
/// and the title. Labels, pictures and new controls are left out: a clock or a loading page changes those by itself.
/// shortcut: a box or button the app itself changes at that moment still counts; watch the window before the step when it matters.
#[derive(Debug, Clone, Default, PartialEq)]
struct Look {
    title: String,
    controls: HashMap<Vec<i32>, u64>,
    /// The control with the keys, while the window is in front.
    focus: Option<Vec<i32>>,
    /// The step's own box and its text.
    text: (Vec<i32>, String),
}
impl Look {
    fn new(ui: &Ui, window: u64) -> Self {
        // A page names its tab whenever it likes.
        let title = if open::any_browser(window) { String::new() } else { no_digits(&window_title(window)) };
        Self { title, focus: ui.focused_in(window), ..Self::default() }
    }
    fn add(&mut self, c: &Control, pressed: &[i32]) {
        use std::hash::{DefaultHasher, Hash, Hasher};
        let s = &c.seen;
        if s.runtime_id.is_empty() || !(s.kind == Kind::Button || c.can_write || c.on.is_some() || s.runtime_id == pressed) {
            return;
        }
        let mut h = DefaultHasher::new();
        (no_digits(&s.name), c.enabled, c.on, c.value.as_ref().filter(|_| c.can_write && !s.password)).hash(&mut h);
        self.controls.insert(s.runtime_id.clone(), h.finish());
        if s.runtime_id == pressed && c.can_write && !s.password {
            self.text = (pressed.to_vec(), bare(c.value.as_deref().unwrap_or_default()));
        }
    }
    /// One of its controls is gone or different in `now`, or the title is. With `keys` also: another control has the
    /// keys now (Ctrl+K opened a search box). A press moves them by itself, so there it proves nothing. And with keys the
    /// step's own box counts only once its text is gone: Enter that only made a new line sent nothing.
    fn moved(&self, now: &Self, keys: bool) -> bool {
        let (own, text) = &self.text;
        let kept = |id: &Vec<i32>| id == own && !text.is_empty() && now.text.0 == *own && now.text.1.contains(text.as_str());
        let went = matches!((&self.focus, &now.focus), (Some(a), Some(b)) if a != b);
        keys && went
            || self.title != now.title
            || self.controls.iter().any(|(id, was)| now.controls.get(id) != Some(was) && !(keys && kept(id)))
    }
}

/// A box's text without what a web editor keeps in it for itself: characters of no width, spaces and new lines at the end.
fn bare(s: &str) -> String {
    s.replace(['\u{FEFF}', '\u{200B}', '\r'], "").trim().to_string()
}
/// Without what counts by itself: "Resend (29)", "12:31".
fn no_digits(s: &str) -> String {
    s.chars().filter(|c| !c.is_numeric()).collect()
}

/// The texts, files and window in front that a yes is given for, and how the window looks before a step on `pressed`.
fn context(ui: &Ui, window: u64, front: bool, pressed: &[i32]) -> Result<(Context, Look), ReadError> {
    let mut look = Look::new(ui, window);
    let file = |n: &str| {
        n.rsplit_once('.').is_some_and(|(stem, ext)| {
            !stem.trim().is_empty() && (2..=5).contains(&ext.len()) && ext.chars().all(|c| c.is_ascii_alphanumeric())
        })
    };
    let mut shown = vec![];
    for (c, _) in ui.scan_now(window)? {
        let s = &c.seen;
        look.add(&c, pressed);
        if s.password {
            continue;
        }
        if matches!(s.kind, Kind::Edit | Kind::Document | Kind::ComboBox) {
            if let Some(v) = &c.value {
                let label = if recipient(&s.name, v) { "To" } else { "Text" };
                // A web page is named by its title, which has a rule of its own (`title_kept`).
                let titled = s.name.is_empty() || s.kind == Kind::Document && s.window_title.contains(&s.name);
                shown.push((label, if titled { v.clone() } else { format!("{}: {v}", s.name) }));
            }
        } else if file(&s.name) {
            shown.push(("File", s.name.clone()));
        }
    }
    // Who it goes to first, so it is never cut (review 3, point 3).
    shown.sort_by_key(|(l, _)| *l != "To");
    let more = shown.len().saturating_sub(20);
    shown.truncate(20);
    if more > 0 {
        shown.push(("More", format!("{more} more not shown")));
    }
    Ok(((shown, if front { unsafe { GetForegroundWindow() }.0 as u64 } else { 0 }), look))
}

/// A field that names who a message goes to: its label, or an address in it.
fn recipient(name: &str, value: &str) -> bool {
    let name = name.trim().trim_end_matches(':').to_lowercase();
    ["to", "cc", "bcc", "recipient", "recipients", "send to"].contains(&name.as_str()) || {
        // Only addresses, like "ann@x.com; Bob <bob@y.org>": a message body is never taken for one.
        let mut parts = value.split([';', ',']).map(str::trim).filter(|p| !p.is_empty()).peekable();
        parts.peek().is_some()
            && parts.all(|p| {
                (p.ends_with('>') || !p.contains(' ')) && p.split_once('@').is_some_and(|(a, b)| !a.is_empty() && b.contains('.'))
            })
    }
}

/// For the journal, when the control was never found.
fn unseen(window: u64, place: &Where) -> Seen {
    let place = match place {
        Where::Control(p) => p.clone(),
        _ => Place::named(Kind::Other, ""),
    };
    Seen {
        program: String::new(),
        process: 0,
        window,
        window_title: window_title(window),
        window_class: String::new(),
        kind: place.kind,
        name: place.name.clone(),
        automation_id: place.automation_id.clone(),
        runtime_id: vec![],
        password: false,
        administrator: false,
        in_start_menu: false,
    }
}

/// A replay found another window or control than the saved one, and did nothing.
pub(crate) const NOT_SAVED: &str = "this is not the window or control that was saved";

pub(crate) fn say(e: &ReadError) -> String {
    match e {
        ReadError::Frozen => "the app is not responding".into(),
        ReadError::Gone => "the window is gone".into(),
        ReadError::NotFound => "I cannot find that control".into(),
        ReadError::Several(n) => format!("{n} controls look the same"),
        ReadError::Moved => "that row moved or changed since it was read, so read again".into(),
        ReadError::Windows(why) => format!("Windows says: {why}"),
        ReadError::Outside => "that point is over another window".into(),
        ReadError::NotInFront => OTHER_FRONT.into(),
        ReadError::Stopped => "stopped".into(),
        ReadError::NotInPart => {
            "I see only part of this window (it is very large or answers slowly), and that control is not in that part".into()
        }
    }
}

/// What the person had in front before a step, whether it was theirs to lose, and their last real input then.
struct TheirPlace {
    had: Had,
    theirs: bool,
    touched: u64,
}

/// What the AI is told of a sent step: a step whose sending is unknown is never "did not happen".
fn result_of(sent: Result<Sent, ReadError>, once: &Once) -> StepResult {
    match sent {
        Ok(Sent::Not(result)) => result,
        Ok(Sent::Yes(Some(proof))) => StepResult::Seen(proof),
        Ok(Sent::Yes(None)) => StepResult::Unknown("it was sent, but the expected result was not seen".into()),
        Err(ReadError::Stopped) if once.cancel() => StepResult::Stopped,
        Err(e) if once.cancel() => StepResult::DidNotHappen(say(&e)),
        Err(e) => StepResult::Unknown(format!("it was sent, but then: {}", say(&e))),
    }
}

/// r37a: how "undo that" puts back what this step changes: the text before (never a password's) or the switch as it
/// was. A text that was not read, or only its first part (r39b), is not known: said then, never written back.
fn undo_of(action: &Action, seen: &Seen, value: Option<String>, on: Option<bool>) -> Option<crate::journal_undo::Back> {
    use crate::journal_undo::Back;
    match (action, on) {
        _ if seen.password => None,
        (Action::SetText(set), _) => {
            let whole = value.filter(|v| v.encode_utf16().count() < crate::reader::VALUE_MAX);
            Some(Back::Text(whole.map(|was| (was, set.clone()))))
        }
        (Action::SetSwitch(_), Some(was)) => Some(Back::Switch(was)),
        (Action::Press | Action::Click { .. }, Some(was)) if seen.kind == Kind::CheckBox => Some(Back::Switch(was)),
        _ => None,
    }
}

/// It changed something, or broke off part way: what was there before is kept for "undo that".
fn can_be_undone(r: &StepResult) -> bool {
    matches!(r, StepResult::Seen(_) | StepResult::Unknown(_))
}

/// Why nothing can be done with it. A whole window is switched off only while a message of its own is open over it.
fn greyed(action: &Action) -> &'static str {
    match action {
        Action::Window(_) => "it shows a message of its own that waits for an answer",
        _ => "the control is greyed out",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The words cannot tell a second message from a second press, the steps can: what was written or chosen since.
    #[test]
    fn a_second_send_needs_someone_or_something_new() {
        let step = |action| Step { action, expect: Expect::Nothing };
        let app = r"c:\apps\editor.exe";
        let at =
            |window, kind, name: &str| Seen { program: app.into(), ..unseen(window, &Where::Control(Place::named(kind, name))) };
        let bold = || (at(1, Kind::Button, "Bold"), step(Action::Press));
        let hi = || (at(1, Kind::Edit, "Message"), step(Action::SetText("hi".into())));
        let to = |who: &str| (at(1, Kind::ListItem, who), step(Action::Select));
        let send = (at(1, Kind::Button, "Send"), step(Action::Press));
        // For each round what comes before Send, and whether Send goes.
        let run_as = |words: &str, rounds: &[(Vec<(Seen, Step)>, bool)]| {
            let asked = Asked(words.into());
            let mut p = Presses::default();
            for (i, (before, goes)) in rounds.iter().enumerate() {
                for (seen, step) in before {
                    let did = Did { place: Where::Focus, seen: seen.clone(), step: step.clone() };
                    p.keep(1, &did, Proof::Sent, &StepResult::Seen(Proof::Sent), &asked);
                }
                assert_eq!(!p.repeats(&send.1, &send.0, words), *goes, "{words}, round {i}");
                if *goes {
                    let did = Did { place: Where::Focus, seen: send.0.clone(), step: send.1.clone() };
                    p.keep(1, &did, Proof::ScreenChanged, &StepResult::Seen(Proof::Sent), &asked);
                }
            }
        };
        let run = |rounds: &[(Vec<(Seen, Step)>, bool)]| run_as("send hi to Anna, Ben and Cara", rounds);
        run(&[(vec![], true), (vec![], false)]);
        run(&[(vec![hi()], true), (vec![bold()], false)]);
        run(&[(vec![hi()], true), (vec![hi()], false)]);
        let each = |who| vec![to(who), hi()];
        run(&[(each("Anna"), true), (each("Ben"), true), (each("Cara"), true), (each("Anna"), false)]);
        // Contacts that are plain links.
        let link = |who: &str| vec![(at(1, Kind::Link, who), step(Action::Press)), hi()];
        run(&[(link("Anna"), true), (link("Ben"), true), (link("Cara"), true), (link("Anna"), false)]);
        // The AI's own words, written twice: one mail for one person, two for two.
        let mail = |to: &str, text: &str| {
            let set = |name: &str, t: &str| (at(1, Kind::Edit, name), step(Action::SetText(t.into())));
            vec![set("To", to), set("Body", text)]
        };
        run_as("send a friendly mail to Anna", &[(mail("Anna", "Dear Anna"), true), (mail("Anna", "Hello Anna!"), false)]);
        let both = "send a friendly mail to Anna and one to Ben";
        run_as(both, &[(mail("a@x.com", "Dear Anna"), true), (mail("b@x.com", "Dear Ben"), true)]);
        // Written in another window: nothing new for this one.
        run(&[(vec![hi()], true), (vec![(at(2, Kind::Edit, "Note"), hi().1)], false)]);
    }

    #[test]
    fn one_order_is_one_press_unless_the_words_say_more() {
        for (words, n) in [
            ("press Send", 1),
            ("send the mail to Anna", 1),
            ("write hello and press Send", 1),
            ("the Send button is slow, press Send", 1),
            ("press Send twice", 2),
            ("click the Send button 3 times", 3),
            ("press Send, wait and press Send", 2),
            ("press Send again", 1),
            ("press Sender, then press Send", 1),
        ] {
            assert_eq!(times(words, "Send"), n, "{words}");
        }
        assert_eq!(times("press Pay now two times", "Pay now"), 2);
        assert_eq!(times("press it", ""), 1);
    }

    #[test]
    fn a_window_under_its_own_message_is_not_called_a_greyed_out_control() {
        assert!(greyed(&Action::Window(WindowAction::Front)).contains("message of its own"));
        assert_eq!(greyed(&Action::Select), "the control is greyed out");
    }

    /// r39b: "undo that" once put back only the first 4000 characters of a long text, or nothing for one not read.
    #[test]
    fn undo_never_writes_back_a_text_it_does_not_know_whole() {
        use crate::journal_undo::Back;
        let mut seen = unseen(1, &Where::Window);
        let set = Action::SetText("new".into());
        assert_eq!(undo_of(&set, &seen, Some("old".into()), None), Some(Back::Text(Some(("old".into(), "new".into())))));
        assert_eq!(undo_of(&set, &seen, Some("x".repeat(crate::reader::VALUE_MAX)), None), Some(Back::Text(None)));
        assert_eq!(undo_of(&set, &seen, None, None), Some(Back::Text(None)));
        // Windows cuts at 4096 units, and an emoji takes two: these 2,048 characters may be only the beginning.
        let emoji = char::from_u32(0x1F600).unwrap().to_string().repeat(2048);
        assert_eq!(undo_of(&set, &seen, Some(emoji), None), Some(Back::Text(None)));
        // Broken off part way the old text is gone too, so it can be had back.
        assert!(can_be_undone(&StepResult::Seen(Proof::Sent)) && can_be_undone(&StepResult::Unknown("part way".into())));
        assert!(!can_be_undone(&StepResult::Stopped) && !can_be_undone(&StepResult::DidNotHappen("gone".into())));
        // A check box goes back to what it was, whoever pressed it since.
        seen.kind = Kind::CheckBox;
        assert_eq!(undo_of(&Action::Press, &seen, None, Some(true)), Some(Back::Switch(true)));
        seen.password = true;
        assert_eq!(undo_of(&set, &seen, Some("old".into()), None), None);
    }

    /// "text mum ..." names no Enter. Under Full access it goes all the same after a text that was sent but not proven.
    #[test]
    fn an_unproven_text_holds_no_message_under_full_access() {
        use sc_core::rules::Trust;
        let dir = std::env::temp_dir().join(format!("sc-waits-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let at = |kind, name: &str| Seen {
            program: r"c:\apps\chat.exe".into(),
            process: 4,
            ..unseen(2, &Where::Control(Place::named(kind, name)))
        };
        let (field, send) = (at(Kind::Edit, "Message"), at(Kind::Button, "Send"));
        let step = |action, expect| Step { action, expect };
        let enter = step(Action::Keys("enter".into()), Expect::Nothing);
        let press = step(Action::Press, Expect::Nothing);
        let text = |expect| step(Action::SetText("I'm on my way".into()), expect);
        // What was sent but not proven, then why Enter in the box and why Send waits.
        let after = |trust, seen: &Seen, open: &Step| {
            let id = format!("{trust:?}-{:?}-{:?}", seen.kind, open.expect).replace(|c: char| !c.is_alphanumeric(), "-")
                + &format!("{}", open.action == enter.action);
            let mut t = Task::new(Arc::new(Stop::default()), Journal::create(&dir, &id, "Text", 4).unwrap(), 10);
            t.approvals.asked = Asked("text mum I'm on my way".into());
            t.approvals.trust = trust;
            let did = Did { place: Where::Focus, seen: seen.clone(), step: open.clone() };
            t.keep(1, did, Proof::ScreenChanged, &StepResult::Seen(Proof::Sent));
            assert!(t.unproven.is_some());
            (t.waits(&enter, &field), t.waits(&press, &send))
        };
        let held = |w: &Option<String>, why: &str| w.as_ref().is_some_and(|w| w.contains(why));
        let nothing = text(Expect::Nothing);
        let promised = text(Expect::TextIs("I'm on my way".into()));
        assert_eq!(after(Trust::Full, &field, &nothing), (None, None), "Full access");
        let (e, s) = after(Trust::Full, &field, &promised);
        assert!(held(&e, "did not come") && held(&s, "did not come"), "a promised text that did not come: {e:?}, {s:?}");
        let (e, s) = after(Trust::Serious, &field, &nothing);
        assert!(held(&e, "not proven") && held(&s, "not proven"), "Standard: {e:?}, {s:?}");
        let (e, s) = after(Trust::Full, &field, &enter);
        assert!(held(&e, "not proven") && held(&s, "not proven"), "Enter went already: {e:?}, {s:?}");
        let (e, s) = after(Trust::Full, &send, &press);
        assert!(held(&e, "not proven") && held(&s, "already"), "Send went already: {e:?}, {s:?}");
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Audit row 27 (r26b): a drop on a place that asks (a list of files, a bin) asks in Standard and goes in Full; a
    /// no holds; a refused place stays refused.
    #[test]
    fn a_drop_on_a_place_that_asks_is_asked() {
        let dir = std::env::temp_dir().join(format!("sc-drop-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut t = Task::new(Arc::new(Stop::default()), Journal::create(&dir, "d", "Drop", 4).unwrap(), 10);
        let drag = Step { action: Action::Drag { from: [0, 0], to: [9, 9] }, expect: Expect::Nothing };
        let bin = Seen {
            kind: Kind::ListItem,
            name: "Recycle Bin".into(),
            program: r"c:\windows\explorer.exe".into(),
            process: 4,
            window: 2,
            ..unseen(2, &Where::Focus)
        };
        let asked = std::cell::Cell::new(0);
        assert_eq!(
            t.drop_on(&drag, &bin, &mut |_| {
                asked.set(asked.get() + 1);
                true
            })
            .unwrap(),
            None
        );
        assert_eq!(asked.get(), 1, "asked once");
        assert!(matches!(t.drop_on(&drag, &bin, &mut |_| false).unwrap(), Some(StepResult::Refused(_))), "a no holds");
        t.approvals.trust = sc_core::rules::Trust::Full;
        assert_eq!(t.drop_on(&drag, &bin, &mut |_| panic!("Full asks nothing")).unwrap(), None);
        let admin = Seen { administrator: true, ..bin };
        assert!(matches!(t.drop_on(&drag, &admin, &mut |_| true).unwrap(), Some(StepResult::Refused(_))));
        drop(t);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_title_does_not_replace_the_heading_that_named_the_chat() {
        let still = |stood: bool, named: bool, title: &str| {
            let o = Opened {
                name: "N1E6".into(),
                kind: Kind::Link,
                chat: true,
                before: Some(vec![]),
                old: None,
                known: None,
                asked: String::new(),
                shows: Default::default(),
                heads: Default::default(),
                stood: Arc::new(AtomicBool::new(stood)),
                must: false,
                person: 0,
            };
            o.still_shown(named, title, &[if named { "N1E6" } else { "Ben" }.to_string()], Vec::new)
        };
        assert!(!still(true, false, "N1E6"), "Ben's chat came after the text, under N1E6's title");
        assert!(still(true, true, "Chats") && still(false, false, "N1E6") && !still(false, false, "Chats"));
    }

    #[test]
    fn a_chat_that_did_not_open_is_known_by_the_one_before_it() {
        let strings = |l: &[&str]| l.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let still_with = |known: Option<Old>, row: &str, heads: &[&str], over: &[&str], rows: &[&str]| {
            let listed = ["Ben Active now", "Mia Active now", "Mia", "anyone here?", "Zoe", "yes"];
            let old = Old { heads: strings(&["Chats", "Crew"]), listed: listed.map(String::from).into() };
            let o = Opened {
                name: row.into(),
                kind: Kind::Link,
                chat: true,
                before: Some(strings(&["Chats", "Crew"])),
                old: Some(Arc::new(old)),
                known: known.map(Arc::new),
                asked: String::new(),
                shows: Default::default(),
                heads: Default::default(),
                stood: Default::default(),
                must: false,
                person: 0,
            };
            let part = strings(over).into_iter().map(|n| (n, false)).chain(strings(rows).into_iter().map(|n| (n, true)));
            o.still_old(&strings(heads), &part.collect::<Vec<_>>())
        };
        let still = |row: &str, heads: &[&str], over: &[&str], rows: &[&str]| still_with(None, row, heads, over, rows);
        let (crew, row) = (["Chats", "Crew"], "Mia Active now");
        assert!(still(row, &crew, &["Crew"], &["Mia", "anyone here?", "Zoe", "yes"]), "the group as it was");
        assert!(still(row, &crew, &["Crew"], &["anyone here?", "Zoe", "yes", "Ben", "me too"]), "one more message came");
        assert!(!still(row, &["Chats", "Mia"], &["Mia"], &["Mia", "yes"]), "her chat came");
        assert!(!still(row, &["Chats", "Chat"], &["Chat"], &["Mia", "yes"]), "another heading");
        // Programs whose headings never change.
        assert!(!still(row, &crew, &["Send"], &["see you", "at six", "ok"]), "other messages");
        assert!(!still("anyone here?", &crew, &["Crew"], &["Mia", "anyone here?", "Zoe", "yes"]), "a link in a message");
        assert!(!still(row, &crew, &["Crew"], &[]), "no message in sight tells nothing");
        // This task wrote for the same row before: in this very chat, or in another one.
        let wrote_in = |l: &[&str]| Some(Old { heads: strings(&crew), listed: strings(l).into_iter().collect() });
        let now = ["Mia", "anyone here?", "yes", "hi"];
        assert!(!still_with(wrote_in(&["Mia", "anyone here?", "yes"]), row, &crew, &[], &now), "the chat it wrote in");
        assert!(still_with(wrote_in(&["how are you", "call me"]), row, &crew, &[], &now), "another chat came since");
    }

    #[test]
    fn a_chat_open_already_is_known_by_the_name_over_it() {
        let hers_as = |kind, asked: &str, row: &str, name: &str, rows: &[&str]| {
            let o = Opened {
                name: row.into(),
                kind,
                chat: true,
                before: None,
                old: None,
                known: None,
                asked: asked.into(),
                shows: Default::default(),
                heads: Default::default(),
                stood: Default::default(),
                must: false,
                person: 0,
            };
            o.hers(&[name.to_string()], &rows.iter().chain([&row]).map(|r| r.to_string()).collect::<Vec<_>>())
        };
        let hers_in = |asked: &str, row: &str, name: &str, rows: &[&str]| hers_as(Kind::Link, asked, row, name, rows);
        let hers = |row: &str, name: &str, rows: &[&str]| hers_in("", row, name, rows);
        let mia = "Mia Active now hey 6d";
        assert!(hers(mia, "Mia", &["Zoe Active now"]) && hers("N1E6 (direct message)", "@N1E6", &["N1E6 fans, 12 members"]));
        assert!(!hers(mia, "Crew", &[]) && !hers(mia, "", &[]) && !hers("Jump, Online", "Online", &[]));
        assert!(!hers("Mia Lopez Active now", "Mia", &[mia]), "Mia's chat is open and Mia Lopez was ordered");
        assert!(!hers("N1E6 fans, 12 members", "N1E6", &["N1E6 (direct message)"]));
        // Found by a search, so Mia's own row is out of sight: the order has the rest of the name.
        let lopez = "Mia Lopez Active now hey 9d";
        assert!(!hers_in("message Mia Lopez hi", lopez, "Mia", &[]) && !hers_in("message mia lopez hi", lopez, "Mia", &[]));
        assert!(!hers_in("написать мия лопес привет", "Мия Лопес в сети", "Мия", &[]));
        assert!(!hers_in("给小明 李发消息 小明 李 你好", "小明 李 在线", "小明", &[]), "no capitals in this script");
        assert!(hers_in("message mia lopez hi", lopez, "Mia Lopez", &[]) && hers_in("message Mia hey", "Mia hey 6d", "Mia", &[]));
        assert!(hers_in("message Mia hi", mia, "Mia", &[]));
        // Both are in the list: the order says which.
        assert!(hers_in("message Mia a third", mia, "Mia", &[lopez]) && !hers_in("message mia lopez hi", lopez, "Mia", &[mia]));
        assert!(!hers_in("message my sister hi", mia, "Mia", &[lopez]) && !hers_in("message my sister hi", lopez, "Mia", &[mia]));
        let fans = "N1E6 fans, 12 members";
        assert!(!hers_in("message n1e6 fans hi", fans, "N1E6", &["N1E6 (direct message)"]), "a name in small letters");
        assert!(hers_as(Kind::Other, "message my sister hi", "mia", "Mia", &["Mia"]), "the heading itself is no other row");
        // A name typed into a search has no other words in it.
        let typed = |name: &str| hers_as(Kind::Other, "message mia lopez hi", "mia lopez", name, &[]);
        assert!(typed("Mia Lopez") && !typed("Mia"));
    }

    #[test]
    fn a_chat_is_named_only_by_its_own_name() {
        let old = ["Messages", "Direct messages", "Active now", "Online", "Discord"].map(String::from).to_vec();
        let shown = |row: &str, title: &str, heads: &[&str], rows: &[&str]| {
            let o = Opened {
                name: row.into(),
                kind: Kind::Link,
                chat: true,
                before: Some(old.clone()),
                old: None,
                known: None,
                asked: String::new(),
                shows: Default::default(),
                heads: Default::default(),
                stood: Default::default(),
                must: true,
                person: 0,
            };
            let strings = |l: &[&str]| l.iter().map(|s| s.to_string()).collect::<Vec<_>>();
            o.shown(title, &strings(heads), || strings(rows))
        };
        for title in
            ["(3) Discord | @N1E6 | Friends", "@n1e6 - Discord", "N1E6 \u{2022} Chats", "Chat D | @N1E6 | 2 sent, N1E6: hi"]
        {
            assert!(shown("N1E6", title, &[], &[]), "{title}");
        }
        for title in ["Discord | @N1E6 fans", "Chats", "", "Chat D | @Ben | 2 sent, N1E6: hi"] {
            assert!(!shown("N1E6", title, &["Ben", "N1E6 fans"], &[]), "{title}");
        }
        assert!(shown("N1E6", "Chats", &["N1E6"], &[]) && !shown("", "", &[""], &[]));
        // Rows as real apps name them.
        let rows =
            ["N1E6 (direct message)", "N1E6, Online", "2 unread messages, N1E6", "N1E6 Active now hello 3m", "N1E6 - Online"];
        for row in rows {
            assert!(shown(row, "Discord", &["Messages", "N1E6"], &["Rina Active now hello 3m"]), "{row}");
            assert!(shown(row, "Discord | @N1E6", &["Online"], &[]), "{row}");
            for wrong in ["Messages", "Direct messages", "Active now", "Online", "N1E6 fans", "N1", "Ben", "h", "hello"] {
                assert!(!shown(row, "Discord", &[wrong], &[]), "{row}: {wrong}");
            }
        }
        assert!(
            !shown("Annika", "", &["Ann"], &[]) && !shown("Ann", "", &["Annika"], &[]) && !shown("Ann-Marie", "", &["Ann"], &[])
        );
        assert!(!shown("Mia Lopez", "", &["Mia Khan"], &[]) && shown("2 unread messages, Mia Lopez", "", &["Mia Lopez"], &[]));
        for (name, chat) in
            [("Message @N1E6", true), ("Type a message", true), ("Aa", true), ("Nachricht schreiben", true), ("Full name", false)]
        {
            assert_eq!(chat_box(name), chat, "{name}");
        }
        assert!(!shown("Rina Active now hi Ben 3m", "", &["Ben"], &[]), "only a word of the last message");
        // The group was pressed and the person's chat shows.
        assert!(!shown("N1E6 fans, 12 members", "", &["N1E6"], &["N1E6 (direct message)", "N1E6 fans, 12 members"]));
        assert!(shown("N1E6 fans, 12 members", "", &["N1E6 fans"], &["N1E6 (direct message)"]));
    }

    /// The character is told of every step a person can see, with its point, also when no pointer moves.
    #[test]
    fn a_step_tells_what_it_does_and_where() {
        let dir = std::env::temp_dir().join(format!("sc-doing-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut t = Task::new(Arc::new(Stop::default()), Journal::create(&dir, "a", "Activity", 1).unwrap(), 10);
        let (tx, rx) = std::sync::mpsc::channel();
        t.activity = Some(Box::new(move |what, at| tx.send((what, at)).unwrap()));
        // Far from any real text cursor of this PC.
        let area = [-9000, -9000, -8800, -8900];
        let button = Where::Control(Place::named(Kind::Button, "Send"));
        let (point, wheel) = (Where::Point([5, 6]), Action::Wheel { at: [5, 6], clicks: 1 });
        t.tell_doing(&Action::Press, &button, area);
        t.tell_doing(&Action::Press, &button, area);
        t.tell_doing(&Action::SetText("hi".into()), &button, area);
        t.tell_doing(&wheel, &point, area);
        t.tell_doing(&Action::OpenLink { url: "https://a.b".into(), by_person: true }, &Where::Focus, [0; 4]);
        t.tell_doing(&Action::Window(WindowAction::Minimise), &Where::Window, area);
        let middle = Some([-8900, -8950]);
        let want = [
            (Doing::Clicking, middle),
            (Doing::Clicking, middle),
            (Doing::Typing, middle),
            (Doing::Scrolling, Some([5, 6])),
            (Doing::Opening, None),
        ];
        assert_eq!(rx.try_iter().collect::<Vec<_>>(), want);
        // The character's page reads it like this.
        let sent = sc_core::protocol::Event::Activity { kind: Doing::Typing, at: Some([5, -6]) };
        assert_eq!(serde_json::to_string(&sent).unwrap(), r#"{"activity":{"kind":"typing","at":[5,-6]}}"#);
        drop(t);
        let _ = std::fs::remove_dir_all(dir);
    }

    /// r42: what a press changed counts, never what moves by itself or was added.
    #[test]
    fn only_what_a_person_works_with_shows_a_change() {
        let c = |id: i32, kind, name: &str, value: Option<&str>, write: bool| Control {
            seen: Seen { kind, name: name.into(), runtime_id: vec![id], ..unseen(1, &Where::Focus) },
            area: crate::reader::Area { left: 0, top: 0, right: 9, bottom: 9 },
            enabled: true,
            on: None,
            can_press: false,
            can_write: write,
            value: value.map(Into::into),
            picture: false,
        };
        let look = |all: &[Control]| {
            let mut l = Look::default();
            all.iter().for_each(|c| l.add(c, &[1]));
            l
        };
        let page = |clock: &str, wait: &str, text: &str| {
            vec![
                c(1, Kind::Button, "Send", None, false),
                c(2, Kind::Other, clock, None, false),
                c(3, Kind::Button, wait, None, false),
                c(4, Kind::Edit, "Message", Some(text), true),
                c(5, Kind::Document, "Log", Some(clock), false),
            ]
        };
        let was = look(&page("12:31", "Resend (29)", "hi"));
        let mut loaded = page("12:32", "Resend (28)", "hi");
        loaded.push(c(9, Kind::Button, "New", None, false));
        assert!(!was.moved(&look(&loaded), false));
        assert!(was.moved(&look(&page("12:31", "Resend (29)", "")), false), "the message went");
        assert!(was.moved(&look(&page("12:31", "Resend (29)", "hi")[1..]), false), "the pressed button is gone");
        let mut off = page("12:31", "Resend (29)", "hi");
        off[0].enabled = false;
        assert!(was.moved(&look(&off), false));
        // Enter in the message box: a new line in it sent nothing, an emptied one did.
        let in_box = |text: &str| {
            let mut l = Look::default();
            page("12:31", "Resend (29)", text).iter().for_each(|c| l.add(c, &[4]));
            l
        };
        let was = in_box("hi");
        assert!(!was.moved(&in_box("hi\n"), true) && was.moved(&in_box("hi\n"), false));
        assert!(was.moved(&in_box("\u{FEFF}\n"), true));
        // Ctrl+K: the keys go to another box now; behind another window nobody can tell.
        let focus = |id: Option<i32>| Look { focus: id.map(|i| vec![i]), ..in_box("hi") };
        assert!(focus(Some(4)).moved(&focus(Some(9)), true) && !focus(Some(4)).moved(&focus(Some(9)), false));
        assert!(!focus(Some(4)).moved(&focus(None), true) && !focus(Some(4)).moved(&focus(Some(4)), true));
    }

    /// Review 11, #6: work in the held switch's window marks it used; work in another window does not.
    #[test]
    fn work_in_the_switched_window_marks_the_switch_used() {
        let dir = std::env::temp_dir().join(format!("sc-worked-in-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir); // left by an earlier run with the same process id
        let journal = Journal::create(&dir, "w", "Test", 1).unwrap();
        let mut t = Task::new(Arc::new(Stop::default()), journal, 10);
        t.back = Some((Had { front: 1, focus: 0, pointer: [0, 0] }, 0, 7, false));
        t.worked_in(8);
        assert!(t.back.as_ref().is_some_and(|b| !b.3));
        t.worked_in(7);
        assert!(t.back.as_ref().is_some_and(|b| b.3));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_new_tab_title_is_not_the_same_page() {
        assert!(same_title("Inbox - Edge", "(3) Inbox - Edge"));
        assert!(same_title("(2) Inbox - Edge", "(99+) Inbox - Edge"));
        assert!(!same_title("Orders - Edge", "Instagram - Edge"));
        assert!(!same_title("(a) Orders - Edge", "Orders - Edge"));
        assert!(same_title("Song - Player - Edge", "▶ Song - Player - Edge"));
        assert!(same_title("● (2) Chat - Edge", "Chat - Edge"));
        assert!(!same_title("▶ Song A - Player", "▶ Song B - Player"));
    }

    /// r33rk: the same tab and address with another thread's title (Gmail) never lets a serious step through.
    #[test]
    fn a_serious_step_needs_the_same_title_even_on_the_same_page() {
        assert!(!title_kept("Re: Invoice - Gmail", "Re: Party - Gmail", Some(true), true, false));
        assert!(title_kept("(3) Inbox - Gmail", "(4) Inbox - Gmail", Some(true), true, false));
        assert!(title_kept("Song A - Player", "Song B - Player", Some(true), true, true));
        assert!(!title_kept("Orders", "Other", Some(false), true, true));
    }

    /// f28: one page is its tab and address; unknown is never the same.
    #[test]
    fn a_page_is_its_tab_and_address() {
        let p = |t: Option<i32>, a: Option<&str>| PageId { tab: t.map(|t| vec![t]), address: a.map(String::from) };
        assert_eq!(p(Some(1), Some("https://a.org/")).same(&p(Some(1), Some("https://a.org/"))), Some(true));
        assert_eq!(p(Some(1), Some("https://a.org/")).same(&p(Some(2), Some("https://a.org/"))), Some(false));
        assert_eq!(p(Some(1), Some("https://a.org/")).same(&p(Some(1), Some("https://b.org/"))), Some(false));
        assert_eq!(p(Some(1), Some("https://a.org/")).same(&p(None, Some("https://b.org/"))), Some(false));
        assert_eq!(p(Some(1), Some("https://a.org/")).same(&p(Some(1), None)), Some(true));
        assert_eq!(p(Some(1), None).same(&p(None, None)), None);
    }

    #[test]
    fn recipients_are_known_by_label_or_address() {
        assert!(recipient("To:", "Ann"));
        assert!(recipient("", "ann@example.com; bob@example.com"));
        assert!(!recipient("Subject", "Lunch at 12"));
        assert!(recipient("", "Bob <bob@example.org>"));
        assert!(!recipient("Body", "mail me at ann@example.com please"));
    }

    #[test]
    fn it_either_starts_or_is_cancelled() {
        let o = Once::default();
        assert!(o.cancel());
        assert!(matches!(o.start(true), Err(StepResult::DidNotHappen(_))), "started after it was cancelled");
        let o = Once::default();
        assert_eq!(o.start(false), Err(StepResult::Stopped));
        assert!(o.start(true).is_ok());
        assert!(!o.cancel(), "a started step may have happened");
        assert!(o.start(true).is_err(), "started twice");
    }
}
