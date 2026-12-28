//! Huge windows, in their own test program: reading one holds up every other read in the same program
//! (Windows' accessibility client), so beside other tests it made them time out.
mod common;
use common::TestWindow;
use sc_hands::reader::Reader;

/// The cut tested here (setting `limits.controls`, audit row 30).
const MAX_CONTROLS: usize = 2000;

fn cut_at_2000() {
    sc_hands::reader::MOST_CONTROLS.store(MAX_CONTROLS, std::sync::atomic::Ordering::Relaxed);
}
use std::time::{Duration, Instant};

/// Review 3, point 19: a window with 20,000 controls is read only up to the limit, and fast.
#[test]
fn huge_windows_stop_at_the_limit() {
    if common::no_turn() {
        return;
    }
    // A huge window is listed only up to the limit, and the count says the list was cut.
    cut_at_2000();
    let w = TestWindow::open("huge", &["--many", "2100"]);
    let (all, n) = Reader::new().read_counted(w.handle, Duration::from_secs(20)).unwrap();
    assert_eq!(all.len(), MAX_CONTROLS);
    assert!(n > MAX_CONTROLS, "{n}");
    drop(w);

    cut_at_2000();
    let w = TestWindow::open("twenty", &["--many", "9000", "--rows", "11000"]);
    let mut r = Reader::new();
    let mut times = vec![];
    for _ in 0..3 {
        let t = Instant::now();
        let (all, n) = r.read_counted(w.handle, Duration::from_secs(30)).unwrap();
        times.push(t.elapsed().as_millis());
        assert_eq!(all.len(), MAX_CONTROLS);
        assert!(n > MAX_CONTROLS, "{n}");
    }
    println!("20,000 controls, read up to the limit: {times:?} ms");
    // Measured in the room: 8.4 to 11.3 s.
    let most = if common::in_room() { 12_000 } else { 5000 };
    assert!(times.iter().min().unwrap() < &most, "{times:?}");
}
