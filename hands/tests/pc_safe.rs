//! r33i: closing never costs the person anything. Our own programs only (copies of testwin under Temp, our own Edge),
//! every order reaches only them.
//! python -I checks/agents.py --turn cargo test -p sc-hands --release --test pc_safe -- --nocapture --test-threads 1
mod common;

use common::own::*;
use sc_core::pc::{Pc, TabTo, What};
use sc_hands::apps::{App, Launch};
use sc_hands::pc::{Index, tab_names};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::WindowsAndMessaging::{IsWindow, IsWindowVisible};

fn shows(w: u64) -> bool {
    unsafe { IsWindowVisible(HWND(w as *mut _)) }.as_bool()
}
fn exists(w: u64) -> bool {
    unsafe { IsWindow(Some(HWND(w as *mut _))) }.as_bool()
}
const FREE: &dyn Fn(u64) -> bool = &|_| false;

/// Point 1: a program that draws its own frame (no caption) and asks to save is asked, never ended.
#[test]
fn a_frameless_window_that_asks_to_save_is_never_killed() {
    if common::no_turn() {
        return;
    }
    let mut own = Own::new("frame");
    let pad = own.program("Framer33");
    let ix = Index::with(vec![app("Framer", &pad)]);
    let dir = own.dir.clone();
    let reach = move |w: u64| mine(&dir, w);
    let (w, pid) = own.run(&pad, "Framer window", &["--frameless", "--asks"]);
    let d = order(close("framer", false), &ix, &reach, FREE);
    assert!(!d.done && d.said.contains("asks to save"), "{d:?}");
    assert!(pid_alive(pid) && shows(w), "the window that asks to save was ended");
}

/// Point 2: a program that ends slowly after its window is gone is answered at once and never ended.
#[test]
fn a_slow_goodbye_is_never_killed() {
    if common::no_turn() {
        return;
    }
    let mut own = Own::new("slow");
    let pad = own.program("Slowbye33");
    let ix = Index::with(vec![app("Slowbye", &pad)]);
    let dir = own.dir.clone();
    let reach = move |w: u64| mine(&dir, w);
    let (_, pid) = own.run(&pad, "Slowbye window", &["--slow-exit"]);
    let t = Instant::now();
    let d = order(close("slowbye", false), &ix, &reach, FREE);
    assert!(d.done && d.said == "Closed Slowbye.", "{d:?}");
    assert!(t.elapsed() < Duration::from_millis(1000), "answered after {:?}", t.elapsed());
    until("it ends by itself", Duration::from_secs(10), || own.said_bye(pid));
}

/// Review r33rb: a program in the tray that answers no when asked to end (work in progress) is never ended.
#[test]
fn a_tray_program_that_says_no_is_never_killed() {
    if common::no_turn() {
        return;
    }
    let mut own = Own::new("refuse");
    let pad = own.program("Refuser33");
    let ix = Index::with(vec![app("Refuser", &pad)]);
    let dir = own.dir.clone();
    let reach = move |w: u64| mine(&dir, w);
    let (_, pid) = own.run(&pad, "Refuser window", &["--tray", "--busy"]);
    let d = order(close("refuser", false), &ix, &reach, FREE);
    assert!(!d.done, "{d:?}");
    assert!(pid_alive(pid), "a program that said no was ended");
}

/// Point 3: force-closing a program ends its window-less helpers, never another program it started.
#[test]
fn closing_a_program_never_ends_what_it_started() {
    if common::no_turn() {
        return;
    }
    let mut own = Own::new("tree");
    let (pad, kid) = (own.program("Parent33"), own.program_in("other", "Kid33"));
    let ix = Index::with(vec![app("Parent", &pad)]);
    let dir = own.dir.clone();
    let reach = move |w: u64| mine(&dir, w);
    let (_, pid) = own.run(&pad, "Parent window", &["--spawn", &kid.to_string_lossy(), "--helper"]);
    let (child, helper) = (own.pid_file("child.pid"), own.pid_file("helper.pid"));
    until("the child's window", Duration::from_secs(5), || alive(&kid));
    let d = order(close("parent", true), &ix, &reach, FREE);
    assert!(d.done, "{d:?}");
    until("parent ended", Duration::from_secs(3), || !pid_alive(pid));
    until("its helper ended", Duration::from_secs(3), || !pid_alive(helper));
    assert!(pid_alive(child), "the program it started was ended");
}

/// Point 4: a program is its own path; a copy of the same name elsewhere is another program.
#[test]
fn a_program_is_its_path_not_every_process_of_its_name() {
    if common::no_turn() {
        return;
    }
    let mut own = Own::new("twin");
    let (a, b) = (own.program_in("a", "Twin33"), own.program_in("b", "Twin33"));
    let ix = Index::with(vec![app("Twin", &a)]);
    let dir = own.dir.clone();
    let reach = move |w: u64| mine(&dir, w);
    let (_, pa) = own.run(&a, "Twin A", &[]);
    let (wb, pb) = own.run(&b, "Twin B", &[]);
    let d = order(close("twin", false), &ix, &reach, FREE);
    assert!(d.done, "{d:?}");
    until("A closed", Duration::from_secs(3), || !pid_alive(pa));
    assert!(pid_alive(pb) && shows(wb), "the other Twin was closed");
}

/// Points 4 and 5: an app inside a host program (a Store app in ApplicationFrameHost, a web app in a browser, a
/// script in python.exe) is its window: closed by window, the host and its other windows stay.
#[test]
fn an_app_in_a_host_closes_by_its_window() {
    if common::no_turn() {
        return;
    }
    let mut own = Own::new("host");
    let host = own.program("Host33");
    let one = App { name: "Sc Room One".into(), launch: Launch::AppId("SC.R33.One".into()), program: None };
    let ix = Index::with(vec![one]);
    let dir = own.dir.clone();
    let reach = move |w: u64| mine(&dir, w);
    let (w1, pid) = own.run(&host, "Room One", &["--aumid", "SC.R33.One", "--second", "Room Two", "SC.R33.Two"]);
    let d = order(close("sc room one", false), &ix, &reach, FREE);
    assert!(d.done && d.said == "Closed Sc Room One.", "{d:?}");
    until("room one closed", Duration::from_secs(2), || !exists(w1));
    assert!(pid_alive(pid), "the host was ended with its other window");
}

/// Review r33rb: a web app (started by chrome_proxy) that is not open never closes a cmd or python window whose title
/// shares its name: a download running there would be lost.
#[test]
fn a_web_app_never_closes_a_host_window_that_shares_its_name() {
    if common::no_turn() {
        return;
    }
    let mut own = Own::new("namesake");
    let py = own.program("python");
    let proxy = own.program("chrome_proxy");
    let tube = App { name: "Sc Tube".into(), launch: Launch::AppId("SC.R33.Tube".into()), program: Some(proxy) };
    let ix = Index::with(vec![tube]);
    let dir = own.dir.clone();
    let reach = move |w: u64| mine(&dir, w);
    let (w, pid) = own.run(&py, "Sc Tube downloader", &[]);
    let d = order(close("sc tube", false), &ix, &reach, FREE);
    assert!(pid_alive(pid) && shows(w), "the python window was closed: {d:?}");
}

/// Review r33rb: "close this" is the window in use, never an always-on-top window that only floats above it.
#[test]
fn this_is_never_a_window_that_only_floats_on_top() {
    if common::no_turn() {
        return;
    }
    let mut own = Own::new("float");
    let (used, pin) = (own.program("Usedr33"), own.program("Pinr33"));
    let ix = Index::with(vec![app("Usedr", &used), app("Pinr", &pin)]);
    let dir = own.dir.clone();
    let reach = move |w: u64| mine(&dir, w);
    let (wp, pp) = own.run(&pin, "Pinr window", &["--top"]);
    let (_, pu) = own.run(&used, "Usedr window", &[]);
    let d = order(Pc::Close { what: What::This, force: false }, &ix, &reach, FREE);
    assert!(d.done, "{d:?}");
    until("the window in use closed", Duration::from_secs(2), || !pid_alive(pu));
    assert!(pid_alive(pp) && shows(wp), "the window on top was closed");
}

/// Point 6: a program with only hidden windows is started again as Start does, so it shows itself.
#[test]
fn a_program_with_only_hidden_windows_shows_itself() {
    if common::no_turn() {
        return;
    }
    let mut own = Own::new("hidden");
    let pad = own.program("Hider33");
    let ix = Index::with(vec![app("Hider", &pad)]);
    let dir = own.dir.clone();
    let reach = move |w: u64| mine(&dir, w);
    let (w, _) = own.run(&pad, "Hider window", &["--hidden", "--single"]);
    let d = order(open("hider"), &ix, &reach, FREE);
    assert!(d.done, "{d:?}");
    until("it showed itself", Duration::from_secs(3), || own.dir.join("shown.txt").exists());
    until("in front", Duration::from_secs(2), || front() == w);
}

/// r42, found in the test room: with the Start menu open, an opened program stayed behind it.
#[test]
fn an_open_start_menu_does_not_keep_the_front() {
    if common::no_turn() {
        return;
    }
    let mut own = Own::new("start");
    let pad = own.program("Behind33");
    let ix = Index::with(vec![app("Behind", &pad)]);
    let (w, _) = own.run(&pad, "Behind window", &[]);
    let dir = own.dir.clone();
    let reach = move |w: u64| mine(&dir, w);
    let start_open = || {
        let exe = sc_hands::pc::exe_of(sc_hands::reader::window_process(front())).unwrap_or_default();
        let name = exe.file_name().unwrap_or_default().to_string_lossy().to_lowercase();
        ["startmenuexperiencehost.exe", "searchhost.exe"].contains(&name.as_str())
    };
    // A PC that just started takes the first press or two for nothing.
    for _ in 0..3 {
        if !start_open() {
            sc_hands::input::keys("win", &|| true).unwrap();
            std::thread::sleep(Duration::from_millis(1500));
        }
    }
    assert!(start_open(), "the Start menu did not open");
    let d = order(open("behind"), &ix, &reach, FREE);
    assert!(d.done && front() == w, "{d:?}");
}

/// Point 10: "close everything but Keeper" with six of our programs; the answer names what stays.
#[test]
fn close_everything_costs_nothing() {
    if common::no_turn() {
        return;
    }
    let mut own = Own::new("all");
    let names = ["Asker33", "Trayer33", "Framer33", "Parent33", "Slowbye33", "Keeper33", "Host33"];
    let exe: Vec<_> = names.iter().map(|n| own.program(n)).collect();
    let kid = own.program_in("other", "Kid33");
    let other = own.dir.join("other").to_string_lossy().to_lowercase();
    let dir = own.dir.clone();
    // The program Parent starts is outside what the order may reach, like the person's Chrome started by Discord.
    let reach = move |w: u64| {
        mine(&dir, w) && !sc_hands::pc::exe_of(sc_hands::reader::window_process(w)).is_some_and(|p| p.starts_with(&other))
    };
    let ix = Index::with(vec![]);
    let (wa, asker) = own.run(&exe[0], "Asker window", &["--asks"]);
    let (_, trayer) = own.run(&exe[1], "Trayer window", &["--tray"]);
    let (_, framer) = own.run(&exe[2], "Framer window", &["--frameless"]);
    let (_, parent) = own.run(&exe[3], "Parent window", &["--spawn", &kid.to_string_lossy()]);
    let (_, slow) = own.run(&exe[4], "Slowbye window", &["--slow-exit"]);
    let (wk, keeper) = own.run(&exe[5], "Keeper window", &[]);
    let (_, host) = own.run(&exe[6], "Room One", &["--aumid", "SC.R33.One", "--second", "Room Two", "SC.R33.Two"]);
    let child = own.pid_file("child.pid");
    until("the child's window", Duration::from_secs(5), || alive(&kid));
    let d = order(Pc::Close { what: What::Everything { but: vec!["keeper".into()] }, force: false }, &ix, &reach, FREE);
    eprintln!("SAID {}", d.said);
    assert!(d.said.contains("Asker") && d.said.contains("Keeper"), "{d:?}");
    assert!(pid_alive(asker) && shows(wa) && pid_alive(keeper) && shows(wk), "a window that stays was ended");
    until("tray program ended", Duration::from_secs(5), || !pid_alive(trayer));
    for (what, pid) in [("frameless", framer), ("parent", parent), ("slow", slow), ("host", host)] {
        until(what, Duration::from_secs(10), || own.said_bye(pid));
    }
    assert!(pid_alive(child), "the program Parent started was ended");
}

/// H5: one window on the Never touch list stays and is named; everything else still closes.
#[test]
fn close_everything_goes_on_past_a_never_touch_window() {
    if common::no_turn() {
        return;
    }
    let mut own = Own::new("never");
    let (secret, plain) = (own.program("Secret33"), own.program("Plain33"));
    let dir = own.dir.clone();
    let reach = move |w: u64| mine(&dir, w);
    let ix = Index::with(vec![]);
    let (ws, secret) = own.run(&secret, "Secret window", &[]);
    let (_, plain) = own.run(&plain, "Plain window", &[]);
    let d = order(Pc::Close { what: What::Everything { but: vec![] }, force: false }, &ix, &reach, &|w| w == ws);
    assert!(d.done && d.said.contains("Secret33 (on your Never touch list)"), "{d:?}");
    until("the other one closed", Duration::from_secs(5), || own.said_bye(plain));
    assert!(pid_alive(secret) && shows(ws), "a window on the Never touch list was closed");
}

/// Point 7: tabs inside a web page (role=tab) are never the browser's tabs; a closed tab is named and checked.
#[test]
fn tabs_are_the_browsers_own() {
    if common::no_turn() {
        return;
    }
    let mut own = Own::new("tabs");
    let edge = OurEdge::start(&mut own, &page("tabs.html"));
    let reach = |x: u64| edge.reach(x);
    let ix = Index::with(vec![]);
    let place = sc_core::pc::Place { browser: Some("edge".into()), ..Default::default() };
    for p in ["form.html", "editor.html"] {
        assert!(order(Pc::Open { what: What::Site(page(p)), place: place.clone() }, &ix, &reach, FREE).done);
    }
    until("three tabs", Duration::from_secs(5), || tab_names(edge.window).len() == 3);
    let tab = |to: TabTo| order(Pc::Tab { to, browser: Some("edge".into()) }, &ix, &reach, FREE);
    let d = tab(TabTo::CloseNamed("zebra".into()));
    std::thread::sleep(Duration::from_millis(600));
    assert!(!d.done && tab_names(edge.window).len() == 3, "a tab of the page closed a browser tab: {d:?}");
    let d = tab(TabTo::CloseNamed("form".into()));
    assert!(d.done && d.said == "Closed Form.", "{d:?}");
    assert!(!tab_names(edge.window).iter().any(|t| t.contains("Form")), "{:?}", tab_names(edge.window));
    let d = tab(TabTo::Close);
    assert!(d.done && d.said.starts_with("Closed "), "{d:?}");
    assert_eq!(tab_names(edge.window).len(), 1);
}

/// Point 8: "close all tabs" closes every window of the browser, checked.
#[test]
fn close_all_tabs_closes_every_window() {
    if common::no_turn() {
        return;
    }
    let mut own = Own::new("alltabs");
    let edge = OurEdge::start(&mut own, &page("form.html"));
    let pids = edge.pids.clone();
    let reach = move |x: u64| pids.contains(&sc_hands::reader::window_process(x));
    let ix = Index::with(vec![]);
    let place = sc_core::pc::Place { browser: Some("edge".into()), ..Default::default() };
    assert!(order(Pc::Open { what: What::Browsers, place }, &ix, &reach, FREE).done);
    let count = || sc_hands::server::windows().iter().filter(|w| reach(w.window)).count();
    until("two windows", Duration::from_secs(5), || count() == 2);
    let d = order(Pc::Tab { to: TabTo::CloseAll, browser: Some("edge".into()) }, &ix, &reach, FREE);
    assert!(d.done, "{d:?}");
    until("no window", Duration::from_secs(3), || count() == 0);
}
