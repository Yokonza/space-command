//! r38a: one window's controls as Hands' reader gives them (the Items of a `Read`), as one JSON line, for the
//! fixtures of brain/tests/r38_whole.rs. `cargo run --release -p sc-hands --example fixture80 -- <window number>`
use sc_core::protocol::Item;

fn main() {
    sc_hands::init();
    let w: u64 = std::env::args().nth(1).and_then(|a| a.parse().ok()).expect("a window number");
    let read = sc_hands::reader::Reader::new().read(w, std::time::Duration::from_secs(10)).expect("the window could not be read");
    let items: Vec<Item> = read
        .iter()
        .enumerate()
        .map(|(i, c)| Item {
            n: i as u32 + 1,
            kind: c.seen.kind,
            name: c.seen.name.clone(),
            value: c.value.clone(),
            area: [c.area.left, c.area.top, c.area.right, c.area.bottom],
            enabled: c.enabled,
            on: c.on,
            password: c.seen.password,
        })
        .collect();
    println!("{}", serde_json::to_string(&items).expect("json"));
}
