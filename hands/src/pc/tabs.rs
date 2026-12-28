//! Tabs, on the browser window the person used last (or the one named): the browser's own keys, and its
//! accessibility tree for a tab by name. Only the browser's own tabs: the walk never goes below a web page (a
//! Document), whose `role=tab` items are the page's. A tab is known by its runtime id, never by its title, and every
//! close is checked: exactly that tab went.

use sc_core::pc::{TabPick, TabTo};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::HWND;
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
use windows::Win32::UI::Accessibility::*;

/// The browser's shortcut for it; None: done another way.
pub fn keys(to: &TabTo) -> Option<String> {
    Some(match to {
        TabTo::New => "ctrl+t".into(),
        TabTo::Reopen => "ctrl+shift+t".into(),
        TabTo::Next => "ctrl+tab".into(),
        TabTo::Previous => "ctrl+shift+tab".into(),
        TabTo::At(n) if (1..=8).contains(n) => format!("ctrl+{n}"),
        TabTo::At(_) => "ctrl+9".into(),
        _ => return None,
    })
}

pub struct Tab {
    pub name: String,
    pub on: bool,
    e: IUIAutomationElement,
}

fn ui() -> Option<IUIAutomation> {
    let _ = crate::com();
    unsafe { CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER) }.ok()
}

/// The browser window's own tabs, left to right.
pub fn tabs(window: u64) -> Vec<Tab> {
    let read = || -> windows::core::Result<Vec<Tab>> {
        let a = ui().ok_or_else(windows::core::Error::empty)?;
        let walk = unsafe { a.ControlViewWalker()? };
        let mut out = vec![];
        let mut stack = vec![unsafe { a.ElementFromHandle(HWND(window as *mut _))? }];
        let mut seen = 0;
        while let Some(e) = stack.pop() {
            seen += 1;
            if seen > 3000 {
                break;
            }
            let mut kids = vec![];
            let mut c = unsafe { walk.GetFirstChildElement(&e) }.ok();
            while let Some(k) = c {
                c = unsafe { walk.GetNextSiblingElement(&k) }.ok();
                match unsafe { k.CurrentControlType() }.unwrap_or_default() {
                    t if t == UIA_DocumentControlTypeId => {}
                    t if t == UIA_TabItemControlTypeId => out.push(tab(k)),
                    _ => kids.push(k),
                }
            }
            stack.extend(kids.into_iter().rev());
        }
        Ok(selectable(out))
    };
    read().unwrap_or_default()
}

/// r35m: Chromium gives a tab group's header the role of a tab, and it cannot be selected: only items that can count,
/// unless none of the strip can (then all, as before).
fn selectable<T>(all: Vec<(T, bool)>) -> Vec<T> {
    let any = all.iter().any(|(_, s)| *s);
    all.into_iter().filter(|(_, s)| *s || !any).map(|(t, _)| t).collect()
}

/// The tab, and whether it can be selected.
fn tab(e: IUIAutomationElement) -> (Tab, bool) {
    let name = unsafe { e.CurrentName() }.map(|n| String::from_utf16_lossy(&n)).unwrap_or_default();
    let p = unsafe { e.GetCurrentPatternAs::<IUIAutomationSelectionItemPattern>(UIA_SelectionItemPatternId) };
    let can = p.is_ok();
    let on = p.and_then(|p| unsafe { p.CurrentIsSelected() }).is_ok_and(|b| b.as_bool());
    (Tab { name, on, e }, can)
}

/// The same tab (its runtime id), whatever its title is now.
fn same(a: &Tab, b: &Tab) -> bool {
    ui().is_some_and(|u| unsafe { u.CompareElements(&a.e, &b.e) }.is_ok_and(|x| x.as_bool()))
}

fn find(window: u64, t: &Tab) -> Option<Tab> {
    tabs(window).into_iter().find(|x| same(x, t))
}

fn selected_now(current: Option<bool>) -> bool {
    current == Some(true)
}

/// Chosen and seen chosen.
pub(super) fn select(window: u64, t: &Tab) -> bool {
    if selected_now(find(window, t).map(|x| x.on)) {
        return true;
    }
    let p = unsafe { t.e.GetCurrentPatternAs::<IUIAutomationSelectionItemPattern>(UIA_SelectionItemPatternId) };
    if p.and_then(|p| unsafe { p.Select() }).is_err() {
        return false;
    }
    wait(Duration::from_millis(500), || find(window, t).is_some_and(|x| x.on))
}

fn wait(limit: Duration, mut f: impl FnMut() -> bool) -> bool {
    let until = Instant::now() + limit;
    loop {
        if f() {
            return true;
        }
        if Instant::now() >= until {
            return false;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// The tabs beside this one (its tab strip's own tab items): a quick count with no walk of the whole window.
fn beside(t: &Tab) -> Option<usize> {
    let a = ui()?;
    let strip = unsafe { a.ControlViewWalker().ok()?.GetParentElement(&t.e) }.ok()?;
    let c = unsafe {
        a.CreatePropertyCondition(
            UIA_ControlTypePropertyId,
            &windows::Win32::System::Variant::VARIANT::from(UIA_TabItemControlTypeId.0),
        )
    }
    .ok()?;
    unsafe { strip.FindAll(TreeScope_Children, &c).ok()?.Length() }.ok().map(|n| n as usize)
}

/// Closes exactly this tab: chosen, seen chosen, closed with the browser's key, and seen gone with no other.
pub(super) fn close(window: u64, t: &Tab, press: &dyn Fn(&str) -> bool) -> Result<String, String> {
    if !select(window, t) {
        return Err(format!("I could not choose the tab {}.", t.name));
    }
    let strip = ui().and_then(|a| unsafe { a.ControlViewWalker().ok()?.GetParentElement(&t.e) }.ok());
    let before = beside(t).ok_or("I could not see the browser's tabs.")?;
    if !press("ctrl+w") {
        return Err("Stopped.".into());
    }
    // A closed tab's element answers no more.
    let went = wait(Duration::from_secs(2), || unsafe { t.e.CurrentControlType() }.is_err());
    let count = || {
        let a = ui()?;
        let c = unsafe {
            a.CreatePropertyCondition(
                UIA_ControlTypePropertyId,
                &windows::Win32::System::Variant::VARIANT::from(UIA_TabItemControlTypeId.0),
            )
        }
        .ok()?;
        unsafe { strip.as_ref()?.FindAll(TreeScope_Children, &c).ok()?.Length() }.ok().map(|n| n as usize)
    };
    let n = count().unwrap_or(0);
    match (went, n + 1 == before) {
        (true, true) => Ok(t.name.clone()),
        (true, false) => Err(format!("The browser closed {} and {} more tabs changed.", t.name, (before - 1).abs_diff(n))),
        (false, _) => Err(format!("The tab {} is still open.", t.name)),
    }
}

/// The tab in front, closed and checked; its name.
pub fn close_current(window: u64, press: &dyn Fn(&str) -> bool) -> Result<String, String> {
    let all = tabs(window);
    let t = all.iter().find(|t| t.on).ok_or("I could not see which tab is in front.")?;
    close(window, t, press)
}

/// r33y: the tab whose name fits best in these browser windows (front first): the best fit, then the window nearer
/// the front, then the tab in front, then the first from the left; with the names of the others that fit as well.
pub fn pick(windows: &[u64], said: &str) -> Option<(u64, Tab, Vec<String>)> {
    let mut all: Vec<(u64, Tab)> = windows.iter().flat_map(|&w| tabs(w).into_iter().map(move |t| (w, t))).collect();
    let seen: Vec<(u64, bool, &str)> = all.iter().map(|(w, t)| (*w, t.on, t.name.as_str())).collect();
    let order = rank(windows, &seen, said);
    let others = order.iter().skip(1).map(|&i| all[i].1.name.clone()).collect();
    let (w, t) = all.swap_remove(*order.first()?);
    Some((w, t, others))
}

/// The tabs (window, in front, name) that fit best, in the order `pick` takes them.
fn rank(windows: &[u64], tabs: &[(u64, bool, &str)], said: &str) -> Vec<usize> {
    let want = super::names::words(said);
    let score: Vec<Option<u8>> = tabs.iter().map(|t| super::names::fit(&want, t.2)).collect();
    let Some(top) = score.iter().flatten().max().copied() else { return vec![] };
    let at = |w: u64| windows.iter().position(|&x| x == w).unwrap_or(usize::MAX);
    let mut best: Vec<usize> = (0..tabs.len()).filter(|&i| score[i] == Some(top)).collect();
    best.sort_by_key(|&i| (at(tabs[i].0), !tabs[i].1, i));
    best
}

/// The tab whose name fits, chosen and seen chosen; its name, or the close names.
pub fn choose(window: u64, said: &str) -> Result<String, Vec<String>> {
    let all = tabs(window);
    let t = super::names::best(said, &all, |t| &t.name)?;
    if select(window, t) { Ok(t.name.clone()) } else { Err(vec![]) }
}

/// The tab whose name fits, closed and checked.
pub fn close_named(window: u64, said: &str, press: &dyn Fn(&str) -> bool) -> Result<String, Result<Vec<String>, String>> {
    let all = tabs(window);
    let t = super::names::best(said, &all, |t| &t.name).map_err(Ok)?;
    close(window, t, press).map_err(Err)
}

/// Every tab but the one in front, each closed and checked; stops at once when the kept tab is gone. How many closed.
pub fn close_others(window: u64, press: &dyn Fn(&str) -> bool) -> Result<usize, String> {
    let all = tabs(window);
    let keep = all.into_iter().find(|t| t.on).ok_or("I could not see which tab is in front.")?;
    let mut n = 0;
    loop {
        let all = tabs(window);
        if !all.iter().any(|t| same(t, &keep)) {
            return Err(format!("The tab {} went, so I stopped.", keep.name));
        }
        let Some(other) = all.iter().find(|t| !same(t, &keep)) else { break };
        close(window, other, press)?;
        n += 1;
    }
    match find(window, &keep) {
        Some(k) if select(window, &k) => Ok(n),
        _ => Err(format!("The tab {} went, so I stopped.", keep.name)),
    }
}

/// r33q: every tab whose title lacks `keep`, each closed and checked. No tab has it: nothing closed, and why.
pub fn close_all_but(window: u64, keep: &str, press: &dyn Fn(&str) -> bool) -> Result<usize, String> {
    let squash = |s: &str| s.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect::<String>();
    let want = squash(keep);
    let has = |t: &Tab| squash(&t.name).contains(&want);
    // The tab list can come back empty for a moment while the browser moves: read again for up to a second.
    let mut all = tabs(window);
    let _ = wait(Duration::from_secs(1), || {
        all = tabs(window);
        all.iter().any(has)
    });
    let kept: Vec<Tab> = all.iter().filter(|t| has(t)).map(|t| Tab { name: t.name.clone(), on: t.on, e: t.e.clone() }).collect();
    if kept.is_empty() || want.is_empty() {
        let open: Vec<&str> = all.iter().map(|t| t.name.as_str()).collect();
        return Err(format!("No tab has {keep} in it, so I closed nothing. Open tabs: {}.", open.join(", ")));
    }
    let mut n = 0;
    loop {
        let all = tabs(window);
        if !kept.iter().any(|k| all.iter().any(|t| same(t, k))) {
            return Err(format!("The {keep} tab went, so I stopped after {n}."));
        }
        let Some(other) = all.iter().find(|t| !kept.iter().any(|k| same(t, k))) else {
            // The kept tab is the one in front at the end.
            if let Some(k) = all.iter().find(|t| same(t, &kept[0])) {
                select(window, k);
            }
            return Ok(n);
        };
        close(window, other, press)?;
        n += 1;
    }
}

/// r35a: which tabs (left to right, the one in front) the picks name. Err: a pick that fits no tab, said plainly.
/// r35h: `whole`: to close, a name fits only a tab with each of its words whole ("art" is not "Article").
fn picked(names: &[&str], front: Option<usize>, picks: &[TabPick], whole: bool) -> Result<Vec<bool>, String> {
    let n = names.len();
    let mut chosen = vec![false; n];
    for p in picks {
        let hit: Vec<usize> = match p {
            TabPick::At(k) => (*k as usize).checked_sub(1).filter(|&i| i < n).into_iter().collect(),
            TabPick::Last => n.checked_sub(1).into_iter().collect(),
            // r35m: "the last three" with two open is not true of any two: nothing.
            TabPick::End(k) => n.checked_sub(*k as usize).map_or(vec![], |f| (f..n).collect()),
            TabPick::This => front.into_iter().collect(),
            TabPick::Right => front.map_or(vec![], |f| (f + 1..n).collect()),
            TabPick::Left => front.map_or(vec![], |f| (0..f).collect()),
            TabPick::Named(s) => {
                let want = super::names::words(s);
                let has = |i: usize| {
                    let w = super::names::words(names[i]);
                    want.iter().all(|x| w.contains(x))
                };
                (0..n).filter(|&i| if whole { has(i) } else { super::names::fit(&want, names[i]).is_some() }).collect()
            }
        };
        if hit.is_empty() {
            let what = match p {
                TabPick::At(k) => format!("No tab {k} is open"),
                TabPick::End(k) => format!("Only {n} tabs are open, not {k}"),
                TabPick::Named(s) => format!("No tab has {s} in it"),
                TabPick::Right | TabPick::Left | TabPick::This if front.is_none() => {
                    "I could not see which tab is in front".into()
                }
                TabPick::Right => "No tab is right of this one".into(),
                TabPick::Left => "No tab is left of this one".into(),
                _ => "No tab fits".into(),
            };
            return Err(format!("{what}, so I closed nothing. Open tabs: {}.", names.join(", ")));
        }
        for i in hit {
            chosen[i] = true;
        }
    }
    Ok(chosen)
}

/// r35a: the tabs picked (`keep`: every tab but them), each closed and checked. How many closed, and why it stopped.
pub fn shut(window: u64, keep: bool, picks: &[TabPick], press: &dyn Fn(&str) -> bool) -> (usize, Result<(), String>) {
    let all = tabs(window);
    let names: Vec<&str> = all.iter().map(|t| t.name.as_str()).collect();
    let chosen = match picked(&names, all.iter().position(|t| t.on), picks, !keep) {
        Ok(c) => c,
        Err(why) => return (0, Err(why)),
    };
    let (go, kept): (Vec<_>, Vec<_>) = all.into_iter().zip(chosen).partition(|(_, c)| *c != keep);
    let mut n = 0;
    for (t, _) in &go {
        let Some(t) = find(window, t) else { return (n, Err(format!("The tab {} went by itself, so I stopped.", t.name))) };
        if let Err(why) = close(window, &t, press) {
            return (n, Err(why));
        }
        n += 1;
    }
    if let Some(k) = kept.first().and_then(|(k, _)| find(window, k)).filter(|_| keep) {
        select(window, &k);
    }
    (n, Ok(()))
}

/// r35i: more tabs than `before` within `limit`.
pub(super) fn came(window: u64, before: usize, limit: Duration) -> bool {
    wait(limit, || tabs(window).len() > before)
}

/// The names of a browser window's own tabs, left to right.
pub fn names(window: u64) -> Vec<String> {
    tabs(window).into_iter().map(|t| t.name).collect()
}

#[cfg(test)]
mod tests {
    use sc_core::pc::TabPick::*;

    /// r35a: tabs by place and words; a pick that fits none closes nothing and says so.
    #[test]
    fn tabs_by_place_and_words() {
        let names = ["Inbox - Gmail", "Cats - YouTube", "News", "Mail app", "Dogs - YouTube"];
        let on = |c: Vec<bool>| c.iter().enumerate().filter(|x| *x.1).map(|x| x.0 + 1).collect::<Vec<_>>();
        let p = |picks: &[sc_core::pc::TabPick]| super::picked(&names, Some(2), picks, false).map(on);
        assert_eq!(p(&[At(2)]), Ok(vec![2]));
        assert_eq!(p(&[At(1), At(2)]), Ok(vec![1, 2]));
        assert_eq!(p(&[This, Named("mail".into())]), Ok(vec![3, 4]), "the word as said, not Gmail");
        assert_eq!(p(&[Right]), Ok(vec![4, 5]));
        assert_eq!(p(&[Left]), Ok(vec![1, 2]));
        assert_eq!(p(&[Named("youtube".into())]), Ok(vec![2, 5]));
        assert_eq!(p(&[Last]), Ok(vec![5]));
        assert_eq!(p(&[End(2)]), Ok(vec![4, 5]), "r35m: the last two");
        assert!(p(&[End(6)]).is_err_and(|e| e.contains("Only 5 tabs")));
        assert!(p(&[At(9)]).is_err_and(|e| e.contains("closed nothing")));
        assert!(p(&[Named("netflix".into())]).is_err_and(|e| e.contains("closed nothing")));
        assert!(super::picked(&names, None, &[This], false).is_err());
        // r35h: to close, "art" is not "Article"; to keep, a near name stays kept.
        let art = ["Article - News", "Art class"];
        assert_eq!(super::picked(&art, None, &[Named("art".into())], true).map(on), Ok(vec![2]));
        assert_eq!(super::picked(&art, None, &[Named("art".into())], false).map(on), Ok(vec![1, 2]));
    }

    /// r35m: a strip with a group header ("Work", no selection): tab 2 is the second real tab.
    #[test]
    fn a_group_header_is_no_tab() {
        let strip = vec![("Mail", true), ("Work", false), ("News", true), ("Shop", true)];
        assert_eq!(super::selectable(strip), ["Mail", "News", "Shop"]);
        assert_eq!(super::selectable(vec![("A", false), ("B", false)]), ["A", "B"], "none can: all, as before");
    }

    #[test]
    fn a_cached_selected_tab_must_still_be_selected_now() {
        assert!(super::selected_now(Some(true)));
        assert!(!super::selected_now(Some(false)), "the person chose another tab");
        assert!(!super::selected_now(None), "the tab or its window went");
    }

    /// r33y: a tab by name in every browser window: the best fit, then the window nearer the front, then the tab
    /// in front.
    #[test]
    fn the_tab_nearest_the_front_wins() {
        let tabs = [(2, true, "News"), (2, false, "Mail"), (1, false, "Shop"), (1, true, "Mail")];
        assert_eq!(super::rank(&[1, 2], &tabs, "mail"), [3, 1], "the front window's first, the other named");
        assert_eq!(super::rank(&[2, 1], &tabs, "mail"), [1, 3]);
        assert_eq!(super::rank(&[1, 2], &tabs, "news"), [0], "found in the window behind");
        assert!(super::rank(&[1, 2], &tabs, "youtube").is_empty());
    }
}
