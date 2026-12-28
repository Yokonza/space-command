//! Reading a window's controls, finding text in it, and turning a number or a target into a place to act.

use super::*;

impl Hands {
    /// "What it may see: Nothing" stops the controls' text as well as pictures, before anything is read (review 8, B1).
    pub(super) fn see(&mut self) -> Result<&mut Self, String> {
        match self.settings.send_screen {
            SendScreen::Never => Err("you set what it may see to Nothing, so no window is read".into()),
            _ => Ok(self),
        }
    }

    fn not_private(&mut self, window: u64) -> Result<(), String> {
        match self.private().iter().any(|w| w.window == window) {
            true => Err("this window is private: you blocked its program, or a password is being typed".into()),
            false => Ok(()),
        }
    }

    /// `Act::Copy`: the name and the whole text of one control, read now, under the rules of any reading (H10).
    pub(super) fn source(
        &mut self,
        task: &str,
        window: u64,
        read: Option<u64>,
        target: &Target,
    ) -> Result<(String, String), String> {
        self.scoped(task, Some(window))?;
        self.see()?.not_private(window)?;
        let (name, text) = if *target == Target::Nothing {
            return Err("name the control to copy from".into());
        } else if crate::page::owns(window) {
            crate::page::text(window, read, target)?
        } else {
            let (at, _) = self.resolve(window, read, target, Act::Do(Action::Select))?;
            let found = self.reader.run(READ_LIMIT, move |ui| {
                let (c, e) = ui.locate(window, &at)?;
                let own = if c.seen.password { None } else { crate::act::text_of(&e, c.seen.kind)? };
                let cut = own.as_ref().is_some_and(|t| crate::act::may_be_cut(&e, t));
                Ok((c.seen, own, cut))
            });
            let (seen, own, cut) = found.map_err(|e| format!("where the text comes from: {}", say(&e)))?;
            if seen.password {
                return Err("I never read a password box, so I copied nothing".into());
            }
            if cut {
                return Err("I may see only the first part of that text, so I copied nothing".into());
            }
            crate::act::text_or_name(seen.kind, seen.name, own)
        };
        let text = text.trim_end_matches(['\r', '\n']).to_string();
        match text.trim().is_empty() {
            true => Err(format!("{name} in {} is empty, so I copied nothing", window_title(window))),
            false => Ok((name, text)),
        }
    }

    pub(super) fn read(&mut self, window: u64) -> Result<Reply, String> {
        self.not_private(window)?;
        if crate::page::owns(window) {
            self.read_count += 1;
            let (_, controls) = crate::page::read(window, self.read_count)?;
            let titles = self.blocked_titles();
            let controls = controls.into_iter().map(|i| blind_item(i, &titles)).collect();
            let (title, program) = (window_title(window), program_of(window_process(window)).0);
            return Ok(Reply::Controls { read: self.read_count, window, title, program, controls });
        }
        // A busy app (a build, a game) is waited for; Stop ends the wait.
        let (stop, then) = (self.stop.clone(), self.stop.generation());
        let allowed = move || stop.generation() == then;
        let tell = self.tell.clone();
        let waiting = |still| {
            let label = crate::act::waiting_for(window, still);
            let _ =
                tell.send(Event::Pointing { area: super::scope::area(window), label, window: Some(super::scope::area(window)) });
        };
        let patience = crate::reader::Patience { most: BUSY, allowed: &allowed, waiting: &waiting };
        let (mut controls, mut total) = self.reader.read_patient(window, READ_LIMIT, &patience).map_err(|e| say(&e))?;
        // r39zg: a browser builds its page's controls only once somebody asked, so the first reading had no page in it.
        // A page that stays empty is waited for once behind another window and once in sight.
        if !page_shown(&controls) {
            look_again(window);
            let until = std::time::Instant::now() + std::time::Duration::from_millis(1200);
            // Not whether it is in front: a covered window can have the focus.
            let a = area(window);
            let place = (window, crate::reader::root_at([(a[0] + a[2]) / 2, (a[1] + a[3]) / 2]) == window);
            while !page_shown(&controls) && !self.waited.contains(&place) {
                if std::time::Instant::now() > until || !allowed() {
                    self.waited.insert(place);
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(40));
                (controls, total) = self.reader.read_patient(window, READ_LIMIT, &patience).map_err(|e| say(&e))?;
            }
        }
        let empty = !page_shown(&controls);
        if !empty {
            // Its next page may start empty too.
            self.waited.retain(|(w, _)| *w != window);
        }
        let cut = total > controls.len();
        // Few named controls (a canvas, a remote desktop, a game): read the text in its picture too.
        let mut unread = None;
        if crate::ocr::thin(&controls) {
            let (c, a) = (crate::ocr::client(window), area(window));
            let rect = [c[0].max(a[0]), c[1].max(a[1]), c[2].min(a[2]), c[3].min(a[3])];
            match self.reader.run(OCR_LIMIT, move |_| Ok(crate::ocr::read(window, rect))).map_err(|e| say(&e)).and_then(|r| r) {
                Ok(texts) => controls.extend(crate::ocr::controls(window, texts, &controls)),
                Err(e) => unread = Some(e),
            }
        }
        let mut items: Vec<Item> = controls
            .iter()
            .enumerate()
            .map(|(i, c)| Item {
                n: i as u32 + 1,
                kind: c.seen.kind,
                name: c.seen.name.clone(),
                value: c.value.clone(),
                area: [c.area.left, c.area.top, c.area.right, c.area.bottom],
                enabled: c.enabled,
                on: c.on,
                password: c.seen.password,
            })
            .collect();
        // Not a control: number 0 can never be clicked.
        let note = |name: String| Item {
            n: 0,
            kind: sc_core::step::Kind::Other,
            name,
            value: None,
            area: [0; 4],
            enabled: false,
            on: None,
            password: false,
        };
        if empty {
            items.push(note(EMPTY.into()));
        }
        if let Some(e) = unread {
            items.push(note(format!("This window has few named controls, and its text could not be read from its picture: {e}")));
        }
        if cut {
            items.push(note(match total {
                crate::reader::PART => format!(
                    "Not everything is listed: this window answers slowly, so I see only part of it, the first {} \
                         controls. What is not listed may still be there: find it by name, or read again",
                    controls.len()
                ),
                _ => format!(
                    "Not everything is listed: this window has {total} controls, and only the first {} are shown",
                    crate::reader::most_controls()
                ),
            }));
        }
        let titles = self.blocked_titles();
        let items = items.into_iter().map(|i| blind_item(i, &titles)).collect();
        self.read_count += 1;
        self.reads.insert(window, (self.read_count, controls, self.came));
        self.note(window);
        let (title, program) = (window_title(window), program_of(window_process(window)).0);
        Ok(Reply::Controls { read: self.read_count, window, title, program, controls: items })
    }

    /// A read-only search, then a fresh reading so matches in view have numbers to act on.
    pub(super) fn find(
        &mut self,
        window: u64,
        text: String,
        kind: Option<sc_core::step::Kind>,
        within: Option<String>,
        max: Option<u32>,
    ) -> Result<Reply, String> {
        if text.trim().is_empty() {
            return Err("say what text to look for".into());
        }
        self.not_private(window)?;
        if crate::page::owns(window) {
            let (read, mut matches, more) =
                crate::page::find(window, self.read_count + 1, &text, max.unwrap_or(10).clamp(1, 20) as usize)?;
            self.read_count = self.read_count.max(read);
            blind_found(&mut matches, &self.blocked_titles());
            return Ok(Reply::Found { read, window, matches, more });
        }
        // Scrolling moves nothing but the view, yet only where acting is allowed right now.
        let scroll = self.scroll_ticket();
        let label = within.clone();
        let ask = Search { text: text.trim().into(), kind, within, max: max.unwrap_or(10).clamp(1, 20) as usize, scroll };
        let (hits, more) = self.reader.search(window, ask, READ_LIMIT).map_err(|e| match (e, label) {
            (ReadError::NotFound, Some(l)) => format!("there is no part named {l} in that window"),
            (e, _) => say(&e),
        })?;
        self.found(window, hits, more)
    }

    /// The Find reply: each hit with its number in a fresh reading of the window.
    /// No match keeps the reading in force, so the numbers Brain holds still work (review 15, #3).
    fn found(&mut self, window: u64, hits: Vec<crate::reader::Hit>, more: bool) -> Result<Reply, String> {
        if hits.is_empty() {
            let read = self.reads.get(&window).map_or(0, |r| r.0);
            return Ok(Reply::Found { read, window, matches: vec![], more });
        }
        let Reply::Controls { read, .. } = self.read(window)? else { unreachable!() };
        let list = &self.reads[&window].1;
        let mut matches: Vec<Found> = hits
            .into_iter()
            .map(|h| {
                let i = list.iter().position(|l| l.seen.runtime_id == h.control.seen.runtime_id);
                // In the reading: its fresh place there, after any scroll.
                let (n, c) = i.map_or((0, &h.control), |i| (i as u32 + 1, &list[i]));
                let item = Item {
                    n,
                    kind: c.seen.kind,
                    name: c.seen.name.clone(),
                    value: c.value.clone(),
                    area: [c.area.left, c.area.top, c.area.right, c.area.bottom],
                    enabled: c.enabled,
                    on: c.on,
                    password: c.seen.password,
                };
                Found { item, cells: h.cells, shown: h.shown }
            })
            .collect();
        blind_found(&mut matches, &self.blocked_titles());
        Ok(Reply::Found { read, window, matches, more })
    }

    fn numbered(&self, window: u64, read: Option<u64>, n: u32) -> Result<&Control, String> {
        let (id, list, generation) = self.reads.get(&window).ok_or("read this window first")?;
        if read != Some(*id) {
            return Err("the screen was read again since, so that number may point at something else".into());
        }
        if *generation != self.came {
            return Err("there was a stop, a lock or a screen change since that reading, so read again".into());
        }
        list.get((n as usize).wrapping_sub(1)).ok_or_else(|| format!("there is no number {n}"))
    }

    /// How to find a control of this window's last reading again.
    fn place(&self, window: u64, c: &Control) -> Place {
        Place::numbered(c, self.reads.get(&window).map_or(&[], |r| &r.1))
    }

    /// Text read from a picture is still where it was read: a fresh look at that spot, never assumed.
    pub(super) fn still_shows(&mut self, window: u64, c: &Control) -> Result<(), String> {
        let a = c.area;
        let pad = (a.bottom - a.top).max(20);
        let rect = [a.left - pad, a.top - pad, a.right + pad, a.bottom + pad];
        let k = crate::ocr::client(window);
        let rect = [rect[0].max(k[0]), rect[1].max(k[1]), rect[2].min(k[2]), rect[3].min(k[3])];
        let texts = match rect[2] > rect[0] && rect[3] > rect[1] {
            true => self.reader.run(OCR_LIMIT, move |_| Ok(crate::ocr::read(window, rect))).map_err(|e| say(&e))??,
            false => vec![],
        };
        match same_label(c, &texts) {
            true => Ok(()),
            false => Err(format!("\"{}\" is no longer where it was read from the picture, so read again", c.seen.name)),
        }
    }

    /// A screen point for a target.
    fn point(&mut self, window: u64, read: Option<u64>, target: &Target) -> Result<[i32; 2], String> {
        match target {
            Target::Point { shot, x, y } => {
                let p = self.shots.iter().find(|p| p.id == *shot).ok_or("that picture is too old, take a new one")?;
                p.still_true(self.came)?;
                if *x < 0 || *y < 0 || *x as u32 >= p.size[0] || *y as u32 >= p.size[1] {
                    return Err("that point is outside the picture".into());
                }
                Ok(shot::to_screen(p.source, p.size, *x, *y))
            }
            Target::Number(n) => {
                let c = self.numbered(window, read, *n)?.clone();
                if c.picture {
                    self.still_shows(window, &c)?;
                    return Ok(centre(&c));
                }
                // Where it is now: a list may have loaded again since the reading.
                let place = self.place(window, &c);
                Ok(centre(&self.reader.find(window, &place, READ_LIMIT).map_err(|e| say(&e))?))
            }
            Target::Control { kind, name } => {
                Ok(centre(&self.reader.find(window, &Place::named(*kind, name), READ_LIMIT).map_err(|e| say(&e))?))
            }
            Target::Nothing => Err("this needs a target".into()),
        }
    }

    /// Turns the App's target and action into where Hands acts and what it does.
    pub(super) fn resolve(
        &mut self,
        window: u64,
        read: Option<u64>,
        target: &Target,
        act: Act,
    ) -> Result<(Where, Action), String> {
        // Finding a target reads the window: not with "Nothing" (review 8b, ranked #2).
        if *target != Target::Nothing {
            self.see()?;
        }
        Ok(match act {
            Act::Do(action @ (Action::Window(_) | Action::Rename { .. })) => (Where::Window, action),
            Act::Do(action) => {
                let at = match target {
                    // Text read from a picture can only be clicked; pressing it is a click.
                    Target::Number(n) if self.numbered(window, read, *n)?.picture => {
                        if action != Action::Press {
                            return Err("that text was read from a picture of the window, so it can only be clicked".into());
                        }
                        let at = self.point(window, read, target)?;
                        return Ok((Where::Point(at), Action::Click { at, button: Button::Left, times: 1 }));
                    }
                    Target::Number(n) => Where::Control(self.place(window, self.numbered(window, read, *n)?)),
                    Target::Control { kind, name } => Where::Control(Place::named(*kind, name)),
                    Target::Point { .. } => Where::Point(self.point(window, read, target)?),
                    Target::Nothing => Where::Focus,
                };
                (at, action)
            }
            Act::Type(text) => match target {
                Target::Nothing => (Where::Focus, Action::Type(text)),
                _ => return Err("typing goes to the control with the focus; click it first".into()),
            },
            Act::Click { button, times } => {
                let at = self.point(window, read, target)?;
                (Where::Point(at), Action::Click { at, button, times })
            }
            Act::Hover => {
                let at = self.point(window, read, target)?;
                (Where::Point(at), Action::Hover { at })
            }
            Act::Wheel { clicks } => {
                let at = self.point(window, read, target)?;
                (Where::Point(at), Action::Wheel { at, clicks })
            }
            Act::Copy { .. } => return Err("a copy is read before it is written".into()),
            Act::Drag { to } => {
                let (from, to) = (self.point(window, read, target)?, self.point(window, read, &to)?);
                (Where::Point(from), Action::Drag { from, to })
            }
        })
    }
}

/// The one control with exactly this name; a part of a name ("Save" in "Save As") or two of it is none (review 8b).
pub(super) fn one_named<'a>(all: &'a [Control], name: &str) -> Option<&'a Control> {
    let mut it = all.iter().filter(|c| c.seen.name.trim().to_lowercase() == name.trim().to_lowercase());
    it.next().filter(|_| it.next().is_none())
}

/// The fresh reading shows the whole label, never more ("Save As" is not "Save"), in the same box: each
/// box's centre lies inside the other (review 8b).
fn same_label(c: &Control, texts: &[crate::ocr::Text]) -> bool {
    let a = [c.area.left, c.area.top, c.area.right, c.area.bottom];
    let mid = |r: &[i32; 4]| [(r[0] + r[2]) / 2, (r[1] + r[3]) / 2];
    let inside = |p: [i32; 2], r: &[i32; 4]| (r[0]..=r[2]).contains(&p[0]) && (r[1]..=r[3]).contains(&p[1]);
    let name = c.seen.name.trim().to_lowercase();
    texts.iter().any(|t| t.text.trim().to_lowercase() == name && inside(mid(&t.area), &a) && inside(mid(&a), &t.area))
}

/// r40b: a browser (Chromium) whose window started behind others takes itself for hidden, also once it stands in front: it
/// draws no page and describes none, until it hears of a move of its window. This tells it of one; nothing moves.
fn look_again(window: u64) {
    use windows::Win32::UI::Accessibility::NotifyWinEvent;
    use windows::Win32::UI::WindowsAndMessaging::{EVENT_OBJECT_LOCATIONCHANGE, OBJID_WINDOW};
    unsafe { NotifyWinEvent(EVENT_OBJECT_LOCATIONCHANGE, HWND(window as *mut _), OBJID_WINDOW.0, 0) };
}

/// r42: a page that was waited for and still shows nothing is said to be so, or its emptiness reads as an answer.
const EMPTY: &str = "The page in this browser window shows nothing I can read yet, so what is on it is not known. It may still be loading: read again";

/// False only for a browser's window (Chromium) that shows no page, or a page with nothing named in it yet.
fn page_shown(controls: &[crate::reader::Control]) -> bool {
    use sc_core::step::Kind;
    if !controls.first().is_some_and(|c| c.seen.window_class.starts_with("Chrome_WidgetWin")) {
        return true;
    }
    controls.iter().filter(|c| c.seen.kind == Kind::Document).any(|d| {
        let (p, own) = (&d.area, d.seen.name.trim());
        controls.iter().any(|c| {
            let (a, name) = (&c.area, c.seen.name.trim());
            let inside = a.left >= p.left && a.top >= p.top && a.right <= p.right && a.bottom <= p.bottom;
            inside && !name.is_empty() && name != own && a.right > a.left && c.seen.kind != Kind::Document
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// r39zg: the price of a page just opened was not found: the first reading held Edge's own buttons only.
    #[test]
    fn a_browser_with_no_page_yet_is_read_again() {
        use sc_core::step::Kind;
        let c = |kind, name: &str, area: [i32; 4], class: &str| {
            let mut c = crate::ocr::controls(0, vec![crate::ocr::Text { text: "x".into(), area }], &[]).remove(0);
            (c.seen.kind, c.seen.name, c.seen.window_class) = (kind, name.into(), class.into());
            c
        };
        let edge = "Chrome_WidgetWin_1";
        let mut all = vec![c(Kind::Button, "Refresh", [60, 60, 90, 90], edge)];
        assert!(!page_shown(&all), "no page at all");
        all.push(c(Kind::Document, "Pebble Shop", [20, 100, 900, 900], edge));
        assert!(!page_shown(&all), "an empty page");
        all.push(c(Kind::ListItem, "Blue kettle", [60, 200, 300, 230], edge));
        assert!(page_shown(&all));
        assert!(page_shown(&[c(Kind::Button, "Save", [0, 0, 9, 9], "Notepad")]), "no browser");
    }

    /// r42: numbers read in a window that closed never act in a new window with the same number.
    #[test]
    fn a_reused_window_number_forgets_what_was_read() {
        let (tx, _rx) = std::sync::mpsc::channel();
        let mut h = Hands::new(Arc::new(Stop::default()), tx);
        // A window of this test, never shown.
        use windows::{Win32::UI::WindowsAndMessaging::*, core::w};
        let own = unsafe {
            CreateWindowExW(Default::default(), w!("STATIC"), w!(""), WS_OVERLAPPED, 0, 0, 9, 9, None, None, None, None)
        };
        let window = own.unwrap().0 as u64;
        let now = identity(window).unwrap();
        for (owner, kept) in [(now, true), ((now.0, now.1, now.2 + 1), false)] {
            h.given.insert(window, owner);
            h.reads.insert(window, (5, vec![], h.came));
            h.waited.insert((window, true));
            h.forget_gone();
            assert_eq!((h.reads.contains_key(&window), h.waited.contains(&(window, true))), (kept, kept));
        }
    }

    /// Review 8b: the OCR recheck wants the whole label in the same box; "Save As" there is not "Save".
    #[test]
    fn ocr_recheck_wants_the_whole_label_in_the_same_box() {
        let t = |text: &str, area: [i32; 4]| crate::ocr::Text { text: text.into(), area };
        let c = crate::ocr::controls(0, vec![t("Save", [100, 10, 140, 30])], &[]).remove(0);
        assert!(same_label(&c, &[t("save", [101, 11, 141, 29])]));
        assert!(!same_label(&c, &[t("Save As", [100, 10, 190, 30])]), "a longer label");
        assert!(!same_label(&c, &[t("Save", [150, 10, 190, 30])]), "a box beside it");
        assert!(!same_label(&c, &[t("Unsaved", [95, 10, 150, 30])]));
        // "click save" never clicks the only "Save As", nor one of two "Save".
        let all = crate::ocr::controls(0, vec![t("Save As", [0, 0, 9, 9])], &[]);
        assert!(one_named(&all, "save").is_none());
        let two = crate::ocr::controls(0, vec![t("Save", [0, 0, 9, 9]), t("save", [20, 0, 29, 9])], &[]);
        assert!(one_named(&two, "save").is_none() && one_named(&two[..1], "save").is_some());
    }

    /// Review 15, #3: a Find with no match keeps the reading in force, so its numbers still work.
    #[test]
    fn a_find_with_no_match_keeps_the_reading() {
        let (tx, _rx) = std::sync::mpsc::channel();
        let mut h = Hands::new(Arc::new(Stop::default()), tx);
        let w = 0xDEAD_0000 + std::process::id() as u64;
        h.read_count = 5;
        h.reads.insert(w, (5, vec![], h.came));
        match h.found(w, vec![], false) {
            Ok(Reply::Found { read: 5, matches, more: false, .. }) => assert!(matches.is_empty()),
            r => panic!("{r:?}"),
        }
        assert_eq!(h.reads[&w].0, 5);
    }

    /// Review 13, #6: Find scrolls only in Act mode and only while no Stop came since it was asked.
    #[test]
    fn find_scrolls_only_with_a_current_ticket() {
        let (tx, _rx) = std::sync::mpsc::channel();
        let mut h = Hands::new(Arc::new(Stop::default()), tx);
        h.settings.mode = Mode::Act;
        assert!(h.scroll_ticket().is_some_and(|(s, t)| s.allows(t)));
        h.stop.stop();
        assert!(h.scroll_ticket().is_none(), "stopped");
        h.stop.resume();
        assert!(h.scroll_ticket().is_none(), "asked before the Stop, even after Resume");
        h.came = h.stop.generation();
        let (s, t) = h.scroll_ticket().unwrap();
        h.stop.stop();
        assert!(!s.allows(t), "a Stop during the search ends the right to scroll");
        h.stop.resume();
        h.came = h.stop.generation();
        h.settings.mode = Mode::Ask;
        assert!(h.scroll_ticket().is_none(), "only Act mode scrolls");
    }
}
