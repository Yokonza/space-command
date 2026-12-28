//! Our own programs for PC order tests (r33b, r33i): copies of testwin under Temp with names nobody else uses, Edge
//! with its own data folder, and a tiny web server for its pages. Everything is ended by PID at the end.

use sc_core::pc::{Pc, PcDone, Place, What};
use sc_hands::apps::{App, Launch};
use sc_hands::pc::{Ctx, Index, run};
use sc_hands::reader::window_process;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};
use windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow;

/// Our folder under Temp; every process started from it, or listed, is ended by PID at the end.
pub struct Own {
    pub dir: PathBuf,
    pub kids: Vec<Child>,
}
impl Own {
    pub fn new(name: &str) -> Own {
        sc_hands::init();
        let dir = std::env::temp_dir().join(format!("sc-r33-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Own { dir, kids: vec![] }
    }
    /// A copy of testwin with a name of its own, in `sub` of our folder ("" for the folder itself).
    pub fn program_in(&self, sub: &str, name: &str) -> PathBuf {
        let d = self.dir.join(sub);
        std::fs::create_dir_all(&d).unwrap();
        let to = d.join(format!("{name}.exe"));
        std::fs::copy(env!("CARGO_BIN_EXE_testwin"), &to).unwrap();
        to
    }
    pub fn program(&self, name: &str) -> PathBuf {
        self.program_in("", name)
    }
    /// Started by the test; its window handle and process id.
    pub fn run(&mut self, exe: &Path, title: &str, extra: &[&str]) -> (u64, u32) {
        let mut c =
            Command::new(exe).arg(title).arg(&self.dir).args(extra).arg("--front").stdout(Stdio::piped()).spawn().unwrap();
        let mut line = String::new();
        let _ = BufReader::new(c.stdout.take().unwrap()).read_line(&mut line);
        let pid = c.id();
        self.kids.push(c);
        (line.trim().parse().unwrap(), pid)
    }
    pub fn start(&mut self, exe: &Path, extra: &[&str]) -> u64 {
        self.run(exe, "Padr window", extra).0
    }
    /// A pid a test program wrote into our folder (`child.pid`, `helper.pid`).
    pub fn pid_file(&self, name: &str) -> u32 {
        let mut n = 0;
        until(name, Duration::from_secs(5), || {
            n = std::fs::read_to_string(self.dir.join(name)).ok().and_then(|s| s.trim().parse().ok()).unwrap_or(0);
            n != 0
        });
        n
    }
    /// The program wrote its goodbye: it ended by itself, not killed.
    pub fn said_bye(&self, pid: u32) -> bool {
        self.dir.join(format!("bye-{pid}.txt")).exists()
    }
}

/// Windows of programs under our folder.
pub fn mine(dir: &Path, w: u64) -> bool {
    let dir = PathBuf::from(dir.to_string_lossy().to_lowercase());
    sc_hands::pc::exe_of(window_process(w)).is_some_and(|p| p.starts_with(&dir))
}

/// It and what it started, by checked children (never `taskkill /t`, which follows reused parent numbers).
fn kill(pid: u32) {
    sc_hands::pc::end_all(&[pid]);
}

impl Drop for Own {
    fn drop(&mut self) {
        for c in &mut self.kids {
            kill(c.id());
            let _ = c.kill();
            let _ = c.wait();
        }
        for f in ["child.pid", "helper.pid"] {
            if let Some(p) = std::fs::read_to_string(self.dir.join(f)).ok().and_then(|s| s.trim().parse().ok()) {
                kill(p);
            }
        }
        // Programs Pc started from our folder, by the path of their exe: never by name, as some copies are called
        // "python" or "chrome_proxy" and a name would end every program of that name on the PC (r35a).
        let f = format!(
            "Get-CimInstance Win32_Process | ? {{ $_.ExecutablePath -like '{}\\*' }} | % {{ Stop-Process -Id $_.ProcessId -Force }}",
            self.dir.display()
        );
        let _ = Command::new("powershell").args(["-NoProfile", "-Command", &f]).output();
        // Ended programs let go of their files a moment later.
        for _ in 0..30 {
            std::thread::sleep(Duration::from_millis(200));
            if std::fs::remove_dir_all(&self.dir).is_ok() || !self.dir.exists() {
                break;
            }
        }
    }
}

pub fn app(name: &str, exe: &Path) -> App {
    App {
        name: name.into(),
        launch: Launch::Shortcut(exe.into()),
        program: Some(PathBuf::from(exe.to_string_lossy().to_lowercase())),
    }
}

pub fn order(pc: Pc, ix: &Index, reach: &dyn Fn(u64) -> bool, blocked: &dyn Fn(u64) -> bool) -> PcDone {
    order_back(pc, ix, reach, blocked).0
}

/// r33x: the order, and what "undo that" would put back.
pub fn order_back(
    pc: Pc,
    ix: &Index,
    reach: &dyn Fn(u64) -> bool,
    blocked: &dyn Fn(u64) -> bool,
) -> (PcDone, Option<(String, sc_hands::journal_undo::Undo)>) {
    let press = |k: &str| sc_hands::input::keys(k, &|| true).is_ok();
    let cx = Ctx { index: ix, blocked, reach, press: &press };
    let (d, _, b) = run(&pc, &cx);
    (d, b)
}

pub fn open(what: &str) -> Pc {
    Pc::Open { what: What::App(what.into()), place: Place::default() }
}
pub fn close(what: &str, force: bool) -> Pc {
    Pc::Close { what: What::App(what.into()), force }
}

pub fn alive(exe: &Path) -> bool {
    let name = exe.file_name().unwrap().to_string_lossy().to_string();
    let out = Command::new("tasklist").args(["/FI", &format!("IMAGENAME eq {name}"), "/NH"]).output().unwrap();
    String::from_utf8_lossy(&out.stdout).to_lowercase().contains(&name.to_lowercase())
}

pub fn pid_alive(pid: u32) -> bool {
    let out = Command::new("tasklist").args(["/FI", &format!("PID eq {pid}"), "/NH"]).output().unwrap();
    String::from_utf8_lossy(&out.stdout).contains(&format!(" {pid} "))
}

pub fn until(what: &str, limit: Duration, mut f: impl FnMut() -> bool) {
    let end = Instant::now() + limit;
    while !f() {
        assert!(Instant::now() < end, "waited too long for {what}");
        std::thread::sleep(Duration::from_millis(5));
    }
}

pub fn front() -> u64 {
    unsafe { GetForegroundWindow() }.0 as u64
}

/// "TIME name: median, slowest (20 runs)", and the slowest under `limit`.
pub fn report(name: &str, mut t: Vec<Duration>, limit: Duration) {
    t.sort();
    let (mid, max) = (t[t.len() / 2], t[t.len() - 1]);
    eprintln!("TIME {name}: median {} ms, slowest {} ms ({} runs)", mid.as_millis(), max.as_millis(), t.len());
    assert!(max < limit, "{name}: {max:?} is over {limit:?}");
}

pub const EDGE: &str = r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe";

/// Edge's browser processes started with our data folder: Edge hands its start over to a new process, so the PID we
/// started is gone. Found by the folder in their command line; nothing else is ever touched.
pub fn our_edges(data: &Path) -> Vec<u32> {
    let f = format!(
        "Get-CimInstance Win32_Process -Filter \"Name='msedge.exe'\" | ? {{ $_.CommandLine -like '*{}*' -and $_.CommandLine -notlike '*--type=*' }} | % {{ $_.ProcessId }}",
        data.display()
    );
    let out = Command::new("powershell").args(["-NoProfile", "-Command", &f]).output().unwrap();
    String::from_utf8_lossy(&out.stdout).lines().filter_map(|l| l.trim().parse().ok()).collect()
}

/// Our Edge: its data folder (with a fake `Local State`), its first window, and the windows an order may reach.
pub struct OurEdge {
    pub data: PathBuf,
    pub window: u64,
    pub pids: Vec<u32>,
}
impl OurEdge {
    /// Started on `first`, with profiles Default ("Home", used last) and "Profile 2" ("Work").
    pub fn start(own: &mut Own, first: &str) -> OurEdge {
        let base = own.dir.join("data");
        let data = base.join(r"Microsoft\Edge\User Data");
        std::fs::create_dir_all(&data).unwrap();
        let state =
            r#"{"profile":{"last_used":"Default","info_cache":{"Default":{"name":"Home"},"Guest Profile":{"name":"Guest"}}}}"#;
        std::fs::write(data.join("Local State"), state).unwrap();
        // Pc's own starts of Edge use our data folder too.
        unsafe { std::env::set_var("SC_BROWSER_DATA", &base) };
        let edge = Command::new(EDGE)
            .arg(format!("--user-data-dir={}", data.display()))
            .args(["--no-first-run", "--no-default-browser-check", "--new-window", first])
            .spawn()
            .unwrap();
        own.kids.push(edge);
        let mut e = OurEdge { data, window: 0, pids: vec![] };
        // The first Edge of a new PC, and one with every core busy, takes long (test room).
        until("our Edge", Duration::from_secs(90), || {
            e.pids = our_edges(&e.data);
            !e.pids.is_empty()
        });
        until("our Edge window", Duration::from_secs(90), || {
            e.window = sc_hands::server::windows().iter().map(|x| x.window).find(|&x| e.reach(x)).unwrap_or(0);
            e.window != 0
        });
        until("its tabs", Duration::from_secs(60), || !sc_hands::pc::tab_names(e.window).is_empty());
        e
    }
    /// On top without taking the focus, as edge.rs does: Edge draws no page in a window that other windows cover.
    pub fn on_top(&self) {
        use windows::Win32::UI::WindowsAndMessaging::*;
        let h = windows::Win32::Foundation::HWND(self.window as *mut _);
        let _ = unsafe { SetWindowPos(h, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE) };
    }
    pub fn reach(&self, w: u64) -> bool {
        self.pids.contains(&window_process(w))
    }
}
impl Drop for OurEdge {
    fn drop(&mut self) {
        for p in our_edges(&self.data) {
            kill(p);
        }
        unsafe { std::env::remove_var("SC_BROWSER_DATA") };
    }
}

/// A web server on 127.0.0.1 for `checks/pages` and our own `tabs.html` (a page with its own role=tab tabs). The
/// address of `name`.
pub fn page(name: &str) -> String {
    static PORT: std::sync::OnceLock<u16> = std::sync::OnceLock::new();
    let port = *PORT.get_or_init(|| {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        std::thread::spawn(move || {
            for s in l.incoming().flatten() {
                std::thread::spawn(move || serve(s));
            }
        });
        port
    });
    format!("http://127.0.0.1:{port}/{name}")
}

const TABS_PAGE: &str = r#"<!doctype html><title>Zoo page</title><div role="tablist">
<div role="tab" aria-selected="true" tabindex="0">Zebra facts</div><div role="tab" aria-selected="false" tabindex="-1">Lion facts</div></div>"#;

/// `long.html`: what the page told last (its number and its state as JSON), and what is to happen to it next.
pub static TOLD: std::sync::Mutex<(u64, String)> = std::sync::Mutex::new((0, String::new()));
pub static NEXT: std::sync::Mutex<String> = std::sync::Mutex::new(String::new());

fn unescaped(s: &str) -> String {
    let (mut out, mut b) = (vec![], s.bytes());
    while let Some(c) = b.next() {
        let mut hex = || (b.next().unwrap() as char).to_digit(16).unwrap() as u8;
        out.push(if c == b'%' { hex() * 16 + hex() } else { c });
    }
    String::from_utf8(out).unwrap()
}

fn serve(mut s: std::net::TcpStream) {
    let mut req = vec![];
    let mut buf = [0u8; 2048];
    while !req.windows(4).any(|w| w == b"\r\n\r\n") {
        match s.read(&mut buf) {
            Ok(n) if n > 0 => req.extend_from_slice(&buf[..n]),
            _ => break,
        }
    }
    let req = String::from_utf8_lossy(&req);
    let name = req.split_whitespace().nth(1).unwrap_or("/").trim_start_matches('/').to_string();
    if let Some((n, state)) = name.strip_prefix("state/").and_then(|t| t.split_once('/')) {
        *TOLD.lock().unwrap() = (n.parse().unwrap(), unescaped(state));
    }
    let body = match name.as_str() {
        "next" => std::mem::take(&mut *NEXT.lock().unwrap()),
        "tabs.html" => TABS_PAGE.to_string(),
        // A page with 3,000 controls.
        "many.html" => {
            (1..=3000).fold("<!doctype html><title>Many</title>".to_string(), |p, i| p + &format!("<button>Item {i}</button>"))
        }
        n if !n.contains("..") => {
            std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("../checks/pages").join(n)).unwrap_or_default()
        }
        _ => String::new(),
    };
    let head =
        format!("HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len());
    let _ = s.write_all(head.as_bytes());
    let _ = s.write_all(body.as_bytes());
}
