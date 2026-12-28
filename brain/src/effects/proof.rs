//! Whether Hands proved each effect: what counts as proof, what is still missing, and what was
//! done, said from Hands' answers.

use super::*;

impl Effect {
    /// Proven by the steps Hands answered for, or by the window as it is now.
    pub fn proven(&self, did: &[Did], screen: &[Item]) -> bool {
        self.proven_since(&[], did, screen)
    }

    /// As `proven`, knowing the window as it was before the task (`before`): an append keeps what was there.
    pub fn proven_since(&self, before: &[Item], did: &[Did], screen: &[Item]) -> bool {
        let lines: Vec<&str> = match self {
            Effect::Append { text } => vec![text],
            _ => vec![],
        };
        let marks = (&vec![false; did.len()][..], &vec![false; screen.len()][..]);
        self.proof(before, did, screen, marks, (&lines, 0), std::slice::from_ref(self)).is_some()
    }

    /// The journal steps and screen items that prove it, among those no earlier effect took (review 8b, 7.8).
    /// The final screen decides what it shows, so a success later undone does not count; the journal speaks only
    /// for what is out of sight. `lines`: every line the request adds, in order; this effect is line `k`.
    fn proof(
        &self,
        before: &[Item],
        did: &[Did],
        screen: &[Item],
        (td, ts): (&[bool], &[bool]),
        (lines, k): (&[&str], usize),
        asked: &[Effect],
    ) -> Option<Pieces> {
        let e = Evidence { did, screen, td, ts, asked };
        match self {
            Effect::Write { field: None, text } => e.write_anywhere(text),
            Effect::Write { field: Some(f), text } => e.write_named(f, text),
            Effect::Choose { field, option } => e.choose(field, option),
            Effect::Switch { name, on } => e.switch(name, *on),
            // A press of its own: two asked need two done (review 8, B11).
            Effect::Press { name } => {
                e.first_step(|d| (pressed(&d.action) || matches!(d.action, Act::Do(Action::Keys(_)))) && calls(&d.on, name))
            }
            Effect::Append { text } => e.append(text, before, lines, k),
            Effect::Rename { from, to } => e.rename(from, to),
            // Hands checked it on disk.
            Effect::File(op) => e.first_step(|d| sure(d) && matches!(&d.action, Act::Do(Action::File(o)) if o == op)),
            Effect::Result { verb } if verb == "save" || verb == "print" => e.saved(verb),
            Effect::Result { verb } => e
                .first_step(|d| d.proof >= Proof::ScreenChanged && pressed(&d.action) && calls(&d.on, verb))
                .or_else(|| (verb == "send").then(|| e.entered())?),
        }
    }
}

/// What may prove an effect: Hands' journal and the final screen, and which of them earlier effects took.
#[derive(Clone, Copy)]
struct Evidence<'a> {
    did: &'a [Did],
    screen: &'a [Item],
    /// Journal steps an earlier effect took.
    td: &'a [bool],
    /// Screen items an earlier effect took.
    ts: &'a [bool],
    /// Every effect of the request.
    asked: &'a [Effect],
}

fn has(t: &str, want: &str) -> bool {
    norm(t).contains(&norm(want))
}

fn sure(d: &Did) -> bool {
    d.proof >= Proof::ResultChecked
}

impl Evidence<'_> {
    /// Only pieces no earlier effect took.
    fn fresh(&self, p: Pieces) -> Option<Pieces> {
        (!p.0.iter().any(|&i| self.td[i]) && !p.1.iter().any(|&j| self.ts[j])).then_some(p)
    }

    fn step(&self, i: Option<usize>) -> Option<Pieces> {
        i.map(|i| (vec![i], vec![])).and_then(|p| self.fresh(p))
    }

    /// Enter in the message box that was written in, and Hands saw the message go.
    fn entered(&self) -> Option<Pieces> {
        let wrote = |a: &Act| matches!(a, Act::Do(Action::SetText(_) | Action::Append(_)));
        (0..self.did.len())
            .find(|&i| {
                let d = &self.did[i];
                let written = || self.did[..i].iter().any(|w| wrote(&w.action) && w.on == d.on);
                !self.td[i] && self.sends_by_enter(d) && written()
            })
            .map(|i| (vec![i], vec![]))
    }

    /// Enter in a message box, and Hands saw what stood there go.
    fn sends_by_enter(&self, d: &Did) -> bool {
        let enter = |a: &Act| matches!(a, Act::Do(Action::Keys(k)) if ["enter", "return", "ctrl+enter"].contains(&k.trim().to_lowercase().as_str()));
        sure(d) && enter(&d.action) && crate::planner::whose(&d.on).is_some()
    }

    /// What step `i` wrote is gone from its box because our own Enter there sent it.
    fn sent_off(&self, i: usize) -> bool {
        self.did[i + 1..].iter().any(|d| d.on == self.did[i].on && self.sends_by_enter(d))
    }

    fn first_step(&self, f: impl Fn(&Did) -> bool) -> Option<Pieces> {
        (0..self.did.len()).find(|&i| !self.td[i] && f(&self.did[i])).map(|i| (vec![i], vec![]))
    }

    fn first_item(&self, f: impl Fn(&Item) -> bool) -> Option<Pieces> {
        (0..self.screen.len()).find(|&j| !self.ts[j] && f(&self.screen[j])).map(|j| (vec![], vec![j]))
    }

    fn items(&self, f: impl Fn(&Item) -> bool) -> Vec<usize> {
        (0..self.screen.len()).filter(|&j| f(&self.screen[j])).collect()
    }

    fn last(&self, f: impl Fn(&Did) -> bool) -> Option<usize> {
        self.did.iter().rposition(f)
    }

    /// On screen, a box showing the words; a checked write only while its box is out of sight, or empty as our Enter sent
    /// it, and nothing was written to that box after it.
    fn write_anywhere(&self, text: &str) -> Option<Pieces> {
        let Evidence { did, screen, td, .. } = *self;
        self.first_item(|c| c.value.as_deref().is_some_and(|v| has(v, text))).or_else(|| {
            let shown = |n: &str| screen.iter().any(|c| c.value.is_some() && norm(&c.name) == norm(n));
            (0..did.len())
                .find(|&i| {
                    let d = &did[i];
                    !td[i]
                        && sure(d)
                        && writes(&d.action)
                        && written(&d.action).is_some_and(|t| has(t, text))
                        && (!shown(&d.on) || self.sent_off(i))
                        && !did[i + 1..].iter().any(|l| writes(&l.action) && norm(&l.on) == norm(&d.on))
                })
                .map(|i| (vec![i], vec![]))
        })
    }

    /// Checked together with the others on the final screen (review 7, #4): the named box holds exactly
    /// these words now, and the last write to it was them.
    fn write_named(&self, f: &str, text: &str) -> Option<Pieces> {
        self.write_as(f, text).or_else(|| self.write_described(f, text))
    }

    /// "my address from my notes" says where the text comes from: when the box does not hold those very words, it
    /// holds what our checked step wrote there, in the one box of that name (r32l).
    fn write_described(&self, f: &str, text: &str) -> Option<Pieces> {
        if !described(text) && !to_make(text) {
            return None;
        }
        let Evidence { did, screen, .. } = *self;
        let calling = self.items(|c| boxes(c.kind) && calls(&c.name, f));
        let exact: Vec<usize> = calling.iter().copied().filter(|&j| norm(&screen[j].name) == norm(f)).collect();
        let i = self.last(|d| writes(&d.action) && calls(&d.on, f)).filter(|&i| sure(&did[i]))?;
        let w = written(&did[i].action)?;
        // Most of the very words, but not all: they were the text, and it was changed.
        let (said, own) = (norm(text), norm(w));
        let kept = said.split(' ').filter(|x| own.split(' ').any(|o| o == *x)).count();
        if kept * 2 > said.split(' ').count() {
            return None;
        }
        match (exact.as_slice(), calling.as_slice()) {
            ([b], _) | ([], [b]) => {
                screen[*b].value.as_deref().filter(|v| same(v, w)).and_then(|_| self.fresh((vec![i], vec![*b])))
            }
            ([], []) => self.step(Some(i)),
            // Two boxes of that name, or parts of one value: which holds it cannot be told.
            _ => None,
        }
    }

    /// The named box holds exactly these words.
    fn write_as(&self, f: &str, text: &str) -> Option<Pieces> {
        let Evidence { did, screen, asked, .. } = *self;
        let calling = self.items(|c| boxes(c.kind) && calls(&c.name, f));
        let exact: Vec<usize> = calling.iter().copied().filter(|&j| norm(&screen[j].name) == norm(f)).collect();
        let by_journal = self
            .last(|d| writes(&d.action) && calls(&d.on, f))
            .filter(|&i| sure(&did[i]) && written(&did[i].action).is_some_and(|t| same(t, text)));
        match (exact.as_slice(), calling.as_slice()) {
            // Two boxes with this very name: which one holds it cannot be told.
            ([_, _, ..], _) => None,
            // A date field that reads empty while its parts hold the date (r20): the last write to it
            // result-checked, and every word in its parts on screen, a month as its number.
            ([b], [_, _, ..]) if screen[*b].value.as_deref().is_some_and(|v| v.trim().is_empty()) => {
                const MONTHS: [&str; 12] = [
                    "january",
                    "february",
                    "march",
                    "april",
                    "may",
                    "june",
                    "july",
                    "august",
                    "september",
                    "october",
                    "november",
                    "december",
                ];
                let got: Vec<String> = calling.iter().filter_map(|&j| screen[j].value.as_deref()).map(norm).collect();
                let got: Vec<&str> = got.iter().flat_map(|g| g.split(' ')).collect();
                let month = |w: &str| MONTHS.iter().position(|m| *m == w).map(|i| i as u32 + 1);
                let all = norm(text)
                    .split(' ')
                    .all(|w| got.contains(&w) || month(w).is_some_and(|m| got.iter().any(|g| g.parse() == Ok(m))));
                by_journal.filter(|_| all).and_then(|i| self.fresh((vec![i], calling.clone())))
            }
            ([b], _) | ([], [b]) => match &screen[*b].value {
                // A message box emptied by a later press the person asked for, which is proven too ("type Hi in
                // Message, press Send") (r32l), or by our Enter in it.
                Some(v)
                    if v.trim().is_empty()
                        && by_journal.is_some_and(|i| {
                            self.sent_off(i) || did[i + 1..].iter().any(|d| asked.iter().any(|e| e.sends(d)))
                        }) =>
                {
                    self.step(by_journal)
                }
                // The items of a drop-down are its own: "high" is its High.
                Some(v) if screen[*b].kind == Kind::ComboBox => self.fresh((vec![], vec![*b])).filter(|_| norm(v) == norm(text)),
                Some(v) => self.fresh((vec![], vec![*b])).filter(|_| same(v, text)),
                None => self.step(by_journal),
            },
            ([], []) => self.step(by_journal),
            // Several boxes that are parts of one value ("Day Birthday", "Month Birthday"): every word of it.
            // A checked write counts only when no part shows a value, or for a part that shows none.
            ([], parts) => {
                let any_shown = parts.iter().any(|&j| screen[j].value.is_some());
                let blank = |n: &str| parts.iter().any(|&j| screen[j].value.is_none() && norm(&screen[j].name) == norm(n));
                let ws: Vec<usize> = (0..did.len())
                    .filter(|&i| {
                        let d = &did[i];
                        sure(d) && calls(&d.on, f) && written(&d.action).is_some() && (!any_shown || blank(&d.on))
                    })
                    .collect();
                let mut got: Vec<String> = parts.iter().filter_map(|&j| screen[j].value.as_deref()).map(norm).collect();
                got.extend(ws.iter().filter_map(|&i| written(&did[i].action)).map(norm));
                let got: Vec<&str> = got.iter().flat_map(|g| g.split(' ')).collect();
                norm(text).split(' ').all(|w| got.contains(&w)).then(|| (ws, parts.to_vec())).and_then(|p| self.fresh(p))
            }
        }
    }

    /// Seen chosen now; seen not chosen (the option off, its field holding another) is undone, whatever the
    /// journal says. Out of sight, the last step on the option or its field must be this choice.
    fn choose(&self, field: &Option<String>, option: &str) -> Option<Pieces> {
        let Evidence { did, screen, .. } = *self;
        let is_field = |n: &str| field.as_ref().is_some_and(|f| calls(n, f));
        let is = |v: &str| norm(v) == norm(option);
        // The named field, where it shows a value, decides alone, and only by the whole option: an option
        // selected elsewhere is not it (review 9, #8).
        let mut shown = self.items(|c| is_field(&c.name) && c.value.is_some());
        // "Country" is the field so named, where one is; "Billing Country" need not agree (review 9b).
        if let Some(f) = field
            && shown.iter().any(|&j| norm(&screen[j].name) == norm(f))
        {
            shown.retain(|&j| norm(&screen[j].name) == norm(f));
        }
        if !shown.is_empty() {
            let all = shown.iter().all(|&j| screen[j].value.as_deref().is_some_and(is));
            return all.then(|| (vec![], vec![shown[0]])).and_then(|p| self.fresh(p));
        }
        // A sort ("sort by Price") is proven by the Sort box alone: a pressed heading or link proves no order (r32l).
        if field.as_deref() == Some("Sort") {
            let w = self.last(|d| calls(&d.on, "Sort") && written(&d.action).is_some());
            return self.step(w.filter(|&i| sure(&did[i]) && written(&did[i].action).is_some_and(is)));
        }
        let chosen = |c: &Item| c.on == Some(true) && calls(&c.name, option);
        let other = |c: &Item| c.on == Some(false) && calls(&c.name, option);
        let picks = |d: &Did| {
            // A selection counts only as Hands confirmed it: unconfirmed is not chosen (review 13, #5).
            (d.proof >= Proof::ScreenChanged
                && pressed(&d.action)
                && calls(&d.on, option)
                && (d.action != Act::Do(Action::Select) || sure(d)))
                || (sure(d) && field.as_ref().is_none_or(|f| calls(&d.on, f)) && written(&d.action).is_some_and(is))
        };
        let touches = |d: &Did| {
            (calls(&d.on, option) && (pressed(&d.action) || d.action == Act::Do(Action::SetSwitch(false))))
                || (is_field(&d.on) && written(&d.action).is_some())
        };
        // Another row has this very option chosen and one has it not: only our own checked step tells whose it is.
        let twins = |j: usize| screen.iter().any(|c| c.on == Some(false) && c.kind == screen[j].kind && c.name == screen[j].name);
        if self.first_item(chosen).is_some_and(|p| p.1.iter().any(|&j| twins(j))) {
            return self.step(self.last(|d| touches(d) || picks(d)).filter(|&i| picks(&did[i])));
        }
        self.first_item(chosen).or_else(|| match screen.iter().any(other) {
            true => None,
            false => self.step(self.last(|d| touches(d) || picks(d)).filter(|&i| picks(&did[i]))),
        })
    }

    /// The switch as the final screen shows it; out of sight, the last turn of it (review 8, B12).
    fn switch(&self, name: &str, on: bool) -> Option<Pieces> {
        let Evidence { did, screen, .. } = *self;
        let seen = self.items(|c| calls(&c.name, name) && c.on.is_some());
        match seen.is_empty() {
            false => seen.iter().all(|&j| screen[j].on == Some(on)).then(|| (vec![], seen)).and_then(|p| self.fresh(p)),
            true => self.step(
                self.last(|d| (pressed(&d.action) || matches!(d.action, Act::Do(Action::SetSwitch(_)))) && calls(&d.on, name))
                    .filter(|&i| sure(&did[i]) && did[i].action == Act::Do(Action::SetSwitch(on))),
            ),
        }
    }

    /// The old text exactly, then each line added on its own line (review 7, #5 and 8, B13): the lines are
    /// the first ones asked, in the order asked, with nothing else after them (review 8b).
    /// shortcut: a line asked for that itself holds a line break never matches; none of the parser's do.
    fn append(&self, text: &str, before: &[Item], lines: &[&str], k: usize) -> Option<Pieces> {
        let screen = self.screen;
        let ends = |v: &str| v.replace("\r\n", "\n").replace(['\r', '\u{2029}'], "\n").trim_end().to_string();
        let fits = |c: &Item| {
            let v = ends(c.value.as_deref().unwrap_or(""));
            let old = before.iter().filter(|b| b.name == c.name && boxes(b.kind)).find_map(|b| b.value.as_deref());
            let old = ends(old.unwrap_or(""));
            v.strip_prefix(old.as_str()).is_some_and(|added| {
                let got: Vec<String> = added.split('\n').map(norm).filter(|l| !l.is_empty()).collect();
                (old.is_empty() || added.trim_start_matches(' ').starts_with('\n'))
                    && got.len() > k
                    && got.len() <= lines.len()
                    && got.iter().zip(lines).all(|(g, l)| *g == norm(l))
            })
        };
        let shown = self.items(|c| boxes(c.kind) && c.value.is_some());
        match shown.is_empty() {
            // Out of sight: only Hands' own append, which keeps the old text, is enough.
            true => self.first_step(|d| sure(d) && matches!(&d.action, Act::Do(Action::Append(a)) if has(a, text))),
            // The box holds every line together; which line this is was settled by `k`.
            false => shown.iter().any(|&j| fits(&screen[j])).then(|| (vec![], vec![])),
        }
    }

    /// The file asked for is gone and the new name is there: another file renamed is not it.
    fn rename(&self, from: &str, to: &str) -> Option<Pieces> {
        let screen = self.screen;
        let shown = |n: &str| screen.iter().any(|c| norm(&c.name) == norm(n));
        let renamed = |d: &Did| match &d.action {
            Act::Do(Action::Rename { from: f, to: t }) => norm(f) == norm(from) && norm(t) == norm(to),
            _ => false,
        };
        // Hands' file step saw the old name gone on disk; Explorer may not have redrawn its list yet (idea 4).
        let on_disk = |d: &Did| {
            matches!(&d.action, Act::Do(Action::File(FileOp::Rename { path, to: t }))
                if norm(&path.to_string_lossy()) == norm(from) && norm(t) == norm(to))
        };
        // Hands' own rename, checked on disk; a file of that name on screen may be another one (review 8, B13).
        self.first_step(|d| sure(d) && (on_disk(d) || (renamed(d) && !shown(from))))
    }

    /// r35k: a save, print or send that was pressed, proven or not: not done is the wrong word for it.
    fn pressed_for(&self, verb: &str) -> bool {
        let keys: &[&str] = match verb {
            "save" => &["ctrl+s"],
            "print" => &["ctrl+p"],
            "send" => &["enter", "ctrl+enter"],
            _ => &[],
        };
        self.did.iter().any(|d| {
            (pressed(&d.action) && calls(&d.on, verb))
                || matches!(&d.action, Act::Do(Action::Keys(k)) if keys.iter().any(|x| k.eq_ignore_ascii_case(x)))
        })
    }

    /// Save is seen saved and print is sent from the print window, and neither canceled after (review 7, #5).
    fn saved(&self, verb: &str) -> Option<Pieces> {
        let did = self.did;
        let keys = if verb == "save" { "ctrl+s" } else { "ctrl+p" };
        let cancel = |d: &Did| pressed(&d.action) && ["cancel", "close", "don't save"].iter().any(|c| calls(&d.on, c));
        let last = self.last(|d| {
            cancel(d)
                || (pressed(&d.action) && calls(&d.on, verb))
                || matches!(&d.action, Act::Do(Action::Keys(k)) if k.eq_ignore_ascii_case(keys))
        });
        // A changed screen is no print job (review 8, B13): only a result Hands checked counts.
        self.step(last.filter(|&i| !cancel(&did[i]) && sure(&did[i])))
    }
}

impl Effect {
    /// r35k: a save, print or send whose key or button was pressed, though Hands could not prove the result.
    pub fn tried(&self, did: &[Did]) -> bool {
        let e = Evidence { did, screen: &[], td: &[], ts: &[], asked: &[] };
        matches!(self, Effect::Result { verb } if e.pressed_for(verb))
    }

    /// What is still to do, in a few words: "press Save note". `private`: only the kind of step, no text, control,
    /// option or file name, so none reaches a receipt or the history (review 9 and 9b, #5).
    pub fn todo(&self, private: bool) -> String {
        if private {
            return match self {
                Effect::Write { .. } => "write your text".into(),
                Effect::Choose { .. } => "choose an option".into(),
                Effect::Switch { on, .. } => format!("turn a switch {}", if *on { "on" } else { "off" }),
                Effect::Press { .. } => "press a button".into(),
                Effect::Append { .. } => "add a line".into(),
                Effect::Rename { .. } | Effect::File(_) => "a file step".into(),
                Effect::Result { verb } => format!("{verb} it"),
            };
        }
        let q = |t: &str| format!("\"{}\"", t.chars().take(40).collect::<String>());
        match self {
            Effect::Write { field: Some(f), text } => format!("write {} in {f}", q(text)),
            Effect::Write { field: None, text } => format!("write {}", q(text)),
            Effect::Choose { option, .. } => format!("choose {option}"),
            Effect::Switch { name, on } => format!("turn {} {name}", if *on { "on" } else { "off" }),
            Effect::Press { name } => format!("press {name}"),
            Effect::Append { text } => format!("add the line {}", q(text)),
            Effect::Rename { from, to } => format!("rename {from} to {to}"),
            Effect::File(op) => op.said(),
            Effect::Result { verb } => format!("{verb} it"),
        }
    }
}

impl Effect {
    /// The words a sentence about this effect would use: its box, button, option or text.
    pub(crate) fn words(&self) -> Vec<&str> {
        match self {
            Effect::Write { field, text } => field.iter().map(String::as_str).chain([text.as_str()]).collect(),
            Effect::Choose { field, option } => field.iter().map(String::as_str).chain([option.as_str()]).collect(),
            Effect::Switch { name, .. } | Effect::Press { name } => vec![name],
            Effect::Append { text } => vec![text],
            Effect::Rename { from, to } => vec![from, to],
            Effect::File(_) => vec![],
            Effect::Result { verb } => vec![verb],
        }
    }
}

/// The sentence speaks of something the person asked for ("Call Sam is in the title."): only Hands' answers may.
pub fn about(effects: &[Effect], sentence: &str) -> bool {
    let l = sentence.to_lowercase();
    effects.iter().flat_map(Effect::words).any(|w| {
        let w = w.to_lowercase();
        // "Add to cart" is spoken of as "the cart"; one long word is enough.
        says(&l, &w) || w.split_whitespace().filter(|x| x.len() >= 4).any(|x| says(&l, x))
    })
}

/// The journal steps and screen items one effect's proof took.
pub type Pieces = (Vec<usize>, Vec<usize>);

/// The effects that have no proof yet, all judged together against the final screen.
/// `order`: the keys `order` gave for these effects; missing keys are 0, any order.
pub fn missing<'a>(effects: &'a [Effect], order: &[i32], before: &[Item], did: &[Did], screen: &[Item]) -> Vec<&'a Effect> {
    effects.iter().zip(ledger(effects, order, before, did, screen)).filter(|(_, p)| p.is_none()).map(|(e, _)| e).collect()
}

/// Each effect's proof, or None, all judged together against the final screen. Each journal step and screen item
/// proves one effect only, taken in request order (review 8b, 7.8). Where the request asks for an order, a step
/// proves an effect only after every step an earlier effect took: "A then B" done as B then A is not done (review 9,
/// #7), while "A and B" done as B then A is.
pub fn ledger(effects: &[Effect], order: &[i32], before: &[Item], did: &[Did], screen: &[Item]) -> Vec<Option<Pieces>> {
    let (mut td, mut ts) = (vec![false; did.len()], vec![false; screen.len()]);
    let key = |i: usize| order.get(i).copied().unwrap_or(0);
    let mut by: Vec<usize> = (0..effects.len()).collect();
    by.sort_by_key(|&i| key(i));
    // The lines in the order the steps run (review 11, #15), and each append's place among them.
    let (mut lines, mut line) = (vec![], vec![0; effects.len()]);
    for &i in &by {
        line[i] = lines.len();
        if let Effect::Append { text } = &effects[i] {
            lines.push(text.as_str());
        }
    }
    let mut out = vec![None; effects.len()];
    // The last step taken by the effects of earlier keys, and by those of this key so far.
    let (mut floor, mut last): (Option<usize>, Option<usize>) = (None, None);
    for (n, &i) in by.iter().enumerate() {
        if n > 0 && key(i) != key(by[n - 1]) {
            floor = floor.max(last);
            floor.into_iter().for_each(|m| td[..=m].fill(true));
        }
        let e = &effects[i];
        // When it was done: its last step, or for a proof the final screen gave, the last step on that control. Only
        // its own steps: a later press of the same name is another effect's (review 9b, #6).
        let when = |(ds, is): &Pieces| {
            let ws = e.words();
            let touch = |d: &Did| ws.iter().any(|w| calls(&d.on, w)) || is.iter().any(|&j| norm(&d.on) == norm(&screen[j].name));
            ds.iter().copied().max().or_else(|| did.iter().rposition(touch))
        };
        // A screen item no step touched was so already: the state asked for holds, whenever it came (review 9b).
        let late = |p: &Pieces| floor.is_none() || when(p) > floor || (p.0.is_empty() && !p.1.is_empty() && when(p).is_none());
        let p = e.proof(before, did, screen, (&td, &ts), (&lines, line[i]), effects).filter(late);
        if let Some(p) = &p {
            p.0.iter().for_each(|&d| td[d] = true);
            p.1.iter().for_each(|&j| ts[j] = true);
            last = last.max(when(p));
        }
        out[i] = p;
    }
    out
}

/// What really happened, from Hands' answers: "I wrote in Body and pressed Bold."
pub fn said(did: &[Did]) -> String {
    let mut words: Vec<String> = vec![];
    for w in did.iter().map(step_said) {
        if !words.contains(&w) {
            words.push(w);
        }
    }
    match words.as_slice() {
        [] => String::new(),
        [one] => format!("I {one}."),
        [rest @ .., last] => format!("I {} and {last}.", rest.join(", ")),
    }
}

/// One step Hands answered for, never its text: "pressed Save".
pub fn step_said(d: &Did) -> String {
    let on = if d.on.is_empty() { String::new() } else { format!(" {}", d.on) };
    let w = match &d.action {
        Act::Do(Action::SetText(_) | Action::Type(_)) | Act::Type(_) => format!("wrote in{on}"),
        Act::Do(Action::Append(_)) => format!("added a line to{on}"),
        Act::Do(Action::Rename { from, to }) => format!("renamed {from} to {to}"),
        Act::Do(Action::File(op)) => crate::files::did(op),
        Act::Do(Action::SetSwitch(true)) => format!("turned on{on}"),
        Act::Do(Action::SetSwitch(false)) => format!("turned off{on}"),
        Act::Do(Action::Select) => format!("selected{on}"),
        Act::Do(Action::Keys(k)) => format!("pressed {k}"),
        Act::Do(Action::Press) | Act::Click { .. } => format!("pressed{on}"),
        Act::Do(Action::Scroll { down }) => format!("scrolled {}", if *down { "down" } else { "up" }),
        Act::Do(Action::OpenApp { .. }) => format!("opened{on}"),
        Act::Do(Action::OpenLink { .. }) => "opened the link".into(),
        Act::Do(Action::HoldKeys { keys, .. }) => format!("held {keys}"),
        Act::Do(Action::HoldButton { .. }) => "held the mouse button".into(),
        Act::Do(Action::Window(w)) => format!("{} the window", format!("{w:?}").to_lowercase()),
        _ => format!("acted on{on}"),
    };
    w.trim().to_string()
}

impl Effect {
    /// A write whose box shows empty after a later press of ours: that press's name, for the reply (r32l).
    pub fn emptied_by(&self, did: &[Did], screen: &[Item]) -> Option<String> {
        let Effect::Write { field: Some(f), text } = self else { return None };
        let empty =
            screen.iter().any(|c| boxes(c.kind) && calls(&c.name, f) && c.value.as_deref().is_some_and(|v| v.trim().is_empty()));
        let i = did
            .iter()
            .rposition(|d| writes(&d.action) && calls(&d.on, f) && written(&d.action).is_some_and(|t| same(t, text)))?;
        did[i + 1..].iter().rev().find(|d| pressed(&d.action)).filter(|_| empty).map(|d| d.on.clone())
    }

    /// This step is the press this effect asks for, and proves it: a named press, or a send, submit or post.
    fn sends(&self, d: &Did) -> bool {
        match self {
            Effect::Press { name } => (pressed(&d.action) || matches!(d.action, Act::Do(Action::Keys(_)))) && calls(&d.on, name),
            Effect::Result { verb } if !matches!(verb.as_str(), "save" | "print") => {
                d.proof >= Proof::ScreenChanged && pressed(&d.action) && calls(&d.on, verb)
            }
            _ => false,
        }
    }
}

/// "a polite reply", "today's date", "the total", "20 percent of 500": what to write, not the words themselves. With a
/// verb it is a sentence, so a text: "the meeting is at 5".
pub fn to_make(text: &str) -> bool {
    const FIRST: [&str; 22] = [
        "a",
        "an",
        "some",
        "another",
        "something",
        "the",
        "this",
        "that",
        "these",
        "those",
        "what",
        "whatever",
        "which",
        "how",
        "all",
        "every",
        "each",
        "same",
        "today's",
        "tomorrow's",
        "yesterday's",
        "current",
    ];
    const VERBS: [&str; 20] = [
        "is", "are", "was", "were", "am", "be", "will", "has", "have", "had", "can", "could", "should", "would", "must", "do",
        "does", "did", "isn't", "i",
    ];
    // "write The end": a capital in the middle of an order starts the words themselves.
    if text.starts_with(char::is_uppercase) && !text.contains(|c: char| c.is_ascii_digit()) {
        return false;
    }
    let low = text.to_lowercase().replace('\u{2019}', "'");
    let sum = [" times ", " percent of ", "% of ", " plus ", " minus ", " divided by "].iter().any(|w| low.contains(w));
    // "a polite reply saying I will be late": only the words before "saying" name it.
    let head = [" saying ", " that ", " about ", " to ", " for ", " of ", " with ", " from "]
        .iter()
        .filter_map(|w| low.find(w))
        .min()
        .map_or(low.as_str(), |i| &low[..i]);
    let mut words = head.split_whitespace();
    let first = words.next().unwrap_or("");
    let asks = ["what", "whatever", "which", "how"].contains(&first);
    sum && low.contains(|c: char| c.is_ascii_digit()) || FIRST.contains(&first) && (asks || !words.any(|w| VERBS.contains(&w)))
}

/// Words that say where a text is, not the text: "my address from my notes", "my email from the signature", or a
/// possessive and one or two words that name a personal thing the person keeps ("my phone number"). "my bad", "my
/// dog is sick" and "your order is ready" are texts (r32l).
pub(super) fn described(text: &str) -> bool {
    const OWN: [&str; 6] = ["my", "your", "his", "her", "their", "our"];
    const KEPT: [&str; 12] = [
        "address",
        "email",
        "e-mail",
        "phone",
        "number",
        "name",
        "birthday",
        "postcode",
        "zip",
        "signature",
        "username",
        "website",
    ];
    let low = text.to_lowercase();
    let w: Vec<&str> = low.split_whitespace().collect();
    let Some((first, rest)) = w.split_first() else { return false };
    OWN.contains(first)
        && ((rest.len() >= 2 && rest.contains(&"from"))
            || ((1..=2).contains(&rest.len()) && rest.last().is_some_and(|l| KEPT.contains(&l.trim_matches(['.', ','])))))
}
