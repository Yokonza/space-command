//! Read speed on our own test window, no input. cargo run --release -p sc-hands --example readspeed
use sc_hands::reader::Reader;
use std::io::BufRead;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

fn main() {
    sc_hands::init();
    let folder = std::env::temp_dir().join(format!("sc-readspeed-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let testwin = std::env::current_exe().unwrap().parent().unwrap().parent().unwrap().join("testwin.exe");
    let mut win = Command::new(testwin).arg("SC readspeed").arg(&folder).args(["--form"]).stdout(Stdio::piped()).spawn().unwrap();
    let mut line = String::new();
    std::io::BufReader::new(win.stdout.take().unwrap()).read_line(&mut line).unwrap();
    let window: u64 = line.trim().parse().unwrap();
    let mut reader = Reader::new();
    let mut v: Vec<f64> = (0..30)
        .map(|_| {
            let t = Instant::now();
            reader.read(window, Duration::from_secs(2)).unwrap();
            t.elapsed().as_secs_f64() * 1000.0
        })
        .collect();
    v.sort_by(f64::total_cmp);
    let n = reader.read(window, Duration::from_secs(2)).unwrap().len();
    println!("read testwin {:.1} ms middle, {:.1} worst, {n} controls", v[15], v[29]);
    let _ = win.kill();
    let _ = win.wait();
    drop(reader);
    let _ = std::fs::remove_dir_all(&folder);
    sc_hands::exit(0);
}
