//! Which windows are private (mail, chat, money) and which the person put on the Never touch list.

use super::*;

/// Mail, chat and money: a spot without a name here can send something, so it always asks.
pub(super) const SERIOUS_PROGRAMS: &[&str] = &[
    "outlook.exe",
    "olk.exe",
    "hxoutlook.exe",
    "thunderbird.exe",
    "slack.exe",
    "teams.exe",
    "ms-teams.exe",
    "discord.exe",
    "telegram.exe",
    "whatsapp.exe",
    "signal.exe",
    "zoom.exe",
    "skype.exe",
];
/// The web versions of the serious programs.
const SERIOUS_TITLES: &[&str] = &[
    "inbox",
    "mail",
    "gmail",
    "compose",
    "chat",
    "messages",
    "messenger",
    "slack",
    "whatsapp",
    "discord",
    "telegram",
    "outlook",
    "teams",
    "signal",
    "wallet",
    "checkout",
    "payment",
];
/// Bank words in titles, in English, Bengali and the larger European languages, and PayPal: the "Bank" entry of the Never touch
/// list covers them too.
const BANK_TITLES: &[&str] = &[
    "bank",
    "banking",
    "paypal",
    "ব্যাংক",
    "ব্যাঙ্ক",
    "banco",
    "banque",
    "banca",
    "konto",
    "sparkasse",
    "банк",
    "bankowość",
    "pankki",
];

/// A window's title names `name` in whole words, in order: "Orders - Edge" names "orders", never "order" (review 8b).
pub fn title_names(title: &str, name: &str) -> bool {
    let words = |s: &str| {
        s.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(String::from).collect::<Vec<_>>()
    };
    let (t, n) = (words(title), words(name));
    !n.is_empty() && t.windows(n.len()).any(|w| w == n.as_slice())
}

/// Password managers by program, without ".exe": the "Password manager" entry of the Never touch list.
const PASSWORD_MANAGERS: &[&str] = &[
    "keepass",
    "keepassxc",
    "1password",
    "bitwarden",
    "dashlane",
    "lastpass",
    "enpass",
    "roboform",
    "nordpass",
    "keeperpasswordmanager",
    "proton pass",
];

/// A mail, chat or money title, in plain lower case.
pub(super) fn serious_title(title: &str) -> bool {
    has_word(title, SERIOUS_TITLES) || has_word(title, BANK_TITLES)
}

/// A mail, chat or money window, by its program or title. Texts typed there are private (routines keep none).
pub fn private_window(program: &str, title: &str) -> bool {
    SERIOUS_PROGRAMS.contains(&file_name(program).to_lowercase().as_str()) || serious_title(&plain(title))
}

/// Words before "bank" that make it something else: a power bank is not a bank.
const NOT_BANKS: &[&str] = &["power", "food", "blood", "piggy", "river", "data"];

/// A bank's page or app by its title, in plain lower case: "My Bank", "Online banking", "PayPal".
fn bank_title(title: &str) -> bool {
    let words: Vec<&str> = split_words(title).collect();
    words.iter().enumerate().any(|(i, w)| BANK_TITLES.contains(w) && (i == 0 || !NOT_BANKS.contains(&words[i - 1])))
}

/// Why Hands does not use a window on the person's Never touch list, and how they can undo it (SEC-007).
pub fn never_touch_refusal(entry: &str) -> String {
    format!(
        "You put {entry} on your Never touch list. Say \"take {entry} off my Never touch list\" or change it in Settings, Control."
    )
}

/// A program's file name in lower case, without ".exe".
pub(super) fn stem(program: &str) -> String {
    let name = file_name(program).to_lowercase();
    name.strip_suffix(".exe").map(String::from).unwrap_or(name)
}

/// The entry of the person's "Never touch" list that covers this window, if any (SEC-007). An entry matches the program
/// with or without ".exe", or its whole words in the title; one with a folder in it (`C:\Tool\app.exe`) only that very
/// program, for names many programs share (r42); "Bank" and "Password manager" also cover what they stand
/// for. The one check: Hands and the app both use it.
pub fn never_touch<'a>(list: &'a [String], program: &str, title: &str) -> Option<&'a str> {
    let (exe, low) = (stem(program), plain(title));
    list.iter().map(String::as_str).find(|e| {
        let e = e.trim();
        let folder = |p: &str| p.get(1..3).is_some_and(|s| s == ":\\" || s == ":/") || p.starts_with(r"\\");
        if folder(e) && folder(program) {
            return e.replace('/', "\\").to_lowercase() == program.replace('/', "\\").to_lowercase();
        }
        let entry = stem(e);
        let in_title = match entry.as_str() {
            "bank" => bank_title(&low),
            "password manager" => {
                PASSWORD_MANAGERS.contains(&exe.as_str()) || PASSWORD_MANAGERS.iter().any(|m| title_names(title, m))
            }
            _ => title_names(title, e),
        };
        (!entry.is_empty() && entry == exe) || in_title
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mail_chat_and_bank_windows_are_private() {
        assert!(private_window(r"C:\Program Files\Slack\slack.exe", "general"));
        assert!(private_window("chrome.exe", "Inbox (3) - Gmail"));
        assert!(!private_window("notepad.exe", "Untitled - Notepad"));
    }

    /// SEC-007: an entry blocks its program with or without ".exe", its whole words in a title, and "Bank" and
    /// "Password manager" what they stand for.
    #[test]
    fn never_touch_matches_program_title_and_the_two_defaults() {
        let list: Vec<String> = ["chrome", "Notepad.exe", "Bank", "Password manager", "Tax return"].map(String::from).into();
        let hit = |program: &str, title: &str| never_touch(&list, program, title);
        assert_eq!(hit(r"C:\Program Files\Google\Chrome\Application\chrome.exe", "New tab"), Some("chrome"));
        assert_eq!(hit(r"c:\windows\notepad.exe", "a.txt - Notepad"), Some("Notepad.exe"));
        assert_eq!(hit("msedge.exe", "My Bank - Microsoft Edge"), Some("Bank"));
        assert_eq!(hit("msedge.exe", "Online banking | Sparkasse"), Some("Bank"));
        assert_eq!(hit(r"C:\Program Files\KeePassXC\KeePassXC.exe", "Passwords.kdbx"), Some("Password manager"));
        assert_eq!(hit("msedge.exe", "Bitwarden Web vault"), Some("Password manager"));
        assert_eq!(hit("winword.exe", "Tax return 2026.docx - Word"), Some("Tax return"));
        assert_eq!(hit("msedge.exe", "Banks of the river - Wikipedia"), None, "whole words only");
        // r31b2: "Bank" is banks only, not checkout or wallet pages, nor a power bank.
        assert_eq!(hit("msedge.exe", "PayPal - Log in"), Some("Bank"));
        for title in [
            "Checkout - Shop",
            "My Wallet",
            "Payment - Shop",
            "Power bank 20000 mAh",
            "Food bank near me",
            "River bank walk",
            "Data bank",
        ] {
            assert_eq!(hit("msedge.exe", title), None, "{title}");
        }
        assert!(private_window("msedge.exe", "Checkout - Shop"), "private_window stays as it is");
        assert!(never_touch_refusal("Bank").starts_with("You put Bank on your Never touch list. Say \"take Bank off"));
        // r42: an entry with a folder is that one program, not every program of that name.
        let one = [r"C:\Tool\app.exe".to_string()];
        assert!(never_touch(&one, r"c:\tool\App.exe", "Tool").is_some());
        assert!(never_touch(&one, r"c:\other\app.exe", "Other").is_none());
        assert!(never_touch(&one, "app.exe", "").is_some(), "no folder known: it may be that one");
        assert!(never_touch(&["AC/DC".into()], r"c:\a\player.exe", "AC/DC - Player").is_some(), "a title, no folder");
        assert_eq!(hit("chromeos.exe", "Taxes"), None);
        assert_eq!(hit("explorer.exe", "Downloads"), None);
    }
}
