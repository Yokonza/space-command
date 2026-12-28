//! r38a: a follow-up to the last order: "do it again in sc notes", "now Dhaka in the other one, the city", "no, the
//! second one". The last order is kept as data (its window, controls and texts) and runs again with one thing
//! changed, as checked steps under Hands' rules like any other. Words not understood here go on to the AI.

use super::task::Running;
use super::*;
use crate::access::Origin;
use sc_core::protocol::Win;
use sc_core::rules::title_names;

/// The last order that was done.
#[derive(Debug, Clone)]
pub struct Last {
    window: u64,
    program: String,
    effects: Vec<Effect>,
    /// The window's controls before it.
    was: Vec<Item>,
    at: Instant,
}

#[derive(Debug, Clone, PartialEq)]
pub(super) enum Follow {
    /// The same steps, in the window named.
    Again(Option<String>),
    /// Another text, in the control named; None: "the other one".
    Text(String, Option<String>),
    /// The same step on another control of its kind.
    Nth(Pick),
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Pick {
    /// From 0.
    At(usize),
    Last,
    Next,
    Other,
}

const ORDINALS: [&str; 10] = ["first", "second", "third", "fourth", "fifth", "sixth", "seventh", "eighth", "ninth", "tenth"];
const OTHER: [&str; 4] = ["the other one", "the other box", "the other field", "the other"];

/// Another verb ("now search for cats in Chrome") is another order; a sentence ("now it's sunny in the city") is none.
#[rustfmt::skip]
const ORDERS: &[&str] = &[
    "open", "close", "search", "find", "go", "look", "press", "click", "read", "play", "move", "copy", "make", "delete",
    "save", "undo", "what", "show", "tick", "untick", "choose", "select", "pick", "set", "turn", "add", "rename", "send",
    "scroll", "switch", "create", "use", "do",
    // r39g
    "fill", "enter", "insert", "paste", "clear", "empty", "erase", "remove", "replace", "change", "fix", "correct", "check",
    "double", "right", "remind", "tell", "ask", "say", "translate", "start", "stop", "run", "call", "email", "message",
    "wait", "keep", "leave", "highlight", "sort", "print", "download", "playing", "put", "write", "type",
    "i", "i'm", "it", "it's", "its", "we", "you", "he", "she", "they", "there", "is", "are", "was", "can", "could", "will",
    "would", "who", "where", "when", "why", "how", "don't",
];
/// Words of a time, without their "s".
const TIMES: [&str; 20] = [
    "second",
    "minute",
    "hour",
    "day",
    "week",
    "month",
    "morning",
    "afternoon",
    "evening",
    "night",
    "tonight",
    "tomorrow",
    "monday",
    "tuesday",
    "wednesday",
    "thursday",
    "friday",
    "saturday",
    "sunday",
    "noon",
];
/// A text this long was read only in part (`VALUE_MAX` in Hands).
pub(super) const PART: usize = 4000;

/// `s` without the first of `leads` it starts with (any case).
fn cut<'a>(s: &'a str, leads: &[&str]) -> Option<&'a str> {
    leads.iter().find_map(|l| sc_core::text::after(s, l))
}

/// What the words change of the last order. None: they are an order of their own, or not understood.
pub(super) fn follow(request: &str) -> Option<Follow> {
    let mut r = request.trim().trim_end_matches(['.', '!', '?']).trim();
    // r39l: "same thing in sc notes please", "now do that for sc notes as well".
    while let Some(x) = [" please", " as well", " too", " also"].iter().find_map(|e| r.strip_suffix(e)) {
        r = x.trim_end_matches([',', ' ']);
    }
    // "no, not that, the second one", "now", "and": said before the change.
    let mut t = r;
    let mut led = false;
    while let Some(x) = cut(
        t,
        &[
            "no ",
            "no, ",
            "sorry ",
            "sorry, ",
            "now ",
            "and ",
            "then ",
            "ok ",
            "okay ",
            "not that one, ",
            "not that, ",
            "i meant ",
        ],
    ) {
        (t, led) = (x.trim_start(), true);
    }
    for a in [
        "do it again",
        "do that again",
        "do the same thing",
        "do the same",
        "the same thing",
        "the same",
        "same thing",
        "same",
        "again",
        "repeat that",
        "repeat it",
        "do that",
        "do this",
    ] {
        let Some(at) = sc_core::text::after(t, a) else { continue };
        if at.is_empty() {
            return Some(Follow::Again(None));
        }
        // "do it again in sc notes": a place, and nothing after it that is a change of its own.
        let name = cut(at, &[" in ", " on ", " for "])?.trim();
        if name.starts_with(|c: char| c.is_ascii_digit()) {
            return None;
        }
        // r39g: "in 5 minutes", "on monday": a time is no window.
        let time = name.to_lowercase().split_whitespace().any(|w| TIMES.contains(&w.trim_end_matches('s')));
        let plain = !time && !name.contains([',', '\'', '"']) && name.split_whitespace().count() <= 5;
        return plain.then(|| Follow::Again(Some(sc_core::text::after(name, "the ").unwrap_or(name).into())));
    }
    if let Some(one) = cut(t, &["the "]).and_then(|x| x.strip_suffix(" one").or(x.strip_suffix(" One"))) {
        let one = one.to_lowercase();
        let pick = match one.as_str() {
            "last" => Pick::Last,
            "next" => Pick::Next,
            "other" => Pick::Other,
            o => Pick::At(ORDINALS.iter().position(|x| *x == o)?),
        };
        return Some(Follow::Nth(pick));
    }
    // "now Dhaka in the other one, the city", "now 45 in Age": a text and a box, with no verb of its own.
    let verb = cut(t, &["put ", "write ", "type "]);
    let t2 = verb.unwrap_or(t);
    let (text, place) = t2.rsplit_once(" in ").filter(|(_, p)| !p.trim().is_empty())?;
    let text = text.trim().trim_matches(['\'', '"']);
    let pl = place.trim().to_ascii_lowercase();
    let other = OTHER.iter().find(|o| pl == **o || pl.strip_prefix(**o).is_some_and(|x| x.starts_with(',')));
    let own = |s: &str| {
        let s = ["the ", "box ", "field "].iter().fold(s.trim(), |s, w| sc_core::text::after(s, w).unwrap_or(s));
        let s = s.strip_suffix(" box").or(s.strip_suffix(" field")).unwrap_or(s).trim();
        (!s.is_empty() && !s.contains(',') && s.split(' ').count() <= 4).then(|| s.to_string())
    };
    let field = match other {
        Some(o) if pl.len() == o.len() => None,
        Some(o) => Some(own(&place.trim()[o.len() + 1..])?),
        // Without "the other one" only a bare "now X in Y": a verb makes it an order of its own.
        None if led && verb.is_none() && !place.contains(',') => Some(own(place)?),
        None => return None,
    };
    let first = text.split_whitespace().next()?.to_lowercase();
    // r39g: "put it in the other one": what "it" is, only the AI knows.
    let vague = ["it", "this", "that", "them", "these", "those", "same", "the same", "this one", "that one", "the same thing"];
    let own_order = ORDERS.contains(&first.as_str()) || vague.contains(&text.to_lowercase().as_str());
    (text.split_whitespace().count() <= 12 && !own_order).then(|| Follow::Text(text.into(), field))
}

fn is_box(c: &Item) -> bool {
    matches!(c.kind, Kind::Edit | Kind::Document) && c.enabled && !c.password && !c.name.trim().is_empty()
}

/// The control's name an effect is about.
fn about(e: &Effect) -> Option<&str> {
    match e {
        Effect::Write { field, .. } => field.as_deref(),
        Effect::Choose { option, .. } => Some(option),
        Effect::Switch { name, .. } | Effect::Press { name } => Some(name),
        _ => None,
    }
}

/// The last order with that one thing changed, for the controls there now. Err(Some): one short question; Err(None):
/// it does not fit the last order.
fn changed(last: &Last, f: &Follow, now: &[Item]) -> Result<Vec<Effect>, Option<String>> {
    match f {
        Follow::Again(_) => Ok(last.effects.clone()),
        Follow::Text(text, field) => {
            let [Effect::Write { field: old, .. }] = last.effects.as_slice() else { return Err(None) };
            let field = match field {
                Some(f) => f.clone(),
                None => {
                    let old = old.as_deref().ok_or(None)?.to_lowercase();
                    let names: Vec<&str> =
                        now.iter().filter(|c| is_box(c) && c.name.trim().to_lowercase() != old).map(|c| c.name.trim()).collect();
                    match names.as_slice() {
                        [] => return Err(None),
                        [one] => one.to_string(),
                        many => {
                            return Err(Some(format!(
                                "Which box: {}?",
                                many.iter().take(6).copied().collect::<Vec<_>>().join(", ")
                            )));
                        }
                    }
                }
            };
            Ok(vec![Effect::Write { field: Some(field), text: text.clone() }])
        }
        Follow::Nth(pick) => {
            let [e] = last.effects.as_slice() else { return Err(None) };
            let name = about(e).ok_or(None)?.to_string();
            let fits = |c: &Item| match e {
                Effect::Write { .. } => is_box(c),
                Effect::Switch { .. } => c.kind == Kind::CheckBox,
                Effect::Choose { .. } => matches!(c.kind, Kind::RadioButton | Kind::ListItem | Kind::Tab),
                // "The second button" of a whole window is a guess: only the AI may say which is meant.
                _ => false,
            };
            let mut all: Vec<&Item> = now.iter().filter(|c| c.enabled && fits(c)).collect();
            let at = all.iter().position(|c| c.name.trim().eq_ignore_ascii_case(&name)).ok_or(None)?;
            // Of its own kind: a row is not one of the tabs.
            let kind = all[at].kind;
            all.retain(|c| c.kind == kind || matches!(e, Effect::Write { .. }));
            let at = all.iter().position(|c| c.name.trim().eq_ignore_ascii_case(&name)).ok_or(None)?;
            let to = match pick {
                Pick::At(n) => *n,
                Pick::Last => all.len() - 1,
                Pick::Next => at + 1,
                Pick::Other if all.len() == 2 => 1 - at,
                Pick::Other => {
                    let names: Vec<&str> =
                        all.iter().filter(|c| c.name.trim() != all[at].name.trim()).map(|c| c.name.trim()).collect();
                    return Err((2..=6).contains(&names.len()).then(|| format!("Which one: {}?", names.join(", "))));
                }
            };
            let new = all.get(to).filter(|_| to != at).ok_or(None)?.name.trim().to_string();
            // What the wrong one held comes back first; r39g: only while it still holds ours, never over the person's own.
            let ours = |c: &Item| match e {
                Effect::Write { text, .. } => c.value.as_deref().is_some_and(|v| v.trim() == text.trim()),
                Effect::Switch { on, .. } => c.on == Some(*on),
                _ => false,
            };
            let ours = ours(all[at]);
            let was = last.was.iter().find(|c| c.kind == all[at].kind && c.name.trim().eq_ignore_ascii_case(&name));
            let was = was.filter(|_| ours);
            if was.and_then(|c| c.value.as_ref()).is_some_and(|v| v.chars().count() >= PART) {
                return Err(None);
            }
            Ok(match e {
                Effect::Write { text, .. } => {
                    let back = was.and_then(|c| c.value.clone()).filter(|v| v != text);
                    let back = back.map(|text| Effect::Write { field: Some(name), text });
                    back.into_iter().chain([Effect::Write { field: Some(new), text: text.clone() }]).collect()
                }
                Effect::Switch { on, .. } => {
                    let back = was.and_then(|c| c.on).filter(|v| v != on).map(|on| Effect::Switch { name, on });
                    back.into_iter().chain([Effect::Switch { name: new, on: *on }]).collect()
                }
                _ => vec![Effect::Choose { field: None, option: new }],
            })
        }
    }
}

/// The person's words that "do it again" may repeat. Not "undo that": after it "again" means the order undone, or one
/// undo more, and only the AI may say which. Nor "make this shorter": nothing is marked any more, so all of the box
/// would be changed.
pub(super) fn repeatable(origin: Origin, words: &str) -> Option<String> {
    let w = words.trim().trim_end_matches(['.', '!', '?']).to_lowercase();
    let back = w.contains("undo") || w.starts_with("revert") || w.ends_with(" back") && !w.ends_with("go back");
    (origin == Origin::Person && !back && super::marked::asked(words).is_none()).then(|| words.into())
}

impl Planner {
    /// r39k: "do it again" is the person's own order, so it is heard as the words it repeats. Gives the request, what it
    /// changes of the last order, and those words when that order's steps are kept.
    pub(super) fn repeated(&self, request: &str) -> (String, Option<Follow>, Option<String>) {
        let f = follow(request);
        let mut h = self.history.lock().expect("history");
        let words = h.last_words.take().filter(|(_, at)| self.origin == Origin::Person && at.elapsed() < History::QUIET);
        match (&f, words) {
            // Its steps are kept: they run in its window, or in the one named, and nowhere else (`follow_up`).
            (Some(Follow::Again(_)), Some((w, _))) if h.last_order.is_some() => (request.into(), f, Some(w)),
            (Some(Follow::Again(None)), Some((w, _))) => (w, None, None),
            (Some(Follow::Again(Some(name))), Some((w, _))) => (format!("{w} in {name}"), None, None),
            _ => (request.into(), f, None),
        }
    }

    /// A follow-up's window, before the request is taken for an order of its own. Some(true): it is one.
    pub(super) async fn follow_up(&self, run: &mut Running<'_>, held: &mut Option<String>) -> bool {
        if self.mode != Mode::Act || self.origin != Origin::Person || run.blind {
            return false;
        }
        let Some(last) = run.last.take().filter(|l| l.at.elapsed() < History::QUIET) else { return false };
        let Some(f) = run.again.0.take() else { return false };
        // "now a timer in the clock app": no box of the last window, so an order of its own.
        if let Follow::Text(_, Some(name)) = &f
            && !last.was.iter().any(|c| is_box(c) && calls(&c.name, name))
        {
            return false;
        }
        // r40c: "do the same in the city": a box of the last window is no other window with that word in its title.
        if let Follow::Again(Some(name)) = &f
            && last.was.iter().any(|c| is_box(c) && calls(&c.name, name))
        {
            return false;
        }
        let Ok(Reply::Windows(ws)) = self.hands(Cmd::Windows).await else { return false };
        let place = match &f {
            Follow::Again(Some(name)) => {
                let other = OTHER.iter().any(|o| o[4..].eq_ignore_ascii_case(name)) || name.eq_ignore_ascii_case("other window");
                let fits = |w: &&Win| match other {
                    // The other window of the same program.
                    true => !w.ours && w.window != last.window && w.program == last.program,
                    false => title_names(&w.title, name),
                };
                let mut all = ws.iter().filter(fits);
                all.next().filter(|_| all.next().is_none())
            }
            _ => ws.iter().find(|w| w.window == last.window && w.program == last.program),
        };
        // Closed, or two of that name: the request goes on as it is.
        let Some(w) = place else { return false };
        run.bound = Some(w.window);
        if !w.front {
            match self.switch_to(&w.title, held).await {
                Ok(id) if id == w.window => {}
                _ => {
                    run.bound = None;
                    return false;
                }
            }
        }
        run.ws = ws;
        // From here on it is that order itself: Hands and every check of the person's words get those.
        run.request = run.again.1.unwrap_or(run.request);
        run.follow = Some((f, last));
        true
    }

    /// The follow-up as effects, for the window just read. None: a question was asked, and the task ends here.
    pub(super) fn followed(&self, run: &mut Running<'_>, on: &mut (dyn FnMut(Update) + Send)) -> Option<()> {
        let Some((f, last)) = run.follow.take() else { return Some(()) };
        let now = run.screen.as_ref().map(|s| s.controls.clone()).unwrap_or_default();
        match changed(&last, &f, &now) {
            Ok(effects) => {
                // In the order they are to run.
                run.order = (0..effects.len() as i32).collect();
                run.effects = effects;
                run.follow = Some((f, last));
            }
            Err(Some(q)) => {
                run.report.reply = q;
                on(Update::Say(run.report.reply.clone()));
                return None;
            }
            Err(None) => {}
        }
        Some(())
    }

    /// The order just done, kept for the next follow-up. `run_task` took the one before: "again" and "the last one"
    /// are about what came just before them (r39g).
    pub(super) fn keep_last(&self, run: &Running<'_>) {
        let mut h = self.history.lock().expect("history");
        let done = self.origin == Origin::Person
            && run.report.outcome == Some(Outcome::Done)
            && run.report.halted.is_none()
            && !run.report.private;
        let mut effects = run.effects.clone();
        // After "no, the second one" the order is the new step, not what was put back.
        if matches!(run.follow, Some((Follow::Nth(_), _))) {
            effects.drain(..effects.len().saturating_sub(1));
        }
        // A box not named is the one Hands wrote in.
        if let ([Effect::Write { field: field @ None, .. }], [d]) = (effects.as_mut_slice(), run.report.did.as_slice()) {
            *field = Some(d.on.clone()).filter(|n| !n.is_empty());
        }
        let files = effects.iter().any(|e| matches!(e, Effect::File(_) | Effect::Rename { .. }));
        match (&run.screen, done && !effects.is_empty() && !files) {
            (Some(s), true) => {
                h.last_order = Some(Last {
                    window: s.window,
                    program: s.program.clone(),
                    effects,
                    was: run.was.clone(),
                    at: Instant::now(),
                });
            }
            _ => h.last_order = None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(t: &str) -> Option<String> {
        Some(t.into())
    }

    #[test]
    fn what_again_may_repeat() {
        for t in ["send it", "delete draft.txt", "close Discord", "go back", "make a folder called a"] {
            assert_eq!(repeatable(Origin::Person, t), s(t));
            assert_eq!(repeatable(Origin::Agent, t), None);
        }
        for t in ["undo that", "Put it back.", "revert that", "make this shorter", "fix the grammar"] {
            assert_eq!(repeatable(Origin::Person, t), None, "{t}");
        }
    }

    #[test]
    fn follow_ups_are_told_from_orders_of_their_own() {
        use Follow::*;
        for (words, want) in [
            ("do it again in sc notes", Again(s("sc notes"))),
            ("Do that again.", Again(None)),
            ("now do the same in the other one", Again(s("other one"))),
            ("now Dhaka in the other one, the city", Text("Dhaka".into(), s("city"))),
            ("put Dhaka in the other one", Text("Dhaka".into(), None)),
            ("now 45 in the age box", Text("45".into(), s("age"))),
            ("no, the second one", Nth(Pick::At(1))),
            ("the last one", Nth(Pick::Last)),
            ("no the other one", Nth(Pick::Other)),
        ] {
            assert_eq!(follow(words), Some(want), "{words}");
        }
        for no in [
            "write hello in the body of sc board",
            "now write hello in the body of sc board",
            "now search for cats in Chrome",
            "do it again but in capitals in sc notes, please",
            "same page as before",
            "who is in the park",
            "the blue one",
            "undo that",
            "now what is in the box",
            "the second one is better than the first",
        ] {
            assert_eq!(follow(no), None, "{no}");
        }
    }

    /// r39g: words that look like a follow-up and are not.
    #[test]
    fn look_alikes_are_no_follow_ups() {
        let wrong: Vec<String> = [
            "put it in the other one",
            "put the same in the other one, the city",
            "type this in the other box",
            "now it's sunny in the city",
            "now i live in the city",
            "and we met in the city",
            "now is there rain in the city",
            "now fill in the city box",
            "now enter 45 in the age box",
            "now paste in the city box",
            "now clear the text in the city box",
            "now replace Dhaka with Rome in the city",
            "now double click in the city box",
            "now remind me about milk in notes",
            "now translate the word in the city box",
            "do it again in 5 minutes",
            "do it again in an hour",
            "repeat that on monday",
            "same thing in the evening",
            "do the same on friday morning",
            "play it again",
            "again but louder",
            "say that again",
            "the last one in the list",
            "put flour in the bowl",
            "put a picture in the page",
            "now playing in the background, the other one",
            "the first one to finish",
        ]
        .into_iter()
        .filter_map(|t| follow(t).map(|f| format!("{t}: {f:?}")))
        .collect();
        assert!(wrong.is_empty(), "{wrong:#?}");
    }

    /// r39g: what the person typed over ours since, or a text not known whole, is never written over.
    #[test]
    fn the_wrong_one_comes_back_only_when_it_is_still_ours() {
        let boxes =
            |first: &str| [item(Kind::Edit, "First name", Some(first), None), item(Kind::Edit, "City", Some(""), None)].to_vec();
        let last = |was: Vec<Item>| Last {
            window: 1,
            program: "p".into(),
            effects: vec![write("First name", "Maya")],
            was,
            at: Instant::now(),
        };
        let second = Follow::Nth(Pick::At(1));
        let both = Ok(vec![write("First name", "Ann"), write("City", "Maya")]);
        assert_eq!(changed(&last(boxes("Ann")), &second, &boxes("Maya")), both);
        let typed = changed(&last(boxes("Ann")), &second, &boxes("Maya Khan, my own words"));
        assert_eq!(typed, Ok(vec![write("City", "Maya")]), "the person's words stay");
        assert_eq!(changed(&last(boxes(&"a".repeat(4000))), &second, &boxes("Maya")), Err(None), "only its first part is known");
        let ticks =
            |on| [item(Kind::CheckBox, "Small", None, Some(on)), item(Kind::CheckBox, "Large", None, Some(false))].to_vec();
        let tick = |name: &str, on| Effect::Switch { name: name.into(), on };
        let l = Last { effects: vec![tick("Small", true)], ..last(ticks(false)) };
        assert_eq!(changed(&l, &second, &ticks(false)), Ok(vec![tick("Large", true)]), "put back by hand already");
    }

    #[test]
    fn odd_letters_never_panic() {
        for odd in ["\u{130}\u{130}\u{130}", "\u{212a}\u{212a}", "\u{1f600}"] {
            for w in [
                "do it again in #",
                "now # in the other one, #",
                "now # in the other one,",
                "repeat that#",
                "#",
                "no, the # one",
                "now a in #, the other one, #",
            ] {
                _ = follow(&w.replace('#', odd));
            }
            _ = follow(&format!("repeat it in {odd}").replace('k', "\u{212a}"));
            _ = follow(&"do it again in x".replace('i', "\u{130}"));
        }
    }

    fn item(kind: Kind, name: &str, value: Option<&str>, on: Option<bool>) -> Item {
        Item { n: 1, kind, name: name.into(), value: value.map(Into::into), area: [0; 4], enabled: true, on, password: false }
    }

    fn write(f: &str, t: &str) -> Effect {
        Effect::Write { field: s(f), text: t.into() }
    }

    #[test]
    fn one_thing_is_changed_and_the_wrong_one_comes_back() {
        let boxes = [
            item(Kind::Edit, "First name", Some("Ann"), None),
            item(Kind::Edit, "City", Some(""), None),
            item(Kind::CheckBox, "Small", None, Some(false)),
            item(Kind::CheckBox, "Large", None, Some(false)),
            item(Kind::ListItem, "Row 1", None, None),
            item(Kind::ListItem, "Row 2", None, None),
        ];
        let last = |e: Effect| Last { window: 1, program: "p".into(), effects: vec![e], was: boxes.to_vec(), at: Instant::now() };
        // The window after the order: the box and the tick hold what it did.
        let mut boxes_now = boxes.to_vec();
        (boxes_now[0].value, boxes_now[2].on) = (s("Maya"), Some(true));
        let first = last(write("first name", "Maya"));
        assert_eq!(changed(&first, &Follow::Text("Dhaka".into(), None), &boxes), Ok(vec![write("City", "Dhaka")]));
        assert_eq!(
            changed(&first, &Follow::Nth(Pick::At(1)), &boxes_now),
            Ok(vec![write("first name", "Ann"), write("City", "Maya")])
        );
        let tick = |name: &str, on| Effect::Switch { name: name.into(), on };
        assert_eq!(
            changed(&last(tick("Small", true)), &Follow::Nth(Pick::Other), &boxes_now),
            Ok(vec![tick("Small", false), tick("Large", true)])
        );
        let row = |o: &str| Effect::Choose { field: None, option: o.into() };
        assert_eq!(changed(&last(row("Row 1")), &Follow::Nth(Pick::At(1)), &boxes), Ok(vec![row("Row 2")]));
        // There is no third row, and a press is never repeated on a guess.
        assert_eq!(changed(&last(row("Row 1")), &Follow::Nth(Pick::At(2)), &boxes), Err(None));
        assert_eq!(changed(&last(Effect::Press { name: "Bold".into() }), &Follow::Nth(Pick::At(1)), &boxes), Err(None));
        let mut more = boxes.to_vec();
        more.push(item(Kind::Edit, "Phone", Some(""), None));
        let asked = changed(&first, &Follow::Text("x".into(), None), &more);
        assert_eq!(asked, Err(s("Which box: City, Phone?")));
    }
}
