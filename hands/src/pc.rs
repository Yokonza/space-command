//! The person's orders about the PC (r33b): open, close, windows, sites, tabs. Done at once, never asked about: the
//! person said it. Hands' never-touch list and its own windows still count.

pub mod back;
use windows::Win32::UI::WindowsAndMessaging::{SW_HIDE, SW_SHOWMINIMIZED};
pub(crate) mod browsers;
mod close;
mod index;
mod names;
mod open;
pub mod own;
pub mod power;
mod said;
mod sites;
mod sys;
mod tabs;
mod who;
mod wins;

pub(crate) use browsers::exe_names as browser_exes;
pub use browsers::is_site;
pub use close::end_tree;
pub use index::Index;
pub use open::{came, find, in_sight};
use sc_core::pc::{Pc, PcDone, TabTo, What};
pub(crate) use sys::{created, processes};
pub use sys::{end_all, exe_of, pid_of};
pub use tabs::names as tab_names;
pub(crate) use wins::front;

/// Everything an order needs from the server: the index, the never-touch check, and keys sent only while allowed.
pub struct Ctx<'a> {
    pub index: &'a Index,
    /// A window the person put on the never-touch list.
    pub blocked: &'a dyn Fn(u64) -> bool,
    /// The windows an order may reach at all: every one for the person; only their own for tests.
    pub reach: &'a dyn Fn(u64) -> bool,
    /// Presses a shortcut in the window in front; false when stopped.
    pub press: &'a dyn Fn(&str) -> bool,
}

/// The person's windows in front-to-back order, below any of ours: (window, program lower case, title). A window that
/// only floats on top (always on top: a video's picture in picture, a pinned Task Manager) comes after the one in use.
/// The desktop itself is never one: closing it asks to shut down Windows.
fn shown(cx: &Ctx) -> Vec<(u64, String, String)> {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::{GWL_EXSTYLE, GetShellWindow, GetWindowLongW, WS_EX_TOPMOST};
    let floats = |w: u64| unsafe { GetWindowLongW(HWND(w as *mut _), GWL_EXSTYLE) } as u32 & WS_EX_TOPMOST.0 != 0;
    let desktop = unsafe { GetShellWindow() }.0 as u64;
    let mut all: Vec<_> = crate::server::windows().into_iter().filter(|w| w.window != desktop && (cx.reach)(w.window)).collect();
    all.sort_by_key(|w| !w.front && floats(w.window));
    all.into_iter().map(|w| (w.window, w.program.to_lowercase(), w.title)).collect()
}

/// How many windows of the program show now.
pub fn window_count(index: &index::Index, name: &str) -> usize {
    open::find(index, name).map_or(0, |app| who::of(&app).windows().into_iter().filter(|&w| wins::visible(w)).count())
}

/// r33y: the person's window with this whole title ("SC Notes"), the one in front first. A program's own name
/// ("Discord") stays the program's.
fn titled(a: &str, cx: &Ctx) -> Option<u64> {
    let want = names::words(a);
    if open::find(cx.index, a).is_ok_and(|app| names::words(&app.name) == want) {
        return None;
    }
    shown(cx).into_iter().find(|(_, _, t)| names::words(t) == want).map(|w| w.0)
}

/// "This": the person's window in front.
fn this(cx: &Ctx) -> Option<(u64, u32)> {
    shown(cx).first().map(|w| (w.0, sys::pid_of(w.0)))
}

/// What is known only after the answer: a program started (its window to be seen), or programs ending by themselves.
#[derive(Debug)]
pub enum Later {
    Nothing,
    Started(crate::apps::App),
    /// (name, processes): their windows are gone; they finish on their own, never ended.
    Ending(Vec<(String, Vec<u32>)>),
}

/// Does it, at once. Also how "undo that" takes it back (r33x).
pub fn run(pc: &Pc, cx: &Ctx) -> (PcDone, Later, back::Back) {
    let none = |d: PcDone| (d, Later::Nothing, None);
    let cannot = |d: PcDone, what: String| {
        let b = d.done.then_some((what, crate::journal_undo::Undo::Cannot));
        (d, Later::Nothing, b)
    };
    match pc {
        // r35a: a browser in a profile, a private window or a new one ("open chrome as work", "chrome incognito").
        Pc::Open { what: What::App(_), place }
            if place.browser.is_some() && (place.profile.is_some() || place.private || place.window) =>
        {
            cannot(sites::new_window(place, cx), "opened a new browser window".into())
        }
        // r35m: only a browser or a site has a private window: a program asked for privately is never opened as usual.
        Pc::Open { what: What::App(a), place } if place.private => {
            none(said::not(format!("{a} has no private window. I open only a browser or a site in one.")))
        }
        // r33y: "go to sc notes": a window by its title comes to the front.
        Pc::Open { what: What::App(a), .. } if titled(a, cx).is_some() => {
            let (d, b) = window(&What::App(a.clone()), sc_core::pc::WindowTo::Front, cx);
            (d, Later::Nothing, b)
        }
        Pc::Open { what: What::App(a), .. } => opened(a, cx),
        Pc::Open { what: What::Site(s), place } if s.starts_with("spotify:") && !place.private => {
            cannot(sites::in_app(s), format!("opened {s}"))
        }
        Pc::Open { what: What::Site(s), place } => cannot(sites::open(s, place, cx), format!("opened {s}")),
        Pc::Open { what: What::This | What::Browsers | What::Everything { .. }, place } => {
            cannot(sites::new_window(place, cx), "opened a new browser window".into())
        }
        Pc::Close { what, force } => match targets(what, cx) {
            Ok(plan) => closing(plan, *force, cx),
            Err(d) => none(d),
        },
        // r33q: "switch to X": a program that does not run is started.
        Pc::Window { what: What::App(a), to: sc_core::pc::WindowTo::Front }
            if titled(a, cx).is_none() && open::find(cx.index, a).is_ok_and(|app| who::of(&app).windows().is_empty()) =>
        {
            opened(a, cx)
        }
        Pc::Window { what: What::Everything { but }, to: sc_core::pc::WindowTo::Smallest } if but.is_empty() => {
            let (d, b) = all_small(cx);
            (d, Later::Nothing, b)
        }
        Pc::Window { what, to } => {
            let (d, b) = window(what, *to, cx);
            (d, Later::Nothing, b)
        }
        Pc::Tab { to: TabTo::CloseAll, browser } => closing(browsers_of(browser.as_deref(), cx), false, cx),
        Pc::Tab { to, browser } => {
            let (d, b) = sites::tab(to, browser.as_deref(), cx);
            (d, Later::Nothing, b)
        }
        // The server does these: they need its reader (server/field.rs).
        Pc::Field(_) => none(said::not("I did nothing.".into())),
        Pc::Power(p) => {
            let d = power::order(*p);
            let b = d.done.then(|| back::power(*p));
            (d, Later::Nothing, b)
        }
    }
}

/// "open X": started (undone by closing it as its X does), or in front (undone by going back behind).
fn opened(a: &str, cx: &Ctx) -> (PcDone, Later, back::Back) {
    let before = this(cx).map_or(0, |w| w.0);
    match open::open(cx.index, a) {
        (d, open::Opened::Started(app)) => {
            let undo = crate::journal_undo::Undo::Order(Pc::Close { what: What::App(app.name.clone()), force: false });
            let b = Some((format!("opened {}", app.name), undo));
            (d, Later::Started(app), b)
        }
        (d, open::Opened::Front { app, window, was }) => {
            let b = back::placed(window, format!("brought {app} to the front"), was, before);
            (d, Later::Nothing, b)
        }
        (d, open::Opened::Not) => (d, Later::Nothing, None),
    }
}

/// What one order closes: units (a program, or one window of an app in a host), and what it keeps by the person's word.
struct Plan {
    units: Vec<(String, who::Target)>,
    /// Left open on purpose, and why.
    kept: Vec<(String, &'static str)>,
    /// One thing named, so its own name is the answer's.
    one: bool,
}

/// Opens an address in the browser and profile the person used last (never Guest): the one way links open.
pub fn open_address(url: &str) -> Result<(), String> {
    let none = |_: u64| false;
    let all = |_: u64| true;
    let ix = Index::default();
    let cx = Ctx { index: &ix, blocked: &none, reach: &all, press: &|_| false };
    let d = sites::open(url, &sc_core::pc::Place::default(), &cx);
    if d.done { Ok(()) } else { Err(d.said) }
}

/// r33x: a window back where and as it was, for "undo that".
pub fn put_back(w: u64, show: u32, rect: [i32; 4]) -> bool {
    wins::put(w, show, rect)
}

/// None of these processes runs any more.
pub fn ended(pids: &[u32]) -> bool {
    !sys::processes().iter().any(|(p, ..)| pids.contains(p))
}

/// The window of a running program, visible ones first (tests and the check after a start).
pub fn running_window(app: &crate::apps::App) -> Option<u64> {
    who::of(app).windows().first().copied()
}

/// Program and browser profile names, for the brain.
pub fn known(ix: &Index) -> (Vec<String>, Vec<String>) {
    let mut programs: Vec<String> = ix.get().iter().map(|a| a.name.clone()).collect();
    programs.sort();
    programs.dedup();
    let profiles = browsers::known()
        .iter()
        .flat_map(|b| {
            let (all, _) = browsers::profiles(b);
            all.into_iter().filter_map(move |p| p.names.first().map(|n| format!("{}: {n}", b.name)))
        })
        .collect();
    (programs, profiles)
}

/// The windows' programs: a host's window alone, every other program by its exe. (name, unit) in front-to-back order.
fn units_of(windows: &[(u64, String, String)]) -> Vec<(String, who::Target)> {
    let mut out: Vec<(String, who::Target)> = vec![];
    let mut seen: Vec<String> = vec![];
    for (w, exe, title) in windows {
        let path = std::path::Path::new(exe);
        if who::host(path, None) {
            out.push((title.clone(), who::Target::Windows(vec![*w])));
            continue;
        }
        let pid = sys::pid_of(*w);
        match seen.iter().position(|e| e == exe) {
            Some(i) => {
                if let who::Target::Program(p) =
                    &mut out.iter_mut().filter(|u| matches!(u.1, who::Target::Program(_))).nth(i).unwrap().1
                    && !p.contains(&pid)
                {
                    p.push(pid);
                }
            }
            None => {
                seen.push(exe.clone());
                let stem = path.file_stem().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default();
                let mut c = stem.chars();
                let name = c.next().map(|f| f.to_uppercase().chain(c).collect()).unwrap_or_default();
                out.push((name, who::Target::Program(vec![pid])));
            }
        }
    }
    out
}

/// Every window of one browser (named), or of every browser.
fn browsers_of(named: Option<&str>, cx: &Ctx) -> Plan {
    let exes: Vec<String> = match named {
        Some(n) => names::best(n, &browsers::known(), |b| b.name).map(|b| vec![b.exe.to_string()]).unwrap_or_default(),
        None => browsers::exe_names(),
    };
    let ws: Vec<_> = shown(cx).into_iter().filter(|w| exes.iter().any(|e| w.1.ends_with(&format!("\\{e}")))).collect();
    let name = named.map_or("the browsers".to_string(), String::from);
    let units = units_of(&ws).into_iter().map(|(_, t)| (name.clone(), t)).collect();
    Plan { units, kept: vec![], one: true }
}

/// What an order closes: this window, a program, every browser, or every window but the kept ones.
fn targets(what: &What, cx: &Ctx) -> Result<Plan, PcDone> {
    let one = |name: String, t| Ok(Plan { units: vec![(name, t)], kept: vec![], one: true });
    match what {
        What::This => {
            let (w, _) = this(cx).ok_or_else(|| said::not("No window of yours is open.".into()))?;
            let name = shown(cx).into_iter().find(|x| x.0 == w).map(|x| x.2).unwrap_or_default();
            one(name, who::Target::Windows(vec![w]))
        }
        What::App(a) if let Some(w) = titled(a, cx) => one(a.clone(), who::Target::Windows(vec![w])),
        What::App(a) => {
            let app = open::find(cx.index, a).map_err(|near| said::not_found(a, near))?;
            let t = match who::of(&app) {
                who::Target::Program(mut p) => {
                    p.retain(|&p| sys::windows_of(&[p]).iter().all(|&w| (cx.reach)(w)));
                    who::Target::Program(p)
                }
                who::Target::Windows(ws) => who::Target::Windows(ws.into_iter().filter(|&w| (cx.reach)(w)).collect()),
            };
            one(app.name, t)
        }
        What::Site(s) => Err(said::not(format!("Say \"close the {s} tab\" for a site."))),
        What::Browsers => Ok(browsers_of(None, cx)),
        What::Everything { but } => {
            let keep = |exe: &str, title: &str| {
                let file = exe.rsplit('\\').next().unwrap_or(exe);
                but.iter().any(|b| names::fit(&names::words(b), file).is_some() || names::fit(&names::words(b), title).is_some())
            };
            let mine = std::process::id();
            let all: Vec<_> = shown(cx).into_iter().filter(|w| !shell(&w.1) && sys::pid_of(w.0) != mine).collect();
            let (kept, rest): (Vec<_>, Vec<_>) = all.into_iter().partition(|w| keep(&w.1, &w.2));
            // r33u: a console or terminal with something running in it stays, as its own X would end that.
            let procs = sys::processes();
            let (busy, closed): (Vec<_>, Vec<_>) = rest.into_iter().partition(|w| busy(&w.1, sys::pid_of(w.0), &procs));
            let why = |ws: &[_], why| units_of(ws).into_iter().map(move |u| (u.0, why));
            let mut kept: Vec<_> = why(&kept, "you said to keep it").chain(why(&busy, "something runs in it")).collect();
            kept.dedup();
            Ok(Plan { units: units_of(&closed), kept, one: false })
        }
    }
}

/// Windows itself and its shell are never closed by "close everything". r33u: its apps are: Notepad, Calculator and
/// other Store apps (their frame), Terminal and consoles.
fn shell(program: &str) -> bool {
    let apps = ["\\notepad.exe", "\\applicationframehost.exe", "\\cmd.exe", "\\conhost.exe", "\\windowspowershell\\"];
    let shell =
        ["\\windows\\explorer.exe", "\\windows\\system32\\", "\\windows\\systemapps\\", "\\space-command.exe", "\\sc-hands.exe"];
    shell.iter().any(|s| program.contains(s)) && !apps.iter().any(|s| program.contains(s))
}

/// r33u: a console or terminal window whose shell runs something (a build, a download, a script).
fn busy(program: &str, pid: u32, procs: &[(u32, u32, String)]) -> bool {
    const CONSOLE: &[&str] =
        &["cmd", "powershell", "pwsh", "conhost", "openconsole", "windowsterminal", "wt", "bash", "wsl", "wslhost", "sh"];
    let stem = |p: &str| p.rsplit('\\').next().unwrap_or(p).trim_end_matches(".exe").to_lowercase();
    if !CONSOLE.contains(&stem(program).as_str()) {
        return false;
    }
    // A console window may belong to conhost: its shell is the one that started it.
    let mut todo = vec![pid];
    todo.extend(procs.iter().filter(|p| p.0 == pid && matches!(stem(&p.2).as_str(), "conhost" | "openconsole")).map(|p| p.1));
    let mut seen = todo.clone();
    while let Some(at) = todo.pop() {
        let kids: Vec<_> = procs.iter().filter(|p| p.1 == at && p.0 != at && !seen.contains(&p.0)).collect();
        for (child, _, exe) in kids {
            if !CONSOLE.contains(&stem(exe).as_str()) {
                return true;
            }
            seen.push(*child);
            todo.push(*child);
        }
    }
    false
}

const NEVER: &str = "on your Never touch list";

fn closing(plan: Plan, force: bool, cx: &Ctx) -> (PcDone, Later, back::Back) {
    let Plan { units, mut kept, one } = plan;
    let name = units.first().map(|u| u.0.clone()).unwrap_or_default();
    let (never, units): (Vec<_>, Vec<_>) = units.into_iter().partition(|(_, t)| t.windows().iter().any(|&w| (cx.blocked)(w)));
    match never.first() {
        Some((n, _)) if one => {
            return (said::not(format!("{n} is on your Never touch list, so I left it.")), Later::Nothing, None);
        }
        // "Everything" goes on past it and says it stays (H5).
        _ => kept.extend(never.into_iter().map(|u| (u.0, NEVER))),
    }
    // r33x: each one's program, read while it runs, so "undo that" can start it again.
    let exes: Vec<Option<std::path::PathBuf>> = units
        .iter()
        .map(|(_, t)| match t {
            who::Target::Program(p) => p.first().and_then(|&p| sys::exe_of(p)),
            who::Target::Windows(w) => w.first().and_then(|&w| sys::exe_of(sys::pid_of(w))),
        })
        .collect();
    // Each on its own, at once, so one that asks to save keeps no other open.
    let outcomes: Vec<(String, close::Closed, Option<std::path::PathBuf>)> = std::thread::scope(|s| {
        let runs: Vec<_> =
            units.iter().zip(exes).map(|((n, t), e)| s.spawn(move || (n.clone(), close::close(t, force), e))).collect();
        runs.into_iter().filter_map(|r| r.join().ok()).collect()
    });
    const ADMIN: &str = "it runs as administrator";
    let mut stays: Vec<(String, &str)> = vec![];
    let mut ending = vec![];
    let mut any = false;
    let mut gone = vec![];
    for (n, c, exe) in outcomes {
        if matches!(c, close::Closed::Done | close::Closed::Ending(_) | close::Closed::FromTray) {
            gone.push((n.clone(), back::reopen(&n, exe)));
        }
        match c {
            close::Closed::Stays => stays.push((n, "it asks to save")),
            close::Closed::Denied => stays.push((n, ADMIN)),
            close::Closed::Ending(p) => ending.push((n, p)),
            close::Closed::NotRunning => continue,
            _ => {}
        }
        any = true;
    }
    stays.dedup();
    let later = if ending.is_empty() { Later::Nothing } else { Later::Ending(ending) };
    let done = match (one, stays.is_empty(), kept.is_empty()) {
        (true, _, _) if !any && name.is_empty() => said::done("Nothing to close is open.".into()),
        (true, _, _) if !any => said::done(format!("{name} is not open.")),
        (true, true, _) => said::done(format!("Closed {name}.")),
        (true, false, _) if stays[0].1 == ADMIN => {
            said::not(format!("{name} runs as administrator, so Windows did not let me close it."))
        }
        (true, false, _) => said::not(format!("{name} is still open: it asks to save, so I left it.")),
        (false, true, true) => said::done("Closed everything.".into()),
        (false, ..) => {
            let left: Vec<String> = stays.iter().chain(&kept).map(|(n, why)| format!("{n} ({why})")).collect();
            // r33u: "everything" only when nothing but what the person kept is still open.
            let mine = stays.is_empty() && kept.iter().all(|k| k.1 == "you said to keep it" || k.1 == NEVER);
            let head = if mine { "Closed everything else." } else { "Closed what I could." };
            let d = format!("{head} Still open: {}.", left.join(", "));
            if mine { said::done(d) } else { said::not(d) }
        }
    };
    (done, later, back::closed(gone, force))
}

/// r33x: "show the desktop", "minimise everything": each of the person's windows made small; "undo that" puts each
/// back as it was.
fn all_small(cx: &Ctx) -> (PcDone, back::Back) {
    use crate::journal_undo::Undo;
    let mine = std::process::id();
    let mut backs = vec![];
    for (w, ..) in shown(cx) {
        let was = wins::was(w);
        let small = [SW_SHOWMINIMIZED.0 as u32, SW_HIDE.0 as u32].contains(&was.0);
        if small || sys::pid_of(w) == mine || (cx.blocked)(w) || !wins::place(w, sc_core::pc::WindowTo::Smallest) {
            continue;
        }
        backs.push(Undo::Placed { window: w, who: crate::server::identity(w), show: was.0, rect: was.1, before: 0 });
    }
    match backs.is_empty() {
        true => (said::done("No window was open to make small.".into()), None),
        false => (said::done("Done.".into()), Some(("made every window small".into(), Undo::Many(backs)))),
    }
}

fn window(what: &What, to: sc_core::pc::WindowTo, cx: &Ctx) -> (PcDone, back::Back) {
    let w = match what {
        What::This => this(cx).map(|(w, _)| w),
        What::App(a) if let Some(w) = titled(a, cx) => Some(w),
        What::App(a) => match open::find(cx.index, a) {
            // Its window that shows; a hidden helper window of the same program is never the one moved.
            Ok(app) => {
                let ws: Vec<u64> = who::of(&app).windows().into_iter().filter(|&w| (cx.reach)(w)).collect();
                ws.iter().copied().find(|&w| wins::visible(w)).or(ws.first().copied())
            }
            Err(near) => return (said::not_found(a, near), None),
        },
        _ => return (said::not("Name one program or say \"this window\".".into()), None),
    };
    let Some(w) = w.filter(|&w| (cx.reach)(w) && !(cx.blocked)(w)) else {
        return (said::not("That window is not open.".into()), None);
    };
    if to == sc_core::pc::WindowTo::NextScreen && wins::screens() < 2 {
        return (said::not("There is only one screen.".into()), None);
    }
    let (was, before) = (wins::was(w), this(cx).map_or(0, |f| f.0));
    let mut ok = wins::place(w, to);
    // The app the person typed in may take the front back a moment later (it shows the answer): once more then.
    if ok && to == sc_core::pc::WindowTo::Front {
        std::thread::sleep(std::time::Duration::from_millis(250));
        let front = unsafe { windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow() }.0 as u64;
        ok = front == w || wins::to_front(w);
    }
    if !ok {
        return (said::not("Windows did not let me move that window.".into()), None);
    }
    use sc_core::pc::WindowTo::*;
    let did = match to {
        Front => "brought a window to the front",
        Smallest => "made a window small",
        Largest => "made a window large",
        Normal => "put a window to its normal size",
        Left | Right | NextScreen => "moved a window",
    };
    let before = if to == Front { before } else { 0 };
    (said::done("Done.".into()), back::placed(w, did.into(), was, before))
}

#[cfg(test)]
mod tests {
    #[test]
    fn everything_never_closes_windows_its_shell_or_us() {
        for p in [
            r"c:\windows\explorer.exe",
            r"c:\windows\system32\taskmgr.exe",
            r"c:\program files\space command\space-command.exe",
            r"c:\program files\space command\sc-hands.exe",
        ] {
            assert!(super::shell(p), "{p}");
        }
        assert!(!super::shell(r"c:\users\a\appdata\local\discord\app-1.0\discord.exe"));
        // r33u: Windows' own apps close too.
        for p in [
            r"c:\windows\system32\notepad.exe",
            r"c:\program files\windowsapps\microsoft.windowsnotepad_11\notepad\notepad.exe",
            r"c:\windows\system32\applicationframehost.exe",
            r"c:\program files\windowsapps\microsoft.windowsterminal_1\windowsterminal.exe",
            r"c:\windows\system32\cmd.exe",
            r"c:\windows\system32\windowspowershell\v1.0\powershell.exe",
        ] {
            assert!(!super::shell(p), "{p}");
        }
        assert!(!super::shell(r"c:\program files\google\chrome\application\chrome.exe"));
    }

    /// r33u: a console that runs a build stays; an idle one (its shell alone) closes.
    #[test]
    fn a_console_that_runs_something_stays() {
        let p = |pid, parent, exe: &str| (pid, parent, exe.to_string());
        let idle = [p(10, 1, "cmd.exe"), p(11, 10, "conhost.exe")];
        assert!(!super::busy(r"c:\windows\system32\cmd.exe", 10, &idle));
        let build = [p(10, 1, "cmd.exe"), p(11, 10, "conhost.exe"), p(12, 10, "cargo.exe")];
        assert!(super::busy(r"c:\windows\system32\cmd.exe", 10, &build));
        assert!(super::busy(r"c:\windows\system32\conhost.exe", 11, &build), "its window may be conhost's");
        let wt = [p(20, 1, "WindowsTerminal.exe"), p(21, 20, "OpenConsole.exe"), p(22, 20, "pwsh.exe"), p(23, 22, "python.exe")];
        assert!(super::busy(r"c:\x\windowsterminal.exe", 20, &wt));
        assert!(!super::busy(r"c:\x\windowsterminal.exe", 20, &wt[..3]));
        assert!(!super::busy(r"c:\x\notepad.exe", 30, &build), "only consoles");
    }
}
