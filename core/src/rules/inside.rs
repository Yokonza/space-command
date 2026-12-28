//! The rule for a step the guards let through: steps that act outside a window, then a terminal, then the window's own.

use super::*;
use std::path::Path;

pub(super) fn inside(step: &Step, seen: &Seen) -> Rule {
    let program = file_name(&seen.program).to_lowercase();
    let program = program.as_str();
    let title = plain(&seen.window_title);

    // These two do not act inside a window, so window rules do not apply to them.
    if let Some(rule) = outside_window(step, seen) {
        return rule;
    }

    if program.is_empty() {
        return Never { why: UNKNOWN };
    }
    // Secrets come before the terminal: its refusal is lifted for a window the person asked for, theirs is not.
    if code_box(seen) {
        return Never { why: SECRETS };
    }
    let looking = matches!(step.action, Action::Scroll { .. } | Action::Wheel { .. } | Action::Hover { .. });
    if !looking && payment(seen) {
        return Never { why: PAYMENTS };
    }
    if terminal(seen) {
        return in_terminal(&step.action);
    }

    let name = plain(&seen.name);
    let typing = matches!(seen.kind, Kind::Edit | Kind::Document | Kind::ComboBox);
    in_window(step, seen, program, &title, &name, typing, looking)
}

/// A command, a file change, opening an app or a link: the rule, or None for a step inside a window.
fn outside_window(step: &Step, seen: &Seen) -> Option<Rule> {
    Some(match &step.action {
        // Audit row 1: a command the person asked for shows and asks; one the AI chose on its own is refused.
        Action::RunCommand { by_person: true, .. } => AlwaysAsk { why: "a command can do anything on this PC" },
        Action::RunCommand { .. } => Never { why: "a command runs only when you ask for one" },
        Action::File(op) => file_change(op),
        Action::OpenApp { path, by_person } => open_app(path, *by_person, seen),
        Action::OpenLink { url, by_person: true } if typed_link(url) => Free,
        Action::OpenLink { url, by_person } => open_link(url, *by_person),
        _ => return None,
    })
}

/// A file change: deleting, outside the user folders, runnable names, patterns and replacing always ask.
fn file_change(op: &FileOp) -> Rule {
    match op {
        FileOp::Recycle { permanent: true, .. } => AlwaysAsk { why: "deleting for good cannot be undone" },
        FileOp::Recycle { .. } => AlwaysAsk { why: "deleting always asks, even to the Recycle Bin" },
        _ if !op.paths().iter().all(|p| in_user_folders(p)) => AlwaysAsk { why: "this is outside your user folders" },
        FileOp::Rename { to, .. } if runnable(to) => AlwaysAsk { why: "the new name is a file that can run" },
        // Audit row 20: what the person asked for, shown first, as it is hard to undo.
        _ if op.pattern() => AlwaysAsk { why: "this acts on every file that matches" },
        FileOp::Move { replace: true, .. } | FileOp::Copy { replace: true, .. } => {
            AlwaysAsk { why: "this replaces what is there" }
        }
        FileOp::Write { path, .. } if runnable(&path.to_string_lossy()) => AlwaysAsk { why: "this writes a file that can run" },
        FileOp::Write { path, append: false, .. } if path.exists() => AlwaysAsk { why: "this replaces what the file holds" },
        _ => AskOnce { scope: "change files in your user folders".into() },
    }
}

/// Opening a program: security tools never, named or Start menu programs freely, anything else asks.
fn open_app(path: &Path, by_person: bool, seen: &Seen) -> Rule {
    let full = path.to_string_lossy().to_lowercase();
    let app = file_name(&full);
    if SECURITY_PROGRAMS.contains(&app) {
        Never { why: SECURITY }
    } else if by_person && (TERMINALS.contains(&app) || (app.ends_with(".exe") && installed(&full))) {
        // Audit row 16: a terminal or an installed program the person named.
        Free
    } else if seen.in_start_menu && app.ends_with(".exe") && !TERMINALS.contains(&app) {
        Free
    } else if seen.in_start_menu
        && path.to_string_lossy().to_lowercase().starts_with("shell:appsfolder\\")
        && !["terminal", "powershell", "cmd", "console"].iter().any(|t| app.contains(t))
    {
        // A Store app from the list Windows itself shows in Start.
        Free
    } else {
        AlwaysAsk { why: "this program can run commands or is not in the Start menu" }
    }
}

/// Opening a web address that is not a typed link of the person's own.
fn open_link(url: &str, by_person: bool) -> Rule {
    match site(url) {
        Err(rule) => rule,
        Ok(_) if by_person => Free,
        Ok(_) if url.contains(['?', '#', '%']) => AlwaysAsk { why: "this web address carries extra data" },
        Ok(_) if runnable(url.trim_end_matches('/')) && url.matches('/').count() > 2 => {
            AlwaysAsk { why: "this web address downloads a program" }
        }
        Ok(site) => AskOnce { scope: format!("open {site}") },
    }
}

/// In a terminal only looking and moving the window are allowed; closing asks.
fn in_terminal(action: &Action) -> Rule {
    match action {
        Action::Scroll { .. } | Action::Wheel { .. } | Action::Hover { .. } => Free,
        Action::Window(WindowAction::Close) => AlwaysAsk { why: "closing a terminal can end what runs in it" },
        Action::Window(_) => Free,
        _ => Never { why: TERMINAL_ONLY },
    }
}

/// A step inside an ordinary window, once secrets and payments are ruled out.
fn in_window(step: &Step, seen: &Seen, program: &str, title: &str, name: &str, typing: bool, looking: bool) -> Rule {
    let scope = |what: &str| AskOnce { scope: format!("{what} in {} (process {})", seen.program, seen.process) };
    match &step.action {
        _ if looking => Free,
        // A star or dot in the title usually means unsaved changes.
        Action::Window(WindowAction::Close) if seen.window_title.contains(['*', '●']) => {
            AlwaysAsk { why: "this window may have unsaved changes" }
        }
        Action::Window(_) => Free,
        Action::Rename { .. } if program != "explorer.exe" => Never { why: "renaming files works only in File Explorer" },
        Action::Rename { to, .. } if runnable(to) => AlwaysAsk { why: "the new name is a file that can run" },
        Action::Rename { .. } => scope("rename files"),
        // Choosing a message or file in a list is harmless, whatever its text says.
        // A short name such as "Delete" is a command, not content.
        Action::Select
            if matches!(seen.kind, Kind::ListItem | Kind::TreeItem | Kind::Tab)
                && (name.split_whitespace().count() > 3 || !has_word(name, SERIOUS)) =>
        {
            Free
        }
        Action::Select => press(seen, &scope),
        Action::Press => press(seen, &scope),
        Action::SetSwitch(_) => match press(seen, &scope) {
            Free => scope("edit"),
            other => other,
        },
        Action::Click { times, .. } if *times > 1 && runnable(&seen.name) => {
            AlwaysAsk { why: "opening this file can run a program" }
        }
        Action::Drag { .. } if matches!(seen.kind, Kind::ListItem | Kind::TreeItem) => {
            AlwaysAsk { why: "dragging can move files or items" }
        }
        // A canvas, a game board or a drawing: one yes covers this window for this task (owner's wish).
        Action::Click { .. } | Action::Drag { .. } | Action::HoldButton { .. } if unnamed_spot(seen, name, program, title) => {
            AskOnce {
                scope: format!(
                    "click spots without a name in \"{}\" (window {}, process {})",
                    seen.window_title, seen.window, seen.process
                ),
            }
        }
        Action::Click { .. } | Action::Drag { .. } | Action::HoldButton { .. } => press(seen, &scope),
        Action::Type(text) if text.contains(['\n', '\r']) => AlwaysAsk { why: "a new line can send" },
        Action::SetText(text) | Action::Type(text) | Action::Append(text) => text_entry(text, seen, typing, &scope),
        Action::Keys(combo) | Action::HoldKeys { keys: combo, .. } => keys(combo, seen, &scope),
        Action::OpenApp { .. }
        | Action::OpenLink { .. }
        | Action::RunCommand { .. }
        | Action::File(_)
        | Action::Scroll { .. }
        | Action::Wheel { .. }
        | Action::Hover { .. } => unreachable!("handled above"),
    }
}

/// A spot with no name and no control kind, outside mail, chat and money windows: a canvas or a board.
fn unnamed_spot(seen: &Seen, name: &str, program: &str, title: &str) -> bool {
    !name.chars().any(char::is_alphabetic)
        && !matches!(seen.kind, Kind::Button | Kind::Link | Kind::MenuItem | Kind::CheckBox | Kind::RadioButton | Kind::ComboBox)
        && !SERIOUS_PROGRAMS.contains(&program)
        && !serious_title(title)
}

/// Text to set, type or append: code in an address bar and control codes never, runnable names ask.
fn text_entry(text: &str, seen: &Seen, typing: bool, scope: &dyn Fn(&str) -> Rule) -> Rule {
    let start = plain(&one_line(text));
    let start = start.trim_start();
    if address_field(seen) && ["javascript:", "data:", "vbscript:", "file:"].iter().any(|s| start.starts_with(s)) {
        Never { why: "this text can run code in an address bar" }
    } else if text.chars().any(|c| c == '\u{1b}' || c == '\0') {
        Never { why: "this text contains control codes" }
    } else if !text.contains('\n') && runnable(text) {
        AlwaysAsk { why: "this names a file that can run" }
    } else if typing {
        scope("edit")
    } else {
        AlwaysAsk { why: "this is not a normal text field" }
    }
}

/// An address or link box, where "javascript:" or "file:" runs or opens something (row 13).
fn address_field(seen: &Seen) -> bool {
    let id = seen.automation_id.to_lowercase();
    has_word(&plain(&seen.name), &["address", "url", "location", "link", "omnibox"])
        || ["address", "url", "omnibox", "location"].iter().any(|w| id.contains(w))
}

/// A link the person typed with its own scheme: "ms-settings:display", "mailto:", "steam://", "file:///" (row 14).
fn typed_link(url: &str) -> bool {
    let Some((scheme, rest)) = url.split_once(':') else { return false };
    let ok = scheme.len() >= 2
        && scheme.starts_with(|c: char| c.is_ascii_alphabetic())
        && scheme.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'));
    ok && !rest.is_empty()
        && !url.chars().any(|c| c.is_control() || c.is_whitespace())
        && !["javascript", "vbscript", "data", "http", "https"].contains(&scheme.to_lowercase().as_str())
}
