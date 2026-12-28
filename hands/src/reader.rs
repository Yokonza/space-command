//! Reads the visible controls of a window (plan, sections 2 and 3).
//!
//! All reading happens on a worker thread with a time limit. A frozen app can trap that
//! worker, never the caller and never the stop path (B6).

use sc_core::rules::{Rule, rule};
use sc_core::step::{Action, Expect, Kind, Seen, Step};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::sync::Mutex;
use std::sync::mpsc::{RecvTimeoutError, Sender, channel};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{CloseHandle, HANDLE, HWND, LPARAM, POINT, RECT};
use windows::Win32::Security::{
    GetTokenInformation, TOKEN_ELEVATION, TOKEN_ELEVATION_TYPE, TOKEN_QUERY, TokenElevation, TokenElevationType,
    TokenElevationTypeDefault,
};
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, CoUninitialize};
use windows::Win32::System::Ole::{SafeArrayDestroy, SafeArrayGetElement, SafeArrayGetLBound, SafeArrayGetUBound};
use windows::Win32::System::Threading::{
    GetCurrentProcess, OpenProcess, OpenProcessToken, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
    QueryFullProcessImageNameW,
};
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::WindowsAndMessaging::{
    EnumChildWindows, EnumWindows, GA_ROOT, GetAncestor, GetClassNameW, GetForegroundWindow, GetWindowTextW,
    GetWindowThreadProcessId, IsWindow, IsWindowVisible, WindowFromPoint,
};
use windows::core::{BSTR, PWSTR};

mod page_id;
pub use page_id::PageId;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReadError {
    /// The app did not answer in time.
    Frozen,
    Gone,
    NotFound,
    /// More than one control fits. Never guess between them.
    Several(usize),
    /// The row it was read in is not there as it was.
    Moved,
    Windows(String),
    /// The point is over another window.
    Outside,
    /// Keys go to the window in front, and this one is not.
    NotInFront,
    /// Stop came while waiting for the app.
    Stopped,
    /// Not in the part of the window that could be read (a huge list, an app that answers slowly).
    NotInPart,
}
impl From<windows::core::Error> for ReadError {
    fn from(e: windows::core::Error) -> Self {
        // UIA_E_ELEMENTNOTAVAILABLE and UIA_E_TIMEOUT
        match e.code().0 as u32 {
            0x8004_0201 => Self::Gone,
            0x8013_1505 => Self::Frozen,
            _ => Self::Windows(e.message()),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Area {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

/// The most of a box's text a read keeps; a longer one is cut there.
pub(crate) const VALUE_MAX: usize = 4000;

#[derive(Debug, Clone)]
pub struct Control {
    pub seen: Seen,
    pub area: Area,
    pub enabled: bool,
    /// Present only for controls with a switch.
    pub on: Option<bool>,
    pub can_press: bool,
    pub can_write: bool,
    /// Never filled in for password fields.
    pub value: Option<String>,
    /// Text read from the window's picture (`crate::ocr`), not a control Windows knows.
    pub picture: bool,
}

/// Which of several controls with one name was meant: what stands beside it ("Done" beside "Order 104"), and for twins in
/// that too (cards side by side) what stands right above and below it.
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    beside: Vec<Said>,
    near: Vec<Said>,
    id: Vec<i32>,
    area: Area,
    /// For each of `LOOSE`: no other row of that reading said the same.
    alone: [bool; 2],
    /// It had no twin: then only a changed number beside it makes it another row...
    single: bool,
    /// ...or, for a button that sends, deletes, pays or the like, any changed word.
    serious: bool,
}

/// A text, and whether it stands in a box that is filled in.
type Said = (String, bool);

/// What may have changed in a row that is still the same one, from the least on: what its boxes hold (the step before
/// wrote there), and what runs by itself. Only for a control that is still the same one in a row that nothing else looked
/// like. Any other number is another row: "Order 1042" is not "Order 1041".
const LOOSE: [fn(&Said) -> String; 2] =
    [|(t, filled)| if *filled { String::new() } else { t.clone() }, |(t, filled)| if *filled { String::new() } else { still(t) }];
/// The text without what plainly runs by itself: a clock (0:34, 12:41) and a number with a unit of time or progress
/// (41 %, 3 min, 12 MB).
fn still(t: &str) -> String {
    const UNITS: [&str; 28] = [
        "%", "\u{66a}", "\u{ff05}", "ms", "s", "sec", "secs", "second", "seconds", "min", "mins", "minute", "minutes", "h", "hr",
        "hrs", "hour", "hours", "ago", "b", "kb", "mb", "gb", "tb", "kb/s", "mb/s", "gb/s", "b/s",
    ];
    let bare = |w: &str| w.trim_matches(|c: char| "()[],;".contains(c)).to_lowercase();
    let unit = |w: &str| UNITS.contains(&w.trim_end_matches('.'));
    let digits = |w: &str| w.chars().any(char::is_numeric) && w.chars().all(|c| c.is_numeric() || ".,".contains(c));
    let clock = |w: &str| {
        let time = |t: &str| (2..=3).contains(&t.split(':').count()) && t.split(':').all(digits);
        w.split('/').all(time)
    };
    let all: Vec<String> = t.split_whitespace().map(bare).collect();
    let mut out = vec![];
    for (i, w) in all.iter().enumerate() {
        // "41%" and the "%41" of Turkish.
        let end = w.rfind(char::is_numeric).map_or(0, |i| i + w[i..].chars().next().map_or(0, char::len_utf8));
        let joined = digits(&w[..end]) && unit(&w[end..]) || w.strip_prefix('%').is_some_and(digits);
        let apart = digits(w) && all.get(i + 1).is_some_and(|u| unit(u));
        out.push(if clock(w) || joined || apart { "#" } else { w });
    }
    out.join(" ")
}

impl Row {
    fn of(c: &Control, all: &[Control]) -> Self {
        let (a, high) = (c.area, |a: &Area| a.bottom - a.top);
        let mid = |a: &Area| [(a.left + a.right) / 2, (a.top + a.bottom) / 2];
        let others = || all.iter().filter(|o| o.seen.runtime_id != c.seen.runtime_id);
        // The list itself, whose middle may be at this height, is no part of the row.
        let beside = others().filter(|o| (a.top..a.bottom).contains(&mid(&o.area)[1]) && high(&o.area) <= 3 * high(&a));
        let mut near: Vec<_> = others()
            .filter(|o| o.area.bottom <= a.top || o.area.top >= a.bottom)
            .filter(|o| (a.left..a.right).contains(&mid(&o.area)[0]) || (o.area.left..o.area.right).contains(&mid(&a)[0]))
            .collect();
        near.sort_by_key(|o| (mid(&o.area)[1] - mid(&a)[1]).abs());
        near.truncate(4);
        let boxes: Vec<_> = others().filter(|o| matches!(o.seen.kind, Kind::Edit | Kind::ComboBox)).map(|o| o.area).collect();
        // A web editor shows its text also as texts of its own.
        let within = |o: &Control| {
            let [x, y] = mid(&o.area);
            boxes.iter().any(|b| *b != o.area && (b.left..b.right).contains(&x) && (b.top..b.bottom).contains(&y))
        };
        let (beside, near) = (texts(beside, &within), texts(near.into_iter(), &within));
        Self { beside, near, id: c.seen.runtime_id.clone(), area: a, alone: [false; 2], single: false, serious: false }
    }
    /// Both rows say the same, as far as `how` looks. Rows that say nothing then are not the same.
    fn alike(&self, other: &Self, how: fn(&Said) -> String) -> bool {
        let said = |r: &Self| r.beside.iter().map(how).filter(|t| !t.is_empty()).collect::<Vec<_>>();
        let mine = said(self);
        !mine.is_empty() && mine == said(other)
    }
    /// One without a twin is still the same: the numbers beside it, without those that run by themselves, are all still
    /// there, and beside a serious button every word is.
    fn kept(&self, now: &Self) -> bool {
        let of = |r: &Self| r.beside.iter().map(LOOSE[1]).filter(|t| !t.is_empty()).collect::<Vec<_>>();
        let (was, now) = (of(self), of(now));
        if self.serious { was == now } else { was.iter().filter(|t| t.contains(char::is_numeric)).all(|t| now.contains(t)) }
    }
    /// The one of `fits` that was meant, else none.
    fn pick(&self, fits: &[usize], all: &[Control]) -> Option<usize> {
        if self.single {
            return fits.first().copied().filter(|&i| fits.len() == 1 && self.kept(&Row::of(&all[i], all)));
        }
        let rows: Vec<_> = fits.iter().map(|&i| (i, Row::of(&all[i], all))).collect();
        let mut same: Vec<_> = rows.iter().filter(|(_, r)| r.beside == self.beside).collect();
        if same.is_empty() {
            for (how, alone) in LOOSE.into_iter().zip(self.alone) {
                let like: Vec<_> = rows.iter().filter(|(_, r)| self.alike(r, how)).collect();
                if let [(i, r)] = like[..]
                    && alone
                    && r.id == self.id
                {
                    return Some(*i);
                }
            }
        }
        if same.len() > 1 {
            same.retain(|(_, r)| r.near == self.near);
        }
        if same.len() > 1 {
            same.retain(|(_, r)| r.id == self.id && r.area == self.area);
        }
        same.first().filter(|_| same.len() == 1).map(|r| r.0)
    }
}

/// What these controls say, a text and the cell around it only once.
fn texts<'a>(of: impl Iterator<Item = &'a Control>, within: &dyn Fn(&Control) -> bool) -> Vec<Said> {
    let mut out: Vec<Said> = of
        .flat_map(|o| {
            let filled = matches!(o.seen.kind, Kind::Edit | Kind::ComboBox | Kind::Document);
            [Some((o.seen.name.trim(), within(o))), o.value.as_deref().map(|v| (v.trim(), filled))]
        })
        .flatten()
        .filter(|(t, _)| !t.is_empty())
        .map(|(t, filled)| (t.to_string(), filled))
        .collect();
    out.dedup();
    out
}

/// How to find one control again. Names and types, never positions.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Place {
    pub kind: Kind,
    pub name: String,
    pub automation_id: String,
    /// Only for a control just read that shares its name with others.
    #[serde(skip)]
    pub row: Option<Row>,
}
impl Place {
    pub fn named(kind: Kind, name: &str) -> Self {
        Self { kind, name: name.into(), automation_id: String::new(), row: None }
    }
    /// The control `c` of the reading `all`, for the AI's own step: also one without a twin is not the same any more when
    /// a number beside it changed (the order's, or an amount), or any word beside one that asks. The person's own "click 12" is never held up by that.
    pub(crate) fn numbered(c: &Control, all: &[Control]) -> Self {
        let mut p = Self::read(c, all);
        p.row.get_or_insert_with(|| {
            // What a press on it can do, by the same rule that decides whether to ask: also where nothing asks (Full).
            let press = Step { action: Action::Press, expect: Expect::Nothing };
            let field = matches!(c.seen.kind, Kind::Edit | Kind::ComboBox | Kind::Document);
            let serious = !field && matches!(rule(&press, &c.seen), Rule::AlwaysAsk { .. } | Rule::Never { .. });
            Row { single: true, serious, ..Row::of(c, all) }
        });
        p
    }
    /// Once it was found: what its own step changes beside it is no reason to lose it later (a second look, an undo).
    pub(crate) fn found(mut self) -> Self {
        self.row = self.row.filter(|r| !r.single);
        self
    }
    /// The control `c` of the reading `all`.
    pub(crate) fn read(c: &Control, all: &[Control]) -> Self {
        let s = &c.seen;
        let mut p = Self { kind: s.kind, name: s.name.clone(), automation_id: s.automation_id.clone(), row: None };
        let twins: Vec<_> = all.iter().filter(|o| p.fits(&o.seen) && o.seen.runtime_id != s.runtime_id).collect();
        if !twins.is_empty() {
            let (mut row, twins) = (Row::of(c, all), twins.into_iter().map(|t| Row::of(t, all)).collect::<Vec<_>>());
            row.alone = LOOSE.map(|how| twins.iter().all(|t| !row.alike(t, how)));
            p.row = Some(row);
        }
        p
    }
    fn fits(&self, s: &Seen) -> bool {
        // Reads show names trimmed, and some apps end a name with a space (mstsc's "Show Options ").
        s.kind == self.kind
            && s.name.trim() == self.name.trim()
            && (self.automation_id.is_empty() || s.automation_id == self.automation_id)
    }
}

/// Where a step acts: a control found by name, a screen point, or the control with the focus.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum Where {
    Control(Place),
    Point([i32; 2]),
    Focus,
    /// The whole window, for minimise, maximise, front and close.
    Window,
}
impl Where {
    pub(crate) fn found(self) -> Self {
        if let Self::Control(p) = self { Self::Control(p.found()) } else { self }
    }
}

/// The top-level window under a screen point.
pub fn root_at(p: [i32; 2]) -> u64 {
    unsafe { GetAncestor(WindowFromPoint(POINT { x: p[0], y: p[1] }), GA_ROOT).0 as u64 }
}

type Job = Box<dyn FnOnce(Result<&Ui, ReadError>) + Send>;

/// A read lists at most this many controls (setting `limits.controls`, audit row 30). `Reader::read_counted` tells
/// when there were more.
pub static MOST_CONTROLS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(10_000);

/// The count `read_counted` gives when time, not the limit, cut the read: how many there are is not known.
pub const PART: usize = usize::MAX;
pub fn most_controls() -> usize {
    MOST_CONTROLS.load(std::sync::atomic::Ordering::Relaxed)
}
/// Workers left behind by apps that do not answer. With this many, reading is refused until one frees up.
pub const MAX_STUCK: usize = 3;

#[derive(Default)]
pub struct Reader {
    worker: Option<Sender<Job>>,
    /// Every worker still alive, including the ones left behind.
    threads: Vec<JoinHandle<()>>,
}

/// Closing the program while a worker is inside Windows' accessibility library can make
/// the program hang forever at exit. So wait for the workers, but not for a trapped one:
/// `crate::exit` deals with that case.
impl Drop for Reader {
    fn drop(&mut self) {
        self.worker = None;
        let until = Instant::now() + Duration::from_millis(1500);
        while self.threads.iter().any(|t| !t.is_finished()) && Instant::now() < until {
            thread::sleep(Duration::from_millis(2));
        }
    }
}

impl Reader {
    pub fn new() -> Self {
        Self::default()
    }

    fn start() -> (Sender<Job>, JoinHandle<()>) {
        let (send, jobs) = channel::<Job>();
        let thread = thread::spawn(move || {
            let ui = Ui::new().map_err(ReadError::from);
            // Ends when the Reader drops its sender.
            for job in jobs {
                job(ui.as_ref().map_err(Clone::clone));
            }
            let started = ui.is_ok();
            drop(ui);
            if started {
                unsafe { CoUninitialize() };
            }
        });
        (send, thread)
    }

    /// Runs `work` on the worker. If it takes too long, that worker is left behind and
    /// the next call gets a fresh one. Work that acts must check its ticket itself.
    pub fn run<T: Send + 'static>(
        &mut self,
        limit: Duration,
        work: impl FnOnce(&Ui) -> Result<T, ReadError> + Send + 'static,
    ) -> Result<T, ReadError> {
        self.run_patient(limit, &Patience::NONE, work)
    }

    /// `run`, for an app that may only be busy (a build, a game, an update): past `limit` it waits on up to
    /// `patience.most` in small steps, says so once, and ends at once on Stop.
    pub fn run_patient<T: Send + 'static>(
        &mut self,
        limit: Duration,
        patience: &Patience,
        work: impl FnOnce(&Ui) -> Result<T, ReadError> + Send + 'static,
    ) -> Result<T, ReadError> {
        let most = limit.max(patience.most);
        let (send, answer) = channel();
        let job: Job = Box::new(move |ui| {
            let _ = send.send(ui.and_then(|ui| {
                // One call may take as long as the caller waits: a busy PC made a call that answers miss one second.
                let ms = most.as_millis().clamp(1000, u32::MAX as u128) as u32;
                unsafe {
                    ui.automation.SetTransactionTimeout(ms)?;
                    ui.automation.SetConnectionTimeout(ms)?;
                }
                ui.span.set(Some(limit.mul_f32(0.8)));
                ui.fresh.take();
                work(ui)
            }));
        });
        self.threads.retain(|t| !t.is_finished());
        if self.worker.is_none() {
            // With no live worker, every thread still here is stuck in an app that does not answer.
            if self.threads.len() >= MAX_STUCK {
                return Err(ReadError::Windows(format!(
                    "{MAX_STUCK} reads are stuck on apps that do not answer, so no new read starts until one ends"
                )));
            }
            let (send, thread) = Self::start();
            self.worker = Some(send);
            self.threads.push(thread);
        }
        if self.worker.as_ref().is_none_or(|w| w.send(job).is_err()) {
            self.worker = None;
            return Err(ReadError::Windows("could not start reading".into()));
        }
        let start = Instant::now();
        let mut tell = [(limit, false), (STILL.max(limit), true)].into_iter().peekable();
        let ended = loop {
            match answer.recv_timeout(Duration::from_millis(25)) {
                Ok(r) => return r,
                Err(RecvTimeoutError::Disconnected) => break ReadError::Windows("the reading worker ended early".into()),
                Err(RecvTimeoutError::Timeout) if !(patience.allowed)() => break ReadError::Stopped,
                Err(RecvTimeoutError::Timeout) if start.elapsed() >= most => break ReadError::Frozen,
                Err(RecvTimeoutError::Timeout) => {
                    if let Some((_, still)) = tell.next_if(|(at, _)| start.elapsed() >= *at) {
                        (patience.waiting)(still);
                    }
                }
            }
        };
        self.worker = None;
        Err(ended)
    }

    pub fn read(&mut self, window: u64, limit: Duration) -> Result<Vec<Control>, ReadError> {
        self.read_counted(window, limit).map(|(c, _)| c)
    }

    /// The controls, at most `most_controls()`, and how many the window has. More than listed means the list was cut.
    pub fn read_counted(&mut self, window: u64, limit: Duration) -> Result<(Vec<Control>, usize), ReadError> {
        self.read_patient(window, limit, &Patience::NONE)
    }

    /// `read_counted`, waiting for a busy app as `run_patient` does.
    pub fn read_patient(&mut self, window: u64, limit: Duration, p: &Patience) -> Result<(Vec<Control>, usize), ReadError> {
        // r35e: a window draws and describes nothing while the screen is off, so it is turned on before a look.
        crate::awake::wake();
        self.run_patient(limit, p, move |ui| {
            ui.scan_counted(window).map(|(all, n)| (all.into_iter().map(|(c, _)| c).collect(), n))
        })
    }

    pub fn find(&mut self, window: u64, place: &Place, limit: Duration) -> Result<Control, ReadError> {
        crate::awake::wake();
        let place = place.clone();
        self.run(limit, move |ui| ui.find(window, &place).map(|(c, _)| c))
    }

    /// Read-only search, see `Ui::search`.
    pub fn search(&mut self, window: u64, ask: Search, limit: Duration) -> Result<(Vec<Hit>, bool), ReadError> {
        self.run(limit, move |ui| ui.search(window, &ask))
    }
}

/// After this long the person hears a second time that we wait, and how to end it.
const STILL: Duration = Duration::from_secs(10);

/// How long a step waits for a busy app, how a Stop reaches the wait, and how the person hears of it.
pub struct Patience<'a> {
    pub most: Duration,
    pub allowed: &'a dyn Fn() -> bool,
    /// `true` the second time, after `STILL`.
    pub waiting: &'a dyn Fn(bool),
}

impl Patience<'static> {
    pub const NONE: Self = Self { most: Duration::ZERO, allowed: &|| true, waiting: &|_| {} };
}

/// What to search for. `text`: part of a name or value, any case.
#[derive(Clone)]
pub struct Search {
    pub text: String,
    pub kind: Option<Kind>,
    /// Only inside the first container whose name holds this text.
    pub within: Option<String>,
    pub max: usize,
    /// May scroll the first match out of sight into view while this ticket holds (review 13, #6).
    pub scroll: Option<(std::sync::Arc<sc_core::session::Control>, sc_core::session::Ticket)>,
}

impl Search {
    /// Asked right before each scroll, so a Stop during a slow search moves nothing.
    fn may_scroll(&self) -> bool {
        self.scroll.as_ref().is_some_and(|(stop, t)| stop.allows(*t))
    }

    /// Runs `move_it` on what the slow `prepare` gives, only if the ticket still holds after it: a Stop that came
    /// while `prepare` waited on the app moves nothing (F-12).
    fn move_after<P>(&self, prepare: impl FnOnce() -> Option<P>, move_it: impl FnOnce(P) -> bool) -> bool {
        prepare().is_some_and(|p| self.may_scroll() && move_it(p))
    }
}

/// One search match: the control, the texts of its row, and whether it is on screen now.
#[derive(Debug, Clone)]
pub struct Hit {
    pub control: Control,
    pub cells: Vec<String>,
    pub shown: bool,
}

/// The texts of a row, at most this many, each cut to `CELL` characters.
const CELLS: usize = 12;
const CELL: usize = 200;

/// Lives on the worker thread only.
pub struct Ui {
    pub(crate) automation: IUIAutomation2,
    visible: IUIAutomationCondition,
    wanted: IUIAutomationCacheRequest,
    /// `wanted`, for the whole tree of `visible` controls at once.
    tree: IUIAutomationCacheRequest,
    /// Visits only `visible` controls, in reading order.
    walker: IUIAutomationTreeWalker,
    /// The control found last, so checking it again does not read the whole window.
    last: RefCell<Option<(u64, Place, IUIAutomationElement)>>,
    /// A browser's tab strip and page holder, so its page is known without a walk each step.
    pages: RefCell<Option<page_id::Parts>>,
    /// A read that takes longer than this from the app's first answer gives what it has, marked as part (a huge
    /// list, an app that answers slowly). Counted from the first answer, so a wait for a busy app does not cut it.
    span: std::cell::Cell<Option<Duration>>,
    /// The read `find` just made, for a look at the same window in the same moment (a serious step's texts).
    fresh: RefCell<Option<(u64, Scanned)>>,
}

/// Windows sometimes fails when two threads set up reading at the same moment (2 of 125 runs here).
static SETUP: Mutex<()> = Mutex::new(());

impl Ui {
    pub(crate) fn new() -> windows::core::Result<Self> {
        let _one_at_a_time = SETUP.lock().unwrap_or_else(|e| e.into_inner());
        unsafe {
            crate::com().ok()?;
            let automation: IUIAutomation2 = CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER)?;
            automation.SetConnectionTimeout(1000)?;
            automation.SetTransactionTimeout(1000)?;
            let on_screen = automation.CreatePropertyCondition(UIA_IsOffscreenPropertyId, &false.into())?;
            let visible = automation.CreateAndCondition(&automation.ControlViewCondition()?, &on_screen)?;
            let wanted = automation.CreateCacheRequest()?;
            for p in [
                UIA_NamePropertyId,
                UIA_ControlTypePropertyId,
                UIA_AutomationIdPropertyId,
                UIA_IsPasswordPropertyId,
                UIA_IsEnabledPropertyId,
                UIA_BoundingRectanglePropertyId,
                UIA_ProcessIdPropertyId,
                UIA_RuntimeIdPropertyId,
                UIA_ToggleToggleStatePropertyId,
                UIA_IsTogglePatternAvailablePropertyId,
                UIA_SelectionItemIsSelectedPropertyId,
                UIA_IsInvokePatternAvailablePropertyId,
                UIA_IsValuePatternAvailablePropertyId,
                UIA_ValueIsReadOnlyPropertyId,
                UIA_ValueValuePropertyId,
                UIA_FrameworkIdPropertyId,
                UIA_HeadingLevelPropertyId,
            ] {
                wanted.AddProperty(p)?;
            }
            let tree = wanted.Clone()?;
            tree.SetTreeScope(TreeScope_Subtree)?;
            tree.SetTreeFilter(&visible)?;
            let walker = automation.CreateTreeWalker(&visible)?;
            Ok(Self {
                automation,
                visible,
                wanted,
                tree,
                walker,
                last: RefCell::default(),
                pages: RefCell::default(),
                span: Default::default(),
                fresh: RefCell::default(),
            })
        }
    }

    pub fn controls(&self, window: u64) -> Result<Vec<Control>, ReadError> {
        Ok(self.scan(window)?.into_iter().map(|(c, _)| c).collect())
    }

    /// The whole window: the read `find` made a moment ago in this same job (one moment, read once), else a read
    /// that time never cuts. What a serious step shows the person and checks again must not depend on how fast the
    /// app answered.
    pub(crate) fn scan_now(&self, window: u64) -> Result<Vec<(Control, IUIAutomationElement)>, ReadError> {
        self.read_whole(window)?;
        Ok(self.fresh.borrow().as_ref().map(|(_, all)| all.clone()).unwrap_or_default())
    }

    /// `scan_now`, kept for the next look in this same job.
    fn read_whole(&self, window: u64) -> Result<(), ReadError> {
        if self.fresh.borrow().as_ref().is_none_or(|(w, _)| *w != window) {
            let span = self.span.take();
            let all = self.scan(window);
            self.span.set(span);
            self.fresh.replace(Some((window, all?)));
        }
        Ok(())
    }

    pub(crate) fn scan(&self, window: u64) -> Result<Vec<(Control, IUIAutomationElement)>, ReadError> {
        self.scan_counted(window).map(|(all, _)| all)
    }

    /// At most `most_controls()` controls, and how many the window has.
    fn scan_counted(&self, window: u64) -> Result<(Vec<(Control, IUIAutomationElement)>, usize), ReadError> {
        let exists = || unsafe { IsWindow(Some(HWND(window as *mut _))) }.as_bool();
        if !exists() {
            return Err(ReadError::Gone);
        }
        // A window that closes while we read gives many different errors. All of them mean "gone".
        self.scan_open(window).map_err(|e| if exists() { e } else { ReadError::Gone })
    }

    /// One call to the app. `None`: there is no such element. A failed call is an error, never a shorter list.
    fn ask<T>(&self, call: impl Fn() -> windows::core::Result<T>) -> Result<Option<T>, ReadError> {
        match call() {
            Ok(v) => Ok(Some(v)),
            Err(e) if e.code().is_ok() => Ok(None),
            Err(e) => Err(e.into()),
        }
    }

    fn scan_open(&self, window: u64) -> Result<(Vec<(Control, IUIAutomationElement)>, usize), ReadError> {
        let hwnd = HWND(window as *mut _);
        let (title, class) = (window_title(window), window_class(window));
        let mut programs = HashMap::new();
        // Walks in reading order and stops at the limit (review 3, point 19). Apps that answer for themselves
        // (web pages, new Windows apps, Explorer) give the whole visible tree in one call, about half the time of
        // asking control by control. Classic Windows controls are asked one by one, so a huge list stops at the limit.
        let (mut listed, mut ids, mut until) = (vec![], HashSet::new(), None);
        // An open menu lives in its own pop-up window (Explorer's View menu, a classic menu): read it after the window.
        for (n, hwnd) in std::iter::once(hwnd).chain(popups(window).into_iter().map(|p| HWND(p as *mut _))).enumerate() {
            // Its controls belong to the app's window; only the kind of reading follows the pop-up's class.
            let here = if n == 0 { class.clone() } else { window_class(hwnd.0 as u64) };
            let Some(root) = self.ask(|| unsafe { self.automation.ElementFromHandleBuildCache(hwnd, &self.wanted) })? else {
                if n == 0 {
                    return Err(ReadError::Gone);
                }
                continue;
            };
            until = until.or_else(|| self.span.get().map(|s| Instant::now() + s));
            unsafe {
                let own = |e: &IUIAutomationElement| e.CachedFrameworkId().is_ok_and(|f| f != "Win32");
                // Browsers, Electron apps, Explorer, Paint and Store apps call themselves Win32 at the top but answer for their content.
                let framed = here.starts_with("Chrome_WidgetWin")
                    || ["MozillaWindowClass", "CabinetWClass", "MSPaintApp", "ApplicationFrameWindow"].contains(&here.as_str());
                let whole = framed || own(&root);
                let root = if whole { self.ask(|| root.BuildUpdatedCache(&self.tree))?.ok_or(ReadError::Gone)? } else { root };
                // The window itself, like a subtree search, but never its siblings: other windows.
                let mut next = vec![root.clone()];
                let shown = self.ask(|| root.FindFirstBuildCache(TreeScope_Element, &self.visible, &self.wanted))?.is_some();
                while let Some(e) = next.pop() {
                    if listed.len() == most_controls() {
                        return Ok((listed, most_controls() + 1));
                    }
                    // Out of time with something to show: that part, said as a part, never "not there".
                    if !listed.is_empty() && until.is_some_and(|u| Instant::now() > u) {
                        return Ok((listed, PART));
                    }
                    if !whole && e != root {
                        next.extend(self.ask(|| self.walker.GetNextSiblingElementBuildCache(&e, &self.wanted))?);
                    }
                    // Scroll bar parts and the title bar's buttons and system menu have fixed commands,
                    // and small models press them by mistake.
                    let parts = e.CachedControlType()?;
                    if parts == UIA_ScrollBarControlTypeId || parts == UIA_TitleBarControlTypeId {
                    } else if !whole {
                        next.extend(self.ask(|| self.walker.GetFirstChildElementBuildCache(&e, &self.wanted))?);
                    } else if let Ok(children) = e.GetCachedChildren() {
                        let n = children.Length()?;
                        next.extend((0..n).rev().filter_map(|i| children.GetElement(i).ok()));
                    }
                    if !shown && e == root {
                        continue;
                    }
                    let c = control(&e, window, &title, &class, &mut programs)?;
                    if first_time(&mut ids, &c.seen.runtime_id) {
                        listed.push((c, e));
                    }
                }
            }
        }
        let n = listed.len();
        Ok((listed, n))
    }

    /// Every control in the window, out of sight too, whose name or value holds `ask.text`, at most
    /// `ask.max`, and whether there were more. Virtual lists are asked for an exact name as well.
    pub(crate) fn search(&self, window: u64, ask: &Search) -> Result<(Vec<Hit>, bool), ReadError> {
        if !unsafe { IsWindow(Some(HWND(window as *mut _))) }.as_bool() {
            return Err(ReadError::Gone);
        }
        let (title, class) = (window_title(window), window_class(window));
        let mut programs = HashMap::new();
        unsafe {
            let a = &self.automation;
            let flags = PropertyConditionFlags(PropertyConditionFlags_IgnoreCase.0 | PropertyConditionFlags_MatchSubstring.0);
            let holds = |id, text: &str| a.CreatePropertyConditionEx(id, &BSTR::from(text).into(), flags);
            let text =
                a.CreateOrCondition(&holds(UIA_NamePropertyId, &ask.text)?, &holds(UIA_ValueValuePropertyId, &ask.text)?)?;
            let wanted = a.CreateAndCondition(&a.ControlViewCondition()?, &text)?;
            let mut scope = a.ElementFromHandle(HWND(window as *mut _))?;
            if let Some(within) = &ask.within {
                let named = a.CreateAndCondition(&a.ControlViewCondition()?, &holds(UIA_NamePropertyId, within)?)?;
                // A container, not its label: the first named control that holds others.
                let (all, any) = (scope.FindAll(TreeScope_Descendants, &named)?, a.ControlViewCondition()?);
                scope = (0..all.Length()?)
                    .filter_map(|i| all.GetElement(i).ok())
                    .find(|e| e.FindFirst(TreeScope_Children, &any).is_ok())
                    .ok_or(ReadError::NotFound)?;
            }
            let all = scope.FindAllBuildCache(TreeScope_Descendants, &wanted, &self.wanted)?;
            let mut found: Vec<IUIAutomationElement> = (0..all.Length()?).filter_map(|i| all.GetElement(i).ok()).collect();
            // Virtual lists hold only the rows near the view; they can still be asked for one by its exact name.
            let lists = a.CreatePropertyCondition(UIA_IsItemContainerPatternAvailablePropertyId, &true.into())?;
            if let Ok(lists) = scope.FindAll(TreeScope_Subtree, &lists) {
                for i in 0..lists.Length()? {
                    let Ok(list) = lists
                        .GetElement(i)
                        .and_then(|l| l.GetCurrentPatternAs::<IUIAutomationItemContainerPattern>(UIA_ItemContainerPatternId))
                    else {
                        continue;
                    };
                    let Ok(item) = list.FindItemByProperty(None, UIA_NamePropertyId, &BSTR::from(ask.text.as_str()).into())
                    else {
                        continue;
                    };
                    if found.iter().any(|f| a.CompareElements(f, &item).is_ok_and(|b| b.as_bool())) {
                        continue;
                    }
                    ask.move_after(
                        || item.GetCurrentPatternAs::<IUIAutomationVirtualizedItemPattern>(UIA_VirtualizedItemPatternId).ok(),
                        |v| v.Realize().is_ok(),
                    );
                    found.extend(item.BuildUpdatedCache(&self.wanted).ok());
                }
            }
            let (mut hits, mut more, mut scrolled) = (vec![], false, false);
            for e in found {
                let Ok(c) = control(&e, window, &title, &class, &mut programs) else { continue };
                // A password box never matches by what is in it, nor a link by its address: nobody sees that, and
                // "?people=Max" in every link of a page took all the places before the row of Max (28 Dec).
                let named = c.seen.name.to_lowercase().contains(&ask.text.to_lowercase());
                if ask.kind.is_some_and(|k| k != c.seen.kind) || ((c.seen.password || c.seen.kind == Kind::Link) && !named) {
                    continue;
                }
                let cells = self.cells(&e).unwrap_or_default();
                // A row's cells match too: one match per row.
                if !cells.is_empty() && hits.iter().any(|h: &Hit| h.cells == cells) {
                    continue;
                }
                if hits.len() == ask.max {
                    more = true;
                    break;
                }
                let mut shown = !e.CurrentIsOffscreen()?.as_bool();
                if !shown && !scrolled && ask.may_scroll() {
                    scrolled = true;
                    let p = || e.GetCurrentPatternAs::<IUIAutomationScrollItemPattern>(UIA_ScrollItemPatternId).ok();
                    if ask.move_after(p, |p| p.ScrollIntoView().is_ok()) {
                        let until = Instant::now() + Duration::from_millis(600);
                        while !shown && Instant::now() < until {
                            thread::sleep(Duration::from_millis(20));
                            shown = !e.CurrentIsOffscreen()?.as_bool();
                        }
                    }
                }
                hits.push(Hit { control: c, cells, shown });
            }
            Ok((hits, more))
        }
    }

    /// The texts of the row a control is in: its own parts when it has several (a table row), else
    /// the parts of the row-like control holding it, two levels up at most (a cell, or the text in a cell).
    /// A list, table or window is never a row, so a plain list item has no cells.
    fn cells(&self, e: &IUIAutomationElement) -> windows::core::Result<Vec<String>> {
        let row_like = [
            UIA_DataItemControlTypeId,
            UIA_ListItemControlTypeId,
            UIA_TreeItemControlTypeId,
            UIA_CustomControlTypeId,
            UIA_GroupControlTypeId,
            UIA_TextControlTypeId,
        ];
        unsafe {
            let any = self.automation.ControlViewCondition()?;
            let walker = self.automation.ControlViewWalker()?;
            let mut at = e.clone();
            for _ in 0..3 {
                if !row_like.contains(&at.CurrentControlType()?) {
                    break;
                }
                let parts = at.FindAllBuildCache(TreeScope_Children, &any, &self.wanted)?;
                if parts.Length()? >= 2 {
                    let mut out = vec![];
                    for i in 0..parts.Length()?.min(CELLS as i32) {
                        let p = parts.GetElement(i)?;
                        let name = String::from_utf16_lossy(&p.CachedName()?);
                        let value = (!p.CachedIsPassword()?.as_bool())
                            .then(|| p.GetCachedPropertyValue(UIA_ValueValuePropertyId).ok())
                            .flatten()
                            .and_then(|v| BSTR::try_from(&v).ok())
                            .map(|b| String::from_utf16_lossy(&b))
                            .unwrap_or_default();
                        let t = if name.is_empty() { value } else { name };
                        if !t.is_empty() {
                            out.push(t.chars().take(CELL).collect());
                        }
                    }
                    return Ok(out);
                }
                at = walker.GetParentElement(&at)?;
            }
            Ok(vec![])
        }
    }

    /// The folder a File Explorer window shows, as the shell itself lists it. A window with tabs lists
    /// each tab; then the one whose folder name is in the title (the tab in view).
    pub(crate) fn folder_of(&self, window: u64) -> Option<std::path::PathBuf> {
        use windows::Win32::UI::Shell::{IShellWindows, IWebBrowser2, PathCreateFromUrlW, ShellWindows};
        use windows::core::Interface;
        let title = window_title(window);
        let mut found = vec![];
        unsafe {
            let all: IShellWindows = CoCreateInstance(&ShellWindows, None, windows::Win32::System::Com::CLSCTX_ALL).ok()?;
            for i in 0..all.Count().ok()? {
                let Ok(b) = all.Item(&i.into()).and_then(|d| d.cast::<IWebBrowser2>()) else { continue };
                if b.HWND().ok()?.0 as u64 != window {
                    continue;
                }
                let url = b.LocationURL().ok()?;
                let (mut path, mut n) = ([0u16; 1024], 1024u32);
                if PathCreateFromUrlW(&url, PWSTR(path.as_mut_ptr()), &mut n, 0).is_ok() {
                    found.push(std::path::PathBuf::from(String::from_utf16_lossy(&path[..n as usize])));
                }
            }
        }
        if found.len() > 1 {
            found.retain(|p| p.file_name().is_some_and(|f| title.starts_with(&*f.to_string_lossy())));
        }
        match &found[..] {
            [one] if one.is_absolute() && one.is_dir() => Some(one.clone()),
            _ => None,
        }
    }

    /// Finds the control at a place, a point, or with the focus.
    pub(crate) fn locate(&self, window: u64, at: &Where) -> Result<(Control, IUIAutomationElement), ReadError> {
        let e = match at {
            Where::Control(place) => return self.find(window, place),
            Where::Point(p) => {
                if root_at(*p) != window {
                    return Err(ReadError::Outside);
                }
                self.at_point(*p)?
            }
            Where::Window => unsafe { self.automation.ElementFromHandleBuildCache(HWND(window as *mut _), &self.wanted)? },
            Where::Focus => {
                if unsafe { GetForegroundWindow() }.0 as u64 != window {
                    return Err(ReadError::NotInFront);
                }
                let e = unsafe { self.automation.GetFocusedElementBuildCache(&self.wanted)? };
                let pid = unsafe { e.CachedProcessId()? } as u32;
                // 0: Windows did not say whose it is (Windows Sandbox, see `control`), and this window is in front.
                if pid != 0 && pid != window_process(window) && !hosts(window, pid) {
                    return Err(ReadError::NotInFront);
                }
                e
            }
        };
        let c = control(&e, window, &window_title(window), &window_class(window), &mut HashMap::new())?;
        Ok((c, e))
    }

    /// What gets a click at `p`: Windows' own answer names the window. UI Automation may name another program's
    /// layer that lets clicks through (a game's or recorder's overlay); then the window itself is asked.
    fn at_point(&self, p: [i32; 2]) -> Result<IUIAutomationElement, ReadError> {
        let at = POINT { x: p[0], y: p[1] };
        let hit = unsafe { WindowFromPoint(at) };
        let gets = window_process(hit.0 as u64);
        if let Ok(e) = unsafe { self.automation.ElementFromPointBuildCache(at, &self.wanted) } {
            let pid = unsafe { e.CachedProcessId()? } as u32;
            if of_the_window(pid, gets, || hosts(hit.0 as u64, pid)) {
                return Ok(e);
            }
        }
        self.under(hit, p)
    }

    /// The deepest control of window `hit` at a point, else the window itself.
    fn under(&self, hit: HWND, p: [i32; 2]) -> Result<IUIAutomationElement, ReadError> {
        unsafe {
            let mut e = self.automation.ElementFromHandleBuildCache(hit, &self.wanted)?;
            // A password box counts wherever it is in the tree: a page may place it outside its parent's area.
            let secret = self.automation.CreatePropertyCondition(UIA_IsPasswordPropertyId, &true.into())?;
            let secret = self.automation.CreateAndCondition(&self.visible, &secret)?;
            if let Some(box_) = self.last_at(&e, TreeScope_Subtree, &secret, p)? {
                return Ok(box_);
            }
            // shortcut: the last of overlapping siblings is taken as the upper one; ask the app's own hit test if that misnames.
            while let Some(inner) = self.last_at(&e, TreeScope_Children, &self.visible, p)? {
                e = inner;
            }
            Ok(e)
        }
    }

    fn last_at(
        &self,
        from: &IUIAutomationElement,
        scope: TreeScope,
        which: &IUIAutomationCondition,
        p: [i32; 2],
    ) -> Result<Option<IUIAutomationElement>, ReadError> {
        unsafe {
            let Some(all) = self.ask(|| from.FindAllBuildCache(scope, which, &self.wanted))? else { return Ok(None) };
            for i in (0..all.Length()?).rev() {
                let e = all.GetElement(i)?;
                let r = e.CachedBoundingRectangle()?;
                if (r.left..r.right).contains(&p[0]) && (r.top..r.bottom).contains(&p[1]) {
                    return Ok(Some(e));
                }
            }
            Ok(None)
        }
    }

    /// The option of a drop-down with exactly this name, also while the list is closed. When it has none, the names
    /// of the options it has, at most 30, read while the list was open.
    pub(crate) fn option(&self, combo: &IUIAutomationElement, name: &str) -> Result<IUIAutomationElement, Vec<String>> {
        unsafe {
            let (Ok(named), Ok(item)) = (
                self.automation.CreatePropertyCondition(UIA_NamePropertyId, &BSTR::from(name).into()),
                self.automation.CreatePropertyCondition(UIA_ControlTypePropertyId, &UIA_ListItemControlTypeId.0.into()),
            ) else {
                return Err(vec![]);
            };
            let Ok(both) = self.automation.CreateAndCondition(&named, &item) else { return Err(vec![]) };
            if let Ok(o) = combo.FindFirst(TreeScope_Descendants, &both) {
                return Ok(o);
            }
            let names = || -> Vec<String> {
                let Ok(all) = combo.FindAll(TreeScope_Descendants, &item) else { return vec![] };
                let mut out: Vec<String> = (0..all.Length().unwrap_or(0))
                    .filter_map(|i| all.GetElement(i).and_then(|e| e.CurrentName()).ok())
                    .map(|n| String::from_utf16_lossy(&n).trim().to_string())
                    .filter(|n| !n.is_empty())
                    .collect();
                out.dedup();
                out.truncate(30);
                out
            };
            // A web page's drop-down (Edge, Chrome) shows its options only while open (scoreboard: half of all
            // choices fell back to typing). Open it to look; it stays open for the choice, which closes it.
            let Ok(list) = combo.GetCurrentPatternAs::<IUIAutomationExpandCollapsePattern>(UIA_ExpandCollapsePatternId) else {
                return Err(names());
            };
            if list.Expand().is_err() {
                return Err(names());
            }
            // The options arrive a moment after it opens.
            let until = std::time::Instant::now() + std::time::Duration::from_millis(600);
            loop {
                match combo.FindFirst(TreeScope_Descendants, &both) {
                    Ok(o) => return Ok(o),
                    Err(_) if std::time::Instant::now() < until => std::thread::sleep(std::time::Duration::from_millis(15)),
                    Err(_) => break,
                }
            }
            let n = names();
            let _ = list.Collapse();
            Err(n)
        }
    }

    /// Can text be typed into this drop-down? A classic one only with a text box inside (a list-only one may still say
    /// its value can be written); others say so themselves.
    pub(crate) fn takes_typing(&self, combo: &IUIAutomationElement) -> bool {
        unsafe {
            if combo.CurrentFrameworkId().is_ok_and(|f| f == "Win32") {
                let edit = self.automation.CreatePropertyCondition(UIA_ControlTypePropertyId, &UIA_EditControlTypeId.0.into());
                return edit.and_then(|c| combo.FindFirst(TreeScope_Children, &c)).is_ok();
            }
            combo
                .GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId)
                .is_ok_and(|v| v.CurrentIsReadOnly().is_ok_and(|r| !r.as_bool()))
        }
    }

    /// The day, month and year parts of a web date field, in the order shown: ("day", part), ...
    // shortcut: the part names are Edge's English ones ("Day Birthday"); other languages fall back to one text.
    pub(crate) fn date_parts(&self, field: &IUIAutomationElement) -> Option<Vec<(&'static str, IUIAutomationElement)>> {
        let any = unsafe { self.automation.CreateTrueCondition().ok()? };
        // A plain field has no children. A date field's parts reach UI Automation a moment after the first look.
        unsafe { field.FindFirst(TreeScope_Children, &any) }.ok()?;
        let until = std::time::Instant::now() + std::time::Duration::from_millis(300);
        loop {
            let all = unsafe { field.FindAll(TreeScope_Descendants, &any).ok()? };
            let mut out = vec![];
            for i in 0..unsafe { all.Length().ok()? } {
                let e = unsafe { all.GetElement(i).ok()? };
                let name = String::from_utf16_lossy(&unsafe { e.CurrentName().ok()? }).to_lowercase();
                if let Some(p) = ["day", "month", "year"].into_iter().find(|p| name.starts_with(&format!("{p} "))) {
                    out.push((p, e));
                }
            }
            if out.len() == 3 {
                return Some(out);
            }
            if std::time::Instant::now() >= until {
                return None;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
    }

    /// The text of a control: its own, or that of the page or document it is in.
    pub(crate) fn text_pattern(&self, e: &IUIAutomationElement) -> Option<IUIAutomationTextPattern> {
        unsafe {
            let walker = self.automation.ControlViewWalker().ok()?;
            let mut at = e.clone();
            for _ in 0..12 {
                if let Ok(p) = at.GetCurrentPatternAs::<IUIAutomationTextPattern>(UIA_TextPatternId) {
                    return Some(p);
                }
                at = walker.GetParentElement(&at).ok()?;
            }
            None
        }
    }

    /// Does this control have the keyboard focus?
    pub(crate) fn has_focus(&self, e: &IUIAutomationElement) -> bool {
        unsafe { self.automation.GetFocusedElement().and_then(|f| self.automation.CompareElements(&f, e)) }
            .is_ok_and(|b| b.as_bool())
    }

    /// The number of the control with the keys, while `window` is in front.
    pub(crate) fn focused_in(&self, window: u64) -> Option<Vec<i32>> {
        if unsafe { GetForegroundWindow() }.0 as u64 != window {
            return None;
        }
        unsafe { runtime_id(&self.automation.GetFocusedElement().ok()?).ok() }
    }

    /// Is a password field focused anywhere right now? When Windows will not say, assume yes.
    pub(crate) fn focused_password(&self) -> Result<bool, ReadError> {
        let e = unsafe { self.automation.GetFocusedElement() };
        Ok(e.map(|e| unsafe { e.CurrentIsPassword() }.map(|b| b.as_bool()).unwrap_or(true)).unwrap_or(false))
    }

    /// The headings right now, from one read with whatever else this job looks at in the window next.
    pub(crate) fn headings_now(&self, window: u64) -> Vec<String> {
        let _ = self.read_whole(window);
        self.headings_found(window).unwrap_or_else(|| self.headings(window))
    }

    /// The part of the window a box stands in: the first thing around it at least half as high as the window (a chat's
    /// column, without the lists beside it). None: only the window itself is.
    pub(crate) fn column_of(&self, window: u64, e: &IUIAutomationElement) -> Option<IUIAutomationElement> {
        unsafe {
            let root = self.automation.ElementFromHandle(HWND(window as *mut _)).ok()?;
            let high = |r: RECT| r.bottom - r.top;
            let half = high(root.CurrentBoundingRectangle().ok()?) / 2;
            let mut e = e.clone();
            for _ in 0..30 {
                e = self.walker.GetParentElement(&e).ok()?;
                if self.automation.CompareElements(&e, &root).ok()?.as_bool() {
                    return None;
                }
                if high(e.CurrentBoundingRectangle().ok()?) >= half {
                    return Some(e);
                }
            }
            None
        }
    }

    /// Everything in sight in one part of a window, with its name and place, in reading order, from one call.
    pub(crate) fn names_under(
        &self,
        part: &IUIAutomationElement,
    ) -> windows::core::Result<Vec<(String, Area, IUIAutomationElement)>> {
        let (mut out, mut next) = (vec![], vec![unsafe { part.BuildUpdatedCache(&self.tree)? }]);
        while let Some(e) = next.pop() {
            unsafe {
                let r = e.CachedBoundingRectangle()?;
                let area = Area { left: r.left, top: r.top, right: r.right, bottom: r.bottom };
                if let Ok(c) = e.GetCachedChildren() {
                    next.extend((0..c.Length()?).rev().filter_map(|i| c.GetElement(i).ok()));
                }
                out.push((String::from_utf16_lossy(&e.CachedName()?), area, e));
            }
        }
        Ok(out)
    }

    /// The names of all controls of this kind in that same read.
    pub(crate) fn names_found(&self, window: u64, kind: Kind) -> Vec<String> {
        let fresh = self.fresh.borrow();
        let all = fresh.iter().filter(|(w, _)| *w == window).flat_map(|(_, all)| all);
        all.filter(|(c, _)| c.seen.kind == kind).map(|(c, _)| c.seen.name.clone()).collect()
    }

    /// The headings in the read `find` just made in this same job, so a press reads its window once. None: no whole read.
    pub(crate) fn headings_found(&self, window: u64) -> Option<Vec<String>> {
        let fresh = self.fresh.borrow();
        // A read that stopped at the limit may lack some.
        let (_, all) = fresh.as_ref().filter(|(w, all)| *w == window && all.len() < most_controls())?;
        Some(all.iter().filter(|(_, e)| heading(e)).map(|(c, _)| c.seen.name.clone()).collect())
    }

    /// The names of all that stands in lists in that same read.
    pub(crate) fn listed_found(&self, window: u64) -> Option<HashSet<String>> {
        let fresh = self.fresh.borrow();
        let (_, all) = fresh.as_ref().filter(|(w, all)| *w == window && all.len() < most_controls())?;
        Some(all.iter().filter(|(c, e)| !c.seen.name.is_empty() && listed(e)).map(|(c, _)| c.seen.name.clone()).collect())
    }

    /// The headings a page shows ("N1E6" over an open chat). Programs that mark none give none.
    pub(crate) fn headings(&self, window: u64) -> Vec<String> {
        // In sight only, as in `headings_found`: the two are compared.
        let all = unsafe { self.automation.ElementFromHandle(HWND(window as *mut _)) }.and_then(|page| self.names_under(&page));
        all.unwrap_or_default().into_iter().filter(|(_, _, e)| heading(e)).map(|(n, ..)| n).collect()
    }

    /// A fresh look at the control that `locate` just returned.
    pub(crate) fn look_again_at(&self, window: u64, at: &Where) -> Result<(Control, IUIAutomationElement), ReadError> {
        match at {
            Where::Control(place) => self.look_again(window, place),
            _ => self.locate(window, at),
        }
    }

    /// A fresh look at the control that `find` just returned.
    pub(crate) fn look_again(&self, window: u64, place: &Place) -> Result<(Control, IUIAutomationElement), ReadError> {
        let last = self.last.take().filter(|(w, p, _)| *w == window && p == place);
        let Some((_, _, e)) = last else { return self.find(window, place) };
        let fresh = unsafe { e.BuildUpdatedCache(&self.wanted)? };
        let (title, class) = (window_title(window), window_class(window));
        let control = control(&fresh, window, &title, &class, &mut HashMap::new())?;
        if !unsafe { e.CurrentIsOffscreen()? }.as_bool() { Ok((control, fresh)) } else { Err(ReadError::NotFound) }
    }

    pub(crate) fn find(&self, window: u64, place: &Place) -> Result<(Control, IUIAutomationElement), ReadError> {
        match self.find_shown(window, place) {
            // Out of sight on a long page: scroll it into view, then look again.
            Err(ReadError::NotFound) if self.scroll_to(window, place)? => {
                let until = Instant::now() + Duration::from_millis(600);
                loop {
                    match self.find_shown(window, place) {
                        Err(ReadError::NotFound) if Instant::now() < until => thread::sleep(Duration::from_millis(20)),
                        r => return r,
                    }
                }
            }
            r => r,
        }
    }

    /// Scrolls the one hidden control that fits `place` into view. False when there is not exactly one.
    fn scroll_to(&self, window: u64, place: &Place) -> Result<bool, ReadError> {
        unsafe {
            let named = self.automation.CreatePropertyCondition(UIA_NamePropertyId, &BSTR::from(place.name.as_str()).into())?;
            let wanted = self.automation.CreateAndCondition(&self.automation.ControlViewCondition()?, &named)?;
            let root = self.automation.ElementFromHandle(HWND(window as *mut _))?;
            let all = root.FindAllBuildCache(TreeScope_Descendants, &wanted, &self.wanted)?;
            let (title, class) = (window_title(window), window_class(window));
            let mut fits = (0..all.Length()?)
                .filter_map(|i| all.GetElement(i).ok())
                .filter(|e| control(e, window, &title, &class, &mut HashMap::new()).is_ok_and(|c| place.fits(&c.seen)));
            let (Some(e), None) = (fits.next(), fits.next()) else { return Ok(false) };
            let Ok(p) = e.GetCurrentPatternAs::<IUIAutomationScrollItemPattern>(UIA_ScrollItemPatternId) else {
                return Ok(false);
            };
            Ok(p.ScrollIntoView().is_ok())
        }
    }

    fn find_shown(&self, window: u64, place: &Place) -> Result<(Control, IUIAutomationElement), ReadError> {
        let (all, total) = self.scan_counted(window)?;
        self.fresh.replace((total != PART).then(|| (window, all.clone())));
        let part = total > all.len();
        let mut fits: Vec<_> = match &place.row {
            None => all.into_iter().filter(|(c, _)| place.fits(&c.seen)).collect(),
            Some(row) => {
                let list: Vec<Control> = all.iter().map(|(c, _)| c.clone()).collect();
                let fits: Vec<usize> = (0..list.len()).filter(|&i| place.fits(&list[i].seen)).collect();
                match row.pick(&fits, &list) {
                    Some(i) => all.into_iter().skip(i).take(1).collect(),
                    None if fits.is_empty() => vec![],
                    None if row.single && fits.len() > 1 => return Err(ReadError::Several(fits.len())),
                    None => return Err(ReadError::Moved),
                }
            }
        };
        match fits.len() {
            0 if part => Err(ReadError::NotInPart),
            0 => Err(ReadError::NotFound),
            1 => {
                let found = fits.remove(0);
                self.last.replace(Some((window, place.clone(), found.1.clone())));
                Ok(found)
            }
            n => Err(ReadError::Several(n)),
        }
    }
}

/// A heading of the page. Not one in a list: chat apps mark who wrote each message as a heading (Discord), and a name
/// there does not say whose chat it is.
pub(crate) fn heading(e: &IUIAutomationElement) -> bool {
    let level = unsafe { e.GetCachedPropertyValue(UIA_HeadingLevelPropertyId) };
    level.is_ok_and(|v| i32::try_from(&v).is_ok_and(|l| l != 0 && l != HeadingLevel_None.0)) && !listed(e)
}
/// It is a list or a row, or stands in one, as far up as the read it came from goes.
// shortcut: messages that are neither list items nor rows of a grid (role "log" or "feed") count as the page itself.
pub(crate) fn listed(e: &IUIAutomationElement) -> bool {
    const LISTS: [UIA_CONTROLTYPE_ID; 4] =
        [UIA_ListControlTypeId, UIA_ListItemControlTypeId, UIA_DataGridControlTypeId, UIA_DataItemControlTypeId];
    let up = |e: &IUIAutomationElement| unsafe { e.GetCachedParent() }.ok();
    std::iter::successors(Some(e.clone()), up).any(|e| unsafe { e.CachedControlType() }.is_ok_and(|t| LISTS.contains(&t)))
}

type Programs = HashMap<u32, (String, bool)>;
type Scanned = Vec<(Control, IUIAutomationElement)>;

/// Turns one cached Windows element into our own description.
fn control(
    e: &IUIAutomationElement,
    window: u64,
    title: &str,
    class: &str,
    programs: &mut Programs,
) -> windows::core::Result<Control> {
    unsafe {
        // r42: in Windows Sandbox every control says program 0. The window's own program is known then.
        let process = Some(e.CachedProcessId()? as u32).filter(|p| *p != 0).unwrap_or_else(|| window_process(window));
        let (program, administrator) = programs.entry(process).or_insert_with(|| program_of(process)).clone();
        let flag = |id| e.GetCachedPropertyValue(id).is_ok_and(|v| bool::try_from(&v).unwrap_or(false));
        let r: RECT = e.CachedBoundingRectangle()?;
        let on = flag(UIA_IsTogglePatternAvailablePropertyId)
            .then(|| e.GetCachedPropertyValue(UIA_ToggleToggleStatePropertyId).ok())
            .flatten()
            .and_then(|v| i32::try_from(&v).ok())
            .map(|v| v == ToggleState_On.0)
            // A tab says whether it is the one shown, so a task can tell its page from another (review 7 #1).
            .or_else(|| {
                (e.CachedControlType().ok() == Some(UIA_TabItemControlTypeId))
                    .then(|| flag(UIA_SelectionItemIsSelectedPropertyId))
            });
        let can_write = flag(UIA_IsValuePatternAvailablePropertyId) && !flag(UIA_ValueIsReadOnlyPropertyId);
        Ok(Control {
            seen: Seen {
                program,
                process,
                window,
                window_title: title.into(),
                window_class: class.into(),
                // A web page's number field is a spinner that takes text.
                kind: match e.CachedControlType()? {
                    t if t == UIA_SpinnerControlTypeId && can_write => Kind::Edit,
                    t => kind(t),
                },
                name: String::from_utf16_lossy(&e.CachedName()?),
                automation_id: String::from_utf16_lossy(&e.CachedAutomationId()?),
                runtime_id: runtime_id(e)?,
                password: e.CachedIsPassword()?.as_bool(),
                administrator,
                in_start_menu: false,
            },
            area: Area { left: r.left, top: r.top, right: r.right, bottom: r.bottom },
            enabled: e.CachedIsEnabled()?.as_bool(),
            on,
            can_press: flag(UIA_IsInvokePatternAvailablePropertyId),
            can_write,
            value: match e.CachedIsPassword()?.as_bool() {
                true => None,
                false => e
                    .GetCachedPropertyValue(UIA_ValueValuePropertyId)
                    .ok()
                    .and_then(|v| BSTR::try_from(&v).ok())
                    .map(|b| String::from_utf16_lossy(&b).chars().take(VALUE_MAX).collect::<String>())
                    // An empty box is known to be empty only when it can be written; otherwise Windows just did not say.
                    .filter(|v| !v.is_empty() || can_write),
            },
            picture: false,
        })
    }
}

fn kind(id: UIA_CONTROLTYPE_ID) -> Kind {
    match id {
        x if x == UIA_ButtonControlTypeId || x == UIA_SplitButtonControlTypeId => Kind::Button,
        x if x == UIA_CheckBoxControlTypeId => Kind::CheckBox,
        x if x == UIA_ComboBoxControlTypeId => Kind::ComboBox,
        x if x == UIA_DocumentControlTypeId => Kind::Document,
        x if x == UIA_EditControlTypeId => Kind::Edit,
        x if x == UIA_HyperlinkControlTypeId => Kind::Link,
        x if x == UIA_ListItemControlTypeId || x == UIA_DataItemControlTypeId => Kind::ListItem,
        x if x == UIA_MenuItemControlTypeId => Kind::MenuItem,
        x if x == UIA_RadioButtonControlTypeId => Kind::RadioButton,
        x if x == UIA_TabItemControlTypeId => Kind::Tab,
        x if x == UIA_TreeItemControlTypeId => Kind::TreeItem,
        _ => Kind::Other,
    }
}

/// False for a control a read already listed: an open menu is in the app's tree and also read from its own pop-up
/// window, and the same menu item twice made every press on it "2 controls look the same" (Explorer's View menu).
fn first_time(ids: &mut HashSet<Vec<i32>>, id: &[i32]) -> bool {
    id.is_empty() || ids.insert(id.to_vec())
}

unsafe fn runtime_id(e: &IUIAutomationElement) -> windows::core::Result<Vec<i32>> {
    unsafe {
        let array = e.GetRuntimeId()?;
        let read = || -> windows::core::Result<Vec<i32>> {
            (SafeArrayGetLBound(array, 1)?..=SafeArrayGetUBound(array, 1)?)
                .map(|i| {
                    let mut v = 0i32;
                    SafeArrayGetElement(array, &i, (&raw mut v).cast())?;
                    Ok(v)
                })
                .collect()
        };
        let ids = read();
        let _ = SafeArrayDestroy(array);
        ids
    }
}

pub fn window_title(window: u64) -> String {
    let mut b = [0u16; 512];
    let n = unsafe { GetWindowTextW(HWND(window as *mut _), &mut b) };
    String::from_utf16_lossy(&b[..n as usize])
}
pub(crate) fn window_class(window: u64) -> String {
    let mut b = [0u16; 256];
    let n = unsafe { GetClassNameW(HWND(window as *mut _), &mut b) };
    String::from_utf16_lossy(&b[..n as usize])
}
/// The open menus of the window's program: visible pop-up windows of these kinds, at most 4.
pub(crate) fn popups(window: u64) -> Vec<u64> {
    const MENUS: [&str; 3] = ["#32768", "Xaml_WindowedPopupClass", "Microsoft.UI.Content.PopupWindowSiteBridge"];
    unsafe extern "system" fn each(h: HWND, l: LPARAM) -> windows::core::BOOL {
        unsafe { (*(l.0 as *mut Vec<u64>)).push(h.0 as u64) };
        true.into()
    }
    let mut all: Vec<u64> = vec![];
    let _ = unsafe { EnumWindows(Some(each), LPARAM(&mut all as *mut _ as isize)) };
    let process = window_process(window);
    all.into_iter()
        .filter(|&w| {
            w != window
                && unsafe { IsWindowVisible(HWND(w as *mut _)) }.as_bool()
                && window_process(w) == process
                && MENUS.contains(&window_class(w).as_str())
        })
        .take(4)
        .collect()
}
/// A Store app's frame (ApplicationFrameHost) holds the app's own window, of the app's process, as a child (r25c).
fn hosts(window: u64, pid: u32) -> bool {
    unsafe extern "system" fn each(h: HWND, l: LPARAM) -> windows::core::BOOL {
        let (mut p, want) = (0, unsafe { &mut *(l.0 as *mut (u32, bool)) });
        unsafe { GetWindowThreadProcessId(h, Some(&mut p)) };
        want.1 |= p == want.0;
        (!want.1).into()
    }
    let mut found = (pid, false);
    let _ = unsafe { EnumChildWindows(Some(HWND(window as *mut _)), Some(each), LPARAM(&mut found as *mut _ as isize)) };
    found.1
}

/// Is an element of process `element` part of the window that gets the click, or another program's layer over it?
fn of_the_window(element: u32, window: u32, hosted: impl FnOnce() -> bool) -> bool {
    element == window || hosted()
}

pub fn window_process(window: u64) -> u32 {
    let mut p = 0;
    unsafe { GetWindowThreadProcessId(HWND(window as *mut _), Some(&mut p)) };
    p
}

/// Program path in lower case, and whether it runs as administrator.
/// When Windows will not tell us, we assume administrator and stay away.
pub(crate) fn program_of(process: u32) -> (String, bool) {
    struct Owned(HANDLE);
    impl Drop for Owned {
        fn drop(&mut self) {
            let _ = unsafe { CloseHandle(self.0) };
        }
    }
    unsafe {
        let Ok(p) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, process).map(Owned) else {
            return (String::new(), true);
        };
        let (mut b, mut n) = ([0u16; 1024], 1024u32);
        let path = match QueryFullProcessImageNameW(p.0, PROCESS_NAME_WIN32, PWSTR(b.as_mut_ptr()), &mut n) {
            Ok(()) => String::from_utf16_lossy(&b[..n as usize]).to_lowercase(),
            Err(_) => String::new(),
        };
        let mut token = HANDLE::default();
        if OpenProcessToken(p.0, TOKEN_QUERY, &mut token).is_err() {
            return (path, true);
        }
        let token = Owned(token);
        (path, higher(own_token(), elevated(token.0)))
    }
}

/// Whether the owner of `token` runs as administrator, and whether Windows made it a second, higher one for that.
fn elevated(token: HANDLE) -> Option<(bool, bool)> {
    let (mut e, mut kind, mut size) = (TOKEN_ELEVATION::default(), TOKEN_ELEVATION_TYPE::default(), 0);
    unsafe {
        GetTokenInformation(token, TokenElevation, Some((&raw mut e).cast()), size_of_val(&e) as u32, &mut size).ok()?;
        GetTokenInformation(token, TokenElevationType, Some((&raw mut kind).cast()), size_of_val(&kind) as u32, &mut size)
            .ok()?;
    }
    Some((e.TokenIsElevated != 0, kind != TokenElevationTypeDefault))
}

/// Whether a program counts as administrator, from what `elevated` says of Hands and of it. One that cannot be read does.
/// r42: Hands high without a second token means User Account Control is off: every program of the person runs so, and
/// none is higher than another. Without this no window at all could be used there.
fn higher(own: Option<(bool, bool)>, theirs: Option<(bool, bool)>) -> bool {
    theirs.is_none_or(|(high, _)| high && own != Some((true, false)))
}

fn own_token() -> Option<(bool, bool)> {
    static OWN: std::sync::LazyLock<Option<(bool, bool)>> = std::sync::LazyLock::new(|| unsafe {
        let mut token = HANDLE::default();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token).is_err() {
            return None;
        }
        let mine = elevated(token);
        let _ = CloseHandle(token);
        mine
    });
    *OWN
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `cargo test -p sc-hands --lib what_the_headings_cost -- --ignored --nocapture`: the headings before a press come
    /// from the read that finds the control, and what that saves. In an
    /// Edge of our own that shows no window, so it needs no screen turn. The times are printed, not judged.
    /// 28 Dec, the room: "say gg to max" with Max below the edge of the list. Each link's address holds "Max" here
    /// ("?people=Max,Mitu"), so the first links took all the places and Max was never reached. Headless Edge.
    #[test]
    #[ignore]
    fn a_row_below_the_edge_is_found_by_its_name() {
        struct Ours(std::process::Child);
        impl Drop for Ours {
            fn drop(&mut self) {
                let _ = self.0.kill();
                let _ = self.0.wait();
            }
        }
        let dir = std::env::temp_dir().join(format!("sc-below-{}", std::process::id()));
        let page = concat!(env!("CARGO_MANIFEST_DIR"), "/../checks/pages/chat-d.html").replace('\\', "/");
        let edge = std::process::Command::new(r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe")
            .args(["--headless=new", "--edge-skip-compat-layer-relaunch", "--no-first-run", "--disable-sync"])
            .args(["--window-size=1000,500", &format!("--user-data-dir={}", dir.display())])
            .arg(format!("--app=file:///{page}?named&people=Max,Mitu,Mithun"))
            .spawn();
        let edge = Ours(edge.unwrap());
        unsafe extern "system" fn each(h: HWND, all: LPARAM) -> windows::core::BOOL {
            unsafe { &mut *(all.0 as *mut Vec<u64>) }.push(h.0 as u64);
            true.into()
        }
        let ui = Ui::new().unwrap();
        let end = Instant::now() + Duration::from_secs(40);
        let window = loop {
            let mut all: Vec<u64> = vec![];
            let _ = unsafe { EnumWindows(Some(each), LPARAM(&mut all as *mut _ as isize)) };
            let ours = |w: &&u64| window_process(**w) == edge.0.id();
            let read = |w: &&u64| ui.controls(**w).is_ok_and(|c| c.iter().any(|c| c.seen.kind == Kind::Link));
            match all.iter().filter(ours).find(read) {
                Some(&w) => break w,
                None => assert!(Instant::now() < end, "no page"),
            }
            thread::sleep(Duration::from_millis(100));
        };
        let stop = std::sync::Arc::new(sc_core::session::Control::default());
        for name in ["Max", "Ben", "Mitu"] {
            let row = |c: &Control| c.seen.kind == Kind::Link && c.seen.name.starts_with(&format!("{name} "));
            let in_view = || ui.controls(window).unwrap().iter().any(row);
            assert!(!in_view(), "{name} starts below the edge");
            let scroll = Some((stop.clone(), stop.ticket().unwrap()));
            let ask = Search { text: name.to_lowercase(), kind: None, within: None, max: 5, scroll };
            let (hits, more) = ui.search(window, &ask).unwrap();
            let said: Vec<_> = hits.iter().map(|h| (h.control.seen.kind, h.control.seen.name.as_str(), h.shown)).collect();
            println!("{name}: {said:?} more {more}");
            assert!(hits.iter().any(|h| row(&h.control) && h.shown), "{name}: {said:?} more {more}");
            assert!(in_view(), "{name} is in the reading after it");
        }
        drop(edge);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    #[ignore]
    fn what_the_headings_cost() {
        struct Ours(std::process::Child);
        impl Drop for Ours {
            fn drop(&mut self) {
                let _ = self.0.kill();
                let _ = self.0.wait();
            }
        }
        let dir = std::env::temp_dir().join(format!("sc-headings-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for (what, parts) in [("small", 3), ("large", 150)] {
            let author = "<ol><li><h3>Author</h3>words</li></ol><div role=grid><div role=row><div role=gridcell><h3>Author</h3></div></div></div>";
            let part = |i| {
                let words = format!("<p><a href='#'>Link of {i}</a> and words</p>").repeat(20);
                format!("<a href='#'><h2>Part {i}</h2></a>{author}{words}")
            };
            let page = dir.join(format!("{what}.html"));
            std::fs::write(&page, format!("<title>Cost {what}</title>{}", (0..parts).map(part).collect::<String>())).unwrap();
            let edge = std::process::Command::new(r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe")
                .args(["--headless=new", "--edge-skip-compat-layer-relaunch", "--no-first-run", "--disable-sync"])
                .arg(format!("--user-data-dir={}", dir.join(what).display()))
                .arg(format!("--app=file:///{}", page.display().to_string().replace('\\', "/")))
                .spawn();
            let edge = Ours(edge.unwrap());
            unsafe extern "system" fn each(h: HWND, all: LPARAM) -> windows::core::BOOL {
                unsafe { &mut *(all.0 as *mut Vec<u64>) }.push(h.0 as u64);
                true.into()
            }
            let end = Instant::now() + Duration::from_secs(40);
            let ui = Ui::new().unwrap();
            let window = loop {
                let mut all: Vec<u64> = vec![];
                let _ = unsafe { EnumWindows(Some(each), LPARAM(&mut all as *mut _ as isize)) };
                let ours = |w: &&u64| window_process(**w) == edge.0.id() && window_title(**w).starts_with("Cost");
                match all.iter().find(ours) {
                    Some(&w) if ui.controls(w).is_ok_and(|c| c.iter().any(|c| c.seen.name == "Link of 0")) => break w,
                    w => assert!(Instant::now() < end, "no page: {w:?}"),
                }
                thread::sleep(Duration::from_millis(100));
            };
            let mut t = [vec![], vec![], vec![]];
            for _ in 0..30 {
                let mut start = Instant::now();
                let mut took = |k: usize| {
                    t[k].push(start.elapsed());
                    start = Instant::now();
                };
                let _ = ui.find_shown(window, &Place::named(Kind::Link, "Link of 0"));
                took(0);
                let found = ui.headings_found(window);
                took(1);
                let searched = ui.headings(window);
                took(2);
                // The one over the lists stays, also in a link; who wrote a message in them is no heading of the page.
                assert!(searched.contains(&"Part 0".to_string()) && !searched.contains(&"Author".to_string()), "{searched:?}");
                assert!(found.as_ref().is_some_and(|f| !f.contains(&"Author".to_string())), "{found:?}");
                assert_eq!(found, Some(searched));
            }
            t.iter_mut().for_each(|t| t.sort());
            let [find, found, searched] = t.map(|t| t[15]);
            let start = Instant::now();
            let listed = ui.listed_found(window).unwrap();
            println!("TIME {what} page: {} names in lists {:.1?}", listed.len(), start.elapsed());
            println!("TIME {what} page: find {find:.1?}, its headings {found:.1?}, a search for them {searched:.1?}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// "Done" in the row of order 2 is that one wherever its row goes, and never the one that now stands in its place.
    #[test]
    fn a_control_among_twins_is_found_by_its_row() {
        // Rows of (order, x), one below the other; `id` counts up.
        let list = |rows: &[&[&str]], id: i32| {
            let mut out: Vec<Control> = vec![];
            for (y, row) in rows.iter().enumerate() {
                for (x, name) in row.iter().enumerate() {
                    let (x, y) = (x as i32 * 100, y as i32 * 30);
                    let text = crate::ocr::Text { text: name.to_string(), area: [x, y, x + 80, y + 20] };
                    let mut c = crate::ocr::controls(0, vec![text], &[]).remove(0);
                    (c.picture, c.seen.runtime_id) = (false, vec![id + out.len() as i32]);
                    (c.seen.administrator, c.seen.program) = (false, r"C:\apps\shop.exe".into());
                    out.push(c);
                }
            }
            out
        };
        let find = |was: &[Control], i: usize, now: &[Control]| {
            let p = Place::read(&was[i], was);
            let fits: Vec<usize> = (0..now.len()).filter(|&i| p.fits(&now[i].seen)).collect();
            p.row.expect("it has twins").pick(&fits, now)
        };
        let was = list(&[&["Order 1", "Done"], &["Order 2", "Done"], &["Order 3", "Done"]], 0);
        assert_eq!(find(&was, 3, &was), Some(3));
        // The same controls or new ones, with the orders in other places.
        for id in [0, 50] {
            let now = list(&[&["Order 3", "Done"], &["Order 1", "Done"], &["Order 2", "Done"]], id);
            assert_eq!(find(&was, 3, &now), Some(5));
            assert_eq!(find(&was, 3, &list(&[&["Order 3", "Done"], &["Order 1", "Done"]], id)), None, "its row is gone");
        }
        // Cards side by side: by what stands over the button.
        let cards = list(&[&["Tea", "Milk", "Rice"], &["Add", "Add", "Add"]], 0);
        assert_eq!(find(&cards, 4, &cards), Some(4));
        assert_eq!(find(&cards, 4, &list(&[&["Rice", "Tea", "Milk"], &["Add", "Add", "Add"]], 0)), Some(5));
        assert_eq!(find(&cards, 4, &list(&[&["Rice", "Tea", "Corn"], &["Add", "Add", "Add"]], 0)), None);
        // A row goes on being the same while its clock or a counter runs, or its box was filled in...
        let two = |a: &[&str], b: &[&str], id| list(&[a, b], id);
        let was = two(&["Order 1041 0:34", "Done"], &["Order 1042 1:12", "Done"], 0);
        assert_eq!(find(&was, 1, &two(&["Order 1041 0:35", "Done"], &["Order 1042 1:13", "Done"], 0)), Some(1));
        let mail = two(&["Inbox 3", "Open"], &["Sent 5", "Open"], 0);
        assert_eq!(find(&mail, 1, &two(&["Inbox 4", "Open"], &["Sent 5", "Open"], 0)), None, "a bare number");
        let mut boxes = list(&[&["Order 1", "Note", "Done"], &["Order 2", "Note", "Done"]], 0);
        for i in [1, 4] {
            (boxes[i].seen.kind, boxes[i].value) = (Kind::Edit, Some("old".into()));
        }
        let mut filled = boxes.clone();
        filled[1].value = Some("new".into());
        assert_eq!(find(&boxes, 2, &filled), Some(2));
        // ...but another name is another row, also in the same place, and so is another number where numbers tell rows
        // apart, even when only one of them is left.
        assert_eq!(find(&mail, 1, &two(&["Drafts 3", "Open"], &["Sent 5", "Open"], 0)), None);
        for now in [two(&["Order 1042 1:13", "Done"], &["Order 1043 0:01", "Done"], 0), list(&[&["Order 1042 1:13", "Done"]], 0)]
        {
            assert_eq!(find(&was, 1, &now), None);
        }
        let alarms = two(&["7:00", "Off"], &["8:00", "Off"], 0);
        assert_eq!(find(&alarms, 1, &list(&[&["8:00", "Off"]], 0)), None);
        // The only one of its name, in the same control: a number that does not run by itself makes it another row.
        let one = |text: &str, name: &str| list(&[&[text, name]], 0);
        let alone = |was: &str, now: &str, name: &str| {
            let was = one(was, name);
            Place::numbered(&was[1], &was).row.unwrap().pick(&[1], &one(now, name)).is_some()
        };
        for (was, now, name) in
            [("Order 1041", "Order 1042", "Delete"), ("Total 50.00", "Total 500.00", "Pay"), ("26.12.2026", "27.12.2026", "Book")]
        {
            assert!(!alone(was, now, name), "{was} became {now}");
        }
        for (was, now) in [
            ("Upload 41 %", "Upload 57 %"),
            ("Upload %41", "Upload %57"),
            ("0:03 / 3:20", "0:04 / 3:20"),
            ("5s ago", "6s ago"),
            ("Ready", "Busy"),
        ] {
            assert!(alone(was, now, "Open"), "{was} became {now}");
        }
        // Beside a button that cannot be taken back every word counts, but not what runs by itself.
        for (was, now) in [("Anna", "Bob"), ("Ready", "Busy")] {
            for (name, pressed) in [("Delete", false), ("Send", false), ("Pay", false), ("Open", true)] {
                assert_eq!(alone(was, now, name), pressed, "{was} became {now}, {name}");
            }
        }
        for (was, now) in [("Upload 41 %", "Upload 57 %"), ("Ready", "Ready")] {
            assert!(alone(was, now, "Delete"), "{was} became {now}");
        }
        assert!(!alone("Order 1041, 41 %", "Order 1042, 57 %", "Cancel"));
        let was = one("Order 1041", "Delete");
        assert!(Place::read(&was[1], &was).row.is_none(), "the person's own order is not held up");
        // Twins in everything: only the same one in the same place.
        let same = list(&[&["Copy", "Copy"]], 0);
        assert_eq!((find(&same, 1, &same), find(&same, 1, &list(&[&["Copy", "Copy"]], 9))), (Some(1), None));
        assert!(Place::read(&was[0], &was).row.is_none(), "one of its name needs no row");
    }

    /// r33rk: what a serious step shows and checks again is the whole window, never the part a slow app gave in time.
    #[test]
    fn a_slow_app_is_read_whole_for_a_serious_step() {
        if crate::no_turn() {
            return;
        }
        let me = std::env::current_exe().unwrap();
        let exe = me.ancestors().map(|a| a.join("testwin.exe")).find(|p| p.exists()).expect("build testwin first");
        let dir = std::env::temp_dir().join(format!("sc-whole-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut child = std::process::Command::new(exe)
            .args(["SC test whole".as_ref(), dir.as_os_str(), "--slow-ms".as_ref(), "5".as_ref()])
            .stdout(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        let mut line = String::new();
        std::io::BufRead::read_line(&mut std::io::BufReader::new(child.stdout.take().unwrap()), &mut line).unwrap();
        let window: u64 = line.trim().parse().unwrap();
        let ui = Ui::new().unwrap();
        let whole = ui.scan(window).unwrap().len();
        ui.span.set(Some(Duration::from_millis(1)));
        let cut = ui.scan_counted(window).unwrap().1 == PART;
        let now = ui.scan_now(window).unwrap().len();
        let _ = child.kill();
        let _ = child.wait();
        let _ = std::fs::remove_dir_all(&dir);
        assert!(cut, "the short span cuts a plain read");
        assert_eq!(now, whole);
    }

    /// r42: (runs high, has a second token) of Hands and of a window's program. The test room has UAC off, so only this
    /// test proves the other rows.
    #[test]
    fn administrator_windows_are_known_with_and_without_uac() {
        let (normal, raised, off) = (Some((false, true)), Some((true, true)), Some((true, false)));
        let standard = Some((false, false)); // an account that is no administrator
        for (own, theirs, want, what) in [
            (normal, normal, false, "UAC on, a plain window"),
            (normal, raised, true, "UAC on, an administrator window"),
            (standard, off, true, "a standard account, a service's or another account's window"),
            (raised, raised, true, "UAC on, Hands started as administrator too"),
            (raised, normal, false, "UAC on, Hands as administrator, a plain window"),
            (off, off, false, "UAC off"),
            (off, standard, false, "UAC off, a program with fewer rights"),
            (normal, None, true, "not readable"),
            (off, None, true, "UAC off, not readable"),
            (None, off, true, "our own not readable"),
        ] {
            assert_eq!(higher(own, theirs), want, "{what}");
        }
    }

    /// r39p: the window that gets the click decides, never a layer of another program over it.
    #[test]
    fn a_layer_of_another_program_is_not_what_gets_the_click() {
        assert!(of_the_window(7, 7, || false));
        assert!(of_the_window(8, 7, || true), "a Store app or web view inside the window");
        assert!(!of_the_window(9, 7, || false), "an overlay that lets clicks through");
    }

    /// r39p: every control under a click-through layer of a second process is still known, a password box too.
    #[test]
    fn a_click_through_layer_hides_nothing() {
        if crate::no_turn() {
            return;
        }
        let me = std::env::current_exe().unwrap();
        let exe = me.ancestors().map(|a| a.join("testwin.exe")).find(|p| p.exists()).expect("build testwin first");
        let dir = std::env::temp_dir().join(format!("sc-veil-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        struct End(std::process::Child);
        impl Drop for End {
            fn drop(&mut self) {
                let _ = self.0.kill();
                let _ = self.0.wait();
            }
        }
        let open = |title: &str, flags: &[&str]| {
            let mut child = std::process::Command::new(&exe)
                .arg(title)
                .arg(&dir)
                .args(flags)
                .stdout(std::process::Stdio::piped())
                .spawn()
                .unwrap();
            let mut line = String::new();
            std::io::BufRead::read_line(&mut std::io::BufReader::new(child.stdout.take().unwrap()), &mut line).unwrap();
            (End(child), line.trim().parse::<u64>().unwrap())
        };
        crate::init();
        let (_under, window) = open("SC test under", &["--top"]);
        let ui = Ui::new().unwrap();
        let all: Vec<_> = ui.controls(window).unwrap().into_iter().filter(|c| c.can_press || c.seen.password).collect();
        assert!(all.iter().any(|c| c.seen.password) && all.len() > 2, "{all:?}");
        let (_veil, veil) = open("SC test veil", &["--veil"]);
        std::thread::sleep(Duration::from_millis(300));
        let (mut covered, mut wrong) = (0, vec![]);
        for c in &all {
            let p = [(c.area.left + c.area.right) / 2, (c.area.top + c.area.bottom) / 2];
            let named = unsafe { ui.automation.ElementFromPoint(POINT { x: p[0], y: p[1] }).and_then(|e| e.CurrentProcessId()) };
            covered += usize::from(named.is_ok_and(|n| n as u32 == window_process(veil)));
            let got = ui.locate(window, &Where::Point(p)).map(|(c, _)| c.seen);
            if !got.as_ref().is_ok_and(|s| s.process == c.seen.process && s.name == c.seen.name && s.password == c.seen.password)
            {
                wrong.push((c.seen.name.clone(), got));
            }
            // The way round the layer, also when Windows does not name the layer here.
            let e = ui.under(unsafe { WindowFromPoint(POINT { x: p[0], y: p[1] }) }, p).unwrap();
            assert_eq!(String::from_utf16_lossy(&unsafe { e.CachedName().unwrap() }), c.seen.name);
            assert_eq!(unsafe { e.CachedIsPassword().unwrap() }.as_bool(), c.seen.password);
        }
        println!("Windows named the layer at {covered} of {} points", all.len());
        let _ = std::fs::remove_dir_all(&dir);
        assert!(wrong.is_empty(), "{wrong:?}");
    }

    /// F-12: a Stop that lands during the slow call before a scroll moves nothing; without one it scrolls.
    #[test]
    fn a_stop_during_the_slow_call_before_a_scroll_moves_nothing() {
        let stop = std::sync::Arc::new(sc_core::session::Control::default());
        let ask =
            Search { text: "x".into(), kind: None, within: None, max: 1, scroll: Some((stop.clone(), stop.ticket().unwrap())) };
        let mut moved = false;
        assert!(ask.move_after(
            || Some(()),
            |()| {
                moved = true;
                true
            }
        ));
        assert!(moved);
        moved = false;
        assert!(!ask.move_after(
            || {
                stop.stop();
                Some(())
            },
            |()| {
                moved = true;
                true
            }
        ));
        assert!(!moved);
    }

    /// mstsc names its button "Show Options " and every read shows names trimmed (unseen board, task 113).
    #[test]
    fn a_name_matches_without_its_edge_spaces() {
        let seen = |name: &str| Seen {
            program: String::new(),
            process: 0,
            window: 0,
            window_title: String::new(),
            window_class: String::new(),
            kind: Kind::Button,
            name: name.into(),
            automation_id: String::new(),
            runtime_id: vec![],
            password: false,
            administrator: false,
            in_start_menu: false,
        };
        assert!(Place::named(Kind::Button, "Show Options").fits(&seen("Show Options ")));
        assert!(Place::named(Kind::Button, " Save").fits(&seen("Save")));
        assert!(!Place::named(Kind::Button, "Save").fits(&seen("Save As")));
        assert!(!Place::named(Kind::Edit, "Save").fits(&seen("Save")));
    }

    /// Explorer's View menu item "Tiles" came once from the window's tree and once from the menu's pop-up (unseen 114).
    #[test]
    fn a_control_read_twice_is_listed_once() {
        let mut ids = HashSet::new();
        assert!(first_time(&mut ids, &[42, 7, 4, 146]));
        assert!(!first_time(&mut ids, &[42, 7, 4, 146]));
        assert!(first_time(&mut ids, &[42, 7, 4, 145]));
        assert!(first_time(&mut ids, &[]) && first_time(&mut ids, &[]), "no runtime id: never merged");
    }
}
