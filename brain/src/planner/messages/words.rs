//! What the words of an order to message somebody say: to whom, what, and whether it is to be sent now. Nothing here looks
//! at the screen.

use super::*;

/// Who a message is for, in the person's words, and its text.
#[derive(Debug, Clone, PartialEq)]
pub(in crate::planner) struct Message {
    pub(in crate::planner) to: String,
    pub(in crate::planner) text: String,
    /// The whole name of the chat it went to, when that says more: "Mia Lopez" for "Mia".
    pub(in crate::planner) found: Option<String>,
    /// The order's own marks part the name from the text: "Mia: hello", "Mia that ...", "Mia on Discord hello". False: only
    /// a space does, so where the name ends is a guess.
    pub(in crate::planner) clear: bool,
    /// The person chose `found` themselves: this row and no other.
    pub(in crate::planner) chosen: bool,
}

impl Message {
    /// For this person, and the text comes later.
    pub(in crate::planner) fn to(to: String) -> Self {
        Message { to, text: String::new(), found: None, clear: true, chosen: false }
    }
}

/// The order's messages, and the program they are for.
#[derive(Debug, Default, PartialEq)]
pub(super) struct Asked {
    pub(super) app: Option<String>,
    pub(super) all: Vec<Message>,
}

const APPS: [&str; 9] = ["discord", "whatsapp", "instagram", "messenger", "telegram", "slack", "teams", "signal", "facebook"];
/// "message X hello": the name comes first. The longest first.
const TO: [&str; 11] = [
    "send a direct message to",
    "send a message to",
    "send a text to",
    "send a dm to",
    "write to",
    "message",
    "text",
    "dm",
    "ping",
    "tell",
    "whatsapp",
];
/// "send hello to X": the text comes first.
const TEXT: [&str; 2] = ["say", "send"];
/// The name comes first, and the words are the AI's: "ask Mia if she is coming", "wish Ana a happy new year".
const ASKS: [&str; 17] = [
    "send a reply to",
    "write a reply to",
    "reply to",
    "respond to",
    "answer",
    "email",
    "mail",
    "ask",
    "remind",
    "inform",
    "wish",
    "let",
    "drop",
    "send",
    "write",
    "forward to",
    "say to",
];
/// The verbs of the same orders in German and Bangla.
const GERMAN: [&str; 7] = ["schreib", "schreibe", "sag", "sage", "schick", "schicke", "antworte"];
const BANGLA: &str = "bolo bole dao pathao pathiye likho lekho janao বলো বল বলে পাঠাও পাঠিয়ে লেখো লিখো জানাও দাও";
/// Said to be kind, or only to go on.
const KIND: [&str; 17] = [
    "pls",
    "plz",
    "can u",
    "could u",
    "would u",
    "will u",
    "please",
    "and",
    "then",
    "also",
    "just",
    "can you",
    "could you",
    "would you",
    "will you",
    "i want to",
    "i want you to",
];
/// A sentence goes on so after its first word: "Rafi is here", "Rafi and Ben are coming".
const GOES: &str = "is are was were am has have had will would can could should must may might does did said says wants went comes came \
    isn't aren't wasn't won't can't doesn't didn't";
/// Words before the name.
const LEAD: &str = "my the friend buddy contact user person guy group channel named called to";
/// No name of somebody.
const NOBODY: &str = "me us myself him her them it you everyone everybody all someone somebody anyone a an that this these those \
    box field button back about to from in on with for and or is as if";
/// A whole short message ends in one of these, so a name after "and" begins the next one.
const SHORT: &str = "hello hi hey morning afternoon evening night thanks bye ok okay yes no";

pub(super) fn is(list: &str, w: &str) -> bool {
    facts::is_in(list, &w.to_lowercase())
}

/// The first `n` words of `s`, and what follows them.
pub(super) fn first(s: &str, n: usize) -> (&str, &str) {
    let end = s.split_whitespace().nth(n.max(1) - 1).map_or(s.len(), |w| w.as_ptr() as usize - s.as_ptr() as usize + w.len());
    (s[..end].trim(), s[end..].trim())
}

pub(super) fn bare(w: &str) -> &str {
    w.trim_matches(|c: char| !c.is_alphanumeric())
}

/// `s` after this phrase, when it begins with it.
pub(super) fn after<'a>(s: &'a str, phrase: &str) -> Option<&'a str> {
    let rest = s.get(phrase.len()..).filter(|_| s.get(..phrase.len()).is_some_and(|p| p.eq_ignore_ascii_case(phrase)))?;
    rest.starts_with(char::is_whitespace).then(|| rest.trim_start())
}

/// A Bangla verb of sending.
pub(super) fn sends_word(w: &str) -> bool {
    is(BANGLA, w)
}

/// `s` without "please", "can you", "and then" before it.
fn plainly(mut s: &str) -> &str {
    while let Some(r) = KIND.iter().find_map(|k| after(s, k)) {
        s = r;
    }
    s
}

/// "Mia ke ekta msg dao: ...", "msg dao Mia ke: ..." as "message Mia: ...". A time or an "if" before the colon is for us, so
/// such an order stays as it is.
fn bangla_colon(s: &str) -> Option<String> {
    let (head, text) = s.split_once(':')?;
    let low = head.to_lowercase();
    let verb = |w: &&str| is(BANGLA, bare(w));
    let kind = |w: &&str| is("ekta ekti akta msg message sms text একটা একটি মেসেজ", bare(w));
    let who: Vec<&str> = head.split_whitespace().filter(|w| !verb(w) && !kind(w)).collect();
    let last = who.last()?;
    let to = is("ke কে", last) || last.ends_with("কে") || last.ends_with("-ke");
    let ours = !head.split_whitespace().any(|w| verb(&w)) || !to || who.iter().any(|w| is_app(w));
    if ours || text.trim().is_empty() || held(&low) || waits::waits(&low, &low, "Send").is_some() {
        return None;
    }
    Some(format!("message {}: {}", abroad(&format!("{} bolo", who.join(" ")))?, text.trim()))
}

/// The order without a greeting before it, and "shoot Omar a message that ..." as "message Omar that ...".
fn straight(request: &str) -> String {
    let mut s = request.trim();
    // "gg to max on discord"
    let (w, r) = first(plainly(s), 1);
    if is("gg ggs wp hi hello hey thanks thx ty congrats sorry bye", w)
        && after(r, "to").is_some()
        && place(&s.to_lowercase()).is_some()
    {
        return format!("say {}", plainly(s));
    }
    while let (w, rest) = first(s, 1)
        && is("hey hi hello yo ok okay", bare(w))
        && !rest.is_empty()
    {
        s = rest;
    }
    let c = plainly(s);
    if let Some(order) = bangla_colon(c) {
        return order;
    }
    let Some(r) = ["shoot", "drop", "give", "send"].iter().find_map(|v| after(c, v)) else { return s.to_string() };
    (1..4)
        .find_map(|n| {
            let (name, more) = first(r, n);
            let more = after(more, "a")?;
            let more = ["quick", "short", "little"].iter().find_map(|k| after(more, k)).unwrap_or(more);
            let (kind, tail) = first(more, 1);
            let colon = if kind.ends_with(':') { ":" } else { "" };
            let on = !colon.is_empty() || tail.is_empty() || is("that saying about on via", first(tail, 1).0);
            let ok = is("message text line note dm msg", bare(kind)) && on && !is(NOBODY, bare(first(name, 1).0));
            ok.then(|| format!("message {name}{colon} {tail}").trim_end().to_string())
        })
        .unwrap_or_else(|| s.to_string())
}

fn big(w: &str) -> bool {
    w.starts_with(char::is_uppercase)
}

/// The first "on Discord" of `low`: where it stands, how long it is, and the program.
fn place(low: &str) -> Option<(usize, usize, &'static str)> {
    let all = APPS.iter().flat_map(|a| ["on", "in", "via", "using"].map(|p| (format!("{p} {a}"), *a)));
    let found = all.filter_map(|(p, a)| {
        let i = low.match_indices(&p).map(|x| x.0).find(|i| {
            let next = low[i + p.len()..].chars().next();
            (*i == 0 || low[..*i].ends_with(char::is_whitespace)) && next.is_none_or(|c| !c.is_alphanumeric())
        })?;
        Some((i, p.len(), a))
    });
    found.min()
}

/// Where the name begins in "sorry to Mia because I went to Ben": after the first "to" before a name (true), else after the last.
fn last_to(s: &str, known: &dyn Fn(&str) -> bool) -> Option<(usize, bool)> {
    let low = plan::unquoted(s);
    let all = low.match_indices(" to ").map(|x| x.0 + 4);
    let named = |i: &usize| s.get(*i..).is_some_and(|r| (big(r) || known(bare(first(r, 1).0))) && !starts_text(first(r, 1).0));
    all.clone().find(named).map(|i| (i, true)).or_else(|| Some((all.last()?, false)))
}

/// The messages of the order when code reads all of it. `known`: a chat on the screen has this name. None: no such order, a
/// condition, a "don't send", or a text the person only describes; the AI reads it.
pub(super) fn asked(request: &str, known: &dyn Fn(&str) -> bool) -> Option<Asked> {
    let request = &*straight(request);
    if !orders_send(request) {
        return None;
    }
    let (mut rest, mut app) = (plainly(request), None);
    // "open discord and ...": done before this, or by `chat_app`.
    if let Some(r) = ["open", "launch", "start", "go to", "switch to"].iter().find_map(|v| after(rest, v)) {
        let low = r.to_lowercase();
        let (at, join) =
            [" and then ", ", then ", ", and ", " and ", " then ", ", "].iter().filter_map(|j| Some((low.find(j)?, *j))).min()?;
        app = Some(r[..at].trim().trim_start_matches("the ").to_string()).filter(|a| a.split(' ').count() < 4);
        app.as_ref()?;
        rest = plainly(r[at + join.len()..].trim());
    }
    // "on discord", said once: where, unless it may be the end of what is told ("I saw it on discord").
    let low = plan::unquoted(rest);
    // How much of the order follows its place: a text that begins there begins by no guess.
    let (cut, mut placed);
    placed = 0;
    if let Some((i, n, a)) = place(&low) {
        // Two programs in one order: each has its own people, and the AI goes from one to the other.
        if low.get(i + n..).and_then(place).is_some_and(|x| x.2 != a) {
            return None;
        }
        let (head, tail) = (rest.get(..i)?.trim(), rest.get(i + n..)?.trim_start_matches([',', ' ']));
        if tail.is_empty() && head.split(' ').next_back().is_some_and(|w| is("it that this you me was is are", w)) {
            return None;
        }
        app.get_or_insert(a.to_string());
        cut = format!("{head} {tail}");
        rest = cut.trim();
        placed = tail.trim().len();
    }
    let mut all = vec![];
    while !rest.is_empty() {
        let verb = TO.iter().find_map(|v| after(rest, v));
        rest = match (verb, TEXT.iter().find_map(|v| after(rest, v))) {
            (Some(r), _) => named_first(r, known, placed, &mut all)?,
            (_, Some(r)) => match text_first(r, after(rest, "say").is_some(), known, &mut all) {
                Some(left) => left,
                // "send Mia hello", but not "send Mia the photos", "send Mia money".
                None => {
                    let (w, n) = (bare(first(r, 1).0), all.len());
                    let left =
                        ((big(w) || known(w)) && !starts_text(w)).then(|| named_first(r, known, placed, &mut all)).flatten()?;
                    let text = first(&all[n].text, 1).0;
                    if !starts_text(text) || is("the a an this that my our your", text) {
                        return None;
                    }
                    left
                }
            },
            // "message Mia hello and Rafi good morning".
            _ if !all.is_empty() => named_first(rest, known, placed, &mut all)?,
            _ => return None,
        };
    }
    // "Mia Lopez at 5pm" has no text: a time is none.
    let time = |m: &Message| {
        let low = m.text.to_lowercase();
        let ws: Vec<&str> = low.split_whitespace().collect();
        clock(&ws, 0) == ws.len()
    };
    (!all.is_empty() && !all.iter().any(time)).then_some(Asked { app, all })
}

/// A new part of the order begins at this word.
fn part_at(ws: &[&str], i: usize) -> bool {
    i == 0
        || ws[i - 1].ends_with([',', '.', ';', '!', '?'])
        || is("and but then", ws[i])
        || ws[i] == "without" && ws.get(i + 1).is_some_and(|w| w.starts_with("sending"))
}

/// The order in small letters without the words of its messages, where they are plainly those: what follows "Mia:", and
/// what tells her to do something ("message Mia let me know if you are ok"). Its "if" and "don't" are said to her.
pub(super) fn ours(request: &str) -> String {
    const BIDS: &str = "let ask tell call text give send show meet write ping message wait remind help bring";
    let low = plan::unquoted(&straight(request)).to_lowercase().replace('\u{2019}', "'");
    let ws: Vec<&str> = low.split_whitespace().collect();
    // With its capitals; with a quote in it the words do not line up, and then no name is known.
    let plain = straight(request);
    let said: Vec<&str> = plain.split_whitespace().collect();
    let me = |i: usize| ws.get(i).is_some_and(|w| is("me us", bare(w)));
    let bids = |i: usize| {
        let next = ws.get(i + 1).copied().unwrap_or("");
        is("don't dont never", ws[i])
            || ws[i] == "do" && next == "not"
            || is(BIDS, ws[i]) && (me(i + 1) || next == "for" && me(i + 2))
    };
    let (mut out, mut name, mut text, mut asking) = (String::new(), None, false, false);
    // Where what is told to them begins, also after a comma: "hi, dinner at 8?".
    let mut told_from = None;
    // "Mia ke bolo ...": the verb stands behind the name.
    let bangla = abroad(request).and_then(|_| ws.iter().position(|w| is(BANGLA, w)));
    for (i, w) in ws.iter().enumerate() {
        // "that I'm late and will be there at 6": still told to her, unless it is a word to us.
        let goes_on = || {
            let part: Vec<&str> = (i..ws.len()).take_while(|j| *j <= i + 1 || !part_at(&ws, *j)).map(|j| ws[j]).collect();
            let from = usize::from(*w == "and");
            part.get(from)
                .is_some_and(|w| is(GOES, w) || is("i we you he she it they see", words_of(w).first().map_or("", |x| x)))
                && *w != "but"
                && !holds_back(&part[from..].join(" "))
        };
        if part_at(&ws, i) && !(text && goes_on()) {
            if text {
                out.push(',');
            }
            let from =
                i + ws[i..].iter().take_while(|w| is("and but then please pls plz also now just can could you u", w)).count();
            let rest = ws[from.min(ws.len())..].join(" ");
            let verb = TO.iter().copied().find(|v| after(&rest, v).is_some()).or_else(|| Some(asks(&rest)?.0)).or_else(|| {
                let more = ["invite", "thank", "dile a", "texte a", "escribe a", "escríbele a", "escribele a", "manda a"];
                more.into_iter().chain(GERMAN).find(|v| after(&rest, v).is_some())
            });
            name = verb.map(|v| from + v.split(' ').count());
            told_from = name.map(|n| n + 1).or(told_from.map(|_| from)).or(bangla);
            asking = verb.is_some_and(|v| is("ask remind", v));
            text = false;
        }
        // The words begin here: "I'm late if ...", "that I'll call later". A greeting may still wait: "hello when I am home".
        let whole = |n: usize| ws[n + 1..i].iter().any(|w| is(SHORT, bare(w)) || is("happy merry good congrats about", bare(w)));
        let begins =
            is("that saying i we you he she it they the see sorry thanks don't not first", words_of(w).first().map_or("", |x| x))
                || asking && is("if whether when where what how why to", w);
        text |= name.is_some_and(|n| i > n && i < n + 6 && (bids(i) || begins && !whole(n)));
        // "movie tonight" is told to her; "hello tomorrow" and "happy birthday tomorrow" are to be sent then.
        let at = |i: usize| clock(&ws, i) > 0;
        let start = (i.saturating_sub(9)..i).find(|j| clock(&ws, *j) > i - j).unwrap_or(i);
        let told = (is("tonight tomorrow later später morgen mañana tarde pore kal পরে কাল", bare(w)) || at(start))
            && told_from.is_some_and(|n| {
                let from = if ws.get(n).is_some_and(|w| *w == "on") && !at(n) { n + 2 } else { n };
                // "das Paket erst später", but "schick es erst später".
                let before = bare(ws[start.saturating_sub(1 + usize::from(start > 1 && ws[start - 1] == "erst"))]);
                // "tell Mia next week is fine"
                let end = start + clock(&ws, start).max(1);
                let next = ws.get(end).copied().unwrap_or("");
                // "mia khan at half past six that ...": the text begins behind the time.
                let mark = is("that saying", next) || ws[end - 1].ends_with(':');
                // "Mia Lopez at 5pm": only names stand between, so the time is still ours.
                let names = said.len() == ws.len() && said[from.min(start)..start].iter().all(|w| big(w) && !starts_text(w))
                    || mark && start == from + 1 && !starts_text(ws[from]);
                let goes = is(GOES, next) || is("works suits fits", next);
                // "mia lopez at 5pm hello": the text begins behind the time.
                let greets = is("hello hi hey hallo hola happy", bare(next));
                (goes || start > from && !greets && !(names && !next.is_empty()))
                    && !is(SHORT, before)
                    && !is(
                        "birthday year christmas eid congrats it that them this until till hallo hola es noch bis lo hasta",
                        before,
                    )
            });
        if !text && !told {
            out = format!("{out} {w}");
        } else if !text && w.ends_with(',') {
            // The next part stays one of its own.
            out.push(',');
        }
        if name.is_some_and(|n| i >= n) && w.ends_with(':') {
            if let Some(hold) = hold_at_end(&ws[i + 1..], &ws[..=i]) {
                out = format!("{out}, {hold}");
            }
            break;
        }
    }
    out.trim().to_string()
}

/// The last clause behind the colon when it speaks of the sending itself: "but don't send it yet", "ekhon pathio na". All else
/// there is told to them, also "don't send the parcel" and "don't send it to Ben". `head`: the order up to the colon.
fn hold_at_end(text: &[&str], head: &[&str]) -> Option<String> {
    const SENDS: [&str; 8] = ["send", "absend", "schick", "abschick", "enví", "envi", "path", "পাঠ"];
    let from = (0..text.len()).rev().find(|i| part_at(text, *i))?;
    let last = text[from..].join(" ");
    let ws: Vec<&str> = last.split(' ').map(bare).collect();
    // "Mia: I'll send it myself" is the whole message, and "..., I'll send it myself tomorrow" is told to her.
    let own = words_of(&last.replace('\'', ""));
    let own: Vec<&str> = own.iter().map(String::as_str).skip_while(|w| is("and but then so", w)).collect();
    if sends_self(&own.join(" ")) {
        return (from > 0 && !own.iter().any(|w| is("tomorrow tonight today later soon", w))).then_some(last);
    }
    let at = ws.iter().position(|w| SENDS.iter().any(|s| w.starts_with(s)))?;
    let next = |i: usize| ws.get(i + 1).copied().unwrap_or("");
    let theirs = |w: &str| is("her him them me", w) || head.iter().any(|h| bare(h) == w);
    let thing = is("the a an my your our his their das den die el la los", next(at))
        && !is("message text nachricht mensaje", next(at + 1))
        || (at..ws.len()).any(|i| is("to an", ws[i]) && !next(i).is_empty() && !theirs(next(i)));
    // As it would stand behind a text: at the start of an order more counts as a hold.
    let clause = format!("hello, {last}");
    (!thing && (holds_back(&clause) || after(&last, "send it").is_some() && held(&clause))).then_some(last)
}

/// How many words from `i` on are a time, 0 for none: "at 5pm", "in 10 minutes", "on Monday", "at half past six".
fn clock<T: AsRef<str>>(ws: &[T], i: usize) -> usize {
    let (w, next) = (ws[i].as_ref(), ws.get(i + 1).map_or("", |w| bare(w.as_ref())));
    let digit = next.starts_with(|c: char| c.is_ascii_digit());
    let short = w == "next" && is("week weekend month monday tuesday wednesday thursday friday saturday sunday", next)
        || is("at in", w) && digit
        || w == "on" && is("monday tuesday wednesday thursday friday saturday sunday", next);
    waits::spoken(ws, i).max(2 * usize::from(short))
}

/// Not to be sent now: the person holds it back, or it is for later ("tomorrow", "at 5pm"), which no AI can judge. An "if"
/// or "when" it may judge from the window.
pub(super) fn held(ours: &str) -> bool {
    // "hello at 5pm": a time that belongs to the text is no longer in `ours`, but "about dinner at 8" is.
    let ws = words_of(ours);
    // "tomorrow" alone counts at the end only.
    let at = (0..ws.len()).any(|i| clock(&ws, i) > 1);
    // "schreib Mia später hallo", "Mia ke pore bolo".
    let next = ws.iter().take(3).skip(1).any(|w| is("später morgen mañana pore kal পরে কাল", w));
    let then = at || next || ws.last().is_some_and(|w| is("later tomorrow tonight", w));
    holds_back(ours) || then && !ws.iter().any(|w| w == "about") || waits::held(ours, ours, "Send").is_some_and(|w| w.0)
}

/// The condition the sending hangs on, as the person said it: "when the download is done". None where it is told to them
/// ("tell Mia I call when I'm home"); when it may be either, it counts.
pub(super) fn condition(request: &str) -> Option<String> {
    const IF: &str = "wenn falls sobald sofern si cuando cuanto jodi jokhon যদি যখন";
    let ours = ours(request);
    let ws: Vec<&str> = ours.split_whitespace().collect();
    let foreign = || {
        abroad(request)?;
        let i = ws.iter().position(|w| is(IF, bare(w)))?;
        let end = (i..ws.len()).find(|j| ws[*j].ends_with([',', '.', ';', '!'])).map_or(ws.len(), |j| j + 1);
        Some(ws[i..end].join(" "))
    };
    let why = waits::held(&ours, &ours, "Send").filter(|w| !w.0).map(|w| w.1).or_else(foreign)?;
    let why = why.trim_matches(|c: char| !c.is_alphanumeric()).to_string();
    // "text mum when dinner is ready?"
    let asks = request.trim_end().ends_with('?') && ours.find(&why).is_some_and(|i| ours[..i].split_whitespace().count() == 2);
    (!asks).then_some(why)
}

/// The order without the words that hold the sending back, as far as they can be cut out: "message Mia hello, but don't send
/// it yet" is "message Mia hello". It says whom it is for, and is never carried out as such.
pub(super) fn unheld(request: &str) -> String {
    let free = |ws: &[&str]| {
        let order = ws.join(" ").trim_matches([',', ' ']).to_string();
        (!order.is_empty() && !held(&ours(&order))).then_some(order)
    };
    let ws: Vec<&str> = request.split_whitespace().collect();
    let low: Vec<String> = ws.iter().map(|w| w.to_lowercase()).collect();
    let low: Vec<&str> = low.iter().map(String::as_str).collect();
    let ends: Vec<usize> = (0..ws.len()).filter(|i| part_at(&low, *i)).chain([ws.len()]).collect();
    // As few parts as will do, else its last words ("... hello later").
    let parts = (1..ends.len()).flat_map(|n| ends.windows(n + 1).map(|w| (w[0], w[w.len() - 1])));
    // "text Mia: hello, but don't send it yet": just that clause.
    let behind = || {
        let i = low.iter().position(|w| w.ends_with(':'))?;
        let hold = hold_at_end(&low[i + 1..], &low[..=i])?;
        free(&ws[..ws.len() - hold.split(' ').count()])
    };
    free(&ws)
        .or_else(behind)
        .or_else(|| parts.into_iter().find_map(|(a, b)| free(&[&ws[..a], &ws[b..]].concat())))
        .or_else(|| (1..ws.len()).rev().find_map(|i| free(&ws[..i])))
        .unwrap_or_else(|| request.to_string())
}

/// "I'll hit send myself", "let me send it", "leave the sending to me", as a part of its own: the person sends it. Only
/// words that speak of the sending: "I'll send the form myself" and "I'll send it to you" are told to somebody.
fn sends_self(p: &str) -> bool {
    const MINE: &str = "i ill id im let me will would like want wanna need rather prefer going gonna to can do be the one who \
        send sends sending it that this message msg off out button press hit click push tap on enter return myself";
    const LEAVE: &str = "leave the send sending button it that to me for up unsent alone";
    const TAIL: &str = "when once after if as so because thanks please later then tomorrow tonight today soon";
    let ws: Vec<&str> = p.split(' ').take_while(|w| !is(TAIL, w)).collect();
    let has = |all: &str| ws.iter().any(|w| is(all, w));
    let only = |all: &str| ws.iter().all(|w| is(all, w));
    let says = ws.join(" ");
    if ws.first() == Some(&"leave") {
        return only(LEAVE) && (has("unsent") || has("send sending") && (has("alone") || has("to for up") && has("me")));
    }
    let mine = ws.first().is_some_and(|w| is("i ill id im let", w)) && only(MINE) && has("send sends sending enter return");
    mine && (has("myself one press hit click push tap")
        || says.starts_with("let me ")
        || says.ends_with("do the sending")
        || ["ill send it", "i will send it", "i send it"].contains(&says.as_str()))
}

/// "message Mia hello I'll hit send myself", said without a comma: the comma, when the end names the button or the key and a
/// text stands before it. Nothing in quotes or behind a colon.
pub(in crate::planner) fn parted(s: &str) -> Option<String> {
    let ws: Vec<&str> = s.split_whitespace().filter(|_| !s.contains([':', '"', '\u{201c}', '\u{201d}'])).collect();
    let i = (2..ws.len()).find(|i| {
        let end = words_of(&ws[*i..].join(" ").replace(['\'', '\u{2019}'], "")).join(" ");
        let names = is("send button enter return myself", bare(&ws[ws.len() - 1].to_lowercase()));
        names && end.split(' ').any(|w| is("press hit click push tap", w)) && (sends_self(&end) || not_sent(&end, false, ""))
    })?;
    let told = asked(&ws[..i].join(" "), &|_| false)?.all.pop()?.text;
    // "tell Mia Lopez ...", "tell Mia that ...": a name and no text yet.
    let text = told.split(' ').any(|w| !w.is_empty() && w != "that" && (!big(w) || is(SHORT, &bare(w).to_lowercase())));
    (text && !part_at(&ws, i)).then(|| format!("{}, {}", ws[..i].join(" "), ws[i..].join(" ")))
}

/// "let me see it first", "show me before you send", "don't text her yet", as a part of its own: not now, or not without
/// them.
fn holds_back(ours: &str) -> bool {
    const SELF: [&str; 8] =
        ["let me", "i want to", "i would like to", "id like to", "i wanna", "i need to", "so i can", "i will"];
    const LOOKS: &str = "see read check look review approve edit confirm hear";
    const IT: [&str; 14] = [
        "it",
        "that",
        "this",
        "at it",
        "over it",
        "the text",
        "the message",
        "a look",
        "first",
        "before",
        "what it says",
        "what you wrote",
        "how it",
        "to me",
    ];
    const BEGINS: [&str; 30] = [
        "run it by me",
        "run that by me",
        "check with me",
        "check it with me",
        "read it to me",
        "read it back",
        "read it out",
        "read me",
        "ask me first",
        "ask me before you send",
        "tell me first",
        "tell me before you send",
        "wait for my",
        "hold it",
        "hold off",
        "before you send",
        "before sending",
        "before it is sent",
        "before its sent",
        "without sending",
        "draft it",
        "draft a",
        "draft an",
        "draft the",
        "draft to",
        "write a draft",
        "make a draft",
        "save it as a draft",
        "leave it as a draft",
        "keep it as a draft",
    ];
    let starts = |s: &str, p: &str| s == p || after(s, p).is_some();
    // "aber noch nicht senden", "no lo envíes todavía", "ekhon pathio na"; "zeig es mir zuerst".
    const NOT: &str = "nicht no na না नहीं मत nahi mat";
    const SENDS: [&str; 12] =
        ["send", "absend", "losschick", "schick", "abschick", "enví", "envi", "mand", "path", "পাঠ", "bhej", "भेज"];
    const SHOWS: [&str; 8] =
        ["zeig es mir", "zeig mir erst", "muéstramelo", "déjame ver", "amake dekhao", "age dekhao", "আমাকে দেখাও", "আগে দেখাও"];
    let foreign = |p: &str| {
        let ws: Vec<&str> = p.split(' ').collect();
        ws.len() < 8 && ws.iter().any(|w| is(NOT, w)) && ws.iter().any(|w| SENDS.iter().any(|s| w.starts_with(s)))
            || SHOWS.iter().any(|x| p.contains(x))
    };
    // "aber warte noch mit dem Senden", "pero espera antes de enviarlo": wait, and the sending, in one clause.
    const WAIT: &str = "wait hold later warte wart warten später erst espera espere esperar luego después opekkha apekkha \
        pore ruko অপেক্ষা পরে रुको";
    let sending = |p: &str| p.split(' ').any(|w| SENDS.iter().any(|s| w.starts_with(s)));
    // It speaks of somebody ("sie soll ...") or something ("sending the parcel"), so it is told to them.
    let told = |p: &str| {
        let ws: Vec<&str> = p.split(' ').collect();
        let thing = |w: &[&str]| {
            is("the das den die el la los las", w[0])
                && !sending(w[1])
                && !is("message text nachricht mensaje noch bitte nicht erst jetzt", w[1])
                || is("ta টা", w[1]) && !is("eta ota seta message text এটা মেসেজ", w[0])
        };
        is("i ill he hes she shes they we er sie ella él que", ws[0])
            || ws
                .iter()
                .any(|w| is("soll sollen jeno যেন", w) || w.ends_with("টা") && !is("টা এটা ওটা সেটা মেসেজটা", w) || w.ends_with("টাকে"))
            || ws.windows(2).take_while(|w| !is("until till bis hasta", w[0])).any(thing)
    };
    let waits = |p: &str, begins: bool| {
        let own = !begins || is(WAIT, first(p, 1).0);
        own && p.split(' ').any(|w| is(WAIT, w)) && sending(p) && !told(p)
    };
    // The other languages part a sentence with their own "but" and "and".
    const BUT: &str = "aber pero kintu lekin কিন্তু und y ar আর";
    let but = |p: &str| {
        let ws: Vec<&str> = p.split(' ').collect();
        (0..ws.len())
            .filter(|i| is(BUT, ws[*i]))
            .map(|i| ws[i + 1..].join(" "))
            .any(|p| waits(&p, false) || foreign(&p) && !told(&p))
    };
    let ws: Vec<&str> = ours.split_whitespace().collect();
    let cuts: Vec<usize> = (0..ws.len()).filter(|i| part_at(&ws, *i)).chain([ws.len()]).collect();
    let part = |c: &[usize]| {
        let plain = ws[c[0]..c[1]].join(" ").replace('\'', "");
        let all = words_of(&plain);
        let from = all.iter().take_while(|w| is("and but then so also just please first now only", w)).count();
        // "so i can see it" keeps its first word.
        let from = from - usize::from(from > 0 && all[from - 1] == "so" && all.get(from).is_some_and(|w| w == "i"));
        (all[..from].iter().any(|w| is("just only", w)), all[from..].join(" "))
    };
    cuts.windows(2).map(|c| (c[0], part(c))).any(|(at, (only, p))| {
        // "only write it", "just type it in the box".
        let writes = only
            && ["write it", "type it", "put it", "prepare it"]
                .iter()
                .any(|v| p == *v || after(&p, v).is_some_and(|r| is("so for down out in there first now ready", first(r, 1).0)));
        let it = |r: &str| r.is_empty() || IT.iter().any(|x| starts(r, x));
        let look = SELF.iter().filter_map(|x| after(&p, x)).any(|r| {
            let (verb, rest) = first(r, 1);
            is(LOOKS, verb) && it(rest)
        });
        let shows = p == "show me" || after(&p, "show me").is_some_and(it);
        let own = ["ill", "i will", "let me"].iter().filter_map(|x| after(&p, x)).any(|r| {
            r == "send it"
                || starts(r, "send it myself")
                || starts(r, "send that myself")
                || starts(r, "press enter")
                || starts(r, "hit enter")
        });
        let sends = TO.iter().chain(&TEXT).any(|v| after(&p, v).is_some());
        let mid = p.contains(" before you send") || p.contains(" before sending");
        let approves = ["approve", "ok", "okay", "confirm", "say"].iter().any(|v| p.contains(&format!("after i {v}")));
        look || shows
            || own
            || sends_self(p.strip_prefix("so ").unwrap_or(&p))
            || writes
            || !sends && (mid || foreign(&p) && (at == 0 || !told(&p)) || waits(&p, at == 0))
            || but(&p)
            || approves
            || p == "draft"
            || p.ends_with("as a draft")
            || BEGINS.iter().any(|x| starts(&p, x))
            || not_sent(&p, at == 0, ours)
    })
}

/// "don't send it", "do not text her yet", "don't press enter". `begins`: nothing was said before it, so it is no text.
fn not_sent(p: &str, begins: bool, ours: &str) -> bool {
    let Some(rest) = ["dont", "do not", "never", "not"].iter().find_map(|n| after(p, n)) else { return false };
    let ws: Vec<&str> = rest.split_whitespace().collect();
    let Some(i) =
        ws.iter().take(5).position(|w| is("send sending text message dm post submit write tell press hit push click tap", w))
    else {
        return false;
    };
    let next = ws.get(i + 1).copied().unwrap_or("");
    if is("press hit push click tap", ws[i]) {
        return ws[i + 1..].iter().find(|w| !is("on the", w)).is_some_and(|w| is("enter send return", w));
    }
    begins
        || next.is_empty()
        || is("it that this him her them yet anything now until before", next)
        || next == "the" && ws.get(i + 2).is_some_and(|w| is("message text", w))
        || ws.last() == Some(&"yet")
        // "message Mia hello, don't text Mia".
        || words_of(ours).iter().filter(|w| *w == next).count() > 1
}

/// The order is a message to somebody, also one that is held or waits for something; not "tell me a joke".
pub(in crate::planner) fn to_somebody(request: &str) -> bool {
    let request = &*straight(request);
    let named = |c: &str| TO.iter().find_map(|v| after(c, v)).is_some_and(|r| !is(NOBODY, bare(first(r, 1).0)));
    let told = |c: &str| TEXT.iter().any(|v| after(c, v).is_some_and(|r| r.contains(" to ")));
    let sends = |c: &String| named(plainly(c)) || told(plainly(c)) || asks(plainly(c)).is_some();
    // "jokhon download sesh hobe, Mia ke hello bolo": the condition may stand first.
    request.split(',').any(|p| abroad(p.trim()).is_some() || plan::clauses(p).iter().any(sends))
}

/// Whom an order addresses that no other way here reads, and the words behind the name: "drop Benno a short note, tell them
/// ...", "Benno needs to know". What stands behind "that", "about", "I" or a colon is told, and addresses nobody.
pub(super) fn addressed(request: &str, known: &dyn Fn(&str) -> bool) -> Option<(String, String)> {
    // With its capitals: they tell a name.
    let mut order = request.to_string();
    for (a, b) in crate::effects::quoted(request) {
        order.replace_range(a..b, &" ".repeat(b - a));
    }
    let ws: Vec<&str> = order.split_whitespace().collect();
    let told = |w: &&str| is("that about saying i i'm i'll i've we", bare(w)) || w.ends_with(':');
    let end = ws.iter().position(told).unwrap_or(ws.len());
    let next = |i: usize, list: &str| ws.get(i + 1).is_some_and(|w| is(list, bare(w)));
    (0..end).find_map(|i| {
        let w = bare(ws[i]);
        let before = i.checked_sub(1).map_or("", |b| bare(ws[b]));
        let name = !w.is_empty() && !is(NOBODY, w) && !is(SHORT, w) && !starts_text(w) && !is_app(w);
        let named = big(w) || known(w);
        let ok = match before {
            "" => named && next(i, "needs should must has"),
            _ if is("shoot drop fire give send hit", before) => named || next(i, "a"),
            _ => named && is("to let inform tell message text notify remind invite", before),
        };
        (name && ok).then(|| (w.to_string(), ws[i + 1..].join(" ")))
    })
}

/// The person orders something sent, now.
pub(in crate::planner) fn orders_send(request: &str) -> bool {
    let request = &*straight(request);
    let ours = ours(request);
    // Other languages say "don't" in their own way; `held` reads the English one.
    let not = |c: &String| {
        !TO.iter().any(|v| after(c, v).is_some())
            && !["don't", "dont", "do not", "never"].iter().any(|n| c.starts_with(n))
            && waits::says_not(c, &ours)
            && c.contains("send")
    };
    let sends = |c: &String| verb_of(plainly(c)) || asks(plainly(c)).is_some();
    (unasked("Send", &ours).is_none() || plan::clauses(request).iter().any(sends) || abroad(request).is_some())
        && !held(&ours)
        && waits::waits(&ours, &ours, "Send").is_none()
        && condition(request).is_none()
        && !plan::clauses(&ours).iter().any(not)
}

/// What follows "ask", "let", "wish": a person, and not "me". "let Mia know", but not "let it be".
fn asks(c: &str) -> Option<(&'static str, &str)> {
    let (v, rest) = ASKS.iter().find_map(|v| Some((*v, after(c, v)?)))?;
    let (who, more) = first(rest, 1);
    let more = words_of(more);
    let ok = match v {
        // "let Mia know I'm late", and not "let Mia know when the download is done": that is for later.
        "let" => more
            .iter()
            .take(3)
            .position(|w| w == "know")
            .is_some_and(|i| !more.get(i + 1).is_some_and(|w| is("when once if as after", w))),
        "drop" => more.iter().take(3).any(|w| is("line note message text", w)),
        _ => true,
    } && !is(NOBODY, bare(who));
    ok.then_some((v, rest))
}

/// The person of an order in German, Spanish or Bangla: "sag Mia, dass ...", "envía hola a Mia", "Mia ke bolo ...". The AI
/// has the words.
fn abroad(request: &str) -> Option<String> {
    const SPANISH: &str =
        "texte textea envía envia envíale enviale manda mándale mandale escribe escríbele escribele dile di responde respóndele";
    let name = |w: &str| Some(bare(w)).filter(|w| !w.is_empty() && !is(NOBODY, w) && !is_app(w)).map(str::to_string);
    let ws: Vec<&str> = request.split_whitespace().collect();
    let begins = first(request, 1).0;
    if let Some(r) = GERMAN.iter().find_map(|v| after(request, v)) {
        let at = ws.iter().position(|w| *w == "an").and_then(|i| ws.get(i + 1)).copied();
        // "schreib Hallo in die Notiz": every noun has a capital.
        let (w, more) = first(r, 1);
        let thing = is("hallo danke text", w) || is("in auf ins nach", first(more, 1).0);
        return name(at.or((!thing).then_some(w))?).filter(|w| big(w));
    }
    if is(SPANISH, begins) {
        return ws.iter().position(|w| *w == "a").and_then(|i| name(ws.get(i + 1)?)).filter(|w| big(w));
    }
    if request.ends_with('?') || !ws.iter().any(|w| is(BANGLA, w.trim_matches([',', '.', '।']))) {
        return None;
    }
    // "Rafi ke", "রাফি কে", "রাফিকে"; not "amake", "take".
    const WE: &str = "ama amra ta tader tumi tomar toma apni ei o আমা আমাদের তা তাদের তুমি তোমা আপনি এ ও";
    let i = ws.iter().take(4).position(|w| is("ke কে", w) || w.ends_with("কে") || w.ends_with("-ke"))?;
    let whole = match ws[i] {
        "ke" | "কে" => ws[..i].join(" "),
        w => format!("{} {}", ws[..i].join(" "), w.trim_end_matches("কে").trim_end_matches("-ke")).trim().to_string(),
    };
    Some(whole).filter(|n| n.split(' ').next_back().is_some_and(|w| !w.is_empty() && !is(WE, w)))
}

/// The text of a message begins so: "Mia I'm late", "Mia Good morning".
pub(super) fn starts_text(w: &str) -> bool {
    const STARTS: &str = "i good happy we see sorry please can what how where when are the this that it he she they you do don \
        did is my our your let call come bring meet dinner lunch congrats thank merry not first if";
    is(SHORT, bare(w)) || is(STARTS, words_of(w).first().map_or("", |x| x.split('\'').next().unwrap_or("")))
}

/// Whom the order names at the start of `s`: "my friend named N1E6", "Mia and Rafi". With them whether a colon follows,
/// and what stands after them. A program is nobody.
fn names<'a>(mut s: &'a str, known: &dyn Fn(&str) -> bool) -> Option<(Vec<String>, bool, &'a str)> {
    let mut to = vec![];
    let colon = loop {
        // Said plainly that a name comes: any word may be one.
        let (mut told, mut somebody) = (false, false);
        while let (w, r) = first(s, 1)
            && is(LEAD, w)
            && !r.is_empty()
            && !known(w)
        {
            somebody |= !is("my the to", w);
            (told, s) = (is("named called", w), r);
        }
        let words: Vec<&str> = s.split_whitespace().collect();
        let most = words.len().saturating_sub(1).min(4);
        let ends = |n: usize| words[..n].iter().position(|w| w.ends_with([',', ':'])).map_or(n, |i| i + 1);
        // A known "Mia" is not enough for "Mia Khan": every name-like word counts.
        let run = ends(words[..most].iter().take_while(|w| big(w) && !starts_text(w)).count().max(1));
        let run = run - usize::from(run > 1 && !starts_text(words[run - 1]) && over("", &words[run - 1..].join(" ")));
        let n = (run..=most).rev().find(|n| known(words[..*n].join(" ").trim_matches([',', ':', '@']))).unwrap_or(run);
        let (name, r) = first(s, n);
        let name = name.trim_matches([',', ':', '@', '"', '\'']);
        // "message my friend how are you": nobody is named.
        let unnamed = is_app(name) && !somebody && !known(name)
            || !told && !known(name) && (is(NOBODY, name) || is(SHORT, name) || somebody && !big(name));
        // "Rafi's mom", "the Family group", "Rafi and Ben are coming": somebody else is meant, or it is no list.
        let next = bare(first(r, 1).0);
        let other = !known(name) && ["'s", "\u{2019}s"].iter().any(|e| name.ends_with(e))
            || is("group chat channel team instead", next)
            || !to.is_empty() && is(GOES, next);
        // "text Mia:", when the rest only held it back.
        if most == 0 && !s.ends_with(':') || name.is_empty() || unnamed || other {
            return None;
        }
        to.push(name.to_string());
        let said = s[..s.len() - r.len()].trim_end();
        let (colon, comma) = (said.ends_with(':'), said.ends_with(','));
        s = r;
        let somebody = |w: &str| (known(bare(w)) || big(w)) && !starts_text(w);
        // "Mia, Rafi and Ben hello".
        let list = comma && {
            let ws: Vec<&str> = s.split_whitespace().take(8).collect();
            let and = ws.iter().position(|w| *w == "and").unwrap_or(0);
            and > 0 && ws[..and].iter().all(|w| somebody(w)) && ws.get(and + 1).is_some_and(|w| somebody(w))
        };
        if list {
            continue;
        }
        // "Mia and Rafi hello".
        let next = after(s, "and").filter(|r| {
            let (w, more) = first(r, 1);
            !more.is_empty() && somebody(w)
        });
        match next {
            Some(r) => s = r,
            None => break colon,
        }
    };
    let colon = colon || s.starts_with(':');
    Some((to, colon, s))
}

pub(super) fn is_app(name: &str) -> bool {
    APPS.iter().any(|a| name.eq_ignore_ascii_case(a))
}

/// The one person the order has something sent to, also when the AI chooses the words: "reply to Mia about dinner". None:
/// nobody, or several.
#[cfg(test)]
fn recipient(request: &str, known: &dyn Fn(&str) -> bool) -> Option<String> {
    <[String; 1]>::try_from(recipients(request, known)?).ok().map(|[one]| one)
}

/// Everybody the order has something sent to. None: nobody, or it cannot be told.
fn recipients(request: &str, known: &dyn Fn(&str) -> bool) -> Option<Vec<String>> {
    // What may follow a name when it is no part of it.
    const GOES_ON: &str = "about that the a an if to on in via with for from what how why where when who my our your his her \
        their saying telling asking know and or i we he she they not something";
    let somebody = |s: &str| {
        let w = bare(first(s, 1).0);
        (known(w) || big(w)) && !starts_text(w)
    };
    let request = &*straight(request);
    if !orders_send(request) {
        return None;
    }
    if let Some(one) = abroad(request) {
        return Some(vec![one]);
    }
    let (mut all, mut open, mut told) = (vec![], false, false);
    let all_low = request.to_lowercase();
    for c in plan::clauses(request) {
        // As the person wrote it: a capital tells a name.
        let c = c.trim();
        let c = all_low.find(c).and_then(|i| request.get(i..i + c.len())).filter(|o| o.to_lowercase() == c).unwrap_or(c);
        let c = plainly(c);
        let last = |named: bool| {
            ["send", "say", "write", "reply", "forward", "text"].iter().find_map(|v| after(c, v))?;
            last_to(c, known).filter(|x| x.1 || !named).and_then(|x| c.get(x.0..))
        };
        // "message the boss", but "text the total to Ben".
        let verb = || TO.iter().find_map(|v| after(c, v)).filter(|r| after(r, "the").is_none() || last(true).is_none());
        // "send Mia the photos", "let mum know"; "write Shopping list", "answer the question", "wish list" name nobody.
        let asked = || {
            let (v, r) = asks(c)?;
            let (w, more) = first(r, 1);
            let ok = match v {
                "send" | "write" => {
                    known(bare(w)) || somebody(w) && (starts_text(first(more, 1).0) || after(more, "a").is_some())
                }
                _ => somebody(w) || !is("the a an", w) && !more.is_empty(),
            };
            ok.then_some(r)
        };
        let Some(rest) = verb().or_else(|| last(true)).or_else(asked).or_else(|| last(false)) else {
            // "message Mia and Ben about dinner": Ben too.
            let w = bare(first(c, 1).0);
            if !all.is_empty() && somebody(w) {
                let rest = format!("{} about", c.trim_end_matches(['.', '!', '?']));
                // "Ben Sam, Rafi and Mia are here": who of them it is for cannot be told.
                let goes = is(GOES, first(first(c, 1).1, 1).0);
                if goes && open && all.len() > 1 {
                    return None;
                }
                // "Road 7, House 12" is no list of people; "Mia is here" and what follows "Ben:" is told.
                if told || goes || !open && !known(w) {
                    continue;
                }
                let (to, _, left) = names(&rest, known)?;
                let next = first(left, 1).0;
                if !is(GOES_ON, next) && !starts_text(next) {
                    return None;
                }
                all.extend(to);
            }
            continue;
        };
        // The whole rest may be the name: a word more lets it be read.
        let rest = format!("{} about", rest.trim_end_matches(['.', '!', '?']));
        let (to, colon, left) = names(&rest, known)?;
        let next = first(left, 1).0;
        // "mia khan hello": who that is only the AI can tell. "Mia flowers", "mum I'm late": the name is over.
        let over = is(GOES_ON, next) || to.last().is_some_and(|t| over(t, left));
        if !colon && !left.starts_with(',') && !over {
            return None;
        }
        // The name ended this part: one after "and" is another person, and not what it is about.
        (open, told) = (left.trim() == "about", colon);
        all.extend(to);
    }
    all.dedup();
    (!all.is_empty()).then_some(all)
}

/// The people of the order, each with the text for them when the person said it. Those whose text this is, when it is one.
pub(super) fn people(request: &str, known: &dyn Fn(&str) -> bool, text: Option<&str>) -> Vec<Message> {
    let mut all = match asked(request, known) {
        Some(a) => a.all,
        // "message jose hola", and the AI wrote "hola": the name is what stands before it.
        None if let Some(to) = text.and_then(|t| before(request, t)) => {
            vec![Message { to, text: String::new(), found: None, clear: true, chosen: false }]
        }
        None => {
            let to = recipients(request, known).unwrap_or_default();
            to.into_iter().map(|to| Message { to, text: String::new(), found: None, clear: true, chosen: false }).collect()
        }
    };
    let theirs = |m: &Message| text.is_some_and(|t| !m.text.is_empty() && words_of(t) == words_of(&m.text));
    if all.iter().any(theirs) {
        all.retain(theirs);
    }
    all
}

/// The program the order names for this person: "message Mia on Discord hello and Rafi on WhatsApp good morning".
pub(super) fn app_for(request: &str, to: &str) -> Option<&'static str> {
    let to = to.to_lowercase();
    let hers = plan::clauses(request).into_iter().filter(|c| c.contains(&to)).find_map(|c| place(&c));
    hers.or_else(|| place(&plan::unquoted(request))).map(|x| x.2)
}

/// The name in "message <name> <text>", for a text that is the order's own end.
fn before(request: &str, text: &str) -> Option<String> {
    let request = &*straight(request);
    let c = plainly(request);
    let rest = TO.iter().find_map(|v| after(c, v)).filter(|_| orders_send(request))?;
    let name = rest.strip_suffix(text.trim()).filter(|n| !text.trim().is_empty() && n.ends_with(char::is_whitespace))?.trim();
    let name = name.trim_end_matches([',', ':']);
    let ws = words_of(name);
    let one = (1..4).contains(&ws.len()) && !ws.iter().any(|w| is("and or to about that saying on in", w) || is(NOBODY, w));
    one.then(|| name.to_string())
}

/// The name ends where the text begins, so a chat of a longer name may be theirs: "Mia hello", "Mia movie tonight", but not
/// "mia khan hello" for Mia Lopez.
pub(super) fn name_ends(m: &Message) -> bool {
    m.chosen || m.clear || m.text.is_empty() || over(&m.to, &m.text)
}

/// `rest` is no part of the name before it.
fn over(name: &str, rest: &str) -> bool {
    let (w, more) = first(rest, 1);
    // "Mia Will you come?": no last name. "rafi কেমন আছো": nobody's name goes on in other letters.
    let asks = is("will may", w) && is("i you we", first(more, 1).0);
    let latin = |s: &str| s.chars().find(|c| c.is_alphabetic()).is_none_or(|c| c < '\u{250}');
    asks || starts_text(w) || big(name) && !big(w) || latin(name) && !latin(w)
}

/// "my friend named N1E6 hello": who, then what. Gives what follows this message.
fn named_first<'a>(order: &'a str, known: &dyn Fn(&str) -> bool, placed: usize, all: &mut Vec<Message>) -> Option<&'a str> {
    let (mut to, mut colon, mut s) = names(order, known)?;
    // "mia khan: hello", "mia khan on discord hello": the name goes on to the mark.
    if !colon
        && let [name] = to.as_mut_slice()
        && !over(name, s)
        && let Some(end) = s.split_whitespace().take(3).map(|w| w.as_ptr() as usize - s.as_ptr() as usize + w.len()).find(|end| {
            let next = s[*end..].trim_start();
            s[..*end].ends_with(':')
                || !next.is_empty() && next.len() == placed
                || next.starts_with(['"', '\u{201c}'])
                || next.starts_with("- ")
        })
    {
        *name = format!("{name} {}", s[..end].trim_end_matches(':'));
        (colon, s) = (s[..end].ends_with(':'), &s[end..]);
    }
    let s = s.trim_start_matches([',', ':', '-', ' ']);
    let marked = order[..order.len() - s.len()].trim_end().ends_with([',', ':', '-']);
    let words = ["a message saying", "saying that", "saying", "that says", "that", "with the text", "with"]
        .iter()
        .find_map(|p| after(s, p));
    // "that ...", ": ...": what follows is the text itself, whatever it begins with.
    let (text, left) = text_of(words.unwrap_or(s), known, colon || words.is_some())?;
    let clear = marked || words.is_some() || s.starts_with(['"', '\'', '\u{201c}', '\u{2018}']) || s.len() == placed;
    all.extend(to.into_iter().map(|to| Message { to, text: text.clone(), found: None, clear, chosen: false }));
    Some(left)
}

/// The text at the start of `s`, and the order after it.
fn text_of<'a>(s: &'a str, known: &dyn Fn(&str) -> bool, told: bool) -> Option<(String, &'a str)> {
    let next = |r: &'a str| {
        let r = r.trim_start_matches([',', '.', ';', ' ']);
        let r = after(r, "and").unwrap_or(r);
        after(r, "then").unwrap_or(r)
    };
    if let Some(&(a, b)) = crate::effects::quoted(s).first().filter(|q| s[..q.0].chars().count() == 1) {
        let end = b + s[b..].chars().next().map_or(0, char::len_utf8);
        let left = next(&s[end..]);
        // "... 'hi' and Rafi 'hello'": the same verb again.
        return Some((s[a..b].to_string(), left)).filter(|t| !t.0.trim().is_empty() && verb(t.1));
    }
    // What is only told of is no text: "to call me", "about the party", "the address", "a joke".
    let start = first(s, 1).0;
    if s.is_empty()
        || !told && crate::effects::to_make(s)
        || !told
            && is(
                "to about how what why when where if whether and or my your instead not later tomorrow tonight today now soon again",
                start,
            )
    {
        return None;
    }
    let low = s.to_lowercase();
    // "that I'll call him later": him may be the one it goes to, and is "you" there.
    if words_of(s).iter().any(|w| is("he she him her his", w)) {
        return None;
    }
    // "hello at 5pm", "good morning tomorrow": after a whole message comes the time to send it.
    let later = |i: usize| {
        let (head, tail) = (words_of(low.get(..i).unwrap_or("")), words_of(low.get(i..).unwrap_or("")));
        let time = match tail.first().map_or("", String::as_str) {
            "at" | "in" => tail.get(1).is_some_and(|w| w.starts_with(|c: char| c.is_ascii_digit())),
            "tomorrow" | "tonight" | "later" => true,
            _ => false,
        };
        time && head.last().is_some_and(|w| is(SHORT, w))
    };
    if low.match_indices(' ').any(|(i, _)| later(i)) {
        return None;
    }
    for join in
        [", but ", " but ", ", and then ", ", then ", ", and ", ". then ", ". and ", " and then ", " and ", " then ", ". ", ", "]
    {
        for (i, _) in low.match_indices(join) {
            let (head, tail) = (&s[..i], s[i + join.len()..].trim());
            let named = ["also", "not"].iter().find_map(|k| after(tail, k)).unwrap_or(tail);
            let (w, more) = first(named, 1);
            let w = bare(w);
            let ended = words_of(head).last().is_some_and(|w| is(SHORT, w));
            if verb(tail) && !tail.is_empty() {
                return Some((head.trim().to_string(), tail));
            }
            // "message Mia hello and Rafi good morning"; "hello and Ben is here" is one text, "hello and Rafi" may be both.
            if (known(w) || big(w)) && !starts_text(w) && !is(GOES, first(more, 1).0) {
                let next = ended && join.contains("and") && named == tail && starts_text(first(more, 1).0);
                return next.then(|| (head.trim().to_string(), tail));
            }
            // "hello and open chrome": told to the friend, or an order to us.
            if said::ORDERS.iter().any(|o| w.to_lowercase().starts_with(o)) || sc_core::pc::sounds_like_order(tail) {
                return None;
            }
        }
    }
    Some((s.to_string(), ""))
}

fn verb_of(s: &str) -> bool {
    TO.iter().any(|v| after(s, v).is_some())
}

/// Nothing, or an order that begins with a word for sending.
fn verb(s: &str) -> bool {
    s.is_empty() || verb_of(s) || TEXT.iter().any(|v| after(s, v).is_some())
}

/// "hello to Mia", "Mia hello" after "send" or "say".
fn text_first<'a>(s: &'a str, say: bool, known: &dyn Fn(&str) -> bool, all: &mut Vec<Message>) -> Option<&'a str> {
    let at = last_to(s, known)?.0;
    let (text, to) = (s.get(..at - 4)?.trim(), s.get(at..)?.trim());
    let quoted = crate::effects::quoted(text).first().map(|q| text[q.0..q.1].to_string());
    // "send the money to Mia" and "send photos to Mia" are no words to write.
    let words = || {
        let greets = words_of(text).first().is_some_and(|w| is(SHORT, w) || is("good happy i i'm we see sorry congrats", w));
        // "say gg to Max": one word after "say" is the text, unless it only stands for one.
        let one = say && matches!(&words_of(text)[..], [w] if !is("something anything nothing what it that this so", w));
        (greets || one).then(|| text.to_string())
    };
    let text = quoted.or_else(words)?;
    let mut to = to;
    while let (w, r) = first(to, 1)
        && is(LEAD, w)
        && !r.is_empty()
    {
        to = r;
    }
    let to = to.trim_end_matches(['.', '!']).trim_matches(['@', '"', '\'']);
    let ok = !to.is_empty()
        && to.split(' ').count() < 4
        && !is(NOBODY, first(to, 1).0)
        && !is_app(to)
        && !to.contains([',', ';'])
        && !["and", "to", "because", "from"].iter().any(|w| to.contains(&format!(" {w} ")));
    ok.then(|| all.push(Message { to: to.to_string(), text, found: None, clear: true, chosen: false }))?;
    Some("")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(request: &str, known: &[&str]) -> Option<Vec<(String, String)>> {
        let known = |w: &str| known.iter().any(|n| fits(w, n));
        asked(request, &known).map(|a| a.all.into_iter().map(|m| (m.to, m.text)).collect())
    }

    /// A clause of its own that speaks of the sending and says wait is for us; the same words with a thing or a person in them
    /// are told to somebody.
    #[test]
    fn a_wait_with_the_sending_is_ours() {
        let mut hits = vec![];
        for (order, waits) in [
            ("schreib Jonas ich komme, aber warte noch mit dem Senden", true),
            ("schreib Mia ich bin da aber wart mit dem Abschicken bis ich ok sage", true),
            ("sag Mia ich komme, schick es aber erst später ab", true),
            ("escribe a Mia que llego tarde, pero espera antes de enviarlo", true),
            ("dile a Mia que ya voy pero espera un poco para mandarlo", true),
            ("Mia ke bolo ami ashchi, kintu pathanor age opekkha koro", true),
            ("মিয়াকে বলো আমি আসছি, কিন্তু পাঠানোর আগে অপেক্ষা করো", true),
            ("text Mia I'm outside but wait with sending it", true),
            ("escribe a Mia que llego tarde, pero no la mandes todavía", true),
            ("schreib Mia hallo, das bitte noch nicht abschicken", true),
            ("schreib Mia hallo und warte dann mit dem Senden", true),
            ("schreib Mia hallo und ich schicke das Foto später", false),
            ("escribe a Mia que llego tarde pero no lo mandes todavía por favor gracias", true),
            ("message Mia dinner tomorrow, don't send it yet", true),
            ("message Mia dinner tomorrow, wait with sending it", true),
            ("tell Mia I'm late, hold the sending for now", true),
            ("tell Mia to wait with sending the parcel", false),
            ("text Mia I'm home, wait with sending the parcel", false),
            ("sag Mia, sie soll mit dem Senden des Pakets warten", false),
            ("schreib Jonas, er soll das Paket erst später abschicken", false),
            ("sag Mia, sie soll das Paket nicht schicken", false),
            ("dile a Mia que espere antes de enviar el paquete", false),
            ("dile a Mia, que no mande el paquete", false),
            ("sag Mia ich komme später", false),
            ("texte a Mia que llego tarde, pero no lo mandes todavía", true),
            ("dile a Mia que llego más tarde", false),
            ("Mia ke bolo ami pore ashbo", false),
            ("schreib Mia später hallo", true),
            ("Mia ke pore bolo ami ashchi", true),
            ("schreib Mia guten Morgen", false),
            ("schreib Mia hallo, schick es später", true),
            ("Mia ke bolo parcel ta pore pathate", false),
            ("Mia ke bolo, parcel ta ekhon jeno na pathay", false),
            ("মিয়াকে বলো পার্সেলটা পরে পাঠাতে", false),
        ] {
            if held(&ours(order)) != waits {
                hits.push(format!("{order}: {} | {}", if waits { "goes" } else { "is held" }, ours(order)));
            }
        }
        assert!(hits.is_empty(), "{}: {hits:#?}", hits.len());
    }

    /// Every way to say that the person sends it: held. The same words as a message to her, or about a thing: sent.
    #[test]
    fn who_sends_it_themselves_holds_it() {
        let mut hits = vec![];
        for (says, waits) in [
            ("I'll hit send myself", true),
            ("I'll press send", true),
            ("I will click send myself when I'm ready", true),
            ("I\u{2019}ll tap the send button", true),
            ("but I'll send it myself", true),
            ("I'll send it off myself", true),
            ("I'd rather send it myself", true),
            ("I want to press send myself", true),
            ("I'm going to send it myself", true),
            ("I'll do the sending", true),
            ("I'll be the one who sends it", true),
            ("let me send it", true),
            ("let me hit enter", true),
            ("leave the sending to me", true),
            ("leave the send button to me", true),
            ("leave it unsent", true),
            ("just draft it", true),
            ("only write it", true),
            ("just type it so I can check it", true),
            ("don't hit send", true),
            ("don't click on the send button", true),
            ("so I can check it first", true),
            ("so I can hit send myself", true),
            ("I'll send the form myself", false),
            ("I'll send it to you myself", false),
            ("I can send it", false),
            ("let me send you the form", false),
            ("leave the key to me", false),
            ("just write to me", false),
            ("don't click the link", false),
        ] {
            // Behind a comma, and behind a colon where the words speak of the sending.
            let colon = !says.starts_with("just") && !says.starts_with("only") && !says.starts_with("so I can check");
            for order in [format!("message Mia the shop is open, {says}"), format!("text Mia: the shop is open, {says}")]
                .iter()
                .take(1 + usize::from(colon))
            {
                if held(&ours(order)) != waits {
                    hits.push(format!("{order}: {} | {}", if waits { "goes" } else { "is held" }, ours(order)));
                }
            }
        }
        for order in [
            "tell Mia: I'll send it myself tomorrow",
            "tell Mia: I have the form, I'll send it myself tomorrow",
            "tell Mia: I'll hit send myself",
            "tell Mia I'll send it myself tomorrow",
            "text Mia that I'll press send tonight",
            "write a message to Mia saying I'll hit send myself",
            "message Mia \"hello, I'll hit send myself\"",
        ] {
            if held(&ours(order)) {
                hits.push(format!("{order}: is held | {}", ours(order)));
            }
        }
        assert!(hits.is_empty(), "{}: {hits:#?}", hits.len());
    }

    /// A greeting or "can u" before the verb, and "shoot Omar a message that ...": plain orders with a plain text.
    #[test]
    fn a_greeting_and_a_message_that() {
        let mut hits = vec![];
        for (order, text) in [
            ("hey can u text Omar im outside", Some("im outside")),
            ("hey, could you message Omar hello", Some("hello")),
            ("hi please text Omar hello", Some("hello")),
            ("ok text Omar hello", Some("hello")),
            ("shoot Omar a message that the meeting moved to 4", Some("the meeting moved to 4")),
            ("can you drop Omar a quick text saying I'm late", Some("I'm late")),
            ("give Omar a message: call me", Some("call me")),
            ("send Omar a text that dinner is ready", Some("dinner is ready")),
            ("shoot Omar a message that I'm late but don't send it yet", None),
            ("give Omar a text box", None),
            ("shoot Omar a message about dinner", None),
        ] {
            let got = asked(order, &|w| w.eq_ignore_ascii_case("omar"));
            let one = got.as_ref().filter(|a| a.all.len() == 1 && a.all[0].to == "Omar").map(|a| a.all[0].text.as_str());
            if one != text {
                hits.push(format!("{order}: {got:?}"));
            }
        }
        // What is told stays word for word.
        let got = asked("tell Omar hey shoot Ben a message that I'm late", &|w| w == "Omar").map(|a| a.all[0].text.clone());
        assert!(got.as_deref().is_none_or(|t| t == "hey shoot Ben a message that I'm late"), "{got:?}");
        assert!(hits.is_empty(), "{}: {hits:#?}", hits.len());
    }

    /// A time is ours only right after a greeting or the name; any other time is told to them, and nothing is held back.
    #[test]
    fn a_time_is_ours_only_after_a_greeting() {
        for (order, later) in [
            ("message Mia hello tomorrow", true),
            ("message Mia happy birthday tomorrow", true),
            ("message Mia Lopez hello tomorrow", true),
            ("message Mia hello at 17:00", true),
            ("message Mia hello on Monday", true),
            ("message Mia hello in 10 minutes", true),
            ("message Mia on Discord at 5pm hello", true),
            ("at 5pm message Mia hello", true),
            ("write to Mia later", true),
            ("message Mia hello, send it tomorrow", true),
            ("message Mia hello, but not until tomorrow", true),
            ("message Mia hello, tomorrow", true),
            ("message Mia hello, at 5pm", true),
            ("message Mia hello next week", true),
            ("message Mia hi at noon", true),
            ("message Mia Lopez at 5pm hello", true),
            ("message Mia Lopez next Friday happy birthday", true),
            ("message mia lopez at 5pm hello", true),
            ("message Mia Pizza at 8", false),
            ("text Mia Pizza at 8 is fine", false),
            ("tell Mia next week works", false),
            ("message Mia lunch at noon", false),
            ("message Mia Lopez lunch at noon", false),
            ("message Mia see you next week", false),
            ("tell Mia next week is fine", false),
            ("tell Mia Lopez dinner is at 8", false),
            ("message Mia good luck tomorrow", false),
            ("message Mia hi, dinner at 8?", false),
            ("message Mia congrats on tomorrow", false),
            ("message Mia lunch on Friday", false),
            ("message Mia back in 10 minutes", false),
            ("message Mia see you later", false),
            ("invite Mia to dinner at 8", false),
            ("thank Mia for tonight", false),
            ("remind Ben about the meeting on Monday", false),
        ] {
            assert_eq!(held(&ours(order)), later, "{order}: {}", ours(order));
        }
    }

    #[test]
    fn the_messages_of_an_order() {
        for (order, all) in [
            ("Open Discord and message my friend named N1E6 hello", vec![("N1E6", "hello")]),
            ("message mia on discord: I am late", vec![("mia", "I am late")]),
            ("on WhatsApp, text Mia Khan I'm on my way", vec![("Mia Khan", "I'm on my way")]),
            ("tell Rafi that the meeting moved to 5", vec![("Rafi", "the meeting moved to 5")]),
            ("say hi to Mia", vec![("Mia", "hi")]),
            ("say gg to max on discord", vec![("max", "gg")]),
            ("gg to max on discord", vec![("max", "gg")]),
            ("send \"see you at 5, and bring milk\" to Mia", vec![("Mia", "see you at 5, and bring milk")]),
            ("message Mia hello and message Rafi hi", vec![("Mia", "hello"), ("Rafi", "hi")]),
            ("message Mia and Rafi good night", vec![("Mia", "good night"), ("Rafi", "good night")]),
            ("dm Mia I love rice and fish", vec![("Mia", "I love rice and fish")]),
            ("message Mia: call me", vec![("Mia", "call me")]),
            ("open Instagram and message N1E6 happy new year", vec![("N1E6", "happy new year")]),
            ("open Discord and message N1E6 I'm late", vec![("N1E6", "I'm late")]),
        ] {
            let all: Vec<_> = all.into_iter().map(|(a, b)| (a.to_string(), b.to_string())).collect();
            assert_eq!(read(order, &[]), Some(all), "{order}");
        }
        assert_eq!(read("message mia khan hello", &["Mia Khan"]), Some(vec![("mia khan".into(), "hello".into())]));
    }

    #[test]
    fn a_message_says_whether_the_order_parts_name_and_text() {
        for (order, clear) in [
            ("message Mia: hello", true),
            ("message Mia, hello", true),
            ("message Mia - hello", true),
            ("message Mia \"hello\"", true),
            ("message Mia \u{201c}hello\u{201d}", true),
            ("tell Mia that dinner is ready", true),
            ("message Mia saying dinner is ready", true),
            ("message mia khan on discord hello", true),
            ("message mia khan: hello", true),
            ("message mia khan \"hello\"", true),
            ("message Mia and Rafi: hello", true),
            ("message  Mia  and  Rafi:  hello", true),
            ("message Mia\nand Rafi:\nhello", true),
            ("message Mia, Rafi and Ben: hello", true),
            ("send hello to Mia", true),
            ("message mia khan hello", false),
            ("message Mia hello", false),
            ("message  Mia\n hello", false),
            ("message Mia and Rafi hello", false),
            ("message Mia, Rafi and Ben hello", false),
            ("send Mia hello", false),
            ("message Mia hello on discord", false),
            ("on discord, message Mia hello", false),
        ] {
            let all = asked(order, &|_| false).map(|a| a.all).unwrap_or_default();
            assert!(!all.is_empty() && all.iter().all(|m| m.clear == clear), "{order}: {all:?}");
        }
        for order in ["message mia khan: hello", "message mia khan on discord hello", "message mia khan \"hello\""] {
            assert_eq!(read(order, &["Mia Lopez"]), Some(vec![("mia khan".into(), "hello".into())]), "{order}");
        }
        assert!(people("message Mia about dinner", &|_| false, None)[0].clear);
    }

    #[test]
    fn the_one_person_of_an_order() {
        let of = |order: &str, known: &[&str]| recipient(order, &|w| known.iter().any(|n| fits(w, n)));
        for (order, to) in [
            ("message Mia about dinner on Discord", "Mia"),
            ("message Mia about Ben", "Mia"),
            ("message Mia Khan about dinner", "Mia Khan"),
            ("open Discord and message my friend named N1E6 about dinner", "N1E6"),
            ("reply to Mia", "Mia"),
            ("send a joke to Mia", "Mia"),
        ] {
            assert_eq!(of(order, &["Mia Lopez", "Ben"]).as_deref(), Some(to), "{order}");
        }
        for order in
            ["message Discord about dinner", "message Mia and Ben about dinner", "message mia khan about dinner", "write a note"]
        {
            assert_eq!(of(order, &["Mia Lopez", "Ben"]), None, "{order}");
        }
    }

    /// Whom the AI's own Enter may go to: a name too many lets it go wrong, one that is none blocks other work.
    #[test]
    fn everybody_an_order_writes_to() {
        let of = |order: &str| {
            let names = ["Mia Lopez", "Rafi", "Ben", "Sam"];
            recipients(order, &|w| names.iter().any(|n| fits(w, n))).unwrap_or_default().join(",")
        };
        for (order, to) in [
            ("ask Ben if he can come", "Ben"),
            ("let Ben know I'm late", "Ben"),
            ("wish Ben a happy birthday", "Ben"),
            ("send Ben the file", "Ben"),
            ("send Shopping list to Ben", "Ben"),
            ("text the total to Ben", "Ben"),
            ("say sorry to Ben because I went to Rafi", "Ben"),
            ("reply to Ben ok", "Ben"),
            ("send Ben the address: Road 7, House 12", "Ben"),
            ("message Ben about dinner and Rafi about lunch", "Ben,Rafi"),
            ("message Ben: Mia, Sam and Rafi are here", "Ben"),
            ("message Ben, Rafi is here", "Ben"),
            ("sag Ben, dass ich komme", "Ben"),
            ("schreib eine Nachricht an Ben", "Ben"),
            ("dile a Ben que llego tarde", "Ben"),
            ("Ben ke bolo ami asbo", "Ben"),
            ("বেনকে বলো আমি আসছি", "বেন"),
            // Nobody is written to, or it is not for now.
            ("answer the question", ""),
            ("write Shopping list in Notepad", ""),
            ("drop the file in Downloads", ""),
            ("wish list", ""),
            ("let it snow", ""),
            ("remind me to call Mia", ""),
            ("schreib Hallo in die Notiz", ""),
            ("amake bolo total koto", ""),
            ("write to Ben later", ""),
            ("message Ben hello at 5pm", ""),
            ("message Ben about dinner at 8", "Ben"),
            ("message Ben about dinner tomorrow", "Ben"),
            ("ask Ben to come at 8", "Ben"),
            ("text Ben movie at 8", "Ben"),
            ("5 plus 7", ""),
            ("let Ben know when the download is done", ""),
            ("ask Ben if he can come and don't send it yet", ""),
            ("text Ben I'm outside and I will send it myself", ""),
            ("envía hola a Ben, pero no lo envíes todavía", ""),
            ("Ben ke hello pathao, ekhon pathio na", ""),
            ("message Ben Sam, Rafi and Mia are here", ""),
        ] {
            assert_eq!(of(order), to, "{order}");
        }
    }

    #[test]
    fn each_person_keeps_the_program_named_for_them() {
        for order in [
            "message Mia hello on Discord and message Rafi hi on WhatsApp",
            "message Mia on Discord hello and Rafi on WhatsApp good morning",
        ] {
            assert_eq!((app_for(order, "Mia"), app_for(order, "Rafi")), (Some("discord"), Some("whatsapp")), "{order}");
            assert_eq!(asked(order, &|_| true), None, "{order}");
        }
        assert_eq!(app_for("on Discord, message Mia hello and Rafi hi", "Rafi"), Some("discord"));
        assert_eq!(app_for("message Mia hello", "Mia"), None);
    }

    #[test]
    fn what_is_no_message_for_code() {
        for order in [
            "message Mia",
            "message my friend hello",
            "message my friend how are you",
            "message Mia about the party",
            "tell me a joke",
            "tell me what Mia wrote",
            "write hello to Mia but don't send it",
            "message Mia hello when I am home",
            "message Mia hello at 5pm",
            "what did Mia message me",
            "message Mia hello, let me see it first",
            "message Mia hello but show me before you send",
            "message Mia hello, don't text her yet",
            "message Discord hello",
            "text box hello",
            "message Mia the address of the hotel",
            "message Mia hello and open Chrome",
            "send the money to Mia",
            "say something to Mia",
            "hello to Mia",
            "send an email to Mia",
            "type hello",
        ] {
            assert_eq!(read(order, &[]), None, "{order}");
        }
    }
}
