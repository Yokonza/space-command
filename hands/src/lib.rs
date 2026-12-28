//! Hands: the only part of Space Command that sees or touches the desktop.

pub mod act;
pub mod approve;
pub mod apps;
pub mod awake;
pub mod capture;
pub mod command;
mod field;
pub mod guide;
pub mod hooks;
pub mod input;
pub mod instant;
pub mod journal_undo;
pub mod ocr;
#[cfg(test)]
mod orders200;
pub mod page;
pub mod pc;
pub mod pipe;
pub mod plain;
pub mod reader;
pub mod record;
pub mod routine;
pub mod server;
pub mod shot;
pub mod system_apps;
pub mod system_settings;
pub mod teach;
mod watch;

use windows::Win32::System::Threading::{GetCurrentProcess, TerminateProcess};
use windows::Win32::UI::HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext};

/// Call once at the start, so positions are right on every monitor (C10).
/// COM kept up for the whole process, set up once and never ended. Without it the last thread to end its COM
/// unloaded shell code (urlmon) a delete's shell threads still ran in, and the process crashed (r18a).
pub(crate) fn keep_com() {
    static KEEP: std::sync::Once = std::sync::Once::new();
    KEEP.call_once(|| {
        let _ = unsafe { windows::Win32::System::Com::CoIncrementMTAUsage() };
    });
}

/// COM on this thread (multithreaded), with the process kept up. Every COM user starts here.
pub(crate) fn com() -> windows::core::HRESULT {
    use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};
    keep_com();
    unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }
}

pub fn init() {
    // Fails harmlessly when it was already set.
    let _ = unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
}

/// The only way Hands may close. A frozen app can trap a reading worker, and a normal exit
/// would then hang forever. The journal is already on disk, so nothing is lost.
pub fn exit(code: u32) -> ! {
    let _ = unsafe { TerminateProcess(GetCurrentProcess(), code) };
    std::process::abort()
}

pub const POWERSHELL: &str = r"System32\WindowsPowerShell\v1.0\powershell.exe";

/// One of Windows' own programs by its full path, asked of Windows: a bare name could start a file of that name next
/// to us or in the folder worked in (H6).
pub fn win_exe(name: &str) -> std::path::PathBuf {
    use std::os::windows::ffi::OsStringExt;
    let mut buf = [0u16; 260];
    let n = unsafe { windows::Win32::System::SystemInformation::GetSystemWindowsDirectoryW(Some(&mut buf)) } as usize;
    // Windows' folder always fits; 0 would mean it could not say, and then the usual place is the honest guess.
    let dir = buf.get(..n).filter(|d| !d.is_empty()).map_or(r"C:\Windows".into(), std::ffi::OsString::from_wide);
    std::path::Path::new(&dir).join(name)
}

#[cfg(test)]
#[test]
fn windows_own_programs_have_full_paths() {
    for name in ["explorer.exe", r"System32\shutdown.exe", r"System32\cmd.exe", r"System32\tar.exe", POWERSHELL] {
        let p = win_exe(name);
        assert!(p.is_absolute() && p.is_file(), "{}", p.display());
    }
}

/// As `tests/common::in_room`.
#[cfg(test)]
fn in_room() -> bool {
    std::env::var("USERNAME").as_deref() == Ok("WDAGUtilityAccount")
}

/// Same rule as `tests/common::no_turn`: tests that open windows or press real keys run only in a screen turn.
#[cfg(test)]
fn no_turn() -> bool {
    use std::io::Write;
    let skip = std::env::var("SC_SCREEN_TURN").as_deref() != Ok("1");
    if skip {
        let name = std::thread::current().name().unwrap_or("test").to_string();
        let _ = writeln!(
            std::io::stderr(),
            "skipped {name}: screen test, run it with python -I checks/agents.py --turn cargo test ..."
        );
    } else {
        // The screen tests of this library take turns: one held the front while another's window came up (r32f).
        // Held until the test's thread ends, so no caller has to keep a guard.
        static ONE: std::sync::Mutex<()> = std::sync::Mutex::new(());
        thread_local!(static HELD: std::cell::RefCell<Option<std::sync::MutexGuard<'static, ()>>> = const { std::cell::RefCell::new(None) });
        HELD.with(|h| {
            h.borrow_mut().get_or_insert_with(|| ONE.lock().unwrap_or_else(|e| e.into_inner()));
        });
    }
    skip
}

#[cfg(test)]
mod com_tests {
    /// r18g: COM stays up after every thread that used it has ended, so shell code is never unloaded under a
    /// thread still in it. Checked in a fresh process, alone: other tests' threads keep COM up in this one.
    #[test]
    fn com_outlives_every_thread_that_used_it() {
        use windows::Win32::System::Com::{
            APTTYPE, APTTYPE_MTA, APTTYPEQUALIFIER, APTTYPEQUALIFIER_IMPLICIT_MTA, CoGetApartmentType, CoUninitialize,
        };
        const NAME: &str = "com_tests::com_outlives_every_thread_that_used_it";
        if std::env::var_os("SC_COM_CHILD").is_none() {
            let out = std::process::Command::new(std::env::current_exe().unwrap())
                .args([NAME, "--exact", "--test-threads=1"])
                .env("SC_COM_CHILD", "1")
                .output()
                .unwrap();
            let text = String::from_utf8_lossy(&out.stdout);
            assert!(out.status.success() && text.contains("1 passed"), "{text}{}", String::from_utf8_lossy(&out.stderr));
            return;
        }
        for _ in 0..3 {
            std::thread::spawn(|| {
                let _ = super::com();
                unsafe { CoUninitialize() };
            })
            .join()
            .unwrap();
        }
        // A thread that never set up COM sees the process's MTA only while something keeps it up.
        let seen = std::thread::spawn(|| {
            let (mut kind, mut how) = (APTTYPE::default(), APTTYPEQUALIFIER::default());
            unsafe { CoGetApartmentType(&mut kind, &mut how) }.map(|_| (kind, how))
        })
        .join()
        .unwrap();
        assert_eq!(seen, Ok((APTTYPE_MTA, APTTYPEQUALIFIER_IMPLICIT_MTA)));
    }
}
