//! r33k 2: a busy PC (a build, a game, an update) never ends an order. A window that hangs 3, 8 and 20 s while every
//! core is busy is waited for, the person sees whom we wait for, Stop ends the wait at once, and nothing acts twice.

mod common;
use common::*;
use sc_core::result::StepResult;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_APP};

fn hang(w: &TestWindow, secs: usize) {
    unsafe { PostMessageW(Some(HWND(w.handle as *mut _)), WM_APP + 8, WPARAM(secs), LPARAM(0)) }.unwrap();
    std::thread::sleep(Duration::from_millis(100));
}

#[test]
fn a_busy_app_is_waited_for_and_acted_on_once() {
    if no_turn() {
        return;
    }
    let _busy = Busy::start();
    for secs in [3, 8, 20] {
        let w = TestWindow::open(&format!("busy{secs}"), &[]);
        let (mut t, _) = task(&w, 1);
        let told = Arc::new(Mutex::new(vec![]));
        let said = told.clone();
        t.pointing = Some(Box::new(move |_, _, label| said.lock().unwrap().push(label.to_string())));
        hang(&w, secs);
        let start = Instant::now();
        let r = t.step(w.handle, &button("Send"), &press(sent(&w, 1)), &mut |_| true).unwrap();
        let took = start.elapsed();
        println!("TIME hang {secs} s with every core busy: done after {took:?}, told {:?}", told.lock().unwrap());
        assert_eq!(r, CHECKED, "hang {secs} s");
        assert_eq!(w.file("sent.log").as_deref(), Some("sent\n"), "acted once");
        let told = told.lock().unwrap();
        assert!(told.iter().any(|l| l.starts_with("Waiting for ")), "the person saw the wait");
        let still = told.iter().any(|l| l.starts_with("Still waiting for ") && l.ends_with("Stop ends it"));
        assert!(still || secs < 20, "hang {secs} s: {told:?}");
    }
}

#[test]
fn stop_ends_the_wait_at_once_and_nothing_acts_later() {
    if no_turn() {
        return;
    }
    let _busy = Busy::start();
    let w = TestWindow::open("busystop", &[]);
    let (mut t, stop) = task(&w, 1);
    hang(&w, 8);
    let stopped = Arc::new(Mutex::new(None));
    let at = stopped.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(1500));
        *at.lock().unwrap() = Some(Instant::now());
        stop.stop();
    });
    let r = t.step(w.handle, &button("Send"), &press(sent(&w, 1)), &mut |_| true).unwrap();
    let late = stopped.lock().unwrap().map(|s| s.elapsed());
    println!("TIME stop during a wait: answered {late:?} after Stop");
    assert_eq!(r, StepResult::Stopped);
    assert!(late.is_some_and(|l| l < Duration::from_millis(200)), "{late:?}");
    std::thread::sleep(Duration::from_secs(8));
    assert_eq!(w.file("sent.log"), None, "nothing acted when the app woke");
}
