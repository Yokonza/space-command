//! Work beside the person. Its own test program, so no other test moves the pointer meanwhile.
mod common;
use common::*;
use std::sync::Mutex;

/// One test at a time: the other one moves the pointer on purpose.
static ONE: Mutex<()> = Mutex::new(());
use sc_core::result::StepResult;
use sc_core::step::{Action, Expect, Kind, Step};
use sc_hands::reader::{Place, Where};

/// Work beside the person (review 6, idea 3): UI Automation calls need neither the front nor the pointer, and the
/// journal says which way each step went.
#[test]
fn background_steps_leave_the_front_and_the_pointer_alone() {
    if common::no_turn() {
        return;
    }
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    use windows::Win32::Foundation::POINT;
    use windows::Win32::UI::WindowsAndMessaging::{GetCursorPos, GetForegroundWindow};
    let w = TestWindow::open("beside", &["--form"]);
    let now = || {
        let mut p = POINT::default();
        unsafe { GetCursorPos(&mut p) }.unwrap();
        (unsafe { GetForegroundWindow() }.0 as u64, p.x, p.y, person_input())
    };
    // The PC may be in use, so the person can move the pointer or type meanwhile: such a try is done again. A step
    // that moved it or sent input itself would fail every try.
    let mut tries = 0;
    let (before, after, journal) = loop {
        tries += 1;
        assert!(tries <= 10, "the front or the pointer moved during every try");
        w.reset();
        let id = format!("try{tries}");
        let (mut t, _) = task_named(&w, &id, 5);
        let before = now();
        let wrap = Place::named(Kind::CheckBox, "Wrap lines");
        let on = Step { action: Action::SetSwitch(true), expect: Expect::SwitchIs(true) };
        assert_eq!(t.step(w.handle, &body(), &write("beside you"), &mut |_| true).unwrap(), CHECKED);
        assert_eq!(t.step(w.handle, &wrap, &on, &mut |_| true).unwrap(), CHECKED);
        assert_eq!(t.step(w.handle, &button("Save note"), &press(note(&w, "beside you")), &mut |_| true).unwrap(), CHECKED);
        // Scoreboard tasks 2 and 5: a form field, and a row out of sight.
        let city = Place::named(Kind::Edit, "City");
        assert_eq!(t.step(w.handle, &city, &write("Sylhet"), &mut |_| true).unwrap(), CHECKED);
        let row = Place::named(Kind::ListItem, "Row 37");
        let r = t.step(w.handle, &row, &Step { action: Action::Select, expect: Expect::Nothing }, &mut |_| true).unwrap();
        assert!(matches!(r, StepResult::Seen(_)), "{r:?}");
        let after = now();
        drop(t);
        if after == before || tries == 10 {
            break (before, after, std::fs::read_to_string(w.folder.join(format!("{id}.jsonl"))).unwrap());
        }
    };
    println!("still try {tries}");
    assert_eq!(after, before, "a background step moved the front or the pointer");
    let ways: Vec<_> = journal.lines().filter(|l| l.starts_with("{\"Way\"")).collect();
    assert_eq!(ways.len(), 5, "{journal}");
    assert!(ways.iter().all(|l| l.contains("\"way\":\"background\"") && l.contains("\"kept\":true")), "{ways:?}");
    // Real input says why it needed the front (here the pointer, which it then puts back).
    let mut r = windows::Win32::Foundation::RECT::default();
    unsafe {
        windows::Win32::UI::WindowsAndMessaging::GetWindowRect(windows::Win32::Foundation::HWND(w.handle as *mut _), &mut r)
    }
    .unwrap();
    let hover = Step { action: Action::Hover { at: [(r.left + r.right) / 2, (r.top + r.bottom) / 2] }, expect: Expect::Nothing };
    let at = Where::Point([(r.left + r.right) / 2, (r.top + r.bottom) / 2]);
    let (mut t, _) = task_named(&w, "hover", 1);
    let done = t.act(w.handle, &at, &hover, &mut |_| true).unwrap();
    drop(t);
    let _ = unsafe { windows::Win32::UI::WindowsAndMessaging::SetCursorPos(before.1, before.2) };
    let journal = std::fs::read_to_string(w.folder.join("hover.jsonl")).unwrap();
    assert!(!matches!(done, StepResult::Seen(_)) || journal.contains("\"way\":\"foreground: "), "{done:?} {journal}");
}

/// A switch has no press call. Pressing it flips it through UI Automation, not with the real mouse.
#[test]
fn a_switch_without_a_press_call_is_flipped_in_the_background() {
    if common::no_turn() {
        return;
    }
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let w = TestWindow::open("flip", &[]);
    let journal = beside_the_person(&w, |t| {
        w.reset();
        let wrap = Where::Control(Place::named(Kind::CheckBox, "Wrap lines"));
        let r = t.act(w.handle, &wrap, &Step { action: Action::Press, expect: Expect::SwitchIs(true) }, &mut |_| true).unwrap();
        assert!(matches!(r, StepResult::Seen(_)), "{r:?}");
    });
    assert!(journal.contains("\"way\":\"background\",\"kept\":true"), "{journal}");
}

/// A drop-down has no press call. Pressing it opens it through UI Automation, not with the real mouse.
#[test]
fn a_drop_down_is_opened_without_the_mouse() {
    if common::no_turn() {
        return;
    }
    use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
    use windows::Win32::UI::WindowsAndMessaging::SendDlgItemMessageW;
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let w = TestWindow::open("fold", &["--combo"]);
    let journal = beside_the_person(&w, |t| {
        let size = |m: u32, on: usize| unsafe { SendDlgItemMessageW(HWND(w.handle as *mut _), 240, m, WPARAM(on), LPARAM(0)) };
        size(0x014F /* CB_SHOWDROPDOWN */, 0);
        let combo = Where::Control(Place::named(Kind::ComboBox, "Size"));
        let r = t.act(w.handle, &combo, &Step { action: Action::Press, expect: Expect::Nothing }, &mut |_| true).unwrap();
        assert!(matches!(r, StepResult::Seen(_)), "{r:?}");
        assert_eq!(size(0x0157 /* CB_GETDROPPEDSTATE */, 0).0, 1, "the drop-down did not open");
    });
    assert!(journal.contains("\"way\":\"background\",\"kept\":true"), "{journal}");
}

/// "Scroll down" aimed at a drop-down: the wheel over it would choose another option.
#[test]
fn scrolling_never_changes_a_drop_down() {
    if common::no_turn() {
        return;
    }
    use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
    use windows::Win32::UI::WindowsAndMessaging::SendDlgItemMessageW;
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let w = TestWindow::open("wheel", &["--combo", "--front"]);
    let size = |m: u32, on: usize| unsafe { SendDlgItemMessageW(HWND(w.handle as *mut _), 240, m, WPARAM(on), LPARAM(0)) };
    size(0x014E /* CB_SETCURSEL */, 0);
    // A drop-down takes the wheel while it has the focus.
    size(0x0007 /* WM_SETFOCUS */, 0);
    let (mut t, _) = task_named(&w, "wheel", 1);
    let combo = Where::Control(Place::named(Kind::ComboBox, "Size"));
    let r = t.act(w.handle, &combo, &Step { action: Action::Scroll { down: true }, expect: Expect::Nothing }, &mut |_| true);
    std::thread::sleep(std::time::Duration::from_millis(300));
    assert_eq!(size(0x0147 /* CB_GETCURSEL */, 0).0, 0, "another option is chosen now: {r:?}");
    assert!(matches!(r.unwrap(), StepResult::DidNotHappen(_)));
}

/// Each option of a drop-down is chosen, also with nothing chosen yet and over another one.
#[test]
fn an_option_of_a_drop_down_is_chosen() {
    if common::no_turn() {
        return;
    }
    use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
    use windows::Win32::UI::WindowsAndMessaging::SendDlgItemMessageW;
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let w = TestWindow::open("choose", &["--combo"]);
    let now = |m: u32| unsafe { SendDlgItemMessageW(HWND(w.handle as *mut _), 240, m, WPARAM(0), LPARAM(0)) }.0;
    let mut bad = vec![];
    for (n, (i, option)) in [(0, "Small"), (1, "Medium"), (0, "Small"), (1, "Medium")].into_iter().enumerate() {
        let (mut t, _) = task_named(&w, &format!("choose{n}"), 1);
        let combo = Where::Control(Place::named(Kind::ComboBox, "Size"));
        let step = Step { action: Action::SetText(option.into()), expect: Expect::TextIs(option.into()) };
        let r = t.act(w.handle, &combo, &step, &mut |_| true).unwrap();
        // It took another one only after the result was read.
        std::thread::sleep(std::time::Duration::from_millis(300));
        let mut told = [0u16; 32];
        let len = unsafe { windows::Win32::UI::WindowsAndMessaging::GetDlgItemTextW(HWND(w.handle as *mut _), 102, &mut told) };
        let told = String::from_utf16_lossy(&told[..len as usize]);
        let (chosen, open) = (now(0x0147 /* CB_GETCURSEL */), now(0x0157 /* CB_GETDROPPEDSTATE */));
        if r != CHECKED || chosen != i || open != 0 || told != format!("size {i}") {
            bad.push(format!("{option}: {r:?}, chosen {chosen}, open {open}, the program heard \"{told}\""));
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// A drop-down asked for an option it does not have says which options it has, so the AI can pick
/// the real name (unseen board: Snipping Tool's "5 second delay", asked as "5 seconds").
#[test]
fn a_drop_down_without_that_option_names_its_options() {
    if common::no_turn() {
        return;
    }
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let w = TestWindow::open("options", &["--combo"]);
    beside_the_person(&w, |t| {
        let combo = Where::Control(Place::named(Kind::ComboBox, "Size"));
        let step = Step { action: Action::SetText("Large".into()), expect: Expect::Nothing };
        let r = t.act(w.handle, &combo, &step, &mut |_| true).unwrap();
        assert!(matches!(&r, StepResult::DidNotHappen(why) if why.contains("\"Small\"")), "{r:?}");
    });
}

/// 28 Dec: a list that closed before it was read made this a direct write, "sent, not proven", though Windows knows the
/// options of a closed one too.
#[test]
fn a_drop_down_whose_list_does_not_stay_open_still_names_and_takes_its_options() {
    if common::no_turn() {
        return;
    }
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let w = TestWindow::open("shut", &["--combo", "--shut"]);
    let combo = Where::Control(Place::named(Kind::ComboBox, "Size"));
    let pick = |id: &str, text: &str, expect| {
        let (mut t, _) = task_named(&w, id, 1);
        t.act(w.handle, &combo, &Step { action: Action::SetText(text.into()), expect }, &mut |_| true).unwrap()
    };
    let r = pick("large", "Large", Expect::Nothing);
    assert!(matches!(&r, StepResult::DidNotHappen(why) if why.contains("\"Small\", \"Medium\"")), "{r:?}");
    assert_eq!(pick("medium", "Medium", Expect::TextIs("Medium".into())), CHECKED);
}

/// A step that took the front gives it back to the window the person had there, after its result is decided.
#[test]
fn the_front_goes_back_to_the_person_after_a_foreground_step() {
    if common::no_turn() {
        return;
    }
    use sc_core::step::WindowAction;
    use windows::Win32::Foundation::POINT;
    use windows::Win32::UI::WindowsAndMessaging::{GetCursorPos, GetForegroundWindow, SetCursorPos};
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let w = TestWindow::open("giveback", &[]);
    let person = TestWindow::open("person", &[]);
    let mut p = POINT::default();
    unsafe { GetCursorPos(&mut p) }.unwrap();
    let front = Step { action: Action::Window(WindowAction::Front), expect: Expect::Nothing };
    let (mut wt, _) = task_named(&w, "lift", 1);
    let _ = wt.act(w.handle, &Where::Window, &front, &mut |_| true);
    drop(wt);
    let at = side_by_side(&w, &person);
    let click = Step { action: Action::Click { at, button: sc_core::protocol::Button::Left, times: 1 }, expect: Expect::Nothing };
    // A try in which the person used mouse or keys after our click must leave the front alone: it is done again.
    for n in 1..=10 {
        let (mut pt, _) = task_named(&person, &format!("front{n}"), 1);
        assert!(matches!(pt.act(person.handle, &Where::Window, &front, &mut |_| true).unwrap(), StepResult::Seen(_)));
        drop(pt);
        // Another program may take the front meanwhile; the front must go back to whatever was there.
        let had = unsafe { GetForegroundWindow() }.0 as u64;
        let quiet = person_input();
        let (mut t, _) = task_named(&w, &format!("click{n}"), 1);
        let done = t.act(w.handle, &Where::Point(at), &click, &mut |_| true).unwrap();
        drop(t);
        let now = unsafe { GetForegroundWindow() }.0 as u64;
        let person_touched = person_input() != quiet;
        let _ = unsafe { SetCursorPos(p.x, p.y) };
        let journal = std::fs::read_to_string(w.folder.join(format!("click{n}.jsonl"))).unwrap();
        println!("try {n}: result {done:?}, front back: {}, the person's window had it: {}", now == had, had == person.handle);
        assert!(matches!(done, StepResult::Seen(_)), "{done:?} {journal}");
        assert!(journal.contains("\"way\":\"foreground: ") && journal.contains("\"kept\":false"), "{journal}");
        assert!(!person_touched || n < 10, "the person used mouse or keys during every try, so the front was left alone");
        if !person_touched {
            assert_ne!(had, w.handle);
            assert_eq!(now, had, "the front did not go back");
            return;
        }
    }
}

/// A click on a point under another window is refused, and another program's always-on-top window may sit where
/// ours opened. So the task window goes where its middle is not covered, the person's window beside it. Returns
/// that middle.
fn side_by_side(w: &TestWindow, person: &TestWindow) -> [i32; 2] {
    use windows::Win32::Foundation::{HWND, POINT, RECT};
    use windows::Win32::UI::WindowsAndMessaging::{
        GA_ROOT, GetAncestor, GetSystemMetrics, GetWindowRect, SM_CXSCREEN, SM_CYSCREEN, SWP_NOSIZE, SWP_NOZORDER, SetWindowPos,
        WindowFromPoint,
    };
    let (hw, mut r) = (HWND(w.handle as *mut _), RECT::default());
    let rect = |r: &mut RECT| unsafe { GetWindowRect(hw, r) }.unwrap();
    let middle = |r: &RECT| [(r.left + r.right) / 2, (r.top + r.bottom) / 2];
    let ours = |at: [i32; 2]| unsafe { GetAncestor(WindowFromPoint(POINT { x: at[0], y: at[1] }), GA_ROOT) } == hw;
    rect(&mut r);
    let (width, height) = (r.right - r.left, r.bottom - r.top);
    let (sw, sh) = unsafe { (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN)) };
    let spots = (0..sh - height).step_by(100).flat_map(|y| (0..sw - width).step_by(100).map(move |x| (x, y)));
    // The person's window goes right or left of it, whole on the screen: past the edge its pointer has no place to be.
    let beside = |r: &RECT| [r.right + 10, r.left - 10 - width].into_iter().find(|x| (0..=sw - width).contains(x));
    for (x, y) in std::iter::once((r.left, r.top)).chain(spots) {
        unsafe { SetWindowPos(hw, None, x, y, 0, 0, SWP_NOSIZE | SWP_NOZORDER) }.unwrap();
        rect(&mut r);
        if ours(middle(&r)) && beside(&r).is_some() {
            break;
        }
    }
    let at = middle(&r);
    assert!(ours(at), "every spot on the screen is covered by another window");
    let x = beside(&r).expect("no room for two windows side by side");
    unsafe { SetWindowPos(HWND(person.handle as *mut _), None, x, r.top, 0, 0, SWP_NOSIZE | SWP_NOZORDER) }.unwrap();
    at
}

/// Review 10, #3: a Front the person asked for (Switch, Try it) is never given back, even when the person did not
/// touch mouse or keys. Give-back is only for a window a step brought forward on its own.
#[test]
fn an_asked_for_front_stays() {
    if common::no_turn() {
        return;
    }
    use windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow;
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let w = TestWindow::open("askedfront", &[]);
    let person = TestWindow::open("askedperson", &[]);
    let front = Step { action: Action::Window(sc_core::step::WindowAction::Front), expect: Expect::Nothing };
    let (mut pt, _) = task_named(&person, "front", 1);
    assert!(matches!(pt.act(person.handle, &Where::Window, &front, &mut |_| true).unwrap(), StepResult::Seen(_)));
    drop(pt);
    let (mut t, _) = task_named(&w, "lift", 1);
    let done = t.act(w.handle, &Where::Window, &front, &mut |_| true).unwrap();
    drop(t);
    std::thread::sleep(std::time::Duration::from_millis(300));
    assert!(matches!(done, StepResult::Seen(_)), "{done:?}");
    assert_eq!(unsafe { GetForegroundWindow() }.0 as u64, w.handle, "the asked-for front was given back");
}

/// Changes when the person uses mouse or keys (the hooks see real input only).
fn person_input() -> u64 {
    static WATCH: std::sync::Once = std::sync::Once::new();
    WATCH.call_once(|| {
        let (tell, keep) = std::sync::mpsc::channel();
        std::mem::forget(keep);
        sc_hands::hooks::start(std::sync::Arc::new(sc_core::session::Control::default()), tell).unwrap();
    });
    sc_hands::hooks::person_input()
}

/// Runs one background step in a new task each try and returns its journal. A try in which the person (or another
/// program) used mouse or keys is done again, so "kept" is not spoiled by them. Background steps send no input, so a
/// step that did would change the last input itself and fail every try.
fn beside_the_person(w: &TestWindow, mut each: impl FnMut(&mut sc_hands::act::Task)) -> String {
    for n in 1..=10 {
        let id = format!("try{n}");
        let (mut t, _) = task_named(w, &id, 1);
        let quiet = person_input();
        each(&mut t);
        drop(t);
        let journal = std::fs::read_to_string(w.folder.join(format!("{id}.jsonl"))).unwrap();
        if journal.contains("\"kept\":true") || person_input() == quiet || n == 10 {
            return journal;
        }
    }
    unreachable!()
}

/// Settings, opened in the test room only and closed again also when the test fails.
struct StoreApp(u64);
impl StoreApp {
    fn open() -> Self {
        use sc_hands::reader::window_title;
        let _ = std::process::Command::new("explorer.exe").arg("ms-settings:about").status();
        let mut had = (0, std::time::Instant::now());
        let end = had.1 + std::time::Duration::from_secs(30);
        // In front for two seconds: a cold start takes the front again once its page is there.
        while had.0 == 0 || had.1.elapsed() < std::time::Duration::from_secs(2) {
            let now = own::front();
            assert!(std::time::Instant::now() < end, "Settings did not come to the front, {:?} has it", window_title(now));
            if now != had.0 || window_title(now) != "Settings" {
                had = (if window_title(now) == "Settings" { now } else { 0 }, std::time::Instant::now());
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        Self(had.0)
    }
}
impl Drop for StoreApp {
    fn drop(&mut self) {
        use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
        use windows::Win32::UI::WindowsAndMessaging::{IsWindow, PostMessageW, WM_CLOSE};
        let h = HWND(self.0 as *mut _);
        for _ in 0..50 {
            if !unsafe { IsWindow(Some(h)) }.as_bool() {
                return;
            }
            let _ = unsafe { PostMessageW(Some(h), WM_CLOSE, WPARAM(0), LPARAM(0)) };
            std::thread::sleep(std::time::Duration::from_millis(200));
        }
    }
}

/// 28 Dec: a person has Settings open, a Store app, and gives an order. A step with their yes gets the front from it; a
/// no leaves it where it is.
#[test]
fn over_a_store_app_a_yes_gets_the_front_and_a_no_does_not() {
    use sc_core::step::WindowAction;
    // Outside the room Settings may be the person's own.
    if common::no_turn() || !common::in_room() {
        return;
    }
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let w = TestWindow::open("overstore", &[]);
    let theirs = StoreApp::open();
    let act = |id: &str, yes: bool, action: WindowAction| {
        let (mut t, _) = task_named(&w, id, 1);
        t.ask_front = Some(Box::new(move |_| yes));
        let r = t.act(w.handle, &Where::Window, &Step { action: Action::Window(action), expect: Expect::Nothing }, &mut |_| true);
        (r.unwrap(), own::front())
    };
    for (id, action) in [("nofront", WindowAction::Front), ("nomax", WindowAction::Maximise)] {
        let (r, front) = act(id, false, action);
        assert!(matches!(r, StepResult::DidNotHappen(_)), "{r:?}");
        assert_eq!(front, theirs.0, "a no, and Settings lost the front");
    }
    for id in ["yesfront", "yesafterkey"] {
        let (r, front) = act(id, true, WindowAction::Front);
        let has = sc_hands::reader::window_title(front);
        assert!(matches!(r, StepResult::Seen(_)) && front == w.handle, "{id}: {r:?}, in front {has:?}");
        // Again after the person's last key went to Settings.
        common::to_front(theirs.0);
        press_as_person(windows::Win32::UI::Input::KeyboardAndMouse::VK_TAB);
        std::thread::sleep(std::time::Duration::from_secs(1));
    }
}

/// Review 9, section 6, item 3: a step that needs the front while the person's own window has it asks first. A no
/// leaves everything as it was; a yes acts and then gives back their window, its focused box, their selection there
/// and the pointer.
#[test]
fn a_step_that_needs_the_front_asks_first_and_gives_the_persons_place_back() {
    if common::no_turn() {
        return;
    }
    use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};
    use windows::Win32::Foundation::{HWND, LPARAM, POINT, RECT, WPARAM};
    use windows::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
    use windows::Win32::UI::Input::KeyboardAndMouse::SetFocus;
    use windows::Win32::UI::WindowsAndMessaging::{
        GUITHREADINFO, GetCursorPos, GetDlgItem, GetForegroundWindow, GetGUIThreadInfo, GetWindowRect, GetWindowThreadProcessId,
        SendMessageW, SetCursorPos,
    };
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let w = TestWindow::open("needfront", &[]);
    let person = TestWindow::open("mine", &["--front"]);
    let hp = HWND(person.handle as *mut _);
    let at = side_by_side(&w, &person);
    let mut r = RECT::default();
    unsafe { GetWindowRect(hp, &mut r) }.unwrap();
    let park = [r.left + 40, r.top + 470];
    let body = unsafe { GetDlgItem(Some(hp), 101) }.unwrap();
    person.set_body("quick brown fox");
    // The person's place: their window in front, its Body box focused with "brown" selected, the pointer parked.
    let set_up = |id: &str| {
        let front = Step { action: Action::Window(sc_core::step::WindowAction::Front), expect: Expect::Nothing };
        let (mut pt, _) = task_named(&person, id, 1);
        assert!(matches!(pt.act(person.handle, &Where::Window, &front, &mut |_| true).unwrap(), StepResult::Seen(_)));
        drop(pt);
        unsafe {
            let (me, them) = (GetCurrentThreadId(), GetWindowThreadProcessId(hp, None));
            let _ = AttachThreadInput(me, them, true);
            let _ = SetFocus(Some(body));
            let _ = AttachThreadInput(me, them, false);
            SendMessageW(body, 0xB1 /* EM_SETSEL */, Some(WPARAM(6)), Some(LPARAM(11)));
            SetCursorPos(park[0], park[1]).unwrap();
        }
    };
    let place = || unsafe {
        let front = GetForegroundWindow();
        let mut g = GUITHREADINFO { cbSize: size_of::<GUITHREADINFO>() as u32, ..Default::default() };
        let _ = GetGUIThreadInfo(GetWindowThreadProcessId(front, None), &mut g);
        let sel = SendMessageW(body, 0xB0 /* EM_GETSEL */, None, None).0;
        let mut p = POINT::default();
        GetCursorPos(&mut p).unwrap();
        (front.0 as u64, g.hwndFocus.0 as u64, (sel & 0xFFFF, sel >> 16), [p.x, p.y])
    };
    let click = Step { action: Action::Click { at, button: sc_core::protocol::Button::Left, times: 1 }, expect: Expect::Nothing };
    for yes in [false, true] {
        let asked = std::sync::Arc::new(AtomicUsize::new(0));
        // The PC may be in use: a try in which someone else took the front or moved the pointer is done again.
        let mut n = 0;
        let (before, after, done) = loop {
            n += 1;
            set_up(&format!("front{yes}{n}"));
            let before = place();
            let (mut t, _) = task_named(&w, &format!("need{yes}{n}"), 1);
            let count = asked.clone();
            t.ask_front = Some(Box::new(move |_| {
                count.fetch_add(1, SeqCst);
                yes
            }));
            let quiet = person_input();
            let done = t.act(w.handle, &Where::Point(at), &click, &mut |_| true).unwrap();
            drop(t);
            let after = place();
            let others = person_input() != quiet;
            if !others || n == 5 {
                break (before, after, done);
            }
        };
        assert_eq!(before.0, person.handle, "the person's window was not in front at the start");
        assert_eq!(before.1, body.0 as u64);
        assert!(asked.load(SeqCst) >= 1, "it took the front without asking: {done:?}");
        assert_eq!(matches!(done, StepResult::Seen(_)), yes, "{done:?}");
        assert_eq!(after, before, "the person's window, focus, selection or pointer did not come back (yes: {yes})");
    }
}

/// Security review of f31: a yes is for the window it was given for. Bringing a second window forward over the person's
/// window asks again.
#[test]
fn a_yes_for_one_window_is_not_used_for_another() {
    if common::no_turn() {
        return;
    }
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let (w, w2, person) = (TestWindow::open("yesone", &[]), TestWindow::open("yestwo", &[]), TestWindow::open("yesmine", &[]));
    let front = Step { action: Action::Window(sc_core::step::WindowAction::Front), expect: Expect::Nothing };
    for n in 1..=5 {
        let (mut pt, _) = task_named(&person, &format!("mine{n}"), 1);
        let _ = pt.act(person.handle, &Where::Window, &front, &mut |_| true);
        drop(pt);
        let quiet = person_input();
        let asked = std::sync::Arc::new(std::sync::Mutex::new(vec![]));
        let (mut t, _) = task_named(&w, &format!("two{n}"), 2);
        let said = asked.clone();
        t.ask_front = Some(Box::new(move |title| {
            said.lock().unwrap().push(title.to_string());
            true
        }));
        let first = t.act(w.handle, &Where::Window, &front, &mut |_| true).unwrap();
        // Their window is in front again (not by their own input, so it is still theirs).
        let (mut pt, _) = task_named(&person, &format!("again{n}"), 1);
        let _ = pt.act(person.handle, &Where::Window, &front, &mut |_| true);
        drop(pt);
        let second = t.act(w2.handle, &Where::Window, &front, &mut |_| true).unwrap();
        drop(t);
        if person_input() != quiet && n < 5 {
            continue;
        }
        assert!(matches!(first, StepResult::Seen(_)) && matches!(second, StepResult::Seen(_)), "{first:?} {second:?}");
        let asked = asked.lock().unwrap().clone();
        assert_eq!(asked.len(), 2, "asked only for {asked:?}");
        return;
    }
}

/// Security review of f31: every window step that activates a window over the person's window asks (Maximise too). Once
/// the task's own window is in front, not the person's, bringing it forward needs no question (parent's rule).
#[test]
fn every_way_to_take_the_front_asks_and_a_no_holds() {
    if common::no_turn() {
        return;
    }
    use sc_core::step::WindowAction;
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::IsZoomed;
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let (w, person) = (TestWindow::open("gate", &[]), TestWindow::open("gatemine", &[]));
    let step = |a| Step { action: Action::Window(a), expect: Expect::Nothing };
    for n in 1..=5 {
        let (mut pt, _) = task_named(&person, &format!("mine{n}"), 1);
        let _ = pt.act(person.handle, &Where::Window, &step(WindowAction::Front), &mut |_| true);
        drop(pt);
        let quiet = person_input();
        let asked = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let (mut t, _) = task_named(&w, &format!("gate{n}"), 2);
        let count = asked.clone();
        t.ask_front = Some(Box::new(move |_| {
            count.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            false
        }));
        let maxed = t.act(w.handle, &Where::Window, &step(WindowAction::Maximise), &mut |_| true).unwrap();
        let zoomed = unsafe { IsZoomed(HWND(w.handle as *mut _)) }.as_bool();
        // The task's window takes the front by other means, then the task tries again.
        let (mut other, _) = task_named(&w, &format!("other{n}"), 1);
        let _ = other.act(w.handle, &Where::Window, &step(WindowAction::Front), &mut |_| true);
        drop(other);
        let lifted = t.act(w.handle, &Where::Window, &step(WindowAction::Front), &mut |_| true).unwrap();
        drop(t);
        if person_input() != quiet && n < 5 {
            continue;
        }
        assert!(asked.load(std::sync::atomic::Ordering::SeqCst) >= 1, "maximised without asking: {maxed:?}");
        assert!(!zoomed && !matches!(maxed, StepResult::Seen(_)), "a no did not hold for Maximise: {maxed:?}");
        assert_eq!(asked.load(std::sync::atomic::Ordering::SeqCst), 1, "asked again with the person's window behind");
        assert!(matches!(lifted, StepResult::Seen(_)), "the task's own window in front was not brought forward: {lifted:?}");
        return;
    }
}

/// f31, parent's rule: a yes'd switch that later steps worked in gives the person's window back when the task ends; a
/// switch that was the whole task keeps the window in front.
#[test]
fn a_switch_used_for_work_is_given_back_at_the_end() {
    if common::no_turn() {
        return;
    }
    use windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow;
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let (w, person) = (TestWindow::open("backwork", &[]), TestWindow::open("backmine", &[]));
    let front = Step { action: Action::Window(sc_core::step::WindowAction::Front), expect: Expect::Nothing };
    let wrap = Where::Control(Place::named(Kind::CheckBox, "Wrap lines"));
    for work in [true, false] {
        for n in 1..=5 {
            let (mut pt, _) = task_named(&person, &format!("mine{work}{n}"), 1);
            let _ = pt.act(person.handle, &Where::Window, &front, &mut |_| true);
            drop(pt);
            w.reset();
            let quiet = person_input();
            let (mut t, _) = task_named(&w, &format!("back{work}{n}"), 2);
            t.ask_front = Some(Box::new(|_| true));
            let lifted = t.act(w.handle, &Where::Window, &front, &mut |_| true).unwrap();
            if work {
                let r = t.act(w.handle, &wrap, &Step { action: Action::Press, expect: Expect::SwitchIs(true) }, &mut |_| true);
                assert!(matches!(r, Ok(StepResult::Seen(_))), "{r:?}");
            }
            t.task_ended();
            drop(t);
            let after = unsafe { GetForegroundWindow() }.0 as u64;
            if person_input() != quiet && n < 5 {
                continue;
            }
            assert!(matches!(lifted, StepResult::Seen(_)), "{lifted:?}");
            assert_eq!(after, if work { person.handle } else { w.handle }, "work: {work}");
            break;
        }
    }
}

/// Review 11, #6: the planner's switch is its own task, held open for the whole request; the work runs in another
/// task. The server marks the held switch used when that work steps in its window (`worked_in`), so the person's
/// window comes back when the held task ends.
#[test]
fn a_switch_held_for_the_request_is_given_back_after_work_in_another_task() {
    if common::no_turn() {
        return;
    }
    use windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow;
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let (w, person) = (TestWindow::open("heldwork", &[]), TestWindow::open("heldmine", &[]));
    let front = Step { action: Action::Window(sc_core::step::WindowAction::Front), expect: Expect::Nothing };
    let wrap = Where::Control(Place::named(Kind::CheckBox, "Wrap lines"));
    for n in 1..=5 {
        let (mut pt, _) = task_named(&person, &format!("heldp{n}"), 1);
        let _ = pt.act(person.handle, &Where::Window, &front, &mut |_| true);
        drop(pt);
        w.reset();
        let quiet = person_input();
        let (mut switch, _) = task_named(&w, &format!("helds{n}"), 1);
        switch.ask_front = Some(Box::new(|_| true));
        let lifted = switch.act(w.handle, &Where::Window, &front, &mut |_| true).unwrap();
        let (mut work, _) = task_named(&w, &format!("heldw{n}"), 1);
        let r = work.act(w.handle, &wrap, &Step { action: Action::Press, expect: Expect::SwitchIs(true) }, &mut |_| true);
        switch.worked_in(w.handle);
        work.task_ended();
        switch.task_ended();
        let after = unsafe { GetForegroundWindow() }.0 as u64;
        if person_input() != quiet && n < 5 {
            continue;
        }
        assert!(matches!(lifted, StepResult::Seen(_)) && matches!(r, Ok(StepResult::Seen(_))), "{lifted:?} {r:?}");
        assert_eq!(after, person.handle);
        break;
    }
}
