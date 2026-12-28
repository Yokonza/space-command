//! r39l: the order as the person finally means it, before anything runs. "press bold but first type hi": code puts the
//! parts in the order they are to happen. "put Dhaka, no wait, Khulna": the small AI says the order again without what
//! was taken back, "the same in sc notes" becomes an order of its own; only the person's own words may be in it.

use super::*;

/// Text in quotes covered, so its words are never read as part of the order. Every byte keeps its place.
fn covered(s: &str) -> String {
    let mut b = s.to_ascii_lowercase().into_bytes();
    for (from, to) in crate::effects::quoted(s) {
        b[from..to].fill(b'_');
    }
    String::from_utf8(b).unwrap_or_default()
}

/// How the word of an order starts: "press", "typed", "saving".
#[rustfmt::skip]
pub(super) const ORDERS: [&str; 25] = [
    "press", "click", "typ", "writ", "open", "select", "put", "sav", "clos", "scroll", "delet", "mak", "clear", "tick",
    "check", "choos", "turn", "switch", "mov", "copy", "copi", "renam", "remov", "fill", "enter",
];

/// "before you save, write hi" is "write hi, then save": the parts in the order they are to happen.
pub(super) fn in_order(request: &str) -> String {
    let r = request.trim().trim_end_matches(['.', '!']);
    // "once you get a reply, send it" is no order to get a reply.
    if sc_core::rules::changes(r) && waits::held(r, r, "send").is_some() {
        return request.into();
    }
    let low = covered(r);
    let part = |s: &str| {
        let s = s.trim().trim_matches([',', ';', ' ']);
        let cut = |s: &str, leads: &[&str]| -> String {
            leads.iter().find_map(|l| sc_core::text::after(s, l)).unwrap_or(s).trim().into()
        };
        cut(&cut(s, &["then "]), &["you have ", "you've ", "you ", "i have ", "i've ", "i ", "that "])
    };
    let join = |a: &str, b: &str| {
        let (a, b) = (part(a), part(b));
        // "write call me after you land in the body": all of it is text to write, no second order.
        let writes = ["write ", "type ", "put ", "say ", "note "].iter().any(|v| sc_core::text::after(&b, v).is_some());
        let placed = [" in ", " on ", " into ", " to "].iter().any(|p| b.contains(p)) || !crate::effects::quoted(&b).is_empty();
        let order = a.to_lowercase().split(' ').any(|w| ORDERS.iter().any(|o| w.starts_with(o)));
        if writes && !placed && !order {
            return None;
        }
        (a.split(' ').count() > 1 && !b.is_empty()).then(|| format!("{a}, then {b}"))
    };
    // "before A, B": B then A. "after A, B": A then B.
    for (lead, turned) in [("before ", true), ("after ", false), ("once ", false)] {
        if low.starts_with(lead)
            && let Some(c) = low.find(", ")
        {
            let (a, b) = (&r[lead.len()..c], &r[c + 2..]);
            // "after 5 minutes, ..." is a time.
            let time = a.starts_with(|c: char| c.is_ascii_digit()) || a.split(' ').count() < 2 && !turned;
            if !time {
                return if turned { join(b, a) } else { join(a, b) }.unwrap_or(request.into());
            }
        }
    }
    // "after you set A to 2 press B": no comma, the last press is where the second part starts.
    if low.starts_with("after you ") && !low.contains(", ") {
        let last = [" press ", " click ", " hit "].iter().filter_map(|v| low.rfind(v)).max();
        if let Some(i) = last.filter(|i| *i > "after you press".len()) {
            return join(&r["after ".len()..i], &r[i..]).unwrap_or(request.into());
        }
    }
    // "A but first B", "A once you have B", "A, tar age B": B then A.
    for mid in [
        ", but first ",
        " but first ",
        ", but before that ",
        " but before that ",
        " once you have ",
        " once you've ",
        ", tar age ",
        " tar age ",
        " after you have ",
        " after you ",
    ] {
        if let Some(i) = low.find(mid) {
            return join(&r[i + mid.len()..], &r[..i]).unwrap_or(request.into());
        }
    }
    request.into()
}

/// The longest first: "no wait" before "no".
const BACK: [&str; 28] = [
    ", hang on no, ",
    ", hang on, no, ",
    ", sorry i meant ",
    ", sorry i mean ",
    ", no sorry ",
    ", oops i meant ",
    " no sorry ",
    ", actually no, ",
    ", no, wait, ",
    ", no wait, ",
    ", wait no, ",
    ", no wait ",
    ", wait no ",
    ", oops, ",
    ", oops ",
    ", i meant ",
    ", i mean ",
    " i mean ",
    ", scratch that, ",
    ", scratch that ",
    ", or rather ",
    ", actually ",
    " actually ",
    ", make that ",
    ", thuri, ",
    " na na ",
    ", no, ",
    ", correction, ",
];

/// "put Dhaka, no wait, Khulna in the city box" is "put Khulna in the city box": what was taken back is what stands
/// where the new words fit: from the same word on ("row 1, actually row 3"), the last number for a number, else as
/// many words just before as the new ones are.
pub(super) fn corrected(request: &str) -> String {
    const END: [&str; 14] = ["in", "on", "into", "to", "for", "at", "of", "and", "then", "likho", "lekho", "dao", "e", "te"];
    let low = covered(request);
    let Some((at, mark)) =
        BACK.iter().filter_map(|m| Some((low.find(m)?, *m))).min_by_key(|x| (x.0, std::cmp::Reverse(x.1.len())))
    else {
        return request.into();
    };
    let (before, after) = (&request[..at], &request[at + mark.len()..]);
    let bare = |w: &str| w.trim_matches(|c: char| !c.is_alphanumeric()).to_lowercase();
    let (b, a): (Vec<&str>, Vec<&str>) = (before.split_whitespace().collect(), after.split_whitespace().collect());
    let Some(first) = a.first().map(|w| bare(w)) else { return request.into() };
    // "make that bold": an order, nothing taken back.
    if mark.contains("make that") && ["bold", "italic", "big", "bigger", "red"].contains(&first.as_str()) {
        return request.into();
    }
    // "actually don't", "no wait, leave it": the whole order is taken back, never a part of it. "i mean it" is said, not corrected.
    const OFF: [&str; 11] = ["don't", "don’t", "dont", "not", "leave", "keep", "never", "nevermind", "forget", "cancel", "stop"];
    if OFF.contains(&first.as_str()) || mark.contains("i mean ") && first == "it" {
        return request.into();
    }
    // "delete a.txt, actually move it to notes": the other order for the same thing.
    if b.len() > 1 && a.len() > 2 && bare(a[1]) == "it" && ORDERS.iter().any(|o| first.starts_with(o)) {
        return [&a[..1], &b[1..], &a[2..]].concat().join(" ");
    }
    let ends = |w: &str| END.contains(&bare(w).as_str());
    // The new words: up to a place, a comma or the end.
    let mut n = 0;
    for w in &a {
        if n > 0 && ends(w) {
            break;
        }
        n += 1;
        if w.ends_with([',', ';']) {
            break;
        }
    }
    let number = |w: &str| bare(w).starts_with(|c: char| c.is_ascii_digit());
    let same = b.iter().rposition(|w| bare(w) == first).or_else(|| b.iter().rposition(|w| number(w) && number(&first)));
    // "i actually like it": with no comma only the same word or a number again takes something back.
    if same.is_none() && [" actually ", " i mean "].contains(&mark) {
        return request.into();
    }
    let (from, to) = match same {
        Some(i) => {
            let end = (i + 1..b.len()).find(|&j| ends(b[j]) || b[j - 1].ends_with(',')).unwrap_or(b.len());
            (i, if number(&first) { i + 1 } else { end })
        }
        None => {
            let mut i = b.len();
            while i > 0 && b.len() - i < n && !(ends(b[i - 1]) || b.len() - i > 0 && (b[i - 1].ends_with(',') || i == 1)) {
                i -= 1;
            }
            (i, b.len())
        }
    };
    if from == to {
        return request.into();
    }
    let new = a[..n].join(" ");
    let out = match to == b.len() {
        // "make that tuesday, in the body": the comma belonged to the slip.
        true if a.get(n).is_some_and(|w| ends(w)) => {
            [b[..from].join(" "), new.trim_end_matches(',').into(), a[n..].join(" ")].join(" ").trim().into()
        }
        true => [&b[..from], &a[..]].concat().join(" "),
        // "write eggs in the body, sorry i mean rice": the new words go where the old ones were.
        false => [b[..from].join(" "), new.trim_end_matches(',').into(), b[to..].join(" "), a[n..].join(" ")].join(" "),
    };
    let out = out.trim().to_string();
    // Taken back twice.
    if out.len() < request.len() { corrected(&out) } else { out }
}

/// "write X in A and the same in B": the first order, and what the same is to go into.
fn the_same(request: &str) -> Option<(&str, &str)> {
    let low = covered(request);
    let at = [" and the same", ", the same", " ar same", " and also in ", " and also on ", ", also in "]
        .iter()
        .filter_map(|m| Some((low.find(m)?, *m)))
        .min()?;
    let rest = &low[at.0 + at.1.len()..];
    let place = match at.1.contains("also") {
        true => at.0 + at.1.len(),
        // "the same number in the city box"
        false => {
            let i = [" in ", " on ", " for ", " into "].iter().filter_map(|p| rest.find(p).map(|i| i + p.len())).min()?;
            if rest[..i].split_whitespace().count() > 3 {
                return None;
            }
            at.0 + at.1.len() + i
        }
    };
    let place = request[place..].trim().trim_end_matches(['.', '!', ',']);
    let place = [" as well", " too", " please"].iter().fold(place, |p, e| p.strip_suffix(e).unwrap_or(p));
    (!place.is_empty() && place.split(' ').count() <= 6).then_some((request[..at.0].trim(), place))
}

/// The text the order writes: in quotes, or between its verb and its place.
fn text_of(order: &str) -> Option<String> {
    if let Some(&(a, b)) = crate::effects::quoted(order).first() {
        return Some(order[a..b].to_string());
    }
    let rest = ["write ", "put ", "type ", "enter "].iter().find_map(|v| sc_core::text::after(order, v))?;
    let end = [" in ", " into ", " on "].iter().filter_map(|p| rest.find(p)).min()?;
    Some(rest[..end].trim().into())
}

/// The orders of "... and the same in B": B another window, or another box of the same one.
fn both(first: &str, place: &str, titles: &[String]) -> Option<Vec<String>> {
    let short = |t: &String| {
        t.split([" - ", " | "].iter().find(|s| t.contains(**s)).copied().unwrap_or("\u{0}"))
            .next()
            .unwrap_or("")
            .trim()
            .to_string()
    };
    let low = first.to_lowercase();
    let there = titles.iter().find(|t| plan::named_at(&place.to_lowercase(), t).is_some());
    if let Some(b) = there {
        let a = titles.iter().find(|t| *t != b && plan::named_at(&low, t).is_some())?;
        let at = plan::named_at(&low, a)?;
        let end = at + short(a).len();
        // "the same in the title of my diary": its own box too.
        let second = match (place.to_lowercase().trim_start_matches("the ") == short(b).to_lowercase(), text_of(first)) {
            (false, Some(t)) => format!("put {t} in {place}"),
            _ => format!("{}{}{}", first.get(..at)?, short(b), first.get(end..)?),
        };
        return Some(vec![first.into(), second]);
    }
    Some(vec![format!("{first} and put {} in {place}", text_of(first)?)])
}

/// Where the order says that something is to be done in this window: "in Spannerly", "on the bill page".
pub(super) fn place_at(low: &str, title: &str) -> Option<usize> {
    let name = title.split([" - ", " | "].iter().find(|s| title.contains(**s)).copied().unwrap_or("\u{0}")).next()?;
    let name = name.trim().to_lowercase();
    if name.chars().count() < 3 {
        return None;
    }
    // "in the body" is a box, also when a window is called Body.
    ["in {}", "on {}", "in the {} page", "in the {} window", "on the {} page", "on the {} window"].iter().find_map(|p| {
        let place = p.replace("{}", &name);
        low.match_indices(&place).map(|m| m.0).find(|&i| {
            let end = low[i + place.len()..].chars().next();
            !low[..i].ends_with(char::is_alphanumeric) && !end.is_some_and(char::is_alphanumeric)
        })
    })
}

/// "in A put x and y, then in B tick z. save it": one order for each window, in the order said. None: one window, a value
/// that goes from one to the other, or words that do not say where.
fn by_window(order: &str, titles: &[String]) -> Option<Vec<String>> {
    let low = covered(order);
    // A new sentence, a "then", or the name of a window after a comma or an "and".
    let mut cuts = vec![0];
    for mark in [". ", "; ", ", then ", ", and then ", " and then ", " then "] {
        cuts.extend(low.match_indices(mark).map(|m| m.0 + mark.len()));
    }
    for mark in [", ", ", and ", " and ", ", but "] {
        let named = |at: usize| titles.iter().any(|t| place_at(&low[at..], t) == Some(0));
        cuts.extend(low.match_indices(mark).map(|m| m.0 + mark.len()).filter(|at| named(*at)));
    }
    cuts.sort_unstable();
    cuts.dedup();
    cuts.push(order.len());
    let mut out: Vec<(&String, usize, usize)> = vec![];
    for c in cuts.windows(2) {
        let piece = &low[c[0]..c[1]];
        let hits: Vec<&String> = titles.iter().filter(|t| place_at(piece, t).is_some()).collect();
        match (&hits[..], out.last_mut()) {
            ([], Some(last)) => last.2 = c[1],
            ([one], Some(last)) if last.0 == *one => last.2 = c[1],
            ([one], _) => out.push((one, c[0], c[1])),
            _ => return None,
        }
    }
    let ws = |t: &str| super::proven::words(t);
    let fits = |o: &(&String, usize, usize)| {
        let words = ws(&low[o.1..o.2]);
        // "put it in B", "the total from A": the value is somewhere else.
        let points = |w: &str| ["it", "that", "them", "same"].contains(&w);
        let puts = |w: &str| ["put", "write", "type", "enter", "paste", "copy", "add", "use"].contains(&w);
        let from = |t: &&String| {
            let name = ws(t.split(" - ").next().unwrap_or(""));
            words.windows(name.len() + 1).any(|w| w[0] == "from" && w[1..] == name[..])
        };
        let elsewhere = words.first().is_some_and(|w| points(w))
            || words.windows(2).any(|w| puts(&w[0]) && points(&w[1]))
            || words.iter().take(3).any(|w| w == "same")
            // "the guest is the customer in B": the value is there.
            || words.windows(2).any(|w| w[0] == "is" && w[1] == "whoever")
            || low[o.1..o.2].split_once(" is the ").is_some_and(|(_, r)| place_at(r, o.0).is_some())
            || titles.iter().any(|t| from(&t));
        words.len() > ws(o.0.split(" - ").next().unwrap_or("")).len() + 2 && !elsewhere
    };
    let named: std::collections::HashSet<&String> = out.iter().map(|o| o.0).collect();
    if named.len() < 2 || order.contains('?') || !out.iter().all(fits) {
        return None;
    }
    let end = |t: &str| {
        let t = t.trim().trim_end_matches([',', ';']);
        [" and", " then", " but"].iter().fold(t, |t, w| t.strip_suffix(w).unwrap_or(t)).trim_end_matches([',', ' ']).to_string()
    };
    Some(out.iter().map(|o| end(&order[o.1..o.2])).collect())
}

/// r39zi: "rename C:/x/a.txt to b.txt and open discord": the file action alone, then the order about the PC or the
/// reminder. As one order only the file part was done, and the rest was not even named.
fn file_first(order: &str, known: &sc_core::pc::Known) -> Option<(String, String)> {
    let quoted = crate::effects::quoted(order);
    [" and then ", " and ", " then "].iter().flat_map(|j| order.match_indices(j)).find_map(|(at, j)| {
        let (a, b) = (order[..at].trim_end_matches(','), order[at + j.len()..].trim());
        let own = sc_core::pc::orders(b, known).is_some() || b.to_lowercase().starts_with("remind me ");
        (!quoted.iter().any(|q| (q.0..q.1).contains(&at)) && own && crate::files::asked(a).is_some())
            .then(|| (a.to_string(), b.to_string()))
    })
}

impl Planner {
    /// The orders the person finally means; the words themselves when nothing was taken back or said to be the same.
    pub(super) async fn finally(&self, request: &str) -> Vec<String> {
        // A follow-up ("no, the second one", "do the same in sc notes") has its own fixed code.
        if self.origin != Origin::Person || self.mode != Mode::Act || !self.model.small() || follow::follow(request).is_some() {
            return vec![request.into()];
        }
        if let Some(parts) = facts::question_first(request) {
            return parts;
        }
        let order = in_order(&corrected(request));
        // The window list of the task before is over: Hands would refuse to name the windows.
        *self.kit.scope.lock().expect("scope") = None;
        if let Some((first, place)) = the_same(&order)
            && let Ok(Reply::Windows(ws)) = self.hands(Cmd::Windows).await
            && let Some(all) = both(first, place, &ws.into_iter().map(|w| w.title).collect::<Vec<_>>())
        {
            return all;
        }
        let places = [" in ", " on ", "in ", "on "].iter().map(|p| order.to_lowercase().matches(p).count()).max();
        if places > Some(1)
            && let Ok(Reply::Windows(ws)) = self.hands(Cmd::Windows).await
            && let Some(all) = by_window(&order, &ws.into_iter().filter(|w| !w.ours).map(|w| w.title).collect::<Vec<_>>())
        {
            return all;
        }
        if let Some((a, b)) = file_first(&order, &self.known_now().0) {
            return vec![a, b];
        }
        vec![order]
    }

    /// Several orders of one breath ("... and the same in sc notes"), one after another; what stops one stops the rest.
    pub(super) async fn run_each(
        &self,
        orders: &[String],
        mut again: (Option<follow::Follow>, Option<&str>),
        held: &mut Option<String>,
        on: &mut (dyn FnMut(Update) + Send),
    ) -> Report {
        let (mut all, mut left) = (Report::default(), self.budget());
        // "what's the total" and "put it in the note": what the first finds goes to the second apart from its words.
        let takes = matches!(orders, [a, b, ..] if facts::asks_only(a) && facts::takes_it(b));
        for (i, order) in orders.iter().enumerate() {
            let mut order = order.clone();
            if takes && i == 1 {
                left.value = all.value.clone();
                // It was no question about the window ("what is 5 plus 5"): the AI does both parts as one order.
                if left.value.is_none() {
                    order = format!("{}, {order}", orders[0]);
                }
            }
            let order = &order;
            let r = self.run_task(order, std::mem::take(&mut again), held, &mut left, on).await;
            if i == 0 {
                all = r;
            } else {
                // Said of a question that found nothing, it would deny the order after it.
                if all.reply.trim() == ledger::NOT_DONE {
                    all.reply.clear();
                }
                all.reply = format!("{} {}", all.reply.trim(), r.reply.trim()).trim().to_string();
                all.sends_if = r.sends_if.or(all.sends_if.take());
                all.outcome = match (all.outcome, r.outcome) {
                    (Some(Outcome::Done), Some(Outcome::Done)) => Some(Outcome::Done),
                    (Some(Outcome::Done), b) => b.or(Some(Outcome::PartlyDone)),
                    // A question before it has no outcome of its own.
                    (None, b) => b,
                    (a, _) => a,
                };
                // Counted on from the part before.
                (all.cost, all.calls) = (r.cost, r.calls);
                all.steps += r.steps;
                all.halted = r.halted;
                all.private |= r.private;
                all.ran.extend(r.ran);
                all.did.extend(r.did);
                all.checks.extend(r.checks);
                all.parts.extend(r.parts);
                all.receipt = match (all.receipt, r.receipt) {
                    (Some(a), Some(b)) => Some(format!("{}\n\n{b}", a.trim_end())),
                    (a, b) => a.or(b),
                };
                // A routine is made from the last task, in its window.
                if r.task.is_some() {
                    (all.task, all.window) = (r.task, r.window);
                }
                all.which = r.which.or(all.which);
            }
            let asked = all.reply.trim_end().ends_with('?');
            let unknown = takes && i == 0 && all.value.as_deref() == Some("");
            let over = unknown || asked || all.halted.is_some() || !matches!(all.outcome, None | Some(Outcome::Done));
            if over && i + 1 < orders.len() {
                all.reply = format!("{} I did not do the rest: {}.", all.reply.trim(), orders[i + 1..].join("; "));
                break;
            }
        }
        all
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parts_come_in_the_order_they_happen() {
        for (said, want) in [
            ("before you save, sc board needs hello in the body", "sc board needs hello in the body, then save"),
            ("after writing hi in the body of sc board, save it", "writing hi in the body of sc board, then save it"),
            ("after you set city to Rome in sc board press bold", "set city to Rome in sc board, then press bold"),
            ("press bold in sc board but first type hi all in the body", "type hi all in the body, then press bold in sc board"),
            (
                "save the note in sc board once you have typed done in the body",
                "typed done in the body, then save the note in sc board",
            ),
            ("bold press koro sc board e, tar age row 40 select koro", "row 40 select koro, then bold press koro sc board e"),
            // Told as they are.
            ("write call me after you land in the body", "write call me after you land in the body"),
            ("write eat well but first wash hands in the body", "write eat well but first wash hands in the body"),
            ("type hello but first press bold in sc board", "press bold in sc board, then type hello"),
            ("write 'before you go, call me' in the body", "write 'before you go, call me' in the body"),
            ("after 5 minutes, save it", "after 5 minutes, save it"),
            ("write hello and save it", "write hello and save it"),
        ] {
            assert_eq!(in_order(said), want);
        }
    }

    #[test]
    fn what_was_taken_back_goes() {
        for (said, want) in [
            ("put Dhaka, no wait, Khulna in the city box of sc board", "put Khulna in the city box of sc board"),
            ("put Rafi Khan, no wait, Sara Khan in the name", "put Sara Khan in the name"),
            ("write buy eggs in the body of sc board, sorry i mean buy rice", "write buy rice in the body of sc board"),
            ("type Rafi in the city, i mean the first name box of sc board", "type Rafi in the first name box of sc board"),
            ("sc board e city Sylhet na na Rajshahi likho", "sc board e city Rajshahi likho"),
            ("age 34, no sorry 43, on the form page", "age 43 on the form page"),
            ("write see you monday, make that tuesday, in the body", "write see you tuesday in the body"),
            ("select row 1, actually row 3 in sc board", "select row 3 in sc board"),
            ("press save, no, press bold in sc board", "press bold in sc board"),
            ("plate 31-2002 in the form, hang on no, 31-2020", "plate 31-2020 in the form"),
            ("put Dhaka, no, wait, Khulna in the city box", "put Khulna in the city box"),
            ("put Dhaka, actually no, Khulna in the city box", "put Khulna in the city box"),
            (r"delete draft.txt, actually move it to notes in D:\a", r"move draft.txt to notes in D:\a"),
            // Not taken back, or text to write.
            (r"delete draft.txt in D:\a, actually don't", r"delete draft.txt in D:\a, actually don't"),
            ("delete draft.txt, no wait, leave it", "delete draft.txt, no wait, leave it"),
            ("write no, wait for me in the body", "write no, wait for me in the body"),
            ("write i actually like it in the body", "write i actually like it in the body"),
            ("write what i mean is yes in the body", "write what i mean is yes in the body"),
            ("write be quiet, i mean it in the body", "write be quiet, i mean it in the body"),
            ("type hello, make that bold and save it", "type hello, make that bold and save it"),
            ("write 'ok, no wait, i mean it' in the body", "write 'ok, no wait, i mean it' in the body"),
            ("say no to the offer", "say no to the offer"),
        ] {
            assert_eq!(corrected(said), want);
        }
    }

    #[test]
    fn each_window_gets_its_own_order() {
        let titles = ["Lindenhof - Check-in".to_string(), "Spannerly - Repair".into(), "SC Board".into(), "Bill - Edge".into()];
        for (said, want) in [
            (
                "In Lindenhof the guest is Omar. In Spannerly set the mechanic to Milena and ready by to Friday",
                vec!["In Lindenhof the guest is Omar.", "In Spannerly set the mechanic to Milena and ready by to Friday"],
            ),
            (
                "set nights to 4 in Lindenhof, then mileage to 72100 in Spannerly, and save the job there",
                vec!["set nights to 4 in Lindenhof", "mileage to 72100 in Spannerly, and save the job there"],
            ),
            (
                "in Lindenhof put name Lena, phone 555 and in SC Board write hello. save it",
                vec!["in Lindenhof put name Lena, phone 555", "in SC Board write hello. save it"],
            ),
            (
                "set nights to 4 in Lindenhof, then city Rome in sc board, then adults to 3 in Lindenhof",
                vec!["set nights to 4 in Lindenhof", "city Rome in sc board", "adults to 3 in Lindenhof"],
            ),
        ] {
            assert_eq!(by_window(said, &titles).unwrap(), want, "{said}");
        }
        let real = ["SC backdrop", "Warmwell - Home heating", "Spannerly - Repair order", "Lindenhof Desk - Guest check-in"]
            .map(String::from);
        let job = "In Lindenhof Desk the guest is Omar Haddad for 2 nights. In Spannerly set the mechanic to Milena and ready by to \
                   Friday. In Warmwell set the bedroom target to 18 and turn the child lock on";
        assert_eq!(by_window(job, &real).map(|o| o.len()), Some(3));
        assert!(follow::follow(job).is_none() && facts::question_first(job).is_none());
        assert_eq!(in_order(&corrected(job)), job);
        let job = "set overtime to 3 in Spannerly, then assigned to Marta in Warmwell, then project code NX-12 in Spannerly, then hide \
                   it from the customer in Warmwell, and submit the ticket";
        let all = by_window(job, &real).unwrap();
        assert_eq!((all.len(), all[3].as_str()), (4, "hide it from the customer in Warmwell, and submit the ticket"));
        for one in [
            "the guest is the customer in Spannerly, then nights to 4 in Lindenhof",
            "put it in the title in Spannerly, then press save in Warmwell",
            "set nights to 4 from Bill in Spannerly, then press save in Lindenhof",
            "in SC Board write hello, then save it",
            // A value goes over, or it is not said where.
            "copy the total from the bill page and put it in SC Board, then press save in Lindenhof",
            "take the total on the bill page, then put it in SC Board",
            "write 'see you in Lindenhof. meet in Spannerly' in the body of SC Board",
            "set nights to 4, then mileage to 72100 in Spannerly, then save it in Lindenhof",
            "write hello in the Lindenhof, then write bye in the Spannerly",
            "whats open in Lindenhof, and what is in Spannerly?",
        ] {
            assert_eq!(by_window(one, &titles), None, "{one}");
        }
    }

    #[test]
    fn the_same_is_an_order_of_its_own() {
        let titles = ["SC Board".to_string(), "SC Notes".into(), "Form - Personal - Edge".into()];
        let run = |s: &str| the_same(s).and_then(|(a, b)| both(a, b, &titles));
        assert_eq!(
            run("write team lunch in the body of sc board and the same in sc notes").unwrap(),
            ["write team lunch in the body of sc board", "write team lunch in the body of SC Notes"]
        );
        assert_eq!(run("first name Rina in sc board and also in sc notes").unwrap()[1], "first name Rina in SC Notes");
        assert_eq!(
            run("put 0171 in phone on sc board and the same number in the city box").unwrap(),
            ["put 0171 in phone on sc board and put 0171 in the city box"]
        );
        assert_eq!(run("write the same day in the body"), None);
    }
}
