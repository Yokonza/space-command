#![allow(dead_code)]
pub mod own;
use std::io::{BufRead, BufReader};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::time::Duration;

use sc_core::journal::Journal;
use sc_core::result::{Proof, StepResult};
use sc_core::session::Control as Stop;
use sc_core::step::{Action, Expect, Kind, Step};
use sc_hands::act::Task;
use sc_hands::reader::Place;
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::{
    BM_SETCHECK, GetForegroundWindow, PostMessageW, SendDlgItemMessageW, SetForegroundWindow, WM_COMMAND, WM_GETTEXTLENGTH,
    WM_SETTEXT,
};

pub const CHECKED: StepResult = StepResult::Seen(Proof::ResultChecked);

pub fn task(w: &TestWindow, planned: usize) -> (Task, Arc<Stop>) {
    task_named(w, "task", planned)
}
pub fn task_named(w: &TestWindow, id: &str, planned: usize) -> (Task, Arc<Stop>) {
    let stop = Arc::new(Stop::default());
    let mut t = Task::new(stop.clone(), Journal::create(&w.folder, id, "Test", planned).unwrap(), 100);
    t.wait = Duration::from_millis(1200);
    // These tests count questions as they were before `control.trust`.
    t.approvals.trust = sc_core::rules::Trust::EachApp;
    (t, stop)
}
pub fn in_front(window: u64) -> bool {
    unsafe { GetForegroundWindow() }.0 as u64 == window
}
/// Our test window in front, or the test ends here: keys pressed after this must never land anywhere else.
pub fn to_front(window: u64) {
    for _ in 0..10 {
        // Windows gives the front only to the program with the last input (nobody touches the test room).
        sc_hands::input::nudge();
        let _ = unsafe { SetForegroundWindow(HWND(window as *mut _)) };
        std::thread::sleep(Duration::from_millis(50));
        if in_front(window) {
            return;
        }
    }
    panic!("Windows did not let our test window to the front");
}
/// A key with no mark of ours: to Hands it is the person's.
pub fn press_as_person(key: windows::Win32::UI::Input::KeyboardAndMouse::VIRTUAL_KEY) {
    use windows::Win32::UI::Input::KeyboardAndMouse::*;
    let input = |flags| INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: key, dwFlags: flags, ..Default::default() } },
    };
    unsafe { SendInput(&[input(KEYBD_EVENT_FLAGS(0)), input(KEYEVENTF_KEYUP)], size_of::<INPUT>() as i32) };
}
pub fn button(name: &str) -> Place {
    Place::named(Kind::Button, name)
}
pub fn body() -> Place {
    Place::named(Kind::Document, "Body")
}
pub fn write(text: &str) -> Step {
    Step { action: Action::SetText(text.into()), expect: Expect::TextIs(text.into()) }
}
pub fn press(expect: Expect) -> Step {
    Step { action: Action::Press, expect }
}
pub fn note(w: &TestWindow, text: &str) -> Expect {
    Expect::FileIs { path: w.folder.join("note.txt"), text: text.into() }
}
pub fn sent(w: &TestWindow, times: usize) -> Expect {
    Expect::FileIs { path: w.folder.join("sent.log"), text: "sent\n".repeat(times) }
}
pub fn shows(text: &str) -> Expect {
    Expect::Shows { control: "102".into(), text: text.into() }
}

/// Our own test window in its own program, closed at the end even when a test fails.
pub struct TestWindow {
    pub handle: u64,
    pub folder: PathBuf,
    process: Arc<std::sync::Mutex<Child>>,
}
impl TestWindow {
    pub fn open(name: &str, extra: &[&str]) -> Self {
        sc_hands::init();
        let folder = std::env::temp_dir().join(format!("sc-win-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        Self::open_in(name, folder, extra)
    }
    pub fn open_in(name: &str, folder: PathBuf, extra: &[&str]) -> Self {
        let mut testwin = Command::new(env!("CARGO_BIN_EXE_testwin"));
        let (process, line) = first_line(testwin.arg(format!("SC test {name}")).arg(&folder).args(extra), LIMIT);
        Self { handle: line.trim().parse().unwrap(), folder, process }
    }
    /// Makes the window stop answering for four seconds.
    pub fn freeze(&self) {
        unsafe { PostMessageW(Some(HWND(self.handle as *mut _)), WM_COMMAND, WPARAM(206), LPARAM(0)) }.unwrap();
        std::thread::sleep(Duration::from_millis(100));
    }
    /// Empties the text, turns the switch off and removes the saved file.
    pub fn reset(&self) {
        let h = HWND(self.handle as *mut _);
        unsafe {
            // SetDlgItemText cannot change a text field in another program. The message can.
            let empty = [0u16];
            SendDlgItemMessageW(h, 101, WM_SETTEXT, WPARAM(0), LPARAM(empty.as_ptr() as isize));
            assert_eq!(SendDlgItemMessageW(h, 101, WM_GETTEXTLENGTH, WPARAM(0), LPARAM(0)).0, 0, "reset did not work");
            SendDlgItemMessageW(h, 210, BM_SETCHECK, WPARAM(0), LPARAM(0));
            // The `--form` fields too: a field still full from an earlier try makes its step "already done", with no Way.
            for id in 230..233 {
                SendDlgItemMessageW(h, id, WM_SETTEXT, WPARAM(0), LPARAM(empty.as_ptr() as isize));
            }
        }
        let _ = std::fs::remove_file(self.folder.join("note.txt"));
        let _ = std::fs::remove_file(self.folder.join("keys.log"));
    }
    /// Changes the note text as the person would, without Hands.
    pub fn set_body(&self, text: &str) {
        let wide: Vec<u16> = text.encode_utf16().chain([0]).collect();
        unsafe { SendDlgItemMessageW(HWND(self.handle as *mut _), 101, WM_SETTEXT, WPARAM(0), LPARAM(wide.as_ptr() as isize)) };
    }
    pub fn body_lines(&self) -> isize {
        const EM_GETLINECOUNT: u32 = 0xBA;
        unsafe { SendDlgItemMessageW(HWND(self.handle as *mut _), 101, EM_GETLINECOUNT, WPARAM(0), LPARAM(0)) }.0
    }
    pub fn file(&self, name: &str) -> Option<String> {
        std::fs::read_to_string(self.folder.join(name)).ok()
    }
}
/// A test window lives at most this long: a hung test then fails instead of holding the screen turn.
const LIMIT: Duration = Duration::from_secs(300);
/// Starts a program and reads its first line. A program that hangs before it is ended at the limit too.
pub fn first_line(c: &mut Command, limit: Duration) -> (Arc<std::sync::Mutex<Child>>, String) {
    let mut c = c.stdout(Stdio::piped()).spawn().unwrap();
    let out = c.stdout.take().unwrap();
    // The watchdog starts first: read_line waits as long as the program says nothing (review 10, #12).
    let c = limited(c, limit);
    let mut line = String::new();
    let _ = BufReader::new(out).read_line(&mut line);
    (c, line)
}
/// Closes the window at the time limit, and ends the whole test program if the test still has not ended 30 s later.
fn limited(c: Child, limit: Duration) -> Arc<std::sync::Mutex<Child>> {
    let c = Arc::new(std::sync::Mutex::new(c));
    let w = Arc::downgrade(&c);
    std::thread::spawn(move || {
        std::thread::sleep(limit);
        let Some(c) = w.upgrade() else { return };
        eprintln!("time limit: closing the test window");
        let _ = c.lock().unwrap_or_else(|e| e.into_inner()).kill();
        drop(c);
        std::thread::sleep(Duration::from_secs(30));
        if w.upgrade().is_some() {
            eprintln!("time limit: the test did not end");
            std::process::exit(1);
        }
    });
    c
}
impl Drop for TestWindow {
    fn drop(&mut self) {
        let mut p = self.process.lock().unwrap_or_else(|e| e.into_inner());
        let _ = p.kill();
        let _ = p.wait();
        let _ = std::fs::remove_dir_all(&self.folder);
    }
}

/// In the test room (checks/room): it has no Store apps but Settings, and half the speed of the real PC.
pub fn in_room() -> bool {
    std::env::var("USERNAME").as_deref() == Ok("WDAGUtilityAccount")
}

/// Tests that open windows or move the real mouse and keys run only inside a screen turn, so a person at this PC is
/// never disturbed: `python -I checks/agents.py --turn cargo test ...` sets SC_SCREEN_TURN=1. True means skip.
pub fn no_turn() -> bool {
    use std::io::Write;
    let skip = std::env::var("SC_SCREEN_TURN").as_deref() != Ok("1");
    if skip {
        let name = std::thread::current().name().unwrap_or("test").to_string();
        // Straight to stderr: the test harness hides println! from passing tests.
        let _ = writeln!(
            std::io::stderr(),
            "skipped {name}: screen test, run it with python -I checks/agents.py --turn cargo test ..."
        );
    } else {
        // The screen tests of one file take turns: there is one mouse, and a wheel sent beside another test's click
        // went to another window (r32f). Held until the test's thread ends, so no caller has to keep a guard.
        static ONE: std::sync::Mutex<()> = std::sync::Mutex::new(());
        thread_local!(static HELD: std::cell::RefCell<Option<std::sync::MutexGuard<'static, ()>>> = const { std::cell::RefCell::new(None) });
        HELD.with(|h| {
            h.borrow_mut().get_or_insert_with(|| ONE.lock().unwrap_or_else(|e| e.into_inner()));
        });
    }
    skip
}

/// Every core spins until this is dropped: a busy PC (a build, a game, a render).
pub struct Busy(Arc<std::sync::atomic::AtomicBool>);
impl Busy {
    pub fn start() -> Self {
        let on = Arc::new(std::sync::atomic::AtomicBool::new(true));
        for _ in 0..std::thread::available_parallelism().map_or(8, |n| n.get()) {
            let on = on.clone();
            std::thread::spawn(move || {
                let mut x = 0u64;
                while on.load(std::sync::atomic::Ordering::Relaxed) {
                    x = std::hint::black_box(x.wrapping_mul(31).wrapping_add(7));
                }
            });
        }
        Self(on)
    }
}
impl Drop for Busy {
    fn drop(&mut self) {
        self.0.store(false, std::sync::atomic::Ordering::Relaxed);
    }
}

/// The program a window belongs to, for what a failure prints.
pub fn program(w: u64) -> String {
    use windows::Win32::System::Threading::*;
    let mut name = [0u16; 400];
    let mut n = name.len() as u32;
    unsafe {
        let Ok(p) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, sc_hands::reader::window_process(w)) else {
            return "?".into();
        };
        let _ = QueryFullProcessImageNameW(p, PROCESS_NAME_WIN32, windows::core::PWSTR(name.as_mut_ptr()), &mut n);
        let _ = windows::Win32::Foundation::CloseHandle(p);
    }
    String::from_utf16_lossy(&name[..n as usize])
}
