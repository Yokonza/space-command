//! The desktop, as Hands offers it (`core/src/protocol.rs`). Tests use `FakeDesk`.

use async_trait::async_trait;
use sc_core::pc::{FieldOrder, Pc, PcDone};
use sc_core::protocol::{Act, Area, Capture, Cmd, Found, Item, NewWindow, Reply, Target, Win};
use sc_core::result::{Outcome, Proof, StepResult};
use sc_core::step::{Action, Expect, Kind, WindowAction};
use std::collections::{HashMap, VecDeque};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::SeqCst};

#[async_trait]
pub trait Desk: Send + Sync {
    /// One request to Hands and its answer. Errors are short English sentences.
    async fn call(&self, cmd: Cmd) -> Result<Reply, String>;
}

/// A pretend Notepad (window 7) and Paint (window 9, opened by "open paint").
/// Text set on Notepad's control 1 is really kept, so expectations can be checked.
pub struct FakeDesk {
    pub paint_in_front: AtomicBool,
    /// The answer to `Confirm`.
    pub yes: AtomicBool,
    /// Errors for the next steps, such as a time-out.
    pub errors: Mutex<VecDeque<String>>,
    pub controls: Mutex<Vec<Item>>,
    /// Forced results for the next steps, for tests of surprises.
    pub script: Mutex<VecDeque<StepResult>>,
    pub log: Mutex<Vec<Cmd>>,
    /// The error for the next `Instant`, such as a time-out or a refusal.
    pub instant_error: Mutex<Option<String>>,
    /// The answer to `End`; the default is Done.
    pub end: Mutex<Option<Result<Reply, String>>>,
    /// Answers to the next `LookAgain`s; then false.
    pub looks: Mutex<VecDeque<bool>>,
    /// More open windows, never in front.
    pub more: Mutex<Vec<Win>>,
    /// What the windows of `more` show when read, by number; one not here shows Notepad's controls.
    pub others: Mutex<Vec<(u64, Vec<Item>)>>,
    /// Paint closes after the next step on it.
    pub paint_closes: AtomicBool,
    /// Rows out of sight, with their cells: `Find` scrolls the first match into the list.
    pub hidden: Mutex<Vec<(Item, Vec<String>)>>,
    /// `Find` fails (Some(false)), or says that there is more than it read (Some(true)).
    pub find_ends: Mutex<Option<bool>>,
    /// The program of the pretend Notepad window, when a test needs another one ("explorer.exe").
    pub program: Mutex<Option<String>>,
    /// The person's own window. It comes to the front after the next read and is then the front one.
    pub person: Mutex<Option<Win>>,
    /// The window list comes the other way round.
    pub turned: AtomicBool,
    person_front: AtomicBool,
    /// What the person changes in Notepad's controls right after the next read (another tab chosen).
    pub person_changes: Mutex<Option<Vec<Item>>>,
    /// Reads to let pass before `person_changes` happens.
    pub reads_before_change: AtomicUsize,
    /// Every read fails once a step was sent: the final read of a task cannot be made.
    pub reads_fail_after_steps: AtomicBool,
    /// Every read fails.
    pub reads_fail: AtomicBool,
    /// A `Find` with no matches still makes a new reading, as Hands did before r20a.
    pub empty_find_reads: AtomicBool,
    /// Every read fails once a `Find` was sent.
    pub reads_fail_after_find: AtomicBool,
    /// A page that an OpenLink step opens in the background, never in front (idea 7), and whether it is open.
    pub page: Mutex<Option<Win>>,
    page_open: AtomicBool,
    /// Space Command's own window is in front: no listed window is (Hands leaves ours out).
    pub ours_in_front: AtomicBool,
    /// Paint closes as it comes to the front and another "Untitled - Paint" (31) is in front instead.
    pub front_swaps: AtomicBool,
    /// Hands names no window it opened or switched to, as when it could not prove one (review 18, #1).
    pub unproven: AtomicBool,
    /// Each task's window list (review 19).
    pub scopes: Mutex<HashMap<String, Vec<u64>>>,
    /// The open tasks, and whether each has the person's words.
    tasks: Mutex<HashMap<String, bool>>,
    /// The last reading's number, and that of each window: a step on a number of an older one is refused.
    reads: Mutex<(u64, HashMap<u64, u64>)>,
    /// Each `Scope`'s reach, in order (r25a).
    pub reach: Mutex<Vec<sc_core::protocol::Reach>>,
    /// Commands refused because their window was not the task's.
    pub refused: Mutex<Vec<Cmd>>,
    /// Places in `log` of the commands that came `In` a task.
    pub inside: Mutex<Vec<usize>>,
    /// Places in `log` of each `Scope`, which is not itself logged.
    pub scoped_at: Mutex<Vec<usize>>,
    /// What our own steps do to the page, in order: a step on a control of that name changes it so (r32h).
    pub leads: Mutex<VecDeque<(String, Change)>>,
    /// r35p: the title of the window in front (7) instead of "Untitled - Notepad".
    pub title: Mutex<Option<String>>,
    /// A live page: it changes on every read, as new mail, a chat or loading rows do (r32h).
    pub live: Mutex<Option<Live>>,
    /// r33a: answers to `Cmd::Pc`, in turn (then done). None: this Hands does not know PC orders yet.
    pub pc: Mutex<Option<VecDeque<PcDone>>>,
}

/// A change to the pretend window's controls.
pub type Change = Box<dyn FnOnce(&mut Vec<Item>) + Send>;
/// A change made on every read.
pub type Live = Box<dyn FnMut(&mut Vec<Item>) + Send>;

pub fn win(window: u64, title: &str, program: &str, front: bool) -> Win {
    Win { window, title: title.into(), program: program.into(), front, administrator: false, area: [0, 0, 800, 600], ours: false }
}

impl Default for FakeDesk {
    fn default() -> Self {
        let item = |n, kind, name: &str| Item {
            n,
            kind,
            name: name.into(),
            value: None,
            area: [0, 0, 10, 10],
            enabled: true,
            on: None,
            password: false,
        };
        Self {
            controls: Mutex::new(vec![
                Item { value: Some(String::new()), ..item(1, Kind::Document, "Text editor") },
                item(2, Kind::MenuItem, "File"),
                item(3, Kind::MenuItem, "Edit"),
                item(4, Kind::Button, "Save"),
            ]),
            script: Mutex::default(),
            log: Mutex::default(),
            paint_in_front: AtomicBool::new(false),
            yes: AtomicBool::new(false),
            errors: Mutex::default(),
            instant_error: Mutex::default(),
            end: Mutex::default(),
            looks: Mutex::default(),
            more: Mutex::default(),
            others: Mutex::default(),
            paint_closes: AtomicBool::new(false),
            hidden: Mutex::default(),
            find_ends: Mutex::default(),
            program: Mutex::default(),
            person: Mutex::default(),
            turned: AtomicBool::new(false),
            person_front: AtomicBool::new(false),
            person_changes: Mutex::default(),
            reads_before_change: AtomicUsize::default(),
            reads_fail_after_steps: AtomicBool::new(false),
            reads_fail: AtomicBool::new(false),
            reads_fail_after_find: AtomicBool::new(false),
            empty_find_reads: AtomicBool::new(false),
            page: Mutex::default(),
            page_open: AtomicBool::new(false),
            ours_in_front: AtomicBool::new(false),
            front_swaps: AtomicBool::new(false),
            unproven: AtomicBool::new(false),
            scopes: Mutex::default(),
            tasks: Mutex::default(),
            reads: Mutex::default(),
            reach: Mutex::default(),
            refused: Mutex::default(),
            inside: Mutex::default(),
            scoped_at: Mutex::default(),
            leads: Mutex::default(),
            title: Mutex::default(),
            live: Mutex::default(),
            pc: Mutex::default(),
        }
    }
}

impl FakeDesk {
    /// A step of the planner's own switch task.
    fn switching(&self, t: &str) -> bool {
        self.log
            .lock()
            .expect("log")
            .iter()
            .any(|c| matches!(c, Cmd::Begin { task, name, .. } if task == t && name.contains("front")))
    }

    /// `reply`, with the window Hands proved it opened or switched to, unless `unproven`.
    fn proven(&self, window: u64, reply: Reply) -> Reply {
        match self.unproven.load(SeqCst) {
            true => reply,
            false => Reply::Opened { window: NewWindow { window, process: 1, created: 1 }, reply: Box::new(reply) },
        }
    }

    pub fn sent(&self) -> Vec<Cmd> {
        self.log.lock().expect("log").clone()
    }
    fn page_window(&self) -> Option<u64> {
        self.page.lock().expect("page").as_ref().map(|w| w.window)
    }
    fn person_window(&self) -> Option<u64> {
        self.person.lock().expect("person").as_ref().map(|w| w.window)
    }
}

#[async_trait]
impl Desk for FakeDesk {
    /// Keeps each task's window list as Hands does (review 19): a scoped task's command on any other window, or on
    /// the one in front, is refused; a window proven opened by the task joins its list. The log holds commands
    /// without their `In`.
    async fn call(&self, cmd: Cmd) -> Result<Reply, String> {
        let (cmd, sent_in) = match cmd {
            Cmd::In { task, ask } => (*ask, Some(task)),
            c => (c, None),
        };
        // r33a: what is installed; asked in the background, so it is not in the log.
        if matches!(cmd, Cmd::Known) {
            let programs = ["Discord", "Google Chrome", "Paint", "Notepad", "Codex", "Claude"];
            return Ok(Reply::Known {
                programs: programs.map(String::from).to_vec(),
                profiles: vec!["Chrome: Light8BB".into(), "Chrome: Work".into()],
            });
        }
        if let Cmd::Pc(p) = &cmd {
            let mut pc = self.pc.lock().expect("pc");
            let q = pc.as_mut().ok_or("Hands does not know that command.")?;
            self.log.lock().expect("log").push(cmd.clone());
            // Nothing is marked in this Notepad.
            let done = !matches!(p, Pc::Field(FieldOrder::Marked));
            return Ok(Reply::Pc(q.pop_front().unwrap_or_else(|| PcDone {
                done,
                said: format!("Done: {}.", crate::planner::plain(p)),
                near: vec![],
            })));
        }
        self.refuses(&cmd, sent_in.is_some())?;
        if let Cmd::Scope { task, window, reach, .. } = &cmd {
            self.scopes.lock().expect("scopes").insert(task.clone(), window.iter().copied().collect());
            self.reach.lock().expect("reach").push(*reach);
            self.scoped_at.lock().expect("scoped").push(self.log.lock().expect("log").len());
            return Ok(Reply::Done);
        }
        if sent_in.is_some() {
            self.inside.lock().expect("inside").push(self.log.lock().expect("log").len());
        }
        let task = sent_in.clone().or(match &cmd {
            Cmd::Step { task, .. } | Cmd::Replay { task, .. } => Some(task.clone()),
            _ => None,
        });
        let list = task.as_ref().and_then(|t| self.scopes.lock().expect("scopes").get(t).cloned());
        if sent_in.is_some() && list.is_none() {
            return Err("this task has no window list".into());
        }
        if let Some(list) = &list {
            let target = match &cmd {
                Cmd::Read { window } | Cmd::Find { window, .. } | Cmd::Instant { window, .. } => *window,
                Cmd::Step { window, .. } | Cmd::Replay { window, .. } | Cmd::Shot { of: Area::Window(window), .. } => {
                    Some(*window)
                }
                Cmd::Shot { of: Area::Region(_), .. } | Cmd::Capture { area: Capture::Region { .. }, .. } => {
                    list.first().copied()
                }
                Cmd::Capture { area: Capture::Window { window, .. } | Capture::Control { window, .. }, .. } => *window,
                _ => Some(0),
            };
            let reach = self.reach.lock().expect("reach").last().copied().unwrap_or_default();
            let free = matches!(&cmd, Cmd::Step { window: 0, action: Act::Do(a), .. } if a.outside());
            let screen = matches!(
                &cmd,
                Cmd::Shot { of: Area::Screen { .. } | Area::Region(_), .. }
                    | Cmd::Capture {
                        area: Capture::Screen | Capture::Monitor(_) | Capture::Part(_) | Capture::Region { .. },
                        ..
                    }
            );
            if !(target.is_some_and(|w| list.contains(&w)) || screen && reach >= sc_core::protocol::Reach::Screen)
                && !free
                && !matches!(cmd, Cmd::Windows | Cmd::Begin { .. } | Cmd::End { .. } | Cmd::LookAgain { .. })
            {
                self.refused.lock().expect("refused").push(cmd.clone());
                return match cmd {
                    Cmd::Step { .. } => Ok(Reply::Step(StepResult::Refused("that window is not this task's".into()))),
                    _ => Err("that window is not this task's, so I did nothing".into()),
                };
            }
        }
        // Switch brings forward only a window already on the list, checked before anything moves.
        let to = match &cmd {
            Cmd::Instant { text, .. } if text.starts_with("switch to ") => Some(if text.contains("notepad") { 7 } else { 9 }),
            _ => None,
        };
        if let (Some(w), Some(list)) = (to, &list)
            && !list.contains(&w)
        {
            self.refused.lock().expect("refused").push(cmd.clone());
            return Err("that window is not this task's, so I did not bring it forward".into());
        }
        let windows = sent_in.is_some() && matches!(cmd, Cmd::Windows);
        if let Some(why) = self.old_number(&cmd) {
            return Ok(Reply::Step(StepResult::Refused(why)));
        }
        let ended = match &cmd {
            Cmd::End { task, .. } => Some(task.clone()),
            _ => None,
        };
        let r = self.answer(cmd).await;
        if let Some(t) = ended {
            self.scopes.lock().expect("scopes").remove(&t);
            self.tasks.lock().expect("tasks").remove(&t);
        }
        let mut r = r?;
        self.number(&mut r);
        // Hands lists only the task's own windows to it.
        if let (true, Some(list), Reply::Windows(ws)) = (windows, &list, &mut r) {
            ws.retain(|w| list.contains(&w.window));
        }
        if let (Some(t), Reply::Opened { window, .. }) = (&task, &r)
            && let Some(l) = self.scopes.lock().expect("scopes").get_mut(t)
        {
            l.push(window.window);
        }
        Ok(r)
    }
}

impl FakeDesk {
    /// What the real Hands refuses by its own books (`hands/src/server`): a second window list or task of one id, and
    /// a command for a task that is not open.
    fn refuses(&self, cmd: &Cmd, inside: bool) -> Result<(), String> {
        let mut tasks = self.tasks.lock().expect("tasks");
        match cmd {
            Cmd::Windows | Cmd::Read { .. } | Cmd::Find { .. } | Cmd::Shot { .. } | Cmd::Capture { .. } | Cmd::Instant { .. } => {
            }
            _ if inside => return Err("only reading, finding, pictures and instant commands are sent in a task".into()),
            Cmd::Scope { task, .. } if self.scopes.lock().expect("scopes").contains_key(task) => {
                return Err("this task already has its window list".into());
            }
            Cmd::Begin { task, .. } if tasks.contains_key(task) => return Err("a task with this id is already open".into()),
            Cmd::Begin { task, .. } => _ = tasks.insert(task.clone(), false),
            Cmd::Asked { task, .. }
            | Cmd::Step { task, .. }
            | Cmd::Replay { task, .. }
            | Cmd::LookAgain { task }
            | Cmd::End { task, .. } => {
                let words = tasks.get_mut(task).ok_or("there is no open task with this id")?;
                if let Cmd::Asked { words: w, .. } = cmd
                    && std::mem::replace(words, *words || !w.is_empty())
                {
                    return Err("this task already has the person's words".into());
                }
            }
            _ => {}
        }
        Ok(())
    }

    /// Why a step on a control's number is refused: the number is of no reading, or of an older one.
    fn old_number(&self, cmd: &Cmd) -> Option<String> {
        let Cmd::Step { window, read, target: Target::Number(_), action, .. } = cmd else { return None };
        if matches!(action, Act::Do(Action::Window(_) | Action::Rename { .. } | Action::File(_))) {
            return None;
        }
        match self.reads.lock().expect("reads").1.get(window) {
            None => Some("read this window first".into()),
            last if last != read.as_ref() => {
                Some("the screen was read again since, so that number may point at something else".into())
            }
            _ => None,
        }
    }

    /// Each reading has its own number; a search that found nothing keeps the one in force.
    fn number(&self, r: &mut Reply) {
        let mut reads = self.reads.lock().expect("reads");
        match r {
            Reply::Found { read, window, matches, .. } if matches.is_empty() && !self.empty_find_reads.load(SeqCst) => {
                *read = reads.1.get(window).copied().unwrap_or(0);
            }
            Reply::Controls { read, window, .. } | Reply::Found { read, window, .. } => {
                reads.0 += 1;
                *read = reads.0;
                let n = reads.0;
                reads.1.insert(*window, n);
            }
            _ => {}
        }
    }

    async fn answer(&self, cmd: Cmd) -> Result<Reply, String> {
        self.log.lock().expect("log").push(cmd.clone());
        Ok(match cmd {
            Cmd::Windows => self.windows(),
            Cmd::Read { window } => return self.read(window),
            Cmd::Shot { of, png, .. } => shot(of, png),
            Cmd::Step { task, window, target, action, expect, .. } => return self.step(&task, window, target, action, expect),
            Cmd::Find { .. } if *self.find_ends.lock().expect("find_ends") == Some(false) => {
                return Err("The window could not be searched.".into());
            }
            Cmd::Find { text, .. } => self.find(&text),
            Cmd::LookAgain { .. } => Reply::Settled(self.looks.lock().expect("looks").pop_front().unwrap_or(false)),
            Cmd::End { .. } => {
                return self
                    .end
                    .lock()
                    .expect("end")
                    .take()
                    .unwrap_or(Ok(Reply::Ended { outcome: Outcome::Done, receipt: "fake receipt".into() }));
            }
            Cmd::Instant { .. } if self.instant_error.lock().expect("instant").is_some() => {
                return Err(self.instant_error.lock().expect("instant").take().unwrap_or_default());
            }
            Cmd::Replay { .. } => Reply::Replayed { last: 1 },
            Cmd::Routines => Reply::Routines(vec!["save note".into()]),
            Cmd::Instant { text, .. } => Reply::Instant(match text.as_str() {
                "scroll down" => Some("Scrolled down.".into()),
                // As Hands' own fixed phrases answer it (hands/src/system_apps/parse.rs: "my", " folder", FOLDERS).
                "open my downloads folder" => Some("Opened Downloads.".into()),
                "open paint" => {
                    self.paint_in_front.store(true, SeqCst);
                    return Ok(self.proven(9, Reply::Instant(Some("Opened Paint.".into()))));
                }
                "switch to paint" | "switch to untitled - paint" => {
                    self.paint_in_front.store(true, SeqCst);
                    return Ok(self.proven(9, Reply::Instant(Some("Switched".into()))));
                }
                // Hands ran it, but no new window of it was seen.
                "open calculator" => Some("I sent it, but saw no change".into()),
                "switch to notepad" => {
                    self.paint_in_front.store(false, SeqCst);
                    return Ok(self.proven(7, Reply::Instant(Some("Switched to Notepad.".into()))));
                }
                _ => None,
            }),
            Cmd::Confirm { .. } => Reply::Answer(self.yes.load(SeqCst)),
            Cmd::Capture { name, .. } => {
                Reply::Captured { path: format!(r"C:\pics\{}.png", name.unwrap_or("Screenshot".into())), width: 10, height: 10 }
            }
            _ => Reply::Done,
        })
    }

    /// The pretend Paint window closed after a step in it.
    fn gone(&self) -> bool {
        self.paint_closes.load(SeqCst)
            && self.log.lock().expect("log").iter().any(
                |c| matches!(c, Cmd::Step { window: 9, action, .. } if *action != Act::Do(Action::Window(WindowAction::Front))),
            )
    }

    /// The open windows: Notepad, Paint unless it closed, and the ones a test added.
    fn windows(&self) -> Reply {
        let (paint, gone) = (self.paint_in_front.load(SeqCst), self.gone());
        let title = self.title.lock().expect("title").clone();
        let program = match title {
            Some(_) => self.program.lock().expect("program").clone().unwrap_or("notepad.exe".into()),
            None => "notepad.exe".into(),
        };
        let title = title.unwrap_or("Untitled - Notepad".into());
        let mut ws = vec![win(7, &title, &program, !paint || gone)];
        if !gone {
            ws.push(win(if paint && self.front_swaps.load(SeqCst) { 31 } else { 9 }, "Untitled - Paint", "mspaint.exe", paint));
        }
        ws.extend(self.more.lock().expect("more").iter().cloned());
        ws.extend(self.page.lock().expect("page").clone().filter(|_| self.page_open.load(SeqCst)));
        if let Some(p) = self.person.lock().expect("person").clone() {
            let front = self.person_front.load(SeqCst);
            ws.iter_mut().for_each(|w| w.front &= !front);
            ws.push(Win { front, ..p });
        }
        if self.ours_in_front.load(SeqCst) {
            ws.iter_mut().for_each(|w| w.front = false);
        }
        if self.turned.load(SeqCst) {
            ws.reverse();
        }
        Reply::Windows(ws)
    }

    /// A window's controls, or the error a test asked for.
    fn read(&self, window: Option<u64>) -> Result<Reply, String> {
        Ok(match window {
            _ if self.person_front.load(SeqCst) && window.is_none_or(|w| Some(w) == self.person_window()) => Reply::Controls {
                read: 2,
                window: self.person_window().unwrap_or_default(),
                title: "Untitled - Notepad".into(),
                program: "notepad.exe".into(),
                controls: vec![Item {
                    n: 1,
                    kind: Kind::Document,
                    name: "Text editor".into(),
                    value: Some("the person's private note".into()),
                    area: [0, 0, 10, 10],
                    enabled: true,
                    on: None,
                    password: false,
                }],
            },
            _ if self.reads_fail.load(SeqCst)
                || (self.reads_fail_after_find.load(SeqCst)
                    && self.log.lock().expect("log").iter().any(|c| matches!(c, Cmd::Find { .. }))) =>
            {
                return Err("The window could not be read.".into());
            }
            Some(w) if self.page_open.load(SeqCst) && self.page_window() == Some(w) => Reply::Controls {
                read: 3,
                window: w,
                title: "Form".into(),
                program: "msedge.exe".into(),
                controls: vec![Item {
                    n: 1,
                    kind: Kind::Edit,
                    name: "Full name".into(),
                    value: Some(String::new()),
                    area: [0, 0, 0, 0],
                    enabled: true,
                    on: None,
                    password: false,
                }],
            },
            _ if self.reads_fail_after_steps.load(SeqCst)
                && self.log.lock().expect("log").iter().any(|c| matches!(c, Cmd::Step { .. })) =>
            {
                return Err("The window could not be read.".into());
            }
            Some(w) if self.others.lock().expect("others").iter().any(|o| o.0 == w) => {
                let title = self.more.lock().expect("more").iter().find(|m| m.window == w).map(|m| m.title.clone());
                let controls = self.others.lock().expect("others").iter().find(|o| o.0 == w).map(|o| o.1.clone());
                Reply::Controls {
                    read: 4,
                    window: w,
                    title: title.unwrap_or_default(),
                    program: "msedge.exe".into(),
                    controls: controls.unwrap_or_default(),
                }
            }
            Some(9) if self.gone() => return Err("That window is gone.".into()),
            _ if window == Some(9) || (self.paint_in_front.load(SeqCst) && window.is_none()) => Reply::Controls {
                read: 1,
                window: 9,
                title: "Untitled - Paint".into(),
                program: "mspaint.exe".into(),
                controls: vec![Item {
                    n: 1,
                    kind: Kind::Button,
                    name: "Pencil".into(),
                    value: None,
                    area: [0, 0, 10, 10],
                    enabled: true,
                    on: None,
                    password: false,
                }],
            },
            _ => {
                self.person_front.store(self.person.lock().expect("person").is_some(), SeqCst);
                if let Some(live) = self.live.lock().expect("live").as_mut() {
                    live(&mut self.controls.lock().expect("controls"));
                }
                let controls = self.controls.lock().expect("controls").clone();
                let wait = self.reads_before_change.try_update(SeqCst, SeqCst, |n| n.checked_sub(1)).is_ok();
                if let Some(c) = self.person_changes.lock().expect("changes").take_if(|_| !wait) {
                    *self.controls.lock().expect("controls") = c;
                }
                Reply::Controls {
                    read: 1,
                    window: window.unwrap_or(7),
                    title: self.title.lock().expect("title").clone().unwrap_or("Untitled - Notepad".into()),
                    program: self.program.lock().expect("program").clone().unwrap_or("notepad.exe".into()),
                    controls,
                }
            }
        })
    }

    /// A step: a switch, a scripted answer, or what the pretend control does.
    fn step(&self, task: &str, window: u64, target: Target, action: Act, expect: Option<Expect>) -> Result<Reply, String> {
        Ok(match action {
            // The planner's checked switch (f31): Paint comes to the front, unless Windows says no.
            _ if self.switching(task) => {
                if let Some(e) = self.instant_error.lock().expect("instant").take() {
                    return Err(e);
                }
                self.paint_in_front.store(window == 9, SeqCst);
                Reply::Step(StepResult::Seen(Proof::ScreenChanged))
            }
            _ if self.errors.lock().expect("errors").front().is_some() => {
                return Err(self.errors.lock().expect("errors").pop_front().unwrap_or_default());
            }
            _ if window == 9 => Reply::Step(StepResult::Seen(Proof::ScreenChanged)),
            // A command the person asked for prints one line (r26b).
            Act::Do(Action::RunCommand { by_person: true, .. }) => Reply::Ran {
                code: Some(0),
                output: "   IPv4 Address. . . : 192.168.1.5".into(),
                saved: None,
                reply: Box::new(Reply::Step(StepResult::Seen(Proof::ResultChecked))),
            },
            Act::Do(Action::RunCommand { .. }) => {
                Reply::Step(StepResult::Refused("a command runs only when you ask for one".into()))
            }
            Act::Do(Action::OpenLink { .. }) if self.page_window().is_some() => {
                self.page_open.store(true, SeqCst);
                let r = Reply::Step(StepResult::Seen(Proof::ScreenChanged));
                // Hands names only the page of our own Edge; another program's window is not what it opened.
                match self.page.lock().expect("page").as_ref().filter(|p| p.ours) {
                    Some(p) => self.proven(p.window, r),
                    None => r,
                }
            }
            action => {
                let name = match &target {
                    Target::Number(n) => {
                        self.controls.lock().expect("controls").iter().find(|c| c.n == *n).map(|c| c.name.clone())
                    }
                    Target::Control { name, .. } => Some(name.clone()),
                    _ => None,
                };
                let r = self.on_control(target, action, expect);
                let mut leads = self.leads.lock().expect("leads");
                if name.is_some()
                    && leads.front().map(|l| &l.0) == name.as_ref()
                    && !matches!(r, Reply::Step(StepResult::DidNotHappen(_)))
                    && let Some((_, change)) = leads.pop_front()
                {
                    change(&mut self.controls.lock().expect("controls"));
                }
                r
            }
        })
    }

    /// A step on one of the pretend controls.
    fn on_control(&self, target: Target, action: Act, expect: Option<Expect>) -> Reply {
        if let Some(r) = self.script.lock().expect("script").pop_front() {
            // An unknown write may have happened: the window shows it, as a real one would once it settles.
            if let (StepResult::Unknown(_), Act::Do(Action::SetText(t)), Target::Number(n)) = (&r, &action, &target) {
                self.controls.lock().expect("controls").iter_mut().filter(|c| c.n == *n).for_each(|c| c.value = Some(t.clone()));
            }
            return Reply::Step(r);
        }
        // A rename in the pretend Explorer window works.
        if matches!(action, Act::Do(Action::Rename { .. } | Action::File(_))) {
            return Reply::Step(StepResult::Seen(Proof::ResultChecked));
        }
        if matches!(action, Act::Do(Action::Window(_) | Action::Keys(_))) {
            return Reply::Step(StepResult::Seen(Proof::ScreenChanged));
        }
        // `Act::Copy`: Hands reads the source itself, whole.
        let action = match action {
            Act::Copy { window, target: from, .. } => {
                let others = self.others.lock().expect("others");
                let source =
                    others.iter().find(|o| o.0 == window).and_then(|o| o.1.iter().find(|c| *from == Target::Number(c.n)));
                match source {
                    Some(c) => Act::Do(Action::SetText(c.value.clone().unwrap_or(c.name.clone()))),
                    None => return Reply::Step(StepResult::Refused("where the text comes from is not there".into())),
                }
            }
            a => a,
        };
        let mut controls = self.controls.lock().expect("controls");
        let found = match &target {
            Target::Number(n) => controls.iter_mut().find(|c| c.n == *n),
            Target::Control { name, .. } => controls.iter_mut().find(|c| &c.name == name),
            _ => None,
        };
        let Some(c) = found else { return Reply::Step(StepResult::DidNotHappen("no such control".into())) };
        Reply::Step(match (action, expect) {
            (Act::Do(Action::SetText(t)), Some(Expect::TextIs(want))) => {
                c.value = Some(t);
                if c.value.as_deref() == Some(want.as_str()) {
                    StepResult::Seen(Proof::ResultChecked)
                } else {
                    StepResult::Unknown("the text is different".into())
                }
            }
            (Act::Do(Action::SetSwitch(on)), _) => {
                c.on = Some(on);
                StepResult::Seen(Proof::ResultChecked)
            }
            (Act::Do(Action::Append(t)), _) => {
                let old = c.value.clone().unwrap_or_default();
                c.value = Some(if old.is_empty() { t } else { format!("{old}\n{t}") });
                StepResult::Seen(Proof::ResultChecked)
            }
            (Act::Do(Action::SetText(t)), _) => {
                c.value = Some(t);
                StepResult::Seen(Proof::ScreenChanged)
            }
            _ => StepResult::Seen(Proof::ScreenChanged),
        })
    }

    /// The controls whose name or text has `text`; a hidden one is found and shown.
    fn find(&self, text: &str) -> Reply {
        let t = text.to_lowercase();
        let hit =
            |i: &Item| i.name.to_lowercase().contains(&t) || i.value.as_ref().is_some_and(|v| v.to_lowercase().contains(&t));
        let mut hidden = self.hidden.lock().expect("hidden");
        let mut controls = self.controls.lock().expect("controls");
        let mut matches: Vec<Found> =
            controls.iter().filter(|i| hit(i)).map(|i| Found { item: i.clone(), cells: vec![], shown: true }).collect();
        if let Some(at) = hidden.iter().position(|(i, _)| hit(i)) {
            let (item, cells) = hidden.remove(at);
            controls.push(item.clone());
            matches.push(Found { item, cells, shown: false });
        }
        let new = !matches.is_empty() || self.empty_find_reads.load(SeqCst);
        Reply::Found {
            read: if new { 2 } else { 1 },
            window: 7,
            matches,
            more: self.find_ends.lock().expect("find_ends").is_some(),
        }
    }
}

// A window picture is 100x50 of the screen rectangle 1000,500 to 2000,1000; a region comes back as is.
fn shot(of: Area, png: bool) -> Reply {
    let (shot, source, width, height) = match of {
        Area::Region(r) => ("s2", r, (r[2] - r[0]) as u32, (r[3] - r[1]) as u32),
        _ => ("s1", [1000, 500, 2000, 1000], 100, 50),
    };
    Reply::Shot {
        shot: shot.into(),
        window: None,
        image: String::new(),
        mime: if png { "image/png" } else { "image/jpeg" }.into(),
        width,
        height,
        source,
        taken_ms: 0,
    }
}
