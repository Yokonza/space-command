//! The approval window: injected clicks never count, and closing it means no.
mod common;

use sc_core::approval::{Approvals, Gate, Question};
use sc_core::step::{Action, Expect, Kind, Seen, Step};
use sc_hands::approve::{CLASS, ask, ask_text};
use std::thread::{sleep, spawn};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{HWND, LPARAM, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow};
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::WindowsAndMessaging::*;

fn question() -> Question {
    let command = format!("echo {}", "a long line of text ".repeat(60));
    let step = Step {
        action: Action::RunCommand { command, folder: "C:/".into(), by_person: true, cmd: false, timeout_s: 0 },
        expect: Expect::Nothing,
    };
    let seen = Seen {
        program: String::new(),
        process: 0,
        window: 0,
        window_title: String::new(),
        window_class: String::new(),
        kind: Kind::Other,
        name: String::new(),
        automation_id: String::new(),
        runtime_id: vec![],
        password: false,
        administrator: false,
        in_start_menu: false,
    };
    match Approvals::default().check(&step, &seen, Instant::now()) {
        Gate::Ask(q) => *q,
        g => panic!("expected a question, got {g:?}"),
    }
}

fn find() -> HWND {
    for _ in 0..100 {
        if let Ok(h) = unsafe { FindWindowW(CLASS, None) } {
            return h;
        }
        sleep(Duration::from_millis(10));
    }
    panic!("the approval window never appeared");
}

/// One test, so two windows never exist at once.
#[test]
fn posted_clicks_are_ignored_and_closing_means_no() {
    if common::no_turn() {
        return;
    }
    let limit = Duration::from_millis(1500);
    let t = Instant::now();
    let waiting = spawn(move || ask(&question(), limit));
    let front = unsafe { GetForegroundWindow() };
    let h = find();
    sleep(Duration::from_millis(600));
    let mut rc = RECT::default();
    unsafe { GetClientRect(h, &mut rc) }.unwrap();
    let s = unsafe { GetDpiForWindow(h) } as f32 / 96.0;
    let (x, y) = ((rc.right as f32 - 74.0 * s) as isize, (rc.bottom as f32 - 40.0 * s) as isize);
    let at = LPARAM((y << 16) | x);
    unsafe { PostMessageW(Some(h), WM_LBUTTONDOWN, WPARAM(1), at) }.unwrap();
    unsafe { PostMessageW(Some(h), WM_LBUTTONUP, WPARAM(0), at) }.unwrap();
    assert!(!waiting.join().unwrap(), "a posted click on Allow must not count");
    let took = t.elapsed();
    // Another program taking the front closes it early as "no" (a safety rule): then only "no" can be checked.
    let moved = unsafe { GetForegroundWindow() } != h && unsafe { GetForegroundWindow() } != front;
    assert!((took >= Duration::from_millis(1400) || moved) && took < Duration::from_secs(4), "{took:?}");

    let t = Instant::now();
    let waiting = spawn(|| ask(&question(), Duration::from_secs(20)));
    let h = find();
    unsafe { PostMessageW(Some(h), WM_CLOSE, WPARAM(0), LPARAM(0)) }.unwrap();
    assert!(!waiting.join().unwrap());
    assert!(t.elapsed() < Duration::from_secs(3), "{:?}", t.elapsed());

    // A very long question still fits on its monitor, so Allow and Decline stay in sight.
    let long: Vec<_> = (0..80).map(|i| ("Text", format!("line {i}\n").repeat(8))).collect();
    let waiting = spawn(move || ask_text("Long?", &long, "Testing.", Duration::from_secs(20)));
    let h = find();
    sleep(Duration::from_millis(100));
    let mut rc = RECT::default();
    unsafe { GetWindowRect(h, &mut rc) }.unwrap();
    let mut mi = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    let _ = unsafe { GetMonitorInfoW(MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST), &mut mi) };
    unsafe { PostMessageW(Some(h), WM_CLOSE, WPARAM(0), LPARAM(0)) }.unwrap();
    assert!(!waiting.join().unwrap());
    let w = mi.rcWork;
    assert!(rc.top >= w.top && rc.bottom <= w.bottom, "window {rc:?} is outside the work area {w:?}");
}
