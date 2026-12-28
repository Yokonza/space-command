//! r36o: the box that has the cursor. Text goes in there, comes out again, and the marked text is read and changed.
//! It runs on the reader's worker. Where it can be, text is given to the box itself (`Way`), so a window that comes in
//! front in the same moment gets none of it; a key is sent only while this same box has the focus.

use crate::input::{self, Cut, Restore};
use crate::reader::{Control, ReadError, Ui, Where, window_class};
use sc_core::dictate::clean;
use sc_core::rules::{says_terminal, secret_box, terminal};
use sc_core::step::{Kind, Seen};
use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// The most marked text that is read.
pub(crate) const MOST: usize = 12_000;
const CLICK: &str = "Click into a text box first";

/// How a new line is made in a box without sending or submitting what is in it.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Break {
    Enter,
    ShiftEnter,
    /// One line only: a space.
    Space,
}

/// How text gets into a box.
#[derive(Clone, Copy, PartialEq)]
enum Way {
    /// A Windows text box takes it whole, in one message to itself.
    Whole(HWND),
    /// A web page's window takes characters sent to it; only new lines are keys.
    Letters,
    /// Any other program: keys, a few at a time, each time only while the box still has the focus.
    Keys,
}

pub(crate) struct Field<'a> {
    ui: &'a Ui,
    window: u64,
    e: IUIAutomationElement,
    pub(crate) c: Control,
    text: Option<IUIAutomationTextPattern>,
    /// False: the person set what may be seen to Nothing, so no text is read here.
    see: bool,
    web: bool,
    aria: String,
    /// The box's own class: xterm's says it is a terminal.
    class: String,
    /// The part of the window that has its keys, for characters sent to it.
    keys: HWND,
}

/// Line ends as one "\n", as every program shows them differently.
pub(crate) fn plain(s: &str) -> String {
    s.replace("\r\n", "\n").replace(['\r', '\u{b}', '\u{2028}', '\u{2029}'], "\n")
}

/// Windows' own texts (`BSTR`) as one string.
fn words(r: &IUIAutomationTextRange, most: i32) -> Option<String> {
    unsafe { r.GetText(most) }.ok().map(|t| plain(&String::from_utf16_lossy(&t)))
}

/// More than one format in `r`. A program that does not tell counts as one.
pub(crate) fn mixed(ui: &Ui, r: &IUIAutomationTextRange) -> bool {
    let Ok(mixed) = (unsafe { ui.automation.ReservedMixedAttributeValue() }) else { return false };
    let marks = [
        UIA_FontWeightAttributeId,
        UIA_IsItalicAttributeId,
        UIA_UnderlineStyleAttributeId,
        UIA_StrikethroughStyleAttributeId,
        UIA_ForegroundColorAttributeId,
        UIA_FontSizeAttributeId,
        UIA_FontNameAttributeId,
    ];
    let value = |id| unsafe { r.GetAttributeValue(id) }.ok().and_then(|v| windows::core::IUnknown::try_from(&v).ok());
    marks.into_iter().any(|id| value(id).is_some_and(|v| v == mixed))
}

/// May the text of this box go to an AI? Never a password, a code, a card or a payment.
pub(crate) fn readable(s: &Seen) -> Result<(), String> {
    match secret_box(s) {
        true => Err("That box is for a password, a code or a payment, so I do not read it".into()),
        false => Ok(()),
    }
}

/// How the text an AI wrote goes in over the marked text.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Lay {
    /// A text box everybody knows: as any text.
    Known,
    /// One paste, with its lines.
    Lines,
    /// One paste, with lines only where the marked text had some.
    AsBefore,
    /// One paste on one line: a line end could be an Enter to a command line.
    OneLine,
}

/// May an AI's words replace the marked text here, and how? The one rule. `known`: Windows' own edit classes, or a text
/// field of a page in a real browser. `writes`: the box itself says that one writes in it. `console`: what is typed in
/// this program may run (`runs`). `class`: the box's own.
pub(crate) fn lay(s: &Seen, class: &str, known: bool, writes: bool, console: &dyn Fn() -> bool) -> Result<Lay, String> {
    readable(s)?;
    // Marked text in a terminal is old output: the words would only go into its command line.
    let terminal = terminal(s) || says_terminal(&s.name) || says_terminal(class);
    if terminal {
        return Err("Text in a terminal cannot be changed".into());
    }
    if known {
        return Ok(Lay::Known);
    }
    let says = format!("{} {class}", s.name).to_lowercase();
    // The editor of VS Code and Cursor, in a program that has a terminal too.
    let editor = ["scintilla", "editor content", "the editor is not accessible", "native-edit-context", "inputarea"];
    match (console(), writes) {
        // Notepad++'s editor tells Windows nothing about its text, but its class says what it is.
        (false, _) if editor.iter().any(|e| says.contains(e)) => Ok(Lay::Lines),
        (true, false) => Err("That may be a terminal, and text in a terminal cannot be changed".into()),
        (true, true) if editor.iter().any(|e| says.contains(e)) => Ok(Lay::Lines),
        (true, true) => Ok(Lay::OneLine),
        (false, true) => Ok(Lay::Lines),
        (false, false) => Ok(Lay::AsBefore),
    }
}

/// Programs that run what is typed, or that stand behind a terminal which draws itself.
const CONSOLES: &[&str] = &[
    "conhost.exe",
    "openconsole.exe",
    "winpty-agent.exe",
    "cmd.exe",
    "powershell.exe",
    "pwsh.exe",
    "bash.exe",
    "wsl.exe",
    "ssh.exe",
];

/// What starts everybody's programs: a console under one of these is not this program's.
const SHELL: &[&str] = &["explorer.exe", "services.exe", "svchost.exe", "wininit.exe", "winlogon.exe"];

/// May what is typed in these programs run: does one of them, or a program they started, host a console? Only a sure no
/// from each is a no.
fn runs(programs: &[u32], all: &[(u32, u32, String)], born: &dyn Fn(u32) -> Option<u64>) -> bool {
    programs.iter().any(|p| hosts_console(*p, all, born) != Some(false))
}

/// None: Windows does not tell. It is not the walk that ends programs (`pc::tree`): that one leaves out what it is not
/// sure of, here not sure counts as a console.
fn hosts_console(process: u32, all: &[(u32, u32, String)], born: &dyn Fn(u32) -> Option<u64>) -> Option<bool> {
    let start = born(process)?;
    let is = |exe: &str, list: &[&str]| list.contains(&exe.to_lowercase().as_str());
    all.iter().find(|p| p.0 == process)?;
    let mut known = true;
    for (console, ..) in all.iter().filter(|p| is(&p.2, CONSOLES)) {
        // Up from the console: to this program, to what starts everybody's, or to a parent that is not there any more.
        let mut at = *console;
        for _ in 0..all.len() {
            if at == process {
                return Some(true);
            }
            let Some((_, up, exe)) = all.iter().find(|p| p.0 == at) else { break };
            if at != *console && is(exe, SHELL) {
                break;
            }
            let there = all.iter().any(|p| p.0 == *up) && *up != at;
            // A parent younger than its child: Windows used that number again.
            match (there, born(*up), born(at)) {
                (true, Some(parent), Some(child)) if parent <= child => at = *up,
                _ => {
                    // It could be this program's, unless it was there before.
                    known &= born(*console).is_some_and(|b| b < start);
                    break;
                }
            }
        }
    }
    known.then_some(false)
}

/// Is this element itself a box one writes in? Never by what the page or window around it offers.
fn writes(e: &IUIAutomationElement) -> bool {
    let value = unsafe { e.GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId) };
    if let Ok(v) = value {
        return unsafe { v.CurrentIsReadOnly() }.is_ok_and(|fixed| !fixed.as_bool());
    }
    let text = unsafe { e.GetCurrentPatternAs::<IUIAutomationTextPattern>(UIA_TextPatternId) };
    let fixed = text.and_then(|t| unsafe { t.DocumentRange()?.GetAttributeValue(UIA_IsReadOnlyAttributeId) });
    fixed.is_ok_and(|v| bool::try_from(&v) == Ok(false))
}

/// An AI's text as it goes in over `old`.
pub(crate) fn laid(lay: Lay, old: &str, new: &str) -> String {
    match lay {
        Lay::Known | Lay::Lines => new.into(),
        Lay::AsBefore if old.contains('\n') => new.into(),
        _ => new.split_whitespace().collect::<Vec<_>>().join(" "),
    }
}

/// How many characters at the start of `want` are what `now` ends with. A page's own editor keeps the space at the end
/// of its text as one that does not break.
fn ends_with_start(now: &str, want: &str) -> usize {
    let now = now.replace('\u{a0}', " ");
    let ends: Vec<usize> = want.char_indices().map(|(i, _)| i).chain([want.len()]).collect();
    ends.iter().rposition(|&i| now.ends_with(&want[..i])).unwrap_or(0)
}

/// How much of a piece is in its box.
#[derive(Debug, PartialEq)]
pub(crate) enum Arrived {
    All,
    /// It still comes in: look again.
    Growing,
    /// Only the beginning, and no more for two seconds.
    Stuck,
    /// The program does not show it, or not yet: nobody knows.
    Unseen,
}

/// How many characters of `want` are at the end of `now`; all of them too where a page wrote its quotes, spaces or
/// capitals in another way.
fn there(now: &str, want: &str) -> usize {
    let letters = |s: &str| s.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect::<String>();
    let ends_in_mark = |s: &str| s.trim_end().chars().last().is_some_and(|c| !c.is_alphanumeric());
    let w = letters(want);
    match !w.is_empty() && letters(now).ends_with(&w) && (!ends_in_mark(want) || ends_in_mark(now)) {
        true => want.chars().count(),
        false => ends_with_start(now, want),
    }
}

/// So long a page may take to show what was just marked in it: 0.1 s as a rule, 1.2 s seen with every core busy.
const MARKED: Duration = Duration::from_secs(2);

impl<'a> Field<'a> {
    pub(crate) fn at_cursor(ui: &'a Ui, window: u64, see: bool) -> Result<Self, String> {
        let browser = ["Chrome_WidgetWin_1", "MozillaWindowClass"].contains(&window_class(window).as_str());
        let until = Instant::now() + Duration::from_millis(400);
        loop {
            let f = Self::look(ui, window, see)?;
            // A browser begins to describe its page only once it is asked.
            if !browser || f.c.seen.password || f.takes().is_ok() || Instant::now() > until {
                return Ok(f);
            }
            std::thread::sleep(Duration::from_millis(40));
        }
    }

    fn look(ui: &'a Ui, window: u64, see: bool) -> Result<Self, String> {
        let (c, e) = ui.locate(window, &Where::Focus).map_err(|e| match e {
            ReadError::NotInFront => CLICK.to_string(),
            e => crate::act::say(&e),
        })?;
        let word = |r: windows::core::Result<windows::core::BSTR>| r.map(|t| String::from_utf16_lossy(&t)).unwrap_or_default();
        let (framework, aria, class) =
            unsafe { (word(e.CurrentFrameworkId()), word(e.CurrentAriaProperties()), word(e.CurrentClassName())) };
        let text = ui.text_pattern(&e);
        let keys = HWND(crate::act::focus_of(HWND(window as *mut _)) as *mut _);
        Ok(Self { ui, window, e, c, text, see, web: framework == "Chrome" || framework == "Gecko", aria, class, keys })
    }

    /// A box of a web page that is written in: it has a value one may write, or its text is not read-only (an editor
    /// a page builds itself).
    fn web_box(&self) -> bool {
        let fixed = self.selection().and_then(|s| unsafe { s.GetAttributeValue(UIA_IsReadOnlyAttributeId) }.ok());
        self.c.can_write || fixed.is_some_and(|v: VARIANT| bool::try_from(&v) == Ok(false))
    }

    /// Why no text can be written here, in one sentence.
    pub(crate) fn takes(&self) -> Result<(), String> {
        let s = &self.c.seen;
        if s.password {
            return Err("That is a password box, so I never write there".into());
        }
        if s.administrator && s.program.is_empty() {
            return Err("I cannot tell which program that is, so I do not write there".into());
        }
        if s.administrator {
            return Err("That program runs as administrator, so Windows does not let me write there".into());
        }
        let value = unsafe { self.e.GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId) }.ok();
        let fixed = value.is_some_and(|v| unsafe { v.CurrentIsReadOnly() }.is_ok_and(|r| r.as_bool()));
        let desktop = ["Progman", "WorkerW", "Shell_TrayWnd", "XamlExplorerHostIslandWindow"];
        let ok = self.c.enabled
            && match s.kind {
                _ if self.web => self.web_box(),
                Kind::Edit | Kind::Document => !fixed,
                Kind::ComboBox => self.ui.takes_typing(&self.e),
                // An editor that draws itself tells Windows nothing about its text.
                Kind::Other => !fixed && !desktop.contains(&window_class(self.window).as_str()),
                _ => false,
            };
        ok.then_some(()).ok_or(CLICK.into())
    }

    /// The marked text's range, or the cursor as an empty one.
    fn selection(&self) -> Option<IUIAutomationTextRange> {
        unsafe { self.text.as_ref()?.GetSelection().ok()?.GetElement(0).ok() }
    }

    /// `range` from `n` characters before its start up to its start, never out of this box.
    fn before_range(&self, sel: &IUIAutomationTextRange, n: i32) -> Option<IUIAutomationTextRange> {
        unsafe {
            let r = sel.Clone().ok()?;
            r.MoveEndpointByRange(TextPatternRangeEndpoint_End, sel, TextPatternRangeEndpoint_Start).ok()?;
            r.MoveEndpointByUnit(TextPatternRangeEndpoint_Start, TextUnit_Character, -n).ok()?;
            // In a web page the range may belong to the whole page.
            if let Ok(own) = self.text.as_ref()?.RangeFromChild(&self.e)
                && r.CompareEndpoints(TextPatternRangeEndpoint_Start, &own, TextPatternRangeEndpoint_Start).unwrap_or(0) < 0
            {
                r.MoveEndpointByRange(TextPatternRangeEndpoint_Start, &own, TextPatternRangeEndpoint_Start).ok()?;
            }
            Some(r)
        }
    }

    /// The last text before the cursor. None: this program or the person's setting does not give it.
    pub(crate) fn before(&self, n: i32) -> Option<String> {
        self.see.then_some(())?;
        words(&self.before_range(&self.selection()?, n)?, -1)
    }

    /// The marked text, "" when nothing is marked. None as above.
    pub(crate) fn marked(&self) -> Option<String> {
        self.see.then_some(())?;
        words(&self.selection()?, MOST as i32 + 1)
    }

    /// What is marked has more than one format (a bold word, a link): text written over it has one.
    pub(crate) fn formatted(&self) -> bool {
        self.selection().is_some_and(|r| mixed(self.ui, &r))
    }

    /// Is there a picture in what is marked? Text written over it would delete it for good.
    pub(crate) fn picture_marked(&self) -> bool {
        // An emoji may be a small picture too.
        const EMOJI: i32 = 48;
        let Some(inside) = self.selection().and_then(|r| unsafe { r.GetChildren() }.ok()) else { return false };
        (0..unsafe { inside.Length() }.unwrap_or(0)).filter_map(|i| unsafe { inside.GetElement(i) }.ok()).any(|e| unsafe {
            e.CurrentControlType().is_ok_and(|t| t == UIA_ImageControlTypeId)
                && e.CurrentBoundingRectangle().is_ok_and(|r| (r.right - r.left).max(r.bottom - r.top) > EMOJI)
        })
    }

    /// All the text of the box, when it is a box one writes in. An empty box of a web page gives its label as its text:
    /// "fix this text" would write that into it.
    pub(crate) fn all(&self) -> Option<String> {
        self.takes().ok()?;
        let own = unsafe { self.e.GetCurrentPatternAs::<IUIAutomationTextPattern>(UIA_TextPatternId) };
        match own.and_then(|p| unsafe { p.DocumentRange() }) {
            Ok(r) => words(&r, MOST as i32 + 1).filter(|t| {
                let value = || crate::act::text_of(&self.e, self.c.seen.kind).ok().flatten().unwrap_or_default();
                !self.web || t.trim() != self.c.seen.name.trim() || !value().trim().is_empty()
            }),
            Err(_) => crate::act::text_of(&self.e, self.c.seen.kind).ok()?.map(|t| plain(&t)),
        }
    }

    /// Marks all of the box, which held `text`. False: it is not all marked, so nothing may be written over it.
    pub(crate) fn mark_all(&self, text: &str, allowed: &dyn Fn() -> bool) -> Result<bool, Cut> {
        let own = unsafe { self.e.GetCurrentPatternAs::<IUIAutomationTextPattern>(UIA_TextPatternId) };
        let all = own.and_then(|p| unsafe { p.DocumentRange()?.Select() });
        if all.is_ok() && self.is_marked(text, Duration::from_millis(400)) {
            return Ok(true);
        }
        input::keys("ctrl+a", &|| self.here() && allowed())?;
        Ok(self.is_marked(text, MARKED))
    }

    /// Exactly `text` is marked, or will be in a moment: a web page marks later than it answers.
    fn is_marked(&self, text: &str, limit: Duration) -> bool {
        let until = Instant::now() + limit;
        // A document may count its last line end.
        while self.marked().is_none_or(|m| m.trim_end_matches('\n') != text.trim_end_matches('\n')) {
            if Instant::now() > until {
                return false;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        true
    }

    /// Marks the text right before the cursor that `is_it` knows, `chars` long: a program may count a line end as one or
    /// two characters. False: it is not there any more. None: nobody could see it, or see it marked.
    fn mark_before(&self, chars: usize, is_it: &dyn Fn(&str) -> bool) -> Option<bool> {
        let sel = self.selection()?;
        let there = |n| self.before_range(&sel, n).and_then(|r| words(&r, -1).map(|t| (r, t)));
        let Some((r, t)) = reach(chars, &|n| Some(there(n)?.1.chars().count())).and_then(there) else {
            // Readable, but no piece of that length: another text.
            return there(chars as i32).map(|_| false);
        };
        if !is_it(&t) {
            return Some(false);
        }
        (unsafe { r.Select() }.is_ok() && self.is_marked(&t, MARKED)).then_some(true)
    }

    /// Keys sent now go to this box: its window is in front (or a list of its own, as a web page's earlier entries)
    /// and it still has the focus.
    pub(crate) fn here(&self) -> bool {
        crate::act::keys_reach(self.window) && self.ui.has_focus(&self.e)
    }

    fn handle(&self) -> HWND {
        HWND(unsafe { self.e.CurrentNativeWindowHandle() }.unwrap_or_default().0)
    }

    fn breaks(&self) -> Break {
        if self.web {
            let one_line = self.c.seen.kind == Kind::Edit && !self.aria.contains("multiline=true");
            return if one_line { Break::Space } else { Break::ShiftEnter };
        }
        let class = window_class(self.handle().0 as u64).to_lowercase();
        let many = unsafe { GetWindowLongW(self.handle(), GWL_STYLE) } & ES_MULTILINE != 0;
        match class.as_str() {
            "edit" if !many => Break::Space,
            "_wwg" | "scintilla" => Break::Enter,
            c if c.contains("edit") => Break::Enter,
            // A plain Enter would send in a chat.
            _ => Break::ShiftEnter,
        }
    }

    /// `more`: how many characters are to go in.
    fn way(&self, more: usize) -> Way {
        if self.web {
            let chrome = window_class(self.window).starts_with("Chrome_WidgetWin");
            return if chrome && self.see && self.text.is_some() { Way::Letters } else { Way::Keys };
        }
        let Some(h) = own_edit(&self.e) else { return Way::Keys };
        // The message goes past the box's own limit, keys do not. A program that does not answer gets keys.
        match room(h) {
            Some(room) if more <= room => Way::Whole(h),
            _ => Way::Keys,
        }
    }

    /// Text may be marked here to be replaced. In a terminal it is only marked: keys go to its prompt.
    fn marks(&self) -> bool {
        self.see && self.text.is_some() && !self.terminal()
    }

    /// Writes `text` (from `ready`) at the cursor, over what is marked; `sent` counts the characters of it that went in,
    /// also when it is cut off. The last `back` characters before the cursor go first.
    pub(crate) fn write(&self, text: &str, back: usize, sent: &AtomicUsize, allowed: &dyn Fn() -> bool) -> Result<(), Cut> {
        // Asked in this order: finding the focus may take a slow program long, and a Stop meanwhile counts.
        let here = || self.here() && allowed();
        if !here() {
            return Err(Cut::Stopped);
        }
        if back > 0 && !(self.marks() && self.mark_before(back, &|_| true) == Some(true)) {
            for _ in 0..back {
                input::keys("backspace", &here)?;
            }
        }
        let way = self.way(text.len());
        if let Way::Whole(h) = way {
            put(h, text, &here, allowed)?;
            sent.store(text.chars().count(), SeqCst);
            return Ok(());
        }
        let breaks = self.breaks();
        for p in pieces(text, if way == Way::Keys { 8 } else { BATCH }) {
            match (p, breaks) {
                ("\n", Break::Enter) => input::keys("enter", &here)?,
                ("\n", _) => {
                    input::keys("shift+enter", &here)?;
                    // Letters sent to the window would overtake the key.
                    if way == Way::Letters {
                        self.arrived("\n", Duration::from_millis(500));
                    }
                }
                (p, _) if way == Way::Letters => post(self.keys, self.window, p, &here)?,
                (p, _) => _ = input::type_text(p, &here)?,
            }
            sent.fetch_add(p.chars().count(), SeqCst);
        }
        Ok(())
    }

    /// Text of several lines or a long one goes in as a paste, so a list stays a list; the clipboard is as it was once
    /// what this gives is dropped. False: it cannot be used, and nothing changed.
    pub(crate) fn paste(&self, text: &str, allowed: &dyn Fn() -> bool) -> Result<Option<Restore>, Cut> {
        input::paste(text, &|| self.here() && allowed())
    }

    /// Waits until `text` is seen before the cursor. None: this program does not show it.
    pub(crate) fn arrived(&self, want: &str, limit: Duration) -> Option<bool> {
        let n = want.chars().count().min(200);
        let tail: String = want.chars().skip(want.chars().count() - n).collect();
        let until = Instant::now() + limit;
        loop {
            // Twice as far: a line end may count as two.
            if self.before(n as i32 * 2)?.ends_with(&tail) {
                return Some(true);
            }
            if Instant::now() > until {
                return Some(false);
            }
            std::thread::sleep(Duration::from_millis(15));
        }
    }

    /// How many characters of `want`, sent just before the focus left, are really in this box. Some may still be on
    /// their way to a page that is slow now, so it looks until none came for a while: else they are written twice.
    pub(crate) fn kept(&self, want: &str) -> Option<usize> {
        self.comes(want, Duration::from_millis(800), Duration::from_secs(4))
    }

    /// Waits while a page still takes in `want`, sent just before; `allowed` is false after a Stop. The first look is at
    /// once, so a fast page costs nothing.
    // shortcut: the same words twice in a row ("very", "very") count as there at once; compare with the text from before the
    // piece if that is ever seen to matter.
    pub(crate) fn all_in(&self, want: &str, allowed: &dyn Fn() -> bool) -> Arrived {
        let all = want.chars().count();
        let (mut had, mut since, start) = (usize::MAX, Instant::now(), Instant::now());
        loop {
            let Some(now) = self.before(all as i32 * 2) else {
                // A box of Windows' own answered when it took the text.
                return if matches!(self.way(0), Way::Whole(_)) { Arrived::All } else { Arrived::Unseen };
            };
            let n = there(&now, want);
            if n == all {
                return Arrived::All;
            }
            if n != had {
                (had, since) = (n, Instant::now());
            }
            // A few letters may fit by chance: this page shows its text in another way.
            let seen = n > 3;
            // A browser shows nothing new while its page is busy with our letters, so a long piece may be silent longer.
            let still = Duration::from_millis(if seen { 2000 } else { (all as u64 * 8).clamp(500, 5000) });
            if since.elapsed() >= still || !allowed() || !self.here() {
                return if seen { Arrived::Stuck } else { Arrived::Unseen };
            }
            if start.elapsed() > Duration::from_secs(6) {
                return Arrived::Growing;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    /// Waits while `want` still comes in before the cursor, and says how much of it is there.
    pub(crate) fn comes(&self, want: &str, still: Duration, limit: Duration) -> Option<usize> {
        let all = want.chars().count();
        let count = || Some(ends_with_start(&self.before(all as i32 * 2)?, want));
        settled(count, all, still, limit)
    }

    /// The piece that was written last goes out, `old` comes back in its place. `untouched`: the person pressed nothing
    /// since, so where the text cannot be marked as many characters are taken back. False: it is not there any more.
    pub(crate) fn take_back(
        &self,
        (chars, is_it): (usize, &dyn Fn(&str) -> bool),
        old: Option<&str>,
        untouched: bool,
        allowed: &dyn Fn() -> bool,
    ) -> Result<bool, Cut> {
        let here = || self.here() && allowed();
        if !here() {
            return Err(Cut::Stopped);
        }
        let marks = self.marks();
        // Marked already: an earlier try gave up before the page showed the mark.
        let there = match marks {
            true if self.marked().is_some_and(|m| !m.is_empty() && is_it(&m)) => Some(true),
            true => self.mark_before(chars, is_it),
            false => Some(untouched),
        };
        if !there.ok_or(Cut::Failed("I could not check that text, so I took nothing back".into()))? {
            return Ok(false);
        }
        for _ in 0..if marks { 0 } else { chars } {
            input::keys("backspace", &here)?;
        }
        match (old, self.way(0)) {
            (Some(old), _) => self.write(&self.ready(old), 0, &AtomicUsize::new(0), allowed)?,
            (None, Way::Whole(h)) if marks => put(h, "", &here, allowed)?,
            (None, _) if marks => input::keys("delete", &here)?,
            _ => {}
        }
        // A web page does it a moment later: until then its old text is still there, and marked (r39p).
        let until = Instant::now() + Duration::from_millis(400);
        while marks && self.marked().is_some_and(|m| !m.is_empty()) && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(10));
        }
        Ok(true)
    }

    pub(crate) fn terminal(&self) -> bool {
        terminal(&self.c.seen) || says_terminal(&self.c.seen.name) || says_terminal(&self.class)
    }

    /// Windows' own edit classes (the new Notepad's too), or a text field or editor of a page in a real browser.
    fn known(&self) -> bool {
        let class = window_class(self.handle().0 as u64).to_lowercase();
        let browser = || {
            let program = self.c.seen.program.to_lowercase();
            crate::pc::browser_exes().iter().any(|b| program.rsplit(['\\', '/']).next() == Some(b))
        };
        class == "edit" || class.starts_with("richedit") || self.web && browser() && self.web_box()
    }

    pub(crate) fn lay(&self) -> Result<Lay, String> {
        let own = unsafe { self.e.CurrentProcessId() }.unwrap_or(0) as u32;
        let programs = [own, crate::reader::window_process(self.window)];
        let console = || runs(&programs, &crate::pc::processes(), &crate::pc::created);
        lay(&self.c.seen, &self.class, self.known(), writes(&self.e), &console)
    }

    /// Text goes in here in one go, without keys.
    pub(crate) fn whole(&self, text: &str) -> bool {
        matches!(self.way(text.len()), Way::Whole(_))
    }

    /// Any text as it may be written here: no control characters, and in a box of one line no line end.
    pub(crate) fn ready(&self, text: &str) -> String {
        let text = clean(&plain(text));
        if self.breaks() == Break::Space { text.replace('\n', " ") } else { text }
    }
}

/// How many steps back from the cursor cover exactly `chars` characters. `count`: how many so many steps cover.
fn reach(chars: usize, count: &dyn Fn(i32) -> Option<usize>) -> Option<i32> {
    let mut n = chars as i32;
    // So many steps cover too few, so many too many. A line end may take two steps.
    let (mut few, mut many) = (0, 2 * n + 1);
    while few + 1 < many {
        match count(n)?.cmp(&chars) {
            std::cmp::Ordering::Equal => return Some(n),
            std::cmp::Ordering::Less => few = n,
            std::cmp::Ordering::Greater => many = n,
        }
        n = (few + many) / 2;
    }
    None
}

/// The last answer of `count`, once it is `all`, has not changed for `still`, or `limit` is over.
fn settled(count: impl Fn() -> Option<usize>, all: usize, still: Duration, limit: Duration) -> Option<usize> {
    let (mut n, mut since, start) = (count()?, Instant::now(), Instant::now());
    while n < all && since.elapsed() < still && start.elapsed() < limit {
        std::thread::sleep(Duration::from_millis(20));
        let now = count()?;
        if now != n {
            (n, since) = (now, Instant::now());
        }
    }
    Some(n)
}

/// Does the program behind `window`, and the part of it that has its keys, answer now? One that hangs costs 200 ms.
pub(crate) fn answers(window: u64) -> bool {
    let w = HWND(window as *mut _);
    let keys = HWND(crate::act::focus_of(w) as *mut _);
    [w, keys].iter().all(|h| h.is_invalid() || ask(*h, WM_NULL).is_some())
}

/// What a box says to one message. None: it does not answer, and nobody waits for it.
fn ask(h: HWND, message: u32) -> Option<usize> {
    let mut answer = 0;
    let none = (WPARAM(0), LPARAM(0));
    let ok = unsafe { SendMessageTimeoutW(h, message, none.0, none.1, SMTO_ABORTIFHUNG, 200, Some(&mut answer)) };
    (ok.0 != 0).then_some(answer)
}

/// The text goes over what is marked in the box, in one message to the box itself, whatever is in front by then. The
/// program can undo it. One that hangs costs 200 ms and gets nothing later either: Windows takes the message back.
/// One that answered just before and then needs longer has begun, so it is asked for the text until `allowed` ends or
/// 5 s are over: written again, the piece would be there twice (r39k).
fn put(h: HWND, text: &str, here: &dyn Fn() -> bool, allowed: &dyn Fn() -> bool) -> Result<(), Cut> {
    const REPLACE: u32 = 0xC2; // EM_REPLACESEL
    const SELECTION: u32 = 0xB0; // EM_GETSEL
    let slow = || Cut::Failed("That program does not answer just now".into());
    let wide: Vec<u16> = text.replace('\n', "\r\n").encode_utf16().chain([0]).collect();
    let mut answer = 0;
    let at = LPARAM(wide.as_ptr() as isize);
    let had = ask(h, WM_GETTEXTLENGTH).ok_or_else(slow)?;
    // Past 65,535 characters Windows does not say it in one number.
    let marked = ask(h, SELECTION).filter(|s| s >> 32 == 0).map_or(0, |s| (s >> 16).saturating_sub(s & 0xFFFF));
    if !here() {
        return Err(Cut::Stopped);
    }
    let ok = unsafe { SendMessageTimeoutW(h, REPLACE, WPARAM(1), at, SMTO_ABORTIFHUNG, 200, Some(&mut answer)) };
    if ok.0 != 0 {
        return Ok(());
    }
    let (new, until) = (text.encode_utf16().count(), Instant::now() + Duration::from_secs(5));
    loop {
        if !allowed() {
            return Err(Cut::Stopped);
        }
        match ask(h, WM_GETTEXTLENGTH) {
            Some(now) if now + marked >= had + new && (now != had || marked == new) => return Ok(()),
            None if Instant::now() < until => {}
            _ => return Err(slow()),
        }
    }
}

/// `h` as a text box of Windows' own, plain or with formatted text.
pub(crate) fn own_edit(e: &IUIAutomationElement) -> Option<HWND> {
    let h = HWND(unsafe { e.CurrentNativeWindowHandle() }.ok()?.0);
    (!h.is_invalid() && window_class(h.0 as u64).to_lowercase().contains("edit")).then_some(h)
}

/// How many characters still go into a text box of Windows' own: past its limit it cuts without a word.
pub(crate) fn room(h: HWND) -> Option<usize> {
    const LIMIT: u32 = 0xD5; // EM_GETLIMITTEXT
    let has = ask(h, WM_GETTEXTLENGTH)?;
    Some(ask(h, LIMIT)?.saturating_sub(has))
}

/// `text` after all that is in the box, which stays as it is, with its formatting and pictures.
pub(crate) fn put_at_end(h: HWND, text: &str, allowed: &dyn Fn() -> bool) -> Result<(), Cut> {
    const SELECT: u32 = 0xB1; // EM_SETSEL
    let slow = || Cut::Failed("That program does not answer just now".into());
    let end = ask(h, WM_GETTEXTLENGTH).ok_or_else(slow)?;
    let ok = unsafe { SendMessageTimeoutW(h, SELECT, WPARAM(end), LPARAM(end as isize), SMTO_ABORTIFHUNG, 200, None) };
    if ok.0 == 0 && ask(h, WM_NULL).is_none() {
        return Err(slow());
    }
    put(h, text, allowed, allowed)
}

/// The most characters sent to a web page's window between two looks that its box still has the cursor.
const BATCH: usize = 32;

/// Characters to `to`, the part of `window` that has its keys, and to no other window.
fn post(to: HWND, window: u64, text: &str, here: &dyn Fn() -> bool) -> Result<(), Cut> {
    if !here() || unsafe { GetAncestor(to, GA_ROOT) }.0 as u64 != window {
        return Err(Cut::Stopped);
    }
    for u in text.encode_utf16() {
        unsafe { PostMessageW(Some(to), WM_CHAR, WPARAM(u as usize), LPARAM(1)) }?;
    }
    Ok(())
}

/// `text` in parts of at most `most` units that each go at once, cut after a space where it can be.
fn pieces(text: &str, most: usize) -> Vec<&str> {
    let mut out = vec![];
    for line in text.split_inclusive('\n') {
        let (mut rest, end) = line.strip_suffix('\n').map_or((line, false), |l| (l, true));
        while !rest.is_empty() {
            let mut units = 0;
            let fits = rest.char_indices().find(|(_, c)| {
                units += c.len_utf16();
                units > most
            });
            let at = fits.map_or(rest.len(), |(i, _)| rest[..i].rfind(' ').map_or(i, |s| s + 1));
            out.push(&rest[..at]);
            rest = &rest[at..];
        }
        if end {
            out.push("\n");
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The marked text goes to an AI and comes back only where that is safe: no secrets, no terminal.
    #[test]
    fn an_ai_never_reads_a_secret_nor_writes_in_a_terminal() {
        let s = |name: &str, program: &str| Seen {
            program: program.into(),
            process: 1,
            window: 1,
            window_title: String::new(),
            window_class: String::new(),
            kind: Kind::Edit,
            name: name.into(),
            automation_id: String::new(),
            runtime_id: vec![],
            password: false,
            administrator: false,
            in_start_menu: false,
        };
        // (the box, its class, known, one writes in it, a console behind it)
        let at = |name: &str, program: &str, class: &str, known, writes, console: bool| {
            lay(&s(name, program), class, known, writes, &|| console)
        };
        assert!(readable(&s("Message", "a.exe")).is_ok());
        for name in ["Card number", "PIN", "CVV", "Passcode"] {
            assert!(readable(&s(name, "a.exe")).is_err() && at(name, "a.exe", "Edit", true, true, false).is_err(), "{name}");
        }
        // A terminal by its program, by what its box says, also in a page of a real browser, or by the console behind it.
        for (name, program, class, known, writes) in [
            ("PowerShell", r"C:\x\WindowsTerminal.exe", "", false, true),
            ("", "Code.exe", "xterm-helper-textarea", false, true),
            ("Terminal input", "Code.exe", "", false, true),
            ("", "chrome.exe", "xterm-helper-textarea", true, true),
            ("", "Own.exe", "TermControl", false, true),
            ("", "Own.exe", "Canvas", false, false),
        ] {
            assert!(at(name, program, class, known, writes, true).is_err(), "{name} {program} {class}");
        }
        // A plain Edit in a program with a console child is a plain Edit.
        assert_eq!(at("Body", "Build.exe", "Edit", true, true, true), Ok(Lay::Known));
        // The editor pane of VS Code and Cursor keeps its lines; any other box of theirs has none.
        for (name, class) in [
            ("The editor is not accessible at this time.", "inputarea monaco-mouse-cursor-text"),
            ("Editor content", ""),
            ("main.rs", "native-edit-context"),
        ] {
            assert_eq!(at(name, "Code.exe", class, false, true, true), Ok(Lay::Lines), "{name}");
        }
        assert_eq!(at("Search", "Code.exe", "input", false, true, true), Ok(Lay::OneLine));
        // The person's own editor, which only draws itself, with no console behind it.
        assert_eq!(at("", "Own.exe", "Canvas", false, false, false), Ok(Lay::AsBefore));
        assert_eq!(at("", "Own.exe", "Canvas", false, true, false), Ok(Lay::Lines));
        // Notepad++: no class of Windows' own, so a console behind it counts.
        assert_eq!(at("", "notepad++.exe", "Scintilla", false, false, false), Ok(Lay::Lines));
        assert!(at("", "notepad++.exe", "Scintilla", false, false, true).is_err());
    }

    /// Yes, no, or not known; and not known counts as a console.
    #[test]
    fn a_console_behind_a_window_is_found_or_not_known() {
        let list =
            |l: &[(u32, u32, &str)]| -> Vec<(u32, u32, String)> { l.iter().map(|&(p, up, e)| (p, up, e.into())).collect() };
        // Started in the order of their numbers. The parent of explorer is always gone.
        let all = list(&[
            (4, 3, "explorer.exe"),
            (10, 4, "Editor.exe"),
            (20, 4, "Code.exe"),
            (21, 20, "Code.exe"),
            (22, 20, "Code.exe"),
            (23, 22, "OpenConsole.exe"),
            (30, 4, "cmd.exe"),
        ]);
        let born = |p: u32| Some(u64::from(p));
        let ask = |p, all: &[_]| hosts_console(p, all, &born);
        assert_eq!(ask(10, &all), Some(false), "the person's own cmd is not this program's");
        assert_eq!((ask(20, &all), ask(22, &all)), (Some(true), Some(true)));
        // The box is in 21, the console is its sibling under the window's program: both are asked.
        assert_eq!(ask(21, &all), Some(false));
        assert!(runs(&[21, 20], &all, &born) && !runs(&[10, 10], &all, &born));
        // Not in the list, no list, or a start that cannot be read.
        assert_eq!((ask(9, &all), ask(10, &[])), (None, None));
        assert_eq!(hosts_console(10, &all, &|p| if p == 10 { None } else { born(p) }), None);
        assert!(runs(&[10, 9], &all, &born));
        // A console whose starter is gone, or whose starter's number is used again (99 is younger): this program's, maybe,
        // when it came after it; never when it was there before.
        for up in [50, 99] {
            let orphan = [all.clone(), list(&[(40, up, "conhost.exe"), (99, 4, "new.exe"), (45, 4, "Late.exe")])].concat();
            assert_eq!(ask(10, &orphan), None, "{up}");
            assert_eq!(ask(45, &orphan), Some(false), "{up}");
        }
        // A program that is its own parent never makes the walk go round.
        assert_eq!(ask(7, &list(&[(7, 7, "a.exe"), (6, 6, "cmd.exe")])), Some(false));
    }

    #[test]
    fn an_ais_line_ends_go_where_they_could_run() {
        let (list, one) = ("- a\r\n- b\n", "- a - b");
        for (lay, old, want) in [
            (Lay::Known, "a b", list),
            (Lay::Lines, "a b", list),
            (Lay::AsBefore, "a\nb", list),
            (Lay::AsBefore, "a b", one),
            (Lay::OneLine, "a\nb", one),
        ] {
            assert_eq!(laid(lay, old, list), want, "{lay:?} {old:?}");
        }
    }

    #[test]
    fn a_space_that_does_not_break_is_still_the_space_that_was_sent() {
        assert_eq!(ends_with_start("so one two\u{a0}", "one two three"), 8);
        assert_eq!(ends_with_start("so one two", "one two three"), 7);
        assert_eq!(ends_with_start("nothing of it", "one two"), 0);
    }

    /// Only the box itself counts: a plain part inside a text box finds its text, and is no box one writes in.
    #[test]
    fn only_a_box_itself_is_one_to_write_in() {
        let ui = Ui::new().unwrap();
        let at = |h: u64| unsafe { ui.automation.ElementFromHandle(HWND(h as *mut _)) }.unwrap();
        let (free, _) = boxes(NOW, 0);
        let (fixed, _) = boxes(NOW, ES_READONLY as u32);
        assert!(writes(&at(free)) && !writes(&at(fixed)));
        let inside = at(unsafe { GetWindow(HWND(free as *mut _), GW_CHILD) }.unwrap().0 as u64);
        assert!(ui.text_pattern(&inside).is_some(), "it has the text of the box around it");
        assert!(!writes(&inside));
    }

    /// A hidden edit box of our own on a thread of its own, which looks for messages or never does. (box, its window)
    fn edit(answers: bool) -> (u64, u64) {
        boxes(if answers { NOW } else { Duration::from_secs(20) }, 0)
    }
    const NOW: Duration = Duration::ZERO;
    /// The same with a label inside the box, and a style of its own. It answers after `hangs`.
    fn boxes(hangs: Duration, extra: u32) -> (u64, u64) {
        let (tell, told) = std::sync::mpsc::channel();
        std::thread::spawn(move || unsafe {
            let make = |class, style, up| {
                CreateWindowExW(Default::default(), class, None, style, 0, 0, 90, 20, up, None, None, None).unwrap()
            };
            let root = make(windows::core::w!("STATIC"), WS_POPUP, None);
            let edit = make(windows::core::w!("EDIT"), WS_CHILD | WINDOW_STYLE(extra), Some(root));
            make(windows::core::w!("STATIC"), WS_CHILD, Some(edit));
            tell.send((edit.0 as u64, root.0 as u64)).unwrap();
            std::thread::sleep(hangs);
            let mut m = MSG::default();
            while GetMessageW(&mut m, None, 0, 0).as_bool() {
                DispatchMessageW(&m);
            }
        });
        told.recv().unwrap()
    }
    fn text_in(h: u64) -> String {
        std::thread::sleep(Duration::from_millis(100));
        let mut b = [0u16; 200];
        let (n, at) = (WPARAM(b.len()), LPARAM(b.as_mut_ptr() as isize));
        let n = unsafe { SendMessageW(HWND(h as *mut _), WM_GETTEXT, Some(n), Some(at)) }.0;
        String::from_utf16_lossy(&b[..n as usize])
    }

    /// A page that shows letters late is waited for; one that dropped the rest is not waited for long.
    #[test]
    fn letters_still_on_their_way_are_counted() {
        let t = Instant::now();
        let slow = || Some((t.elapsed().as_millis() as usize / 40).min(10));
        let (still, limit) = (Duration::from_millis(200), Duration::from_secs(3));
        assert_eq!(settled(slow, 10, still, limit), Some(10));
        assert_eq!(settled(|| Some(slow()?.min(4)), 10, still, limit), Some(4));
        assert_eq!(settled(|| None, 10, still, limit), None);
        assert!(t.elapsed() < Duration::from_secs(2));
    }

    /// Stop, or a window that came in front: nothing more is written, also where all goes in at once.
    #[test]
    fn nothing_is_put_into_a_box_after_stop() {
        let (edit, _) = edit(true);
        let h = HWND(edit as *mut _);
        assert!(matches!(put(h, "secret plan", &|| false, &|| true), Err(Cut::Stopped)));
        assert_eq!(text_in(edit), "");
        assert!(put(h, "a\nb", &|| true, &|| true).is_ok());
        assert_eq!(text_in(edit), "a\r\nb");
    }

    /// A program that hangs: nobody waits for it, and Stop is never held up.
    #[test]
    fn a_box_that_hangs_is_not_waited_for() {
        let (hung, _) = edit(false);
        let (tell, told) = std::sync::mpsc::channel();
        std::thread::spawn(move || tell.send(ask(HWND(hung as *mut _), WM_GETTEXTLENGTH)));
        assert_eq!(told.recv_timeout(Duration::from_secs(2)), Ok(None));
        assert_eq!(ask(HWND(edit(true).0 as *mut _), WM_GETTEXTLENGTH), Some(0));
        let ((_, hung), (_, fine)) = (edit(false), edit(true));
        let t = Instant::now();
        assert!(!answers(hung) && t.elapsed() < Duration::from_millis(400), "{:?}", t.elapsed());
        assert!(answers(fine));
    }

    /// It hangs in the middle: 200 ms, and nothing comes in later, so the piece may be written again and is there once.
    #[test]
    fn a_write_into_a_box_that_hangs_ends_soon_and_is_there_once() {
        let (edit, _) = boxes(Duration::from_millis(900), 0);
        let t = Instant::now();
        assert!(matches!(put(HWND(edit as *mut _), "hello", &|| true, &|| true), Err(Cut::Failed(_))));
        assert!(t.elapsed() < Duration::from_millis(400), "{:?}", t.elapsed());
        std::thread::sleep(Duration::from_millis(1000));
        assert_eq!(text_in(edit), "");
        assert!(put(HWND(edit as *mut _), "hello", &|| true, &|| true).is_ok());
        assert_eq!(text_in(edit), "hello");
    }

    /// r39k: a step may be a whole letter of several characters (Bangla, Hindi, a family emoji) or a line end of two.
    #[test]
    fn a_text_of_letters_with_several_parts_is_found_again() {
        for text in [
            "\u{986}\u{9ae}\u{9bf} \u{9a7}\u{9c0}\u{9b0}\u{9c7} \u{9af}\u{9be}\u{9ac}",
            "aa bb",
            "\u{9ac}\u{9bf}\u{9b0}\u{9cd}\u{9bf}",
            "\u{9a7}\u{9c0}a bc\u{9c0}\u{9b0}\u{9c7}\u{9b0}\u{9c7}x",
        ] {
            let whole = format!("one two three \u{9a7}\u{9c0}\u{9b0}\u{9c7} {text}");
            // Steps from the end, each with the signs that belong to it.
            let mut ends = vec![0];
            let mut n = 0;
            for c in whole.chars().rev() {
                n += 1;
                if !matches!(c, '\u{9be}'..='\u{9cd}') {
                    ends.push(n);
                }
            }
            let chars = text.chars().count();
            let count = |n: i32| Some(ends[(n.max(0) as usize).min(ends.len() - 1)]);
            assert_eq!(reach(chars, &count).and_then(count), Some(chars), "{text}");
        }
        assert_eq!(reach(5, &|n| Some((n as usize).min(3))), None, "it is not there any more");
    }

    /// r39k: a box that begins at once and needs half a second for it has the text: it is not "not written".
    #[test]
    fn a_slow_box_is_not_written_twice() {
        unsafe extern "system" fn slow(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> windows::Win32::Foundation::LRESULT {
            if m == 0xC2 {
                std::thread::sleep(Duration::from_millis(500));
            }
            let own: WNDPROC = unsafe { std::mem::transmute(GetWindowLongPtrW(h, GWLP_USERDATA)) };
            unsafe { CallWindowProcW(own, h, m, w, l) }
        }
        let (edit, _) = edit(true);
        let h = HWND(edit as *mut _);
        unsafe {
            let own = GetWindowLongPtrW(h, GWLP_WNDPROC);
            SetWindowLongPtrW(h, GWLP_USERDATA, own);
            SetWindowLongPtrW(h, GWLP_WNDPROC, slow as *const () as isize);
        }
        assert_eq!(put(h, "hello", &|| true, &|| true), Ok(()));
        assert_eq!(text_in(edit), "hello");
    }

    /// Characters go only to a part of the window the box was found in, a few at a time.
    #[test]
    fn letters_go_only_to_the_window_of_the_box() {
        let ((a, root), (_, other)) = (edit(true), edit(true));
        let to = HWND(a as *mut _);
        assert!(matches!(post(to, other, "hello", &|| true), Err(Cut::Stopped)));
        assert!(matches!(post(HWND::default(), root, "hello", &|| true), Err(Cut::Stopped)));
        assert!(matches!(post(to, root, "hello", &|| false), Err(Cut::Stopped)));
        assert_eq!(text_in(a), "");
        assert!(post(to, root, "hello", &|| true).is_ok());
        assert_eq!(text_in(a), "hello");
        assert!(pieces(&"word ".repeat(50), BATCH).iter().all(|p| p.len() <= 32));
    }

    #[test]
    fn a_piece_is_there_when_its_end_is() {
        let want = " He said \"yes\" twice.";
        assert_eq!(there("Hi. He said \u{201c}yes\u{201d}\u{a0}twice.", want), want.chars().count());
        assert_eq!(there("Hi. He said", want), 8);
        assert!(there("Hi. He said \"yes\" twice", want) < want.chars().count());
        assert_eq!(there("Something else", want), 0);
    }
}
