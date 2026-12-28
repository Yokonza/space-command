mod common;
use common::*;
use sc_core::result::{Outcome, Proof, StepResult};
use sc_core::rules::Asked;
use sc_core::step::{Action, Expect, Kind, Step};
use sc_hands::reader::{Place, Reader, Where};
use std::time::{Duration, Instant};

#[test]
fn writes_saves_and_proves_it() {
    if common::no_turn() {
        return;
    }
    let w = TestWindow::open("save", &[]);
    let (mut t, _) = task(&w, 2);
    let text = "Hello, বাংলা, 😀 \"quotes\"\nsecond line\n\ttab";
    let mut asked = 0;
    let mut yes = |_: &_| {
        asked += 1;
        true
    };
    assert_eq!(t.step(w.handle, &body(), &write(text), &mut yes).unwrap(), CHECKED);
    assert_eq!(t.step(w.handle, &button("Save note"), &press(note(&w, text)), &mut yes).unwrap(), CHECKED);
    assert_eq!(w.file("note.txt").unwrap(), text);
    assert_eq!(w.body_lines(), 3, "the app itself must see three lines");
    assert_eq!(t.outcome(), Outcome::Done);
    assert_eq!(asked, 2, "editing and pressing are two different permissions");
    assert!(!t.receipt().contains("Hello"), "{}", t.receipt());
    println!("{}", t.receipt());
}

/// Phase 0, question 3: 1,000 characters exact, 30 of 30.
#[test]
fn a_thousand_characters_arrive_exactly() {
    if common::no_turn() {
        return;
    }
    let w = TestWindow::open("long", &[]);
    let (mut t, _) = task(&w, 30);
    for i in 0..30usize {
        let pick = |c: usize| char::from_u32([0x61, 0x995, 0x1F600][(c + i) % 3] + (c % 20) as u32).unwrap();
        let text: String = (0..1000).map(pick).collect();
        assert_eq!(t.step(w.handle, &body(), &write(&text), &mut |_| true).unwrap(), CHECKED, "round {i}");
    }
    assert_eq!(t.outcome(), Outcome::Done);
}

/// The heart of the product: an app that says "Saved" without saving.
#[test]
fn a_lying_app_is_never_called_done() {
    if common::no_turn() {
        return;
    }
    let w = TestWindow::open("lie", &[]);
    let (mut t, _) = task(&w, 1);
    let r = t.step(w.handle, &button("Save broken"), &press(note(&w, "")), &mut |_| true).unwrap();
    assert!(matches!(r, StepResult::Unknown(_)), "{r:?}");
    assert_eq!(t.outcome(), Outcome::Unknown);
    assert!(!t.look_again().unwrap());
    // Nothing else may run on top of an unknown step.
    let r = t.step(w.handle, &body(), &write("x"), &mut |_| true).unwrap();
    assert!(matches!(r, StepResult::Refused(_)), "{r:?}");
}

#[test]
fn a_sign_on_screen_is_a_change_and_no_checked_result() {
    if common::no_turn() {
        return;
    }
    let w = TestWindow::open("weak", &[]);
    let (mut t, _) = task(&w, 1);
    let r = t.step(w.handle, &button("Save broken"), &press(shows("Saved")), &mut |_| true).unwrap();
    // r41: a press can show no more than this, so the task goes on. The planner's ledger still says "Not checked: save it".
    assert_eq!(r, StepResult::Seen(Proof::ScreenChanged), "a label is a change, never a checked result");
    assert_eq!(t.outcome(), Outcome::Done);
    // It counts as done now, so the same step again is a new one: its sign is there already, and nothing is pressed twice.
    let again = t.step(w.handle, &button("Save broken"), &press(shows("Saved")), &mut |_| panic!("asked again")).unwrap();
    assert!(matches!(&again, StepResult::DidNotHappen(why) if why.contains("already there")), "{again:?}");
}

/// r42: a clock that ticks, or an error in place of what was promised, is no proof that a press worked.
#[test]
fn a_change_the_press_did_not_make_proves_nothing() {
    if common::no_turn() {
        return;
    }
    let w = TestWindow::open("clock", &["--clock"]);
    let (mut t, _) = task(&w, 1);
    let r = t.step(w.handle, &button("Send"), &press(Expect::Nothing), &mut |_| true).unwrap();
    assert!(matches!(r, StepResult::Unknown(_)), "{r:?}");
    std::thread::sleep(Duration::from_millis(300));
    assert!(!t.look_again().unwrap(), "only the clock moved");
    // The box emptied after it, as a chat does: that is a sign.
    w.set_body("gone");
    assert!(t.look_again().unwrap());

    let (mut t, _) = task_named(&w, "error", 1);
    let r = t.step(w.handle, &button("Save broken"), &press(shows("Sent")), &mut |_| true).unwrap();
    assert!(matches!(r, StepResult::Unknown(_)), "{r:?}");
    w.set_body("other");
    assert!(!t.look_again().unwrap(), "it promised \"Sent\" and shows \"Saved\"");
}

/// A plain press that promises nothing is done when it was sent; a promised result must still be
/// checked, and a serious press always must.
#[test]
fn a_plain_press_without_a_promise_is_done_when_sent() {
    if common::no_turn() {
        return;
    }
    let w = TestWindow::open("plain", &[]);
    let (mut t, _) = task(&w, 1);
    let r = t.step(w.handle, &button("Save broken"), &press(Expect::Nothing), &mut |_| true).unwrap();
    assert!(matches!(r, StepResult::Seen(_)), "{r:?}");
    assert_eq!(t.outcome(), Outcome::Done);

    let w = TestWindow::open("plain-send", &[]);
    let (mut t, _) = task(&w, 1);
    let r = t.step(w.handle, &button("Send"), &press(Expect::Nothing), &mut |_| true).unwrap();
    assert!(matches!(r, StepResult::Unknown(_)), "{r:?}");
    assert_ne!(t.outcome(), Outcome::Done);
}

#[test]
fn slow_apps_are_waited_for_and_late_results_are_found() {
    if common::no_turn() {
        return;
    }
    let w = TestWindow::open("slow", &[]);
    let (mut t, _) = task(&w, 1);
    let r = t.step(w.handle, &button("Save slowly"), &press(note(&w, "")), &mut |_| true).unwrap();
    assert_eq!(r, CHECKED);

    let w = TestWindow::open("late", &[]);
    let (mut t, _) = task(&w, 1);
    t.wait = Duration::from_millis(100);
    let r = t.step(w.handle, &button("Save slowly"), &press(note(&w, "")), &mut |_| true).unwrap();
    assert!(matches!(r, StepResult::Unknown(_)), "{r:?}");
    std::thread::sleep(Duration::from_millis(800));
    assert!(t.look_again().unwrap(), "the file is there now");
    assert_eq!(t.outcome(), Outcome::Done);
}

#[test]
fn sending_asks_every_time_and_happens_once() {
    if common::no_turn() {
        return;
    }
    let w = TestWindow::open("send", &[]);
    let (mut t, _) = task(&w, 1);
    let r = t.step(w.handle, &button("Send"), &press(sent(&w, 1)), &mut |_| false).unwrap();
    assert!(matches!(r, StepResult::Refused(_)), "{r:?}");
    assert_eq!(w.file("sent.log"), None);
    let mut asked = 0;
    let mut yes = |_: &_| {
        asked += 1;
        true
    };
    for times in [1, 2] {
        assert_eq!(t.step(w.handle, &button("Send"), &press(sent(&w, times)), &mut yes).unwrap(), CHECKED);
    }
    // A result that is already there proves nothing, and Send is not safe to repeat: nothing is pressed.
    let r = t.step(w.handle, &button("Send"), &press(sent(&w, 2)), &mut yes).unwrap();
    assert!(matches!(r, StepResult::DidNotHappen(_)), "{r:?}");
    assert_eq!(t.did().len(), 2);
    assert_eq!(asked, 2);
    assert_eq!(w.file("sent.log").unwrap(), "sent\nsent\n");
}

#[test]
fn never_types_a_password_or_guesses() {
    if common::no_turn() {
        return;
    }
    let w = TestWindow::open("never", &[]);
    let (mut t, _) = task(&w, 1);
    let mut no_question = |_: &_| panic!("must not even ask");
    let field = Place::named(Kind::Edit, "Field");
    let r = t.step(w.handle, &field, &write("x"), &mut no_question).unwrap();
    assert!(matches!(r, StepResult::Refused(_)), "{r:?}");
    let r = t.step(w.handle, &button("Copy me"), &press(shows("x")), &mut no_question).unwrap();
    assert!(matches!(r, StepResult::DidNotHappen(_)), "{r:?}");
    assert_eq!(t.outcome(), Outcome::Failed);
}

#[test]
fn switches_are_set_not_flipped() {
    if common::no_turn() {
        return;
    }
    let w = TestWindow::open("switch", &[]);
    let (mut t, _) = task(&w, 3);
    let wrap = Place::named(Kind::CheckBox, "Wrap lines");
    for on in [true, true, false] {
        let s = Step { action: Action::SetSwitch(on), expect: Expect::SwitchIs(on) };
        assert_eq!(t.step(w.handle, &wrap, &s, &mut |_| true).unwrap(), CHECKED);
    }
    assert_eq!(t.outcome(), Outcome::Done);
    // The second step was already there: it counts, but it is not in a routine.
    assert_eq!(t.did().len(), 2);
}

#[test]
fn a_closing_window_is_noticed() {
    if common::no_turn() {
        return;
    }
    let w = TestWindow::open("close", &[]);
    let (mut t, _) = task(&w, 1);
    let r = t.step(w.handle, &button("Close window"), &press(Expect::WindowCloses), &mut |_| true).unwrap();
    // r41: the window went, which is all a press of Close can show.
    assert_eq!(r, StepResult::Seen(Proof::ScreenChanged), "{r:?}");
}

/// SC01: the window changes while the person is answering.
#[test]
fn a_change_while_answering_cancels_it() {
    if common::no_turn() {
        return;
    }
    use windows::Win32::{Foundation::HWND, UI::WindowsAndMessaging::SetWindowTextW};
    let w = TestWindow::open("change", &[]);
    let (mut t, _) = task(&w, 1);
    let h = w.handle;
    let mut slow_yes = |_: &_| {
        unsafe { SetWindowTextW(HWND(h as *mut _), windows::core::w!("Another chat")) }.unwrap();
        true
    };
    let r = t.step(w.handle, &button("Send"), &press(sent(&w, 1)), &mut slow_yes).unwrap();
    assert!(matches!(r, StepResult::DidNotHappen(_)), "{r:?}");
    assert_eq!(w.file("sent.log"), None);
}

#[test]
fn stopping_while_answering_sends_nothing() {
    if common::no_turn() {
        return;
    }
    let w = TestWindow::open("stop", &[]);
    let (mut t, stop) = task(&w, 1);
    let mut yes_then_stop = |_: &_| {
        stop.stop();
        true
    };
    let step = press(sent(&w, 1));
    assert_eq!(t.step(w.handle, &button("Send"), &step, &mut yes_then_stop).unwrap(), StepResult::Stopped);
    assert_eq!(t.outcome(), Outcome::Stopped);
    let r = t.step(w.handle, &button("Send"), &step, &mut |_| true).unwrap();
    assert!(matches!(r, StepResult::Refused(_)), "{r:?}");
    // Resume does not bring an old task back (review 8).
    stop.resume();
    let r = t.step(w.handle, &button("Send"), &step, &mut |_| true).unwrap();
    assert!(matches!(r, StepResult::Refused(_)), "{r:?}");
    assert_eq!(w.file("sent.log"), None);
}

/// Stopping while waiting for a slow app returns at once, and does not claim to know.
#[test]
fn stopping_while_waiting_is_quick_and_honest() {
    if common::no_turn() {
        return;
    }
    let w = TestWindow::open("stopwait", &[]);
    let (mut t, stop) = task(&w, 1);
    t.wait = Duration::from_secs(5);
    let pressed = w.folder.join("broken.log");
    let stopper = std::thread::spawn(move || {
        // The press itself, not a time: in a fresh test room it comes only after 2 s.
        let end = Instant::now() + Duration::from_secs(20);
        while !pressed.exists() && Instant::now() < end {
            std::thread::sleep(Duration::from_millis(5));
        }
        stop.stop();
        Instant::now()
    });
    let r = t.step(w.handle, &button("Save broken"), &press(note(&w, "")), &mut |_| true).unwrap();
    let late = stopper.join().unwrap().elapsed();
    assert!(w.file("broken.log").is_some(), "never pressed: {r:?}");
    assert!(matches!(r, StepResult::Unknown(_)), "{r:?}");
    assert!(late < Duration::from_millis(150), "{late:?}");
}

/// B6: the app freezes while the person answers. Nothing may happen later, when it wakes up.
#[test]
fn a_frozen_app_never_acts_late() {
    if common::no_turn() {
        return;
    }
    let w = TestWindow::open("latefreeze", &[]);
    let (mut t, _) = task(&w, 1);
    let mut freeze = |_: &_| {
        w.freeze();
        true
    };
    let r = t.step(w.handle, &button("Send"), &press(sent(&w, 1)), &mut freeze).unwrap();
    while Reader::new().read(w.handle, Duration::from_millis(500)).is_err() {}
    std::thread::sleep(Duration::from_millis(500));
    println!("frozen app gave {r:?}");
    match r {
        StepResult::DidNotHappen(_) => assert_eq!(w.file("sent.log"), None, "it acted after we said it did not"),
        StepResult::Unknown(_) => {}
        r => assert!(r == CHECKED && w.file("sent.log").is_some(), "{r:?}"),
    }
}

/// Run with: .\dev.ps1 test --release --test act -- --ignored --nocapture
#[test]
#[ignore = "speed measurement"]
fn speed() {
    if common::no_turn() {
        return;
    }
    let w = TestWindow::open("speed", &[]);
    let (mut t, _) = task(&w, 60);
    let one = |i| {
        let s = Instant::now();
        let r = t.step(w.handle, &body(), &write(&format!("text {i}")), &mut |_| true).unwrap();
        assert_eq!(r, CHECKED);
        s.elapsed().as_secs_f64() * 1000.0
    };
    let mut times: Vec<f64> = (0..60).map(one).collect();
    times.sort_by(f64::total_cmp);
    println!("one proven step: middle {:.1} ms, slow 5% {:.1} ms, worst {:.1} ms", times[30], times[57], times[59]);
}

/// The rules look at the target, so the mouse and keys may go nowhere else. A plan that names a
/// harmless button but clicks another spot must not act.
#[test]
fn input_goes_only_to_the_place_that_was_checked() {
    if common::no_turn() {
        return;
    }
    let w = TestWindow::open("bound", &[]);
    // Far outside every window, so even a broken check could not click anything.
    let away = [-30_000, -30_000];
    let click = Action::Click { at: away, button: sc_core::protocol::Button::Left, times: 1 };
    let drag = Action::Drag { from: away, to: away };
    let harmless = Where::Control(button("Save note"));
    let steps = [
        (&harmless, click.clone()),
        (&harmless, drag),
        (&harmless, Action::Hover { at: away }),
        (&harmless, Action::Wheel { at: away, clicks: 1 }),
        (&harmless, Action::Type("x".into())),
        (&harmless, Action::Keys("f13".into())),
        (&Where::Point([1, 1]), click),
        (&Where::Focus, Action::Press),
    ];
    for (i, (at, action)) in steps.into_iter().enumerate() {
        let (mut t, _) = task_named(&w, &format!("bound-{i}"), 1);
        let mut asked = false;
        let step = Step { action, expect: Expect::Nothing };
        let r = t
            .act(w.handle, at, &step, &mut |_| {
                asked = true;
                true
            })
            .unwrap();
        assert!(matches!(r, StepResult::Refused(_)), "{:?} at {at:?}: {r:?}", step.action);
        assert!(!asked, "a step like this must not even be asked about");
    }
}

/// Review 2: a step proven less than its rule needs blocks the next serious step until looked at.
#[test]
fn weak_proof_blocks_serious_steps_until_looked_at() {
    if common::no_turn() {
        return;
    }
    let w = TestWindow::open("unproven", &[]);
    let (mut t, _) = task(&w, 3);
    let r = t.step(w.handle, &button("Save broken"), &press(shows("Kept")), &mut |_| true).unwrap();
    assert!(matches!(r, StepResult::Unknown(_)), "{r:?}");
    let mut never = |_: &_| panic!("must not ask");
    let r = t.step(w.handle, &button("Send"), &press(sent(&w, 1)), &mut never).unwrap();
    assert!(matches!(&r, StepResult::Refused(why) if why.contains("not proven")), "{r:?}");
    // Ordinary steps go on.
    assert_eq!(t.step(w.handle, &body(), &write("ok"), &mut |_| true).unwrap(), CHECKED);
    assert!(!t.look_again().unwrap(), "another label is not what it promised");
    let r = t.step(w.handle, &button("Send"), &press(sent(&w, 1)), &mut never).unwrap();
    assert!(matches!(&r, StepResult::Refused(why) if why.contains("not proven")), "{r:?}");
}

/// The person ordered the serious step ("press Continue, then Send"), and nobody could see what Continue did: Send is
/// pressed with no question, and the end still says that Continue was only sent.
#[test]
fn an_ordered_send_goes_after_a_step_that_promised_nothing() {
    if common::no_turn() {
        return;
    }
    let w = TestWindow::open("ordered", &["--continue"]);
    let (mut t, _) = task(&w, 2);
    t.approvals.asked = Asked("press Continue, then press Send".into());
    let mut never = |_: &_| panic!("must not ask");
    let r = t.step(w.handle, &button("Continue"), &press(Expect::Nothing), &mut never).unwrap();
    assert!(matches!(r, StepResult::Unknown(_)), "{r:?}");
    let r = t.step(w.handle, &button("Send"), &press(sent(&w, 1)), &mut never).unwrap();
    assert_eq!(r, CHECKED);
    assert_eq!(w.file("sent.log").as_deref(), Some("sent\n"));
    assert_ne!(t.outcome(), Outcome::Done, "Continue was never seen to work\n{}", t.receipt());
}

/// One order is one press: a Send that went out with nothing to see is not pressed again, at once or after another step.
#[test]
fn a_send_nobody_saw_is_not_pressed_twice() {
    if common::no_turn() {
        return;
    }
    let w = TestWindow::open("twice-sent", &[]);
    let mut never = |_: &_| panic!("must not ask");
    let send = Where::Control(button("Send"));
    let bold = Where::Control(button("Bold"));
    for (i, between) in [false, true].into_iter().enumerate() {
        let _ = std::fs::remove_file(w.folder.join("sent.log"));
        let (mut t, _) = task_named(&w, &format!("once-{i}"), 3);
        t.approvals.asked = Asked("press Send".into());
        let r = t.act_n(1, w.handle, &send, &press(Expect::Nothing), &mut never).unwrap();
        assert!(matches!(r, StepResult::Unknown(_)), "{r:?}");
        if between {
            t.act_n(2, w.handle, &bold, &press(shows("bold")), &mut |_| true).unwrap();
        }
        let r = t.act_n(3, w.handle, &send, &press(Expect::Nothing), &mut never).unwrap();
        assert_eq!(w.file("sent.log").as_deref(), Some("sent\n"), "between: {between}, {r:?}");
        assert!(matches!(&r, StepResult::Refused(why) if why.contains("press Send again")), "{r:?}");
    }
    // The person's own words for two of them, or a new order, press it again.
    let _ = std::fs::remove_file(w.folder.join("sent.log"));
    let (mut t, _) = task_named(&w, "two", 2);
    t.approvals.asked = Asked("press Send twice".into());
    for n in [1, 2] {
        t.act_n(n, w.handle, &send, &press(Expect::Nothing), &mut never).unwrap();
    }
    let (mut t, _) = task_named(&w, "again", 1);
    t.approvals.asked = Asked("press Send again".into());
    t.act_n(1, w.handle, &send, &press(Expect::Nothing), &mut never).unwrap();
    assert_eq!(w.file("sent.log").as_deref(), Some("sent\nsent\nsent\n"));
}

/// "Send hi to Anna, Ben and Cara" in one window that never shows that a message went: three go, and none goes again.
#[test]
fn a_send_to_each_of_three_goes_once_to_each() {
    if common::no_turn() {
        return;
    }
    let w = TestWindow::open("three-sent", &[]);
    let (mut t, _) = task_named(&w, "three", 12);
    t.approvals.asked = Asked("Send hi to Anna, Ben and Cara".into());
    let (send, body) = (Where::Control(button("Send")), Where::Control(body()));
    // Rows 0, 1 and 2 stand for Anna, Ben and Cara; then Anna once more.
    for (i, (row, sent)) in [(0, 1), (1, 2), (2, 3), (0, 3)].into_iter().enumerate() {
        let (n, name) = (i as u32 * 3, format!("Row {row}"));
        let choose = Step { action: Action::Select, expect: Expect::Nothing };
        let r = t.act_n(n + 1, w.handle, &Where::Control(Place::named(Kind::ListItem, &name)), &choose, &mut |_| true);
        println!("{name}: {r:?}");
        let r = t.act_n(n + 2, w.handle, &body, &write("hi"), &mut |_| true).unwrap();
        assert!(matches!(r, StepResult::Seen(_)), "{r:?}");
        let r = t.act_n(n + 3, w.handle, &send, &press(Expect::Nothing), &mut |_| panic!("must not ask")).unwrap();
        let log = w.file("sent.log").unwrap_or_default();
        assert_eq!(log.lines().count(), sent, "{name}: {r:?}");
        assert_eq!(matches!(&r, StepResult::Refused(why) if why.contains("press Send again")), i == 3, "{r:?}");
    }
}

/// The step before promised something. Late: the ordered Send waits for it. Never: it stops and names what is missing,
/// and the person's "send it anyway", a new task, sends it.
#[test]
fn an_ordered_send_waits_for_what_was_promised_and_says_what_is_missing() {
    if common::no_turn() {
        return;
    }
    let w = TestWindow::open("promised", &[]);
    let mut never = |_: &_| panic!("must not ask");
    let (mut t, _) = task_named(&w, "late", 2);
    t.approvals.asked = Asked("press Save slowly, then press Send".into());
    t.wait = Duration::from_millis(50);
    let r = t.step(w.handle, &button("Save slowly"), &press(note(&w, "")), &mut never).unwrap();
    assert!(matches!(r, StepResult::Unknown(_)), "{r:?}");
    t.wait = Duration::from_secs(2);
    assert_eq!(t.step(w.handle, &button("Send"), &press(sent(&w, 1)), &mut never).unwrap(), CHECKED);
    assert_eq!(t.outcome(), Outcome::Done, "{}", t.receipt());

    let missing = [("Save broken", shows("Kept"), "Kept"), ("Bold", note(&w, "never written"), "note.txt")];
    for (i, (name, promise, said)) in missing.into_iter().enumerate() {
        w.reset();
        let _ = std::fs::remove_file(w.folder.join("sent.log"));
        let (mut t, _) = task_named(&w, &format!("never-{i}"), 2);
        t.approvals.asked = Asked(format!("press {name}, then press Send"));
        let r = t.step(w.handle, &button(name), &press(promise), &mut never).unwrap();
        assert!(matches!(r, StepResult::Unknown(_)), "{r:?}");
        let start = Instant::now();
        let r = t.step(w.handle, &button("Send"), &press(sent(&w, 1)), &mut never).unwrap();
        assert!(matches!(&r, StepResult::Refused(why) if why.contains(said) && why.contains("press Send anyway")), "{r:?}");
        assert!(start.elapsed() >= Duration::from_secs(3), "{:?}", start.elapsed());
        assert_eq!(w.file("sent.log"), None);
        for (n, words) in ["send it anyway", "press Send anyway"].into_iter().enumerate() {
            let _ = std::fs::remove_file(w.folder.join("sent.log"));
            let (mut t, _) = task_named(&w, &format!("anyway-{i}-{n}"), 1);
            t.approvals.asked = Asked(words.into());
            assert_eq!(t.step(w.handle, &button("Send"), &press(sent(&w, 1)), &mut never).unwrap(), CHECKED, "{words}");
        }
    }
}

/// Windows gives the value of a plain text box only up to 4096 characters. A line added to a longer text must not cost
/// the rest of it (H10).
#[test]
fn a_line_added_to_a_long_text_keeps_all_of_it() {
    if common::no_turn() {
        return;
    }
    let w = TestWindow::open("long-text", &[]);
    let long: String = (0..1500).map(|i| format!("total{i} ")).collect::<String>() + "end";
    w.set_body(&long);
    let (mut t, _) = task(&w, 2);
    let add = Step { action: Action::Append("one more".into()), expect: Expect::Nothing };
    let r = t.step(w.handle, &body(), &add, &mut |_| true).unwrap();
    let want = format!("{long}\none more");
    // By a task of its own, so an unproven line does not hold it up.
    let (mut save, _) = task_named(&w, "save", 1);
    save.step(w.handle, &button("Save note"), &press(note(&w, &want)), &mut |_| true).unwrap();
    let now = w.file("note.txt").unwrap();
    assert!(now == want, "{r:?}: {} characters are there, not {}", now.chars().count(), want.chars().count());
    assert_eq!(r, CHECKED);
}

/// Review 3: the question shows the draft, and a draft changed after the yes is not sent.
#[test]
fn a_send_shows_the_draft_and_a_changed_draft_is_not_sent() {
    if common::no_turn() {
        return;
    }
    let w = TestWindow::open("draft", &[]);
    w.set_body("Hi Sam, see you at 5");
    let (mut t, _) = task(&w, 1);
    let mut shown = String::new();
    let mut yes_then_edit = |q: &sc_core::approval::Question| {
        shown = format!("{:?}", q.details);
        w.set_body("Hi Sam, here is my password");
        true
    };
    let r = t.step(w.handle, &button("Send"), &press(sent(&w, 1)), &mut yes_then_edit).unwrap();
    assert!(shown.contains("see you at 5"), "{shown}");
    assert!(matches!(r, StepResult::DidNotHappen(_)), "{r:?}");
    assert_eq!(w.file("sent.log"), None);
    // Asked again, the new draft is shown, and a yes to that sends it.
    let mut seen = String::new();
    let mut yes = |q: &sc_core::approval::Question| {
        seen = format!("{:?}", q.details);
        true
    };
    assert_eq!(t.step(w.handle, &button("Send"), &press(sent(&w, 1)), &mut yes).unwrap(), CHECKED);
    assert!(seen.contains("password"), "{seen}");
}

/// Review 1 and 18: window actions go through the journal and are proven by the window's state.
#[test]
fn window_actions_are_proven() {
    if common::no_turn() {
        return;
    }
    use sc_core::step::WindowAction;
    use sc_hands::reader::Where;
    let w = TestWindow::open("winact", &[]);
    let (mut t, _) = task(&w, 2);
    let min = Step { action: Action::Window(WindowAction::Minimise), expect: Expect::Nothing };
    assert_eq!(t.act(w.handle, &Where::Window, &min, &mut |_| true).unwrap(), StepResult::Seen(Proof::ScreenChanged));
    let front = Step { action: Action::Window(WindowAction::Front), expect: Expect::Nothing };
    let r = t.act(w.handle, &Where::Window, &front, &mut |_| true).unwrap();
    // Windows may refuse to bring a window forward from a background program; it must say so, not guess.
    assert!(matches!(r, StepResult::Seen(_) | StepResult::DidNotHappen(_) | StepResult::Unknown(_)), "{r:?}");
    assert!(t.receipt().contains("Minimise"), "{}", t.receipt());
}

/// Review 2: the same step number with the same action is answered from memory, never run twice.
/// Another action under a number that worked is refused; after a failure it is a new try.
#[test]
fn a_repeated_step_is_answered_from_memory() {
    if common::no_turn() {
        return;
    }
    let w = TestWindow::open("twice", &[]);
    let (mut t, _) = task(&w, 2);
    assert!(!t.look_again().unwrap(), "nothing is outstanding, so nothing was settled");
    let (save, at) = (press(note(&w, "")), Where::Control(button("Save note")));
    assert_eq!(t.act_n(1, w.handle, &at, &save, &mut |_| true).unwrap(), CHECKED);
    w.reset();
    assert_eq!(t.act_n(1, w.handle, &at, &save, &mut |_| true).unwrap(), CHECKED);
    assert_eq!(w.file("note.txt"), None, "it ran twice");
    let r = t.act_n(1, w.handle, &Where::Control(body()), &write("x"), &mut |_| true).unwrap();
    assert!(matches!(r, StepResult::Refused(_)), "{r:?}");
    let r = t.act_n(2, w.handle, &Where::Control(button("No such button")), &save, &mut |_| true).unwrap();
    assert!(matches!(r, StepResult::DidNotHappen(_)), "{r:?}");
    assert_eq!(t.act_n(2, w.handle, &Where::Control(body()), &write("x"), &mut |_| true).unwrap(), CHECKED);
    assert_eq!(t.outcome(), Outcome::Done);
}

/// Scoreboard: a row of a plain Windows list has no scroll call, so a scroll there is the mouse wheel over it.
#[test]
fn a_row_without_a_scroll_call_scrolls_by_wheel() {
    if common::no_turn() {
        return;
    }
    use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
    use windows::Win32::UI::WindowsAndMessaging::{GetDlgItem, SendMessageW};
    let w = TestWindow::open("wheel", &["--top", "--front"]);
    let (mut t, _) = task(&w, 1);
    let at = Where::Control(Place::named(Kind::ListItem, "Row 1"));
    let r =
        t.act(w.handle, &at, &Step { action: Action::Scroll { down: true }, expect: Expect::Nothing }, &mut |_| true).unwrap();
    let h = unsafe { GetDlgItem(Some(HWND(w.handle as *mut _)), 220) }.unwrap();
    let top = unsafe {
        SendMessageW(h, 0x018E /* LB_GETTOPINDEX */, Some(WPARAM(0)), Some(LPARAM(0)))
    }
    .0;
    assert!(matches!(r, StepResult::Seen(_)) && top > 0, "{r:?}, top row {top}");
}

/// A control that appears a moment after the step before (a dialog that grows) is waited for, not called missing
/// (unseen board: mstsc's Display tab, looked for 57 ms after "Show Options").
#[test]
fn a_control_that_appears_a_moment_later_is_found() {
    if common::no_turn() {
        return;
    }
    let w = TestWindow::open("late", &["--late"]);
    let (mut t, _) = task(&w, 2);
    let just = Step { action: Action::Press, expect: Expect::Nothing };
    assert!(matches!(t.step(w.handle, &button("Show more"), &just, &mut |_| true).unwrap(), StepResult::Seen(_)));
    let r = t.step(w.handle, &button("Hidden"), &just, &mut |_| true).unwrap();
    assert!(matches!(r, StepResult::Seen(_)), "{r:?}");
}
