//! Typing into fields, adding to them, renaming files and switches, and reading back what a field holds.

use super::*;

/// Brings the window to the front and gives the control the focus, until it keeps it.
pub(super) fn focus(ui: &Ui, e: &IUIAutomationElement, window: u64) -> Result<(), Cut> {
    // Keys go to the window in front, so bring it there first (scoreboard: typing from behind went nowhere).
    let brought = !in_front(window);
    if !bring_front(window) {
        return Err(Cut::Failed("Windows did not let me bring the window to the front, and typing needs it there".into()));
    }
    // A window just brought forward puts back its own focus a moment later; ask again until the field keeps it.
    let until = Instant::now() + Duration::from_millis(400);
    loop {
        unsafe { e.SetFocus() }?;
        // Edge brought forward puts its own focus back a moment later, after ours (r33k speed runs): it must hold.
        if ui.has_focus(e) && (!brought || (sleep_ms(40) && ui.has_focus(e))) {
            break;
        }
        if Instant::now() >= until {
            return Err(Cut::Failed("the field did not take the focus".into()));
        }
        sleep(Duration::from_millis(40));
    }
    Ok(())
}

/// For a field that ignores a direct write: focus it, select all and type. Only into the window in front,
/// and only when the focus really landed on this field.
pub(super) fn type_into(
    ui: &Ui,
    e: &IUIAutomationElement,
    window: u64,
    text: &str,
    allowed: &dyn Fn() -> bool,
    at_end: bool,
) -> Result<Option<Restore>, Cut> {
    focus(ui, e, window)?;
    // Before each key packet: still this window in front and this field focused (review 4, point 3).
    let moved = std::cell::Cell::new(None);
    let still = || {
        if !allowed() {
            return false;
        }
        // A pop-up of the window itself (Edge's list of earlier entries) may be in front; the field must still have
        // the focus, as below.
        if !keys_reach(window) {
            let front = unsafe { windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow() }.0 as u64;
            let program = crate::reader::program_of(crate::reader::window_process(front)).0;
            let program = program.rsplit('\\').next().unwrap_or_default().to_string();
            moved.set(Some(format!("another window came to the front before I typed ({program})")));
            return false;
        }
        let kept = ui.has_focus(e);
        moved.set((!kept).then(|| "the focus left the field before I typed".into()));
        kept
    };
    let r = type_field(text, &still, at_end);
    match (r, moved.take()) {
        (Err(Cut::Stopped), Some(why)) => Err(Cut::Failed(why)),
        (r, _) => r,
    }
}

/// Replaces the field's text, or with `at_end` types after it.
fn type_field(text: &str, allowed: &dyn Fn() -> bool, at_end: bool) -> Result<Option<Restore>, Cut> {
    input::keys(if at_end { "ctrl+end" } else { "ctrl+a" }, allowed)?;
    if text.is_empty() && !at_end {
        return input::keys("delete", allowed).map(|_| None);
    }
    // A new line as Shift+Enter: in a chat box a plain Enter sends, and in a one-line field it submits the form.
    let text = lines(text);
    if text.chars().count() >= input::PASTE_FROM {
        return input::type_text(&text, allowed);
    }
    for (i, line) in text.split('\n').enumerate() {
        let typed = |l: &str| if l.is_empty() { Ok(None) } else { input::type_text(l, allowed) };
        let r = match i {
            0 => typed(line),
            _ => input::keys("shift+enter", allowed).and_then(|_| typed(line)),
        };
        r.map_err(|e| if i > 0 { Cut::Partly } else { e })?;
    }
    Ok(None)
}

/// The field shows what was written. A date part shows "3" as "03" (scoreboard); an emptied web editor shows one new line.
pub(crate) fn same_text(shown: &str, wanted: &str, name: &str) -> bool {
    let part = ["day ", "month ", "year "].iter().any(|p| name.to_lowercase().starts_with(p));
    let number = |s: &str| s.chars().all(|c| c.is_ascii_digit()).then(|| s.trim_start_matches('0').to_string());
    // Discord's editor keeps a character of no width in an empty line.
    let shown = &shown.replace('\u{FEFF}', "");
    let empty = wanted.is_empty() && lines(shown) == "\n";
    empty
        || lines(shown) == lines(wanted)
        || (part && !wanted.is_empty() && number(shown).is_some() && number(shown) == number(wanted))
}

/// The field holds what was written, or the beginning of it when that broke off: nothing the person wrote since.
pub(crate) fn still_ours(shown: &str, wanted: &str, name: &str) -> bool {
    same_text(shown, wanted, name) || lines(wanted).starts_with(lines(shown).trim_end_matches('\n'))
}

/// How long the text of a field is waited for: `wait`, and longer only while more of `want` comes in, each time 1.5 s
/// more. A browser may show nothing new while its page is still busy with typed letters (30 ms each, seen in the room), so
/// then also while its window keeps telling of changes, 0.1 s for each letter. 15 s in all. The person's own key or click
/// ends the longer time at once.
pub(super) struct Arriving {
    want: String,
    typed: Duration,
    first: Option<String>,
    had: usize,
    began: Instant,
    wait: Duration,
    until: Instant,
    stirred: Instant,
    pressed: u64,
}

const MOST: Duration = Duration::from_secs(15);
const STILL: Duration = Duration::from_millis(1500);

/// How long a page may take for these letters. A pasted text is one step for it.
fn typing_time(text: &str) -> Duration {
    let n = text.chars().count();
    if n < input::PASTE_FROM { Duration::from_millis(100 * n as u64).min(MOST) } else { Duration::ZERO }
}

fn letters(s: &str) -> String {
    s.chars().filter(|c| c.is_alphanumeric()).collect()
}

impl Arriving {
    /// `typed`: what was typed into a web page, else empty.
    pub(super) fn new(want: &str, typed: &str, wait: Duration) -> Self {
        let began = Instant::now();
        Self {
            want: letters(want),
            typed: typing_time(typed),
            first: None,
            had: 0,
            began,
            wait,
            until: began + wait,
            stirred: began,
            pressed: crate::hooks::person_pressed(),
        }
    }
    /// False: `now` is as far as it comes. `stirred`: the window told of a change since the last look.
    pub(super) fn more(&mut self, now: Option<&str>, stirred: bool) -> bool {
        self.goes_on(now.unwrap_or_default(), stirred, crate::hooks::person_pressed())
    }
    fn goes_on(&mut self, now: &str, stirred: bool, pressed: u64) -> bool {
        let t = Instant::now();
        let part = letters(now);
        let ours = self.want.starts_with(&part);
        if ours && part.len() > self.had {
            self.had = part.len();
            self.until = self.until.max(t + STILL).min(self.began + MOST.max(self.wait));
        }
        if stirred {
            self.stirred = t;
        }
        let same = self.first.get_or_insert_with(|| now.into()) == now;
        let busy = (same || ours) && t < self.stirred + STILL && t < self.began + self.typed;
        t < self.began + self.wait || pressed == self.pressed && (t < self.until || busy)
    }
}

/// Letters typed at the cursor of a web page, waited for while they still come in: the next press would overtake them.
/// False: only a part of them is there.
pub(super) fn typed_in(ui: &Ui, window: u64, process: u32, text: &str, allowed: &dyn Fn() -> bool) -> bool {
    use crate::field::{Arrived, Field};
    let (began, pressed) = (Instant::now(), crate::hooks::person_pressed());
    let go = || allowed() && crate::hooks::person_pressed() == pressed && began.elapsed() < MOST;
    let watch = Watch::start(process);
    loop {
        let all = Field::at_cursor(ui, window, true).map(|f| f.all_in(text, &go));
        let busy =
            go() && (matches!(all, Ok(Arrived::Growing)) || watch.wait(Duration::ZERO) && began.elapsed() < typing_time(text));
        match all {
            Ok(Arrived::All) | Err(_) => return true,
            _ if busy => {}
            Ok(a) => return a == Arrived::Unseen,
        }
    }
}

/// Adds `text` at the end of a field and proves that what was there still is (review 6, #17). A text box of Windows'
/// own takes the new line at its end, and a web editor is typed into there, so formatting stays. Only another
/// program's plain field is written whole: exactly what it held plus the new line.
pub(super) fn append(
    ui: &Ui,
    e: &IUIAutomationElement,
    window: u64,
    text: &str,
    once: &Once,
    allowed: &dyn Fn() -> bool,
    wait: Duration,
) -> Result<Sent, ReadError> {
    let own = crate::field::own_edit(e);
    // A box with formatted text is said to end in one line end more than it holds.
    let more = own.is_some_and(|h| crate::reader::window_class(h.0 as u64).to_lowercase().starts_with("rich"));
    let held = |t: String| {
        let t = lines(&t);
        if more { t.strip_suffix('\n').unwrap_or(&t).to_string() } else { t }
    };
    let Some(before) = text_of(e, Kind::Document)?.filter(|t| !may_be_cut(e, t)).map(held) else {
        return Ok(Sent::Not(StepResult::DidNotHappen("I cannot read what is in this field, so I could not keep it".into())));
    };
    let sep = if before.is_empty() || before.ends_with('\n') { "" } else { "\n" };
    let want = format!("{before}{sep}{}", lines(text));
    let web = unsafe { e.CurrentFrameworkId() }.is_ok_and(|f| f == "Chrome" || f == "Gecko");
    let value = unsafe { e.GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId) }.ok().filter(|_| !web);
    if value.is_none() && !may_take_front() {
        return Ok(Sent::Not(StepResult::DidNotHappen(NEEDS.into())));
    }
    let added = format!("{sep}{}", lines(text));
    let full = own.and_then(crate::field::room).is_some_and(|r| added.replace('\n', "\r\n").encode_utf16().count() > r);
    if full && more {
        return Ok(Sent::Not(StepResult::DidNotHappen("this box is full, so I added nothing".into())));
    }
    if let Err(r) = once.start(allowed()) {
        return Ok(Sent::Not(r));
    }
    let writable = |p: &IUIAutomationValuePattern| unsafe { p.CurrentIsReadOnly() }.is_ok_and(|r| !r.as_bool());
    let sent = match (&value, own) {
        (Some(p), Some(h)) if !full && writable(p) => crate::field::put_at_end(h, &added, allowed).map(|_| None),
        // shortcut: a program with its own editor of formatted text (Qt) may lose the format here; type at its end as in
        // a web editor once there is such a program to prove it with.
        (Some(p), _) => {
            unsafe { p.SetValue(&BSTR::from(want.replace('\n', "\r\n"))) }.map(|_| None).map_err(|e| Cut::Failed(e.message()))
        }
        (None, _) => {
            by_hand("a web editor is typed into at its end, so its formatting stays");
            type_into(ui, e, window, &format!("{sep}{text}"), allowed, true)
        }
    };
    if value.is_some() && sent.is_ok() {
        tell_written(e);
    }
    // Kept until the result is seen, then the old clipboard comes back.
    let (_restore, failed) = match sent {
        Err(Cut::Stopped) => return Ok(Sent::Not(StepResult::Stopped)),
        Err(Cut::Partly) => {
            return Ok(Sent::Not(StepResult::Unknown("it was cut off part way, so part of it may be there".into())));
        }
        Err(Cut::Failed(why)) => (None, Some(why)),
        Ok(r) => (r, None),
    };
    let kept = |now: &str| now.starts_with(before.trim_end());
    let watch = web.then(|| Watch::start(crate::reader::window_process(window)));
    let mut comes = Arriving::new(&want, if web { text } else { "" }, wait);
    let mut stirred = false;
    loop {
        let now = text_of(e, Kind::Document)?.map(held).unwrap_or_default();
        if now == want || (web && web_appended(&before, &now, text)) {
            return Ok(Sent::Yes(Some(Proof::ResultChecked)));
        }
        if !comes.more(Some(&now), stirred) || !allowed() {
            return Ok(match failed {
                Some(why) if now == before => Sent::Not(StepResult::DidNotHappen(why)),
                _ if !kept(&now) => Sent::Not(StepResult::Unknown("the text that was there is not all there any more".into())),
                _ => Sent::Yes(None),
            });
        }
        let pause = Duration::from_millis(25);
        match &watch {
            Some(w) => stirred = w.wait(pause),
            None => sleep(pause),
        }
    }
}

/// Renames one file in the folder a File Explorer window shows, never over another, and checks both
/// names on disk after (review 6, #17).
pub(super) fn rename(
    ui: &Ui,
    window: u64,
    from: &str,
    to: &str,
    once: &Once,
    allowed: &dyn Fn() -> bool,
) -> Result<Sent, ReadError> {
    let not = |why: String| Ok(Sent::Not(StepResult::DidNotHappen(why)));
    let Some(folder) = ui.folder_of(window) else { return not("I cannot see which folder this window shows".into()) };
    let (old, new) = match rename_paths(&folder, from, to) {
        Ok(p) => p,
        Err(why) => return not(why),
    };
    if let Err(r) = once.start(allowed()) {
        return Ok(Sent::Not(r));
    }
    let size = std::fs::metadata(&old).map(|m| m.len()).ok();
    use windows::Win32::Storage::FileSystem::{MOVE_FILE_FLAGS, MoveFileExW};
    // Without MOVEFILE_REPLACE_EXISTING: a file that appeared since the check stays as it is.
    let moved = unsafe { MoveFileExW(&HSTRING::from(old.as_os_str()), &HSTRING::from(new.as_os_str()), MOVE_FILE_FLAGS(0)) };
    if let Err(e) = moved {
        return not(format!("Windows did not rename it: {}", e.message()));
    }
    let listed = |p: &Path| {
        std::fs::read_dir(&folder).is_ok_and(|mut d| d.any(|f| f.is_ok_and(|f| Some(f.file_name().as_os_str()) == p.file_name())))
    };
    let right = listed(&new) && !listed(&old) && std::fs::metadata(&new).map(|m| m.len()).ok() == size;
    Ok(match right {
        true => Sent::Yes(Some(Proof::ResultChecked)),
        false => Sent::Not(StepResult::Unknown("Windows said it renamed it, but the names on disk do not show it".into())),
    })
}

/// The exact file to rename and its new path, or why not. Names are compared as Windows does, in any case.
fn rename_paths(folder: &Path, from: &str, to: &str) -> Result<(std::path::PathBuf, std::path::PathBuf), String> {
    for n in [from, to] {
        let stem = n.split('.').next().unwrap_or_default().trim().to_lowercase();
        let device = ["con", "prn", "aux", "nul"].contains(&stem.as_str())
            || (stem.len() == 4
                && (stem.starts_with("com") || stem.starts_with("lpt"))
                && stem.ends_with(|c: char| c.is_ascii_digit()));
        if n.trim().is_empty() || n.chars().any(|c| c < ' ' || r#"<>:"/\|?*"#.contains(c)) || n.ends_with(['.', ' ']) || device {
            return Err(format!("\"{n}\" cannot be a file name"));
        }
    }
    let names: Vec<String> = std::fs::read_dir(folder)
        .map_err(|e| format!("I cannot list {}: {e}", folder.display()))?
        .flatten()
        .map(|f| f.file_name().to_string_lossy().into_owned())
        .collect();
    let same = |a: &str, b: &str| a.to_lowercase() == b.to_lowercase();
    let old = match names.iter().find(|n| same(n, from)) {
        Some(n) => n.clone(),
        None => {
            // A person who sees no file endings says "draft" for "draft.txt".
            let fits: Vec<_> = names
                .iter()
                .filter(|n| !from.contains('.') && Path::new(n).file_stem().is_some_and(|s| same(&s.to_string_lossy(), from)))
                .collect();
            match fits[..] {
                [one] => one.clone(),
                [] => return Err(format!("there is no file named {from} in {}", folder.display())),
                _ => return Err(format!("several files are called {from}: say which, with its ending")),
            }
        }
    };
    // Explorer keeps a hidden ending the same way.
    let to = match Path::new(&old).extension() {
        Some(x) if !from.contains('.') && !to.contains('.') => format!("{to}.{}", x.to_string_lossy()),
        _ => to.to_string(),
    };
    if old == to {
        return Err(format!("{old} already has that name"));
    }
    if names.iter().any(|n| same(n, &to)) && !same(&old, &to) {
        return Err(format!("there is already a file named {to}, and I never replace one"));
    }
    Ok((folder.join(old), folder.join(to)))
}

pub(super) fn switch(on: bool) -> ToggleState {
    if on { ToggleState_On } else { ToggleState_Off }
}
/// Apps store line ends differently. The text is the same.
/// A web editor keeps its own kind of line end: the old text first, then a break, then the new text last.
/// An unchanged document that already ended in the text is not it (review 8, B13).
fn web_appended(before: &str, now: &str, text: &str) -> bool {
    let (old, line) = (before.trim_end(), lines(text));
    now.strip_prefix(old)
        .is_some_and(|added| added.trim() == line.trim() && (old.is_empty() || added.trim_start_matches(' ').starts_with('\n')))
}

pub(super) fn lines(s: &str) -> String {
    s.replace("\r\n", "\n").replace('\r', "\n")
}
pub(super) fn file_is(path: &Path, text: &str) -> bool {
    std::fs::read_to_string(path).is_ok_and(|t| lines(t.trim_start_matches('\u{feff}')) == lines(text))
}

/// Windows gives the value of a plain text box only up to here, and does not say that it cut.
const CUT: usize = 4096;

/// Whether `text`, from `text_of`, may be only the first part: as long as Windows' limit, and no text pattern to ask.
pub(crate) fn may_be_cut(e: &IUIAutomationElement, text: &str) -> bool {
    let asked = || unsafe { e.GetCurrentPatternAs::<IUIAutomationTextPattern>(UIA_TextPatternId) }.is_ok();
    at_limit(text) && !asked()
}

fn at_limit(text: &str) -> bool {
    (CUT - 1..=CUT).contains(&text.encode_utf16().count())
}

pub(crate) fn text_of(e: &IUIAutomationElement, kind: Kind) -> Result<Option<String>, ReadError> {
    unsafe {
        let mut value = None;
        if let Ok(p) = e.GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId) {
            let v = p.CurrentValue()?;
            if v.len() < CUT - 1 {
                return Ok(Some(String::from_utf16_lossy(&v)));
            }
            value = Some(v);
        }
        if matches!(kind, Kind::Edit | Kind::Document)
            && let Ok(p) = e.GetCurrentPatternAs::<IUIAutomationTextPattern>(UIA_TextPatternId)
        {
            let whole = p.DocumentRange()?.GetText(-1)?;
            if value.as_ref().is_none_or(|v| whole.len() > v.len()) {
                return Ok(Some(String::from_utf16_lossy(&whole)));
            }
        }
        Ok(value.map(|v| String::from_utf16_lossy(&v)))
    }
}

/// What a control is called and what it holds. A label or a row holds its own name, which is then not said again.
pub(crate) fn text_or_name(kind: Kind, name: String, own: Option<String>) -> (String, String) {
    match own.filter(|t| !t.is_empty()) {
        Some(t) => (name, t),
        None if matches!(kind, Kind::Edit | Kind::Document | Kind::ComboBox) => (name, String::new()),
        None => ("a text".into(), name),
    }
}

/// The parts of a date in the order a date field shows them ("day", "month", "year").
/// "1990-03-14", "14 March 1990", "March 14, 1990", or three numbers in the field's own order.
pub(super) fn date_values(text: &str, order: &[&str]) -> Option<Vec<String>> {
    const MONTHS: [&str; 12] = ["jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec"];
    let words: Vec<String> =
        text.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(str::to_lowercase).collect();
    if words.len() != 3 {
        return None;
    }
    let named = words.iter().position(|w| w.len() >= 3 && w.chars().all(char::is_alphabetic));
    let (mut d, mut m, mut y) = (None, None, None);
    match named {
        Some(i) => {
            m = Some(MONTHS.iter().position(|n| words[i].starts_with(n))? as u32 + 1);
            for w in words.iter().enumerate().filter(|(j, _)| *j != i).map(|(_, w)| w) {
                if w.len() == 4 { y = w.parse().ok() } else { d = w.parse().ok() }
            }
        }
        None if words[0].len() == 4 => (y, m, d) = (words[0].parse().ok(), words[1].parse().ok(), words[2].parse().ok()),
        None => {
            for (part, w) in order.iter().zip(&words) {
                let n = w.parse().ok();
                match *part {
                    "day" => d = n,
                    "month" => m = n,
                    _ => y = n,
                }
            }
        }
    }
    let (d, m, y) = (d?, m?, y?);
    if !(1..=31).contains(&d) || !(1..=12).contains(&m) || !(1000..=9999).contains(&y) {
        return None;
    }
    Some(
        order
            .iter()
            .map(|p| match *p {
                "day" => format!("{d:02}"),
                "month" => format!("{m:02}"),
                _ => y.to_string(),
            })
            .collect(),
    )
}

/// A date in one of the orders date fields have.
pub(super) fn may_be_date(text: &str) -> bool {
    [["day", "month", "year"], ["month", "day", "year"]].iter().any(|order| date_values(text, order).is_some())
}

/// The window in front is a pop-up that `window` owns.
pub(super) fn popup_of(window: u64) -> bool {
    use windows::Win32::UI::WindowsAndMessaging::{GA_ROOTOWNER, GetAncestor, GetForegroundWindow};
    let front = unsafe { GetForegroundWindow() };
    !front.is_invalid() && unsafe { GetAncestor(front, GA_ROOTOWNER) }.0 as u64 == window
}

fn sleep_ms(ms: u64) -> bool {
    sleep(Duration::from_millis(ms));
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A line added to a box with formatted text leaves the bold word bold, and what is there is not written anew.
    #[test]
    fn a_line_added_to_formatted_text_keeps_its_format() {
        use windows::Win32::System::LibraryLoader::LoadLibraryW;
        use windows::Win32::UI::WindowsAndMessaging::*;
        let (tell, told) = std::sync::mpsc::channel();
        std::thread::spawn(move || unsafe {
            LoadLibraryW(windows::core::w!("Msftedit.dll")).unwrap();
            let make = |class, style, up| {
                CreateWindowExW(Default::default(), class, None, style, 0, 0, 400, 90, up, None, None, None).unwrap()
            };
            let root = make(windows::core::w!("STATIC"), WS_POPUP, None);
            let many = WS_CHILD | WINDOW_STYLE((ES_MULTILINE | ES_AUTOVSCROLL) as u32);
            let rich = make(windows::core::w!("RICHEDIT50W"), many, Some(root));
            let text = windows::core::w!("bold and plain");
            SendMessageW(rich, WM_SETTEXT, None, Some(LPARAM(text.as_ptr() as isize)));
            tell.send(rich.0 as u64).unwrap();
            let mut m = MSG::default();
            while GetMessageW(&mut m, None, 0, 0).as_bool() {
                DispatchMessageW(&m);
            }
        });
        let h = HWND(told.recv().unwrap() as *mut _);
        // A CHARFORMATW of the letters from `at` on: its size, a mask, then the effects, of which the first is bold.
        let four = |at: usize, message, mut f: [u32; 23]| unsafe {
            SendMessageW(h, 0xB1 /* EM_SETSEL */, Some(WPARAM(at)), Some(LPARAM(at as isize + 3)));
            f[0] = size_of_val(&f) as u32;
            SendMessageW(h, message, Some(WPARAM(1)), Some(LPARAM(&raw mut f as isize)));
            f[2] & 1 != 0
        };
        let bold = || [0, 5].map(|at| four(at, 0x43A /* EM_GETCHARFORMAT */, [0; 23]));
        let mut on = [0; 23];
        (on[1], on[2]) = (1, 1);
        four(0, 0x444 /* EM_SETCHARFORMAT */, on);
        assert_eq!(bold(), [true, false]);
        let ui = Ui::new().unwrap();
        let e = unsafe { ui.automation.ElementFromHandle(h) }.unwrap();
        let r = append(&ui, &e, h.0 as u64, "one more", &Once::default(), &|| true, Duration::from_secs(2)).unwrap();
        let now = lines(&text_of(&e, Kind::Document).unwrap().unwrap());
        assert_eq!(now.trim_end(), "bold and plain\none more");
        assert_eq!(bold(), [true, false], "the format of the text that was there");
        assert!(matches!(r, Sent::Yes(Some(Proof::ResultChecked))));
        // Full: said, and nothing of it is written.
        unsafe {
            SendMessageW(h, 0x435 /* EM_EXLIMITTEXT */, None, Some(LPARAM(25)))
        };
        let r = append(&ui, &e, h.0 as u64, "far too long", &Once::default(), &|| true, Duration::from_secs(2)).unwrap();
        assert!(matches!(r, Sent::Not(StepResult::DidNotHappen(why)) if why.contains("full")));
        assert_eq!(lines(&text_of(&e, Kind::Document).unwrap().unwrap()).trim_end(), "bold and plain\none more");
        // Known before text is written over it: the whole has two formats, the new line one.
        let all =
            unsafe { e.GetCurrentPatternAs::<IUIAutomationTextPattern>(UIA_TextPatternId).unwrap().DocumentRange() }.unwrap();
        let line = unsafe { all.FindText(&BSTR::from("one more"), false, false) }.unwrap();
        assert_eq!([&all, &line].map(|r| crate::field::mixed(&ui, r)), [true, false]);
    }

    /// Notepad's old kind of box: the new line is a real line there, and it is seen.
    #[test]
    fn a_line_added_to_a_plain_box_is_seen() {
        use windows::Win32::UI::WindowsAndMessaging::*;
        let (tell, told) = std::sync::mpsc::channel();
        std::thread::spawn(move || unsafe {
            let make = |class, style, up| {
                CreateWindowExW(Default::default(), class, None, style, 0, 0, 400, 90, up, None, None, None).unwrap()
            };
            let root = make(windows::core::w!("STATIC"), WS_POPUP, None);
            let many = WS_CHILD | WINDOW_STYLE((ES_MULTILINE | ES_AUTOVSCROLL | ES_WANTRETURN) as u32);
            let edit = make(windows::core::w!("EDIT"), many, Some(root));
            SendMessageW(edit, WM_SETTEXT, None, Some(LPARAM(windows::core::w!("First line").as_ptr() as isize)));
            tell.send(edit.0 as u64).unwrap();
            let mut m = MSG::default();
            while GetMessageW(&mut m, None, 0, 0).as_bool() {
                DispatchMessageW(&m);
            }
        });
        let h = HWND(told.recv().unwrap() as *mut _);
        let ui = Ui::new().unwrap();
        let e = unsafe { ui.automation.ElementFromHandle(h) }.unwrap();
        let r = append(&ui, &e, h.0 as u64, "Dhaka", &Once::default(), &|| true, Duration::from_secs(2)).unwrap();
        assert_eq!(text_of(&e, Kind::Document).unwrap().unwrap(), "First line\r\nDhaka");
        assert!(matches!(r, Sent::Yes(Some(Proof::ResultChecked))));
        // The box takes no more by typing: nothing is cut off, the text is written whole.
        unsafe {
            SendMessageW(h, 0xC5 /* EM_SETLIMITTEXT */, Some(WPARAM(20)), None)
        };
        let r = append(&ui, &e, h.0 as u64, "Bangladesh", &Once::default(), &|| true, Duration::from_secs(2)).unwrap();
        assert_eq!(text_of(&e, Kind::Document).unwrap().unwrap(), "First line\r\nDhaka\r\nBangladesh");
        assert!(matches!(r, Sent::Yes(Some(Proof::ResultChecked))));
    }

    #[test]
    fn a_text_as_long_as_windows_gives_may_be_cut() {
        let long = |n| at_limit(&"x".repeat(n));
        assert_eq!([4094, 4095, 4096, 4097].map(long), [false, true, true, false]);
        assert!(at_limit(&"\u{1f600}".repeat(2048)), "Windows counts halves");
    }

    /// H10: a label is copied by its name, an empty box is empty and never copied by its label.
    #[test]
    fn a_label_holds_its_name_and_an_empty_box_nothing() {
        let t = |kind, own: Option<&str>| text_or_name(kind, "Total".into(), own.map(String::from)).1;
        assert_eq!(t(Kind::Edit, Some("40")), "40");
        assert_eq!((t(Kind::Edit, Some("")), t(Kind::Edit, None), t(Kind::ComboBox, None)), Default::default());
        assert_eq!((t(Kind::Other, None), t(Kind::ListItem, Some(""))), ("Total".into(), "Total".into()));
    }

    /// Text that still comes in is waited for; what stands still, or is written another way, only the usual time.
    #[test]
    fn only_arriving_text_is_waited_for_longer() {
        let ms = Duration::from_millis;
        let want = "one two three";
        let mut a = Arriving::new(want, "", ms(60));
        let p = a.pressed;
        assert!(a.goes_on("one", false, p), "it began");
        sleep(ms(100));
        assert!(a.goes_on("one", false, p) && a.goes_on("one two", false, p), "still coming, past the usual time");
        assert!(!a.goes_on("one two th", false, p + 1), "the person's key ends it");
        for other in ["(017) 12", "", "someone else"] {
            let mut a = Arriving::new(want, "", ms(30));
            a.goes_on(other, true, p);
            sleep(ms(50));
            assert!(!a.goes_on(other, true, p), "{other}");
        }
        a = Arriving::new(want, want, ms(30));
        a.began -= MOST;
        assert!(!a.goes_on("one two", true, p), "never longer than 15 s");
        // A busy page shows the old text while its window stirs.
        let mut a = Arriving::new(want, want, ms(30));
        a.goes_on("old", true, p);
        sleep(ms(50));
        assert!(a.goes_on("old", true, p) && !a.goes_on("old", true, p + 1) && !a.goes_on("0n3", true, p));
        a.stirred -= STILL;
        assert!(!a.goes_on("old", false, p), "nothing stirs");
    }

    #[test]
    fn a_web_append_must_add_a_line() {
        assert!(web_appended("buy milk", "buy milk\n\ncall Sam", "call Sam"));
        assert!(web_appended("", "call Sam", "call Sam"));
        assert!(!web_appended("buy milk\ncall Sam", "buy milk\ncall Sam", "call Sam"), "nothing was added");
        assert!(!web_appended("buy milk", "buy milk call Sam", "call Sam"), "a space is not a new line");
        assert!(!web_appended("buy milk", "call Sam", "call Sam"), "the old text went");
    }

    #[test]
    fn rename_finds_the_exact_file_and_never_replaces_one() {
        let f = std::env::temp_dir().join(format!("sc-rename-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&f);
        std::fs::create_dir_all(&f).unwrap();
        for n in ["draft.txt", "budget.txt", "photo.jpg", "photo.png"] {
            std::fs::write(f.join(n), "x").unwrap();
        }
        let ok = |from: &str, to: &str| {
            rename_paths(&f, from, to)
                .map(|(a, b)| (a.strip_prefix(&f).unwrap().to_owned(), b.strip_prefix(&f).unwrap().to_owned()))
        };
        let p = |a: &str, b: &str| Ok((a.into(), b.into()));
        assert_eq!(ok("draft.txt", "final.txt"), p("draft.txt", "final.txt"));
        assert_eq!(ok("DRAFT.TXT", "final.txt"), p("draft.txt", "final.txt"), "Windows names have no case");
        assert_eq!(ok("draft", "final"), p("draft.txt", "final.txt"), "a hidden ending stays");
        assert_eq!(ok("draft.txt", "Draft.txt"), p("draft.txt", "Draft.txt"), "only the case changes");
        assert!(ok("draft.txt", "budget.txt").unwrap_err().contains("already"));
        assert!(ok("draft", "BUDGET").unwrap_err().contains("already"));
        assert!(ok("photo", "x").unwrap_err().contains("several"));
        assert!(ok("missing.txt", "x.txt").unwrap_err().contains("no file"));
        assert!(ok("draft.txt", "draft.txt").unwrap_err().contains("already has"));
        for bad in ["a/b.txt", "..\\up.txt", "con.txt", "x?.txt", "end.", ""] {
            assert!(ok("draft.txt", bad).unwrap_err().contains("cannot be"), "{bad}");
        }
        let _ = std::fs::remove_dir_all(&f);
    }

    #[test]
    fn a_date_part_shows_its_number_padded() {
        assert!(same_text("03", "3", "Month Birthday"));
        assert!(same_text("line\r\n", "line\n", "Notes"));
        assert!(!same_text("0123", "123", "Phone"), "only date parts");
        assert!(same_text("\n", "", "Notes") && !same_text("a\n", "", "Notes") && !same_text("\n", "a", "Notes"));
        assert!(same_text("\u{FEFF}\n", "", "Message") && same_text("a\n\u{FEFF}\n", "a\n\n", "Message"), "Discord's empty line");
        // What a write that broke off left there is ours to take back; a word of the person's is not.
        assert!(still_ours("line one\r\nli", "line one\nline two", "Notes") && still_ours("03", "3", "Month Birthday"));
        assert!(!still_ours("line one and mine", "line one\nline two", "Notes"));
        assert!(!same_text("04", "3", "Month Birthday"));
    }

    #[test]
    fn a_date_is_split_into_the_fields_parts() {
        let dmy = ["day", "month", "year"];
        let want = Some(vec!["14".to_string(), "03".into(), "1990".into()]);
        for t in ["1990-03-14", "14 March 1990", "March 14, 1990", "14/03/1990", "14.3.1990", "14 mar 1990"] {
            assert_eq!(date_values(t, &dmy), want, "{t}");
        }
        // A US field reads its numbers month first.
        assert_eq!(date_values("03/14/1990", &["month", "day", "year"]), Some(vec!["03".into(), "14".into(), "1990".into()]));
        for t in ["14/13/1990", "tomorrow", "1990-03", "32 March 1990", "Rina Akter"] {
            assert_eq!(date_values(t, &dmy), None, "{t}");
        }
        for (t, date) in
            [("03/14/1990", true), ("14/03/1990", true), ("1990-03-14", true), ("hello", false), ("see you at 5", false)]
        {
            assert_eq!(may_be_date(t), date, "{t}");
        }
    }

    /// Review 4, point 3: the focus moves to another field half way through a long type.
    /// Only our own testwin; real keys go to it alone.
    #[test]
    fn typing_stops_when_the_focus_moves() {
        if crate::no_turn() {
            return;
        }
        let me = std::env::current_exe().unwrap();
        let exe = me.ancestors().map(|a| a.join("testwin.exe")).find(|p| p.exists()).expect("build testwin first");
        let dir = std::env::temp_dir().join(format!("sc-focus-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir); // left by an earlier run with the same process id
        std::fs::create_dir_all(&dir).unwrap();
        let mut child = std::process::Command::new(exe)
            .args(["SC test focus".as_ref(), dir.as_os_str(), "--form".as_ref()])
            .stdout(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        let out = child.stdout.take().unwrap();
        let _win = Closes::new(child);
        let mut line = String::new();
        io::BufRead::read_line(&mut io::BufReader::new(out), &mut line).unwrap();
        let window: u64 = line.trim().parse().unwrap();
        let ui = Ui::new().unwrap();
        let field = |n: &str| ui.find(window, &Place::named(Kind::Edit, n)).unwrap().1;
        let (first, city) = (field("First name"), field("City"));
        let calls = std::cell::Cell::new(0);
        let allowed = || {
            calls.set(calls.get() + 1);
            if calls.get() == 4 {
                unsafe { city.SetFocus() }.unwrap();
                // The other program moves its focus a moment later.
                let until = Instant::now() + Duration::from_millis(500);
                while !ui.has_focus(&city) && Instant::now() < until {
                    sleep(Duration::from_millis(5));
                }
            }
            true
        };
        let r = type_into(&ui, &first, window, &"a".repeat(150), &allowed, false);
        let text = |id: i32| {
            let mut buf = [0u16; 256];
            let n = unsafe {
                SendDlgItemMessageW(HWND(window as *mut _), id, WM_GETTEXT, WPARAM(256), LPARAM(buf.as_mut_ptr() as isize))
            };
            String::from_utf16_lossy(&buf[..n.0 as usize])
        };
        let (got_first, got_city) = (text(230), text(231));
        drop(_win);
        let _ = std::fs::remove_dir_all(dir);
        let calls = calls.get();
        assert_eq!(r.err(), Some(Cut::Partly), "{calls} looks; First name {got_first:?}, City {got_city:?}");
        assert_eq!(got_city, "", "typed into the field the focus moved to");
        assert!(!got_first.is_empty() && got_first.len() < 150, "{got_first}");
    }

    /// Closes the test window when dropped, also on a panic, and at a time limit of 60 s so a hung test fails.
    struct Closes(Arc<std::sync::Mutex<std::process::Child>>);
    impl Closes {
        fn new(c: std::process::Child) -> Self {
            let c = Arc::new(std::sync::Mutex::new(c));
            let w = Arc::downgrade(&c);
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_secs(60));
                if let Some(c) = w.upgrade() {
                    eprintln!("time limit: closing the test window");
                    let _ = c.lock().unwrap_or_else(|e| e.into_inner()).kill();
                }
            });
            Self(c)
        }
    }
    impl Drop for Closes {
        fn drop(&mut self) {
            let mut c = self.0.lock().unwrap_or_else(|e| e.into_inner());
            let _ = c.kill();
            let _ = c.wait();
        }
    }
}
