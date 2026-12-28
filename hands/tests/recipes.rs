//! Checked recipes (review 6, #17): append keeps what was there. Rename is tested in act.rs (names)
//! and in the desktop test (a File Explorer window on a folder of ours).
mod common;
use common::*;
use sc_core::result::StepResult;
use sc_core::step::{Action, Expect, Step};
use sc_hands::reader::Reader;
use std::time::Duration;

fn body_text(w: &TestWindow) -> String {
    Reader::new().find(w.handle, &body(), Duration::from_secs(2)).unwrap().value.unwrap().replace("\r\n", "\n")
}

#[test]
fn append_adds_a_line_and_keeps_the_old_text() {
    if common::no_turn() {
        return;
    }
    let w = TestWindow::open("append", &[]);
    let (mut t, _) = task(&w, 3);
    let add = |s: &str| Step { action: Action::Append(s.into()), expect: Expect::Nothing };
    w.set_body("Shopping list\r\nbread");
    assert_eq!(t.step(w.handle, &body(), &add("milk"), &mut |_| true).unwrap(), CHECKED);
    assert_eq!(body_text(&w), "Shopping list\nbread\nmilk");
    // Ends in a new line already: no empty line between.
    w.set_body("one\r\n");
    assert_eq!(t.step(w.handle, &body(), &add("two"), &mut |_| true).unwrap(), CHECKED);
    assert_eq!(body_text(&w), "one\ntwo");
    w.set_body("");
    assert_eq!(t.step(w.handle, &body(), &add("first"), &mut |_| true).unwrap(), CHECKED);
    assert_eq!(body_text(&w), "first");
}

#[test]
fn append_never_goes_into_a_password_box() {
    if common::no_turn() {
        return;
    }
    let w = TestWindow::open("append-pw", &[]);
    let (mut t, _) = task(&w, 1);
    let step = Step { action: Action::Append("x".into()), expect: Expect::Nothing };
    let field = sc_hands::reader::Place::named(sc_core::step::Kind::Edit, "Field");
    assert!(matches!(t.step(w.handle, &field, &step, &mut |_| true).unwrap(), StepResult::Refused(_)));
}
