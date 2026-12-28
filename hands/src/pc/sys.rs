//! Small reads of Windows: registry values and keys, running processes, the windows of a process.

use std::path::PathBuf;
use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
};
use windows::Win32::System::Registry::*;
use windows::Win32::UI::WindowsAndMessaging::{EnumWindows, GetWindowThreadProcessId};
use windows::core::{BOOL, HSTRING, PWSTR};

pub const ROOTS: [HKEY; 2] = [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE];

/// A text value ("" for the key's default value), environment variables expanded.
pub fn reg_text(root: HKEY, key: &str, value: &str) -> Option<String> {
    let mut buf = vec![0u16; 2048];
    let mut len = (buf.len() * 2) as u32;
    let r = unsafe {
        RegGetValueW(
            root,
            &HSTRING::from(key),
            &HSTRING::from(value),
            RRF_RT_REG_SZ | RRF_RT_REG_EXPAND_SZ,
            None,
            Some(buf.as_mut_ptr().cast()),
            Some(&mut len),
        )
    };
    if r.is_err() {
        return None;
    }
    let n = buf.iter().position(|&c| c == 0).unwrap_or(0);
    Some(String::from_utf16_lossy(&buf[..n])).filter(|s| !s.is_empty())
}

/// The names of a key's sub keys.
pub fn reg_keys(root: HKEY, key: &str) -> Vec<String> {
    let mut h = HKEY::default();
    if unsafe { RegOpenKeyExW(root, &HSTRING::from(key), None, KEY_READ, &mut h) }.is_err() {
        return vec![];
    }
    let mut out = vec![];
    for i in 0.. {
        let mut buf = [0u16; 256];
        let mut n = buf.len() as u32;
        if unsafe { RegEnumKeyExW(h, i, Some(PWSTR(buf.as_mut_ptr())), &mut n, None, None, None, None) }.is_err() {
            break;
        }
        out.push(String::from_utf16_lossy(&buf[..n as usize]));
    }
    let _ = unsafe { RegCloseKey(h) };
    out
}

/// (pid, parent pid, exe file name) of every process.
pub fn processes() -> Vec<(u32, u32, String)> {
    let mut out = vec![];
    unsafe {
        let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return out };
        let mut e = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut ok = Process32FirstW(snap, &mut e).is_ok();
        while ok {
            let n = e.szExeFile.iter().position(|&c| c == 0).unwrap_or(0);
            out.push((e.th32ProcessID, e.th32ParentProcessID, String::from_utf16_lossy(&e.szExeFile[..n])));
            ok = Process32NextW(snap, &mut e).is_ok();
        }
        let _ = CloseHandle(snap);
    }
    out
}

/// The full path of a running process, lower case.
pub fn exe_of(pid: u32) -> Option<PathBuf> {
    let (p, _) = crate::reader::program_of(pid);
    (!p.is_empty()).then(|| PathBuf::from(p.to_lowercase()))
}

/// Every top-level window, visible or not, of these processes.
pub fn windows_of(pids: &[u32]) -> Vec<u64> {
    unsafe extern "system" fn each(h: HWND, l: LPARAM) -> BOOL {
        unsafe { (*(l.0 as *mut Vec<u64>)).push(h.0 as u64) };
        true.into()
    }
    let mut all: Vec<u64> = vec![];
    let _ = unsafe { EnumWindows(Some(each), LPARAM(&mut all as *mut _ as isize)) };
    all.into_iter().filter(|&w| pids.contains(&pid_of(w))).collect()
}

pub fn pid_of(window: u64) -> u32 {
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(HWND(window as *mut _), Some(&mut pid)) };
    pid
}

/// `roots` and every process below them that started after its parent. Windows names a parent by number only, and
/// an ended parent's number can belong to a newer process: a program older than its "parent" is never in the tree.
pub fn tree(roots: &[u32], all: &[(u32, u32, String)], born: impl Fn(u32) -> Option<u64>) -> Vec<u32> {
    let mut set = roots.to_vec();
    let mut i = 0;
    while i < set.len() {
        let (parent, at) = (set[i], born(set[i]));
        for &(c, p, _) in all {
            if p == parent && !set.contains(&c) && matches!((at, born(c)), (Some(b), Some(k)) if k >= b) {
                set.push(c);
            }
        }
        i += 1;
    }
    set
}

/// Ends `roots` and what they started (`tree`), and nothing else.
pub fn end_all(roots: &[u32]) {
    use windows::Win32::System::Threading::{OpenProcess, PROCESS_TERMINATE, TerminateProcess};
    for p in tree(roots, &processes(), created) {
        if let Ok(h) = unsafe { OpenProcess(PROCESS_TERMINATE, false, p) } {
            let _ = unsafe { TerminateProcess(h, 1) };
            let _ = unsafe { CloseHandle(h) };
        }
    }
}

/// When a process started (FILETIME ticks): a child counts only when it started after its parent, because a
/// parent's number can belong to an old, ended process.
pub fn created(pid: u32) -> Option<u64> {
    use windows::Win32::Foundation::FILETIME;
    use windows::Win32::System::Threading::{GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION};
    let h = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }.ok()?;
    let (mut c, mut e, mut k, mut u) = (FILETIME::default(), FILETIME::default(), FILETIME::default(), FILETIME::default());
    let ok = unsafe { GetProcessTimes(h, &mut c, &mut e, &mut k, &mut u) }.is_ok();
    let _ = unsafe { CloseHandle(h) };
    ok.then_some(((c.dwHighDateTime as u64) << 32) | c.dwLowDateTime as u64)
}

/// The AppUserModelID key: a window's or a shortcut's app id.
const APP_ID: windows::Win32::Foundation::PROPERTYKEY = windows::Win32::Foundation::PROPERTYKEY {
    fmtid: windows::core::GUID::from_u128(0x9f4c2855_9f79_4b39_a8d0_e1d42de1d5f3),
    pid: 5,
};

fn id_of(store: windows::Win32::UI::Shell::PropertiesSystem::IPropertyStore) -> Option<String> {
    let v = unsafe { store.GetValue(&APP_ID) }.ok()?;
    let s = v.to_string();
    (!s.is_empty()).then(|| s.to_lowercase())
}

/// The app id a window carries (Store apps, web apps, programs that set one), lower case.
pub fn window_app_id(window: u64) -> Option<String> {
    use windows::Win32::UI::Shell::PropertiesSystem::SHGetPropertyStoreForWindow;
    let _ = crate::com();
    id_of(unsafe { SHGetPropertyStoreForWindow(HWND(window as *mut _)) }.ok()?)
}

/// The app id a shortcut gives what it starts (a web app's "Chrome._crx_..."), lower case.
pub fn shortcut_app_id(lnk: &std::path::Path) -> Option<String> {
    use windows::Win32::UI::Shell::PropertiesSystem::{GPS_DEFAULT, SHGetPropertyStoreFromParsingName};
    let _ = crate::com();
    id_of(unsafe { SHGetPropertyStoreFromParsingName(&HSTRING::from(lnk.as_os_str()), None, GPS_DEFAULT) }.ok()?)
}

/// Visible and larger than 1x1: something the person can see, of any kind (a save question too).
pub fn shows(window: u64) -> bool {
    use windows::Win32::UI::WindowsAndMessaging::{GetWindowRect, IsWindowVisible};
    let h = HWND(window as *mut _);
    let mut r = windows::Win32::Foundation::RECT::default();
    unsafe { IsWindowVisible(h).as_bool() && GetWindowRect(h, &mut r).is_ok() && r.right - r.left > 1 && r.bottom - r.top > 1 }
}

/// A window of its own: not a tool window, not owned by another. Caption or not.
pub fn top(window: u64) -> bool {
    use windows::Win32::UI::WindowsAndMessaging::*;
    let h = HWND(window as *mut _);
    unsafe {
        GetWindowLongW(h, GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW.0 == 0 && GetWindow(h, GW_OWNER).map_or(true, |o| o.0.is_null())
    }
}

/// r33q: the command line a process was started with (its own, as Windows keeps it).
pub fn command_line(pid: u32) -> Option<String> {
    use windows::Wdk::System::Threading::{NtQueryInformationProcess, ProcessCommandLineInformation};
    use windows::Win32::System::Threading::{OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION};
    let h = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }.ok()?;
    let mut buf = vec![0u64; 8192];
    let mut got = 0u32;
    let size = (buf.len() * 8) as u32;
    let st = unsafe { NtQueryInformationProcess(h, ProcessCommandLineInformation, buf.as_mut_ptr().cast(), size, &mut got) };
    let _ = unsafe { windows::Win32::Foundation::CloseHandle(h) };
    if st.is_err() {
        return None;
    }
    // A UNICODE_STRING (length in bytes, then a pointer) whose text follows it in the same buffer.
    let len = (buf[0] & 0xffff) as usize / 2;
    let ptr = buf[1] as *const u16;
    let start = buf.as_ptr() as usize;
    if (ptr as usize) < start || ptr as usize + len * 2 > start + size as usize {
        return None;
    }
    Some(String::from_utf16_lossy(unsafe { std::slice::from_raw_parts(ptr, len) }))
}

/// The value of `--name=value` in a command line, quoted or not.
pub fn arg(cmd: &str, name: &str) -> Option<String> {
    let key = format!("{name}=");
    let i = cmd.find(&key)? + key.len();
    let rest = &cmd[i..];
    let quoted_before = cmd[..i - key.len()].ends_with('"');
    let v = match rest.strip_prefix('"') {
        Some(r) => r.split('"').next()?,
        None if quoted_before => rest.split('"').next()?,
        None => rest.split(' ').next()?,
    };
    (!v.is_empty()).then(|| v.to_string())
}

#[cfg(test)]
mod arg_tests {
    #[test]
    fn args_quoted_or_not() {
        let c = r#""C:\chrome.exe" --user-data-dir="C:\Temp\a b" "--profile-directory=Profile 1" --no-first-run"#;
        assert_eq!(super::arg(c, "--user-data-dir").as_deref(), Some(r"C:\Temp\a b"));
        assert_eq!(super::arg(c, "--profile-directory").as_deref(), Some("Profile 1"));
        assert_eq!(super::arg("chrome.exe --profile-directory=Default x", "--profile-directory").as_deref(), Some("Default"));
        assert_eq!(super::arg("chrome.exe", "--user-data-dir"), None);
        // Our own process has a command line we can read.
        assert!(super::command_line(std::process::id()).is_some_and(|c| !c.is_empty()));
    }
}

#[cfg(test)]
mod tree_tests {
    /// r35e: 300 names 100 as its parent, but started before our 100: that 100 was an older, ended process, so 300
    /// is somebody else's program and stays. `taskkill /t` would have ended it.
    #[test]
    fn a_reused_parent_number_is_not_our_child() {
        let all = [(100, 1, String::new()), (200, 100, String::new()), (300, 100, String::new()), (400, 200, String::new())];
        let born = |p| {
            Some(match p {
                100 => 50,
                200 => 60,
                300 => 10,
                _ => 70,
            })
        };
        assert_eq!(super::tree(&[100], &all, born), vec![100, 200, 400]);
    }
}
