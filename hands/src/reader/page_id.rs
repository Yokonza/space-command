//! What tells one browser page from another while its title lives ("(3) Inbox", a playing song): the selected tab of
//! the browser's own tab strip (its runtime id) and the page's address. Never below a web page: a page's own
//! `role=tab` items are not the browser's tabs.

use super::{ReadError, Ui, runtime_id};
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Accessibility::*;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PageId {
    pub tab: Option<Vec<i32>>,
    pub address: Option<String>,
}

impl PageId {
    /// The same tab showing the same page: what both sides know agrees. None: nothing known on both sides (a read
    /// failed), so the title must tell.
    pub fn same(&self, now: &PageId) -> Option<bool> {
        let tab = self.tab.is_some() && now.tab.is_some();
        let address = self.address.is_some() && now.address.is_some();
        let differs = (tab && self.tab != now.tab) || (address && self.address != now.address);
        (tab || address).then_some(!differs)
    }
}

/// The tab strip and the box that holds the page, found once per window.
pub(super) type Parts = (u64, IUIAutomationElement, IUIAutomationElement);

impl Ui {
    pub fn page_id(&self, window: u64) -> PageId {
        let cached = self.pages.borrow().clone().filter(|p| p.0 == window);
        if let Some(p) = cached
            && let Ok(id) = self.read_id(&p)
        {
            return id;
        }
        match self.parts(window) {
            Ok(p) => {
                let id = self.read_id(&p).unwrap_or_default();
                *self.pages.borrow_mut() = Some(p);
                id
            }
            Err(_) => PageId::default(),
        }
    }

    fn read_id(&self, (_, strip, holder): &Parts) -> Result<PageId, ReadError> {
        unsafe {
            let a = &self.automation;
            let on = a.CreatePropertyCondition(UIA_SelectionItemIsSelectedPropertyId, &true.into())?;
            let tab = strip.FindFirst(TreeScope_Children, &on).and_then(|t| runtime_id(&t)).ok();
            let doc = a.CreatePropertyCondition(UIA_ControlTypePropertyId, &UIA_DocumentControlTypeId.0.into())?;
            let address = holder
                .FindFirst(TreeScope_Children, &doc)
                .and_then(|p| p.GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId))
                .and_then(|v| v.CurrentValue())
                .map(|v| String::from_utf16_lossy(&v))
                .ok()
                .filter(|v| !v.is_empty())
                .map(|v| v.split('#').next().unwrap_or_default().to_string());
            match (tab, address) {
                (None, None) => Err(ReadError::NotFound),
                (tab, address) => Ok(PageId { tab, address }),
            }
        }
    }

    /// One walk through the browser's own controls: the parent of its tabs and of its page.
    fn parts(&self, window: u64) -> Result<Parts, ReadError> {
        unsafe {
            let walk = self.automation.ControlViewWalker()?;
            let mut stack = vec![self.automation.ElementFromHandle(HWND(window as *mut _))?];
            let (mut strip, mut holder, mut seen) = (None, None, 0);
            while let Some(e) = stack.pop() {
                seen += 1;
                if seen > 2000 || (strip.is_some() && holder.is_some()) {
                    break;
                }
                let mut kids = vec![];
                let mut c = walk.GetFirstChildElement(&e).ok();
                while let Some(k) = c {
                    c = walk.GetNextSiblingElement(&k).ok();
                    match k.CurrentControlType()? {
                        t if t == UIA_DocumentControlTypeId => holder = holder.or(Some(e.clone())),
                        t if t == UIA_TabItemControlTypeId => strip = strip.or(Some(e.clone())),
                        _ => kids.push(k),
                    }
                }
                stack.extend(kids.into_iter().rev());
            }
            match (strip, holder) {
                (Some(s), Some(h)) => Ok((window, s, h)),
                _ => Err(ReadError::NotFound),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::act::Task;
    use crate::reader::{Place, window_title};
    use sc_core::result::StepResult;
    use sc_core::step::{Action, Expect, Kind, Step};
    use std::path::{Path, PathBuf};
    use std::sync::Arc;
    use std::time::{Duration, Instant};

    fn page(dir: &Path, name: &str, title: &str) -> String {
        let html = format!(
            "<title>{title}</title><button onclick=\"window.clicks=(window.clicks||0)+1\" style=\"font-size:40px\">Go</button>"
        );
        std::fs::write(dir.join(name), html).unwrap();
        format!("file:///{}", dir.join(name).display().to_string().replace('\\', "/"))
    }

    fn until_title_changes(window: u64, was: &str) {
        let end = Instant::now() + Duration::from_secs(3);
        while window_title(window) == was && Instant::now() < end {
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    /// Presses Go on a page; right before the press (as it points) `change` happens to that page.
    fn press_while(title: &str, change: impl Fn(u64, &Path) + Send + 'static) -> (StepResult, u64) {
        // Each case its own folder: the Edge before may still hold its own for a moment.
        static CASE: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let case = CASE.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let dir: PathBuf = std::env::temp_dir().join(format!("sc-living-{}-{case}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        // The first Edge of a new PC answers late (test room): then it is opened again.
        let until = Instant::now() + Duration::from_secs(90);
        let w = loop {
            match crate::page::open(&page(&dir, "a.html", title), &dir.join("data")) {
                Ok(w) => break w,
                Err(e) => assert!(Instant::now() < until, "our Edge: {e}"),
            }
        };
        unsafe {
            use windows::Win32::UI::WindowsAndMessaging::{SW_SHOWNOACTIVATE, ShowWindow};
            let _ = ShowWindow(windows::Win32::Foundation::HWND(w as *mut _), SW_SHOWNOACTIVATE);
        }
        std::thread::sleep(Duration::from_millis(500));
        let journal = sc_core::journal::Journal::create(&dir.join("j"), "s", "Test", 5).unwrap();
        let mut t = Task::new(Arc::new(sc_core::session::Control::default()), journal, 5);
        let folder = dir.clone();
        t.pointing = Some(Box::new(move |_, _, _| change(w, &folder)));
        let step = Step { action: Action::Press, expect: Expect::Nothing };
        let r = t.step(w, &Place::named(Kind::Button, "Go"), &step, &mut |_| true).unwrap();
        let clicks = crate::page::js(w, "window.clicks||0").ok().and_then(|v| v.as_u64()).unwrap_or(0);
        crate::page::close_page(w);
        std::thread::sleep(Duration::from_millis(300));
        let _ = std::fs::remove_dir_all(&dir);
        (r, clicks)
    }

    fn retitle(to: &'static str) -> impl Fn(u64, &Path) + Send + 'static {
        move |w, _| {
            let was = window_title(w);
            crate::page::js(w, &format!("document.title = {to:?}")).unwrap();
            until_title_changes(w, &was);
        }
    }

    /// f28: a page that changes its own title is still that page; another tab or another site is not.
    #[test]
    fn a_living_title_is_the_same_page_another_tab_is_not() {
        if crate::no_turn() || !crate::page::available_edge() {
            return;
        }
        for (title, to) in
            [("(3) Inbox", "(4) Inbox"), ("Song A - Player", "▶ Song B - Player"), ("Anna - Chat", "Anna is typing - Chat")]
        {
            let (r, clicks) = press_while(title, retitle(to));
            assert!(matches!(r, StepResult::Seen(_)) && clicks == 1, "{title} -> {to}: {r:?}, {clicks} clicks");
        }
        let tab = |w: u64, dir: &Path| {
            let was = window_title(w);
            crate::page::new_tab(w, &page(dir, "b.html", "Other tab")).unwrap();
            until_title_changes(w, &was);
        };
        let jump = |w: u64, dir: &Path| {
            let was = window_title(w);
            let to = page(dir, "c.html", "Other site");
            crate::page::js(w, &format!("location.href = {to:?}")).unwrap();
            until_title_changes(w, &was);
        };
        let same_title_tab = |w: u64, dir: &Path| {
            crate::page::new_tab(w, &page(dir, "d.html", "Twin")).unwrap();
            std::thread::sleep(Duration::from_millis(800));
        };
        for (name, change) in [
            ("another tab", Box::new(tab) as Box<dyn Fn(u64, &Path) + Send>),
            ("another site", Box::new(jump)),
            ("another tab with the same title", Box::new(same_title_tab)),
        ] {
            let (r, clicks) = press_while(if name.contains("same") { "Twin" } else { "Mine" }, change);
            assert!(!matches!(r, StepResult::Seen(_)) && clicks == 0, "{name}: {r:?}, {clicks} clicks");
        }
    }
}
