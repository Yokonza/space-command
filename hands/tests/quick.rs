//! r33n: quick orders on our own testwin. Tab keys only where they mean that (point 1); "undo that" (point 3).
mod common;
use common::*;
use sc_core::protocol::{Cmd, HandsSettings, Mode, Reply, SendScreen};
use std::sync::mpsc::channel;
use std::time::Duration;
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::{IsIconic, IsWindow, SendDlgItemMessageW, WM_GETTEXT};

fn hands(w: &TestWindow) -> sc_hands::server::Hands {
    unsafe { std::env::set_var("SC_HANDS_DATA", w.folder.join("data")) };
    let (tell, events) = channel();
    std::mem::forget(events);
    let mut h = sc_hands::server::Hands::new(std::sync::Arc::default(), tell);
    let act = HandsSettings {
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
        send_screen: SendScreen::Window,
        pointer_ms: 40,
        limits: Default::default(),
    };
    h.handle(Cmd::Settings(act)).unwrap();
    h
}

fn say(h: &mut sc_hands::server::Hands, text: &str) -> Result<String, String> {
    let r = h.handle(Cmd::Instant { text: text.into(), window: None });
    println!("{text}: {r:?}");
    match r? {
        Reply::Instant(Some(s)) => Ok(s),
        Reply::Opened { reply, .. } => match *reply {
            Reply::Instant(Some(s)) => Ok(s),
            other => Err(format!("{other:?}")),
        },
        other => Err(format!("{other:?}")),
    }
}

fn body(w: &TestWindow) -> String {
    let mut buf = [0u16; 256];
    let n =
        unsafe { SendDlgItemMessageW(HWND(w.handle as *mut _), 101, WM_GETTEXT, WPARAM(256), LPARAM(buf.as_mut_ptr() as isize)) };
    String::from_utf16_lossy(&buf[..n.0 as usize])
}

/// The test itself clicks into Body, as the person would, so "type" has a field with the focus.
fn click_body(w: &TestWindow) {
    use windows::Win32::Foundation::RECT;
    use windows::Win32::UI::WindowsAndMessaging::{GetDlgItem, GetWindowRect};
    let mut r = RECT::default();
    let field = unsafe { GetDlgItem(Some(HWND(w.handle as *mut _)), 101) }.unwrap();
    unsafe { GetWindowRect(field, &mut r) }.unwrap();
    let at = [(r.left + r.right) / 2, (r.top + r.bottom) / 2];
    sc_hands::input::click(at, sc_core::protocol::Button::Left, 1, &|| true).unwrap();
    std::thread::sleep(Duration::from_millis(200));
}

fn front(w: &TestWindow) {
    common::to_front(w.handle);
    std::thread::sleep(Duration::from_millis(300));
}

/// Point 1: with testwin in front, "close tab" presses nothing and says why in one sentence.
#[test]
#[ignore]
fn tab_keys_are_not_sent_to_a_program_without_browser_tabs() {
    if no_turn() {
        return;
    }
    let w = TestWindow::open("quick-tabs", &["--top", "--front"]);
    front(&w);
    w.set_body("keep me");
    let mut h = hands(&w);
    for order in ["close tab", "reopen closed tab", "reload", "go back"] {
        let said = say(&mut h, order).unwrap();
        assert!(said.starts_with("There is no browser in front (testwin is)"), "{said}");
    }
    assert!(unsafe { IsWindow(Some(HWND(w.handle as *mut _))) }.as_bool());
    assert_eq!(body(&w), "keep me");
}

/// 22 Dec: keys and typing after other text were sent, but the answer was always "I sent it, but saw no change".
#[test]
#[ignore]
fn a_quick_order_that_was_sent_never_says_it_saw_no_change() {
    if no_turn() {
        return;
    }
    let w = TestWindow::open("quick-said", &["--top", "--front"]);
    front(&w);
    w.set_body("some words");
    let mut h = hands(&w);
    click_body(&w);
    for (order, want) in [("press end", "Pressed"), ("type more", "Typed"), ("copy", "Done")] {
        assert_eq!(say(&mut h, order).unwrap(), want, "{order}");
    }
    assert_eq!(body(&w), "some wordsmore");
    assert_eq!(say(&mut h, "undo that").unwrap(), "Undid it: I had typed what you said");
    assert_eq!(body(&w), "some words");
}

/// Point 3: "undo that" takes back typed text (Ctrl+Z in the same window) and a minimise, newest first, then says
/// there is nothing left.
#[test]
#[ignore]
fn undo_that_takes_back_typing_and_a_minimise() {
    if no_turn() {
        return;
    }
    let w = TestWindow::open("quick-undo", &["--top", "--front"]);
    front(&w);
    w.reset();
    let mut h = hands(&w);
    click_body(&w);
    say(&mut h, "type hello").unwrap();
    assert_eq!(body(&w), "hello");
    say(&mut h, "minimise").unwrap();
    let handle = HWND(w.handle as *mut _);
    assert!(unsafe { IsIconic(handle) }.as_bool());
    let said = say(&mut h, "undo that").unwrap();
    assert!(said.contains("minimised"), "{said}");
    assert!(!unsafe { IsIconic(handle) }.as_bool(), "the window is back");
    front(&w);
    let said = say(&mut h, "undo that").unwrap();
    assert!(said.contains("typed"), "{said}");
    assert_eq!(body(&w), "", "the typing is taken back");
    assert_eq!(say(&mut h, "undo that").unwrap(), "I did nothing in the last hour that I can undo");
}

/// r35j: the person typed after our typing: "undo that" never takes back their words with Ctrl+Z, and says how to
/// do it anyway; "press control z" then does it.
#[test]
#[ignore]
fn undo_that_never_takes_back_the_persons_own_typing() {
    if no_turn() {
        return;
    }
    let w = TestWindow::open("quick-undo-mine", &["--top", "--front"]);
    front(&w);
    w.reset();
    let mut h = hands(&w);
    click_body(&w);
    say(&mut h, "type hello").unwrap();
    sc_hands::input::type_text(" mine", &|| true).unwrap();
    std::thread::sleep(Duration::from_millis(200));
    assert_eq!(body(&w), "hello mine");
    let said = say(&mut h, "undo that").unwrap_or_else(|e| e);
    assert!(said.contains("Say \"press control z\" to do it anyway"), "{said}");
    assert_eq!(body(&w), "hello mine", "nothing was pressed");
    assert_eq!(say(&mut h, "press control z").unwrap(), "Pressed");
    assert_ne!(body(&w), "hello mine", "Ctrl+Z was pressed");
}

/// r35o: with another window in front the undo waits for its window: said so, kept, and done once it is back.
#[test]
#[ignore]
fn undo_that_is_kept_while_another_window_is_in_front() {
    if no_turn() {
        return;
    }
    let w = TestWindow::open("quick-undo-back", &["--top", "--front"]);
    front(&w);
    w.reset();
    let mut h = hands(&w);
    click_body(&w);
    say(&mut h, "type hello").unwrap();
    let other = TestWindow::open("quick-undo-other", &["--top", "--front"]);
    front(&other);
    let said = say(&mut h, "undo that").unwrap_or_else(|e| e);
    assert!(said.contains("Bring it to the front"), "{said}");
    assert_eq!(body(&w), "hello");
    drop(other);
    front(&w);
    click_body(&w);
    say(&mut h, "undo that").unwrap();
    assert_ne!(body(&w), "hello", "the same thing was undone");
}

/// r37a: "undo that" after a task's own typing (the AI's SetText, not a quick order) puts the box back as it was.
#[test]
#[ignore]
fn undo_that_takes_back_a_tasks_typing() {
    use sc_core::protocol::{Act, Target};
    use sc_core::step::{Action, Expect, Kind};
    if no_turn() {
        return;
    }
    let w = TestWindow::open("quick-undo-task", &["--top", "--front"]);
    front(&w);
    w.reset();
    let mut h = hands(&w);
    h.handle(Cmd::Begin { task: "r37a".into(), name: "x".into(), max_steps: 5 }).unwrap();
    let target = Target::Control { kind: Kind::Document, name: "Body".into() };
    let action = Act::Do(Action::SetText("draft one".into()));
    let step = Cmd::Step {
        task: "r37a".into(),
        n: 1,
        read: None,
        window: w.handle,
        target,
        action,
        expect: Some(Expect::TextIs("draft one".into())),
    };
    let r = h.handle(step).unwrap();
    assert!(matches!(r, Reply::Step(sc_core::result::StepResult::Seen(_))), "{r:?}");
    h.handle(Cmd::End { task: "r37a".into(), planned: 1 }).unwrap();
    assert_eq!(body(&w), "draft one");
    front(&w);
    let said = say(&mut h, "undo that").unwrap();
    assert!(said.contains("Body"), "{said}");
    assert_eq!(body(&w), "", "the task's typing is taken back");
    // r39b: words the person typed after it are never overwritten.
    h.handle(Cmd::Begin { task: "r39b".into(), name: "x".into(), max_steps: 5 }).unwrap();
    let step = Cmd::Step {
        task: "r39b".into(),
        n: 1,
        read: None,
        window: w.handle,
        target: Target::Control { kind: Kind::Document, name: "Body".into() },
        action: Act::Do(Action::SetText("draft two".into())),
        expect: Some(Expect::TextIs("draft two".into())),
    };
    let r = h.handle(step).unwrap();
    assert!(matches!(r, Reply::Step(sc_core::result::StepResult::Seen(_))), "{r:?}");
    h.handle(Cmd::End { task: "r39b".into(), planned: 1 }).unwrap();
    click_body(&w);
    sc_hands::input::type_text("mine", &|| true).unwrap();
    std::thread::sleep(Duration::from_millis(200));
    let now = body(&w);
    let said = say(&mut h, "undo that").unwrap_or_else(|e| e);
    assert!(said.contains("changed since"), "{said}");
    assert_eq!(body(&w), now, "the person's words stay");
}
