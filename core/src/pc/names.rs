//! The names an order may use: programs and browser profiles Hands knows, the known sites, addresses.

use super::What;
use super::lex::lex;
use super::near::{Near, nearest, squash};
use std::sync::OnceLock;

/// What Hands knows on this PC (`Reply::Known`): program names, and browser profiles as "Chrome: Work".
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Known {
    pub programs: Vec<String>,
    pub profiles: Vec<String>,
    /// r33y: titles of the person's windows open now ("SC Board"): a window is named by its title too.
    pub windows: Vec<String>,
}

/// The three program or site names nearest these words.
pub fn near(words: &str, known: &Known) -> Vec<String> {
    Names::new(known).closest(words)
}

/// Two names as near as each other: the person is asked which one.
pub type Two = (String, String);

/// What some words name: nothing, a name, or two as near.
type Found = Option<Result<(What, String), Two>>;

/// The first word of a program's name that people leave out.
pub(super) const MAKERS: &[&str] = &["adobe", "microsoft", "google", "mozilla", "apple"];

pub const BROWSERS: &[&str] = &["Chrome", "Edge", "Firefox", "Brave", "Opera", "Vivaldi"];

const TLDS: &[&str] = &[
    "com", "org", "net", "io", "dev", "ai", "app", "co", "uk", "bd", "in", "gov", "edu", "me", "tv", "gg", "xyz", "info", "so",
    "us", "nz", "de", "fr", "ca", "au", "jp", "ru", "br",
];

/// A known site: its name, its address, and its search address with %s for the words, if it has one.
pub(super) struct Site {
    pub name: String,
    pub address: String,
    pub search: Option<String>,
}

pub(super) fn sites() -> &'static [Site] {
    static SITES: OnceLock<Vec<Site>> = OnceLock::new();
    SITES.get_or_init(|| {
        include_str!("sites.txt")
            .lines()
            .filter(|l| !l.starts_with('#') && l.contains(" = "))
            .map(|l| {
                let mut p = l.split(" = ").map(|x| x.trim().to_string());
                Site { name: p.next().unwrap_or_default(), address: p.next().unwrap_or_default(), search: p.next() }
            })
            .collect()
    })
}

/// r41: a page of a site we know, or its own search ("https://" and "www." left out): no stranger can read what stands in
/// such an address. Other extra data can be passed on ("google.com/url?q=...").
pub fn known_page(bare: &str) -> bool {
    let cut = |s: &str| s.trim_start_matches("https://").trim_start_matches("www.").to_lowercase();
    sites().iter().any(|s| {
        let search = s.search.as_deref().and_then(|t| t.split_once("%s")).map(|(head, _)| cut(head));
        search.is_some_and(|head| bare.starts_with(&head))
            || bare
                .strip_prefix(&cut(&s.address))
                .is_some_and(|rest| (rest.is_empty() || rest.starts_with('/')) && !rest.contains(['?', '#', '%']))
    })
}

pub(super) fn tld(w: &str) -> bool {
    TLDS.contains(&w)
}

/// "youtube.com", "https://x.org/a", "www.bbc.co.uk": an address as it stands.
pub fn address(w: &str) -> bool {
    if w.starts_with("http://") || w.starts_with("https://") || w.starts_with("www.") {
        return true;
    }
    let host = w.split(['/', '?', '#']).next().unwrap_or("");
    let labels: Vec<&str> = host.split('.').collect();
    labels.len() > 1
        && labels.iter().all(|l| !l.is_empty() && l.chars().all(|c| c.is_ascii_alphanumeric() || c == '-'))
        && TLDS.contains(labels.last().unwrap_or(&""))
}

/// The name a program goes by, with and without its maker and version: "Adobe After Effects 2026" is also
/// "after effects".
fn aliases(program: &str) -> Vec<String> {
    let words: Vec<&str> = program.split_whitespace().collect();
    let bare: Vec<&str> = words
        .iter()
        .copied()
        .filter(|w| !w.chars().any(|c| c.is_ascii_digit()) && !w.starts_with('(') && *w != "x64" && *w != "Desktop")
        .collect();
    let mut out = vec![squash(program), squash(&bare.join(" "))];
    if bare.len() > 1 && MAKERS.contains(&bare[0].to_lowercase().as_str()) {
        out.push(squash(&bare[1..].join(" ")));
    }
    let low = program.to_lowercase();
    // As it is spoken: Notepad++ is "notepad plus plus".
    if program.ends_with("++") {
        out.push(squash(&program.replace("++", " plus plus")));
    }
    out.extend(lex().said.iter().filter(|(_, part)| low.contains(part.as_str())).map(|(s, _)| squash(s)));
    out.retain(|a| !a.is_empty());
    out.dedup();
    out
}

pub(super) struct Names {
    /// (squashed name, what it opens, the name to say).
    all: Vec<(String, (What, String))>,
    /// (browser, profile name).
    profiles: Vec<(String, String)>,
    /// Words already looked up in this request: the same words are tried by several rules.
    seen: std::cell::RefCell<std::collections::HashMap<String, Found>>,
    /// The name the person picked when asked "Did you mean A or B?".
    pub(super) prefer: Option<String>,
    /// Names only as said, no near ones: for a speech fix to check the name it put in (r34a).
    pub(super) as_said: bool,
}

impl Names {
    pub(super) fn new(known: &Known) -> Self {
        let programs: Vec<&str> = match known.programs.is_empty() {
            true => lex().programs.iter().map(String::as_str).collect(),
            false => known.programs.iter().map(String::as_str).collect(),
        };
        let mut all: Vec<(String, (What, String))> = programs
            .iter()
            .flat_map(|p| aliases(p).into_iter().map(|a| (a, (What::App(p.to_string()), p.to_string()))))
            .collect();
        // r33y: a window by its whole title, after the programs: "minimise sc notes". Hands looks for the title first.
        let short = |t: &&String| !t.is_empty() && t.split_whitespace().count() <= 4;
        let titles: Vec<_> = known.windows.iter().filter(short).map(|t| (squash(t), (What::App(t.clone()), t.clone()))).collect();
        all.extend(titles.into_iter().filter(|(a, _)| !a.is_empty() && !all.iter().any(|(b, _)| b == a)).collect::<Vec<_>>());
        // A program wins over a site of the same name: "Discord" is the app when it is installed.
        let taken: std::collections::HashSet<String> = all.iter().map(|(a, _)| a.clone()).collect();
        let sites: Vec<_> = sites().iter().filter(|s| !taken.contains(&squash(&s.name))).collect();
        // A short name says the site's full one: "insta" is Instagram.
        let full = |a: &str| self::sites().iter().find(|s| s.address == a).map_or(a.to_string(), |s| s.name.clone());
        all.extend(sites.into_iter().map(|s| (squash(&s.name), (What::Site(s.address.clone()), full(&s.address)))));
        let profiles = known
            .profiles
            .iter()
            .filter_map(|p| p.split_once(':'))
            .map(|(b, n)| (b.trim().to_string(), n.trim().to_string()))
            .collect();
        Self { all, profiles, seen: Default::default(), prefer: None, as_said: false }
    }

    /// What the words name: a program (first), a site, or an address. Err: two as near.
    pub(super) fn find(&self, words: &[&str]) -> Option<Result<(What, String), Two>> {
        let key = words.join(" ");
        if let Some(found) = self.seen.borrow().get(&key) {
            return found.clone();
        }
        let found = self.look(words);
        self.seen.borrow_mut().insert(key, found.clone());
        found
    }

    fn look(&self, words: &[&str]) -> Option<Result<(What, String), Two>> {
        const NOISE: &[&str] = &["app", "application", "program", "window", "website", "site", "web", "page"];
        let whole = squash(&words.join(" "));
        let words: Vec<&str> = words.iter().copied().filter(|w| !NOISE.contains(w)).collect();
        match words.as_slice() {
            [] => return None,
            [w] if address(w) => return Some(Ok((What::Site(w.to_string()), w.to_string()))),
            w if w.len() > 4 => return None,
            _ => {}
        }
        if let Some(t) = self.exact(&words).or_else(|| self.all.iter().find(|(n, _)| *n == whole).map(|(_, t)| t.clone())) {
            return Some(Ok(t));
        }
        if self.as_said || words.iter().any(|w| super::lex::lex().never.iter().any(|x| x == w)) {
            return None;
        }
        if let Some(t) = self.cut_short(&words) {
            return Some(Ok(t));
        }
        match nearest(&squash(&words.join(" ")), &self.all)? {
            Near::One(t) => Some(Ok(t)),
            // The person's answer to "Did you mean A or B?" picks one.
            Near::Two(a, _) if self.prefer.as_deref() == Some(a.1.as_str()) => Some(Ok(a)),
            Near::Two(_, b) if self.prefer.as_deref() == Some(b.1.as_str()) => Some(Ok(b)),
            Near::Two(a, b) => Some(Err((a.1, b.1))),
        }
    }

    /// r35k: the one program whose name has every word said, some cut short, maybe with a word more: "ms edge" is
    /// Microsoft Edge, "after effects 26" is Adobe After Effects 2026. Two words or more, one of them whole.
    pub(super) fn cut_short(&self, words: &[&str]) -> Option<(What, String)> {
        if words.len() < 2 {
            return None;
        }
        let short = |w: &str, x: &str| {
            let mut rest = x.chars();
            w.len() >= 2 && w.len() < x.len() && w.chars().next() == x.chars().next() && w.chars().all(|c| rest.any(|y| y == c))
        };
        let fits = |d: &str| {
            let dw: Vec<String> = d.split_whitespace().map(str::to_lowercase).collect();
            words.len() <= dw.len()
                && words.iter().any(|w| dw.iter().any(|x| x == w))
                && words.iter().all(|w| dw.iter().any(|x| x == w || short(w, x)))
        };
        let mut found: Vec<&(What, String)> = vec![];
        for (_, t) in self.all.iter().filter(|(_, t)| matches!(t.0, What::App(_)) && fits(&t.1)) {
            if !found.iter().any(|f| f.0 == t.0) {
                found.push(t);
            }
        }
        match found.as_slice() {
            [one] => Some((*one).clone()),
            _ => None,
        }
    }

    /// Every name, squashed, that a target said as `display` goes by: "chrome" and "googlechrome" for Google Chrome.
    pub(super) fn aliases_of(&self, display: &str) -> Vec<String> {
        let d = squash(display);
        self.all.iter().filter(|(_, (_, x))| squash(x) == d).map(|(a, _)| a.clone()).collect()
    }

    /// The name to say for a program or site: "YouTube" for youtube.com.
    pub(super) fn display(&self, what: &What) -> Option<String> {
        self.all.iter().find(|(_, (w, _))| w == what).map(|(_, (_, d))| d.clone())
    }

    /// r35a: the site of what the words name, though a program of that name is installed: "discord" is
    /// discord.com/app.
    pub(super) fn site(&self, words: &[&str]) -> Option<What> {
        let d = squash(&self.find(words)?.ok()?.1);
        sites().iter().find(|s| squash(&s.name) == d).map(|s| What::Site(s.address.clone()))
    }

    /// What the words name exactly, as said: no near names.
    pub(super) fn exact(&self, words: &[&str]) -> Option<(What, String)> {
        let (said, heard) = (words.join(" "), squash(&words.join(" ")));
        let mut fits = self.all.iter().filter(|(n, _)| *n == heard);
        // Two names that squash alike ("Notepad", "Notepad++"): the one spelled as said (r33rg).
        let spelled = fits.clone().find(|(_, (_, d))| d.to_lowercase() == said);
        spelled.or_else(|| fits.next()).map(|(_, t)| t.clone()).or_else(|| {
            // r35p: Windows' own programs said with the maker first: "windows notepad", "the windows
            // calculator". Only a program, never a site.
            let rest = words.strip_prefix(&["windows"]).or_else(|| words.strip_prefix(&["microsoft"]))?;
            self.exact(rest).filter(|(w, _)| matches!(w, What::App(_)))
        })
    }

    /// The three names nearest the words, however far: for "nothing is called that, near: ...".
    pub(super) fn closest(&self, words: &str) -> Vec<String> {
        let heard = squash(words);
        // Only names at most half different: far ones help nobody.
        let mut all: Vec<(usize, &String)> = self
            .all
            .iter()
            .map(|(n, (_, s))| (super::near::dist(&heard, n), n, s))
            .filter(|(d, n, _)| d * 2 <= heard.len().max(n.len()))
            .map(|(d, _, s)| (d, s))
            .collect();
        all.sort();
        let mut out: Vec<String> = vec![];
        for (_, s) in all {
            if !out.contains(s) {
                out.push(s.clone());
            }
            if out.len() == 3 {
                break;
            }
        }
        out
    }

    /// A browser by the person's word: "chrome", "google chrome", "edge".
    pub(super) fn browser(words: &[&str]) -> Option<(&'static str, usize)> {
        let skip = usize::from(words.first().is_some_and(|w| matches!(*w, "google" | "microsoft" | "mozilla")));
        let w = words.get(skip)?;
        BROWSERS.iter().find(|b| b.eq_ignore_ascii_case(w)).map(|b| (*b, skip + 1))
    }

    /// The program that is this browser, as Hands knows it ("Google Chrome"), else its short name.
    pub(super) fn browser_app(&self, browser: &str) -> What {
        let b = squash(browser);
        let found = self.all.iter().find(|(n, (w, _))| matches!(w, What::App(_)) && *n == b);
        found.map_or(What::App(browser.to_string()), |(_, (w, _))| w.clone())
    }

    /// A browser profile by the person's words, in `browser` if named: (browser, profile). Words after the name
    /// ("Light8BB score") are left over from speech and do not count.
    pub(super) fn profile(&self, browser: Option<&str>, words: &[&str]) -> Option<(String, String)> {
        // "light eight bb" is "Light8BB".
        const NUM: &[&str] = &["zero", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine"];
        let digits: Vec<String> =
            words.iter().map(|w| NUM.iter().position(|n| n == w).map_or(w.to_string(), |i| i.to_string())).collect();
        let heard = squash(&digits.join(" "));
        let mine: Vec<(String, (String, String))> = self
            .profiles
            .iter()
            .filter(|(b, _)| browser.is_none_or(|x| b.eq_ignore_ascii_case(x)))
            .map(|(b, n)| (squash(n), (b.clone(), n.clone())))
            .collect();
        // Whole words only: "workshop" is not "Work" with a word after it (r39f).
        let whole: Vec<String> = (1..=digits.len()).map(|k| squash(&digits[..k].join(" "))).collect();
        let start = mine.iter().filter(|(n, _)| n.len() > 2 && whole.contains(n)).max_by_key(|(n, _)| n.len());
        if let Some((_, p)) = start {
            return Some(p.clone());
        }
        match nearest(&heard, &mine)? {
            Near::One(p) => Some(p),
            Near::Two(..) => None,
        }
    }
}
