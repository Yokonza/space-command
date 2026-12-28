use super::*;
use crate::act::{Ask, Task};
use crate::apps::{App, Launch};
use crate::reader::{Place, Where};
use sc_core::result::StepResult;
use sc_core::step::{Action, Expect, Kind, Step, WindowAction};
use std::path::PathBuf;
use std::time::{Duration, Instant};

/// One run: the task, the person's answers, the logical step number and the app's window.
struct Go<'a, 'b> {
    t: &'a mut Task,
    ask: Ask<'b>,
    n: u32,
    window: u64,
    /// The person's own command, not the AI's phrase.
    person: bool,
}

fn told(r: StepResult) -> Result<(), String> {
    match r {
        StepResult::Seen(_) => Ok(()),
        StepResult::Unknown(why) => Err(format!("I sent it, but could not see it happen: {why}")),
        StepResult::DidNotHappen(why) | StepResult::Refused(why) => Err(why),
        StepResult::Expired => Err("nobody answered, so I did not do it".into()),
        StepResult::Stopped => Err("stopped".into()),
    }
}

impl Go<'_, '_> {
    fn step(&mut self, at: Where, action: Action, expect: Expect) -> Result<(), String> {
        told(self.send(at, action, expect)?)
    }
    /// A step whose result the caller reads back itself: "sent, unknown" is fine here (Clock's Reset is serious,
    /// and nothing in Clock lets Hands check it), anything else that is not done is an error.
    /// `q`: the question the person's own command already answered (owner rule: never block what they asked).
    fn sent(&mut self, at: Where, action: Action, q: &str) -> Result<(), String> {
        match self.named(at, action, Expect::Nothing, Some(q))? {
            StepResult::Unknown(_) => Ok(()),
            r => told(r),
        }
    }
    fn send(&mut self, at: Where, action: Action, expect: Expect) -> Result<StepResult, String> {
        self.named(at, action, expect, None)
    }
    /// A step whose question `q`, if Hands asks exactly it, the person's own command has answered yes. Any other
    /// question, and every question for the AI's phrase, still goes to the person.
    fn named(&mut self, at: Where, action: Action, expect: Expect, q: Option<&str>) -> Result<StepResult, String> {
        self.n += 1;
        let step = Step { action, expect };
        let (person, ask) = (self.person, &mut *self.ask);
        let mut yes = |x: &sc_core::approval::Question| (person && Some(x.title.as_str()) == q) || ask(x);
        let r = self.t.act_n(self.n, self.window, &at, &step, &mut yes).map_err(|e| e.to_string())?;
        if cfg!(test) && !matches!(r, StepResult::Seen(_)) {
            eprintln!("step {} not proven: {step:?} at {at:?}: {r:?}", self.n);
        }
        Ok(r)
    }
    fn press(&mut self, kind: Kind, name: &str, id: &str) -> Result<(), String> {
        let place = Place { kind, name: name.into(), automation_id: id.into(), row: None };
        self.step(Where::Control(place), Action::Press, Expect::Nothing)
    }
    /// Waits up to `ms` for a control to show, as apps draw a new page a moment after a press.
    fn wait_for(&self, id: &str, ms: u64) -> Option<(String, Option<String>)> {
        let end = Instant::now() + Duration::from_millis(ms);
        loop {
            if let Some(x) = read_id(self.window, id) {
                return Some(x);
            }
            if Instant::now() >= end {
                return None;
            }
            std::thread::sleep(Duration::from_millis(30));
        }
    }

    /// Brings the app's open window forward, else starts it. Sets `window`.
    fn open(&mut self, app: &SysApp) -> Result<(), String> {
        if let Some(w) = open_window(app.title) {
            self.window = w;
            return self.step(Where::Window, Action::Window(WindowAction::Front), Expect::Nothing);
        }
        let launch = match (app.ids.iter().find(|id| installed(id)), app.exe) {
            (Some(id), _) => App { name: app.title.into(), launch: Launch::AppId(id.to_string()), program: None },
            (None, exe) if !exe.is_empty() => {
                App { name: app.title.into(), launch: Launch::Shortcut(exe.into()), program: Some(exe.to_lowercase().into()) }
            }
            _ => return Err(format!("{} is not installed on this PC", app.said[0])),
        };
        self.launch(&launch)
    }
    fn launch(&mut self, app: &App) -> Result<(), String> {
        self.n += 1;
        let disk = |e: std::io::Error| e.to_string();
        // Windows' own Start-menu apps only; the person's own command is their yes.
        if let StepResult::Unknown(why) = self.t.open_app(Some(self.n), app, self.person, true, &mut *self.ask).map_err(disk)? {
            // A cold start can outlast the launch wait, or open behind the person's window: look again, never relaunch.
            let end = Instant::now() + Duration::from_secs(8);
            while !self.t.look_again().map_err(disk)? {
                if Instant::now() >= end {
                    return Err(format!("I started {}, but did not see it open: {why}", app.name));
                }
                std::thread::sleep(Duration::from_millis(100));
            }
        }
        self.window = self.t.opened.or_else(|| open_window(&app.name)).ok_or("it started, but I did not see its window")?;
        Ok(())
    }
}

/// Is this Store app's package installed for this person?
fn installed(id: &str) -> bool {
    let family = id.split('!').next().unwrap_or_default();
    PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_default()).join("Packages").join(family).is_dir()
}

/// A visible window titled `title`, or "<something> - title" (Notepad's "Untitled - Notepad").
fn open_window(title: &str) -> Option<u64> {
    if title.is_empty() {
        return None;
    }
    use windows::Win32::Foundation::{HWND, LPARAM};
    use windows::Win32::UI::WindowsAndMessaging::{EnumWindows, IsWindowVisible};
    // Every visible top window, front first: a Store app's frame is still cloaked while it starts, and Hands' usual
    // list leaves cloaked windows out.
    unsafe extern "system" fn each(h: HWND, l: LPARAM) -> windows::core::BOOL {
        if unsafe { IsWindowVisible(h) }.as_bool() {
            unsafe { (*(l.0 as *mut Vec<u64>)).push(h.0 as u64) };
        }
        true.into()
    }
    let mut all: Vec<u64> = vec![];
    let _ = unsafe { EnumWindows(Some(each), LPARAM(&mut all as *mut _ as isize)) };
    let tail = format!(" - {title}");
    all.into_iter().find(|&w| {
        let t = crate::reader::window_title(w);
        t == title || t.ends_with(&tail) || (title == "Clock" && t == "Alarms & Clock") // r36h: Windows 10's name
    })
}

/// Can the scroll area with this AutomationId scroll further down?
fn more_below(window: u64, id: &str) -> bool {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
    use windows::Win32::UI::Accessibility::*;
    use windows::core::BSTR;
    let _ = crate::com();
    let read = || unsafe {
        let a: IUIAutomation = CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER)?;
        let root = a.ElementFromHandle(HWND(window as *mut _))?;
        let e = root
            .FindFirst(TreeScope_Descendants, &a.CreatePropertyCondition(UIA_AutomationIdPropertyId, &BSTR::from(id).into())?)?;
        let p: IUIAutomationScrollPattern = e.GetCurrentPatternAs(UIA_ScrollPatternId)?;
        windows::core::Result::Ok(p.CurrentVerticallyScrollable()?.as_bool() && p.CurrentVerticalScrollPercent()? < 99.5)
    };
    read().unwrap_or(false)
}

/// The text of the document named `name` in `window` (TextPattern), read now.
fn read_text(window: u64, name: &str) -> Option<String> {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
    use windows::Win32::UI::Accessibility::*;
    use windows::core::BSTR;
    let _ = crate::com();
    unsafe {
        let a: IUIAutomation = CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER).ok()?;
        let c = a.CreatePropertyCondition(UIA_NamePropertyId, &BSTR::from(name).into()).ok()?;
        let e = a.ElementFromHandle(HWND(window as *mut _)).ok()?.FindFirst(TreeScope_Descendants, &c).ok()?;
        let p: IUIAutomationTextPattern = e.GetCurrentPatternAs(UIA_TextPatternId).ok()?;
        Some(String::from_utf16_lossy(&p.DocumentRange().ok()?.GetText(-1).ok()?))
    }
}

/// The window of the app a skill works in, when the person already has it open.
pub fn open_for(skill: &Skill) -> Option<u64> {
    let app = match skill {
        Skill::Timer { .. } | Skill::TimerDo(_) | Skill::Alarm { .. } | Skill::Stopwatch(_) => &CLOCK,
        Skill::Calc { .. } => &CALCULATOR,
        Skill::Note(_) => &NOTEPAD,
        Skill::Snip => &SNIPPING,
        Skill::Open(a) => *a,
        Skill::Folder(f) => return open_window(&known_folder(*f).ok()?.file_name()?.to_string_lossy()),
    };
    open_window(app.title)
}

/// Windows' AM and PM words when its time format has no 24-hour "H" (then Clock's alarm box has an AM/PM picker).
fn twelve_hour() -> Option<[String; 2]> {
    windows::core::link!("kernel32.dll" "system" fn GetLocaleInfoEx(n: windows::core::PCWSTR, t: u32, d: windows::core::PWSTR, c: i32) -> i32);
    let read = |what: u32| {
        let mut b = [0u16; 80];
        let n = unsafe { GetLocaleInfoEx(windows::core::PCWSTR::null(), what, windows::core::PWSTR(b.as_mut_ptr()), 80) };
        String::from_utf16_lossy(&b[..(n.max(1) - 1) as usize])
    };
    // LOCALE_STIMEFORMAT, LOCALE_S1159 (AM), LOCALE_S2359 (PM).
    (!read(0x1003).contains('H')).then(|| [read(0x28), read(0x29)])
}

/// The value of the control named `name` in `window`, read now.
fn read_named(window: u64, name: &str) -> Option<String> {
    read_by(window, windows::Win32::UI::Accessibility::UIA_NamePropertyId, name)?.1
}
/// The name and value of the control with this AutomationId in `window`, read now.
fn read_id(window: u64, id: &str) -> Option<(String, Option<String>)> {
    read_by(window, windows::Win32::UI::Accessibility::UIA_AutomationIdPropertyId, id)
}
fn read_by(window: u64, by: windows::Win32::UI::Accessibility::UIA_PROPERTY_ID, id: &str) -> Option<(String, Option<String>)> {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
    use windows::Win32::UI::Accessibility::*;
    use windows::core::BSTR;
    let _ = crate::com();
    unsafe {
        let a: IUIAutomation = CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER).ok()?;
        let root = a.ElementFromHandle(HWND(window as *mut _)).ok()?;
        let by = a.CreatePropertyCondition(by, &BSTR::from(id).into()).ok()?;
        let e = root.FindFirst(TreeScope_Descendants, &by).ok()?;
        let name = String::from_utf16_lossy(&e.CurrentName().ok()?);
        let value = e
            .GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId)
            .ok()
            .and_then(|p| p.CurrentValue().ok())
            .map(|v| String::from_utf16_lossy(&v));
        Some((name, value))
    }
}

/// A control as read: its name, AutomationId and screen box (left, top, right, bottom).
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Item {
    pub name: String,
    pub rect: [i32; 4],
}
impl Item {
    pub fn centre(&self) -> [i32; 2] {
        [(self.rect[0] + self.rect[2]) / 2, (self.rect[1] + self.rect[3]) / 2]
    }
    pub fn inside(&self, o: &Item) -> bool {
        self.rect[0] >= o.rect[0] && self.rect[1] >= o.rect[1] && self.rect[2] <= o.rect[2] && self.rect[3] <= o.rect[3]
    }
}

/// Every control with this AutomationId in `window`, in screen order (list rows share one); `None`: every control.
pub(super) fn items(window: u64, id: Option<&str>) -> Vec<Item> {
    use windows::Win32::UI::Accessibility::UIA_AutomationIdPropertyId;
    match id {
        Some(id) => items_by(window, (UIA_AutomationIdPropertyId, id)),
        None => items_by(window, (Default::default(), "")),
    }
}
/// Every control whose property `by.0` is `by.1`; property 0: every control.
pub(super) fn items_by(window: u64, by: (windows::Win32::UI::Accessibility::UIA_PROPERTY_ID, &str)) -> Vec<Item> {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
    use windows::Win32::UI::Accessibility::*;
    use windows::core::BSTR;
    let _ = crate::com();
    let read = || unsafe {
        let a: IUIAutomation = CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER)?;
        let root = a.ElementFromHandle(HWND(window as *mut _))?;
        let by = match by {
            (UIA_PROPERTY_ID(0), _) => a.CreateTrueCondition()?,
            (p, v) => a.CreatePropertyCondition(p, &BSTR::from(v).into())?,
        };
        let all = root.FindAll(TreeScope_Descendants, &by)?;
        (0..all.Length()?)
            .map(|i| {
                let e = all.GetElement(i)?;
                let r = e.CurrentBoundingRectangle()?;
                Ok(Item { name: String::from_utf16_lossy(&e.CurrentName()?), rect: [r.left, r.top, r.right, r.bottom] })
            })
            .collect::<windows::core::Result<Vec<_>>>()
    };
    read().unwrap_or_default()
}

fn known_folder(f: Folder) -> Result<PathBuf, String> {
    use windows::Win32::UI::Shell::*;
    let id = match f {
        super::Folder::Downloads => &FOLDERID_Downloads,
        super::Folder::Documents => &FOLDERID_Documents,
        super::Folder::Desktop => &FOLDERID_Desktop,
        super::Folder::Pictures => &FOLDERID_Pictures,
        super::Folder::Music => &FOLDERID_Music,
        super::Folder::Videos => &FOLDERID_Videos,
    };
    unsafe {
        let p = SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None).map_err(|e| e.message())?;
        let path = p.to_string().map_err(|e| e.to_string());
        windows::Win32::System::Com::CoTaskMemFree(Some(p.0 as _));
        Ok(PathBuf::from(path?))
    }
}

/// Does `skill` in its app and reads the result back. The reply says what was seen and how long it took.
/// `person`: the person's own command (their words are the yes for the one control it names); else the AI's phrase.
pub fn run(skill: &Skill, t: &mut Task, person: bool, ask: Ask) -> Result<String, String> {
    let start = Instant::now();
    let mut go = Go { t, ask, n: 0, window: 0, person };
    let said = match skill {
        Skill::Open(app) => {
            go.open(app)?;
            format!("Opened {}", if app.title.is_empty() { app.said[0] } else { app.title })
        }
        Skill::Folder(f) => {
            let path = known_folder(*f)?;
            let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            match open_window(&name) {
                Some(w) => {
                    go.window = w;
                    go.step(Where::Window, Action::Window(WindowAction::Front), Expect::Nothing)?;
                }
                None => go.launch(&App {
                    name: name.clone(),
                    launch: Launch::Shortcut(path),
                    program: Some(r"c:\windows\explorer.exe".into()),
                })?,
            }
            format!("Opened {name}")
        }
        Skill::Calc { a, op, b } => calc(&mut go, *a, *op, *b)?,
        Skill::Note(text) => note(&mut go, text)?,
        Skill::Snip => snip(&mut go)?,
        Skill::Timer { secs, name } => timer(&mut go, *secs, name.as_deref())?,
        Skill::TimerDo(c) => timer_do(&mut go, *c)?,
        Skill::Alarm { hour, minute } => alarm(&mut go, *hour, *minute)?,
        Skill::Stopwatch(c) => stopwatch(&mut go, *c)?,
    };
    Ok(format!("{said} ({} ms)", start.elapsed().as_millis()))
}

/// Calculator's button for one key of a number or sign.
fn calc_key(c: char) -> Option<(&'static str, &'static str)> {
    const DIGITS: [&str; 10] = ["Zero", "One", "Two", "Three", "Four", "Five", "Six", "Seven", "Eight", "Nine"];
    const IDS: [&str; 10] = [
        "num0Button",
        "num1Button",
        "num2Button",
        "num3Button",
        "num4Button",
        "num5Button",
        "num6Button",
        "num7Button",
        "num8Button",
        "num9Button",
    ];
    Some(match c {
        '0'..='9' => (DIGITS[c as usize - '0' as usize], IDS[c as usize - '0' as usize]),
        '.' => ("Decimal separator", "decimalSeparatorButton"),
        '+' => ("Plus", "plusButton"),
        '-' => ("Minus", "minusButton"),
        '*' => ("Multiply by", "multiplyButton"),
        '/' => ("Divide by", "divideButton"),
        '=' => ("Equals", "equalButton"),
        _ => return None,
    })
}

fn calc(go: &mut Go, a: f64, op: char, b: f64) -> Result<String, String> {
    go.open(&CALCULATOR)?;
    go.wait_for("CalculatorResults", 3000).ok_or("Calculator opened, but not on a page I know")?;
    // Equals ends any sum left half done, so the next digit starts afresh. ("Clear" would ask: the rules call it serious.)
    go.press(Kind::Button, "Equals", "equalButton")?;
    for (i, n) in [a, b].into_iter().enumerate() {
        for c in n.abs().to_string().chars() {
            let (name, id) = calc_key(c).ok_or("this number cannot be typed in Calculator")?;
            go.press(Kind::Button, name, id)?;
        }
        if n < 0.0 {
            go.press(Kind::Button, "Positive negative", "negateButton")?;
        }
        let (name, id) = calc_key(if i == 0 { op } else { '=' }).unwrap_or_default();
        go.press(Kind::Button, name, id)?;
    }
    let want = match op {
        '+' => a + b,
        '-' => a - b,
        '*' => a * b,
        _ => a / b,
    };
    // Proof: the display, read back ("Display is 391").
    let (shown, _) = go.wait_for("CalculatorResults", 1000).ok_or("I could not read Calculator's answer")?;
    let digits: String = shown.chars().filter(|c| c.is_ascii_digit() || matches!(c, '.' | '-' | 'e' | '+')).collect();
    match digits.trim_start_matches(['.', '+']).parse::<f64>() {
        Ok(got) if (got - want).abs() <= want.abs() * 1e-9 + 1e-9 => Ok(format!("{shown}. Calculator shows it")),
        _ => Err(format!("Calculator shows \"{shown}\", which is not what I expected")),
    }
}

fn note(go: &mut Go, text: &str) -> Result<String, String> {
    go.open(&NOTEPAD)?;
    if go.wait_for("AddButton", 3000).is_none() {
        return classic_note(go, text);
    }
    go.press(Kind::Button, "Add New Tab", "AddButton")?;
    // The new tab's page must be the one on screen, never the person's restored tab.
    let end = Instant::now() + Duration::from_millis(1500);
    while read_text(go.window, "Text editor").is_none_or(|t| !t.trim().is_empty()) {
        if Instant::now() >= end {
            return Err("Notepad did not show an empty new tab, so I wrote nothing".into());
        }
        std::thread::sleep(Duration::from_millis(30));
    }
    // Written straight into the new tab's page, so it needs no keyboard focus. Proof: the page holds exactly the text.
    let page = Place::named(Kind::Document, "Text editor");
    go.step(Where::Control(page), Action::SetText(text.into()), Expect::TextIs(text.into()))?;
    Ok("Wrote it in a new note in Notepad".into())
}

/// Windows 10's Notepad has no tabs: write only into an empty page, never over the person's text.
// shortcut: the page's name "Text Editor" is Windows 10 Notepad's as documented, not yet seen on a Windows 10 PC here
fn classic_note(go: &mut Go, text: &str) -> Result<String, String> {
    if read_text(go.window, "Text Editor").is_none_or(|t| !t.trim().is_empty()) {
        return Err("This Notepad has no tabs and its page is not empty, so I wrote nothing".into());
    }
    let page = Place::named(Kind::Document, "Text Editor");
    go.step(Where::Control(page), Action::SetText(text.into()), Expect::TextIs(text.into()))?;
    Ok("Wrote it in Notepad".into())
}

fn snip(go: &mut Go) -> Result<String, String> {
    if crate::instant::windows_build() < 22000 {
        go.open(&SNIP_SKETCH)?;
        return Ok("Opened Snip & Sketch. Press New, or Windows+Shift+S, to snip".into());
    }
    go.open(&SNIPPING)?;
    go.wait_for("NewCaptureButton", 3000).ok_or("Snipping Tool opened, but I cannot find its New button")?;
    go.press(Kind::Button, "New screenshot", "NewCaptureButton")?;
    Ok("Started a new snip. Drag over the part of the screen you want".into())
}

/// A Clock list's rows ("Edit timer, Tea, Running, 4 minutes 0 seconds"), scrolled to its end first: the list
/// draws only the rows in sight, and a new row goes last.
fn rows(go: &mut Go, list: &str, viewer: &str) -> Vec<Item> {
    let names = |v: &[Item]| v.iter().map(|r| r.name.clone()).collect::<Vec<_>>();
    let mut last = items(go.window, Some(list));
    // A list that fits cannot scroll: then it is at its end already.
    for _ in 0..20 {
        if !more_below(go.window, viewer) {
            break;
        }
        let place = Place { kind: Kind::Other, name: String::new(), automation_id: viewer.into(), row: None };
        if go.step(Where::Control(place), Action::Scroll { down: true }, Expect::Nothing).is_err() {
            break;
        }
        std::thread::sleep(Duration::from_millis(150));
        let now = items(go.window, Some(list));
        if names(&now) == names(&last) && !more_below(go.window, viewer) {
            break;
        }
        last = now;
    }
    last
}

/// The label a row shows for its timer or alarm: "Tea" in "Edit timer, Tea, Running, ...".
fn label(row: &Item) -> &str {
    row.name.split(", ").nth(1).unwrap_or_default()
}

/// The row that is in `after` and was not in `before`.
fn added(before: &[Item], after: Vec<Item>) -> Option<Item> {
    // Leave out the time left (it ticks); count, since two rows can share a label.
    let key = |r: &Item| r.name.split(", ").take(3).collect::<Vec<_>>().join(", ");
    let n = |v: &[Item], k: &str| v.iter().filter(|r| key(r) == k).count();
    after.iter().rev().find(|r| n(&after, &key(r)) > n(before, &key(r))).cloned()
}

/// Presses a timer row's own Start/Pause or Reset button: rows share AutomationIds, so the one inside the row's box.
fn row_button(go: &mut Go, row: &Item, id: &str) -> Result<(), String> {
    let on_screen = |go: &Go, row: &Item| items(go.window, Some(id)).into_iter().find(|b| b.inside(row) && b.rect[2] > b.rect[0]);
    let b = match on_screen(go, row) {
        Some(b) => b,
        // A Clock window taller than the screen hides the last row's buttons, and the list cannot scroll to them.
        None => {
            go.step(Where::Window, Action::Window(WindowAction::Maximise), Expect::Nothing)?;
            std::thread::sleep(Duration::from_millis(300));
            let row = rows(go, "TimerViewGrid", "TimerScrollViewer").into_iter().find(|r| r.name == row.name);
            row.and_then(|r| on_screen(go, &r)).ok_or("I cannot find that timer's button")?
        }
    };
    let at = b.centre();
    // Every caller reads the row's state back after.
    go.sent(
        Where::Point(at),
        Action::Click { at, button: sc_core::protocol::Button::Left, times: 1 },
        &format!("Click \"{}\"?", b.name),
    )
}

/// Waits for the timer row labelled `name` to show `state` ("Running", "Paused", "Not Started").
fn row_shows(go: &Go, name: &str, state: &str) -> Option<Item> {
    let end = Instant::now() + Duration::from_millis(1500);
    loop {
        let rows = items(go.window, Some("TimerViewGrid"));
        if let Some(r) = rows.into_iter().find(|r| label(r) == name && r.name.split(", ").any(|p| p == state)) {
            return Some(r);
        }
        if Instant::now() >= end {
            return None;
        }
        std::thread::sleep(Duration::from_millis(30));
    }
}

fn timer(go: &mut Go, secs: u32, name: Option<&str>) -> Result<String, String> {
    page(go, "TimerButton", "Timer", "AddTimerButton", "Add new timer")?;
    let before = rows(go, "TimerViewGrid", "TimerScrollViewer");
    go.press(Kind::Button, "Add new timer", "AddTimerButton")?;
    go.wait_for("DurationPicker", 2000).ok_or("Clock did not open its new timer box")?;
    spin(go, "hours", "", secs / 3600, 100)?;
    spin(go, "minutes", "", secs / 60 % 60, 60)?;
    spin(go, "seconds", "", secs % 60, 60)?;
    if let Some(n) = name {
        go.step(Where::Control(Place::named(Kind::Edit, "Timer name")), Action::SetText(n.into()), Expect::TextIs(n.into()))?;
    }
    go.press(Kind::Button, "Save", "PrimaryButton")?;
    go.wait_for("DurationPicker", 0);
    let end = Instant::now() + Duration::from_millis(2500);
    let row = loop {
        if let Some(r) = added(&before, rows(go, "TimerViewGrid", "TimerScrollViewer")) {
            break r;
        }
        if Instant::now() >= end {
            return Err("I saved it, but Clock does not list the new timer".into());
        }
        std::thread::sleep(Duration::from_millis(50));
    };
    row_button(go, &row, "TimerPlayPauseButton")?;
    row_shows(go, label(&row), "Running").ok_or("The timer is saved, but I did not see it start")?;
    Ok(format!("Timer \"{}\" set for {} and running. Clock shows it", label(&row), said_time(secs)))
}

/// The one row in the first state of `from` that has any; `Err`: the labels when several are, so none is guessed.
fn which(all: &[Item], from: &[&str]) -> Result<Option<Item>, Vec<String>> {
    let has = |r: &Item, s: &str| r.name.split(", ").any(|p| p == s);
    match from.iter().map(|s| all.iter().filter(|r| has(r, s)).collect::<Vec<_>>()).find(|v| !v.is_empty()) {
        Some(many) if many.len() > 1 => Err(many.iter().map(|r| label(r).to_string()).collect()),
        pick => Ok(pick.map(|v| v[0].clone())),
    }
}

fn timer_do(go: &mut Go, c: Ctl) -> Result<String, String> {
    page(go, "TimerButton", "Timer", "AddTimerButton", "Add new timer")?;
    let all = rows(go, "TimerViewGrid", "TimerScrollViewer");
    let has = |r: &Item, s: &str| r.name.split(", ").any(|p| p == s);
    // The timer it most likely means: for start a paused one, for pause a running one, for reset one that ran.
    let (from, want, id): (&[&str], &str, &str) = match c {
        Ctl::Start => (&["Paused", "Not Started"], "Running", "TimerPlayPauseButton"),
        Ctl::Pause => (&["Running"], "Paused", "TimerPlayPauseButton"),
        Ctl::Reset => (&["Paused", "Running"], "Not Started", "TimerResetButton"),
    };
    let row = match which(&all, from) {
        Ok(Some(row)) => row,
        Ok(None) => {
            let why = if all.is_empty() { "Clock has none" } else { "none is in that state" };
            return Ok(format!("No timer to {}: {why}", format!("{c:?}").to_lowercase()));
        }
        Err(many) => return Ok(format!("Which timer? Clock has {}. I changed none", many.join(", "))),
    };
    // Clock resets only a paused timer.
    if c == Ctl::Reset && has(&row, "Running") {
        row_button(go, &row, "TimerPlayPauseButton")?;
        row_shows(go, label(&row), "Paused").ok_or("I pressed Pause, but the timer did not stop")?;
    }
    row_button(go, &row, id)?;
    let shown = row_shows(go, label(&row), want);
    if cfg!(test) && shown.is_none() {
        eprintln!("ROWS NOW {:?}", items(go.window, Some("TimerViewGrid")));
    }
    shown.ok_or("I pressed it, but the timer did not change")?;
    Ok(format!("Timer \"{}\" is {}. Clock shows it", label(&row), want.to_lowercase()))
}

/// Clock's page: its menu item, and a control only that page shows.
fn page(go: &mut Go, nav_id: &str, nav_name: &str, here_id: &str, here_name: &str) -> Result<(), String> {
    go.open(&CLOCK)?;
    // Just started, it draws its page a moment later.
    let end = Instant::now() + Duration::from_secs(4);
    while ![here_id, nav_id, "MenuButton"].iter().any(|id| read_id(go.window, id).is_some()) {
        if Instant::now() >= end {
            return Err("Clock opened, but not on a page I know".into());
        }
        std::thread::sleep(Duration::from_millis(30));
    }
    if go.wait_for(here_id, 300).is_some() {
        return Ok(());
    }
    // A narrow window hides the menu behind its button.
    if go.wait_for(nav_id, 1500).is_none() {
        go.press(Kind::Button, "Toggle navigation", "MenuButton")?;
        go.wait_for(nav_id, 1500).ok_or("Clock's menu did not open")?;
    }
    let item = Place { kind: Kind::ListItem, name: nav_name.into(), automation_id: nav_id.into(), row: None };
    go.step(Where::Control(item), Action::Select, Expect::ControlAppears { name: here_name.into() })?;
    go.wait_for(here_id, 2000).map(|_| ()).ok_or_else(|| format!("Clock did not show its {nav_name} page"))
}

/// Turns Clock's number picker `name` to `to`, the short way round a dial of `wrap` numbers: a press gives it the
/// focus, then one arrow key per number, each proven by the value it shows. (Writing the number would ask each
/// time: the rules allow writing only in text fields. The mouse wheel was tried: the picker kept turning after it.)
fn spin(go: &mut Go, name: &str, id: &str, to: u32, wrap: u32) -> Result<(), String> {
    let now = read_named(go.window, name).ok_or_else(|| format!("I cannot read Clock's {name}"))?;
    // A 12-hour dial shows 1 to 12: counted here as 0 to 11. The text keeps the picker's own width ("7" or "07").
    let shown = |x: u32| match (wrap, now.trim().len()) {
        (12, 1) => format!("{}", if x == 0 { 12 } else { x }),
        (12, _) => format!("{:02}", if x == 0 { 12 } else { x }),
        _ => format!("{x:02}"),
    };
    let mut v: u32 = now.trim().parse::<u32>().map_err(|_| format!("Clock's {name} shows \"{now}\""))? % wrap;
    let to = to % wrap;
    if v == to {
        return Ok(());
    }
    let place = Place { kind: Kind::Other, name: name.into(), automation_id: id.into(), row: None };
    // The person's own command: write the number in one step (their words are the yes for it).
    if go.person {
        // Proof: the picker's own value (a write outside a text field needs a checked result).
        let shows = Expect::TextIs(shown(to));
        let q = format!("Replace the text in \"{name}\"?");
        match go.named(Where::Control(place.clone()), Action::SetText(shown(to)), shows, Some(&q))? {
            StepResult::Seen(_) => return Ok(()),
            StepResult::Unknown(w) => return Err(format!("I wrote the {name}, but could not see it: {w}")),
            _ => {} // the picker takes no written value: arrow keys below
        }
    }
    let up = (to + wrap - v) % wrap <= wrap / 2;
    go.step(Where::Control(place), Action::Press, Expect::Nothing)?;
    while v != to {
        v = if up { (v + 1) % wrap } else { (v + wrap - 1) % wrap };
        let shows = Expect::Shows { control: name.into(), text: shown(v) };
        let r = go.step(Where::Focus, Action::Keys(if up { "up" } else { "down" }.into()), shows);
        if cfg!(test) && r.is_err() {
            eprintln!("{name}: wanted {v}, now {:?}", read_named(go.window, name));
        }
        r?;
    }
    Ok(())
}

/// Sets Clock's AM/PM picker: the picker in the alarm box whose value is one of Windows' AM/PM words.
fn am_pm(go: &mut Go, words: &[String; 2], pm: bool) -> Result<(), String> {
    use windows::Win32::UI::Accessibility::UIA_ValueValuePropertyId;
    let want = &words[pm as usize];
    let found = words.iter().find_map(|w| {
        let named = items_by(go.window, (UIA_ValueValuePropertyId, w)).into_iter().find(|i| !i.name.is_empty());
        named.map(|i| (i.name, w.clone()))
    });
    let Some((name, now)) = found else { return Err(FOR_THE_AI.into()) };
    if now == *want {
        return Ok(());
    }
    let place = Place { kind: Kind::Other, name: name.clone(), automation_id: String::new(), row: None };
    let shows = Expect::Shows { control: name.clone(), text: want.clone() };
    if go.person {
        let q = format!("Replace the text in \"{name}\"?");
        if let StepResult::Seen(_) =
            go.named(Where::Control(place.clone()), Action::SetText(want.clone()), Expect::TextIs(want.clone()), Some(&q))?
        {
            return Ok(());
        }
    }
    go.step(Where::Control(place), Action::Press, Expect::Nothing)?;
    go.step(Where::Focus, Action::Keys(if pm { "down" } else { "up" }.into()), shows)
}

/// Letters, digits and ":" only: Clock puts direction marks around times.
fn plain(s: &str) -> String {
    s.chars().filter(|c| c.is_ascii_alphanumeric() || matches!(c, ':' | ' ' | ',')).collect()
}

fn alarm(go: &mut Go, hour: u8, minute: u8) -> Result<String, String> {
    page(go, "AlarmButton", "Alarm", "AddAlarmButton", "Add an alarm")?;
    let words = twelve_hour();
    let (h12, pm) = twelve(hour);
    // What Clock's list shows: "7:30" on a 24-hour PC, "7:30 PM" on a 12-hour one.
    let (time, mark) = match &words {
        Some(w) => (format!("{h12}:{minute:02}"), plain(&w[pm as usize])),
        None => (format!("{hour}:{minute:02}"), String::new()),
    };
    let before = rows(go, "AlarmViewGrid", "AlarmsScrollViewer");
    go.press(Kind::Button, "Add an alarm", "AddAlarmButton")?;
    go.wait_for("HourPicker", 2000).ok_or("Clock did not open its new alarm box")?;
    let set = |go: &mut Go| -> Result<(), String> {
        match &words {
            Some(w) => {
                am_pm(go, w, pm)?;
                spin(go, "hours", "HourPicker", h12 as u32, 12)?;
            }
            None => spin(go, "hours", "HourPicker", hour as u32, 24)?,
        }
        spin(go, "minutes", "MinutePicker", minute as u32, 60)
    };
    if let Err(e) = set(go) {
        // Nothing half set is saved: Esc closes the box.
        let _ = go.step(Where::Focus, Action::Keys("esc".into()), Expect::Nothing);
        return Err(e);
    }
    let time = format!("{time} {mark}");
    let time = time.trim_end();
    go.press(Kind::Button, "Save", "PrimaryButton")?;
    // Proof: a new alarm at that time in Clock's list.
    let end = Instant::now() + Duration::from_millis(2500);
    while !added(&before, rows(go, "AlarmViewGrid", "AlarmsScrollViewer")).is_some_and(|r| plain(&r.name).contains(time)) {
        if Instant::now() >= end {
            if cfg!(test) {
                eprintln!(
                    "ALARMS {:?} BEFORE {before:?} DIALOG {:?}",
                    items(go.window, Some("AlarmViewGrid")),
                    read_id(go.window, "HourPicker")
                );
            }
            return Err(format!("I saved it, but Clock does not list an alarm at {time}"));
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    Ok(format!("Alarm set for {hour:02}:{minute:02}. Clock lists it"))
}

fn stopwatch(go: &mut Go, c: Ctl) -> Result<String, String> {
    page(go, "StopwatchButton", "Stopwatch", "StopwatchPlayPauseButton", "Laps and Splits")?;
    let state = |go: &Go| go.wait_for("StopwatchPlayPauseButton", 500).map(|(n, _)| n).unwrap_or_default();
    let (want, said) = match c {
        Ctl::Start => ("Pause", "Stopwatch started"),
        Ctl::Pause => ("Start", "Stopwatch stopped"),
        Ctl::Reset => {
            let place =
                Place { kind: Kind::Button, name: "Reset".into(), automation_id: "StopWatchResetButton".into(), row: None };
            go.sent(Where::Control(place), Action::Press, "Press \"Reset\"?")?;
            let zero = go.wait_for("StopwatchTimerText", 1000).is_some_and(|(n, _)| n.starts_with("0 hours 0 minutes 0 seconds"));
            return if zero {
                Ok("Stopwatch reset to zero".into())
            } else {
                Err("I pressed Reset, but the stopwatch does not show zero".into())
            };
        }
    };
    let now = state(go);
    if now == want {
        return Ok(format!("{said} already"));
    }
    go.press(Kind::Button, &now, "StopwatchPlayPauseButton")?;
    let end = Instant::now() + Duration::from_millis(1000);
    while state(go) != want {
        if Instant::now() >= end {
            return Err("I pressed it, but the stopwatch did not change".into());
        }
        std::thread::sleep(Duration::from_millis(30));
    }
    Ok(format!("{said}. Clock shows it"))
}

#[cfg(test)]
mod rows_tests {
    use super::*;
    fn row(name: &str) -> Item {
        Item { name: name.into(), rect: [0, 0, 1, 1] }
    }

    #[test]
    fn a_running_timer_ticking_is_not_a_new_row() {
        let before = [row("Edit timer, Tea, Running, 4 minutes 10 seconds, Remaining Of, 5 minutes")];
        let after = vec![row("Edit timer, Tea, Running, 4 minutes 9 seconds, Remaining Of, 5 minutes")];
        assert_eq!(added(&before, after.clone()), None);
        let mut after = after;
        after.push(row("Edit timer, Tea, Not Started, 1 minute 0 seconds"));
        assert_eq!(added(&before, after).map(|r| r.name), Some("Edit timer, Tea, Not Started, 1 minute 0 seconds".into()));
    }

    #[test]
    fn two_timers_in_the_state_is_a_question() {
        let all = [
            row("Edit timer, Tea, Running, 1 minute"),
            row("Edit timer, Eggs, Running, 2 minutes"),
            row("Edit timer, Rice, Paused, 3 minutes"),
        ];
        assert_eq!(which(&all, &["Running"]), Err(vec!["Tea".to_string(), "Eggs".to_string()]));
        assert_eq!(which(&all, &["Paused", "Not Started"]).map(|r| r.map(|r| r.name)), Ok(Some(all[2].name.clone())));
        assert_eq!(which(&all, &["Not Started"]), Ok(None));
    }
}

/// Real apps, in a screen turn only. Each backs up the app's saved data first (owner-apps rule) and puts it back after.
#[cfg(test)]
mod real {
    use super::*;
    use std::process::Command;
    use std::sync::Arc;

    fn running(exe: &str) -> bool {
        let o = Command::new("tasklist").args(["/FI", &format!("IMAGENAME eq {exe}"), "/NH"]).output().unwrap();
        String::from_utf8_lossy(&o.stdout).to_lowercase().contains(&exe.to_lowercase())
    }
    fn kill(exe: &str) {
        let _ = Command::new("taskkill").args(["/IM", exe, "/F"]).output();
        for _ in 0..50 {
            if !running(exe) {
                return;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    }
    fn mirror(from: &std::path::Path, to: &std::path::Path) {
        let o = Command::new("robocopy")
            .arg(from)
            .arg(to)
            .args(["/MIR", "/R:2", "/W:1", "/NFL", "/NDL", "/NJH", "/NJS"])
            .status()
            .unwrap();
        assert!(o.code().is_some_and(|c| c < 8), "robocopy {} -> {} failed: {o}", from.display(), to.display());
    }

    /// The app's saved data (`Settings`, `LocalState`) copied to D:\build\test-backups\<name> on disk. A copy left by a
    /// run that did not finish is put back first. Dropping it closes the app, puts the copy back and removes it.
    struct Backup {
        app: PathBuf,
        saved: PathBuf,
        exe: &'static str,
    }
    const PARTS: [&str; 2] = ["Settings", "LocalState"];
    impl Backup {
        /// `None` when the person has the app open: then it is not touched.
        fn take(name: &str, package: &str, exe: &'static str) -> Option<Self> {
            let app = PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap()).join("Packages").join(package);
            let saved = PathBuf::from(r"D:\build\test-backups").join(name);
            let b = Self { app, saved, exe };
            if b.saved.join("done").exists() {
                kill(exe);
                b.restore();
            }
            if running(exe) {
                if open_window_of(exe) {
                    eprintln!("skipped: {exe} is open, so it is not touched");
                    return None;
                }
                // Only a background process with no window (Clock stays after its window closes).
                kill(exe);
            }
            let _ = std::fs::remove_dir_all(&b.saved);
            for p in PARTS {
                if b.app.join(p).exists() {
                    mirror(&b.app.join(p), &b.saved.join(p));
                }
            }
            // Clock's alarms and running timers are also in Windows' notification schedule, which no file holds.
            std::fs::write(b.saved.join("toasts.txt"), toasts(package, None)).unwrap();
            std::fs::write(b.saved.join("done"), "complete").unwrap();
            Some(b)
        }
        fn restore(&self) {
            let package = self.app.file_name().unwrap().to_string_lossy();
            if let Ok(keep) = std::fs::read_to_string(self.saved.join("toasts.txt")) {
                toasts(&package, Some(&keep));
            }
            for p in PARTS {
                if self.saved.join(p).exists() {
                    mirror(&self.saved.join(p), &self.app.join(p));
                }
            }
            std::fs::remove_dir_all(&self.saved).unwrap();
        }
    }
    impl Drop for Backup {
        fn drop(&mut self) {
            kill(self.exe);
            self.restore();
        }
    }
    /// The tags of the app's scheduled notifications, one a line. With `keep` (a saved list), any other is unscheduled.
    fn toasts(package: &str, keep: Option<&str>) -> String {
        let remove = if keep.is_some() { "$true" } else { "$false" };
        let keep = keep
            .unwrap_or_default()
            .lines()
            .chain(["-"])
            .map(|t| format!("'{}'", t.trim().replace('\'', "")))
            .collect::<Vec<_>>();
        let script = format!(
            "[void][Windows.UI.Notifications.ToastNotificationManager, Windows.UI.Notifications, ContentType = WindowsRuntime]; \
             $n=[Windows.UI.Notifications.ToastNotificationManager]::CreateToastNotifier('{package}!App'); $keep=@({}); \
             foreach($x in @($n.GetScheduledToastNotifications())){{ if({remove} -and $keep -notcontains $x.Tag){{ $n.RemoveFromSchedule($x) }} }}; \
             @($n.GetScheduledToastNotifications()) | ForEach-Object {{ $_.Tag }}",
            keep.join(",")
        );
        let o = Command::new("powershell").args(["-NoProfile", "-Command", &script]).output().unwrap();
        String::from_utf8_lossy(&o.stdout).into_owned()
    }
    fn open_window_of(exe: &str) -> bool {
        crate::server::windows().iter().any(|w| w.program.to_lowercase().ends_with(&exe.to_lowercase()))
            || (exe == "Time.exe" && open_window("Clock").is_some())
    }

    static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    fn task(name: &str) -> Task {
        let dir = std::env::temp_dir().join("sc-system-apps-test");
        let journal = sc_core::journal::Journal::create(
            &dir,
            &format!("{name}-{}-{}", std::process::id(), N.fetch_add(1, std::sync::atomic::Ordering::SeqCst)),
            name,
            0,
        )
        .unwrap();
        Task::new(Arc::new(sc_core::session::Control::default()), journal, 200)
    }
    /// Runs a skill as the person's own command would; nothing may ask (it would not be instant). Prints its time.
    fn timed(skill: &Skill) -> (Result<String, String>, Task) {
        let mut t = task("skill");
        let mut asked = vec![];
        // The person's own command: its words are the yes for what it names (reset too), so nothing may ask.
        let r = run(skill, &mut t, true, &mut |q: &sc_core::approval::Question| {
            asked.push(q.title.clone());
            false
        });
        assert!(asked.is_empty(), "{skill:?} asked: {asked:?}");
        eprintln!("TIME {skill:?}: {r:?}");
        (r, t)
    }
    /// Test clean-up acts through a task too; it answers yes, as the person would for their own test item.
    fn cleaner(window: u64) -> (Task, u64) {
        (task("cleanup"), window)
    }
    fn yes(_: &sc_core::approval::Question) -> bool {
        true
    }
    /// Removes the Clock row `row` (an alarm or a timer) with the delete button its edit mode shows inside it.
    fn delete_row(window: u64, edit: (&str, &str), (list, viewer): (&str, &str), mark: &str) {
        let (mut t, w) = cleaner(window);
        let mut y = yes;
        let mut go = Go { t: &mut t, ask: &mut y, n: 0, window: w, person: false };
        go.press(Kind::Button, edit.0, edit.1).unwrap();
        std::thread::sleep(Duration::from_millis(500));
        let row = rows(&mut go, list, viewer).into_iter().find(|r| plain(&r.name).contains(mark));
        let row = row.unwrap_or_else(|| panic!("no row with {mark}: {:?}", items(w, Some(list))));
        let all = items(w, None);
        let del = all.iter().find(|b| b.inside(&row) && b.name.to_lowercase().contains("delete"));
        let del = del.unwrap_or_else(|| {
            panic!("no delete button in {row:?}: {:?}", all.iter().filter(|b| b.inside(&row)).collect::<Vec<_>>())
        });
        let at = del.centre();
        // Hands cannot prove a delete in Clock (no text to check), so the list is read after.
        let click = Action::Click { at, button: sc_core::protocol::Button::Left, times: 1 };
        let _ = go.step(Where::Point(at), click, Expect::Nothing);
        std::thread::sleep(Duration::from_millis(500));
        assert!(!items(w, Some(list)).iter().any(|r| plain(&r.name).contains(mark)), "{mark} is still listed");
        close(w);
    }
    fn close(w: u64) {
        let (mut t, _) = cleaner(w);
        let mut y = yes;
        let mut go = Go { t: &mut t, ask: &mut y, n: 0, window: w, person: false };
        let _ = go.step(Where::Window, Action::Window(WindowAction::Close), Expect::WindowCloses);
    }

    /// The person's own command leaves the app it opened in front. A test started in the background cannot, so it
    /// brings Clock forward as the person would.
    fn clock_in_front() {
        let (r, t) = timed(&Skill::Open(&CLOCK));
        r.unwrap();
        let w = t.opened.or(open_window("Clock")).unwrap();
        assert!(crate::act::bring_front(w));
    }

    static CLOCK_TESTS: std::sync::Mutex<()> = std::sync::Mutex::new(());
    const CLOCK_PKG: &str = "Microsoft.WindowsAlarms_8wekyb3d8bbwe";

    #[test]
    fn clock_timer_and_stopwatch() {
        if crate::no_turn() {
            return;
        }
        // Both Clock tests share one backup: never at once.
        let _one = CLOCK_TESTS.lock().unwrap_or_else(|e| e.into_inner());
        let Some(_b) = Backup::take("clock", CLOCK_PKG, "Time.exe") else { return };
        clock_in_front();
        // The stopwatch first, so the timer then also proves the change of page.
        for c in [Ctl::Start, Ctl::Pause, Ctl::Reset] {
            timed(&Skill::Stopwatch(c)).0.unwrap();
        }
        let (r, t) = timed(&Skill::Timer { secs: 3600 + 2 * 60 + 5, name: Some("sc test tea".into()) });
        let window = t.opened.or(open_window("Clock")).expect("Clock window");
        let said = r.unwrap();
        assert!(said.starts_with("Timer \"sc test tea\" set for 1 hour 2 minutes 5 seconds and running"), "{said}");
        for (c, want) in [(Ctl::Pause, "Paused"), (Ctl::Start, "Running"), (Ctl::Reset, "Not Started")] {
            let said = timed(&Skill::TimerDo(c)).0.unwrap();
            assert!(said.contains("sc test tea") && said.contains(&want.to_lowercase()), "{c:?}: {said}");
        }
        delete_row(window, ("Edit timer", "EditTimersButton"), ("TimerViewGrid", "TimerScrollViewer"), "sc test tea");
    }

    #[test]
    fn clock_alarm() {
        if crate::no_turn() {
            return;
        }
        // Both Clock tests share one backup: never at once.
        let _one = CLOCK_TESTS.lock().unwrap_or_else(|e| e.into_inner());
        let Some(_b) = Backup::take("clock", CLOCK_PKG, "Time.exe") else { return };
        clock_in_front();
        let (r, t) = timed(&Skill::Alarm { hour: 4, minute: 17 });
        let window = t.opened.or(open_window("Clock")).expect("Clock window");
        assert!(r.unwrap().starts_with("Alarm set for 04:17"));
        delete_row(window, ("Edit alarms", "EditAlarmsButton"), ("AlarmViewGrid", "AlarmsScrollViewer"), "4:17");
    }

    #[test]
    fn calculator() {
        if crate::no_turn() {
            return;
        }
        // A sum changes no setting; only a window this test opened is closed after.
        let was_open = open_window("Calculator").is_some();
        let (r, t) = timed(&parse("what is 23 times 17 in calculator").unwrap());
        let said = r.unwrap();
        assert!(said.starts_with("Display is 391"), "{said}");
        let (r, _) = timed(&Skill::Calc { a: 7.5, op: '/', b: -2.0 });
        assert!(r.unwrap().contains("3.75"));
        if !was_open {
            close(t.opened.or(open_window("Calculator")).unwrap());
        }
    }

    #[test]
    fn notepad() {
        if crate::no_turn() {
            return;
        }
        let Some(_b) = Backup::take("notepad", "Microsoft.WindowsNotepad_8wekyb3d8bbwe", "Notepad.exe") else { return };
        let (r, _) = timed(&parse("write Space Command test, safe to delete in a new note").unwrap());
        assert_eq!(r.unwrap().split(" (").next(), Some("Wrote it in a new note in Notepad"));
        // The backup put back on drop removes the tab.
    }
}
