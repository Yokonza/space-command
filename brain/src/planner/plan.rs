//! r38b: an order with several parts, or one that takes a value from another window, as one list of steps for the
//! window. Our code reads and types a copied value; every step is a checked step of Hands.

use super::facts::Offer;
use super::twins::{self, Twins};
use super::*;
use std::collections::HashSet;

/// Another window the person named, read before anything acts: what can be copied out of it.
pub(super) struct Source {
    /// "Invoice number" and its text.
    pub(super) values: Vec<(String, String)>,
    /// The price of the thing the request names, when one row holds it.
    pub(super) price: Option<(String, String)>,
}

/// A step that did not happen, and why.
pub(super) const COULD_NOT: &str = "I could not do it. ";

/// What the steps so far changed.
#[derive(Default)]
pub(super) struct Going {
    /// The box or switch each step changed and how it was, for "undo it".
    before: Vec<(String, Option<Action>)>,
    pub(super) effects: Vec<Effect>,
    /// The box the last value was copied into, and what it holds since.
    copied: Option<(String, String)>,
}

/// At most this many values are offered to copy.
const VALUES: usize = 30;

/// The order names two controls of the window or more.
pub(super) fn names_two(s: &Screen, request: &str) -> bool {
    let low = unquoted(request);
    let words = split_words(&low);
    let mut seen = HashSet::new();
    let hit = |c: &&Item| {
        c.kind != Kind::Other && c.enabled && !facts::frame(c) && named(&words, &c.name, &s.title) && seen.insert(c.name.clone())
    };
    s.controls.iter().filter(hit).count() > 1
}

/// The words name the control: all of its name, or one of its words that is no word for a step.
pub(super) fn named(words: &[&str], name: &str, title: &str) -> bool {
    const STEPS: [&str; 16] = [
        "copy", "close", "clear", "write", "type", "select", "delete", "open", "choose", "page", "window", "down", "the", "and",
        "box", "button",
    ];
    let low = name.to_lowercase();
    let own: Vec<&str> = low.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect();
    let runs = |n: usize| words.windows(n.max(1)).any(|w| w.iter().zip(&own).all(|(a, b)| facts::alike(a, b)));
    // The window's own name is where: "form page e ..." names no button "Save form".
    let place: Vec<String> = title.to_lowercase().split(|c: char| !c.is_alphanumeric()).map(String::from).collect();
    let numbered = own.iter().any(|w| w.chars().all(|c| c.is_ascii_digit()));
    !own.is_empty()
        && (runs(own.len())
            || !numbered
                && own.iter().any(|w| w.len() > 2 && !STEPS.contains(w) && !place.contains(&w.to_string()) && words.contains(w)))
}

/// The boxes of the window's page; not the page itself, nor what belongs to the browser.
pub(super) fn boxes(s: &Screen) -> Vec<&Item> {
    let mut names = HashSet::new();
    let fits = |c: &&Item| matches!(c.kind, Kind::Edit | Kind::Document) && usable(c);
    s.controls.iter().filter(fits).filter(|c| names.insert(c.name.trim())).take(60).collect()
}

/// A control a step may use: named, on, no password, no part of the browser and not the page itself.
pub(super) fn usable(c: &Item) -> bool {
    let page = c.kind == Kind::Document && c.value.as_deref().is_some_and(|v| v.contains("://"));
    c.enabled && !c.password && !c.name.trim().is_empty() && !facts::frame(c) && !page
}

fn is_mark(c: char) -> bool {
    matches!(c, '\'' | '"' | '\u{201c}' | '\u{201d}' | '\u{2018}')
}

/// The request in small letters with what stands in quotes blanked: a window named there is text to write.
pub(super) fn unquoted(request: &str) -> String {
    let mut low = request.to_lowercase();
    for (a, b) in crate::effects::quoted(&low) {
        low.replace_range(a..b, &" ".repeat(b - a));
    }
    low
}

/// The request cut where one part ends and the next begins, never inside quotes.
pub(super) fn clauses(request: &str) -> Vec<String> {
    let mut out = cut(request);
    // "in sc board, write ...": only where.
    if out.len() > 1
        && ["in ", "on "].iter().any(|p| out[0].starts_with(p))
        && out[0].ends_with(',')
        // Five words only with the word for it: "in the sc board window,", but not "in sc board city rome,".
        && (out[0].split(' ').count() <= 4
            || out[0].split(' ').count() == 5 && ["window,", "page,", "tab,", "app,"].iter().any(|w| out[0].ends_with(w)))
        // "in sc board press bold," is work.
        && !out[0].split(' ').any(|w| said::ORDERS.iter().any(|o| w.starts_with(o)))
    {
        out.remove(0);
    }
    out
}

/// Every part of the request, also one that may only say where.
pub(super) fn cut(request: &str) -> Vec<String> {
    let low = request.to_lowercase().replace('\u{2019}', "'");
    let (mut out, mut now, mut quoted) = (vec![], vec![], false);
    let all: Vec<&str> = low.split_whitespace().collect();
    for (i, w) in all.iter().copied().enumerate() {
        let opens = w.starts_with(is_mark);
        let closes = w.trim_end_matches([',', '.', ';', '?', '!']).ends_with(is_mark);
        quoted |= opens;
        let next = all.get(i + 1).copied().unwrap_or("");
        let but = w == "but" && ["don't", "dont", "do", "never", "not", "without"].contains(&next);
        let joins =
            !quoted && (but || ["and", "then", "ar", "tarpor", "&", "আর", "এবং", "তারপর"].contains(&w.trim_end_matches(',')));
        // "write hi without saving it": what not to do is a part of its own.
        if !quoted && w == "without" && next.ends_with("ing") && !now.is_empty() {
            out.push(now.join(" "));
            now.clear();
        }
        if !joins {
            now.push(w);
        }
        // "write hello. delete it": a full stop after a word ends a part, one inside "budget.txt" or "12.5" does not.
        // `say "bring gloves." mark it`: so does one just inside the last quotation mark.
        let end = !quoted || closes && w.trim_end_matches(is_mark).ends_with(['.', '!', '?']);
        if (joins || end && w.trim_end_matches(is_mark).ends_with([',', ';', '.', '!', '?'])) && !now.is_empty() {
            out.push(now.join(" "));
            now.clear();
        }
        if closes {
            quoted = false;
        }
    }
    out.push(now.join(" "));
    // "thanks so much", "please" are no part of the order; what comes after them is ("please close it").
    for c in &mut out {
        while let Some(rest) = ["thanks", "thank you", "please", "so much", "a lot"]
            .iter()
            .find_map(|p| c.strip_prefix(p).filter(|r| !r.starts_with(char::is_alphanumeric)))
        {
            *c = rest.trim_start_matches(|c: char| !c.is_alphanumeric() && !is_mark(c)).to_string();
        }
    }
    let words = |c: &str| c.contains(char::is_alphanumeric);
    out.retain(|c| words(c));
    out
}

/// "close it", "undo it", "clear the box", "select it all and delete it", "make it bold": parts that mean what was just
/// used, which the fixed steps do not know.
pub(super) fn follows(request: &str) -> bool {
    const FOLLOW: [&str; 14] = [
        "close it",
        "take it back",
        "take that back",
        "delete that",
        "close the window",
        "undo",
        "clear",
        "empty",
        "delete it",
        "delete all",
        "select it all",
        "select all",
        "make it",
        "make that",
    ];
    let all = clauses(request);
    all.len() > 1 && all.iter().any(|c| FOLLOW.iter().any(|f| c.starts_with(f)))
}

/// Where a request names a window: the byte its name starts at. By its title before " - ", whole ("sc board"), or
/// "bill page" for a page called Bill.
pub(super) fn named_at(low: &str, title: &str) -> Option<usize> {
    let name = title.split([" - ", " | "].iter().find(|s| title.contains(**s)).copied().unwrap_or("\u{0}")).next()?;
    let name = name.trim().to_lowercase();
    let at = |n: &str| {
        low.match_indices(n).map(|m| m.0).find(|&i| {
            let end = low[i + n.len()..].chars().next();
            !low[..i].ends_with(char::is_alphanumeric) && !end.is_some_and(char::is_alphanumeric)
        })
    };
    if name.chars().count() < 3 {
        return None;
    }
    match name.contains(' ') {
        true => at(&name),
        false => at(&format!("{name} page")).or_else(|| at(&format!("{name} window"))),
    }
}

/// Every window named by its title, and where. A name inside a longer one is none: "pebble search page" is Pebble Search,
/// never a window called Search (r40c).
pub(super) fn named_in(low: &str, ws: &[sc_core::protocol::Win]) -> Vec<(usize, u64, String)> {
    let hits: Vec<_> = ws.iter().filter_map(|w| Some((named_at(low, &w.title)?, w.window, w.title.clone()))).collect();
    let inside = |h: &(usize, u64, String)| {
        let name = h.2.split([" - ", " | "].iter().find(|s| h.2.contains(**s)).copied().unwrap_or("\u{0}")).next().unwrap_or("");
        let end = h.0 + name.trim().to_lowercase().len();
        hits.iter().any(|o| o.0 < h.0 && low.get(o.0..end).is_some_and(|x| o.2.to_lowercase().starts_with(x)))
    };
    hits.iter().filter(|h| !inside(h)).cloned().collect()
}

/// r40c: a browser window that may be searched for a word: never a private one or one on the Never touch list.
fn searchable(w: &sc_core::protocol::Win, blocked: &[String]) -> bool {
    let (program, title) = (w.program.to_lowercase(), w.title.to_lowercase());
    ["msedge.exe", "chrome.exe", "firefox.exe", "brave.exe", "opera.exe"].iter().any(|b| program.ends_with(b))
        && !["inprivate", "incognito", "private browsing"].iter().any(|p| title.contains(p))
        && sc_core::rules::never_touch(blocked, &w.program, &w.title).is_none()
}

/// The word before "page" when no window is called that ("orders page" on a page titled Table), and where it stands.
pub(super) fn page_word(low: &str) -> Option<(&str, usize)> {
    let end = low.find(" page")?;
    let start = low[..end].rfind(' ').map_or(0, |i| i + 1);
    let w = &low[start..end];
    const NOT: [&str; 20] = [
        "this", "the", "that", "a", "web", "next", "first", "last", "new", "second", "third", "previous", "result", "results",
        "same", "whole", "home", "front", "other", "my",
    ];
    (!NOT.contains(&w)).then_some((w, start))
}

/// Of two places in the request, which is the one a value is taken from: the one "from" leads to, else not the one
/// "into" leads to, else the first.
/// None: the words do not say it plainly ("sc board needs the total, its on the orders page").
fn source_first(low: &str, a: usize, b: usize) -> Option<bool> {
    let (first, second) = (a.min(b), a.max(b));
    let lead = |to: usize, from: usize| low[from..to].split_whitespace().map(String::from).collect::<Vec<_>>();
    let (l1, l2) = (lead(first, 0), lead(second, first));
    let near = |l: &[String], w: &str| l.iter().rev().take(4).any(|x| x == w);
    let word = |l: &[String], ws: &[&str]| l.iter().any(|x| ws.contains(&x.trim_matches([',', '.', '?'])));
    // "sc notes should have the same body as sc board"
    let first_is_source =
        if near(&l2, "from") || near(&l2, "as") && l2.iter().any(|x| x == "same") || l2.windows(2).any(|w| w == ["should", "be"])
        {
            false
        } else if near(&l1, "from") || near(&l2, "into") || near(&l2, "to") && !word(&l2, &["needs", "missing", "wants"]) {
            true
        } else if near(&l1, "into") {
            false
        // "the price on the shop page written in the body of my notes": a box of the second gets it;
        // "my notes er body te ja ache": what is there is taken; "look it up on the bill and write it in my notes".
        } else if l2.last().is_some_and(|x| x == "in" || x == "of" && word(&l2, &["in", "into"]))
            && !word(&l2, &["what", "whatever", "whats"])
            || word(&l2, &["ache"]) && !word(&l2, &["nai"])
            || word(&l2, &["it", "that", "seta", "ota"])
                && word(&l2, &["write", "type", "put", "paste", "copy", "note", "save", "likho", "dao", "want", "need"])
            || word(&l1, &["copy", "take", "use", "whatever"])
        {
            true
        } else {
            // "bill page er total ta sc board er body te likho": the side with "te", "e" or "into" gets it.
            let gets = |s: &[String]| word(s, &["te", "e", "into"]);
            let l3 = lead(low.len(), second);
            match (gets(&l2), gets(&l3)) {
                (false, true) => true,
                (true, false) => false,
                _ => return None,
            }
        };
    Some(first_is_source == (a == first))
}

/// r39l: a page called by one word where a second window is wanted: "from the bill", "on the bill", "bill er total".
fn called_at(low: &str, title: &str) -> Option<usize> {
    let name = title.split([" - ", " | "].iter().find(|s| title.contains(**s))?).next()?.trim().to_lowercase();
    let low = format!("{low} ");
    if name.len() < 3 || name.contains(' ') {
        return None;
    }
    let after = ["from the ", "on the ", "off the ", "of the ", "in the "].iter().find_map(|p| {
        low.match_indices(&format!("{p}{name}"))
            .map(|m| (m.0 + p.len(), m.0 + m.1.len()))
            .find(|e| low[e.1..].starts_with([' ', ',', '.', '?']) && !low[e.1..].starts_with(" box"))
    });
    after.map(|x| x.0).or_else(|| {
        let own = [format!("{name} er "), format!("{name} theke ")];
        let at = own.iter().find_map(|o| low.find(o.as_str())).filter(|&i| i == 0 || low[..i].ends_with(' '));
        // r42: "the bill's total" is a page, "Clara's phone" is a person.
        at.or_else(|| low.find(&format!("the {name}'s ")).map(|i| i + 4))
    })
}

/// r39x: a window called by one word of its title that no other open window has, in words that point at a place:
/// "the canteen page", "canteen er dam", "put the parcel weight into ...".
pub(super) fn part_at(low: &str, title: &str, all: &[&str]) -> Option<usize> {
    let words = |t: &str| {
        let t = t
            .split([" - ", " | "].iter().find(|s| t.contains(**s)).copied().unwrap_or("\u{0}"))
            .next()
            .unwrap_or("")
            .to_lowercase();
        t.split(|c: char| !c.is_alphanumeric()).map(String::from).collect::<Vec<_>>()
    };
    let others: Vec<String> = all.iter().filter(|t| **t != title).flat_map(|t| words(t)).collect();
    // Its whole title with a slip in it ("rent recipt"), its first word right and its own.
    let own: Vec<String> = words(title).into_iter().filter(|w| !w.is_empty()).collect();
    let said: Vec<&str> = low.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect();
    let slip = |s: &str, o: &str| s == o || s.len().min(o.len()) > 4 && crate::files::told::apart(s, o) <= 2;
    if own.len() > 1
        && !others.contains(&own[0])
        && let Some(w) = said.windows(own.len()).find(|w| w[0] == own[0] && w.iter().zip(&own).all(|(s, o)| slip(s, o)))
    {
        return low.find(w[0]);
    }
    let low = format!(" {low} ");
    words(title).iter().filter(|w| w.len() > 3 && !others.contains(w)).find_map(|w| {
        let lead =
            ["from the ", "on the ", "off the ", "put the ", "copy the ", "get the ", "grab the ", "take the ", "use the "];
        let own = ["page ", "window ", "er ", "r ", "theke "].iter().map(|t| format!(" {w} {t}")).chain([format!(" the {w}'s ")]);
        let led = lead.iter().map(|l| format!(" {l}{w} "));
        own.chain(led).find_map(|p| low.find(&p))
    })
}

const FROM: &str = "An order takes a value out of one window and puts it into another. Say which window the value is taken \
from, as JSON. The one that needs, misses or gets something is never it.
Windows: A = my list; B = shop page
Said: my list body needs the price, its on the shop page
{\"from\": \"B\"}
Said: my list er title e shop page er name ta likho
{\"from\": \"B\"}
Said: the phone in my list belongs in contact on the shop page
{\"from\": \"A\"}";

impl Planner {
    /// Which of the two the value comes from, asked of the small AI when the words do not say it plainly.
    async fn taken_from(&self, run: &mut Running<'_>, a: &str, b: &str) -> Option<bool> {
        let short = |t: &str| clean(t.split(" - ").next().unwrap_or(t));
        let req = Request {
            system: FROM.into(),
            tools: vec![],
            msgs: vec![small::user(&format!("Windows: A = {}; B = {}\nSaid: {}", short(a), short(b), run.request))],
            max_tokens: 20,
            format: Some(json!({"type": "object", "properties": {"from": {"enum": ["A", "B"]}}, "required": ["from"]})),
        };
        self.model.load(&self.cancel, &mut |_| {}).await.ok()?;
        run.until = Some(tokio::time::Instant::now() + Duration::from_secs(8));
        run.report.calls += 1;
        let out = decide::json_in(&self.decide_call(run, &req).await.ok()?.text)?;
        run.until = None;
        out["from"].as_str().map(|f| f == "A")
    }

    /// The order names two open windows: the one to copy from is read where it is, before anything acts, and the other
    /// becomes the task's window. True: `run.name` and `run.source` are set. Err: which window is meant is asked.
    pub(super) async fn two_windows(&self, run: &mut Running<'_>) -> Result<bool, String> {
        let low = unquoted(run.request);
        if run.blind || !self.model.small() || run.asks() {
            return Ok(false);
        }
        let mut hits = named_in(&low, &run.ws);
        let whole = hits.len();
        // r40b: "on the Pebble Search page" names one window: "search page" inside its name is no second one. The app took
        // any other browser window that shows a "Search" for it, and wrote in the person's own chat.
        let inside =
            |word: &str, at: usize| hits.iter().any(|h| h.0 <= at && h.2.to_lowercase().starts_with(&low[h.0..at + word.len()]));
        let mut shown = false;
        if let ([one], Some((word, at))) = (hits.clone().as_slice(), page_word(&low).filter(|(w, at)| !inside(w, *at))) {
            let blocked: Vec<String> = serde_json::from_value(self.settings["control"]["blocked"].clone()).unwrap_or_default();
            // Never the one named already: that made two windows of one (r39zj).
            let mut pages: Vec<(u64, String)> = run
                .ws
                .iter()
                .filter(|w| w.window != one.1 && searchable(w, &blocked))
                .map(|w| (w.window, w.title.clone()))
                .collect();
            // r40c: a word on its page never makes a window the one written into, so nothing is read before the words say
            // that the value comes from there. "go to the orders page" in the named window is no second window.
            let goes = ["go to ", "open ", "visit ", "click ", "press ", "back to "].iter().any(|v| {
                let lead = low[..at].strip_suffix("the ").unwrap_or(&low[..at]);
                lead.ends_with(v)
            });
            let from_there = match source_first(&low, at, one.0) {
                _ if pages.is_empty() => true,
                Some(true) => true,
                _ if goes => {
                    pages.clear();
                    true
                }
                Some(false) => false,
                None => self.taken_from(run, &format!("{word} page"), &one.2).await.unwrap_or(true),
            };
            if !from_there {
                let titles: Vec<String> = pages.iter().map(|p| format!("\"{}\"", clean(&p.1))).collect();
                return Err(format!("Which window do you mean by the {word} page: {}?", titles.join(" or ")));
            }
            // r42: the person's other pages are not read one after another to guess which was meant: a title that has the
            // word says it, else it is asked.
            if pages.iter().filter(|p| says(&p.1.to_lowercase(), word)).count() == 1 {
                pages.retain(|p| says(&p.1.to_lowercase(), word));
            }
            if pages.len() > 1 {
                let titles: Vec<String> = pages.iter().map(|p| format!("\"{}\"", clean(&p.1))).collect();
                return Err(format!("Which window do you mean by the {word} page: {}?", titles.join(" or ")));
            }
            for (w, title) in pages {
                let said = |s: &Screen| s.controls.iter().any(|c| c.name.len() < 60 && says(&c.name.to_lowercase(), word));
                if let Ok(s) = self.hands(Cmd::Read { window: Some(w) }).await.and_then(as_screen)
                    && said(&s)
                {
                    hits.push((at, w, title));
                    shown = true;
                    break;
                }
            }
        }
        // r39l: "the total from the bill": one word of a page's title, only beside a window named whole.
        if let [one] = hits.as_slice() {
            let more: Vec<_> = run
                .ws
                .iter()
                .filter(|w| w.window != one.1)
                .filter_map(|w| Some((called_at(&low, &w.title)?, w.window, w.title.clone())))
                .collect();
            if let [w] = more.as_slice() {
                hits.push(w.clone());
            }
        }
        // r39x: "the parcel weight into packing helper": a window by one word of its title, when that makes two.
        if hits.len() < 2 {
            let all: Vec<&str> = run.ws.iter().map(|w| w.title.as_str()).collect();
            let more: Vec<_> = run
                .ws
                .iter()
                .filter(|w| !hits.iter().any(|h| h.1 == w.window))
                .filter_map(|w| Some((part_at(&low, &w.title, &all)?, w.window, w.title.clone())))
                .collect();
            if hits.len() + more.len() == 2 {
                hits.extend(more);
            }
        }
        let [a, b] = hits.as_slice() else { return Ok(false) };
        // Two windows of one name are named in one place: neither is where a value comes from.
        if a.0 == b.0 {
            return Ok(false);
        }
        let first = match source_first(&low, a.0, b.0) {
            // Found by a word on its page, it is the one read.
            _ if shown => false,
            Some(x) => x,
            None => self.taken_from(run, &a.2, &b.2).await.unwrap_or(a.0 < b.0),
        };
        let (from, to) = if first { (a, b) } else { (b, a) };
        // r40c: one word of a title names no window to write into when it is what is copied ("copy the message to ...").
        let by_a_word = !hits[..whole].iter().any(|h| h.1 == to.1);
        let thing = ["put the ", "copy the ", "get the ", "grab the ", "take the ", "use the "];
        if by_a_word && thing.iter().any(|t| low[to.0..].starts_with(t)) {
            return Ok(false);
        }
        let Ok(s) = self.hands(Cmd::Read { window: Some(from.1) }).await.and_then(as_screen) else { return Ok(false) };
        // Nor when the named window has a control of that name: "in sc board write hi in the body" beside a page called Body.
        let word = low[to.0..].split(|c: char| !c.is_alphanumeric()).next().unwrap_or("");
        let own = |c: &Item| c.name.to_lowercase().trim_matches(|c: char| !c.is_alphanumeric()) == word;
        if by_a_word && s.controls.iter().any(own) {
            return Ok(false);
        }
        let short = clean(from.2.split(" - ").next().unwrap_or(&from.2));
        let price = facts::price(&s.controls, run.request);
        let mut values = facts::values(&s.controls, run.request);
        // A row the request names that the reading does not hold is looked for once.
        let known = |w: &String| values.iter().any(|v| v.0.contains(w.as_str()));
        let unknown: Vec<String> = looked_for(run.request).into_iter().filter(|w| !known(w)).collect();
        for want in unknown {
            let find = Cmd::Find { window: Some(from.1), text: want.clone(), kind: None, within: None, max: Some(5) };
            if let Ok(Reply::Found { matches, .. }) = self.hands(find).await
                && let Some(m) =
                    matches.iter().find(|m| m.cells.iter().any(|c| c.trim() == want || c.ends_with(&format!(" {want}"))))
            {
                let heads = facts::headings(&s.controls, m.cells.len());
                let named = |i: usize| heads.get(i).cloned().unwrap_or(format!("cell {}", i + 1));
                let cells = m.cells.iter().enumerate().map(|(i, c)| (format!("{} of row {want}", named(i)), c.clone()));
                values.splice(0..0, cells);
            }
        }
        values.truncate(VALUES);
        let mut seen = HashSet::new();
        let values = values.into_iter().map(|(k, v)| (format!("{short}: {k}"), v)).filter(|v| seen.insert(v.0.clone())).collect();
        run.name = Some(to.2.clone());
        run.source = Some(Source { values, price });
        run.beside.push(s);
        self.kit.saw(true);
        Ok(true)
    }

    /// r39ze: two shapes a small AI gets wrong and our code reads whole ("copy the dentist line into the City box",
    /// "it needs Aiko, Osaka for first name, city"). None: the order has another shape or more parts, or steps ran.
    pub(super) async fn by_shape(&self, run: &mut Running<'_>) -> Option<()> {
        let nothing_yet = run.source.is_none() && run.done_first.is_none() && run.report.ran.is_empty() && !run.blind;
        let s = run.screen.as_ref().filter(|_| nothing_yet && crate::effects::quoted(run.request).is_empty())?;
        let title = clean(s.title.split(" - ").next().unwrap_or(&s.title)).to_lowercase();
        let low = run.request.to_lowercase();
        let boxes: Vec<&str> = boxes(s).iter().map(|c| c.name.trim()).collect();
        if let Some(pairs) = paired(run.request, &title, &boxes) {
            let steps: Vec<Value> = pairs.iter().map(|(b, v)| json!({"do": "write", "control": b, "text": v})).collect();
            return self.run_plan(run, &steps, &[], &low, true).await;
        }
        let (about, to) = line_wanted(&low, &title, &boxes)?;
        let texts = facts::values(&s.controls, run.request);
        let holds = |l: &&str| {
            let own: Vec<String> = l.to_lowercase().split(|c: char| !c.is_alphanumeric()).map(String::from).collect();
            about.iter().all(|w| own.contains(w))
        };
        let mut lines = texts.iter().filter(|v| v.0 != to).flat_map(|v| v.1.split(['\r', '\n'])).map(str::trim).filter(holds);
        let (line, more) = (lines.next().map(String::from), lines.next().is_some());
        let Some(line) = line.filter(|_| !more) else {
            let what = clean(&about.join(" "));
            let many = if more { "more than one line" } else { "no line" };
            (run.stuck, run.report.halted) = (true, Some(format!("I see {many} about {what} here, so I did nothing.")));
            return Some(());
        };
        // The key holds the order's own words, so the ledger counts them as done by this copy.
        let values = vec![(low.clone(), line)];
        let steps = [json!({"do": "copy", "control": to, "from": low})];
        run.source = Some(Source { values: values.clone(), price: None });
        self.run_plan(run, &steps, &values, &low, true).await
    }

    /// r39zg: "do what the message in SC Notes asks": a small AI wrote its own text over the message. It is shown what the
    /// text asks and says which part to do. None: any other order, or no such text here.
    pub(super) fn what_it_asks(&self, run: &mut Running<'_>) -> Option<()> {
        let s = run.screen.as_ref().filter(|_| run.report.ran.is_empty() && !run.blind && defers(run.request))?;
        let texts = facts::values(&s.controls, run.request);
        let text = texts.iter().map(|v| v.1.trim()).filter(|t| t.contains(' ')).max_by_key(|t| t.len())?;
        let text: String = clean(text).chars().take(300).collect();
        run.report.halted = Some(format!("It says: \u{201c}{text}\u{201d} Which part should I do?"));
        run.stuck = true;
        Some(())
    }

    /// r39zg: "how much is the Blue kettle on the shop page? write the price in the body of SC Notes": one price of
    /// another window into one box. A small AI wrote the question. None: any other order, or no such price seen.
    pub(super) async fn priced(&self, run: &mut Running<'_>) -> Option<()> {
        let (thing, price) = run.source.as_ref()?.price.clone()?;
        let s = run.screen.as_ref().filter(|_| run.report.ran.is_empty() && crate::effects::quoted(run.request).is_empty())?;
        let low = run.request.to_lowercase();
        let words = split_words(&low);
        let any = |ws: &[&str]| ws.iter().any(|w| words.contains(w));
        let more = [
            "save",
            "press",
            "click",
            "send",
            "tick",
            "delete",
            "bold",
            "close",
            "add",
            "append",
            "then",
            "total",
            "sum",
            "both",
            "cheapest",
            "cheaper",
            "difference",
            "minus",
            "plus",
            "times",
            "double",
            "half",
            "not",
            "dont",
            "don",
        ];
        if !any(&["price", "cost", "costs", "much"]) || !any(&["write", "type", "put", "note"]) || any(&more) {
            return None;
        }
        let title = clean(s.title.split(" - ").next().unwrap_or(&s.title)).to_lowercase();
        let boxes = boxes(s);
        // "the Phone stand price" names no box Phone.
        let rest = words.join(" ").replacen(&thing, "", 1);
        let rest = split_words(&rest);
        let said: Vec<_> = boxes.iter().filter(|b| named(&rest, &b.name, &title)).collect();
        let to = match said.as_slice() {
            [one] => one.name.trim().to_string(),
            [] => boxes.iter().find(|c| c.kind == Kind::Document).or(boxes.first())?.name.trim().to_string(),
            _ => return None,
        };
        // The ledger counts the words of the key as done by this copy, so only those it does stand in it: "twice" is none.
        let place = run.beside.iter().map(|b| b.title.as_str()).collect::<Vec<_>>().join(" ");
        let known = proven::words(&format!("{thing} {to} {title} {place} price cost costs much how check"));
        let (does, open): (Vec<String>, Vec<String>) =
            proven::words(&low).into_iter().partition(|w| proven::SMALL.contains(&w.as_str()) || known.contains(w));
        let key = does.join(" ");
        let values = vec![(key.clone(), price)];
        let steps = [json!({"do": "copy", "control": to, "from": key})];
        run.source = Some(Source { values: values.clone(), price: None });
        self.run_plan(run, &steps, &values, &low, open.is_empty()).await
    }

    async fn run_plan(
        &self,
        run: &mut Running<'_>,
        steps: &[Value],
        values: &[(String, String)],
        low: &str,
        whole: bool,
    ) -> Option<()> {
        let mut going = Going::default();
        self.run_steps(run, steps, values, low, &mut going).await?;
        if run.report.halted.is_some() {
            return Some(());
        }
        let effects = going.effects;
        // A step for every part said, and every quoted text used: the list stands for the whole order, and the ledger
        // proves each of its steps. Else the ledger keeps its own reading of the words.
        let quotes =
            effects.iter().filter_map(|e| if let Effect::Write { text, .. } = e { Some(text.to_lowercase()) } else { None });
        let quotes: Vec<String> = quotes.collect();
        let used = steps.iter().filter_map(|s| s["text"].as_str()).map(str::to_lowercase).collect::<Vec<_>>();
        let all_quoted = crate::effects::quoted(run.request).iter().all(|&(a, b)| {
            let q = run.request[a..b].to_lowercase();
            quotes.contains(&q) || used.contains(&q)
        });
        if all_quoted && whole {
            run.order = vec![0; effects.len()];
            run.effects = effects;
            run.covered = true;
        }
        Some(())
    }

    pub(super) async fn run_steps(
        &self,
        run: &mut Running<'_>,
        steps: &[Value],
        values: &[(String, String)],
        low: &str,
        Going { before, effects, copied }: &mut Going,
    ) -> Option<()> {
        for st in steps {
            let (does, name) = (st["do"].as_str().unwrap_or(""), st["control"].as_str().unwrap_or(""));
            let text = st["text"].as_str().unwrap_or("").trim();
            let s = run.screen.as_ref()?;
            let find = |name: &str| {
                let hits = s.controls.iter().filter(|c| c.enabled && !c.password && c.name.trim() == name);
                // A tab, a box and a heading can have one name: the one this step is for.
                let boxes = matches!(c_kind(does), Some(true));
                hits.min_by_key(|c| (c.kind == Kind::Other, matches!(c.kind, Kind::Edit | Kind::Document) != boxes)).cloned()
            };
            let done = before.iter().filter(|b| b.0 == name).count();
            if twins::swept(run, name, done) {
                continue;
            }
            let twinned = s.controls.iter().filter(|c| c.name.trim() == name && c.kind != Kind::Other).count() > 1;
            let (item, several, which) = match find(name).map(|c| twins::twins(run, c, does, text, done)) {
                Some(Twins::One(c, which)) => (Some(c), None, which),
                Some(Twins::All(all)) => (all.first().cloned(), Some(Ok(all)), None),
                Some(Twins::Ask(what)) => (what.first(), Some(Err(what)), None),
                Some(Twins::Skip) => continue,
                Some(Twins::Wait(said)) => {
                    self.hold(run, said);
                    continue;
                }
                None => (None, None, None),
            };
            let act = match does {
                // Only the person's own words are written; a value of a window goes by `copy`.
                "write" | "set" if st["own"] != true && !words_of(text, low) => return self.not_clear(run),
                "write" if st["add"] == true && item.as_ref()?.value.as_deref().is_some_and(|v| !v.trim().is_empty()) => {
                    Action::Append(text.into())
                }
                "write" | "set" => Action::SetText(text.into()),
                "copy" => {
                    let v = values.iter().find(|v| Some(v.0.as_str()) == st["from"].as_str())?.1.clone();
                    // Two values for one box: the second goes after the first.
                    let v = copied.take().filter(|(b, _)| b == name).map_or(v.clone(), |(_, had)| format!("{had}, {v}"));
                    *copied = Some((name.into(), v.clone()));
                    Action::SetText(v)
                }
                "clear" => Action::SetText(String::new()),
                "press" => Action::Press,
                "choose" => Action::Select,
                "tick" | "untick" => Action::SetSwitch(does == "tick"),
                "undo" => {
                    *copied = None;
                    let Some((name, back)) = before.pop() else { return self.not_clear(run) };
                    let Some(back) = back else {
                        (run.stuck, run.report.halted) = (true, Some(format!("I cannot take {} back.", clean(&name))));
                        return Some(());
                    };
                    let n = find(&name)?.n;
                    effects.pop();
                    self.plan_step(run, Target::Number(n), back).await?;
                    run.undid.push(name);
                    if run.report.halted.is_some() {
                        return Some(());
                    }
                    continue;
                }
                "close" => {
                    // What was done is read before the window goes; that reading proves the rest.
                    let window = s.window;
                    let read = self.hands(Cmd::Read { window: Some(window) }).await;
                    let kept = read.clone().and_then(as_screen).ok();
                    self.plan_step(run, Target::Nothing, Action::Window(sc_core::step::WindowAction::Close)).await?;
                    if run.report.halted.is_none() {
                        run.screen = kept;
                        run.closed = Some(read);
                    }
                    break;
                }
                _ => return self.not_clear(run),
            };
            if let Some(several) = several {
                let add = st["add"] == true;
                let these = match several {
                    Ok(these) => these,
                    Err(what) => {
                        self.ask_which(run, what, &act, add);
                        return Some(());
                    }
                };
                self.each_of(run, these, &act, add).await?;
                if run.report.halted.is_some() {
                    return Some(());
                }
                before.push((name.into(), None));
                effects.push(Offer::chosen(run.screen.as_ref()?, item.as_ref()?, act).effect());
                continue;
            }
            // Gone since: what is left is decided from what was done, never the whole order again.
            let Some(c) = item else { return run.acted.then_some(()) };
            // A text read only in part is never written back: the rest of it would be lost.
            let old = c.value.clone().filter(|v| v.chars().count() < follow::PART);
            match &act {
                Action::Append(t) => {
                    before.push((name.into(), old.map(Action::SetText)));
                    effects.push(Effect::Append { text: t.clone() });
                }
                Action::SetText(t) => {
                    before.push((name.into(), old.map(Action::SetText)));
                    effects.retain(|e| !matches!(e, Effect::Write { field: Some(f), .. } if f == name));
                    effects.push(match does {
                        "set" => Effect::Choose { field: Some(name.into()), option: t.clone() },
                        // Not the person's words: the last check says what the text is.
                        _ if st["own"] == true && !as_they_said(t, low) && !copied_from(run.source.as_ref(), t) => {
                            Effect::Write { field: Some(name.into()), text: parts::MADE.into() }
                        }
                        _ => Effect::Write { field: Some(name.into()), text: t.clone() },
                    });
                }
                Action::SetSwitch(on) => {
                    before.push((name.into(), Some(Action::SetSwitch(c.on.unwrap_or(!on)))));
                    effects.push(Effect::Switch { name: name.into(), on: *on });
                }
                Action::Select => {
                    before.push((name.into(), None));
                    effects.push(Effect::Choose { field: None, option: name.into() })
                }
                _ => {
                    // A button that shows it is on goes off by the same press; no other press can be taken back.
                    before.push((name.into(), c.on.map(|_| Action::Press)));
                    // "save it" keeps its own, stricter proof.
                    let verb =
                        run.effects.iter().find(|e| matches!(e, Effect::Result { verb } if says(&name.to_lowercase(), verb)));
                    effects.push(verb.cloned().unwrap_or(Effect::Press { name: name.into() }));
                }
            }
            // The whole text of a control in another window: Hands reads it now and copies it itself.
            let from = &st["source"];
            if let (Action::SetText(t), Some(window), Some(n)) = (&act, from["window"].as_u64(), from["n"].as_u64()) {
                let source = Box::new(Target::Number(n as u32));
                let copy = Act::Copy { window, read: from["read"].as_u64(), target: source, append: false };
                self.plan_act(run, Target::Number(c.n), copy).await?;
                match run.report.halted.take() {
                    None => {
                        // The text is not sent back: the last check compares the box with our own reading of it.
                        if let Some(d) = run.report.did.last_mut() {
                            d.action = Act::Do(act);
                        }
                        continue;
                    }
                    // It did not happen: our own reading is written, when it is the whole text.
                    Some(why) if why.starts_with(COULD_NOT) && t.chars().count() < follow::PART => {}
                    why => {
                        run.report.halted = why;
                        return Some(());
                    }
                }
            }
            run.beside_said.extend(which);
            run.twinned.extend(twinned.then(|| name.to_string()));
            self.plan_step(run, Target::Number(c.n), act).await?;
            // "friends" where the list has "Friend": Hands named what there is, and one of it is that word.
            let options = run.report.halted.as_deref().filter(|_| does == "set").and_then(|w| w.split_once("Its options are "));
            let options: Vec<String> =
                options.map_or(vec![], |(_, o)| o.split('"').skip(1).step_by(2).map(String::from).collect());
            if let [one] = &options.iter().filter(|o| facts::alike(text, o)).collect::<Vec<_>>()[..] {
                run.report.halted = None;
                effects.pop();
                effects.push(Effect::Choose { field: Some(name.into()), option: one.to_string() });
                self.plan_step(run, Target::Number(c.n), Action::SetText(one.to_string())).await?;
            }
            if run.report.halted.is_some() {
                return Some(());
            }
        }
        Some(())
    }

    fn not_clear(&self, run: &mut Running<'_>) -> Option<()> {
        (run.stuck, run.report.halted) = (true, Some(small::plain("not clear: ")));
        Some(())
    }

    /// One step of the list; what stopped it is kept in `halted`.
    pub(super) async fn plan_step(&self, run: &mut Running<'_>, target: Target, act: Action) -> Option<()> {
        self.plan_act(run, target, Act::Do(act)).await
    }

    async fn plan_act(&self, run: &mut Running<'_>, mut target: Target, act: Act) -> Option<()> {
        run.acted = true;
        loop {
            let moved = run.report.moved;
            self.plan_once(run, &target, &act).await;
            let again = run.report.halted.as_ref().is_some_and(|h| h.ends_with(step::MOVED));
            let Some(was) = run.report.was.clone().filter(|_| again) else { return Some(()) };
            // Its row moved since it was read: the same row in the new reading, never another one by the button's name.
            let same = run.screen.as_ref().and_then(|s| was.again(s, run.request));
            match same.filter(|_| run.report.moved != moved && run.report.moved < 3) {
                Some(n) => (target, run.report.halted) = (Target::Number(n), None),
                None => {
                    run.report.halted = Some(match same {
                        Some(_) => "I stopped: the window keeps changing while I work in it.".into(),
                        None => was.why(run.screen.as_ref()),
                    });
                    return Some(());
                }
            }
        }
    }

    async fn plan_once(&self, run: &mut Running<'_>, target: &Target, act: &Act) {
        let steps = json!({"steps": [{"target": target, "action": act}]});
        let (screen, task) = (&mut run.screen, &mut run.task);
        match self.act(&steps, Run::default(), screen, task, &mut run.limits, &mut run.report, run.request).await {
            Flow::Halt(why) | Flow::Finished { said: why, .. } => run.report.halted = Some(why),
            Flow::Go(r) if !small::went(&r) => run.report.halted = Some(format!("{COULD_NOT}{}", small::why(&r))),
            Flow::Go(_) => {}
        }
    }
}

/// "do what the message asks", "read the text and do what it says", "the page has a request, handle it": the order is
/// not in the person's own words, but in a text on the screen.
fn defers(request: &str) -> bool {
    let low = request.to_lowercase();
    let has = |ws: &[&str]| ws.iter().any(|w| low.contains(w));
    let text = split_words(&low).iter().any(|w| ["message", "mail", "email", "text", "note", "request", "letter"].contains(w));
    text && (has(&["do what"]) && has(&["asks", "says", "wants"]) || has(&["just do it", "handle it", "do as it says"]))
}

/// Words that only carry an order: with these and what it names gone, nothing of it is left unread.
fn filler(w: &str) -> bool {
    const WORDS: &str = " a an the this that it its of in on at is are to and then there theres s find about whole full text body \
        line copy paste from with says window box field pls please plz thanks thank you can could just hey ";
    WORDS.contains(&format!(" {w} "))
}

fn split_words(t: &str) -> Vec<&str> {
    t.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect()
}

/// "copy the dentist line into the City box": what the line is about, and the box. None: any other order.
fn line_wanted(low: &str, title: &str, boxes: &[&str]) -> Option<(Vec<String>, String)> {
    let (head, tail) = low.rsplit_once(" into ")?;
    let words = split_words(head);
    if !words.contains(&"line") || !words.contains(&"copy") {
        return None;
    }
    let end = |w: &&str| !["the", "box", "field", "pls", "please", "thanks"].contains(w);
    let tail: Vec<&str> = split_words(tail).into_iter().filter(end).collect();
    let to = boxes.iter().find(|b| split_words(&b.to_lowercase()) == tail)?;
    let place = split_words(title);
    let about: Vec<String> = words.into_iter().filter(|w| !filler(w) && !place.contains(w)).map(String::from).collect();
    (!about.is_empty()).then(|| (about, to.to_string()))
}

/// "SC Form needs Aiko, Osaka for first name, city. fill it pls": each box with its value, in the order said. None: the
/// lists are not of one length, a name is no box here, or the order says more.
fn paired(request: &str, title: &str, boxes: &[&str]) -> Option<Vec<(String, String)>> {
    let list = |t: &str| -> Vec<String> {
        t.split(',').flat_map(|p| p.split(" and ")).map(|p| p.trim().trim_start_matches("and ").to_string()).collect()
    };
    let (values, rest) = request.split_once(" for ")?;
    let (place, values) = values.split_once(" needs ")?;
    let (names, more) = rest.split_once(". ").unwrap_or((rest, ""));
    let names = list(names.trim_end_matches('.'));
    let named = |n: &String| boxes.iter().find(|b| b.eq_ignore_ascii_case(n)).map(|b| b.to_string());
    let to: Vec<String> = names.iter().map(named).collect::<Option<_>>()?;
    let values = list(values);
    let (place, more) = (place.to_lowercase(), more.to_lowercase());
    let known = |w: &&str| filler(w) || split_words(title).contains(w);
    let carries = |w: &&str| filler(w) || ["fill", "out", "up"].contains(w);
    let whole = split_words(&place).iter().all(known) && split_words(&more).iter().all(carries);
    let once = to.iter().collect::<HashSet<_>>().len() == to.len();
    let fits = to.len() > 1 && to.len() == values.len() && once && values.iter().all(|v| !v.is_empty());
    (whole && fits).then(|| to.into_iter().zip(values).collect())
}

/// The part asks to take the last step back ("undo"), to empty what it points at ("clear") or to close the window.
pub(super) fn asks_to(does: &str, part: &str) -> bool {
    let has = |ws: &[&str]| split_words(part).iter().any(|w| ws.contains(w));
    match does {
        "undo" => has(&["undo", "back", "revert", "ferot"]),
        // "delete row 3" and "remove the tick" empty no box: "it" or all of it is said.
        "clear" => {
            let what = ["it", "that", "this", "them", "everything", "all", "text", "eta", "ota", "sob", "shob", "ta"];
            has(&["clear", "empty", "delete", "erase", "remove", "all", "muche", "mucho", "wipe"])
                && (split_words(part).len() <= 2 || has(&what))
        }
        _ => has(&["close", "bondho", "exit", "quit", "shut"]),
    }
}

/// "add milk to the body", "write it at the end of the note": after what is there, never over it.
pub(super) fn adds(clause: &str) -> bool {
    let words: Vec<&str> = clause.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect();
    let verb = words.iter().position(|w| ["add", "append", "write", "type", "put"].contains(w));
    verb.is_some_and(|i| ["add", "append"].contains(&words[i]) && words[i..].contains(&"to"))
        || ["at the end", "to the end", "at the bottom"].iter().any(|e| clause.contains(e))
}

/// A button that deletes or sends, when no word of the order says so ("Delete body" for "write hi in the body").
pub(super) fn weighty_unsaid(name: &str, low: &str) -> bool {
    const DELETES: &[&str] = &["delete", "remove", "discard", "erase", "reset", "trash", "bin", "muche", "mucho", "batil"];
    const SENDS: &[&str] = &["send", "submit", "post", "publish", "reply", "mail", "email", "message", "pathao", "pathiye"];
    let words = |t: &str| t.to_lowercase().split(|c: char| !c.is_alphanumeric()).map(String::from).collect::<Vec<_>>();
    let (own, said) = (words(name), words(low));
    let generic = ["press", "click", "hit", "tap", "push", "chap"].iter().any(|v| said.iter().any(|w| w == v));
    let unsaid = |own_words: &[&str], group: &[&str]| {
        own.iter().any(|w| own_words.contains(&w.as_str())) && !said.iter().any(|w| group.contains(&w.as_str()))
    };
    !generic && (unsaid(&DELETES[..5], DELETES) || unsaid(&SENDS[..4], SENDS))
}

/// A step into a box (true) or on another control (false).
fn c_kind(does: &str) -> Option<bool> {
    match does {
        "write" | "copy" | "clear" => Some(true),
        "undo" => None,
        _ => Some(false),
    }
}

/// "don't save it", "save koro na": what not to do.
pub(super) fn forbids(clause: &str) -> bool {
    let clause = waits::unkind(clause);
    let words: Vec<&str> = clause.split(|c: char| !c.is_alphanumeric() && c != '\'').filter(|w| !w.is_empty()).collect();
    let last = words.len().saturating_sub(1);
    let not = words.iter().enumerate().position(|(i, w)| {
        ["don't", "dont", "never", "without"].contains(w)
            || *w == "do" && words.get(i + 1) == Some(&"not")
            // "not sending it today"
            || i == 0 && *w == "not" && words.get(1).is_some_and(|n| n.ends_with("ing") && !n.ends_with("thing"))
            || i == last && ["na", "nah"].contains(w)
    });
    // "write don't forget the milk", "likho ami jabo na": after the verb it is text; "likho na" is not.
    let writes = |w: &&str| ["write", "type", "put", "add", "likho", "lekho"].contains(w);
    not.is_some_and(|i| !words[..i].iter().any(writes) || i == last && writes(&words[i - 1]))
}

/// r39l: the person said not to do this ("save koro na"), and nowhere to do it.
pub(super) fn forbidden(request: &str, control: &str) -> bool {
    let (not, all): (Vec<String>, Vec<String>) = clauses(request).into_iter().partition(|c| forbids(c));
    not.iter().any(|c| says_name(control, c)) && !all.iter().any(|c| says_name(control, c))
}

/// The text stands in the order as it is: no word left out of its middle, and no "my number 555" or "the date" that says
/// what to write.
fn as_they_said(text: &str, low: &str) -> bool {
    let flat = |t: &str| format!(" {} ", proven::words(t).join(" "));
    words_of(text, low)
        && (flat(low).contains(&flat(text)) || !text.is_ascii())
        && !crate::effects::to_make(text)
        && !text.to_lowercase().starts_with("my ")
}

/// The text is a value of the other window: no text of the AI's own, and never said aloud.
pub(super) fn copied_from(source: Option<&Source>, text: &str) -> bool {
    source.is_some_and(|s| s.values.iter().any(|v| v.1 == text))
}

/// The button this part orders to press and nothing else, when no control here is called that ("hit Reschedule"). A press of
/// another button in its place is judged elsewhere (another language, a word misheard); a box is never written for it.
pub(super) fn no_such_button(part: &str, controls: &[Item]) -> Option<String> {
    let all = crate::effects::asked(part);
    let press = !all.is_empty() && all.iter().all(|e| matches!(e, Effect::Press { .. }));
    let name = answer::asked_press(part).filter(|_| press)?;
    let there = |c: &Item| calls(&c.name, &name) || answer::sounds_like(&name, &c.name);
    (!controls.iter().any(there)).then_some(name)
}

/// The part names the control: a numbered one by its number, any other by one of its words.
fn says_name(control: &str, part: &str) -> bool {
    let (low, words) = (control.to_lowercase(), split_words(part));
    let own = split_words(&low);
    match own.iter().find(|n| n.bytes().all(|b| b.is_ascii_digit())) {
        Some(n) => words.contains(n),
        None => own.iter().any(|n| n.len() > 2 && words.iter().any(|w| facts::alike(w, n))),
    }
}

/// Every word of the text was said.
pub(super) fn words_of(text: &str, low: &str) -> bool {
    text.contains(char::is_alphanumeric)
        && text.to_lowercase().split_whitespace().all(|w| {
            let w = w.trim_matches(['.', ',', '\'', '"', '!', '?']);
            low.match_indices(w).any(|(i, _)| !low[..i].ends_with(char::is_alphanumeric))
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_order_is_cut_into_its_parts() {
        assert_eq!(clauses("in sc board pick row 12, tick wrap lines and then close it").len(), 3);
        assert_eq!(clauses("write 'eggs and milk' in the body, then save it, thanks so much").len(), 2);
        assert_eq!(clauses("press bold").len(), 1);
        assert_eq!(clauses("in sc board press bold, save it").len(), 2);
        assert_eq!(clauses("in sc board, save it").len(), 1);
        assert_eq!(clauses("in my notes, write 12.5 to budget.txt. delete that").len(), 2);
        assert!(forbids("save koro na") && forbids("but don't save it") && !forbids("save it"));
        for f in ["type 'a' in the body, then undo it", "clear the city box and type Oslo", "write hi and make it bold"] {
            assert!(follows(f), "{f}");
        }
        assert!(!follows("write 'close it' in the body") && !follows("close it") && !follows("write a and save it"));
    }

    #[test]
    fn a_control_is_named_by_its_own_words() {
        let words = ["tick", "wrap", "lines", "and", "close", "it"];
        assert!(named(&words, "Wrap lines", "") && !named(&words, "Line up", "") && !named(&words, "Close window", ""));
        assert!(
            named(&["save", "it"], "Save note", "") && !named(&["row", "12"], "Row 1", "") && named(&["roe", "12"], "Row 12", "")
        );
        assert!(!named(&["form", "page"], "Save form", "Form - Personal"));
    }

    #[test]
    fn which_window_a_value_comes_from() {
        let s = |t: &str, from: &str, to: &str| {
            let at = |n: &str| t.find(n).unwrap();
            assert_eq!(source_first(t, at(from), at(to)), Some(true), "{t}");
            assert_eq!(source_first(t, at(to), at(from)), Some(false), "{t}");
        };
        s("copy the price from the shop page into the body of my notes", "shop", "my notes");
        s("copy what is in my notes into the shop page", "my notes", "shop");
        s("put the name from my notes into name on the shop page", "my notes", "shop");
        s("on the shop page the name should be the one in my notes", "my notes", "shop");
        s("the shop should have the same name as my notes", "my notes", "shop");
        s("i need the price on the shop page written in the body of my notes", "shop", "my notes");
        s("put the price of the shop page in my notes's body", "shop", "my notes");
        s("shop page er price ta my notes er body te likho", "shop", "my notes");
        s("my notes er body te ja ache seta shop page e copy koro", "my notes", "shop");
        s("my notes body te shop page er price likho", "shop", "my notes");
        s("look up the price on the shop page and write it in my notes", "shop", "my notes");
        let bill = "Bill - Personal - Microsoft Edge";
        assert_eq!(called_at("the total from the bill goes there", bill), Some(19));
        assert_eq!(called_at("bill er total ta likho", bill), Some(0));
        assert_eq!(called_at("write pay the bill in the body", bill), None);
        assert!(
            forbidden("sc board body e 'plan' likho, save koro na", "Save note")
                && !forbidden("write it and save it", "Save note")
        );
        assert!(!forbidden("write 'plan' in the body but don't save", "Bold"));
        s("into the body of my notes type the price from the shop page", "shop", "my notes");
        assert_eq!(named_at("write it on the bill page", "Bill - Personal - Microsoft Edge"), Some(16));
        assert_eq!(named_at("pay the bill", "Bill - Personal - Microsoft Edge"), None);
        assert_eq!(named_at("in sc notes, write", "SC Notes"), Some(3));
    }
}
