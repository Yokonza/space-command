//! B1b: plain PC orders said with a time ("shut down in 20 minutes"), several at once ("mute and lock"), corrected in
//! mid-sentence ("volume 30, no, 40") or in another language (`plain.txt`), as the English orders the fixed parsers know,
//! each with its time. No order of its own: every part must be one those parsers do, and every word must be used, so a
//! sentence with one word nobody knows stays with the AI as a whole.

use crate::instant::{Instant, parse};
use sc_core::pc::{Heard, Known, Pc, heard, orders_as_said};
use std::sync::OnceLock;

/// One order, and when: "in 20 minutes", "at 11 pm"; None is now.
#[derive(Debug, Clone, PartialEq)]
pub struct Part {
    pub at: Option<String>,
    pub order: String,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Plain {
    Do(Vec<Part>),
    /// "cancel that shutdown": what waits, as its order starts ("shut down", "restart", "sleep", "lock").
    Cancel(&'static str),
    /// "how long until it shuts down?"
    Left(&'static str),
    /// "shut down later": only the person knows when.
    When,
}

#[derive(Debug, Clone, PartialEq)]
enum Tok {
    Word(String),
    /// The verb of an order, in English.
    Verb(String),
    At(String),
    For(String),
    Until(String),
    Now,
}
use Tok::{At, For, Now, Until, Verb, Word};

impl Tok {
    fn is(&self, w: &str) -> bool {
        matches!(self, Word(x) if x == w)
    }
    fn words(&self) -> &str {
        match self {
            Word(w) | Verb(w) => w,
            _ => "",
        }
    }
}

struct Entry {
    /// Each place's words; None is the "*".
    from: Vec<Option<Vec<String>>>,
    to: Vec<Tok>,
}

fn languages() -> &'static [Vec<Entry>] {
    static ALL: OnceLock<Vec<Vec<Entry>>> = OnceLock::new();
    ALL.get_or_init(|| {
        let mut all: Vec<Vec<Entry>> = vec![];
        for l in include_str!("plain.txt").lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')) {
            if l.starts_with('[') {
                all.push(vec![]);
                continue;
            }
            let (from, to) = l.split_once(" = ").unwrap_or_else(|| panic!("plain.txt: {l}"));
            let place = |w: &str| (w != "*").then(|| w.split('|').map(fold).collect());
            let to = match to.strip_prefix('!') {
                Some(v) => vec![Verb(v.into())],
                None if to == "-" => vec![],
                None => to.split(' ').map(|w| Word(w.into())).collect(),
            };
            all.last_mut().expect("a [language] first").push(Entry { from: from.split(' ').map(place).collect(), to });
        }
        for l in &mut all {
            l.sort_by_key(|e| std::cmp::Reverse(e.from.iter().flatten().count()));
        }
        all
    })
}

/// Lower case without accents, and digits of any script as 0 to 9.
pub(crate) fn fold(w: &str) -> String {
    let mut out = String::new();
    for c in w.to_lowercase().chars() {
        match c {
            'á' | 'à' | 'ä' => out.push('a'),
            'é' | 'è' => out.push('e'),
            'í' => out.push('i'),
            'ó' | 'ö' => out.push('o'),
            'ú' | 'ü' => out.push('u'),
            'ñ' => out.push('n'),
            'ß' => out.push_str("ss"),
            '\u{2019}' | '\u{2018}' => out.push('\''),
            // The dot under a Hindi or Bangla letter, alone or in the letter, and accents written on their own.
            '\u{93C}' | '\u{9BC}' | '\u{300}'..='\u{36F}' => {}
            '\u{9DC}' => out.push('\u{9A1}'),
            '\u{9DD}' => out.push('\u{9A2}'),
            '\u{9DF}' => out.push('\u{9AF}'),
            '\u{958}'..='\u{95F}' => out.push(['क', 'ख', 'ग', 'ज', 'ड', 'ढ', 'फ', 'य'][c as usize - 0x958]),
            '\u{966}'..='\u{96F}' => out.push((b'0' + (c as u32 - 0x966) as u8) as char),
            '\u{9E6}'..='\u{9EF}' => out.push((b'0' + (c as u32 - 0x9E6) as u8) as char),
            c => out.push(c),
        }
    }
    out
}

/// The words, "," for every mark that ends a part; "11tay" is "11 tay", "11pm" stays.
fn tokens(text: &str) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    for raw in fold(text).split_whitespace() {
        let w = raw.trim_matches(|c: char| ",;.!?:\"।¡¿".contains(c)).trim_end_matches('%');
        let digits = w.len() - w.trim_start_matches(|c: char| c.is_ascii_digit()).len();
        match w[digits..].chars().next() {
            Some(c) if digits > 0 && c.is_alphabetic() && !matches!(&w[digits..], "am" | "pm" | "a.m" | "p.m") => {
                out.extend([w[..digits].to_string(), w[digits..].to_string()]);
            }
            _ if !w.is_empty() => out.push(w.to_string()),
            _ => {}
        }
        if raw.ends_with([',', ';', '.', '!', '।']) || matches!(raw, "-" | "\u{2013}" | "\u{2014}") {
            out.push(",".into());
        }
    }
    while out.last().is_some_and(|w| w == ",") {
        out.pop();
    }
    out
}

fn ends_part(w: &str, l: &[Entry]) -> bool {
    let to = |x: &str| {
        l.iter().any(|e| {
            e.from.len() == 1 && e.from[0].as_ref().is_some_and(|f| f.iter().any(|f| f == w)) && e.to == [Word(x.into())]
        })
    };
    matches!(w, "," | "and" | "then" | "&") || to("and") || to("then")
}

/// The words in English, as this language's list has them.
fn english(w: &[String], l: &[Entry]) -> Vec<Tok> {
    let mut out: Vec<Tok> = vec![];
    let mut w = w.to_vec();
    // Bangla "the" is written on the word.
    let listed = |x: &str| l.iter().flat_map(|e| e.from.iter().flatten()).any(|f| f.iter().any(|f| f == x));
    for x in w.iter_mut() {
        if let Some(bare) = x.strip_suffix("টা").filter(|b| !listed(x) && listed(b)) {
            *x = bare.to_string();
        }
    }
    let mut i = 0;
    'next: while i < w.len() {
        for e in l {
            let gap = e.from.iter().position(Option::is_none);
            let (head, tail) = (&e.from[..gap.unwrap_or(e.from.len())], &e.from[gap.map_or(e.from.len(), |g| g + 1)..]);
            let fits = |at: usize, p: &[Option<Vec<String>>]| {
                w.len() >= at + p.len() && p.iter().zip(&w[at..]).all(|(p, x)| p.as_ref().is_some_and(|p| p.contains(x)))
            };
            if !fits(i, head) {
                continue;
            }
            if gap.is_some() {
                let end = (i + head.len()..w.len()).find(|&j| ends_part(&w[j], l)).unwrap_or(w.len());
                // "mach den ton auf 30": "auf" with a number behind it belongs to the number.
                let number = |j: usize| w.get(j).is_some_and(|x| x.starts_with(|c: char| c.is_ascii_digit()));
                let end =
                    (i + head.len()..end).find(|&j| ["no", "wait", "sorry", "actually"].contains(&w[j].as_str())).unwrap_or(end);
                // "Put that on the desktop" switches nothing on.
                let small = |x: &String| {
                    l.iter().any(|e| e.to.is_empty() && e.from.len() == 1 && e.from[0].as_ref().is_some_and(|f| f.contains(x)))
                };
                let last = |j: usize| {
                    w[i] != "put"
                        || !e.to.iter().any(|x| x.words().starts_with("turn "))
                        || w[j..end].iter().take_while(|x| !["for", "in", "at", "until", "till"].contains(&x.as_str())).all(small)
                };
                let Some(at) = (i + head.len()..end)
                    .find(|&j| j + tail.len() <= end && fits(j, tail) && !number(j + tail.len()) && last(j + tail.len()))
                else {
                    continue;
                };
                w.drain(at..at + tail.len());
            }
            // "$1": the first of these words stays ("in about" is "in").
            out.extend(e.to.iter().map(|x| if x.is("$1") { Word(w[i].clone()) } else { x.clone() }));
            i += head.len();
            continue 'next;
        }
        out.push(Word(if w[i] == "&" { "and".into() } else { w[i].clone() }));
        i += 1;
    }
    // "At 9 30".
    for i in (2..out.len()).rev() {
        let two = out[i].words().len() == 2 && matches!(out[i].words().parse(), Ok(0..=59u32));
        let hour = matches!(out[i - 1].words().parse(), Ok(1..=24u32));
        let more = out.get(i + 1).is_some_and(|x| ["minutes", "seconds", "hours", "percent"].contains(&x.words()));
        if two && hour && !more && (out[i - 2].is("at") || out[i - 2].is("@no") && i + 1 == out.len()) {
            out[i - 1] = Word(format!("{}:{}", out[i - 1].words(), out[i].words()));
            out.remove(i);
        }
    }
    // "twenty five".
    let n = |t: &Tok| t.words().parse::<u32>().ok();
    for i in (1..out.len()).rev() {
        if let (Some(a @ (20 | 30 | 40 | 50 | 60 | 70 | 80 | 90)), Some(b @ 1..=9)) = (n(&out[i - 1]), n(&out[i])) {
            out[i - 1] = Word((a + b).to_string());
            out.remove(i);
        }
    }
    out
}

fn join(t: &[Tok]) -> String {
    t.iter().map(Tok::words).filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" ")
}

struct Reader<'a> {
    known: &'a Known,
    is_time: &'a dyn Fn(&str) -> bool,
    english: bool,
    /// Hindi and Bangla: the verb is the last word of its part.
    verb_last: bool,
    /// "Both of them": a time at the end is for all.
    all: bool,
}

/// `text` as plain orders. `is_time`: whether words are a whole time ("in 20 minutes"), from the scheduler, the one
/// place that reads times. None: the parsers know the words as they are, or only the AI does.
pub fn read(text: &str, known: &Known, is_time: &dyn Fn(&str) -> bool) -> Option<Plain> {
    let w = tokens(text);
    if w.is_empty() || w.len() > 30 {
        return None;
    }
    let question = text.trim_end().ends_with('?');
    let got = languages().iter().enumerate().find_map(|(i, l)| {
        let mut t = english(&w, l);
        // None of its words: not this language.
        if i > 0 && t.iter().map(Tok::words).eq(w.iter().map(String::as_str)) {
            return None;
        }
        let kindly = t.iter().any(|x| x.is("@kindly"));
        let r = Reader { known, is_time, english: i == 0, verb_last: i > 2, all: false };
        t.retain(|x| !x.is("@kindly"));
        // "Actually close chrome": nothing was said before it that it could take back.
        if ["actually", "sorry", "oops"].contains(&w[0].as_str())
            && t.first().is_some_and(|x| x.is("@no"))
            && w.get(1).is_none_or(|x| x != "no")
        {
            t.remove(0);
        }
        // "I want to" starts an order; after one it says why.
        for i in (0..t.len()).filter(|&i| t[i].is("@want")).collect::<Vec<_>>().into_iter().rev() {
            match i == 0 || matches!(t[i - 1].words(), "," | "and" | "then" | "so" | "@no") {
                true => drop(t.remove(i)),
                false => t[i] = Word("i".into()),
            }
        }
        let all = t.iter().any(|x| x.is("@all"));
        t.retain(|x| !x.is("@all"));
        let r = Reader { all, ..r };
        r.without_reason(&mut t);
        about_waiting(&r.times(t.clone())).or_else(|| if question && !kindly { None } else { r.corrected(t) })
    })?;
    // Said the way the parsers know already: theirs.
    match &got {
        Plain::Do(p) if p.iter().all(|p| p.at.is_none()) && one(text, known, false) => None,
        _ => Some(got),
    }
}

/// `read` for orders to do now: all of them, in order, or None.
pub fn now(text: &str, known: &Known) -> Option<Vec<String>> {
    match read(text, known, &|_| false)? {
        Plain::Do(p) if p.iter().all(|p| p.at.is_none()) => Some(p.into_iter().map(|p| p.order).collect()),
        _ => None,
    }
}

/// Orders of the PC itself, its sound and its programs: they need nothing in the window in front. `exact`: every name as
/// it is, none guessed.
fn one(order: &str, known: &Known, exact: bool) -> bool {
    match heard(order, known, None) {
        Some(Heard::Do(o)) => {
            !o.is_empty() && (!exact || o.iter().all(|o| matches!(o, Pc::Power(_))) || orders_as_said(order, known).is_some())
        }
        Some(_) => false,
        None => match parse(order) {
            Some(Instant::Mute(_) | Instant::System(_) | Instant::Screenshot) => true,
            Some(Instant::Keys(k)) => ["volumeup", "volumedown", "playpause", "nexttrack", "prevtrack", "win+d"].contains(&k),
            _ => false,
        },
    }
}

/// Whether fixed code does `order` now, whatever is in front.
pub fn by_code(order: &str, known: &Known) -> bool {
    one(order, known, false) || now(order, known).is_some()
}

/// The order that takes back one Hands sets to on or off.
pub fn back(order: &str) -> Option<String> {
    use crate::system_settings::Setting::{DoNotDisturb, NightLight, Radio};
    let lower = order.to_lowercase();
    let want = match parse(&lower)? {
        // Play and pause are one key: the music may have been switched since, so nothing takes it back.
        Instant::Mute(on) => return Some(if on { "unmute" } else { "mute" }.into()),
        Instant::System(Radio(r, on)) => Radio(r, !on),
        Instant::System(NightLight(on)) => NightLight(!on),
        Instant::System(DoNotDisturb(on)) => DoNotDisturb(!on),
        _ => return None,
    };
    let swap = |a: &str, b: &str| lower.split(' ').map(|w| if w == a { b } else { w }).collect::<Vec<_>>().join(" ");
    [("on", "off"), ("off", "on"), ("enable", "disable"), ("disable", "enable")]
        .iter()
        .map(|(a, b)| swap(a, b))
        .find(|w| parse(w) == Some(Instant::System(want.clone())))
}

/// "cancel that shutdown", "don't shut down anymore", "when does it restart?": about an order that waits.
fn about_waiting(t: &[Tok]) -> Option<Plain> {
    let mut kind = None;
    let (mut pc, mut timed) = (false, false);
    let mut rest = vec![];
    for x in t {
        match x {
            // "Don't turn off tonight, cancel that shutdown".
            Verb(v) if v == "shut down" && kind.is_some_and(|k| k == "turn off" || k == "close") => kind = Some("shut down"),
            Verb(v)
                if kind.is_none_or(|k| k == v)
                    && ["shut down", "turn off", "close", "restart", "sleep", "lock"].contains(&v.as_str()) =>
            {
                kind = Some(v.as_str())
            }
            Word(w) if w == "pc" => pc = true,
            Word(w) if w == "shutdown" => kind = Some("shut down"),
            Word(w) if w == "@no" => {}
            Word(w) => rest.push(w.as_str()),
            At(_) => timed = true,
            _ => return None,
        }
    }
    // "Cancel the 11 pm shutdown"; "don't shut down at 11, do it at 12" is more than that.
    if timed && !rest.iter().any(|w| ["cancel", "forget"].contains(w)) {
        return None;
    }
    let kind = match kind? {
        "restart" => "restart",
        "sleep" => "sleep",
        "lock" => "lock",
        "shut down" => "shut down",
        _ if pc => "shut down",
        _ => return None,
    };
    let only = |l: &[&str]| rest.iter().all(|w| l.contains(w));
    const NO: &[&str] = &["cancel", "stop", "forget", "undo", "don't", "dont", "not", "no", "never"];
    const AROUND: &[&str] = &[
        "the",
        "that",
        "my",
        "this",
        "do",
        "scheduled",
        "timer",
        "anymore",
        "any",
        "more",
        "after",
        "all",
        "it",
        ",",
        "mind",
        "about",
        "from",
        "of",
        "countdown",
        "planned",
        "pending",
        "you",
        "anyway",
        "off",
        "thing",
        "itself",
        "had",
        "i",
        "we",
        "set",
        "up",
        "for",
        "asked",
        "earlier",
        "thats",
        "that's",
        "is",
        "want",
        "to",
    ];
    const ASK: &[&str] = &["how", "when", "what"];
    const LEFT: &[&str] = &[
        "long",
        "much",
        "many",
        "minutes",
        "time",
        "is",
        "left",
        "until",
        "before",
        "till",
        "it",
        "the",
        "my",
        "will",
        "does",
        "do",
        "going",
        "to",
        "there",
        "remaining",
        "happening",
        ",",
        "got",
        "you",
        "still",
        "again",
        "more",
        "now",
        "i",
        "have",
        "we",
        "at",
        "scheduled",
        "@after",
        "off",
        "gonna",
        "for",
        "longer",
        "itself",
        "up",
        "set",
        "be",
        "in",
    ];
    let has = |l: &[&str]| rest.iter().any(|w| l.contains(w));
    match () {
        _ if has(NO) && only(&[NO, AROUND].concat()) => Some(Plain::Cancel(kind)),
        // "How do I shut down the PC" asks for something else.
        _ if rest.first().is_some_and(|w| ASK.contains(w))
            && only(&[ASK, LEFT].concat())
            && !(has(&["how"]) && !has(&["long", "much", "many"]))
            && !(has(&["what"]) && !has(&["time"])) =>
        {
            Some(Plain::Left(kind))
        }
        _ => None,
    }
}

impl Reader<'_> {
    /// Nothing is missing: an order, or about one that waits.
    fn whole(&self, t: &[Tok]) -> bool {
        self.corrected(t.to_vec()).is_some() || about_waiting(&self.times(t.to_vec())).is_some()
    }

    /// "Turn it down, it's way too loud", "mute for 10 minutes the kids need to sleep", "I'm off to bed so turn it off": what
    /// only says why goes. Not when it holds a verb, a number, a condition or a no: that may be part of the order.
    fn without_reason(&self, t: &mut Vec<Tok>) {
        const IT_IS: &[&str] = &["i'm", "im", "it's", "its", "we're"];
        const WHY: &[&str] = &["i", "i'll", "i've", "we", "we've", "ich", "ami", "আমি"];
        // Others than the person: only with a verb of theirs, or "the bluetooth" is something to do.
        const TALK: &[&str] = &[
            "need", "needs", "is", "are", "has", "have", "got", "want", "wants", "go", "going", "can", "keeps", "will", "hurt",
            "hurts", "fell", "just", "hai", "hain", "hoon", "ist", "sind",
        ];
        const MORE: &[&str] =
            &["if", "unless", "until", "not", "never", "no", "@no", "or", "when", "in", "for", "@after", "@for", "and", "where"];
        // "Play the song I liked": which one, not why.
        const WHICH: &[&str] = &["song", "music", "video", "window", "app", "program", "one", "thing", "tab", "file"];
        let number = |x: &Tok| x.words().starts_with(|c: char| c.is_ascii_digit());
        let order = |t: &[Tok]| t.iter().any(|x| matches!(x, Verb(_)) || number(x) || MORE.contains(&x.words()));
        let talks = |x: &Tok| TALK.contains(&x.words()) || x.words().ends_with("'s");
        let why = |t: &[Tok]| {
            let first = t.first().map_or("", Tok::words);
            if first == "because" {
                return !t
                    .iter()
                    .any(|x| matches!(x, Verb(_)) || number(x) || ["if", "unless", "@no", "then"].contains(&x.words()));
            }
            // "Dinner is ready", "the kids need to sleep"; "that is open" says which.
            let verb = t.iter().take(3).any(talks) || t.last().is_some_and(|x| ["hai", "hain", "hoon"].contains(&x.words()));
            let other = t.len() > 2
                && verb
                && !TALK.contains(&first)
                && !["that", "which", "who", ",", "", "minutes", "hours", "seconds"].contains(&first);
            let aim = first == "to" && t.len() > 2 && ["wake", "help", "save", "let", "keep", "get"].contains(&t[1].words());
            // "I'll be asleep by then".
            let said = if t.last().is_some_and(|x| x.is("then")) { &t[..t.len() - 1] } else { t };
            !order(said) && !said.iter().any(|x| x.is("then")) && (IT_IS.contains(&first) || WHY.contains(&first) || other || aim)
        };
        // "I'm done for today so close chrome".
        let mine = |x: &Tok| IT_IS.contains(&x.words()) || WHY.contains(&x.words());
        let act =
            |x: &Tok| matches!(x, Verb(_)) || number(x) || ["if", "unless", "@no", "when", "not", "and"].contains(&x.words());
        if let Some(k) = t.iter().position(|x| x.is("so")) {
            if why(&t[..k]) || mine(&t[0]) && !t[..k].iter().any(act) {
                t.drain(..k);
            } else if why(&t[k + 1..]) || k + 3 < t.len() && !order(&t[k + 1..]) && self.whole(&t[..k]) {
                t.truncate(k);
            }
            t.retain(|x| !x.is("so"));
        }
        // "I'm heading out, lock the pc"; "I told him, ..." is no reason.
        if let Some(k) = t.iter().position(|x| x.is(","))
            && (IT_IS.contains(&t[0].words()) || t[0].is("ami") || t[0].is("আমি"))
            && why(&t[..k])
        {
            t.drain(..=k);
        }
        let own = |x: &Tok| x.is("because") || IT_IS.contains(&x.words()) || WHY.contains(&x.words());
        let part_of_it = |i: usize| {
            let sure = ["because", "it's", "its"].contains(&t[i].words());
            let mine = IT_IS.contains(&t[i].words()) || WHY.contains(&t[i].words());
            let before = t[i - 1].words();
            !sure && WHICH.contains(&before)
                || !mine
                    && (!self.verb_last && matches!(t[i - 1], Verb(_)) || ["the", "my", "a", "this", "and"].contains(&before))
        };
        let Some(i) = (1..t.len()).find(|&i| why(&t[i..]) && !part_of_it(i) && (own(&t[i]) || self.whole(&t[..i]))) else {
            return;
        };
        t.truncate(i);
        while t.last().is_some_and(|x| x.is(",") || x.is("and")) {
            t.pop();
        }
    }

    /// Times as one word each: "in 20 minutes", "for 10 minutes", "until 9 pm", "20 minutes from now", "raat 11 baje".
    fn times(&self, mut t: Vec<Tok>) -> Vec<Tok> {
        let time = |lead: &str, x: &[Tok]| {
            let whole = !x.is_empty() && x.iter().all(|x| matches!(x, Word(w) if w != "," && !w.starts_with('@')));
            // A time never ends in these: "in 5 minutes next song".
            let end = x.last().is_some_and(|x| ["at", "on", "next", "this", "in"].contains(&x.words()));
            let s = format!("{lead} {}", join(x));
            (whole && !end && (self.is_time)(s.trim())).then(|| s.trim().to_string())
        };
        let digit = |x: Option<&Tok>| x.is_some_and(|x| x.words().starts_with(|c: char| c.is_ascii_digit()));
        // "2 hours and 15 minutes" is one length.
        for i in (1..t.len()).rev().filter(|&i| i < t.len()).collect::<Vec<_>>() {
            let and = usize::from(t.get(i + 1).is_some_and(|x| x.is("and")));
            let n = |x: Option<&Tok>| x.and_then(|x| if x.is("an") { Some(1) } else { x.words().parse::<u32>().ok() });
            if ["hour", "hours"].contains(&t[i].words())
                && t.get(i + and + 2).is_some_and(|x| ["minute", "minutes"].contains(&x.words()))
                && let (Some(h @ 1..=24), Some(m @ 1..=59)) = (n(t.get(i - 1)), n(t.get(i + and + 1)))
            {
                t.splice(i - 1..=i + and + 2, [Word((h * 60 + m).to_string()), Word("minutes".into())]);
            }
        }
        let mut i = 0;
        while i < t.len() {
            let w = t[i].words().to_string();
            match w.as_str() {
                "@at" if i > 0 && digit(t.get(i - 1)) => {
                    t.remove(i);
                    t.insert(i - 1, Word("at".into()));
                }
                // "9 y media", "sadhe 9", "halb 10": half past nine.
                "half" if t.get(i + 1).is_some_and(|x| matches!(x.words().parse(), Ok(1..=12u8))) => t[i] = Word("@half".into()),
                "@half" | "@halb" => {
                    let hour = |x: Option<&Tok>| x.and_then(|x| x.words().parse::<u8>().ok()).filter(|h| (1..=24).contains(h));
                    let (before, after) = (i.checked_sub(1).and_then(|j| hour(t.get(j))), hour(t.get(i + 1)));
                    let (at, h) = match (before, after) {
                        (_, Some(h)) if w == "@halb" => (i, if h == 1 { 12 } else { h - 1 }),
                        (_, Some(h)) => (i, h),
                        (Some(h), None) if w == "@half" => (i - 1, h),
                        _ => {
                            i += 1;
                            continue;
                        }
                    };
                    t.splice(at..at + 2, [Word(format!("{h}:30"))]);
                    i = at + 1;
                }
                "@at" => drop(t.remove(i)),
                "@after" | "@for" => {
                    let from = (0..i).find(|&s| time("in", &t[s..i]).is_some());
                    if let Some(s) = from {
                        t.remove(i);
                        let lead = if w == "@for" { "for" } else { "in" };
                        t.insert(s, Word(lead.into()));
                        i = s.saturating_sub(1);
                        // "In 2 hours from now".
                        if t[i].is("in") && s > 0 {
                            t.remove(i);
                        }
                    }
                    i += 1;
                }
                _ => i += 1,
            }
        }
        // "Restart in 5": minutes; "set the brightness in 40" (Spanish) is no time.
        for i in (1..t.len()).rev() {
            let end = t.get(i + 1).is_none_or(|x| [",", "and", "then"].contains(&x.words()));
            let part = t[..i].iter().rposition(|x| [",", "and", "then"].contains(&x.words())).map_or(0, |p| p + 1);
            let level = |x: &Tok| {
                x.words().contains("volume")
                    || x.words().contains("brightness")
                    || matches!(x, Verb(v) if v == "set" || v.ends_with(" up") || v.ends_with("turn down"))
            };
            if end && t[i - 1].is("in") && matches!(t[i].words().parse(), Ok(1..=120u32)) && !t[part..i].iter().any(level) {
                t.insert(i + 1, Word("minutes".into()));
            }
        }
        const STARTS: &[&str] =
            &["in", "after", "at", "on", "every", "each", "today", "tomorrow", "tonight", "daily", "night", "morning", "evening"];
        let mut out = vec![];
        let mut i = 0;
        let digit = |x: Option<&Tok>| x.is_some_and(|x| x.words().starts_with(|c: char| c.is_ascii_digit()));
        while i < t.len() {
            let w = t[i].words().to_string();
            let longest = |from: usize, leads: &[&str]| {
                // "At 10 night light on".
                let light = |j: usize| t[j - 1].is("night") && t.get(j).is_some_and(|x| x.is("light"));
                (from + 1..=t.len())
                    .rev()
                    .filter(|&j| !light(j))
                    .find_map(|j| leads.iter().find_map(|l| time(l, &t[from..j])).map(|s| (j, s)))
            };
            let found = match w.as_str() {
                "for" => longest(i + 1, &["in"]).map(|(j, s)| (j, For(s))),
                "until" => longest(i + 1, &["at", ""]).map(|(j, s)| (j, Until(s))),
                "wait" => longest(i + 1, &["in"]).map(|(j, s)| {
                    let joined = t[j..].iter().take_while(|x| x.is(",") || x.is("and") || x.is("then")).count();
                    (j + joined, At(s))
                }),
                "now" => Some((i + 1, Now)),
                // "Night light on at 9": that "on" is no start of a time.
                "on" if t.get(i + 1).is_some_and(|x| x.is("at") || x.is("in")) => None,
                w if STARTS.contains(&w) || w.ends_with("am") || w.ends_with("pm") => longest(i, &[""]).map(|(j, s)| (j, At(s))),
                // "10 pm shut down", "22:30 lock the pc".
                w if w.contains(':')
                    || digit(t.get(i)) && t.get(i + 1).is_some_and(|x| ["am", "pm", "o'clock"].contains(&x.words())) =>
                {
                    longest(i, &["at"]).map(|(j, s)| (j, At(s)))
                }
                _ => None,
            };
            match found {
                Some((j, x)) => {
                    out.push(x);
                    i = j;
                }
                None => {
                    out.push(t[i].clone());
                    i += 1;
                }
            }
        }
        out
    }

    /// What was said and taken back is put right first: "volume 30, no, 40", "close chrome, no, edge", "shut down in 20
    /// minutes, no, 30". Then the orders.
    fn corrected(&self, mut t: Vec<Tok>) -> Option<Plain> {
        // "Volume 30 wait 40"; "wait 10 minutes" is a time.
        for i in 1..t.len().saturating_sub(1) {
            if t[i].is("wait") && !matches!(self.times(t[i..].to_vec()).first(), Some(At(_))) {
                t[i] = Word("@no".into());
            }
        }
        // "Mute for 5 minutes, make that 15".
        let number = |x: Option<&Tok>| x.is_some_and(|x| x.words().starts_with(|c: char| c.is_ascii_digit()));
        for i in 1..t.len().saturating_sub(2) {
            let lead = usize::from(["in", "for", "at"].contains(&t[i + 2].words()));
            if t[i].is("make") && (t[i + 1].is("that") || t[i + 1].is("it")) && number(t.get(i + 2 + lead)) {
                t.splice(i..i + 2, [Word("@no".into())]);
                break;
            }
        }
        // "Turn off the wifi, not the wifi, the bluetooth".
        if !t.iter().any(|x| x.is("@no") || x.is("no"))
            && let Some(i) = t.iter().skip(1).position(|x| x.is("not")).map(|i| i + 1)
            && t[i + 1..].iter().find(|x| !x.is("the")).is_some_and(|x| t[..i].contains(x))
        {
            t.insert(i, Word("@no".into()));
        }
        let back = |x: &Tok| x.is("@no") || x.is("no");
        for _ in 0..3 {
            let Some(i) = t.iter().position(back) else { break };
            let end = t[..i].iter().rposition(|x| !x.is(",")).map_or(0, |e| e + 1);
            let next = i + t[i..].iter().take_while(|x| back(x) || x.is(",")).count();
            // A "no" at the start or the end takes nothing back: it says no.
            if end == 0 || next == t.len() {
                return None;
            }
            // "close chrome no edge": without a comma or another word only between two whole things.
            let sure = end < i || t[i..next].iter().any(|x| !x.is("no"));
            let more = t[next..].iter().position(back).map_or(t.len(), |k| next + k);
            let (before, mut after) = (&t[..end], &t[next..more]);
            // "No don't restart, just lock it": what is taken back is said once more.
            if ["don't", "dont", "not"].contains(&after[0].words())
                && let Some(k) = after
                    .iter()
                    .skip(1)
                    .filter(|x| matches!(x, Verb(_)))
                    .nth(1)
                    .and(after.iter().rposition(|x| matches!(x, Verb(_))))
            {
                after = &after[k..];
            }
            // "Turn off bluetooth, no, not bluetooth, the wifi".
            if after[0].is("not") {
                let again = after[1..].iter().take_while(|x| x.is(",") || before.contains(x)).count();
                if again > 0 && again + 1 < after.len() {
                    after = &after[again + 1..];
                }
            }
            let time_only = matches!(&self.times(before.to_vec())[..], [At(_)]);
            if !sure && !time_only && self.orders(before).is_none() {
                return None;
            }
            let mut new = self.put_right(before, after)?;
            new.extend_from_slice(&t[more..]);
            t = new;
        }
        self.orders(&t)
    }

    fn put_right(&self, before: &[Tok], after: &[Tok]) -> Option<Vec<Tok>> {
        // "Close spotify, no, discord, close discord": the whole order at the end counts, a time before it is not lost.
        let number = |x: &Tok| x.words().starts_with(|c: char| c.is_ascii_digit());
        let whole = after.iter().rposition(|x| matches!(x, Verb(_))).filter(|&k| (1..=3).contains(&k));
        let after = match whole {
            Some(k) if !after[..k].iter().any(number) && self.orders(after).is_none() && self.orders(&after[k..]).is_some() => {
                &after[k..]
            }
            _ => after,
        };
        // "Shut down the pc, no, restart it".
        let named: Vec<Tok>;
        let pc = Word("pc".into());
        let after = match after {
            [Verb(v)] | [Verb(v), Word(_)]
                if ["shut down", "restart", "sleep"].contains(&v.as_str())
                    && before.contains(&pc)
                    && after.get(1).is_none_or(|x| x.is("it")) =>
            {
                named = vec![after[0].clone(), pc];
                &named[..]
            }
            _ => after,
        };
        let fits = |t: Vec<Tok>| self.orders(&t).is_some().then_some(t);
        let is_when = |x: &Tok| matches!(x, At(_) | For(_) | Until(_));
        let (b, a) = (self.times(before.to_vec()), self.times(after.to_vec()));
        // A whole order: it goes in the place of the one before, at the time said before when it has none.
        if self.orders(after).is_some() {
            let single = !before.iter().any(|x| x.is("and") || x.is("then") || x.is(","));
            let mut new = a.clone();
            if !a.iter().any(is_when) {
                new.extend(b.iter().filter(|x| is_when(x)).cloned());
            }
            return if single { fits(new) } else { None };
        }
        // Another time: "at 12", "do it now".
        let a = if a.len() > 2 && matches!(a[0].words(), "do" | "make") && a[1].is("it") { &a[2..] } else { &a[..] };
        if let [x] = a
            && (is_when(x) || *x == Now)
            && b.iter().filter(|x| is_when(x)).count() == 1
        {
            return fits(b.iter().map(|y| if is_when(y) { x.clone() } else { y.clone() }).collect());
        }
        // "Turn it up, no, down".
        if let [Word(w)] = after
            && ["up", "down", "on", "off"].contains(&w.as_str())
            && before.iter().any(|x| matches!(x, Verb(v) if v.starts_with("turn ")))
        {
            let turned = |x: &Tok| if matches!(x, Verb(_)) { Verb(format!("turn {w}")) } else { x.clone() };
            return fits(before.iter().map(turned).collect());
        }
        // Another number: "make it 40", "15 minutes lock the pc". The words said again are dropped once.
        let skip = after.iter().take_while(|x| ["make", "it", "that", "to", "at", "in"].contains(&x.words())).count();
        if let (Some(n), Some(at)) = (after.get(skip).filter(|x| number(x)), before.iter().rposition(number)) {
            let mut new = before[..at].to_vec();
            new.push(n.clone());
            let more = &after[skip + 1..];
            let said = &before[at + 1..];
            if more.first() != said.first() {
                new.extend_from_slice(said);
            }
            new.extend_from_slice(more);
            if let Some(t) = fits(new) {
                return Some(t);
            }
        }
        // Another thing: "close chrome, no, edge", "turn it up, no, down". The time stays.
        let (plain, whens): (Vec<Tok>, Vec<Tok>) = b.into_iter().partition(|x| !is_when(x));
        // Of several orders only the last is taken back: "close telegram and open steam, no, discord" closes no Discord.
        let part = plain.iter().rposition(|x| x.is("and") || x.is("then") || x.is(",")).map_or(0, |p| p + 1);
        if part > 0 && !whens.is_empty() {
            return None;
        }
        (part + 1..plain.len()).find_map(|k| fits([&plain[..k], after, &whens[..]].concat()))
    }

    fn orders(&self, t: &[Tok]) -> Option<Plain> {
        const HELD: &[&str] = &[
            "if", "unless", "or", "not", "don't", "dont", "never", "no", "@no", "how", "what", "why", "who", "should", "when",
            "whether", "is", "are", "was", "did", "does", "do", "i", "he", "she", "they", "we", "you", "every", "tell", "ask",
            "without",
        ];
        if t.iter().any(|x| matches!(x, Word(w) if HELD.contains(&w.as_str()) && w != "every")) {
            return None;
        }
        let mut t = self.times(t.to_vec());
        // "Shut down later".
        let later = t.last().is_some_and(|x| x.is("@after"));
        if later {
            t.pop();
        }
        if t.iter().any(|x| matches!(x, Word(w) if HELD.contains(&w.as_str()) || w.starts_with('@'))) {
            return None;
        }
        // The parts, and whether "then" stands before each.
        let mut parts: Vec<(Vec<Tok>, bool)> = vec![(vec![], false)];
        for x in t {
            let then = x.is("then");
            if then || x.is("and") || x.is(",") {
                match parts.last_mut() {
                    Some(p) if p.0.is_empty() => p.1 |= then,
                    _ => parts.push((vec![], then)),
                }
            } else if let Some(p) = parts.last_mut() {
                p.0.push(x);
            }
        }
        parts.retain(|p| !p.0.is_empty());
        let when = |x: &Tok| !matches!(x, Word(_) | Verb(_));
        // A time on its own, before a comma or after it, belongs to its neighbour.
        if parts.len() > 1 && parts[0].0.iter().all(when) {
            let first = parts.remove(0).0;
            parts[0].0.splice(0..0, first);
        }
        if parts.len() > 1 && parts.last().is_some_and(|p| p.0.iter().all(when)) {
            let last = parts.pop().map(|p| p.0).unwrap_or_default();
            parts.last_mut()?.0.extend(last);
        }
        let several = parts.len() > 1;
        let timed = later || parts.iter().any(|p| p.0.iter().any(when));
        let said: Vec<Vec<Tok>> = parts.iter().map(|p| p.0.iter().filter(|x| !when(x)).cloned().collect()).collect();
        if said.is_empty() || said.len() > 6 {
            return None;
        }
        let mut orders: Vec<String> = vec![];
        let mut owner: Vec<usize> = vec![];
        for i in 0..said.len() {
            let these = match self.order(&said[i], several, timed).or_else(|| self.shared(&said, i, timed)) {
                Some(o) => vec![o],
                // "Open steam now and close it in two hours".
                None => match (orders.last().and_then(|o| o.strip_prefix("open ")), &said[i][..]) {
                    (Some(name), [Verb(v), Word(it)]) if it == "it" => {
                        vec![Some(format!("{v} {name}")).filter(|o| one(o, self.known, true))?]
                    }
                    _ => self.unjoined(&said[i])?,
                },
            };
            owner.extend(these.iter().map(|_| i));
            orders.extend(these);
        }
        if later {
            return Some(Plain::When);
        }
        // Whose time it is: one at the start goes on to the parts after it, one at the end is for all of "mute and lock".
        let times: Vec<Vec<&Tok>> = parts.iter().map(|p| p.0.iter().filter(|x| when(x)).collect()).collect();
        if times.iter().any(|t| t.len() > 1) {
            return None;
        }
        let mut at: Vec<Option<&Tok>> = times.iter().map(|t| t.first().copied()).collect();
        let last = at.len() - 1;
        // Not when it stands before the last order ("mute and at 10 lock"). "Close spotify and shut down at 11" can be meant
        // both ways: what waits is said and can be stopped, what is done early cannot. Three of several kinds are a list.
        let verbs = said.iter().flatten().filter(|x| matches!(x, Verb(_))).count();
        let to_all = at[..last].iter().all(Option::is_none)
            && !parts.iter().any(|p| p.1)
            && !(last > 0 && parts[last].0.first().is_some_and(when))
            && (self.all || orders.len() < 3 || verbs < 2);
        match at[last] {
            Some(At(_)) if to_all => at = vec![at[last]; last + 1],
            Some(For(_) | Until(_)) if to_all && orders.iter().all(|o| back(o).is_some()) => at = vec![at[last]; last + 1],
            _ => {
                let mut lead: Option<&Tok> = None;
                for (p, a) in parts.iter().zip(at.iter_mut()) {
                    match a {
                        Some(x @ At(_)) if p.0.first() == Some(*x) => lead = *a,
                        None => *a = lead,
                        _ => {}
                    }
                }
            }
        }
        let (mut out, mut after) = (vec![], vec![]);
        for (order, at) in orders.into_iter().zip(owner.into_iter().map(|i| at[i])) {
            match at {
                None | Some(Now | Word(_) | Verb(_)) => out.push(Part { at: None, order }),
                Some(At(s)) => out.push(Part { at: Some(s.clone()), order }),
                Some(For(s) | Until(s)) => {
                    after.push(Part { at: Some(s.clone()), order: back(&order)? });
                    out.push(Part { at: None, order });
                }
            }
        }
        out.extend(after);
        Some(Plain::Do(out))
    }

    /// One part as an order the parsers know.
    fn order(&self, t: &[Tok], several: bool, timed: bool) -> Option<String> {
        let verbs: Vec<&str> = t.iter().filter_map(|x| if let Verb(v) = x { Some(v.as_str()) } else { None }).collect();
        let raw = join(t);
        // "The lock screen" is a thing.
        if let [Word(w), Verb(_), ..] = t
            && ["the", "my", "a", "this"].contains(&w.as_str())
        {
            return None;
        }
        let Some(verb) = verbs.first() else {
            // "Mach den bildschirm heller": the screen's brightness is the one there is.
            let raw = if raw.contains("brightness") {
                raw.split(' ').filter(|w| !["the", "my", "screen"].contains(w)).collect::<Vec<_>>().join(" ")
            } else {
                raw
            };
            // Programs are named with a verb of the same language: "a" in "open the link in a new tab" is no Spanish.
            let mine = self.english || heard(&raw, self.known, None).is_none();
            let plain = raw.split(' ').filter(|w| *w != "it").collect::<Vec<_>>().join(" ");
            return [raw, plain].into_iter().find(|o| mine && one(o, self.known, true));
        };
        if verbs.len() > 1 {
            return None;
        }
        const SMALL: &[&str] = &["the", "my", "this", "a", "an", "to", "percent", "it", "that", "of", "some", "me"];
        let words: Vec<&str> = t.iter().filter(|x| matches!(x, Word(_))).map(Tok::words).collect();
        let it = words == ["it"];
        let small: Vec<&str> = words.iter().copied().filter(|w| !SMALL.contains(w)).collect();
        let mut thing = small.join(" ");
        // "Pon el brillo en 40": no time, or it was taken as one before.
        if *verb == "set" {
            thing = thing.replace(" in ", " ").replace(" at ", " ");
        }
        // "Turn this thing off in an hour" is the PC; without a time it may be a window.
        let pc = thing == "pc" || thing == "thing" && timed && !several;
        // "Shut down" alone may mean Space Command; with a time or among other orders it is the PC. "It" may be a program,
        // so only "shut it down in 20 minutes" is the PC.
        let bare = thing.is_empty() && (words.is_empty() && (several || timed) || it && timed && !several);
        // "Turn everything off" is the lights as much as the programs.
        // With a time "shut everything down" is the PC.
        let everything = ["everything", "all"].contains(&thing.as_str());
        let pc = pc || everything && timed && !several && *verb == "shut down";
        if everything && !pc && ["turn off", "shut down"].contains(verb) {
            return None;
        }
        let music = ["music", "song", "video"].contains(&thing.as_str());
        let sound = ["sound", "volume", "pc sound", "pc volume"].contains(&thing.as_str());
        let made: Vec<String> = match *verb {
            "shut down" if pc || bare => vec!["shut down the pc".into()],
            "turn off" | "close" | "kill" if pc || *verb == "turn off" && words.is_empty() && timed => {
                vec!["shut down the pc".into()]
            }
            "restart" if pc || bare => vec!["restart the pc".into()],
            "sleep" if pc || bare || it => vec!["sleep the pc".into()],
            "lock" if pc || thing.is_empty() || thing == "screen" => vec!["lock the pc".into()],
            "mute" | "unmute" if pc || sound || thing.is_empty() || thing == "everything" => vec![verb.to_string()],
            "turn off" | "close" | "kill" if sound => vec!["mute".into()],
            "pause" | "close" | "turn off" | "kill" if music || *verb == "pause" && thing.is_empty() => {
                vec!["pause the music".into()]
            }
            "play" | "turn on" | "set" | "open" if thing == "next song" => vec!["next song".into()],
            "play" | "turn on" | "open" | "set" if music || *verb == "play" && thing.is_empty() => vec!["play the music".into()],
            // "Mach die helligkeit auf 50".
            "make" if thing.starts_with("brightness ") || thing.starts_with("volume ") => vec![thing.clone()],
            "turn up" | "turn down" | "set" if thing.bytes().all(|b| b.is_ascii_digit()) && !thing.is_empty() => {
                vec![format!("volume {thing}")]
            }
            "turn on" if sound => vec!["unmute".into()],
            "turn up" | "turn down" if sound || music || thing.is_empty() => vec![format!("volume {}", &verb[5..])],
            "turn up" | "turn down" if thing == "brightness" || thing == "screen brightness" => {
                vec![format!("brightness {}", &verb[5..])]
            }
            "turn up" | "turn down" | "set" => vec![thing.clone()],
            _ if pc || thing.is_empty() => vec![],
            "shut down" => vec![format!("close {thing}")],
            "turn off" | "close" => vec![format!("{verb} {thing}"), format!("turn off {thing}"), format!("close {thing}")],
            "kill" => vec![format!("kill {thing}"), format!("turn off {thing}")],
            "turn on" => vec![format!("turn on {thing}"), format!("open {thing}")],
            v => vec![format!("{v} {thing}")],
        };
        // The person's own words when the parsers know them ("close this", "restart discord").
        if !pc && one(&raw, self.known, true) && verb == &t[0].words() {
            return Some(raw);
        }
        // Only a level is a thing that is set: "set the alarm" is not.
        let level = |s: &str| {
            use crate::system_settings::Setting::{Brightness, Volume};
            matches!(parse(s), Some(Instant::System(Volume(_) | Brightness(_))))
        };
        made.into_iter().find(|o| {
            one(o, self.known, true) && (*verb != "set" || level(o) || ["next song", "play the music"].contains(&o.as_str()))
        })
    }

    /// "Open steam turn on bluetooth": orders one after another with nothing between them.
    fn unjoined(&self, t: &[Tok]) -> Option<Vec<String>> {
        // A verb alone is half of an order here, but for those of the PC itself. "Play music on youtube" is no Hindi "on".
        let whole = |t: &[Tok]| match t {
            [Verb(v) | Word(v)] => ["shut down", "restart", "sleep", "lock", "mute", "unmute"].contains(&v.as_str()),
            _ => !self.verb_last || matches!(t.last(), Some(Verb(_))),
        };
        (1..t.len()).find_map(|k| {
            let first = self.order(&t[..k], true, true).filter(|_| whole(&t[..k]))?;
            let mut rest = match self.order(&t[k..], true, true).filter(|_| whole(&t[k..])) {
                Some(o) => vec![o],
                None => self.unjoined(&t[k..])?,
            };
            rest.insert(0, first);
            Some(rest)
        })
    }

    /// "turn off wifi and bluetooth", "chrome ar edge bondho koro": the verb of a neighbour, for a thing without one.
    fn shared(&self, said: &[Vec<Tok>], i: usize, timed: bool) -> Option<String> {
        if said[i].iter().any(|x| matches!(x, Verb(_))) {
            return None;
        }
        let verb = |t: &Vec<Tok>| t.iter().find(|x| matches!(x, Verb(_))).cloned();
        let v = said[..i].iter().rev().find_map(verb).or_else(|| said[i..].iter().find_map(verb))?;
        self.order(&[&[v], &said[i][..]].concat(), true, timed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Words that sound like an order and are none, or are more than one: the AI reads them, nothing is done at once.
    /// 28 Dec, the 10 people: "স্ক্রিনের আলো কমাও" went to the AI, though the sound was turned down at once.
    #[test]
    fn the_screens_light_in_bangla_and_german() {
        let known = Known { programs: vec![], profiles: vec![], windows: vec![] };
        for (down, said) in [
            (true, "স্ক্রিনের আলো কমাও"),
            (false, "স্ক্রিনের আলো বাড়াও"),
            (true, "স্ক্রিনের আলোটা একটু কমাও তো"),
            (true, "আলো কমাও"),
            (false, "ব্রাইটনেস বাড়াও"),
            (true, "alo komao"),
            (false, "alo barao"),
            (true, "screen er alo komao"),
            (true, "screener alo ektu komao to"),
            (false, "screen er alo beshi koro"),
            (true, "alo kom koro"),
            (true, "screen komao"),
            (false, "screen er brightness barao"),
            (false, "brightness ta barao"),
            (true, "Bildschirm dunkler"),
            (false, "Bildschirm heller"),
            (true, "mach den Bildschirm dunkler"),
            (false, "mach den Bildschirm bitte etwas heller"),
        ] {
            let want = if down { "brightness down" } else { "brightness up" };
            assert_eq!(now(said, &known), Some(vec![want.to_string()]), "{said}");
        }
        for ai in [
            "ghorer alo komao",
            "alo jalao",
            "ঘরের আলো কমাও",
            "screen recorder komao",
            "beshi kotha bolo na",
            "beshi",
            "mach das Foto dunkler",
        ] {
            assert_eq!(now(ai, &known), None, "{ai}");
        }
    }

    #[test]
    fn what_is_no_plain_order_stays_with_the_ai() {
        let known = Known {
            programs: ["Google Chrome", "Microsoft Edge", "Discord", "Spotify", "Notepad", "Steam"].map(String::from).into(),
            ..Known::default()
        };
        // As the scheduler reads the commonest times.
        let time = |s: &str| s.starts_with("in ") && s.ends_with("minutes") || s.starts_with("at ") && s.len() < 9;
        for s in [
            "don't shut down in 20 minutes",
            "what happens if I shut down the pc?",
            "what is sleep mode",
            "the lock screen picture is ugly",
            "put that back on the desktop",
            "close the tab that is playing music",
            "play the song I liked yesterday",
            "play music on youtube",
            "open the link in a new tab",
            "shut this thing down",
            "turn everything off",
            "i told him to shut down the pc",
            "i told him, shut down the pc",
            "did you shut down the pc",
            "my brother wants to shut down the pc",
            "the pc is going to sleep",
            "close the document i am writing",
            "if it rains close chrome",
            "close chrome when the download is done",
            "mute the guy who is talking",
            "remind me to shut down the pc in 20 minutes",
            "write shut down in 20 minutes in notepad",
            "send mute and lock to anna",
            "don't let the pc sleep",
            "open steam, no don't",
            "tell dad to turn off the wifi",
            "pause for 5 minutes",
            "no",
            "?",
            "",
        ] {
            assert_eq!(read(s, &known, &time), None, "{s}");
        }
        let part = |order: &str| Part { at: None, order: order.into() };
        // A correction reaches the last order only: Discord is not closed.
        let both = Plain::Do(vec![part("close telegram"), part("open discord")]);
        let known = Known { programs: ["Telegram", "Steam", "Discord"].map(String::from).into(), ..Known::default() };
        assert_eq!(read("close telegram and open steam no not steam discord", &known, &time), Some(both));
    }
}
