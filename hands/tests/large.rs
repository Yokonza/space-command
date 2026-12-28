//! r33k 4: large and slow windows. A list of 5,000 rows, a page of 3,000 controls and an app that answers each
//! question slowly: the time to read, our memory, and an honest "I see only part of it", never "it is not there".

mod common;
use common::own::*;
use common::*;
use sc_core::result::StepResult;
use sc_hands::reader::{PART, Patience, Reader};
use std::time::{Duration, Instant};

fn memory_mb() -> f64 {
    let ps = format!("(Get-Process -Id {}).WorkingSet64", std::process::id());
    let out = std::process::Command::new("powershell").args(["-NoProfile", "-Command", &ps]).output().unwrap();
    String::from_utf8_lossy(&out.stdout).trim().parse::<f64>().unwrap_or(0.0) / 1_048_576.0
}

/// Reads as the server does: a busy app is waited for. Prints the time and our memory.
fn read(what: &str, window: u64) -> (usize, usize, Duration) {
    let (mut r, before) = (Reader::new(), memory_mb());
    let p = Patience { most: Duration::from_secs(30), allowed: &|| true, waiting: &|_| {} };
    let start = Instant::now();
    let (controls, total) = r.read_patient(window, Duration::from_secs(2), &p).expect(what);
    let took = start.elapsed();
    let total_said = if total == PART { "part (slow)".to_string() } else { total.to_string() };
    println!(
        "TIME read {what}: {took:?}, {} controls, total {total_said}, memory {before:.0} -> {:.0} MB",
        controls.len(),
        memory_mb()
    );
    (controls.len(), total, took)
}

#[test]
fn a_list_of_5000_rows_is_read() {
    if no_turn() {
        return;
    }
    let w = TestWindow::open("rows5000", &["--rows", "5000"]);
    // Only what is in sight is listed: the rows in the list's box.
    let (n, ..) = read("5,000 rows", w.handle);
    assert!(n > 0);
}

#[test]
fn a_slow_app_gives_the_part_it_read_and_never_says_not_there() {
    if no_turn() {
        return;
    }
    let w = TestWindow::open("slowanswers", &["--slow-ms", "20", "--rows", "300"]);
    // The read alone: measuring our memory starts PowerShell twice.
    let (n, total, took) = read("an app that answers each question in 20 ms", w.handle);
    assert!(n > 0 && total == PART, "{n} of {total}");
    assert!(took < Duration::from_secs(4), "{took:?}");
    let (mut t, _) = task(&w, 1);
    let r = t.step(w.handle, &button("Nowhere"), &press(sc_core::step::Expect::Nothing), &mut |_| true).unwrap();
    println!("SAID {r:?}");
    assert!(matches!(&r, StepResult::DidNotHappen(why) if why.contains("only part")), "{r:?}");
}

#[test]
fn a_page_of_3000_controls_is_read() {
    if no_turn() || !std::path::Path::new(EDGE).exists() {
        return;
    }
    let mut own = Own::new("many");
    let edge = OurEdge::start(&mut own, &page("many.html"));
    edge.on_top();
    until("the page", Duration::from_secs(20), || sc_hands::reader::window_title(edge.window).starts_with("Many"));
    // The title comes before the page has drawn its buttons.
    until("its buttons", Duration::from_secs(20), || {
        Reader::new().read(edge.window, Duration::from_secs(5)).is_ok_and(|c| c.len() > 100)
    });
    let (n, ..) = read("a page of 3,000 buttons", edge.window);
    assert!(n > 100, "{n}");
}
