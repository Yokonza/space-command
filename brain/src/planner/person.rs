//! r36p: pages only a person may get past: "are you human?" checks, sign-ins, cookie walls. The task stops there
//! with one sentence, asks the AI nothing more, and the person's "go on" runs it again. It never solves them.

use sc_core::protocol::Item;

pub(super) const PERSON: &str = "This page wants a person. Do it, then say go on.";

/// Words of a check that a person, not a program, is there. Matched in the title and every control's name.
const HUMAN: [&str; 11] = [
    "are you human",
    "are you a robot",
    "not a robot",
    "verify you are human",
    "verifying you are human",
    "confirm you are human",
    "captcha",
    "press and hold",
    "unusual traffic",
    "human verification",
    "bot check",
];
/// Titles of a whole page that must be agreed to first.
const WALL: [&str; 6] =
    ["just a moment", "security check", "before you continue", "cookie consent", "your privacy choices", "we value your privacy"];
/// The person's own order for the page itself starts with one of these: it is done, not stopped (r39b).
const ON_PAGE: [&str; 17] = [
    "click",
    "press",
    "tap",
    "type",
    "write",
    "enter",
    "fill",
    "scroll",
    "read",
    "summarise",
    "summarize",
    "go",
    "close",
    "select",
    "tick",
    "zoom",
    "reload",
];

/// The words of `t`, lower case, one space between and around: `w` is in it only as whole words.
fn flat(t: &str) -> String {
    let words: Vec<String> =
        t.to_lowercase().replace(['\'', '\u{2019}'], "").split(|c: char| !c.is_alphanumeric()).map(String::from).collect();
    format!(" {} ", words.into_iter().filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" "))
}

/// A page whose title is a sign-in: "Sign in - Google Accounts", "Log in to Facebook"; not "login.rs - Visual Studio
/// Code" or "Design inspiration" (r39b).
fn sign_in_title(title: &str) -> bool {
    let first = [" - ", " | ", " \u{b7} ", " \u{2013} "].iter().fold(title, |t, s| t.split(s).next().unwrap_or(t));
    let first = first.trim().to_lowercase();
    ["sign in", "sign-in", "log in", "login"]
        .iter()
        .any(|w| first.strip_prefix(w).is_some_and(|r| r.is_empty() || r.starts_with(" to ") || r.starts_with(" with ")))
}

/// The page wants a person: a human check, a sign-in form (a password box, which only the person types in, beside a
/// "sign in" or "log in"), or a sign-in or cookie page by its title. A password box on any other form is not this:
/// the rest of that form is still the AI's to fill. A cookie page the person asked about is theirs to have done.
pub(super) fn wants_person(title: &str, controls: &[Item], request: &str) -> bool {
    let t = flat(title);
    let names: Vec<String> = controls.iter().map(|c| flat(&c.name)).collect();
    let named = |w: &str| names.iter().any(|n| n.contains(&flat(w)));
    // The "protected by reCAPTCHA" badge many pages carry stops nobody: the word counts in a title only (r39b).
    let human = HUMAN.iter().any(|w| t.contains(&flat(w)) || (*w != "captcha" && named(w)));
    let r = flat(request);
    let on_page = r.split_whitespace().find(|w| *w != "please").is_some_and(|w| ON_PAGE.contains(&w));
    let sign_in =
        sign_in_title(title) || controls.iter().any(|c| c.password) && ["sign in", "log in", "login"].iter().any(|w| named(w));
    let cookies_asked = ["cookie", "consent"].iter().any(|w| r.contains(w));
    let wall = WALL.iter().any(|w| t.contains(&flat(w))) && !cookies_asked;
    human || ((sign_in || wall) && !on_page)
}

#[cfg(test)]
mod tests {
    use super::wants_person;
    use sc_core::protocol::Item;
    use sc_core::step::Kind;

    fn c(name: &str, password: bool) -> Item {
        Item { n: 1, kind: Kind::Edit, name: name.into(), value: None, area: [0; 4], enabled: true, on: None, password }
    }

    #[test]
    fn human_checks_sign_ins_and_cookie_walls_want_a_person() {
        let none: [Item; 0] = [];
        assert!(wants_person("Just a moment... - Google Chrome", &none, "open the shop"));
        assert!(wants_person("Shop - Edge", &[c("I'm not a robot", false)], "buy milk"));
        assert!(wants_person("Shop - Edge", &[c("Email", false), c("Password", true), c("Sign in", false)], "see my orders"));
        // A password box on another form: the rest of the form is still the AI's.
        assert!(!wants_person("Wi-Fi - Settings", &[c("Network name", false), c("Password", true)], "set the network name"));
        assert!(wants_person("Before you continue to YouTube", &none, "play lofi on youtube"));
        assert!(wants_person("Sign in - Google Accounts", &none, "open gmail"));
        // Asked to solve it: still the person's to do.
        assert!(wants_person("Verify you are human", &none, "solve the captcha"));
        // The person's own order about cookies is done, not stopped.
        assert!(!wants_person("Before you continue to YouTube", &none, "accept the cookies"));
        assert!(!wants_person("Inbox - Gmail", &[c("Search mail", false)], "find the invoice"));
        assert!(!wants_person("Recipes - Edge", &[c("Sign in", false)], "open the cake recipe"));
    }

    /// r39b: these stopped every order on ordinary pages, and "go on" met the same page again.
    #[test]
    fn ordinary_pages_and_orders_for_the_page_itself_go_on() {
        let none: [Item; 0] = [];
        for t in ["Design inspiration - Pinterest", "Catalog index", "login.rs - Visual Studio Code", "Login bug - Slack"] {
            assert!(!wants_person(t, &none, "summarise this"), "{t}");
            assert!(!wants_person(t, &none, "what is this about"), "{t}");
        }
        assert!(!wants_person(
            "Contact us - Edge",
            &[c("protected by reCAPTCHA", false), c("What is a captcha?", false)],
            "fill my name in"
        ));
        let form = [c("Email", false), c("Password", true), c("Sign in", false)];
        for r in ["click Forgot password", "type sam@example.com in the email box", "scroll down"] {
            assert!(!wants_person("Log in to Shop - Edge", &form, r), "{r}");
        }
        assert!(wants_person("Log in to Shop - Edge", &form, "find my last order"));
    }
}
