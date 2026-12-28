//! Checking the AI's answer against the request: claimed results, values it did not see, steps
//! that cannot work, and buttons the person did not ask to press.

use super::*;

/// The steps for a request understood whole, each on the one control on screen it names. `Err(None)`: not that
/// plain, the AI plans it. `Err(Some(words))`: a button the person named is not there.
/// r37a: a name said that sounds like a control's name, with the same number when there is one ("roe 37": Row 37).
pub(super) fn sounds_like(said: &str, name: &str) -> bool {
    let digits = |t: &str| t.chars().filter(char::is_ascii_digit).collect::<String>();
    !name.trim().is_empty() && digits(said) == digits(name) && sc_core::pc::spoken(said, name.trim())
}

pub(super) fn direct(effects: &[Effect], s: &Screen) -> Result<Vec<Value>, Option<String>> {
    let one = |ok: &dyn Fn(&Item) -> bool, name: &str| -> Option<u32> {
        let usable = |c: &&Item| c.enabled && !c.password && ok(c);
        let exact: Vec<&Item> = s.controls.iter().filter(usable).filter(|c| c.name.trim().eq_ignore_ascii_case(name)).collect();
        let near: Vec<&Item> = s.controls.iter().filter(usable).filter(|c| calls(&c.name, name)).collect();
        // r37a: then by sound, as speech hears it ("roe 37" is "Row 37").
        let sound: Vec<&Item> = s.controls.iter().filter(usable).filter(|c| sounds_like(name, &c.name)).collect();
        match (exact.as_slice(), near.as_slice(), sound.as_slice()) {
            ([c], _, _) | ([], [c], _) | ([], [], [c]) => Some(c.n),
            _ => None,
        }
    };
    let text_box = |c: &Item| matches!(c.kind, Kind::Edit | Kind::Document);
    let field = |c: &Item| matches!(c.kind, Kind::Edit | Kind::Document | Kind::ComboBox);
    let option = |c: &Item| matches!(c.kind, Kind::RadioButton | Kind::ListItem | Kind::TreeItem | Kind::Tab);
    let button = |c: &Item| matches!(c.kind, Kind::Button | Kind::Link | Kind::MenuItem | Kind::Other);
    let step = |n: u32, a: Action| json!({"target": Target::Number(n), "action": Act::Do(a)});
    let mut out = vec![];
    for e in effects {
        out.push(match e {
            Effect::Write { field: Some(f), text } => step(one(&field, f).ok_or(None)?, Action::SetText(text.clone())),
            Effect::Choose { option: o, .. } if one(&option, o).is_some() => step(one(&option, o).ok_or(None)?, Action::Select),
            Effect::Choose { field: Some(f), option: o } => step(one(&field, f).ok_or(None)?, Action::SetText(o.clone())),
            Effect::Switch { name, on } => step(one(&|c| c.kind == Kind::CheckBox, name).ok_or(None)?, Action::SetSwitch(*on)),
            // r33y (order 24): "and save it" is the one Save button there ("Save note"); none or two: the AI plans it.
            Effect::Result { verb } if verb == "save" => step(one(&button, verb).ok_or(None)?, Action::Press),
            Effect::Press { name } => match one(&button, name) {
                Some(n) => step(n, Action::Press),
                None if !s.controls.iter().any(|c| calls(&c.name, name)) => {
                    return Err(Some(format!("There is no \"{}\" here, so I did not press anything.", clean(name))));
                }
                None => return Err(None),
            },
            Effect::Append { text } => {
                let boxes: Vec<&Item> = s.controls.iter().filter(|c| c.enabled && !c.password && text_box(c)).collect();
                match boxes.as_slice() {
                    [c] => step(c.n, Action::Append(text.clone())),
                    _ => return Err(None),
                }
            }
            // Done by Hands on disk, in the folder the window shows (idea 4).
            Effect::Rename { from, to } if s.program.to_lowercase().ends_with("explorer.exe") => {
                json!({"target": Target::Nothing, "action": Act::Do(Action::File(FileOp::Rename { path: from.into(), to: to.clone() }))})
            }
            Effect::File(op) if s.program.to_lowercase().ends_with("explorer.exe") || op.paths().iter().all(|p| p.is_absolute()) => {
                json!({"target": Target::Nothing, "action": Act::Do(Action::File(op.clone()))})
            }
            _ => return Err(None),
        });
    }
    if out.is_empty() { Err(None) } else { Ok(out) }
}

/// The AI says it is finished. Such words wait for Hands' final result.
pub(super) fn claims_done(t: &str) -> bool {
    const DONE: [&str; 7] = ["done", "finished", "completed", "complete", "success", "successfully", "succeeded"];
    let lower = t.to_lowercase();
    lower.contains("all set") || lower.split(|c: char| !c.is_alphanumeric()).any(|w| DONE.contains(&w))
}

/// The AI says it did something: "It is written and bolded.", "I clicked Save.", "Hi is now in the box."
pub(super) fn claims(t: &str) -> bool {
    const BY: [&str; 13] = ["i", "i've", "we", "is", "are", "was", "were", "been", "has", "have", "it's", "and", "just"];
    const MADE: [&str; 13] =
        ["wrote", "written", "made", "put", "set", "sent", "done", "shown", "run", "ran", "gone", "built", "now"];
    let lower = t.to_lowercase().replace('\u{2019}', "'");
    let w: Vec<&str> = lower.split(|c: char| !c.is_alphanumeric() && c != '\'').filter(|w| !w.is_empty()).collect();
    let made = |b: &str| MADE.contains(&b) || (b.len() >= 5 && b.ends_with("ed") && !b.ends_with("eed"));
    // r20: a sentence that opens with what was done, "Declined the offer.", "Bought!".
    let opens = w.first().is_some_and(|f| (made(f) && *f != "based") || ["bought", "paid"].contains(f));
    // r8e: a state told as fact, "The note says hello now.", "The kettle is on its way."
    const SHOWS: [&str; 7] = ["says", "shows", "reads", "holds", "contains", "displays", "has"];
    let state = w.last() == Some(&"now") && w.iter().any(|x| SHOWS.contains(x));
    // f28: a start told as fact, "Running the Bench Wrap routine now.", "Starting it right away.", "I'll save it."
    let doing = |x: &str| x.len() >= 5 && x.ends_with("ing") || ["start", "begin", "run", "do"].contains(&x);
    let now = w.contains(&"now") || lower.contains("right away") || w.contains(&"immediately");
    let starts = (now && w.iter().any(|x| doing(x)))
        || w.first().is_some_and(|f| ["running", "starting", "launching", "opening", "executing"].contains(f))
        || w.windows(2).any(|p| {
            ["i'll", "we'll", "will", "let", "going"].contains(&p[0])
                && !["know", "need", "have", "be", "not", "no", "only", "unable", "sorry", "afraid", "you"].contains(&p[1])
        })
        // "I did all of it."
        || w.windows(2).any(|p| p == ["i", "did"]) && !w.contains(&"not") && !w.contains(&"nothing")
        // "I'm opening it" and "I'm on it" claim a start; "I'm glad I could help" does not (p5).
        || w.windows(2).any(|p| ["i'm", "am"].contains(&p[0]) && (doing(p[1]) || p[1] == "on"));
    claims_done(t)
        || starts
        || opens
        || state
        || lower.contains("on its way")
        || lower.contains("on the way")
        || w.windows(2).any(|p| BY.contains(&p[0]) && made(p[1]))
        || unbacked(t, &[]).is_some()
}

/// The AI says it did something itself: "I sent it.", "I've booked the table.", "Sent!".
pub(super) fn claims_own(t: &str) -> bool {
    t.split_inclusive(['.', '!', '?']).any(|s| {
        let l = s.to_lowercase().replace('\u{2019}', "'");
        let w: Vec<&str> = l.split(|c: char| !c.is_alphanumeric() && c != '\'').filter(|w| !w.is_empty()).collect();
        (w.len() == 1 || w.iter().any(|x| ["i", "i've", "i'm", "i'll", "we", "we've"].contains(x))) && claims(s)
    })
}

/// Where the sentences said so far end: words wait for a whole sentence before nothing has acted.
pub(super) fn sentence_end(t: &str) -> usize {
    t.match_indices(['.', '!', '?']).rev().find(|(i, _)| t[i + 1..].starts_with(char::is_whitespace)).map_or(0, |(i, _)| i + 1)
}

/// Nothing ran: the AI's questions and explanations stay, its claims go.
pub(super) fn no_claims(t: &str) -> String {
    let mut kept = String::new();
    for s in t.split_inclusive(['.', '!', '?']).map(str::trim).filter(|s| !s.is_empty()) {
        if !claims(s) || (s.ends_with('?') && !claims_done(s)) {
            kept.push(' ');
            kept.push_str(s);
        }
    }
    kept
}

/// The AI's sentences that do not speak of what the person asked for; questions always stay.
pub(super) fn not_about(t: &str, effects: &[Effect]) -> String {
    t.split_inclusive(['.', '!', '?']).filter(|x| x.trim().ends_with('?') || !crate::effects::about(effects, x)).collect()
}

/// A question, not a job: "What does the status say", "Explain this error".
pub(super) fn question(request: &str) -> bool {
    const ASKS: [&str; 24] = [
        "what",
        "which",
        "who",
        "whose",
        "when",
        "where",
        "why",
        "how",
        "is",
        "are",
        "was",
        "were",
        "do",
        "does",
        "did",
        "can",
        "could",
        "tell",
        "explain",
        "read",
        "describe",
        "summarize",
        "summarise",
        "show",
    ];
    let first = request.split_whitespace().next().unwrap_or("").to_lowercase();
    request.trim_end().ends_with('?') || ASKS.contains(&first.as_str())
}

/// Words that must wait for Hands: a claim, or a sentence about what the person asked for.
pub(super) fn holds(t: &str, effects: &[Effect]) -> bool {
    claims(t) || not_about(t, effects).len() != t.len()
}

/// What the steps of a broken reply already did, for the person.
pub(super) fn already(done: &[String]) -> String {
    if done.is_empty() { "Nothing was done.".into() } else { format!("Already done: {}.", done.join(", ")) }
}

/// A step in a few words for the task list: "Press Save", "Write in Name".
pub(super) fn step_words(a: &Act, name: Option<String>) -> String {
    let on = name.filter(|n| !n.is_empty()).map(|n| format!(" {n}")).unwrap_or_default();
    match a {
        Act::Do(Action::SetText(_) | Action::Type(_)) => format!("Write in{on}"),
        Act::Do(Action::SetSwitch(true)) => format!("Turn on{on}"),
        Act::Do(Action::SetSwitch(false)) => format!("Turn off{on}"),
        Act::Do(Action::Keys(k)) => format!("Press {}", clean(k)),
        Act::Do(Action::Window(w)) => format!("{w:?} the window"),
        Act::Do(Action::Scroll { down }) => format!("Scroll {}", if *down { "down" } else { "up" }),
        Act::Do(Action::HoldKeys { keys, .. }) => format!("Hold {}", clean(keys)),
        Act::Do(Action::HoldButton { .. }) => "Hold the mouse button".into(),
        Act::Do(Action::Press | Action::Select) | Act::Click { .. } => format!("Press{on}"),
        _ => format!("Act on{on}"),
    }
    .trim()
    .to_string()
}

/// What the person asked for, over the whole goal (review 7, #7): quoted text is text to write, except a quoted name
/// to press ("press 'Buy now'"); a clause that says not to ("do not send it") asks for nothing. Lower case.
pub(crate) fn asked_text(request: &str) -> String {
    const NOT: [&str; 11] =
        ["not", "don't", "dont", "never", "without", "didn't", "won't", "shouldn't", "mustn't", "can't", "cannot"];
    let mut plain = request.to_lowercase().replace('\u{2019}', "'");
    for (a, b) in crate::effects::quoted(&plain).into_iter().rev() {
        plain.replace_range(a..b, " ");
    }
    let mut names = vec![];
    for e in crate::effects::asked(request) {
        match e {
            Effect::Press { name } | Effect::Choose { option: name, .. } => names.push(name.to_lowercase()),
            // Unquoted text to write ("write buy milk in Body") is not asked for either.
            Effect::Write { text, .. } | Effect::Append { text } => plain = plain.replacen(&text.to_lowercase(), " ", 1),
            _ => {}
        }
    }
    // "delete it without asking" orders the delete: only what comes after "without" is not asked for.
    let cut = |t: &str| waits::unkind(t).replace(" without ", ", without ");
    let plain = cut(&plain);
    let not = |c: &&str| c.split_whitespace().any(|w| NOT.contains(&w));
    // A name in a "do not" clause ("you don't need to press Send") is not asked for (r26a review, 1).
    let lower = cut(&request.to_lowercase().replace('\u{2019}', "'"));
    let said_not: Vec<&str> = lower.split([',', '.', ';', ':', '!', '?']).flat_map(|c| c.split(" but ")).filter(not).collect();
    names.retain(|n| !said_not.iter().any(|c| crate::effects::says(c, n)));
    let clauses: Vec<String> = plain
        .split([',', '.', ';', ':', '!', '?'])
        .flat_map(|c| c.split(" but "))
        .filter(|c| !not(c))
        .map(String::from)
        .chain(names)
        .collect();
    clauses.join(". ")
}

/// A debug line with every quoted text replaced by its length: what was typed or read never reaches a log
/// (review 8, ranked #15).
pub fn redact(debug: &str) -> String {
    let (mut out, mut c) = (String::new(), debug.chars());
    while let Some(ch) = c.next() {
        if ch != '"' {
            out.push(ch);
            continue;
        }
        let mut n = 0;
        while let Some(x) = c.next() {
            match x {
                '"' => break,
                '\\' => _ = c.next(),
                _ => {}
            }
            n += 1;
        }
        out.push_str(&format!("<{n}>"));
    }
    out
}

/// "ctrl+s" and "enter" are keys. "5550142" is text, whatever a small model calls it.
pub(crate) fn is_keys(text: &str) -> bool {
    let t = text.trim().to_lowercase();
    let named = |k: &str| {
        k.chars().count() == 1
            || matches!(
                k,
                "enter"
                    | "tab"
                    | "esc"
                    | "escape"
                    | "space"
                    | "delete"
                    | "backspace"
                    | "home"
                    | "end"
                    | "insert"
                    | "up"
                    | "down"
                    | "left"
                    | "right"
                    | "pageup"
                    | "pagedown"
                    | "ctrl"
                    | "alt"
                    | "shift"
                    | "win"
            )
            || k.strip_prefix('f').is_some_and(|n| n.parse::<u8>().is_ok())
    };
    !t.is_empty() && t.split('+').all(named)
}

/// A step that cannot be right, found before anything runs: a number that is not listed, or text for something
/// that is not a text box.
/// `said`: controls the order presses in words of its own.
pub(super) fn impossible(steps: &[StepIn], controls: &[Item], request: &str, said: &[String]) -> Option<String> {
    let lower = request.to_lowercase();
    let plain = asked_text(request);
    let asked = asked_press(request);
    // Ordered: a press effect of the request that the person's own words order, not only name (r32l).
    let (orders, presses) = (sc_core::rules::Asked(request.into()), crate::effects::asked(request));
    let ordered = |n: &str| {
        orders.orders_control(n)
            && presses.iter().any(|e| matches!(e, Effect::Press { name } | Effect::Choose { option: name, .. } if calls(n, name)))
    };
    // r41: who only asks to read, find or explain orders no press that changes something, as with tools (access.rs).
    let reads = crate::access::only_reads(request);
    let (why, writes) = steps.iter().enumerate().find_map(|(i, s)| {
        let i = i + 1;
        // Keys that send a message are a send (review 7, #7).
        if let Act::Do(Action::Keys(k)) = &s.action
            && ["ctrl+enter", "alt+s"].contains(&k.to_lowercase().as_str())
            && !says(&plain, "send")
            && !by_parts::orders_key(request, &k.to_lowercase())
            // "text Mia hello", now. `orders_send` alone takes the "hi" of "write hi in Message" for a person.
            && !(unasked("Send", request).is_none() && messages::orders_send(request))
        {
            return Some((format!("Step {i}: {} would send, and the person did not ask to send.{SUBSTITUTE}", clean(k)), false));
        }
        if let Act::Do(Action::Keys(k)) = &s.action
            && reads
            && k.to_lowercase().split('+').any(|p| ["delete", "del"].contains(&p.trim()))
        {
            return Some((format!("Step {i}: {} would delete, and the person did not ask to delete.{SUBSTITUTE}", clean(k)), false));
        }
        let c = match (&s.target, pointed(&s.target, controls)) {
            (_, Some(c)) => c,
            (Target::Number(n), None) => return Some((format!("Step {i}: there is no number {n}."), true)),
            _ => return None,
        };
        let (n, name) = (c.n, clean(&c.name));
        let writes = matches!(&s.action, Act::Do(Action::SetText(_)) | Act::Type(_));
        let select = matches!(&s.action, Act::Do(Action::Select));
        let press = select || matches!(&s.action, Act::Do(Action::Press) | Act::Click { .. });
        let no_text =
            matches!(c.kind, Kind::Button | Kind::CheckBox | Kind::RadioButton | Kind::Link | Kind::MenuItem | Kind::Tab);
        let item = controls.iter().find(|x| {
            matches!(x.kind, Kind::ListItem | Kind::TreeItem) && x.name.len() > 1 && says(&lower, &x.name.to_lowercase())
        });
        let why = if writes && no_text {
            format!("Step {i}: {n} \"{name}\" is a {:?}, not a text box.", c.kind)
        } else if writes && c.password && !lower.contains("password") {
            format!("Step {i}: \"{name}\" is a password box. Ordinary text goes in the box named for it.")
        } else if select && c.kind == Kind::ComboBox {
            format!("Step {i}: {n} \"{name}\" is a drop-down; Select does not work on it. Use SetText (small form: choose) with the option's name.")
        } else if select && matches!(c.kind, Kind::Edit | Kind::Document) {
            format!("Step {i}: {n} \"{name}\" is a text box and cannot be selected. To add a line, write its whole new text (the old text, then the new line), or click at its end and type.")
        } else if let Some(x) = item.filter(|_| (select || press) && c.name.trim().is_empty()) {
            format!("Step {i}: {n} has no name. Select the item itself: {} \"{}\".", x.n, clean(&x.name))
        } else if let Some(x) =
            item.filter(|x| {
                // The order may name this row too; a second row of the same name is still another one.
                let named = x.name != c.name && says(&lower, &c.name.to_lowercase());
                (select || press) && matches!(c.kind, Kind::ListItem | Kind::TreeItem) && x.n != c.n && !named
            }).or_else(|| {
                // Rows a list shows as plain parts: Select on "Row 0" when the person named "Row 37".
                controls.iter().find(|x| {
                    select
                        && x.n != c.n
                        && x.kind == c.kind
                        && x.name.len() > 1
                        && says(&lower, &x.name.to_lowercase())
                        && !says(&lower, &c.name.to_lowercase())
                })
            })
        {
            format!("Step {i}: the person named {} \"{}\", not \"{name}\". Select that item itself, even out of sight.", x.n, clean(&x.name))
        } else if press && !ordered(&c.name) && told_not_to(&lower, &c.name) {
            format!("Step {i}: the person said not to press \"{name}\".{SUBSTITUTE}")
        } else if let Some(v) = unasked(&c.name, request).filter(|_| press && !said.iter().any(|s| s == c.name.trim())) {
            format!("Step {i}: \"{name}\" would {v}, and the person did not ask to {v}.{SUBSTITUTE}")
        } else if press && reads && acts(c) && !said.iter().any(|s| s == c.name.trim()) {
            format!("Step {i}: \"{name}\" would change something, and the person only asked to read.{SUBSTITUTE}")
        } else {
            let a = asked.as_deref().filter(|a| {
                // A control the person ordered is one of the steps, not something pressed in place of another; one only
                // named ("do not press X", "is there an X?") is not ordered (r32l).
                press
                    && !c.name.trim().is_empty()
                    && !calls(&c.name, a)
                    && !sounds_like(a, &c.name)
                    && !ordered(&c.name)
                    && !controls.iter().any(|x| !x.password && calls(&x.name, a))
            })?;
            format!("Step {i}: the person asked for \"{a}\", and there is no \"{a}\" here.{SUBSTITUTE}")
        };
        Some((why, writes))
    })?;
    if !writes {
        return Some(format!("{why} Nothing was run."));
    }
    let boxes: Vec<String> = controls
        .iter()
        .filter(|c| matches!(c.kind, Kind::Edit | Kind::Document) && !c.password)
        .take(20)
        .map(|c| format!("{} \"{}\"", c.n, clean(&c.name)))
        .collect();
    Some(format!("{why} Nothing was run. Text boxes here: {}.", boxes.join(", ")))
}

/// What `name` (a button, a routine, a connected tool, a coding job) would send, buy or remove that the person's own
/// request did not order in any words that mean it (review 8, #9; r31a2 `access::means`). One check for every
/// route; page and tool text, questions and reading clauses never count as asking.
pub fn unasked(name: &str, request: &str) -> Option<&'static str> {
    let ordered = crate::access::orders(request);
    // r36q: "proceed to check out" orders the checkout in two words.
    let check_out = ordered.contains("check out");
    serious(&name.replace(['_', '-'], " ")).filter(|v| !crate::access::said(&ordered, v) && !(*v == "checkout" && check_out))
}

/// r41: a press here changes something. A longer name is a title to read: "How to share a file", a link "Install guide".
fn acts(c: &Item) -> bool {
    let most = if matches!(c.kind, Kind::Button | Kind::MenuItem) { 3 } else { 1 };
    c.name.split_whitespace().count() <= most && sc_core::rules::changes(&c.name)
}

/// A control whose press sends, buys or removes something: "Send", "Buy now", "Place order".
fn serious(name: &str) -> Option<&'static str> {
    const WORDS: [&str; 10] = ["send", "buy", "purchase", "order", "pay", "checkout", "delete", "submit", "post", "publish"];
    let l = name.to_lowercase();
    WORDS.into_iter().find(|w| says(&l, w))
}

/// The person said not to press this control: "do not press X", "never click on X", "press Y, not X". A "not" about
/// something else forbids nothing: "don't forget to press X", "if it does not load press X" (r32l).
pub(super) fn told_not_to(lower: &str, name: &str) -> bool {
    const PRESS: [&str; 11] = ["press", "click", "tap", "hit", "push", "touch", "choose", "select", "pick", "use", "open"];
    const NEXT: [&str; 5] = ["and", "then", "but", "so", "instead"];
    let words = |s: &str| -> Vec<String> {
        let plain = s.replace('\u{2019}', "'").replace("don't", "do not").replace("dont ", "do not ");
        plain.split(|c: char| !c.is_alphanumeric() && c != '\'').filter(|w| !w.is_empty()).map(str::to_string).collect()
    };
    let name = words(&name.to_lowercase());
    !name.is_empty()
        && lower.split([',', '.', ';', '!', '?']).any(|clause| {
            let w = words(clause);
            (0..w.len()).filter(|&at| w[at..].starts_with(&name)).any(|at| {
                let Some(not) = w[..at].iter().rposition(|x| x == "not" || x == "never") else { return false };
                let mut between = w[not + 1..at].iter().map(String::as_str).filter(|x| !["ever", "please"].contains(x));
                let about_pressing = between.next().is_none_or(|first| PRESS.contains(&first));
                about_pressing && between.all(|x| !PRESS.contains(&x) && !NEXT.contains(&x)) && (not == 0 || w[not - 1] != "why")
            })
        })
}

pub(super) const SUBSTITUTE: &str = " Do not press anything else in its place; tell the person.";

/// "Press the Print button" names "Print". Keys ("press Enter") and words like "it" name nothing.
pub(super) fn asked_press(request: &str) -> Option<String> {
    // "click koro", "select koro": Bangla for "do", no name.
    const STOP: [&str; 17] = [
        "koro", "koren", "kore", "dao", "button", "link", "tab", "key", "icon", "in", "on", "and", "then", "to", "for", "at",
        "so",
    ];
    let l = request.to_ascii_lowercase();
    let at = ["press ", "click ", "tap ", "hit ", "select ", "choose "]
        .iter()
        .filter_map(|v| {
            l.match_indices(v).find(|(i, _)| *i == 0 || !l.as_bytes()[i - 1].is_ascii_alphanumeric()).map(|(i, _)| i + v.len())
        })
        .min()?;
    let mut rest = request[at..].trim_start();
    for p in ["on ", "the "] {
        if rest.to_ascii_lowercase().starts_with(p) {
            rest = rest[p.len()..].trim_start();
        }
    }
    let name = if let Some(q) = rest.strip_prefix(['"', '\'', '\u{201c}']) {
        q.split(['"', '\'', '\u{201d}']).next().unwrap_or("").to_string()
    } else {
        let words: Vec<&str> = rest
            .split(['.', ',', '!', '?', ';'])
            .next()
            .unwrap_or("")
            .split_whitespace()
            .take_while(|w| !STOP.contains(&w.to_lowercase().as_str()))
            .collect();
        words.join(" ")
    };
    let n = name.trim();
    let low = n.to_lowercase();
    let first = low.split_whitespace().next().unwrap_or("");
    let vague = ["it", "this", "that", "them", "here", "there", "button"].contains(&low.as_str())
        || ["first", "second", "third", "last", "next", "previous", "all", "everything", "a", "an", "one", "any", "every"]
            .contains(&first);
    (!n.is_empty() && !is_keys(n) && !vague && n.split_whitespace().count() <= 4).then(|| n.to_string())
}

/// Values an answer states: words with a digit ("$1,399.75", "5:30", "#123") and quoted words.
pub(super) fn values(t: &str) -> Vec<String> {
    let mut out: Vec<String> = t
        .split_whitespace()
        .filter_map(|w| {
            // A minus sign is part of the value (review 9, #11): "-5.00" is not "5.00".
            let w = w.trim_end_matches(|c: char| !c.is_alphanumeric());
            let i = w.find(char::is_alphanumeric)?;
            Some(if w[..i].ends_with(['-', '\u{2212}']) { format!("-{}", &w[i..]) } else { w[i..].to_string() })
        })
        .filter(|w| w.chars().any(|c| c.is_ascii_digit()))
        .collect();
    let q: Vec<&str> = t.split(['"', '\u{201c}', '\u{201d}']).collect();
    out.extend(q.iter().skip(1).step_by(2).filter(|x| !x.trim().is_empty()).map(|x| x.trim().to_string()));
    out
}

/// Text as the Ask check compares it: lower case, no thousands commas.
pub(super) fn flat(t: &str) -> String {
    t.to_lowercase().replace(',', "").replace('\u{2212}', "-")
}

/// The Ask check's evidence, flattened: what the task's latest reading shows. Never a control's number, an earlier
/// reading or another tool's answer (review 9b).
pub(super) fn shown(s: &Screen) -> String {
    let mut out = format!("{}\n{}\n", s.title, s.rows);
    for c in &s.controls {
        out.push_str(&format!("{}\n{}\n", c.name, c.value.as_deref().unwrap_or("")));
    }
    flat(&out)
}

/// Idea 6: the first value an Ask answer states that the window read (flattened by `read_text`) does not have whole.
/// A value only the question gave (`asked`, flattened) may stand only where the sentence says it is not there
/// ("Order 77 is not on this page."; review 8b).
pub(super) fn unseen(answer: &str, seen: &str, asked: &str) -> Option<String> {
    sentences(answer).into_iter().find_map(|s| {
        // Only the clause that holds the value may deny it: "No discount applies and the total is 999.99" does not
        // (review 9, #11).
        // A comma ends a clause only before a space: "1,234" stays whole (review 9b, #8). "so" and "because" join
        // clauses too: "No discount applies so the total is 999.99" does not deny the total (review 9b, #11).
        let mut l = s.to_lowercase().replace('\u{2019}', "'").replace(", ", ";");
        for w in [" and ", " but ", " so ", " because ", " therefore ", " which "] {
            l = l.replace(w, ";");
        }
        let denies = |v: &str| {
            l.split(';').filter(|c| whole(&flat(c), v)).any(|c| {
                c.contains("n't") || c.split(|c: char| !c.is_alphanumeric()).any(|w| ["not", "no", "cannot"].contains(&w))
            })
        };
        values(s).into_iter().find(|v| !whole(seen, &flat(v)) && !(denies(&flat(v)) && whole(asked, &flat(v))))
    })
}

/// `v` stands whole in `hay`: "399.75" is not in "1399.75", nor "12" in "12.5" (review 8b).
pub(super) fn whole(hay: &str, v: &str) -> bool {
    let part = |c: Option<char>, d: Option<char>| {
        c.is_some_and(|c| c.is_alphanumeric() || (matches!(c, '.' | ',') && d.is_some_and(|d| d.is_ascii_digit())))
    };
    !v.is_empty()
        && hay.match_indices(v).any(|(i, _)| {
            let (mut back, mut fwd) = (hay[..i].chars().rev(), hay[i + v.len()..].chars());
            let (b1, b2) = (back.next(), back.next());
            // A minus sign before it makes another value: "1399.75" is not "-1399.75" (review 9b, #11).
            let sign = b1 == Some('-') && b2.is_none_or(|c| !c.is_alphanumeric()) && v.starts_with(|c: char| c.is_ascii_digit());
            !sign && !part(b1, b2) && !part(fwd.next(), fwd.next())
        })
}

/// Sentences: a dot ends one only before a space or the end, so "399.75" stays whole.
pub(super) fn sentences(t: &str) -> Vec<&str> {
    let mut out = vec![];
    let mut from = 0;
    for (i, c) in t.char_indices() {
        let next = t[i + c.len_utf8()..].chars().next();
        if matches!(c, '.' | '!' | '?') && next.is_none_or(char::is_whitespace) {
            out.push(&t[from..i + 1]);
            from = i + 1;
        }
    }
    if from < t.len() {
        out.push(&t[from..]);
    }
    out
}

/// "I pressed it.", "Done, I clicked the button for you.": the words after the verb name no control.
fn nameless(sentence: &str, verb: &str) -> bool {
    const NAMELESS: &[&str] = &[
        "it", "that", "this", "them", "both", "the", "a", "button", "buttons", "link", "icon", "key", "on", "for", "you", "now",
        "as", "asked", "once", "there",
    ];
    let rest = sentence.split_once(verb).map_or("", |(_, rest)| rest);
    rest.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).all(|w| NAMELESS.contains(&w))
}

/// The first sentence that says a press ran which is not among the steps that really ran ("Press Save note").
/// A result ("Sent.", "Your email went out.") needs a press Hands proved, not only one it sent.
pub(super) fn unbacked(text: &str, ran: &[(String, bool)]) -> Option<String> {
    const SAID: [(&str, &str); 13] = [
        ("pressed", ""),
        ("clicked", ""),
        ("tapped", ""),
        ("saved", "save"),
        ("sent", "send"),
        ("submitted", "submit"),
        ("printed", "print"),
        ("deleted", "delete"),
        ("posted", "post"),
        ("renamed", "f2"),
        ("went out", "send"),
        ("delivered", "send"),
        ("emailed", "send"),
    ];
    let presses: Vec<(String, bool)> =
        ran.iter().filter_map(|(w, proven)| Some((w.strip_prefix("Press ")?.to_lowercase(), *proven))).collect();
    let pressed = |verb: &str, stem: &str, l: &str| {
        presses.iter().any(|(p, proven)| match stem {
            // r41: words that name no control are true of any press that ran.
            "" => l.contains(p.as_str()) || nameless(l, verb),
            _ => {
                *proven
                    && (p.contains(stem) || (stem, p.as_str()) == ("save", "ctrl+s") || (stem, p.as_str()) == ("print", "ctrl+p"))
            }
        })
    };
    text.split_inclusive(['.', '!', '?'])
        .map(str::trim)
        .filter(|s| !s.is_empty() && !s.ends_with('?'))
        .find(|s| {
            let l = s.to_lowercase().replace('\u{2019}', "'");
            let w: Vec<&str> = l.split(|c: char| !c.is_alphanumeric() && c != '\'').filter(|w| !w.is_empty()).collect();
            !w.iter().any(|x| *x == "not" || x.ends_with("n't"))
                && SAID.iter().any(|(v, stem)| says(&l, v) && !pressed(v, stem, &l))
        })
        .map(String::from)
}

/// What the person asked for and Hands has not proven yet, as the line that tells the AI to do it now.
pub(super) fn still_to_do(
    effects: &[Effect],
    order: &[i32],
    before: &[Item],
    did: &[Did],
    screen: Option<&Screen>,
) -> Option<String> {
    // Mid-task the screen may predate the last steps, so it cannot veto the journal: only the final read can.
    let alone = crate::effects::missing(effects, order, before, did, &[]);
    let mut todo = crate::effects::missing(effects, order, before, did, screen.map_or(&[][..], |s| &s.controls[..]));
    // r41: what was pressed once is never ordered again: a page would print twice, a message go out twice.
    todo.retain(|e| alone.iter().any(|a| std::ptr::eq(*a, *e)) && !e.tried(did));
    (!todo.is_empty()).then(|| {
        let todo: Vec<String> = todo.iter().map(|e| clean(&e.todo(false))).collect();
        format!(
            "Not finished: the person asked to {}, and Hands has no proof of it. Do it now with the act tool.",
            todo.join("; ")
        )
    })
}

/// The AI's words without any press that did not run; then what did run, from Hands' answers.
pub(super) fn journal_only(text: &str, ran: &[(String, bool)]) -> String {
    let mut out = String::new();
    let mut dropped = false;
    for s in text.split_inclusive(['.', '!', '?']).filter(|s| !s.trim().is_empty()) {
        match unbacked(s, ran) {
            Some(_) => dropped = true,
            None => out.push_str(s),
        }
    }
    if dropped {
        let did: Vec<&str> = ran.iter().map(|(w, _)| w.as_str()).collect();
        out.push_str(&match did.is_empty() {
            true => format!(" {}", ledger::NOT_DONE),
            false => format!(" What I did: {}.", did.join(", ")),
        });
    }
    out.trim_start().to_string()
}

/// The hold tool as one act step: keys held, or a mouse button held at a point of the last picture.
/// Hands lets go after `ms`, on stop and on error, and asks as it does for keys and clicks.
/// The checked file step that writes a text file the person asked for (audit row 19).
pub(super) fn write_step(args: &Value, kit: &Kit) -> Result<Value, String> {
    if kit.may("write_file", false, None) != May::Run {
        return Err("The person did not ask about a file.".into());
    }
    let path = args["path"].as_str().map(str::trim).filter(|p| !p.is_empty()).ok_or("Give the file's full path.")?;
    let text = args["text"].as_str().ok_or("Give the text to write.")?;
    let op = FileOp::Write { path: path.into(), text: text.into(), append: args["append"].as_bool().unwrap_or(false) };
    Ok(json!({"steps": [{"target": Target::Nothing, "action": Act::Do(Action::File(op))}]}))
}

pub(super) fn hold_step(args: &Value, pic: Option<&Pic>, most_s: u64) -> Result<Value, String> {
    let ms = args["ms"]
        .as_u64()
        .filter(|m| (1..=most_s * 1000).contains(m))
        .ok_or(format!("ms must be 1 to {} (at most {most_s} s).", most_s * 1000))? as u32;
    if let Some(keys) = args["keys"].as_str().map(str::trim).filter(|k| !k.is_empty()) {
        if !is_keys(keys) {
            return Err(format!("\"{}\" are not keys. Give keys like shift, w or ctrl+alt.", clean(keys)));
        }
        let action = Act::Do(Action::HoldKeys { keys: keys.into(), ms });
        return Ok(json!({"steps": [{"target": Target::Nothing, "action": action}]}));
    }
    let p = pic.ok_or("To hold a mouse button, take a picture with look first, then give x and y on it.")?;
    let at = |k: &str| args[k].as_u64().and_then(|v| u32::try_from(v).ok());
    let (Some(x), Some(y)) = (at("x"), at("y")) else { return Err("Give keys, or x and y on the last picture.".into()) };
    if x >= p.width || y >= p.height {
        return Err(format!("That point is outside the last picture ({}x{}).", p.width, p.height));
    }
    let button = match args["button"].as_str() {
        Some("right") => Button::Right,
        Some("middle") => Button::Middle,
        _ => Button::Left,
    };
    let at = picture_to_screen(p.source, p.width, p.height, x, y);
    let target = Target::Point { shot: p.shot.clone(), x: x as i32, y: y as i32 };
    Ok(json!({"steps": [{"target": target, "action": Act::Do(Action::HoldButton { at, button, ms })}]}))
}

/// What a step must lead to when the AI did not say: its own text, or its own switch position.
pub(super) fn own_result(action: &Act) -> Option<Expect> {
    match action {
        Act::Do(Action::SetText(t)) => Some(Expect::TextIs(t.clone())),
        Act::Do(Action::SetSwitch(on)) => Some(Expect::SwitchIs(*on)),
        _ => None,
    }
}

/// Small local models often send one bare step, or put JSON inside strings. Only the shape is
/// repaired here; Hands still checks every step.
pub(super) fn steps_of(args: &Value) -> Value {
    let open = |v: &Value| match v {
        Value::String(s) => serde_json::from_str(s.trim()).unwrap_or_else(|_| v.clone()),
        _ => v.clone(),
    };
    let steps = open(if args.get("steps").is_some() { &args["steps"] } else { args });
    let mut list = match steps {
        Value::Array(a) => a.iter().map(open).collect(),
        one => vec![one],
    };
    for step in &mut list {
        if let Some(full) = from_simple(step) {
            *step = full;
        } else if let Some(o) = step.as_object_mut() {
            o.values_mut().for_each(|v| *v = open(v));
        }
    }
    Value::Array(list)
}

impl Planner {
    /// What the request asks for, read with the boxes on screen, and the window as it was before anything ran.
    pub(super) fn what_was_asked(&self, run: &mut Running<'_>) {
        // Every effect the request names: the task is verified only when Hands proved each one.
        // r8e: "fill in City Dhaka" reads by the boxes on screen ("City: Dhaka").
        run.named = run
            .screen
            .as_ref()
            .map_or_else(|| run.request.to_string(), |s| crate::effects::with_names(run.request, &s.controls, &s.title));
        run.named = run.screen.as_ref().map_or(run.named.clone(), |s| facts::own_rows(&run.named, &s.controls));
        run.effects = match self.mode {
            // A file action is done on disk; clicking File Explorer stays the fallback.
            Mode::Act if !run.files.is_empty() => run.files.iter().cloned().map(Effect::File).collect(),
            Mode::Act => crate::files::asked(run.request).map_or_else(
                || crate::effects::asked(&run.named),
                |op| vec![Effect::File(crate::files::settle(op.clone()).unwrap_or(op))],
            ),
            _ => vec![],
        };
        // The order the request asks for, one key per effect (a file action is one effect, so its key is moot).
        run.order = match run.files.len() {
            0 => crate::effects::order(&run.named),
            n => (0..n as i32).collect(),
        };
        // What the person asked for, in any mode: words about it wait until Hands has answered.
        run.spoken = crate::effects::asked(&run.named);
        // The window as it was: an append must keep what was there (review 7, #5).
        run.was = run.screen.as_ref().map(|s| s.controls.clone()).unwrap_or_default();
    }
}

impl Planner {
    /// r33y: a file named with its folder that is not there, or two that fit: one short question, nothing done.
    pub(super) async fn file_question(&self, run: &mut Running<'_>, on: &mut (dyn FnMut(Update) + Send)) -> Option<()> {
        // r38a: how many, the newest, a file by name, its second line: fixed code looks, no AI. Only for the person.
        if self.origin == crate::access::Origin::Person
            && let Some(look) = crate::files::looked(run.request)
            && let Some(said) = self.look_in_files(look).await
        {
            // Names and lines of files are outside words for later turns (r31j).
            self.kit.saw(true);
            run.report.reply = said;
            on(Update::Say(run.report.reply.clone()));
            run.stage(on, "files");
            return None;
        }
        let settled = match crate::files::several(run.request).filter(|_| self.mode == Mode::Act) {
            Some(Ok(all)) => {
                // Every word of the order was read.
                (run.files, run.covered) = (all, true);
                return Some(());
            }
            Some(Err(q)) => Some(Err(q)),
            None => crate::files::asked(run.request).filter(|_| self.mode == Mode::Act).map(crate::files::settle),
        };
        // r39l: words no fixed phrase knows, a name that is not there, or several parts: the small AI fills them in.
        if !matches!(settled, Some(Ok(_))) || plan::clauses(run.request).len() > 1 {
            match self.told_files(run, on).await {
                Some(true) => return None,
                Some(false) => return Some(()),
                None => {}
            }
        }
        let Some(Err(q)) = settled else { return Some(()) };
        run.report.reply = q;
        on(Update::Say(run.report.reply.clone()));
        None
    }

    /// r39l: an order or a question about files in free words. Some(true): answered or asked back; Some(false): its
    /// file actions are in `run.files`; None: not about files.
    async fn told_files(&self, run: &mut Running<'_>, on: &mut (dyn FnMut(Update) + Send)) -> Option<bool> {
        use crate::files::told::{self, Told};
        let own = self.mode == Mode::Act && self.origin == crate::access::Origin::Person && self.model.small();
        if !own || run.blind || run.source.is_some() || !told::about(run.request) {
            return None;
        }
        let (words, folders) = (run.request.to_string(), self.kit.folders.clone());
        let place = tokio::task::spawn_blocking(move || told::place(&words, &folders)).await.ok()?;
        // Another program's window is named, or File Explorer shows the folder: the steps in the window know it.
        let explorer = |w: &sc_core::protocol::Win| w.program.to_lowercase().ends_with("explorer.exe");
        let shown = run.ws.iter().find(|w| Some(w.window) == run.bound || run.bound.is_none() && w.front);
        if run.bound.is_some() && !shown.is_some_and(explorer)
            || place.dir.is_none() && (shown.is_some_and(explorer) || !crate::effects::asked(run.request).is_empty())
            || !self.load_model(run, on).await
        {
            return None;
        }
        let req = Request {
            system: told::PROMPT.into(),
            tools: vec![],
            msgs: vec![small::user(&place.text())],
            max_tokens: 300,
            format: Some(told::schema()),
        };
        run.until = Some(tokio::time::Instant::now() + super::task::FIRST_LIMIT);
        run.report.calls += 1;
        let out = decide::json_in(&self.decide_call(run, &req).await.ok()?.text)?;
        let (mut said, mut acts, mut left) = (vec![], vec![], vec![]);
        match place.told(&out, facts::asks_only(run.request), &self.kit.folders)? {
            // With no folder named the AI's own finder may still know.
            Err(_) if place.dir.is_none() => return None,
            Err(q) => said.push(q),
            Ok(all) => {
                // r39x: "count the pdfs and delete a.txt" answered with a count alone is not all of it.
                if all.iter().all(|t| matches!(t, Told::Look(_))) && !facts::asks_only(run.request) {
                    let known: Vec<String> =
                        all.iter().flat_map(|t| if let Told::Look(l) = t { proven::by_look(l) } else { vec![] }).collect();
                    left = proven::left_on_files(&place.said, &known);
                }
                for t in all {
                    match t {
                        Told::Do(op) => acts.push(op),
                        Told::Look(l) if !acts.is_empty() => run.then_look.push(l),
                        Told::Look(l) => said.push(self.look_in_files(l).await?),
                    }
                }
            }
        }
        // Names and lines of files are outside words for later turns (r31j).
        self.kit.saw(true);
        run.files = acts;
        if !left.is_empty() {
            said.push(format!("I did not do this: \"{}\".", left.join("\", \"")));
            run.report.outcome = Some(Outcome::PartlyDone);
        }
        if !said.is_empty() {
            run.report.reply = said.join("\n");
            on(Update::Say(run.report.reply.clone()));
        }
        Some(run.files.is_empty())
    }

    /// What the same words ask about files once the file actions are done.
    pub(super) async fn look_after(&self, run: &mut Running<'_>, on: &mut (dyn FnMut(Update) + Send)) {
        if run.report.halted.is_some() {
            return;
        }
        for l in std::mem::take(&mut run.then_look) {
            let said = self.look_in_files(l).await.unwrap_or("I could not look in that folder.".into());
            on(Update::Say(format!(" {said}")));
            run.report.reply = format!("{} {said}", run.report.reply);
        }
    }

    /// The answer from disk. None: too much for fixed code, the AI has its own file tools.
    async fn look_in_files(&self, look: crate::files::Look) -> Option<String> {
        use crate::files::{Ask, answer, read_lines, the_file};
        let folders = self.kit.folders.clone();
        let work = move || match &look.ask {
            Ask::Read(p, lines) => Some(the_file(p, look.dir.as_deref(), &folders).map(|f| (f, *lines))),
            _ => answer(&look, &folders, std::time::SystemTime::now()).map(Err),
        };
        // r39g: a drive that does not answer at all never holds the request.
        let looked = tokio::time::timeout(2 * crate::files::SLOW, tokio::task::spawn_blocking(work)).await;
        match looked.ok()?.ok()?? {
            Err(said) => Some(said),
            Ok((path, lines)) => match self.kit.text_of(path.clone()).await {
                Ok(Ok(t)) => read_lines(&path.file_name()?.to_string_lossy(), &t, lines),
                Ok(Err(why)) | Err(why) => Some(why),
            },
        }
    }
}

/// The same calls, steps too, on a window whose read controls did not change (review 6, #15): the third time they are
/// not run, the fourth time we stop (true).
pub(super) fn same_again(run: &mut Running<'_>, answer: &Answer, small: bool) -> bool {
    let sig: String = answer.calls.iter().map(|c| format!("{}{}", c.name, c.args)).collect();
    let seen = run.screen.as_ref().map_or(0, |s| {
        let mut h = std::hash::DefaultHasher::new();
        std::hash::Hash::hash(&format!("{}{:?}", s.window, s.controls), &mut h);
        std::hash::Hasher::finish(&h)
    });
    run.same = match std::mem::take(&mut run.same) {
        (s, n, d) if s == sig && d == seen => (s, n + 1, d),
        _ => (sig, 0, seen),
    };
    if run.same.1 >= 3 {
        // r38b: nothing was done at all, so what is missing is asked.
        run.report.halted = Some(match run.report.ran.is_empty() && run.pc_steps.is_empty() && small {
            true => "I could not find a way to do that.".into(),
            false => "I kept trying the same thing and nothing changed, so I stopped.".into(),
        });
        return true;
    }
    false
}

impl Planner {
    /// Review 12, #4: words said alongside calls are checked too; a value the window does not show goes.
    pub(super) fn unseen_beside_calls(&self, run: &mut Running<'_>, answer: &Answer, before: usize) {
        let seen = run.screen.as_ref().filter(|_| self.mode == Mode::Ask).map(shown);
        if !answer.calls.is_empty()
            && let Some(seen) = seen.as_deref()
            // Only held text can go; from this reply on, since words said before cannot be taken back.
            && let Some(at) = run.held_at.map(|h| h.max(before))
            && run.report.reply.get(at..).is_some_and(|t| unseen(t, seen, &run.asked_flat).is_some())
        {
            let kept: String =
                sentences(&run.report.reply[at..]).into_iter().filter(|x| unseen(x, seen, &run.asked_flat).is_none()).collect();
            run.report.reply.truncate(at);
            run.report.reply.push_str(&kept);
        }
    }

    /// A reply with no calls. Idea 6 and the journal: a value the window does not show, or a press Hands did not run,
    /// is told to the AI once. True: the AI is asked again; false: the reply stands, or the task stops.
    pub(super) async fn answer_alone(&self, run: &mut Running<'_>, answer: &Answer, before: usize) -> bool {
        let seen = run.screen.as_ref().filter(|_| self.mode == Mode::Ask).map(shown);
        // Idea 6: a value the window does not show is read for once more, then the AI may answer again once;
        // after that the sentences with it go and the person hears plainly that it was not found.
        if let Some(seen) = seen
            && unseen(&answer.text, &seen, &run.asked_flat).is_some()
        {
            let now = self.reread(&mut run.screen, None, false).await;
            let at = run.held_at.filter(|h| *h >= before).unwrap_or(before);
            // The window or tab changed under the reread: nothing left to check the answer against, so no retry
            // runs unchecked (review 10, #6).
            if run.screen.is_none() {
                run.report.reply.truncate(at);
                run.held_at = run.held_at.filter(|h| *h < before);
                run.report.halted = Some("I could not check that answer: the page changed.".into());
                return false;
            }
            let seen = run.screen.as_ref().map(shown).unwrap_or_default();
            if !run.told_unseen && unseen(&answer.text, &seen, &run.asked_flat).is_some() {
                run.told_unseen = true;
                run.report.reply.truncate(at);
                run.held_at = run.held_at.filter(|h| *h < before);
                run.req.msgs.push(Msg::User(vec![Part::Text(format!(
                    "{now}\nYour answer states a value that is not in the window read. Answer only with what the window shows, or say plainly that it was not found."
                ))]));
                return true;
            }
            if let Some(tail) =
                run.report.reply.get(at..).filter(|t| unseen(t, &seen, &run.asked_flat).is_some()).map(String::from)
            {
                let kept: String = sentences(&tail).into_iter().filter(|x| unseen(x, &seen, &run.asked_flat).is_none()).collect();
                run.report.reply.truncate(at);
                run.report.reply.push_str(
                    format!("{} I could not find that in the window, so I will not guess.", kept.trim_end()).trim_start(),
                );
                run.held_at.get_or_insert(at);
            }
        }
        // A press the journal does not have: the AI is told once and may still do it.
        if self.mode == Mode::Act
            && run.task.is_some()
            && !run.told_journal
            && let Some(bad) = unbacked(&answer.text, &run.report.ran)
                .map(|b| format!("You said \"{}\", but that did not happen.", clean(&b)))
                .or_else(|| {
                    still_to_do(&run.effects, &run.order, &run.was, &run.report.did, run.screen.as_ref())
                        .filter(|_| !answer.text.trim_end().ends_with('?'))
                })
        {
            run.told_journal = true;
            run.report.reply.truncate(before);
            let ran: Vec<&str> = run.report.ran.iter().map(|(w, _)| w.as_str()).collect();
            run.req.msgs.push(Msg::User(vec![Part::Text(format!(
                "Hands' journal shows only these steps ran: {}. {bad} Do what is still missing with the act tool, or say plainly what was not done.",
                if ran.is_empty() { "none".into() } else { ran.join(", ") },
            ))]));
            return true;
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A step the AI claims that never ran is taken back in brain's one sentence, which the joined replies know too.
    #[test]
    fn a_claimed_step_that_never_ran_is_taken_back() {
        assert_eq!(journal_only("I clicked Send.", &[]), ledger::NOT_DONE);
    }

    fn row(n: u32, name: &str) -> Item {
        let (kind, area) = (Kind::ListItem, [0, n as i32, 10, 10]);
        Item { n, kind, name: name.into(), value: None, area, enabled: true, on: None, password: false }
    }

    /// Two rows named in one order: a step on either is right. One not named, or said not to be taken, is not.
    #[test]
    fn each_row_the_order_names_may_be_taken() {
        let rows = [row(1, "Rafi"), row(2, "N1E6"), row(3, "Ann")];
        let why = |n: u32, request: &str| {
            let step = json!([{"target": {"number": n}, "action": {"do": "Select"}}]);
            impossible(&serde_json::from_value::<Vec<StepIn>>(step).unwrap(), &rows, request, &[])
        };
        for both in ["message N1E6 hello and message Rafi hi", "select Rafi and N1E6"] {
            assert_eq!((why(1, both), why(2, both)), (None, None), "{both}");
            assert!(why(3, both).is_some_and(|w| w.contains("the person named 1 \"Rafi\", not \"Ann\"")), "{both}");
        }
        assert!(why(2, "select Rafi, not N1E6").is_some());
    }
}
