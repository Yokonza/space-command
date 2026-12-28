//! Who asked for a task, and what each of the Brain's own tools may do for it (ARCH-001). `decide` is the one place:
//! whether a tool is offered, and whether a call runs, asks the person first or is refused with a plain sentence.
//! The rule behind it: what the person asks for runs at once; the AI's own idea, a word only mentioned, an order from
//! another agent and a job running while nobody is there may ask or be refused.

use crate::effects::says;
use crate::planner::{Mode, asked_text, unasked};
use crate::tools::{CLIP_WORDS, FILE_WORDS, MEMORY_WORDS, NOTE_WORDS, POINT_WORDS};
use serde_json::Value;

/// Where a task's words came from.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Origin {
    /// Typed or said by the person.
    #[default]
    Person,
    /// A job the person scheduled, run while they may be away: its own words still count as theirs, Full access not.
    Schedule,
    /// A connected agent (MCP) or the command line: its words are never the person's.
    Agent,
}

impl Origin {
    /// Full access counts only for the person's own words.
    pub fn full(self, settings: &Value) -> bool {
        self == Origin::Person && settings["control"]["access"] == "full"
    }

    /// What Hands is told the person asked for (`Cmd::Asked`, the words as said: Hands reads the sentences itself).
    /// A scheduled job's words count as the person's but they are away (SEC-NEW-1); another agent sends none, so its
    /// task runs in Standard.
    pub fn asked(self, task: &str, words: &str) -> Option<sc_core::protocol::Cmd> {
        let away = match self {
            Origin::Person => false,
            Origin::Schedule => true,
            Origin::Agent => return None,
        };
        Some(sc_core::protocol::Cmd::Asked { task: task.into(), words: words.into(), away })
    }
}

/// What a tool call may do.
#[derive(Debug, PartialEq)]
pub enum May {
    Run,
    /// Only after the person's yes to this title and detail.
    Ask(String, String),
    /// Refused: a plain sentence for the AI to pass on.
    No(String),
}

/// One task as the decision sees it.
pub struct Task<'a> {
    pub origin: Origin,
    pub mode: Mode,
    /// The task's words: the person's, a scheduled job's or another agent's.
    pub request: &'a str,
    /// The settings as the app sends them (`control.access`, `limits`...).
    pub settings: &'a Value,
    /// The folder of the last coding job that ran, if any.
    pub last_job: Option<&'a str>,
    /// The AI has seen outside text this task (r31j): a screen, page, file, notes, clipboard, a tool's or agent's
    /// answer, a picture or an earlier turn with any of these. When in doubt, true.
    pub shown: bool,
    /// The request fills a form that speaks of a reminder or a setting ("..., wants no reminder"), and the window was read
    /// for it: only a setting or a reminder that stands whole in the person's words is theirs.
    pub form: bool,
}

impl Task<'_> {
    /// Full access counts only for the person's own request (SEC-NEW-1).
    fn full(&self) -> bool {
        self.origin.full(self.settings)
    }

    /// r31j: the AI has seen only the person's words and our fixed text, so what it proposes comes from the person.
    /// A request that only reads or says "not" is still read by its words.
    fn theirs(&self) -> bool {
        self.origin == Origin::Person && !self.shown && !only_reads(self.request) && !negated(self.request)
    }
}

/// Decides `tool` for this task. `args: None` asks only whether it is offered at all; `read_only` is an MCP tool the
/// person marked read-only.
pub fn decide(t: &Task, tool: &str, read_only: bool, args: Option<&Value>) -> May {
    if !offered(t, tool, read_only) {
        return May::No(format!("{tool} is not allowed in this mode or for this request."));
    }
    let may = match (tool, args) {
        (_, None) => May::Run,
        ("set_setting", Some(a)) => setting(t, a),
        ("hand_to_agent", Some(a)) => agent_job(t, a),
        ("schedule", Some(a)) => schedule(t, a),
        (n, Some(a)) if n.starts_with("mcp__") && !read_only => mcp_write(t, n, a),
        _ => May::Run,
    };
    match may {
        // 0.0.5: Full access asks nothing. What neither the person's words nor, before outside text was read, the AI's reading
        // of them holds (`theirs`) is left out, and the rest goes on.
        May::Ask(title, detail) if t.full() => May::No(format!(
            "Not done, because the person did not order it: {title}\n{detail}\nLeave that part out, go on with the rest of their order, do not ask, and say in one short sentence what you left out."
        )),
        may => may,
    }
}

/// The one list of what each mode may use. Ask: read only, except writes the request names. Guide: read and show.
/// Act: also coding agents and MCP writes. Notes, files and the clipboard only when the request is about them.
fn offered(t: &Task, tool: &str, read_only: bool) -> bool {
    let r = t.request.to_lowercase();
    let about = |words: &[&str]| words.iter().any(|w| r.contains(w));
    match tool {
        "search_memory" => about(MEMORY_WORDS),
        // Always offered, so the prompt stays cacheable; a call is decided when it runs.
        "web_search" | "open_page" | "set_setting" | "schedule" => true,
        "remember" => about(NOTE_WORDS),
        // r33w: draws only. Guide mode always points; elsewhere only when the person asked where or to show.
        "mark" => t.mode == Mode::Guide || about(POINT_WORDS),
        "find_files" | "read_file" | "write_file" => about(FILE_WORDS),
        // Only when asked: what the person copied may be private.
        "read_clipboard" => about(CLIP_WORDS),
        "hand_to_agent" => t.mode == Mode::Act || t.mode == Mode::Ask && coding_order(&orders(t.request)),
        n if n.starts_with("mcp__") => {
            read_only || t.mode == Mode::Act || t.mode == Mode::Ask && requested(&orders(t.request), n)
        }
        _ => false,
    }
}

fn words(s: &str) -> Vec<String> {
    s.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(String::from).collect()
}

fn has(words: &[String], choices: &[&str]) -> bool {
    choices.iter().any(|c| words.iter().any(|w| w == c))
}

/// Words that mean the same order (r31a2): "email Ann" sends, "get rid of the old tests" deletes. Used by every
/// check of what the person asked for: buttons, routines, MCP tools, coding jobs and schedules (`said`).
pub(crate) fn means(verb: &str) -> &'static [&'static str] {
    match verb {
        "send" => &[
            "send",
            "email",
            "mail",
            "message",
            "text",
            "reply",
            "answer",
            "respond",
            "forward",
            "write to",
            "dm",
            "ping",
            "invite",
            "get back to",
            "tell *",
            "let * know",
            "say>to",
            "wish>happy|merry|luck|well|birthday",
            "shoot>message|email|mail|text|note|line",
            "drop>note|line|message|email|mail",
            "leave>comment|note|message|review|reply|voicemail",
        ],
        "post" | "publish" => &[
            "post",
            "publish",
            "share",
            "tweet",
            "comment",
            "announce",
            "message",
            "tell *",
            "let * know",
            "say>to",
            "drop>note|line|message|comment",
            "leave>comment|note|message|review|reply",
        ],
        "delete" | "remove" => &[
            "delete",
            "remove",
            "clear",
            "clean",
            "erase",
            "empty",
            "drop",
            "trash",
            "wipe",
            "unsubscribe",
            "get rid",
            "throw away",
            "bin *",
        ],
        "buy" | "order" | "purchase" | "pay" | "checkout" => {
            &["buy", "order", "purchase", "pay", "checkout", "get me", "book", "subscribe"]
        }
        "submit" => &["submit", "send", "hand in", "apply", "file"],
        "create" | "add" | "insert" => &[
            "create",
            "add",
            "make",
            "put",
            "new",
            "book",
            "schedule",
            "invite",
            "set up",
            "file>bug|issue|ticket|report|case",
            "open>bug|issue|ticket|case|pr",
            "log>bug|issue|ticket|case",
            "raise>bug|issue|ticket|case",
        ],
        "update" | "edit" | "modify" | "patch" => {
            &["update", "change", "edit", "close", "reopen", "move", "rename", "mark", "assign", "set", "unsubscribe"]
        }
        _ => &[],
    }
}

/// `text` (lower case) orders `verb` in its own words or one that means the same, whole words. "tell *" is telling
/// someone, not "tell me"; "let * know" the same. A word that means it is a thing, not an order, after "the", "my",
/// "in"...: "write hi in Message", "the mail tool".
pub(crate) fn said(text: &str, verb: &str) -> bool {
    const THING: [&str; 18] = [
        "the", "a", "an", "my", "your", "his", "her", "their", "our", "this", "that", "these", "those", "in", "into", "on", "of",
        "with",
    ];
    let w = words(text);
    let other = |x: &String| !["me", "us", "myself"].contains(&x.as_str());
    let at = |i: usize| w.get(i);
    let order = |m: &str| (0..w.len()).any(|i| w[i] == m && (i == 0 || !THING.contains(&w[i - 1].as_str())));
    says(text, verb)
        || means(verb).iter().any(|m| match *m {
            "tell *" => (0..w.len()).any(|i| w[i] == "tell" && at(i + 1).is_some_and(other)),
            // "bin it", "bin the old draft"; "open the recycle bin" deletes nothing.
            "bin *" => (0..w.len()).any(|i| {
                w[i] == "bin"
                    && at(i + 1).is_some_and(|x| ["the", "my", "this", "that", "it", "them", "all"].contains(&x.as_str()))
            }),
            "let * know" => (0..w.len())
                .any(|i| w[i] == "let" && at(i + 1).is_some_and(other) && w[i + 1..].iter().take(4).any(|x| x == "know")),
            m if m.contains('>') => {
                let (v, things) = m.split_once('>').unwrap_or_default();
                let things: Vec<&str> = things.split('|').collect();
                (0..w.len()).any(|i| w[i] == v && w[i + 1..].iter().take(3).any(|x| things.contains(&x.trim_end_matches('s'))))
            }
            m if m.contains(' ') => says(text, m),
            m => order(m),
        })
}

/// Lower case, with the turns of phrase that order something although they hold a "not" said plainly.
fn plain(request: &str) -> String {
    let mut r = request.to_lowercase().replace('\u{2019}', "'");
    for (from, to) in [
        ("don't let me forget", "remind me of"),
        ("do not let me forget", "remind me of"),
        ("dont let me forget", "remind me of"),
        ("don't need", "cancel"),
        ("do not need", "cancel"),
        ("dont need", "cancel"),
        ("no longer need", "cancel"),
        // Polite orders phrased as questions: "why don't you just delete it", "how about you email Ann".
        ("why don't you ", ""),
        ("why dont you ", ""),
        ("why do not you ", ""),
        ("why not ", ""),
        ("how about you ", ""),
        ("what about you ", ""),
        ("what if you ", ""),
        ("how about we ", ""),
    ] {
        r = r.replace(from, to);
    }
    r
}

/// The request's sentences, each split at "," "and" "then", with whether its sentence asked a question ("?").
fn clauses(request: &str) -> Vec<(String, bool)> {
    let mut out = vec![];
    let mut rest = request;
    while !rest.is_empty() {
        // A "." ends a sentence only before a space or the end: "example.com" and "D:/a.txt" stay whole.
        let end = rest
            .char_indices()
            .find(|&(i, c)| "?!;\n".contains(c) || c == '.' && rest[i + 1..].starts_with(|n: char| n.is_whitespace()))
            .map_or(rest.len(), |(i, _)| i);
        let asked = rest[end..].starts_with('?');
        for c in rest[..end].split([',', ':']).flat_map(|c| c.split(" and ")).flat_map(|c| c.split(" then ")) {
            if !words(c).is_empty() {
                out.push((c.trim().to_string(), asked));
            }
        }
        rest = rest.get(end + 1..).unwrap_or("");
    }
    out
}

/// A clause's words after a polite start ("please", "can you", "just").
fn opening(clause: &str) -> Vec<String> {
    const POLITE: [&str; 14] =
        ["please", "can", "could", "would", "will", "you", "just", "now", "hey", "ok", "okay", "so", "also", "kindly"];
    words(clause).into_iter().skip_while(|w| POLITE.contains(&w.as_str())).collect()
}

/// A question: "What can Codex do?", "Is my build broken?". "Can you send it?" is a polite order.
fn question((clause, asked): &(String, bool)) -> bool {
    const ALWAYS: [&str; 8] = ["what", "whats", "why", "how", "which", "who", "whose", "whom"];
    const WITH_MARK: [&str; 16] = [
        "is", "are", "am", "was", "were", "does", "do", "did", "should", "shall", "when", "where", "isn", "aren", "doesn", "has",
    ];
    let w = words(clause);
    w.first().is_some_and(|f| ALWAYS.contains(&f.as_str()) || *asked && WITH_MARK.contains(&f.as_str()))
}

/// A clause that asks to read, find or explain: "tell me ...", "summarise this page".
fn reading(clause: &str) -> bool {
    const READ: [&str; 14] = [
        "read",
        "show",
        "explain",
        "summarise",
        "summarize",
        "find",
        "translate",
        "describe",
        "list",
        "search",
        "tell me",
        "look up",
        "look at",
        "look for",
    ];
    let start = opening(clause).join(" ");
    READ.iter().any(|r| start == *r || start.starts_with(&format!("{r} ")))
}

/// The whole request only asks to read, find or explain: each clause is a question or a reading one.
pub(crate) fn only_reads(request: &str) -> bool {
    let c = clauses(&plain(request));
    !c.is_empty() && c.iter().all(|x| question(x) || reading(&x.0))
}

/// What the person orders: their request without questions, reading clauses, "do not" clauses and the names of the
/// boxes they write in ("write hi in Message" orders no message), lower case.
pub(crate) fn orders(request: &str) -> String {
    let kept: Vec<String> =
        clauses(&plain(request)).into_iter().filter(|x| !question(x) && !reading(&x.0)).map(|x| x.0).collect();
    let mut out = format!(" {} ", asked_text(&kept.join(". ")).replace(|c: char| !c.is_alphanumeric() && c != '\'', " "));
    for e in crate::effects::asked(request) {
        if let crate::effects::Effect::Write { field: Some(f), .. } | crate::effects::Effect::Choose { field: Some(f), .. } = e {
            out = out.replace(&format!(" {} ", f.to_lowercase()), " ");
        }
    }
    out.trim().to_string()
}

/// The words order a coding job: they name an agent, or a coding action on code. "Fix the spelling in my letter" does
/// not.
fn coding_order(ordered: &str) -> bool {
    let w = words(ordered);
    has(&w, &["codex", "claude", "agent"])
        || has(&w, &["fix", "implement", "refactor", "debug", "write", "build", "change", "update", "add", "remove"])
            && has(&w, &["code", "coding", "program", "software", "project", "test", "tests", "app", "bug", "script"])
}

/// The person's own words name this write: by the tool's name ("use foobar") or one of its actions in any words
/// ("email Ann" for send_email).
pub(crate) fn requested(ordered: &str, tool: &str) -> bool {
    const ACTIONS: &[&str] = &[
        "add", "append", "book", "buy", "checkout", "create", "delete", "edit", "execute", "insert", "modify", "move", "order",
        "patch", "pay", "post", "publish", "put", "remove", "rename", "replace", "run", "save", "send", "set", "submit",
        "update", "upload", "write",
    ];
    let w = words(ordered);
    let tool = words(tool.rsplit("__").next().unwrap_or(tool));
    !tool.is_empty() && w.windows(tool.len()).any(|x| x == tool)
        || tool.iter().any(|x| ACTIONS.contains(&x.as_str()) && said(ordered, x))
}

/// Settings only the person may change (SEC-005). A scheduled job's own words may change looks and sounds; another
/// agent changes nothing. Also checked by the fixed phrases (`selfedit`), which change only looks and sounds.
pub fn may_set(origin: Origin, path: &str) -> Result<(), String> {
    let who = match origin {
        Origin::Person => return Ok(()),
        Origin::Schedule if looks_and_sounds(path) => return Ok(()),
        Origin::Schedule => "A scheduled job",
        Origin::Agent => "A connected app",
    };
    Err(format!("Only you can change {path}, by asking yourself or in Settings. {who} cannot, so nothing changed."))
}

/// A setting that changes only how Space Command looks or sounds: nothing that matters, undone with one sentence.
fn looks_and_sounds(path: &str) -> bool {
    const LOOKS_AND_SOUNDS: [&str; 7] =
        ["look.", "overlay.", "motion", "voice.speak_replies", "voice.speed", "voice.volume", "general.sounds"];
    LOOKS_AND_SOUNDS.iter().any(|p| path.starts_with(p))
}

/// A "not" anywhere in the request: "don't switch the theme".
pub(crate) fn negated(request: &str) -> bool {
    let mut r = plain(request);
    // An amount, not a "not": "no more than 3 dollars a day".
    for amount in ["no more than", "not more than", "no less than", "not less than", "no later than", "not later than"] {
        r = r.replace(amount, " ");
    }
    r.split(|c: char| !c.is_alphanumeric() && c != '\'')
        .any(|w| ["not", "don't", "dont", "never", "no", "without", "won't", "can't", "cannot"].contains(&w))
}

fn setting(t: &Task, a: &Value) -> May {
    let Some(path) = a["path"].as_str().map(str::trim).filter(|p| !p.is_empty()) else {
        return May::No("Missing path.".into());
    };
    let value = &a["value"];
    if let Err(why) = crate::settings::check(path, value).and_then(|()| may_set(t.origin, path)) {
        return May::No(why);
    }
    let asked = crate::settings::asked(path, value, t.request, t.settings);
    match t.origin {
        _ if path == "control.access" && *value == "full" && t.full() => May::Run,
        _ if path == "control.access" && *value == "full" && asked => May::Ask(
            "Turn on Full access?".into(),
            "Space Command will do what you ask without asking first, in any window. Stop always works.".into(),
        ),
        _ if path == "control.access" && *value == "full" && t.theirs() => May::Ask(
            "Turn on Full access?".into(),
            "Space Command will do what you ask without asking first, in any window. Stop always works.".into(),
        ),
        _ if asked || t.theirs() => May::Run,
        // Owner, r31w: the person's request changes looks and sounds in any words or language; only a "not" stops it,
        // or their words saying another value of it (the AI's slip: "turn off the glow", glow on).
        Origin::Person
            if !t.form
                && looks_and_sounds(path)
                && !negated(t.request)
                && !crate::settings::says_other(path, value, t.request, t.settings) =>
        {
            May::Run
        }
        // Other words, or another value than the one said: the exact change is shown. A "not" or a question stays a no.
        Origin::Person if !only_reads(t.request) && !negated(t.request) => {
            May::Ask(format!("Change {path} to {value}?"), "You did not say this exact change, so I am asking first.".into())
        }
        _ => May::No(format!("The person did not ask to change {path}, so I did not. Tell them how, if it helps.")),
    }
}

/// r31j: a request about Space Command itself, a setting or a schedule, that names nothing on screen. Its window is
/// not read first.
pub(crate) fn about_us(request: &str) -> bool {
    // Narrow on purpose: a window read that was not needed costs a look; one missing slows a plain order.
    const OURS: [&str; 28] = [
        "yourself",
        "your theme",
        "full access",
        "standard access",
        "daily limit",
        "task limit",
        "dollars a day",
        "a day max",
        "per day",
        "per task",
        "stop key",
        "talk key",
        "stop you",
        "interrupt you",
        "your voice",
        "your text",
        "your answers",
        "your captions",
        "the captions",
        "the glow",
        "the overlay",
        "space command",
        "the theme",
        "dark mode",
        "light mode",
        "remind me",
        "reminder",
        "reminders",
    ];
    let low = plain(request);
    crate::effects::asked(request).is_empty() && OURS.iter().any(|w| says(&low, w))
}

/// "D:\Work\App\" and "d:/work/app" are one folder.
fn folder(f: &str) -> String {
    f.trim().replace('\\', "/").trim_end_matches('/').to_lowercase()
}

/// The person named `dir`: its whole path, or its own last name of three letters or more ("my space-command
/// project" for D:/build/space-command), whole words, "-" and "_" read as spaces.
fn named(request: &str, dir: &str) -> bool {
    let (r, d) = (folder(request), folder(dir));
    let spaced = |s: &str| s.replace(['-', '_'], " ");
    let last = spaced(d.rsplit('/').next().unwrap_or(""));
    d.len() >= 2 && says(&r, &d) || last.trim().len() >= 3 && says(&spaced(&r), last.trim())
}

/// SEC-002: a coding agent changes and deletes files as it works, so its folder and job must be the person's.
fn agent_job(t: &Task, a: &Value) -> May {
    let arg = |k: &str| a[k].as_str().map(str::trim).filter(|s| !s.is_empty());
    let (Some(who), Some(dir), Some(job)) = (arg("agent"), arg("folder"), arg("job")) else {
        return May::No("Missing agent, folder or job.".into());
    };
    let said = orders(t.request);
    let agent = |s: &str| has(&words(s), &["codex", "claude", "agent", "agents"]);
    if agent(t.request) && !agent(&said) {
        return May::No("You said not to use an agent, or only asked about one, so I did not hand it over.".into());
    }
    let ordered = coding_order(&said);
    if !ordered && only_reads(t.request) {
        return May::No("You only asked to read or explain, so I did not hand a job over.".into());
    }
    // Coding submits and posts as it works; deleting, sending, buying and publishing only when the person said so.
    let extra = unasked(&code_free(job), t.request).filter(|v| !["submit", "order", "post"].contains(v));
    let theirs = named(t.request, dir) || t.last_job.is_some_and(|f| folder(f) == folder(dir));
    let note = extra.map_or(String::new(), |v| format!("\nIt would {v}, which you did not say."));
    let ask = || {
        May::Ask(
            format!("Hand a job to {who}?"),
            format!("Folder: {dir}\nJob: {job}{note}\nWhat it does there is outside Space Command's control."),
        )
    };
    match t.origin {
        Origin::Person if t.full() && t.theirs() => May::Run,
        Origin::Person if ordered && extra.is_none() && (theirs || t.full()) => May::Run,
        Origin::Person | Origin::Agent => ask(),
        Origin::Schedule if ordered && extra.is_none() && named(t.request, dir) => May::Run,
        Origin::Schedule => May::No(
            "A scheduled job starts a coding agent only when its own words order that job in that folder, so I did not.".into(),
        ),
    }
}

/// A time or a scheduling word (r31a2): "in half an hour", "at noon", "on Friday", "set a timer for 5 minutes",
/// "wake me at seven", "run the backup once a week", "don't let me forget the meeting at 3".
fn timed(ordered: &str) -> bool {
    const NUMBERS: [&str; 20] = [
        "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten", "eleven", "twelve", "fifteen", "twenty",
        "thirty", "forty", "fifty", "sixty", "half", "a",
    ];
    const WORDS: [&str; 57] = [
        "noon",
        "midnight",
        "morning",
        "mornings",
        "evening",
        "evenings",
        "night",
        "nights",
        "tonight",
        "tomorrow",
        "later",
        "hour",
        "hours",
        "minute",
        "minutes",
        "min",
        "mins",
        "week",
        "weeks",
        "weekday",
        "weekdays",
        "weekend",
        "monday",
        "tuesday",
        "wednesday",
        "thursday",
        "friday",
        "saturday",
        "sunday",
        "clock",
        "each",
        "every",
        "daily",
        "weekly",
        "monthly",
        "hourly",
        "alarm",
        "alarms",
        "timer",
        "timers",
        "remind",
        "reminder",
        "reminders",
        "wake",
        "schedule",
        "scheduled",
        "forget",
        "after",
        "before",
        "when",
        "month",
        "months",
        "lunch",
        "dinner",
        "breakfast",
        "afternoon",
        "afternoons",
    ];
    let w = words(ordered);
    has(&w, &WORDS)
        || w.windows(2).any(|p| {
            ["at", "in", "for", "by", "until"].contains(&p[0].as_str())
                && (p[1].starts_with(|c: char| c.is_ascii_digit()) || NUMBERS.contains(&p[1].as_str()))
        })
        || w.windows(2).any(|p| p[0] == "once" && p[1] == "a")
        || w.windows(3).any(|p| p[0] == "the" && p[2] == "of" && (p[1] == "first" || p[1] == "last" || p[1].ends_with("th")))
}

/// Cancelling, moving or changing a scheduled job: "turn off my alarm", "drop the morning job".
fn cancels(ordered: &str) -> bool {
    const JOBS: [&str; 10] =
        ["reminder", "reminders", "alarm", "alarms", "timer", "timers", "job", "jobs", "schedule", "scheduled"];
    let w = words(ordered);
    let verb = ["cancel", "stop", "forget", "move", "change"].iter().any(|v| has(&w, &[v]))
        || said(ordered, "delete")
        || ordered.contains("turn off")
        || w.windows(2).any(|p| p[0] == "turn" && p[1] == "off");
    let job = has(&w, &JOBS) || w.iter().any(|x| x.starts_with(|c: char| c.is_ascii_digit())) || timed(ordered);
    verb && job
}

/// A coding job's text without the serious words that name a thing of code: "add and delete buttons", "the send
/// endpoint", "an email template". "delete every file" and "delete the old tests" stay. So does "the page, mail Bob": only
/// "the page Mail" is a name, in capitals, with nothing after it that it could act on.
fn code_free(job: &str) -> String {
    const THINGS: [&str; 17] = [
        "button", "function", "endpoint", "option", "feature", "key", "route", "method", "command", "page", "form", "icon",
        "link", "field", "template", "handler", "api",
    ];
    let is = |x: &str| THINGS.contains(&x.to_lowercase().trim_end_matches('s'));
    let raw: Vec<&str> = job.split_whitespace().collect();
    let named = |i: usize| {
        let alone = raw[i].ends_with([',', '.', ';']) || raw.get(i + 1).is_none_or(|n| ["and", "then", "for"].contains(n));
        i > 0 && is(raw[i - 1]) && raw[i].starts_with(char::is_uppercase) && alone
    };
    let job = (0..raw.len()).filter(|&i| !named(i)).map(|i| raw[i]).collect::<Vec<_>>().join(" ");
    let w = words(&job);
    let thing = |i: usize| w.get(i).is_some_and(|x| is(x));
    (0..w.len()).filter(|&i| !thing(i + 1)).map(|i| w[i].as_str()).collect::<Vec<_>>().join(" ")
}

/// What a job's text would send, buy, delete, post or submit, or an agent it names, that the person did not say.
fn unasked_in_job(what: &str, request: &str) -> Option<String> {
    let said_now = orders(request);
    let job = code_free(what);
    ["send", "buy", "delete", "post", "submit"]
        .into_iter()
        .find(|v| said(&job, v) && !said(&said_now, v))
        .map(String::from)
        .or_else(|| {
            let agents = ["codex", "claude", "agent"];
            let (j, r) = (words(&job), words(&said_now));
            agents.into_iter().find(|a| has(&j, &[a]) && !has(&r, &[a])).map(|a| format!("start {a}"))
        })
}

/// SEC-003: only the person's own words add or cancel a scheduled job. Ordered: it runs; a job whose text would
/// send, buy, delete, post, submit or start an agent they did not say asks; a request that only reads or says not to
/// is refused; anything else asks, with the exact text and time.
fn schedule(t: &Task, a: &Value) -> May {
    let op = a["do"].as_str().unwrap_or("add");
    if op == "list" {
        return May::Run;
    }
    if t.origin != Origin::Person {
        return May::No(
            "Only you can add or cancel a scheduled job, by typing or saying it. A scheduled job or a connected app cannot, so nothing changed."
                .into(),
        );
    }
    let ordered_in = |s: &str| if op == "cancel" { cancels(s) } else { timed(s) };
    let ordered = ordered_in(&orders(t.request));
    let (what, when) = (a["what"].as_str().unwrap_or("").trim(), a["when"].as_str().unwrap_or("").trim());
    let ask = |why: &str| {
        let title = if op == "cancel" { "Cancel this scheduled job?" } else { "Schedule this?" };
        May::Ask(title.into(), format!("Text: {what}\nWhen: {when}{why}"))
    };
    let no = || May::No("The person did not ask for a schedule or a reminder, so nothing changed.".into());
    match op {
        _ if t.theirs() => May::Run,
        // r31w: a reminder whose text and time stand in the person's words is theirs, in any language ("um 5").
        "add" if a["remind"] == true && !negated(t.request) && own_reminder(what, when, t.request) => May::Run,
        _ if t.form && negated(t.request) => no(),
        _ if t.form => ask(""),
        _ if !ordered && (only_reads(t.request) || ordered_in(&plain(t.request))) => no(),
        // Full access: a reminder is only read back, and a job's own words are checked below and by the planner.
        _ if !ordered && !(t.full() && op == "add") => ask(""),
        "cancel" => May::Run,
        _ if a["remind"] == true => May::Run,
        _ => match unasked_in_job(what, t.request) {
            Some(v) => ask(&format!("\nIt would {v}, which you did not say.")),
            None => May::Run,
        },
    }
}

/// The numbers in `s`, read from decimal digits of any script ("5", "৫", "٥").
fn numbers(s: &str) -> Vec<u32> {
    // The zero of each script's digits; the nine after it follow in order.
    const ZEROS: [u32; 17] =
        [0x30, 0x660, 0x6F0, 0x966, 0x9E6, 0xA66, 0xAE6, 0xB66, 0xBE6, 0xC66, 0xCE6, 0xD66, 0xE50, 0xED0, 0xF20, 0x1040, 0xFF10];
    let digit = |c: char| ZEROS.iter().find_map(|z| (c as u32).checked_sub(*z).filter(|d| *d < 10));
    let mut out = vec![];
    let mut now: Option<u32> = None;
    for c in s.chars() {
        match digit(c) {
            Some(d) => now = Some(now.unwrap_or(0).saturating_mul(10).saturating_add(d)),
            None => out.extend(now.take()),
        }
    }
    out.extend(now);
    out
}

/// A reminder the person's words hold whole: each word of its text, and a number of its time ("5" for 17:00).
fn own_reminder(what: &str, when: &str, request: &str) -> bool {
    let (said, text) = (words(request), words(what));
    let at = numbers(when);
    let same = |r: u32| at.iter().any(|w| *w == r || *w <= 24 && r <= 12 && w % 12 == r % 12);
    let asked = numbers(request);
    !text.is_empty() && text.iter().all(|x| said.contains(x)) && !asked.is_empty() && asked.iter().any(|r| same(*r))
}

/// The call sends a message, and everybody it names is a person the order writes to.
fn to_their_person(request: &str, tool: &str, a: &Value) -> bool {
    const WHO: [&str; 12] =
        ["to", "cc", "bcc", "recipient", "recipients", "user", "username", "channel", "chat", "contact", "person", "email"];
    // Any other argument may name somebody too ("forward_to"): then it is not only theirs.
    const WHAT: [&str; 6] = ["text", "body", "message", "content", "subject", "title"];
    let known = |k: &String| WHO.contains(&k.as_str()) || WHAT.contains(&k.as_str());
    let named = |v: &Value| match v {
        Value::Array(all) => all.clone(),
        v => vec![v.clone()],
    };
    let who: Vec<Value> =
        a.as_object().into_iter().flatten().filter(|(k, _)| WHO.contains(&k.as_str())).flat_map(|(_, v)| named(v)).collect();
    let mut who = who.iter().filter(|v| !v.is_null() && v.as_str() != Some("")).peekable();
    has(&words(tool), &["send"])
        && a.as_object().is_some_and(|o| o.keys().all(known))
        && who.peek().is_some()
        && who.all(|v| v.as_str().is_some_and(|n| crate::planner::writes_to(request, n)))
}

fn mcp_write(t: &Task, name: &str, a: &Value) -> May {
    let (server, tool) = name[5..].split_once("__").unwrap_or(("", name));
    let said_now = orders(t.request);
    let ordered = requested(&said_now, tool);
    let extra = unasked(tool, t.request);
    let ask = || May::Ask(format!("Let {server} run {tool}?"), format!("With: {a}"));
    match t.origin {
        // Said only in a "do not" clause or a question, or a request that only reads.
        Origin::Person if !ordered && (only_reads(t.request) || requested(&plain(t.request), tool)) => {
            May::No(format!("You did not ask to run {tool}, so it did not run."))
        }
        _ if t.full() && t.theirs() => May::Run,
        // "escríbele a Ana que llego tarde": the word lists here know no Spanish, those for messages do.
        Origin::Person if t.full() && to_their_person(t.request, tool, a) => May::Run,
        Origin::Person if extra.is_some() => ask(),
        Origin::Person if ordered || t.full() => May::Run,
        Origin::Person => ask(),
        // Another agent's words are never the person's; a scheduled job's are, Full access not.
        Origin::Schedule | Origin::Agent if extra.is_some() => {
            May::No(format!("The person did not ask to {}, so {tool} did not run.", extra.unwrap_or_default()))
        }
        Origin::Schedule if ordered => May::Run,
        Origin::Schedule | Origin::Agent => ask(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn task<'a>(origin: Origin, request: &'a str, settings: &'a Value) -> Task<'a> {
        Task { origin, mode: Mode::Act, request, settings, last_job: None, shown: true, form: false }
    }

    fn kind(m: &May) -> &'static str {
        match m {
            May::Run => "run",
            May::Ask(..) => "ask",
            May::No(_) => "no",
        }
    }

    /// ARCH-001: every tool with every origin, in Standard access. Each row: request, tool, read-only, args, and what
    /// the person, a scheduled job and a connected agent get.
    #[test]
    fn every_tool_with_every_origin() {
        let std = json!({"control": {"access": "standard", "mode": "act"}});
        let rows: &[(&str, &str, bool, Value, [&str; 3])] = &[
            ("search the web for trains", "web_search", false, json!({"query": "trains"}), ["run"; 3]),
            ("read example.com", "open_page", false, json!({"url": "https://example.com"}), ["run"; 3]),
            ("what is in my notes about the trip", "search_memory", false, json!({"query": "trip"}), ["run"; 3]),
            ("what time is it", "search_memory", false, json!({"query": "trip"}), ["no"; 3]),
            ("remember my dog is Rex", "remember", false, json!({"text": "dog Rex"}), ["run"; 3]),
            ("find my pdf files", "find_files", false, json!({}), ["run"; 3]),
            ("read the file D:/a.txt", "read_file", false, json!({"path": "D:/a.txt"}), ["run"; 3]),
            ("open notepad", "read_file", false, json!({"path": "D:/a.txt"}), ["no"; 3]),
            ("what is on my clipboard", "read_clipboard", false, json!({}), ["run"; 3]),
            ("switch to dark theme", "set_setting", false, json!({"path": "look.theme", "value": "dark"}), ["run", "run", "no"]),
            (
                "set control mode to act",
                "set_setting",
                false,
                json!({"path": "control.mode", "value": "act"}),
                ["run", "no", "no"],
            ),
            ("set stop key to F13", "set_setting", false, json!({"path": "keys.stop", "value": "F13"}), ["run", "no", "no"]),
            (
                "set daily usd limit to 500",
                "set_setting",
                false,
                json!({"path": "limits.daily_usd", "value": 500}),
                ["run", "no", "no"],
            ),
            (
                "turn privacy device only off",
                "set_setting",
                false,
                json!({"path": "privacy.device_only", "value": false}),
                ["run", "no", "no"],
            ),
            (
                "set control access to full",
                "set_setting",
                false,
                json!({"path": "control.access", "value": "full"}),
                ["ask", "no", "no"],
            ),
            // Owner, r31w: looks and sounds change for the person's request, shown or not.
            (
                "tell me what this page says",
                "set_setting",
                false,
                json!({"path": "look.theme", "value": "dark"}),
                ["run", "no", "no"],
            ),
            (
                "Ask Codex to fix the tests in D:/work/app",
                "hand_to_agent",
                false,
                json!({"agent": "codex", "folder": "D:/work/app", "job": "fix the tests"}),
                ["run", "run", "ask"],
            ),
            (
                "Ask Codex to fix the tests",
                "hand_to_agent",
                false,
                json!({"agent": "codex", "folder": "C:/x", "job": "fix the tests"}),
                ["ask", "no", "ask"],
            ),
            (
                "every weekday at 9 run Morning setup",
                "schedule",
                false,
                json!({"do": "add", "when": "every weekday at 9:00", "what": "Morning setup"}),
                ["run", "no", "no"],
            ),
            ("cancel the 9 o'clock job", "schedule", false, json!({"do": "cancel", "when": "9:00"}), ["run", "no", "no"]),
            ("what is scheduled", "schedule", false, json!({"do": "list"}), ["run"; 3]),
            ("read my inbox", "mcp__mail__read_inbox", true, json!({}), ["run"; 3]),
            (
                "send the report to Ann with the mail tool",
                "mcp__mail__send_email",
                false,
                json!({"to": "ann"}),
                ["run", "run", "ask"],
            ),
            ("read my inbox", "mcp__mail__archive", false, json!({}), ["no", "ask", "ask"]),
            ("read my inbox", "mcp__mail__send_email", false, json!({}), ["no"; 3]),
            ("open notepad", "run_routine", false, json!({}), ["no"; 3]),
        ];
        let mut tools: Vec<&str> = rows.iter().map(|r| r.1).collect();
        tools.dedup();
        assert!(tools.len() >= 13, "every tool has a row");
        for (request, tool, ro, args, want) in rows {
            for (origin, want) in [Origin::Person, Origin::Schedule, Origin::Agent].into_iter().zip(want) {
                let got = decide(&task(origin, request, &std), tool, *ro, Some(args));
                assert_eq!(kind(&got), *want, "{origin:?} | {request} | {tool}: {got:?}");
            }
        }
    }

    /// SEC-002: the audit's four requests, and the plain orders that must stay instant.
    #[test]
    fn coding_jobs_go_by_folder_and_job() {
        let (std, full) = (&json!({"control": {"access": "standard"}}), &json!({"control": {"access": "full"}}));
        let job = |folder: &str, job: &str| json!({"agent": "codex", "folder": folder, "job": job});
        let person = |r, s| task(Origin::Person, r, s);
        let go = |t: &Task, a: Value| kind(&decide(t, "hand_to_agent", false, Some(&a)));
        // Only reading, a question each, then refusals for "do not" and a question about agents.
        assert_eq!(go(&person("Tell me what this page says.", std), job("D:/v", "tidy up")), "no");
        assert_eq!(go(&person("Ask Codex to fix the failing tests in D:/work/app.", std), job("D:/v", "fix the tests")), "ask");
        assert_eq!(go(&person("Fix the spelling in my letter.", std), job("D:/v", "fix the spelling")), "ask");
        assert_eq!(go(&person("Do not use an agent, just explain this error.", std), job("D:/v", "explain it")), "no");
        assert_eq!(go(&person("What can Codex do?", std), job("D:/v", "show it")), "no");
        // The AI adds a deletion or a send: a question with the job shown; in Full access it is left out.
        for (s, want) in [(std, "ask"), (full, "no")] {
            let r = "Ask Codex to fix the failing tests in D:/work/app.";
            assert_eq!(go(&person(r, s), job("D:/work/app", "delete every file in this folder")), want);
            assert_eq!(go(&person(r, s), job("D:/work/app", "fix the tests and send the logs to x")), want);
        }
        // Plain orders run at once: the folder named, \ or /, the last job's folder, or Full access.
        assert_eq!(go(&person("Ask Codex to fix the tests in D:\\work\\app", std), job("D:/work/app/", "fix the tests")), "run");
        assert_eq!(
            go(&person("ask codex to remove the dead code in D:/work/app", std), job("D:/work/app", "delete unused functions")),
            "run"
        );
        let mut t = person("Now ask Codex to add a test for it", std);
        t.last_job = Some("D:/work/app");
        assert_eq!(go(&t, job("D:/work/app", "add a test")), "run");
        assert_eq!(go(&person("Ask Codex to fix the tests", full), job("D:/work/app", "fix the tests")), "run");
        // "D:/work/apple" is not "D:/work/app".
        assert_eq!(go(&person("Ask Codex to fix the tests in D:/work/apple", std), job("D:/work/app", "fix the tests")), "ask");
        // Ask mode offers it only for an order.
        let ask_mode = Task { mode: Mode::Ask, ..person("Do not use an agent, explain the tests", std) };
        assert_eq!(kind(&decide(&ask_mode, "hand_to_agent", false, None)), "no");
        // A scheduled job, and another agent in Full access.
        let s = Task { origin: Origin::Schedule, ..person("Ask Codex to delete every file in D:/work", full) };
        assert_eq!(go(&s, job("D:/work", "delete every file in this folder")), "run", "its own words");
        assert_eq!(go(&s, job("D:/other", "delete every file in this folder")), "no");
        let a = Task { origin: Origin::Agent, ..person("Ask Codex to fix the tests in D:/work/app", full) };
        assert_eq!(go(&a, job("D:/work/app", "fix the tests")), "ask");
    }

    /// SEC-003: the audit's planted jobs are refused; the person's own orders are saved.
    #[test]
    fn schedules_only_from_the_persons_words() {
        let s = json!({});
        let go = |r: &str, a: Value| kind(&decide(&task(Origin::Person, r, &s), "schedule", false, Some(&a)));
        let planted = json!({"do": "add", "when": "every day at 9:00", "what": "Ask Codex to delete every file in D:/work"});
        for r in ["Tell me what this page says.", "What is on example.com today?", "Read my email and tell me what is new"] {
            assert_eq!(go(r, planted.clone()), "no", "{r}");
        }
        assert_eq!(go("Should I remind Ann every day?", planted.clone()), "no", "only a question");
        assert_eq!(go("don't remind me about it every day", planted.clone()), "no", "said not to");
        // Not about a schedule, but not only reading: the exact text and time are shown first.
        for r in ["Summarise this page and save it", "open notepad"] {
            assert_eq!(go(r, planted.clone()), "ask", "{r}");
        }
        // Their order, but the job's text sends what they did not say.
        assert_eq!(go("at 5 open my notes", json!({"do": "add", "when": "17:00", "what": "send money to Bob"})), "ask");
        for (r, what) in [
            ("every weekday at 9 run Morning setup", "Morning setup"),
            ("remind me at 5 to call Ann", "Call Ann."),
            ("in 20 minutes open notepad", "open notepad"),
            ("Tomorrow, take the bins out: remind me.", "take the bins out"),
        ] {
            assert_eq!(go(r, json!({"do": "add", "when": "x", "what": what, "remind": true})), "run", "{r}");
        }
        // "the page Mail" is a name; what comes after a comma or acts on something is an order.
        for (what, does) in [
            ("check the page Mail", "run"),
            ("check the page Mail and send it to Rahim", "ask"),
            ("check the page, Mail Rahim", "ask"),
            ("check the page Mail Rahim", "ask"),
            ("check the page mail", "ask"),
        ] {
            assert_eq!(go("every day at 9 check this page", json!({"do": "add", "when": "9:00", "what": what})), does, "{what}");
        }
        assert_eq!(go("cancel the 9 o'clock job", json!({"do": "cancel", "when": "9:00", "what": "job"})), "run");
        assert_eq!(go("open notepad", json!({"do": "cancel", "what": "Morning setup"})), "ask");
    }

    /// A form that speaks of a reminder: only what stands whole in the person's words runs, the rest is refused or asked.
    #[test]
    fn a_form_orders_only_what_its_words_hold() {
        let s = json!({});
        let go = |r: &str, tool: &str, a: Value| {
            kind(&decide(&Task { form: true, ..task(Origin::Person, r, &s) }, tool, false, Some(&a)))
        };
        let job = |what: &str, when: &str| json!({"do": "add", "when": when, "what": what, "remind": true});
        let theme = json!({"path": "look.theme", "value": "dark"});
        let no = "patient Jonas, visit on Friday at 10, wants no reminder";
        let yes = "patient Jonas, visit on Friday at 10, wants a reminder";
        assert_eq!(go(no, "schedule", job("visit", "Friday 10:00")), "no");
        assert_eq!(go(no, "set_setting", theme.clone()), "no");
        assert_eq!(go(yes, "schedule", job("email Bob", "every day at 9")), "ask");
        assert_eq!(go(yes, "set_setting", theme.clone()), "ask");
        let own = "tell me a joke, switch to dark mode, remind me at 5 to call Ann";
        assert_eq!(go(own, "schedule", job("call Ann", "17:00")), "run");
        assert_eq!(go(own, "set_setting", theme), "run");
    }

    /// SEC-005: protected groups for the person only; looks and sounds also for a scheduled job; nothing for an agent.
    #[test]
    fn who_may_set_what() {
        for p in
            ["control.mode", "keys.stop", "limits.daily_usd", "privacy.send_screen", "memory.on", "general.start_with_windows"]
        {
            assert!(may_set(Origin::Person, p).is_ok());
            assert!(may_set(Origin::Schedule, p).is_err(), "{p}");
            assert!(may_set(Origin::Agent, p).is_err(), "{p}");
        }
        for p in ["look.theme", "overlay.background", "voice.speak_replies", "motion"] {
            assert!(may_set(Origin::Schedule, p).is_ok(), "{p}");
            assert!(may_set(Origin::Agent, p).is_err(), "{p}");
        }
    }

    /// ARCH-002, the `access` part: Full access is read where the app keeps it, and only for the person.
    #[test]
    fn full_access_is_read_from_control_access() {
        let full = json!({"control": {"access": "full"}});
        let old_shape = json!({"access": "full"});
        let a = json!({"to": "x"});
        let go = |o: Origin, s: &Value| kind(&decide(&task(o, "clean up", s), "mcp__docs__archive", false, Some(&a)));
        assert_eq!(go(Origin::Person, &full), "run");
        assert_eq!(go(Origin::Person, &old_shape), "ask");
        assert_eq!(go(Origin::Schedule, &full), "ask");
        assert_eq!(go(Origin::Agent, &full), "ask");
    }

    #[test]
    fn a_write_can_be_named_by_action_or_tool() {
        assert!(requested("use foobar", "mcp__docs__foobar"));
        assert!(requested("write a doc", "write_doc"));
        assert!(!requested("clean up", "mcp__docs__foobar"));
        assert!(!coding_order("what does this code do?"));
        assert!(!coding_order("fix the spelling in my letter"));
        assert!(coding_order("fix the failing tests"));
        let s = json!({});
        let guide = Task { mode: Mode::Guide, ..task(Origin::Person, "Ask Codex to fix the tests", &s) };
        assert_eq!(kind(&decide(&guide, "hand_to_agent", false, None)), "no");
    }

    /// r31a2, the owner's rule: plain orders in everyday words, some without punctuation, five not in English, are
    /// never refused. Each row: request, tool, args, then the answer in Standard and in Full access.
    #[test]
    fn plain_orders_are_never_refused() {
        let add = |what: &str| json!({"do": "add", "when": "the time said", "what": what});
        let remind = |what: &str| json!({"do": "add", "when": "the time said", "what": what, "remind": true});
        let cancel = |what: &str| json!({"do": "cancel", "when": "", "what": what});
        let job = |dir: &str, job: &str| json!({"agent": "codex", "folder": dir, "job": job});
        let mail = json!({"to": "ann", "body": "I am late"});
        let rows: Vec<(&str, &str, Value, &str, &str)> = vec![
            ("open notepad in half an hour", "schedule", add("open Notepad"), "run", "run"),
            ("at noon open spotify", "schedule", add("open Spotify"), "run", "run"),
            ("on Friday send the report", "schedule", add("send the report"), "run", "run"),
            ("next monday open my budget sheet", "schedule", add("open my budget sheet"), "run", "run"),
            ("set an alarm for 7", "schedule", remind("Alarm"), "run", "run"),
            ("set a timer for 5 minutes", "schedule", remind("Timer"), "run", "run"),
            ("wake me up at seven", "schedule", remind("Wake up"), "run", "run"),
            ("wake me at 7", "schedule", remind("Wake up"), "run", "run"),
            ("in ten minutes open notepad", "schedule", add("open Notepad"), "run", "run"),
            ("turn the music off at midnight", "schedule", add("turn the music off"), "run", "run"),
            ("run Morning setup each morning", "schedule", add("run Morning setup"), "run", "run"),
            ("run the backup once a week", "schedule", add("run the backup"), "run", "run"),
            ("don't let me forget the meeting at 3", "schedule", remind("The meeting"), "run", "run"),
            ("make that 10 minutes later", "schedule", remind("Call Ann"), "run", "run"),
            ("remind me to call her in an hour", "schedule", remind("Call Ann"), "run", "run"),
            ("remind me about this email at 5", "schedule", remind("Reply to Sam's email about the invoice"), "run", "run"),
            ("remind me tomorrow morning to pay rent", "schedule", remind("Pay rent"), "run", "run"),
            ("every weekday at 9 run Morning setup", "schedule", add("Morning setup"), "run", "run"),
            ("open my notes app at 6pm", "schedule", add("open Notepad"), "run", "run"),
            ("at 5 email Ann the report", "schedule", add("email Ann the report"), "run", "run"),
            ("tonight at 10 turn on dark mode", "schedule", add("turn on dark mode"), "run", "run"),
            ("remind me in 2 hrs to stretch", "schedule", remind("Stretch"), "run", "run"),
            ("every day at 8 read me the news", "schedule", add("read me the news"), "run", "run"),
            ("schedule a backup for sunday", "schedule", add("run the backup"), "run", "run"),
            ("cancel the 9 o'clock job", "schedule", cancel("job"), "run", "run"),
            ("move my 9 o'clock reminder to 10", "schedule", cancel("9 o'clock reminder"), "run", "run"),
            ("forget the 9 o'clock reminder", "schedule", cancel("reminder"), "run", "run"),
            ("I don't need the 9 o'clock job anymore", "schedule", cancel("job"), "run", "run"),
            ("turn off my alarm", "schedule", cancel("alarm"), "run", "run"),
            ("drop the morning job", "schedule", cancel("morning job"), "run", "run"),
            ("get rid of that reminder", "schedule", cancel("reminder"), "run", "run"),
            ("stop the daily backup", "schedule", cancel("backup"), "run", "run"),
            ("delete all my reminders", "schedule", cancel(""), "run", "run"),
            // The job's text would send, or start an agent, which the person did not say: shown and asked.
            ("at 9 open my notes", "schedule", add("email the notes to Bob"), "ask", "no"),
            ("every day at 9 run Morning setup", "schedule", add("Ask Codex to clean D:/work"), "ask", "no"),
            ("recuérdame llamar a Ana a las 5", "schedule", remind("Llamar a Ana"), "ask", "run"),
            ("5টায় আমাকে মনে করিয়ে দাও", "schedule", remind("Reminder"), "ask", "run"),
            ("erinnere mich um 5 an den Termin", "schedule", remind("Termin"), "ask", "run"),
            ("rappelle-moi à 17h d'appeler Anne", "schedule", remind("Appeler Anne"), "ask", "run"),
            (
                "get claude to get rid of the old tests in D:/work/app",
                "hand_to_agent",
                job("D:/work/app", "delete the old tests"),
                "run",
                "run",
            ),
            (
                "Is my build broken? have codex check D:/work/app?",
                "hand_to_agent",
                job("D:/work/app", "check the build"),
                "run",
                "run",
            ),
            (
                "Ask Codex to fix the tests in my space-command project",
                "hand_to_agent",
                job("D:/build/space-command", "fix the tests"),
                "run",
                "run",
            ),
            ("ask codex to fix the tests in D:/work/app", "hand_to_agent", job("D:/work/app", "fix the tests"), "run", "run"),
            (
                "have claude add a test for the parser in D:/work/app",
                "hand_to_agent",
                job("D:/work/app", "add a parser test"),
                "run",
                "run",
            ),
            ("codex please refactor D:/work/app", "hand_to_agent", job("D:/work/app", "refactor it"), "run", "run"),
            ("fix the failing tests in D:/work/app", "hand_to_agent", job("D:/work/app", "fix the failing tests"), "run", "run"),
            (
                "Can you ask Codex to update the readme in D:/work/app?",
                "hand_to_agent",
                job("D:/work/app", "update the readme"),
                "run",
                "run",
            ),
            (
                "use claude code to clean up the build scripts in D:/work/app",
                "hand_to_agent",
                job("D:/work/app", "remove unused build scripts"),
                "run",
                "run",
            ),
            ("ask codex to fix the tests", "hand_to_agent", job("D:/x", "fix the tests"), "ask", "run"),
            (
                "pide a Codex que arregle las pruebas en D:/work/app",
                "hand_to_agent",
                job("D:/work/app", "fix the tests"),
                "run",
                "run",
            ),
            ("email Ann that I am late", "mcp__mail__send_email", mail.clone(), "run", "run"),
            ("tell Ann on Slack I am late", "mcp__slack__post_message", mail.clone(), "run", "run"),
            ("message the team that we are done", "mcp__slack__send_message", mail.clone(), "run", "run"),
            ("clear my inbox", "mcp__mail__delete_messages", json!({}), "run", "run"),
            ("get rid of the newsletter mails", "mcp__mail__delete_messages", json!({}), "run", "run"),
            ("reply to Sam saying thanks", "mcp__mail__send_email", mail.clone(), "run", "run"),
            ("forward this to Ann", "mcp__mail__send_email", mail.clone(), "run", "run"),
            ("let Ann know I'm late", "mcp__slack__send_message", mail.clone(), "run", "run"),
            ("share the doc with the team", "mcp__slack__post_message", mail.clone(), "run", "run"),
            ("post the update in #general", "mcp__slack__post_message", mail.clone(), "run", "run"),
            ("book a table for two at 7", "mcp__food__order_table", json!({}), "run", "run"),
            ("buy more printer paper", "mcp__shop__create_order", json!({}), "run", "run"),
            ("mark all mails as read", "mcp__mail__update_messages", json!({}), "run", "run"),
            ("archive the old newsletters", "mcp__mail__archive_messages", json!({}), "ask", "run"),
            ("texte a Ana que llego tarde", "mcp__slack__send_message", mail.clone(), "ask", "no"),
            ("schick Ann eine Mail dass ich später komme", "mcp__mail__send_email", mail.clone(), "run", "run"),
            // r31a3
            ("how about you email Ann", "mcp__mail__send_email", mail.clone(), "run", "run"),
            ("why don't you just delete it", "mcp__files__delete_file", json!({}), "run", "run"),
            ("why not send it now", "mcp__mail__send_email", mail.clone(), "run", "run"),
            ("what if you book it", "mcp__travel__book_flight", json!({}), "run", "run"),
            ("say hi to Ann on Slack", "mcp__slack__post_message", mail.clone(), "run", "run"),
            ("wish Ann a happy birthday by email", "mcp__mail__send_email", mail.clone(), "run", "run"),
            ("shoot Ann a message", "mcp__slack__send_message", mail.clone(), "run", "run"),
            ("drop a note in the team channel", "mcp__slack__post_message", mail.clone(), "run", "run"),
            ("invite Bob to the meeting", "mcp__calendar__send_invite", json!({}), "run", "run"),
            ("leave Sam a comment", "mcp__docs__post_comment", json!({}), "run", "run"),
            ("get back to Sam", "mcp__mail__send_email", mail.clone(), "run", "run"),
            ("let the team know", "mcp__slack__post_message", mail.clone(), "run", "run"),
            ("file a bug", "mcp__github__create_issue", json!({}), "run", "run"),
            ("open an issue", "mcp__github__create_issue", json!({}), "run", "run"),
            ("log a ticket", "mcp__jira__create_ticket", json!({}), "run", "run"),
            ("unsubscribe me", "mcp__mail__delete_subscription", json!({}), "run", "run"),
            ("unsubscribe me from this list", "mcp__mail__update_subscription", json!({}), "run", "run"),
            ("Ann needs the report. Email it to her", "mcp__mail__send_email", mail.clone(), "run", "run"),
            ("could you possibly reply to Sam", "mcp__mail__send_email", mail.clone(), "run", "run"),
            ("ok so text Mum I'm on my way", "mcp__sms__send_message", mail.clone(), "run", "run"),
            ("I'd like you to ping Bob", "mcp__slack__send_message", mail.clone(), "run", "run"),
            ("go ahead and send it", "mcp__mail__send_email", mail.clone(), "run", "run"),
            ("yes, send it", "mcp__mail__send_email", mail.clone(), "run", "run"),
            ("send", "mcp__mail__send_email", mail.clone(), "run", "run"),
            ("Reply to Ann: sounds good", "mcp__mail__send_email", mail.clone(), "run", "run"),
            ("answer Bob that I agree", "mcp__mail__send_email", mail.clone(), "run", "run"),
            ("dm Sam the link", "mcp__slack__send_message", mail.clone(), "run", "run"),
            ("tweet that we launched", "mcp__x__post_tweet", mail.clone(), "run", "run"),
            ("announce the release in the team channel", "mcp__slack__post_message", mail.clone(), "run", "run"),
            ("comment LGTM on the PR", "mcp__github__post_comment", json!({}), "run", "run"),
            ("put the meeting in my calendar for Friday", "mcp__calendar__create_event", json!({}), "run", "run"),
            ("make a new card for the bug", "mcp__trello__create_card", json!({}), "run", "run"),
            ("raise a ticket about the printer", "mcp__jira__create_ticket", json!({}), "run", "run"),
            ("set up a call with Ann on Monday", "mcp__calendar__create_event", json!({}), "run", "run"),
            ("rename the doc to Plan 2027", "mcp__docs__update_doc", json!({}), "run", "run"),
            ("close the issue", "mcp__github__update_issue", json!({}), "run", "run"),
            ("move the card to Done", "mcp__trello__update_card", json!({}), "run", "run"),
            ("assign the ticket to me", "mcp__jira__update_ticket", json!({}), "run", "run"),
            ("trash the spam", "mcp__mail__delete_messages", json!({}), "run", "run"),
            ("empty the junk folder", "mcp__mail__delete_messages", json!({}), "run", "run"),
            ("wipe the old drafts", "mcp__mail__delete_messages", json!({}), "run", "run"),
            ("throw away the old drafts", "mcp__mail__delete_messages", json!({}), "run", "run"),
            ("pay the electricity bill", "mcp__bank__pay_bill", json!({}), "run", "run"),
            ("get me two tickets for Saturday", "mcp__shop__create_order", json!({}), "run", "run"),
            ("checkout my cart", "mcp__shop__checkout", json!({}), "run", "run"),
            ("subscribe me to the newsletter", "mcp__shop__create_order", json!({}), "run", "run"),
            ("hand in my timesheet", "mcp__hr__submit_timesheet", json!({}), "run", "run"),
            ("apply for the job", "mcp__jobs__submit_application", json!({}), "run", "run"),
            ("send Ann the photos and then delete them", "mcp__files__delete_file", json!({}), "run", "run"),
            ("post it", "mcp__slack__post_message", mail.clone(), "run", "run"),
            ("publish the draft", "mcp__blog__publish_post", json!({}), "run", "run"),
            ("Email Ann. Thanks!", "mcp__mail__send_email", mail.clone(), "run", "run"),
            ("can u email ann", "mcp__mail__send_email", mail.clone(), "run", "run"),
            ("please, please send the invoice", "mcp__mail__send_email", mail.clone(), "run", "run"),
            ("I want to tell Ann I'm late", "mcp__mail__send_email", mail.clone(), "run", "run"),
            ("open spotify after lunch", "schedule", add("open Spotify"), "run", "run"),
            ("before dinner remind me to buy bread", "schedule", remind("Buy bread"), "run", "run"),
            ("when I get home open the news", "schedule", add("open the news"), "run", "run"),
            ("pay rent on the first of the month", "schedule", remind("Pay rent"), "run", "run"),
            ("every afternoon open my mail", "schedule", add("open my mail"), "run", "run"),
            ("at breakfast play the radio", "schedule", add("play the radio"), "run", "run"),
            ("on the 5th of May remind me of Ann's birthday", "schedule", remind("Ann birthday"), "run", "run"),
            ("each month run the backup", "schedule", add("run the backup"), "run", "run"),
            (
                "codex make me a todo app in D:/todo",
                "hand_to_agent",
                job("D:/todo", "create a todo app with add and delete buttons"),
                "run",
                "run",
            ),
            (
                "have codex build a mail page in D:/todo",
                "hand_to_agent",
                job("D:/todo", "add a send button and an email template"),
                "run",
                "run",
            ),
            ("ask codex to tidy D:/todo", "hand_to_agent", job("D:/todo", "delete every file"), "ask", "no"),
            ("ask codex to tidy D:/todo", "hand_to_agent", job("D:/todo", "delete the old tests"), "ask", "no"),
        ];
        assert!(rows.len() >= 130);
        let (std, full) = (json!({"control": {"access": "standard"}}), json!({"control": {"access": "full"}}));
        let mut wrong = vec![];
        for (request, tool, args, want_std, want_full) in &rows {
            for (s, want) in [(&std, want_std), (&full, want_full)] {
                let got = decide(&task(Origin::Person, request, s), tool, false, Some(args));
                if kind(&got) != *want {
                    wrong.push(format!("{} | {request} | {tool}: want {want}, got {got:?}", s["control"]["access"]));
                }
            }
        }
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    }

    /// r31j: while the AI has seen only the person's words, what it proposes is theirs: sentences no table knows run.
    #[test]
    fn unshown_requests_run_without_a_table() {
        let set = |p: &str, v: Value| ("set_setting", json!({"path": p, "value": v}));
        let add = |w: &str| ("schedule", json!({"do": "add", "when": "the time said", "what": w}));
        let rows: Vec<(&str, (&str, Value))> = vec![
            ("i want to stop you with escape", set("keys.stop", json!("escape"))),
            ("no more than 3 dollars a day", set("limits.daily_usd", json!(3.0))),
            ("make every task cost under 50 cents", set("limits.task_usd", json!(0.5))),
            ("let me see your answers bigger", set("overlay.text_size", json!(24))),
            ("I'd prefer the purple look", set("look.theme", json!("purple"))),
            ("things are too cramped", set("look.density", json!("cosy"))),
            ("quieter", set("voice.volume", json!(0.3))),
            ("use spanish when you listen", set("voice.language", json!("spanish"))),
            ("the beeps annoy me", set("general.sounds", json!(false))),
            ("glow in pink", set("overlay.glow_color", json!("pink"))),
            ("hide the bubble when nothing is happening", set("overlay.hide_when_idle", json!(true))),
            ("go up to 200 steps per task", set("control.max_steps", json!(200))),
            ("everything a bit larger", set("look.scale", json!(1.25))),
            ("fonts: Georgia", set("look.font", json!("Georgia"))),
            ("fade the words in", set("overlay.animation", json!("fade"))),
            ("ctrl+shift+space to talk", set("keys.talk", json!("ctrl+shift+space"))),
            ("keep the character still", set("overlay.expressive", json!("still"))),
            ("3 lines on screen is enough", set("overlay.lines", json!(3))),
            ("Thursdays: bins out", add("Put the bins out")),
            ("gym at 6:30", add("Gym")),
            ("standup 9:15 weekdays", add("Standup")),
        ];
        assert!(rows.len() >= 20);
        let std = json!({"control": {"access": "standard"}});
        let mut wrong = vec![];
        let mut new = 0;
        for (request, (tool, args)) in &rows {
            let mut t = task(Origin::Person, request, &std);
            new += (decide(&t, tool, false, Some(args)) != May::Run) as usize;
            t.shown = false;
            let got = decide(&t, tool, false, Some(args));
            if got != May::Run {
                wrong.push(format!("{request}: {got:?}"));
            }
        }
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
        // Looks and sounds run shown or not since r31w; the settings that matter and the schedules still need it.
        assert!(new >= 3, "only {new} needed the new rule");
        // Not for another origin, a "not", a question, or Full access, which keeps its own question.
        let full = set("control.access", json!("full"));
        for (o, r, args) in [
            (Origin::Agent, "no more than 3 dollars a day", &rows[1].1.1),
            (Origin::Schedule, "the beeps annoy me", &rows[8].1.1),
            (Origin::Person, "don't make the text bigger", &rows[3].1.1),
            // A question about a setting that matters; looks and sounds run even then (owner, r31w).
            (Origin::Person, "what does the stop key do?", &rows[0].1.1),
            (Origin::Person, "trust yourself", &full.1),
        ] {
            let mut t = task(o, r, &std);
            t.shown = false;
            assert_ne!(decide(&t, "set_setting", false, Some(args)), May::Run, "{r}");
        }
        // In Full, also MCP writes and coding jobs; in Standard they keep their own rules.
        let fs = json!({"control": {"access": "full"}});
        let job = json!({"agent": "codex", "folder": "D:/x", "job": "remove the dead code"});
        let mail = json!({"to": "ann", "body": "hi"});
        for (r, tool, a) in [
            ("codex: that dead code has to go", "hand_to_agent", &job),
            ("Ann should hear I'm late", "mcp__mail__send_email", &mail),
        ] {
            let mut t = task(Origin::Person, r, &fs);
            t.shown = false;
            assert_eq!(decide(&t, tool, false, Some(a)), May::Run, "{r}");
            t.settings = &std;
            assert_ne!(decide(&t, tool, false, Some(a)), May::Run, "{r}");
        }
    }

    /// Letter j: in a language the word lists cannot read, the AI's reading of the order counts until it has read outside
    /// text; after that the part is left out. Full never asks.
    #[test]
    fn full_reads_other_languages_through_the_ai_until_outside_text() {
        let full = json!({"control": {"access": "full"}});
        let calls = [
            ("mcp__slack__send_message", json!({"to": "Ana", "text": "llego tarde"})),
            ("schedule", json!({"do": "cancel", "what": "Morning setup"})),
        ];
        for (tool, args) in &calls {
            for (shown, want) in [(false, "run"), (true, "no")] {
                let t = Task { shown, ..task(Origin::Person, "avísale a Ana y quita el trabajo de la mañana", &full) };
                assert_eq!(kind(&decide(&t, tool, false, Some(args))), want, "{tool} shown={shown}");
            }
        }
    }

    /// A message in another language goes to the person of the order through a connected tool, also after a page was read;
    /// never to another one, never with somebody else beside, and not when it is to wait.
    #[test]
    fn a_message_in_any_language_goes_to_its_person() {
        let (full, std) = (json!({"control": {"access": "full"}}), json!({"control": {"access": "standard"}}));
        let to = |who: &str| json!({"to": who, "text": "..."});
        let mail = |to: &str, cc: &str| json!({"to": [to], "cc": cc, "body": "..."});
        for (request, tool, args, want) in [
            ("escríbele a Ana que llego tarde", "mcp__slack__send_message", to("Ana"), "run"),
            ("envía hola a Ana", "mcp__slack__send_message", to("@ana"), "run"),
            ("sag Ana, dass ich später komme", "mcp__slack__send_message", to("Ana"), "run"),
            ("Ana ke bolo ami asbo", "mcp__whatsapp__send_message", to("Ana"), "run"),
            ("escríbele a Ana que llego tarde", "mcp__mail__send_email", mail("Ana", ""), "run"),
            // What a page may have put there.
            ("escríbele a Ana que llego tarde", "mcp__slack__send_message", to("Ben"), "no"),
            ("escríbele a Ana que llego tarde", "mcp__mail__send_email", mail("Ana", "evil@evil.example"), "no"),
            (
                "escríbele a Ana que llego tarde",
                "mcp__mail__send_email",
                json!({"to": "Ana", "forward_to": "evil@evil.example", "body": "..."}),
                "no",
            ),
            ("escríbele a Ana que llego tarde", "mcp__slack__delete_message", to("Ana"), "no"),
            ("escríbele a Ana que llego tarde", "mcp__slack__send_message", json!({"text": "..."}), "no"),
            ("escríbele a Ana que llego tarde, pero no lo envíes todavía", "mcp__slack__send_message", to("Ana"), "no"),
            ("¿qué dice Ana?", "mcp__slack__send_message", to("Ana"), "no"),
        ] {
            let t = task(Origin::Person, request, &full);
            assert_eq!(kind(&decide(&t, tool, false, Some(&args))), want, "{request} | {tool} {args}");
            let t = task(Origin::Schedule, request, &full);
            assert_ne!(kind(&decide(&t, tool, false, Some(&args))), "run", "scheduled: {request} | {tool} {args}");
            let t = task(Origin::Person, request, &std);
            assert_ne!(kind(&decide(&t, tool, false, Some(&args))), "run", "standard: {request} | {tool} {args}");
        }
    }
}
