//! What a window or a box is by its names: a terminal, a box for a password or a code, one for a payment. The rule for
//! a step and the marked text (r36o) ask the same.

use super::*;

/// What is typed here runs as a command: known by the program or the window's class, never by a name, which a page
/// writes itself. Only this lifts or gives `TERMINAL_ONLY`.
pub fn terminal(seen: &Seen) -> bool {
    let class = seen.window_class.to_lowercase();
    let program = file_name(&seen.program).to_lowercase();
    TERMINALS.contains(&program.as_str())
        || TYPED_TERMINALS.contains(&program.as_str())
        // Its file name has the edition and the version.
        || program.starts_with("mobaxterm")
        || class.contains("consolewindowclass")
        || class.contains("cascadia_hosting")
}

/// The name or class of a box inside another program says so: xterm's "Terminal input" in VS Code. It only turns the
/// line ends of an AI's text into spaces; no rule is lifted by it.
pub fn says_terminal(name: &str) -> bool {
    let name = plain(name);
    has_word(&name, &["terminal"]) || name.contains("xterm") || name.contains("termcontrol")
}

/// A password or a code. "Pin" is a code in a text field, but an ordinary button everywhere else.
pub(super) fn code_box(seen: &Seen) -> bool {
    let name = plain(&seen.name);
    let typing = matches!(seen.kind, Kind::Edit | Kind::Document | Kind::ComboBox);
    seen.password || has_word(&name, &["password", "passcode", "cvv", "cvc"]) || (typing && has_word(&name, &["pin", "otp"]))
}

pub(super) fn payment(seen: &Seen) -> bool {
    let name = plain(&seen.name);
    has_word(&name, PAYMENT) || has_phrase(&name, PAYMENT_PHRASES)
}

/// Its text is never read for an AI, and what goes in there is never kept, not even as a mark.
pub fn secret_box(seen: &Seen) -> bool {
    code_box(seen) || payment(seen)
}
