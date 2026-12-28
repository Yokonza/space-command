//! One index of what can be opened: Start menu shortcuts of both places and shell:AppsFolder (Store apps, Claude,
//! Codex) from `crate::apps`, App Paths and uninstall entries. Built in the background at start and again when the
//! Start menu changes; a miss rebuilds it once. A shortcut keeps its own arguments, so starters such as Discord's
//! `Update.exe --processStart` work as Start does.

use super::sys::{ROOTS, reg_keys, reg_text};
use crate::apps::{App, Launch};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[derive(Default)]
pub struct Index {
    apps: Mutex<Option<(Arc<Vec<App>>, Instant)>>,
    /// Held while the first list is made.
    first: Mutex<()>,
}

impl Index {
    /// Builds at once on its own thread and keeps itself fresh while the Start menu changes.
    pub fn start() -> Arc<Index> {
        let ix = Arc::new(Index::default());
        let me = ix.clone();
        std::thread::spawn(move || {
            me.get();
            watch(&me);
        });
        ix
    }

    pub fn rebuild(&self) -> Arc<Vec<App>> {
        let all = Arc::new(build());
        *self.apps.lock().unwrap_or_else(|e| e.into_inner()) = Some((all.clone(), Instant::now()));
        all
    }

    /// The index now; the first one is made once, and who comes meanwhile waits for it.
    pub fn get(&self) -> Arc<Vec<App>> {
        let now = || self.apps.lock().unwrap_or_else(|e| e.into_inner()).as_ref().map(|(a, _)| a.clone());
        now().unwrap_or_else(|| {
            let _first = self.first.lock().unwrap_or_else(|e| e.into_inner());
            now().unwrap_or_else(|| self.rebuild())
        })
    }

    /// Younger than this: a miss is a miss, not an old index.
    pub fn fresh(&self, within: Duration) -> bool {
        self.apps.lock().unwrap_or_else(|e| e.into_inner()).as_ref().is_some_and(|(_, t)| t.elapsed() < within)
    }

    /// A list of one's own, no build (tests).
    pub fn with(apps: Vec<App>) -> Index {
        Index { apps: Mutex::new(Some((Arc::new(apps), Instant::now()))), ..Index::default() }
    }
}

fn build() -> Vec<App> {
    let mut apps = crate::apps::all();
    apps.retain(|a| !installer(&a.name, a.program.as_deref().unwrap_or(Path::new(""))));
    let mut seen: HashSet<String> = apps.iter().map(|a| a.name.to_lowercase()).collect();
    let mut add = |name: String, exe: PathBuf| {
        let bad = ["update.exe", "helper"];
        let low = exe.to_string_lossy().to_lowercase();
        let ok = !installer(&name, &exe) && !bad.iter().any(|b| low.contains(b));
        if ok && exe.is_file() && low.ends_with(".exe") && seen.insert(name.to_lowercase()) {
            apps.push(App { name, launch: Launch::Shortcut(exe.clone()), program: Some(PathBuf::from(low)) });
        }
    };
    for root in ROOTS {
        let key = r"SOFTWARE\Microsoft\Windows\CurrentVersion\App Paths";
        for k in reg_keys(root, key) {
            if let Some(exe) = reg_text(root, &format!(r"{key}\{k}"), "") {
                let name = k.strip_suffix(".exe").or_else(|| k.strip_suffix(".EXE")).unwrap_or(&k).to_string();
                add(name, PathBuf::from(exe.trim_matches('"')));
            }
        }
        for key in [
            r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall",
            r"SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall",
        ] {
            for k in reg_keys(root, key) {
                let at = format!(r"{key}\{k}");
                let (Some(name), Some(icon)) = (reg_text(root, &at, "DisplayName"), reg_text(root, &at, "DisplayIcon")) else {
                    continue;
                };
                let exe = icon.split(',').next().unwrap_or("").trim().trim_matches('"').to_string();
                add(name, PathBuf::from(exe));
            }
        }
    }
    apps
}

/// r33u: an installer or uninstaller is never a program to open: "Uninstall Discord", a setup kept in Package Cache or
/// Windows' Installer folder.
fn installer(name: &str, exe: &Path) -> bool {
    let (n, p) = (name.to_lowercase(), exe.to_string_lossy().to_lowercase());
    let bad = ["unins", "setup", "installer", "package cache"];
    bad.iter().any(|b| n.contains(b) || p.contains(b))
}

/// Rebuilds a moment after anything in either Start menu changes (an install, an uninstall, a new shortcut).
fn watch(ix: &Index) {
    use windows::Win32::Storage::FileSystem::*;
    use windows::Win32::System::Threading::{INFINITE, WaitForMultipleObjects};
    let dirs = [("ProgramData", r"Microsoft\Windows\Start Menu\Programs"), ("APPDATA", r"Microsoft\Windows\Start Menu\Programs")];
    let notes: Vec<_> = dirs
        .iter()
        .filter_map(|(v, p)| std::env::var_os(v).map(|b| PathBuf::from(b).join(p)))
        .filter_map(|d| unsafe {
            FindFirstChangeNotificationW(
                &windows::core::HSTRING::from(d.as_os_str()),
                true,
                FILE_NOTIFY_CHANGE_FILE_NAME | FILE_NOTIFY_CHANGE_DIR_NAME,
            )
            .ok()
        })
        .collect();
    if notes.is_empty() {
        return;
    }
    loop {
        let r = unsafe { WaitForMultipleObjects(&notes, false, INFINITE) };
        let i = r.0 as usize;
        if i >= notes.len() {
            return;
        }
        std::thread::sleep(Duration::from_secs(2));
        notes.iter().for_each(|n| unsafe {
            let _ = FindNextChangeNotification(*n);
        });
        ix.rebuild();
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    #[test]
    fn installers_never_enter_the_index() {
        let i = |n, p: &str| super::installer(n, Path::new(p));
        assert!(i("Microsoft Visual C++ 2022", r"C:\ProgramData\Package Cache\{a1}\VC_redist.x64.exe"));
        assert!(i("Uninstall Discord", r"c:\users\a\appdata\local\discord\update.exe"));
        assert!(i("Foo", r"C:\Windows\Installer\{b2}\icon.exe"));
        assert!(i("Bar", r"c:\program files\bar\unins000.exe"));
        assert!(i("Steam Setup", ""));
        assert!(!i("Discord", r"c:\users\a\appdata\local\discord\app-1.0.9\discord.exe"));
        assert!(!i("Notepad", ""));
    }

    /// An order right after the start waits for the list being made, and never makes it a second time beside it.
    #[test]
    fn the_first_list_is_made_once() {
        for n in [1, 2] {
            let (ix, t) = (super::Index::default(), std::time::Instant::now());
            let lists: Vec<_> = std::thread::scope(|s| {
                let all: Vec<_> = (0..n).map(|_| s.spawn(|| ix.get())).collect();
                all.into_iter().map(|g| g.join().unwrap()).collect()
            });
            println!("{n} at once: {:?}, {} programs", t.elapsed(), lists[0].len());
            assert!(lists.iter().all(|l| std::sync::Arc::ptr_eq(l, &lists[0])), "made more than once");
        }
    }
}
