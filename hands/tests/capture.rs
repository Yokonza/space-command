//! r25b: screenshots the person asks for, of our own test window only. Screen test: runs only in a screen turn.
//! It puts a picture on the clipboard, so the clipboard's text is backed up to D:\build\test-backups\clipboard\ first
//! and put back after (also at the start of a run, when an earlier run died before it could).
mod common;
use sc_core::protocol::*;
use sc_core::session::Control as Stop;
use sc_hands::server::Hands;
use std::path::PathBuf;
use std::sync::Arc;
use windows::Win32::Foundation::{HANDLE, HGLOBAL};
use windows::Win32::System::DataExchange::*;
use windows::Win32::System::Memory::*;

const CF_DIB: u32 = 8;
const CF_UNICODETEXT: u32 = 13;

fn backup() -> PathBuf {
    PathBuf::from(r"D:\build\test-backups\clipboard\text.txt")
}

/// Runs `f` with the clipboard open; None when another program holds it.
fn open<T>(f: impl FnOnce() -> T) -> Option<T> {
    for _ in 0..50 {
        if unsafe { OpenClipboard(None) }.is_ok() {
            let r = f();
            let _ = unsafe { CloseClipboard() };
            return Some(r);
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    None
}

/// The bytes of clipboard format `format`.
fn clip(format: u32) -> Option<Vec<u8>> {
    open(|| unsafe {
        let h = GetClipboardData(format).ok()?;
        let mem = HGLOBAL(h.0);
        let p = GlobalLock(mem) as *const u8;
        let bytes = (!p.is_null()).then(|| std::slice::from_raw_parts(p, GlobalSize(mem)).to_vec());
        let _ = GlobalUnlock(mem);
        bytes
    })
    .flatten()
}

fn put_text(text: &str) {
    let wide: Vec<u16> = text.encode_utf16().chain([0]).collect();
    open(|| unsafe {
        let mem = GlobalAlloc(GMEM_MOVEABLE, wide.len() * 2).unwrap();
        std::ptr::copy_nonoverlapping(wide.as_ptr(), GlobalLock(mem) as *mut u16, wide.len());
        let _ = GlobalUnlock(mem);
        let _ = EmptyClipboard();
        let _ = SetClipboardData(CF_UNICODETEXT, Some(HANDLE(mem.0)));
    });
}

/// Puts back a backup left by a run that did not finish, then backs up the text there now.
fn save_clipboard() {
    if let Ok(old) = std::fs::read_to_string(backup()) {
        put_text(&old);
        std::fs::remove_file(backup()).unwrap();
    }
    if let Some(text) = sc_hands::input::clipboard_text() {
        std::fs::create_dir_all(backup().parent().unwrap()).unwrap();
        std::fs::write(backup(), text).unwrap();
    }
}

fn restore_clipboard() {
    if let Ok(old) = std::fs::read_to_string(backup()) {
        put_text(&old);
        let _ = std::fs::remove_file(backup());
    }
}

/// Width and height from a PNG's header.
fn png_size(png: &[u8]) -> (u32, u32) {
    assert_eq!(&png[1..4], b"PNG");
    let n = |i: usize| u32::from_be_bytes(png[i..i + 4].try_into().unwrap());
    (n(16), n(20))
}

/// Share of pixels where the clipboard picture (CF_DIB, bottom row first) equals the screen now.
fn same_as_screen(dib: &[u8], rect: [i32; 4]) -> f64 {
    let (w, h) = ((rect[2] - rect[0]) as usize, (rect[3] - rect[1]) as usize);
    assert_eq!(i32::from_le_bytes(dib[4..8].try_into().unwrap()) as usize, w);
    assert_eq!(i32::from_le_bytes(dib[8..12].try_into().unwrap()) as usize, h);
    let screen = sc_hands::shot::pixels(rect).unwrap();
    let stride = (w * 3).next_multiple_of(4);
    let same = (0..h)
        .flat_map(|y| (0..w).map(move |x| (x, y)))
        .filter(|&(x, y)| {
            let d = 40 + (h - 1 - y) * stride + x * 3;
            let s = (y * w + x) * 4;
            dib[d..d + 3] == screen[s..s + 3]
        })
        .count();
    same as f64 / (w * h) as f64
}

#[test]
fn a_screenshot_of_a_control_or_a_region_is_saved_and_copied() {
    if common::no_turn() {
        return;
    }
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let dir = std::env::temp_dir().join(format!("sc-captures-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    unsafe { std::env::set_var("SC_PICTURES", &dir) };
    save_clipboard();
    let win = common::TestWindow::open("capture", &["--form", "--front"]);
    std::thread::sleep(std::time::Duration::from_millis(500));
    let (tell, _) = std::sync::mpsc::channel();
    let mut h = Hands::new(Arc::new(Stop::default()), tell);
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let captured = |h: &mut Hands, area: Capture, name: &str| match h.handle(Cmd::Capture { area, name: Some(name.into()) }) {
            Ok(Reply::Captured { path, width, height }) => (PathBuf::from(path), width, height),
            other => panic!("{other:?}"),
        };
        // A named control: exactly its box, saved under its name and on the clipboard.
        let all = sc_hands::reader::Reader::new().read(win.handle, std::time::Duration::from_secs(5)).unwrap();
        let save = all.iter().find(|c| c.seen.name == "Save note").expect("the Save note button");
        let a = save.area;
        let rect = [a.left, a.top, a.right, a.bottom];
        let control = Capture::Control { window: Some(win.handle), name: "Save note".into() };
        let (path, w, ht) = captured(&mut h, control, "save button");
        assert_eq!(path, dir.join("save button.png"), "the reply names the saved file");
        assert_eq!((w, ht), ((rect[2] - rect[0]) as u32, (rect[3] - rect[1]) as u32));
        assert_eq!(png_size(&std::fs::read(&path).unwrap()), (w, ht));
        let dib = clip(CF_DIB).expect("a picture on the clipboard");
        let share = same_as_screen(&dib, rect);
        let mid = [(rect[0] + rect[2]) / 2, (rect[1] + rect[3]) / 2];
        let over = sc_hands::reader::window_title(sc_hands::reader::root_at(mid));
        let pointer = sc_hands::input::cursor();
        // r35t: says who was over it, so a failure tells another program from a race of ours.
        assert!(
            share > 0.98,
            "the clipboard picture is the control as on screen: {share:.3} same, over \"{over}\", pointer {pointer:?} in {rect:?}"
        );

        // A region of the window, by screen pixels.
        let r = sc_hands::shot::area_rect(&Area::Window(win.handle)).unwrap();
        let region = [r[0] + 20, r[1] + 40, r[0] + 220, r[1] + 140];
        let (path, w, ht) = captured(&mut h, Capture::Region { x: region[0], y: region[1], w: 200, h: 100 }, "part");
        assert_eq!((w, ht), (200, 100));
        assert_eq!(png_size(&std::fs::read(&path).unwrap()), (200, 100));
        assert!(same_as_screen(&clip(CF_DIB).unwrap(), region) > 0.98, "the region as on screen");

        // What must not show (blocked programs, our own windows) is flat grey.
        let (_, bgr, w, _) =
            sc_hands::shot::capture(region, &[[region[0], region[1], region[0] + 10, region[1] + 10]], None).unwrap();
        assert_eq!(&bgr[0..3], &[0x80, 0x80, 0x80]);
        assert_ne!(w, 0);

        // In a task, only its own window.
        h.handle(Cmd::Scope { task: "cap".into(), window: Some(win.handle), reach: Reach::Listed, named: false }).unwrap();
        let inn = |area: Capture| Cmd::In { task: "cap".into(), ask: Box::new(Cmd::Capture { area, name: None }) };
        assert!(matches!(h.handle(inn(Capture::Window { window: Some(win.handle), title: None })), Ok(Reply::Captured { .. })));
        assert!(h.handle(inn(Capture::Screen)).is_err(), "a task never takes the whole screen");
        assert!(h.handle(inn(Capture::Region { x: r[2] + 5, y: r[1], w: 50, h: 50 })).is_err(), "outside its window");
    }));
    restore_clipboard();
    let _ = std::fs::remove_dir_all(&dir);
    if let Err(e) = result {
        std::panic::resume_unwind(e);
    }
}

static ONE: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Review of r25b, #1: a blocked program's window is refused even when another window covers it (then it would be
/// drawn by PrintWindow, which paints no grey). #2: a part sticking out of a covered window gives the inside part,
/// never a panic.
#[test]
fn a_covered_private_window_is_refused_and_a_part_outside_is_cut() {
    if common::no_turn() {
        return;
    }
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let target = common::TestWindow::open("capcover", &["--form"]);
    let over = common::TestWindow::open("capover", &["--top"]);
    std::thread::sleep(std::time::Duration::from_millis(400));
    let r = sc_hands::shot::area_rect(&Area::Window(target.handle)).unwrap();
    assert!(sc_hands::shot::covered(target.handle, r), "the second window must cover the first");
    // #2: 40 px above the window's top, 60 px inside it.
    let out = [r[0] + 10, r[1] - 40, r[0] + 110, r[1] + 60];
    let (_, bgr, w, h) = sc_hands::shot::capture(out, &[], Some(target.handle)).expect("no panic, the inside part");
    assert_eq!((w, h, bgr.len()), (100, 60, 100 * 60 * 3));
    // #1
    let (tell, _) = std::sync::mpsc::channel();
    let mut hands = Hands::new(Arc::new(Stop::default()), tell);
    hands
        .handle(Cmd::Settings(HandsSettings {
            stop_key: String::new(),
            talk_key: String::new(),
            bar_key: String::new(),
            blocked_programs: vec!["testwin.exe".into()],
            takeover: true,
            others_input: false,
            undo_in_memory: false,
            mode: Mode::Act,
            send_screen: SendScreen::Screen,
            pointer_ms: 40,
            limits: Default::default(),
            trust: sc_core::rules::Trust::EachApp,
            folders: vec![],
        }))
        .unwrap();
    let dir = std::env::temp_dir().join(format!("sc-captures-private-{}", std::process::id()));
    unsafe { std::env::set_var("SC_PICTURES", &dir) };
    // A wrong capture would put a picture on the clipboard: its text is backed up first.
    save_clipboard();
    let got = hands.handle(Cmd::Capture { area: Capture::Window { window: Some(target.handle), title: None }, name: None });
    restore_clipboard();
    assert!(got.as_ref().is_err_and(|e| e.contains("private")), "{got:?}");
    assert!(!dir.exists() || std::fs::read_dir(&dir).unwrap().next().is_none(), "nothing saved");
    let _ = std::fs::remove_dir_all(dir);
    drop(over);
}
