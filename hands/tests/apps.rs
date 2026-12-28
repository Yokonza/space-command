mod common;
use sc_hands::apps::{self, App, Launch};
use std::collections::HashSet;
use std::path::PathBuf;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::{EnumWindows, GetWindowTextW, IsWindowVisible, PostMessageW, WM_CLOSE};
use windows::core::BOOL;

fn app(name: &str) -> App {
    App { name: name.into(), launch: Launch::AppId(format!("{name}!App")), program: None }
}

#[test]
fn find_on_a_made_up_list() {
    let list = [app("Paint"), app("Paint 3D"), app("Snipping Tool"), app("Sticky Notes"), app("Notepad++")];
    let names = |said| apps::find(&list, said).iter().map(|a| a.name.clone()).collect::<Vec<_>>();
    assert_eq!(names("paint"), ["Paint"]);
    assert_eq!(names("open the paint app"), Vec::<String>::new()); // "open" is the caller's word
    assert_eq!(names("the Paint app"), ["Paint"]);
    assert_eq!(names("s"), ["Snipping Tool", "Sticky Notes"]);
    assert_eq!(names("snip"), ["Snipping Tool"]);
    assert!(names("excel").is_empty());
    assert!(names("the app").is_empty());
    assert_eq!(names("notepad"), ["Notepad++"]);
    assert_eq!(apps::launch_path(&list[0]), r"shell:AppsFolder\Paint!App");
    let lnk = App { name: "x".into(), launch: Launch::Shortcut(PathBuf::from(r"C:\x.lnk")), program: None };
    assert_eq!(apps::launch_path(&lnk), r"C:\x.lnk");
}

#[test]
fn finds_store_apps_on_this_pc() {
    let t = Instant::now();
    let all = apps::all();
    eprintln!("all(): {} apps in {:?}", all.len(), t.elapsed());
    // The room has one Store app.
    for said in if common::in_room() { &["settings"][..] } else { &["paint", "calculator", "notepad"] } {
        let found = apps::find(&all, said);
        eprintln!("{said}: {:?}", found.iter().map(|a| &a.name).collect::<Vec<_>>());
        let store = |a: &App| matches!(&a.launch, Launch::AppId(id) if id.contains('!'));
        assert!(found.iter().any(|a| store(a) && a.name.eq_ignore_ascii_case(said)), "{said}");
    }
}

fn windows() -> Vec<(isize, String)> {
    unsafe extern "system" fn each(h: HWND, l: LPARAM) -> BOOL {
        let out = unsafe { &mut *(l.0 as *mut Vec<(isize, String)>) };
        if unsafe { IsWindowVisible(h) }.as_bool() {
            let mut buf = [0u16; 256];
            let n = unsafe { GetWindowTextW(h, &mut buf) } as usize;
            out.push((h.0 as isize, String::from_utf16_lossy(&buf[..n])));
        }
        true.into()
    }
    let mut out = vec![];
    let _ = unsafe { EnumWindows(Some(each), LPARAM(&mut out as *mut _ as isize)) };
    out
}

#[test]
fn starts_calculator_and_closes_only_its_window() {
    if common::no_turn() {
        return;
    }
    // The person's own Settings is never the one here: in the room nobody has it open.
    let (name, wait) = if common::in_room() { ("Settings", 30) } else { ("Calculator", 5) };
    let before: HashSet<isize> = windows().into_iter().map(|w| w.0).collect();
    let all = apps::all();
    let calc = apps::find(&all, name).into_iter().find(|a| a.name == name).expect(name);
    apps::start(calc).unwrap();
    let t = Instant::now();
    let new = loop {
        if let Some((h, _)) = windows().into_iter().find(|(h, t)| t == name && !before.contains(h)) {
            break h;
        }
        assert!(t.elapsed() < Duration::from_secs(wait), "no new {name} window");
        std::thread::sleep(Duration::from_millis(100));
    };
    // A window just made can drop the first request to close: 28 Dec it stayed and stood in front of every test after.
    let t = Instant::now();
    while windows().iter().any(|w| w.0 == new) {
        assert!(t.elapsed() < Duration::from_secs(10), "{name} stays open");
        let _ = unsafe { PostMessageW(Some(HWND(new as _)), WM_CLOSE, WPARAM(0), LPARAM(0)) };
        std::thread::sleep(Duration::from_millis(200));
    }
}
