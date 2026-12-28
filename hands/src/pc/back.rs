//! r33x: how a done PC order is taken back by "undo that". One entry an order; none when it did nothing.

use crate::journal_undo::Undo;
use sc_core::pc::{Pc, Place, Power, TabTo, What};
use std::path::PathBuf;

/// What "undo that" says it had done, and how it is taken back.
pub type Back = Option<(String, Undo)>;

/// "Undo that" after "open Chrome" closes Chrome only while it is as it was opened. Minutes later, or with more
/// windows, the person works in it: it says so instead (r35c).
pub fn in_use(name: &str, secs: u64, windows: usize) -> Option<String> {
    let why = match (secs, windows) {
        (_, 2..) => format!("{name} has {windows} windows open now"),
        (300.., _) => format!("I opened {name} {} minutes ago", secs / 60),
        _ => return None,
    };
    Some(format!("{why}, so I left it open. Say \"close {name}\" to close it"))
}

/// Programs one order closed: (name, how it comes back). Ended by force: nothing comes back.
pub fn closed(mut units: Vec<(String, Undo)>, force: bool) -> Back {
    let names: Vec<String> = units.iter().map(|u| u.0.clone()).collect();
    let list = match names.as_slice() {
        [] => return None,
        [one] => one.clone(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    };
    if force {
        return Some((format!("ended {list} by force, so what was in it is gone"), Undo::Cannot));
    }
    let undo = if units.len() == 1 { units.remove(0).1 } else { Undo::Many(units.into_iter().map(|u| u.1).collect()) };
    Some((format!("closed {list}"), undo))
}

/// How one closed program comes back: started again from its exe; an app in a host's window (a Store app, a
/// folder) by its name, as "open X" does.
pub fn reopen(name: &str, exe: Option<PathBuf>) -> Undo {
    match exe {
        Some(p) if !super::who::host(&p, None) => Undo::Reopen { program: p },
        _ => Undo::Order(Pc::Open { what: What::App(name.into()), place: Place::default() }),
    }
}

/// Turned off, restarted, asleep or logged out: nothing brings that back from here.
pub fn power(p: Power) -> (String, Undo) {
    let what = match p {
        Power::Shutdown => "shut down the PC",
        Power::Restart => "restarted the PC",
        Power::Sleep => "put the PC to sleep",
        Power::Logout => "logged you out",
        Power::Cancel => "stopped the PC from turning off",
    };
    (what.into(), Undo::Cannot)
}

/// A tab order done in a browser window, and `n` tabs it closed: each comes back with the browser's own key.
/// `was`: the window's title before the order.
pub fn tab(to: &TabTo, window: u64, n: usize, was: &str) -> Back {
    let who = crate::server::identity(window);
    let keys = |k: &TabTo| Undo::Keys { window, who, keys: super::tabs::keys(k).unwrap_or_default(), title: None, text: None };
    // r35c: Ctrl+W closes whatever tab is in front, so it is kept with the title of the tab this order put there.
    let ctrl_w = || Undo::Keys { window, who, keys: "ctrl+w".into(), title: Some(new_title(window, was)), text: None };
    Some(match to {
        TabTo::New => ("opened a new tab".into(), ctrl_w()),
        TabTo::Reopen => ("opened a closed tab again".into(), ctrl_w()),
        TabTo::Next => ("went to the next tab".into(), keys(&TabTo::Previous)),
        TabTo::Previous => ("went to the tab before".into(), keys(&TabTo::Next)),
        TabTo::At(_) | TabTo::Named(_) => ("went to another tab".into(), Undo::Cannot),
        _ if n == 0 => return None,
        _ if n == 1 => ("closed a tab".into(), keys(&TabTo::Reopen)),
        _ => (format!("closed {n} tabs"), Undo::Many(vec![keys(&TabTo::Reopen); n])),
    })
}

/// The title of the tab a new or reopened tab put in front: the browser names it a moment after the key.
fn new_title(window: u64, was: &str) -> String {
    let until = std::time::Instant::now() + std::time::Duration::from_millis(400);
    loop {
        let t = crate::reader::window_title(window);
        if t != was || std::time::Instant::now() > until {
            return t;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
}

/// r35c: keys kept with a tab's title go only to that same tab.
pub fn same_tab(title: &Option<String>, now: &str) -> bool {
    title.as_deref().is_none_or(|t| t == now)
}

/// A window moved, made small or large, or brought to the front: back where and as it was, and the window that
/// was in front (`before`, 0 for none) in front again. None when nothing changed.
pub fn placed(window: u64, what: String, was: (u32, [i32; 4]), before: u64) -> Back {
    if super::wins::was(window) == was && (before == 0 || before == window) {
        return None;
    }
    let before = if before == window { 0 } else { before };
    let who = crate::server::identity(window);
    Some((what, Undo::Placed { window, who, show: was.0, rect: was.1, before }))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// r33x, point 1: every done PC order is one entry; one that did nothing is none.
    #[test]
    fn every_done_pc_order_is_one_entry() {
        let exe = |s: &str| Some(PathBuf::from(s));
        let discord = reopen("Discord", exe(r"c:\x\discord.exe"));
        assert_eq!(discord, Undo::Reopen { program: r"c:\x\discord.exe".into() });
        let calc = reopen("Calculator", exe(r"c:\windows\system32\applicationframehost.exe"));
        assert_eq!(calc, Undo::Order(Pc::Open { what: What::App("Calculator".into()), place: Place::default() }));
        assert_eq!(closed(vec![("Discord".into(), discord.clone())], false), Some(("closed Discord".into(), discord.clone())));
        let (what, undo) = closed(vec![("Discord".into(), discord.clone()), ("Calculator".into(), calc.clone())], false).unwrap();
        assert_eq!((what.as_str(), undo), ("closed Discord and Calculator", Undo::Many(vec![discord.clone(), calc])));
        assert_eq!(closed(vec![("Discord".into(), discord)], true).unwrap().1, Undo::Cannot, "ended by force");
        assert_eq!(closed(vec![], false), None, "nothing closed, nothing on the stack");
        for p in [Power::Shutdown, Power::Restart, Power::Sleep, Power::Logout] {
            assert_eq!(power(p).1, Undo::Cannot);
        }
        assert_eq!(tab(&TabTo::CloseOthers, 0, 0, ""), None);
        let Some((what, Undo::Many(all))) = tab(&TabTo::CloseOthers, 0, 3, "") else { panic!("three tabs, one entry") };
        assert_eq!(what, "closed 3 tabs");
        assert!(all.len() == 3 && all.iter().all(|u| matches!(u, Undo::Keys { keys, .. } if keys == "ctrl+shift+t")));
        assert!(matches!(tab(&TabTo::New, 0, 0, ""), Some((_, Undo::Keys { keys, .. })) if keys == "ctrl+w"));
    }

    /// r35c: a program the person has worked in since is not closed by "undo that".
    #[test]
    fn an_opened_program_in_use_stays_open() {
        assert_eq!(in_use("Chrome", 20, 1), None);
        assert_eq!(in_use("Chrome", 20, 0), None);
        assert!(in_use("Chrome", 20, 2).unwrap().contains("2 windows"));
        assert!(in_use("Chrome", 1800, 1).unwrap().contains("30 minutes ago"));
    }

    /// r35c: "new tab", then the person goes to their mail tab: "undo that" never sends Ctrl+W to the mail.
    #[test]
    fn ctrl_w_goes_only_to_the_tab_it_opened() {
        let Some((_, Undo::Keys { title, .. })) = tab(&TabTo::New, 0, 0, "Inbox - Mail") else { panic!("one entry") };
        assert!(title.is_some(), "kept with the tab's title");
        assert!(same_tab(&Some("New Tab".into()), "New Tab"));
        assert!(!same_tab(&Some("New Tab".into()), "Inbox - Mail"), "another tab is in front");
        assert!(same_tab(&None, "anything"), "Ctrl+Z and Ctrl+Shift+T keep their old rule");
    }
}
