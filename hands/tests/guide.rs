//! Guide mode that teaches (review 6, #25), live on testwin: the person does each step by hand,
//! Hands only reads, and the guide moves on, also when the person takes another order.
mod common;
use common::TestWindow;
use sc_core::protocol::*;
use sc_core::session::Control as Stop;
use sc_hands::guide::{Guide, Seen};
use sc_hands::server::Hands;
use serde_json::{Value, json};
use std::sync::Arc;
use std::sync::mpsc::channel;
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::{BM_SETCHECK, SendDlgItemMessageW, SendMessageW, WM_COMMAND};

fn hands() -> Hands {
    let (tell, _) = channel();
    let mut h = Hands::new(Arc::new(Stop::default()), tell);
    h.handle(Cmd::Settings(HandsSettings {
        stop_key: String::new(),
        talk_key: String::new(),
        bar_key: String::new(),
        blocked_programs: vec![],
        takeover: true,
        others_input: false,
        undo_in_memory: false,
        mode: Mode::Guide,
        send_screen: SendScreen::Window,
        pointer_ms: 40,
        limits: Default::default(),
        trust: sc_core::rules::Trust::EachApp,
        folders: vec![],
    }))
    .unwrap();
    h
}

fn read(h: &mut Hands, w: &TestWindow) -> Vec<Item> {
    match h.handle(Cmd::Read { window: Some(w.handle) }).unwrap() {
        Reply::Controls { controls, .. } => controls,
        r => panic!("{r:?}"),
    }
}

/// The plan the AI would send: numbers and places from its own reading.
fn plan(now: &[Item]) -> Value {
    let at = |name: &str| {
        now.iter().find(|i| i.name == name && i.kind != sc_core::step::Kind::Other).unwrap_or_else(|| panic!("{name} in {now:?}"))
    };
    let (body, wrap) = (at("Body"), at("Wrap lines"));
    json!([
        {"target": {"number": body.n}, "action": {"do": {"SetText": "Good morning"}}, "area": body.area},
        {"target": {"number": wrap.n}, "action": {"do": {"SetSwitch": true}}, "area": wrap.area},
        {"target": {"control": {"kind": "Button", "name": "Bold"}}, "action": {"do": "Press"}},
    ])
}

fn step(s: Seen) -> (usize, String) {
    match s {
        Seen::Show { i, label, area, .. } => {
            assert!(area.is_some(), "each step points at its control");
            (i, label)
        }
        s => panic!("{s:?}"),
    }
}

// The person, by hand, without Hands.
fn wrap_on(w: &TestWindow) {
    unsafe { SendDlgItemMessageW(HWND(w.handle as *mut _), 210, BM_SETCHECK, WPARAM(1), LPARAM(0)) };
}
fn press_bold(w: &TestWindow) {
    unsafe { SendMessageW(HWND(w.handle as *mut _), WM_COMMAND, Some(WPARAM(201)), Some(LPARAM(0))) };
}

#[test]
fn guide_waits_for_the_person_and_follows_their_order() {
    if common::no_turn() {
        return;
    }
    let w = TestWindow::open("guide", &[]);
    let mut h = hands();
    let first = read(&mut h, &w);
    let mut g = Guide::new(&plan(&first), &first);
    assert_eq!(step(g.poll(&read(&mut h, &w))), (1, "Type \"Good morning\" in Body".into()));
    assert_eq!(step(g.poll(&read(&mut h, &w))).0, 1, "nothing done yet: still step 1");
    w.set_body("Good morning");
    assert_eq!(step(g.poll(&read(&mut h, &w))), (2, "Turn on Wrap lines".into()));
    wrap_on(&w);
    assert_eq!(step(g.poll(&read(&mut h, &w))), (3, "Click Bold".into()));
    press_bold(&w);
    // Counted once the window has settled: two readings with the press's change.
    assert_eq!(step(g.poll(&read(&mut h, &w))).0, 3);
    assert_eq!(g.poll(&read(&mut h, &w)), Seen::Finished);
    assert_eq!(w.file("note.txt"), None, "Guide mode never acted");

    // Another route: the switch first, then the text.
    w.reset();
    let first = read(&mut h, &w);
    let mut g = Guide::new(&plan(&first), &first);
    wrap_on(&w);
    assert_eq!(step(g.poll(&read(&mut h, &w))).0, 1);
    w.set_body("good MORNING");
    assert_eq!(step(g.poll(&read(&mut h, &w))).0, 3, "the switch step was already done");
}
