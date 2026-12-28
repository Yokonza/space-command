//! What Windows shows in Start: Start menu shortcuts plus every item of shell:AppsFolder
//! (Store apps included), found by what a person would say.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use windows::Win32::Foundation::PROPERTYKEY;
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, CoTaskMemFree, IPersistFile, STGM_READ};
use windows::Win32::UI::Shell::PropertiesSystem::IPropertyStore;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::{SHOW_WINDOW_CMD, SW_SHOWNORMAL};
use windows::core::{GUID, HSTRING, Interface, PCWSTR, PWSTR};

#[derive(Debug, Clone, PartialEq)]
pub enum Launch {
    Shortcut(PathBuf),
    /// AppUserModelID.
    AppId(String),
}

#[derive(Debug, Clone, PartialEq)]
pub struct App {
    pub name: String,
    pub launch: Launch,
    /// The .exe it starts, lower case, when known.
    pub program: Option<PathBuf>,
}

// Defined here so Hands does not need the EnhancedStorage feature.
const PKEY_APP_ID: PROPERTYKEY = PROPERTYKEY { fmtid: GUID::from_u128(0x9f4c2855_9f79_4b39_a8d0_e1d42de1d5f3), pid: 5 };

const FILLER: [&str; 6] = ["the", "app", "application", "a", "an", "my"];

fn exe(p: PathBuf) -> Option<PathBuf> {
    let p = PathBuf::from(p.to_string_lossy().to_lowercase());
    (p.extension().is_some_and(|x| x == "exe")).then_some(p)
}

/// Every app in Start, one per name (a shortcut wins over an AppsFolder item).
pub fn all() -> Vec<App> {
    let lnks = start_menu();
    let chunk = lnks.len().div_ceil(6).max(1);
    let (targets, folder) = std::thread::scope(|s| {
        let folder = s.spawn(apps_folder);
        let parts: Vec<_> = lnks.chunks(chunk).map(|c| s.spawn(move || targets(c))).collect();
        (parts.into_iter().flat_map(|p| p.join().unwrap_or_default()).collect::<Vec<_>>(), folder.join().unwrap_or_default())
    });
    let mut seen = HashSet::new();
    let mut apps = vec![];
    for (lnk, program) in lnks.into_iter().zip(targets) {
        let Some(name) = lnk.file_stem().map(|s| s.to_string_lossy().into_owned()) else { continue };
        if !gone(&program) && seen.insert(name.to_lowercase()) {
            apps.push(App { name, launch: Launch::Shortcut(lnk), program });
        }
    }
    for (name, id, parsing) in folder {
        if seen.insert(name.to_lowercase()) {
            let program = Some(PathBuf::from(parsing)).filter(|p| p.is_file()).and_then(exe);
            apps.push(App { name, launch: Launch::AppId(id), program });
        }
    }
    apps
}

/// A shortcut whose program is no longer there: opening it, Windows asks to delete it or starts a file it guesses.
fn gone(program: &Option<PathBuf>) -> bool {
    program.as_ref().is_some_and(|p| !p.exists())
}

/// The .exe each shortcut starts. Runs on its own thread, so it starts COM there.
fn targets(lnks: &[PathBuf]) -> Vec<Option<PathBuf>> {
    com();
    let link: Option<IShellLinkW> = unsafe { CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER) }.ok();
    lnks.iter().map(|l| link.as_ref().and_then(|k| shortcut_target(k, l)).and_then(exe)).collect()
}

/// RPC_E_CHANGED_MODE is fine: the thread already has COM.
fn com() {
    let _ = crate::com();
}

fn take(p: PWSTR) -> String {
    let s = unsafe { p.to_string() }.unwrap_or_default();
    unsafe { CoTaskMemFree(Some(p.0 as _)) };
    s
}

/// (display name, AppUserModelID, parsing name) of each shell:AppsFolder item.
fn apps_folder() -> Vec<(String, String, String)> {
    com();
    let mut out = vec![];
    unsafe {
        let Ok(folder) = SHGetKnownFolderItem::<IShellItem>(&FOLDERID_AppsFolder, KF_FLAG_DEFAULT, None) else {
            return out;
        };
        let Ok(items) = folder.BindToHandler::<_, IEnumShellItems>(None, &BHID_EnumItems) else { return out };
        loop {
            let mut one = [None];
            let mut got = 0;
            if items.Next(&mut one, Some(&mut got)).is_err() || got == 0 {
                break;
            }
            let Some(item) = one[0].take() else { break };
            let Ok(name) = item.GetDisplayName(SIGDN_NORMALDISPLAY).map(take) else { continue };
            let Ok(item2) = item.cast::<IShellItem2>() else { continue };
            let Ok(id) = item2.GetString(&PKEY_APP_ID).map(take) else { continue };
            let parsing = item.GetDisplayName(SIGDN_DESKTOPABSOLUTEPARSING).map(take).unwrap_or_default();
            out.push((name, id, parsing));
        }
    }
    out
}

fn words(s: &str) -> Vec<String> {
    s.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(String::from).collect()
}

/// Apps matching what a person said. An exact name match wins alone; otherwise every app whose
/// name has, for each word said, a word starting with it. More than one means "several".
pub fn find<'a>(apps: &'a [App], said: &str) -> Vec<&'a App> {
    let want: Vec<String> = words(said).into_iter().filter(|w| !FILLER.contains(&w.as_str())).collect();
    if want.is_empty() {
        return vec![];
    }
    let exact: Vec<&App> = apps.iter().filter(|a| words(&a.name) == want).collect();
    if !exact.is_empty() {
        return exact;
    }
    apps.iter()
        .filter(|a| {
            let name = words(&a.name);
            want.iter().all(|w| name.iter().any(|n| n.starts_with(w.as_str())))
        })
        .collect()
}

/// For rules and the journal: the exe if known, else the AppsFolder or .lnk path.
pub fn launch_path(app: &App) -> String {
    match (&app.program, &app.launch) {
        (Some(p), _) => p.to_string_lossy().into_owned(),
        (None, Launch::AppId(id)) => format!("shell:AppsFolder\\{id}"),
        (None, Launch::Shortcut(l)) => l.to_string_lossy().into_owned(),
    }
}

/// What a plain shortcut starts: program, arguments, folder, how its window shows.
#[derive(Debug, PartialEq)]
struct Plain {
    exe: String,
    args: String,
    dir: String,
    show: SHOW_WINDOW_CMD,
    /// Its own taskbar identity (Discord, Word, Edge), else empty.
    id: String,
}

/// Opening a shortcut takes Windows 0.14 s, and 0.8 s the first time; its program alone 0.01 s (22 Dec). None: the
/// shortcut holds more than a program to start (an installer's own link, "run as administrator", %names% in its
/// arguments, no exe there), so Windows opens it as Start does.
fn plain(lnk: &Path) -> Option<Plain> {
    let link: IShellLinkW = unsafe { CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER) }.ok()?;
    let exe =
        shortcut_target(&link, lnk).filter(|p| p.extension().is_some_and(|x| x.eq_ignore_ascii_case("exe")) && p.is_file())?;
    let text = |f: &dyn Fn(&mut [u16]) -> windows::core::Result<()>| {
        let mut b = vec![0u16; 32768];
        f(&mut b).ok()?;
        Some(String::from_utf16_lossy(&b[..b.iter().position(|&c| c == 0)?]))
    };
    let special = (SLDF_HAS_DARWINID.0 | SLDF_RUNAS_USER.0) as u32;
    if unsafe { link.cast::<IShellLinkDataList>().ok()?.GetFlags().ok()? } & special != 0 {
        return None;
    }
    let id = unsafe { link.cast::<IPropertyStore>().ok()?.GetValue(&PKEY_APP_ID).ok()? };
    let id = if id.is_empty() { String::new() } else { id.to_string() };
    let args = text(&|b| unsafe { link.GetArguments(b) })?;
    let dir = text(&|b| unsafe { link.GetWorkingDirectory(b) })?;
    if args.contains('%') || dir.contains('%') {
        return None;
    }
    let show = unsafe { link.GetShowCmd() }.unwrap_or(SW_SHOWNORMAL);
    Some(Plain { exe: exe.to_string_lossy().into_owned(), args, dir, show, id })
}

/// Starts a program with the taskbar identity of its shortcut, as Start does. False: Windows has to do it (it wants
/// administrator, or the file came from the internet and Windows asks about it).
fn start_with_id(p: &Plain) -> bool {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Threading::*;
    if std::fs::metadata(format!("{}:Zone.Identifier", p.exe)).is_ok() {
        return false;
    }
    let (mut line, mut id) = (wide(&format!("\"{}\" {}", p.exe, p.args)), wide(&p.id));
    let dir = HSTRING::from(p.dir.as_str());
    let how = STARTUPINFOW {
        cb: size_of::<STARTUPINFOW>() as u32,
        lpTitle: PWSTR(id.as_mut_ptr()),
        dwFlags: STARTF_TITLEISAPPID | STARTF_USESHOWWINDOW,
        wShowWindow: p.show.0 as u16,
        ..Default::default()
    };
    let mut made = PROCESS_INFORMATION::default();
    let ok = unsafe {
        CreateProcessW(
            &HSTRING::from(p.exe.as_str()),
            Some(PWSTR(line.as_mut_ptr())),
            None,
            None,
            false,
            // Hands has no console: without its own, a console program (WSL) would have no window.
            CREATE_DEFAULT_ERROR_MODE | CREATE_NEW_CONSOLE,
            None,
            if p.dir.is_empty() { PCWSTR::null() } else { PCWSTR(dir.as_ptr()) },
            &how,
            &mut made,
        )
    }
    .is_ok();
    if ok {
        unsafe {
            let _ = CloseHandle(made.hThread);
            let _ = CloseHandle(made.hProcess);
        }
    }
    ok
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

pub fn start(app: &App) -> Result<(), String> {
    // r35u: a window made while the screen is off may never draw (Edge marks it hidden for good), so it goes on first.
    crate::awake::wake();
    let target = match &app.launch {
        Launch::Shortcut(l) => l.to_string_lossy().into_owned(),
        Launch::AppId(id) => format!("shell:AppsFolder\\{id}"),
    };
    com();
    let open = |what: &str, args: &str, dir: &str, show| unsafe {
        let (args, dir) = (HSTRING::from(args), HSTRING::from(dir));
        let given = |h: &HSTRING| if h.is_empty() { PCWSTR::null() } else { PCWSTR(h.as_ptr()) };
        ShellExecuteW(None, &HSTRING::from("open"), &HSTRING::from(what), given(&args), given(&dir), show)
    };
    if let Launch::Shortcut(l) = &app.launch
        && let Some(p) = plain(l)
        && if p.id.is_empty() { open(&p.exe, &p.args, &p.dir, p.show).0 as isize > 32 } else { start_with_id(&p) }
    {
        return Ok(());
    }
    let r = open(&target, "", "", SW_SHOWNORMAL);
    if r.0 as isize > 32 { Ok(()) } else { Err(format!("Could not start {} (code {})", app.name, r.0 as isize)) }
}

fn start_menu() -> Vec<PathBuf> {
    let roots =
        [("ProgramData", r"Microsoft\Windows\Start Menu\Programs"), ("APPDATA", r"Microsoft\Windows\Start Menu\Programs")];
    let mut found = vec![];
    let mut dirs: Vec<PathBuf> =
        roots.iter().filter_map(|(v, p)| std::env::var_os(v).map(|b| PathBuf::from(b).join(p))).collect();
    while let Some(d) = dirs.pop() {
        for e in std::fs::read_dir(&d).into_iter().flatten().flatten() {
            let p = e.path();
            if p.is_dir() {
                dirs.push(p);
            } else if p.extension().is_some_and(|x| x.eq_ignore_ascii_case("lnk")) {
                found.push(p);
            }
        }
    }
    found.sort();
    found
}

/// The program a Start menu shortcut starts. `link` is reused: one per thread is much faster.
fn shortcut_target(link: &IShellLinkW, lnk: &Path) -> Option<PathBuf> {
    unsafe {
        let file: IPersistFile = link.cast().ok()?;
        file.Load(&HSTRING::from(lnk), STGM_READ).ok()?;
        let mut buf = [0u16; 1024];
        link.GetPath(&mut buf, std::ptr::null_mut(), 0).ok()?;
        let n = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        (n > 0).then(|| PathBuf::from(String::from_utf16_lossy(&buf[..n])))
    }
}

#[cfg(test)]
mod tests {
    /// Review r33rb: a dead Start shortcut (its program uninstalled) is never what "open" starts.
    #[test]
    fn a_dead_shortcut_is_left_out() {
        assert!(super::gone(&Some(r"c:\no such folder\gone.exe".into())));
        assert!(!super::gone(&Some(std::env::current_exe().unwrap())));
        assert!(!super::gone(&None), "a shortcut to a page or a script stays");
    }

    /// A shortcut's program gets the same arguments and folder as from Start; one that holds more is left to Windows.
    #[test]
    fn a_plain_shortcut_starts_its_program_with_everything_in_it() {
        use super::*;
        com();
        let d = std::env::temp_dir().join(format!("sc-lnk-{}", std::process::id()));
        let work = d.join("a folder");
        std::fs::create_dir_all(&work).unwrap();
        let (script, out) = (d.join("w.vbs"), d.join("out.txt"));
        std::fs::write(
            &script,
            "Set f=CreateObject(\"Scripting.FileSystemObject\").CreateTextFile(WScript.Arguments(0))\r\n\
             f.Write WScript.Arguments(1) & \"|\" & WScript.Arguments(2) & \"|\" & \
             CreateObject(\"WScript.Shell\").CurrentDirectory\r\nf.Close\r\n",
        )
        .unwrap();
        let mut wscript = r"C:\Windows\System32\wscript.exe";
        let mut args = format!("//B \"{}\" \"{}\" \"two words\" --profile=\"Work 1\"", script.display(), out.display());
        // The room has no VBScript. PowerShell shows a window for a moment, so on a person's PC it is the other one.
        if crate::in_room() {
            let ps = d.join("w.ps1");
            let write = "[IO.File]::WriteAllText($args[0], (@($args[1], $args[2], (Get-Location).Path) -join '|'))";
            std::fs::write(&ps, write).unwrap();
            wscript = r"C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe";
            args = format!(
                "-NoProfile -ExecutionPolicy Bypass -File \"{}\" \"{}\" \"two words\" --profile=\"Work 1\"",
                ps.display(),
                out.display()
            );
        }
        let make = |name: &str, exe: &str, args: &str, admin: bool, id: &str| {
            let p = d.join(name);
            unsafe {
                let l: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).unwrap();
                l.SetPath(&HSTRING::from(exe)).unwrap();
                l.SetArguments(&HSTRING::from(args)).unwrap();
                l.SetWorkingDirectory(&HSTRING::from(work.as_path())).unwrap();
                if admin {
                    let list: IShellLinkDataList = l.cast().unwrap();
                    list.SetFlags(list.GetFlags().unwrap() | SLDF_RUNAS_USER.0 as u32).unwrap();
                }
                if !id.is_empty() {
                    let store: IPropertyStore = l.cast().unwrap();
                    store.SetValue(&PKEY_APP_ID, &windows::Win32::System::Com::StructuredStorage::PROPVARIANT::from(id)).unwrap();
                    store.Commit().unwrap();
                }
                l.cast::<IPersistFile>().unwrap().Save(&HSTRING::from(p.as_path()), true).unwrap();
            }
            p
        };
        let good = make("good.lnk", wscript, &args, false, "");
        let p = plain(&good).expect("a plain shortcut");
        assert!(p.exe.eq_ignore_ascii_case(wscript) && p.args == args && Path::new(&p.dir) == work, "{p:?}");
        assert_eq!(plain(&make("admin.lnk", wscript, &args, true, "")), None, "it asks for administrator");
        assert_eq!(plain(&make("names.lnk", wscript, "%USERPROFILE%", false, "")), None);
        assert_eq!(plain(&make("gone.lnk", r"C:\no such\x.exe", "", false, "")), None);
        assert_eq!(plain(&make("page.lnk", script.to_str().unwrap(), "", false, "")), None, "a script has no program of its own");

        let own = make("own.lnk", wscript, &args, false, "sc.test.Own");
        let p = plain(&own).unwrap();
        assert_eq!(p.id, "sc.test.Own");
        assert!(start_with_id(&p), "Windows started it with its identity");
        let want = format!("two words|--profile=Work 1|{}", work.display());
        let came = || {
            let t = std::time::Instant::now();
            let got = || std::fs::read_to_string(&out).unwrap_or_default();
            while got() != want && t.elapsed().as_secs() < 20 {
                std::thread::sleep(std::time::Duration::from_millis(30));
            }
            assert_eq!(got(), want);
            // The script may hold it a moment longer.
            while std::fs::remove_file(&out).is_err() && t.elapsed().as_secs() < 20 {
                std::thread::sleep(std::time::Duration::from_millis(30));
            }
        };
        came();
        start(&App { name: "good".into(), launch: Launch::Shortcut(good), program: None }).unwrap();
        came();
        let _ = std::fs::remove_dir_all(&d);
    }
}
