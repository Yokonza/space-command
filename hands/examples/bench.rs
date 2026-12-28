//! Speed of Hands on our own test window. Run with `checks/hands_bench.ps1`.
//! It moves the pointer inside the test window for a few seconds.

use sc_core::journal::Journal;
use sc_core::protocol::{Area, Button};
use sc_core::session::Control;
use sc_core::step::{Action, Expect, Step};
use sc_hands::act::Task;
use sc_hands::reader::{Reader, Where};
use sc_hands::{hooks, shot};
use std::io::BufRead;
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{HWND, POINT};
use windows::Win32::Graphics::Gdi::ClientToScreen;
use windows::Win32::UI::Input::KeyboardAndMouse::*;

fn middle(mut v: Vec<f64>) -> (f64, f64) {
    v.sort_by(f64::total_cmp);
    (v[v.len() / 2], v[v.len() - 1])
}
fn ms(t: Instant) -> f64 {
    t.elapsed().as_secs_f64() * 1000.0
}

fn main() {
    sc_hands::init();
    let folder = std::env::temp_dir().join(format!("sc-bench-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let testwin = std::env::current_exe().unwrap().parent().unwrap().parent().unwrap().join("testwin.exe");
    let mut win =
        Command::new(testwin).arg("SC bench").arg(&folder).args(["--canvas", "--top"]).stdout(Stdio::piped()).spawn().unwrap();
    let mut line = String::new();
    std::io::BufReader::new(win.stdout.take().unwrap()).read_line(&mut line).unwrap();
    let window: u64 = line.trim().parse().unwrap();
    let screen = |x, y| {
        let mut p = POINT { x, y };
        let _ = unsafe { ClientToScreen(HWND(window as *mut _), &mut p) };
        [p.x, p.y]
    };

    let mut reader = Reader::new();
    let reads: Vec<f64> = (0..30)
        .map(|_| {
            let t = Instant::now();
            reader.read(window, Duration::from_secs(2)).unwrap();
            ms(t)
        })
        .collect();
    let (read, read_worst) = middle(reads);

    let rect = shot::area_rect(&Area::Screen { monitor: 0 }).unwrap();
    let shots: Vec<f64> = (0..20)
        .map(|_| {
            let t = Instant::now();
            shot::take(rect, 1440, false, &[]).unwrap();
            ms(t)
        })
        .collect();
    let (picture, picture_worst) = middle(shots);

    let stop = Arc::new(Control::default());
    let (tell, _events) = std::sync::mpsc::channel();
    hooks::start(stop.clone(), tell).unwrap();
    hooks::set_takeover(true);
    let mut task = Task::new(stop.clone(), Journal::create(&folder, "bench", "Bench", 120).unwrap(), 200);
    hooks::set_active(true);
    let started = Instant::now();
    let clicks: Vec<f64> = (0..120)
        .map(|i| {
            let at = screen(20 + (i * 37) % 380, 300 + (i * 53) % 140);
            let step = Step { action: Action::Click { at, button: Button::Left, times: 1 }, expect: Expect::Nothing };
            let t = Instant::now();
            task.act(window, &Where::Point(at), &step, &mut |_| true).unwrap();
            ms(t)
        })
        .collect();
    let per_minute = 120.0 * 60.0 / started.elapsed().as_secs_f64();
    let (click, click_worst) = middle(clicks);

    // A move from another program counts as the person, so it must stop us.
    let delays: Vec<f64> = (0..10)
        .map(|i| {
            stop.resume();
            hooks::set_active(false);
            hooks::set_active(true);
            let mi = MOUSEINPUT { dx: if i % 2 == 0 { 20 } else { -20 }, dwFlags: MOUSEEVENTF_MOVE, ..Default::default() };
            let input = INPUT { r#type: INPUT_MOUSE, Anonymous: INPUT_0 { mi } };
            let t = Instant::now();
            unsafe { SendInput(&[input], size_of::<INPUT>() as i32) };
            while stop.ticket().is_some() && t.elapsed() < Duration::from_secs(1) {
                std::hint::spin_loop();
            }
            ms(t)
        })
        .collect();
    hooks::set_active(false);
    let (delay, delay_worst) = middle(delays);

    println!("read testwin      {read:6.1} ms middle, {read_worst:6.1} worst");
    println!("picture 1440      {picture:6.1} ms middle, {picture_worst:6.1} worst (primary screen)");
    println!("click             {click:6.1} ms middle, {click_worst:6.1} worst (pointer glide 40 ms)");
    println!("clicks per minute {per_minute:6.0}");
    println!("stop delay        {delay:6.2} ms middle, {delay_worst:6.2} worst");
    let _ = win.kill();
    let _ = win.wait();
    drop(task);
    let _ = std::fs::remove_dir_all(&folder);
    sc_hands::exit(0);
}
