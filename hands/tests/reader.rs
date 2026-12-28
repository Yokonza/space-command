mod common;
use common::TestWindow;
use sc_core::step::Kind;
use sc_hands::reader::{MAX_STUCK, Place, ReadError, Reader};
use std::time::{Duration, Instant};

const LIMIT: Duration = Duration::from_secs(3);

#[test]
fn reads_the_right_controls() {
    if common::no_turn() {
        return;
    }
    let w = TestWindow::open("read", &[]);
    let mut r = Reader::new();
    let all = r.read(w.handle, LIMIT).unwrap();
    let get = |k, n: &str| {
        all.iter().find(|c| c.seen.kind == k && c.seen.name == n).unwrap_or_else(|| {
            panic!("{n} missing in {:#?}", all.iter().map(|c| (c.seen.kind, &c.seen.name)).collect::<Vec<_>>())
        })
    };

    let body = get(Kind::Document, "Body");
    assert!(body.can_write && body.enabled && !body.seen.password);
    assert!(body.seen.program.ends_with("testwin.exe"));
    assert!(!body.seen.administrator);
    assert_eq!(body.seen.window_title, "SC test read");
    assert!(!body.seen.runtime_id.is_empty());
    assert!(body.area.right - body.area.left >= 500, "{:?}", body.area);
    assert!(get(Kind::Edit, "Field").seen.password, "password fields must be recognised");
    assert!(get(Kind::Button, "Send").can_press);
    assert_eq!(get(Kind::CheckBox, "Wrap lines").on, Some(false));
    assert!(!all.iter().any(|c| c.seen.name == "Hidden"), "hidden controls must not be listed");
    get(Kind::ListItem, "Row 0");
    assert!(!all.iter().any(|c| c.seen.name == "Row 49"), "rows out of sight must not be listed");
}

/// Review 7 #1: a tab says whether it is the one shown, so a task can tell its page from another.
#[test]
fn a_tab_says_whether_it_is_shown() {
    if common::no_turn() {
        return;
    }
    let w = TestWindow::open("tabs", &["--tabs"]);
    let all = Reader::new().read(w.handle, LIMIT).unwrap();
    let tab = |n: &str| all.iter().find(|c| c.seen.kind == Kind::Tab && c.seen.name == n).map(|c| c.on);
    assert_eq!((tab("Orders"), tab("Mail")), (Some(Some(true)), Some(Some(false))));
}

#[test]
fn never_guesses_between_two() {
    if common::no_turn() {
        return;
    }
    let w = TestWindow::open("two", &[]);
    let mut r = Reader::new();
    let find = |r: &mut Reader, n: &str| r.find(w.handle, &Place::named(Kind::Button, n), LIMIT).map(|c| c.seen.name);
    assert_eq!(find(&mut r, "Copy me"), Err(ReadError::Several(2)));
    assert_eq!(find(&mut r, "Nothing"), Err(ReadError::NotFound));
    assert_eq!(find(&mut r, "Bold"), Ok("Bold".into()));
}

/// SC05: all 200 similar controls can be reached.
#[test]
fn two_hundred_controls() {
    if common::no_turn() {
        return;
    }
    let w = TestWindow::open("many", &["--many", "200"]);
    let mut r = Reader::new();
    let all = r.read(w.handle, LIMIT).unwrap();
    for i in 0..200 {
        assert_eq!(all.iter().filter(|c| c.seen.name == format!("Item {i}")).count(), 1, "Item {i}");
    }
}

/// No more than three workers may be stuck in apps that do not answer.
#[test]
fn refuses_when_too_many_reads_are_stuck() {
    if common::no_turn() {
        return;
    }
    let (w, other) = (TestWindow::open("stuck", &[]), TestWindow::open("unstuck", &[]));
    let mut r = Reader::new();
    w.freeze();
    for _ in 0..MAX_STUCK {
        assert_eq!(r.read(w.handle, Duration::from_millis(50)).map(|c| c.len()), Err(ReadError::Frozen));
    }
    let got = r.read(other.handle, LIMIT).map(|c| c.len());
    assert!(matches!(&got, Err(ReadError::Windows(why)) if why.contains("stuck")), "{got:?}");
    // Closing the frozen window frees the workers, and reading works again.
    drop(w);
    let t = Instant::now();
    while r.read(other.handle, LIMIT).is_err() {
        assert!(t.elapsed() < Duration::from_secs(5), "reading never came back");
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// B6: a frozen app must not block us, and other windows still work.
#[test]
fn a_frozen_app_does_not_block() {
    if common::no_turn() {
        return;
    }
    let (w, other) = (TestWindow::open("frozen", &[]), TestWindow::open("awake", &[]));
    let mut r = Reader::new();
    r.read(w.handle, LIMIT).unwrap();
    w.freeze();
    let t = Instant::now();
    let got = r.read(w.handle, Duration::from_millis(300)).map(|c| c.len());
    let took = t.elapsed();
    assert_eq!(got, Err(ReadError::Frozen));
    assert!(took < Duration::from_millis(400), "{took:?}");
    let t = Instant::now();
    assert!(r.read(other.handle, LIMIT).is_ok());
    println!("frozen app given up after {took:?}; next window read in {:?}", t.elapsed());
    // Closing the window frees the trapped worker, so the reader can wait for it.
    drop(w);
    drop(r);
}

#[test]
fn a_closed_window_is_gone() {
    if common::no_turn() {
        return;
    }
    let w = TestWindow::open("gone", &[]);
    let h = w.handle;
    drop(w);
    assert_eq!(Reader::new().read(h, LIMIT).map(|c| c.len()), Err(ReadError::Gone));
}

/// Found by repeating the tests: starting several readers together sometimes failed.
#[test]
fn many_readers_can_start_together() {
    if common::no_turn() {
        return;
    }
    let w = TestWindow::open("together", &[]);
    for _ in 0..40 {
        let all: Vec<_> = (0..6)
            .map(|_| {
                std::thread::spawn({
                    let h = w.handle;
                    move || Reader::new().read(h, LIMIT).map(|c| c.len())
                })
            })
            .collect();
        for t in all {
            let got = t.join().unwrap();
            assert!(got.is_ok(), "{got:?}");
        }
    }
}

/// Found by repeating the tests: a program closing with a trapped worker could hang forever.
#[test]
fn closes_even_with_a_trapped_worker() {
    if common::no_turn() {
        return;
    }
    let w = TestWindow::open("trapped", &[]);
    w.freeze();
    let program = std::path::Path::new(env!("CARGO_BIN_EXE_testwin")).with_file_name("examples").join("exit_trapped.exe");
    let mut p = std::process::Command::new(program).arg(w.handle.to_string()).spawn().unwrap();
    let t = Instant::now();
    let code = loop {
        if let Some(s) = p.try_wait().unwrap() {
            break s.code();
        }
        if t.elapsed() > Duration::from_secs(2) {
            p.kill().unwrap();
            panic!("did not close");
        }
        std::thread::sleep(Duration::from_millis(5));
    };
    assert_eq!(code, Some(7));
}

/// An open menu is its own pop-up window (Explorer's View menu, a classic menu): reading the window lists its items
/// (unseen board: "Tiles isn't in the view options here").
// shortcut: pressing a classic (Win32) menu item is not proven yet; Explorer's menu items have a press call.
#[test]
fn an_open_menu_is_read_with_its_window() {
    use sc_core::step::{Action, Expect, Step};
    if common::no_turn() {
        return;
    }
    let w = TestWindow::open("menu", &["--menu"]);
    let (mut t, _) = common::task(&w, 1);
    t.step(w.handle, &common::button("View"), &Step { action: Action::Press, expect: Expect::Nothing }, &mut |_| true).unwrap();
    let mut r = Reader::new();
    let until = Instant::now() + LIMIT;
    let tiles = loop {
        let all = r.read(w.handle, LIMIT).unwrap();
        if let Some(c) = all.into_iter().find(|c| c.seen.name == "Tiles") {
            break c;
        }
        assert!(Instant::now() < until, "the menu's items were not read");
        std::thread::sleep(Duration::from_millis(100));
    };
    assert_eq!(tiles.seen.kind, Kind::MenuItem);
    assert_eq!(tiles.seen.window, w.handle, "a menu's items belong to the app's window");
}
