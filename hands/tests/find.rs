//! Control search (review 6, #6): finds rows out of sight, with their cells, in testwin only.
mod common;
use common::TestWindow;
use sc_core::protocol::*;
use sc_core::session::Control as Stop;
use sc_core::step::Kind;
use sc_hands::server::Hands;
use std::sync::Arc;
use std::sync::mpsc::channel;

fn hands(mode: Mode) -> Hands {
    let (tell, _) = channel();
    let mut h = Hands::new(Arc::new(Stop::default()), tell);
    h.handle(Cmd::Settings(HandsSettings {
        stop_key: String::new(),
        talk_key: String::new(),
        bar_key: String::new(),
        blocked_programs: vec![],
        takeover: true,
        others_input: false,
        undo_in_memory: false,
        mode,
        send_screen: SendScreen::Window,
        pointer_ms: 40,
        limits: Default::default(),
        trust: sc_core::rules::Trust::EachApp,
        folders: vec![],
    }))
    .unwrap();
    h
}

fn find(h: &mut Hands, window: u64, text: &str, kind: Option<Kind>, within: Option<&str>) -> (u64, Vec<Found>, bool) {
    let cmd = Cmd::Find { window: Some(window), text: text.into(), kind, within: within.map(Into::into), max: None };
    match h.handle(cmd).unwrap() {
        Reply::Found { read, window: w, matches, more } => {
            assert_eq!(w, window);
            (read, matches, more)
        }
        r => panic!("{r:?}"),
    }
}

#[test]
fn finds_a_row_out_of_sight_and_scrolls_it_into_view_only_when_acting() {
    if common::no_turn() {
        return;
    }
    let w = TestWindow::open("find-rows", &["--rows", "100"]);
    let mut ask = hands(Mode::Ask);
    let (_, m, more) = find(&mut ask, w.handle, "row 77", None, None);
    assert!(!more);
    assert_eq!(m.len(), 1, "{m:?}");
    assert_eq!((m[0].item.kind, m[0].item.name.as_str()), (Kind::ListItem, "Row 77"));
    assert!(!m[0].shown && m[0].item.n == 0, "Ask mode must not scroll: {m:?}");

    let mut act = hands(Mode::Act);
    let (read, m, _) = find(&mut act, w.handle, "Row 77", Some(Kind::ListItem), None);
    assert!(m[0].shown && m[0].item.n > 0, "{m:?}");
    // The number belongs to the fresh reading the answer names.
    match act.handle(Cmd::Read { window: Some(w.handle) }).unwrap() {
        Reply::Controls { read: again, controls, .. } => {
            assert_eq!(again, read + 1);
            assert!(controls.iter().any(|c| c.name == "Row 77"), "Row 77 is in view now");
        }
        r => panic!("{r:?}"),
    }
}

#[test]
fn a_table_row_comes_with_its_cells_and_the_list_is_bounded() {
    if common::no_turn() {
        return;
    }
    let w = TestWindow::open("find-table", &["--table"]);
    let mut h = hands(Mode::Ask);
    let (_, m, _) = find(&mut h, w.handle, "Customer 88", None, None);
    assert_eq!(m.len(), 1, "{m:?}");
    assert_eq!(m[0].cells, ["Order 88", "Customer 88", "286.00"], "{m:?}");
    assert!(!m[0].shown);

    // "Order 5", "Order 50" .. "Order 59": eleven rows, ten listed.
    let (_, m, more) = find(&mut h, w.handle, "Order 5", Some(Kind::ListItem), Some("Orders"));
    assert_eq!(m.len(), 10, "{m:?}");
    assert!(more);
    assert!(m.iter().all(|f| f.item.name.starts_with("Order 5") && f.cells.len() == 3), "{m:?}");

    let e = h.handle(Cmd::Find {
        window: Some(w.handle),
        text: "Row 1".into(),
        kind: None,
        within: Some("No such".into()),
        max: None,
    });
    assert!(e.unwrap_err().contains("No such"));
    assert!(h.handle(Cmd::Find { window: Some(w.handle), text: " ".into(), kind: None, within: None, max: None }).is_err());
}
