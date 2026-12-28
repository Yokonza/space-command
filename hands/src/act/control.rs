//! Acting on one control, through UI Automation first and real input when needed, and checking the result is there.

use super::*;
use windows::Win32::Foundation::RECT;

#[allow(clippy::too_many_arguments)]
pub(super) fn act_and_prove(
    ui: &Ui,
    window: u64,
    place: &Where,
    step: &Step,
    (agreed, context_then, page_then, opened): (&Seen, Option<Context>, Option<PageId>, Option<Opened>),
    once: &Once,
    allowed: &dyn Fn() -> bool,
    (wait, glide): (Duration, Duration),
) -> Result<Sent, ReadError> {
    let (control, element) = ui.look_again_at(window, place)?;
    if let Some(no) = changed_since_yes(ui, window, step, agreed, (&control, &element), (context_then, page_then, opened))? {
        return Ok(no);
    }
    // Checked recipes: look, act, look again (review 6, #17).
    match &step.action {
        Action::Append(_) if !matches!(agreed.kind, Kind::Edit | Kind::Document) => {
            return Ok(Sent::Not(StepResult::DidNotHappen("text can be added only to a text field".into())));
        }
        Action::Append(text) => return append(ui, &element, window, text, once, allowed, wait),
        Action::Rename { from, to } => return rename(ui, window, from, to, once, allowed),
        _ => {}
    }
    let (ready, chosen) = match prepare(ui, &element, step, control.seen.kind, window, glide) {
        Ok(r) => r,
        Err(no) => return Ok(no),
    };
    // Decided before anything is sent: mouse, keys, or a browser that comes forward by itself need the front.
    let framework = unsafe { element.CurrentFrameworkId() }.map(|f| String::from_utf16_lossy(&f)).unwrap_or_default();
    let (web, chrome) = (framework == "Chrome" || framework == "Gecko", framework == "Chrome");
    let typed_first = matches!(step.action, Action::SetText(_)) && web && !agreed.password && !chosen;
    if (takes_focus(&ready) || chrome || typed_first) && !may_take_front() {
        return Ok(Sent::Not(StepResult::DidNotHappen(NEEDS.into())));
    }
    let at_once = step.expect == Expect::Nothing
        || matches!(step.action, Action::Scroll { .. } | Action::Wheel { .. } | Action::Hover { .. } | Action::Window(_));
    // Listen first, so a fast app cannot finish before we look.
    let watch = (!at_once).then(|| Watch::start(agreed.process));
    if let Err(result) = once.start(allowed()) {
        return Ok(Sent::Not(result));
    }
    if let (Where::Control(_), Action::Keys(_)) = (place, &step.action)
        && let Err(Cut::Failed(why)) = focus(ui, &element, window)
    {
        return Ok(Sent::Not(StepResult::DidNotHappen(why)));
    }
    // A web page learns of a direct write to an input, but not to an editor made of a `div` (contenteditable),
    // and the two look the same from outside. So on a web page in front, type like a person (`typed_first`).
    // Measured: Edge brings its window to the front on any UI Automation call, even a toggle (work beside the person).
    if chrome {
        by_hand("Edge comes to the front by itself on any action");
    }
    // A web date field is three parts and ignores one whole text: type each part (scoreboard).
    // Looking for the parts waits 0.3 s in every rich box, so only for a text that can be a date.
    if let (Action::SetText(text), true) = (&step.action, typed_first)
        && may_be_date(text)
        && let Some(parts) = ui.date_parts(&element)
        && let Some(values) = date_values(text, &parts.iter().map(|p| p.0).collect::<Vec<_>>())
    {
        return Ok(type_date(ui, window, &parts, &values, allowed, wait));
    }
    // r35t: what the field held before typing, to tell keys that went nowhere from a slow page.
    let before = typed_first.then(|| text_of(&element, control.seen.kind).ok().flatten());
    let message = Message::of(ui, window, step, &control, &element);
    let sent = send_it(ui, &element, window, step, typed_first, ready, at_once, allowed);
    let _ = SENT.lock().map(|mut s| *s = Some(Instant::now()));
    let (after, wrote) = match sent {
        Ok(sent) => sent,
        Err(done) => return Ok(done),
    };
    if let Action::Type(text) = &step.action
        && web
        && wrote
        && !agreed.password
        && !typed_in(ui, window, agreed.process, text, allowed)
    {
        return Ok(Sent::Yes(None));
    }
    if let Action::Window(w) = step.action {
        return Ok(window_proven(w, window, wait));
    }
    // A click on a canvas is proven by the pixels around it changing (review 9).
    if step.expect == Expect::Nothing
        && let Some((area, before)) = &after.before
    {
        return Ok(pixels_changed(*area, before));
    }
    // A chosen option or radio button says so itself.
    if let (Action::Select, Ok(p)) =
        (&step.action, unsafe { element.GetCurrentPatternAs::<IUIAutomationSelectionItemPattern>(UIA_SelectionItemPatternId) })
        && selected(&p, wait, allowed)
    {
        return Ok(Sent::Yes(Some(Proof::ResultChecked)));
    }
    if let Some(m) = message.filter(|m| wrote && m.fits(&step.expect))
        && let Some(sent) = m.went(ui, window, &element, allowed)
    {
        return Ok(sent);
    }
    if at_once {
        // A failed call whose result was not seen is unknown, never "sent".
        return Ok(Sent::Yes(wrote.then_some(Proof::Sent)));
    }
    let Some(watch) = watch else { return Ok(Sent::Yes(None)) };
    let mut after = after;
    // Some fields ignore a direct write: a date part, a drop-down, some web editors. Then type it.
    if let Action::SetText(text) = &step.action
        && wrote
        && !typed_first
        && !agreed.password
        && let Err(done) = type_if_ignored(ui, window, &element, agreed, step, text, &mut after, &watch, allowed)
    {
        return Ok(done);
    }
    let seen = result_seen(ui, window, &element, agreed, (&step.expect, typed_first), &watch, allowed, wait);
    // r41: a press or a key that went through was made, whatever it was thought to show: sent, never "unknown".
    // A file or a text that was promised and is not there still stops the task.
    if wrote && only_seen(&step.action) && gives(&step.expect) < Proof::ResultChecked && matches!(seen, Sent::Yes(None)) {
        return Ok(Sent::Yes(Some(Proof::Sent)));
    }
    Ok(went_nowhere(seen, before, || (in_front(window), text_of(&element, control.seen.kind).ok().flatten())))
}

/// What chat apps write beside a message that did not go, in the languages of our own window.
// shortcut: words, so an app with only a red sign, or that says it later than `Message::FAILS`, is not caught.
const FAILED: [&str; 45] = [
    "not delivered",
    "not sent",
    "failed to send",
    "failed to deliver",
    "couldn't send",
    "could not be delivered",
    "could not be sent",
    "couldn't be sent",
    "couldn't be delivered",
    "unable to send",
    "nicht gesendet",
    "nicht zugestellt",
    "non envoyé",
    "échec de l'envoi",
    "no enviado",
    "no se envió",
    "no se pudo enviar",
    "não enviad",
    "não foi enviad",
    "não foi possível enviar",
    "non inviato",
    "invio non riuscito",
    "не отправлено",
    "не удалось отправить",
    "не надіслано",
    "не вдалося надіслати",
    "nie wysłano",
    "nie udało się wysłać",
    "gönderilemedi",
    "发送失败",
    "未发送",
    "傳送失敗",
    "未傳送",
    "送信できません",
    "送信に失敗",
    "未送信",
    "전송 실패",
    "보내지 못",
    "لم يتم الإرسال",
    "تعذر الإرسال",
    "नहीं भेजा",
    "পাঠানো যায়নি",
    "không gửi được",
    "gagal mengirim",
    "ส่งไม่สำเร็จ",
];

/// How many of these texts hold the message's line, and how many others say that a message did not go.
fn tally<'a>(names: impl Iterator<Item = &'a str>, line: &str) -> (usize, usize) {
    let line = words(line);
    names.fold((0, 0), |(shown, failed), name| {
        let name = words(name);
        if name.contains(&line) {
            return (shown + 1, failed);
        }
        let low = name.to_lowercase().replace('\u{2019}', "'");
        (shown, failed + FAILED.iter().any(|f| low.contains(f)) as usize)
    })
}
fn words(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Enter in a box with text that is no search box or document: a message. It went when its box is empty and it is seen
/// once more in the window outside the box.
struct Message {
    text: String,
    kind: Kind,
    /// Where its box is.
    at: RECT,
    /// `tally` of the whole window before Enter.
    was: (usize, usize),
    /// The chat's own part of the window and its `tally` before Enter: a page of thousands takes long to read again and
    /// again.
    column: Option<(IUIAutomationElement, (usize, usize))>,
    /// What had the keys before Enter: the box.
    focus: Option<Vec<i32>>,
}
impl Message {
    /// How long the program may take to show it. Longer, the task looks again.
    const SHOWS: Duration = Duration::from_millis(1500);
    /// How long a shown message is watched for a mark that it did not go.
    const FAILS: Duration = Duration::from_millis(400);

    fn of(ui: &Ui, window: u64, step: &Step, c: &Control, e: &IUIAutomationElement) -> Option<Self> {
        let Action::Keys(k) = &step.action else { return None };
        let enter = ["enter", "return", "ctrl+enter"].contains(&k.trim().to_lowercase().as_str());
        let sends = enter && text_box(c.seen.kind) && !c.seen.password && matches!(rule(step, &c.seen), Rule::AlwaysAsk { .. });
        let text = sends.then(|| text_of(e, c.seen.kind).ok().flatten()).flatten().map(|t| bare(&t)).filter(|t| !t.is_empty())?;
        let mut m = Self {
            text,
            kind: c.seen.kind,
            at: unsafe { e.CurrentBoundingRectangle() }.ok()?,
            was: (0, 0),
            column: None,
            focus: ui.focused_in(window),
        };
        // The read made just now for `changed_since_yes`, not one more.
        m.was = m.outside(ui.scan_now(window).ok()?.iter().map(|(c, _)| (c.seen.name.as_str(), &c.area)), e)?;
        m.column = ui.column_of(window, e).and_then(|c| m.count_in(ui, &c, e).map(|was| (c, was)));
        Some(m)
    }

    /// The step promised nothing, or this message.
    fn fits(&self, expect: &Expect) -> bool {
        match expect {
            Expect::Nothing => true,
            Expect::Shows { text, .. } | Expect::ControlAppears { name: text } => {
                text.contains(&self.text) || self.text.contains(text.trim())
            }
            _ => false,
        }
    }

    /// `tally` of the whole window.
    fn count(&self, ui: &Ui, window: u64, e: &IUIAutomationElement) -> Option<(usize, usize)> {
        self.outside(ui.scan(window).ok()?.iter().map(|(c, _)| (c.seen.name.as_str(), &c.area)), e)
    }

    /// `tally` of one part of it.
    fn count_in(&self, ui: &Ui, part: &IUIAutomationElement, e: &IUIAutomationElement) -> Option<(usize, usize)> {
        self.outside(ui.names_under(part).ok()?.iter().map(|(n, a, _)| (n.as_str(), a)), e)
    }

    /// Whether the message is seen once more than before Enter, and whether one more says it did not go.
    fn news(&self, ui: &Ui, window: u64, e: &IUIAutomationElement, whole: bool) -> (bool, bool) {
        let column = self.column.as_ref().filter(|_| !whole);
        // A column that is gone was drawn anew: then the whole window tells.
        let (now, was) = match column.and_then(|(c, was)| Some((self.count_in(ui, c, e)?, *was))) {
            Some(both) => both,
            None => (self.count(ui, window, e).unwrap_or(self.was), self.was),
        };
        (now.0 > was.0, now.1 > was.1)
    }

    /// `tally` of these controls without those in the box, for its longest line.
    fn outside<'a>(
        &self,
        all: impl Iterator<Item = (&'a str, &'a crate::reader::Area)>,
        e: &IUIAutomationElement,
    ) -> Option<(usize, usize)> {
        let line = self.text.lines().max_by_key(|l| l.len())?;
        let b = unsafe { e.CurrentBoundingRectangle() }.unwrap_or(self.at);
        let in_box = |a: &crate::reader::Area| a.left >= b.left && a.top >= b.top && a.right <= b.right && a.bottom <= b.bottom;
        Some(tally(all.filter(|(_, a)| !in_box(a)).map(|(n, _)| n), line))
    }

    fn went(&self, ui: &Ui, window: u64, e: &IUIAutomationElement, allowed: &dyn Fn() -> bool) -> Option<Sent> {
        let not_sent = || Some(Sent::Not(StepResult::DidNotHappen("the program says this message was not sent".into())));
        let mut until = Instant::now() + Self::SHOWS;
        let (mut left, mut shown) = (false, false);
        while Instant::now() < until && allowed() {
            if !left {
                // Edge still tells the text of a box that is gone, but the keys are in another one by then.
                let elsewhere = || matches!((&self.focus, ui.focused_in(window)), (Some(a), Some(b)) if *a != b);
                left = match text_of(e, self.kind) {
                    Ok(t) if !elsewhere() => t.is_some_and(|t| !bare(&t).contains(&self.text)),
                    // The box itself went: a search box that closed, or a page that drew it anew.
                    _ => {
                        until = until.min(Instant::now() + Duration::from_millis(300));
                        true
                    }
                };
            }
            let (more, failed) = self.news(ui, window, e, false);
            if failed {
                return not_sent();
            }
            if left && !shown && more {
                shown = true;
                until = Instant::now() + Self::FAILS;
            }
            sleep(Duration::from_millis(15));
        }
        // Once more in the whole window: a "not sent" may stand outside the chat's part, and so may the message.
        if left && self.column.is_some() && allowed() {
            let (more, failed) = self.news(ui, window, e, true);
            if failed {
                return not_sent();
            }
            shown |= more;
        }
        match (left, shown) {
            (_, true) => Some(Sent::Yes(Some(Proof::ResultChecked))),
            (true, false) => Some(Sent::Yes(Some(Proof::ScreenChanged))),
            _ => None,
        }
    }
}

/// Typed keys whose window lost the front and whose field still holds what it held went nowhere: said plainly,
/// so the step can be tried again (r35t: 2 of 20 runs of `editor_behind_another_window` said Unknown here).
fn went_nowhere(seen: Sent, before: Option<Option<String>>, now: impl FnOnce() -> (bool, Option<String>)) -> Sent {
    let Some(before) = before else { return seen };
    if !matches!(seen, Sent::Yes(None)) {
        return seen;
    }
    match now() {
        // A field that could not be read proves nothing: some of the keys may be in it.
        (false, Some(text)) if Some(&text) == before.as_ref() => Sent::Not(StepResult::DidNotHappen(NOWHERE.into())),
        _ => seen,
    }
}

/// The control is no longer the one the person said yes to: it, its window, its rule or, for a serious step, the texts
/// and window in front changed. Then nothing is sent.
fn changed_since_yes(
    ui: &Ui,
    window: u64,
    step: &Step,
    agreed: &Seen,
    (control, element): (&Control, &IUIAutomationElement),
    (context_then, page_then, opened): (Option<Context>, Option<PageId>, Option<Opened>),
) -> Result<Option<Sent>, ReadError> {
    // A page changes its own title ("(3) Inbox", a playing song, "Form | events"). In a browser the tab and the
    // address tell whether it is still the same page (f28): another tab or address always stops, even with the same
    // title, and the same page takes any title for a light step. Unknown tab and address: only a new count or sign. Elsewhere a light
    // step takes any title; a step that always asks only a new count or sign, since another chat can look the same
    // but for its title (SC01).
    let light = matches!(rule(step, agreed), Rule::Free | Rule::AskOnce { .. });
    // A text, or what may send the text just written; any other step may well follow a page that changed.
    let writes = matches!(step.action, Action::SetText(_) | Action::Append(_));
    // A heading over the chat itself names the person, before the typing and now: then its title may change as it likes
    // ("(4) Discord", "Mia sent you a message").
    let mut stands = false;
    if let Some(o) = opened.filter(|o| o.must || o.chat && (writes || !light)) {
        // One read, made now: `context` below looks at the same one.
        let heads = ui.headings_now(window);
        let mut then = o.heads.lock().unwrap_or_else(|e| e.into_inner());
        let rows = || ui.names_found(window, o.kind);
        let part = ui.column_of(window, element).and_then(|c| ui.names_under(&c).ok()).unwrap_or_default();
        let over: Vec<String> = part.iter().filter(|(_, _, e)| crate::reader::heading(e)).map(|(n, ..)| n.clone()).collect();
        let named = o.shown("", &over, rows);
        if writes {
            o.stood.store(named, SeqCst);
        }
        let shown = o.still_shown(named, &control.seen.window_title, &heads, rows);
        if writes && o.chat && o.old.is_some() {
            let part: Vec<_> = part.into_iter().map(|(n, _, e)| (n, crate::reader::listed(&e))).collect();
            if !shown && o.still_old(&heads, &part) {
                let bare = over.iter().all(|h| h.trim().is_empty());
                // Without a heading over the messages the page's others, its title and plain words there may name it.
                let mut names = if bare { heads.clone() } else { over };
                if bare {
                    names.extend(title_parts(&control.seen.window_title).map(String::from));
                    names.extend(part.iter().filter(|(_, listed)| !listed).map(|(n, _)| n.clone()));
                }
                names.extend(control.seen.name.split_once('@').map(|(_, n)| n.to_string()));
                if !o.hers(&names, &rows()) {
                    let why = if bare { NOT_KNOWN } else { NOT_OPEN };
                    return Ok(Some(Sent::Not(StepResult::DidNotHappen(why.into()))));
                }
            }
            let listed = part.into_iter().filter(|(n, listed)| *listed && !n.is_empty()).map(|(n, _)| n).collect();
            let _ = o.shows.lock().map(|mut s| *s = Some(Old { heads: heads.clone(), listed }));
        }
        if !shown && (o.must || Some(&heads) != then.as_ref()) {
            // All it showed before is still there and more came: the chat was still loading.
            if !writes && then.as_ref().is_some_and(|t| *t != heads && t.iter().all(|h| heads.contains(h))) {
                return Ok(Some(Sent::Not(StepResult::DidNotHappen(LATE_NAME.into()))));
            }
            return Ok(Some(Sent::Not(StepResult::DidNotHappen(OTHER_PAGE.into()))));
        }
        // What Enter or Send after this text must still find: the page as it was right before the typing.
        if writes {
            *then = Some(heads);
        }
        stands = !writes && named && o.stood.load(SeqCst);
    }
    let page_kept = page_then.and_then(|p| p.same(&ui.page_id(window)));
    let (then, now) = (&agreed.window_title, &control.seen.window_title);
    let kept = |now: &str| stands || title_kept(then, now, page_kept, any_browser(window), light);
    let why = if page_kept == Some(false) {
        OTHER_PAGE
    } else if !kept(now) {
        OTHER_TITLE
    } else if !control.enabled
        || (Seen { window_title: agreed.window_title.clone(), ..control.seen.clone() }) != *agreed
        || rule(step, &control.seen) != rule(step, agreed)
    {
        "the window changed just before acting"
    } else {
        ""
    };
    if !why.is_empty() {
        return Ok(Some(Sent::Not(StepResult::DidNotHappen(why.into()))));
    }
    // The texts, files and window in front must be what the person said yes to (review 3). The window itself coming
    // to the front (Edge does after any action) is no change: keys and clicks go where they were meant to.
    let texts = context_then.is_some();
    if let Some(then) = context_then
        && let (now, _) = context(ui, window, by_input(&step.action), &agreed.runtime_id)?
        && now != then
        && !(now.0 == then.0 && now.1 == window)
    {
        let why = match now.0 == then.0 {
            true => OTHER_FRONT,
            false => OTHER_TEXTS,
        };
        return Ok(Some(Sent::Not(StepResult::DidNotHappen(why.into()))));
    }
    // The read of the texts leaves the page's own title out and takes its time.
    if texts && !kept(&window_title(window)) {
        return Ok(Some(Sent::Not(StepResult::DidNotHappen(OTHER_TITLE.into()))));
    }
    Ok(None)
}

/// The exact Windows call for the step, fetched before we commit to acting, and whether it chooses a drop-down's
/// option.
fn prepare<'a>(
    ui: &Ui,
    element: &IUIAutomationElement,
    step: &'a Step,
    kind: Kind,
    window: u64,
    glide: Duration,
) -> Result<(Ready<'a>, bool), Sent> {
    // A drop-down takes its text by choosing the option with that name. One that cannot be typed into and lacks it
    // says which options it has, so the AI can pick a real one.
    let not = |why: String| Sent::Not(StepResult::DidNotHappen(why));
    let option = match (&step.action, kind) {
        (Action::SetText(text), Kind::ComboBox) => match ui.option(element, text) {
            Ok(o) => Some(o),
            Err(names) if !ui.takes_typing(element) => {
                // Its list may close before UI Automation has read it; Windows' own drop-downs also answer closed.
                if let Some((h, i)) = own_option(element, text) {
                    return Ok((Ready::Pick(h, i), true));
                }
                let names = if names.is_empty() { own_names(element) } else { names };
                if names.is_empty() {
                    return Ok((Ready::new(element, &step.action, window, glide).map_err(not)?, false));
                }
                let list = names.iter().map(|n| format!("\"{n}\"")).collect::<Vec<_>>().join(", ");
                let why = format!("this drop-down has no option \"{text}\". Its options are {list}");
                return Err(not(why));
            }
            Err(_) => None,
        },
        _ => None,
    };
    let chosen = option.is_some();
    let ready = match (option, &step.action) {
        (Some(_), Action::SetText(text)) if let Some((h, i)) = own_option(element, text) => Ok(Ready::Pick(h, i)),
        (Some(o), _) => match unsafe {
            (element.GetCurrentPatternAs(UIA_ExpandCollapsePatternId), o.GetCurrentPatternAs(UIA_SelectionItemPatternId))
        } {
            (Ok(list), Ok(item)) => Ok(Ready::Choose(list, item)),
            _ => Err("this option cannot be chosen directly".to_string()),
        },
        (None, _) => Ready::new(element, &step.action, window, glide),
    };
    match ready {
        Ok(r) => Ok((r, chosen)),
        Err(why) => Err(not(why)),
    }
}

/// Windows answers a drop-down's message; None when its program does not within 200 ms.
fn ask_list(h: HWND, message: u32, w: usize, l: isize) -> Option<isize> {
    let mut answer = 0;
    let ok = unsafe { SendMessageTimeoutW(h, message, WPARAM(w), LPARAM(l), SMTO_ABORTIFHUNG, 200, Some(&mut answer)) };
    (ok.0 != 0).then_some(answer as isize)
}

/// A drop-down of Windows' own and the place of `text` in its list.
fn own_option(e: &IUIAutomationElement, text: &str) -> Option<(HWND, usize)> {
    let h = HWND(unsafe { e.CurrentNativeWindowHandle() }.ok()?.0);
    let own = !h.is_invalid() && crate::reader::window_class(h.0 as u64).to_lowercase().contains("combobox");
    let name: Vec<u16> = text.encode_utf16().chain([0]).collect();
    let i = own.then(|| ask_list(h, CB_FINDSTRINGEXACT, usize::MAX, name.as_ptr() as isize))??;
    usize::try_from(i).ok().map(|i| (h, i))
}

/// The options of a drop-down of Windows' own, at most 30.
fn own_names(e: &IUIAutomationElement) -> Vec<String> {
    let Ok(h) = (unsafe { e.CurrentNativeWindowHandle() }).map(|h| HWND(h.0)) else { return vec![] };
    let drawn = (CBS_OWNERDRAWFIXED | CBS_OWNERDRAWVARIABLE) as u32;
    let style = unsafe { GetWindowLongW(h, GWL_STYLE) } as u32;
    // One that draws its options itself may keep no texts of them.
    if !crate::reader::window_class(h.0 as u64).to_lowercase().contains("combobox")
        || style & drawn != 0 && style & CBS_HASSTRINGS as u32 == 0
    {
        return vec![];
    }
    let n = ask_list(h, CB_GETCOUNT, 0, 0).unwrap_or(0).clamp(0, 30) as usize;
    let name = |i| {
        let long = ask_list(h, CB_GETLBTEXTLEN, i, 0).and_then(|n| usize::try_from(n).ok())?;
        // Room to spare: the program may change its list meanwhile.
        let mut text = vec![0u16; long + 1024];
        let n = ask_list(h, CB_GETLBTEXT, i, text.as_mut_ptr() as isize).and_then(|n| usize::try_from(n).ok())?;
        Some(String::from_utf16_lossy(text.get(..n)?).trim().to_string()).filter(|t| !t.is_empty())
    };
    (0..n).filter_map(name).collect()
}

/// Chooses it in the drop-down and tells its program, as Windows does after a click.
fn pick(h: HWND, i: usize) -> Result<(), Cut> {
    let slow = || Cut::Failed("That program does not answer just now".into());
    // Open, it would take back what is chosen when it closes.
    if ask_list(h, CB_GETDROPPEDSTATE, 0, 0).ok_or_else(slow)? != 0 {
        ask_list(h, CB_SHOWDROPDOWN, 0, 0).ok_or_else(slow)?;
    }
    if ask_list(h, CB_SETCURSEL, i, 0).ok_or_else(slow)? != i as isize {
        return Err(Cut::Failed("this option cannot be chosen directly".into()));
    }
    let (parent, id) = unsafe { (GetParent(h)?, GetDlgCtrlID(h) as usize & 0xFFFF) };
    for told in [CBN_SELENDOK, CBN_SELCHANGE] {
        // It may answer late, with a question of its own on the screen: the choice is made.
        ask_list(parent, WM_COMMAND, (told as usize) << 16 | id, h.0 as isize);
    }
    Ok(())
}

/// A text written straight into a drop-down that can be typed in: Windows tells its program only of typed letters, so
/// the Save as window showed the new name and saved under the old one. So tell it.
pub(super) fn tell_written(e: &IUIAutomationElement) {
    let class = |h: HWND| crate::reader::window_class(h.0 as u64).to_lowercase();
    unsafe {
        let Ok(mut h) = e.CurrentNativeWindowHandle().map(|h| HWND(h.0)) else { return };
        if class(h) == "edit" {
            h = GetParent(h).unwrap_or_default();
        }
        if class(h).contains("combobox")
            && let Ok(parent) = GetParent(h)
        {
            ask_list(parent, WM_COMMAND, (CBN_EDITCHANGE as usize) << 16 | GetDlgCtrlID(h) as usize & 0xFFFF, h.0 as isize);
        }
    }
}

/// The call takes the focus, so it needs the window in front.
fn takes_focus(ready: &Ready) -> bool {
    // Pointing or the wheel takes no focus: the pointer just goes back afterwards.
    match ready {
        Ready::Input(a, ..) => !matches!(a, Action::Hover { .. } | Action::Wheel { .. }),
        Ready::Mouse(a, ..) => !matches!(a, Action::Wheel { .. }),
        // Maximise and Front (which also restores) make the window active.
        Ready::Window(w, _) => matches!(w, WindowAction::Front | WindowAction::Maximise),
        _ => false,
    }
}

/// Types a web date into its parts and waits until each part shows its number.
fn type_date(
    ui: &Ui,
    window: u64,
    parts: &[(&str, IUIAutomationElement)],
    values: &[String],
    allowed: &dyn Fn() -> bool,
    wait: Duration,
) -> Sent {
    // Like a person: into the first part, all digits in one go; each full part moves on to the next by itself.
    // Focusing each part in turn raced that move and put digits in the wrong part.
    by_hand("a web date field takes only typed keys");
    match type_into(ui, &parts[0].1, window, &values.concat(), allowed, false) {
        Ok(_) => {}
        Err(Cut::Stopped) => return Sent::Not(StepResult::Stopped),
        Err(Cut::Failed(why)) => return Sent::Not(StepResult::DidNotHappen(why)),
        Err(Cut::Partly) => return Sent::Not(StepResult::Unknown("only part of the date went in".into())),
    }
    let until = Instant::now() + wait;
    loop {
        let shown =
            |(p, v): (&(&str, IUIAutomationElement), &String)| text_of(&p.1, Kind::Edit).ok().flatten().as_ref() == Some(v);
        if parts.iter().zip(values).all(shown) {
            return Sent::Yes(Some(Proof::ResultChecked));
        }
        if Instant::now() >= until {
            return Sent::Yes(None);
        }
        sleep(Duration::from_millis(10));
    }
}

/// Sends the step, typed or by its Windows call. Returns what sending left behind and whether the call went through,
/// or the result when there is nothing more to look at.
#[allow(clippy::too_many_arguments)]
fn send_it(
    ui: &Ui,
    element: &IUIAutomationElement,
    window: u64,
    step: &Step,
    typed_first: bool,
    ready: Ready,
    at_once: bool,
    allowed: &dyn Fn() -> bool,
) -> Result<(After, bool), Sent> {
    // An error here is not proof that nothing happened, so we look at the result anyway.
    if typed_first {
        by_hand("a web editor learns of text only when it is typed");
    }
    let sent = match (&step.action, typed_first) {
        (Action::SetText(text), true) => match type_into(ui, element, window, text, allowed, false) {
            // A direct write would change what Windows reads but not what the page knows (scoreboard): say so.
            // r35t: also with the page in front. The field not taking the focus then fell back to a direct write,
            // which an editor made of a `div` never learns of (edge.rs, 19:00 batch).
            Err(Cut::Failed(why)) => return Err(Sent::Not(StepResult::DidNotHappen(why))),
            r => r.map(|r| After { _restore: r, before: None }),
        },
        _ => ready.go(allowed),
    };
    // Kept until the result is seen, then the old clipboard comes back.
    let wrote = sent.is_ok();
    let after = match sent {
        Err(Cut::Stopped) => return Err(Sent::Not(StepResult::Stopped)),
        Err(Cut::Partly) => {
            return Err(Sent::Not(StepResult::Unknown("it was cut off part way, so part of it may be there".into())));
        }
        // Not brought to the front is not done, and nothing was sent: the next step need not wait for a check.
        Err(Cut::Failed(why)) if matches!(step.action, Action::Window(WindowAction::Front)) => {
            return Err(Sent::Not(StepResult::DidNotHappen(why)));
        }
        // A Select may still have worked: its item says so itself, so look first (below).
        Err(Cut::Failed(_)) if at_once && !matches!(step.action, Action::Select) => return Err(Sent::Yes(None)),
        Ok(a) => a,
        Err(Cut::Failed(_)) => After::default(),
    };
    Ok((after, wrote))
}

/// Waits for the window to be as the window step wanted.
fn window_proven(w: WindowAction, window: u64, wait: Duration) -> Sent {
    let until = Instant::now() + wait;
    while Instant::now() < until {
        if window_is(w, window) {
            return Sent::Yes(Some(Proof::ScreenChanged));
        }
        sleep(Duration::from_millis(10));
    }
    Sent::Yes(None)
}

/// Waits a moment for the pixels around a click to change.
fn pixels_changed(area: [i32; 4], before: &[u8]) -> Sent {
    let until = Instant::now() + Duration::from_millis(250);
    while Instant::now() < until {
        if crate::shot::pixels(area).is_some_and(|now| now != *before) {
            return Sent::Yes(Some(Proof::ScreenChanged));
        }
        sleep(Duration::from_millis(3));
    }
    Sent::Yes(Some(Proof::Sent))
}

/// Waits until the item says it is selected.
fn selected(p: &IUIAutomationSelectionItemPattern, wait: Duration, allowed: &dyn Fn() -> bool) -> bool {
    let until = Instant::now() + wait;
    while Instant::now() < until && allowed() {
        if unsafe { p.CurrentIsSelected() }.is_ok_and(|b| b.as_bool()) {
            return true;
        }
        sleep(Duration::from_millis(10));
    }
    false
}

/// A field that does not show a direct write within a moment gets the text typed, when it may take the front.
#[allow(clippy::too_many_arguments)]
fn type_if_ignored(
    ui: &Ui,
    window: u64,
    element: &IUIAutomationElement,
    agreed: &Seen,
    step: &Step,
    text: &str,
    after: &mut After,
    watch: &Watch,
    allowed: &dyn Fn() -> bool,
) -> Result<(), Sent> {
    let quick = Instant::now() + Duration::from_millis(250);
    while !holds(ui, window, element, agreed, &step.expect).unwrap_or(false) {
        if Instant::now() >= quick {
            if !may_take_front() {
                return Err(Sent::Not(StepResult::Unknown(format!("the field ignored a direct write, and {NEEDS}"))));
            }
            by_hand("the field ignored a direct write");
            match type_into(ui, element, window, text, allowed, false) {
                Ok(r) => after._restore = r,
                Err(Cut::Stopped) => return Err(Sent::Not(StepResult::Stopped)),
                Err(Cut::Partly) => {
                    return Err(Sent::Not(StepResult::Unknown("it was cut off part way, so part of it may be there".into())));
                }
                Err(Cut::Failed(_)) => {}
            }
            break;
        }
        watch.wait(Duration::from_millis(25));
    }
    Ok(())
}

/// Waits for the expected result, until the step's wait is over or it is stopped.
#[allow(clippy::too_many_arguments)]
fn result_seen(
    ui: &Ui,
    window: u64,
    element: &IUIAutomationElement,
    agreed: &Seen,
    (expect, typed): (&Expect, bool),
    watch: &Watch,
    allowed: &dyn Fn() -> bool,
    wait: Duration,
) -> Sent {
    let want = if let Expect::TextIs(t) = expect { t } else { "" };
    let mut comes = Arriving::new(want, if typed { want } else { "" }, wait);
    let mut stirred = false;
    // Files send no screen event, and looking at one is cheap.
    let pause = Duration::from_millis(if matches!(expect, Expect::FileIs { .. }) { 10 } else { 100 });
    loop {
        if holds(ui, window, element, agreed, expect).unwrap_or(false) {
            return Sent::Yes(Some(gives(expect)));
        }
        let now = matches!(expect, Expect::TextIs(_)).then(|| text_of(element, agreed.kind).ok().flatten()).flatten();
        if !comes.more(now.as_deref(), stirred) || !allowed() {
            return Sent::Yes(None);
        }
        stirred = watch.wait(pause);
    }
}

/// What sending left behind: the clipboard to put back, and the pixels around a click.
#[derive(Default)]
pub(super) struct After {
    _restore: Option<Restore>,
    before: Option<([i32; 4], Vec<u8>)>,
}

/// The exact Windows call, fetched before we commit to acting.
enum Ready<'a> {
    Press(IUIAutomationInvokePattern),
    /// No Windows call for it: a web page's `div` with a click handler is clicked at its middle, a plain list
    /// without a scroll call gets the mouse wheel (scoreboard).
    Mouse(Action, u64, Duration),
    Write(IUIAutomationValuePattern, &'a str, IUIAutomationElement),
    Switch(IUIAutomationTogglePattern, ToggleState),
    Select(IUIAutomationSelectionItemPattern),
    /// An option of a drop-down of Windows' own, by its place. Opened and closed through UI Automation, it ends on another
    /// option than the one chosen (26 Dec).
    Pick(HWND, usize),
    /// An option of a drop-down: open the list, choose, close, as a page expects.
    Choose(IUIAutomationExpandCollapsePattern, IUIAutomationSelectionItemPattern),
    Scroll(IUIAutomationScrollPattern, ScrollAmount),
    /// A press on a fold-out without a press call: open it, or close it when open.
    Fold(IUIAutomationExpandCollapsePattern),
    Range(IUIAutomationRangeValuePattern, f64),
    /// Real mouse and keyboard: the window, and how long the pointer glides.
    Input(&'a Action, u64, Duration),
    Window(WindowAction, u64),
}

impl<'a> Ready<'a> {
    fn new(e: &IUIAutomationElement, action: &'a Action, window: u64, glide: Duration) -> Result<Self, String> {
        fn pattern<T: Interface>(e: &IUIAutomationElement, id: UIA_PATTERN_ID, what: &str) -> Result<T, String> {
            unsafe { e.GetCurrentPatternAs::<T>(id) }.map_err(|_| format!("this control cannot be {what} directly"))
        }
        Ok(match action {
            // No press call: a switch, an item or a fold-out still has a Windows call, before the real mouse.
            Action::Press => match pattern(e, UIA_InvokePatternId, "pressed") {
                Ok(p) => Self::Press(p),
                Err(_) if let Ok(p) = pattern::<IUIAutomationTogglePattern>(e, UIA_TogglePatternId, "") => {
                    let on = unsafe { p.CurrentToggleState() }.is_ok_and(|s| s == ToggleState_On);
                    Self::Switch(p, switch(!on))
                }
                Err(_) if let Ok(p) = pattern(e, UIA_SelectionItemPatternId, "") => Self::Select(p),
                Err(_) if let Ok(p) = pattern(e, UIA_ExpandCollapsePatternId, "") => Self::Fold(p),
                Err(why) => {
                    let r = unsafe { e.CurrentBoundingRectangle() }.map_err(|_| why.clone())?;
                    if r.right <= r.left || r.bottom <= r.top {
                        return Err(why);
                    }
                    let at = [(r.left + r.right) / 2, (r.top + r.bottom) / 2];
                    Self::Mouse(Action::Click { at, button: Button::Left, times: 1 }, window, glide)
                }
            },
            Action::SetText(text) => match pattern(e, UIA_ValuePatternId, "written to") {
                Ok(p) => Self::Write(p, text, e.clone()),
                // A slider or a number spinner takes a number.
                Err(why) => match (pattern(e, UIA_RangeValuePatternId, ""), text.trim().parse::<f64>()) {
                    (Ok(p), Ok(v)) => Self::Range(p, v),
                    _ => return Err(why),
                },
            },
            Action::SetSwitch(on) => Self::Switch(pattern(e, UIA_TogglePatternId, "switched")?, switch(*on)),
            Action::Select => Self::Select(pattern(e, UIA_SelectionItemPatternId, "selected")?),
            Action::Scroll { down } => {
                let by = if *down { ScrollAmount_LargeIncrement } else { ScrollAmount_LargeDecrement };
                match pattern(e, UIA_ScrollPatternId, "scrolled") {
                    Ok(p) => Self::Scroll(p, by),
                    Err(why) => {
                        // The wheel would choose another option or move the slider.
                        let set_by_wheel = [UIA_ComboBoxControlTypeId, UIA_SliderControlTypeId, UIA_SpinnerControlTypeId];
                        if unsafe { e.CurrentControlType() }.is_ok_and(|t| set_by_wheel.contains(&t)) {
                            return Err(why);
                        }
                        let r = unsafe { e.CurrentBoundingRectangle() }.map_err(|_| why.clone())?;
                        if r.right <= r.left || r.bottom <= r.top {
                            return Err(why);
                        }
                        let at = [(r.left + r.right) / 2, (r.top + r.bottom) / 2];
                        Self::Mouse(Action::Wheel { at, clicks: if *down { 5 } else { -5 } }, window, glide)
                    }
                }
            }
            Action::Click { .. }
            | Action::Hover { .. }
            | Action::Drag { .. }
            | Action::Type(_)
            | Action::Wheel { .. }
            | Action::HoldKeys { .. }
            | Action::HoldButton { .. }
            | Action::Keys(_) => Self::Input(action, window, glide),
            Action::Window(w) => Self::Window(*w, window),
            // Started by `Task::open_app` and `open_link`, never inside a window.
            Action::Append(_) | Action::Rename { .. } | Action::File(_) => return Err("this is a recipe, done before".into()),
            Action::OpenApp { .. } | Action::OpenLink { .. } | Action::RunCommand { .. } => {
                return Err("this action does not act inside a window".into());
            }
        })
    }

    fn go(&self, allowed: &dyn Fn() -> bool) -> Result<After, Cut> {
        match self {
            Self::Input(action, window, glide) => {
                by_hand("the step is real mouse or keys");
                return send(action, *window, *glide, allowed);
            }
            Self::Window(w, window) => {
                if *w == WindowAction::Front {
                    by_hand("asked to bring the window to the front");
                }
                return manage(*w, *window);
            }
            Self::Mouse(action, window, glide) => {
                by_hand(match action {
                    Action::Wheel { .. } => "the list has no Windows call to scroll it",
                    _ => "the control has no Windows call to press it",
                });
                return send(action, *window, *glide, allowed);
            }
            _ => {}
        }
        unsafe {
            match self {
                Self::Press(p) => p.Invoke()?,
                // Windows text fields need both characters for a new line.
                Self::Write(p, text, e) => {
                    p.SetValue(&BSTR::from(lines(text).replace('\n', "\r\n")))?;
                    tell_written(e);
                }
                Self::Switch(p, want) => {
                    // One press, then wait for the new state. Some switches have three positions, so
                    // a second press may be needed, but only after the first one shows and if not stopped (review 6).
                    let first = p.CurrentToggleState()?;
                    if first != *want {
                        p.Toggle()?;
                        let until = Instant::now() + Duration::from_secs(1);
                        loop {
                            let now = p.CurrentToggleState()?;
                            if now == *want || Instant::now() >= until {
                                break;
                            }
                            if now != first {
                                if !allowed() {
                                    return Err(Cut::Failed("stopped between the two presses".into()));
                                }
                                p.Toggle()?;
                                break;
                            }
                            sleep(Duration::from_millis(10));
                        }
                    }
                }
                Self::Select(p) => p.Select()?,
                Self::Pick(h, i) => pick(*h, *i)?,
                Self::Choose(list, item) => {
                    // A web drop-down is already open from finding the option.
                    if list.CurrentExpandCollapseState()? != ExpandCollapseState_Expanded {
                        list.Expand()?;
                    }
                    let chosen = item.Select();
                    list.Collapse()?;
                    chosen?
                }
                Self::Scroll(p, by) => p.Scroll(ScrollAmount_NoAmount, *by)?,
                Self::Fold(p) if p.CurrentExpandCollapseState()? == ExpandCollapseState_Expanded => p.Collapse()?,
                Self::Fold(p) => p.Expand()?,
                Self::Range(p, v) => p.SetValue(*v)?,
                Self::Input(..) | Self::Window(..) | Self::Mouse(..) => unreachable!("handled above"),
            }
        }
        Ok(After::default())
    }
}

/// Real input. The window under each point is checked again right before the button goes down.
fn send(action: &Action, window: u64, glide: Duration, allowed: &dyn Fn() -> bool) -> Result<After, Cut> {
    // Keys go to whatever is in front: only the window itself or its own menu or dialog.
    if matches!(action, Action::Keys(_) | Action::HoldKeys { .. } | Action::Type(_)) && !keys_reach(window) {
        return Err(Cut::Failed(OTHER_FRONT.into()));
    }
    // The window's own open menu counts as the window.
    let inside = |p: [i32; 2]| match root_at(p) == window || crate::reader::popups(window).contains(&root_at(p)) {
        true => Ok(()),
        false => Err(Cut::Failed("another window came over that point".into())),
    };
    let to = |p: [i32; 2]| input::move_to(p, glide, allowed).and_then(|_| inside(p));
    match action {
        Action::Click { at, button, .. } | Action::HoldButton { at, button, .. } => {
            to(*at)?;
            // Wider than a chess piece's body: a highlight often shows only around it.
            let area = [at[0] - 24, at[1] - 24, at[0] + 24, at[1] + 24];
            let before = crate::shot::pixels(area);
            match action {
                Action::HoldButton { ms, .. } => {
                    use windows::Win32::UI::Input::KeyboardAndMouse::{VK_LBUTTON, VK_MBUTTON, VK_RBUTTON};
                    let vk = match button {
                        Button::Left => VK_LBUTTON,
                        Button::Right => VK_RBUTTON,
                        Button::Middle => VK_MBUTTON,
                    };
                    input::hold(&[vk.0], Some(*at), Duration::from_millis(*ms as u64), allowed)?
                }
                Action::Click { times, .. } => input::click(*at, *button, *times, allowed)?,
                _ => unreachable!("matched above"),
            }
            return Ok(After { before: before.map(|b| (area, b)), ..Default::default() });
        }
        Action::Hover { at } => to(*at),
        Action::Wheel { at, clicks } => to(*at).and_then(|_| input::wheel(*at, *clicks, allowed)),
        Action::Drag { from, to: end } => {
            to(*from)?;
            inside(*end)?;
            input::drag(*from, *end, glide, allowed)
        }
        Action::Keys(k) => input::keys(k, allowed),
        Action::HoldKeys { keys, ms } => {
            let vks = input::parse_keys(keys).map_err(Cut::Failed)?;
            input::hold(&vks.iter().map(|k| k.0).collect::<Vec<_>>(), None, Duration::from_millis(*ms as u64), allowed)
        }
        Action::Type(t) => return input::type_text(t, allowed).map(|r| After { _restore: r, before: None }),
        _ => Err(Cut::Failed("this is not mouse or keyboard input".into())),
    }
    .map(|_| After::default())
}

/// Is the expected result really there right now?
pub(super) fn holds(
    ui: &Ui,
    window: u64,
    target: &IUIAutomationElement,
    seen: &Seen,
    expect: &Expect,
) -> Result<bool, ReadError> {
    Ok(match expect {
        Expect::TextIs(text) => !seen.password && text_of(target, seen.kind)?.is_some_and(|t| same_text(&t, text, &seen.name)),
        Expect::SwitchIs(on) => unsafe {
            let p: IUIAutomationTogglePattern = target.GetCurrentPatternAs(UIA_TogglePatternId)?;
            p.CurrentToggleState()? == switch(*on)
        },
        Expect::FileIs { path, text } => file_is(path, text),
        Expect::WindowCloses => closed(window),
        Expect::Nothing => false,
        Expect::ControlAppears { name } => ui.controls(window)?.iter().any(|c| c.seen.name == *name),
        Expect::Shows { control, text } => ui.scan(window)?.iter().any(|(c, e)| {
            let s = &c.seen;
            let right = s.automation_id == *control || s.name == *control;
            let value = || text_of(e, s.kind).ok().flatten().is_some_and(|t| lines(&t) == lines(text));
            right && !s.password && (s.name == *text || value())
        }),
    })
}

const NOWHERE: &str = "another window came to the front as I typed, so nothing went in";

#[cfg(test)]
mod tests {
    use super::*;

    fn nowhere(s: &Sent) -> bool {
        matches!(s, Sent::Not(StepResult::DidNotHappen(w)) if w == NOWHERE)
    }

    /// A message in the list with "Not delivered" beside it did not go; the message's own words are no such mark.
    #[test]
    fn a_mark_that_a_message_did_not_go_is_seen() {
        let count = |all: &[&str], line| tally(all.iter().copied(), line);
        assert_eq!(count(&["hey", "hello", "Rina"], "hello"), (1, 0));
        assert_eq!(count(&["hello", "hello  there", "Not delivered"], "hello"), (2, 1));
        assert_eq!(count(&["hello", "Couldn\u{2019}t send. Tap to retry", "পাঠানো যায়নি"], "hello"), (1, 2));
        assert_eq!(count(&["the parcel was not delivered"], "the parcel was not delivered"), (1, 0));
    }

    /// r36d: keys for a window that is not in front are never sent.
    #[test]
    fn keys_never_go_to_a_window_that_came_forward() {
        for a in [Action::Keys("ctrl+w".into()), Action::Type("hello".into()), Action::HoldKeys { keys: "w".into(), ms: 50 }] {
            let sent = send(&a, 0x7fff_0010, Duration::ZERO, &|| panic!("a key was about to be sent"));
            assert!(matches!(sent, Err(Cut::Failed(w)) if w.contains("another window")));
        }
    }

    /// 28 Dec: with a Store app in front this was "it was sent, but the expected result was not seen", and every step
    /// after it was refused.
    #[test]
    fn a_front_that_windows_did_not_give_is_said_as_it_is() {
        if crate::no_turn() {
            return;
        }
        crate::init();
        let ui = Ui::new().unwrap();
        let e = unsafe { ui.automation.GetRootElement() }.unwrap();
        let step = Step { action: Action::Window(WindowAction::Front), expect: Expect::Nothing };
        // No window has this handle, so Windows never gives it the front.
        let none = 0x7fff_0010;
        let r = send_it(&ui, &e, none, &step, false, Ready::Window(WindowAction::Front, none), true, &|| true);
        let Err(Sent::Not(StepResult::DidNotHappen(why))) = r else { panic!("said as sent") };
        assert_eq!(why, "Windows did not let me bring it to the front");
    }

    /// r35t: keys lost to another window are said as not done; anything that may have gone in stays unknown.
    #[test]
    fn typed_keys_that_went_nowhere_are_not_done() {
        let old = Some(Some("Old bold line".to_string()));
        assert!(nowhere(&went_nowhere(Sent::Yes(None), old.clone(), || (false, Some("Old bold line".into())))));
        let part = went_nowhere(Sent::Yes(None), old.clone(), || (false, Some("Old bold lineFrom".into())));
        assert!(matches!(part, Sent::Yes(None)), "part went in: unknown");
        assert!(matches!(went_nowhere(Sent::Yes(None), old.clone(), || (true, Some("Old bold line".into()))), Sent::Yes(None)));
        assert!(matches!(went_nowhere(Sent::Yes(None), None, || (false, None)), Sent::Yes(None)), "not typed");
        assert!(matches!(went_nowhere(Sent::Yes(None), Some(None), || (false, None)), Sent::Yes(None)), "not readable");
        let seen = went_nowhere(Sent::Yes(Some(Proof::ResultChecked)), old, || unreachable!());
        assert!(matches!(seen, Sent::Yes(Some(_))));
    }
}
