//! Steps outside any window: opening a program or a link and running a command, each proven by what it opened.

use super::*;

/// When a process started, as Windows times processes; None when it cannot be asked.
pub(super) fn started(pid: u32) -> Option<u64> {
    use windows::Win32::Foundation::{CloseHandle, FILETIME};
    use windows::Win32::System::Threading::{GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION};
    let h = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }.ok()?;
    let (mut c, mut x, mut k, mut u) = (FILETIME::default(), FILETIME::default(), FILETIME::default(), FILETIME::default());
    let r = unsafe { GetProcessTimes(h, &mut c, &mut x, &mut k, &mut u) };
    let _ = unsafe { CloseHandle(h) };
    r.ok().map(|_| (c.dwHighDateTime as u64) << 32 | c.dwLowDateTime as u64)
}

/// Now, as Windows times processes.
fn now_filetime() -> u64 {
    let unix = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default();
    116_444_736_000_000_000 + (unix.as_nanos() / 100) as u64
}

/// Every top-level window open now.
pub(super) fn top_windows() -> Vec<u64> {
    unsafe extern "system" fn each(h: HWND, l: LPARAM) -> windows::core::BOOL {
        unsafe { (*(l.0 as *mut Vec<u64>)).push(h.0 as u64) };
        true.into()
    }
    let mut all: Vec<u64> = vec![];
    let _ = unsafe { EnumWindows(Some(each), LPARAM(&mut all as *mut _ as isize)) };
    all
}

impl Task {
    /// Opens a program found in Start (a shortcut or a Store app). Proven when a new window of it comes to the front.
    /// `by_person`: the person named it; `in_start`: found in Start, not a path given (audit row 16).
    pub fn open_app(
        &mut self,
        n: Option<u32>,
        app: &crate::apps::App,
        by_person: bool,
        in_start: bool,
        ask: Ask,
    ) -> io::Result<StepResult> {
        let path = crate::apps::launch_path(app);
        let step = Step { action: Action::OpenApp { path: path.clone().into(), by_person }, expect: Expect::Nothing };
        let seen = Seen { program: path.to_lowercase(), in_start_menu: in_start, ..unseen(0, &Where::Focus) };
        let program = app.program.as_ref().map(|p| p.to_string_lossy().to_lowercase());
        let meant = Meant { program, name: app.name.clone(), ..Default::default() };
        self.start(n, step, seen, ask, &|| crate::apps::start(app), Some(meant))
    }

    /// Opens a web address in the default browser. Only http and https; the rules decide the rest.
    pub fn open_link(&mut self, n: Option<u32>, url: &str, by_person: bool, ask: Ask) -> io::Result<StepResult> {
        let step = Step { action: Action::OpenLink { url: url.into(), by_person }, expect: Expect::Nothing };
        let seen = Seen { program: "browser".into(), ..unseen(0, &Where::Focus) };
        let launch = || {
            let lower = url.to_ascii_lowercase();
            if !(lower.starts_with("https://") || lower.starts_with("http://")) {
                return Err("only http and https addresses can be opened".to_string());
            }
            crate::awake::wake(); // r35u: a browser window made while the screen is off may never draw
            // The person's browser and profile (r33b), never Guest; Windows' own way only when no browser is found.
            crate::pc::open_address(url).or_else(|_| {
                let r = unsafe {
                    windows::Win32::UI::Shell::ShellExecuteW(
                        None,
                        windows::core::w!("open"),
                        &windows::core::HSTRING::from(url),
                        None,
                        None,
                        SW_SHOWNORMAL,
                    )
                };
                if r.0 as usize > 32 { Ok(()) } else { Err("Windows could not open it".into()) }
            })
        };
        self.start(n, step, seen, ask, &launch, None)
    }

    /// A command (audit row 1): rules, approval, journal, then it runs hidden; its exit code and output come back.
    pub fn run_command(&mut self, n: Option<u32>, step: Step, ask: Ask, keep: &Path) -> io::Result<(StepResult, Option<Ran>)> {
        let Action::RunCommand { command, folder, cmd, timeout_s, .. } = &step.action else {
            return Ok((StepResult::DidNotHappen("this is not a command".into()), None));
        };
        let seen = Seen { program: if *cmd { "cmd.exe" } else { "powershell.exe" }.into(), ..unseen(0, &Where::Focus) };
        let n = self.logical(n, &Where::Focus, &step);
        if let Some(r) = self.remembered(n, &Where::Focus, &step) {
            return Ok((r, None));
        }
        if let Some(r) = self.ended() {
            return Ok((r, None));
        }
        if self.unknown.is_some() {
            return Ok((StepResult::Refused("the step before this is still unknown, check it first".into()), None));
        }
        let Some(ticket) = self.stop.ticket() else { return Ok((StepResult::Stopped, None)) };
        self.current = n;
        if let Some(no) = self.agree(&step, &seen, ask)? {
            return Ok((no, None));
        }
        if !self.stop.allows(ticket) {
            return Ok((self.note(&step, &seen, StepResult::Stopped)?, None));
        }
        let j = self.journal.begin_n(self.current, &step, &seen, needs(&step, &seen))?;
        self.journal.way(j, "a hidden PowerShell or cmd", false)?;
        let stop = self.stop.clone();
        let ran = crate::command::run(command, *cmd, folder, crate::command::limit(*timeout_s), keep, &|| stop.allows(ticket));
        let (result, ran) = match ran {
            Err(why) => (StepResult::DidNotHappen(why), None),
            Ok(r) if r.code.is_none() => {
                (StepResult::Unknown("it was stopped before it ended; it may have done part of its work".into()), Some(r))
            }
            Ok(r) => (StepResult::Seen(Proof::ResultChecked), Some(r)),
        };
        self.journal.end(j, result.clone())?;
        self.last = Some((self.current, Where::Focus, step.clone(), matches!(result, StepResult::Seen(_))));
        self.tries.insert(n, (Where::Focus, step, result.clone()));
        Ok((result, ran))
    }

    /// Something started by Hands itself, outside any window: rules, approval, journal, then proof.
    /// An app is proven when a new window of it is in front (one already open proves nothing); a link when a new window or a new browser title came to the front, else Windows opened it.
    fn start(
        &mut self,
        n: Option<u32>,
        step: Step,
        seen: Seen,
        ask: Ask,
        launch: &dyn Fn() -> Result<(), String>,
        meant: Option<Meant>,
    ) -> io::Result<StepResult> {
        let n = self.logical(n, &Where::Focus, &step);
        if let Some(r) = self.remembered(n, &Where::Focus, &step) {
            return Ok(r);
        }
        if let Some(r) = self.ended() {
            return Ok(r);
        }
        if self.unknown.is_some() {
            return Ok(StepResult::Refused("the step before this is still unknown, check it first".into()));
        }
        let Some(ticket) = self.stop.ticket() else { return Ok(StepResult::Stopped) };
        self.current = n;
        let result = self.start_one(&step, &seen, ask, launch, meant, ticket)?;
        self.last = Some((self.current, Where::Focus, step.clone(), matches!(result, StepResult::Seen(_))));
        self.tries.insert(n, (Where::Focus, step, result.clone()));
        Ok(result)
    }

    fn start_one(
        &mut self,
        step: &Step,
        seen: &Seen,
        ask: Ask,
        launch: &dyn Fn() -> Result<(), String>,
        mut meant: Option<Meant>,
        ticket: Ticket,
    ) -> io::Result<StepResult> {
        self.opened = None;
        if let Some(no) = self.agree(step, seen, ask)? {
            return Ok(no);
        }
        if !self.stop.allows(ticket) {
            return self.note(step, seen, StepResult::Stopped);
        }
        let need = needs(step, seen);
        let n = self.journal.begin_n(self.current, step, seen, need)?;
        let front = || unsafe { GetForegroundWindow() }.0 as u64;
        let before = front();
        let title = window_title(before);
        // A browser already in front shows a link in a new tab: its title changes (review 3, point 18). Else only a
        // new window of the browser proves it (review 15, #2).
        let was = if meant.is_none() { top_windows() } else { vec![] };
        let titles: Vec<(u64, String)> = was.iter().map(|&w| (w, window_title(w))).collect();
        self.journal.way(n, "foreground: a program or link opens in a window in front", false)?;
        if let Some(m) = meant.as_mut() {
            (m.before, m.since) = (top_windows(), now_filetime());
        }
        self.tell_doing(&step.action, &Where::Focus, [0; 4]);
        let result = match launch() {
            Err(why) => StepResult::DidNotHappen(why),
            Ok(()) => {
                let until = Instant::now() + self.wait;
                loop {
                    // For a link, a window that was already in front proves nothing, unless it is the browser.
                    let now = front();
                    let seen = match &meant {
                        Some(m) => m.is(now),
                        None => {
                            let t = window_title(now);
                            link_opened(now, before, &was, &self.allowed, &is_browser, t != title)
                                || now != before && new_tab(now, &t, &titles) && is_browser(now)
                        }
                    };
                    if now != 0 && seen {
                        self.opened = Some(now);
                        break StepResult::Seen(Proof::ScreenChanged);
                    }
                    if Instant::now() >= until {
                        break match meant {
                            // Windows took the link; where it went was not seen.
                            None => StepResult::Seen(Proof::Opened),
                            Some(_) => StepResult::Unknown("it was started, but no new window came to the front".into()),
                        };
                    }
                    sleep(Duration::from_millis(20));
                }
            }
        };
        let told = match &result {
            StepResult::Seen(p) if *p < need => {
                StepResult::Unknown("Windows opened it, but I did not see it open in the browser".into())
            }
            r => r.clone(),
        };
        if let StepResult::Unknown(_) = told {
            let did = Did { place: Where::Focus, seen: seen.clone(), step: step.clone() };
            self.unknown = Some(self.pending(n, did, need, meant));
        }
        self.journal.end(n, result)?;
        Ok(told)
    }
}

/// Did a link open? `now` is the window in front, `before` the one in front at the request, `was` the windows open
/// then, `ours` the task's own windows, `browser` whether a window is the default browser's.
fn link_opened(now: u64, before: u64, was: &[u64], ours: &[u64], browser: &dyn Fn(u64) -> bool, retitled: bool) -> bool {
    browser(now) && (if now == before { retitled && ours.contains(&now) } else { !was.contains(&now) })
}

/// A window that was open behind another one and now stands in front with another title than its own before: the browser
/// took the link in a new tab. One only brought forward keeps its title.
fn new_tab(now: u64, title: &str, titles: &[(u64, String)]) -> bool {
    titles.iter().any(|(w, was)| *w == now && was != title)
}

/// Is this window the program Windows opens web addresses with?
fn is_browser(window: u64) -> bool {
    use windows::Win32::UI::Shell::{ASSOCF_NONE, ASSOCSTR_EXECUTABLE, AssocQueryStringW};
    let mut b = [0u16; 260];
    let mut len = b.len() as u32;
    let r = unsafe {
        AssocQueryStringW(
            ASSOCF_NONE,
            ASSOCSTR_EXECUTABLE,
            windows::core::w!("http"),
            windows::core::w!("open"),
            Some(windows::core::PWSTR(b.as_mut_ptr())),
            &mut len,
        )
    };
    written(r.is_ok(), &b, len)
        .is_some_and(|exe| !exe.is_empty() && crate::reader::program_of(crate::reader::window_process(window)).0 == exe)
}

/// What AssocQueryStringW wrote: only when it worked, and `len` (with its closing 0) fits `b` (review 14, #8).
fn written(ok: bool, b: &[u16], len: u32) -> Option<String> {
    let text = b.get(..(len as usize).checked_sub(1)?).filter(|_| ok)?;
    Some(String::from_utf16_lossy(text).to_lowercase())
}

/// Edge, Chrome, Firefox and the like, default or not: their window title is the tab in front.
pub(super) fn any_browser(window: u64) -> bool {
    crate::pc::browsers::is_one(&crate::reader::program_of(crate::reader::window_process(window)).0)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Review 16, #2: a window of the app open before the launch never proves it; a new window, or one whose
    /// process started after the launch, does.
    #[test]
    fn an_app_window_open_before_the_launch_proves_nothing() {
        let w = top_windows().into_iter().find(|&w| started(crate::reader::window_process(w)).is_some()).unwrap();
        let program = crate::reader::program_of(crate::reader::window_process(w)).0;
        let mut m = Meant { program: Some(program), name: "x".into(), before: top_windows(), since: now_filetime() };
        assert!(!m.is(w), "it was open before");
        m.before.retain(|&b| b != w);
        assert!(m.is(w), "a window that was not there before");
        m.before.push(w);
        m.since = 0;
        assert!(m.is(w), "its process started after the launch");
    }

    /// Review 14, #8: a failed or too long answer is no program and never a panic.
    #[test]
    fn a_failed_association_is_no_browser() {
        let b = [b'a' as u16; 4];
        assert_eq!(written(true, &b, 3).as_deref(), Some("aa"));
        assert_eq!(written(false, &b, 3), None);
        assert_eq!(written(false, &b, 300), None);
        assert_eq!(written(true, &b, 0), None);
    }

    /// Review 15, #2: only a new window of the default browser, or the browser in front showing a new tab, proves a
    /// link opened; another program the person switched to never does.
    #[test]
    fn only_the_browser_proves_a_link_opened() {
        let (old_browser, new_browser, other, front) = (1, 2, 3, 4);
        let browser = |w| w == old_browser || w == new_browser;
        let was = [old_browser, other, front];
        assert!(link_opened(new_browser, front, &was, &[old_browser], &browser, false));
        assert!(!link_opened(other, front, &was, &[old_browser], &browser, true), "another program in front");
        assert!(!link_opened(old_browser, front, &was, &[old_browser], &browser, true), "an old browser window brought forward");
        assert!(!link_opened(5, front, &was, &[], &|_| false, true), "a new window of another program");
        assert!(link_opened(old_browser, old_browser, &was, &[old_browser], &browser, true), "a new tab in the browser in front");
        assert!(!link_opened(old_browser, old_browser, &was, &[old_browser], &browser, false));
        // Review 19, #3: a new title in a browser that is not the task's own proves nothing.
        assert!(!link_opened(old_browser, old_browser, &was, &[], &browser, true), "the person's own browser");
        // 0.0.5: a link in the person's browser, open behind other windows, ended every such task as "not sure".
        let titles = [(old_browser, "News - Edge".to_string()), (front, "Notes".into())];
        assert!(new_tab(old_browser, "Chats - Edge", &titles));
        assert!(!new_tab(old_browser, "News - Edge", &titles), "only brought forward");
        assert!(!new_tab(new_browser, "Chats - Edge", &titles), "not open before: `link_opened` tells");
    }

    /// Audit row 1 (r26b): a command the person asked for runs hidden after one yes and gives its exit code and
    /// output; one the AI chose is refused and never runs; a no runs nothing; too long is stopped.
    #[test]
    fn a_command_the_person_asked_for_runs_and_gives_its_output() {
        let dir = std::env::temp_dir().join(format!("sc-command-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut t = Task::new(Arc::new(Stop::default()), Journal::create(&dir, "c", "Command", 5).unwrap(), 10);
        let marker = dir.join("ran.txt");
        let run = |by_person, cmd, timeout_s, command: &str| Step {
            action: Action::RunCommand { command: command.into(), folder: dir.clone(), by_person, cmd, timeout_s },
            expect: Expect::Nothing,
        };
        let asked = std::cell::Cell::new(0);
        let mut yes = |q: &Question| {
            asked.set(asked.get() + 1);
            assert!(
                q.details.iter().any(|(_, v)| v.contains("Write-Output")) || q.details.iter().any(|(_, v)| v.contains("echo"))
            );
            true
        };
        let (r, ran) = t.run_command(Some(1), run(true, false, 0, "Write-Output 'hi there'; exit 3"), &mut yes, &dir).unwrap();
        assert_eq!(r, StepResult::Seen(Proof::ResultChecked), "{ran:?}");
        let ran = ran.unwrap();
        assert_eq!((ran.code, ran.output.trim()), (Some(3), "hi there"));
        let (_, ran) = t.run_command(Some(2), run(true, true, 0, "echo cmd here"), &mut yes, &dir).unwrap();
        assert_eq!(ran.unwrap().output.trim(), "cmd here");
        assert_eq!(asked.get(), 2, "each command shows and asks");
        let touch = format!("Set-Content '{}' x", marker.display());
        let (r, ran) = t.run_command(Some(3), run(false, false, 0, &touch), &mut |_| true, &dir).unwrap();
        assert!(matches!(r, StepResult::Refused(_)) && ran.is_none() && !marker.exists(), "the AI's own command never runs");
        let (r, _) = t.run_command(Some(4), run(true, false, 0, &touch), &mut |_| false, &dir).unwrap();
        assert!(matches!(r, StepResult::Refused(_)) && !marker.exists(), "a no runs nothing");
        let (r, ran) = t.run_command(Some(5), run(true, false, 1, "Start-Sleep 30"), &mut |_| true, &dir).unwrap();
        assert!(matches!(r, StepResult::Unknown(_)), "{r:?}");
        assert_eq!(ran.unwrap().code, None, "stopped when its time was up");
        drop(t);
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Review 2, critical 2: a launch that was not seen stays unknown until the meant app is there.
    #[test]
    fn an_unseen_launch_settles_only_when_the_app_is_there() {
        if crate::no_turn() {
            return;
        }
        let dir = std::env::temp_dir().join(format!("sc-launch-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir); // left by an earlier run with the same process id
        let journal = Journal::create(&dir, "launch", "Open", 1).unwrap();
        let mut t = Task::new(Arc::new(Stop::default()), journal, 10);
        t.wait = Duration::from_millis(30);
        let me = crate::reader::program_of(std::process::id()).0;
        let open = |t: &mut Task, program: &str| {
            let step = Step { action: Action::OpenApp { path: program.into(), by_person: false }, expect: Expect::Nothing };
            let seen = Seen { program: program.into(), in_start_menu: true, ..unseen(0, &Where::Focus) };
            let meant = Meant { program: Some(program.into()), name: "x".into(), ..Default::default() };
            t.start(None, step, seen, &mut |_| true, &|| Ok(()), Some(meant)).unwrap()
        };
        assert!(matches!(open(&mut t, r"c:\nowhere\nothing.exe"), StepResult::Unknown(_)));
        assert!(!t.look_again().unwrap(), "nothing new was seen");
        assert_eq!(t.outcome(), Outcome::Unknown);
        assert!(matches!(open(&mut t, &me), StepResult::Refused(_)), "an unknown step blocks the next one");
        t.unknown = None;
        let r = open(&mut t, &me);
        assert!(matches!(r, StepResult::Unknown(_)), "{r:?}");
        // Our own window plays the app that arrived late (made after the launch, review 16 #2), without taking the focus.
        let w = unsafe {
            CreateWindowExW(
                WS_EX_NOACTIVATE,
                windows::core::w!("STATIC"),
                windows::core::w!("SC launch"),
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
        assert!(!t.look_again().unwrap(), "its window is not shown yet");
        let _ = unsafe { ShowWindow(w, SW_SHOWNOACTIVATE) };
        assert!(t.look_again().unwrap());
        assert!(!t.look_again().unwrap(), "nothing is outstanding now");
        let _ = unsafe { DestroyWindow(w) };
        drop(t);
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Review 8, bug 14: one yes covers exactly one launch.
    #[test]
    fn one_yes_covers_one_launch() {
        let dir = std::env::temp_dir().join(format!("sc-launch-yes-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir); // left by an earlier run with the same process id
        let journal = Journal::create(&dir, "launch-yes", "Open", 2).unwrap();
        let mut t = Task::new(Arc::new(Stop::default()), journal, 10);
        let mut asked = 0;
        for n in 1..=2 {
            let step = Step {
                action: Action::OpenApp { path: r"C:\Tools\thing.exe".into(), by_person: false },
                expect: Expect::Nothing,
            };
            let seen = Seen { program: r"c:\tools\thing.exe".into(), ..unseen(0, &Where::Focus) };
            let r = t.start(
                Some(n),
                step,
                seen,
                &mut |_| {
                    asked += 1;
                    true
                },
                &|| Err("not started in tests".into()),
                None,
            );
            assert!(matches!(r.unwrap(), StepResult::DidNotHappen(_)));
        }
        assert_eq!(asked, 2, "each launch asks");
        drop(t);
        let _ = std::fs::remove_dir_all(dir);
    }

    /// r33b, point 6 (owner's list, 22 Dec): a link the person asked for never shows "allow or deny", in Standard,
    /// Full or any other setting; the AI's own link still asks where the rules say so.
    #[test]
    fn the_persons_own_link_never_asks_in_any_mode() {
        use sc_core::rules::Trust;
        let dir = std::env::temp_dir().join(format!("sc-link-ask-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        for trust in [Trust::Serious, Trust::Full, Trust::EachApp, Trust::Always] {
            let journal = Journal::create(&dir, &format!("{trust:?}"), "Link", 2).unwrap();
            let mut t = Task::new(Arc::new(Stop::default()), journal, 10);
            t.wait = Duration::from_millis(30);
            t.approvals.trust = trust;
            let mut asked = 0;
            let step = Step {
                action: Action::OpenLink { url: "https://www.youtube.com".into(), by_person: true },
                expect: Expect::Nothing,
            };
            let seen = Seen { program: "browser".into(), ..unseen(0, &Where::Focus) };
            let r = t
                .start(
                    None,
                    step,
                    seen,
                    &mut |_| {
                        asked += 1;
                        true
                    },
                    &|| Ok(()),
                    None,
                )
                .unwrap();
            assert_eq!((asked, r), (0, StepResult::Seen(Proof::Opened)), "{trust:?}");
        }
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Review 3, point 18: Windows opening a link is enough only for a link the person asked for.
    #[test]
    fn a_link_opened_by_windows_is_enough_only_when_the_person_asked() {
        let dir = std::env::temp_dir().join(format!("sc-link-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir); // left by an earlier run with the same process id
        let journal = Journal::create(&dir, "link", "Link", 2).unwrap();
        let mut t = Task::new(Arc::new(Stop::default()), journal, 10);
        t.wait = Duration::from_millis(30);
        let mut open = |by_person| {
            let step =
                Step { action: Action::OpenLink { url: "https://example.com".into(), by_person }, expect: Expect::Nothing };
            let seen = Seen { program: "browser".into(), ..unseen(0, &Where::Focus) };
            t.start(None, step, seen, &mut |_| true, &|| Ok(()), None).unwrap()
        };
        assert_eq!(open(true), StepResult::Seen(Proof::Opened));
        assert!(matches!(open(false), StepResult::Unknown(_)));
        drop(t);
        let _ = std::fs::remove_dir_all(dir);
    }
}
