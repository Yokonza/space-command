//! r33g: questions about the PC ("is discord open", "what is open", "which browsers are open", "how many tabs"),
//! answered from Hands' own list of windows in one sentence, with no AI.

use super::*;
use sc_core::pc::Question;
use sc_core::protocol::Win;

const BROWSERS: &[(&str, &str)] = &[
    ("chrome", "Chrome"),
    ("msedge", "Edge"),
    ("firefox", "Firefox"),
    ("brave", "Brave"),
    ("opera", "Opera"),
    ("vivaldi", "Vivaldi"),
];

/// The program file's own name, lowercase: "C:\...\Discord.exe" is "discord".
fn stem(w: &Win) -> String {
    let file = w.program.rsplit(['\\', '/']).next().unwrap_or("").to_lowercase();
    file.strip_suffix(".exe").unwrap_or(&file).to_string()
}

fn squash(s: &str) -> String {
    s.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

/// A window of the program or site called `name`: by its program file ("discord", "chrome" for Google Chrome) or
/// its title ("YouTube - Google Chrome").
fn is(w: &Win, name: &str) -> bool {
    let (n, s) = (squash(name), stem(w));
    (s.len() >= 3 && (n.contains(&s) || s.contains(&n))) || squash(&w.title).contains(&n)
}

/// Names said once each, in the order seen, joined as people say them: "Discord, Chrome and Paint".
fn list(names: Vec<String>) -> String {
    let mut seen: Vec<String> = vec![];
    for n in names {
        if !n.is_empty() && !seen.contains(&n) {
            seen.push(n);
        }
    }
    match seen.as_slice() {
        [] => String::new(),
        [one] => one.clone(),
        [head @ .., last] => format!("{} and {last}", head.join(", ")),
    }
}

fn browser(w: &Win) -> Option<&'static str> {
    BROWSERS.iter().find(|(f, _)| stem(w) == *f).map(|(_, n)| *n)
}

/// A program's name to say: the browser's, else the window title's last part ("Untitled - Notepad" is Notepad).
fn program(w: &Win) -> String {
    match browser(w) {
        Some(b) => b.to_string(),
        None => w.title.rsplit(" - ").next().unwrap_or(&w.title).trim().to_string(),
    }
}

/// The sentence for a question, from the windows Hands lists; `tabs` the tabs of the browser in front, when read.
pub(super) fn answer(q: &Question, ws: &[Win], tabs: Option<(usize, &str)>) -> String {
    let ws: Vec<&Win> = ws.iter().filter(|w| !w.ours && !w.title.trim().is_empty()).collect();
    match q {
        Question::Open(name) => match ws.iter().find(|w| is(w, name)) {
            Some(w) => format!("Yes, {name} is open: \"{}\".", w.title.chars().take(60).collect::<String>()),
            None => format!("No, {name} is not open."),
        },
        Question::What if ws.is_empty() => "No windows are open.".into(),
        Question::What => format!("Open now: {}.", list(ws.iter().map(|w| program(w)).collect())),
        Question::Browsers => match list(ws.iter().filter_map(|w| browser(w).map(String::from)).collect()) {
            b if b.is_empty() => "No browser is open.".into(),
            b => format!("Open browsers: {b}."),
        },
        Question::Tabs => match tabs {
            Some((1, b)) => format!("{b} in front has 1 tab open."),
            Some((n, b)) => format!("{b} in front has {n} tabs open."),
            None => "No browser is in front, so I could not count tabs.".into(),
        },
    }
}

impl Planner {
    /// The answer to a question about the PC, from Hands: the window list, and for tabs one read of the browser.
    pub(super) async fn pc_question(&self, q: &Question) -> String {
        let ws = match self.hands(Cmd::Windows).await {
            Ok(Reply::Windows(ws)) => ws,
            Ok(_) | Err(_) => return "I could not get the list of open windows from Hands.".into(),
        };
        let mut tabs = None;
        if *q == Question::Tabs
            && let Some(w) = ws.iter().find(|w| w.front && browser(w).is_some())
            && let Ok(Reply::Controls { controls, .. }) = self.hands(Cmd::Read { window: Some(w.window) }).await
        {
            tabs = Some((controls.iter().filter(|c| c.kind == Kind::Tab).count(), browser(w).unwrap_or("The browser")));
        }
        answer(q, &ws, tabs.as_ref().map(|(n, b)| (*n, *b)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn win(title: &str, program: &str, front: bool) -> Win {
        Win { window: 1, title: title.into(), program: program.into(), front, administrator: false, area: [0; 4], ours: false }
    }

    #[test]
    fn questions_are_answered_from_the_window_list() {
        let ws = vec![
            win("general - Discord", r"C:\Users\a\AppData\Local\Discord\app-1\Discord.exe", false),
            win("YouTube - Google Chrome", r"C:\Program Files\Google\Chrome\Application\chrome.exe", true),
            win("Untitled - Notepad", r"C:\Windows\notepad.exe", false),
        ];
        assert!(answer(&Question::Open("Discord".into()), &ws, None).starts_with("Yes, Discord is open"));
        assert!(answer(&Question::Open("YouTube".into()), &ws, None).starts_with("Yes, YouTube is open"));
        assert_eq!(answer(&Question::Open("Spotify".into()), &ws, None), "No, Spotify is not open.");
        assert_eq!(answer(&Question::What, &ws, None), "Open now: Discord, Chrome and Notepad.");
        assert_eq!(answer(&Question::Browsers, &ws, None), "Open browsers: Chrome.");
        assert_eq!(answer(&Question::Tabs, &ws, Some((7, "Chrome"))), "Chrome in front has 7 tabs open.");
        assert_eq!(answer(&Question::Browsers, &ws[..1], None), "No browser is open.");
    }
}
