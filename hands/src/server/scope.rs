//! Which windows a task may use (its list, the person's, Full access), the open windows, and the Never touch
//! list cutting blocked windows out of what is read or said.

use super::*;

impl Hands {
    /// Opens a task's window list, once: a second Scope never adds a window (review 19).
    pub(super) fn open_scope(&mut self, task: String, window: Option<u64>, reach: Reach, named: bool) -> Result<Reply, String> {
        if self.scopes.contains_key(&task) {
            return Err("this task already has its window list".into());
        }
        let list = match window {
            Some(w) => vec![(w, identity(w).ok_or("that window is gone")?)],
            None => vec![],
        };
        if self.scopes.len() >= 64 {
            let open = &self.tasks;
            self.scopes.retain(|t, _| open.contains_key(t));
            self.reach.retain(|t, _| open.contains_key(t));
            self.named.retain(|t, _| open.contains_key(t));
        }
        self.reach.insert(task.clone(), reach);
        if let (true, Some(w)) = (named, window) {
            self.named.insert(task.clone(), w);
        }
        self.scopes.insert(task, list);
        Ok(Reply::Done)
    }

    /// Titles of the windows of blocked programs, to cut from what a reading says.
    pub(super) fn blocked_titles(&self) -> Vec<String> {
        windows().into_iter().filter(|w| self.never(w).is_some()).map(|w| w.title).collect()
    }

    /// Windows nothing may read or picture: blocked programs, and the window in front while a
    /// password field has the focus (review 15).
    pub(super) fn private(&mut self) -> Vec<Win> {
        let password = self.reader.run(READ_LIMIT, |ui| ui.focused_password()).unwrap_or(true);
        let fg = unsafe { GetForegroundWindow() }.0 as u64;
        windows().into_iter().filter(|w| self.never(w).is_some() || (password && w.window == fg)).collect()
    }

    /// Task `by` worked in `window`: a switch held open by another task of the request now gives the person's place
    /// back when that task ends (f31; review 11, #6).
    pub(super) fn worked_in(&mut self, by: &str, window: u64) {
        self.tasks.iter_mut().filter(|(id, _)| *id != by).for_each(|(_, t)| t.worked_in(window));
    }

    /// A proven window becomes one Hands gave out, and comes back with the reply (review 18, #1).
    /// In a scoped task `task`, the proven window joins its list: the only way one is added after `Scope` (review 19).
    pub(super) fn proven(&mut self, task: Option<&str>, window: Option<u64>, reply: Reply) -> Reply {
        if let Some(w) = window {
            self.note(w);
            if let (Some(list), Some(id)) = (task.and_then(|t| self.scopes.get_mut(t)), identity(w))
                && !list.contains(&(w, id))
            {
                list.push((w, id));
            }
        }
        opened_reply(window, reply, identity)
    }

    /// "Continue from step N" after the routine's program was closed and opened again (r31c2): a halted run whose
    /// listed windows are all gone takes `window` into its list when the routine's next step is in that window's
    /// program. Every step still checks program, class and control; no other command adds a window.
    pub(super) fn reopened(&mut self, task: &str, routine: &str, texts: &[String], window: u64) {
        let next = self.halted(task, routine, texts).and_then(|r| r.next_program());
        let program = crate::reader::program_of(crate::reader::window_process(window)).0;
        if next == Some(program.as_str())
            && self.own(task).is_empty()
            && let (Some(list), Some(id)) = (self.scopes.get_mut(task), identity(window))
        {
            list.push((window, id));
        }
    }

    /// The one check of every scoped task's window (review 19): `Ok(window)` only for a window on its list. A task with
    /// no list (the App's own) is not limited; `In` always needs one.
    pub(super) fn scoped(&self, task: &str, window: Option<u64>) -> Result<u64, String> {
        match self.scopes.get(task) {
            Some(_) if self.reach(task) == Reach::Any => self.unblocked(window),
            Some(list) => listed(list, window, identity),
            None => window.ok_or_else(|| "no window was named".into()),
        }
    }

    fn reach(&self, task: &str) -> Reach {
        self.reach.get(task).copied().unwrap_or_default()
    }

    /// Full access: any open window but the owner's blocked programs (r25a).
    fn unblocked(&self, window: Option<u64>) -> Result<u64, String> {
        let w = window.ok_or("name the window to use")?;
        let win = windows().into_iter().find(|x| x.window == w).ok_or("that window is gone")?;
        match self.never(&win) {
            Some(entry) => Err(sc_core::rules::never_touch_refusal(entry)),
            None => Ok(w),
        }
    }

    /// The entry of the person's Never touch list that covers this window (`rules::never_touch`, the one check).
    pub(super) fn never(&self, w: &Win) -> Option<&str> {
        sc_core::rules::never_touch(&self.settings.blocked_programs, &w.program, &w.title)
    }

    /// The task's listed windows that it still owns, each checked by `scoped` (review 20, #4).
    pub(super) fn own(&self, task: &str) -> Vec<u64> {
        let list = self.scopes.get(task).into_iter().flatten();
        list.filter_map(|&(w, _)| self.scoped(task, Some(w)).ok()).collect()
    }

    /// The task's window the person named, while it is still the task's (review of r26b, 3).
    pub(super) fn persons_windows(&self, task: &str) -> Vec<u64> {
        self.named.get(task).copied().filter(|w| self.own(task).contains(w)).into_iter().collect()
    }

    /// A command sent in a task (`Cmd::In`): only on the task's own windows.
    pub(super) fn in_task(&mut self, task: String, cmd: Cmd) -> Result<Reply, String> {
        if !self.scopes.contains_key(&task) {
            return Err("this task has no window list, so it may use no window".into());
        }
        Ok(match cmd {
            // Only the task's own windows, blocked programs still hidden (review 20, #3).
            Cmd::Windows => {
                let (own, any) = (self.own(&task), self.reach(&task) == Reach::Any);
                let ws = hide_blocked(windows(), &self.settings.blocked_programs);
                Reply::Windows(ws.into_iter().filter(|w| any || own.contains(&w.window)).collect())
            }
            Cmd::Read { window } => {
                let w = self.scoped(&task, window)?;
                self.see()?.read(w)?
            }
            Cmd::Find { window, text, kind, within, max } => {
                let w = self.scoped(&task, window)?;
                self.see()?.find(w, text, kind, within, max)?
            }
            Cmd::Shot { of, max_side, png } => {
                match &of {
                    Area::Window(w) => _ = self.scoped(&task, Some(*w))?,
                    // The person named the screen, or gave full access: any part of it (r25a).
                    Area::Region(_) | Area::Screen { .. } if self.reach(&task) >= Reach::Screen => {}
                    Area::Region(r) => {
                        // Cut only from the last picture, and only when that was of one of the task's windows (review 20, #4).
                        let source = crop_source(*r, self.shots.back().map(|p| (p.source, p.drawn_by)));
                        if !self.scoped(&task, source).is_ok_and(|w| inside(*r, area(w))) {
                            return Err("that part of the screen is not inside this task's window, so I took no picture".into());
                        }
                    }
                    Area::Screen { .. } => return Err("a task may not take a picture of the whole screen".into()),
                }
                self.shot(&of, max_side, png)?
            }
            // r25b: a task captures only its own windows, a control in one, or a region inside one.
            Cmd::Capture { area, name } => {
                let screen = self.reach(&task) >= Reach::Screen;
                let drawn_by = match &area {
                    Capture::Window { window, .. } | Capture::Control { window, .. } => {
                        self.scoped(&task, *window).map(|_| None)?
                    }
                    // Inside its own window: drawn by that window, so one covering it never shows (review of r25b, #3).
                    Capture::Region { x, y, w, h } => {
                        let r = [*x, *y, x.saturating_add(*w), y.saturating_add(*h)];
                        match self.own(&task).into_iter().find(|&o| inside(r, self::area(o))) {
                            Some(o) => Some(o),
                            // The person named the screen, or Full access (r25a): a screen copy, private windows grey.
                            None if screen => None,
                            None => {
                                return Err(
                                    "that part of the screen is not inside this task's window, so I took no screenshot".into()
                                );
                            }
                        }
                    }
                    _ if screen => None,
                    _ => return Err("a task takes screenshots only of its own window. Ask the person to say it".into()),
                };
                self.capture(&area, name.as_deref(), drawn_by, false)?
            }
            Cmd::Instant { text, window } => {
                hooks::set_active(true);
                let r = self.instant(&text, window, Some(&task));
                hooks::set_active(self.acting());
                let (r, opened) = r?;
                self.proven(Some(&task), opened, Reply::Instant(r))
            }
            _ => return Err("only reading, finding, pictures and instant commands are sent in a task".into()),
        })
    }

    /// The first owner seen is kept: a window number later reused by another program never takes its place.
    pub(super) fn note(&mut self, window: u64) {
        if let Some(id) = identity(window) {
            self.given.entry(window).or_insert(id);
        }
    }
}

pub(super) type Owner = (u32, u32, u64);

/// Is `window` on a task's `list`, still owned by the same process (`who`)? The window in front is never assumed.
fn listed(list: &[(u64, Owner)], window: Option<u64>, who: impl Fn(u64) -> Option<Owner>) -> Result<u64, String> {
    let w = window.ok_or("this task may not use the window in front. Ask the person which window to use")?;
    match list.iter().any(|&(x, id)| x == w && who(w) == Some(id)) {
        true => Ok(w),
        false => Err("that window is not this task's, so I did nothing. Ask the person first".into()),
    }
}

/// `reply` as an `Opened` when `window` was proven and its owner is known (review 18, #1).
fn opened_reply(window: Option<u64>, reply: Reply, who: impl Fn(u64) -> Option<(u32, u32, u64)>) -> Reply {
    match window.and_then(|w| Some((w, who(w)?))) {
        Some((window, (_, process, created))) => {
            Reply::Opened { window: NewWindow { window, process, created }, reply: Box::new(reply) }
        }
        None => reply,
    }
}

/// Who owns a window: its thread, its process and when that process started, so a reused window number is told apart.
pub fn identity(window: u64) -> Option<(u32, u32, u64)> {
    use windows::Win32::Foundation::{CloseHandle, FILETIME};
    use windows::Win32::System::Threading::{GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION};
    let mut pid = 0;
    let thread = unsafe { GetWindowThreadProcessId(HWND(window as *mut _), Some(&mut pid)) };
    if thread == 0 {
        return None;
    }
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let (mut c, mut x, mut k, mut u) = (FILETIME::default(), FILETIME::default(), FILETIME::default(), FILETIME::default());
        let ok = GetProcessTimes(h, &mut c, &mut x, &mut k, &mut u).is_ok();
        let _ = CloseHandle(h);
        ok.then_some((thread, pid, (c.dwHighDateTime as u64) << 32 | c.dwLowDateTime as u64))
    }
}

pub(super) fn front() -> u64 {
    #[cfg(test)]
    if let Some(w) = FRONT.get() {
        return w;
    }
    let all = windows();
    all.iter().find(|w| w.front).or(all.first()).map_or(0, |w| w.window)
}

// A test's window in front; 0 is none, as on a desktop where only our own window is open.
#[cfg(test)]
thread_local!(pub(super) static FRONT: std::cell::Cell<Option<u64>> = const { std::cell::Cell::new(None) });

pub(super) fn area(window: u64) -> [i32; 4] {
    shot::area_rect(&Area::Window(window)).unwrap_or_else(|_| {
        let mut r = RECT::default();
        let _ = unsafe { GetWindowRect(HWND(window as *mut _), &mut r) };
        [r.left, r.top, r.right, r.bottom]
    })
}

/// A blocked program's window is listed by its program only: its title (a document, an account, a subject)
/// never reaches the AI (review 13, #4).
pub(super) fn hide_blocked(mut wins: Vec<Win>, blocked: &[String]) -> Vec<Win> {
    for w in wins.iter_mut().filter(|w| sc_core::rules::never_touch(blocked, &w.program, &w.title).is_some()) {
        w.title = format!("a blocked window of {}", file_name(&w.program));
    }
    wins
}

/// `text` with every blocked window's title, in any case, cut out: a taskbar button or a tab can hold one. Whole words
/// only, and a title of one or two letters ("X") only where it is the whole text: else it spoils every other text (r42).
fn blind(text: &str, titles: &[String]) -> String {
    let mut text = text.to_string();
    for t in titles.iter().map(|t| t.to_lowercase()).filter(|t| !t.trim().is_empty()) {
        let low = text.to_lowercase();
        let letter = |c: Option<char>| c.is_some_and(char::is_alphanumeric);
        let whole = |i: usize| {
            let end = i + t.len();
            !(letter(t.chars().next()) && letter(low[..i].chars().next_back()))
                && !(letter(t.chars().next_back()) && letter(low[end..].chars().next()))
                && (t.trim().chars().count() > 2 || low.trim() == t.trim())
        };
        if !low.match_indices(&t).any(|(i, _)| whole(i)) {
            continue;
        }
        // Lowercase can change a letter's length; then the whole text goes, never a broken cut.
        if text.chars().any(|c| c.to_lowercase().map(char::len_utf8).sum::<usize>() != c.len_utf8()) {
            return "a text that names a blocked window".into();
        }
        let (mut out, mut at) = (String::new(), 0);
        for (i, m) in low.match_indices(&t).filter(|(i, _)| whole(*i)) {
            out += &text[at..i];
            out += "a blocked window";
            at = i + m.len();
        }
        text = out + &text[at..];
    }
    text
}

/// Texts in a reply other than a reading (read and Find cut their own) with blocked titles cut out.
pub(super) fn blind_reply(r: Result<Reply, String>, titles: &[String]) -> Result<Reply, String> {
    let step = |s: StepResult| match s {
        StepResult::DidNotHappen(w) => StepResult::DidNotHappen(blind(&w, titles)),
        StepResult::Unknown(w) => StepResult::Unknown(blind(&w, titles)),
        StepResult::Refused(w) => StepResult::Refused(blind(&w, titles)),
        s => s,
    };
    Ok(match r.map_err(|e| blind(&e, titles))? {
        Reply::Step(s) => Reply::Step(step(s)),
        Reply::Halted { step: n, why } => Reply::Halted { step: n, why: step(why) },
        Reply::Ended { outcome, receipt } => Reply::Ended { outcome, receipt: blind(&receipt, titles) },
        Reply::Instant(t) => Reply::Instant(t.map(|t| blind(&t, titles))),
        Reply::CanUndo { what, at } => Reply::CanUndo { what: what.map(|w| blind(&w, titles)), at },
        Reply::Opened { window, reply } => Reply::Opened { window, reply: Box::new(blind_reply(Ok(*reply), titles)?) },
        r => r,
    })
}

pub(super) fn blind_found(matches: &mut [Found], titles: &[String]) {
    for m in matches {
        m.item = blind_item(m.item.clone(), titles);
        m.cells = m.cells.iter().map(|c| blind(c, titles)).collect();
    }
}

pub(super) fn blind_item(mut item: Item, titles: &[String]) -> Item {
    item.name = blind(&item.name, titles);
    item.value = item.value.map(|v| blind(&v, titles));
    item
}

/// Visible windows with a title, front first. Our own and App's are left out.
pub fn windows() -> Vec<Win> {
    unsafe extern "system" fn each(h: HWND, l: LPARAM) -> BOOL {
        unsafe { (*(l.0 as *mut Vec<u64>)).push(h.0 as u64) };
        true.into()
    }
    let mut all: Vec<u64> = vec![];
    let _ = unsafe { EnumWindows(Some(each), LPARAM(&mut all as *mut _ as isize)) };
    let fg = unsafe { GetForegroundWindow() }.0 as u64;
    let me = std::process::id();
    all.into_iter()
        .filter(|&w| unsafe {
            let h = HWND(w as *mut _);
            let (mut cloaked, mut affinity) = (0u32, 0u32);
            let _ = DwmGetWindowAttribute(h, DWMWA_CLOAKED, (&raw mut cloaked).cast(), 4);
            let _ = GetWindowDisplayAffinity(h, &mut affinity);
            IsWindowVisible(h).as_bool()
                && cloaked == 0
                && affinity != WDA_EXCLUDEFROMCAPTURE.0
                && GetWindowTextLengthW(h) > 0
                && GetWindowLongW(h, GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW.0 == 0
                && window_process(w) != me
                && window_process(w) != app()
                && crate::pc::own::allowed(window_process(w))
        })
        .map(|w| {
            let (program, administrator) = program_of(window_process(w));
            Win {
                window: w,
                title: window_title(w),
                program,
                front: w == fg,
                administrator,
                area: area(w),
                ours: crate::page::owns(w),
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Review of r26b, 3: a window on the task's list is the person's own terminal only when they named it.
    #[test]
    fn only_a_named_window_is_the_persons() {
        use windows::Win32::UI::WindowsAndMessaging::{CreateWindowExW, DestroyWindow, WS_EX_NOACTIVATE, WS_POPUP};
        let w = unsafe {
            CreateWindowExW(
                WS_EX_NOACTIVATE,
                windows::core::w!("STATIC"),
                windows::core::w!("SC named"),
                WS_POPUP,
                0,
                0,
                8,
                8,
                None,
                None,
                None,
                None,
            )
        }
        .unwrap();
        let (tell, _heard) = std::sync::mpsc::channel();
        let mut h = Hands::new(Arc::new(Stop::default()), tell);
        for (task, named) in [("front", false), ("named", true)] {
            h.handle(Cmd::Scope { task: task.into(), window: Some(w.0 as u64), reach: Reach::Listed, named }).unwrap();
        }
        assert_eq!((h.persons_windows("front"), h.persons_windows("named")), (vec![], vec![w.0 as u64]));
        let _ = unsafe { DestroyWindow(w) };
    }

    /// r31c2: "Continue from step N" goes on in the routine's reopened window. Only a halted run of a routine whose next
    /// step is in that window's program takes it, and only once its own windows are gone; any other task cannot.
    #[test]
    fn a_halted_routine_goes_on_in_its_reopened_window_and_nothing_else_adds_one() {
        use windows::Win32::UI::WindowsAndMessaging::{CreateWindowExW, DestroyWindow, WS_EX_NOACTIVATE, WS_POPUP};
        let hidden = || unsafe {
            let (class, title) = (windows::core::w!("STATIC"), windows::core::w!("SC routine"));
            CreateWindowExW(WS_EX_NOACTIVATE, class, title, WS_POPUP, 0, 0, 8, 8, None, None, None, None).unwrap()
        };
        let (old, new) = (hidden(), hidden());
        let (tell, _heard) = std::sync::mpsc::channel();
        let mut h = Hands::new(Arc::new(Stop::default()), tell);
        let me = crate::reader::program_of(std::process::id()).0;
        let scope = |task: &str| Cmd::Scope { task: task.into(), window: Some(old.0 as u64), reach: Reach::Listed, named: false };
        let routine = |program: &str| crate::routine::tests::three(program, false).replay(&["b"]).unwrap();
        for (task, program) in [("person", me.as_str()), ("other program", "C:/x/other.exe"), ("ai", me.as_str())] {
            h.handle(scope(task)).unwrap();
            h.replays.insert(task.into(), ("Form".into(), vec!["b".into()], routine(program)));
        }
        h.replays.remove("ai");
        let goes_on = |h: &mut Hands, task: &str| {
            h.reopened(task, "form", &["b".into()], new.0 as u64);
            h.scoped(task, Some(new.0 as u64)).is_ok()
        };
        assert!(!goes_on(&mut h, "person"), "its own window is still open");
        let _ = unsafe { DestroyWindow(old) };
        assert!(goes_on(&mut h, "person"), "the reopened window of its program");
        assert!(!goes_on(&mut h, "other program"));
        assert!(!goes_on(&mut h, "ai"), "no halted routine: an AI or another agent's task adds nothing");
        assert!(
            h.handle(Cmd::Scope { task: "ai".into(), window: Some(new.0 as u64), reach: Reach::Listed, named: false }).is_err()
        );
        let _ = unsafe { DestroyWindow(new) };
    }

    /// Review 19, ungated twin of tests/server.rs `a_task_never_uses_the_persons_or_an_unrelated_window`: the same
    /// rule through `Cmd::In` and `scoped()`, with window numbers that do not exist and no settings sent, so no hook
    /// starts and nothing on screen is read or touched. Every refusal names the task's rule, not the mode.
    #[test]
    fn a_task_never_uses_the_persons_or_an_unrelated_window_without_a_screen() {
        let (mine, person, other) = (0x7ff0_0003_u64, 0x7ff0_0001_u64, 0x7ff0_0002_u64);
        let (tell, _heard) = std::sync::mpsc::channel();
        let mut h = Hands::new(Arc::new(Stop::default()), tell);
        h.settings.mode = Mode::Act;
        // Listed once, but the number now has no owner (a closed window): it is refused too.
        h.scopes.insert("iso".into(), vec![(mine, (1, 2, 3))]);
        assert!(
            h.handle(Cmd::Scope { task: "iso".into(), window: None, reach: Reach::Listed, named: false }).is_err(),
            "a list is opened once"
        );
        assert!(
            h.handle(Cmd::Scope { task: "gone".into(), window: Some(person), reach: Reach::Listed, named: false }).is_err(),
            "no such window"
        );
        let refused = |h: &mut Hands, c: Cmd, what: &str| {
            let e = h.handle(Cmd::In { task: "iso".into(), ask: Box::new(c) }).err().unwrap_or_else(|| panic!("{what} ran"));
            assert!(e.contains("task"), "{what}: {e}");
        };
        for w in [None, Some(person), Some(other), Some(mine)] {
            refused(&mut h, Cmd::Read { window: w }, &format!("read {w:?}"));
            refused(&mut h, Cmd::Find { window: w, text: "a".into(), kind: None, within: None, max: None }, "find");
            // None is left to the gated test: were the rule broken, it would act in the window in front.
            for text in ["scroll down", "click 1", "switch to x", "close"].iter().filter(|_| w.is_some()) {
                refused(&mut h, Cmd::Instant { text: text.to_string(), window: w }, &format!("{text} {w:?}"));
            }
        }
        for of in [Area::Screen { monitor: 0 }, Area::Window(person), Area::Window(other), Area::Region([0, 0, 1, 1])] {
            refused(&mut h, Cmd::Shot { of: of.clone(), max_side: 10, png: false }, &format!("{of:?}"));
        }
        assert_eq!(h.scoped("iso", Some(mine)).map_err(|_| ()), Err(()), "a gone window");
        assert!(h.scoped("iso", None).is_err(), "the window in front");
        assert!(h.handle(Cmd::In { task: "none".into(), ask: Box::new(Cmd::Read { window: None }) }).is_err(), "no list");
    }

    /// Review 20, #3 #4: a task is listed only its own windows, a link is proven only in a window it still owns, and a
    /// crop is cut only from a picture of one window.
    #[test]
    fn a_task_sees_and_proves_only_windows_it_still_owns() {
        let (tx, _rx) = std::sync::mpsc::channel();
        let mut h = Hands::new(Arc::new(Stop::default()), tx);
        h.scopes.insert("t".into(), vec![(0x7ff0_0003, (1, 2, 3))]);
        assert!(h.own("t").is_empty(), "a window no longer owned the same way proves no link");
        let Ok(Reply::Windows(ws)) = h.handle(Cmd::In { task: "t".into(), ask: Box::new(Cmd::Windows) }) else { panic!() };
        assert!(ws.is_empty(), "only the task's own windows are listed: {ws:?}");
        let pic = |by| Some(([0, 0, 10, 10], by));
        assert_eq!(crop_source([1, 1, 5, 5], pic(Some(9))), Some(9));
        assert_eq!(crop_source([1, 1, 15, 5], pic(Some(9))), None, "not inside the last picture");
        assert_eq!(crop_source([1, 1, 5, 5], pic(None)), None, "the last picture was of the whole screen");
        assert_eq!(crop_source([1, 1, 5, 5], None), None);
    }

    /// r25a: Full access reaches any window but a blocked program's; a standard task still only its list, and no
    /// picture of the whole screen.
    #[test]
    fn full_access_reaches_any_window_but_blocked_programs() {
        let (tx, _rx) = std::sync::mpsc::channel();
        let mut h = Hands::new(Arc::new(Stop::default()), tx);
        // Listing windows only reads; with none open there is nothing to check.
        let Some(w) = windows().into_iter().next() else { return };
        let scope = |task: &str, reach| Cmd::Scope { task: task.into(), window: None, reach, named: false };
        h.handle(scope("std", Reach::Listed)).unwrap();
        h.handle(scope("full", Reach::Any)).unwrap();
        assert!(h.scoped("std", Some(w.window)).is_err(), "not on the list");
        assert_eq!(h.scoped("full", Some(w.window)), Ok(w.window), "{w:?}");
        let shot = |task: &str| Cmd::In {
            task: task.into(),
            ask: Box::new(Cmd::Shot { of: Area::Screen { monitor: 0 }, max_side: 64, png: false }),
        };
        assert!(h.handle(shot("std")).unwrap_err().contains("whole screen"));
        // r26b: a screen part is captured in a task only when the person named the screen (no picture is taken here:
        // "middle" is no part, so it fails after the check).
        h.handle(scope("screen", Reach::Screen)).unwrap();
        let part = |task: &str| Cmd::In {
            task: task.into(),
            ask: Box::new(Cmd::Capture { area: Capture::Part("middle".into()), name: None }),
        };
        assert!(h.handle(part("std")).unwrap_err().contains("only of its own window"));
        assert!(h.handle(part("screen")).unwrap_err().contains("do not know the part"));
        h.settings.blocked_programs.push(file_name(&w.program));
        assert!(h.scoped("full", Some(w.window)).unwrap_err().contains("Never touch list"));
    }

    /// Review 19: a task uses only a window on its list, still owned the same way; never the one in front, never the
    /// person's window or an unrelated one, never a reused window number.
    #[test]
    fn a_task_uses_only_its_listed_windows() {
        let (mine, person, other) = (10, 20, 30);
        let owner = |w: u64| Some((1, w as u32, 5));
        let list = [(mine, (1, mine as u32, 5))];
        assert_eq!(listed(&list, Some(mine), owner), Ok(mine));
        assert!(listed(&list, None, owner).is_err(), "the window in front");
        assert!(listed(&list, Some(person), owner).is_err());
        assert!(listed(&list, Some(other), owner).is_err());
        assert!(listed(&[], Some(person), owner).is_err(), "an empty list");
        assert!(listed(&list, Some(mine), |_| Some((1, 99, 6))).is_err(), "the number now belongs to another process");
        assert!(inside([1, 1, 5, 5], [0, 0, 10, 10]) && !inside([1, 1, 15, 5], [0, 0, 10, 10]));
    }

    /// Review 18, #1: a proven window with a known owner comes back with the reply; else the plain reply.
    #[test]
    fn a_proven_window_comes_back_with_its_owner() {
        let step = || Reply::Step(StepResult::Seen(sc_core::result::Proof::ScreenChanged));
        let w = NewWindow { window: 5, process: 6, created: 7 };
        assert_eq!(opened_reply(Some(5), step(), |_| Some((1, 6, 7))), Reply::Opened { window: w, reply: Box::new(step()) });
        assert_eq!(opened_reply(Some(5), step(), |_| None), step(), "owner gone: no window");
        assert_eq!(opened_reply(None, step(), |_| Some((1, 6, 7))), step());
    }

    /// Review 13, #4: a blocked program's window is listed by its program only, and its title is cut from texts.
    #[test]
    fn blocked_titles_never_reach_the_ai() {
        let win = |title: &str, program: &str| Win {
            window: 1,
            title: title.into(),
            program: program.into(),
            front: false,
            administrator: false,
            area: [0; 4],
            ours: false,
        };
        let wins = hide_blocked(
            vec![win("secret.txt - Notepad", r"C:\Windows\notepad.exe"), win("Paint", "mspaint.exe")],
            &["notepad.exe".into()],
        );
        assert_eq!(wins[0].title, "a blocked window of notepad.exe");
        assert_eq!(wins[1].title, "Paint");
        // SEC-007: the "Bank" entry hides a bank page in a browser; "Notepad" blocks without ".exe".
        let wins = hide_blocked(
            vec![win("My Bank - Microsoft Edge", "msedge.exe"), win("a.txt - Notepad", "notepad.exe"), win("News", "msedge.exe")],
            &["Bank".into(), "Notepad".into()],
        );
        let titles: Vec<&str> = wins.iter().map(|w| w.title.as_str()).collect();
        assert_eq!(titles, ["a blocked window of msedge.exe", "a blocked window of notepad.exe", "News"]);
        let titles = vec!["secret.txt - Notepad".to_string()];
        assert_eq!(blind("SECRET.txt - Notepad - 1 running window", &titles), "a blocked window - 1 running window");
        assert_eq!(blind("Paint", &titles), "Paint");
        assert_eq!(blind("a Window", &["window".into()]), "a a blocked window", "a title in the stand-in never loops");
        // r42: a short title does not spoil the texts around it.
        let x = ["X".to_string(), "Notes".into()];
        assert_eq!(blind("Export: press X to exit the box", &x), "Export: press X to exit the box");
        assert_eq!(blind("Footnotes", &x), "Footnotes");
        assert_eq!((blind("x", &x), blind("Notes - 1 running window", &x)).0, "a blocked window");
        assert_eq!(blind("Notes - 1 running window", &x), "a blocked window - 1 running window");
        // Review 13, #4 (act.rs): what a step, a routine or a task end says is cut too.
        let cut = |r| format!("{:?}", blind_reply(r, &titles));
        let refused = || StepResult::Refused("no option \"secret.txt - Notepad\"".into());
        assert!(!cut(Ok(Reply::Step(refused()))).contains("secret"));
        assert!(!cut(Ok(Reply::Halted { step: 1, why: refused() })).contains("secret"));
        assert!(
            !cut(Ok(Reply::Ended {
                outcome: sc_core::result::Outcome::Failed,
                receipt: "Not checked: secret.txt - Notepad".into()
            }))
            .contains("secret")
        );
        assert!(!cut(Ok(Reply::Instant(Some("Switched to secret.txt - Notepad".into())))).contains("secret"));
        assert!(!cut(Err("Windows says: secret.txt - Notepad".into())).contains("secret"));
        let inner = Reply::Step(refused());
        let w = NewWindow { window: 5, process: 6, created: 7 };
        assert!(!cut(Ok(Reply::Opened { window: w, reply: Box::new(inner) })).contains("secret"));
    }
}
