//! `sc-hands.exe`: answers App over the private pipe (part 8). Stop and Resume are handled the
//! moment they arrive; everything else runs in order on one worker.

use crate::act::Task;
use crate::act::say;
use crate::apps::App;
use crate::instant::{Instant as Cmd1, parse};
use crate::pipe::{Line, Parent, Pipe, same_secret};
use crate::reader::{Control, Place, ReadError, Reader, Search, Where, program_of, window_process, window_title};
use crate::routine::{Routine, Run};
use crate::{approve, hooks, input, shot};
use sc_core::approval::{ANSWER_TIME, Question, confirm};
use sc_core::journal::Journal;
use sc_core::protocol::*;
use sc_core::result::StepResult;
use sc_core::rules::Trust;
use sc_core::session::Control as Stop;
use sc_core::step::{Action, Expect, Step, WindowAction};
use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{Sender, channel};
use std::time::Duration;
use windows::Win32::Foundation::{HWND, LPARAM, RECT};
use windows::Win32::Graphics::Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::BOOL;

mod commands;
mod field;
mod listen;
mod numbers;
mod orders;
mod pictures;
mod reading;
mod routines;
mod scope;
mod trust;

use commands::*;
pub use listen::run;
use pictures::*;
use reading::*;
use routines::*;
use scope::*;
pub use scope::{identity, windows};
use trust::*;

const READ_LIMIT: Duration = Duration::from_secs(2);
/// How long a read waits for an app that is only busy (a build, a game, an update).
const BUSY: Duration = Duration::from_secs(30);
/// Reading text from a picture: about 100 to 300 ms; more means Windows is stuck.
const OCR_LIMIT: Duration = Duration::from_secs(2);

/// Where routines and journals live. `SC_HANDS_DATA` moves it, for tests.
pub fn data_dir() -> PathBuf {
    std::env::var_os("SC_HANDS_DATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_default()).join("SpaceCommand"))
}

pub struct Hands {
    stop: Arc<Stop>,
    tell: Sender<Event>,
    reader: Reader,
    tasks: HashMap<String, Task>,
    /// The last 20 ended tasks, so a finished task can still become a routine (review 2).
    ended: VecDeque<(String, Task)>,
    /// A replay that halted, kept so the same call goes on at the same run and position.
    replays: HashMap<String, (String, Vec<String>, crate::routine::Replay)>,
    /// The stop number when the command being handled was asked (the worker sets it; tests leave it None).
    asked: Option<u64>,
    /// The stop number of the request being handled, taken once when it was accepted. Every task, reading and
    /// action of the request checks this one and never a newer one (review 12, #1).
    came: u64,
    /// The numbered controls of the last `Read` of each window, that reading's number, and the
    /// stop number then: a stop, lock or screen change makes old numbers invalid.
    reads: HashMap<u64, (u64, Vec<Control>, u64)>,
    /// Every window given out by `Windows` or `Read`, with who owned it then: a task's Instant acts only on one of
    /// these, still owned the same way (review 16, #1).
    given: HashMap<u64, (u32, u32, u64)>,
    /// Each scoped task's window list (review 19): see `Cmd::Scope` and `listed`.
    scopes: HashMap<String, Vec<(u64, Owner)>>,
    /// How far each scoped task may reach beyond its list (r25a): see `Reach`.
    reach: HashMap<String, Reach>,
    /// A task's window the person named (review of r26b, 3).
    named: HashMap<String, u64>,
    read_count: u64,
    /// Browser windows whose page was waited for once (`page_shown`), and whether they were in sight then.
    waited: std::collections::HashSet<(u64, bool)>,
    shots: VecDeque<Picture>,
    shot_count: u64,
    settings: HandsSettings,
    /// What can be opened (r33b): built in the background by `listen::run`, on demand in tests.
    pub(crate) pc: Arc<crate::pc::Index>,
    instant_count: u64,
    /// "Show me once": the recording running now, or the last one, until it is saved.
    shown: (Option<crate::teach::Recorder>, Option<crate::teach::Recording>),
    /// Number labels on screen now ("show numbers").
    numbers: Option<numbers::Shown>,
    /// r36o: the dictation that runs, and the marked text the AI is changing.
    dictation: field::Dictation,
    marked: Option<field::Marked>,
}

fn n_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}
fn file_name(p: &str) -> String {
    p.rsplit(['\\', '/']).next().unwrap_or(p).to_lowercase()
}
fn centre(c: &Control) -> [i32; 2] {
    [(c.area.left + c.area.right) / 2, (c.area.top + c.area.bottom) / 2]
}

impl Hands {
    pub fn new(stop: Arc<Stop>, tell: Sender<Event>) -> Self {
        // Until App sends settings, nothing acts and no picture leaves.
        let settings = HandsSettings {
            stop_key: String::new(),
            talk_key: String::new(),
            bar_key: String::new(),
            blocked_programs: vec![],
            takeover: true,
            others_input: false,
            undo_in_memory: false,
            mode: Mode::Ask,
            send_screen: SendScreen::Never,
            pointer_ms: 40,
            limits: Default::default(),
            trust: sc_core::rules::Trust::Always,
            folders: vec![],
        };
        let came = stop.generation();
        Self {
            stop,
            tell,
            reader: Reader::new(),
            tasks: HashMap::new(),
            ended: VecDeque::new(),
            replays: HashMap::new(),
            asked: None,
            came,
            reads: HashMap::new(),
            given: HashMap::new(),
            scopes: HashMap::new(),
            reach: HashMap::new(),
            named: HashMap::new(),
            read_count: 0,
            waited: Default::default(),
            shots: VecDeque::new(),
            shot_count: 0,
            settings,
            pc: Arc::default(),
            instant_count: 0,
            shown: (None, None),
            numbers: None,
            dictation: Default::default(),
            marked: None,
        }
    }

    /// The halted replay of `task`, taken, when the same routine and texts are asked again. Routine names ignore
    /// letter case, as their files do, so `trip` goes on with `Trip` and never starts it again (review 11, #9).
    fn halted_replay(&mut self, task: &str, routine: &str, texts: &[String]) -> Option<crate::routine::Replay> {
        self.halted(task, routine, texts)?;
        self.replays.remove(task).map(|(_, _, replay)| replay)
    }

    /// The halted run of this routine with these texts in `task`, if any.
    fn halted(&self, task: &str, routine: &str, texts: &[String]) -> Option<&crate::routine::Replay> {
        match self.replays.get(task) {
            Some((r, x, replay)) if r.to_lowercase() == routine.to_lowercase() && x == texts => Some(replay),
            _ => None,
        }
    }

    /// What a command gives back, with every blocked window's title cut from its texts: a step's error, a halted
    /// routine's reason, a receipt can name a window or control (review 13, #4).
    pub fn handle(&mut self, cmd: Cmd) -> Result<Reply, String> {
        let r = self.answer(cmd);
        match self.settings.blocked_programs.is_empty() {
            true => r,
            false => blind_reply(r, &self.blocked_titles()),
        }
    }

    /// Windows gives the number of a closed window to a new one: nothing read in the old one counts for it (r42).
    fn forget_gone(&mut self) {
        let given = &self.given;
        let same = |w: &u64| given.get(w).is_none_or(|g| identity(*w) == Some(*g));
        self.reads.retain(|w, _| same(w));
        self.waited.retain(|(w, _)| same(w));
    }

    fn answer(&mut self, cmd: Cmd) -> Result<Reply, String> {
        self.came = self.asked.take().unwrap_or_else(|| self.stop.generation());
        self.forget_gone();
        Ok(match cmd {
            Cmd::Windows => {
                let ws = hide_blocked(windows(), &self.settings.blocked_programs);
                ws.iter().for_each(|w| self.note(w.window));
                Reply::Windows(ws)
            }
            Cmd::Read { window } => self.see()?.read(window.unwrap_or_else(front))?,
            Cmd::Numbers { show: true } => self.see()?.read(front())?,
            Cmd::Numbers { show: false } => Reply::Done,
            Cmd::Find { window, text, kind, within, max } => {
                self.see()?.find(window.unwrap_or_else(front), text, kind, within, max)?
            }
            Cmd::Shot { of, max_side, png } => self.shot(&of, max_side, png)?,
            Cmd::Capture { area, name } => self.capture(&area, name.as_deref(), None, false)?,
            Cmd::Scope { task, window, reach, named } => self.open_scope(task, window, reach, named)?,
            Cmd::In { task, ask } => self.in_task(task, *ask)?,
            Cmd::Begin { task, name, max_steps } => self.begin(task, name, max_steps)?,
            Cmd::Asked { task, words, away } => self.take_words(task, words, away)?,
            Cmd::Step { task, n, read, window, target, action, expect } => {
                self.step(task, n, read, window, target, action, expect)?
            }
            Cmd::LookAgain { task } => Reply::Settled(
                self.see()?.tasks.get_mut(&task).ok_or("there is no open task with this id")?.look_again().map_err(disk)?,
            ),
            Cmd::End { task, planned } => self.end_task(task, planned)?,
            Cmd::SaveRoutine { task, name, keep_texts } => self.save_task_routine(task, name, keep_texts)?,
            Cmd::Replay { task, routine, window, texts, from } => self.replay_routine(task, routine, window, texts, from)?,
            Cmd::DeleteRoutine { name } => {
                std::fs::remove_file(routine_path(&name)?).map_err(|_| "there is no routine with this name")?;
                Reply::Done
            }
            Cmd::Routines => Reply::Routines(routines()),
            Cmd::Record { on: true, .. } => self.record_start()?,
            Cmd::Record { on: false, keep: false } => self.record_cancel(),
            Cmd::RecordState => Reply::Answer(crate::teach::recording()),
            Cmd::Record { on: false, keep: true } => self.record_keep()?,
            Cmd::SaveRecording { name, fields, keep } => self.save_recording(name, fields, keep)?,
            Cmd::Pc(order) => self.pc_order(&order),
            Cmd::ForgetUndo => {
                crate::journal_undo::forget().map(|()| Reply::Done).map_err(|e| format!("Your undo list was not deleted: {e}"))?
            }
            Cmd::CanUndo => {
                let e = crate::journal_undo::can_undo(&|w, who| who.is_some() && identity(w) == *who);
                Reply::CanUndo { at: e.as_ref().map_or(0, |e| e.at), what: e.map(|e| e.what) }
            }
            Cmd::Known => {
                let (programs, profiles) = crate::pc::known(&self.pc);
                Reply::Known { programs, profiles }
            }
            Cmd::Instant { text, window } => {
                // A person moving the mouse takes over an instant command too (review 2).
                hooks::set_active(true);
                let r = self.instant(&text, window, None);
                hooks::set_active(self.acting());
                let (r, opened) = r?;
                self.proven(None, opened, Reply::Instant(r))
            }
            Cmd::Confirm { title, detail } => self.confirm_with_person(title, detail),
            Cmd::Settings(s) => self.apply_settings(s),
            Cmd::Hello { .. } | Cmd::Stop | Cmd::Resume => return Err("handled on arrival".into()),
        })
    }

    #[allow(clippy::too_many_arguments)]
    /// One step of the AI's plan in a task's window, after every check of what it may touch.
    fn step(
        &mut self,
        task: String,
        n: u32,
        read: Option<u64>,
        window: u64,
        target: Target,
        action: Act,
        expect: Option<Expect>,
    ) -> Result<Reply, String> {
        self.may_act()?;
        if !self.tasks.contains_key(&task) {
            return Err("there is no open task with this id".into());
        }
        // Window 0: the task has none, and only a step that touches none may run so (r39zi).
        let free = window == 0 && matches!(&action, Act::Do(a) if a.outside());
        if let Err(why) = self.scoped(&task, Some(window)).map(drop).or_else(|e| if free { Ok(()) } else { Err(e) }) {
            return Ok(Reply::Step(StepResult::Refused(why)));
        }
        // A browser's new title proves a link only in a window of the task's own (review 19, #3).
        let listed = self.own(&task);
        // Only the window the person named counts as a terminal they asked for (audit row 2, review of r26b).
        let persons = self.persons_windows(&task);
        let t = self.tasks.get_mut(&task).ok_or("gone")?;
        t.approvals.asked_windows = persons;
        t.allowed = listed;
        // A copy becomes the write it is, with the text read now: the same rules, undo and proof as any other.
        let (action, expect, from) = match action {
            Act::Copy { window: source, read, target, append } => match self.source(&task, source, read, &target) {
                Ok((name, text)) => {
                    let from = format!("{name} from {}", window_title(source));
                    match append {
                        true => (Act::Do(Action::Append(text)), None, Some(from)),
                        false => (Act::Do(Action::SetText(text.clone())), Some(Expect::TextIs(text)), Some(from)),
                    }
                }
                Err(why) => return Ok(Reply::Step(StepResult::Refused(why))),
            },
            other => (other, expect, None),
        };
        let before = self.tasks.get(&task).map_or(0, |t| t.did().len());
        let mut ask = asker(self.tell.clone());
        let about_window = matches!(action, Act::Do(Action::Window(_)));
        if let Act::Do(a @ Action::RunCommand { .. }) = action {
            return self.command_step(&task, n, a, &mut ask);
        }
        let result = match action {
            Act::Do(Action::OpenApp { path, by_person }) => {
                let said = path.to_string_lossy().to_string();
                let (found, start) = match path_app(&said) {
                    Some(app) => (Ok(app), false),
                    None => (self.find_app(&said), true),
                };
                match found {
                    Ok(app) => self.tasks.get_mut(&task).ok_or("gone")?.open_app(Some(n), &app, by_person, start, &mut ask),
                    Err(why) => Ok(StepResult::DidNotHappen(why)),
                }
            }
            // Idea 7: a link opens in our own Edge, in the background (page.rs).
            Act::Do(Action::OpenLink { url, by_person }) if crate::page::available() && crate::page::may_open(&url) => {
                let t = self.tasks.get_mut(&task).ok_or("gone")?;
                crate::page::open_link(t, n, &url, by_person, &mut ask, &data_dir())
            }
            Act::Do(Action::OpenLink { url, by_person }) => {
                self.tasks.get_mut(&task).ok_or("gone")?.open_link(Some(n), &url, by_person, &mut ask)
            }
            Act::Do(Action::File(op)) => self.tasks.get_mut(&task).ok_or("gone")?.file(n, op, window, &mut ask),
            Act::Do(a) if crate::page::owns(window) => {
                let step = Step { action: a, expect: expect.unwrap_or(Expect::Nothing) };
                crate::page::step(self.tasks.get_mut(&task).ok_or("gone")?, n, window, read, &target, &step, &mut ask)
            }
            _ if crate::page::owns(window) => {
                Ok(StepResult::Refused("on a page I opened I can only type, choose, switch and press".into()))
            }
            action => match self.resolve(window, read, &target, action) {
                Ok((at, action)) => {
                    let step = Step { action, expect: expect.unwrap_or(Expect::Nothing) };
                    self.tasks.get_mut(&task).ok_or("gone")?.act_n(n, window, &at, &step, &mut ask)
                }
                // Nothing is forbidden here, the screen only changed: the AI reads again and goes on.
                Err(why) if why.ends_with("read again") => Ok(StepResult::DidNotHappen(why)),
                Err(why) => Ok(StepResult::Refused(why)),
            },
        };
        if !about_window && !free {
            self.worked_in(&task, window);
        }
        let result = result.map_err(disk)?;
        if let (Some(from), Some(t)) = (from, self.tasks.get_mut(&task)) {
            t.copied_since(before, &from);
        }
        let opened = self.tasks.get_mut(&task).and_then(|t| t.opened.take());
        let seen = matches!(result, StepResult::Seen(_));
        Ok(self.proven(Some(&task), opened.filter(|_| seen), Reply::Step(result)))
    }

    /// A command the AI runs, with its output saved and shown.
    fn command_step(&mut self, task: &str, n: u32, a: Action, ask: &mut impl FnMut(&Question) -> bool) -> Result<Reply, String> {
        let t = self.tasks.get_mut(task).ok_or("gone")?;
        let step = Step { action: a, expect: Expect::Nothing };
        let (result, ran) = t.run_command(Some(n), step, ask, &data_dir().join("commands")).map_err(disk)?;
        let reply = Box::new(Reply::Step(result));
        Ok(match ran {
            Some(r) => Reply::Ran { code: r.code, output: r.output, saved: r.saved.map(|p| p.display().to_string()), reply },
            None => *reply,
        })
    }

    /// Ends a task: its plan is written and its receipt made; the last 20 ended stay for saving as routines.
    fn end_task(&mut self, task: String, planned: u32) -> Result<Reply, String> {
        self.scopes.remove(&task);
        self.reach.remove(&task);
        self.named.remove(&task);
        let mut t = self.tasks.remove(&task).ok_or("there is no open task with this id")?;
        self.replays.remove(&task);
        hooks::set_active(self.acting());
        // A plan that could not be written is passed on: the outcome would not be true (review 2).
        t.plan(planned.max(t.last_number()) as usize).map_err(disk)?;
        t.task_ended();
        let ended = Reply::Ended { outcome: t.outcome(), receipt: t.receipt() };
        self.ended.push_back((task, t));
        if self.ended.len() > 20 {
            self.ended.pop_front();
        }
        Ok(ended)
    }

    /// The person is asked in Hands' own window; nothing happens without their yes.
    fn confirm_with_person(&mut self, title: String, detail: String) -> Reply {
        let (title, details) = confirm(&title, &detail);
        let _ = self.tell.send(Event::Asking { title: title.clone() });
        hooks::set_asking(true);
        let yes = approve::ask_text(&title, &details, "Nothing happens without your yes.", ANSWER_TIME);
        hooks::set_asking(false);
        let _ = self.tell.send(Event::Answered { yes });
        Reply::Answer(yes)
    }

    /// New settings from the app, applied at once to every open task.
    fn apply_settings(&mut self, s: HandsSettings) -> Reply {
        // A refused set keeps the keys in use; the app already told the person why (FUNC-005).
        for key in hooks::set_keys(&s.stop_key, &s.talk_key, &s.bar_key).unwrap_or_default() {
            let _ = self.tell.send(Event::KeyTaken { key });
        }
        hooks::set_takeover(s.takeover);
        hooks::set_others(s.others_input);
        // Nothing, or a program blocked now, ends a recording that started before (review 9, rank 1).
        if s.send_screen == SendScreen::Never || s.blocked_programs != self.settings.blocked_programs {
            crate::teach::cancel();
        }
        crate::input::MOST_HOLD_S.store(s.limits.hold_s.clamp(1, 3600), std::sync::atomic::Ordering::Relaxed);
        crate::reader::MOST_CONTROLS
            .store((s.limits.controls as usize).clamp(100, 100_000), std::sync::atomic::Ordering::Relaxed);
        if let Err(e) = crate::journal_undo::keep_in_memory(s.undo_in_memory) {
            eprintln!("the undo list is still on disk: {e}");
        }
        self.settings = s;
        let glide = Duration::from_millis(self.settings.pointer_ms.min(1000) as u64);
        for t in self.tasks.values_mut() {
            t.blocked = self.settings.blocked_programs.clone();
            t.blind = self.settings.send_screen == SendScreen::Never;
            t.move_time = glide;
            t.approvals.trust = task_trust(self.settings.trust, t.person_here);
            // The front question follows the trust the task has now, either way (r25a).
            match t.approvals.trust {
                Trust::Full => t.ask_front = None,
                _ => _ = t.ask_front.get_or_insert_with(|| front_asker(self.tell.clone())),
            }
            t.approvals.folders = self.settings.folders.clone();
        }
        Reply::Done
    }

    /// A task is open that is not a routine halted to wait for the person.
    /// Find scrolls only where acting is allowed and while no Stop came since it was asked (review 13, #6).
    /// The ticket is taken first, so a Stop between the two checks is seen by one of them.
    fn scroll_ticket(&self) -> Option<(Arc<Stop>, sc_core::session::Ticket)> {
        let t = self.stop.ticket()?;
        (self.may_act().is_ok() && self.came == self.stop.generation()).then(|| (self.stop.clone(), t))
    }

    fn acting(&self) -> bool {
        self.tasks.keys().any(|t| !self.replays.contains_key(t))
    }

    /// Only the "act" mode may act. Hands enforces it itself.
    fn may_act(&self) -> Result<(), String> {
        match self.settings.mode {
            Mode::Act => Ok(()),
            Mode::Ask => Err("Space Command is set to only answer, so it does not act".into()),
            Mode::Guide => Err("Space Command is set to guide, so it shows you instead of acting".into()),
        }
    }
}

/// After a crash, unfinished steps are settled by looking at the real result, never repeated.
fn recover_journals() {
    let Ok(dir) = std::fs::read_dir(data_dir().join("journal")) else { return };
    for e in dir.flatten() {
        if e.path().extension().is_some_and(|x| x == "jsonl") {
            // A task still running elsewhere is locked and refuses; that is fine.
            let _ = Journal::recover(&e.path());
        }
    }
}

fn said(r: StepResult, done: &str) -> Result<Option<String>, String> {
    match r {
        StepResult::Seen(_) => Ok(Some(done.into())),
        // The exact reason is in the journal; a person needs only this.
        StepResult::Unknown(_) => Ok(Some("I sent it, but saw no change".into())),
        StepResult::DidNotHappen(why) | StepResult::Refused(why) => Err(why),
        StepResult::Expired => Err("nobody answered, so I did not do it".into()),
        StepResult::Stopped => Err("stopped".into()),
    }
}

fn disk(e: std::io::Error) -> String {
    format!("I could not write the journal, so I did nothing more: {e}")
}

/// App's process: its windows are never Hands' targets, even when they may show in recordings.
static APP: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
fn app() -> u32 {
    APP.load(std::sync::atomic::Ordering::SeqCst)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Review 8b, ranked #2: with "Nothing" no Hands command reads a window, also Instant and targeted steps.
    #[test]
    fn nothing_is_enforced_inside_every_command() {
        let (tx, _rx) = std::sync::mpsc::channel();
        let mut h = Hands::new(Arc::new(Stop::default()), tx);
        h.settings.mode = Mode::Act;
        // The room starts with no window at all, and this needs one of another program.
        struct Other(std::process::Child);
        impl Drop for Other {
            fn drop(&mut self) {
                let _ = self.0.kill();
            }
        }
        let _other = crate::in_room().then(|| {
            use std::os::windows::process::CommandExt;
            let mut c = std::process::Command::new(r"C:\Windows\System32\cmd.exe");
            let c = Other(c.arg("/k").creation_flags(0x10 /* CREATE_NEW_CONSOLE */).spawn().unwrap());
            let end = std::time::Instant::now() + Duration::from_secs(20);
            while scope::front() == 0 && std::time::Instant::now() < end {
                std::thread::sleep(Duration::from_millis(50));
            }
            c
        });
        for text in ["click zqxv no such button", "click 3"] {
            let e = h.handle(Cmd::Instant { text: text.into(), window: None }).unwrap_err();
            assert!(e.contains("Nothing"), "{text}: {e}");
        }
        // Titles are served under Nothing: Switch matches titles only, and no match goes to the AI (r10a3).
        assert!(matches!(
            h.handle(Cmd::Instant { text: "switch to zqxv no such window".into(), window: None }),
            Ok(Reply::Instant(None))
        ));
        for t in [Target::Control { kind: sc_core::step::Kind::Button, name: "Save".into() }, Target::Number(1)] {
            let e = h.resolve(1, Some(1), &t, Act::Do(Action::Press)).unwrap_err();
            assert!(e.contains("Nothing"), "{t:?}: {e}");
        }
    }

    /// r39zi: a task with no window does a file step (this one finds no such file) and nothing that needs a window.
    #[test]
    fn a_file_step_needs_no_window() {
        temp_data();
        let (tx, _rx) = std::sync::mpsc::channel();
        let mut h = Hands::new(Arc::new(Stop::default()), tx);
        h.settings.mode = Mode::Act;
        let task = format!("r39zi-{}", n_ms());
        h.handle(Cmd::Scope { task: task.clone(), window: None, reach: Reach::Listed, named: false }).unwrap();
        h.handle(Cmd::Begin { task: task.clone(), name: "x".into(), max_steps: 5 }).unwrap();
        let mut step = |n, window, action| {
            let target = Target::Nothing;
            h.handle(Cmd::Step { task: task.clone(), n, read: None, window, target, action: Act::Do(action), expect: None })
        };
        let gone = || {
            let path = std::env::temp_dir().join("sc-r39zi-none.txt");
            Action::File(sc_core::step::FileOp::Rename { path, to: "b.txt".into() })
        };
        let r = step(1, 0, gone());
        assert!(matches!(r, Ok(Reply::Step(StepResult::DidNotHappen(_)))), "{r:?}");
        for (window, action) in [(0, Action::Press), (0, Action::Keys("enter".into())), (1, gone())] {
            let r = step(2, window, action);
            assert!(matches!(r, Ok(Reply::Step(StepResult::Refused(_)))), "{r:?}");
        }
        crate::hooks::set_active(false);
    }

    /// Review 9, rank 1: recording is part of Stop, pause and Nothing. Nothing and pause refuse it; Stop and a
    /// change to Nothing or the blocked programs end it, and what was shown is not kept. One test: the tap is global.
    #[test]
    fn recording_obeys_stop_pause_and_nothing() {
        let _one = crate::teach::ONE_TAP.lock().unwrap_or_else(|e| e.into_inner());
        let (tx, _rx) = std::sync::mpsc::channel();
        let mut h = Hands::new(Arc::new(Stop::default()), tx);
        let on = Cmd::Record { on: true, keep: true };
        assert!(h.handle(on.clone()).unwrap_err().contains("Nothing"), "Nothing refuses recording");
        h.settings.send_screen = SendScreen::Window;
        h.stop.stop();
        assert!(h.handle(on.clone()).is_err(), "paused: no recording");
        h.stop.resume();
        let end = |h: &mut Hands| match h.handle(Cmd::Record { on: false, keep: true }) {
            Ok(Reply::Recorded { steps, left_out, .. }) => (steps.len(), left_out.join(" ")),
            r => panic!("{r:?}"),
        };
        // Stop (the button, the key, pause) ends it: a new one can start, and no step is kept.
        h.handle(on.clone()).unwrap();
        hooks::halt(StopBy::App);
        crate::teach::raw(crate::teach::Raw::Key(0x41));
        assert_eq!(end(&mut h), (0, "Recording ended by Stop, so nothing was kept.".into()));
        // Settings to Nothing, or a newly blocked program, end it too.
        h.handle(on.clone()).unwrap();
        let mut s = h.settings.clone();
        s.send_screen = SendScreen::Never;
        h.handle(Cmd::Settings(s.clone())).unwrap();
        assert_eq!(end(&mut h).0, 0);
        s.send_screen = SendScreen::Window;
        h.handle(Cmd::Settings(s.clone())).unwrap();
        h.handle(on.clone()).unwrap();
        s.blocked_programs.push("notepad.exe".into());
        h.handle(Cmd::Settings(s)).unwrap();
        assert_eq!(end(&mut h).0, 0);
        assert!(h.handle(Cmd::Record { on: false, keep: true }).is_err(), "nothing is recording now");
        // r10a2: the state is asked without ending it, and `keep: false` ends it and drops what was shown.
        h.handle(on.clone()).unwrap();
        assert_eq!(h.handle(Cmd::RecordState).unwrap(), Reply::Answer(true));
        assert_eq!(h.handle(Cmd::RecordState).unwrap(), Reply::Answer(true), "asking ended it");
        assert_eq!(h.handle(Cmd::Record { on: false, keep: false }).unwrap(), Reply::Done);
        assert_eq!(h.handle(Cmd::RecordState).unwrap(), Reply::Answer(false));
        assert!(
            h.handle(Cmd::SaveRecording { name: "x".into(), fields: vec![], keep: vec![] })
                .unwrap_err()
                .contains("no recording to save"),
            "steps kept"
        );
        assert_eq!(h.handle(Cmd::Record { on: false, keep: false }).unwrap(), Reply::Done, "dropping twice is fine");
        // Review 10, #1: Record found no pause, then Stop came (stop first, then the tap) before the tap was
        // installed. The recording never starts.
        assert!(h.stop.ticket().is_some());
        h.stop.stop();
        crate::teach::cancel();
        assert!(crate::teach::Recorder::start(vec![], &h.stop, h.stop.generation()).is_err());
        assert!(!crate::teach::recording(), "a Stop before the tap still ends the recording");
        // Review 11, #1: a Record asked before a Stop and still waiting after Resume never starts.
        h.stop.resume();
        let came = h.stop.generation();
        h.stop.stop();
        h.stop.resume();
        h.asked = Some(came);
        assert!(h.handle(on.clone()).is_err(), "a ticket from before the Stop started a recording");
        assert!(!crate::teach::recording());
        h.handle(on.clone()).unwrap();
        h.handle(Cmd::Record { on: false, keep: false }).unwrap();
    }

    /// Tests that write routines or journals use one temp folder, set once, so parallel tests agree on it.
    pub(super) fn temp_data() {
        static ONCE: std::sync::Once = std::sync::Once::new();
        let dir = std::env::temp_dir().join(format!("sc-hands-lib-{}", std::process::id()));
        ONCE.call_once(|| {
            // Left by an earlier run with the same process id.
            let _ = std::fs::remove_dir_all(&dir);
            unsafe { std::env::set_var("SC_HANDS_DATA", dir) }
        });
    }

    /// Review 12, #1: a request accepted before a Stop and handled after Resume keeps its own stop number: a new
    /// task (Begin, instant commands) and a Continue of a halted replay both end, never adopting the newer one.
    #[test]
    fn a_request_from_before_a_stop_never_adopts_the_newer_stop_number() {
        temp_data();
        let (tx, _rx) = std::sync::mpsc::channel();
        let mut h = Hands::new(Arc::new(Stop::default()), tx);
        h.settings.mode = Mode::Act;
        let begin = |task: &str| Cmd::Begin { task: task.into(), name: "x".into(), max_steps: 5 };
        let old = h.stop.generation();
        h.stop.stop();
        h.stop.resume();
        h.asked = Some(old);
        h.handle(begin("a")).unwrap();
        assert_eq!(h.tasks.get_mut("a").unwrap().guards().generation, old, "Begin adopted the newer stop number");
        // Continue: the task and its halted replay are from now; the Continue was accepted before a Stop.
        h.handle(begin("b")).unwrap();
        let r = crate::routine::Routine::from_steps("Trip", std::iter::empty(), |_| true);
        h.replays.insert("b".into(), ("Trip".into(), vec![], r.replay(&[]).unwrap()));
        let came = h.stop.generation();
        h.stop.stop();
        h.stop.resume();
        h.asked = Some(came);
        let _ = h.handle(Cmd::Replay { task: "b".into(), routine: "Trip".into(), window: 0, texts: vec![], from: None });
        crate::hooks::set_active(false);
        assert_eq!(h.tasks.get_mut("b").unwrap().guards().generation, came, "Continue adopted the newer stop number");
    }

    /// Review 11, #9: Continue under another letter case takes up the same halted replay.
    #[test]
    fn continue_in_another_letter_case_takes_the_halted_replay() {
        let (tx, _rx) = std::sync::mpsc::channel();
        let mut h = Hands::new(Arc::new(Stop::default()), tx);
        let r = crate::routine::Routine::from_steps("Trip", std::iter::empty(), |_| true);
        h.replays.insert("t".into(), ("Trip".into(), vec![], r.replay(&[]).unwrap()));
        assert!(h.halted_replay("t", "trip", &[]).is_some());
        assert!(h.halted_replay("t", "trip", &[]).is_none(), "taken once");
    }

    /// Review 10, #4 and #7: a save that fails later (a name in use) keeps the recording for Replace, and the first
    /// save keeps no text typed in a password box or a private window.
    #[test]
    fn a_recording_is_kept_until_dropped_and_private_text_is_never_kept() {
        use crate::teach::{Recording, Shown};
        use sc_core::step::Kind;
        let (tx, _rx) = std::sync::mpsc::channel();
        let mut h = Hands::new(Arc::new(Stop::default()), tx);
        let shown = |password: bool, title: &str| {
            let place = Where::Control(Place::named(Kind::Edit, "To"));
            let mut seen =
                crate::ocr::controls(0, vec![crate::ocr::Text { text: "To".into(), area: [0; 4] }], &[]).remove(0).seen;
            (seen.password, seen.window_title, seen.program) = (password, title.into(), "app.exe".into());
            let step = sc_core::step::Step { action: Action::SetText("a".into()), expect: Expect::TextIs("a".into()) };
            Recording { steps: vec![Shown { place, seen, step }], left_out: vec![] }
        };
        temp_data();
        let name = format!("r13a test {}", std::process::id());
        let save = |h: &mut Hands, keep: bool| {
            h.handle(Cmd::SaveRecording { name: name.clone(), fields: vec!["To".into()], keep: vec![keep] })
        };
        for (password, title) in [(true, ""), (false, "Inbox - Gmail")] {
            h.shown.1 = Some(shown(password, title));
            assert!(save(&mut h, true).unwrap_err().contains("private place"), "{password} {title}");
            assert!(!routine_path(&name).unwrap().exists());
        }
        h.shown.1 = Some(shown(false, "Notes"));
        assert!(save(&mut h, true).is_ok());
        std::fs::remove_file(routine_path(&name).unwrap()).unwrap();
        assert!(save(&mut h, true).is_ok(), "the recording is still there after a save");
        std::fs::remove_file(routine_path(&name).unwrap()).unwrap();
        h.handle(Cmd::Record { on: false, keep: false }).unwrap();
        assert!(save(&mut h, true).unwrap_err().contains("no recording"));
    }

    /// Audit row 30 (r26b): how long keys may be held and how many controls a read lists follow the settings, with
    /// larger defaults (60 s, 10,000).
    #[test]
    fn caps_follow_the_settings() {
        let _one = crate::teach::ONE_TAP.lock().unwrap_or_else(|e| e.into_inner());
        let (tx, _rx) = std::sync::mpsc::channel();
        let mut h = Hands::new(Arc::new(Stop::default()), tx);
        assert_eq!((crate::input::most_hold(), crate::reader::most_controls()), (Duration::from_secs(60), 10_000));
        let mut s = h.settings.clone();
        s.limits = sc_core::protocol::HandsLimits { hold_s: 120, controls: 20_000 };
        h.handle(Cmd::Settings(s.clone())).unwrap();
        assert_eq!((crate::input::most_hold(), crate::reader::most_controls()), (Duration::from_secs(120), 20_000));
        // Review of r26b: a cap has an upper bound too.
        s.limits.controls = u32::MAX;
        h.handle(Cmd::Settings(s.clone())).unwrap();
        assert_eq!(crate::reader::most_controls(), 100_000);
        s.limits = Default::default();
        h.handle(Cmd::Settings(s)).unwrap();
    }
}
