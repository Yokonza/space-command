//! Measures which way Hands steps go in Notepad and File Explorer: in the background (front window and pointer
//! kept) or through the front. Our testwin is put in front before each step, so "kept" means it stayed there.
//! Opens only its own windows and closes only those. Prints a table; asserts only what is stable.
mod common;
use common::*;
use sc_core::step::{Action, Expect, Kind, Step, WindowAction};
use sc_hands::reader::{Place, Reader, Where, window_process, window_title};
use std::collections::HashSet;
use std::path::Path;
use std::process::Command;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::BOOL;

fn windows() -> Vec<u64> {
    unsafe extern "system" fn each(h: HWND, l: LPARAM) -> BOOL {
        let mut cloaked = 0u32;
        let _ = unsafe {
            windows::Win32::Graphics::Dwm::DwmGetWindowAttribute(
                h,
                windows::Win32::Graphics::Dwm::DWMWA_CLOAKED,
                (&raw mut cloaked).cast(),
                4,
            )
        };
        if unsafe { IsWindowVisible(h) }.as_bool() && cloaked == 0 {
            unsafe { &mut *(l.0 as *mut Vec<u64>) }.push(h.0 as u64);
        }
        true.into()
    }
    let mut out = vec![];
    let _ = unsafe { EnumWindows(Some(each), LPARAM(&mut out as *mut _ as isize)) };
    out
}

/// Waits for a new window whose title fits.
fn new_window(before: &HashSet<u64>, title: impl Fn(&str) -> bool) -> Option<u64> {
    let t = Instant::now();
    while t.elapsed() < Duration::from_secs(15) {
        if let Some(w) = windows().into_iter().find(|w| !before.contains(w) && title(&window_title(*w))) {
            return Some(w);
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    None
}

/// Our window, closed even when a step's check fails.
struct Ours(u64);
impl Drop for Ours {
    fn drop(&mut self) {
        if self.0 != 0 {
            close(self.0);
        }
    }
}

fn close(window: u64) {
    let _ = unsafe { PostMessageW(Some(HWND(window as *mut _)), WM_CLOSE, WPARAM(0), LPARAM(0)) };
}

fn front() -> u64 {
    unsafe { GetForegroundWindow() }.0 as u64
}

struct Run<'a> {
    w: &'a TestWindow,
    k: usize,
    rows: Vec<String>,
}
impl Run<'_> {
    /// Puts our testwin in front, does the step, and records its result and Way line.
    fn step(&mut self, app: &str, what: &str, window: u64, at: Where, action: Action, expect: Expect) {
        self.k += 1;
        let (mut f, _) = task_named(self.w, &format!("front{}", self.k), 1);
        let _ = f.act(
            self.w.handle,
            &Where::Window,
            &Step { action: Action::Window(WindowAction::Front), expect: Expect::Nothing },
            &mut |_| true,
        );
        drop(f);
        std::thread::sleep(Duration::from_millis(300));
        let ours = front() == self.w.handle;
        // One task per step: its journal is locked while the task is open.
        let id = format!("step{}", self.k);
        let (mut t, _) = task_named(self.w, &id, 1);
        let r = t.act(window, &at, &Step { action, expect }, &mut |_| true).unwrap();
        drop(t);
        let journal = std::fs::read_to_string(self.w.folder.join(format!("{id}.jsonl"))).unwrap();
        let way = journal.lines().find(|l| l.starts_with("{\"Way\""));
        let field = |l: &str, k: &str| l.split(k).nth(1).map(|s| s.split(['"', ',', '}']).next().unwrap_or("").to_string());
        let (way, kept) = match way {
            Some(l) => (field(l, "\"way\":\"").unwrap_or_default(), field(l, "\"kept\":").unwrap_or_default()),
            None => ("(no Way line)".into(), "-".into()),
        };
        let row = format!("{app:8} | {what:22} | {way:40} | {kept:5} | testwin front before: {ours} | {r:?}");
        println!("{row}");
        self.rows.push(row.clone());
        // Every step that was sent has its Way line; one not sent (already done, refused) has none.
        assert!(!matches!(r, sc_core::result::StepResult::Seen(_)) || !kept.eq("-"), "{row}");
    }
}

/// The first control of a kind that holds the text of a Notepad document.
fn document(window: u64) -> Option<Place> {
    let mut reader = Reader::new();
    let t = Instant::now();
    while t.elapsed() < Duration::from_secs(10) {
        if let Ok(all) = reader.read(window, Duration::from_secs(5))
            && let Some(c) = all.iter().find(|c| c.seen.kind == Kind::Document).or(all.iter().find(|c| c.seen.kind == Kind::Edit))
        {
            return Some(Place::named(c.seen.kind, &c.seen.name));
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    None
}

fn notepad(run: &mut Run, folder: &Path) {
    // Notepad on Windows 11 may open a new file as a tab of a running window: then we could not be sure to close
    // only our own. So we skip it when any Notepad window is open.
    if windows().iter().any(|w| window_title(*w).ends_with("Notepad")) {
        println!("notepad: skipped, a Notepad window is already open and may be the person's");
        return;
    }
    let file = folder.join(format!("ways-{}.txt", std::process::id()));
    std::fs::write(&file, "").unwrap();
    let name = file.file_name().unwrap().to_string_lossy().to_string();
    let before: HashSet<u64> = windows().into_iter().collect();
    let _ = Command::new("notepad.exe").arg(&file).spawn();
    let Some(np) = new_window(&before, |t| t.starts_with(&name)) else {
        println!("notepad: skipped, no new window of its own (maybe a tab elsewhere)");
        return;
    };
    let mut ours = Ours(np);
    let Some(doc) = document(np) else {
        println!("notepad: skipped, no document control seen");
        return;
    };
    println!("notepad: document is {:?} {:?}", doc.kind, doc.name);
    let text = "Hands beside you";
    run.step("Notepad", "write text", np, Where::Control(doc.clone()), Action::SetText(text.into()), Expect::TextIs(text.into()));
    run.step(
        "Notepad",
        "keys ctrl+s",
        np,
        Where::Focus,
        Action::Keys("ctrl+s".into()),
        Expect::FileIs { path: file.clone(), text: text.into() },
    );
    run.step(
        "Notepad",
        "press menu View",
        np,
        Where::Control(Place::named(Kind::MenuItem, "View")),
        Action::Press,
        Expect::Nothing,
    );
    run.step("Notepad", "keys escape", np, Where::Focus, Action::Keys("escape".into()), Expect::Nothing);
    // Close our window only. Saved, so no question; if one stays, the process has only our windows (checked above).
    ours.0 = 0;
    close(np);
    std::thread::sleep(Duration::from_millis(1500));
    if windows().contains(&np) {
        let pid = window_process(np);
        let _ = Command::new("taskkill").args(["/F", "/PID", &pid.to_string()]).output();
    }
}

fn explorer(run: &mut Run, folder: &Path) {
    let name = format!("sc-ways-{}", std::process::id());
    let dir = folder.join(&name);
    std::fs::create_dir_all(dir.join("sub")).unwrap();
    for n in ["alpha.txt", "beta.txt"] {
        std::fs::write(dir.join(n), "x").unwrap();
    }
    std::fs::write(dir.join("sub").join("inner.txt"), "x").unwrap();
    let before: HashSet<u64> = windows().into_iter().collect();
    // explorer.exe hands the work to the running shell and ends at once. Never kill the shell: close our window.
    let _ = Command::new("explorer.exe").arg(&dir).status();
    let Some(ex) = new_window(&before, |t| t.starts_with(&name)) else {
        println!("explorer: skipped, no new window");
        return;
    };
    let _ours = Ours(ex);
    std::thread::sleep(Duration::from_millis(1000));
    let item = |n: &str| Where::Control(Place::named(Kind::ListItem, n));
    run.step("Explorer", "select beta.txt", ex, item("beta.txt"), Action::Select, Expect::Nothing);
    run.step(
        "Explorer",
        "rename alpha to gamma",
        ex,
        Where::Window,
        Action::Rename { from: "alpha.txt".into(), to: "gamma.txt".into() },
        Expect::Nothing,
    );
    run.step("Explorer", "open folder sub", ex, item("sub"), Action::Press, Expect::ControlAppears { name: "inner.txt".into() });
    assert!(dir.join("gamma.txt").exists() && !dir.join("alpha.txt").exists(), "the rename did not happen on disk");
}

#[test]
fn notepad_and_explorer_steps_measured() {
    if common::no_turn() {
        return;
    }
    let w = TestWindow::open("ways", &[]);
    let mut run = Run { w: &w, k: 0, rows: vec![] };
    let folder = w.folder.clone();
    notepad(&mut run, &folder);
    explorer(&mut run, &folder);
    std::thread::sleep(Duration::from_millis(500));
    println!("--- app | step | way | kept | front before | result");
    for r in &run.rows {
        println!("{r}");
    }
}
