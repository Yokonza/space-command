//! Reading a window from its picture: text painted with no names for UI Automation is found by OCR
//! and clicked, and the click is proven only by what the screen shows.
mod common;
use common::*;
use sc_core::protocol::*;
use sc_core::result::{Proof, StepResult};
use sc_core::session::Control as Stop;
use sc_core::step::{Action, Expect, Step};
use sc_hands::reader::Where;
use sc_hands::server::Hands;
use std::sync::Arc;
use std::time::{Duration, Instant};

const CANVAS: [i32; 4] = [10, 290, 410, 450];

fn hands() -> Hands {
    unsafe { std::env::set_var("SC_HANDS_DATA", std::env::temp_dir().join(format!("sc-hands-ocr-{}", std::process::id()))) };
    let (tell, _) = std::sync::mpsc::channel();
    let mut h = Hands::new(Arc::new(Stop::default()), tell);
    h.handle(Cmd::Settings(HandsSettings {
        stop_key: String::new(),
        talk_key: String::new(),
        bar_key: String::new(),
        blocked_programs: vec![],
        takeover: true,
        others_input: false,
        undo_in_memory: false,
        mode: Mode::Act,
        send_screen: SendScreen::Window,
        pointer_ms: 40,
        limits: Default::default(),
        trust: sc_core::rules::Trust::Serious,
        folders: vec![],
    }))
    .unwrap();
    h
}

fn read(h: &mut Hands, window: u64) -> (u64, Vec<Item>, u128) {
    let started = Instant::now();
    let r = h.handle(Cmd::Read { window: Some(window) }).unwrap();
    let ms = started.elapsed().as_millis();
    let Reply::Controls { read, controls, .. } = r else { panic!("{r:?}") };
    (read, controls, ms)
}

#[test]
fn finds_and_clicks_a_painted_save_word() {
    if common::no_turn() {
        return;
    }
    let w = TestWindow::open("painted", &["--painted", "--top"]);
    std::thread::sleep(Duration::from_millis(300));
    let mut h = hands();
    let (id, items, ms) = read(&mut h, w.handle);
    println!("read with OCR: {ms} ms; {:?}", items.iter().map(|i| (&i.name, i.area)).collect::<Vec<_>>());
    let picture: Vec<_> = items.iter().filter(|i| i.value.as_deref() == Some(sc_hands::ocr::MARK)).collect();
    assert_eq!(picture.iter().map(|i| i.name.as_str()).collect::<Vec<_>>(), ["Open", "Save", "Close"], "{picture:?}");
    let save = picture.iter().find(|i| i.name == "Save").unwrap();

    h.handle(Cmd::Begin { task: "p".into(), name: "painted".into(), max_steps: 5 }).unwrap();
    let step = |action: Act| Cmd::Step {
        task: "p".into(),
        n: 1,
        read: Some(id),
        window: w.handle,
        target: Target::Number(save.n),
        action,
        expect: None,
    };
    // A step on picture text looks again first, then acts. Pointing at it needs no yes.
    let started = Instant::now();
    let r = h.handle(step(Act::Hover)).unwrap();
    println!("fresh look and hover: {} ms", started.elapsed().as_millis());
    assert!(matches!(r, Reply::Step(StepResult::Seen(_))), "{r:?}");
    // Only a click makes sense on text in a picture.
    let r = h.handle(step(Act::Do(Action::SetText("x".into()))));
    assert!(matches!(&r, Ok(Reply::Step(sc_core::result::StepResult::Refused(e))) if e.contains("picture")), "{r:?}");
    // Hands clicks the middle of the box it read. The click itself needs the person's one yes for spots
    // without a name in this window, which a test cannot give through the server, so it goes to Task.
    let at = [(save.area[0] + save.area[2]) / 2, (save.area[1] + save.area[3]) / 2];
    let (mut task, _) = task(&w, 1);
    let click = Step { action: Action::Click { at, button: Button::Left, times: 1 }, expect: Expect::Nothing };
    let started = Instant::now();
    let r = task.act(w.handle, &Where::Point(at), &click, &mut |_| true).unwrap();
    println!("click and proof: {} ms", started.elapsed().as_millis());
    // The canvas marks each click, so the screen changed; never more proof than that.
    assert_eq!(r, StepResult::Seen(Proof::ScreenChanged));
    let log = w.file("clicks.log").expect("no click reached the canvas");
    let (x, y) = log.trim().split_once(',').map(|(x, y)| (x.parse::<i32>().unwrap(), y.parse::<i32>().unwrap())).unwrap();
    // "Save" is painted at canvas (160, 60), 32 px tall, about 65 px wide.
    assert!((CANVAS[0] + 160..CANVAS[0] + 240).contains(&x) && (CANVAS[1] + 60..CANVAS[1] + 95).contains(&y), "{x},{y}");

    // Before acting, Hands looks again: once the window moved, the word is not where it was read.
    use windows::Win32::UI::WindowsAndMessaging::{SWP_NOACTIVATE, SWP_NOSIZE, SWP_NOZORDER, SetWindowPos};
    let hwnd = windows::Win32::Foundation::HWND(w.handle as *mut _);
    unsafe { SetWindowPos(hwnd, None, 300, 200, 0, 0, SWP_NOACTIVATE | SWP_NOSIZE | SWP_NOZORDER) }.unwrap();
    std::thread::sleep(Duration::from_millis(200));
    let started = Instant::now();
    let r = h.handle(step(Act::Do(Action::Press)));
    println!("fresh look that failed: {} ms", started.elapsed().as_millis());
    assert!(format!("{r:?}").contains("no longer where it was read"), "{r:?}");
    // Timing on a full HD window.
    unsafe { SetWindowPos(hwnd, None, 0, 0, 1920, 1080, SWP_NOACTIVATE | SWP_NOZORDER) }.unwrap();
    std::thread::sleep(Duration::from_millis(200));
    let started = Instant::now();
    let texts = sc_hands::ocr::read(w.handle, sc_hands::ocr::client(w.handle)).unwrap();
    println!("OCR of a full HD window: {} ms, {} texts", started.elapsed().as_millis(), texts.len());
}

#[test]
fn a_window_with_named_controls_is_not_read_from_its_picture() {
    if common::no_turn() {
        return;
    }
    let w = TestWindow::open("rich", &[]);
    let mut h = hands();
    let (_, items, ms) = read(&mut h, w.handle);
    println!("read without OCR: {ms} ms");
    assert!(items.iter().all(|i| i.value.as_deref() != Some(sc_hands::ocr::MARK)));
}
