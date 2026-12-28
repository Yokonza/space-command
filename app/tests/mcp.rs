//! A small MCP client against `space-command --mcp`, on our own test window only.
//! It moves the real screen, so it skips unless run in a screen turn: `cargo build -p sc-hands` first, then
//! `python -I checks/agents.py --turn cargo test -p sc-app --test mcp -- --nocapture`.

use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::Receiver;
use std::time::Duration;

struct Client {
    child: Child,
    input: ChildStdin,
    lines: Receiver<String>,
    id: u64,
}

impl Client {
    /// Talks to `child`; its replies are read on their own thread, so each can be waited for with a limit.
    fn new(mut child: Child) -> Self {
        let (input, output) = (child.stdin.take().unwrap(), BufReader::new(child.stdout.take().unwrap()));
        let (tx, lines) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            for line in output.lines().map_while(Result::ok) {
                let _ = tx.send(line);
            }
        });
        Self { child, input, lines, id: 0 }
    }
    fn send(&mut self, method: &str, params: Value) -> Value {
        self.id += 1;
        let msg = json!({"jsonrpc": "2.0", "id": self.id, "method": method, "params": params});
        writeln!(self.input, "{msg}").unwrap();
        // A reply that never comes fails the test and kills the server, never holds the screen turn (review 12, #10).
        let Ok(line) = self.lines.recv_timeout(Duration::from_secs(30)) else {
            let _ = self.child.kill();
            let _ = self.child.wait();
            panic!("no reply to {method} within 30 s");
        };
        let v: Value = serde_json::from_str(&line).unwrap_or_else(|_| panic!("not JSON on stdout: {line}"));
        assert_eq!(v["id"], self.id);
        v
    }
    fn tool(&mut self, name: &str, args: Value) -> (String, bool) {
        let r = self.send("tools/call", json!({"name": name, "arguments": args}));
        (r["result"]["content"][0]["text"].as_str().unwrap_or("").to_string(), r["result"]["isError"] == true)
    }
}

/// Same rule as hands' `no_turn`: tests that open windows or press real keys run only in a screen turn.
fn no_turn() -> bool {
    let skip = std::env::var("SC_SCREEN_TURN").as_deref() != Ok("1");
    if skip {
        eprintln!("skipped: screen test, run it with python -I checks/agents.py --turn cargo test ...");
    }
    skip
}

/// The person's programs, for the app's "never touch" list (checks/theirs.py, through agents.py --turn). Without the
/// list the test stops before anything starts.
fn theirs() -> Value {
    let list = std::env::var("SC_THEIRS").expect("no SC_THEIRS: the person has Edge open, or no agents.py --turn");
    serde_json::from_str(&list).unwrap()
}

/// The first line of a starting program, or a panic after `limit`: a start that hangs fails the test, never
/// holds it (review 11, #17).
fn first_line(out: impl std::io::Read + Send + 'static, limit: std::time::Duration) -> String {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut line = String::new();
        let _ = BufReader::new(out).read_line(&mut line);
        let _ = tx.send(line);
    });
    rx.recv_timeout(limit).unwrap_or_else(|_| panic!("no first line within {limit:?}"))
}

/// Review 12, #10: a server that starts but never answers initialize fails the test in time and is killed.
#[test]
fn a_server_that_never_answers_is_killed_in_time() {
    // A fake server: reads a line, never writes one.
    let child = Command::new("powershell")
        .args(["-NoProfile", "-Command", "$null = [Console]::In.ReadLine(); Start-Sleep 3600"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut c = Client::new(child);
    let start = std::time::Instant::now();
    let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| c.send("initialize", json!({}))));
    assert!(r.is_err() && start.elapsed() < std::time::Duration::from_secs(60), "the client waited for ever");
    assert!(c.child.try_wait().unwrap().is_some(), "the server was left running");
}

#[test]
fn a_start_that_never_answers_fails_in_time() {
    struct Never;
    impl std::io::Read for Never {
        fn read(&mut self, _: &mut [u8]) -> std::io::Result<usize> {
            std::thread::sleep(std::time::Duration::from_secs(3600));
            Ok(0)
        }
    }
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let r = std::panic::catch_unwind(|| first_line(Never, std::time::Duration::from_millis(200)));
        let _ = tx.send(r.is_err());
    });
    assert_eq!(rx.recv_timeout(std::time::Duration::from_secs(5)), Ok(true), "the watchdog did not fire");
}

/// Our test window and server close even when an assert fails.
struct Kill(Child);

impl Drop for Kill {
    fn drop(&mut self) {
        let _ = self.0.kill();
    }
}

#[test]
fn another_agent_reads_and_acts_only_through_our_rules() {
    if no_turn() {
        return;
    }
    let exe = Path::new(env!("CARGO_BIN_EXE_space-command"));
    let dir = std::env::temp_dir().join(format!("sc-mcp-{}", std::process::id()));
    std::fs::create_dir_all(dir.join("app")).unwrap();
    std::fs::write(
        dir.join("app/settings.json"),
        json!({"first_run": false, "settings": {"control": {"mode": "act", "trust": "serious", "takeover": false, "blocked": theirs(), "max_steps": 25}}})
            .to_string(),
    )
    .unwrap();
    let mut win = Command::new(exe.with_file_name("testwin.exe"))
        .args(["SC MCP", dir.to_str().unwrap(), "--form", "--front"])
        .stdout(Stdio::piped())
        .spawn()
        .expect("testwin.exe: build sc-hands first");
    let out = win.stdout.take().unwrap();
    let _win = Kill(win);
    first_line(out, std::time::Duration::from_secs(30));

    let child = Command::new(exe)
        .arg("--mcp")
        .env("SC_APP_DATA", dir.join("app"))
        .env("SC_HANDS_DATA", dir.join("hands"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut c = Client::new(child);

    let init = c.send("initialize", json!({"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "test"}}));
    assert_eq!(init["result"]["serverInfo"]["name"], "space-command");
    let tools = c.send("tools/list", json!({}));
    let names: Vec<&str> = tools["result"]["tools"].as_array().unwrap().iter().filter_map(|t| t["name"].as_str()).collect();
    assert_eq!(names, ["read_window", "do_step", "ask", "stop"]);

    assert!(c.tool("do_step", json!({"target": {"number": 1}, "action": {"do": "Press"}})).1, "no step before a reading");
    // Never act on someone else's window: other programs share this screen, so wait for ours.
    let mut screen = String::new();
    for _ in 0..60 {
        screen = c.tool("read_window", json!({})).0;
        if screen.contains("SC MCP") {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(500));
    }
    // Never print the screen: on failure it is someone else's window.
    assert!(screen.contains("SC MCP"), "our test window is not in front");

    let step = json!({"target": {"control": {"kind": "Edit", "name": "First name"}}, "action": {"do": {"SetText": "Maya"}}, "expect": {"TextIs": "Maya"}});
    let (said, err) = c.tool("do_step", step);
    assert!(!err && said.contains("Done"), "{said}");
    assert!(c.tool("read_window", json!({})).0.contains("Maya"), "the window itself shows the text");

    let (said, err) = c.tool("do_step", json!({"target": {"number": 999}, "action": {"do": "Press"}}));
    assert!(!said.contains("Done") && err, "a missing number does nothing, and says so as an error: {said} {err}");

    assert_eq!(c.tool("stop", json!({})), ("Stopped.".to_string(), false));
    drop(c.input);
    let _ = c.child.wait();
    let _ = std::fs::remove_dir_all(&dir);
}

/// Review 4, points 6, 8, 9 and 15, live: a private routine replays with the text the person gives,
/// each `ask` returns its own reply, and two windows with the same title are never guessed between.
#[test]
fn a_private_routine_takes_new_text_and_never_guesses_the_window() {
    if no_turn() {
        return;
    }
    let exe = Path::new(env!("CARGO_BIN_EXE_space-command"));
    let dir = std::env::temp_dir().join(format!("sc-mcp-routine-{}", std::process::id()));
    std::fs::create_dir_all(dir.join("app")).unwrap();
    std::fs::write(
        dir.join("app/settings.json"),
        json!({"first_run": false, "settings": {"control": {"mode": "act", "trust": "serious", "takeover": false, "blocked": theirs(), "max_steps": 25}}})
            .to_string(),
    )
    .unwrap();
    let open = || {
        let mut w = Command::new(exe.with_file_name("testwin.exe"))
            .args(["SC Routine", dir.to_str().unwrap(), "--form", "--front"])
            .stdout(Stdio::piped())
            .spawn()
            .expect("testwin.exe: build sc-hands first");
        let out = w.stdout.take().unwrap();
        let w = Kill(w);
        first_line(out, std::time::Duration::from_secs(30));
        w
    };
    let _win = open();
    let child = Command::new(exe)
        .arg("--mcp")
        .env("SC_APP_DATA", dir.join("app"))
        .env("SC_HANDS_DATA", dir.join("hands"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut c = Client::new(child);
    c.send("initialize", json!({"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "test"}}));
    let mut screen = String::new();
    for _ in 0..60 {
        screen = c.tool("read_window", json!({})).0;
        if screen.contains("SC Routine") {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(500));
    }
    // Never print the screen: on failure it is someone else's window.
    assert!(screen.contains("SC Routine"), "our test window is not in front");
    let step = json!({"target": {"control": {"kind": "Edit", "name": "First name"}}, "action": {"do": {"SetText": "Maya"}}, "expect": {"TextIs": "Maya"}});
    let (said, err) = c.tool("do_step", step);
    assert!(!err && said.contains("Done"), "{said}");

    // As if a request had done that step in a private window: the routine keeps no text.
    let task = std::fs::read_dir(dir.join("hands/journal"))
        .unwrap()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().to_string())
        .find_map(|n| n.find("mcp").map(|i| n[i..].chars().take_while(|c| c.is_ascii_alphanumeric()).collect::<String>()))
        .expect("the step's journal");
    let done = json!({"id": "h1", "text": "Fill the first name", "when": "2026-12-17T00:00:00Z", "outcome": "Verified", "ms": 1,
        "usd": 0.0, "hands_task": task, "private": true, "window": ["testwin.exe", "SC Routine"]});
    std::fs::write(dir.join("app/history.jsonl"), format!("{done}\n")).unwrap();
    let (said, err) = c.tool("ask", json!({"text": "save that as a routine called Fill Name"}));
    assert!(!err && said.starts_with("Saved as Fill Name"), "{said}");

    let (said, err) = c.tool("ask", json!({"text": "run Fill Name"}));
    assert!(said.contains("run Fill Name with your text"), "{said} {err}");
    let (said, err) = c.tool("ask", json!({"text": "run Fill Name with Sam"}));
    assert!(!err && said == "Fill Name finished.", "{said}");
    assert!(c.tool("read_window", json!({})).0.contains("Sam"), "the window shows the new text");

    let _second = open();
    let (said, err) = c.tool("ask", json!({"text": "run Fill Name with Ana"}));
    assert!(said.contains("2 windows look like"), "{said} {err}");
    drop(c.input);
    let _ = c.child.wait();
    let _ = std::fs::remove_dir_all(&dir);
}

// r36c point 5: break it on purpose in the built app, with our own test windows only.

fn settings(dir: &Path) {
    std::fs::create_dir_all(dir.join("app")).unwrap();
    let s = json!({"first_run": false, "settings": {"control": {"mode": "act", "trust": "serious", "takeover": false, "blocked": theirs(), "max_steps": 25}}});
    std::fs::write(dir.join("app/settings.json"), s.to_string()).unwrap();
}
fn window(dir: &Path, title: &str) -> Kill {
    let exe = Path::new(env!("CARGO_BIN_EXE_space-command"));
    let mut w = Command::new(exe.with_file_name("testwin.exe"))
        .args([title, dir.to_str().unwrap(), "--form", "--front"])
        .stdout(Stdio::piped())
        .spawn()
        .expect("testwin.exe: build sc-hands first");
    let out = w.stdout.take().unwrap();
    let w = Kill(w);
    first_line(out, Duration::from_secs(30));
    w
}
fn server(dir: &Path) -> Client {
    let child = Command::new(env!("CARGO_BIN_EXE_space-command"))
        .arg("--mcp")
        .env("SC_APP_DATA", dir.join("app"))
        .env("SC_HANDS_DATA", dir.join("hands"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut c = Client::new(child);
    c.send("initialize", json!({"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "test"}}));
    c
}
/// Waits until our own window is the one read. Never prints the screen: it may be someone else's window.
fn ours(c: &mut Client, title: &str) {
    let seen = (0..60).any(|_| {
        let s = c.tool("read_window", json!({})).0;
        s.contains(title) || {
            std::thread::sleep(Duration::from_millis(500));
            false
        }
    });
    assert!(seen, "our test window is not in front");
}
fn fill(c: &mut Client, text: &str) -> (String, bool) {
    let step = json!({"target": {"control": {"kind": "Edit", "name": "First name"}}, "action": {"do": {"SetText": text}}, "expect": {"TextIs": text}});
    c.tool("do_step", step)
}
/// One plain sentence: one line, no Rust error text.
fn plain(said: &str) -> bool {
    !said.is_empty() && !said.contains('\n') && !["panicked", "Os {", "Error {", "unwrap"].iter().any(|w| said.contains(w))
}
/// Our own processes only: the children of `parent` with this exe name, by their exact numbers.
fn children(parent: u32, name: &str) -> Vec<u32> {
    let q = format!("Get-CimInstance Win32_Process -Filter \"ParentProcessId={parent} AND Name='{name}'\" | % ProcessId");
    let out = Command::new("powershell").args(["-NoProfile", "-Command", &q]).output().unwrap();
    String::from_utf8_lossy(&out.stdout).lines().filter_map(|l| l.trim().parse().ok()).collect()
}

/// Hands ends in the middle of the work: the next step says so in one sentence, and Hands is back for the one after.
#[test]
fn hands_that_ends_mid_task_is_told_and_comes_back() {
    if no_turn() {
        return;
    }
    let dir = std::env::temp_dir().join(format!("sc-mcp-hands-{}", std::process::id()));
    settings(&dir);
    let _win = window(&dir, "SC Break");
    let mut c = server(&dir);
    ours(&mut c, "SC Break");
    let hands = children(c.child.id(), "sc-hands.exe");
    assert_eq!(hands.len(), 1, "one Hands of our own");
    Command::new("taskkill").args(["/F", "/PID", &hands[0].to_string()]).output().unwrap();
    let (said, err) = fill(&mut c, "Maya");
    assert!(err && plain(&said), "one plain sentence: {said}");
    let back = (0..40).find_map(|_| {
        let r = fill(&mut c, "Maya");
        std::thread::sleep(Duration::from_millis(1000));
        (!r.1 && r.0.contains("Done")).then_some(r)
    });
    assert!(back.is_some(), "Hands came back and the next request works");
    assert!(c.tool("read_window", json!({})).0.contains("Maya"));
    drop(c.input);
    let _ = c.child.wait();
    let _ = std::fs::remove_dir_all(&dir);
}

/// The person closes the program while we type into it: one plain sentence, nothing typed elsewhere, and the next
/// step in another window works.
#[test]
fn a_program_closed_while_typing_is_said_plainly() {
    if no_turn() {
        return;
    }
    let dir = std::env::temp_dir().join(format!("sc-mcp-closed-{}", std::process::id()));
    settings(&dir);
    let win = window(&dir, "SC Closing");
    let mut c = server(&dir);
    ours(&mut c, "SC Closing");
    // Closed a few milliseconds after the step starts, as a person might.
    let closer = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(5));
        drop(win);
    });
    let (said, err) = fill(&mut c, &"Maya Rahman ".repeat(16));
    closer.join().unwrap();
    assert!(plain(&said), "{said}");
    assert!(err || said.contains("Done"), "a step that did not finish is never success: {said}");
    let (said, err) = fill(&mut c, "Maya");
    assert!(err && plain(&said), "the window is gone, said so: {said}");
    let _again = window(&dir, "SC Again");
    ours(&mut c, "SC Again");
    let (said, err) = fill(&mut c, "Sam");
    assert!(!err && said.contains("Done"), "the next request works: {said}");
    drop(c.input);
    let _ = c.child.wait();
    let _ = std::fs::remove_dir_all(&dir);
}

/// A second copy started: it gives way to the first, which keeps running; `--run` beside it says why in one line.
#[test]
fn a_second_copy_gives_way_to_the_first() {
    if no_turn() {
        return;
    }
    let any = Command::new("powershell")
        .args(["-NoProfile", "-Command", "@(Get-Process space-command -ErrorAction SilentlyContinue).Count"])
        .output()
        .unwrap();
    if String::from_utf8_lossy(&any.stdout).trim() != "0" {
        eprintln!("skipped: another Space Command runs on this PC, and a second copy would go to it");
        return;
    }
    let dir = std::env::temp_dir().join(format!("sc-copies-{}", std::process::id()));
    settings(&dir);
    let exe = env!("CARGO_BIN_EXE_space-command");
    let start = || {
        Command::new(exe)
            .arg("--tray")
            .env("SC_APP_DATA", dir.join("app"))
            .env("SC_HANDS_DATA", dir.join("hands"))
            .spawn()
            .unwrap()
    };
    let mut first = Kill(start());
    std::thread::sleep(Duration::from_secs(8));
    assert!(first.0.try_wait().unwrap().is_none(), "the first copy runs");
    let mut second = start();
    let gone = (0..30).any(|_| {
        std::thread::sleep(Duration::from_millis(500));
        second.try_wait().unwrap().is_some()
    });
    if !gone {
        let _ = second.kill();
    }
    assert!(gone, "the second copy gave way within 15 s");
    let run = Command::new(exe).args(["--run", "what can I say"]).env("SC_APP_DATA", dir.join("app")).output().unwrap();
    let said = String::from_utf8_lossy(&run.stderr).trim().to_string();
    assert!(!run.status.success() && said == "Space Command is already running. Quit it first.", "{said}");
    assert!(first.0.try_wait().unwrap().is_none(), "the first copy still runs");
    sc_hands::pc::end_all(&[first.0.id()]);
    let _ = first.0.wait();
    let _ = std::fs::remove_dir_all(&dir);
}
