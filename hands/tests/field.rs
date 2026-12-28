//! r36o: dictated words, the marked text and what takes them back, in our own test window and in our own Edge.
//! py -3.14 -I checks/agents.py --turn cargo test -p sc-hands --test field -- --ignored --nocapture --test-threads 1
mod common;
use common::*;
use sc_core::pc::{FieldOrder, Pc, PcDone};
use sc_core::protocol::{Cmd, HandsSettings, Mode, Reply, SendScreen};
use sc_hands::server::Hands;
use std::io::Write;
use std::path::Path;
use std::process::{Child, Command};
use std::sync::mpsc::channel;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{HWND, LPARAM, RECT, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::BOOL;

const BODY: i32 = 101;
const CITY: i32 = 231;

fn hands(folder: &Path, see: SendScreen) -> Hands {
    unsafe { std::env::set_var("SC_HANDS_DATA", folder.join("data")) };
    let (tell, events) = channel();
    std::mem::forget(events);
    let mut h = Hands::new(std::sync::Arc::default(), tell);
    let set = HandsSettings {
        trust: Default::default(),
        folders: vec![],
        stop_key: String::new(),
        talk_key: String::new(),
        bar_key: String::new(),
        blocked_programs: vec![],
        takeover: false,
        others_input: false,
        undo_in_memory: false,
        mode: Mode::Act,
        send_screen: see,
        pointer_ms: 40,
        limits: Default::default(),
    };
    h.handle(Cmd::Settings(set)).unwrap();
    h
}

fn order(h: &mut Hands, o: FieldOrder) -> PcDone {
    let t = Instant::now();
    let name = format!("{o:?}");
    let Reply::Pc(d) = h.handle(Cmd::Pc(Pc::Field(o))).unwrap() else { panic!("no PC answer") };
    println!("{name}: {:.0} ms, {d:?}", t.elapsed().as_secs_f64() * 1000.0);
    d
}
fn write(h: &mut Hands, text: &str) -> PcDone {
    order(h, FieldOrder::Write { text: text.into() })
}
fn wrote(h: &mut Hands, text: &str) {
    let d = write(h, text);
    assert!(d.done, "{text}: {d:?}");
}

fn text(w: u64, id: i32) -> String {
    let mut buf = vec![0u16; 20_000];
    let n =
        unsafe { SendDlgItemMessageW(HWND(w as *mut _), id, WM_GETTEXT, WPARAM(buf.len()), LPARAM(buf.as_mut_ptr() as isize)) };
    String::from_utf16_lossy(&buf[..n.0 as usize]).replace("\r\n", "\n")
}
fn mark(w: u64, id: i32, from: usize, to: isize) {
    const EM_SETSEL: u32 = 0xB1;
    unsafe { SendDlgItemMessageW(HWND(w as *mut _), id, EM_SETSEL, WPARAM(from), LPARAM(to)) };
}
fn front(w: u64) {
    common::to_front(w);
    std::thread::sleep(Duration::from_millis(300));
}
fn click(w: u64, id: i32) {
    let mut r = RECT::default();
    unsafe { GetWindowRect(GetDlgItem(Some(HWND(w as *mut _)), id).unwrap(), &mut r) }.unwrap();
    let at = [(r.left + r.right) / 2, (r.top + r.bottom) / 2];
    sc_hands::input::click(at, sc_core::protocol::Button::Left, 1, &|| true).unwrap();
    std::thread::sleep(Duration::from_millis(200));
}
fn undo(h: &mut Hands) -> String {
    match h.handle(Cmd::Instant { text: "undo that".into(), window: None }) {
        Ok(Reply::Instant(Some(s))) => s,
        other => panic!("{other:?}"),
    }
}

/// Sentence after sentence, breaks, "scratch that", "undo that"; one-line fields; what was marked is replaced.
#[test]
#[ignore]
fn dictated_pieces_go_on_from_what_is_there() {
    if no_turn() {
        return;
    }
    let w = TestWindow::open("field", &["--top", "--front", "--form"]);
    front(w.handle);
    w.reset();
    let mut h = hands(&w.folder, SendScreen::Window);
    click(w.handle, BODY);
    assert!(order(&mut h, FieldOrder::Start).done);
    wrote(&mut h, "dear Sam,\nThank you for the book.");
    wrote(&mut h, "I read it in one evening.");
    wrote(&mut h, "And it was good");
    assert_eq!(text(w.handle, BODY), "Dear Sam,\nThank you for the book. I read it in one evening. And it was good");
    // The hearing model's full stop gives way to the mark said after a pause.
    wrote(&mut h, "Do you have more.");
    wrote(&mut h, "?");
    assert!(text(w.handle, BODY).ends_with("And it was good do you have more?"), "{}", text(w.handle, BODY));
    assert!(order(&mut h, FieldOrder::Back).done);
    assert!(order(&mut h, FieldOrder::Back).done);
    assert!(text(w.handle, BODY).ends_with("And it was good"), "{}", text(w.handle, BODY));
    let said = undo(&mut h);
    assert_eq!(said, "Took it back: I had typed what you said");
    assert!(text(w.handle, BODY).ends_with("in one evening."));
    // The person typed after it: their words stay.
    w.set_body("my own words");
    let d = order(&mut h, FieldOrder::Back);
    assert!(!d.done && d.said.contains("changed"), "{d:?}");
    assert_eq!(text(w.handle, BODY), "my own words");
    // A marked word is replaced, and comes back.
    mark(w.handle, BODY, 3, 6);
    wrote(&mut h, "Few");
    assert_eq!(text(w.handle, BODY), "my Few words");
    undo(&mut h);
    assert_eq!(text(w.handle, BODY), "my own words");
    // Marked already, as after a try that gave up too early.
    mark(w.handle, BODY, 3, 6);
    wrote(&mut h, "Few");
    mark(w.handle, BODY, 3, 6);
    undo(&mut h);
    assert_eq!(text(w.handle, BODY), "my own words");
    // One line: a break is a space, and nothing is submitted.
    click(w.handle, CITY);
    wrote(&mut h, "Dhaka\nBangladesh");
    assert_eq!(text(w.handle, CITY), "Dhaka Bangladesh");
    // The journal keeps no words. It is locked while it is open.
    drop(h);
    for f in std::fs::read_dir(w.folder.join("data/journal")).unwrap().flatten() {
        let j = std::fs::read_to_string(f.path()).unwrap();
        assert!(!j.contains("Dhaka") && !j.contains("evening"), "{j}");
    }
    let kept = std::fs::read_to_string(w.folder.join("data/undo.json")).unwrap();
    assert!(!kept.contains("Dhaka") && !kept.contains("own"), "{kept}");
}

fn long() -> String {
    (0..700).map(|i| format!("word{i} ")).collect::<String>().trim_end().into()
}

/// Another window comes in front between two pieces and in the middle of one: it gets nothing, nothing is lost, and it
/// goes on in the first one.
#[test]
#[ignore]
fn a_window_that_comes_in_front_gets_nothing() {
    if no_turn() {
        return;
    }
    let w = TestWindow::open("field-first", &["--top", "--front"]);
    front(w.handle);
    w.reset();
    let mut h = hands(&w.folder, SendScreen::Window);
    click(w.handle, BODY);
    assert!(order(&mut h, FieldOrder::Start).done);
    wrote(&mut h, "One.");
    let other = TestWindow::open("field-other", &["--top", "--front"]);
    front(other.handle);
    click(other.handle, BODY);
    let d = write(&mut h, "Two.");
    assert!(!d.done && d.near == ["Two."] && d.said.starts_with("Waiting"), "{d:?}");
    assert_eq!(text(other.handle, BODY), "");
    front(w.handle);
    wrote(&mut h, "Two.");
    assert_eq!(text(w.handle, BODY), "One. Two.");
    // In the middle of a long piece: a Windows box has all of it by then, or none.
    let long = long();
    for wait in [0, 5, 15, 40, 90] {
        w.set_body("");
        front(w.handle);
        let to = other.handle;
        let t = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(wait));
            sc_hands::act::front_for_tests(to)
        });
        let d = write(&mut h, &long);
        t.join().unwrap();
        std::thread::sleep(Duration::from_millis(200));
        let rest = d.near.first().cloned().unwrap_or_default();
        println!("after {wait} ms: {} of {} characters left", rest.len(), long.len());
        assert_eq!(text(other.handle, BODY), "", "the other window got words");
        if !rest.is_empty() {
            front(w.handle);
            wrote(&mut h, &rest);
        }
        assert_eq!(text(w.handle, BODY).to_lowercase(), long, "words were lost or doubled");
    }
    // Its window closes: the one that is then in front gets nothing until the person goes there.
    drop(w);
    std::thread::sleep(Duration::from_millis(300));
    let d = write(&mut h, "Three.");
    assert!(!d.done && d.near == ["Three."], "{d:?}");
    assert_eq!(text(other.handle, BODY), "");
}

/// The marked text is given and replaced with its line ends, and "undo that" brings it back; the clipboard with a
/// picture on it is never touched for good (input/clipboard.rs has the formats).
#[test]
#[ignore]
fn the_marked_text_is_replaced_and_comes_back() {
    if no_turn() {
        return;
    }
    let w = TestWindow::open("marked", &["--top", "--front", "--form"]);
    front(w.handle);
    let mut h = hands(&w.folder, SendScreen::Window);
    click(w.handle, BODY);
    w.set_body("Milk\r\nBread\r\nEggs and more");
    mark(w.handle, BODY, 0, 11);
    let d = order(&mut h, FieldOrder::Marked);
    assert!(d.done && d.said == "Milk\nBread" && d.near.is_empty(), "{d:?}");
    let new = "- Milk\n- Bread\n- Butter";
    assert!(order(&mut h, FieldOrder::Replace { text: new.into() }).done);
    assert_eq!(text(w.handle, BODY), "- Milk\n- Bread\n- Butter\nEggs and more");
    assert_eq!(undo(&mut h), "Took it back: I had changed the marked text");
    assert_eq!(text(w.handle, BODY), "Milk\nBread\nEggs and more");
    // Nothing marked: all of the box.
    mark(w.handle, BODY, 4, 4);
    let d = order(&mut h, FieldOrder::Marked);
    assert!(d.done && d.near == ["all"] && d.said == "Milk\nBread\nEggs and more", "{d:?}");
    assert!(order(&mut h, FieldOrder::Replace { text: "Short".into() }).done);
    assert_eq!(text(w.handle, BODY), "Short");
    undo(&mut h);
    assert_eq!(text(w.handle, BODY), "Milk\nBread\nEggs and more");
    // It changed while the AI thought: nothing is written.
    mark(w.handle, BODY, 0, 4);
    assert!(order(&mut h, FieldOrder::Marked).done);
    mark(w.handle, BODY, 5, 8);
    let d = order(&mut h, FieldOrder::Replace { text: "x".into() });
    assert!(!d.done && text(w.handle, BODY) == "Milk\nBread\nEggs and more", "{d:?}");
    // An empty box says one plain sentence; Nothing is read when the person set that.
    click(w.handle, CITY);
    let d = order(&mut h, FieldOrder::Marked);
    assert!(!d.done && d.said.starts_with("Nothing is marked"), "{d:?}");
    let mut blind = hands(&w.folder, SendScreen::Never);
    click(w.handle, BODY);
    let d = order(&mut blind, FieldOrder::Marked);
    assert!(!d.done && d.said.contains("Nothing"), "{d:?}");
    // Dictation still works there: it reads nothing, and goes on from its own words.
    w.set_body("");
    assert!(order(&mut blind, FieldOrder::Start).done);
    wrote(&mut blind, "one.");
    wrote(&mut blind, "Two.");
    assert_eq!(text(w.handle, BODY), "one. Two.");
    assert!(order(&mut blind, FieldOrder::Back).done);
    assert_eq!(text(w.handle, BODY), "one.");
}

/// Ends our own Edge by its checked children (tests/edge.rs).
struct Closed(Child);
impl Drop for Closed {
    fn drop(&mut self) {
        sc_hands::pc::end_all(&[self.0.id()]);
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
/// checks/pages/dictate.html in an Edge of our own, with the cursor in the box `name`.
fn dictate_page(folder: &Path, name: &str) -> (Closed, u64) {
    let pages = Path::new(env!("CARGO_MANIFEST_DIR")).join("../checks/pages/dictate.html").canonicalize().unwrap();
    let page = pages.display().to_string().trim_start_matches(r"\\?\").replace('\\', "/");
    let edge = Closed(
        Command::new(r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe")
            .arg(format!("--app=file:///{page}#{name}"))
            .arg(format!("--user-data-dir={}", folder.join(name.replace(':', "-")).display()))
            .args(["--edge-skip-compat-layer-relaunch", "--no-first-run", "--no-default-browser-check", "--disable-sync"])
            .args(["--window-size=900,700", "--window-position=120,40"])
            .spawn()
            .unwrap(),
    );
    // The first Edge of a new PC takes long to start (test room, as in edge.rs).
    let end = Instant::now() + Duration::from_secs(90);
    let w = loop {
        if let Some(w) = window_of(edge.0.id()) {
            break w;
        }
        assert!(Instant::now() < end, "Edge did not open");
        std::thread::sleep(Duration::from_millis(50));
    };
    std::thread::sleep(Duration::from_millis(1500));
    sc_hands::act::front_for_tests(w);
    std::thread::sleep(Duration::from_millis(500));
    (edge, w)
}

/// A page that takes our letters in slowly: "done" comes when all of them are there, so the next order has the whole text.
#[test]
#[ignore]
fn a_slow_page_is_done_when_it_shows_all_of_it() {
    if no_turn() {
        return;
    }
    sc_hands::init();
    let folder = std::env::temp_dir().join(format!("sc-slow-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let _other = TestWindow::open("slow-web", &["--top", "--front"]);
    let (_edge, _) = dictate_page(&folder, "slow");
    let mut h = hands(&folder, SendScreen::Window);
    let end = Instant::now() + Duration::from_secs(90);
    while !order(&mut h, FieldOrder::Start).done {
        assert!(Instant::now() < end, "no text box");
        std::thread::sleep(Duration::from_millis(500));
    }
    let empty = order(&mut h, FieldOrder::Marked);
    println!("empty: {empty:?}");
    // As long as a few sentences said in one breath: over two seconds of work for the page.
    let piece = (0..60).map(|i| format!("word{i} ")).collect::<String>().trim_end().to_string();
    let t = Instant::now();
    let mut d = write(&mut h, &piece);
    // As the app does: what is not there yet is asked for again.
    while let Some(rest) = d.near.first().cloned().filter(|_| !d.done && t.elapsed() < Duration::from_secs(60)) {
        println!("after {:?}: {}", t.elapsed(), d.said);
        d = write(&mut h, &rest);
    }
    println!("done after {:?}", t.elapsed());
    assert!(d.done && d.said.is_empty(), "{d:?}");
    // Read at once, by another Hands that knows of nothing it could wait for.
    let mut other = hands(&folder, SendScreen::Window);
    assert_eq!(order(&mut other, FieldOrder::Marked).said.trim_end().to_lowercase(), piece);
    assert!(!empty.done, "the label of an empty box is not its text: {empty:?}");
    let _ = std::fs::remove_dir_all(&folder);
}

/// Text written over a bold word is plain: the person hears it, and "undo that" brings back the words.
#[test]
#[ignore]
fn lost_formatting_is_said() {
    if no_turn() {
        return;
    }
    sc_hands::init();
    let folder = std::env::temp_dir().join(format!("sc-bold-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let _other = TestWindow::open("bold-web", &["--top", "--front"]);
    let (_edge, _) = dictate_page(&folder, "bold:all");
    let mut h = hands(&folder, SendScreen::Window);
    assert_eq!(order(&mut h, FieldOrder::Marked).said.trim_end(), "Some bold words");
    let d = order(&mut h, FieldOrder::Replace { text: "Good day.".into() });
    assert!(d.done && d.said.starts_with("The formatting of that text is gone"), "{d:?}");
    undo(&mut h);
    assert_eq!(order(&mut h, FieldOrder::Marked).said.trim_end(), "Some bold words");
    let _ = std::fs::remove_dir_all(&folder);
}

/// Every core busy until this is dropped.
struct Busy(std::sync::Arc<std::sync::atomic::AtomicBool>);
impl Busy {
    fn all_cores() -> Self {
        let on = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(true));
        for _ in 0..std::thread::available_parallelism().unwrap().get() * 2 {
            let on = on.clone();
            std::thread::spawn(move || while on.load(std::sync::atomic::Ordering::Relaxed) {});
        }
        Self(on)
    }
}
impl Drop for Busy {
    fn drop(&mut self) {
        self.0.store(false, std::sync::atomic::Ordering::Relaxed);
    }
}

/// On a busy PC a page shows a mark after up to 1.2 s: "undo that" waits for it (it said "changed since" after 0.4 s).
#[test]
#[ignore]
fn a_busy_pc_still_takes_the_words_back() {
    if no_turn() {
        return;
    }
    sc_hands::init();
    let folder = std::env::temp_dir().join(format!("sc-busy-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let _other = TestWindow::open("busy-web", &["--top", "--front"]);
    let (_edge, _) = dictate_page(&folder, "bold:all");
    let mut h = hands(&folder, SendScreen::Window);
    let _busy = Busy::all_cores();
    for n in 0..20 {
        assert!(order(&mut h, FieldOrder::Marked).done);
        assert!(order(&mut h, FieldOrder::Replace { text: "Good day.".into() }).done);
        let t = Instant::now();
        undo(&mut h);
        // Straight to stderr: a passing test shows its numbers too.
        let _ = writeln!(std::io::stderr(), "  round {n}: undone after {} ms", t.elapsed().as_millis());
        assert_eq!(order(&mut h, FieldOrder::Marked).said.trim_end(), "Some bold words");
    }
    let _ = std::fs::remove_dir_all(&folder);
}

/// "Fix this text" writes over all that is marked, and a picture there would be gone: the text stays as it is, and the
/// person gets the new one to read (brain marked.rs).
#[test]
#[ignore]
fn a_picture_in_the_marked_text_is_kept() {
    if no_turn() {
        return;
    }
    sc_hands::init();
    let folder = std::env::temp_dir().join(format!("sc-picture-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let _other = TestWindow::open("picture-web", &["--top", "--front"]);
    // All of it marked, and nothing marked, which means all of it.
    for name in ["picture:all", "picture"] {
        let (_edge, _) = dictate_page(&folder, name);
        let mut h = hands(&folder, SendScreen::Window);
        let before = order(&mut h, FieldOrder::Marked);
        println!("{name}: {before:?}");
        assert!(before.done && before.said.contains("Before"), "{before:?}");
        let d = order(&mut h, FieldOrder::Replace { text: "Good day.".into() });
        assert!(!d.done && d.said.contains("picture"), "{name}: {d:?}");
        assert_eq!(order(&mut h, FieldOrder::Marked).said, before.said, "{name}");
    }
    let _ = std::fs::remove_dir_all(&folder);
}

fn window_of(process: u32) -> Option<u64> {
    unsafe extern "system" fn each(h: HWND, found: LPARAM) -> BOOL {
        let found = unsafe { &mut *(found.0 as *mut (u32, u64)) };
        let w = h.0 as u64;
        let shown = unsafe { IsWindowVisible(h) }.as_bool() && sc_hands::reader::window_title(w) == "Dictate";
        if shown && sc_hands::reader::window_process(w) == found.0 {
            found.1 = w;
        }
        (found.1 == 0).into()
    }
    let mut found = (process, 0u64);
    let _ = unsafe { EnumWindows(Some(each), LPARAM(&mut found as *mut _ as isize)) };
    (found.1 != 0).then_some(found.1)
}

/// One page per box in our own Edge: a line, many lines, a chat that sends on Enter, a plain editor, a password.
#[test]
#[ignore]
fn boxes_of_a_web_page() {
    if no_turn() {
        return;
    }
    sc_hands::init();
    let folder = std::env::temp_dir().join(format!("sc-field-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let other = TestWindow::open("field-web", &["--top", "--front"]);
    let mut bad = vec![];
    for (name, breaks) in
        [("line", " "), ("area", "\n"), ("chat", "\n"), ("rich", "\n"), ("secret", ""), ("read", ""), ("go", "")]
    {
        let (_edge, w) = dictate_page(&folder, name);
        let mut h = hands(&folder, SendScreen::Window);
        let mut start = order(&mut h, FieldOrder::Start);
        // Edge in a slow test room gives its page the focus late.
        let end = Instant::now() + Duration::from_secs(90);
        while !breaks.is_empty() && !start.done && Instant::now() < end {
            std::thread::sleep(Duration::from_millis(500));
            start = order(&mut h, FieldOrder::Start);
        }
        if breaks.is_empty() {
            if start.done || write(&mut h, "Hello.").done {
                bad.push(format!("{name}: words went where no text goes"));
            }
            continue;
        }
        let mut say = |what: &str, ok: bool, got: String| {
            println!("{name}, {what}: {got:?}");
            if !ok {
                bad.push(format!("{name}, {what}: {got:?}"));
            }
        };
        say("start", start.done, start.said);
        for t in ["hello there.", "how are you?\nSecond"] {
            let d = write(&mut h, t);
            say("write", d.done, d.said);
        }
        let want = format!("Hello there. How are you?{breaks}Second");
        let d = order(&mut h, FieldOrder::Marked);
        say("all of it", d.said.trim_end() == want, d.said);
        let d = order(&mut h, FieldOrder::Back);
        say("back", d.done, d.said);
        let d = order(&mut h, FieldOrder::Marked);
        say("after back", d.said.trim_end() == "Hello there.", d.said);
        let d = order(&mut h, FieldOrder::Replace { text: "Good day.".into() });
        say("replace, and no word about formatting", d.done && d.said.is_empty(), d.said);
        let d = order(&mut h, FieldOrder::Marked);
        say("after replace", d.said.trim_end() == "Good day.", d.said);
        // "Turn this into a list": one line becomes several, in the page's own editors too.
        let d = order(&mut h, FieldOrder::Replace { text: "- One\n- Two".into() });
        say("a list", d.done, d.said);
        let d = order(&mut h, FieldOrder::Marked);
        say("the list keeps its lines", d.said.trim_end() == format!("- One{breaks}- Two"), d.said);
        let title = sc_hands::reader::window_title(w);
        say("nothing sent", title == "Dictate", title.clone());
        // Another window comes in the middle of a long piece: no words there, none lost and none twice here.
        let mut cuts = 0;
        for wait in [10, 30, 80] {
            order(&mut h, FieldOrder::Marked);
            order(&mut h, FieldOrder::Replace { text: "x".into() });
            let to = other.handle;
            let t = std::thread::spawn(move || {
                std::thread::sleep(Duration::from_millis(wait));
                sc_hands::act::front_for_tests(to)
            });
            let mut d = write(&mut h, &long());
            t.join().unwrap();
            std::thread::sleep(Duration::from_millis(300));
            say("the other window got nothing", text(to, BODY).is_empty(), text(to, BODY));
            cuts += usize::from(!d.done);
            // As the app does: what is left is given again until it is in. Windows' own programs come to the front too.
            for _ in 0..5 {
                let Some(rest) = d.near.first().cloned() else { break };
                sc_hands::act::front_for_tests(w);
                std::thread::sleep(Duration::from_millis(300));
                d = write(&mut h, &rest);
                println!("{name}, the rest: {:?}", d.said);
            }
            say("all given", d.done, d.said);
            let d = order(&mut h, FieldOrder::Marked);
            let whole = format!("x {}", long());
            say("no word lost or twice", d.said.trim_end().to_lowercase() == whole, d.said);
        }
        say("cut in the middle at least once", cuts > 0, cuts.to_string());
    }
    std::thread::sleep(Duration::from_millis(500));
    let _ = std::fs::remove_dir_all(&folder);
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}
