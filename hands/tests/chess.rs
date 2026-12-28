//! A whole chess game with the real mouse, on a board that is only a picture (checks/chess). It moves the
//! pointer, so it is ignored by default: cargo test -p sc-hands --release --test chess -- --ignored --nocapture

mod common;
use sc_core::protocol::Button;
use sc_core::result::{Proof, StepResult};
use sc_core::step::{Action, Expect, Step};
use sc_hands::reader::{Reader, Where, window_title};
use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{HWND, LPARAM};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::BOOL;

const EDGE: &str = r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe";

/// Closed even when the test fails.
struct Closed(Child);
impl Drop for Closed {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// "Moves 2 | rnbq... w KQkq - 0 2"
fn position(window: u64) -> Option<(u32, String)> {
    let title = window_title(window);
    let (count, fen) = title.strip_prefix("Moves ")?.split_once(" | ")?;
    Some((count.parse().ok()?, fen.split(' ').take(6).collect::<Vec<_>>().join(" ")))
}

fn board_window(process: u32) -> Option<u64> {
    unsafe extern "system" fn each(h: HWND, found: LPARAM) -> BOOL {
        let found = unsafe { &mut *(found.0 as *mut (u32, u64)) };
        let h = h.0 as u64;
        if position(h).is_some() && sc_hands::reader::window_process(h) == found.0 {
            found.1 = h;
            return false.into();
        }
        true.into()
    }
    let mut found = (process, 0u64);
    let _ = unsafe { EnumWindows(Some(each), LPARAM(&mut found as *mut _ as isize)) };
    (found.1 != 0).then_some(found.1)
}

fn until<T>(what: &str, limit: Duration, mut f: impl FnMut() -> Option<T>) -> T {
    let end = Instant::now() + limit;
    loop {
        if let Some(t) = f() {
            return t;
        }
        assert!(Instant::now() < end, "waited too long for {what}");
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
#[ignore]
fn a_whole_chess_game_by_mouse() {
    if common::no_turn() {
        return;
    }
    sc_hands::init();
    let folder = std::env::temp_dir().join(format!("sc-chess-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let chess = Path::new(env!("CARGO_MANIFEST_DIR")).join("../checks/chess").canonicalize().unwrap();
    let plain = chess.display().to_string().trim_start_matches(r"\\?\").replace('\\', "/");
    let edge = Closed(
        Command::new(EDGE)
            .arg(format!("--app=file:///{plain}/index.html"))
            .arg(format!("--user-data-dir={}", folder.join("edge").display()))
            .args([
                // Else Edge starts again under another process id, and its window is never found (as in page.rs).
                "--edge-skip-compat-layer-relaunch",
                "--no-first-run",
                "--no-default-browser-check",
                "--disable-sync",
                "--window-size=900,980",
                "--window-position=80,20",
            ])
            .spawn()
            .unwrap(),
    );
    let window = until("the board", Duration::from_secs(90), || board_window(edge.0.id()));
    let h = HWND(window as *mut _);
    unsafe { SetWindowPos(h, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE) }.unwrap();
    let mut reader = Reader::new();
    let area = until("the canvas", Duration::from_secs(20), || {
        let all = reader.read(window, Duration::from_secs(3)).ok()?;
        all.into_iter().find(|c| c.seen.name.starts_with("Chess board")).map(|c| c.area)
    });

    let mut player = Closed(
        Command::new("node").arg(format!("{plain}/player.mjs")).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap(),
    );
    let mut ask = player.0.stdin.take().unwrap();
    let mut answers = BufReader::new(player.0.stdout.take().unwrap()).lines();

    let (w, hi) = (area.right - area.left, area.bottom - area.top);
    let square = w.min(hi) / 8;
    let corner = [area.left + (w - square * 8) / 2, area.top + (hi - square * 8) / 2];
    let at = |s: i32| [corner[0] + s % 8 * square + square / 2, corner[1] + s / 8 * square + square / 2];

    let stop = std::sync::Arc::new(sc_core::session::Control::default());
    let journal = sc_core::journal::Journal::create(&folder, "chess", "Chess", 200).unwrap();
    let mut task = sc_hands::act::Task::new(stop, journal, 400);
    let (mut asked, mut clicks, mut moving) = (0, 0u32, Duration::ZERO);
    let started = Instant::now();
    let mut last = String::new();
    for _ in 0..60 {
        let (count, fen) = position(window).unwrap();
        writeln!(ask, "{fen}").unwrap();
        let answer = answers.next().unwrap().unwrap();
        last = fen;
        if answer == "end" {
            break;
        }
        let (from, to) =
            answer.split_once(' ').filter(|_| !answer.starts_with("wrong")).unwrap_or_else(|| panic!("{answer} then {last}"));
        let t = Instant::now();
        for s in [from, to] {
            let p = at(s.parse().unwrap());
            let step = Step { action: Action::Click { at: p, button: Button::Left, times: 1 }, expect: Expect::Nothing };
            let r = task
                .act(window, &Where::Point(p), &step, &mut |_| {
                    asked += 1;
                    true
                })
                .unwrap();
            assert_eq!(r, StepResult::Seen(Proof::ScreenChanged), "move {answer} at {last}");
            clicks += 1;
        }
        until("my move", Duration::from_secs(2), || position(window).filter(|p| p.0 > count));
        moving += t.elapsed();
        // The board's own answer, or the end of the game.
        let end = Instant::now() + Duration::from_secs(10);
        while position(window).is_some_and(|p| p.1.split(' ').nth(1) == Some("b")) && Instant::now() < end {
            std::thread::sleep(Duration::from_millis(5));
            if position(window).is_some_and(|p| p.0 > count + 1) {
                break;
            }
        }
    }
    let moves = position(window).unwrap().0;
    println!(
        "{moves} moves, {clicks} proven clicks, asked {asked}; my moves alone: {:.0} clicks a minute; whole game {:.1} s; last position {last}",
        f64::from(clicks) * 60.0 / moving.as_secs_f64(),
        started.elapsed().as_secs_f64()
    );
    assert_eq!(asked, 1, "one yes covers the board");
    assert!(clicks >= 40);
    drop(edge);
    std::thread::sleep(Duration::from_millis(500));
    let _ = std::fs::remove_dir_all(&folder);
}
