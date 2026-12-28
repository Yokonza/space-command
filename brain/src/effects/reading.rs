//! Reading a request into effects: where each part starts and ends, the order asked for, and
//! what each part writes, picks or presses.

use super::*;

/// Words that ask for an order between two parts. "after" alone puts the part after it first.
const ORDER: [&str; 13] = [
    "then",
    "next",
    "afterwards",
    "afterward",
    "after that",
    "after this",
    "later",
    "finally",
    "lastly",
    "second",
    "secondly",
    "third",
    "before",
];
/// Connectors that may end a part only after a comma or "and": "press Next" keeps its name, ", next press" splits.
const ORDER_TAIL: [&str; 9] =
    ["first", "next", "afterwards", "afterward", "after that", "after this", "later", "finally", "lastly"];

/// The byte length of an order connector ending `low`, when a comma, "and" or nothing comes before it.
fn order_tail(low: &str) -> Option<usize> {
    ORDER_TAIL.iter().find_map(|w| {
        let rest = low.strip_suffix(w)?;
        let rest = rest.strip_suffix(|c: char| !c.is_alphanumeric()).or(rest.is_empty().then_some(rest))?.trim_end();
        let prev = rest.rsplit(|c: char| !c.is_alphanumeric()).next().unwrap_or("");
        (rest.is_empty() || rest.ends_with([',', ';', '.', ':']) || STARTS.contains(&prev)).then_some(w.len())
    })
}

/// Where a step number like "2." or "2)" ending `s` starts, when it stands alone after a space or line break.
fn step_no(s: &str) -> Option<usize> {
    let t = s.trim_end().strip_suffix(['.', ')'])?;
    let d = t.len() - t.trim_end_matches(|c: char| c.is_ascii_digit()).len();
    let at = t.len() - d;
    ((1..=2).contains(&d) && t[..at].chars().next_back().is_none_or(char::is_whitespace)).then_some(at)
}

/// 1: the part after `sep` comes after the one before it; -1: before it ("press B after you press A"); 0: any order.
fn sep_kind(sep: &str) -> i32 {
    let l = sep.to_lowercase();
    let w: Vec<&str> = l.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect();
    let phrase = |p: &str| w.windows(p.split(' ').count()).any(|x| x.join(" ") == p);
    if ORDER.iter().any(|p| phrase(p)) || w.iter().any(|x| x.chars().all(|c| c.is_ascii_digit())) {
        1
    } else if w.contains(&"after") {
        -1
    } else {
        0
    }
}

/// The parts of the request the parser could not turn into effects (review 7, #3): "Find the total", a field
/// entry with no ":". While any is left, the task is not verified, and the reply names it.
pub fn unparsed(request: &str) -> Vec<String> {
    const FILLER: [&str; 18] = [
        "first", "please", "could", "can", "would", "will", "you", "i", "want", "need", "to", "hey", "ok", "okay", "now", "just",
        "kindly", "so",
    ];
    let (lead, parts) = parts(request);
    let l = lead.trim().to_lowercase();
    // "open paint and ...": the app opened is where the rest happens, as "In SC Board," is.
    let opens = ["open ", "start ", "launch "].iter().any(|v| l.starts_with(v));
    let appends = parts.first().is_some_and(|p| !p.0.is_empty() && p.0.iter().all(|e| matches!(e, Effect::Append { .. })));
    // A place is short: "on the form page the name is Lee," holds a part of the order.
    let short = l.split_whitespace().count() <= 6;
    let place = opens || ((l.starts_with("in ") || l.starts_with("on ")) && l.ends_with([',', ':']) && short) || (at_end(&l) && appends)
        // "Mail page:" or "Notepad:", a short heading that names where.
        || (l.ends_with(':') && l.split_whitespace().count() <= 3 && !l.contains(is_quote));
    let filler = l.split(|c: char| !c.is_alphanumeric()).all(|w| w.is_empty() || FILLER.contains(&w));
    let mut words: Vec<&str> = lead.split_whitespace().collect();
    while words.last().is_some_and(|w| STARTS.contains(&w.to_lowercase().as_str())) {
        words.pop();
    }
    let lead = (!place && !filler && !parts.is_empty()).then(|| words.join(" ").trim_end_matches([',', ':', ';']).to_string());
    lead.into_iter().chain(parts.into_iter().flat_map(|(_, bad, _)| bad)).collect()
}

/// The effects, only when every part of the request is one: a window or page first ("In SC Board,"), then
/// nothing the parser did not understand, and no question. Such a request needs no AI to plan it.
pub fn asked_all(request: &str) -> Option<Vec<Effect>> {
    let (lead, parts) = parts(request);
    let lead = lead.trim().to_lowercase();
    let place = lead.is_empty()
        || ((lead.starts_with("in ") || lead.starts_with("on ")) && lead.ends_with([',', ':']))
        || self::place(&lead);
    let all = !parts.is_empty() && parts.iter().all(|p| p.1.is_empty());
    // In the order asked (review 9b, #3): "set A after you set B" sets B first.
    let mut keyed: Vec<(i32, Effect)> = order(request).into_iter().zip(parts.into_iter().flat_map(|p| p.0)).collect();
    keyed.sort_by_key(|k| k.0);
    (place && all && !request.contains('?')).then(|| keyed.into_iter().map(|k| k.1).collect())
}

/// The words before the first verb, and each part that starts with one: its effects, what of it was not understood,
/// and its order key (see `order`).
type Part = (Vec<Effect>, Vec<String>, i32);
pub(super) fn parts(request: &str) -> (&str, Vec<Part>) {
    let lower = request.to_ascii_lowercase();
    // A step number "2." counts in a list that starts with "1." or after a line break, never "set Count to 2.".
    let list = ["1.", "1)"].iter().any(|n| lower.trim_start().starts_with(n));
    let starts = part_starts(&lower, &quoted(request), list);
    let lead = &request[..starts.first().copied().unwrap_or(request.len())];
    // "1. press Alpha": the first step number is no part of its own (review 9b).
    let lead = if list && step_no(lead) == Some(0) { "" } else { lead };
    let mut out: Vec<Part> = vec![];
    let (mut prev_end, mut top) = (0, 0);
    for (k, &at) in starts.iter().enumerate() {
        let end = starts.get(k + 1).copied().unwrap_or(request.len());
        let part = trim_part(request[at..end].trim(), starts.get(k + 1).is_some(), list);
        // The order key: the words between this part and the one before say whether it must come after it.
        let key = match k {
            0 => 0,
            _ => order_key(&request[prev_end..at], k == 1, lead, out.last().map_or(0, |p: &Part| p.2), top),
        };
        top = top.max(key);
        prev_end = part.as_ptr() as usize - request.as_ptr() as usize + part.len();
        let e = effect(part);
        let bad = not_understood(part, &e);
        out.push((e, bad, key));
    }
    // "On a new line at the end, write 'x'": the lead says where, so the write is an append.
    if at_end(lead)
        && let Some((e, _, _)) = out.first_mut()
    {
        writes_to_appends(e);
    }
    (lead, out)
}

/// A step number ending `s` that counts: in a numbered list, after a line break, or at the very start.
fn listed_step(s: &str, list: bool) -> Option<usize> {
    step_no(s).filter(|&at| list || s[..at].trim_end_matches([' ', '\t']).ends_with('\n') || at == 0)
}

/// Where each part starts: a verb outside quotes at the start, after punctuation, or after "and", "then"...
fn part_starts(lower: &str, quotes: &[(usize, usize)], list: bool) -> Vec<usize> {
    let inside = |i: usize| quotes.iter().any(|(a, b)| i >= *a && i < *b);
    let mut starts: Vec<usize> = vec![];
    for (i, _) in lower.char_indices() {
        let word_start = i == 0 || !lower[..i].chars().next_back().is_some_and(|c| c.is_alphanumeric() || c == '\'');
        if !word_start || inside(i) {
            continue;
        }
        let verb = |v: &&str| lower[i..].starts_with(*v) && !lower[i + v.len()..].starts_with(|c: char| c.is_alphanumeric());
        if !VERBS.iter().any(verb) {
            continue;
        }
        let before = lower[..i].trim_end();
        let prev = before.rsplit(|c: char| !c.is_alphanumeric()).next().unwrap_or("");
        let numbered = listed_step(before, list).is_some();
        if before.is_empty()
            || (starts.is_empty() && place(before))
            || before.ends_with([',', '.', ';', ':', '!', '?'])
            || STARTS.contains(&prev)
            || order_tail(before).is_some()
            || numbered
        {
            starts.push(i);
        }
    }
    starts
}

/// r33y: words before the first verb that only say where, with no comma: "in sc board fill in ...", "on the form
/// page set ...". Never a time ("in 20 minutes"): that is a schedule.
fn place(lead: &str) -> bool {
    const WHEN: [&str; 9] = ["minute", "hour", "second", "day", "week", "tomorrow", "tonight", "morning", "evening"];
    let low = lead.to_ascii_lowercase();
    (low.starts_with("in ") || low.starts_with("on "))
        && low.split_whitespace().count() <= 6
        && !low.contains(|c: char| c.is_ascii_digit())
        && !WHEN.iter().any(|w| low.contains(w))
}

/// One part without the next step's number and the connectors at its end; `more` is true when a part follows.
fn trim_part(mut part: &str, more: bool, list: bool) -> &str {
    if let Some(n) = listed_step(part, list).filter(|&n| n > 0 && more) {
        part = part[..n].trim_end();
    }
    // "press A before you press B": "before" and "after" join parts only with a word like "you" after them.
    // Text to write ("set Title to Back and Next") loses a connector only before another part, and "next" or
    // "later" only after a comma (review 9b, #2).
    let verb = part.split_whitespace().next().unwrap_or("").to_ascii_lowercase();
    let literal = ["set", "rename", "write", "type", "put", "enter"].contains(&verb.as_str());
    let mut joined = false;
    loop {
        let t = part.trim_end_matches([',', '.', ';', '!', '?', ' ']);
        let low = t.to_ascii_lowercase();
        // "in To": a capital word after "in" or "into" names a box, it joins nothing (r32h).
        let named = |w: &str| {
            let (head, last) = t.split_at(t.len() - w.len());
            last.starts_with(char::is_uppercase) && [" in ", " into "].iter().any(|x| head.to_ascii_lowercase().ends_with(x))
        };
        let starts = STARTS.iter().find(|w| (more || !literal) && low.ends_with(&format!(" {w}")) && !named(w));
        let when = ["before", "after"].iter().find(|w| joined && low.ends_with(&format!(" {w}")));
        joined = starts.is_some();
        let tail =
            order_tail(&low).filter(|&n| !literal || (more && low[..low.len() - n].trim_end().ends_with([',', ';', '.', ':'])));
        match starts.or(when).map(|w| w.len() + 1).or(tail) {
            Some(n) if n < t.len() => part = &t[..t.len() - n],
            _ => return t,
        }
    }
}

/// The order key of a part after the first, from the words `sep` before it (and the lead, for the second part).
fn order_key(sep: &str, second: bool, lead: &str, last: i32, top: i32) -> i32 {
    let mut kind = sep_kind(sep);
    if second && kind == 0 {
        // "Before you press B, press A"; "After you press A, press B".
        let l = lead.to_lowercase();
        let has = |x: &str| l.split(|c: char| !c.is_alphanumeric()).any(|w| w == x);
        kind = if has("before") { -1 } else { i32::from(has("after")) };
    }
    match kind {
        1 => top + 2,
        -1 => last - 1,
        _ => last,
    }
}

/// What of a part was not understood: a fill keeps its "Field: value" entries and names the others.
fn not_understood(part: &str, e: &[Effect]) -> Vec<String> {
    match fill_entries(part) {
        Some(es) => es.into_iter().filter(|p| entry(p).is_none()).map(String::from).collect(),
        None if e.is_empty() => vec![part.to_string()],
        None => vec![],
    }
}

/// Turns each write with no field into an append.
fn writes_to_appends(e: &mut [Effect]) {
    for x in e.iter_mut() {
        if let Effect::Write { field: None, text } = x {
            *x = Effect::Append { text: std::mem::take(text) };
        }
    }
}

/// Words that put text after what is there: "on a new line", "at the end", "at the bottom".
fn at_end(s: &str) -> bool {
    const END: [&str; 6] = ["new line", "fresh line", "next line", "at the end", "at the bottom", "to the end"];
    let l = s.to_ascii_lowercase();
    END.iter().any(|w| l.contains(w))
}

/// Words that run into the next one: a box's name after them is part of the sentence.
const RUNS_ON: [&str; 28] = [
    "my", "your", "his", "her", "its", "our", "their", "the", "a", "an", "this", "that", "to", "of", "by", "from", "for", "with",
    "in", "on", "at", "or", "is", "new", "no", "any", "per", "about",
];

/// "fill in First name Sam, City Dhaka": the boxes on screen say where each name ends, so it reads as
/// "First name: Sam, City: Dhaka". An entry that starts with no box's name is left as it was.
/// `title`: the window's, read with `screen`; "in sc board" after a value is cut only when it names that window.
pub fn with_names(request: &str, screen: &[Item], title: &str) -> String {
    let low = request.to_ascii_lowercase();
    let Some(at) = low.match_indices("fill ").map(|m| m.0).find(|&i| i == 0 || !low.as_bytes()[i - 1].is_ascii_alphanumeric())
    else {
        return request.to_string();
    };
    let (mut colons, mut seps, mut cuts) = (vec![], vec![], vec![]);
    for e in fill_entries(&request[at..]).unwrap_or_default().into_iter().filter(|e| !e.contains(':')) {
        let off = e.as_ptr() as usize - request.as_ptr() as usize;
        let n = screen
            .iter()
            .filter(|c| boxes(c.kind) && !c.name.trim().is_empty())
            .map(|c| c.name.trim().len())
            .filter(|&n| {
                e.get(..n).is_some_and(|h| screen.iter().any(|c| boxes(c.kind) && c.name.trim().eq_ignore_ascii_case(h)))
            })
            .filter(|&n| e[n..].starts_with(' ') && !e[n..].trim().is_empty())
            .max();
        colons.extend(n.map(|n| off + n));
        let Some(n) = n else { continue };
        let v = e[n..].to_ascii_lowercase();
        // "fill City with Dhaka": the word between the box and its value is part of neither.
        if v.starts_with(" with ") {
            cuts.push((off + n + 1, off + n + 6));
        }
        // r33y: "first name Maya city Dhaka phone 5550142": each box named after the first starts an entry. Not one the
        // words before it run into: "notes call my phone tomorrow" is one value (r33rh).
        let starts = |k: usize| v[..k].split_whitespace().last().is_some_and(|w| !RUNS_ON.contains(&w));
        for c in screen.iter().filter(|c| boxes(c.kind) && !c.name.trim().is_empty()) {
            let name = c.name.trim().to_ascii_lowercase();
            if let Some(k) = v.match_indices(&format!(" {name} ")).map(|m| m.0).find(|&k| starts(k)) {
                seps.push(off + n + k);
                colons.push(off + n + k + 1 + name.len());
            }
        }
        // r33y: "first name Maya in sc board then ...": the window named after the value is not part of it.
        let names_box =
            |t: &str| screen.iter().any(|c| boxes(c.kind) && t.trim_start_matches("the ").eq_ignore_ascii_case(c.name.trim()));
        if let Some(k) = v.find(" in ") {
            let tail = &v[k + 4..];
            let end = tail
                .split_whitespace()
                .position(|w| STARTS.contains(&w))
                .map_or(tail.len(), |i| tail.match_indices(char::is_whitespace).nth(i - 1).map_or(0, |m| m.0));
            let place = tail[..end].trim();
            // r33rh: "notes Meet in the lobby" keeps its words; only the window's own name goes.
            let title = title.to_lowercase();
            let titled = place
                .split(|c: char| !c.is_alphanumeric())
                .filter(|w| !w.is_empty() && *w != "the")
                .all(|w| title.split(|c: char| !c.is_alphanumeric()).any(|t| t == w));
            if !place.is_empty() && place.split_whitespace().count() <= 4 && !names_box(place) && titled {
                cuts.push((off + n + k, off + n + k + 4 + end));
            }
        }
    }
    let mut out = request.to_string();
    // Inserted marks and cut places, last first so each place still holds.
    let mut edits: Vec<(usize, Option<usize>, char)> = colons.into_iter().map(|i| (i, None, ':')).collect();
    edits.extend(seps.into_iter().map(|i| (i, None, ',')));
    edits.extend(cuts.into_iter().map(|(a, b)| (a, Some(b), ' ')));
    edits.sort_by_key(|e| std::cmp::Reverse(e.0));
    for (i, cut, mark) in edits {
        match cut {
            Some(end) => drop(out.drain(i..end)),
            None => out.insert(i, mark),
        }
    }
    out
}

/// "fill in A: 1, B: 2 and C: 3": its entries, none empty.
fn fill_entries(part: &str) -> Option<Vec<&str>> {
    let (verb, rest) = part.split_once(char::is_whitespace)?;
    let low = rest.trim_start().to_ascii_lowercase();
    // r33y: "fill first name Maya" too.
    let list = verb.eq_ignore_ascii_case("fill").then(|| {
        let r = rest.trim_start();
        match low.starts_with("in ") || low.starts_with("out ") {
            true => &r[r.find(' ').unwrap_or(r.len())..],
            false => r,
        }
    })?;
    Some(list.split([',', ';']).flat_map(|p| p.split(" and ")).map(str::trim).filter(|p| !p.is_empty()).collect())
}

/// One "Field: value" entry.
fn entry(p: &str) -> Option<Effect> {
    let (f, v) = p.split_once(':')?;
    let v = value(v)?;
    (!f.trim().is_empty()).then(|| Effect::Write { field: Some(f.trim().to_string()), text: v })
}

/// A value to write: quoted, or plain words with no "in ..." or "on ..." after them ("5550142 in SC Board"
/// could be the value or the value and a place, so it is neither).
fn value(v: &str) -> Option<String> {
    let v = v.trim();
    if let Some((t, after)) = lead_quote(v) {
        return after.trim().is_empty().then_some(t).filter(|t| !t.trim().is_empty());
    }
    let low = v.to_ascii_lowercase();
    let v = v.trim_matches(is_quote).trim();
    (!v.is_empty() && !low.contains(" in ") && !low.contains(" on ")).then(|| v.to_string())
}

/// One part of a request: what it writes, picks or presses, by its first word.
fn effect(part: &str) -> Vec<Effect> {
    let (verb, rest) = part.split_once(char::is_whitespace).unwrap_or((part, ""));
    let verb = verb.to_ascii_lowercase();
    let rest = rest.trim();
    match verb.as_str() {
        "write" | "type" | "put" | "enter" => write_part(rest),
        "fill" => fill_entries(part).unwrap_or_default().into_iter().filter_map(entry).collect(),
        "set" => set_part(rest),
        "choose" | "select" | "pick" => choose_part(rest),
        "press" | "click" | "tap" | "hit" => press_part(rest),
        "turn" | "switch" => turn_part(rest),
        // r33y: "tick wrap lines".
        "tick" | "untick" => turn_part(&format!("{} {rest}", if verb == "tick" { "on" } else { "off" })),
        "add" | "append" => {
            let q = quoted(rest);
            q.first().map(|(a, b)| Effect::Append { text: rest[*a..*b].to_string() }).into_iter().collect()
        }
        "rename" => rename_part(rest),
        // "sort the laptops by Price": that order chosen in the Sort box (r32b).
        "sort" => {
            let by = rest.strip_prefix("by ").or_else(|| cut(rest, " by ").1).unwrap_or("");
            name_of(by.trim_end_matches(['.', '!']))
                .map(|option| Effect::Choose { field: Some("Sort".into()), option })
                .into_iter()
                .collect()
        }
        v if RESULTS.contains(&v) && !rest.starts_with(|c: char| is_quote(c)) => vec![Effect::Result { verb: v.into() }],
        _ => vec![],
    }
}

/// "Write", "type", "put" or "enter": the text, and the box it goes in.
fn write_part(rest: &str) -> Vec<Effect> {
    // "Maya as First name, Dhaka as City": each value with its box, or none when any piece has no "as".
    if lead_quote(rest).is_none() && cut(rest, " as ").1.is_some() {
        let pieces = rest.split([',', ';']).flat_map(|p| p.split(" and ")).map(str::trim).filter(|p| !p.is_empty());
        let out: Option<Vec<Effect>> = pieces
            .map(|p| {
                let (v, f) = cut(p, " as ");
                Some(Effect::Write { field: Some(name_of(f?)?), text: value(v)? })
            })
            .collect();
        return out.unwrap_or_default();
    }
    let into = [" in ", " into "].iter().filter_map(|w| cut(rest, w).1.map(|_| cut(rest, w).0)).min_by_key(|t| t.len());
    let (text, after) = match lead_quote(rest) {
        // A quoted "my email" is literal text or a description: unsure, so no effect is guessed (r32l).
        Some((t, _)) if described(&t) => return vec![],
        Some((t, after)) => (t, after),
        None => match into {
            // "type it in Body": what "it" is, the parser does not know.
            Some(t) if ["it", "this", "that", "them", "these", "those"].contains(&norm(t).as_str()) => return vec![],
            Some(t) => (t.trim().to_string(), &rest[t.len()..]),
            // "type hello": a few plain words are the text; "write a poem" or "type it" are not.
            _ => {
                const NOT: [&str; 17] = [
                    "a",
                    "an",
                    "the",
                    "some",
                    "my",
                    "your",
                    "this",
                    "that",
                    "it",
                    "his",
                    "her",
                    "their",
                    "our",
                    "something",
                    "down",
                    "out",
                    "up",
                ];
                let t = rest.trim_end_matches(['.', '!']).trim();
                let w: Vec<&str> = t.split_whitespace().collect();
                let plain = (1..=3).contains(&w.len()) && !NOT.contains(&w[0].to_lowercase().as_str());
                return plain.then(|| Effect::Write { field: None, text: t.to_string() }).into_iter().collect();
            }
        },
    };
    // After the text: nothing, or the box it goes in. "on a new line at the end" is not understood.
    let a = after.trim().trim_end_matches(['.', ',', '!']);
    let low = a.to_ascii_lowercase();
    let field = match ["in ", "into "].iter().find(|w| low.starts_with(*w)) {
        Some(w) => name_of(&a[w.len()..]),
        None if a.is_empty() => None,
        None if at_end(&low) && !low.contains(is_quote) => {
            return (!text.trim().is_empty()).then_some(Effect::Append { text }).into_iter().collect();
        }
        None => return vec![],
    };
    (!text.trim().is_empty()).then_some(Effect::Write { field, text }).into_iter().collect()
}

/// "Set": a box to a value, or a switch on or off.
fn set_part(rest: &str) -> Vec<Effect> {
    // "set A to 1, B to 2 and C to 3": several, when every piece has its "to".
    let pieces: Vec<&str> = match rest.contains(is_quote) {
        true => vec![],
        false => rest.split([',', ';']).flat_map(|p| p.split(" and ")).map(str::trim).filter(|p| !p.is_empty()).collect(),
    };
    let many = pieces.len() > 1 && pieces.iter().all(|p| cut(p, " to ").1.is_some());
    let pieces = if many { pieces } else { vec![rest] };
    let mut out = vec![];
    for p in pieces {
        let (f, Some(v)) = cut(p, " to ") else { return vec![] };
        let on = v.trim().trim_end_matches(['.', '!']).trim().to_ascii_lowercase();
        match (name_of(f), on.as_str(), value(v)) {
            (Some(name), "on" | "off", _) => out.push(Effect::Switch { name, on: on == "on" }),
            (None, _, _) if many => return vec![],
            (field, _, Some(text)) => out.push(Effect::Write { field, text }),
            _ => return vec![],
        }
    }
    out
}

/// "Choose": an option, and the box it is chosen in.
fn choose_part(rest: &str) -> Vec<Effect> {
    // "Japan as the Country", "Large for the size".
    let (option, field) = [" as ", " for "].iter().map(|w| cut(rest, w)).find(|c| c.1.is_some()).unwrap_or((rest, None));
    let mut field = field.and_then(name_of);
    // "Japan in Country", "from the Country list": the place named is the field (review 9b, #8); "from the
    // list in SC Board" and "Row 37, in SC Board" name where, not which field.
    let option = [" from ", " in ", " on "].iter().fold(option, |o, w| {
        let (o, at) = cut(o, w);
        if field.is_none() && *w != " on " && !o.trim_end().ends_with(',') {
            field = at.and_then(name_of);
        }
        o
    });
    // "the Large size": a lower-case last word after a named option is its box.
    let option = option.trim().trim_end_matches(['.', ',', '!']);
    let w: Vec<&str> = option.split_whitespace().skip_while(|w| w.eq_ignore_ascii_case("the")).collect();
    let (option, field) = match (field, w.split_last()) {
        (None, Some((last, head)))
            if !head.is_empty()
                && last.chars().all(|c| c.is_ascii_lowercase())
                && head.iter().any(|h| h.starts_with(char::is_uppercase)) =>
        {
            (head.join(" "), Some(last.to_string()))
        }
        (f, _) => (option.to_string(), f),
    };
    name_of(&option).map(|option| Effect::Choose { field, option }).into_iter().collect()
}

/// "Press": the control's name, once or more.
fn press_part(rest: &str) -> Vec<Effect> {
    let rest = rest.strip_prefix("on ").unwrap_or(rest);
    let rest = rest.strip_prefix("the ").unwrap_or(rest);
    // "hit Bold after": when, not the name.
    let t = rest.trim_end_matches(['.', ',', '!', ' ']);
    let rest = [" after that", " afterwards", " after", " too", " as well"]
        .iter()
        .find_map(|w| {
            t.len().checked_sub(w.len()).filter(|&i| t.get(i..).is_some_and(|e| e.eq_ignore_ascii_case(w))).map(|i| &t[..i])
        })
        .unwrap_or(rest);
    // "press 'Bold' twice in the editor": the count comes before the place (review 8b).
    let (name, n) = match lead_quote(rest) {
        Some((t, tail)) => (Some(t), times([" in ", " on "].iter().fold(tail, |t, w| cut(t, w).0)).1),
        // "Add to cart" keeps its "to": only "in ..." and a trailing "button" go.
        None => {
            let n = cut(rest, " in ").0.trim().trim_end_matches([',', '.', ';', ':', '!']);
            // "No thanks on the Offer page": a page or window after "on" is where, not the name.
            let n = match cut(n, " on ") {
                (h, Some(t))
                    if t.split_whitespace()
                        .last()
                        .is_some_and(|w| ["page", "window", "screen", "dialog"].contains(&w.to_ascii_lowercase().as_str())) =>
                {
                    h.trim()
                }
                // "Send on SC Board": "on" may start a place or be part of the name; unsure.
                (_, Some(_)) => return vec![],
                _ => n,
            };
            let (n, k) = times(n);
            let n = [" button", " link", " tab", " key"].iter().fold(n, |n, w| n.strip_suffix(w).unwrap_or(n));
            let n = n.trim_matches(is_quote);
            // More than a name: "No, thanks", "Bold after writing 'x' in Body".
            let odd = n.contains(',') || n.contains(is_quote) || n.split_whitespace().count() > 4;
            (name_of(n.split_whitespace().next().unwrap_or("")).filter(|_| !odd).map(|_| n.to_string()), k)
        }
    };
    // "press Bold twice" is two presses, each to be proven by its own (review 8, B11).
    // "bold e click koro": the word after "click" is Bangla for "do", no name.
    let name = name.filter(|n| !crate::planner::is_keys(n) && !["koro", "koren", "kore", "dao", "den"].contains(&n.as_str()));
    name.map(|name| vec![Effect::Press { name }; n]).unwrap_or_default()
}

/// "Turn on" or "turn off": a switch.
fn turn_part(rest: &str) -> Vec<Effect> {
    // "turn on Wrap lines" or "turn Wrap lines on".
    let n = cut(rest, " in ").0.trim().trim_end_matches(['.', '!']);
    let l = n.to_ascii_lowercase();
    let (name, on) = match () {
        _ if l.starts_with("on ") => (&n[3..], true),
        _ if l.starts_with("off ") => (&n[4..], false),
        _ if l.ends_with(" on") => (&n[..n.len() - 3], true),
        _ if l.ends_with(" off") => (&n[..n.len() - 4], false),
        _ => return vec![],
    };
    // "the Wrap lines switch": the kind of control is not its name.
    let name = [" switch", " checkbox", " toggle"].iter().fold(name.trim(), |n, w| match n.to_ascii_lowercase().ends_with(w) {
        true => &n[..n.len() - w.len()],
        false => n,
    });
    name_of(name).map(|name| Effect::Switch { name, on }).into_iter().collect()
}

/// "Rename": a file from one name to another.
fn rename_part(rest: &str) -> Vec<Effect> {
    let (from, Some(to)) = cut(rest, " to ") else { return vec![] };
    let clean = |s: &str| s.trim().trim_matches(is_quote).trim().to_string();
    // "the file draft.txt" is "draft.txt".
    let mut from = from.trim();
    for w in ["the ", "file ", "folder "] {
        if from.get(..w.len()).is_some_and(|h| h.eq_ignore_ascii_case(w)) {
            from = &from[w.len()..];
        }
    }
    // A name ends at its extension: "final.txt in sc-files" is "final.txt", "notes in May.txt" stays whole.
    // Without one, words like "in ..." after it cannot be told from the name.
    let to = to.trim().trim_end_matches(['.', ',', '!']);
    let words: Vec<&str> = to.split_whitespace().collect();
    let ext = |w: &str| {
        let w = w.trim_matches(|c: char| is_quote(c) || c == ',');
        w.rsplit_once('.')
            .is_some_and(|(a, e)| !a.is_empty() && (1..=5).contains(&e.len()) && e.chars().all(char::is_alphanumeric))
    };
    let to = match words.iter().position(|w| ext(w)) {
        Some(i) if words.get(i + 1).is_none_or(|w| ["in", "on"].contains(&w.to_ascii_lowercase().as_str())) => {
            words[..=i].join(" ")
        }
        Some(_) => return vec![],
        None if [" in ", " on "].iter().any(|w| to.to_ascii_lowercase().contains(w)) => return vec![],
        None => to.to_string(),
    };
    let (from, to) = (clean(from), clean(to.trim_end_matches(',')));
    (!from.is_empty() && !to.is_empty()).then_some(Effect::Rename { from, to }).into_iter().collect()
}

pub(super) fn boxes(k: Kind) -> bool {
    matches!(k, Kind::Edit | Kind::Document | Kind::ComboBox)
}

pub(super) fn written(a: &Act) -> Option<&str> {
    match a {
        Act::Do(Action::SetText(t) | Action::Type(t) | Action::Append(t)) | Act::Type(t) => Some(t),
        _ => None,
    }
}

/// A write that sets a box's words, not a line added to them.
pub(super) fn writes(a: &Act) -> bool {
    matches!(a, Act::Do(Action::SetText(_) | Action::Type(_)) | Act::Type(_))
}

pub(super) fn pressed(a: &Act) -> bool {
    matches!(a, Act::Do(Action::Press | Action::Select | Action::SetSwitch(true)) | Act::Click { .. })
}
