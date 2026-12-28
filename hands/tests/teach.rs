//! Idea 8, teach by showing: the person's own clicks and typing in our test window become a routine, which then
//! runs 20 times with no AI. Real input, so ignored by default; run it alone, after `checks/agents.py` wait_turn.

mod common;
use common::*;
use sc_core::result::Outcome;
use sc_core::step::{Action, Expect, Kind};
use sc_hands::hooks;
use sc_hands::reader::{Place, Reader, root_at};
use sc_hands::routine::{Routine, Run};
use sc_hands::teach::Recorder;
use std::sync::Arc;
use std::sync::mpsc::channel;
use std::time::{Duration, Instant};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::SetCursorPos;

/// The person, through another program's input (no Hands mark). Only ever inside our own window.
fn person_click(w: &TestWindow, place: &Place) {
    let c = Reader::new().find(w.handle, place, Duration::from_secs(2)).unwrap();
    let at = [(c.area.left + c.area.right) / 2, (c.area.top + c.area.bottom) / 2];
    assert_eq!(root_at(at), w.handle, "something else is over our test window, so nothing was clicked");
    let button = |f| INPUT { r#type: INPUT_MOUSE, Anonymous: INPUT_0 { mi: MOUSEINPUT { dwFlags: f, ..Default::default() } } };
    unsafe {
        SetCursorPos(at[0], at[1]).unwrap();
        SendInput(&[button(MOUSEEVENTF_LEFTDOWN)], size_of::<INPUT>() as i32);
        // A person holds the button a moment; a click faster than the recorder can read is left out.
        std::thread::sleep(Duration::from_millis(150));
        SendInput(&[button(MOUSEEVENTF_LEFTUP)], size_of::<INPUT>() as i32);
    }
    std::thread::sleep(Duration::from_millis(300));
}
fn person_types(w: &TestWindow, text: &str) {
    assert!(common::in_front(w.handle), "our test window is not in front, so nothing was typed");
    let key = |c: u16, up: bool| INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wScan: c,
                dwFlags: KEYEVENTF_UNICODE | if up { KEYEVENTF_KEYUP } else { Default::default() },
                ..Default::default()
            },
        },
    };
    let all: Vec<INPUT> = text.encode_utf16().flat_map(|c| [key(c, false), key(c, true)]).collect();
    unsafe { SendInput(&all, size_of::<INPUT>() as i32) };
    std::thread::sleep(Duration::from_millis(300));
}

/// One test at a time: both record through the one tap, so a second at once gets "I am already recording".
static ONE: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// One set of input hooks for the whole test program, as in Hands: two would see every click twice.
fn hooks_once() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let (tell, events) = channel();
        hooks::start(Arc::new(sc_core::session::Control::default()), tell).unwrap();
        std::mem::forget(events);
        std::thread::sleep(Duration::from_millis(300));
    });
}

#[test]
#[ignore]
fn shown_once_then_twenty_replays_without_ai() {
    if common::no_turn() {
        return;
    }
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let w = TestWindow::open("teach", &["--top"]);
    common::to_front(w.handle);
    hooks_once();
    std::thread::sleep(Duration::from_millis(300));

    let rec = Recorder::start(vec![], &Default::default(), 0).unwrap();
    person_click(&w, &Place::named(Kind::CheckBox, "Wrap lines"));
    person_click(&w, &body());
    person_types(&w, "Meeting at 4");
    person_click(&w, &button("Save note"));
    let shown = rec.stop();
    println!("{:?}\nleft out: {:?}", shown.lines(), shown.left_out);
    assert_eq!(shown.lines(), ["Turn on Wrap lines", "Write \"Meeting at 4\" in Body", "Press Save note"]);
    assert_eq!(w.file("note.txt").as_deref(), Some("Meeting at 4"), "the person's own run worked");

    // The typed text is a field the person names; it is not kept, so each run asks for it.
    let mut routine = shown.routine("Save my note", |_| false);
    routine.fields = vec!["Note".into()];
    let file = serde_json::to_string_pretty(&routine).unwrap();
    assert!(!file.contains("Meeting"), "typed text was saved without permission:\n{file}");
    let routine: Routine = serde_json::from_str(&file).unwrap();
    assert_eq!(routine.fields, ["Note"]);
    assert!(routine.replay(&[]).is_err(), "a missing field must be noticed");

    let mut times = vec![];
    for n in 0..20 {
        let text = format!("Round {n}");
        w.reset();
        let mut t = task_named(&w, &format!("shown-{n}"), 3).0;
        let start = Instant::now();
        let run = routine.replay(&[&text]).unwrap().run(&mut t, w.handle, &mut |_| true).unwrap();
        times.push(start.elapsed().as_secs_f64() * 1000.0 / 3.0);
        assert_eq!(run, Run::Finished, "round {n}\n{}", t.receipt());
        assert_eq!(w.file("note.txt").unwrap(), text, "round {n}");
        assert_ne!(t.outcome(), Outcome::Failed);
    }
    times.sort_by(f64::total_cmp);
    println!("20 of 20 replays of a shown routine; per step: middle {:.1} ms, worst {:.1} ms", times[10], times[19]);
}

/// A password box is never recorded, and neither is what was typed in it.
#[test]
#[ignore]
fn password_boxes_are_never_recorded() {
    if common::no_turn() {
        return;
    }
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let w = TestWindow::open("teachpw", &["--top"]);
    common::to_front(w.handle);
    hooks_once();
    let rec = Recorder::start(vec![], &Default::default(), 0).unwrap();
    person_click(&w, &Place::named(Kind::Edit, "Field")); // our test window's password box
    person_types(&w, "hunter2");
    person_click(&w, &Place::named(Kind::CheckBox, "Wrap lines"));
    let shown = rec.stop();
    let all = format!("{:?}", shown.steps);
    assert!(!all.contains("hunter2") && !shown.steps.iter().any(|s| s.seen.name == "Field"), "{all}");
    assert!(shown.left_out.iter().any(|w| w.contains("password")), "{:?}", shown.left_out);
    assert!(
        matches!(shown.steps[..], [ref s] if s.step.action == Action::SetSwitch(true) && s.step.expect == Expect::SwitchIs(true))
    );
}

/// H7: a shown Tab and Enter are kept, and the replay presses them in the boxes they were shown in.
#[test]
#[ignore]
fn a_shown_tab_and_enter_replay() {
    if common::no_turn() {
        return;
    }
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let w = TestWindow::open("teachkeys", &["--top", "--form", "--keys"]);
    common::to_front(w.handle);
    hooks_once();
    std::thread::sleep(Duration::from_millis(300));
    let person_presses = |vk: VIRTUAL_KEY| {
        assert!(common::in_front(w.handle), "our test window is not in front, so nothing was pressed");
        let key = |f| INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: vk, dwFlags: f, ..Default::default() } },
        };
        unsafe { SendInput(&[key(Default::default()), key(KEYEVENTF_KEYUP)], size_of::<INPUT>() as i32) };
        std::thread::sleep(Duration::from_millis(300));
    };

    let rec = Recorder::start(vec![], &Default::default(), 0).unwrap();
    person_click(&w, &Place::named(Kind::Edit, "First name"));
    person_types(&w, "Ann");
    person_presses(VK_TAB);
    person_types(&w, "Dhaka");
    person_presses(VK_RETURN);
    person_click(&w, &button("Save note"));
    let shown = rec.stop();
    assert_eq!(w.file("keys.log").as_deref(), Some("tab 230\nenter 231\n"), "the person's own run");
    assert_eq!(shown.steps.len(), 5, "{:?}\nleft out: {:?}", shown.lines(), shown.left_out);

    let routine = shown.routine("Fill in", |_| true);
    let routine: Routine = serde_json::from_str(&serde_json::to_string(&routine).unwrap()).unwrap();
    for n in 0..3 {
        w.reset();
        let mut t = task_named(&w, &format!("keys-{n}"), 5).0;
        let run = routine.replay(&[]).unwrap().run(&mut t, w.handle, &mut |_| true).unwrap();
        assert_eq!(run, Run::Finished, "run {n}\n{}", t.receipt());
        assert_eq!(w.file("keys.log").as_deref(), Some("tab 230\nenter 231\n"), "run {n}");
        assert!(w.file("note.txt").is_some(), "run {n}: the press after the keys");
        // The Enter changed nothing one can see, so nobody may say all of it is proven.
        assert_ne!(t.outcome(), Outcome::Done, "run {n}");
    }
}
