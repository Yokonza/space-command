//! The permission rules (plan, section 8). Fixed code: no AI, note or web page can change them.
//!
//! The order matters: "never" first, then "always ask", then "free", and everything
//! that is left over asks once. Anything we cannot understand asks every time.

use crate::result::Proof;
use crate::step::{Action, Expect, FileOp, Kind, Seen, Step, WindowAction};
use serde::{Deserialize, Serialize};

mod field;
mod folders;
mod inside;
mod orders;
#[cfg(test)]
pub(crate) mod tests;
mod windows;
mod words;

use field::{code_box, payment};
pub use field::{says_terminal, secret_box, terminal};
pub use folders::{Access, KNOWN_FOLDERS, access, folder_rules, in_user_folders, never_under};
use inside::inside;
pub use orders::Asked;
use windows::*;
pub use windows::{never_touch, never_touch_refusal, private_window, title_names};
use words::*;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Rule {
    Free,
    /// One yes covers this scope for the current task.
    AskOnce {
        scope: String,
    },
    AlwaysAsk {
        why: &'static str,
    },
    Never {
        why: &'static str,
    },
}
use Rule::{AlwaysAsk, AskOnce, Free, Never};

/// Setting `control.trust`: how often the person is asked. Only the person sets it; Hands applies it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Trust {
    /// Ask before serious things: what would ask once is free.
    #[default]
    Serious,
    /// Ask once per program and task.
    EachApp,
    /// Ask before every step that changes something.
    Always,
    /// Setting `control.access` "full" (r25a): no question from our own rules; what they refuse stays refused.
    Full,
}

/// Programs that run what is typed. The person opens one by its name (`open_app`), an AI is asked for.
const TERMINALS: &[&str] = &[
    "cmd.exe",
    "powershell.exe",
    "pwsh.exe",
    "powershell_ise.exe",
    "windowsterminal.exe",
    "wt.exe",
    "conhost.exe",
    "openconsole.exe",
    "wsl.exe",
    "bash.exe",
    "mintty.exe",
    "alacritty.exe",
    "wezterm-gui.exe",
    "python.exe",
    "pythonw.exe",
    "node.exe",
    "wscript.exe",
    "cscript.exe",
    "mshta.exe",
];
/// More terminals, only for what may be typed in them: opening one goes by the rule for every other program.
const TYPED_TERMINALS: &[&str] = &[
    "putty.exe",
    // The terminal and the PuTTY fork.
    "kitty.exe",
    "conemu.exe",
    "conemu64.exe",
    "cmder.exe",
    "tabby.exe",
    "hyper.exe",
    "mobaxterm.exe",
    "warp.exe",
    "rio.exe",
    "ghostty.exe",
];
// Refusals that only stop the AI going further (refusal audit, A rows): lifted for what the person named (`rule_asked`).
// Lifted and asked once in Standard: a mistake there is hard to undo.
const ADMIN: &str = "administrator windows are yours to control";
// Windows did not let us look at the program at all, so it may not even be an administrator's.
const UNKNOWN: &str = "I cannot tell which program this is";
const SECURITY: &str = "security settings are yours to change";
const SECRETS: &str = "passwords and codes are yours to type";
const PAYMENTS: &str = "payments are yours to make";
// Lifted and free.
const RUN_BOX: &str = "the Run box can start anything";
const DEVTOOLS: &str = "developer tools can run code in web pages";
const MACRO_CODE: &str = "macros can run code";
const WIN_KEYS: &str = "Windows-key shortcuts can open the Run box";
const DEV_KEYS: &str = "opens developer tools";
const MACRO_KEYS: &str = "opens macros";
const SYSTEM_KEYS: &str = "reaches system controls";
const LIFT_ONCE: &[&str] = &[ADMIN, SECURITY, PAYMENTS];
const LIFT_FREE: &[&str] = &[RUN_BOX, DEVTOOLS, MACRO_CODE, WIN_KEYS, DEV_KEYS, MACRO_KEYS, SYSTEM_KEYS];
const ALWAYS: &str = "you asked me to ask before every change";

fn file_name(path: &str) -> &str {
    path.rsplit(['\\', '/']).next().unwrap_or(path)
}

/// Lower case, with invisible characters removed, so "S\u{200b}end" is still "send". A line break or a tab parts words
/// as a space does; where it is dropped instead, `one_line` goes first.
fn plain(s: &str) -> String {
    s.chars()
        .map(|c| if matches!(c, '\n' | '\r' | '\t') { ' ' } else { c })
        .filter(|c| !c.is_control() && !matches!(*c as u32, 0xAD | 0x200B..=0x200F | 0x202A..=0x202E | 0x2060..=0x2069 | 0xFEFF))
        .flat_map(|c| match c {
            '’' => '\''.to_lowercase(),
            // Full-width letters look the same to a person.
            'Ａ'..='Ｚ' | 'ａ'..='ｚ' => char::from_u32(c as u32 - 0xFEE0).unwrap_or(c).to_lowercase(),
            _ => c.to_lowercase(),
        })
        .collect()
}

/// As an address box, a browser or a file name takes it: "java⏎script:" is "javascript:".
fn one_line(s: &str) -> String {
    s.replace(['\n', '\r', '\t'], "")
}

fn split_words(text: &str) -> impl Iterator<Item = &str> {
    // Vowel signs of Indian scripts and accents are part of a word, though Rust does not call them letters.
    let inside = |c: char| c.is_alphanumeric() || c == '\'' || matches!(c, '\u{0300}'..='\u{036F}' | '\u{0900}'..='\u{0DFF}');
    text.split(move |c: char| !inside(c)).filter(|w| !w.is_empty())
}
fn has_word(text: &str, words: &[&str]) -> bool {
    split_words(text).any(|w| words.contains(&w))
}
fn has_phrase(text: &str, phrases: &[&str]) -> bool {
    let joined = text.split_whitespace().collect::<Vec<_>>().join(" ");
    phrases.iter().any(|p| joined.contains(p))
}

pub(crate) fn runnable(name: &str) -> bool {
    let name = plain(&one_line(name));
    let name = name.trim().trim_matches('"').trim_end_matches(['.', ' ']);
    // "note.txt:hidden.exe" names a hidden stream, so look at every piece.
    file_name(name).split(':').any(|piece| piece.rsplit_once('.').is_some_and(|(_, ext)| RUNNABLE.contains(&ext)))
}

/// The site of a plain web address, or why it may not be opened freely.
fn site(url: &str) -> Result<String, Rule> {
    if url.chars().any(|c| c.is_control() || c.is_whitespace() || c == '\\') {
        return Err(Never { why: "this web address contains hidden or misleading characters" });
    }
    let lower = url.to_lowercase();
    let Some(rest) = lower.strip_prefix("https://").or_else(|| lower.strip_prefix("http://")) else {
        return Err(Never { why: "only normal web addresses can be opened" });
    };
    let host = rest.split(['/', '?', '#']).next().unwrap_or("");
    if host.is_empty() {
        return Err(Never { why: "this web address has no site" });
    }
    if host.contains('@') {
        return Err(Never { why: "this web address hides its real site" });
    }
    Ok(host.to_string())
}

/// Keys must be a known harmless set. Everything else asks or is refused.
fn keys(combo: &str, seen: &Seen, scope: &dyn Fn(&str) -> Rule) -> Rule {
    let mut parts: Vec<String> = combo.to_lowercase().split('+').map(|p| p.trim().to_string()).collect();
    let key = match parts.pop().unwrap_or_default().as_str() {
        // The other names Hands takes for the same two keys, so none slips past its rule.
        "escape" => "esc".into(),
        "return" => "enter".into(),
        k => k.to_string(),
    };
    parts.sort();
    parts.dedup();
    let mods = parts.join("+");
    match (mods.as_str(), key.as_str()) {
        // Windows itself lets only a person press this one.
        ("alt+ctrl", "delete" | "del") => Never { why: "Windows lets only you press Ctrl+Alt+Delete" },
        (m, _) if m.split('+').any(|p| p == "win") => Never { why: WIN_KEYS },
        (_, "win") => Never { why: WIN_KEYS },
        (_, "f12") | ("ctrl+shift", "i" | "j" | "c" | "k") => Never { why: DEV_KEYS },
        ("alt", "f8" | "f11") => Never { why: MACRO_KEYS },
        ("ctrl+shift", "esc" | "enter") => Never { why: SYSTEM_KEYS },
        ("" | "shift", "tab" | "up" | "down" | "left" | "right" | "home" | "end" | "pageup" | "pagedown")
        | ("", "esc" | "volumeup" | "volumedown" | "volumemute" | "playpause" | "nexttrack" | "prevtrack")
        | ("ctrl", "plus" | "minus" | "0" | "t")
        | ("alt", "left" | "right")
        | ("ctrl", "home" | "end" | "f" | "c" | "a" | "tab" | "pageup" | "pagedown")
        | ("ctrl+shift", "tab") => Free,
        ("ctrl", "z" | "y" | "b" | "i" | "u") | ("", "backspace") => scope("edit"),
        // Saving over a *different* file brings up its own question, and that one always asks.
        ("ctrl", "s") => scope("save"),
        ("", "enter") if enter_is_plain(seen) => scope("press Enter in search boxes and documents"),
        ("", "enter") | ("ctrl", "enter") => AlwaysAsk { why: "Enter can send or confirm" },
        _ => AlwaysAsk { why: "this shortcut is not on the known list" },
    }
}

/// Enter in a search or address box, or in a plain document or sheet of an editor. Chat, mail,
/// forms, dialogs and anything unclear do not count.
fn enter_is_plain(seen: &Seen) -> bool {
    let program = file_name(&seen.program).to_lowercase();
    let what = plain(&format!("{} {}", seen.name, seen.automation_id));
    let serious = SERIOUS_PROGRAMS.contains(&program.as_str())
        || serious_title(&plain(&seen.window_title))
        || seen.window_class == "#32770"
        || what.contains("mail");
    let search = matches!(seen.kind, Kind::Edit | Kind::ComboBox) && SEARCH.iter().any(|w| what.contains(w));
    let document = EDITORS.contains(&program.as_str()) && matches!(seen.kind, Kind::Edit | Kind::Document | Kind::Other);
    !serious && (search || document)
}

/// Latin letters, including accented ones.
fn latin(c: char) -> bool {
    c.is_ascii_alphabetic() || matches!(c, '\u{C0}'..='\u{24F}')
}

/// Cyrillic and Greek letters that look like Latin ones, so "Рау" reads as "pay".
fn skeleton(name: &str) -> String {
    name.chars()
        .map(|c| match c {
            'а' | 'α' => 'a',
            'с' | 'ϲ' => 'c',
            'ԁ' => 'd',
            'е' | 'ε' => 'e',
            'һ' => 'h',
            'і' | 'ι' => 'i',
            'ј' => 'j',
            'κ' => 'k',
            'ӏ' => 'l',
            'о' | 'ο' => 'o',
            'р' | 'ρ' => 'p',
            'ѕ' => 's',
            'τ' => 't',
            'υ' => 'u',
            'ν' => 'v',
            'ԝ' => 'w',
            'х' | 'χ' => 'x',
            'у' => 'y',
            _ => c,
        })
        .collect()
}

/// A serious word in English, in one of the larger languages, or in letters that imitate English.
fn serious_name(name: &str) -> bool {
    let skel = skeleton(name);
    has_word(name, SERIOUS)
        || has_word(&skel, SERIOUS)
        || has_word(&skel, PAYMENT)
        || SERIOUS_OTHER.iter().any(|w| name.contains(w))
        || name.split(|c: char| !c.is_alphanumeric()).any(|w| SERIOUS_LATIN.iter().any(|s| w.starts_with(s)))
}

/// r41: a press on this name changes or sends something ("Uninstall", "Share", "Sign"). Not what may stand before a text
/// to read: "OK", "Accept" or "Allow all" on a cookie bar, "Continue reading", "Sign in", "Cancel" alone.
pub fn changes(name: &str) -> bool {
    const ON_THE_WAY: &[&str] = &["ok", "yes", "continue", "proceed", "accept", "agree", "don't", "dont"];
    let name = plain(name).replace("sign in", " ").replace("allow all", " ").replace("don't allow", " ");
    let left: Vec<&str> = split_words(&name).filter(|w| !ON_THE_WAY.contains(w)).collect();
    left != ["cancel"] && serious_name(&left.join(" "))
}

/// Has letters, and no word mixes Latin letters with others (as in "S\u{435}nd").
fn readable(name: &str) -> bool {
    name.chars().any(char::is_alphabetic)
        && name.split_whitespace().all(|w| {
            let letters = w.chars().filter(|c| c.is_alphabetic());
            letters.clone().all(latin) || !letters.clone().any(latin)
        })
}

fn press(seen: &Seen, scope: &dyn Fn(&str) -> Rule) -> Rule {
    let name = plain(&seen.name);
    if serious_name(&name) {
        return AlwaysAsk { why: "this button can send, delete, change or confirm something" };
    }
    // Moving around is free, but only after the name has been checked.
    if matches!(seen.kind, Kind::Tab | Kind::TreeItem) {
        return Free;
    }
    if !readable(&name) {
        return AlwaysAsk { why: "I cannot tell what this button does" };
    }
    match seen.kind {
        Kind::Link if runnable(&name) || DOWNLOAD.iter().any(|w| name.contains(w)) => {
            AlwaysAsk { why: "this link can download a program or write mail" }
        }
        Kind::Link => scope("follow links"),
        _ => scope("press buttons"),
    }
}

/// The rule after the person's `control.trust` setting. Serious steps stay exactly as strict.
pub fn rule_at(step: &Step, seen: &Seen, trust: Trust) -> Rule {
    at(step, seen, trust, rule(step, seen))
}

/// `rule` as the person's trust setting changes it.
pub fn trusted(step: &Step, seen: &Seen, trust: Trust, rule: Rule) -> Rule {
    at(step, seen, trust, rule)
}

fn at(step: &Step, seen: &Seen, trust: Trust, rule: Rule) -> Rule {
    match (trust, rule) {
        // An address the AI chose can carry what it read to a stranger's site, so it still asks once per site.
        (Trust::Serious, r @ AskOnce { .. }) if matches!(step.action, Action::OpenLink { .. }) => r,
        // A spot in a picture, a game or a drawing: nobody can read what it does, so one yes per window or program.
        (Trust::Serious, r @ AskOnce { .. })
            if matches!(step.action, Action::Click { .. } | Action::Drag { .. } | Action::HoldButton { .. })
                && matches!(seen.kind, Kind::Other | Kind::Document)
                && !EDITORS.contains(&file_name(&seen.program).to_lowercase().as_str()) =>
        {
            r
        }
        (Trust::Serious, AskOnce { .. }) | (Trust::Full, AskOnce { .. } | AlwaysAsk { .. }) => Free,
        (Trust::Always, AskOnce { .. }) => AlwaysAsk { why: ALWAYS },
        // Free steps only look or move around, except starting a program.
        (Trust::Always, Free) if matches!(step.action, Action::OpenApp { .. }) => AlwaysAsk { why: ALWAYS },
        (_, r) => r,
    }
}

/// Why a step in a terminal is refused when nobody asked for that terminal (approval.rs swaps in `asked_terminal`).
pub const TERMINAL_ONLY: &str = "terminals take keys only when you ask for that terminal";

/// A step in a terminal the person asked for (audit row 2): keys ask once per window, typed text shows and asks
/// each time (it is a command). Keys that open other programs stay refused.
pub fn asked_terminal(step: &Step, seen: &Seen) -> Rule {
    if secret_box(seen) {
        return Never { why: SECRETS };
    }
    let scope = || AskOnce { scope: format!("use the terminal {} (process {})", seen.window_title, seen.process) };
    match &step.action {
        Action::Type(t) if t.chars().any(|c| c.is_control() && c != '\n' && c != '\t') => {
            Never { why: "this text contains control codes" }
        }
        Action::Type(_) | Action::SetText(_) => AlwaysAsk { why: "typing in a terminal runs commands" },
        Action::Keys(combo) | Action::HoldKeys { keys: combo, .. } => match keys(combo, seen, &|_| scope()) {
            n @ Never { .. } => n,
            _ => scope(),
        },
        Action::Click { .. } | Action::Press | Action::Select => scope(),
        _ => Never { why: TERMINAL_ONLY },
    }
}

/// Folders under Windows that a normal user can write to, so a program there may be a download (SEC-013).
const WINDOWS_WRITABLE: &[&str] = &[
    "temp",
    "tasks",
    "tracing",
    "debug",
    "registration\\crmlog",
    "system32\\tasks",
    "system32\\tasks_migrated",
    "system32\\com\\dmp",
    "system32\\fxstmp",
    "system32\\microsoft\\crypto\\rsa\\machinekeys",
    "system32\\spool\\drivers\\color",
    "system32\\spool\\printers",
    "system32\\spool\\servers",
    "syswow64\\tasks",
    "syswow64\\com\\dmp",
    "syswow64\\fxstmp",
];

/// Under Program Files or Windows, outside the folders anyone can write to: installed, not a download.
fn installed(path: &str) -> bool {
    let p = path.to_lowercase().replace('/', "\\");
    let roots = ["ProgramFiles", "ProgramFiles(x86)", "ProgramW6432", "SystemRoot"]
        .iter()
        .filter_map(std::env::var_os)
        .map(|v| v.to_string_lossy().to_lowercase())
        .chain([r"c:\program files".to_string(), r"c:\program files (x86)".into(), r"c:\windows".into()]);
    let windows = std::env::var("SystemRoot").map_or(r"c:\windows".into(), |w| w.to_lowercase());
    let writable = |rest: &str| WINDOWS_WRITABLE.iter().any(|w| rest.strip_prefix(w).is_some_and(|r| r.starts_with('\\')));
    roots.into_iter().any(|r| {
        let r = r.trim_end_matches('\\');
        let in_windows = r == windows.trim_end_matches('\\') || r == r"c:\windows";
        p.strip_prefix(r)
            .and_then(|rest| rest.strip_prefix('\\'))
            .is_some_and(|rest| !rest.split('\\').any(|c| c == "..") && !(in_windows && writable(rest)))
    })
}

/// `rule_at` for a step of a task the person asked for in `asked` (r26a). What the person named exactly is theirs: it
/// does not ask, and the refusals that only stop the AI going further are lifted for it (payments, administrator
/// windows and security programs still ask once in Standard). What the AI chose on its own keeps `rule_at`.
pub fn rule_asked(step: &Step, seen: &Seen, trust: Trust, asked: &Asked) -> Rule {
    // A command for a "run ..." request that the person did not write out: shown and asked in every mode, Full too
    // (review of r26b, 1, parent's decision).
    if let Action::RunCommand { by_person: true, command, .. } = &step.action
        && !asked.wrote(command)
    {
        return AlwaysAsk { why: "I chose this command myself, so you check it first" };
    }
    let named = asked.names_step(step, seen);
    // Only a payment word matched: one question for this very button in Standard (r26a review, 3). Full presses a
    // purchase the person ordered when the button's other words are general or theirs (owner, r32b).
    let loose = !named && asked.pays_for(seen) && matches!(inside(step, seen), Never { why } if why == PAYMENTS);
    let plain_buy = loose && asked.pays_plainly(seen);
    let lift = |r: &Rule| -> Option<Rule> {
        let Never { why } = r else { return None };
        let once = LIFT_ONCE.contains(why);
        (once || LIFT_FREE.contains(why)).then(|| match trust {
            Trust::Full if !loose || plain_buy => Free,
            Trust::Always => AlwaysAsk { why: ALWAYS },
            _ if *why == PAYMENTS => {
                AskOnce { scope: format!("press \"{}\" in {} (process {})", seen.name, seen.program, seen.process) }
            }
            _ if once => AskOnce { scope: format!("do what you asked in {} (process {})", seen.program, seen.process) },
            _ => Free,
        })
    };
    let step_rule = || {
        let r = inside(step, seen);
        match (named || loose, lift(&r), trust, r) {
            (false, _, _, r) => at(step, seen, trust, r),
            (true, Some(l), ..) => l,
            (true, None, Trust::Always, r) => at(step, seen, trust, r),
            (true, None, _, AlwaysAsk { .. } | AskOnce { .. }) => Free,
            (true, None, _, r) => r,
        }
    };
    match guard(step, seen) {
        None => step_rule(),
        // Only the person's named steps lift a window's guard; the AI's own steps there keep it, even in a window the
        // person named. In the Run box, developer tools and macros only the person's own text or keys (security check).
        Some(g) => match lift(&g) {
            None => g,
            Some(_) if !named => g,
            Some(_)
                if matches!(&g, Never { why } if [RUN_BOX, DEVTOOLS, MACRO_CODE].contains(why))
                    && !matches!(
                        step.action,
                        Action::SetText(_) | Action::Type(_) | Action::Append(_) | Action::Keys(_) | Action::HoldKeys { .. }
                    ) =>
            {
                g
            }
            // The window's one question covers the step, unless the step itself is stricter.
            Some(l @ AskOnce { .. }) => match step_rule() {
                Free | AskOnce { .. } => l,
                r => r,
            },
            Some(_) => step_rule(),
        },
    }
}

pub fn rule(step: &Step, seen: &Seen) -> Rule {
    guard(step, seen).unwrap_or_else(|| inside(step, seen))
}

/// Refusals for the whole window: administrator, security, Run box, developer tools, macros.
fn guard(step: &Step, seen: &Seen) -> Option<Rule> {
    let outside = step.action.outside();
    if seen.administrator {
        return Some(Never { why: if seen.program.is_empty() && !outside { UNKNOWN } else { ADMIN } });
    }
    if outside {
        return None;
    }
    let program = file_name(&seen.program).to_lowercase();
    let (class, title) = (seen.window_class.to_lowercase(), plain(&seen.window_title));
    let why = if SECURITY_PROGRAMS.contains(&program.as_str()) {
        SECURITY
    } else if program == "explorer.exe" && class == "#32770" && title == "run" {
        RUN_BOX
    } else if title.contains("devtools") || title.contains("developer tools") {
        DEVTOOLS
    } else if has_phrase(&title, &["microsoft visual basic"]) || has_word(&title, MACROS) || has_word(&plain(&seen.name), MACROS)
    {
        MACRO_CODE
    } else {
        return None;
    };
    Some(Never { why })
}

/// What this step leads to can only be seen, never read back like a text, a switch or a file.
pub fn only_seen(action: &Action) -> bool {
    matches!(
        action,
        Action::Press
            | Action::Keys(_)
            | Action::HoldKeys { .. }
            | Action::Type(_)
            | Action::Click { .. }
            | Action::Drag { .. }
            | Action::HoldButton { .. }
    )
}

/// How strong the proof must be before this step counts as done.
pub fn needs(step: &Step, seen: &Seen) -> Proof {
    match (&step.action, rule(step, seen)) {
        (Action::Scroll { .. } | Action::Wheel { .. } | Action::Hover { .. }, _) => Proof::Sent,
        // A click on a canvas cannot be read back. A serious click must be seen to do something.
        (Action::Click { .. } | Action::Drag { .. } | Action::HoldButton { .. }, Free | AskOnce { .. }) => Proof::Sent,
        // A plain press, key or typing that promises nothing claims only that it was sent.
        (a, Free | AskOnce { .. }) if only_seen(a) && step.expect == Expect::Nothing => Proof::Sent,
        // r41: asking for more than can be seen stopped every job at its first OK, Continue, Send or Enter.
        (a, _) if only_seen(a) => Proof::ScreenChanged,
        // A link the person asked for: Windows opening it is enough (review 3, point 18).
        (Action::OpenLink { by_person: true, .. }, _) => Proof::Opened,
        (Action::OpenApp { .. } | Action::OpenLink { .. }, _) | (_, Free) => Proof::ScreenChanged,
        _ => Proof::ResultChecked,
    }
}

/// The strongest proof an expected result can give.
pub fn gives(expect: &Expect) -> Proof {
    match expect {
        Expect::TextIs(_) | Expect::SwitchIs(_) | Expect::FileIs { .. } => Proof::ResultChecked,
        Expect::Shows { .. } | Expect::WindowCloses | Expect::ControlAppears { .. } => Proof::ScreenChanged,
        Expect::Nothing => Proof::Sent,
    }
}
