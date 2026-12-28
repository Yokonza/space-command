//! Real mouse and keyboard, only inside our own test window. These move the pointer, so they
//! are ignored by default. Run them with `checks/real_input.ps1`, one at a time.

mod common;
use common::*;
use sc_core::protocol::{Area, Button, Event};
use sc_core::result::{Proof, StepResult};
use sc_core::step::{Action, Expect, Step};
use sc_hands::reader::Where;
use sc_hands::{hooks, input, shot};
use std::sync::mpsc::channel;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{HWND, POINT};
use windows::Win32::Graphics::Gdi::ClientToScreen;
use windows::Win32::UI::Input::KeyboardAndMouse::*;

const CANVAS: [i32; 4] = [10, 290, 410, 450];

fn screen(w: &TestWindow, x: i32, y: i32) -> [i32; 2] {
    let mut p = POINT { x, y };
    let _ = unsafe { ClientToScreen(HWND(w.handle as *mut _), &mut p) };
    [p.x, p.y]
}
fn client(w: &TestWindow, p: [i32; 2]) -> [i32; 2] {
    let o = screen(w, 0, 0);
    [p[0] - o[0], p[1] - o[1]]
}
fn click(at: [i32; 2]) -> Step {
    Step { action: Action::Click { at, button: Button::Left, times: 1 }, expect: Expect::Nothing }
}
fn clicks(w: &TestWindow) -> Vec<[i32; 2]> {
    let log = w.file("clicks.log").unwrap_or_default();
    log.lines()
        .map(|l| {
            let (x, y) = l.split_once(',').unwrap();
            [x.parse().unwrap(), y.parse().unwrap()]
        })
        .collect()
}

/// Owner's wish: 300 clicks a minute under one permission. Every click lands on its exact pixel,
/// and our own marked input never counts as the person taking over.
#[test]
#[ignore]
fn three_hundred_clicks_a_minute_on_a_canvas() {
    if common::no_turn() {
        return;
    }
    let w = TestWindow::open("canvas", &["--canvas", "--top"]);
    let stop = std::sync::Arc::new(sc_core::session::Control::default());
    let journal = sc_core::journal::Journal::create(&w.folder, "many", "Canvas", 300).unwrap();
    let mut t = sc_hands::act::Task::new(stop.clone(), journal, 400);
    let (tell, events) = channel();
    hooks::start(stop.clone(), tell).unwrap();
    hooks::set_takeover(true);
    hooks::set_active(true);
    let mut asked = 0;
    let mut yes = |_: &_| {
        asked += 1;
        true
    };
    let mut want = vec![];
    let started = Instant::now();
    for i in 0..300 {
        let c = [CANVAS[0] + 5 + (i * 37) % 390, CANVAS[1] + 5 + (i * 53) % 150];
        let r = t.act(w.handle, &Where::Point(screen(&w, c[0], c[1])), &click(screen(&w, c[0], c[1])), &mut yes).unwrap();
        let over = sc_hands::reader::window_title(sc_hands::reader::root_at(screen(&w, c[0], c[1])));
        // Every click is verified: the pixels around it changed (review 9).
        assert_eq!(r, StepResult::Seen(Proof::ScreenChanged), "click {i} at {c:?}, over \"{over}\", {:?}", events.try_recv());
        want.push(c);
    }
    let per_minute = 300.0 * 60.0 / started.elapsed().as_secs_f64();
    hooks::set_active(false);
    std::thread::sleep(Duration::from_millis(100));
    println!("verified clicks per minute: {per_minute:.0}");
    assert_eq!(asked, 1, "one yes covers the canvas for this task");
    assert!(stop.ticket().is_some(), "our own input stopped the task: {:?}", events.try_recv());
    assert_eq!(clicks(&w), want, "a click landed on the wrong pixel");
    assert!(per_minute >= 300.0);
}

/// A picture pixel is turned into the screen pixel under its centre, at this PC's display scale.
#[test]
#[ignore]
fn a_point_in_a_picture_is_clicked_exactly() {
    if common::no_turn() {
        return;
    }
    let w = TestWindow::open("picture", &["--canvas", "--top"]);
    let (mut t, _) = task(&w, 1);
    for max_side in [0, 500, 333] {
        let s = shot::take(shot::area_rect(&Area::Window(w.handle)).unwrap(), max_side, false, &[]).unwrap();
        let size = [s.width, s.height];
        let scale = |i: usize| (s.source[i + 2] - s.source[i]) as f64 / size[i] as f64;
        let _ = std::fs::remove_file(w.folder.join("clicks.log"));
        // The picture pixel over the canvas point (100, 400).
        let target = screen(&w, 100, 400);
        let px = |i: usize| ((target[i] - s.source[i]) as f64 + 0.5) / scale(i);
        let (x, y) = (px(0) as i32, px(1) as i32);
        let at = shot::to_screen(s.source, size, x, y);
        assert!((0..2).all(|i| (at[i] - target[i]).abs() <= scale(i).ceil() as i32));
        t.act(w.handle, &Where::Point(at), &click(at), &mut |_| true).unwrap();
        std::thread::sleep(Duration::from_millis(50));
        assert_eq!(clicks(&w), vec![client(&w, at)], "max_side {max_side}");
    }
}

/// Stop within 50 ms when a person moves the mouse more than 6 pixels.
#[test]
#[ignore]
fn a_person_moving_the_mouse_stops_it_within_50_ms() {
    if common::no_turn() {
        return;
    }
    let w = TestWindow::open("takeover", &["--canvas", "--top"]);
    let (mut _t, stop) = task(&w, 1);
    let (tell, events) = channel();
    hooks::start(stop.clone(), tell).unwrap();
    hooks::set_takeover(true);
    input::move_to(screen(&w, 200, 400), Duration::ZERO, &|| true).unwrap();
    hooks::set_active(true);
    // Another program's input (no mark) counts as the person, like a dictation tool.
    let person = |dx: i32| {
        let i = INPUT {
            r#type: INPUT_MOUSE,
            Anonymous: INPUT_0 { mi: MOUSEINPUT { dx, dy: 0, dwFlags: MOUSEEVENTF_MOVE, ..Default::default() } },
        };
        unsafe { SendInput(&[i], size_of::<INPUT>() as i32) };
    };
    person(3);
    std::thread::sleep(Duration::from_millis(100));
    assert!(stop.ticket().is_some(), "tiny drift stopped it");
    // H8: a hand resting on the mouse. Small moves with rests between them never add up.
    for _ in 0..8 {
        person(4);
        std::thread::sleep(Duration::from_millis(400));
    }
    assert!(stop.ticket().is_some(), "a resting hand stopped it");
    let t0 = Instant::now();
    person(20);
    while stop.ticket().is_some() && t0.elapsed() < Duration::from_secs(1) {
        std::hint::spin_loop();
    }
    let delay = t0.elapsed();
    hooks::set_active(false);
    println!("stop delay: {:.2} ms", delay.as_secs_f64() * 1000.0);
    assert!(delay < Duration::from_millis(50));
    // Hands first tells the lock state at start (r31h).
    let next =
        std::iter::from_fn(|| events.recv_timeout(Duration::from_secs(1)).ok()).find(|e| !matches!(e, Event::Locked { .. }));
    assert!(matches!(next, Some(Event::Stopped { .. })), "{next:?}");
    // And nothing acts after it.
    let at = screen(&w, 100, 400);
    let after = _t.act(w.handle, &Where::Point(at), &click(at), &mut |_| true).unwrap();
    assert!(matches!(after, StepResult::Stopped | StepResult::Refused(_)), "{after:?}");
}

/// r33n point 5, beside the mouse one: a person's key stops it within 50 ms. F13 does nothing in any program.
#[test]
#[ignore]
fn a_person_key_stops_it_within_50_ms() {
    if common::no_turn() {
        return;
    }
    let w = TestWindow::open("takeover-key", &["--canvas", "--top"]);
    let (mut _t, stop) = task(&w, 1);
    let (tell, events) = channel();
    hooks::start(stop.clone(), tell).unwrap();
    hooks::set_takeover(true);
    hooks::set_active(true);
    // Another program's key (no mark) counts as the person.
    let key = |up: bool| {
        let flags = if up { KEYEVENTF_KEYUP } else { KEYBD_EVENT_FLAGS(0) };
        let i = INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: VK_F13, dwFlags: flags, ..Default::default() } },
        };
        unsafe { SendInput(&[i], size_of::<INPUT>() as i32) };
    };
    std::thread::sleep(Duration::from_millis(100));
    assert!(stop.ticket().is_some(), "stopped before any key");
    let t0 = Instant::now();
    key(false);
    while stop.ticket().is_some() && t0.elapsed() < Duration::from_secs(1) {
        std::hint::spin_loop();
    }
    let delay = t0.elapsed();
    key(true);
    hooks::set_active(false);
    println!("key stop delay: {:.2} ms", delay.as_secs_f64() * 1000.0);
    assert!(delay < Duration::from_millis(50));
    let next =
        std::iter::from_fn(|| events.recv_timeout(Duration::from_secs(1)).ok()).find(|e| !matches!(e, Event::Locked { .. }));
    assert!(matches!(next, Some(Event::Stopped { .. })), "{next:?}");
}

/// Typing by Unicode packets, and long text through the clipboard, which is put back after.
#[test]
#[ignore]
fn typing_reaches_the_field_and_the_clipboard_comes_back() {
    if common::no_turn() {
        return;
    }
    let w = TestWindow::open("typing", &["--top"]);
    common::to_front(w.handle);
    let (mut t, _) = task(&w, 3);
    let body = |text: &str| Step { action: Action::Type(text.into()), expect: Expect::TextIs(text.into()) };
    let field = screen(&w, 200, 40);
    t.act(w.handle, &Where::Point(field), &click(field), &mut |_| true).unwrap();
    let short = "Hello, বাংলা 😀";
    assert_eq!(t.act(w.handle, &Where::Focus, &body(short), &mut |_| true).unwrap(), CHECKED);
    w.reset();
    let long: String = (0..1000).map(|i| char::from(b'a' + (i % 26) as u8)).collect();
    let before = input::clipboard_text();
    let started = Instant::now();
    assert_eq!(t.act(w.handle, &Where::Focus, &body(&long), &mut |_| true).unwrap(), CHECKED);
    println!("1000 characters: {} ms", started.elapsed().as_millis());
    assert_eq!(input::clipboard_text(), before, "the clipboard was not put back");
}

/// Part 12: a typed instant command acts within 150 ms, without AI.
#[test]
#[ignore]
fn instant_commands_act_within_150_ms() {
    if common::no_turn() {
        return;
    }
    let w = TestWindow::open("instant", &["--canvas", "--top"]);
    common::to_front(w.handle);
    std::thread::sleep(Duration::from_millis(200));
    let data = w.folder.join("data");
    unsafe { std::env::set_var("SC_HANDS_DATA", &data) };
    let (tell, _events) = channel();
    let mut hands = sc_hands::server::Hands::new(std::sync::Arc::default(), tell);
    let act = sc_core::protocol::HandsSettings {
        trust: Default::default(),
        folders: vec![],
        stop_key: String::new(),
        talk_key: String::new(),
        bar_key: String::new(),
        blocked_programs: vec![],
        takeover: false,
        others_input: false,
        undo_in_memory: false,
        mode: sc_core::protocol::Mode::Act,
        send_screen: sc_core::protocol::SendScreen::Never,
        pointer_ms: 40,
        limits: Default::default(),
    };
    hands.handle(sc_core::protocol::Cmd::Settings(act)).unwrap();
    for text in ["scroll down", "page down", "scroll up", "press ctrl+home"] {
        let t = Instant::now();
        let reply = hands.handle(sc_core::protocol::Cmd::Instant { text: text.into(), window: None });
        let took = t.elapsed();
        println!("{text}: {} ms, {reply:?}", took.as_millis());
        assert!(matches!(reply, Ok(sc_core::protocol::Reply::Instant(Some(_)))), "{reply:?}");
        assert!(took < Duration::from_millis(150));
    }
    let not = hands.handle(sc_core::protocol::Cmd::Instant { text: "write a poem".into(), window: None });
    assert!(matches!(not, Ok(sc_core::protocol::Reply::Instant(None))));
}

/// Claude 4's hold: a button held on our canvas goes down once, there, and is up again after.
#[test]
#[ignore]
fn a_held_button_is_let_go() {
    if common::no_turn() {
        return;
    }
    input::start_guard(std::path::Path::new(env!("CARGO_BIN_EXE_sc-hands"))).unwrap();
    let w = TestWindow::open("hold", &["--canvas", "--top"]);
    let (mut t, _) = task(&w, 1);
    let at = screen(&w, 200, 350);
    let step = Step { action: Action::HoldButton { at, button: Button::Left, ms: 300 }, expect: Expect::Nothing };
    let started = Instant::now();
    let r = t.act(w.handle, &Where::Point(at), &step, &mut |_| true).unwrap();
    assert_eq!(r, StepResult::Seen(Proof::ScreenChanged));
    assert!(started.elapsed() >= Duration::from_millis(300));
    std::thread::sleep(Duration::from_millis(50));
    assert_eq!(clicks(&w), vec![[200, 350]]);
    assert!(unsafe { GetAsyncKeyState(VK_LBUTTON.0 as i32) } as u16 & 0x8000 == 0, "still held");
}
