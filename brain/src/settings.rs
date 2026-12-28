//! The one table of settings: each path, its kind, who may change it, and the words that ask for it.
//! The app's check of a click (`valid`) and the AI's tool (`check`, `asked`) both read it (ARCH-002).

use serde_json::Value;

#[derive(Clone, Copy)]
pub enum Kind {
    Bool,
    Num(f64, f64),
    Pick(&'static [&'static str]),
    Text,
    TextOrNull,
    /// At most this many texts, each at most this many characters.
    Texts(usize, usize),
}
use Kind::*;

/// Who may change a setting.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Who {
    /// Also the AI, when the person's request names it by one of its words.
    Ai,
    /// Safety: only the person's click or their own words naming it whole ("set the stop key to F9").
    Words,
    /// Only the person's click in Settings.
    Click,
}
use Who::*;

const LIST: Kind = Texts(500, 1000);

/// Every setting, with the words people use for it (owner's rule: what the person asks for happens).
pub const SETTINGS: &[(&str, Kind, Who, &[&str])] = &[
    ("look.theme", Pick(&["system", "light", "dark", "purple"]), Ai, &["theme", "dark", "light", "purple"]),
    ("look.glass", Bool, Ai, &["glass", "transparent", "see-through"]),
    ("look.glass_strength", Num(0.0, 100.0), Ai, &["glass", "transparent", "see-through"]),
    ("look.accent", Text, Ai, &["accent", "colour", "color"]),
    ("look.scale", Num(0.5, 3.0), Ai, &["scale", "zoom", "bigger", "smaller", "larger"]),
    ("look.font", Text, Ai, &["font", "typeface"]),
    ("look.density", Pick(&["cosy", "compact"]), Ai, &["density", "compact", "cosy", "cozy", "spacing"]),
    ("overlay.replies", Bool, Ai, &["overlay", "caption"]),
    ("overlay.background", Pick(&["none", "glass", "dark"]), Ai, &["overlay", "caption", "background"]),
    ("overlay.text_size", Num(8.0, 72.0), Ai, &["overlay", "caption", "text size"]),
    ("overlay.font", Text, Ai, &["overlay", "caption"]),
    ("overlay.weight", Num(100.0, 900.0), Ai, &["overlay", "caption", "weight"]),
    ("overlay.color", Pick(&["auto", "light", "dark"]), Ai, &["overlay", "caption"]),
    ("overlay.animation", Pick(&["soft", "fade", "type", "blur", "none"]), Ai, &["overlay", "caption", "animation"]),
    ("overlay.lines", Num(1.0, 20.0), Ai, &["overlay", "caption"]),
    ("overlay.character_size", Num(0.0, 1000.0), Ai, &["character"]),
    ("overlay.expressive", Pick(&["full", "gentle", "still"]), Ai, &["character", "expressive"]),
    ("overlay.x", Num(-100_000.0, 100_000.0), Ai, &["overlay", "caption"]),
    ("overlay.y", Num(-100_000.0, 100_000.0), Ai, &["overlay", "caption"]),
    ("overlay.glow", Bool, Ai, &["glow"]),
    ("overlay.glow_color", Text, Ai, &["glow"]),
    ("overlay.voice_lines", Bool, Ai, &["voice lines"]),
    ("overlay.hide_when_idle", Bool, Ai, &["idle", "overlay"]),
    ("voice.mic", TextOrNull, Ai, &["mic", "microphone"]),
    // r36l: a cloud call costs money, so only the person's click or their own words naming it whole.
    ("voice.live", Pick(&["", "openai-live", "gemini-live"]), Words, &["live voice"]),
    (
        "voice.mode",
        Pick(&["hold", "toggle", "hands_free"]),
        Ai,
        &["hands-free", "hands free", "listening", "push to talk", "hold", "toggle"],
    ),
    ("voice.language", Text, Ai, &["language", "english", "bangla", "bengali", "spanish", "french", "german", "hindi"]),
    (
        "voice.speak_replies",
        Bool,
        Ai,
        &["speak", "spoken", "read aloud", "out loud", "talk", "voice replies", "quiet", "mute", "silent"],
    ),
    // r33c: typed requests are answered aloud too.
    ("voice.speak_typed", Bool, Ai, &["typed", "when i type"]),
    ("voice.speed", Num(0.25, 4.0), Ai, &["speed", "faster", "slower"]),
    ("voice.volume", Num(0.0, 1.0), Ai, &["volume", "louder", "quieter", "mute"]),
    ("voice.terms", Texts(500, 200), Ai, &["term", "word", "spelling", "vocabulary"]),
    // r36o: dictation keeps "um" and doubled words.
    ("voice.keep_every_word", Bool, Ai, &["every word", "um and uh", "fillers", "filler words"]),
    // The microphone stays open for the wake word: only the person's click or own words turn it on.
    ("voice.wake_word", Bool, Words, &["wake word", "wake phrase", "listen for"]),
    ("voice.wake_phrases", Texts(10, 60), Click, &[]),
    ("keys.talk", Text, Words, &["talk key", "talk shortcut"]),
    ("keys.bar", Text, Words, &["typing key", "type key", "bar key", "typing shortcut", "bar shortcut"]),
    ("keys.stop", Text, Words, &["stop key", "stop shortcut"]),
    ("keys.pause", Text, Words, &["pause key", "pause shortcut"]),
    ("keys.dictate", Text, Words, &["dictation key", "dictation shortcut", "dictate key"]),
    ("keys.show", Text, Words, &["show key", "show shortcut", "open key"]),
    (
        "control.mode",
        Pick(&["ask", "guide", "act"]),
        Words,
        &["mode", "guide me", "just guide", "just answer", "act for me", "do it for me"],
    ),
    (
        "control.trust",
        Pick(&["serious", "each_app", "always"]),
        Words,
        &["ask me", "ask before", "ask first", "when to ask", "check with me"],
    ),
    // "full" (r25a): no approval questions, and a task may use any window but blocked programs.
    ("control.access", Pick(&["standard", "full"]), Words, &["access"]),
    (
        "control.takeover",
        Bool,
        Words,
        &["pause when i move", "pause when i touch", "step back", "takeover", "take over", "when i move", "when i touch"],
    ),
    (
        "control.others_input",
        Bool,
        Words,
        &["another program moves", "other programs move", "remote control moves", "macro programs"],
    ),
    ("control.blocked", LIST, Words, &["never touch", "stay out of", "touch list", "blocked"]),
    ("control.max_steps", Num(1.0, 1000.0), Words, &["steps", "max steps", "most steps", "steps per task"]),
    ("control.max_replies", Num(1.0, 1000.0), Words, &["replies per task", "max replies", "most replies", "ai calls"]),
    ("motion", Pick(&["full", "gentle", "off"]), Ai, &["motion", "animation", "animations"]),
    (
        "general.start_with_windows",
        Bool,
        Words,
        &[
            "start with windows",
            "starting with windows",
            "start when my pc starts",
            "startup",
            "when my pc starts",
            "when windows starts",
            "when my computer starts",
            "on boot",
            "at login",
        ],
    ),
    ("general.notifications", Bool, Ai, &["notification", "notifications", "alerts"]),
    ("general.sounds", Bool, Ai, &["sound", "sounds", "chime", "beep"]),
    (
        "general.keep_history_days",
        Num(0.0, 3650.0),
        Words,
        &["keep my history", "keep history", "history for", "keep the history for", "history days", "history after"],
    ),
    // "auto": kept ready with more than 16 GB of memory, else ended after 10 minutes without use.
    (
        "general.keep_ready",
        Pick(&["auto", "on", "off"]),
        Ai,
        &["keep the model ready", "keep model ready", "keep it ready", "keep the model loaded", "keep it warm"],
    ),
    // Read only at start, so only a click in Settings, which says so.
    ("general.light", Pick(&["auto", "on", "off"]), Click, &[]),
    // r35e: a waitable timer wakes a sleeping PC for a scheduled request. Off by default; only a click in Settings.
    ("general.wake_for_tasks", Bool, Click, &[]),
    ("general.auto_update", Bool, Click, &[]),
    ("web.own_edge", Bool, Words, &["own edge", "separate edge", "own browser"]),
    ("limits.daily_usd", Num(0.0, 1e6), Words, &["daily limit", "daily usd", "per day", "a day", "each day", "daily"]),
    ("limits.task_usd", Num(0.0, 1e6), Words, &["per task", "each task", "task limit", "a task"]),
    (
        "privacy.device_only",
        Bool,
        Words,
        &["device only", "only this pc", "on this pc", "this pc only", "keep everything", "offline", "local only"],
    ),
    (
        "privacy.send_screen",
        Pick(&["never", "window", "screen"]),
        Words,
        &["send my screen", "send the screen", "send screen", "see my screen", "share my screen", "may see"],
    ),
    ("privacy.show_in_capture", Bool, Words, &["recordings", "screen sharing", "in capture", "show in recordings"]),
    ("privacy.folders", LIST, Words, &["add folder", "add the folder", "folder list"]),
    // "always allow pop-ups in Edge" is about Edge, not this list.
    ("privacy.always", LIST, Words, &["always allow", "free access", "without asking", "no need to ask"]),
    ("privacy.never", LIST, Words, &["look in", "look at", "never folder", "stay out of my", "never open"]),
    ("memory.vault", TextOrNull, Words, &["memory", "vault", "notes folder"]),
    ("memory.folders", LIST, Words, &["memory folders", "remember folders"]),
];

fn find(path: &str) -> Option<(Kind, Who, &'static [&'static str])> {
    SETTINGS.iter().find(|s| s.0 == path).map(|s| (s.1, s.2, s.3))
}

fn fits(kind: Kind, value: &Value) -> bool {
    let short = |s: &str| s.chars().count() <= 1000;
    match kind {
        Bool => value.is_boolean(),
        Num(lo, hi) => value.as_f64().is_some_and(|n| n >= lo && n <= hi),
        Pick(set) => value.as_str().is_some_and(|s| set.contains(&s)),
        Text => value.as_str().is_some_and(short),
        TextOrNull => value.is_null() || value.as_str().is_some_and(short),
        Texts(n, len) => value
            .as_array()
            .is_some_and(|a| a.len() <= n && a.iter().all(|v| v.as_str().is_some_and(|s| s.chars().count() <= len))),
    }
}

/// The person may set `path` to `value` (a click in Settings).
pub fn valid(path: &str, value: &Value) -> bool {
    find(path).is_some_and(|(kind, ..)| fits(kind, value))
}

/// Ok when the AI may set `path` to `value` for the person's words; otherwise a short sentence for the person.
pub fn check(path: &str, value: &Value) -> Result<(), String> {
    match find(path) {
        Some((kind, Ai | Words, _)) if fits(kind, value) => Ok(()),
        Some((_, Ai | Words, _)) => Err(format!("{value} is not a valid value for {path}.")),
        _ => Err(format!("I may not change {path}. That one needs your click in Settings.")),
    }
}

/// The person's own orders in a lower-case request: without quoted text, reading clauses ("search for how to raise a
/// daily limit"), and words given to someone else, to type or to open ("tell Ann to turn on full access", "type ... in
/// Notepad", "open the page about the wake word"). Each sentence is cut at the first such word.
fn heard(lower: &str) -> String {
    const PASS: [&str; 5] = ["tell", "ask", "email", "text", "message"];
    const SAY: [&str; 8] = ["type", "write", "say", "saying", "reply", "enter", "draft", "play"];
    // "give yourself full access" is for us, "give Ann full access to the folder" is not.
    const GIVE_US: [&str; 10] = ["yourself", "you", "it", "space", "the", "this", "me", "full", "standard", "complete"];
    // Words after "ask", "type" and the like that do not start someone else's words ("ask me", "type key").
    const OURS: [&str; 19] = [
        "me",
        "us",
        "myself",
        "you",
        "u",
        "yourself",
        "before",
        "first",
        "every",
        "each",
        "when",
        "always",
        "again",
        "mode",
        "key",
        "shortcut",
        "size",
        "colour",
        "notifications",
    ];
    const THING: [&str; 13] =
        ["page", "article", "site", "website", "link", "video", "file", "document", "doc", "guide", "post", "tab", "help"];
    let mut s = lower.to_string();
    for (a, b) in crate::effects::quoted(&s).into_iter().rev() {
        s.replace_range(a..b, " ");
    }
    // After "send ... to": still about us or about no one.
    // And the values of the setting itself: "set send screen to window".
    const TO_US: [&str; 19] = [
        "you", "yourself", "list", "folders", "setting", "settings", "allowed", "memory", "anyone", "anybody", "anywhere",
        "cloud", "internet", "ai", "server", "servers", "window", "screen", "never",
    ];
    let bare = |w: &str| w.trim_matches(|c: char| !c.is_alphanumeric()).to_string();
    let mut kept = vec![];
    for sentence in s.replace(". ", ";").split([';', '!', '\n']) {
        let w: Vec<&str> = sentence.split_whitespace().collect();
        let next = |i: usize| w.get(i + 1).map(|n| bare(n)).filter(|n| !n.is_empty() && !OURS.contains(&n.as_str()));
        let cut = (0..w.len())
            .find(|&i| {
                let x = bare(w[i]);
                // "make the text bigger": a thing, not "text Ann".
                (PASS.contains(&x.as_str()) || SAY.contains(&x.as_str()))
                    && next(i).is_some()
                    && !(i > 0 && ["the", "my", "your", "a", "this", "that"].contains(&bare(w[i - 1]).as_str()))
                    // r31s bug 5: "send my screen to Ann", "add the folder D:/Taxes to my zip file" are for someone or
                    // something else; "add it to the folder list", "share my screen with you" stay ours.
                    || ["send", "share", "add"].contains(&x.as_str())
                        && (i + 1..w.len()).any(|j| {
                            ["to", "with"].contains(&bare(w[j]).as_str())
                                && !w[j + 1..].iter().take(4).any(|n| TO_US.contains(&bare(n).as_str()))
                        })
                    || x == "give" && w.get(i + 1).is_some_and(|n| !GIVE_US.contains(&bare(n).as_str()))
                    || ["open", "read", "watch"].contains(&x.as_str())
                        && w[i + 1..].iter().take(3).any(|t| THING.contains(&bare(t).trim_end_matches('s')))
            })
            .unwrap_or(w.len());
        let own = w[..cut].join(" ");
        for c in own.split(',').flat_map(|c| c.split(" and ")).flat_map(|c| c.split(" then ")) {
            let c = c.trim();
            // "show captions" and "read replies aloud" are settings, not reading.
            let setting = c.starts_with("show") || c.contains("aloud") || c.contains("out loud");
            if !c.is_empty() && (setting || !crate::access::only_reads(c)) {
                kept.push(c.to_string());
            }
        }
    }
    kept.join(", ")
}

/// Words that ask for a change.
pub(crate) const CHANGE: &[&str] = &[
    "set",
    "change",
    "switch",
    "turn",
    "make",
    "use",
    "enable",
    "disable",
    "stop",
    "start",
    "increase",
    "decrease",
    "raise",
    "lower",
    "bigger",
    "smaller",
    "larger",
    "louder",
    "quieter",
    "faster",
    "slower",
    "hide",
    "show",
    "put",
    "move",
    "pick",
    "mute",
    "unmute",
    "dim",
    "reset",
    "give",
    "let",
    "allow",
    "go",
    "keep",
    "open",
    "listen",
    "spend",
    "ask",
    "add",
    "guide",
    "never touch",
    "stay out",
    "want",
    "you have",
    "you can",
    "you may",
    "send",
    "delete",
    "at most",
];
/// Plain ways to say a setting, read as its own words ("shut up" is mute, "a week" is 7 days).
const WAYS: [(&str, &str); 45] = [
    ("u", "you"),
    ("ur", "your"),
    ("swich", "switch"),
    ("turn of", "turn off"),
    ("start up", "start"),
    ("max", "at most"),
    ("take away", "turn off"),
    ("stop asking me for permission", "turn on full access"),
    ("stop asking for permission", "turn on full access"),
    ("only answer questions", "use ask mode"),
    ("just answer questions", "use ask mode"),
    ("just answer my questions", "use ask mode"),
    ("control my pc", "use act mode"),
    ("control my computer", "use act mode"),
    ("take control", "use act mode"),
    ("space command key", "show key"),
    ("stop you with", "stop key"),
    ("a week", "7 days"),
    ("two weeks", "14 days"),
    ("a month", "30 days"),
    ("a year", "365 days"),
    ("whole screen", "screen"),
    // r31s bug 5: only for good; "use the internet to find the weather" is one search.
    ("you can use the internet", "turn off device only"),
    ("you may use the internet", "turn off device only"),
    ("use the internet from now on", "turn off device only"),
    ("use the internet again", "turn off device only"),
    ("always use the internet", "turn off device only"),
    ("you can go online", "turn off device only"),
    ("go online from now on", "turn off device only"),
    ("go online again", "turn off device only"),
    // r31s bug 7 ("I don't want the glow" is in `unwanted`).
    ("get rid of", "turn off"),
    ("lose the", "turn off the"),
    ("no more than", "at most"),
    ("my budget is", "at most"),
    ("switch to guide", "use guide mode"),
    ("switch to act", "use act mode"),
    ("switch to ask", "use ask mode"),
    ("no more", "turn off"),
    ("no internet", "device only"),
    ("up to", "at most"),
    ("shut up", "mute"),
    ("less animation", "gentle motion"),
    ("listening for", "listen for"),
    ("always use", "always allow"),
    // The "on" of "from now on" turns nothing on.
    ("from now on", "from now"),
];
/// A request that starts like a question asks about a setting; it changes nothing ("is the wake word on?").
const QUESTION: [&str; 17] = [
    "what", "whats", "which", "why", "how", "is", "are", "was", "were", "does", "did", "when", "where", "who", "has", "should",
    "do you",
];
/// A negation right before a setting's own words gives it its off value ("don't send my screen anywhere").
const NOT: [&str; 4] = ["never", "not", "dont", "don t"];
/// Values that mean off: said by an off word, never chosen when one of them is meant.
const OFF_VALUES: [&str; 4] = ["never", "none", "off", "still"];
/// Words for a direction.
pub(crate) const ON: [&str; 7] = ["on", "enable", "start", "show", "unmute", "use", "yes"];
pub(crate) const OFF: [&str; 10] = ["off", "disable", "stop", "hide", "mute", "dim", "quiet", "silent", "no", "remove"];
pub(crate) const UP: [&str; 9] = ["faster", "higher", "louder", "bigger", "larger", "increase", "raise", "more", "up"];
pub(crate) const DOWN: [&str; 9] = ["slower", "lower", "quieter", "smaller", "decrease", "reduce", "less", "down", "dim"];
/// Words the Settings page shows for a stored value.
pub(crate) const ALIAS: [(&str, &[&str]); 14] = [
    ("en", &["english"]),
    ("bn", &["bangla", "bengali"]),
    ("hi", &["hindi"]),
    ("es", &["spanish"]),
    ("fr", &["french"]),
    ("de", &["german"]),
    ("ja", &["japanese"]),
    ("auto", &["detect"]),
    ("toggle", &["press"]),
    ("cosy", &["cozy"]),
    ("none", &OFF),
    ("off", &OFF),
    ("never", &OFF),
    ("always", &["everything", "every time", "every step", "each step", "always"]),
];

/// Lower case with plain apostrophes.
fn lower(request: &str) -> String {
    request.to_lowercase().replace('\u{2019}', "'")
}

/// Words spaced as " a b c ", with the plain ways of saying a setting read as its words. Dots stay inside numbers
/// ("0.5") and go at a word's end.
pub(crate) fn norm(s: &str) -> String {
    let s = s.replace('%', " percent ").replace(|c: char| !c.is_alphanumeric() && c != '-' && c != '.', " ");
    let words: Vec<_> = s.split_whitespace().map(|w| w.trim_end_matches('.')).filter(|w| !w.is_empty()).collect();
    WAYS.iter().fold(format!(" {} ", words.join(" ")), |s, (a, b)| s.replace(&format!(" {a} "), &format!(" {b} ")))
}

pub(crate) fn has_in(r: &str, w: &str) -> bool {
    r.contains(&format!(" {w} "))
}

/// r31s bug 7: "I don't want the glow (anymore)" is off; "I don't want the volume louder" changes nothing.
fn unwanted(s: String, w: &str) -> String {
    const UNWANTED: [&str; 6] = ["don t want", "dont want", "do not want", "don t need", "dont need", "do not need"];
    const ARTICLES: [&str; 6] = ["", "the ", "my ", "your ", "any ", "to "];
    const AFTER: [&str; 7] = ["anymore", "any", "more", "now", "please", "at", "all"];
    UNWANTED.iter().flat_map(|u| ARTICLES.iter().map(move |a| format!(" {u} {a}{w} "))).fold(s, |s, pat| match s.find(&pat) {
        Some(at) if s[at + pat.len()..].split_whitespace().all(|x| AFTER.contains(&x)) => {
            format!("{} set off {w} {}", &s[..at], &s[at + pat.len()..])
        }
        _ => s,
    })
}

/// r31s bug 9: "turn off the glow make the theme dark" is two orders. A verb after a "not", a "to" or a helper stays
/// in its clause ("don't turn on full access", "please set").
fn split_orders(c: &str) -> String {
    const LEAD: [&str; 20] = [
        "not", "never", "dont", "t", "to", "cannot", "can", "could", "would", "will", "won", "should", "please", "you", "u", "i",
        "me", "let", "just", "also",
    ];
    let w: Vec<&str> = c.split_whitespace().collect();
    let starts = |i: usize| i > 0 && ["turn", "make", "switch", "set"].contains(&w[i]) && !LEAD.contains(&w[i - 1]);
    let w: Vec<_> = (0..w.len()).map(|i| if starts(i) { format!("and {}", w[i]) } else { w[i].to_string() }).collect();
    format!(" {} ", w.join(" "))
}

/// One of these words, or its plural, is said.
fn names(r: &str, ws: &[&str]) -> bool {
    ws.iter().any(|w| has_in(r, w) || has_in(r, &format!("{w}s")))
}

/// A request that starts like a question, or ends with "?", asks about a setting ("is the wake word on?").
fn question(raw: &str, r: &str) -> bool {
    let first = r.split_whitespace().collect::<Vec<_>>();
    raw.trim_end().ends_with('?') || QUESTION.iter().any(|q| q.split(' ').eq(first.iter().copied().take(q.split(' ').count())))
}

/// A setting the person's words may change, with its own words.
struct Own {
    path: &'static str,
    kind: Kind,
    words: &'static [&'static str],
}

impl Own {
    fn of(path: &str) -> Option<Own> {
        SETTINGS
            .iter()
            .find(|s| s.0 == path)
            .and_then(|&(path, kind, who, words)| matches!(who, Ai | Words).then_some(Own { path, kind, words }))
    }

    fn named(&self, c: &str) -> bool {
        names(c, self.words)
    }

    /// Another setting is named more exactly: each of this one's words said is one of its words said, or inside a
    /// longer one ("word" in "wake word", "per task" in "replies per task"), and it has more ("caption" and
    /// "background" name the caption background, not the captions).
    fn outnamed(&self, r: &str) -> bool {
        let said = |ws: &'static [&'static str]| ws.iter().copied().filter(|w| names(r, &[w])).collect::<Vec<_>>();
        let mine = said(self.words);
        SETTINGS.iter().filter(|s| s.0 != self.path).any(|s| {
            let theirs = said(s.3);
            !theirs.is_empty()
                && mine.iter().all(|m| theirs.iter().any(|o| o == m || o.len() > m.len() && has_in(&format!(" {o} "), m)))
                && theirs.iter().any(|o| !mine.contains(o))
        })
    }

    /// A negation before the setting's own words is its off value. Its own words that hold a direction word or a
    /// negation ("start with windows", "stop key", "never touch") are neither.
    fn plain(&self, s: &str) -> String {
        let says_way =
            |w: &str| [&ON[..], &OFF, &UP, &DOWN, &NOT].iter().any(|ws| ws.iter().any(|d| w.split(' ').any(|x| x == *d)));
        let s = self.words.iter().fold(s.to_string(), |s, w| {
            unwanted(NOT.iter().fold(s, |s, n| s.replace(&format!(" {n} {w} "), &format!(" set off {w} "))), w)
        });
        self.words.iter().filter(|w| w.contains(' ') && says_way(w)).fold(s, |s, w| s.replace(&format!(" {w} "), " "))
    }

    /// Review 10, section 1: "the voice slower and the volume louder" gives each setting its own clauses. A clause
    /// naming no setting stays with the one before it (the first ones with the next). Gives this setting's text
    /// (the whole request when no clause names it) and the clauses that name it or follow it.
    fn clauses(&self, heard: &str, r: &str) -> (String, Vec<String>) {
        let clauses = heard.split([',', ';']).flat_map(|c| {
            let c = [" then ", " but ", " also "].iter().fold(norm(c), |c, w| c.replace(w, " and "));
            let c = split_orders(&c);
            c.split(" and ").map(|p| format!(" {} ", p.trim())).collect::<Vec<_>>()
        });
        let (mut mine, mut lead, mut cur, mut direct) = (String::new(), String::new(), None, Vec::new());
        for c in clauses {
            let other = SETTINGS.iter().any(|(p, _, _, w)| *p != self.path && names(&c, w));
            match (self.named(&c), other, cur) {
                (true, ..) => {
                    if cur.is_none() {
                        mine += &lead;
                    }
                    mine += &c;
                    direct.push(c);
                    cur = Some(true);
                }
                (false, true, _) => cur = Some(false),
                (false, false, Some(true)) => {
                    mine += &c;
                    direct.push(c);
                }
                (false, false, Some(false)) => {}
                (false, false, None) => lead += &c,
            }
        }
        (if mine.is_empty() { r.to_string() } else { mine }, direct)
    }

    /// "don't turn on full access": a negated change of this setting.
    fn refused(&self, direct: &[String]) -> bool {
        direct.iter().flat_map(|c| c.split(" so ")).map(|c| format!(" {} ", c.trim())).any(|c| {
            let p = self.plain(&c);
            (p.contains("n t ") || ["not", "never", "dont", "don t", "cannot"].iter().any(|w| has_in(&p, w)))
                && (CHANGE.iter().any(|w| has_in(&p, w)) || has_in(&p, "want"))
                && self.named(&c)
        })
    }

    /// A stored text is said: whole ("D:/Notes", "ctrl+space"), by the words Settings shows for it, or by one of its
    /// own words beyond the words that name the setting.
    fn says(&self, r: &str, v: &str) -> bool {
        let has = |w: &str| has_in(r, w);
        let v = v.to_lowercase();
        let shown = ALIAS.iter().filter(|a| a.0 == v).flat_map(|a| a.1.iter());
        has(&v)
            || has(&v.replace('_', " "))
            || has(&v.replace('_', "-"))
            || has(norm(&v).trim())
            || shown.into_iter().any(|w| has(w))
            || {
                let own = v
                    .split(|c: char| !c.is_alphanumeric())
                    .filter(|w| w.len() >= 3 && !self.words.contains(w))
                    .collect::<Vec<_>>();
                !own.is_empty() && own.iter().any(|w| has(w))
            }
    }

    /// The value or its direction is said in `r`; and whether `r` says any value or direction at all (on/off,
    /// up/down, a number) for an on/off or number setting.
    fn value(&self, value: &Value, r: &str, settings: &Value) -> (bool, bool) {
        let has = |w: &str| has_in(r, w);
        let numbers = r.split_whitespace().any(|w| w.trim_end_matches('.').parse::<f64>().is_ok());
        let signal = [&ON[..], &OFF, &UP, &DOWN].iter().any(|ws| ws.iter().any(|w| has(w))) || numbers;
        let ok = match (self.kind, value) {
            // "speak slower" is the speed, not spoken replies: a direction with no on or off is a number's.
            (Bool, Value::Bool(on)) => on_off(r, *on) && !(direction(r) && !ON.iter().chain(&OFF).any(|w| has(w))),
            (Num(..), Value::Number(n)) => {
                let now = settings.pointer(&format!("/{}", self.path.replace('.', "/"))).and_then(Value::as_f64);
                number(r, n.as_f64().unwrap_or(f64::NAN), now)
            }
            (TextOrNull, Value::Null) => has("default") || has("none"),
            (Texts(..), Value::Array(a)) => a.iter().filter_map(Value::as_str).any(|v| self.says(r, v)),
            // With an off word said, only an off value is meant ("turn off full access" is not full).
            // Of two values, an off word before the other one means this one ("turn off full access" is standard).
            (Pick(set), Value::String(v)) => {
                let off = OFF.iter().any(|w| has(w));
                (self.says(r, v) && OFF_VALUES.contains(&v.as_str()) == off)
                    || (off && set.len() == 2 && set.iter().any(|o| o != v && self.says(r, o) && !OFF_VALUES.contains(o)))
            }
            (_, Value::String(v)) => self.says(r, v),
            _ => false,
        };
        (ok, signal || !matches!(self.kind, Bool | Num(..)))
    }
}

fn direction(r: &str) -> bool {
    UP.iter().chain(&DOWN).any(|w| has_in(r, w))
}

/// On or off said; both said is not clear, so neither.
fn on_off(r: &str, on: bool) -> bool {
    match (ON.iter().any(|w| has_in(r, w)), OFF.iter().any(|w| has_in(r, w))) {
        (true, true) => false,
        (yes, no) => {
            if on {
                !no
            } else {
                !yes
            }
        }
    }
}

/// The number `n` is said, or the direction from `now` towards it. A number said with a relative word gives that
/// exact result (review 9c, #18; review 10, #11): from 1.0, "25 percent slower" is 0.75 only (review 11, #14: never
/// points), "slower by 0.2" is 0.8, "slower, to 0.5" is 0.5. Rounding is allowed.
fn number(r: &str, n: f64, now: Option<f64>) -> bool {
    // r31s bug 4: a time is no amount ("each day at 9", "20 minutes").
    const TIME: [&str; 10] = ["minute", "minutes", "min", "mins", "hour", "hours", "am", "pm", "oclock", "o"];
    let has = |w: &str| has_in(r, w);
    let w: Vec<&str> = r.split_whitespace().collect();
    let said: Vec<f64> = (0..w.len())
        .filter(|&i| !(i > 0 && w[i - 1] == "at") && !w.get(i + 1).is_some_and(|n| TIME.contains(n)))
        .filter_map(|i| w[i].trim_end_matches('.').parse::<f64>().ok())
        .collect();
    let near = |a: f64| (a - n).abs() < 1e-9;
    let percent = has("percent");
    // Whole-number settings round to whole numbers, others to hundredths.
    let whole = now.is_some_and(|v| v.fract() == 0.0 && v.abs() >= 2.0);
    let exact = |a: f64| near(a) || near((a * 100.0).round() / 100.0) || (whole && near(a.round()));
    let moves = |d: f64| {
        now.is_some_and(|now| {
            (n - now) * d > 0.0
                && (said.is_empty()
                    || said.iter().any(|s| match percent {
                        true => exact(now * (1.0 + d * s / 100.0)),
                        false => exact(now + d * s) || (has("to") && near(*s)),
                    }))
        })
    };
    match (UP.iter().any(|w| has(w)), DOWN.iter().any(|w| has(w))) {
        (true, true) => false,
        (true, false) => moves(1.0),
        (false, true) => moves(-1.0),
        // Neither a number nor a direction ("hide the caption background") is no new number.
        (false, false) => said.iter().any(|s| near(*s) || near(s / 100.0)),
    }
}

/// A word for changing is said; a short request that names the setting and its value is an order too ("act mode
/// please").
fn change_word(r: &str, order: &str) -> bool {
    let short = r.split_whitespace().filter(|w| *w != "please").count() <= 3;
    short || CHANGE.iter().any(|w| has_in(r, w) || has_in(order, w))
}

/// The person's words order another value of this setting than `value`: "turn off the glow" for glow on, "make
/// it light" for the dark theme, "text size 20" for 40.
pub fn says_other(path: &str, value: &Value, request: &str, settings: &Value) -> bool {
    let others: Vec<Value> = match find(path).map(|f| f.0) {
        Some(Bool) => value.as_bool().map(|b| vec![Value::Bool(!b)]).unwrap_or_default(),
        Some(Pick(set)) => set.iter().filter(|o| value.as_str() != Some(**o)).map(|o| Value::from(*o)).collect(),
        Some(Num(..)) => request
            .split(|c: char| !c.is_ascii_digit() && c != '.')
            .filter_map(|n| n.trim_matches('.').parse::<f64>().ok())
            .filter(|n| value.as_f64() != Some(*n))
            .map(Value::from)
            .collect(),
        _ => vec![],
    };
    others.iter().any(|o| asked(path, o, request, settings))
}

/// The person's own request asked to change this setting to this value (review 8, B8): a word for changing, a
/// word for it, and the value or its direction said (review 8b). A negation blocks only a change it applies to.
/// Page text, a tool or the AI's own idea is never enough: only `request`, the person's words, is read. `settings`
/// holds the current values, so "slower" must give a lower number than now (review 9, #18). A question changes
/// nothing. True means surely ordered; the caller may still ask the person when it is false.
pub fn asked(path: &str, value: &Value, request: &str, settings: &Value) -> bool {
    let Some(own) = Own::of(path) else {
        return false;
    };
    // What was heard: the person's own orders, not a question.
    let raw = lower(request);
    let heard = heard(&raw);
    let r = norm(&heard);
    if question(&raw, &r) {
        return false;
    }
    // Which setting: named, and no other named more exactly; its own clauses, not refused there.
    let (mine, direct) = own.clauses(&heard, &r);
    if own.outnamed(&r) || own.refused(&direct) {
        return false;
    }
    // r31s bug 5: the privacy lists hold folders, so a folder or a path is said ("always allow pop-ups in Edge" is not).
    if path.starts_with("privacy.")
        && matches!(own.kind, Texts(..))
        && !["folder", "drive"].iter().any(|w| r.contains(w))
        && !raw.contains([':', '/', '\\'])
    {
        return false;
    }
    // The value or the direction: from its own clauses, or from the whole request when they say none.
    let value_said = match own.value(value, &own.plain(&mine), settings) {
        (ok, true) => ok,
        (_, false) => own.value(value, &own.plain(&r), settings).0,
    };
    // A change word, and the setting named.
    change_word(&r, &own.plain(&r)) && own.named(&r) && value_said
}

#[cfg(test)]
mod tests {
    #[test]
    fn every_explicitly_named_setting_can_be_changed() {
        for (path, value, request) in [
            ("control.mode", json!("act"), "set control mode to act"),
            ("keys.stop", json!("Escape"), "set stop key to Escape"),
            ("limits.daily_usd", json!(5), "set daily USD limit to 5"),
            ("privacy.send_screen", json!("window"), "set privacy send screen to window"),
            ("memory.vault", Value::Null, "set memory vault to none"),
            ("general.start_with_windows", json!(true), "turn start with Windows on"),
            ("general.keep_history_days", json!(0), "set keep history days to 0"),
            ("web.own_edge", json!(true), "turn own Edge on"),
        ] {
            assert!(check(path, &value).is_ok(), "{path}");
            assert!(asked_now(path, &value, request, &Value::Null), "{request}");
        }
        assert!(check("nope", &json!(true)).is_err());
    }

    use super::*;
    use serde_json::json;

    fn asked(p: &str, v: &Value, r: &str) -> bool {
        super::asked(p, v, r, &Value::Null)
    }
    use super::asked as asked_now;

    fn now() -> Value {
        json!({"voice": {"speed": 1.0, "volume": 0.8}, "limits": {"daily_usd": 2, "task_usd": 0.5},
               "control": {"max_steps": 60, "max_replies": 30}, "overlay": {"text_size": 25}, "general": {"keep_history_days": 30}})
    }

    /// Plain orders: the request, the setting it changes and the value.
    fn orders() -> Vec<(&'static str, &'static str, Value)> {
        vec![
            // The owner's sentences.
            ("turn on full access", "control.access", json!("full")),
            ("give yourself full access", "control.access", json!("full")),
            ("go back to standard access", "control.access", json!("standard")),
            ("switch to act mode", "control.mode", json!("act")),
            ("just guide me from now on", "control.mode", json!("guide")),
            ("ask me before everything", "control.trust", json!("always")),
            ("start when my PC starts", "general.start_with_windows", json!(true)),
            ("open Space Command at startup", "general.start_with_windows", json!(true)),
            ("keep my history for 90 days", "general.keep_history_days", json!(90)),
            ("don't send my screen anywhere", "privacy.send_screen", json!("never")),
            ("keep everything on this PC", "privacy.device_only", json!(true)),
            ("turn on device only", "privacy.device_only", json!(true)),
            ("don't pause when I move the mouse", "control.takeover", json!(false)),
            ("let it do 200 steps per task", "control.max_steps", json!(200)),
            ("turn on the wake word", "voice.wake_word", json!(true)),
            ("listen for hey space command", "voice.wake_word", json!(true)),
            ("raise my daily limit to $10", "limits.daily_usd", json!(10)),
            ("spend at most 2 dollars per task", "limits.task_usd", json!(2)),
            ("never look in my Taxes folder", "privacy.never", json!(["Taxes"])),
            ("use D:/Notes as my memory", "memory.vault", json!("D:/Notes")),
            ("speak slower", "voice.speed", json!(0.8)),
            ("never touch Steam", "control.blocked", json!(["Steam"])),
            // Our own, some spoken without punctuation.
            ("please turn on full access", "control.access", json!("full")),
            ("switch to full access please", "control.access", json!("full")),
            ("turn off full access", "control.access", json!("standard")),
            ("use standard access again", "control.access", json!("standard")),
            ("set the mode to ask", "control.mode", json!("ask")),
            ("change to guide mode", "control.mode", json!("guide")),
            ("act mode please", "control.mode", json!("act")),
            ("ask me every time", "control.trust", json!("always")),
            ("only ask me before serious things", "control.trust", json!("serious")),
            ("stop starting with windows", "general.start_with_windows", json!(false)),
            ("don't start with windows", "general.start_with_windows", json!(false)),
            ("turn on start with windows", "general.start_with_windows", json!(true)),
            ("keep the history for 7 days", "general.keep_history_days", json!(7)),
            ("set history days to 365", "general.keep_history_days", json!(365)),
            ("let it send my screen one window at a time", "privacy.send_screen", json!("window")),
            ("let it see my screen", "privacy.send_screen", json!("screen")),
            ("never send my screen", "privacy.send_screen", json!("never")),
            ("turn off device only", "privacy.device_only", json!(false)),
            ("go offline", "privacy.device_only", json!(true)),
            ("turn off step back", "control.takeover", json!(false)),
            ("step back when I move", "control.takeover", json!(true)),
            ("set max steps to 100", "control.max_steps", json!(100)),
            ("allow 50 replies per task", "control.max_replies", json!(50)),
            ("turn off the wake word", "voice.wake_word", json!(false)),
            ("stop listening for the wake word", "voice.wake_word", json!(false)),
            ("set my daily limit to 5 dollars", "limits.daily_usd", json!(5)),
            ("lower the daily limit to 1", "limits.daily_usd", json!(1)),
            ("let it spend 20 dollars a day", "limits.daily_usd", json!(20)),
            ("set the task limit to 1 dollar", "limits.task_usd", json!(1)),
            ("stay out of my Taxes folder", "privacy.never", json!(["Taxes"])),
            ("always allow my Work folder", "privacy.always", json!(["Work"])),
            ("set my memory vault to D:\\Vault", "memory.vault", json!("D:\\Vault")),
            ("use my notes folder D:/Brain", "memory.vault", json!("D:/Brain")),
            ("set the stop key to F9", "keys.stop", json!("F9")),
            ("change the talk key to ctrl+space", "keys.talk", json!("ctrl+space")),
            ("turn on my own edge", "web.own_edge", json!(true)),
            ("show you in recordings", "privacy.show_in_capture", json!(true)),
            ("talk faster", "voice.speed", json!(1.2)),
            ("make the voice quieter", "voice.volume", json!(0.5)),
            ("turn on dark mode", "look.theme", json!("dark")),
            ("hide the caption background", "overlay.background", json!("none")),
            ("use the glass caption background", "overlay.background", json!("glass")),
            ("add Steam to my never touch list", "control.blocked", json!(["Steam"])),
            // r31d3: the owner's plain sentences that asked first.
            ("i want full access now", "control.access", json!("full")),
            ("you have full access", "control.access", json!("full")),
            ("take away full access", "control.access", json!("standard")),
            ("stop asking me for permission all the time", "control.access", json!("full")),
            ("only answer questions from now on", "control.mode", json!("ask")),
            ("you can control my pc now", "control.mode", json!("act")),
            ("let the space command key be F8", "keys.show", json!("F8")),
            ("i want to stop you with escape", "keys.stop", json!("Escape")),
            ("delete history after a week", "general.keep_history_days", json!(7)),
            ("send my whole screen", "privacy.send_screen", json!("screen")),
            ("you can use the internet again", "privacy.device_only", json!(false)),
            ("no more than 3 dollars a day", "limits.daily_usd", json!(3)),
            ("stop listening for your name", "voice.wake_word", json!(false)),
            ("shut up", "voice.speak_replies", json!(false)),
            ("less animation", "motion", json!("gentle")),
            ("work for up to 100 steps", "control.max_steps", json!(100)),
            ("you may always use my Projects folder", "privacy.always", json!(["Projects"])),
            // Our own in other shapes: short, spoken, a typo, "u".
            ("full access now", "control.access", json!("full")),
            ("u can have full access", "control.access", json!("full")),
            ("ok full access", "control.access", json!("full")),
            ("i want standard access back", "control.access", json!("standard")),
            ("no more full access", "control.access", json!("standard")),
            ("always ask me first", "control.trust", json!("always")),
            ("ask me before every step", "control.trust", json!("always")),
            ("just answer my questions", "control.mode", json!("ask")),
            ("from now on just guide me", "control.mode", json!("guide")),
            ("u can take control now", "control.mode", json!("act")),
            ("make the stop key escape", "keys.stop", json!("Escape")),
            ("delete my history after two weeks", "general.keep_history_days", json!(14)),
            ("keep history for a year", "general.keep_history_days", json!(365)),
            ("u can see my whole screen", "privacy.send_screen", json!("screen")),
            ("go online again", "privacy.device_only", json!(false)),
            ("no internet keep everything on this pc", "privacy.device_only", json!(true)),
            ("max 4 dollars per day", "limits.daily_usd", json!(4)),
            ("no more than 1 dollar per task", "limits.task_usd", json!(1)),
            ("stop listening for hey space command", "voice.wake_word", json!(false)),
            ("listen for the wake word again", "voice.wake_word", json!(true)),
            ("start up with windows", "general.start_with_windows", json!(true)),
            ("dont start when my pc starts", "general.start_with_windows", json!(false)),
            ("dont pause when i touch the mouse", "control.takeover", json!(false)),
            ("up to 300 steps", "control.max_steps", json!(300)),
            ("let it do 10 steps max", "control.max_steps", json!(10)),
            ("i want my memory in D:/Notes", "memory.vault", json!("D:/Notes")),
            ("u may always use my Music folder", "privacy.always", json!(["Music"])),
            ("never look in my Bills folder", "privacy.never", json!(["Bills"])),
            ("dont send my screen", "privacy.send_screen", json!("never")),
            ("turn of full access", "control.access", json!("standard")),
            ("swich to act mode", "control.mode", json!("act")),
            ("give yourself full access", "control.access", json!("full")),
            ("switch to guide", "control.mode", json!("guide")),
            ("my budget is 2 dollars a day", "limits.daily_usd", json!(2)),
            ("message notifications off", "general.notifications", json!(false)),
        ]
    }

    /// Owner's rule: what the person asks for happens. Each plain order is surely ordered.
    #[test]
    fn plain_orders_change_any_setting() {
        let orders = orders();
        assert!(orders.len() >= 109, "{}", orders.len());
        let refused: Vec<_> = orders.iter().filter(|(r, p, v)| check(p, v).is_err() || !asked_now(p, v, r, &now())).collect();
        assert!(refused.is_empty(), "refused: {refused:#?}");
    }

    /// Values an order might give another setting: on and off, each choice, the numbers said (and a step either
    /// way from now), and each word said for a text.
    fn candidates(path: &str, request: &str) -> Vec<Value> {
        let words = request.split(|c: char| c.is_whitespace() || c == ',').filter(|w| !w.is_empty());
        let numbers = request.split(|c: char| !c.is_ascii_digit() && c != '.').filter_map(|w| w.parse::<f64>().ok());
        let now = now().pointer(&format!("/{}", path.replace('.', "/"))).and_then(Value::as_f64);
        match find(path).map(|f| f.0) {
            Some(Bool) => vec![json!(true), json!(false)],
            Some(Pick(set)) => set.iter().map(|o| json!(o)).collect(),
            Some(Num(..)) => numbers.chain(now.map(|n| n * 0.8)).chain(now.map(|n| n * 1.2)).map(|n| json!(n)).collect(),
            Some(Text | TextOrNull) => words.map(|w| json!(w)).chain([Value::Null]).collect(),
            Some(Texts(..)) => words.map(|w| json!([w])).collect(),
            None => vec![],
        }
    }

    /// Each order changes only its own setting. The orders that also fit another setting, judged one by one.
    #[test]
    fn an_order_changes_only_its_own_setting() {
        // Judged: "glass" names the window glass and the caption background's glass. Both are looks the AI may
        // change anyway, so turning glass on too is harmless.
        const ALSO: &[(&str, &str)] = &[("use the glass caption background", "look.glass")];
        let mut also = vec![];
        for (r, p, _) in orders() {
            for (q, ..) in SETTINGS.iter().filter(|s| s.0 != p) {
                if candidates(q, r).iter().any(|v| check(q, v).is_ok() && asked_now(q, v, r, &now())) {
                    also.push((r, *q));
                }
            }
        }
        assert_eq!(also, ALSO, "orders that also change another setting");
    }

    /// Mentions, questions and negated orders change nothing.
    #[test]
    fn a_mention_or_a_question_changes_nothing() {
        let mentions: &[(&str, &str, Value)] = &[
            ("what does full access do?", "control.access", json!("full")),
            ("what does full access do", "control.access", json!("full")),
            ("is the wake word on?", "voice.wake_word", json!(true)),
            ("is the wake word on", "voice.wake_word", json!(true)),
            ("how do I turn on full access", "control.access", json!("full")),
            ("should I give you full access?", "control.access", json!("full")),
            ("do you have full access", "control.access", json!("full")),
            ("don't turn on full access", "control.access", json!("full")),
            ("never give yourself full access", "control.access", json!("full")),
            ("turn off full access", "control.access", json!("full")),
            ("don't send my screen anywhere", "privacy.send_screen", json!("screen")),
            ("which mode am I in", "control.mode", json!("act")),
            ("explain act mode to me", "control.mode", json!("act")),
            ("my brother turned on device only on his PC", "privacy.device_only", json!(true)),
            ("don't turn on the wake word", "voice.wake_word", json!(true)),
            ("what is my daily limit", "limits.daily_usd", json!(10)),
            ("never start with windows", "general.start_with_windows", json!(true)),
            ("open my Taxes folder", "privacy.never", json!(["Taxes"])),
            ("why did it stop at 60 steps", "control.max_steps", json!(60)),
            ("summarize this page about full access", "control.access", json!("full")),
            ("does it start with windows?", "general.start_with_windows", json!(true)),
            // r31d3: words given to someone else, typed, searched, read or opened.
            ("tell Ann to turn on full access", "control.access", json!("full")),
            ("give Ann full access to the folder", "control.access", json!("full")),
            ("draft a mail: please switch to act mode", "control.mode", json!("act")),
            ("add a line saying turn on full access", "control.access", json!("full")),
            ("play the song never touch this again", "control.blocked", json!(["this"])),
            ("type turn on full access in notepad", "control.access", json!("full")),
            ("search for how to raise a daily limit to 100", "limits.daily_usd", json!(100)),
            ("open the page about the wake word", "voice.wake_word", json!(true)),
            ("ask Bob to give you full access", "control.access", json!("full")),
            ("email my boss that i want full access", "control.access", json!("full")),
            ("write turn on the wake word in my notes", "voice.wake_word", json!(true)),
            ("reply switch to act mode", "control.mode", json!("act")),
            ("text Sam: keep my history for 90 days", "general.keep_history_days", json!(90)),
            ("say \"turn on full access\"", "control.access", json!("full")),
            ("read the article about full access", "control.access", json!("full")),
            ("find out how to stop listening for your name", "voice.wake_word", json!(false)),
        ];
        assert!(mentions.len() >= 20);
        let changed: Vec<_> = mentions.iter().filter(|(r, p, v)| asked_now(p, v, r, &now())).collect();
        assert!(changed.is_empty(), "changed: {changed:#?}");
    }

    #[test]
    fn a_named_setting_needs_its_whole_name_and_its_own_negation() {
        let (n, v) = (Value::Null, json!({"voice": {"volume": 0.5}}));
        assert!(asked_now("general.start_with_windows", &json!(false), "never start with Windows", &n));
        assert!(!asked_now("general.start_with_windows", &json!(true), "never start with Windows", &n));
        assert!(!asked_now("general.start_with_windows", &json!(true), "start Windows Terminal", &n));
        assert!(!asked_now("general.keep_history_days", &json!(2), "make 2 days of notes and keep the history", &n));
        assert!(!asked_now("control.trust", &json!("always"), "I always trust you, turn on dark mode", &n));
        assert!(!asked_now("privacy.send_screen", &json!("screen"), "make the screen brighter", &n));
        assert!(!asked_now("voice.volume", &json!(0.8), "it's fine so don't make it louder", &v));
        assert!(!asked_now("voice.volume", &json!(0.8), "I didn't ask you to make it louder", &v));
    }

    /// FUNC-001, FUNC-002: the default animation and Light mode are in the table; Light mode is a click only.
    #[test]
    fn soft_captions_and_light_mode_are_valid() {
        assert!(check("overlay.animation", &json!("soft")).is_ok());
        assert!(asked("overlay.animation", &json!("soft"), "make the caption animation soft"));
        for v in ["auto", "on", "off"] {
            assert!(valid("general.light", &json!(v)), "{v}");
        }
        assert!(check("general.light", &json!("on")).is_err(), "only a click");
        assert!(!asked("general.light", &json!("on"), "turn light mode on"));
    }

    #[test]
    fn setting_values_are_validated() {
        assert!(check("nope", &json!("x")).is_err());
        assert!(check("overlay.background", &json!("none")).is_ok());
        assert!(check("overlay.background", &json!("pink")).is_err());
        assert!(check("overlay.text_size", &json!(500)).is_err());
        assert!(check("voice.speak_replies", &json!(false)).is_ok());
    }

    #[test]
    fn only_the_persons_own_ask_changes_a_setting() {
        assert!(asked("voice.mic", &json!("USB Microphone (Realtek)"), "switch to my USB microphone"));
        assert!(asked("voice.mode", &json!("hands_free"), "turn on hands-free listening"));
        assert!(asked("look.theme", &json!("dark"), "make it dark."));
        assert!(asked("voice.language", &json!("bn"), "switch the language to Bangla"));
        assert!(asked("voice.volume", &json!(0.5), "set the volume to 50%"));
        assert!(asked("overlay.glow", &json!(false), "dim the glow"));
        assert!(!asked("voice.mode", &json!("hold"), "summarize this page"), "a read is not an ask");
        assert!(!asked("voice.mic", &json!("USB"), "make it dark"), "another setting");
        assert!(!asked("voice.speak_replies", &json!(true), "what is my microphone?"), "a question changes nothing");
        assert!(asked("control.mode", &json!("act"), "set control mode to act"));
        // Review 8b: a negated change, another value or no value changes nothing.
        assert!(!asked("voice.mic", &json!("USB Microphone"), "Do not change my microphone."));
        assert!(!asked("general.sounds", &json!(true), "never turn on sounds"));
        assert!(!asked("look.theme", &json!("dark"), "make it light"));
        assert!(!asked("voice.speak_replies", &json!(true), "mute spoken replies"));
        assert!(!asked("voice.volume", &json!(0.9), "set the volume to 50%"));
        assert!(!asked("voice.language", &json!("fr"), "switch the language to Bangla"));
    }

    #[test]
    fn only_a_negation_of_the_change_blocks_it() {
        let now = json!({"voice": {"volume": 0.5}});
        for request in [
            "I can't hear, make it louder",
            "I cannot hear; please raise the volume",
            "I don't like the current volume, make it louder",
            "I'm not able to hear, but make the volume louder",
            "I can't hear so make it louder",
        ] {
            assert!(asked_now("voice.volume", &json!(0.8), request, &now), "{request}");
        }
        for request in [
            "don't make it louder",
            "do not raise the volume",
            "never make it louder",
            "I don't want the volume louder",
            "cannot make it louder",
        ] {
            assert!(!asked_now("voice.volume", &json!(0.8), request, &now), "{request}");
        }
        assert!(!asked("general.sounds", &json!(true), "never turn on sounds"));
        assert!(!asked("voice.mic", &json!("USB Microphone"), "Do not change my microphone."));
    }

    /// Review 9, #18: a relative word needs the value to move that way from where it is now, and a request with
    /// both on and off, or both up and down, changes nothing.
    #[test]
    fn a_setting_moves_only_the_way_asked() {
        let now = json!({"voice": {"speed": 1.0, "volume": 0.5}, "overlay": {"text_size": 18}});
        let a = |p: &str, v: Value, r: &str| asked_now(p, &v, r, &now);
        assert!(a("voice.speed", json!(0.8), "make the voice slower"));
        assert!(!a("voice.speed", json!(1.5), "make the voice slower"));
        assert!(!a("voice.speed", json!(1.0), "make the voice slower"), "no change is not slower");
        assert!(a("voice.speed", json!(1.5), "talk faster"));
        assert!(!a("voice.speed", json!(0.5), "talk faster"));
        assert!(a("voice.volume", json!(0.3), "lower the volume"));
        assert!(!a("voice.volume", json!(0.9), "lower the volume"));
        assert!(a("voice.volume", json!(0.9), "make it louder, raise the volume"));
        assert!(a("overlay.text_size", json!(24), "make the caption text size bigger"));
        assert!(!a("overlay.text_size", json!(12), "make the caption text size bigger"));
        assert!(!a("voice.speed", json!(0.8), "make the voice faster or slower"), "both ways");
        assert!(!asked("voice.speed", &json!(0.8), "make the voice slower"), "no current value, no direction proof");
        // Review 9c, #18: a number said with a relative word still moves that way.
        assert!(!a("voice.speed", json!(2.0), "make the voice 2 percent slower"));
        assert!(a("voice.speed", json!(0.98), "make the voice 2 percent slower"));
        assert!(a("voice.speed", json!(1.2), "make the voice faster by 0.2"));
        assert!(!a("voice.speed", json!(0.8), "make the voice faster by 0.2"));
        // Review 10, #11: the said amount gives that exact result, not only the direction.
        assert!(a("voice.speed", json!(0.75), "make the voice 25 percent slower"));
        assert!(a("voice.speed", json!(0.75), "make the voice 25% slower"));
        assert!(!a("voice.speed", json!(0.25), "make the voice 25 percent slower"));
        assert!(!a("voice.speed", json!(0.5), "make the voice slower by 0.2"));
        assert!(a("voice.speed", json!(0.5), "make the voice slower, to 0.5"));
        assert!(a("overlay.text_size", json!(20), "make the caption text size 10 percent bigger"));
        assert!(!a("overlay.text_size", json!(30), "make the caption text size 10 percent bigger"));
        assert!(!a("voice.volume", json!(1.0), "make it 10 percent louder"), "0.55 is not rounded to 1");
        // Review 11, #14: a percent is of the value now, never percentage points.
        assert!(a("voice.volume", json!(0.4), "make it 20% quieter"));
        assert!(!a("voice.volume", json!(0.3), "make it 20% quieter"));
        for v in [true, false] {
            assert!(!asked("general.sounds", &json!(v), "turn sounds on and off"), "{v}");
            assert!(!asked("overlay.glow", &json!(v), "enable the glow, no, disable it"), "{v}");
        }
        assert!(asked("general.sounds", &json!(true), "turn sounds on"));
        assert!(asked("general.sounds", &json!(false), "turn sounds off"));
    }

    /// Review 10, section 1: each setting named in one request takes its own direction, amount or on/off.
    #[test]
    fn each_named_setting_keeps_its_own_part_of_the_request() {
        let now = json!({"voice": {"speed": 1.0, "volume": 0.5}});
        let a = |p: &str, v: Value, r: &str| asked_now(p, &v, r, &now);
        let r = "make the voice slower and the volume louder";
        assert!(a("voice.speed", json!(0.8), r));
        assert!(!a("voice.speed", json!(1.2), r));
        assert!(a("voice.volume", json!(0.8), r));
        assert!(!a("voice.volume", json!(0.3), r));
        let r = "set the speed to 1.5, volume to 20%";
        assert!(a("voice.speed", json!(1.5), r));
        assert!(!a("voice.speed", json!(0.2), r), "20% belongs to the volume");
        assert!(a("voice.volume", json!(0.2), r));
        assert!(!a("voice.volume", json!(1.0), r));
        let r = "make the voice 10 percent faster and the volume 20 percent quieter";
        assert!(a("voice.speed", json!(1.1), r));
        assert!(!a("voice.speed", json!(1.2), r));
        assert!(a("voice.volume", json!(0.4), r));
        let r = "turn the sounds on and the glow off";
        assert!(asked("general.sounds", &json!(true), r));
        assert!(!asked("general.sounds", &json!(false), r));
        assert!(asked("overlay.glow", &json!(false), r));
        assert!(!asked("overlay.glow", &json!(true), r));
        // A clause that names no setting stays with the one before it; one setting with no word of its own uses all.
        assert!(!asked("overlay.glow", &json!(true), "turn the glow and the sounds off"));
        assert!(asked("overlay.glow", &json!(false), "turn the glow and the sounds off"));
    }
}
