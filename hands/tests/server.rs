//! What Hands itself enforces behind the pipe: modes, picture settings, fresh numbers, instant
//! commands that are not clear, and Stop closing an open question.
mod common;
use common::*;
use sc_core::protocol::*;
use sc_core::session::Control as Stop;
use sc_core::step::{Action, Kind};
use sc_hands::server::Hands;
use std::sync::Arc;
use std::sync::mpsc::channel;
use std::time::Duration;

fn settings(mode: Mode, send_screen: SendScreen) -> Cmd {
    Cmd::Settings(HandsSettings {
        stop_key: String::new(),
        talk_key: String::new(),
        bar_key: String::new(),
        blocked_programs: vec![],
        takeover: true,
        others_input: false,
        undo_in_memory: false,
        mode,
        send_screen,
        pointer_ms: 40,
        limits: Default::default(),
        trust: sc_core::rules::Trust::EachApp,
        folders: vec![],
    })
}

fn hands() -> Hands {
    hands_with(Arc::new(Stop::default()))
}
fn hands_with(stop: Arc<Stop>) -> Hands {
    static DATA: std::sync::Once = std::sync::Once::new();
    // Journals go to a test folder, never to the real one. Set once, before any thread reads it.
    DATA.call_once(|| {
        // Windows reuses process ids: an older run's folder may still hold its task files ("file exists").
        let dir = std::env::temp_dir().join(format!("sc-hands-srv-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        unsafe { std::env::set_var("SC_HANDS_DATA", dir) }
    });
    let (tell, _) = channel();
    Hands::new(stop, tell)
}

fn step(task: &str, window: u64, read: Option<u64>, target: Target) -> Cmd {
    Cmd::Step { task: task.into(), n: 1, read, window, target, action: Act::Do(Action::Select), expect: None }
}

#[test]
fn modes_and_picture_settings_are_enforced_by_hands() {
    if common::no_turn() {
        return;
    }
    let w = TestWindow::open("modes", &[]);
    let mut h = hands();
    h.handle(Cmd::Begin { task: "m".into(), name: "x".into(), max_steps: 5 }).unwrap();
    let target = Target::Control { kind: Kind::CheckBox, name: "Wrap lines".into() };
    for mode in [Mode::Ask, Mode::Guide] {
        h.handle(settings(mode, SendScreen::Never)).unwrap();
        let e = h.handle(step("m", w.handle, None, target.clone())).unwrap_err();
        assert!(e.contains("does not act") || e.contains("instead of acting"), "{e}");
        // The person's own command acts in every mode (refusal audit, row 6), in our window only.
        let r = h.handle(Cmd::Instant { text: "scroll down".into(), window: Some(w.handle) });
        assert!(r.as_ref().err().is_none_or(|e| !e.contains("does not act") && !e.contains("instead of acting")), "{r:?}");
    }
    let shot = |of| Cmd::Shot { of, max_side: 400, png: false };
    assert!(h.handle(shot(Area::Window(w.handle))).unwrap_err().contains("not to send"));
    // Review 8, B1: "Nothing" stops the controls' text too, before anything is read.
    let find = Cmd::Find { window: Some(w.handle), text: "Wrap".into(), kind: None, within: None, max: None };
    for cmd in [Cmd::Read { window: Some(w.handle) }, Cmd::Read { window: None }, find, Cmd::Numbers { show: true }] {
        assert!(h.handle(cmd).unwrap_err().contains("Nothing"));
    }
    h.handle(settings(Mode::Act, SendScreen::Window)).unwrap();
    assert!(h.handle(shot(Area::Screen { monitor: 0 })).unwrap_err().contains("only the window"));
    match h.handle(shot(Area::Window(w.handle))).unwrap() {
        Reply::Shot { window, mime, source, width, .. } => {
            assert_eq!(window, Some(w.handle));
            assert_eq!(mime, "image/jpeg");
            assert!(source[2] > source[0] && width <= 400);
        }
        r => panic!("{r:?}"),
    }
}

/// A number from an older reading is refused, never guessed.
#[test]
fn numbers_from_an_old_reading_are_refused() {
    if common::no_turn() {
        return;
    }
    let w = TestWindow::open("numbers", &[]);
    let mut h = hands();
    h.handle(settings(Mode::Act, SendScreen::Window)).unwrap();
    h.handle(Cmd::Begin { task: "n".into(), name: "x".into(), max_steps: 5 }).unwrap();
    let read = |h: &mut Hands| match h.handle(Cmd::Read { window: Some(w.handle) }).unwrap() {
        Reply::Controls { read, controls, .. } => (read, controls),
        r => panic!("{r:?}"),
    };
    let (first, controls) = read(&mut h);
    let (second, _) = read(&mut h);
    assert_ne!(first, second);
    let n = controls.iter().find(|c| c.name == "Wrap lines").unwrap().n;
    match h.handle(step("n", w.handle, Some(first), Target::Number(n))).unwrap() {
        Reply::Step(sc_core::result::StepResult::Refused(why)) => assert!(why.contains("read again"), "{why}"),
        r => panic!("{r:?}"),
    }
    assert!(matches!(h.handle(step("n", w.handle, None, Target::Number(n))).unwrap(), Reply::Step(_)));
    match h.handle(step("n", w.handle, Some(second), Target::Number(n))).unwrap() {
        // Past the number check; then the rules ask, and nobody answers in a test.
        Reply::Step(r) => assert!(!format!("{r:?}").contains("read again"), "{r:?}"),
        r => panic!("{r:?}"),
    }
}

/// Review 12: what is not clearly an instant command goes to the AI as `Instant(None)`.
/// None of these act, so they are safe while other programs are in front.
#[test]
fn unclear_instant_commands_go_to_the_ai() {
    let mut h = hands();
    // Nothing: "switch to" matches window titles only, and no match goes to the AI.
    h.handle(settings(Mode::Act, SendScreen::Never)).unwrap();
    // A fresh name no window can have: a fixed one turned up in other programs' titles (a terminal showing this file).
    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
    let name = format!("qz{nanos:x}{}", std::process::id());
    assert!(!sc_hands::server::windows().iter().any(|w| w.title.to_lowercase().contains(&name)));
    for text in [
        "open notepad and write a poem".into(),
        "go to youtube.com".into(),
        "click save and then close it".into(),
        "type of music I like".into(),
        format!("open {name}"),
        format!("switch to {name}"),
    ] {
        assert!(matches!(h.handle(Cmd::Instant { text: text.clone(), window: None }), Ok(Reply::Instant(None))), "{text}");
    }
}

/// Review 11: Confirm uses the approval window, and Stop closes it as a no.
#[test]
fn stop_closes_an_open_confirm_as_no() {
    if common::no_turn() {
        return;
    }
    let mut h = hands();
    let closer = std::thread::spawn(|| {
        std::thread::sleep(Duration::from_millis(600));
        sc_hands::approve::close_all();
    });
    let detail = "Write to sheet\u{200B} Budget\u{202E}".to_string();
    let asked = std::time::Instant::now();
    let r = h.handle(Cmd::Confirm { title: "Let Sheets write?".into(), detail }).unwrap();
    closer.join().unwrap();
    assert_eq!(r, Reply::Answer(false));
    assert!(asked.elapsed() < Duration::from_secs(5), "the question was not closed");
}

/// Review 2: a picture is valid only while its window stays where it was.
#[test]
fn a_point_in_a_picture_of_a_moved_window_is_refused() {
    if common::no_turn() {
        return;
    }
    use windows::Win32::UI::WindowsAndMessaging::{SWP_NOACTIVATE, SWP_NOSIZE, SWP_NOZORDER, SetWindowPos};
    let w = TestWindow::open("moved", &[]);
    let mut h = hands();
    h.handle(settings(Mode::Act, SendScreen::Window)).unwrap();
    h.handle(Cmd::Begin { task: "mv".into(), name: "x".into(), max_steps: 5 }).unwrap();
    let Reply::Shot { shot, .. } = h.handle(Cmd::Shot { of: Area::Window(w.handle), max_side: 400, png: false }).unwrap() else {
        panic!()
    };
    let hwnd = windows::Win32::Foundation::HWND(w.handle as *mut _);
    unsafe { SetWindowPos(hwnd, None, 90, 70, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE) }.unwrap();
    let click = Cmd::Step {
        task: "mv".into(),
        n: 1,
        read: None,
        window: w.handle,
        target: Target::Point { shot, x: 5, y: 5 },
        action: Act::Hover,
        expect: None,
    };
    match h.handle(click).unwrap() {
        Reply::Step(sc_core::result::StepResult::Refused(why)) => assert!(why.contains("window moved"), "{why}"),
        r => panic!("{r:?}"),
    }
}

/// Review 2: an ended task can still be found to save as a routine, and routines can be deleted.
#[test]
fn ended_tasks_are_kept_and_routines_can_be_deleted() {
    let mut h = hands();
    h.handle(Cmd::Begin { task: "kept".into(), name: "x".into(), max_steps: 5 }).unwrap();
    assert!(matches!(h.handle(Cmd::End { task: "kept".into(), planned: 0 }).unwrap(), Reply::Ended { .. }));
    let save = |h: &mut Hands| h.handle(Cmd::SaveRoutine { task: "kept".into(), name: "r".into(), keep_texts: false });
    assert!(save(&mut h).unwrap_err().contains("proven"), "the ended task was not found");
    let dir = sc_hands::server::data_dir().join("routines");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("Old one.json"), "{}").unwrap();
    assert_eq!(h.handle(Cmd::DeleteRoutine { name: "Old one".into() }).unwrap(), Reply::Done);
    assert!(!dir.join("Old one.json").exists());
    assert!(h.handle(Cmd::DeleteRoutine { name: "Old one".into() }).is_err());
    assert!(h.handle(Cmd::DeleteRoutine { name: "..\\x".into() }).is_err());
}

/// Job f26: a routine that stops midway says at which step, keeps its task open, and the same Replay goes on
/// from that step in a window found again, never redoing a finished step. Review 9c, #5: also after the person
/// pressed stop; #12: the proof looks in the folder the fixed window saves to.
#[test]
fn a_halted_routine_says_its_step_and_goes_on_from_it() {
    if common::no_turn() {
        return;
    }
    let w = TestWindow::open("f26-teach", &[]);
    let stop = Arc::new(Stop::default());
    let mut h = hands_with(stop.clone());
    // Writing a note is not serious: nobody is asked, so nobody has to answer in a test.
    let Cmd::Settings(mut s) = settings(Mode::Act, SendScreen::Window) else { unreachable!() };
    s.trust = sc_core::rules::Trust::Serious;
    h.handle(Cmd::Settings(s)).unwrap();
    h.handle(Cmd::Begin { task: "f26a".into(), name: "x".into(), max_steps: 5 }).unwrap();
    let at = |kind, name: &str| Target::Control { kind, name: name.into() };
    let act = |h: &mut Hands, n, w: &TestWindow, target, action, expect| {
        let r = h.handle(Cmd::Step { task: "f26a".into(), n, read: None, window: w.handle, target, action, expect }).unwrap();
        assert!(matches!(r, Reply::Step(sc_core::result::StepResult::Seen(_))), "{r:?}");
    };
    let text = "Report at 5";
    act(&mut h, 1, &w, at(Kind::Document, "Body"), Act::Do(Action::SetText(text.into())), Some(write(text).expect));
    act(&mut h, 2, &w, at(Kind::Button, "Save note"), Act::Do(Action::Press), Some(note(&w, text)));
    h.handle(Cmd::End { task: "f26a".into(), planned: 2 }).unwrap();
    let _ = h.handle(Cmd::DeleteRoutine { name: "f26".into() });
    h.handle(Cmd::SaveRoutine { task: "f26a".into(), name: "f26".into(), keep_texts: true }).unwrap();
    // The saved proof looks for the note in the teaching window's folder. That folder stays, and the window the
    // person fixes saves there, so the proof checks the file that window writes.
    let folder = w.folder.clone();
    w.reset();

    // Two Save buttons here: step 1 is done, step 2 is not.
    let odd = TestWindow::open("f26-odd", &["--twice"]);
    h.handle(Cmd::Begin { task: "f26b".into(), name: "f26".into(), max_steps: 5 }).unwrap();
    let replay = |window| Cmd::Replay { task: "f26b".into(), routine: "f26".into(), window, texts: vec![], from: None };
    match h.handle(replay(odd.handle)).unwrap() {
        Reply::Halted { step: 2, why: sc_core::result::StepResult::DidNotHappen(_) } => {}
        r => panic!("{r:?}"),
    }
    // The person pressed stop, then Resume, then fixes it in another window; going on does only step 2 there.
    stop.stop();
    stop.resume();
    let good = TestWindow::open_in("f26-good", folder.clone(), &[]);
    good.set_body(text);
    assert!(!folder.join("note.txt").exists(), "nothing is saved yet");
    assert_eq!(h.handle(replay(good.handle)).unwrap(), Reply::Replayed { last: 2 });
    assert_eq!(good.file("note.txt").as_deref(), Some(text));
    match h.handle(Cmd::End { task: "f26b".into(), planned: 2 }).unwrap() {
        Reply::Ended { receipt, .. } => assert_eq!(receipt.matches("Wrote").count(), 1, "step 1 was done twice:\n{receipt}"),
        r => panic!("{r:?}"),
    }

    // After a restart Hands knows no halted run: a new task begins at step 2 and does only that one.
    let again = TestWindow::open_in("f26-again", folder.clone(), &[]);
    std::fs::remove_file(folder.join("note.txt")).unwrap();
    again.set_body(text);
    h.handle(Cmd::Begin { task: "f26c".into(), name: "f26".into(), max_steps: 5 }).unwrap();
    let from =
        |from| Cmd::Replay { task: "f26c".into(), routine: "f26".into(), window: again.handle, texts: vec![], from: Some(from) };
    assert!(h.handle(from(3)).unwrap_err().contains("no step with that number"));
    assert_eq!(h.handle(from(2)).unwrap(), Reply::Replayed { last: 1 });
    match h.handle(Cmd::End { task: "f26c".into(), planned: 1 }).unwrap() {
        Reply::Ended { receipt, outcome } => {
            assert_eq!(outcome, sc_core::result::Outcome::Done, "{receipt}");
            assert!(!receipt.contains("Wrote"), "step 1 was done again:\n{receipt}");
        }
        r => panic!("{r:?}"),
    }
    drop(w);
}

/// Review 10, #12: a test window that hangs before it says its handle is ended at the limit, not waited for.
#[test]
fn a_test_window_that_hangs_at_start_is_ended() {
    let start = std::time::Instant::now();
    let mut hang = std::process::Command::new("powershell");
    let (_p, line) = common::first_line(hang.args(["-NoProfile", "-Command", "Start-Sleep 20"]), Duration::from_secs(2));
    assert!(line.is_empty() && start.elapsed() < Duration::from_secs(10), "{:?}", start.elapsed());
}

/// Review 19: a task's window list holds neither the person's window nor an unrelated one, so every command sent for
/// it is refused before anything is read or done. Window numbers that do not exist: nothing real is ever touched.
#[test]
fn a_task_never_uses_the_persons_or_an_unrelated_window() {
    // Hands in Act mode: only in a screen turn, though no window it names exists.
    if common::no_turn() {
        return;
    }
    let (person, other) = (0x7ff0_0001_u64, 0x7ff0_0002_u64);
    let mut h = hands();
    h.handle(settings(Mode::Act, SendScreen::Screen)).unwrap();
    let scope = |task: &str, window| Cmd::Scope { task: task.into(), window, reach: Reach::Listed, named: false };
    h.handle(scope("iso", None)).unwrap();
    assert!(h.handle(scope("iso", None)).is_err(), "a list is opened once");
    assert!(h.handle(scope("gone", Some(person))).is_err(), "no such window");
    let inn = |c: Cmd| Cmd::In { task: "iso".into(), ask: Box::new(c) };
    for w in [None, Some(person), Some(other)] {
        assert!(h.handle(inn(Cmd::Read { window: w })).is_err(), "read {w:?}");
        let find = Cmd::Find { window: w, text: "a".into(), kind: None, within: None, max: None };
        assert!(h.handle(inn(find)).is_err(), "find {w:?}");
        for text in ["scroll down", "click 1", "switch to x", "close"] {
            assert!(h.handle(inn(Cmd::Instant { text: text.into(), window: w })).is_err(), "{text} {w:?}");
        }
    }
    for of in [Area::Screen { monitor: 0 }, Area::Window(person), Area::Window(other), Area::Region([0, 0, 1, 1])] {
        assert!(h.handle(inn(Cmd::Shot { of: of.clone(), max_side: 10, png: false })).is_err(), "{of:?}");
    }
    assert!(h.handle(Cmd::In { task: "none".into(), ask: Box::new(Cmd::Read { window: None }) }).is_err(), "no list");
    h.handle(Cmd::Begin { task: "iso".into(), name: "t".into(), max_steps: 3 }).unwrap();
    for window in [person, other] {
        let step =
            Cmd::Step { task: "iso".into(), n: 1, read: None, window, target: Target::Nothing, action: Act::Hover, expect: None };
        assert!(matches!(h.handle(step), Ok(Reply::Step(sc_core::result::StepResult::Refused(_)))), "step in {window}");
        let replay = Cmd::Replay { task: "iso".into(), routine: "x".into(), window, texts: vec![], from: None };
        assert!(h.handle(replay).is_err(), "replay in {window}");
    }
    let _ = h.handle(Cmd::End { task: "iso".into(), planned: 0 });
    assert!(h.handle(inn(Cmd::Read { window: None })).is_err(), "End closes the list");
}

/// H10: Hands reads a text in one window and writes it in another, whole and proven. Neither the answer nor the receipt
/// holds it, and what may not be read is not copied.
#[test]
fn a_value_goes_from_one_window_to_another_without_the_ai() {
    use sc_core::result::StepResult;
    if common::no_turn() {
        return;
    }
    let long: String = (0..1500).map(|i| format!("total{i} ")).collect::<String>() + "end";
    let (from, to) = (TestWindow::open("board", &["--form"]), TestWindow::open("notes", &["--form", "--combo"]));
    // Full access: nobody is here to answer a question.
    let full = |see| match settings(Mode::Act, see) {
        Cmd::Settings(s) => Cmd::Settings(HandsSettings { trust: sc_core::rules::Trust::Full, ..s }),
        c => c,
    };
    let mut h = hands();
    h.handle(full(SendScreen::Window)).unwrap();
    let edit = |name: &str| Target::Control { kind: Kind::Edit, name: name.into() };
    let doc = || Target::Control { kind: Kind::Document, name: "Body".into() };
    let body = |h: &mut Hands, w: &TestWindow| {
        let Reply::Controls { controls, .. } = h.handle(Cmd::Read { window: Some(w.handle) }).unwrap() else { panic!() };
        controls.into_iter().find(|c| c.name == "Body" && c.kind != Kind::Other).unwrap().kind
    };
    // The kind Windows gives a text of many lines differs by version.
    let doc = if body(&mut h, &from) == Kind::Edit { edit("Body") } else { doc() };
    let n = std::cell::Cell::new(0);
    let step = |h: &mut Hands, task: &str, target: Target, action: Act| {
        n.set(n.get() + 1);
        let expect = None;
        match h.handle(Cmd::Step { task: task.into(), n: n.get(), read: None, window: to.handle, target, action, expect }) {
            Ok(Reply::Step(r)) => r,
            r => panic!("{r:?}"),
        }
    };
    let copy = |target: Target, append| Act::Copy { window: from.handle, read: None, target: Box::new(target), append };
    let begin = |h: &mut Hands, task: &str, reach| {
        h.handle(Cmd::Scope { task: task.into(), window: Some(to.handle), reach, named: false }).unwrap();
        h.handle(Cmd::Begin { task: task.into(), name: "copy".into(), max_steps: 20 }).unwrap();
    };
    let value = |h: &mut Hands, name: &str| {
        let Reply::Controls { controls, .. } = h.handle(Cmd::Read { window: Some(to.handle) }).unwrap() else { panic!() };
        controls.into_iter().find(|c| c.name == name && c.kind != Kind::Other).unwrap().value.unwrap_or_default()
    };
    #[track_caller]
    fn proven(r: StepResult) {
        assert_eq!(r, common::CHECKED);
    }
    let refused = |r: StepResult, why: &str| assert!(matches!(&r, StepResult::Refused(w) if w.contains(why)), "{why}: {r:?}");

    // Only the task's own windows are read.
    from.set_body("Secret plan");
    begin(&mut h, "listed", Reach::Listed);
    let r = step(&mut h, "listed", edit("City"), copy(doc.clone(), false));
    assert!(matches!(r, StepResult::Refused(_)), "{r:?}");
    assert_eq!(value(&mut h, "City"), "");
    h.handle(Cmd::End { task: "listed".into(), planned: 0 }).unwrap();

    begin(&mut h, "copy", Reach::Any);
    // Far longer than what a reading shows.
    from.set_body(&long);
    proven(step(&mut h, "copy", doc.clone(), copy(doc.clone(), false)));
    let save = Target::Control { kind: Kind::Button, name: "Save note".into() };
    step(&mut h, "copy", save, Act::Do(Action::Press));
    assert_eq!(to.file("note.txt").as_deref(), Some(long.as_str()));
    // Read now, not as it was before.
    from.set_body("Dhaka");
    proven(step(&mut h, "copy", edit("City"), copy(doc.clone(), false)));
    assert_eq!(value(&mut h, "City"), "Dhaka");
    to.set_body("First line");
    proven(step(&mut h, "copy", doc.clone(), copy(doc.clone(), true)));
    assert_eq!(value(&mut h, "Body").replace("\r\n", "\n").trim_end(), "First line\nDhaka");
    // A drop-down chooses it.
    from.set_body("Small");
    proven(step(&mut h, "copy", Target::Control { kind: Kind::ComboBox, name: "Size".into() }, copy(doc.clone(), false)));
    // An empty source and a password box: said, and nothing is written over.
    refused(step(&mut h, "copy", edit("City"), copy(edit("Phone"), false)), "is empty");
    refused(step(&mut h, "copy", edit("City"), copy(edit("Field"), false)), "password box");
    refused(step(&mut h, "copy", edit("City"), copy(edit("No such box"), false)), "where the text comes from");
    h.handle(full(SendScreen::Never)).unwrap();
    refused(step(&mut h, "copy", edit("City"), copy(doc.clone(), false)), "Nothing");
    h.handle(full(SendScreen::Window)).unwrap();
    assert_eq!(value(&mut h, "City"), "Dhaka");
    let Reply::Ended { receipt, .. } = h.handle(Cmd::End { task: "copy".into(), planned: 5 }).unwrap() else { panic!() };
    assert!(receipt.contains("copied Body from SC test board to City in SC test notes"), "{receipt}");
    assert!(!receipt.contains("Dhaka") && !receipt.contains("total1"), "{receipt}");
}

/// r33m 1: "show numbers" puts labels on the window, "click N" uses that same reading, and a control that moved
/// since gets new numbers instead of a click.
#[test]
fn show_numbers_then_click_one() {
    if common::no_turn() {
        return;
    }
    use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
    use windows::Win32::UI::WindowsAndMessaging::*;
    let w = TestWindow::open("shown-numbers", &[]);
    w.reset();
    let (tell, heard) = channel();
    let mut h = Hands::new(Arc::new(Stop::default()), tell);
    // Full access: the step may bring testwin to the front without the question nobody answers in a test.
    let Cmd::Settings(mut full) = settings(Mode::Act, SendScreen::Window) else { unreachable!() };
    full.trust = sc_core::rules::Trust::Full;
    h.handle(Cmd::Settings(full)).unwrap();
    let Reply::Controls { controls, .. } = h.handle(Cmd::Read { window: Some(w.handle) }).unwrap() else { panic!() };
    let n = controls.iter().find(|c| c.name == "Wrap lines").unwrap().n;
    let say = |h: &mut Hands, text: &str| match h.handle(Cmd::Instant { text: text.into(), window: Some(w.handle) }) {
        Ok(Reply::Instant(Some(t))) => t,
        r => panic!("{text}: {r:?}"),
    };
    assert!(say(&mut h, "show numbers").contains("click"));
    let marks = loop {
        if let Event::Numbers { marks } = heard.recv_timeout(Duration::from_secs(2)).unwrap() {
            break marks;
        }
    };
    assert!(!marks.is_empty() && marks.len() <= 48 && marks.iter().any(|m| m.0 == n), "{marks:?}");
    say(&mut h, &format!("click {n}"));
    let checked = || unsafe { SendDlgItemMessageW(HWND(w.handle as *mut _), 210, BM_GETCHECK, WPARAM(0), LPARAM(0)).0 };
    assert_eq!(checked(), 1, "the switch it numbered was pressed");

    say(&mut h, "show numbers");
    let hw = HWND(w.handle as *mut _);
    let mut r = windows::Win32::Foundation::RECT::default();
    unsafe { GetWindowRect(hw, &mut r).unwrap() };
    unsafe { SetWindowPos(hw, None, r.left + 60, r.top + 40, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE).unwrap() };
    std::thread::sleep(Duration::from_millis(150));
    let told = say(&mut h, &format!("click {n}"));
    assert!(told.contains("moved or changed"), "{told}");
    assert_eq!(checked(), 1, "nothing was clicked");
}

/// An Edge of our own with one of our pages, once a window with that title is there.
fn edge_with(own: &mut own::Own, page: &str, title: &str) -> u64 {
    let edge = std::process::Command::new(own::EDGE)
        .arg(format!("--user-data-dir={}", own.dir.join("edge").display()))
        .args(["--edge-skip-compat-layer-relaunch", "--no-first-run", "--no-default-browser-check", "--disable-sync"])
        .args(["--allow-browser-signin=false", "--disable-features=msImplicitSignin", "--new-window", &own::page(page)])
        .spawn()
        .unwrap();
    let pid = edge.id();
    own.kids.push(edge);
    let mut edge = 0;
    own::until("our Edge window", Duration::from_secs(20), || {
        let all = sc_hands::server::windows();
        edge = all
            .iter()
            .find(|w| w.title.starts_with(title) && sc_hands::reader::window_process(w.window) == pid)
            .map_or(0, |w| w.window);
        edge != 0
    });
    edge
}

/// r42: a page that shows nothing yet is said to be so; read again once its text is there, the note is gone.
#[test]
fn a_page_still_empty_is_said_to_be_so_until_its_text_is_there() {
    if common::no_turn() {
        return;
    }
    let mut h = hands();
    h.handle(settings(Mode::Act, SendScreen::Window)).unwrap();
    let mut own = own::Own::new("empty-page");
    let edge = edge_with(&mut own, "late.html", "Late");
    let mut read = || {
        let Reply::Controls { controls, .. } = h.handle(Cmd::Read { window: Some(edge) }).unwrap() else { panic!() };
        let has = |what: &str| controls.iter().any(|c| c.name.contains(what));
        (has("shows nothing I can read yet"), has("Blue kettle"))
    };
    assert_eq!(read(), (true, false), "at once");
    std::thread::sleep(Duration::from_secs(4));
    assert_eq!(read(), (false, true), "after its text came");
}

/// r40b: an Edge that starts behind another window takes itself for hidden, and stays so when that window goes away: it
/// draws and describes no page. An order's reading then held Edge's own buttons only.
#[test]
fn a_page_opened_behind_a_window_is_read_once_it_is_in_sight() {
    use sc_hands::reader::root_at;
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::{
        GetSystemMetrics, HWND_TOPMOST, SM_CXSCREEN, SM_CYSCREEN, SW_HIDE, SWP_NOACTIVATE, SetWindowPos, ShowWindow,
    };
    if common::no_turn() {
        return;
    }
    let mut h = hands();
    h.handle(settings(Mode::Act, SendScreen::Window)).unwrap();
    let mut own = own::Own::new("late-page");
    let cover = TestWindow::open("late-page", &["--front"]);
    let over = HWND(cover.handle as *mut _);
    let (wide, high) = unsafe { (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN)) };
    unsafe { SetWindowPos(over, Some(HWND_TOPMOST), 0, 0, wide, high, SWP_NOACTIVATE) }.unwrap();
    let edge = edge_with(&mut own, "form.html", "Form");
    let mut page = || {
        let Reply::Controls { controls, .. } = h.handle(Cmd::Read { window: Some(edge) }).unwrap() else { panic!() };
        controls.iter().any(|c| c.kind == Kind::Edit && c.name == "Full name")
    };
    assert!(!page(), "the window was not covered, so this proves nothing");
    let _ = unsafe { ShowWindow(over, SW_HIDE) };
    std::thread::sleep(Duration::from_secs(1));
    let a = sc_hands::server::windows().iter().find(|w| w.window == edge).unwrap().area;
    assert_eq!(root_at([(a[0] + a[2]) / 2, (a[1] + a[3]) / 2]), edge, "not in sight");
    assert!(page(), "in sight, but read without its page");
}
