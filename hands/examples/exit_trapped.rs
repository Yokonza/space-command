//! Used by the tests: closes while a worker is trapped in a frozen window.
use sc_hands::reader::Reader;
use std::time::Duration;
fn main() {
    sc_hands::init();
    let window = std::env::args().nth(1).unwrap().parse().unwrap();
    let mut r = Reader::new();
    let _ = r.read(window, Duration::from_millis(50));
    sc_hands::exit(7)
}
