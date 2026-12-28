//! Sites, new browser windows and tabs, in the browser and profile the person means: the one named, else the browser
//! window used last and its profile, else the default browser's last profile. Never Guest, never a new profile.

use super::browsers::{self, Browser};
use super::{Ctx, names, said};
use sc_core::pc::{PcDone, Place, TabTo};

/// The browser named, else the one whose window was in front last, else the default one, else Edge.
fn browser(named: Option<&str>, cx: &Ctx) -> Result<Browser, PcDone> {
    let all = browsers::known();
    if let Some(n) = named {
        return names::best(n, &all, |b| b.name).cloned().map_err(|near| said::not_found(n, near));
    }
    let last =
        super::shown(cx).into_iter().find_map(|(_, p, _)| all.iter().find(|b| p.ends_with(&format!("\\{}", b.exe))).cloned());
    Ok(last.or_else(|| browsers::default_browser(&all)).unwrap_or_else(|| all[1].clone()))
}

/// The profile folder: the one named, else the last used, else "Default" when there is one.
fn profile(b: &Browser, named: Option<&str>) -> Result<Option<String>, PcDone> {
    let (all, last) = browsers::profiles(b);
    if named == Some("other") {
        // "My other profile": the one not used last; with more than one, the person picks by name.
        let others: Vec<_> = all.iter().filter(|p| Some(&p.dir) != last.as_ref()).collect();
        return match others.as_slice() {
            [one] => Ok(Some(one.dir.clone())),
            many => Err(said::not_found("other profile", many.iter().filter_map(|p| p.names.first().cloned()).collect())),
        };
    }
    if let Some(n) = named {
        return browsers::named(&all, n)
            .map(|p| Some(p.dir.clone()))
            .map_err(|near| said::not_found(&format!("profile {n}"), near));
    }
    Ok(last.or_else(|| all.iter().find(|p| p.dir == "Default").map(|p| p.dir.clone())))
}

/// The browser's own exe with the profile and the address.
fn launch(b: &Browser, dir: Option<&str>, args: &[&str]) -> Result<(), String> {
    // r35u: a window made while the screen is off may never draw (Edge marks it hidden for good), so it goes on first.
    crate::awake::wake();
    let exe = browsers::exe_path(b).ok_or(format!("I could not find {}'s program.", b.name))?;
    let mut c = std::process::Command::new(exe);
    // Tests: their own browser data under Temp, never the person's.
    if browsers::test_data().is_some() && !b.firefox {
        c.arg(format!("--user-data-dir={}", b.data.display()));
    }
    match (dir, b.firefox) {
        (Some(d), false) => _ = c.arg(format!("--profile-directory={d}")),
        (Some(d), true) => _ = c.args(["-P", d]),
        (None, _) => {}
    }
    c.args(args).spawn().map(drop).map_err(|e| format!("{} did not start: {e}.", b.name))
}

fn in_where(b: &Browser, dir: Option<&str>) -> String {
    let (all, _) = browsers::profiles(b);
    let p = dir.and_then(|d| all.iter().find(|p| p.dir == d)).and_then(|p| p.names.first().cloned());
    match p {
        Some(p) if all.len() > 1 => format!("{} ({p})", b.name),
        _ => b.name.to_string(),
    }
}

/// r33q: "in the chrome I have open", "here": the browser window in front, else the one last in front, in its own
/// data folder and profile (its process's `--user-data-dir`, the profile it used last, else its
/// `--profile-directory`), through its own exe: a new tab there. With no browser window open, as any open.
/// Used last comes first: one process holds every profile's windows, and its command line names only the first.
fn here(site: &str, named: Option<&str>, cx: &Ctx) -> Option<Result<PcDone, PcDone>> {
    let w = window(named, cx)?;
    let pid = super::sys::pid_of(w);
    let exe = super::sys::exe_of(pid)?;
    let all = browsers::known();
    let file = exe.file_name()?.to_string_lossy().to_lowercase();
    let mut b = all.iter().find(|b| b.exe == file)?.clone();
    let cmd = super::sys::command_line(pid).unwrap_or_default();
    let data = super::sys::arg(&cmd, "--user-data-dir");
    if let Some(d) = &data {
        b.data = d.into();
    }
    let (_, last) = browsers::profiles(&b);
    let dir = last.or_else(|| super::sys::arg(&cmd, "--profile-directory"));
    let go = || -> Result<PcDone, PcDone> {
        let url = browsers::address(site).map_err(said::not)?;
        let mut c = std::process::Command::new(&exe);
        if let Some(d) = &data {
            c.arg(format!("--user-data-dir={d}"));
        }
        match (&dir, b.firefox) {
            (Some(d), true) => _ = c.args(["-P", d]),
            (Some(d), false) => _ = c.arg(format!("--profile-directory={d}")),
            (None, _) => {}
        }
        c.arg(&url).spawn().map_err(|e| said::not(format!("{} did not start: {e}.", b.name)))?;
        Ok(said::done(format!("Opening {site} in {}.", in_where(&b, dir.as_deref()))))
    };
    Some(go())
}

/// r35d: "play drake on spotify" with Spotify installed: the app's own search address, through Windows' handler for
/// it. Only a Spotify search with plain address letters; any other scheme is refused.
pub fn in_app(link: &str) -> PcDone {
    if !app_link(link) {
        return said::not(format!("I open only a Spotify search this way, and \"{link}\" is not one."));
    }
    match std::process::Command::new(crate::win_exe("explorer.exe")).arg(link).spawn() {
        Ok(_) => said::done("Opening the search in Spotify.".into()),
        Err(e) => said::not(format!("Spotify did not start: {e}.")),
    }
}

fn app_link(link: &str) -> bool {
    link.strip_prefix("spotify:search:")
        .is_some_and(|q| !q.is_empty() && q.bytes().all(|b| b.is_ascii_alphanumeric() || b"%-_.~".contains(&b)))
}

pub fn open(site: &str, place: &Place, cx: &Ctx) -> PcDone {
    if in_front(place)
        && let Some(r) = here(site, place.browser.as_deref(), cx)
    {
        return r.unwrap_or_else(|d| d);
    }
    let place = &Place { profile: place.profile.clone().filter(|p| p != "here"), ..place.clone() };
    let go = || -> Result<PcDone, PcDone> {
        let b = browser(place.browser.as_deref(), cx)?;
        let dir = profile(&b, place.profile.as_deref())?;
        let url = browsers::address(site).map_err(said::not)?;
        let how = own(&b, place);
        launch(&b, dir.as_deref(), &[how.0, &url].into_iter().filter(|a| !a.is_empty()).collect::<Vec<_>>())
            .map_err(said::not)?;
        Ok(said::done(format!("Opening {site}{} in {}.", how.1, in_where(&b, dir.as_deref()))))
    };
    go().unwrap_or_else(|d| d)
}

/// r35h: "here" is a new tab of the window in front; a private or new window never is (the page would land in that
/// window's history). Those go through `own`'s switch.
fn in_front(place: &Place) -> bool {
    place.profile.as_deref() == Some("here") && !place.private && !place.window
}

/// r35a: each browser's own switch for a private window or a new one, and how the answer says it.
fn own(b: &Browser, place: &Place) -> (&'static str, &'static str) {
    match (place.private, place.window) {
        (true, _) if b.firefox => ("-private-window", " in a private window"),
        (true, _) if b.exe == "msedge.exe" => ("--inprivate", " in an InPrivate window"),
        (true, _) if b.exe == "opera.exe" => ("--private", " in a private window"),
        (true, _) => ("--incognito", " in an incognito window"),
        (false, true) if b.firefox => ("-new-window", " in a new window"),
        (false, true) => ("--new-window", " in a new window"),
        _ => ("", ""),
    }
}

/// "Open Chrome work": a new window of that browser in that profile.
pub fn new_window(place: &Place, cx: &Ctx) -> PcDone {
    let go = || -> Result<PcDone, PcDone> {
        let b = browser(place.browser.as_deref(), cx)?;
        let dir = profile(&b, place.profile.as_deref())?;
        let how = match own(&b, place) {
            ("", _) => (if b.firefox { "-new-window" } else { "--new-window" }, ""),
            h => h,
        };
        launch(&b, dir.as_deref(), &[how.0]).map_err(said::not)?;
        Ok(said::done(format!("Opening {}{}.", in_where(&b, dir.as_deref()), how.1)))
    };
    go().unwrap_or_else(|d| d)
}

/// The browser window the order is for: the named browser's, else the browser window in front last.
fn window(named: Option<&str>, cx: &Ctx) -> Option<u64> {
    all_windows(named, cx).first().copied()
}

/// Every window of the named browser, else of every browser, front first.
fn all_windows(named: Option<&str>, cx: &Ctx) -> Vec<u64> {
    let exes: Vec<String> = match named {
        Some(n) => browser(Some(n), cx).map(|b| vec![b.exe.to_string()]).unwrap_or_default(),
        None => browsers::exe_names(),
    };
    super::shown(cx)
        .into_iter()
        .filter_map(|(w, p, _)| exes.iter().any(|e| p.ends_with(&format!("\\{e}"))).then_some(w))
        .collect()
}

/// A key only while it reaches that browser: a window that came forward since is left alone.
fn press_in(window: u64, key: &str, press: &dyn Fn(&str) -> bool) -> bool {
    crate::act::keys_reach(window) && press(key)
}

/// r33y: "go to the YouTube tab", "close the Gmail tab": in every browser window, the one in front first. Two that
/// fit: the one nearest the front, and the answer names the others.
fn named_tab(close: bool, n: &str, named: Option<&str>, cx: &Ctx) -> Option<(PcDone, u64)> {
    let ws: Vec<u64> = all_windows(named, cx).into_iter().filter(|&w| !(cx.blocked)(w)).collect();
    // A word as said first ("mail"), then the site it is near ("utube" is YouTube).
    let near = || sc_core::pc::near(n, &Default::default()).into_iter().next();
    let (w, t, others) = super::tabs::pick(&ws, n).or_else(|| super::tabs::pick(&ws, &near()?))?;
    if !super::wins::to_front(w) {
        return Some((said::not("Windows did not let me reach the browser window.".into()), w));
    }
    let also = match others.as_slice() {
        [] => String::new(),
        o => format!(" Also fits: {}.", o.iter().take(3).cloned().collect::<Vec<_>>().join(", ")),
    };
    let pressed = |k: &str| press_in(w, k, cx.press);
    let done = match close {
        true => match super::tabs::close(w, &t, &pressed) {
            Ok(name) => said::done(format!("Closed {name}.{also}")),
            Err(why) => said::not(why),
        },
        false if super::tabs::select(w, &t) => said::done(format!("{} is in front.{also}", t.name)),
        false => said::not(format!("I could not choose the tab {}.", t.name)),
    };
    Some((done, w))
}

pub fn tab(to: &TabTo, named: Option<&str>, cx: &Ctx) -> (PcDone, super::back::Back) {
    let found = match to {
        TabTo::Named(n) => named_tab(false, n, named, cx),
        TabTo::CloseNamed(n) => named_tab(true, n, named, cx),
        _ => None,
    };
    if let Some((d, w)) = found {
        let b = if d.done { super::back::tab(to, w, 1, "") } else { None };
        return (d, b);
    }
    let Some(w) = window(named, cx) else { return (said::not("No browser window is open.".into()), None) };
    if (cx.blocked)(w) {
        return (said::not("That browser is on your Never touch list, so I left it.".into()), None);
    }
    if !super::wins::to_front(w) {
        return (said::not("Windows did not let me reach the browser window.".into()), None);
    }
    let pressed = |k: &str| press_in(w, k, cx.press);
    // r33x: how many tabs it closed, for "undo that".
    let was = crate::reader::window_title(w);
    let (d, n) = tab_in(w, to, &pressed);
    let b = if d.done || n > 0 { super::back::tab(to, w, n, &was) } else { None };
    (d, b)
}

fn tab_in(w: u64, to: &TabTo, pressed: &dyn Fn(&str) -> bool) -> (PcDone, usize) {
    let closed = |r: Result<String, String>| match r {
        Ok(name) => (said::done(format!("Closed {name}.")), 1),
        Err(why) => (said::not(why), 0),
    };
    match to {
        TabTo::Close => closed(super::tabs::close_current(w, pressed)),
        TabTo::CloseAllBut(keep) => match super::tabs::close_all_but(w, keep, pressed) {
            Ok(0) => (said::done(format!("Only tabs with {keep} were open, so I closed nothing.")), 0),
            Ok(n) if n > 5 => (
                said::done(format!(
                    "Closed {n} tabs and kept {keep}. Say \"reopen the tab I closed\" to bring them back one by one."
                )),
                n,
            ),
            Ok(n) => (said::done(format!("Closed {n} tabs and kept {keep}.")), n),
            Err(why) => (said::not(why), 0),
        },
        TabTo::Shut { keep, tabs } => match super::tabs::shut(w, *keep, tabs, pressed) {
            (0, Ok(())) => (said::done("No tab had to close.".into()), 0),
            (1, Ok(())) => (said::done("Closed 1 tab.".into()), 1),
            (n, Ok(())) if n > 5 => {
                (said::done(format!("Closed {n} tabs. Say \"reopen the tab I closed\" to bring them back one by one.")), n)
            }
            (n, Ok(())) => (said::done(format!("Closed {n} tabs.")), n),
            (0, Err(why)) => (said::not(why), 0),
            (n, Err(why)) => (said::not(format!("I closed {n} tabs, then stopped: {why}")), n),
        },
        TabTo::CloseOthers => match super::tabs::close_others(w, pressed) {
            Ok(0) => (said::done("No other tab was open.".into()), 0),
            Ok(n) => (said::done(format!("Closed {n} other tabs.")), n),
            Err(why) => (said::not(why), 0),
        },
        TabTo::CloseNamed(n) => match super::tabs::close_named(w, n, pressed) {
            Ok(name) => (said::done(format!("Closed {name}.")), 1),
            Err(Ok(near)) => (said::not_found(&format!("tab {n}"), near), 0),
            Err(Err(why)) => (said::not(why), 0),
        },
        TabTo::Named(n) => match super::tabs::choose(w, n) {
            Ok(name) => (said::done(format!("{name} is in front.")), 0),
            Err(near) => (said::not_found(&format!("tab {n}"), near), 0),
        },
        // r35i: a new or reopened tab is seen in the strip; a busy browser can drop the key, so it is pressed once more.
        TabTo::New | TabTo::Reopen => {
            let k = super::tabs::keys(to).unwrap_or_default();
            let n = super::tabs::names(w).len();
            // r35o: a strip that cannot be read (0 tabs) is no proof either way: the key is pressed once, and that is said.
            if n == 0 {
                return match pressed(&k) {
                    true => (said::done("I pressed the key for it, but I cannot see this browser's tabs.".into()), 0),
                    false => (said::not("The browser did not open the tab.".into()), 0),
                };
            }
            let came = |s| super::tabs::came(w, n, std::time::Duration::from_secs(s));
            // Once more only for a new tab and only while the browser is still in front: keys go to the window in
            // front, and a second Ctrl+Shift+T brings back a tab or a whole window nobody asked for.
            let front = || crate::act::keys_reach(w);
            let again = || matches!(to, TabTo::New) && front() && pressed(&k) && came(2);
            match pressed(&k) && (came(if matches!(to, TabTo::New) { 2 } else { 4 }) || again()) {
                true => (said::done("Done.".into()), 0),
                false => (said::not("The browser did not open the tab.".into()), 0),
            }
        }
        other => match super::tabs::keys(other).is_some_and(|k| pressed(&k)) {
            true => (said::done("Done.".into()), 0),
            false => (said::not("The browser did not take it.".into()), 0),
        },
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn browser_keys_stop_when_another_window_comes_forward() {
        assert!(!super::press_in(0x7fff_0010, "ctrl+w", &|_| panic!("the key was pressed in another window")));
    }

    /// r35m: no private order reaches a normal window: never the tab "here", and every browser has its own switch.
    #[test]
    fn a_private_order_always_gets_a_private_window() {
        let here = |private, window| Place { profile: Some("here".into()), private, window, ..Default::default() };
        assert!(super::in_front(&here(false, false)));
        assert!(!super::in_front(&here(true, false)) && !super::in_front(&here(false, true)));
        for b in super::browsers::known() {
            let (switch, said) = super::own(&b, &here(true, false));
            assert!(switch.starts_with('-') && (said.contains("rivate") || said.contains("incognito")), "{}", b.name);
        }
    }

    #[test]
    fn only_a_spotify_search_opens_in_the_app() {
        assert!(super::app_link("spotify:search:drake%20live"));
        for bad in ["spotify:search:", "spotify:user:x", "spotify:search:a b", "spotify:search:x&calc", "ms-settings:x"] {
            assert!(!super::app_link(bad), "{bad}");
        }
    }
    use super::*;

    fn chrome(state: &str, tag: &str) -> (Browser, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!("sc-pc-other-{tag}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("Local State"), state).unwrap();
        ["Default", "Profile 2", "Profile 3"].iter().for_each(|p| std::fs::create_dir_all(dir.join(p)).unwrap());
        (Browser { name: "Google Chrome", exe: "chrome.exe", data: dir.clone(), firefox: false }, dir)
    }

    /// r33i, point 8: "my other profile" is the one not used last; with more than one other, the names to choose.
    #[test]
    fn the_other_profile_is_the_one_not_used_last() {
        let two = r#"{"profile":{"last_used":"Default","info_cache":{"Default":{"name":"Home"},"Profile 2":{"name":"Work"},"Guest Profile":{"name":"Guest"}}}}"#;
        let (b, dir) = chrome(two, "two");
        let got = profile(&b, Some("other"));
        let _ = std::fs::remove_dir_all(dir);
        assert_eq!(got.ok().flatten().as_deref(), Some("Profile 2"));
        let three = r#"{"profile":{"last_used":"Default","info_cache":{"Default":{"name":"Home"},"Profile 2":{"name":"Work"},"Profile 3":{"name":"School"}}}}"#;
        let (b, dir) = chrome(three, "three");
        let got = profile(&b, Some("other"));
        let _ = std::fs::remove_dir_all(dir);
        let near = got.err().map(|d| d.near).unwrap_or_default();
        assert!(near.contains(&"Work".to_string()) && near.contains(&"School".to_string()), "{near:?}");
    }
}
