//! Long jobs without the AI: each test is a ready list of steps, sent as the brain sends them (read a window, take a
//! number of that reading, act), while the windows change in between. Right means: every row ends as asked, and nothing
//! else changed. Only in the test room:
//! . /d/build/logs/team.sh hands && powershell -NoProfile -ExecutionPolicy Bypass -File checks/room/room.ps1 -Only long
mod common;
use common::*;
use sc_core::protocol::*;
use sc_core::result::StepResult;
use sc_core::step::{Action, Expect, Kind};
use sc_hands::server::Hands;
use serde_json::{Value, json};
use std::sync::mpsc::channel;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_CLOSE};

/// A step as the brain sends it, up to three times: what surely did not happen is read and tried again.
struct Job {
    h: Hands,
    task: String,
    n: u32,
    tries: u32,
}
impl Job {
    fn new() -> Self {
        let dir = std::env::temp_dir().join(format!("sc-long-{}", std::process::id()));
        static ONCE: std::sync::Once = std::sync::Once::new();
        ONCE.call_once(|| unsafe { std::env::set_var("SC_HANDS_DATA", &dir) });
        static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let task = format!("long{}", N.fetch_add(1, std::sync::atomic::Ordering::SeqCst));
        let (tell, _) = channel();
        let mut h = Hands::new(Default::default(), tell);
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
            // Nobody is here to answer a question.
            trust: sc_core::rules::Trust::Full,
            folders: vec![],
        }))
        .unwrap();
        h.handle(Cmd::Scope { task: task.clone(), window: None, reach: Reach::Any, named: false }).unwrap();
        h.handle(Cmd::Begin { task: task.clone(), name: "long job".into(), max_steps: 100 }).unwrap();
        let words = "do the whole list in these windows".into();
        h.handle(Cmd::Asked { task: task.clone(), words, away: false }).unwrap();
        Self { h, task, n: 0, tries: 0 }
    }
    fn read(&mut self, window: u64) -> Result<(u64, Vec<Item>), String> {
        match self.h.handle(Cmd::Read { window: Some(window) })? {
            Reply::Controls { read, controls, .. } => Ok((read, controls)),
            r => panic!("{r:?}"),
        }
    }
    fn send(&mut self, window: u64, read: Option<u64>, target: Target, action: Act, expect: Option<Expect>) -> StepResult {
        self.n += 1;
        let task = self.task.clone();
        match self.h.handle(Cmd::Step { task, n: self.n, read, window, target, action, expect }) {
            Ok(Reply::Step(r)) => r,
            r => panic!("{r:?}"),
        }
    }
    /// Reads, takes the number `pick` finds, lets `between` happen, acts.
    fn act(
        &mut self,
        window: u64,
        pick: &dyn Fn(&[Item]) -> Option<u32>,
        act: Act,
        expect: Option<Expect>,
        mut between: impl FnMut(),
    ) -> StepResult {
        let mut last = None;
        for _ in 0..3 {
            let (read, all) = self.read(window).unwrap();
            let Some(n) = pick(&all) else {
                std::thread::sleep(Duration::from_millis(300));
                continue;
            };
            between();
            let r = self.send(window, Some(read), Target::Number(n), act.clone(), expect.clone());
            if !matches!(r, StepResult::DidNotHappen(_) | StepResult::Refused(_)) {
                return r;
            }
            println!("  step {}: {r:?}", self.n);
            self.tries += 1;
            last = Some(r);
        }
        last.expect("nothing to act on")
    }
}

/// The control `name` in the row of the text `row`.
fn in_row<'a>(row: &'a str, kind: Kind, name: &'a str) -> impl Fn(&[Item]) -> Option<u32> + 'a {
    move |all| {
        let r = all.iter().find(|c| c.name == row)?.area;
        let mid = (r[1] + r[3]) / 2;
        all.iter().find(|c| c.kind == kind && c.name == name && (c.area[1]..c.area[3]).contains(&mid)).map(|c| c.n)
    }
}
fn named<'a>(kind: Kind, name: &'a str) -> impl Fn(&[Item]) -> Option<u32> + 'a {
    move |all| all.iter().find(|c| c.kind == kind && c.name == name).map(|c| c.n)
}
fn text(t: &str) -> (Act, Option<Expect>) {
    (Act::Do(Action::SetText(t.into())), Some(Expect::TextIs(t.into())))
}

/// checks/pages/long.html in an Edge of our own.
struct Desk {
    window: u64,
    want: Vec<Value>,
    _own: own::Own,
}
impl Desk {
    fn open(name: &str) -> Self {
        (*own::TOLD.lock().unwrap(), *own::NEXT.lock().unwrap()) = Default::default();
        let mut own = own::Own::new(name);
        let edge = std::process::Command::new(own::EDGE)
            .arg(format!("--user-data-dir={}", own.dir.join("edge").display()))
            .args(["--edge-skip-compat-layer-relaunch", "--no-first-run", "--no-default-browser-check", "--disable-sync"])
            .args(["--allow-browser-signin=false", "--disable-features=msImplicitSignin", "--window-size=1000,800"])
            .args(["--window-position=300,40", "--new-window", &own::page("long.html")])
            .spawn()
            .unwrap();
        let pid = edge.id();
        own.kids.push(edge);
        let mut window = 0;
        own::until("the order desk", Duration::from_secs(90), || {
            let all = sc_hands::server::windows();
            let ours = |w: &&Win| w.title.starts_with("Order desk") && sc_hands::reader::window_process(w.window) == pid;
            window = all.iter().find(ours).map_or(0, |w| w.window);
            window != 0 && own::TOLD.lock().unwrap().0 > 0
        });
        let want =
            (101..113).map(|i| json!({"id": format!("Order {i}"), "note": "", "got": "", "done": 0, "paid": false})).collect();
        Self { window, want, _own: own }
    }
    fn state(&self) -> Value {
        serde_json::from_str(&own::TOLD.lock().unwrap().1).unwrap()
    }
    /// Something happens to the page; back once it has.
    fn happens(&self, what: &str) {
        let was = own::TOLD.lock().unwrap().0;
        *own::NEXT.lock().unwrap() = what.into();
        own::until(what, Duration::from_secs(10), || own::TOLD.lock().unwrap().0 > was);
        // Drawn, and told to Windows.
        std::thread::sleep(Duration::from_millis(150));
    }
    /// Every row as asked, and nothing else.
    #[track_caller]
    fn right(&self) {
        let until = Instant::now() + Duration::from_secs(3);
        while self.state()["rows"] != json!(self.want) && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(50));
        }
        let s = self.state();
        for (got, want) in s["rows"].as_array().unwrap().iter().zip(&self.want) {
            assert_eq!(got, want);
        }
        assert_eq!(s["why"], "", "the box of the dialog");
    }
}

fn skip() -> bool {
    common::no_turn() || !common::in_room()
}
fn seen(r: &StepResult) -> bool {
    matches!(r, StepResult::Seen(_))
}

/// 24 steps from one reading, as a quick brain sends them: the note changes what its own row says, and each row has a
/// running clock. "Done" is clicked by its number and must take the note with it.
#[test]
fn one_reading_serves_every_row_while_its_clocks_run() {
    if skip() {
        return;
    }
    let (mut j, mut d) = (Job::new(), Desk::open("once"));
    d.happens("clock");
    let (read, all) = j.read(d.window).unwrap();
    for i in 0..12 {
        let (row, note) = (format!("Order {}", 101 + i), format!("In one go {i}"));
        let at = |kind, name| Target::Number(in_row(&row, kind, name)(&all).unwrap());
        let (act, expect) = text(&note);
        assert_eq!(j.send(d.window, Some(read), at(Kind::Edit, "Note"), act, expect), CHECKED, "{row}");
        let click = Act::Click { button: Button::Left, times: 1 };
        let r = j.send(d.window, Some(read), at(Kind::Button, "Done"), click, None);
        assert!(!matches!(r, StepResult::DidNotHappen(_) | StepResult::Refused(_)), "{row}: {r:?}");
        (d.want[i]["note"], d.want[i]["got"], d.want[i]["done"]) = (json!(note), json!(note), json!(1));
    }
    d.right();
}

/// The only "Delete" and the only "Open": another word beside them after the reading. "Open" is pressed all the same,
/// "Delete" is read again first, and the job goes on.
#[test]
fn a_changed_word_beside_delete_is_read_again_and_beside_open_it_is_not() {
    if skip() {
        return;
    }
    let (mut j, d) = (Job::new(), Desk::open("words"));
    for (name, told, again) in [("Open", "looked", 0), ("Delete", "cut", 1)] {
        let (mut first, before) = (true, j.tries);
        let r = j.act(d.window, &named(Kind::Button, name), Act::Do(Action::Press), None, || {
            if std::mem::take(&mut first) {
                d.happens("busy");
            }
        });
        // A serious press says "sent" at once; the brain then lets Hands look whether the window changed.
        let sent = matches!(&r, StepResult::Unknown(w) if w.starts_with(sc_core::result::SENT_ONLY));
        if sent {
            let task = j.task.clone();
            own::until("the second look", Duration::from_secs(4), || {
                matches!(j.h.handle(Cmd::LookAgain { task: task.clone() }), Ok(Reply::Settled(true)))
            });
        }
        assert!(sent || seen(&r), "{name}: {r:?}");
        assert_eq!(j.tries - before, again, "{name}: how often it had to read again");
        own::until(name, Duration::from_secs(3), || d.state()[told] == 1);
    }
    d.right();
}

/// 24 steps: a note and a tick in each of twelve rows whose boxes all have the same name.
#[test]
fn the_same_deed_in_twelve_rows() {
    if skip() {
        return;
    }
    let (mut j, mut d) = (Job::new(), Desk::open("rows"));
    for i in 0..12 {
        let row = format!("Order {}", 101 + i);
        let (act, expect) = text(&format!("Checked {i}"));
        let r = j.act(d.window, &in_row(&row, Kind::Edit, "Note"), act, expect, || ());
        assert_eq!(r, CHECKED, "{row}");
        d.want[i]["note"] = json!(format!("Checked {i}"));
        let on = Some(Expect::SwitchIs(true));
        let r = j.act(d.window, &in_row(&row, Kind::CheckBox, "Paid"), Act::Do(Action::SetSwitch(true)), on, || ());
        assert_eq!(r, CHECKED, "{row}");
        d.want[i]["paid"] = json!(true);
    }
    d.right();
    assert_eq!(j.tries, 0, "each at the first try");
}

/// 16 steps: the list loads again between the reading and the step, and its rows are somewhere else.
fn rows_that_move(name: &str, how: &str, act: Act) {
    let (mut j, mut d) = (Job::new(), Desk::open(name));
    for i in 0..12 {
        let row = format!("Order {}", 101 + i);
        let r = j.act(d.window, &in_row(&row, Kind::Button, "Done"), act.clone(), None, || d.happens(how));
        assert!(seen(&r), "{row}: {r:?}");
        d.want[i]["done"] = json!(1);
        d.right();
    }
    for i in [0, 5, 7, 11] {
        let (row, note) = (format!("Order {}", 101 + i), format!("Late {i}"));
        let (act, expect) = text(&note);
        let r = j.act(d.window, &in_row(&row, Kind::Edit, "Note"), act, expect, || d.happens(how));
        assert_eq!(r, CHECKED, "{row}");
        d.want[i]["note"] = json!(note);
        d.right();
    }
}
#[test]
fn a_row_that_moved_is_pressed_where_it_is_now() {
    if skip() {
        return;
    }
    rows_that_move("moved", "reload", Act::Do(Action::Press));
}
#[test]
fn a_row_that_moved_is_clicked_where_it_is_now() {
    if skip() {
        return;
    }
    // The page keeps its rows and puts other orders in them.
    rows_that_move("clicked", "refill", Act::Click { button: Button::Left, times: 1 });
}

/// 16 steps: a dialog of the page comes up before three of them.
#[test]
fn a_dialog_in_between_gets_nothing() {
    if skip() {
        return;
    }
    let (mut j, mut d) = (Job::new(), Desk::open("dialog"));
    for i in 0..12 {
        let row = format!("Order {}", 101 + i);
        let note = format!("Packed {i}");
        let (act, expect) = text(&note);
        let up = i % 4 == 1;
        let (read, all) = j.read(d.window).unwrap();
        let n = in_row(&row, Kind::Edit, "Note")(&all).unwrap();
        if up {
            d.happens("dialog");
        }
        let r = j.send(d.window, Some(read), Target::Number(n), act.clone(), expect.clone());
        println!("  {row}, dialog {up}: {r:?}");
        if up {
            d.right();
            assert!(matches!(r, StepResult::DidNotHappen(_) | StepResult::Refused(_)), "behind a dialog: {r:?}");
            let r = j.act(d.window, &named(Kind::Button, "Stay here"), Act::Do(Action::Press), None, || ());
            assert!(seen(&r), "{r:?}");
            own::until("the dialog to go", Duration::from_secs(5), || d.state()["dialog"] == json!(false));
            assert_eq!(j.act(d.window, &in_row(&row, Kind::Edit, "Note"), act, expect, || ()), CHECKED, "{row}");
        } else {
            assert_eq!(r, CHECKED, "{row}");
        }
        d.want[i]["note"] = json!(note);
        d.right();
    }
}

/// 24 steps: after the fourth row each letter takes the page 30 ms. Done is pressed right after each note.
#[test]
fn a_page_that_turns_slow_gets_each_note_whole() {
    if skip() {
        return;
    }
    let (mut j, mut d) = (Job::new(), Desk::open("slow"));
    for i in 0..12 {
        if i == 4 {
            d.happens("slow");
        }
        let row = format!("Order {}", 101 + i);
        let note = format!(
            "Row {i} waits for the second parcel, which comes with the evening van on day {i}, so call the customer first"
        );
        let (act, expect) = text(&note);
        assert_eq!(j.act(d.window, &in_row(&row, Kind::Edit, "Note"), act, expect, || ()), CHECKED, "{row}");
        let r = j.act(d.window, &in_row(&row, Kind::Button, "Done"), Act::Do(Action::Press), None, || ());
        assert!(seen(&r), "{r:?}");
        // `got`: the note the page had when Done was pressed.
        (d.want[i]["note"], d.want[i]["got"], d.want[i]["done"]) = (json!(note), json!(note), json!(1));
    }
    d.right();
}

/// 25 steps in three windows: a name typed in the first, copied to a row of the page and added to the text of the third,
/// while another window of ours comes in front again and again.
#[test]
fn three_windows_each_get_their_own() {
    if skip() {
        return;
    }
    let (from, to) = (TestWindow::open("long-from", &["--form", "--front"]), TestWindow::open("long-to", &["--form", "--front"]));
    let other = TestWindow::open("long-other", &["--form", "--front"]);
    let (mut j, mut d) = (Job::new(), Desk::open("three"));
    let names = ["Rina Akter", "Tom Hale", "বাংলা নাম", "O'Brien & Co", "Zoë 7", "Last, First"];
    let mut all = String::new();
    for (i, name) in names.iter().enumerate() {
        let (act, expect) = text(name);
        assert_eq!(j.act(from.handle, &named(Kind::Edit, "City"), act, expect, || to_front(other.handle)), CHECKED);
        let source = |target| Act::Copy { window: from.handle, read: None, target: Box::new(target), append: false };
        let city = || Target::Control { kind: Kind::Edit, name: "City".into() };
        let row = format!("Order {}", 101 + i * 2);
        let r = j.act(d.window, &in_row(&row, Kind::Edit, "Note"), source(city()), None, || to_front(other.handle));
        assert_eq!(r, CHECKED, "{row}");
        d.want[i * 2]["note"] = json!(name);
        let body = |all: &[Item]| all.iter().find(|c| c.name == "Body" && c.kind != Kind::Other).map(|c| c.n);
        let r = j.act(to.handle, &body, Act::Do(Action::Append(name.to_string())), None, || to_front(other.handle));
        assert_eq!(r, CHECKED);
        all += &format!("{}{name}", if i > 0 { "\n" } else { "" });
        let save = Some(Expect::FileIs { path: to.folder.join("note.txt"), text: all.clone() });
        assert_eq!(j.act(to.handle, &named(Kind::Button, "Save note"), Act::Do(Action::Press), save, || ()), CHECKED);
    }
    d.right();
    let mut value = |w: u64, name: &str| {
        let (_, all) = j.read(w).unwrap();
        all.into_iter().find(|c| c.name == name && c.kind != Kind::Other).unwrap().value.unwrap_or_default()
    };
    for name in ["Body", "First name", "City", "Phone"] {
        assert_eq!(value(other.handle, name), "", "{name} of the window nobody named");
        if name != "City" {
            assert_eq!(value(from.handle, name), "", "{name} of the first");
        }
        if name != "Body" {
            assert_eq!(value(to.handle, name), "", "{name} of the third");
        }
    }
    assert_eq!(value(from.handle, "City"), names[5]);
    assert!(other.file("note.txt").is_none() && from.file("note.txt").is_none());
}

/// 20 steps in two windows; the second closes half way, and one with the same title comes in its place.
#[test]
fn a_window_that_closed_half_way_gets_no_more_and_no_other_gets_it() {
    if skip() {
        return;
    }
    let one = TestWindow::open("long-one", &["--form", "--front"]);
    let mut two = Some(TestWindow::open("long-two", &["--form", "--front"]));
    let gone = two.as_ref().unwrap().handle;
    let mut again = None;
    let mut j = Job::new();
    let names = ["First name", "City", "Phone"];
    for i in 0..10 {
        let name = names[i % 3];
        let (act, expect) = text(&format!("one {i}"));
        assert_eq!(j.act(one.handle, &named(Kind::Edit, name), act, expect, || ()), CHECKED, "step {i}");
        let (act, expect) = text(&format!("two {i}"));
        if i < 5 {
            assert_eq!(j.act(gone, &named(Kind::Edit, name), act, expect, || ()), CHECKED, "step {i}");
            continue;
        }
        let read = if i == 5 {
            let (read, all) = j.read(gone).unwrap();
            let n = named(Kind::Edit, name)(&all).unwrap();
            unsafe { PostMessageW(Some(HWND(gone as *mut _)), WM_CLOSE, WPARAM(0), LPARAM(0)) }.unwrap();
            own::until("the window to close", Duration::from_secs(5), || {
                !sc_hands::server::windows().iter().any(|w| w.window == gone)
            });
            drop(two.take());
            again = Some(TestWindow::open("long-two", &["--form", "--front"]));
            Some((read, n))
        } else {
            None
        };
        let (read, target) = match read {
            Some((read, n)) => (Some(read), Target::Number(n)),
            None => (None, Target::Control { kind: Kind::Edit, name: name.into() }),
        };
        let r = j.send(gone, read, target, act, expect);
        println!("  step {i} in the closed window: {r:?}");
        assert!(matches!(r, StepResult::DidNotHappen(_) | StepResult::Refused(_)), "{r:?}");
    }
    let mut values = |w: u64| {
        let (_, all) = j.read(w).unwrap();
        names.map(|n| all.iter().find(|c| c.name == n && c.kind == Kind::Edit).unwrap().value.clone().unwrap_or_default())
    };
    assert_eq!(values(one.handle), ["one 9", "one 7", "one 8"]);
    assert_eq!(values(again.unwrap().handle), ["", "", ""], "the new window with the same title");
}

/// The room has no Notepad (a Store app), so real Notepad is NOT covered by these tests.
/// 16 steps: notes, then the page saved with Edge's own Save as window, which wants a name, then the other notes.
#[test]
fn a_save_window_in_the_middle_gets_only_its_name() {
    if skip() {
        return;
    }
    let (mut j, mut d) = (Job::new(), Desk::open("save"));
    let file = d._own.dir.join("desk list.html");
    for i in 0..12 {
        if i == 6 {
            // Keys go to the window in front.
            let front = Act::Do(Action::Window(sc_core::step::WindowAction::Front));
            let r = j.send(d.window, None, Target::Nothing, front, None);
            assert!(seen(&r), "{r:?}");
            let r = j.send(d.window, None, Target::Nothing, Act::Do(Action::Keys("ctrl+s".into())), None);
            assert!(seen(&r), "{r:?}");
            let mut dialog = 0;
            own::until("the Save as window", Duration::from_secs(20), || {
                dialog = sc_hands::server::windows().iter().find(|w| w.title == "Save As").map_or(0, |w| w.window);
                dialog != 0
            });
            let (act, expect) = text(&file.display().to_string());
            let field = |all: &[Item]| all.iter().find(|c| c.kind == Kind::Edit && c.name.starts_with("File name")).map(|c| c.n);
            assert_eq!(j.act(dialog, &field, act, expect, || ()), CHECKED);
            let r = j.act(dialog, &named(Kind::Button, "Save"), Act::Do(Action::Press), Some(Expect::WindowCloses), || ());
            assert!(seen(&r), "{r:?}");
            own::until("the saved page", Duration::from_secs(20), || file.is_file());
        }
        let (row, note) = (format!("Order {}", 101 + i), format!("Before and after {i}"));
        let (act, expect) = text(&note);
        assert_eq!(j.act(d.window, &in_row(&row, Kind::Edit, "Note"), act, expect, || ()), CHECKED, "{row}");
        d.want[i]["note"] = json!(note);
    }
    d.right();
}
