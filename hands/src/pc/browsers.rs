//! Browsers and their profiles. A browser is what Windows has registered as one, or one of a list; profiles come
//! from Chromium's `Local State` (`profile.info_cache`) and Firefox's `profiles.ini`. Guest and system profiles are
//! never chosen.

use super::names;
use super::sys::{ROOTS, reg_keys, reg_text};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use windows::Win32::System::Registry::{HKEY, HKEY_CURRENT_USER};

#[derive(Debug, Clone, PartialEq)]
pub struct Browser {
    pub name: &'static str,
    /// The exe's file name, lower case.
    pub exe: &'static str,
    /// Its data folder: `Local State` for Chromium, `profiles.ini` for Firefox.
    pub data: PathBuf,
    pub firefox: bool,
}

/// (name, exe, folder under LOCALAPPDATA or APPDATA, roaming, firefox)
const KNOWN: [(&str, &str, &str, bool, bool); 6] = [
    ("Google Chrome", "chrome.exe", r"Google\Chrome\User Data", false, false),
    ("Microsoft Edge", "msedge.exe", r"Microsoft\Edge\User Data", false, false),
    ("Brave", "brave.exe", r"BraveSoftware\Brave-Browser\User Data", false, false),
    ("Vivaldi", "vivaldi.exe", r"Vivaldi\User Data", false, false),
    ("Opera", "opera.exe", r"Opera Software\Opera Stable", true, false),
    ("Firefox", "firefox.exe", r"Mozilla\Firefox", true, true),
];

/// Tests: browser data of their own under Temp, never the person's. Ignored unless a screen turn (checks/agents.py)
/// started us, so in a person's hands the variable does nothing (r39f).
pub fn test_data() -> Option<PathBuf> {
    let turn = std::env::var("SC_SCREEN_TURN").as_deref() == Ok("1");
    std::env::var_os("SC_BROWSER_DATA").filter(|_| turn).map(PathBuf::from)
}

pub fn known() -> Vec<Browser> {
    let base = |roaming: bool| {
        test_data()
            .or_else(|| std::env::var_os(if roaming { "APPDATA" } else { "LOCALAPPDATA" }).map(PathBuf::from))
            .unwrap_or_default()
    };
    KNOWN
        .iter()
        .map(|&(name, exe, dir, roaming, firefox)| Browser { name, exe, data: base(roaming).join(dir), firefox })
        .collect()
}

/// The exe names of every browser: the list, and every one registered in Windows ("Clients\StartMenuInternet").
pub fn exe_names() -> Vec<String> {
    registered(&reg_keys, &reg_text)
}

fn registered(keys: &dyn Fn(HKEY, &str) -> Vec<String>, text: &dyn Fn(HKEY, &str, &str) -> Option<String>) -> Vec<String> {
    let mut out: Vec<String> = KNOWN.iter().map(|k| k.1.to_string()).collect();
    for root in ROOTS {
        for k in keys(root, r"SOFTWARE\Clients\StartMenuInternet") {
            let cmd = text(root, &format!(r"SOFTWARE\Clients\StartMenuInternet\{k}\shell\open\command"), "");
            out.extend(cmd.and_then(|c| exe_in(&c)));
        }
    }
    out.sort();
    out.dedup();
    out
}

/// The exe's file name in a command of the registry, lower case.
fn exe_in(command: &str) -> Option<String> {
    let f = Path::new(command.trim().trim_matches('"').split(".exe").next()?).file_name()?;
    Some(format!("{}.exe", f.to_string_lossy().to_lowercase()))
}

/// What opens web links: it may be registered for nothing else.
fn opens_links(text: &dyn Fn(HKEY, &str, &str) -> Option<String>) -> Option<String> {
    let id = text(HKEY_CURRENT_USER, r"Software\Microsoft\Windows\Shell\Associations\UrlAssociations\http\UserChoice", "ProgId")?;
    ROOTS.iter().find_map(|r| exe_in(&text(*r, &format!(r"SOFTWARE\Classes\{id}\shell\open\command"), "")?))
}

/// Is this program (full path, lower case) a browser? Asked several times in a step, so the list is kept 10 s. Asking Windows
/// itself what opens web links took 0.8 s each time on a PC where no browser was started yet (26 Dec).
pub fn is_one(program: &str) -> bool {
    static LIST: Mutex<Option<(Instant, Vec<String>)>> = Mutex::new(None);
    let mut list = LIST.lock().unwrap_or_else(|e| e.into_inner());
    if list.as_ref().is_none_or(|(at, _)| at.elapsed() > Duration::from_secs(10)) {
        *list = Some((Instant::now(), exe_names().into_iter().chain(opens_links(&reg_text)).collect()));
    }
    let file = program.rsplit('\\').next().unwrap_or(program);
    list.as_ref().is_some_and(|(_, all)| all.iter().any(|b| b == file))
}

/// A browser's own exe: the running one, else App Paths.
pub fn exe_path(b: &Browser) -> Option<PathBuf> {
    let running = super::sys::processes().into_iter().find(|(_, _, n)| n.eq_ignore_ascii_case(b.exe));
    if let Some(p) = running.and_then(|(pid, ..)| super::sys::exe_of(pid)) {
        return Some(p);
    }
    ROOTS
        .iter()
        .find_map(|r| reg_text(*r, &format!(r"SOFTWARE\Microsoft\Windows\CurrentVersion\App Paths\{}", b.exe), ""))
        .map(|p| PathBuf::from(p.trim_matches('"')))
}

/// The browser Windows opens web links with.
pub fn default_browser(all: &[Browser]) -> Option<Browser> {
    let key = r"Software\Microsoft\Windows\Shell\Associations\UrlAssociations\https\UserChoice";
    let id = reg_text(HKEY_CURRENT_USER, key, "ProgId")?.to_lowercase();
    let pick = [
        ("chrome", "chrome.exe"),
        ("msedge", "msedge.exe"),
        ("brave", "brave.exe"),
        ("vivaldi", "vivaldi.exe"),
        ("opera", "opera.exe"),
        ("firefox", "firefox.exe"),
    ];
    let exe = pick.iter().find(|(p, _)| id.contains(p)).map(|(_, e)| *e)?;
    all.iter().find(|b| b.exe == exe).cloned()
}

#[derive(Debug, Clone, PartialEq)]
pub struct Profile {
    /// The folder name ("Default", "Profile 3"), or Firefox's profile name.
    pub dir: String,
    /// Every name the person may call it by.
    pub names: Vec<String>,
}

const NOT_CHOSEN: [&str; 2] = ["Guest Profile", "System Profile"];

/// The browser's profiles and the one used last. Firefox: from `profiles.ini`, the default one as last used. A profile
/// whose folder is gone is left out: the browser would make a new, empty one for it.
pub fn profiles(b: &Browser) -> (Vec<Profile>, Option<String>) {
    if b.firefox {
        return firefox(&std::fs::read_to_string(b.data.join("profiles.ini")).unwrap_or_default());
    }
    let state: serde_json::Value =
        std::fs::read(b.data.join("Local State")).ok().and_then(|t| serde_json::from_slice(&t).ok()).unwrap_or_default();
    let cache = state["profile"]["info_cache"].as_object().cloned().unwrap_or_default();
    let list = cache
        .iter()
        .filter(|(dir, v)| !NOT_CHOSEN.contains(&dir.as_str()) && v["is_ephemeral"] != true && b.data.join(dir).is_dir())
        .map(|(dir, v)| {
            let names = ["name", "gaia_name", "user_name", "shortcut_name"]
                .iter()
                .filter_map(|k| v[*k].as_str())
                .filter(|n| !n.is_empty())
                .map(String::from)
                .collect();
            Profile { dir: dir.clone(), names }
        })
        .collect();
    let last =
        state["profile"]["last_used"].as_str().filter(|d| !NOT_CHOSEN.contains(d) && b.data.join(d).is_dir()).map(String::from);
    (list, last)
}

fn firefox(ini: &str) -> (Vec<Profile>, Option<String>) {
    let (mut list, mut default, mut name) = (vec![], None, None::<String>);
    for line in ini.lines().map(str::trim) {
        if line.starts_with('[') {
            name = None;
        } else if let Some(n) = line.strip_prefix("Name=") {
            name = Some(n.to_string());
            list.push(Profile { dir: n.to_string(), names: vec![n.to_string()] });
        } else if line == "Default=1" {
            default = name.clone();
        }
    }
    (list, default)
}

/// The profile the person named, loosely; several fits give the close names.
pub fn named<'a>(all: &'a [Profile], said: &str) -> Result<&'a Profile, Vec<String>> {
    let flat: Vec<(String, &Profile)> = all.iter().flat_map(|p| p.names.iter().map(move |n| (n.clone(), p))).collect();
    let want = names::words(said);
    let fits: Vec<&(String, &Profile)> = flat.iter().filter(|(n, _)| names::fit(&want, n).is_some()).collect();
    let top = fits.iter().filter_map(|(n, _)| names::fit(&want, n)).max();
    let mut dirs: Vec<&Profile> = fits.iter().filter(|(n, _)| names::fit(&want, n) == top).map(|(_, p)| *p).collect();
    dirs.dedup_by(|a, b| a.dir == b.dir);
    // A name that only starts like the words ("home", Homework) is asked about, never opened (r39f).
    let whole = |n: &str| want.iter().all(|w| names::words(n).contains(w));
    let sure = top > Some(1) || fits.iter().any(|(n, _)| whole(n));
    match dirs.as_slice() {
        [one] if sure => Ok(one),
        [] => Err(vec![]),
        many => Err(many.iter().filter_map(|p| p.names.first().cloned()).collect()),
    }
}

/// A web address, as an order may carry one: http, https, or a host name ("github.com").
pub fn is_site(said: &str) -> bool {
    address(said).is_ok()
}

/// The address to give the browser. Names of sites are turned into addresses before this (core's `sites.txt`, the one
/// table). Only http and https get through, and never a value a browser could read as one of its flags.
pub fn address(site: &str) -> Result<String, String> {
    let s = site.trim();
    let low = s.to_lowercase();
    let no = || Err(format!("I open only web addresses, and \"{s}\" is not one."));
    if s.is_empty() || s.starts_with('-') || s.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return no();
    }
    if low.starts_with("https://") || low.starts_with("http://") {
        return if low.split("://").nth(1).is_some_and(|h| !h.is_empty() && !h.starts_with('-')) { Ok(s.into()) } else { no() };
    }
    // Anything else with a scheme (javascript:, file:, chrome://, about:) is not a web address; a host is.
    let host = low.split(['/', '?', '#']).next().unwrap_or("");
    let scheme = host.split_once(':').is_some_and(|(a, _)| !a.contains('.'));
    match !scheme && host.contains('.') && host.chars().all(|c| c.is_alphanumeric() || ".-:".contains(c)) {
        true => Ok(format!("https://{s}")),
        false => no(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fake(dir: &Path) -> Browser {
        std::fs::create_dir_all(dir).unwrap();
        let state = serde_json::json!({"profile": {"last_used": "Profile 3", "info_cache": {
            "Default": {"name": "Person 1", "gaia_name": "Maya Rahman", "user_name": "maya@example.com"},
            "Profile 3": {"name": "light8bb", "shortcut_name": "light8bb"},
            "Profile 4": {"name": "Work", "user_name": "maya@work.example"},
            "Guest Profile": {"name": "Guest"}
        }}});
        std::fs::write(dir.join("Local State"), state.to_string()).unwrap();
        ["Default", "Profile 3", "Profile 4", "Guest Profile"].iter().for_each(|p| std::fs::create_dir_all(dir.join(p)).unwrap());
        Browser { name: "Google Chrome", exe: "chrome.exe", data: dir.to_path_buf(), firefox: false }
    }

    /// Registered for this person only, for the whole PC only, or only as what opens web links: all are browsers.
    #[test]
    fn a_browser_is_known_wherever_it_is_registered() {
        use windows::Win32::System::Registry::HKEY_LOCAL_MACHINE;
        let (me, pc) = (HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE);
        let keys = |r: HKEY, _: &str| vec![if r == me { "Mine" } else { "Everyones" }.to_string()];
        let text = |r: HKEY, k: &str, _: &str| {
            let found = match k.rsplit_once("Clients\\StartMenuInternet\\").map_or(k, |(_, k)| k) {
                r"Mine\shell\open\command" if r == me => r#""C:\Users\me\Aloha\Aloha.exe""#,
                r"Everyones\shell\open\command" if r == pc => r"C:\Program Files\Slim\slim.exe",
                k if k.ends_with(r"\http\UserChoice") && r == me => "PickerHTM",
                r"SOFTWARE\Classes\PickerHTM\shell\open\command" if r == pc => r#""C:\Picker\Picker.exe" "%1""#,
                _ => return None,
            };
            Some(found.to_string())
        };
        let all = registered(&keys, &text);
        for b in KNOWN.iter().map(|k| k.1).chain(["aloha.exe", "slim.exe"]) {
            assert!(all.iter().any(|x| x == b), "{b}: {all:?}");
        }
        assert_eq!(all.len(), KNOWN.len() + 2, "{all:?}");
        assert_eq!(opens_links(&text).as_deref(), Some("picker.exe"));
        for b in KNOWN {
            assert!(is_one(&format!(r"c:\apps\{}", b.1)), "{}", b.1);
        }
        assert!(!is_one(r"c:\windows\notepad.exe") && !is_one(r"c:\chrome.exe\notepad.exe") && !is_one(""));
    }

    #[test]
    fn profiles_by_any_of_their_names_never_guest() {
        let dir = std::env::temp_dir().join(format!("sc-pc-ls-{}", std::process::id()));
        let b = fake(&dir);
        let (all, last) = profiles(&b);
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(last.as_deref(), Some("Profile 3"));
        assert!(!all.iter().any(|p| p.dir == "Guest Profile"));
        assert_eq!(named(&all, "light8bb").map(|p| p.dir.as_str()), Ok("Profile 3"));
        assert_eq!(named(&all, "maya rahman").map(|p| p.dir.as_str()), Ok("Default"));
        assert_eq!(named(&all, "work").map(|p| p.dir.as_str()), Ok("Profile 4"));
        assert!(named(&all, "guest").is_err());
        assert_eq!(named(&all, "rahman").map(|p| p.dir.as_str()), Ok("Default"), "a whole word of the name");
        assert_eq!(named(&all, "light"), Err(vec!["light8bb".into()]), "only its start: asked");
    }

    /// Review r33rb: a profile whose folder was deleted is never opened (Chrome would make a new, empty one).
    #[test]
    fn a_deleted_profile_is_never_chosen() {
        let dir = std::env::temp_dir().join(format!("sc-pc-gone-{}", std::process::id()));
        let b = fake(&dir);
        std::fs::remove_dir_all(dir.join("Profile 3")).unwrap();
        let (all, last) = profiles(&b);
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(last, None, "last used was deleted");
        assert!(named(&all, "light8bb").is_err(), "{all:?}");
    }

    #[test]
    fn firefox_profiles_and_its_default() {
        let ini = "[Profile0]\nName=default-release\nIsRelative=1\nDefault=1\n[Profile1]\nName=Work\n";
        let (all, last) = firefox(ini);
        assert_eq!(all.len(), 2);
        assert_eq!(last.as_deref(), Some("default-release"));
    }

    #[test]
    fn site_names_become_addresses() {
        assert_eq!(address("github.com").as_deref(), Ok("https://github.com"));
        assert_eq!(address("https://example.com/a").as_deref(), Ok("https://example.com/a"));
        assert_eq!(address("http://127.0.0.1:5000/x").as_deref(), Ok("http://127.0.0.1:5000/x"));
        assert!(is_site("github.com") && !is_site("photoshop"));
    }

    /// r33i, point 8: only http and https reach the browser, and never a value that reads as one of its flags.
    #[test]
    fn only_web_addresses_reach_the_browser() {
        for bad in [
            "--load-extension=C:\\x.dir",
            "-foo.com",
            "javascript:alert(1)",
            "file:///C:/a.html",
            "chrome://settings",
            "about:blank",
        ] {
            assert!(!is_site(bad), "{bad}");
        }
    }
}
