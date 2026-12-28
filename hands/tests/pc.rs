//! PC orders (r33b) on our own programs only: copies of testwin under Temp with names nobody else uses, and Edge
//! with its own data folder, stopped by PID. Every order reaches only those windows. Times: 20 runs each.
//! python -I checks/agents.py --turn cargo test -p sc-hands --release --test pc -- --nocapture --test-threads 1
mod common;

use common::own::*;
use sc_core::pc::{Pc, Place, TabTo, What, WindowTo};
use sc_hands::pc::{Index, tab_names};
use sc_hands::reader::window_process;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::WindowsAndMessaging::*;

#[test]
fn programs_open_to_front_start_and_close() {
    if common::no_turn() {
        return;
    }
    let mut own = Own::new("open");
    let (pad, back) = (own.program("Padr33b"), own.program("Backr33b"));
    let ix = Index::with(vec![app("Padr Notes 2025", &pad), app("Padr Notes 2026", &pad), app("Backr", &back)]);
    let dir = own.dir.clone();
    let reach = move |w: u64| mine(&dir, w);
    let free = |_: u64| false;

    // Not running: "Opening" at once, the window checked after.
    let t = Instant::now();
    let d = order(open("padr notes"), &ix, &reach, &free);
    let said = t.elapsed();
    assert!(d.done && d.said.starts_with("Opening Padr Notes 2026"), "{d:?}");
    assert!(sc_hands::pc::came(&app("Padr Notes 2026", &pad), Duration::from_secs(5)), "its window came");
    eprintln!("TIME start answer: {} ms", said.as_millis());

    // Running behind another window, or minimized: in front. (Only hidden: started again, `pc_safe`.)
    own.start(&back, &[]);
    let mut times = vec![];
    for i in 0..20 {
        assert!(order(open("backr"), &ix, &reach, &free).done);
        let pad_w = sc_hands::pc::running_window(&app("p", &pad)).expect("pad window");
        if i % 2 == 1 {
            let _ = unsafe { ShowWindow(HWND(pad_w as *mut _), SW_MINIMIZE) };
        }
        let t = Instant::now();
        let d = order(open("Padr Notes"), &ix, &reach, &free);
        times.push(t.elapsed());
        assert!(d.done, "{d:?}");
        let class = |w: u64| {
            let mut b = [0u16; 64];
            let n = unsafe { GetClassNameW(HWND(w as *mut _), &mut b) } as usize;
            String::from_utf16_lossy(&b[..n])
        };
        assert_eq!(front(), pad_w, "run {i}: {d:?}, front is {}, pad is {}", class(front()), class(pad_w));
    }
    report("running to front", times, Duration::from_millis(300));

    // Close: started, then closed and checked, 20 times.
    let mut times = vec![];
    for i in 0..20 {
        if !alive(&pad) {
            assert!(order(open("padr notes"), &ix, &reach, &free).done);
            assert!(sc_hands::pc::came(&app("p", &pad), Duration::from_secs(5)));
        }
        let t = Instant::now();
        let d = order(close("padr notes", false), &ix, &reach, &free);
        times.push(t.elapsed());
        assert!(d.done && d.said == "Closed Padr Notes 2026.", "run {i}: {d:?}");
        assert!(!alive(&pad), "run {i}: still running");
    }
    report("close", times, Duration::from_millis(500));
    let d = order(close("padr notes", false), &ix, &reach, &free);
    assert_eq!(d.said, "Padr Notes 2026 is not open.");
}

#[test]
fn tray_save_never_touch_this_and_everything() {
    if common::no_turn() {
        return;
    }
    let mut own = Own::new("close");
    let (pad, back) = (own.program("Padr33c"), own.program("Backr33c"));
    let ix = Index::with(vec![app("Padr", &pad), app("Backr", &back)]);
    let dir = own.dir.clone();
    let reach = move |w: u64| mine(&dir, w);
    let free = |_: u64| false;

    use sc_hands::journal_undo::Undo;
    // Goes to the tray on close, like Discord: that is not closed, so its processes end. r33x: "undo that" starts it.
    own.start(&pad, &["--tray"]);
    let (d, b) = order_back(close("padr", false), &ix, &reach, &free);
    assert!(d.done && !alive(&pad), "{d:?}");
    assert!(matches!(&b, Some((w, Undo::Reopen { program })) if w == "closed Padr" && program.ends_with("padr33c.exe")), "{b:?}");

    // Asks to save: it stays, and the answer says so, and nothing is put on the stack; `force` ends it: Cannot.
    own.start(&pad, &["--asks"]);
    let (d, b) = order_back(close("padr", false), &ix, &reach, &free);
    assert!(!d.done && d.said.contains("asks to save") && alive(&pad) && b.is_none(), "{d:?} {b:?}");
    let (d, b) = order_back(close("padr", true), &ix, &reach, &free);
    assert!(d.done && !alive(&pad) && matches!(b, Some((_, Undo::Cannot))), "{d:?} {b:?}");

    // On the Never touch list: left alone.
    own.start(&pad, &[]);
    let d = order(close("padr", false), &ix, &reach, &|_| true);
    assert!(!d.done && d.said.contains("Never touch") && alive(&pad), "{d:?}");

    // "This": the person's window in front.
    let f = front();
    let d = order(open("padr"), &ix, &reach, &free);
    let chosen = sc_hands::pc::running_window(&app("p", &pad));
    let (pf, _) = (sc_hands::pc::exe_of(window_process(f)), 0);
    assert!(d.done, "{d:?} front before {f} {pf:?}, chosen {chosen:?}, front now {}", front());
    let d = order(Pc::Close { what: What::This, force: false }, &ix, &reach, &free);
    assert!(d.done, "{d:?}");
    until("padr closed", Duration::from_secs(2), || !alive(&pad));

    // Windows: largest, left half.
    let w = own.start(&pad, &[]);
    let (d, b) = order_back(Pc::Window { what: What::App("padr".into()), to: WindowTo::Largest }, &ix, &reach, &free);
    assert!(d.done && unsafe { IsZoomed(HWND(w as *mut _)) }.as_bool(), "{d:?}");
    // r33x: "undo that" puts it back as it was.
    let Some((_, Undo::Placed { window, show, rect, .. })) = b else { panic!("{b:?}") };
    assert!(sc_hands::pc::put_back(window, show, rect) && !unsafe { IsZoomed(HWND(w as *mut _)) }.as_bool());
    let d = order(Pc::Window { what: What::App("padr".into()), to: WindowTo::Left }, &ix, &reach, &free);
    assert!(d.done && !unsafe { IsZoomed(HWND(w as *mut _)) }.as_bool(), "{d:?}");

    // Everything but Backr: Padr closes, Backr stays.
    own.start(&back, &[]);
    let (d, b) = order_back(Pc::Close { what: What::Everything { but: vec!["backr".into()] }, force: false }, &ix, &reach, &free);
    assert!(d.done && !alive(&pad) && alive(&back), "{d:?}");
    assert!(matches!(&b, Some((_, Undo::Reopen { .. } | Undo::Many(_)))), "one entry for everything: {b:?}");
}

#[test]
fn sites_and_tabs_in_our_own_edge() {
    if common::no_turn() {
        return;
    }
    let mut own = Own::new("edge");
    let edge = OurEdge::start(&mut own, &page("form.html"));
    let reach = |x: u64| edge.reach(x);
    let free = |_: u64| false;
    let ix = Index::with(vec![]);
    let w = edge.window;
    let edge_place = Place { browser: Some("edge".into()), ..Default::default() };
    let tabs = |n: usize| tab_names(w).len() == n;

    let mut times = vec![];
    for i in 0..20 {
        let n = tab_names(w).len();
        let t = Instant::now();
        let d = order(Pc::Open { what: What::Site(page("editor.html")), place: edge_place.clone() }, &ix, &reach, &free);
        assert!(d.done, "{d:?}");
        until("the new tab", Duration::from_secs(5), || tabs(n + 1));
        times.push(t.elapsed());
        assert!(d.said.contains("Microsoft Edge"), "run {i}: {d:?}");
    }
    report("site in an open browser", times, Duration::from_millis(700));

    let tab = |to: TabTo| order(Pc::Tab { to, browser: Some("edge".into()) }, &ix, &reach, &free);
    // Closed and checked: the answer comes when that very tab is gone from the browser's own tab list.
    let mut times = vec![];
    for _ in 0..20 {
        let n = tab_names(w).len();
        let t = Instant::now();
        let d = tab(TabTo::Close);
        times.push(t.elapsed());
        assert!(d.done && d.said.starts_with("Closed "), "{d:?}");
        assert_eq!(tab_names(w).len(), n - 1);
    }
    report("tab closed and checked", times, Duration::from_millis(500));

    let n = tab_names(w).len();
    let d = tab(TabTo::Reopen);
    assert!(d.done && tabs(n + 1), "{d:?}: {:?}", tab_names(w));
    assert!(tab(TabTo::New).done);
    until("new tab", Duration::from_secs(2), || tabs(n + 2));
    let d = tab(TabTo::Named("form".into()));
    assert!(d.done, "{d:?}");
    let d = tab(TabTo::CloseNamed("editor".into()));
    assert!(d.done, "{d:?}");
    until("editor closed", Duration::from_secs(2), || tabs(n + 1));
    assert!(tab(TabTo::CloseOthers).done);
    until("one tab left", Duration::from_secs(3), || tabs(1));

    // r33q: "in the browser I have open": a new tab in this very window, its own data folder and profile.
    let here = Place { profile: Some("here".into()), ..Default::default() };
    for _ in 0..2 {
        let n = tab_names(w).len();
        let d = order(Pc::Open { what: What::Site(page("editor.html")), place: here.clone() }, &ix, &reach, &free);
        assert!(d.done, "{d:?}");
        until("a tab in the open window", Duration::from_secs(5), || tabs(n + 1));
    }
    // r33q: every tab but the one named; a name no tab has closes nothing.
    let d = tab(TabTo::CloseAllBut("nothing like this".into()));
    assert!(!d.done && tabs(3), "{d:?}");
    // The tab kept by "close other tabs" above is the new tab; the two Editor tabs go.
    let d = tab(TabTo::CloseAllBut("new tab".into()));
    assert!(d.done && d.said.contains("Closed 2 tabs"), "{d:?}");
    until("only the new tab left", Duration::from_secs(3), || tabs(1));
    assert!(tab_names(w)[0].to_lowercase().contains("new tab"), "{:?}", tab_names(w));

    // A new window in the last profile, never Guest; then every browser closes, gracefully.
    let d = order(Pc::Open { what: What::Browsers, place: edge_place }, &ix, &reach, &free);
    assert!(d.done && !d.said.contains("Guest"), "{d:?}");
    std::thread::sleep(Duration::from_millis(800));
    let d = order(Pc::Close { what: What::Browsers, force: false }, &ix, &reach, &free);
    assert!(d.done, "{d:?}");
}

/// r35a: tabs by place and words, and private and new windows, in our own Edge.
#[test]
fn tab_sets_and_private_windows_in_our_own_edge() {
    use sc_core::pc::TabPick::*;
    if common::no_turn() {
        return;
    }
    let mut own = Own::new("edge35");
    let edge = OurEdge::start(&mut own, &page("form.html"));
    let reach = |x: u64| edge.reach(x);
    let free = |_: u64| false;
    let ix = Index::with(vec![]);
    let w = edge.window;
    let at = |private: bool, window: bool| Place { browser: Some("edge".into()), private, window, ..Default::default() };
    let open = |p: &str, place: Place| order(Pc::Open { what: What::Site(page(p)), place }, &ix, &reach, &free);
    let names = || tab_names(w).iter().map(|n| n.split(" - ").next().unwrap_or("").to_string()).collect::<Vec<_>>();
    let shows = |want: &[&str]| names() == want;
    let tab = |to: TabTo| order(Pc::Tab { to, browser: Some("edge".into()) }, &ix, &reach, &free);
    let shut = |keep: bool, tabs: Vec<sc_core::pc::TabPick>| tab(TabTo::Shut { keep, tabs });
    for p in ["editor.html", "mail.html", "shop.html", "table.html"] {
        let n = tab_names(w).len();
        assert!(open(p, at(false, false)).done);
        until("the new tab", Duration::from_secs(5), || tab_names(w).len() == n + 1);
    }
    until("five tabs", Duration::from_secs(5), || shows(&["Form", "Editor", "Mail", "Shop", "Table"]));

    let d = shut(false, vec![At(2)]);
    assert!(d.done && d.said == "Closed 1 tab.", "{d:?}");
    until("tab 2 gone", Duration::from_secs(3), || shows(&["Form", "Mail", "Shop", "Table"]));

    assert!(tab(TabTo::At(2)).done);
    std::thread::sleep(Duration::from_millis(300));
    let d = shut(false, vec![Right]);
    assert!(d.done && d.said == "Closed 2 tabs.", "{d:?}");
    until("the tabs right of Mail gone", Duration::from_secs(3), || shows(&["Form", "Mail"]));

    for p in ["shop.html", "table.html"] {
        let n = tab_names(w).len();
        assert!(open(p, at(false, false)).done);
        until("the new tab", Duration::from_secs(5), || tab_names(w).len() == n + 1);
    }
    let d = shut(false, vec![Named("nothing like this".into())]);
    assert!(!d.done && d.said.contains("closed nothing") && tab_names(w).len() == 4, "{d:?}");
    // "close all tabs except this and the mail": Table is in front.
    let d = shut(true, vec![This, Named("mail".into())]);
    assert!(d.done && d.said == "Closed 2 tabs.", "{d:?}");
    until("this and the mail kept", Duration::from_secs(3), || shows(&["Mail", "Table"]));

    // r35m: "close the last two tabs": each by its element, checked; more than are open closes nothing.
    for p in ["shop.html", "editor.html"] {
        let n = tab_names(w).len();
        assert!(open(p, at(false, false)).done);
        until("the new tab", Duration::from_secs(5), || tab_names(w).len() == n + 1);
    }
    let d = shut(false, vec![End(2)]);
    assert!(d.done && d.said == "Closed 2 tabs.", "{d:?}");
    until("the last two gone", Duration::from_secs(3), || shows(&["Mail", "Table"]));
    let d = shut(false, vec![End(3)]);
    assert!(!d.done && d.said.contains("closed nothing") && tab_names(w).len() == 2, "{d:?}");

    // Private, then a new window: each a window of its own.
    let ours = || sc_hands::server::windows().into_iter().filter(|x| edge.reach(x.window)).collect::<Vec<_>>();
    let before = ours().len();
    let d = open("editor.html", at(true, false));
    assert!(d.done && d.said.contains("InPrivate"), "{d:?}");
    until("an InPrivate window", Duration::from_secs(10), || ours().iter().any(|x| x.title.contains("InPrivate")));
    // r35m: "open it here in a private window": a private window too, never a tab of the window in front.
    let private_here = Place { profile: Some("here".into()), ..at(true, false) };
    let d = open("table.html", private_here);
    assert!(d.done && d.said.contains("InPrivate"), "{d:?}");
    let private_table = || {
        let p = ours().into_iter().filter(|x| x.title.contains("InPrivate"));
        p.into_iter().any(|x| tab_names(x.window).iter().any(|t| t.starts_with("Table")))
    };
    until("the page in an InPrivate window", Duration::from_secs(10), private_table);
    assert_eq!(tab_names(w).len(), 2, "no tab in the normal window");
    let d = open("shop.html", at(false, true));
    assert!(d.done && d.said.contains("new window"), "{d:?}");
    until("a new window", Duration::from_secs(10), || ours().len() >= before + 2);
    assert_eq!(tab_names(w).len(), 2, "the first window kept its tabs");
}
