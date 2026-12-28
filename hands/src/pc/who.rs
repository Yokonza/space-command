//! What a program is on this PC (r33i): its own processes by path, or, for an app inside a host program (a Store app
//! in ApplicationFrameHost, a web app in a browser, a script in python.exe), only its windows. A host is never closed
//! or ended for one of its apps.

use super::names;
use super::sys::{exe_of, processes, shows, top, window_app_id, windows_of};
use crate::apps::{App, Launch};
use std::path::{Path, PathBuf};
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::WindowsAndMessaging::GetWindowTextLengthW;

/// Programs that run other people's apps: never one program, so only their apps' windows count.
const HOSTS: [&str; 20] = [
    "python",
    "pythonw",
    "py",
    "pyw",
    "cmd",
    "powershell",
    "pwsh",
    "node",
    "java",
    "javaw",
    "explorer",
    "chrome_proxy",
    "msedge_proxy",
    "mmc",
    "rundll32",
    "applicationframehost",
    "wscript",
    "cscript",
    "dllhost",
    "conhost",
];
const BROWSERS: [&str; 6] = ["chrome", "msedge", "brave", "vivaldi", "opera", "firefox"];

#[derive(Debug, Clone, PartialEq)]
pub enum Target {
    /// Its own processes: closed by their windows, ended only from the tray or with force.
    Program(Vec<u32>),
    /// Only these windows: closed one by one, their program never ended for them.
    Windows(Vec<u64>),
}

impl Target {
    /// Its windows a person would call its own, visible ones first.
    pub fn windows(&self) -> Vec<u64> {
        match self {
            Target::Program(pids) => super::wins::windows(pids),
            Target::Windows(ws) => ws.clone(),
        }
    }
}

fn stem(p: &Path) -> String {
    p.file_stem().map(|s| s.to_string_lossy().to_lowercase()).unwrap_or_default()
}

/// A host program, or a browser started as a web app (its shortcut's app id is the app's, "chrome._crx_...").
pub fn host(exe: &Path, app_id: Option<&str>) -> bool {
    let s = stem(exe);
    HOSTS.contains(&s.as_str()) || (BROWSERS.contains(&s.as_str()) && app_id.is_some_and(|id| id.contains("_crx_")))
}

/// A folder name of one version of a program ("app-1.0.9", "1.2.3"); "7-Zip" and "3DMark" are programs, not versions.
fn versioned(name: &str) -> bool {
    let n = name.to_lowercase();
    let number = |s: &str| s.starts_with(|c: char| c.is_ascii_digit()) && s.chars().all(|c| c.is_ascii_digit() || c == '.');
    number(n.strip_prefix("app-").unwrap_or(&n))
}

/// The program's install folder: its exe's folder, or the one above a version folder. None for Windows' own folders,
/// where only the same path counts.
pub fn home(exe: &Path) -> Option<PathBuf> {
    let dir = exe.parent()?;
    let dir = if dir.file_name().is_some_and(|n| versioned(&n.to_string_lossy())) { dir.parent()? } else { dir };
    let win = std::env::var("WINDIR").unwrap_or_else(|_| r"C:\Windows".into()).to_lowercase();
    let low = dir.to_string_lossy().to_lowercase();
    (!low.starts_with(&win) && dir.components().count() > 2).then(|| PathBuf::from(low))
}

/// Another exe of the same program: in its install folder, or in a version folder right inside it.
pub fn same_program(home: &Path, exe: &Path) -> bool {
    let Ok(rest) = exe.strip_prefix(home) else { return false };
    let parts: Vec<_> = rest.components().collect();
    parts.len() == 1 || parts.first().is_some_and(|c| versioned(&c.as_os_str().to_string_lossy()))
}

/// The program at `exe`: the same path, or an exe in a version folder of its install folder. Another exe right beside
/// it is another program (Office keeps Word, Excel and Outlook in one folder).
fn is_same(exe: &Path, got: &Path) -> bool {
    got == exe || home(exe).is_some_and(|h| same_program(&h, got) && got.parent() != Some(h.as_path()))
}

/// The processes of the program at `exe`.
fn by_path(exe: &Path) -> Vec<u32> {
    processes().into_iter().filter(|(pid, ..)| exe_of(*pid).is_some_and(|g| is_same(exe, &g))).map(|(pid, ..)| pid).collect()
}

/// Every top-level window a person sees (any process), with its process's exe.
fn all_shown() -> Vec<(u64, Option<PathBuf>)> {
    let pids: Vec<u32> = processes().into_iter().map(|(p, ..)| p).collect();
    windows_of(&pids).into_iter().filter(|&w| shows(w) && top(w)).map(|w| (w, exe_of(super::sys::pid_of(w)))).collect()
}

/// The windows of an app in a host: its app id, else a title that names it in a window of its own host program (a
/// web app's name is never a cmd or Explorer window's title).
fn by_window(app_id: Option<&str>, name: &str, program: Option<&Path>) -> Vec<u64> {
    let said = names::words(name);
    let title = |w: u64| {
        let n = unsafe { GetWindowTextLengthW(HWND(w as *mut _)) } as usize;
        let mut b = vec![0u16; n + 1];
        let got = unsafe { windows::Win32::UI::WindowsAndMessaging::GetWindowTextW(HWND(w as *mut _), &mut b) } as usize;
        String::from_utf16_lossy(&b[..got])
    };
    all_shown()
        .into_iter()
        .filter(|(w, exe)| match (app_id, window_app_id(*w)) {
            (Some(id), Some(got)) if got == id => true,
            _ => {
                exe.as_deref().is_some_and(|e| host(e, None) && program.is_none_or(|p| p == e))
                    && names::fit(&said, &title(*w)).is_some()
            }
        })
        .map(|(w, _)| w)
        .collect()
}

/// Only a name known: processes of that name that own a window of their own (shown or hidden in the tray).
fn by_name(name: &str) -> Vec<u32> {
    let want = names::words(name).concat();
    let has_window =
        |pid: u32| windows_of(&[pid]).into_iter().any(|w| top(w) && unsafe { GetWindowTextLengthW(HWND(w as *mut _)) } > 0);
    processes()
        .into_iter()
        .filter(|(pid, _, exe)| stem(Path::new(exe)) == want && has_window(*pid))
        .map(|(pid, ..)| pid)
        .collect()
}

/// r33q: two programs in one folder ("Sonar Chat.exe" and "Quill Pad.exe") are two: when the exe itself runs with
/// a window that shows, only it. A starter whose program is another exe (Discord's Update.exe) keeps the folder's.
fn exact(exe: &Path, all: Vec<u32>) -> Vec<u32> {
    let mine: Vec<u32> = all
        .iter()
        .copied()
        .filter(|&p| super::sys::exe_of(p).is_some_and(|e| e.to_string_lossy() == exe.to_string_lossy().to_lowercase()))
        .collect();
    let shows = super::sys::windows_of(&mine).into_iter().any(super::wins::visible);
    if shows { mine } else { all }
}

/// What `app` is running as now.
pub fn of(app: &App) -> Target {
    let app_id = match &app.launch {
        Launch::AppId(id) => Some(id.to_lowercase()),
        Launch::Shortcut(l) if l.extension().is_some_and(|x| x.eq_ignore_ascii_case("lnk")) => super::sys::shortcut_app_id(l),
        Launch::Shortcut(_) => None,
    };
    match app.program.as_deref() {
        Some(exe) if host(exe, app_id.as_deref()) => Target::Windows(by_window(app_id.as_deref(), &app.name, Some(exe))),
        Some(exe) => Target::Program(exact(exe, by_path(exe))),
        None if app_id.is_some() => Target::Windows(by_window(app_id.as_deref(), &app.name, None)),
        None => Target::Program(by_name(&app.name)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hosts_and_install_folders() {
        for h in
            [r"c:\python312\python.exe", r"c:\windows\system32\cmd.exe", r"c:\windows\explorer.exe", r"c:\x\chrome_proxy.exe"]
        {
            assert!(host(Path::new(h), None), "{h}");
        }
        let chrome = Path::new(r"c:\program files\google\chrome\application\chrome.exe");
        assert!(!host(chrome, None) && host(chrome, Some("chrome._crx_abc")));
        let discord = Path::new(r"c:\users\a\appdata\local\discord\update.exe");
        let h = home(discord).unwrap();
        assert!(same_program(&h, Path::new(r"c:\users\a\appdata\local\discord\app-1.0.9\discord.exe")));
        assert!(!same_program(&h, Path::new(r"c:\users\a\appdata\local\discord\other\kid.exe")));
        let old = Path::new(r"c:\users\a\appdata\local\discord\app-1.0.8\discord.exe");
        assert_eq!(home(old).as_deref(), Some(h.as_path()));
        assert_eq!(home(Path::new(r"c:\windows\notepad.exe")), None, "Windows' folder is never one program");
    }

    /// Review r33rb: "end task Word" never reaches Excel or Outlook beside it, and "7-Zip" is a program, not a version.
    #[test]
    fn a_program_is_never_the_one_beside_it() {
        let word = Path::new(r"c:\program files\microsoft office\root\office16\winword.exe");
        assert!(!is_same(word, Path::new(r"c:\program files\microsoft office\root\office16\excel.exe")));
        assert!(is_same(word, word));
        let discord = Path::new(r"c:\users\a\appdata\local\discord\update.exe");
        assert!(is_same(discord, Path::new(r"c:\users\a\appdata\local\discord\app-1.0.9\discord.exe")));
        assert!(is_same(Path::new(r"c:\g\chrome\application\chrome.exe"), Path::new(r"c:\g\chrome\application\131.0.1\x.exe")));
        let zip = Path::new(r"c:\program files\7-zip\7zfm.exe");
        assert_eq!(home(zip).as_deref(), Some(Path::new(r"c:\program files\7-zip")));
        assert!(!is_same(zip, Path::new(r"c:\program files\3dmark\3dmark.exe")));
    }
}
