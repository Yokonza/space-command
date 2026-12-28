//! Hands on other people's programs: Calculator, File Explorer on a folder of ours, Settings (read and switch
//! pages only) and Paint, with an empty window of ours behind. Opens windows, so it is ignored by default:
//! cargo test -p sc-hands --release --test desktop -- --ignored --nocapture --test-threads 1
mod common;

use sc_core::step::{Action, Expect, Kind, Step};
use sc_hands::act::Task;
use sc_hands::reader::{Place, Reader, Where, window_process, window_title};
use std::collections::HashSet;
use std::io::{BufRead, BufReader};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::BOOL;

const LIMIT: Duration = Duration::from_secs(5);

/// The app's saved settings, copied to disk before the test and put back after (owner's rule, 18 Dec). A copy left
/// by a run that did not finish is put back first.
struct Backup {
    dir: PathBuf,
    folders: Vec<PathBuf>,
    keys: Vec<&'static str>,
}
impl Backup {
    /// `package`: the Store app's folder in LocalAppData\Packages; `keys`: registry keys under HKCU.
    fn new(app: &str, package: Option<&str>, keys: &[&'static str]) -> Self {
        let dir = PathBuf::from(r"D:\build\test-backups").join(app).join("hands-desktop");
        let packages = PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap()).join("Packages");
        let folders = package.map(|p| ["Settings", "LocalState"].map(|f| packages.join(p).join(f)).to_vec()).unwrap_or_default();
        let b = Self { dir, folders, keys: keys.to_vec() };
        if b.dir.join("done").exists() {
            b.restore();
        }
        let _ = std::fs::remove_dir_all(&b.dir);
        std::fs::create_dir_all(&b.dir).unwrap();
        for (i, f) in b.folders.iter().enumerate().filter(|(_, f)| f.exists()) {
            assert!(robocopy(f, &b.dir.join(i.to_string())), "could not back up {}", f.display());
        }
        for (i, k) in b.keys.iter().enumerate() {
            let file = b.dir.join(format!("{i}.reg"));
            let ok = Command::new("reg").args(["export", k]).arg(&file).arg("/y").output().unwrap().status.success();
            assert!(ok || !file.exists(), "could not back up {k}");
        }
        std::fs::write(b.dir.join("done"), "complete").unwrap();
        b
    }
    fn restore(&self) {
        for (i, f) in self.folders.iter().enumerate() {
            let saved = self.dir.join(i.to_string());
            if saved.exists() && !robocopy(&saved, f) {
                eprintln!("could not put back {}; the copy stays in {}", f.display(), self.dir.display());
                return;
            }
        }
        for i in 0..self.keys.len() {
            let file = self.dir.join(format!("{i}.reg"));
            if file.exists() && !Command::new("reg").arg("import").arg(&file).output().unwrap().status.success() {
                eprintln!("could not put back {}; the copy stays in {}", self.keys[i], self.dir.display());
                return;
            }
        }
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}
impl Drop for Backup {
    fn drop(&mut self) {
        self.restore();
    }
}
/// An exact copy of a folder; files the app still holds open and did not change are skipped.
fn robocopy(from: &std::path::Path, to: &std::path::Path) -> bool {
    let s = Command::new("robocopy").arg(from).arg(to).args(["/MIR", "/R:3", "/W:1", "/NJH", "/NJS", "/NFL", "/NDL"]).status();
    s.is_ok_and(|s| s.code().is_some_and(|c| c < 8))
}

fn windows() -> Vec<u64> {
    unsafe extern "system" fn each(h: HWND, l: LPARAM) -> BOOL {
        // Store apps keep hidden ("cloaked") windows that count as visible.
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

/// Our own windows: the empty one behind, and the program's new window, closed even when a test fails.
struct Opened {
    window: u64,
    /// Killed by its id only when that process shows no other window; otherwise the window is asked to close.
    kill: bool,
    backdrop: Child,
    folder: PathBuf,
    reader: Reader,
    task: Task,
}
impl Drop for Opened {
    fn drop(&mut self) {
        let pid = window_process(self.window);
        let alone = windows().iter().filter(|w| window_process(**w) == pid).count() == 1;
        if self.kill && alone {
            let _ = Command::new("taskkill").args(["/F", "/PID", &pid.to_string()]).output();
        } else {
            let _ = unsafe { PostMessageW(Some(HWND(self.window as *mut _)), WM_CLOSE, WPARAM(0), LPARAM(0)) };
        }
        let _ = self.backdrop.kill();
        let _ = self.backdrop.wait();
        std::thread::sleep(Duration::from_millis(300));
        let _ = std::fs::remove_dir_all(&self.folder);
    }
}

/// Starts a program and waits for its new window, whose title fits `title`. Prints the first read.
fn open(name: &str, start: impl FnOnce(&PathBuf), title: impl Fn(&str) -> bool, kill: bool) -> Option<Opened> {
    sc_hands::init();
    let folder = std::env::temp_dir().join(format!("sc-desk-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).unwrap();
    if windows().iter().any(|w| title(&window_title(*w))) {
        println!("{name}: skipped, a window like it is already open and may be the person's");
        return None;
    }
    let mut backdrop = Command::new(env!("CARGO_BIN_EXE_testwin"))
        .args(["SC backdrop", &folder.display().to_string(), "--backdrop"])
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut line = String::new();
    BufReader::new(backdrop.stdout.take().unwrap()).read_line(&mut line).unwrap();
    let before: HashSet<u64> = windows().into_iter().collect();
    start(&folder);
    let t = Instant::now();
    let window = loop {
        if let Some(w) = windows().into_iter().find(|w| !before.contains(w) && title(&window_title(*w))) {
            break w;
        }
        if t.elapsed() > Duration::from_secs(15) {
            let _ = backdrop.kill();
            panic!("{name}: no window");
        }
        std::thread::sleep(Duration::from_millis(20));
    };
    let shown = t.elapsed();
    let mut reader = Reader::new();
    let t = Instant::now();
    let n = loop {
        let n = reader.read(window, LIMIT).map(|c| c.len()).unwrap_or(0);
        if n > 20 || t.elapsed() > Duration::from_secs(10) {
            break n;
        }
        std::thread::sleep(Duration::from_millis(20));
    };
    println!("{name}: window after {:.0} ms, first read {:.0} ms later, {n} controls", ms(shown), ms(t.elapsed()));
    let stop = Arc::new(sc_core::session::Control::default());
    let mut task = Task::new(stop, sc_core::journal::Journal::create(&folder, "desk", "Desk", 50).unwrap(), 200);
    task.wait = Duration::from_millis(1500);
    let mut o = Opened { window, kill, backdrop, folder, reader, task };
    let mut v: Vec<f64> = (0..10)
        .map(|_| {
            let t = Instant::now();
            o.reader.read(o.window, LIMIT).unwrap();
            ms(t.elapsed())
        })
        .collect();
    v.sort_by(f64::total_cmp);
    println!("  read {:.0} ms middle, {:.0} worst", v[5], v[9]);
    Some(o)
}

fn ms(d: Duration) -> f64 {
    d.as_secs_f64() * 1000.0
}

impl Opened {
    fn step(&mut self, kind: Kind, name: &str, action: Action, expect: Expect) -> String {
        let at = Where::Control(Place::named(kind, name));
        format!("{:?}", self.task.act(self.window, &at, &Step { action, expect }, &mut |_| true).unwrap())
    }
    fn names(&mut self, kind: Kind) -> Vec<String> {
        self.reader.read(self.window, LIMIT).unwrap().into_iter().filter(|c| c.seen.kind == kind).map(|c| c.seen.name).collect()
    }
}

fn shell(target: &str) {
    // explorer.exe hands the work to the running shell and ends at once.
    let _ = Command::new("explorer.exe").arg(target).status();
}

#[test]
#[ignore]
fn calculator() {
    if common::no_turn() {
        return;
    }
    let _kept = Backup::new("Calculator", Some("Microsoft.WindowsCalculator_8wekyb3d8bbwe"), &[]);
    let Some(mut o) = open(
        "calculator",
        |_| shell("shell:AppsFolder\\Microsoft.WindowsCalculator_8wekyb3d8bbwe!App"),
        |t| t == "Calculator",
        false,
    ) else {
        return;
    };
    for b in ["Seven", "Plus", "Two", "Equals"] {
        let r = o.step(Kind::Button, b, Action::Press, Expect::Nothing);
        println!("  press {b}: {r}");
    }
    let display: Vec<_> = o
        .reader
        .read(o.window, LIMIT)
        .unwrap()
        .into_iter()
        .filter(|c| c.seen.name.starts_with("Display is"))
        .map(|c| c.seen.name)
        .collect();
    println!("  {display:?}");
    assert_eq!(display, ["Display is 9"]);
}

#[test]
#[ignore]
fn file_explorer_on_our_folder() {
    if common::no_turn() {
        return;
    }
    // Where Explorer keeps each folder's view.
    let _kept = Backup::new("Explorer", None, &[r"HKCU\Software\Classes\Local Settings\Software\Microsoft\Windows\Shell"]);
    let name = format!("sc-files-{}", std::process::id());
    let Some(mut o) = open(
        "explorer",
        |f| {
            let f = f.join(&name);
            std::fs::create_dir_all(&f).unwrap();
            for n in ["alpha.txt", "beta.txt", "গান.txt"] {
                std::fs::write(f.join(n), "x").unwrap();
            }
            shell(&f.display().to_string());
        },
        |t| t.starts_with(&name),
        false,
    ) else {
        return;
    };
    let items = o.names(Kind::ListItem);
    println!("  items {items:?}");
    assert!(items.iter().any(|i| i == "গান.txt"));
    let r = o.step(Kind::ListItem, "beta.txt", Action::Select, Expect::Nothing);
    println!("  select beta.txt: {r}");
    // Scoreboard task 19: the exact file, never over another, both names checked on disk.
    let mut rename = |from: &str, to: &str| {
        let step = Step { action: Action::Rename { from: from.into(), to: to.into() }, expect: Expect::Nothing };
        format!("{:?}", o.task.act(o.window, &Where::Window, &step, &mut |_| true).unwrap())
    };
    let r = rename("alpha.txt", "beta.txt");
    assert!(r.contains("already"), "never replaces a file: {r}");
    assert_eq!(rename("alpha", "gamma"), "Seen(ResultChecked)");
    let dir = o.folder.join(&name);
    assert!(dir.join("gamma.txt").exists() && !dir.join("alpha.txt").exists() && dir.join("beta.txt").exists());
}

#[test]
#[ignore]
fn settings_read_and_switch_pages() {
    if common::no_turn() {
        return;
    }
    let _kept = Backup::new("Settings", Some("windows.immersivecontrolpanel_cw5n1h2txyewy"), &[]);
    let Some(mut o) = open("settings", |_| shell("ms-settings:about"), |t| t == "Settings", false) else { return };
    println!("  about page: {:?}", o.names(Kind::ListItem));
    // A narrow window hides the page list behind a button.
    println!("  press Open Navigation: {}", o.step(Kind::Button, "Open Navigation", Action::Press, Expect::Nothing));
    std::thread::sleep(Duration::from_millis(400));
    let items = o.names(Kind::ListItem);
    println!("  pages {items:?}");
    let page = items.iter().find(|i| i.contains("Bluetooth")).cloned().unwrap_or_default();
    let r = o.step(Kind::ListItem, &page, Action::Select, Expect::Nothing);
    println!("  switch to {page}: {r}");
    assert!(r.starts_with("Seen"), "{r}");
    std::thread::sleep(Duration::from_millis(500));
    let heads: Vec<_> = o
        .reader
        .read(o.window, LIMIT)
        .unwrap()
        .into_iter()
        .map(|c| c.seen.name)
        .filter(|n| n.contains("Bluetooth"))
        .take(5)
        .collect();
    println!("  now shows {heads:?}");
    assert!(!heads.is_empty());
}

#[test]
#[ignore]
fn paint() {
    if common::no_turn() {
        return;
    }
    let _kept = Backup::new(
        "Paint",
        Some("Microsoft.Paint_8wekyb3d8bbwe"),
        &[r"HKCU\Software\Microsoft\Windows\CurrentVersion\Applets\Paint"],
    );
    let Some(mut o) = open("paint", |_| drop(Command::new("mspaint.exe").spawn()), |t| t.ends_with("- Paint"), true) else {
        return;
    };
    let buttons = o.names(Kind::Button);
    println!("  {} buttons, first {:?}", buttons.len(), buttons.iter().take(12).collect::<Vec<_>>());
    let all = o.reader.read(o.window, LIMIT).unwrap();
    let canvas = all
        .iter()
        .filter(|c| c.seen.kind == Kind::Other)
        .max_by_key(|c| (c.area.right - c.area.left) * (c.area.bottom - c.area.top));
    println!("  biggest part: {:?}", canvas.map(|c| (&c.seen.name, c.area)));
}
