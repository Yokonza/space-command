//! Part 8: sc-hands.exe accepts only our App. Strangers, replays and oversized messages are refused.

mod common;
use sc_core::protocol::*;
use sc_core::step::{Action, Expect, Kind};
use std::io::{BufRead, BufReader, Write};
use std::os::windows::process::CommandExt;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

const SECRET: &str = "0123456789abcdef0123456789abcdef-test";

struct Hands {
    child: Child,
    pipe: String,
    data: std::path::PathBuf,
}
impl Hands {
    fn start(tag: &str) -> Self {
        let pipe = format!(r"\\.\pipe\space-command-test{tag}{}x0123456789", std::process::id());
        let data = std::env::temp_dir().join(format!("sc-hands-data-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&data); // Windows reuses process ids: start without an older run's files
        let mut child = Command::new(env!("CARGO_BIN_EXE_sc-hands"))
            .env("SC_HANDS_DATA", &data)
            .stdin(Stdio::piped())
            .stderr(Stdio::piped())
            // As App starts it.
            .creation_flags(0x0800_0000 /* CREATE_NO_WINDOW */)
            .spawn()
            .unwrap();
        writeln!(child.stdin.take().unwrap(), "{pipe}\n{SECRET}").unwrap();
        Self { child, pipe, data }
    }
    fn open(&self) -> std::fs::File {
        let until = Instant::now() + Duration::from_secs(5);
        loop {
            match std::fs::OpenOptions::new().read(true).write(true).open(&self.pipe) {
                Ok(f) => return f,
                Err(e) if Instant::now() > until => panic!("could not open the pipe: {e}"),
                Err(_) => std::thread::sleep(Duration::from_millis(20)),
            }
        }
    }
    /// Waits for Hands to end and returns its exit code.
    fn ended(&mut self) -> Option<i32> {
        let until = Instant::now() + Duration::from_secs(5);
        while Instant::now() < until {
            if let Some(s) = self.child.try_wait().unwrap() {
                return s.code();
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        None
    }
}
impl Drop for Hands {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        let _ = std::fs::remove_dir_all(&self.data);
    }
}

/// The answer to `line`. Events come between answers at any time ("the PC is not locked" at start) and are passed over.
fn ask(f: &mut std::fs::File, r: &mut impl BufRead, line: &str) -> String {
    writeln!(f, "{line}").unwrap();
    loop {
        let mut answer = String::new();
        r.read_line(&mut answer).unwrap();
        if !answer.contains("\"event\"") {
            return answer;
        }
    }
}

#[test]
fn our_app_talks_and_replays_are_refused() {
    let mut h = Hands::start("a");
    let mut f = h.open();
    let mut r = BufReader::new(f.try_clone().unwrap());
    let hello = format!(r#"{{"id":1,"cmd":"hello","secret":"{SECRET}"}}"#);
    assert!(ask(&mut f, &mut r, &hello).contains("\"done\""));
    // Only one connection at a time.
    assert!(std::fs::OpenOptions::new().read(true).write(true).open(&h.pipe).is_err(), "a second client got in");
    assert!(ask(&mut f, &mut r, r#"{"id":2,"cmd":"windows"}"#).contains("\"windows\""));
    assert!(ask(&mut f, &mut r, r#"{"id":2,"cmd":"windows"}"#).contains("already used"), "a replayed message was accepted");
    assert!(ask(&mut f, &mut r, r#"{"id":3,"cmd":"hello","secret":"x"}"#).contains("failed"));
    assert!(ask(&mut f, &mut r, r#"{"id":4,"cmd":"routines"}"#).contains("\"routines\""));
    let reply = ask(&mut f, &mut r, r#"{"id":5,"cmd":"save_routine","task":"t","name":"..\\evil","keep_texts":false}"#);
    assert!(reply.contains("failed"), "{reply}");
    // An endless line closes the connection instead of filling the memory.
    let big = vec![b'a'; sc_core::protocol::MAX_LINE + 10];
    let _ = f.write_all(&big);
    assert_eq!(h.ended(), Some(1), "Hands must stop after an oversized message");
}

#[test]
fn a_wrong_secret_ends_it() {
    let mut h = Hands::start("b");
    let mut f = h.open();
    let _ = writeln!(f, r#"{{"id":1,"cmd":"hello","secret":"0123456789abcdef0123456789abcdef-tesT"}}"#);
    assert_eq!(h.ended(), Some(1));
}

#[test]
fn a_command_before_hello_ends_it() {
    let mut h = Hands::start("c");
    let mut f = h.open();
    let _ = writeln!(f, r#"{{"id":1,"cmd":"windows"}}"#);
    assert_eq!(h.ended(), Some(1));
}

#[test]
fn a_stranger_cannot_connect() {
    let h = Hands::start("d");
    // cmd.exe is not the program that started Hands.
    std::thread::sleep(Duration::from_millis(300));
    // It knows the secret, and is still not heard: a second hello would end Hands.
    let hello = format!(r#"{{"id":1,"cmd":"hello","secret":"{SECRET}"}}"#);
    let _ = Command::new("cmd").env("SAYS", &hello).args(["/c", &format!("echo %SAYS%> {}", h.pipe)]).output();
    // App's turn is not lost by it.
    let mut f = h.open();
    let mut r = BufReader::new(f.try_clone().unwrap());
    assert!(ask(&mut f, &mut r, &hello).contains("\"done\""));
}

#[test]
fn it_stops_when_app_disappears() {
    // The test process is App here, so closing the connection stands in for App ending.
    let mut h = Hands::start("e");
    let mut f = h.open();
    let mut r = BufReader::new(f.try_clone().unwrap());
    let hello = format!(r#"{{"id":1,"cmd":"hello","secret":"{SECRET}"}}"#);
    assert!(ask(&mut f, &mut r, &hello).contains("\"done\""));
    drop((f, r));
    assert_eq!(h.ended(), Some(0));
}

/// r42: an App that reads none of its answers still gets its Stop through.
#[test]
fn stop_arrives_while_app_reads_nothing() {
    let h = Hands::start("f");
    let mut f = h.open();
    let mut r = BufReader::new(f.try_clone().unwrap());
    assert!(ask(&mut f, &mut r, &format!(r#"{{"id":1,"cmd":"hello","secret":"{SECRET}"}}"#)).contains("\"done\""));
    let mut w = f.try_clone().unwrap();
    let (tx, sent) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        // Each line gets an answer: together far more than the pipe holds both ways.
        let many = "{}\n".repeat(100_000);
        let _ = w.write_all(many.as_bytes()).and_then(|()| writeln!(w, r#"{{"id":2,"cmd":"stop"}}"#));
        let _ = tx.send(());
    });
    assert!(sent.recv_timeout(Duration::from_secs(20)).is_ok(), "Hands stopped reading, so a Stop would wait");
    let until = Instant::now() + Duration::from_secs(20);
    let mut line = String::new();
    while !(line.contains(r#""id":2"#) && line.contains("done")) {
        assert!(Instant::now() < until, "Stop was not answered");
        line.clear();
        r.read_line(&mut line).unwrap();
    }
}

/// Review 2: the key guard starts and says it is ready before any button may stay held.
#[test]
fn the_key_guard_says_it_is_ready() {
    sc_hands::input::start_guard(std::path::Path::new(env!("CARGO_BIN_EXE_sc-hands"))).unwrap();
    assert!(sc_hands::input::start_guard(std::path::Path::new("C:\\no\\such.exe")).is_err());
}

/// "Open System Information" said while a task of three steps works in another window (r42): the new window comes to the
/// front, and the task's next steps still land in their own.
#[test]
fn open_in_the_middle_of_a_task_disturbs_neither() {
    use sc_core::pc::{Pc, Place, What};
    if common::no_turn() {
        return;
    }
    let w = common::TestWindow::open("middle", &["--form"]);
    let h = Hands::start("g");
    let mut f = h.open();
    let mut r = BufReader::new(f.try_clone().unwrap());
    let mut id = 0;
    let mut tell = |cmd: Cmd| {
        id += 1;
        let line = ask(&mut f, &mut r, &serde_json::to_string(&Ask { id, cmd }).unwrap());
        match serde_json::from_str::<Tell>(&line).unwrap() {
            Tell::Reply { ok, .. } => ok,
            t => panic!("{t:?}"),
        }
    };
    let maps = |list: Reply| -> Vec<Win> {
        let Reply::Windows(all) = list else { panic!("{list:?}") };
        all.into_iter().filter(|w| w.program.to_lowercase().ends_with("msinfo32.exe")).collect()
    };
    tell(Cmd::Hello { secret: SECRET.into() });
    tell(Cmd::Settings(HandsSettings {
        stop_key: String::new(),
        talk_key: String::new(),
        bar_key: String::new(),
        blocked_programs: vec![],
        takeover: true,
        others_input: false,
        undo_in_memory: false,
        mode: Mode::Act,
        send_screen: SendScreen::Window,
        pointer_ms: 40,
        limits: Default::default(),
        trust: sc_core::rules::Trust::Full,
        folders: vec![],
    }));
    let had = maps(tell(Cmd::Windows));
    assert!(had.is_empty(), "System Information is open already; it may be somebody's, so it is left alone");
    let task = || "middle".to_string();
    tell(Cmd::Scope { task: task(), window: Some(w.handle), reach: Reach::Listed, named: false });
    tell(Cmd::Begin { task: task(), name: "Fill in".into(), max_steps: 5 });
    let step = |n, kind, name: &str, action, expect| Cmd::Step {
        task: task(),
        n,
        read: None,
        window: w.handle,
        target: Target::Control { kind, name: name.into() },
        action: Act::Do(action),
        expect: Some(expect),
    };
    let write = |n, name: &str, text: &str| step(n, Kind::Edit, name, Action::SetText(text.into()), Expect::TextIs(text.into()));
    let done = |r: Reply| assert!(matches!(&r, Reply::Step(sc_core::result::StepResult::Seen(_))), "{r:?}");
    done(tell(write(1, "First name", "Ann")));
    // An open Start menu keeps the front from a program that starts (full run in the test room).
    sc_hands::input::keys("win", &|| true).unwrap();
    std::thread::sleep(Duration::from_secs(1));
    let open = Pc::Open { what: What::App("system information".into()), place: Place::default() };
    let said = tell(Cmd::Pc(open));
    let until = Instant::now() + Duration::from_secs(15);
    let map = loop {
        let all = tell(Cmd::Windows);
        let came = maps(all.clone());
        if let Some(m) = came.iter().find(|m| m.front) {
            break m.window;
        }
        if Instant::now() > until {
            // None was open before, so it is ours to end.
            sc_hands::pc::end_all(&came.iter().map(|m| sc_hands::reader::window_process(m.window)).collect::<Vec<_>>());
        }
        assert!(Instant::now() < until, "System Information did not come to the front: {said:?}, {all:?}");
        std::thread::sleep(Duration::from_millis(100));
    };
    let pid = sc_hands::reader::window_process(map);
    let rest = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        done(tell(write(2, "City", "Dhaka")));
        let path = w.folder.join("note.txt");
        done(tell(step(3, Kind::Document, "Body", Action::SetText("Hi".into()), Expect::TextIs("Hi".into()))));
        done(tell(step(4, Kind::Button, "Save note", Action::Press, Expect::FileIs { path, text: "Hi".into() })));
        match tell(Cmd::End { task: task(), planned: 4 }) {
            Reply::Ended { outcome, receipt } => assert_eq!(outcome, sc_core::result::Outcome::Done, "{receipt}"),
            r => panic!("{r:?}"),
        }
        assert!(maps(tell(Cmd::Windows)).iter().any(|m| m.window == map), "the opened program is still there");
    }));
    sc_hands::pc::end_all(&[pid]);
    rest.unwrap();
    assert_eq!(w.file("note.txt").as_deref(), Some("Hi"));
}

/// Puts a program in Start, in the test room.
fn in_start(name: &str, exe: &str, args: &str) -> std::path::PathBuf {
    let menu = std::path::PathBuf::from(std::env::var("APPDATA").unwrap()).join(r"Microsoft\Windows\Start Menu\Programs");
    let lnk = menu.join(format!("{name}.lnk"));
    let make = format!(
        "$s=(New-Object -ComObject WScript.Shell).CreateShortcut('{}');$s.TargetPath='{exe}';$s.Arguments='{args}';$s.Save()",
        lnk.display()
    );
    assert!(Command::new("powershell").args(["-NoProfile", "-Command", &make]).status().unwrap().success());
    lnk
}

/// App starts Hands without a console: a console program whose shortcut has its own identity (WSL) had no window then.
#[test]
fn a_console_program_opens_with_its_window() {
    use sc_core::pc::{Pc, Place, What};
    use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, IPersistFile, STGM_READWRITE};
    use windows::Win32::UI::Shell::{IShellLinkW, PropertiesSystem::IPropertyStore, ShellLink};
    use windows::Win32::UI::WindowsAndMessaging::{FindWindowExW, IsWindowVisible};
    use windows::core::{HSTRING, Interface, w};
    if common::no_turn() || !common::in_room() {
        return;
    }
    sc_hands::init();
    let lnk = in_start("Zebra Prompt", r"C:\Windows\System32\cmd.exe", "/k title Zebra Prompt");
    let id = windows::Win32::Foundation::PROPERTYKEY {
        fmtid: windows::core::GUID::from_u128(0x9f4c2855_9f79_4b39_a8d0_e1d42de1d5f3),
        pid: 5,
    };
    unsafe {
        let _ = windows::Win32::System::Com::CoInitializeEx(None, Default::default());
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).unwrap();
        let file: IPersistFile = link.cast().unwrap();
        file.Load(&HSTRING::from(lnk.as_path()), STGM_READWRITE).unwrap();
        let store: IPropertyStore = link.cast().unwrap();
        store.SetValue(&id, &windows::Win32::System::Com::StructuredStorage::PROPVARIANT::from("sc.test.Prompt")).unwrap();
        store.Commit().unwrap();
        file.Save(&HSTRING::from(lnk.as_path()), true).unwrap();
    }
    let h = Hands::start("p");
    let mut f = h.open();
    let mut r = BufReader::new(f.try_clone().unwrap());
    ask(&mut f, &mut r, &serde_json::to_string(&Ask { id: 1, cmd: Cmd::Hello { secret: SECRET.into() } }).unwrap());
    let order = Pc::Open { what: What::App("zebra prompt".into()), place: Place::default() };
    let said = ask(&mut f, &mut r, &serde_json::to_string(&Ask { id: 2, cmd: Cmd::Pc(order) }).unwrap());
    let until = Instant::now() + Duration::from_secs(10);
    let (mut window, mut seen) = (None, vec![]);
    while window.is_none() && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(20));
        seen.clear();
        let mut last = None;
        while let Ok(w) = unsafe { FindWindowExW(None, last, w!("ConsoleWindowClass"), None) } {
            last = Some(w);
            if unsafe { IsWindowVisible(w) }.as_bool() {
                seen.push(sc_hands::reader::window_title(w.0 as u64));
                window = window.or(seen.last().is_some_and(|t| t.contains("Zebra Prompt")).then_some(w.0 as u64));
            }
        }
    }
    let _ = std::fs::remove_file(lnk);
    let window = window.unwrap_or_else(|| panic!("no window; {said}; {seen:?}"));
    sc_hands::pc::end_all(&[sc_hands::reader::window_process(window)]);
}

/// Owner's point 1: the first "open ..." after the start shows its window within 300 ms. Five fresh starts of Hands
/// each way: the order sent at once, and after 3 s; then the same order a second time. Only in the test room, as the
/// program needs an entry in Start.
#[test]
fn the_first_open_after_the_start_is_quick() {
    use sc_core::pc::{Pc, Place, What};
    use windows::Win32::UI::WindowsAndMessaging::{FindWindowW, IsWindowVisible};
    if common::no_turn() || !common::in_room() {
        return;
    }
    let folder = std::env::temp_dir().join("sc-first-open");
    std::fs::create_dir_all(&folder).unwrap();
    let args = format!("\"Zebra Notes\" \"{}\" --front", folder.display());
    let lnk = in_start("Zebra Notes", env!("CARGO_BIN_EXE_testwin"), &args);
    let window = || {
        let h = unsafe { FindWindowW(None, windows::core::w!("Zebra Notes")) }.ok()?;
        unsafe { IsWindowVisible(h) }.as_bool().then_some(h.0 as u64)
    };
    let shown = |t: Instant| loop {
        if let Some(w) = window() {
            return (t.elapsed().as_millis(), sc_hands::reader::window_process(w));
        }
        assert!(t.elapsed() < Duration::from_secs(20), "no window");
        std::thread::sleep(Duration::from_millis(5));
    };
    let end = |pid| {
        sc_hands::pc::end_all(&[pid]);
        while window().is_some() {
            std::thread::sleep(Duration::from_millis(20));
        }
    };
    // Windows reads a program it never started for 0.9 s here, whoever starts it: not our time, so it ran once before.
    let ran =
        Command::new(env!("CARGO_BIN_EXE_testwin")).args(["Zebra Notes".as_ref(), folder.as_os_str()]).spawn().unwrap().id();
    shown(Instant::now());
    end(ran);
    let mut firsts = vec![];
    for round in 0..5 {
        for wait in [0, 3] {
            let h = Hands::start("o");
            let mut f = h.open();
            let mut r = BufReader::new(f.try_clone().unwrap());
            ask(&mut f, &mut r, &serde_json::to_string(&Ask { id: 1, cmd: Cmd::Hello { secret: SECRET.into() } }).unwrap());
            std::thread::sleep(Duration::from_secs(wait));
            let mut times = vec![];
            for id in 2..4 {
                let order = Pc::Open { what: What::App("zebra notes".into()), place: Place::default() };
                let t = Instant::now();
                let said = ask(&mut f, &mut r, &serde_json::to_string(&Ask { id, cmd: Cmd::Pc(order) }).unwrap());
                let answer = t.elapsed().as_millis();
                let (window, pid) = shown(t);
                assert!(said.contains("Opening Zebra Notes"), "{said}");
                times.push((answer, window));
                end(pid);
            }
            // Straight to stderr: a passing test shows its numbers too.
            let _ = writeln!(
                std::io::stderr(),
                "  round {round}, {wait} s after the start: answer and window, first {:?} ms, second {:?} ms",
                times[0],
                times[1]
            );
            firsts.push(times[0].1);
        }
    }
    let _ = std::fs::remove_file(lnk);
    assert!(firsts.iter().all(|&t| t < 300), "{firsts:?}");
}
