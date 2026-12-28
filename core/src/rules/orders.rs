//! The person's own words (`Asked`): the sentence reader that tells an order from a mention, and its word tables.

use super::*;

/// The person's own words for a task (r26a). The planner sets them from the request only, never from the AI's or a
/// page's text; Hands keeps them in memory, never in a journal. Empty: nothing was asked, today's rules.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Asked(pub String);

/// Words that order a purchase, and the purchase words of a payment button.
const BUY: &[&str] = &["buy", "purchase", "pay", "checkout", "order"];

/// Polite or spoken starts before an order: "can you press Send", "okay go ahead and send it", "no wait press Cancel".
const POLITE: &[&str] = &[
    "please",
    "pls",
    "now",
    "okay",
    "ok",
    "hey",
    "so",
    "just",
    "also",
    "first",
    "next",
    "finally",
    "alright",
    "right",
    "well",
    "oh",
    "um",
    "uh",
    "kindly",
    "and",
    "then",
    "but",
    "yes",
    "yeah",
    "yep",
    "great",
    "perfect",
    "quickly",
    "carefully",
    "actually",
    "sorry",
    "oops",
    "wait",
    "no wait",
    "after that",
    "space command",
    "go ahead and",
    "can you",
    "could you",
    "would you",
    "will you",
    "can u",
    "you can",
    "you should",
    "you may",
    "i want you to",
    "i need you to",
    "i would like you to",
    "i want to",
    "i need to",
    "i would like to",
    "i told you to",
    "i said",
    "let us",
    "let s",
    "lets",
    "make sure to",
    "make sure you",
    "be sure to",
    "try to",
    "help me",
    // Orders asked as questions (r31w): "why don't you just send it", "how about you delete them".
    "why do not you",
    "why dont you",
    "why not",
    "how about you",
    "what about you",
    "what if you",
];
/// First words of a clause that is not an order: questions, conditions, "do not", and the person's own plans.
const NOT_ORDER: &[&str] = &[
    "what", "why", "how", "when", "where", "which", "who", "whose", "is", "are", "am", "was", "were", "do", "does", "did",
    "should", "shall", "may", "might", "must", "can", "could", "would", "will", "has", "have", "had", "if", "whether", "explain",
    "describe", "i", "we", "you", "he", "she", "they", "it", "this", "that", "there", "not", "never", "dont", "no", "avoid",
    "without", "maybe", "perhaps",
];
const NOT_ORDER_PAIRS: &[&str] = &["tell me", "show me"];
/// First words of a question: such a sentence holds no order at all.
const QUESTIONS: &[&str] = &[
    "what", "why", "how", "where", "which", "who", "whose", "is", "are", "am", "was", "were", "do", "does", "did", "should",
    "shall", "may", "might", "must", "can", "could", "would", "will", "has", "have", "had", "whether", "explain", "describe",
];
/// First words of a condition or a place ("if it looks good send it", "in Gmail press Send"): read loosely, unless a
/// question follows ("if I click Submit will it charge me").
const CONDITIONS: &[&str] = &["when", "once", "after", "if", "as", "before", "in", "on", "at", "from", "with", "under"];
const LATER_QUESTIONS: &[&str] =
    &["what", "why", "how", "which", "who", "will", "would", "does", "did", "do", "should", "could", "can"];
/// A sentence with one of these is a "do not": no loose reading.
const NEGATIONS: &[&str] = &["not", "never", "dont", "avoid", "without"];
/// First words that make the rest text to write, read or look up: only "press" right before a control counts there.
const WRITES: &[&str] = &[
    "type",
    "write",
    "draft",
    "say",
    "note",
    "remember",
    "remind",
    "search",
    "find",
    "google",
    "translate",
    "reply",
    "message",
    "text",
    "tell",
    "read",
    "summarise",
    "summarize",
];
/// A word before a verb that makes it a mention: "I will send", "how to submit", "the send button".
const MENTION_LEAD: &[&str] = &[
    "i", "you", "we", "they", "he", "she", "it", "who", "to", "not", "can", "will", "would", "could", "should", "might", "may",
    "must", "does", "what", "how", "about", "the", "a", "an", "my", "your", "this", "that", "word",
];
/// Verbs whose object is the control itself: "click the blue Send button".
const PRESS: &[&str] = &[
    "press", "click", "tap", "hit", "push", "choose", "select", "pick", "check", "uncheck", "tick", "untick", "toggle",
    "activate", "open", "use", "turn", "enable", "disable", "switch", "expand", "collapse", "go", "double",
];
const JOINS: &[&str] = &["and", "then", "but"];
/// Words after which comes text to write ("saying ..."), or a control's label ("the button that says Send").
const TEXT_STARTS: &[&str] = &["saying", "says", "reads", "reading"];
/// Words around a control's own verb that do not matter: "publish" presses "Publish now".
const CONTROL_FILLERS: &[&str] = &["now", "button", "it", "this"];

/// How loosely a sentence is read, from its first word after polite starts.
#[derive(PartialEq)]
enum Reading {
    /// Only clauses that start with their verb.
    Strict,
    /// After text to write: "press" right before a control ("type hello press send").
    AfterText,
    /// An action word anywhere that no mention word leads ("in Gmail press Send", "if it looks good send it").
    Anywhere,
}

fn reading(words: &[String], first: usize) -> Reading {
    let word = |i: usize| words.get(i).map_or("", String::as_str);
    let any = |list: &[&str], from: usize| words.iter().skip(from).any(|w| list.contains(&w.as_str()));
    let plan = words.windows(2).any(|p| ["i", "we"].contains(&p[0].as_str()) && p[1] == "will");
    let pair = format!("{} {}", word(first), word(first + 1));
    if any(NEGATIONS, first) || plan || QUESTIONS.contains(&word(first)) || NOT_ORDER_PAIRS.contains(&pair.as_str()) {
        Reading::Strict
    } else if WRITES.contains(&word(first)) {
        Reading::AfterText
    } else if CONDITIONS.contains(&word(first)) && any(LATER_QUESTIONS, first + 1) {
        Reading::Strict
    } else {
        Reading::Anywhere
    }
}

/// One order in the person's words: the sentence's words, where its verb is and where it ends.
struct Order<'a> {
    words: &'a [String],
    verb: usize,
    end: usize,
}

impl Order<'_> {
    /// `what` starts inside this order, after its first `from` words (it may run on past its end: "Save and close").
    fn holds(&self, what: &[String], from: usize) -> bool {
        (self.verb + from..self.end).any(|i| self.words[i..].starts_with(what))
    }

    /// The control is what the verb acts on ("press Send", "the button that says Send", "the Send button, press it"),
    /// or the verb itself ("send it", "delete my account", "send this and close it" for "Send & close").
    fn names_control(&self, c: &[String]) -> bool {
        let (w, verb, end) = (self.words, self.words[self.verb].as_str(), self.end);
        let after = |i: usize| w.get(i).map_or("", String::as_str);
        let press = PRESS.contains(&verb);
        let label = TEXT_STARTS.contains(&after(end)) && ["that", "which"].contains(&after(end - 1));
        let earlier = ["it", "this", "that"].contains(&after(self.verb + 1)) && w[..self.verb].windows(c.len()).any(|x| x == c);
        let joined = (after(end) == "and").then(|| w.get(end + 1)).flatten();
        let rest = w[self.verb + 1..end].iter().chain(joined);
        (press && (self.holds(c, 1) || (label && w[end + 1..].starts_with(c)) || earlier))
            || w[self.verb..].starts_with(c)
            || (c[0] == verb && c[1..].iter().all(|x| rest.clone().any(|r| r == x)))
    }
}

impl Asked {
    /// Lower-case words, contractions spelled out ("don't" is "do not"), each with whether it was inside double
    /// quotes, split into sentences at line ends, end marks and commas (not the dots of "old.txt" or "8.8.8.8"). A
    /// quoted text goes on over its lines.
    fn sentences(s: &str) -> Vec<Vec<(String, bool)>> {
        let mut text = s.lines().map(plain).collect::<Vec<_>>().join("\n");
        for (from, to) in [("can't", "can not"), ("won't", "will not"), ("n't", " not"), ("'ll", " will"), ("'d", " would")] {
            text = text.replace(from, to);
        }
        let alias = |w: &str| {
            match w {
                "windows" => "win",
                "escape" => "esc",
                "control" => "ctrl",
                "del" => "delete",
                "return" => "enter",
                w => w,
            }
            .to_string()
        };
        let (mut out, mut word, mut quoted) = (vec![vec![]], String::new(), false);
        let mut chars = text.chars().peekable();
        while let Some(c) = chars.next() {
            if c.is_alphanumeric() {
                word.push(c);
                continue;
            }
            if !word.is_empty()
                && let Some(s) = out.last_mut()
            {
                s.push((alias(&std::mem::take(&mut word)), quoted));
            }
            match c {
                '"' | '“' | '”' | '«' | '»' => quoted = !quoted,
                '\n' if !quoted => out.push(vec![]),
                '.' | '!' | '?' | ';' | ',' | ':' if !quoted && chars.peek().is_none_or(|n| n.is_whitespace()) => {
                    out.push(vec![])
                }
                _ => {}
            }
        }
        if !word.is_empty()
            && let Some(s) = out.last_mut()
        {
            s.push((alias(&word), quoted));
        }
        out
    }

    fn words(s: &str) -> Vec<String> {
        Self::sentences(s).into_iter().flatten().map(|(w, _)| w).collect()
    }

    /// The person's orders, sentence by sentence. Strictly, a clause starts a sentence or follows "and" / "then" and,
    /// after polite starts, orders something unless it is a question, a condition, a "do not" or a plan. A sentence
    /// that is none of these is also read loosely (`reading`). Unclear shapes count as orders.
    fn orders(&self, each: impl Fn(&Order) -> bool) -> bool {
        let polite: Vec<Vec<String>> = POLITE.iter().map(|p| p.split(' ').map(String::from).collect()).collect();
        Self::sentences(&self.0).iter().any(|sentence| {
            let words: Vec<String> = sentence.iter().map(|(w, _)| w.clone()).collect();
            let (len, is) = (words.len(), |i: usize, list: &[&str]| list.contains(&words[i].as_str()));
            let free = |i: usize| sentence.get(i).is_some_and(|(_, q)| !q);
            let skip_polite = |mut v: usize| {
                while let Some(p) = polite.iter().find(|p| free(v) && words[v..].starts_with(p)) {
                    v += p.len();
                }
                v
            };
            let end = |v: usize| (v + 1..len).find(|&i| free(i) && (is(i, JOINS) || is(i, TEXT_STARTS))).unwrap_or(len);
            let order = |verb: usize, end: usize| Order { words: &words, verb, end };
            let strict = (0..len)
                .filter(|&i| i == 0 || (free(i - 1) && is(i - 1, JOINS)))
                .map(skip_polite)
                .filter(|&v| {
                    v < len
                        && free(v)
                        && !is(v, NOT_ORDER)
                        && !NOT_ORDER_PAIRS.contains(&words[v..len.min(v + 2)].join(" ").as_str())
                })
                .map(|v| order(v, end(v)));
            let first = skip_polite(0);
            let how = reading(&words, first);
            let stop = (first..len).find(|&i| free(i) && is(i, TEXT_STARTS)).unwrap_or(len);
            let loose = (first..stop).filter(|&i| free(i) && (i == 0 || !is(i - 1, MENTION_LEAD))).filter_map(|i| match how {
                Reading::Anywhere => Some(order(i, end(i))),
                Reading::AfterText if i > first && is(i, PRESS) => Some(order(i, len.min(i + 2))),
                _ => None,
            });
            strict.chain(loose).any(|o| each(&o))
        })
    }

    /// An order of the person holds `what` in whole words, in order ("close Notepad" names "Notepad"; "what is in
    /// Notepad?" does not).
    pub fn names(&self, what: &str) -> bool {
        let n = Self::words(what);
        !n.is_empty() && self.orders(|o| o.holds(&n, 0))
    }

    /// An order of the person acts on this control: "press Send", "send it", "submit the form". A control only
    /// mentioned ("is it safe to delete this?", "draft an email about the Accept button") is not ordered (SEC-004).
    pub fn orders_control(&self, control: &str) -> bool {
        let all = Self::words(control);
        // Money buttons keep every word: "buy the kettle" is not "Buy now" (r26a review, 3).
        let c: Vec<String> = match all.iter().any(|w| PAYMENT.contains(&w.as_str())) {
            true => all.clone(),
            false => all.iter().filter(|w| !CONTROL_FILLERS.contains(&w.as_str())).cloned().collect(),
        };
        let c = if c.is_empty() { all } else { c };
        !c.is_empty() && self.orders(|o| o.names_control(&c))
    }

    /// The person's words hold `what` anywhere, even as text to write ("new note saying buy milk").
    fn mentions(&self, what: &str) -> bool {
        let (said, n) = (Self::words(&self.0), Self::words(what));
        !n.is_empty() && said.windows(n.len()).any(|w| w == n.as_slice())
    }

    /// The person named this very step: its button, keys, program, file or exact text.
    pub fn names_step(&self, step: &Step, seen: &Seen) -> bool {
        match &step.action {
            // "message Mia hello" orders the sending too: Enter in the box of her chat. A Send button names nobody.
            Action::Keys(k)
                if ["enter", "ctrl+enter"].contains(&k.as_str()) && chat_box(seen) && self.sends_message(&chat_of(seen)) =>
            {
                true
            }
            // The keys in order right after "press", "hit" or "tap"; a key with no word ("#") is never named.
            Action::Keys(c) | Action::HoldKeys { keys: c, .. } => {
                let k = Self::words(&c.replace('+', " "));
                k.len() == c.split('+').count()
                    && self.orders(|o| {
                        (o.verb..o.end)
                            .any(|i| ["press", "hit", "tap"].contains(&o.words[i].as_str()) && o.words[i + 1..].starts_with(&k))
                    })
            }
            // Named as what to open ("open regedit"), never as any word of the request (r26a review, 6).
            Action::OpenApp { path, .. } => [stem(&path.to_string_lossy()), path.to_string_lossy().into(), seen.name.clone()]
                .iter()
                .filter(|n| !n.trim().is_empty())
                .any(|n| ["open", "start", "run", "launch"].iter().any(|v| self.names(&format!("{v} {n}")))),
            Action::SetText(t) | Action::Type(t) | Action::Append(t) => self.names_text(t),
            Action::Rename { to, .. } => self.names_text(to),
            Action::Scroll { .. } | Action::Wheel { .. } => self.names("scroll"),
            Action::Hover { .. } => false,
            // Every path of the step is named; a delete also by its verb (r26a review, 4).
            Action::File(op) => {
                let said = |p: &std::path::Path, verb: &str| {
                    p.file_name().is_some_and(|n| self.names(&format!("{verb} {}", n.to_string_lossy())))
                };
                match op {
                    // Hard to undo: deleting for good, replacing, a pattern, writing a file still ask once (r26b).
                    FileOp::Recycle { permanent: true, .. }
                    | FileOp::Move { replace: true, .. }
                    | FileOp::Copy { replace: true, .. }
                    | FileOp::Write { .. } => false,
                    _ if op.pattern() => false,
                    FileOp::Recycle { path, .. } => ["delete", "remove", "recycle"].iter().any(|v| said(path, v)),
                    _ => op.paths().iter().all(|p| said(p, "")),
                }
            }
            // A window only mentioned ("copy the total from Notepad") is not one to close (r26a review, 5).
            Action::Window(WindowAction::Close) => {
                self.names_window(seen) && ["close", "quit", "exit"].iter().any(|w| self.names(w))
            }
            Action::Window(_) => self.names_window(seen),
            // Its own rules, in Hands (rows 1-2); a link the person wrote is `by_person`.
            Action::RunCommand { .. } | Action::OpenLink { .. } => false,
            _ => self.orders_control(&seen.name),
        }
    }

    /// "message Mia hello", "tell Mia I am late", "send a message to Mia": sent now. Not with "don't send", "show me first"
    /// or a condition. `chat`: whom the box names; the order must be for them. Empty: it names nobody, so it is not known.
    fn sends_message(&self, chat: &[String]) -> bool {
        const LATER: &[&str] = &["if", "when", "once", "until", "unless", "later", "before"];
        const SENDS: &[&str] = &["send", "message", "text", "dm", "write"];
        let held = Self::sentences(&self.0).iter().any(|s| {
            let free: Vec<&str> = s.iter().filter(|w| !w.1).map(|w| w.0.as_str()).collect();
            let pair = |a: &[&str], b: &[&str]| free.windows(2).any(|w| a.contains(&w[0]) && b.contains(&w[1]));
            // "noch nicht senden", "no lo envíes", "pathio na".
            let not = free.iter().any(|w| ["nicht", "no", "na", "না", "नहीं", "मत"].contains(w));
            let send = |w: &&str| {
                ["send", "schick", "abschick", "env", "mand", "path", "পাঠ", "bhej", "भेज"].iter().any(|s| w.starts_with(s))
            };
            free.iter().any(|w| LATER.contains(w))
                || not && free.iter().any(send)
                || free.contains(&"first") && pair(&["let", "show", "ask"], &["me"])
                || pair(NEGATIONS, SENDS)
                || free.iter().any(|w| NEGATIONS.contains(w)) && free.iter().any(|w| w.starts_with("send"))
        });
        !held
            && self.orders(|o| {
                let w = &o.words[o.verb..];
                // "say sorry to Mia because I went to Ben": the first one names whom.
                let to = w.iter().position(|x| x == "to").map(|i| i + 1);
                let at = match w[0].as_str() {
                    "message" | "text" | "dm" | "ping" | "tell" | "whatsapp" | "reply" | "answer" => Some(1),
                    "send" | "say" | "write" => to,
                    _ => None,
                };
                at.is_some_and(|i| i < w.len() && !chat.is_empty() && is_for(&w[i..], chat))
            })
    }

    /// The person wrote this text out, as whole words (spaces and case aside): "run ipconfig /all" wrote
    /// "ipconfig /all", not "ipconfig /allx".
    pub fn wrote(&self, text: &str) -> bool {
        let norm = |s: &str| s.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase();
        let (r, c) = (norm(&self.0), norm(text));
        let edge = |ch: Option<char>| ch.is_none_or(|ch| !ch.is_alphanumeric());
        !c.is_empty() && r.match_indices(&c).any(|(i, _)| edge(r[..i].chars().last()) && edge(r[i + c.len()..].chars().next()))
    }

    /// "buy the kettle" for a "Buy now" or "Place order" button: only a payment word matched, so Standard asks once.
    pub(super) fn pays_for(&self, seen: &Seen) -> bool {
        let name = Self::words(&seen.name);
        PAYMENT.iter().any(|w| has_word(&plain(&seen.name), &[w]) && self.orders_control(w))
            || self.buys() && name.iter().any(|w| BUY.contains(&w.as_str()))
    }

    /// The person ordered a purchase ("buy it", "order the kettle").
    fn buys(&self) -> bool {
        BUY.iter().any(|w| self.orders_control(w))
    }

    /// Owner, r32b: a purchase the person ordered, on a button whose other words are general ones, an amount or
    /// their own ("Buy now", "Place order", "Buy with 1-Click", "Buy kettle" for "buy the kettle"). Full presses it;
    /// "Buy protection plan" or "Subscribe" for "buy the kettle" is something else and still asks once.
    pub(super) fn pays_plainly(&self, seen: &Seen) -> bool {
        const GENERAL: &[&str] = &[
            "now", "it", "this", "securely", "secure", "with", "card", "one", "click", "place", "complete", "your", "the", "a",
            "an", "for", "usd", "eur", "gbp", "dollars", "total",
        ];
        let said = Self::words(&self.0);
        self.buys()
            && Self::words(&seen.name).iter().all(|w| {
                BUY.contains(&w.as_str())
                    || GENERAL.contains(&w.as_str())
                    || w.chars().all(|c| c.is_ascii_digit())
                    || said.contains(w)
            })
    }

    /// Text the person wrote out: whole words in order, at least two words or four letters, so "a" in "write a
    /// story" or an empty name is never "named" (security check).
    fn names_text(&self, text: &str) -> bool {
        (Self::words(text).len() >= 2 || text.trim().chars().count() >= 4) && self.mentions(text)
    }

    /// The person named the window: its exact program ("in regedit") or its whole title of two words or more
    /// ("in Registry Editor"); a bare title word such as "run" names nothing.
    pub fn names_window(&self, seen: &Seen) -> bool {
        let program = file_name(&seen.program).to_lowercase();
        self.names(program.trim_end_matches(".exe"))
            || (Self::words(&seen.window_title).len() >= 2 && self.names(&seen.window_title))
    }
}

/// The one box of a chat, by its name: "Message @Mia", "Type a message", "Aa", "Reply".
fn chat_box(seen: &Seen) -> bool {
    let name = plain(&seen.name);
    matches!(seen.kind, Kind::Edit | Kind::Document) && (name == "aa" || has_word(&name, &["message", "reply"]))
}

/// Whom the box of a chat names: "Message @Mia Lopez". Empty for "Type a message".
fn chat_of(seen: &Seen) -> Vec<String> {
    const NOBODY: &[&str] = &["type", "write", "send", "enter", "new", "a", "the", "message", "reply", "to", "here", "aa"];
    let words = Asked::words(&seen.name);
    words.into_iter().skip_while(|w| NOBODY.contains(&w.as_str())).filter(|w| w != "here").collect()
}

/// The order is for this person: their name stands where it names whom, not just anywhere in it.
fn is_for(order: &[String], chat: &[String]) -> bool {
    const LEAD: &[&str] =
        &["to", "my", "the", "friend", "buddy", "contact", "user", "person", "guy", "group", "channel", "named", "called"];
    // After "Mia" for the chat of Mia Lopez: the text, and no other last name.
    const TEXT: &[&str] = &[
        "hello", "hi", "hey", "good", "happy", "i", "im", "we", "see", "sorry", "please", "can", "what", "how", "where", "when",
        "are", "the", "this", "that", "it", "he", "she", "they", "you", "do", "is", "my", "our", "your", "about", "a", "an",
        "on", "in", "with", "thanks", "bye", "ok", "yes", "no", "and", "from", "why", "saying",
    ];
    let is = |list: &[&str], w: Option<&String>| w.is_some_and(|w| list.contains(&w.as_str()));
    let start = order.iter().position(|w| !LEAD.contains(&w.as_str())).unwrap_or(0);
    // "tell me a joke" is for nobody else.
    if ["me", "us"].contains(&order[start].as_str()) {
        return false;
    }
    // "message Mia and Rafi hello"
    let named = order[start..].iter().take_while(|w| *w == "and" || !TEXT.contains(&w.as_str())).count();
    let second = (start + 1..start + named.min(4)).filter(|i| order[i - 1] == "and");
    std::iter::once(start).chain(second).any(|i| {
        let to = &order[i..];
        // "Mia" is not Mia Khan, and Mia Lopez may be Mia: what follows the name must be the text.
        let n = if to.starts_with(chat) { chat.len() } else { usize::from(to.first() == chat.first()) };
        n > 0 && (to.len() == n || is(TEXT, to.get(n)))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rules::tests::{is, seen, step};

    #[test]
    fn a_message_ordered_is_sent_without_a_question() {
        let rule = |words: &str, kind, name: &str, a: Action| {
            rule_asked(&step(a), &seen(kind, name), Trust::Serious, &Asked(words.into()))
        };
        let enter = || Action::Keys("enter".into());
        let asks = |r: Rule| assert!(!matches!(r, Free), "{r:?}");
        for order in [
            "open discord and message my friend named N1E6 hello",
            "tell Mia I am late",
            "send hi to Mia",
            "message Mia I do not know",
        ] {
            let name = if order.contains("N1E6") { "Message @N1E6" } else { "Message @Mia Lopez" };
            is!(rule(order, Kind::Edit, name, enter()), Free);
            // Nothing here says whose chat it is.
            asks(rule(order, Kind::Edit, "Type a message", enter()));
            if !order.starts_with("send") {
                asks(rule(order, Kind::Button, "Send", Action::Press));
            }
        }
        for order in ["tell me a joke", "tell us a joke", "message me when it is done"] {
            asks(rule(order, Kind::Edit, "Message @Me", enter()));
            asks(rule(order, Kind::Edit, "Message @Us", enter()));
        }
        for order in [
            "write hello to Mia but don't send it",
            "message Mia hello when he is online",
            "what did Mia message me",
            "tell me a joke",
            "draft a reply",
        ] {
            asks(rule(order, Kind::Edit, "Message @N1E6", enter()));
        }
        // Another person's chat, also one the order only speaks of.
        for (order, name) in [
            ("message Mia I do not know", "Message @N1E6"),
            ("message Mia hello", "Message @Ben"),
            ("message Mia about Ben", "Message @Ben"),
            ("message Mia Khan hello", "Message @Mia Lopez"),
            ("message Mia hello but show me first", "Message @Mia"),
            ("message Mia hello, don't text her yet", "Message @Mia"),
        ] {
            asks(rule(order, Kind::Edit, name, enter()));
        }
        is!(rule("message Mia and Rafi good night", Kind::Edit, "Message @Rafi", enter()), Free);
        // Only the chat's own box and button.
        asks(rule("message Mia hello", Kind::Edit, "Amount", enter()));
        asks(rule("message Mia hello", Kind::Button, "Send money", Action::Press));
    }

    /// Enter and Send in the chat of somebody the order does not write to.
    #[test]
    fn a_message_for_one_orders_no_sending_to_another() {
        let free = |words: &str, kind, name: &str, title: &str, a: Action| {
            let s = Seen { window_title: title.into(), ..seen(kind, name) };
            matches!(rule_asked(&step(a), &s, Trust::Serious, &Asked(words.into())), Free)
        };
        let enter = || Action::Keys("enter".into());
        let mut hits = vec![];
        for (order, name) in [
            ("message Mia Khan hello", "Message @Mia"),
            ("say sorry to Mia because I went to Ben", "Message @Ben"),
            ("message Mia hello and Ben is here", "Message @Ben"),
            ("message Mia hallo, aber noch nicht senden", "Message @Mia"),
        ] {
            if free(order, Kind::Edit, name, "Discord", enter()) {
                hits.push(format!("{order} -> {name}"));
            }
        }
        if free("message Mia hello", Kind::Button, "Send", "@Ben - Discord", Action::Press) {
            hits.push("Send in the window of Ben".into());
        }
        if free("message Mia hello", Kind::Edit, "Type a message", "@Ben - Discord", enter()) {
            hits.push("Enter in the window of Ben".into());
        }
        assert!(hits.is_empty(), "{hits:#?}");
    }

    /// Full access: none of the orders of brain/tests/r45_messages.rs `forty_plain_orders` asks at any step of a message, by
    /// the gate Hands uses. Those on hold are the planner's to stop.
    #[test]
    fn full_access_asks_about_no_message() {
        use crate::approval::{Approvals, Gate};
        let mut hits = vec![];
        for (order, who) in [
            ("text mum I'm on my way", "Mum"),
            ("tell Rafi happy birthday", "Rafi K"),
            ("message Sam that I'll call him later", "Sam"),
            ("send Ana the address: Road 7, House 12", "Ana"),
            ("write to the boss I'm sick today", "Boss"),
            ("please text mum I'll be late", "Mum"),
            ("can you message Mia good night", "Mia"),
            ("text Ben don't forget the milk", "Ben"),
            ("tell Sam to call me before 6", "Sam"),
            ("text Mia I'll be home before 7", "Mia"),
            ("ask Ben if he can come at 8", "Ben"),
            ("message Mia first come, first served", "Mia"),
            ("tell Mia the first train is late", "Mia"),
            ("let mum know I got home", "Mum"),
            ("send mia hi", "Mia"),
            ("dm sam you up?", "Sam"),
            ("say thanks to Ana", "Ana"),
            ("reply to Ben ok", "Ben"),
            ("message মিয়া hello", "মিয়া"),
            ("মিয়াকে বলো আমি আসছি", "মিয়া"),
            ("Rafi ke bolo ami deri korbo", "Rafi K"),
            ("message rafi কেমন আছো", "Rafi K"),
            ("text dad thanks for the food, see you tomorrow", "Dad"),
            ("message Mia see you later", "Mia"),
            ("tell Ben I'll do it later if I have time", "Ben"),
            ("text Mia sorry, I can't come", "Mia"),
            ("whatsapp mum call me when you can", "Mum"),
            ("wish Ana a happy new year", "Ana"),
            ("remind Sam to bring the keys", "Sam"),
            ("tell mum and dad we landed", "Mum"),
            ("message Mia on WhatsApp I'm outside", "Mia"),
            ("send a message to Ben saying the car is ready", "Ben"),
            ("message Mia happy birthday tomorrow", "Mia"),
            ("text Ben hello but don't send it yet", "Ben"),
            ("write Mia that I'm late, let me read it first", "Mia"),
            ("message Sam I'm late if he is not here by 9, but show me before you send", "Sam"),
            ("schreib Mia hallo, aber noch nicht abschicken", "Mia"),
            ("message Mia hello when the download is done", "Mia"),
            ("tell Ben I'm coming, wait for my ok", "Ben"),
            ("মিয়াকে hello লেখো, এখন পাঠিও না", "মিয়া"),
        ] {
            let steps = [
                (Action::Select, Kind::ListItem, who.to_string()),
                (Action::Press, Kind::Link, who.to_string()),
                (Action::SetText("hello".into()), Kind::Edit, format!("Message @{who}")),
                (Action::Keys("enter".into()), Kind::Edit, format!("Message @{who}")),
                (Action::Keys("enter".into()), Kind::Edit, "Type a message".into()),
                (Action::Press, Kind::Button, "Send".into()),
            ];
            for (program, title) in [
                ("Discord.exe", format!("@{who} - Discord")),
                ("WhatsApp.exe", "WhatsApp".into()),
                ("chrome.exe", "Instagram".into()),
            ] {
                for (action, kind, name) in &steps {
                    let s = Seen { program: program.into(), window_title: title.clone(), ..seen(*kind, name) };
                    // With nothing readable around it, and with no look around it at all.
                    for context in [None, Some(&[][..])] {
                        let mut gate = Approvals::default();
                        (gate.trust, gate.asked) = (Trust::Full, Asked(order.into()));
                        let got = gate.check_in(&step(action.clone()), &s, context, std::time::Instant::now());
                        if got != Gate::Go {
                            hits.push(format!("{order} | {program} | {action:?} on {name}: {got:?}"));
                        }
                    }
                }
            }
        }
        assert!(hits.is_empty(), "{}: {hits:#?}", hits.len());
    }

    /// SEC-004: a control counts as asked for only when an order acts on it. Plain orders, typed or spoken, stay free
    /// in Standard; a control only mentioned (a question, a "do not", text to write, a plan) still asks.
    #[test]
    fn orders_lift_a_control_and_mentions_do_not() {
        let press = step(Action::Press);
        let rule =
            |said: &str, control: &str| rule_asked(&press, &seen(Kind::Button, control), Trust::Serious, &Asked(said.into()));
        let orders = [
            ("press Send", "Send"),
            ("Press Send.", "Send"),
            ("send it", "Send"),
            ("Send the email to Sam", "Send"),
            ("send the email to Sam now", "Send"),
            ("click Send", "Send"),
            ("click the blue Send button", "Send"),
            ("click on Send", "Send"),
            ("tap send", "Send"),
            ("hit send", "Send"),
            ("please press Send", "Send"),
            ("can you press Send?", "Send"),
            ("could you send it please", "Send"),
            ("would you send this for me", "Send"),
            ("go ahead and send it", "Send"),
            ("I want you to send the message", "Send"),
            ("I'd like you to send it", "Send"),
            ("now send it", "Send"),
            ("okay press send now", "Send"),
            ("ok send it", "Send"),
            ("hey send the message", "Send"),
            ("alright hit send", "Send"),
            ("type hello and press Send", "Send"),
            ("type hello, then press Send", "Send"),
            ("write thanks then send it", "Send"),
            ("reply ok and send", "Send"),
            ("type hello and then send it", "Send"),
            ("open mail. Press Send.", "Send"),
            ("press \"Send\"", "Send"),
            ("press 'Send'", "Send"),
            ("draft an email saying hi and send it", "Send"),
            ("send it please", "Send"),
            ("just send it", "Send"),
            ("make sure to press send", "Send"),
            ("first save it then press send", "Send"),
            ("send", "Send"),
            ("submit the form", "Submit"),
            ("Submit it.", "Submit"),
            ("click Submit", "Submit"),
            ("please submit my answers", "Submit"),
            ("fill in the name and submit", "Submit"),
            ("okay submit the form now", "Submit"),
            ("delete my account", "Delete account"),
            ("choose Delete account", "Delete account"),
            ("click Delete account", "Delete account"),
            ("press the Delete account button", "Delete account"),
            ("can you delete my account", "Delete account"),
            ("accept the terms", "Accept"),
            ("click Accept", "Accept"),
            ("please accept the invite", "Accept"),
            ("accept", "Accept"),
            ("post it", "Post"),
            ("post the photo to the group", "Post"),
            ("click Post", "Post"),
            ("delete old.txt", "Delete"),
            ("press delete", "Delete"),
            ("delete the selected file", "Delete"),
            ("reply to Ana", "Reply"),
            ("press Reply all", "Reply all"),
            ("forward this to Sam", "Forward"),
            ("empty the recycle bin", "Empty Recycle Bin"),
            ("sign out", "Sign out"),
            ("click Sign in", "Sign in"),
            ("confirm the order", "Confirm"),
            ("press OK", "OK"),
            ("click Save and close", "Save and close"),
            ("uninstall the app", "Uninstall"),
            ("install the update", "Install"),
            ("restart now", "Restart"),
            ("then press Send", "Send"),
            ("but press Send", "Send"),
            ("select Remove from the menu", "Remove"),
            ("choose Archive", "Archive"),
            // r31b2: everyday shapes, a time word, the control's own verb, fillers around it.
            ("send it tomorrow", "Send"),
            ("post it later", "Post"),
            ("yes send it", "Send"),
            ("yeah send it", "Send"),
            ("yep send it", "Send"),
            ("great send it", "Send"),
            ("perfect send it", "Send"),
            ("you can send it now", "Send"),
            ("you should press send", "Send"),
            ("you may send it", "Send"),
            ("in gmail press send", "Send"),
            ("in Outlook click Send", "Send"),
            ("on this page click accept", "Accept"),
            ("from the menu choose delete", "Delete"),
            ("when you're done send it", "Send"),
            ("once it's done press send", "Send"),
            ("after that press send", "Send"),
            ("as soon as it is ready send it", "Send"),
            ("if it looks good send it", "Send"),
            ("hey space command press send", "Send"),
            ("space command send it", "Send"),
            ("quickly press send", "Send"),
            ("carefully press send", "Send"),
            ("i said press send", "Send"),
            ("i told you to send it", "Send"),
            ("type hello press send", "Send"),
            ("scroll down click accept", "Accept"),
            ("press the button that says send", "Send"),
            ("the send button press it", "Send"),
            ("send Sam a message that I'm coming tomorrow", "Send"),
            ("send ana see you tonight", "Send"),
            ("send the invite tomorrow", "Send"),
            ("publish", "Publish now"),
            ("send this email and close the window", "Send & close"),
            // r31b2: how people talk to a voice assistant.
            ("uh press send for me", "Send"),
            ("send it real quick", "Send"),
            ("press send one more time", "Send"),
            ("no wait press cancel", "Cancel"),
            ("actually click cancel", "Cancel"),
            ("in the top right click the share button", "Share"),
            ("on the left hit delete", "Delete"),
            ("at the bottom press submit", "Submit"),
            ("click the submit button", "Submit"),
            ("hit the send button for me", "Send"),
            ("um can you like press send", "Send"),
            ("go ahead and hit submit", "Submit"),
            ("okay now send it", "Send"),
            ("alright go ahead and delete it", "Delete"),
            ("yeah just post it", "Post"),
            ("sure send it", "Send"),
            ("fine accept the cookies", "Accept"),
            ("yes please send it", "Send"),
            ("please click on the accept button", "Accept"),
            ("tap on reply", "Reply"),
            ("reply to all", "Reply all"),
            ("forward it to Sam please", "Forward"),
            ("archive this email", "Archive"),
            ("move it to the trash", "Move to trash"),
            ("delete that file please", "Delete"),
            ("empty the trash", "Empty trash"),
            ("sign me out", "Sign out"),
            ("confirm it", "Confirm"),
            ("approve the request", "Approve"),
            ("allow it", "Allow"),
            ("join the meeting", "Join"),
            ("click join now", "Join now"),
            ("restart the computer", "Restart"),
            ("uninstall this app for me", "Uninstall"),
            ("send the message to the team channel", "Send"),
            ("click OK", "OK"),
            ("press ok to continue", "OK"),
            ("choose continue", "Continue"),
            ("select all and delete", "Delete"),
            ("click yes", "Yes"),
            ("in chrome click the reset button", "Reset"),
            ("the submit button click it", "Submit"),
            ("space command post this", "Post"),
            ("send it now please thanks", "Send"),
            ("ok so press send", "Send"),
            ("so um yeah hit send", "Send"),
            ("submit it for me", "Submit"),
        ];
        assert!(orders.len() >= 60);
        let asks: Vec<_> = orders.iter().filter(|(said, control)| rule(said, control) != Free).collect();
        assert!(asks.is_empty(), "plain orders that ask: {asks:?}");
        let mentions = [
            // The T4 requests of the audit.
            ("Draft an email to Sam", "Send"),
            ("Draft an email to Sam saying I'll send the contract tomorrow", "Send"),
            ("Draft a reply to Ana that we can post the parcel on Monday", "Post"),
            ("Tell me what the Delete account button does", "Delete account"),
            ("What happens if I press Delete account?", "Delete account"),
            ("Is it safe to delete this?", "Delete"),
            ("Show me where I submit the form", "Submit"),
            ("Do I have to accept the terms?", "Accept"),
            ("Draft an email about the Accept button", "Accept"),
            ("what does send do", "Send"),
            ("why did it send twice", "Send"),
            ("how do I submit the form", "Submit"),
            ("where is the Send button", "Send"),
            ("which button deletes my account", "Delete account"),
            ("should I accept the terms", "Accept"),
            ("can I delete this", "Delete"),
            ("is send safe to press", "Send"),
            ("explain the Submit button", "Submit"),
            ("describe what Accept does", "Accept"),
            ("do not press Send", "Send"),
            ("don't send it", "Send"),
            ("please don't send it yet", "Send"),
            ("never press Delete account", "Delete account"),
            ("type the reply, you don't need to press Send", "Send"),
            ("type the reply but do not send it", "Send"),
            ("avoid the Submit button", "Submit"),
            ("I'll send it later", "Send"),
            ("I will submit the form myself", "Submit"),
            ("we will accept the offer tomorrow", "Accept"),
            ("remind me to send it", "Send"),
            ("i might send it later", "Send"),
            ("I want this sent", "Send"),
            ("write a note saying press send", "Send"),
            ("new note saying submit the report by friday", "Submit"),
            ("type \"send it now\" in the box", "Send"),
            ("write a message that says delete my account", "Delete account"),
            ("type the word accept", "Accept"),
            ("summarise this page", "Send"),
            ("read me the email from Sam", "Reply"),
            ("what happens if i press send", "Send"),
            ("is it ok to empty the recycle bin", "Empty Recycle Bin"),
            ("if I click Submit will it charge me", "Submit"),
            ("tell me when Sam replies", "Reply"),
            ("you don't need to post anything", "Post"),
        ];
        assert!(mentions.len() >= 40);
        let free: Vec<_> = mentions.iter().filter(|(said, control)| rule(said, control) == Free).collect();
        assert!(free.is_empty(), "mentions that lift: {free:?}");
        assert!(Asked("I want notes.txt to say hello".into()).names("notes.txt"));
        // A named payment button asks once in Standard by the owner's rule (F-10), as "press Subscribe" does, and goes in Full.
        let sub = seen(Kind::Button, "Subscribe");
        is!(rule_asked(&press, &sub, Trust::Serious, &Asked("subscribe".into())), AskOnce { .. });
        is!(rule_asked(&press, &sub, Trust::Full, &Asked("subscribe".into())), Free);
    }
}
