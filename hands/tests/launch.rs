//! How long starting a program holds an order up, from the first one on. No window: the shortcut starts rundll32 with
//! nothing to do. cargo test -p sc-hands --test launch -- --ignored --nocapture

use sc_hands::apps::{App, Launch, start};
use std::time::Instant;

#[test]
#[ignore = "speed measurement"]
fn a_program_starts_at_once_from_the_first_time() {
    let lnk = std::env::temp_dir().join(format!("sc-launch-{}.lnk", std::process::id()));
    let make = format!(
        "$s=(New-Object -ComObject WScript.Shell).CreateShortcut('{}');$s.TargetPath='C:\\Windows\\System32\\rundll32.exe';$s.Save()",
        lnk.display()
    );
    assert!(std::process::Command::new("powershell").args(["-NoProfile", "-Command", &make]).status().unwrap().success());
    let app = App { name: "rundll32".into(), launch: Launch::Shortcut(lnk.clone()), program: None };
    let all: Vec<u128> = (0..5)
        .map(|_| {
            let t = Instant::now();
            start(&app).unwrap();
            t.elapsed().as_millis()
        })
        .collect();
    let _ = std::fs::remove_file(lnk);
    println!("start: {all:?} ms");
    assert!(all[0] < 300 && all[1] < 100, "{all:?}");
}

/// r39za: as a console program, testwin opened from Hands first got a console, and the check timed that too.
#[test]
fn testwin_is_a_window_program_like_the_apps_people_open() {
    let b = std::fs::read(env!("CARGO_BIN_EXE_testwin")).unwrap();
    let pe = u32::from_le_bytes(b[60..64].try_into().unwrap()) as usize;
    assert_eq!(b[pe + 92], 2, "PE subsystem: 2 is a window program, 3 a console program");
}
