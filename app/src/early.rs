//! Heard words that may act before the full pause (r33l). Free talk hears once after 250 ms of silence: a complete
//! order that no next word would change acts at once (from the last word to the act under 700 ms); anything else
//! waits for 600 ms of silence. Half an order ("close" ... "Chrome", "open the" ... "downloads folder") never acts.

use sc_hands::instant::Instant;

/// Ends what runs and the voice, without the brain (r33l point 3). Only the whole sentence counts.
const STOPS: [&str; 11] =
    ["stop", "stop it", "stop that", "stop stop", "wait", "wait wait", "never mind", "nevermind", "cancel", "hold on", "enough"];

/// Words that may come after a pause and make it another order: "close" + "tab", "close" + "Chrome".
const NEXT: [&str; 14] = [
    "tab",
    "tabs",
    "window",
    "windows",
    "all",
    "everything",
    "chrome",
    "discord",
    "this",
    "folder",
    "page",
    "app",
    "song",
    "music",
];

/// Browsers and sites: a profile, a tab or a browser often follows ("open Chrome ... profile Work", "open YouTube ... in Edge").
const BROWSERS: [&str; 17] = [
    "chrome",
    "edge",
    "firefox",
    "brave",
    "opera",
    "browser",
    "youtube",
    "instagram",
    "netflix",
    "gmail",
    "tiktok",
    "twitter",
    "facebook",
    "reddit",
    "github",
    "chatgpt",
    "claude",
];

/// The quick order these words are, as Hands reads it. PC orders are `pc_now`'s.
fn order(text: &str) -> Option<Instant> {
    sc_hands::instant::parse(text)
}

/// r33x: the PC orders in these words, with the names of this PC as the planner has them.
fn pc(text: &str) -> Option<Vec<sc_core::pc::Pc>> {
    sc_core::pc::orders(text, &sc_brain::planner::known_names())
}

/// r33x: Some(true): PC orders that name a program each and no next word would change ("close Discord",
/// "maximise Spotify"). Some(false): a PC order that may still grow ("open Chrome" ...
/// "profile Work", "open Visual Studio" ... "Code"). None: no PC order about a named program.
fn pc_now(text: &str) -> Option<bool> {
    use sc_core::pc::{Pc, What};
    let orders = pc(text)?;
    let known = sc_brain::planner::known_names();
    let whole = |a: &str| {
        let n = a.to_lowercase();
        let longer = known.programs.iter().any(|p| p.to_lowercase().starts_with(&format!("{n} ")));
        !longer && !BROWSERS.iter().any(|b| n.replace(' ', "").contains(b))
    };
    // Only orders about a named program; tabs, "this" and the PC itself keep the quick rules below, and so do words
    // the quick rules read as a setting or a Windows app ("open settings" ... "display").
    let app = |o: &Pc| {
        matches!(
            o,
            Pc::Open { what: What::App(_), .. } | Pc::Close { what: What::App(_), .. } | Pc::Window { what: What::App(_), .. }
        )
    };
    if !orders.iter().all(app) || matches!(order(text), Some(Instant::System(_) | Instant::App(_))) {
        return None;
    }
    Some(orders.iter().all(|o| match o {
        Pc::Open { what: What::App(a), place } => place.browser.is_none() && place.profile.is_none() && whole(a),
        Pc::Close { what: What::App(a), .. } | Pc::Window { what: What::App(a), .. } => whole(a),
        _ => false,
    }))
}

fn clean(text: &str) -> String {
    text.trim().trim_end_matches(['.', '!', '?', ',']).to_lowercase().replace(',', "")
}

/// Dictation (r36o): so much was said without a real pause that it goes on screen at the next short one.
pub fn long(text: &str) -> bool {
    text.split_whitespace().count() >= 20
}

/// "Stop", "wait", "never mind": the whole sentence, nothing more.
pub fn is_stop(text: &str) -> bool {
    STOPS.contains(&clean(text).as_str())
}

/// A stop that also takes back a shutdown that waits: "stop", "cancel", "never mind", but not "wait" or "enough".
pub fn takes_back(text: &str) -> bool {
    is_stop(text) && ["stop", "cancel", "never"].iter().any(|w| clean(text).starts_with(w))
}

/// Said to someone in the room, not to the PC: "yeah mum, one second", "coming!". Dropped unseen in free talk (r33l).
/// Only a word of answer followed by a name for a person, or a whole sentence that only puts someone off.
pub fn to_someone_else(text: &str) -> bool {
    const ANSWER: [&str; 15] =
        ["yeah", "yes", "yep", "no", "nope", "okay", "ok", "sure", "alright", "hi", "hello", "hey", "bye", "thanks", "coming"];
    const PERSON: [&str; 18] = [
        "mum", "mom", "mummy", "mommy", "dad", "daddy", "honey", "babe", "baby", "love", "darling", "mate", "bro", "dude",
        "guys", "sweetie", "son", "sis",
    ];
    const PUT_OFF: [&str; 10] = [
        "one second",
        "one sec",
        "just a second",
        "just a sec",
        "give me a second",
        "coming",
        "i'm coming",
        "be right there",
        "in a minute",
        "just a minute",
    ];
    let t = clean(text);
    let w: Vec<&str> = t.split_whitespace().collect();
    PUT_OFF.contains(&t.as_str()) || (w.len() >= 2 && ANSWER.contains(&w[0]) && PERSON.contains(&w[1]))
}

/// True when these words, heard after a short pause, may act now.
pub fn acts_now(text: &str) -> bool {
    let t = clean(text);
    if is_stop(&t) {
        return true;
    }
    let last = t.split_whitespace().last().unwrap_or("");
    let ends_open = ["the", "a", "an", "my", "to", "and", "then", "of", "for", "with"].contains(&last);
    if let Some(now) = pc_now(&t) {
        return now && !ends_open;
    }
    let Some(i) = order(&t) else { return false };
    let open_ended = match &i {
        // Their object may still come, or they type or end things: they wait for the whole sentence.
        Instant::Close | Instant::Minimise | Instant::Maximise | Instant::Type(_) | Instant::Press(_) => true,
        Instant::System(_) | Instant::App(_) => true,
        Instant::ClickName(_) | Instant::Switch(_) | Instant::Screenshot | Instant::Capture(_) => true,
        // A known program or site, not a browser and not a filler word.
        Instant::Open(name) => {
            let n: String = name.chars().filter(|c| c.is_alphanumeric()).collect();
            BROWSERS.iter().any(|b| n.contains(b))
                || !sc_voice::hear::NAMES.iter().any(|k| k.to_lowercase().replace(' ', "") == n)
        }
        _ => false,
    };
    // One word ("mute", "play") is often the start of more ("mute Discord").
    !open_ended
        && t.split_whitespace().count() >= 2
        && !ends_open
        && NEXT
            .iter()
            .all(|w| order(&format!("{t} {w}")).is_none_or(|j| std::mem::discriminant(&j) == std::mem::discriminant(&i)))
}

/// True when `next`, said right after `last`, is the rest of it ("Open Spotify" ... "on the second screen"), so both are
/// asked as one. An order that ran is asked again only when doing it twice is the same as once: opening. "Close tab"
/// ... "in Chrome" would close a second one. "And" and "then" start something of their own, but for one more name to
/// open ("and Spotify").
pub fn follows_on(last: &str, next: &str) -> bool {
    let (said, next) = (clean(last), clean(next));
    let last = order(&said);
    let (first, rest) = next.split_once(' ').unwrap_or((&next, ""));
    let pc_open = pc(&said).is_some_and(|o| o.iter().all(|o| matches!(o, sc_core::pc::Pc::Open { .. })));
    let opened = matches!(last, Some(Instant::Open(_))) || pc_open;
    let last = last.is_some() || pc(&said).is_some();
    match first {
        // r35c: "close Discord" acted at once; "and Spotify" is one more for the same verb (see `join`).
        "and" | "then" => {
            (opened || pc_now(&said).is_some()) && order(rest).is_none() && (1..=2).contains(&rest.split_whitespace().count())
        }
        "on" | "in" | "with" | "to" | "at" | "from" | "into" => opened || !last,
        _ => false,
    }
}

/// r35c: the request `next` makes after `last` acted at once (`follows_on`). "And Spotify" after "close Discord" is
/// "close Spotify": the whole again would do Discord twice (a second Notepad) or say it is not open any more.
/// Anything else ("on the second screen") is the whole order, as said.
pub fn join(last: &str, next: &str) -> String {
    let (l, n) = (last.trim().trim_end_matches(['.', '!']), next.trim());
    let whole = format!("{l} {n}");
    let Some((_, rest)) = n.split_once(' ').filter(|(w, _)| ["and", "then"].contains(&w.to_lowercase().as_str())) else {
        return whole;
    };
    // The verb is what the last order said before the name it acted on.
    use sc_core::pc::{Pc, What};
    let name = match pc(&clean(l)).as_deref() {
        Some(
            [
                ..,
                Pc::Open { what: What::App(a), .. }
                | Pc::Close { what: What::App(a), .. }
                | Pc::Window { what: What::App(a), .. },
            ],
        ) => a.to_lowercase(),
        _ => return whole,
    };
    let words: Vec<&str> = l.split_whitespace().collect();
    let named = name.split_whitespace().count();
    match words.len().checked_sub(named) {
        Some(k) if k > 0 && clean(&words[k..].join(" ")) == name => format!("{} {rest}", words[..k].join(" ")),
        _ => whole,
    }
}

/// True when these words are an order Hands does at once; anything else is asked of the AI.
pub fn is_order(text: &str) -> bool {
    let t = clean(text);
    order(&t).is_some() || pc(&t).is_some()
}

/// True when an order names a program or a site: films and other people in the room hardly ever do.
fn names_one(t: &str) -> bool {
    use sc_core::pc::{Pc, What};
    pc(t).is_some_and(|o| {
        o.iter().any(|p| {
            matches!(
                p,
                Pc::Open { what: What::App(_) | What::Site(_), .. }
                    | Pc::Close { what: What::App(_) | What::Site(_), .. }
                    | Pc::Window { what: What::App(_) | What::Site(_), .. }
            )
        })
    })
}

/// Whose speech it is, for one listening: a film, a call or the next room is far quieter than the person.
#[derive(Default)]
pub struct Ears {
    /// Levels of the newest five sentences taken as the person's: a loud first one is outvoted, not kept.
    heard: std::collections::VecDeque<f32>,
    refused: String,
}
impl Ears {
    /// The person's usual level: halfway between the middle and the second loudest of the newest five.
    fn usual(&self) -> Option<f32> {
        let mut l: Vec<f32> = self.heard.iter().copied().collect();
        l.sort_by(f32::total_cmp);
        let (n, m) = (l.len() / 2, (l.len() / 2).max(l.len().saturating_sub(2)));
        l.get(m).map(|&top| (l[n] + top) / 2.0)
    }
    fn took(&mut self, level: f32, teach: bool) -> bool {
        self.refused.clear();
        if teach {
            self.heard.push_back(level);
            if self.heard.len() > 5 {
                self.heard.pop_front();
            }
        }
        true
    }
    pub fn hears(&mut self, level: f32, text: &str) -> bool {
        let t = clean(text);
        let (usual, under) = (self.usual(), sc_voice::listen::QUIETER_DB);
        if usual.is_none_or(|u| level >= u - under) {
            // Only speech near the usual level teaches it, so the person softer for a while never lets a film in.
            return self.took(level, usual.is_none_or(|u| level > u - under / 2.0));
        }
        // A whole order or a soft "stop" is never ignored; "wait" and "enough" are, since films and calls say them.
        // A stop does not teach the level: films say it too.
        if acts_now(text) && is_stop(text) && t.starts_with("stop") {
            self.refused.clear();
            return true;
        }
        // A soft order teaches only until five sentences are known, and only when it names a program or site of this PC:
        // it outvotes a loud start, but a film's "go back" twice does not make its level the usual one (r35o).
        if acts_now(text) && !is_stop(text) {
            return self.took(level, self.heard.len() < 5 && names_one(&t));
        }
        // Who was ignored says it again; a film does not. Their softer voice is the usual one from here on.
        if !t.is_empty() && t == self.refused {
            self.heard.clear();
            return self.took(level, true);
        }
        self.refused = t;
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Names of a PC as the planner has them from Hands.
    pub(super) fn names() {
        let programs = [
            "Discord",
            "Spotify",
            "Google Chrome",
            "Microsoft Edge",
            "Notepad",
            "Paint",
            "After Effects",
            "Visual Studio",
            "Visual Studio Code",
            "Settings",
            "Telegram",
            "Steam",
        ];
        let profiles = vec!["Chrome: Work".to_string()];
        sc_brain::planner::PcMind::default().set_known(programs.map(String::from).to_vec(), profiles);
    }

    /// What the words do, by either parser.
    pub(super) fn meaning(t: &str) -> (Option<Vec<sc_core::pc::Pc>>, Option<Instant>) {
        let t = clean(t);
        (pc(&t), order(&t))
    }

    /// r33x, point 2: a PC order by name acts at once; half of one waits; under 1 ms a sentence.
    #[test]
    fn pc_orders_by_name_act_at_once() {
        names();
        for t in ["close Discord", "Close Discord.", "maximise Spotify", "minimise Discord", "switch to Telegram", "open Steam"] {
            assert!(acts_now(t), "{t}");
        }
        for t in ["open Discord and", "close Chrome", "open Chrome", "open Visual Studio", "close", "minimise", "close the"] {
            assert!(!acts_now(t), "{t}");
        }
        assert!(is_order("close Discord") && follows_on("Open Steam.", "and Spotify"));
        // r35c: one more name after an order that acted is that verb again, never the first one twice.
        assert!(follows_on("Close Discord.", "and Spotify"), "Spotify is closed too, not asked of the AI");
        assert_eq!(join("Close Discord.", "and Spotify"), "Close Spotify");
        assert_eq!(join("Open Notepad.", "and Paint"), "Open Paint");
        assert_eq!(join("switch to Telegram", "then Steam"), "switch to Steam");
        assert_eq!(join("Open Spotify.", "on the second screen"), "Open Spotify on the second screen");
        let t = std::time::Instant::now();
        for _ in 0..200 {
            acts_now("close Discord");
            acts_now("I think we should open the door");
        }
        let each = t.elapsed() / 400;
        println!("{each:?} a sentence");
        // The app is a release build; a test build without optimising is a few times slower.
        let limit = if cfg!(debug_assertions) { 10 } else { 1 };
        assert!(each < std::time::Duration::from_millis(limit), "{each:?} a sentence");
    }

    #[test]
    fn a_soft_voice_is_never_ignored_for_good() {
        let mut e = Ears::default();
        assert!(e.hears(-20.0, "What's the weather today?"), "the first sentence sets the level");
        assert!(!e.hears(-32.0, "He never came back that night."), "a film");
        assert!(!e.hears(-32.0, "Wait!"), "a film");
        assert!(e.hears(-32.0, "Stop."), "a soft stop always counts");
        assert!(e.hears(-32.0, "Open Discord."), "a whole order always counts");
        assert!(!e.hears(-31.0, "How tall is Everest?"), "leaning back after a loud start");
        assert!(e.hears(-31.0, "How tall is Everest"), "said again");
        assert!(e.hears(-31.0, "And in feet?"), "the softer voice is the usual one now");
    }

    #[test]
    fn loud_then_soft() {
        let mut e = Ears::default();
        assert!(e.hears(-8.0, "Hello, can you hear me?"), "a very loud first sentence");
        assert!(e.hears(-20.0, "Open Discord."));
        assert!(e.hears(-20.0, "Open Spotify."));
        assert!(e.hears(-21.0, "How tall is Everest?"), "the same person, softly, said once");
        assert!(!e.hears(-32.0, "He never came back that night."), "a film still is not");
    }

    /// r35o: an order without a name is done, but a film that says it twice does not become the usual voice.
    #[test]
    fn film_orders_do_not_lower_the_bar() {
        names();
        let mut e = Ears::default();
        assert!(e.hears(-20.0, "What's the weather today?"), "the person, once");
        assert!(e.hears(-32.0, "Go back!"), "a whole order always counts");
        assert!(e.hears(-32.0, "Go back!"));
        assert!(!e.hears(-32.0, "He never came back that night."), "the film is still not the person");
        assert!(!e.hears(-32.0, "Tell me where the money is."), "nor a question to the AI");
    }

    /// What `clips` heard once (lines "DUMP, kind, level, .., .., .., words"), through the gate again in a second:
    /// `SC_HEARD=D:/build/logs/voice/heard.log cargo test -p sc-app --bins heard_again -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn heard_again() {
        names();
        let log = std::fs::read_to_string(std::env::var("SC_HEARD").expect("SC_HEARD names the log")).unwrap();
        let (mut e, mut n) = (Ears::default(), std::collections::BTreeMap::<String, (u32, u32)>::new());
        for l in log.lines().chain(["other voices"]) {
            if l.starts_with("other voices") {
                println!("{n:?}");
                (e, n) = Default::default();
            }
            let ["DUMP", kind, level, .., words] = l.split('\t').collect::<Vec<_>>()[..] else { continue };
            let ok = e.hears(level.parse().unwrap(), words) && !to_someone_else(words);
            let c = n.entry(kind.into()).or_default();
            *c = (c.0 + 1, c.1 + ok as u32);
        }
    }

    #[test]
    fn only_what_can_run_twice_is_joined_to_the_order_before() {
        assert!(follows_on("Open Spotify.", "on the second screen"));
        assert!(follows_on("What's the weather", "in Dhaka"));
        assert!(!follows_on("Close tab.", "in Chrome"), "would close a second tab");
        assert!(!follows_on("Close tab.", "and open YouTube"));
        assert!(!follows_on("Open Discord.", "And what's the weather?"));
        assert!(follows_on("Open Discord.", "and Spotify") && follows_on("Open Discord.", "and After Effects"));
        assert!(!follows_on("Open Discord.", "and close tab") && !follows_on("What's the weather?", "and open YouTube"));
    }

    /// 60 orders with a pause in the middle: the first part never acts unless it is the same order as the whole.
    #[test]
    fn half_an_order_never_acts() {
        names();
        let split = [
            ("close", "Chrome"),
            ("close", "tab"),
            ("close", "this tab"),
            ("close", "the window"),
            ("close Chrome", "tab"),
            ("open the", "downloads folder"),
            ("open", "Discord"),
            ("open Chrome", "profile Work"),
            ("open Chrome", "and YouTube"),
            ("open my", "documents"),
            ("open Edge", "in private"),
            ("minimise", "Discord"),
            ("maximise", "Spotify"),
            ("scroll", "down"),
            ("scroll down", "a bit"),
            ("go to", "YouTube"),
            ("switch to", "Discord"),
            ("switch to", "the next tab"),
            ("type", "hello world"),
            ("type hello", "world"),
            ("press", "control s"),
            ("click", "save"),
            ("click on", "the blue button"),
            ("take a screenshot", "of this window"),
            ("screenshot", "the top half"),
            ("mute", "Discord"),
            ("mute", "the tab"),
            ("turn the volume", "down"),
            ("volume", "up"),
            ("zoom", "in"),
            ("next", "tab"),
            ("next", "song"),
            ("previous", "track"),
            ("new", "tab"),
            ("open a new", "tab"),
            ("close all", "the browsers"),
            ("close every", "window"),
            ("shut down", "the music"),
            ("restart", "Discord"),
            ("go", "back"),
            ("go back", "two pages"),
            ("play", "some music"),
            ("pause", "the video"),
            ("open YouTube", "in Chrome"),
            ("open Discord", "and Spotify"),
            ("open Spotify", "on the second screen"),
            ("search for", "cats"),
            ("open the", "settings"),
            ("open settings", "display"),
            ("turn on", "dark mode"),
            ("turn off", "the PC"),
            ("lock", "the PC"),
            ("sleep", "now"),
            ("close the", "tab"),
            ("open", "the downloads"),
            ("minimize this", "window"),
            ("bigger", "text"),
            ("louder", "please"),
            ("go to the", "top"),
            ("page", "down"),
        ];
        assert_eq!(split.len(), 60);
        let mut wrong = vec![];
        for (first, rest) in split {
            let whole = format!("{first} {rest}");
            // "Scroll down" ... "a bit" and "go back" ... "two pages" did what was begun: not a wrong act.
            // "Open Discord" ... "and Spotify" / "on the second screen": what was asked is opened, and the rest comes
            // joined to it as the next request (talk.rs `follows_on`), so it ends as said.
            let joined = ["on ", "in ", "and ", "with ", "to "].iter().any(|w| rest.starts_with(w));
            let begun = ["scroll down", "go back"].contains(&first) || (joined && follows_on(first, rest));
            if acts_now(first) && meaning(first) != meaning(&whole) && !begun {
                wrong.push(format!("{first} | {rest}"));
            }
        }
        assert!(wrong.is_empty(), "acted on half an order: {wrong:#?}");
    }

    #[test]
    fn simple_whole_orders_act_now() {
        names();
        for t in [
            "scroll down",
            "next tab",
            "close tab",
            "new tab",
            "zoom in",
            "next song",
            "Open Discord.",
            "open Spotify",
            // r35p: Hands does this itself (pause), so it need not wait for the AI.
            "stop the music",
            "stop",
            "Never mind.",
            "wait",
        ] {
            assert!(acts_now(t), "{t}");
        }
        for t in ["open Chrome", "open YouTube", "close", "type hello", "open the", "shut down"] {
            assert!(!acts_now(t), "{t}");
        }
    }

    #[test]
    fn talk_to_someone_else_is_not_for_the_pc() {
        for t in ["Yeah mum, one second.", "one second", "Coming!", "okay honey", "no dad I'm busy", "hi guys"] {
            assert!(to_someone_else(t), "{t}");
        }
    }

    /// 400 orders to the PC, some starting with "yes" or "no": none is taken as talk to someone else.
    #[test]
    fn orders_are_never_taken_for_talk_to_someone_else() {
        let verbs = [
            "open",
            "close",
            "switch to",
            "minimise",
            "play",
            "pause",
            "mute",
            "search for",
            "show me",
            "find",
            "go to",
            "start",
            "yes open",
            "no close",
            "okay open",
            "yeah play",
            "hey open",
            "please open",
            "tell me about",
            "what is",
        ];
        let things = [
            "Discord",
            "YouTube",
            "my downloads",
            "the top window",
            "Spotify",
            "this tab",
            "Chrome",
            "the weather",
            "my mum's photos",
            "a new tab",
            "dad jokes",
            "the music",
            "Instagram",
            "After Effects",
            "my email",
            "Notepad",
            "the news",
            "honey recipes",
            "love songs",
            "mate tea",
        ];
        let mut wrong = vec![];
        for v in verbs {
            for t in things {
                let s = format!("{v} {t}");
                if to_someone_else(&s) || is_stop(&s) {
                    wrong.push(s);
                }
            }
        }
        assert_eq!(verbs.len() * things.len(), 400);
        assert!(wrong.is_empty(), "{wrong:#?}");
    }

    /// 400 everyday sentences: none of them acts at once or counts as Stop.
    #[test]
    fn everyday_speech_never_acts_early() {
        names();
        let heads = [
            "I think",
            "yeah mum",
            "one second",
            "can you believe",
            "my sister said",
            "we should",
            "tomorrow I will",
            "okay so",
            "did you",
            "I want you to",
            "let me",
            "honestly",
            "the teacher told us to",
            "remember to",
            "he always",
            "they never",
            "maybe we could",
            "why did you",
            "she wants to",
            "last week we",
        ];
        let tails = [
            "open the door",
            "close the window at home",
            "stop by the shop",
            "wait for the bus",
            "go to the park",
            "play football",
            "turn left at the lights",
            "mute the dog",
            "take a picture of us",
            "click with the kids",
            "scroll through the photos later",
            "switch the lights off",
            "type a letter to grandma",
            "press the doorbell",
            "open a bank account",
            "close the deal",
            "go back home",
            "pause for a moment",
            "zoom past the cars",
            "volume of the box",
        ];
        let mut wrong = vec![];
        for h in heads {
            for t in tails {
                let s = format!("{h} {t}");
                if acts_now(&s) || is_stop(&s) {
                    wrong.push(s);
                }
            }
        }
        assert_eq!(heads.len() * tails.len(), 400);
        assert!(wrong.is_empty(), "{wrong:#?}");
    }
}

/// r33l, on sound: the clips of `checks/talk_clips.py` through the real VAD, model and rules, fed in real time.
/// R33L_CLIPS=<out> R33L_HEAR=<model dir> R33L_VAD=<silero_vad.onnx> cargo test -p sc-app --release clips -- --ignored --nocapture
#[cfg(test)]
mod clips {
    use super::*;
    use sc_voice::listen::{Heard, listen_early};
    use sc_voice::{Samples, Vad, hear};
    use std::path::PathBuf;
    use std::sync::atomic::AtomicBool;

    fn env(k: &str) -> PathBuf {
        PathBuf::from(std::env::var(k).unwrap_or_default())
    }

    /// Every sentence heard in one clip: (text, acted early), and when the last one came after the start.
    fn run(file: &std::path::Path, h: &mut dyn sc_voice::Hear, silence: f32, early: bool) -> (Vec<(String, bool, f32)>, f64) {
        let mut vad = Vad::open(&env("R33L_VAD"), silence).unwrap();
        let mut src = Samples::new(sc_voice::audio::read_wav(file).unwrap(), true);
        let (t0, mut out) = (std::time::Instant::now(), vec![]);
        let fired = std::cell::Cell::new(false);
        let rule = |t: &str| {
            let now = early && acts_now(&sc_voice::hear::fix_names(t));
            fired.set(now);
            now
        };
        let mut at = 0.0;
        while let Ok(Some(Heard { text, level, .. })) =
            listen_early(&mut src, h, Some(&mut vad), &AtomicBool::new(false), &mut |_| {}, &rule)
        {
            at = t0.elapsed().as_secs_f64();
            out.push((text, fired.replace(false), level));
        }
        (out, at)
    }

    #[test]
    #[ignore]
    fn clips() {
        // r33x: the names of this PC, as Hands gives them to the planner.
        let (programs, profiles) = sc_hands::pc::known(&sc_hands::pc::Index::default());
        sc_brain::planner::PcMind::default().set_known(programs, profiles);
        let dir = env("R33L_CLIPS");
        let mut h = hear::open_dir(&env("R33L_HEAR"), "en").unwrap();
        // Half orders: an early act is wrong when the rest changed the order.
        let (mut wrong, mut early_n) = (vec![], 0);
        for row in std::fs::read_to_string(dir.join("split/split.tsv")).unwrap().lines() {
            let [f, first, rest] = row.split('\t').collect::<Vec<_>>()[..] else { continue };
            let (heard, _) = run(&dir.join("split").join(f), h.as_mut(), 0.25, true);
            if let [(h1, true, _), (h2, ..), ..] = &heard[..] {
                early_n += 1;
                let whole = format!("{} {h2}", h1.trim_end_matches(['.', '!', '?']));
                // What was opened is opened; the rest comes as the next request (talk.rs), however it was heard.
                let opened = matches!(order(&clean(h1)), Some(Instant::Open(_)))
                    || pc(&clean(h1)).is_some_and(|o| o.iter().all(|o| matches!(o, sc_core::pc::Pc::Open { .. })));
                let joined = opened && ["on", "in", "and", "with", "to"].iter().any(|w| clean(h2).starts_with(w));
                if super::tests::meaning(h1) != super::tests::meaning(&whole)
                    && !joined
                    && !["scroll down", "go back"].contains(&clean(h1).as_str())
                {
                    wrong.push(format!("{first} | {rest}: acted on {h1:?}, then {h2:?}"));
                }
            }
        }
        println!("split: 60 clips, {early_n} acted after the first part, wrong acts: {wrong:#?}");
        // From the last word to the decision: before (600 ms, no early look) and now.
        for (name, silence, early) in [("before", 0.6, false), ("now", 0.25, true)] {
            let mut ms = vec![];
            for row in std::fs::read_to_string(dir.join("whole/whole.tsv")).unwrap().lines() {
                let [f, end, _] = row.split('\t').collect::<Vec<_>>()[..] else { continue };
                let (heard, at) = run(&dir.join("whole").join(f), h.as_mut(), silence, early);
                if !heard.is_empty() {
                    ms.push(((at - end.parse::<f64>().unwrap() / 16000.0) * 1000.0) as i64);
                }
            }
            ms.sort();
            println!(
                "whole {name}: median {} ms, p90 {} ms, max {} ms, of {}",
                ms[ms.len() / 2],
                ms[ms.len() * 9 / 10],
                ms[ms.len() - 1],
                ms.len()
            );
        }
        // Other voices: the person first (three orders), then everything in turn through one gate.
        let rows: Vec<Vec<String>> = std::fs::read_to_string(dir.join("other/other.tsv"))
            .unwrap()
            .lines()
            .map(|r| r.split('\t').map(String::from).collect())
            .collect();
        let (person, other): (Vec<_>, Vec<_>) = rows.iter().partition(|r| r[1] == "person" || r[1] == "mixed");
        let mut order_of: Vec<&Vec<String>> = person[..3].to_vec();
        let (mut p, mut o) = (person[3..].iter(), other.iter());
        loop {
            let (a, b) = (p.next(), o.next());
            if a.is_none() && b.is_none() {
                break;
            }
            order_of.extend(a.into_iter().chain(b).copied());
        }
        let mut ears = Ears::default();
        let (mut missed, mut let_in) = (vec![], std::collections::BTreeMap::<String, (u32, u32)>::new());
        for r in order_of {
            let (heard, _) = run(&dir.join("other").join(&r[0]), h.as_mut(), 0.25, false);
            for (text, _, level) in heard {
                let ok = ears.hears(level, &text) && !to_someone_else(&text);
                let e = let_in.entry(format!("{} {}", r[1], r[2].split('.').next().unwrap_or(""))).or_default();
                e.0 += 1;
                e.1 += ok as u32;
                if ok != (r[1] == "person" || r[1] == "mixed") {
                    missed.push(format!("{} {} at {} dB ({level:.1}): {text}", r[1], r[3], r[2]));
                }
            }
        }
        println!("other voices (kind dB: heard, let in): {let_in:?}\nthe person's own ignored, others let in: {missed:#?}");
        // r34a: a very loud first sentence, then the person at their usual level between a film 10 dB under.
        let mut ears = Ears::default();
        missed.clear();
        let mut let_in = std::collections::BTreeMap::<String, (u32, u32)>::new();
        for row in std::fs::read_to_string(dir.join("loud/loud.tsv")).unwrap().lines() {
            let [f, kind, ..] = row.split('\t').collect::<Vec<_>>()[..] else { continue };
            for (text, _, level) in run(&dir.join("loud").join(f), h.as_mut(), 0.25, false).0 {
                let e = let_in.entry(kind.to_string()).or_default();
                e.0 += 1;
                let ok = ears.hears(level, &text) && !to_someone_else(&text);
                e.1 += ok as u32;
                if ok != (kind != "film") {
                    missed.push(format!("loud case {kind} ({level:.1}): {text}"));
                }
            }
        }
        println!("loud then soft (kind: heard, let in): {let_in:?}, wrong: {missed:#?}");
    }
}
