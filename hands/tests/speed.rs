//! r33k 3: the parts of one step (find, check, act, prove) for a press, a typed line and a read, in testwin and in
//! our own Edge, 20 runs each, idle and with every core busy. Run in a screen turn; it prints, it does not judge.

mod common;
use common::own::*;
use common::*;
use sc_core::step::{Action, Expect, Kind, Step};
use sc_hands::act::Task;
use sc_hands::reader::{Place, Reader};
use std::time::{Duration, Instant};

const RUNS: usize = 20;

fn ms(d: Duration) -> String {
    format!("{:.0}", d.as_secs_f64() * 1000.0)
}

fn median(mut v: Vec<Duration>) -> (Duration, Duration) {
    v.sort();
    (v[v.len() / 2], *v.last().unwrap())
}

/// Runs `step` 20 times and prints each part's median and the whole step's median and slowest.
fn steps(what: &str, t: &mut Task, window: u64, place: impl Fn(usize) -> Place, step: impl Fn(usize) -> Step) {
    let mut parts: Vec<[Duration; 4]> = vec![];
    for i in 0..RUNS {
        let r = t.step(window, &place(i), &step(i), &mut |_| true).unwrap();
        assert!(matches!(r, sc_core::result::StepResult::Seen(_)), "{what} run {i}: {r:?}");
        parts.push(t.parts);
    }
    let part = |k: usize| ms(median(parts.iter().map(|p| p[k]).collect()).0);
    let (mid, slow) = median(parts.iter().map(|p| p.iter().sum()).collect());
    println!(
        "TIME {what}: {} ms median, {} slowest (find {}, check {}, act {}, prove {})",
        ms(mid),
        ms(slow),
        part(0),
        part(1),
        part(2),
        part(3)
    );
}

fn reads(what: &str, window: u64) {
    let mut r = Reader::new();
    let mut t = vec![];
    for _ in 0..RUNS {
        let start = Instant::now();
        r.read_counted(window, Duration::from_secs(5)).expect(what);
        t.push(start.elapsed());
    }
    let (mid, slow) = median(t);
    println!("TIME {what}: {} ms median, {} slowest", ms(mid), ms(slow));
}

fn all(busy: bool) {
    let _busy = busy.then(Busy::start);
    let how = if busy { "every core busy" } else { "idle" };
    let w = TestWindow::open(&format!("speed{busy}"), &[]);
    let (mut t, _) = task(&w, 100);
    t.approvals.trust = sc_core::rules::Trust::Full;
    steps(&format!("testwin press, {how}"), &mut t, w.handle, |_| button("Send"), |i| press(sent(&w, i + 1)));
    steps(&format!("testwin line, {how}"), &mut t, w.handle, |_| body(), |i| write(&format!("Line {i}")));
    reads(&format!("testwin read, {how}"), w.handle);
    if !std::path::Path::new(EDGE).exists() {
        return;
    }
    let mut own = Own::new(&format!("speed{busy}"));
    let edge = OurEdge::start(&mut own, &page("form.html"));
    edge.on_top();
    until("the form", Duration::from_secs(60), || sc_hands::reader::window_title(edge.window).starts_with("Form"));
    // The title comes before the page has drawn its fields.
    until("its fields", Duration::from_secs(60), || {
        Reader::new().read(edge.window, Duration::from_secs(5)).is_ok_and(|c| c.iter().any(|c| c.seen.name == "Send me news"))
    });
    let (mut t, _) = task_named(&w, "edge", 100);
    t.approvals.trust = sc_core::rules::Trust::Full;
    // A choice that asks nothing: a serious one also compares the window's texts, as a step that asks does.
    let size = |i: usize| Place::named(Kind::RadioButton, if i.is_multiple_of(2) { "Large" } else { "Small" });
    steps(&format!("Edge press, {how}"), &mut t, edge.window, size, |_| Step { action: Action::Select, expect: Expect::Nothing });
    let name = Place::named(Kind::Edit, "Full name");
    steps(&format!("Edge line, {how}"), &mut t, edge.window, |_| name.clone(), |i| write(&format!("Name {i}")));
    reads(&format!("Edge read, {how}"), edge.window);
}

#[test]
fn the_parts_of_a_step() {
    if no_turn() {
        return;
    }
    all(false);
    all(true);
}

/// The waits shortened in 0.0.5. The old build runs this same test beside the new one (`room.ps1 -Beside`), so it uses
/// only what both have. Links open in this PC's own browser, so only in the test room.
#[test]
fn before_and_after() {
    if no_turn() || !in_room() {
        return;
    }
    let w = TestWindow::open("speed-links", &[]);
    let mut own = Own::new("speed-chat");
    let edge = OurEdge::start(&mut own, &page("chat-i.html"));
    edge.on_top();
    let there =
        |name: &str| Reader::new().read(edge.window, Duration::from_secs(5)).is_ok_and(|c| c.iter().any(|c| c.seen.name == name));
    until("the message box", Duration::from_secs(60), || there("Message"));
    let (mut t, _) = task_named(&w, "chat", 100);
    t.approvals.trust = sc_core::rules::Trust::Full;
    let message = Place::named(Kind::Edit, "Message");
    steps("text in a chat's box", &mut t, edge.window, |_| message.clone(), |i| write(&format!("Hello {i}")));
    drop(edge);

    // The first link opens the browser; each later one finds it open behind another window.
    let mut took = vec![];
    for i in 0..=5 {
        to_front(w.handle);
        let start = Instant::now();
        let r = t.open_link(None, &format!("http://site{i}.invalid/"), true, &mut |_| true).unwrap();
        println!("  link {i}: {r:?} in {} ms", ms(start.elapsed()));
        if i > 0 {
            took.push(start.elapsed());
        }
        std::thread::sleep(Duration::from_secs(1));
    }
    let (mid, slow) = median(took);
    println!("TIME link, browser behind: {} ms median, {} slowest", ms(mid), ms(slow));
}

/// One message in a chat page with some 3000 elements: the row, the text, Enter. The old build runs it beside the new one.
#[test]
fn a_message_in_a_large_chat() {
    if no_turn() {
        return;
    }
    let w = TestWindow::open("speed-large", &[]);
    let mut own = Own::new("speed-large");
    let edge = OurEdge::start(&mut own, &page("chat-l.html"));
    edge.on_top();
    let read = || Reader::new().read(edge.window, Duration::from_secs(5)).unwrap_or_default();
    until("the message box", Duration::from_secs(60), || read().iter().any(|c| c.seen.name == "Message"));
    let (mut took, mut enter) = ([const { vec![] }; 4], [const { vec![] }; 4]);
    for i in 1..=RUNS {
        let (who, row) =
            if i.is_multiple_of(2) { ("N1E6", "N1E6 (direct message)") } else { ("N1E6 fans", "N1E6 fans, 12 members") };
        let (mut t, _) = task_named(&w, &format!("large{i}"), 10);
        t.approvals.trust = sc_core::rules::Trust::Full;
        let message = Place::named(Kind::Edit, "Message");
        let steps = [
            (Place::named(Kind::Link, row), Step { action: Action::Press, expect: Expect::Nothing }),
            (message.clone(), write(&format!("Hello {i}"))),
            (message, Step { action: Action::Keys("enter".into()), expect: Expect::Nothing }),
        ];
        let start = Instant::now();
        for (k, (place, step)) in steps.iter().enumerate() {
            let one = Instant::now();
            let r = t.step(edge.window, place, step, &mut |_| true).unwrap();
            assert!(k == 2 || matches!(r, sc_core::result::StepResult::Seen(_)), "message {i}, step {k}: {r:?}");
            took[k].push(one.elapsed());
        }
        (0..4).for_each(|k| enter[k].push(t.parts[k]));
        took[3].push(start.elapsed());
        until("the message in the list", Duration::from_secs(5), || {
            sc_hands::reader::window_title(edge.window).contains(&format!("| {i} sent, {who}: Hello {i}"))
        });
    }
    for (what, t) in ["row", "text", "Enter", "whole message"].into_iter().zip(took) {
        let (mid, slow) = median(t);
        println!("TIME large chat, {what}: {} ms median, {} slowest", ms(mid), ms(slow));
    }
    let [find, check, act, prove] = enter.map(|t| ms(median(t).0));
    println!("TIME large chat, Enter: find {find}, check {check}, act {act}, prove {prove}");
}
