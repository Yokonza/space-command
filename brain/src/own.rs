//! Space Command's own strings: everything it can change or show of itself, read from the person's words with no AI
//! ("switch to dark theme", "hide the spaceship", "use Claude Code with Haiku as the brain"). Settings come from the
//! one table (`settings.rs`). Words not read here go to the AI, which only picks from `list`.

use crate::access::{Origin, may_set};
use crate::model::{Msg, Part, Request};
use crate::settings::{ALIAS, CHANGE, DOWN, Kind, OFF, ON, SETTINGS, UP, Who, asked, has_in, norm, valid};
use sc_core::text::after;
use serde_json::{Value, json};

/// One thing to do to Space Command itself.
#[derive(Debug, Clone, PartialEq)]
pub enum Order {
    /// A setting (`settings::SETTINGS`) and its new value.
    Set(&'static str, Value),
    /// Show a page of the main window, as `Ui::show_main` takes it ("memory", "settings/voice").
    Page(&'static str),
    /// Show or hide the character on screen.
    Character(bool),
    /// Set this AI up (sign in, start its server, test) and give it the job. `model`: None, its own choice.
    UseAi { id: String, model: Option<String>, role: &'static str },
    /// Disconnect this AI.
    RemoveAi(String),
    /// Delete a saved routine, by its exact name.
    DeleteRoutine(String),
}

/// An AI that can be chosen, as `ai_found()` lists it.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Ai {
    pub id: String,
    pub name: String,
    /// Runs on this PC with no account.
    pub local: bool,
    /// It is on this PC or connected.
    pub installed: bool,
    /// (id, name)
    pub models: Vec<(String, String)>,
    /// The jobs it can have: "brain", "vision", "hear", "speak", "code".
    pub roles: Vec<String>,
}

/// Where the person's words go with what is chosen now: the names of those who may get them outside this PC. None: it
/// stays here.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Sends {
    pub ai: Option<String>,
    pub pictures: Option<String>,
    pub hears: Option<String>,
    pub speaks: Option<String>,
    /// The app looks for a new version by itself.
    pub updates: bool,
}

/// The app itself. The brain only reads the words; the app does the rest.
#[async_trait::async_trait]
pub trait Own: Send + Sync {
    /// Asked only when the words are about an AI.
    async fn ais(&self) -> Vec<Ai>;
    /// The saved routines' exact names. Asked only when the words are about a routine.
    async fn routines(&self) -> Vec<String>;
    /// None: the app cannot tell.
    fn sends(&self) -> Option<Sends> {
        None
    }
    /// Something runs beside this order: an agent's job, a watched window, a guide.
    fn runs(&self) -> bool {
        false
    }
    /// Does it, and gives one short sentence for the person: what is so now, or why not.
    async fn act(&self, order: &Order) -> Result<String, String>;
}

/// What came of the words about Space Command itself.
#[derive(Debug, Clone, PartialEq)]
pub struct Heard {
    pub said: String,
    pub ok: bool,
    /// The person's other orders, still to be done; empty when that was all.
    pub rest: String,
}

/// Reads the words and does what they ask of the app. None: nothing in them is about the app, as far as fixed code
/// can tell, and nothing was done.
pub async fn hear(own: &dyn Own, text: &str, settings: &Value, origin: Origin) -> Option<Heard> {
    let low = norm(&text.to_lowercase());
    let ais = if AI_WORDS.iter().any(|w| has_in(&low, w)) { own.ais().await } else { vec![] };
    let routines = if low.contains(" routine") { own.routines().await } else { vec![] };
    let (orders, rest) = read(text, settings, &ais, &routines)?;
    // Another agent or a scheduled job changes looks and sounds at most (SEC-005).
    if origin != Origin::Person && !orders.iter().all(|o| matches!(o, Ok(Order::Set(..)))) {
        return None;
    }
    let (mut said, mut ok) = (vec![], true);
    for o in orders {
        let r = match o {
            Ok(Order::Set(path, _)) if may_set(origin, path).is_err() => may_set(origin, path).map(|()| String::new()),
            Ok(o) => own.act(&o).await,
            Err(why) => Err(why),
        };
        ok &= r.is_ok();
        said.push(r.unwrap_or_else(|e| e));
    }
    Some(Heard { said: said.join(" "), ok, rest })
}

type Orders = Vec<Result<Order, String>>;

/// The orders about the app in `text`, and the other orders in it. An `Err` is an order that is clear but cannot be
/// done, with why.
pub fn read(text: &str, settings: &Value, ais: &[Ai], routines: &[String]) -> Option<(Orders, String)> {
    // From here on the words are for someone or something else ("type ... and switch to dark theme").
    const NOT_OURS: [&str; 24] = [
        "type",
        "write",
        "say",
        "tell",
        "message",
        "send",
        "search",
        "google",
        "reply",
        "post",
        "note",
        "remind",
        "remember",
        "text",
        "email",
        "draft",
        "play",
        "translate",
        "if",
        "when",
        "after",
        "before",
        "every",
        "until",
    ];
    let one = |c: &str| clause(c, settings, ais, routines);
    if let Some(o) = one(text) {
        return Some((o, String::new()));
    }
    if text.contains(['"', '\u{201c}', '\n']) || text.trim_end().ends_with('?') {
        return None;
    }
    let parts = split(text);
    let tail = parts.last().and_then(|p| p.split_whitespace().last()).filter(|w| ["on", "off"].contains(w));
    let (mut orders, mut rest, mut lead) = (vec![], vec![], String::new());
    let mut theirs = false;
    for p in &parts {
        let low = norm(&p.to_lowercase());
        let own = if theirs {
            None
        } else {
            // "turn off captions and the glow", "turn captions and the glow off": one verb for both.
            one(p)
                .or_else(|| (!lead.is_empty()).then(|| one(&format!("{lead} {p}"))).flatten())
                .or_else(|| tail.and_then(|t| one(&format!("{p} {t}"))))
        };
        theirs |= own.is_none() && NOT_OURS.iter().any(|w| has_in(&low, w));
        match own {
            Some(o) => {
                orders.extend(o);
                if let Some(l) = LEADS.iter().find(|l| low.starts_with(&format!(" {l} "))) {
                    lead = l.to_string();
                }
            }
            None => {
                lead.clear();
                rest.push(p.trim());
            }
        }
    }
    (!orders.is_empty()).then(|| (orders, rest.join(" and ")))
}

const LEADS: [&str; 7] = ["turn off", "turn on", "hide", "show", "disable", "enable", "bring back"];

/// The parts of a sentence, as written.
fn split(text: &str) -> Vec<&str> {
    let (low, mut out, mut from) = (text.to_ascii_lowercase(), vec![], 0);
    let seps = [" and then ", " and also ", " and ", " then ", " also ", ", ", "; ", ". "];
    while let Some((at, s)) = seps.iter().filter_map(|s| low[from..].find(s).map(|i| (from + i, s))).min_by_key(|x| x.0) {
        out.push(&text[from..at]);
        from = at + s.len();
    }
    out.push(&text[from..]);
    out.into_iter().map(|p| p.trim().trim_end_matches(['.', '!', ','])).filter(|p| !p.is_empty()).collect()
}

/// Words that say nothing of their own.
const FILLER: [&str; 52] = [
    "please",
    "can",
    "could",
    "would",
    "will",
    "you",
    "your",
    "yourself",
    "the",
    "a",
    "an",
    "hey",
    "just",
    "now",
    "kindly",
    "thanks",
    "thank",
    "it",
    "bit",
    "little",
    "some",
    "for",
    "me",
    "to",
    "i",
    "want",
    "like",
    "be",
    "lot",
    "my",
    "of",
    "is",
    "again",
    "back",
    "at",
    "by",
    "much",
    "more",
    "with",
    "as",
    "app",
    "space",
    "command",
    "s",
    "everything",
    "mode",
    "from",
    "also",
    "d",
    "ll",
    "ok",
    "okay",
];
/// The words that say it is about Space Command and not about the PC or the window in front.
const US: [&str; 6] = ["your", "yourself", "space command", "this app", "the app", "you"];

/// One order. None: not about the app, or not read whole.
fn clause(text: &str, settings: &Value, ais: &[Ai], routines: &[String]) -> Option<Orders> {
    let text = text.trim().trim_end_matches(['.', '!']);
    if text.ends_with('?') || text.contains(['"', '\u{201c}']) {
        return None;
    }
    let mut low = norm(&text.to_lowercase());
    let us = US.iter().any(|w| has_in(&low, w));
    for w in [" in space command ", " in this app ", " in the app ", " in your settings ", " in your app ", " on screen "] {
        low = low.replace(w, " ");
    }
    for w in [" spaceship ", " space ship ", " rocket ", " mascot ", " ship "] {
        low = low.replace(w, " character ");
    }
    let done = |o: Order| Some(vec![Ok(o)]);
    if let Some(on) = character(&low) {
        return done(Order::Character(on));
    }
    if let Some(p) = page(&low, us) {
        return done(Order::Page(p));
    }
    if let Some(r) = routine(&low, routines) {
        return done(Order::DeleteRoutine(r));
    }
    if let Some(o) = ai(&low, ais) {
        return Some(vec![o]);
    }
    if let Some(all) = crate::selfedit::instant(text, settings) {
        return Some(all.into_iter().map(|(p, v)| Ok(Order::Set(p, v))).collect());
    }
    setting(&low, us, settings).map(|(p, v)| vec![Ok(Order::Set(p, v))])
}

fn words(low: &str) -> impl Iterator<Item = &str> {
    low.split_whitespace().filter(|w| !FILLER.contains(w))
}

/// "hide the spaceship", "bring the character back", "hide yourself".
fn character(low: &str) -> Option<bool> {
    const HIDE: [&str; 8] = ["hide", "remove", "off", "disable", "away", "dismiss", "stop", "close"];
    const SHOW: [&str; 7] = ["show", "bring", "unhide", "on", "display", "enable", "return"];
    const NEUTRAL: [&str; 5] = ["turn", "take", "put", "make", "get"];
    let w: Vec<&str> = words(low).collect();
    let it = |x: &&str| *x == "character";
    let named = w.iter().any(it) || (has_in(low, "yourself") && w.len() == 1);
    let (hide, show) = (w.iter().any(|x| HIDE.contains(x)), w.iter().any(|x| SHOW.contains(x)));
    let whole = w.iter().all(|x| it(x) || HIDE.contains(x) || SHOW.contains(x) || NEUTRAL.contains(x));
    (named && whole && hide != show).then_some(show)
}

/// Each page of the main window and what people call it. `true`: the PC or a web page has one of that name too, so the
/// words must say it is Space Command's.
const PAGES: [(&str, bool, &[&str]); 17] = [
    ("home", true, &["home", "main"]),
    ("connections", false, &["connections", "connection"]),
    ("connections/model", false, &["ai models", "ai model", "models", "ais", "brain"]),
    ("connections/voice", false, &["voice connections"]),
    ("work", false, &["work", "routines", "routine", "scheduled", "schedule"]),
    ("memory", false, &["memory", "memories"]),
    ("activity", true, &["history", "activity", "receipts"]),
    ("settings/voice", true, &["voice settings", "speech settings"]),
    ("settings/shortcuts", true, &["shortcuts", "shortcut settings", "keyboard shortcuts"]),
    ("settings/look", true, &["look settings", "theme settings", "appearance settings", "appearance"]),
    ("settings/privacy", true, &["privacy settings", "privacy"]),
    ("settings/control", true, &["control settings", "safety settings", "control and safety"]),
    ("settings/character", true, &["character settings", "caption settings", "captions settings"]),
    ("settings/web", true, &["web settings"]),
    ("settings/limits", true, &["limits", "limit settings", "limits settings"]),
    ("settings/about", true, &["about"]),
    ("settings", true, &["settings", "setting", "options", "preferences"]),
];

/// "open the memory page", "show me your settings".
fn page(low: &str, us: bool) -> Option<&'static str> {
    let t = low.trim();
    let t = ["please ", "can you ", "could you "].iter().fold(t, |t, p| t.strip_prefix(p).unwrap_or(t));
    let verbs = ["open up ", "open ", "show me ", "show ", "go to ", "take me to ", "bring up ", "switch to ", "go back to "];
    let mut t = verbs.iter().find_map(|v| t.strip_prefix(v))?;
    while let Some(x) =
        ["the ", "my ", "your ", "space command s ", "space command ", "app "].iter().find_map(|p| t.strip_prefix(p))
    {
        t = x;
    }
    let t = t.strip_suffix(" please").unwrap_or(t);
    let bare = [" page", " tab", " section", " screen"].iter().find_map(|s| t.strip_suffix(s));
    let (page, both, _) = PAGES.iter().find(|p| p.2.contains(&bare.unwrap_or(t)))?;
    (us || bare.is_some() && !both).then_some(*page)
}

/// "delete the routine Morning", "remove my morning routine".
fn routine(low: &str, names: &[String]) -> Option<String> {
    let t = after(low.trim(), "delete ").or(after(low.trim(), "remove "))?;
    let t = ["the ", "my ", "routine ", "called ", "named "].iter().fold(t, |t, p| t.strip_prefix(p).unwrap_or(t));
    let t = t.strip_suffix(" routine").unwrap_or(t);
    low.contains(" routine ").then(|| names.iter().find(|n| norm(&n.to_lowercase()).trim() == t).cloned()).flatten()
}

/// Words that say the order is about an AI's job here.
const AI_WORDS: [&str; 11] =
    ["brain", "ai", "ais", "model", "think", "thinking", "vision", "see pictures", "to see", "llm", "eyes"];

/// Letters and digits apart: "Qwen3.5-9b" is qwen 3 5 9 b.
fn bits(s: &str) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    let mut last = None;
    for c in s.to_lowercase().chars() {
        let kind = if c.is_ascii_digit() { 1 } else { u8::from(c.is_alphanumeric()) * 2 };
        match (kind, out.last_mut()) {
            (0, _) => {}
            (k, Some(w)) if last == Some(k) => w.push(c),
            _ => out.push(c.into()),
        }
        last = Some(kind);
    }
    out
}

/// The same word, or one heard wrong ("cloud" is Claude, "quen" is Qwen).
fn like(a: &str, b: &str) -> bool {
    if a == b {
        return true;
    }
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    let short = a.len().min(b.len());
    // "code" is not Codex.
    if short < 4 || short == 4 && a.len() != b.len() || a[0] != b[0] && !(a[0] == 'k' && b[0] == 'q') {
        return false;
    }
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for i in 1..=a.len() {
        let mut diag = std::mem::replace(&mut row[0], i);
        for j in 1..=b.len() {
            let cost = (diag + usize::from(a[i - 1] != b[j - 1])).min(row[j] + 1).min(row[j - 1] + 1);
            diag = std::mem::replace(&mut row[j], cost);
        }
    }
    row[b.len()] <= a.len().max(b.len()) / 3
}

/// "use Claude Code with Haiku as the brain", "add my local AI qwen3.5", "disconnect Ollama as my AI".
fn ai(low: &str, ais: &[Ai]) -> Option<Result<Order, String>> {
    const VERBS: [&str; 14] =
        ["use", "switch", "change", "make", "set", "add", "connect", "choose", "pick", "start", "run", "setup", "want", "put"];
    const AWAY: [&str; 4] = ["remove", "disconnect", "forget", "delete"];
    const SKIP: [&str; 20] = [
        "brain", "ai", "ais", "model", "think", "thinking", "vision", "see", "pictures", "llm", "eyes", "local", "called",
        "named", "on", "pc", "this", "new", "up", "in",
    ];
    if !AI_WORDS.iter().any(|w| has_in(low, w)) {
        return None;
    }
    let first = words(low).next()?;
    let away = AWAY.contains(&first);
    if !away && !VERBS.contains(&first) {
        return None;
    }
    let sees = ["vision", "see pictures", "to see", "eyes"].iter().any(|w| has_in(low, w));
    let role = if sees { "vision" } else { "brain" };
    let said: Vec<String> = words(low).skip(1).filter(|w| !SKIP.contains(w)).flat_map(bits).collect();
    let local = has_in(low, "local") || has_in(low, "on this pc") || has_in(low, "on my pc");
    let can: Vec<&Ai> = ais.iter().filter(|a| (away || a.roles.iter().any(|r| r == role)) && (!local || a.local)).collect();
    let order = |a: &Ai, model: Option<&str>| match away {
        true => Order::RemoveAi(a.id.clone()),
        false => Order::UseAi { id: a.id.clone(), model: model.map(String::from), role },
    };
    if said.is_empty() {
        // "add my local AI": the one that is there. "change the brain" names none.
        let one = can.iter().find(|a| a.installed).filter(|_| local && !away)?;
        return Some(Ok(order(one, None)));
    }
    // Every word said is of one AI and one of its models; of those that fit, exact words first, then what is on this PC,
    // then the name with the fewest words not said.
    let mut best: Option<((usize, bool, usize), Order)> = None;
    for a in &can {
        let name: Vec<String> = bits(&a.name).into_iter().chain(bits(&a.id)).collect();
        for m in std::iter::once(None).chain(a.models.iter().map(Some)) {
            let model: Vec<String> = m.map(|(id, n)| bits(id).into_iter().chain(bits(n)).collect()).unwrap_or_default();
            let all = || name.iter().chain(&model);
            if !said.iter().all(|w| all().any(|x| like(w, x))) {
                continue;
            }
            let heard_wrong = said.iter().filter(|w| !all().any(|x| x == *w)).count();
            let extra = name.iter().chain(&model).filter(|x| !said.contains(x)).count();
            let rank = (heard_wrong, !a.installed, extra);
            if best.as_ref().is_none_or(|b| rank < b.0) {
                best = Some((rank, order(a, m.map(|m| m.0.as_str()))));
            }
        }
    }
    if let Some((_, o)) = best {
        return Some(Ok(o));
    }
    // Only words that surely speak of our own AI are told it is not there; "make a brain diagram" is another order.
    let ours =
        ["as the brain", "as your brain", "as my brain", "as brain", "local ai", "your brain to", "the brain to", "your ai to"];
    (!away && said.len() <= 6 && ours.iter().any(|w| has_in(low, w))).then(|| {
        let have: Vec<&str> = can.iter().filter(|a| a.installed).map(|a| a.name.as_str()).collect();
        let have = if have.is_empty() { String::new() } else { format!(" You have: {}.", have.join(", ")) };
        Err(format!("I did not find that AI on this PC.{have}"))
    })
}

/// A setting's own family: "speak slower" is the voice's speed.
fn family(path: &str) -> &str {
    path.split('.').next().unwrap_or(path)
}

/// Settings whose words are also the PC's or the window's: the words must say it is ours.
const SHARED: [&str; 14] = [
    "voice.volume",
    "voice.speed",
    "voice.mic",
    "voice.language",
    "voice.mode",
    "voice.speak_replies",
    "general.sounds",
    "general.notifications",
    "look.scale",
    "look.font",
    "look.density",
    "look.accent",
    "overlay.background",
    "motion",
];
/// Never read here: money and full access have their own check, and lists of folders need the AI.
const ELSEWHERE: [&str; 4] = ["limits.", "control.access", "privacy.", "memory."];

const COLOURS: [(&str, &str); 12] = [
    ("purple", "#7C74FF"),
    ("violet", "#8B5CF6"),
    ("blue", "#3B82F6"),
    ("green", "#22C55E"),
    ("red", "#EF4444"),
    ("orange", "#F97316"),
    ("yellow", "#EAB308"),
    ("pink", "#EC4899"),
    ("teal", "#14B8A6"),
    ("cyan", "#06B6D4"),
    ("white", "#FFFFFF"),
    ("gold", "#F5B301"),
];

/// How far one "bigger" or "slower" goes.
fn step(path: &str) -> Option<f64> {
    Some(match path {
        "overlay.text_size" => 2.0,
        "overlay.character_size" => 16.0,
        "overlay.weight" => 100.0,
        "overlay.lines" => 1.0,
        "look.glass_strength" => 10.0,
        "voice.speed" => 0.2,
        "look.scale" | "voice.volume" => 0.1,
        _ => return None,
    })
}

fn stepped(path: &str, up: bool, settings: &Value) -> Option<Value> {
    let (lo, hi) =
        SETTINGS.iter().find(|s| s.0 == path).and_then(|s| if let Kind::Num(lo, hi) = s.1 { Some((lo, hi)) } else { None })?;
    let now = settings.pointer(&format!("/{}", path.replace('.', "/"))).and_then(Value::as_f64)?;
    let to = if up { now + step(path)? } else { now - step(path)? };
    Some(json!((to.clamp(lo, hi) * 100.0).round() / 100.0))
}

/// The values the words could mean for a setting; `settings::asked` says which one they do.
fn values(path: &'static str, kind: Kind, low: &str, settings: &Value) -> Vec<Value> {
    let said = |set: &[&str]| set.iter().any(|w| has_in(low, w));
    match kind {
        Kind::Bool if said(&ON) || said(&OFF) => vec![json!(true), json!(false)],
        Kind::Pick(set) => set.iter().map(|v| json!(v)).collect(),
        Kind::Num(..) => {
            let n = low.split_whitespace().filter_map(|w| w.parse::<f64>().ok());
            let mut all: Vec<Value> = n.flat_map(|n| [json!(n), json!(n / 100.0)]).collect();
            if all.is_empty() && said(&UP) != said(&DOWN) {
                all.extend(stepped(path, said(&UP), settings));
            }
            all
        }
        Kind::Text if path == "voice.language" => ALIAS.iter().filter(|a| a.0.len() == 2).map(|a| json!(a.0)).collect(),
        _ => vec![],
    }
}

/// One setting and its new value: named by its own words, with every other word of the clause explained.
fn setting(low: &str, us: bool, settings: &Value) -> Option<(&'static str, Value)> {
    let low = &if has_in(low, "yourself") && UP.iter().chain(&DOWN).any(|w| has_in(low, w)) {
        low.replace(" yourself ", " character ")
    } else {
        low.to_string()
    };
    // "make the glow blue": `asked` knows no colour by its name.
    if let Some((_, hex)) = COLOURS.iter().find(|c| has_in(low, c.0)) {
        let left: Vec<&str> = words(low).filter(|w| !CHANGE.contains(w) && !COLOURS.iter().any(|c| c.0 == *w)).collect();
        match left.as_slice() {
            ["glow"] | ["glow", "colour" | "color"] => return Some(("overlay.glow_color", json!(hex))),
            ["accent"] | ["accent", "colour" | "color"] => return Some(("look.accent", json!(hex))),
            ["colour" | "color"] if us => return Some(("look.accent", json!(hex))),
            _ => {}
        }
    }
    let speaks = us || ["speak", "talk", "voice", "captions", "caption"].iter().any(|w| has_in(low, w));
    for &(path, kind, who, _) in SETTINGS {
        let theme = ["theme", "mode", "it", "switch", "go", "everything"].iter().any(|w| has_in(low, w));
        if who == Who::Click
            || ELSEWHERE.iter().any(|p| path.starts_with(p))
            || SHARED.contains(&path) && !speaks
            || path == "look.theme" && !us && !theme
        {
            continue;
        }
        let family = || SETTINGS.iter().filter(|s| family(s.0) == family(path)).flat_map(|s| s.3.iter());
        let known = |w: &str| {
            let of = |set: &[&str]| set.iter().any(|x| x.split(' ').any(|x| x == w || w.strip_suffix('s') == Some(x)));
            of(CHANGE)
                || [&ON[..], &OFF, &UP, &DOWN].iter().any(|s| s.contains(&w))
                || family().any(|x| x.split([' ', '-']).any(|x| x == w || w.strip_suffix('s') == Some(x)))
                || matches!(kind, Kind::Pick(set) if set.iter().any(|v| v.split('_').any(|v| v == w)))
                || path == "voice.language" && ALIAS.iter().any(|a| a.1.contains(&w))
                || w == "percent"
                || w.parse::<f64>().is_ok()
        };
        if !words(low).all(known) {
            continue;
        }
        if let Some(v) = values(path, kind, low, settings).into_iter().find(|v| valid(path, v) && asked(path, v, low, settings)) {
            return Some((path, v));
        }
    }
    None
}

/// Words that say a request may be about Space Command itself, though fixed code could not read it.
const ABOUT: [&str; 26] = [
    "theme",
    "spaceship",
    "space ship",
    "mascot",
    "captions",
    "subtitles",
    "the glow",
    "your voice",
    "your text",
    "your window",
    "your look",
    "your looks",
    "your colour",
    "your color",
    "your theme",
    "your settings",
    "your brain",
    "yourself",
    "space command",
    "this app",
    "the brain",
    "local ai",
    "local model",
    "speak",
    "talking",
    "dark mode",
];

fn about(text: &str) -> bool {
    let low = norm(&text.to_lowercase());
    ABOUT.iter().any(|w| has_in(&low, w)) && crate::effects::asked(text).is_empty() && !text.trim_end().ends_with('?')
}

/// Every string the AI may pick, each with its order: what people call it and what it becomes.
fn list(settings: &Value, ais: &[Ai]) -> Vec<(String, Order)> {
    let mut all =
        vec![("show the spaceship".into(), Order::Character(true)), ("hide the spaceship".into(), Order::Character(false))];
    for &(path, kind, who, _) in SETTINGS {
        if who != Who::Ai || ELSEWHERE.iter().any(|p| path.starts_with(p)) {
            continue;
        }
        let name = match path {
            "overlay.replies" => "captions".into(),
            "overlay.expressive" => "spaceship movement".into(),
            "overlay.character_size" => "spaceship size".into(),
            p => p.replace("overlay.", "caption ").replace("general.", "").replace(['.', '_'], " "),
        };
        match kind {
            Kind::Bool => {
                all.extend([(true, "on"), (false, "off")].map(|(v, w)| (format!("{name}: {w}"), Order::Set(path, json!(v)))))
            }
            Kind::Pick(set) => all.extend(set.iter().map(|v| (format!("{name}: {v}"), Order::Set(path, json!(v))))),
            Kind::Num(..) => {
                for (up, w) in [(true, "more"), (false, "less")] {
                    all.extend(stepped(path, up, settings).map(|v| (format!("{name}: {w}"), Order::Set(path, v))));
                }
            }
            _ => {}
        }
    }
    all.extend(PAGES.iter().map(|p| (format!("open page: {}", p.2[0]), Order::Page(p.0))));
    for a in ais.iter().filter(|a| a.roles.iter().any(|r| r == "brain")) {
        let order = |model: Option<String>| Order::UseAi { id: a.id.clone(), model, role: "brain" };
        all.push((format!("brain: {}", a.name), order(None)));
        all.extend(a.models.iter().map(|(id, n)| (format!("brain: {}, {n}", a.name), order(Some(id.clone())))));
    }
    all
}

/// The AI may pick this for the person's words: no other value was said, and an AI only by its name.
fn may_pick(o: &Order, text: &str, settings: &Value, ais: &[Ai]) -> bool {
    match o {
        Order::Set(p, v) => !crate::settings::says_other(p, v, text, settings),
        Order::UseAi { id, model, .. } => {
            let said = bits(text);
            let names = |s: &str| bits(s).iter().any(|w| w.len() > 2 && said.iter().any(|x| like(x, w)));
            ais.iter().any(|a| a.id == *id && names(&a.name)) && model.as_ref().is_none_or(|m| names(m))
        }
        _ => true,
    }
}

/// What the AI is asked when `about` words were not read by code: one short call, and it only picks from the list.
/// None: the words are not about the app, or a "not" stands in them. Gives the request and the list its answer is of.
pub async fn question(own: &dyn Own, text: &str, settings: &Value) -> Option<(Request, Picks)> {
    if !about(text) || crate::access::negated(text) {
        return None;
    }
    let ais = own.ais().await;
    let mut all = list(settings, &ais);
    all.retain(|(_, o)| may_pick(o, text, settings, &ais));
    let names: Vec<&str> = all.iter().map(|a| a.0.as_str()).collect();
    let system = format!(
        "The person speaks to Space Command, the app you are in. Its spaceship is the figure on screen and its captions are its \
         replies on screen. Pick every line of the list that does what they ask of the app, in their order. If none does, or they \
         ask for something else, pick nothing.\nAnswer only with JSON: {{\"pick\": [\"a line\"]}} or {{\"pick\": []}}\nThe list:\n{}{}",
        names.join("\n"),
        crate::instructions::text()
    );
    let format = json!({"type": "object", "properties": {"pick": {"type": "array", "maxItems": 5,
        "items": {"type": "string", "enum": names}}}, "required": ["pick"], "additionalProperties": false});
    let msgs = vec![Msg::User(vec![Part::Text(text.into())])];
    Some((Request { system, tools: vec![], msgs, max_tokens: 200, format: Some(format) }, Picks(all)))
}

/// The list an answer picks from.
pub struct Picks(Vec<(String, Order)>);

impl Picks {
    /// Does what the AI picked. None: it picked nothing, and the request goes on as any other.
    pub async fn done(self, own: &dyn Own, answer: &str) -> Option<Heard> {
        let json = answer.get(answer.find('{')?..=answer.rfind('}')?)?;
        let out: Value = serde_json::from_str(json).ok()?;
        let picked = out["pick"].as_array()?.iter().filter_map(Value::as_str);
        let orders: Vec<&Order> =
            picked.filter_map(|p| self.0.iter().find(|a| a.0.eq_ignore_ascii_case(p.trim()))).map(|a| &a.1).collect();
        let (mut said, mut ok) = (vec![], true);
        for o in &orders {
            let r = own.act(o).await;
            ok &= r.is_ok();
            said.push(r.unwrap_or_else(|e| e));
        }
        (!orders.is_empty()).then(|| Heard { said: said.join(" "), ok, rest: String::new() })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    fn now() -> Value {
        json!({"look": {"theme": "light", "scale": 1.0, "glass": true, "glass_strength": 50},
            "overlay": {"replies": true, "text_size": 25, "character_size": 64, "glow": true, "lines": 2},
            "voice": {"speed": 1.0, "volume": 0.8, "speak_replies": true}, "motion": "full"})
    }

    fn ais() -> Vec<Ai> {
        let ai = |id: &str, name: &str, local, installed, models: &[&str], roles: &[&str]| Ai {
            id: id.into(),
            name: name.into(),
            local,
            installed,
            models: models.iter().map(|m| (m.to_string(), m.to_string())).collect(),
            roles: roles.iter().map(|r| r.to_string()).collect(),
        };
        vec![
            ai("anthropic", "Anthropic Claude", false, false, &["claude-haiku-5-5"], &["brain", "vision"]),
            ai("claude-code", "Claude Code", false, true, &["haiku", "sonnet", "opus"], &["brain", "vision"]),
            ai("codex", "Codex", false, true, &["gpt-5"], &["brain"]),
            ai("ollama", "Ollama", true, true, &["qwen3.5:4b", "gemma3:12b"], &["brain", "vision"]),
            ai("llama-cpp", "llama.cpp", true, true, &["qwen3.5-9b"], &["brain", "vision"]),
        ]
    }

    fn all(text: &str) -> Option<(Vec<Order>, String)> {
        read(text, &now(), &ais(), &["Morning".into()]).map(|(o, r)| (o.into_iter().map(|o| o.unwrap()).collect(), r))
    }

    fn one(text: &str) -> Option<Order> {
        all(text).map(|(mut o, r)| {
            assert_eq!((o.len(), r.as_str()), (1, ""), "{text}: {o:?}");
            o.remove(0)
        })
    }

    fn brain(id: &str, model: Option<&str>) -> Option<Order> {
        Some(Order::UseAi { id: id.into(), model: model.map(String::from), role: "brain" })
    }

    #[test]
    fn the_owners_words_need_no_ai() {
        let set = |p, v: Value| Some(Order::Set(p, v));
        for (text, want) in [
            ("switch to dark theme", set("look.theme", json!("dark"))),
            ("Switch to the dark theme please.", set("look.theme", json!("dark"))),
            ("make it purple", set("look.theme", json!("purple"))),
            ("turn on dark mode", set("look.theme", json!("dark"))),
            ("open the memory page", Some(Order::Page("memory"))),
            ("show me your settings", Some(Order::Page("settings"))),
            ("open space command's voice settings", Some(Order::Page("settings/voice"))),
            ("hide the spaceship", Some(Order::Character(false))),
            ("bring the spaceship back", Some(Order::Character(true))),
            ("hide yourself", Some(Order::Character(false))),
            ("use Claude Code with Haiku as the brain", brain("claude-code", Some("haiku"))),
            ("use cloud code with haiku as your brain", brain("claude-code", Some("haiku"))),
            ("add my local AI qwen3.5 9b", brain("llama-cpp", Some("qwen3.5-9b"))),
            ("add local AI Ollama as the brain", brain("ollama", None)),
            ("add my local AI", brain("ollama", None)),
            ("switch the brain to Codex", brain("codex", None)),
            (
                "use gemma to see pictures",
                Some(Order::UseAi { id: "ollama".into(), model: Some("gemma3:12b".into()), role: "vision" }),
            ),
            ("remove the AI Ollama", Some(Order::RemoveAi("ollama".into()))),
            ("turn captions off", set("overlay.replies", json!(false))),
            ("turn the captions on", set("overlay.replies", json!(true))),
            ("speak slower", set("voice.speed", json!(0.8))),
            ("speak a bit faster", set("voice.speed", json!(1.2))),
            ("speak louder", set("voice.volume", json!(0.9))),
            ("make the captions bigger", set("overlay.text_size", json!(27.0))),
            ("make the spaceship smaller", set("overlay.character_size", json!(48.0))),
            ("make the glow blue", set("overlay.glow_color", json!("#3B82F6"))),
            ("set the text size to 20", set("overlay.text_size", json!(20.0))),
            ("delete the morning routine", Some(Order::DeleteRoutine("Morning".into()))),
        ] {
            assert_eq!(one(text), want, "{text}");
        }
    }

    #[test]
    fn several_in_one_order_and_the_rest_goes_on() {
        let dark = Order::Set("look.theme", json!("dark"));
        let quiet = Order::Set("overlay.replies", json!(false));
        let no_glow = Order::Set("overlay.glow", json!(false));
        assert_eq!(
            all("switch to dark theme, hide the spaceship and turn captions off"),
            Some((vec![dark.clone(), Order::Character(false), quiet.clone()], String::new()))
        );
        assert_eq!(all("turn off captions and the glow"), Some((vec![quiet.clone(), no_glow.clone()], String::new())));
        assert_eq!(all("turn captions and the glow off"), Some((vec![quiet, no_glow], String::new())));
        assert_eq!(all("open Notepad and switch to dark theme"), Some((vec![dark.clone()], "open Notepad".into())));
        assert_eq!(all("switch to dark theme and tell Ann I'm late"), Some((vec![dark], "tell Ann I'm late".into())));
    }

    /// Orders for the PC, a window, a page or a person are never taken for ours.
    #[test]
    fn other_orders_are_left_alone() {
        for t in [
            "turn the volume up",
            "mute",
            "louder",
            "make the text in word bigger",
            "make it bigger",
            "turn on the light",
            "open settings",
            "open privacy settings",
            "open the home page",
            "open history",
            "open memory",
            "show the memory usage",
            "turn off notifications",
            "switch to Claude Code",
            "make a brain diagram",
            "add AI to the title of my presentation",
            "search for the best local AI",
            "type hello and switch to dark theme",
            "tell Ann to hide the spaceship",
            "write \"switch to dark theme\" in Notepad",
            "is dark mode on?",
            "don't turn captions off",
            "switch to light mode in Chrome",
            "hide the spaceship in the picture",
            "turn on full access",
            "raise my daily limit to $5",
            "open Discord and message N1E6 happy new year",
            "remove the background from this photo",
            "go faster",
        ] {
            assert_eq!(all(t), None, "{t}");
        }
    }

    #[test]
    fn an_ai_that_is_not_there_is_said_in_one_sentence() {
        let (o, _) = read("use Mistral as the brain", &now(), &ais(), &[]).unwrap();
        assert_eq!(o, [Err("I did not find that AI on this PC. You have: Claude Code, Codex, Ollama, llama.cpp.".into())]);
    }

    #[derive(Default)]
    struct Fake(Mutex<Vec<Order>>);
    #[async_trait::async_trait]
    impl Own for Fake {
        async fn ais(&self) -> Vec<Ai> {
            ais()
        }
        async fn routines(&self) -> Vec<String> {
            vec![]
        }
        async fn act(&self, o: &Order) -> Result<String, String> {
            self.0.lock().unwrap().push(o.clone());
            Ok("Done.".into())
        }
    }

    #[tokio::test]
    async fn only_the_person_changes_more_than_looks() {
        let f = Fake::default();
        assert_eq!(hear(&f, "use Codex as the brain", &now(), Origin::Agent).await, None);
        let no = hear(&f, "switch to dark theme", &now(), Origin::Agent).await.unwrap();
        assert!(!no.ok && no.said.contains("Only you"), "{no:?}");
        assert!(f.0.lock().unwrap().is_empty());
        let yes = hear(&f, "use Codex as the brain", &now(), Origin::Person).await.unwrap();
        assert_eq!(yes, Heard { said: "Done.".into(), ok: true, rest: String::new() });
        assert_eq!(f.0.lock().unwrap().len(), 1);
    }

    /// What code cannot read, a small AI only has to pick; an AI nobody named and the other value are not in its list.
    #[tokio::test]
    async fn the_ai_only_picks_from_the_list() {
        let f = Fake::default();
        let (req, picks) =
            question(&f, "the little spaceship is in my way, and your theme hurts my eyes at night", &now()).await.unwrap();
        assert!(req.system.contains("\nlook theme: dark\n") && !req.system.contains("brain: Codex"), "{}", req.system);
        assert!(req.system.contains(&crate::instructions::text()), "every AI call carries them");
        assert!(req.system.len() < 6000, "{}", req.system.len());
        let done = picks.done(&f, r#"{"pick": ["hide the spaceship", "look theme: dark", "format the disk"]}"#).await.unwrap();
        assert_eq!((done.ok, done.said.as_str()), (true, "Done. Done."));
        assert_eq!(*f.0.lock().unwrap(), [Order::Character(false), Order::Set("look.theme", json!("dark"))]);
        let (_, picks) = question(&f, "let cloud code be the brain from today", &now()).await.unwrap();
        assert!(picks.0.iter().any(|p| p.0 == "brain: Claude Code") && !picks.0.iter().any(|p| p.0.contains("Codex")));
        assert_eq!(picks.done(&f, r#"{"pick": []}"#).await, None);
        for other in ["open Notepad", "don't touch the theme", "what is a spaceship?", "write hello in the captions box"] {
            assert!(question(&f, other, &now()).await.is_none(), "{other}");
        }
    }
}
