mod common;
use common::*;
use sc_core::journal::Journal;
use sc_core::result::{Outcome, StepResult};
use sc_core::step::{Action, Expect, Kind, Step};
use sc_hands::act::Task;
use sc_hands::reader::Place;
use sc_hands::routine::{Routine, Run};
use std::time::{Duration, Instant};

const TEXT: &str = "Meeting at 4, বাংলা";

/// Does the work once by hand: turn on wrapping, write, save.
fn teach(w: &TestWindow) -> Task {
    let (mut t, _) = task(w, 3);
    let wrap = Step { action: Action::SetSwitch(true), expect: Expect::SwitchIs(true) };
    for (place, step) in
        [(Place::named(Kind::CheckBox, "Wrap lines"), wrap), (body(), write(TEXT)), (button("Save note"), press(note(w, TEXT)))]
    {
        assert_eq!(t.step(w.handle, &place, &step, &mut |_| true).unwrap(), CHECKED);
    }
    t
}
fn fresh(w: &TestWindow, n: usize) -> Task {
    task_named(w, &format!("replay-{n}"), 3).0
}

/// One at a time: each test's window comes to the front, and a change of the front window rightly
/// cancels a serious step in another test.
fn one() -> std::sync::MutexGuard<'static, ()> {
    static ONE: std::sync::Mutex<()> = std::sync::Mutex::new(());
    ONE.lock().unwrap_or_else(|p| p.into_inner())
}

/// Phase 0, question 8. Every round starts with the old results removed, so each step really acts.
#[test]
fn twenty_clean_replays_without_ai() {
    if common::no_turn() {
        return;
    }
    let _one = one();
    let w = TestWindow::open("twenty", &[]);
    let routine = Routine::save("Save my note", &teach(&w), false).unwrap();
    // Through a real file, as it will be used.
    let file = serde_json::to_string_pretty(&routine).unwrap();
    assert!(!file.contains("Meeting"), "typed text was saved without permission:\n{file}");
    let routine: Routine = serde_json::from_str(&file).unwrap();
    assert!(routine.replay(&[]).is_err(), "a missing text must be noticed");
    assert!(routine.replay(&["a", "b"]).is_err(), "an extra text must be noticed");

    let mut times = vec![];
    let mut t_last = String::new();
    for n in 0..20 {
        let text = format!("Round {n}");
        w.reset();
        let mut t = fresh(&w, n);
        let start = Instant::now();
        // The note checks the written text, so they are one field (review 9c, #8).
        let run = routine.replay(&[&text]).unwrap().run(&mut t, w.handle, &mut |_| true).unwrap();
        times.push(start.elapsed().as_secs_f64() * 1000.0 / 3.0);
        assert_eq!(run, Run::Finished, "round {n}\n{}", t.receipt());
        assert_eq!(t.outcome(), Outcome::Done);
        t_last = t.receipt();
        assert_eq!(w.file("note.txt").unwrap(), text);
    }
    times.sort_by(f64::total_cmp);
    println!("{}", t_last);
    println!("20 of 20 replays; per step: middle {:.1} ms, worst {:.1} ms", times[10], times[19]);
}

/// SC17, H9: a renamed control and one with a new id are found again, and the note proves it. Two that fit, or another
/// window: no wrong click, and nothing is saved.
#[test]
fn stops_when_the_window_changed() {
    if common::no_turn() {
        return;
    }
    let _one = one();
    let taught = TestWindow::open("teach", &[]);
    let routine = Routine::save("r", &teach(&taught), true).unwrap();
    for (n, (name, change)) in
        [("renamed", "--renamed"), ("twice", "--twice"), ("moved-id", "--new-ids"), ("other-class", "--other-class")]
            .into_iter()
            .enumerate()
    {
        // The proof looks for the note in the folder it was taught in.
        taught.reset();
        std::fs::create_dir_all(&taught.folder).unwrap(); // the window before took it along
        let w = TestWindow::open_in(name, taught.folder.clone(), &[change]);
        let mut t = fresh(&w, n);
        let mut r = routine.clone().replay(&[]).unwrap();
        let run = r.run(&mut t, w.handle, &mut |_| true).unwrap();
        if ["--renamed", "--new-ids"].contains(&change) {
            assert_eq!((run, t.outcome()), (Run::Finished, Outcome::Done), "{change}\n{}", t.receipt());
            assert_eq!(w.file("note.txt").as_deref(), Some(TEXT), "{change}");
            continue;
        }
        assert!(matches!(run, Run::Halted { why: StepResult::DidNotHappen(_), .. }), "{change}: {run:?}");
        assert_ne!(t.outcome(), Outcome::Done);
        assert_eq!(w.file("note.txt"), None, "{change}");
        println!("{change}: {run:?}");
    }
}

#[test]
fn only_proven_tasks_can_be_saved() {
    if common::no_turn() {
        return;
    }
    let _one = one();
    let w = TestWindow::open("unproven", &[]);
    let (mut t, _) = task(&w, 1);
    // The window never shows what was promised. (A shown "Saved" counts as proven since r41.)
    t.step(w.handle, &button("Save broken"), &press(shows("Kept")), &mut |_| true).unwrap();
    assert!(Routine::save("r", &t, false).is_err());
}

/// A saved "send" still asks every time, and "no" stops the routine.
#[test]
fn a_saved_send_still_asks() {
    if common::no_turn() {
        return;
    }
    let _one = one();
    let w = TestWindow::open("sendagain", &[]);
    let (mut t, _) = task(&w, 1);
    t.step(w.handle, &button("Send"), &press(sent(&w, 1)), &mut |_| true).unwrap();
    let routine = Routine::save("r", &t, true).unwrap();
    for yes in [true, false] {
        let _ = std::fs::remove_file(w.folder.join("sent.log"));
        let mut asked = 0;
        let mut answer = |_: &_| {
            asked += 1;
            yes
        };
        let mut t = fresh(&w, yes as usize);
        let run = routine.replay(&[]).unwrap().run(&mut t, w.handle, &mut answer).unwrap();
        assert_eq!(asked, 1);
        assert_eq!(run == Run::Finished, yes, "{run:?}");
        assert_eq!(w.file("sent.log").is_some(), yes);
    }
}

/// SC06: stopped midway, then continued. No step is done twice.
#[test]
fn stop_midway_and_go_on_without_repeating() {
    if common::no_turn() {
        return;
    }
    let _one = one();
    let w = TestWindow::open("midway", &[]);
    let (mut t, _) = task(&w, 2);
    t.step(w.handle, &button("Send"), &press(sent(&w, 1)), &mut |_| true).unwrap();
    t.step(w.handle, &body(), &write("after"), &mut |_| true).unwrap();
    let routine = Routine::save("r", &t, true).unwrap();
    let _ = std::fs::remove_file(w.folder.join("sent.log"));
    w.reset();

    let (mut t, stop) = task_named(&w, "again", 2);
    let mut replay = routine.replay(&[]).unwrap();
    let mut asked = 0;
    let mut stop_at_second = |_: &_| {
        asked += 1;
        if asked == 2 {
            stop.stop();
        }
        true
    };
    let run = replay.run(&mut t, w.handle, &mut stop_at_second).unwrap();
    assert_eq!(run, Run::Halted { step: 1, why: StepResult::Stopped });
    // The stopped task stays ended, also after Resume. A new task goes on where the replay halted.
    let ended = |r: Run| matches!(r, Run::Halted { step: 1, why: StepResult::Refused(_) });
    assert!(ended(replay.run(&mut t, w.handle, &mut |_| true).unwrap()));
    stop.resume();
    assert!(ended(replay.run(&mut t, w.handle, &mut |_| true).unwrap()));
    let mut t = Task::new(stop.clone(), Journal::create(&w.folder, "resumed", "Test", 2).unwrap(), 100);
    assert_eq!(replay.run(&mut t, w.handle, &mut |_| true).unwrap(), Run::Finished);
    assert_eq!(w.file("sent.log").unwrap(), "sent\n", "sent exactly once");
}

/// An unknown step in the middle is looked at again, never repeated.
#[test]
fn a_slow_save_is_found_later_not_repeated() {
    if common::no_turn() {
        return;
    }
    let _one = one();
    let w = TestWindow::open("slowroutine", &[]);
    let (mut t, _) = task(&w, 1);
    t.step(w.handle, &button("Save slowly"), &press(note(&w, "")), &mut |_| true).unwrap();
    let routine = Routine::save("r", &t, true).unwrap();
    w.reset();
    let mut t = task_named(&w, "late", 1).0;
    t.wait = Duration::from_millis(50);
    let mut replay = routine.replay(&[]).unwrap();
    let run = replay.run(&mut t, w.handle, &mut |_| true).unwrap();
    assert!(matches!(run, Run::Halted { step: 0, why: StepResult::Unknown(_) }), "{run:?}");
    std::thread::sleep(Duration::from_millis(900));
    let mut no_question = |_: &_| panic!("it tried to press again");
    assert_eq!(replay.run(&mut t, w.handle, &mut no_question).unwrap(), Run::Finished);
    assert_eq!(t.outcome(), Outcome::Done);
}

/// Review 7: a replay settles only the unknown step at its own position.
#[test]
fn a_replay_does_not_settle_someone_elses_unknown() {
    if common::no_turn() {
        return;
    }
    let _one = one();
    let w = TestWindow::open("otherunknown", &[]);
    let (mut t, _) = task(&w, 1);
    t.step(w.handle, &body(), &write("x"), &mut |_| true).unwrap();
    let routine = Routine::save("r", &t, true).unwrap();
    let (mut t, _) = task_named(&w, "mixed", 2);
    t.wait = Duration::from_millis(50);
    let r = t.step(w.handle, &button("Save broken"), &press(note(&w, "")), &mut |_| true).unwrap();
    assert!(matches!(r, StepResult::Unknown(_)), "{r:?}");
    let mut replay = routine.replay(&[]).unwrap();
    let run = replay.run(&mut t, w.handle, &mut |_| true).unwrap();
    assert!(matches!(&run, Run::Halted { step: 0, why: StepResult::Unknown(why) } if why.contains("earlier")), "{run:?}");
}

/// Review 2: recovery goes by routine run and position, not by an equal-looking step. A new run of
/// the same routine never settles the unknown step of another run.
#[test]
fn only_the_same_run_settles_its_unknown_step() {
    if common::no_turn() {
        return;
    }
    let _one = one();
    let w = TestWindow::open("samerun", &[]);
    let (mut t, _) = task(&w, 1);
    t.step(w.handle, &button("Save slowly"), &press(note(&w, "")), &mut |_| true).unwrap();
    let routine = Routine::save("r", &t, true).unwrap();
    w.reset();
    let mut t = task_named(&w, "runs", 1).0;
    t.wait = Duration::from_millis(50);
    let mut first = routine.replay(&[]).unwrap();
    assert!(matches!(first.run(&mut t, w.handle, &mut |_| true).unwrap(), Run::Halted { step: 0, .. }));
    std::thread::sleep(Duration::from_millis(900));
    let other = routine.replay(&[]).unwrap().run(&mut t, w.handle, &mut |_| true).unwrap();
    assert!(matches!(&other, Run::Halted { step: 0, why: StepResult::Unknown(why) } if why.contains("earlier")), "{other:?}");
    assert_eq!(first.run(&mut t, w.handle, &mut |_| true).unwrap(), Run::Finished);
}

/// Review 3, point 5: every replay position has its own number, so two identical steps in a row both run.
#[test]
fn two_identical_steps_in_a_row_both_run() {
    if common::no_turn() {
        return;
    }
    let _one = one();
    let w = TestWindow::open("twice", &[]);
    let (mut t, _) = task(&w, 2);
    let bold = Step { action: Action::Press, expect: Expect::Nothing };
    for _ in 0..2 {
        assert!(matches!(t.step(w.handle, &button("Bold"), &bold, &mut |_| true).unwrap(), StepResult::Seen(_)));
    }
    let routine = Routine::save("r", &t, true).unwrap();
    let mut t = task_named(&w, "twice-again", 2).0;
    assert_eq!(routine.replay(&[]).unwrap().run(&mut t, w.handle, &mut |_| true).unwrap(), Run::Finished);
    assert_eq!(t.last_number(), 2);
    let r = t.receipt();
    assert!(r.contains("\n1. Pressed \"Bold\"") && r.contains("\n2. Pressed \"Bold\""), "{r}");
    assert_eq!(t.outcome(), Outcome::Done);
}
