//! Setting `undo_in_memory` (History Off) through the server: what was done can be taken back, and no trace of it is on
//! disk. A rename in a folder of its own: no window, no mouse, no keys.
use sc_core::protocol::*;
use sc_core::step::{Action, FileOp};
use sc_hands::server::Hands;

#[test]
fn with_history_off_undo_works_and_nothing_is_on_disk() {
    let dir = std::env::temp_dir().join(format!("sc-undo-server-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let data = dir.join("data");
    std::fs::create_dir_all(&data).unwrap();
    // SAFETY: the only test of this file, before any other thread reads it.
    unsafe { std::env::set_var("SC_HANDS_DATA", &data) };
    let (tell, _asked) = std::sync::mpsc::channel();
    let mut h = Hands::new(Default::default(), tell);
    let history = |h: &mut Hands, off: bool| {
        let s = HandsSettings {
            stop_key: String::new(),
            talk_key: String::new(),
            bar_key: String::new(),
            blocked_programs: vec![],
            takeover: false,
            others_input: false,
            undo_in_memory: off,
            mode: Mode::Act,
            send_screen: SendScreen::Never,
            pointer_ms: 40,
            limits: Default::default(),
            trust: sc_core::rules::Trust::Full,
            folders: vec![],
        };
        h.handle(Cmd::Settings(s)).unwrap();
    };
    let rename = |h: &mut Hands, task: &str, from: &str, to: &str| {
        std::fs::write(dir.join(from), "x").unwrap();
        h.handle(Cmd::Scope { task: task.into(), window: None, reach: Reach::Listed, named: false }).unwrap();
        h.handle(Cmd::Begin { task: task.into(), name: "x".into(), max_steps: 5 }).unwrap();
        let action = Act::Do(Action::File(FileOp::Rename { path: dir.join(from), to: to.into() }));
        let r =
            h.handle(Cmd::Step { task: task.into(), n: 1, read: None, window: 0, target: Target::Nothing, action, expect: None });
        assert!(dir.join(to).exists(), "{r:?}");
        h.handle(Cmd::End { task: task.into(), planned: 1 }).unwrap();
    };
    let on_disk =
        || std::fs::read_dir(&data).unwrap().flatten().filter(|e| e.file_name().to_string_lossy().starts_with("undo")).count();

    // History on: the list is a file. That is what must go.
    history(&mut h, false);
    rename(&mut h, "one", "a.txt", "b.txt");
    assert_eq!(on_disk(), 1);
    history(&mut h, true);
    assert_eq!(on_disk(), 0, "the old list goes");
    rename(&mut h, "two", "c.txt", "d.txt");
    assert_eq!(on_disk(), 0);
    let r = h.handle(Cmd::CanUndo).unwrap();
    assert!(matches!(&r, Reply::CanUndo { what: Some(w), .. } if w.contains("d.txt")), "{r:?}");
    let r = h.handle(Cmd::Instant { text: "undo that".into(), window: None });
    assert!(dir.join("c.txt").exists() && !dir.join("d.txt").exists(), "{r:?}");
    assert_eq!(on_disk(), 0);
    let _ = std::fs::remove_dir_all(dir);
}
