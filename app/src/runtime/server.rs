//! llama-server of llama.cpp, run hidden by the app: fetched once from the official release with a known hash,
//! started on a free port of 127.0.0.1 with a random key, one at a time, ended with the app (a job object).

use crate::app::lock;
use crate::net;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::SeqCst};
use std::time::Duration;
use tokio::process::{Child, Command};
use tokio::sync::Mutex;

/// How the reason starts when the server ends before it answers.
pub const WONT_START: &str = "Your model would not start.";

pub const BUILD: &str = "b13595";
/// (flavour, sha256, bytes) of `llama-<BUILD>-bin-win-<flavour>-x64.zip`. Vulkan runs on any graphics card;
/// the processor build is the fall back when Vulkan will not start.
const ZIPS: [(&str, &str, u64); 2] = [
    ("vulkan", "90c48700f271e845940181e5ae383be1c3ccc216081f09619ab53b63b3999159", 31_131_584),
    ("cpu", "0694c67b00dde53f8db856474cae4b45ae7619bb25dbec16a10dabc540c98a7f", 27_749_718),
];

/// Microsoft's C++ runtime: every llama.cpp build needs it, neither its zip nor a new Windows has it.
const PARTS: [&str; 3] = ["msvcp140.dll", "vcruntime140.dll", "vcruntime140_1.dll"];
/// Microsoft's own package of it (address, sha256, bytes), a plain zip. Used without an administrator.
const PARTS_FROM: (&str, &str, u64) = (
    "https://download.microsoft.com/download/4/7/c/47c6134b-d61f-4024-83bd-b9c9ea951c25/Microsoft.VCLibs.x64.14.00.Desktop.appx",
    "b56a9101f706f9d95f815f5b7fa6efbac972e86573d378b96a07cff5540c5961",
    6_764_349,
);
/// The package's own version. With 14.30 and older llama-server crashes at once, before one line of its log.
const PARTS_VERSION: (u16, u16) = (14, 39);
pub(crate) const NO_PARTS: &str =
    "Your model needs a part of Windows that is missing here, and I could not get it. Check your internet, then ask again.";
pub(crate) const LACKS_PARTS: &str = "Your model would not start: a part of Windows that it needs is missing.";

/// What to run: the model file, its vision part if any, and whether thinking is turned off (small models).
#[derive(Debug, Clone, PartialEq)]
pub struct Spec {
    pub model: PathBuf,
    pub mmproj: Option<PathBuf>,
    pub no_thinking: bool,
}

struct Running {
    spec: Spec,
    base: String,
    key: String,
    child: Child,
}

#[derive(Default)]
struct State {
    run: Option<Running>,
    /// The spec that ended by itself once already: a second end is not restarted.
    crashed: Option<Spec>,
}

/// Bumped by `stop`, which never waits: a load in progress sees it, ends its server and gives up.
static STOPS: AtomicU64 = AtomicU64::new(0);
/// "Keep the model ready": off, a model not used for `IDLE` is ended, so its memory is free again.
static KEEP: AtomicBool = AtomicBool::new(true);
static LAST_USE: std::sync::Mutex<Option<std::time::Instant>> = std::sync::Mutex::new(None);
const IDLE: Duration = Duration::from_secs(600);

/// Set by the app from the "Keep the model ready" setting.
pub fn keep_ready(on: bool) {
    KEEP.store(on, SeqCst);
}

/// Whether the model has been idle long enough to end (never when it is kept ready).
fn idle_too_long(keep: bool, last: Option<std::time::Instant>, now: std::time::Instant) -> bool {
    !keep && last.is_some_and(|t| now.duration_since(t) >= IDLE)
}

/// Looks once a minute; started with the first server.
fn watch_idle() {
    static ON: std::sync::Once = std::sync::Once::new();
    ON.call_once(|| {
        tokio::spawn(async {
            loop {
                tokio::time::sleep(Duration::from_secs(60)).await;
                let last = *lock(&LAST_USE);
                if idle_too_long(KEEP.load(SeqCst), last, std::time::Instant::now()) {
                    *lock(&LAST_USE) = None;
                    stop().await;
                }
            }
        });
    });
}

fn state() -> &'static Mutex<State> {
    static S: std::sync::OnceLock<Mutex<State>> = std::sync::OnceLock::new();
    S.get_or_init(Default::default)
}

/// The address and key of a running server for `spec`, starting it first when needed. Never two: another model
/// that runs is ended first. A server that ended by itself is started again once.
pub async fn ensure(spec: &Spec) -> Result<(String, String), String> {
    let mut s = state().lock().await;
    let stops = STOPS.load(SeqCst);
    *lock(&LAST_USE) = Some(std::time::Instant::now());
    watch_idle();
    if let Some(r) = s.run.as_mut() {
        match r.child.try_wait() {
            Ok(None) if r.spec == *spec => return Ok((r.base.clone(), r.key.clone())),
            Ok(None) => {
                let _ = r.child.kill().await;
            }
            _ if r.spec == *spec => {
                if s.crashed.as_ref() == Some(spec) {
                    s.run = None;
                    return Err(
                        "Your model stopped twice, so I did not start it again. Choose it again in Connections to retry.".into(),
                    );
                }
                s.crashed = Some(spec.clone());
            }
            _ => {}
        }
        s.run = None;
    }
    let dir = crate::store::dir().join("llama.cpp");
    #[cfg(test)]
    let dir = tests::FAKE.get().and_then(|f| f.parent()).map(Path::to_path_buf).unwrap_or(dir);
    let mut why = String::new();
    for (flavour, ..) in ZIPS {
        let exe = match binary(&dir, flavour).await {
            Ok(e) => e,
            Err(e) => {
                why = e;
                if why == NO_PARTS {
                    break; // the other build needs the same, so it is not fetched for nothing
                }
                continue;
            }
        };
        match start(&exe, spec, &dir, stops).await {
            Ok(r) => {
                let out = (r.base.clone(), r.key.clone());
                s.run = Some(r);
                return Ok(out);
            }
            Err(e) => why = e,
        }
    }
    Err(why)
}

/// A model of ours runs now.
pub fn running() -> bool {
    state().try_lock().is_ok_and(|mut s| s.run.as_mut().is_some_and(|r| matches!(r.child.try_wait(), Ok(None))))
}

/// Ends the running server, if any (Quit, or another model chosen). Never waits for a load: that one ends itself.
pub async fn stop() {
    STOPS.fetch_add(1, SeqCst);
    if let Ok(mut s) = state().try_lock()
        && let Some(mut r) = s.run.take()
    {
        let _ = r.child.kill().await;
    }
}

/// `llama-server.exe` of one flavour, fetched and unpacked once into `dir`.
async fn binary(dir: &Path, flavour: &str) -> Result<PathBuf, String> {
    let (_, sha256, size) = ZIPS.iter().find(|z| z.0 == flavour).ok_or("Unknown llama.cpp build.")?;
    let id = format!("{BUILD}-{flavour}");
    let exe = dir.join(&id).join("llama-server.exe");
    #[cfg(test)]
    let exe = tests::FAKE.get().cloned().unwrap_or(exe);
    let beside = exe.parent().unwrap_or(dir);
    let system = sc_hands::win_exe("System32");
    if unpacked(&exe) {
        parts(dir, beside, &system).await?;
        return Ok(exe);
    }
    let url = format!("https://github.com/ggml-org/llama.cpp/releases/download/{BUILD}/llama-{BUILD}-bin-win-{flavour}-x64.zip");
    let d = net::Downloadable {
        id,
        role: String::new(),
        files: vec![net::File { url, sha256: sha256.to_string(), size: *size }],
        ollama: None,
    };
    let folder = net::download(&d, dir, &AtomicBool::new(false), &|_, _| {})
        .await
        .map_err(|e| format!("Could not get the program that runs your model: {e}"))?;
    net::unpack(&folder).await?;
    if !exe.is_file() {
        return Err("The program that runs your model was not in its download.".into());
    }
    parts(dir, beside, &system).await?;
    Ok(exe)
}

fn lacks_parts(folder: &Path) -> bool {
    PARTS.iter().any(|p| !folder.join(p).is_file())
}

/// Windows' own C++ runtime will do: not older than the package. One whose version cannot be read counts as too old.
fn good(version: Option<(u16, u16)>) -> bool {
    version >= Some(PARTS_VERSION)
}

/// The file version (major, minor) of a program or DLL.
fn version(file: &Path) -> Option<(u16, u16)> {
    use windows::Win32::Storage::FileSystem::{GetFileVersionInfoSizeW, GetFileVersionInfoW, VS_FIXEDFILEINFO, VerQueryValueW};
    let path = windows::core::HSTRING::from(file);
    // SAFETY: the buffer is as large as Windows asked for, and the pointer read back points inside it.
    unsafe {
        let mut data = vec![0u8; GetFileVersionInfoSizeW(&path, None) as usize];
        GetFileVersionInfoW(&path, None, data.len() as u32, data.as_mut_ptr().cast()).ok()?;
        let (mut at, mut len) = (std::ptr::null_mut(), 0);
        let found = VerQueryValueW(data.as_ptr().cast(), windows::core::w!("\\"), &mut at, &mut len).as_bool();
        if !found || (len as usize) < size_of::<VS_FIXEDFILEINFO>() {
            return None;
        }
        let v = at.cast::<VS_FIXEDFILEINFO>().read_unaligned().dwFileVersionMS;
        Some(((v >> 16) as u16, v as u16))
    }
}

/// Puts the C++ runtime `beside` the program, which looks there first, where Windows (`system`) lacks it or has an old
/// one. Windows' own files stay as they are.
async fn parts(dir: &Path, beside: &Path, system: &Path) -> Result<(), String> {
    if !lacks_parts(beside) || (!lacks_parts(system) && good(version(&system.join(PARTS[0])))) {
        return Ok(());
    }
    let (url, sha256, size) = PARTS_FROM;
    let d = net::Downloadable {
        id: "vclibs".into(),
        role: String::new(),
        files: vec![net::File { url: url.into(), sha256: sha256.into(), size }],
        ollama: None,
    };
    let got = net::download(&d, dir, &AtomicBool::new(false), &|_, _| {}).await;
    // A full drive keeps its own sentence.
    let folder = got.map_err(|e| if e.starts_with(net::NO_ROOM) { e } else { NO_PARTS.into() })?;
    take_parts(&folder.join(url.rsplit('/').next().unwrap_or_default()), beside).await
}

/// Only the three files out of the package, first into a folder of their own: one cut off leaves no half file `beside`.
async fn take_parts(package: &Path, beside: &Path) -> Result<(), String> {
    let new = beside.join("parts");
    std::fs::create_dir_all(&new).map_err(|e| e.to_string())?;
    let mut tar = Command::new(sc_hands::win_exe(r"System32\tar.exe"));
    tar.arg("-xf").arg(package).arg("-C").arg(&new).args(PARTS).creation_flags(0x0800_0000);
    let ok = tar.status().await.is_ok_and(|s| s.success());
    let moved = ok && PARTS.iter().all(|p| std::fs::rename(new.join(p), beside.join(p)).is_ok());
    let _ = std::fs::remove_dir_all(&new);
    if moved { Ok(()) } else { Err(LACKS_PARTS.into()) }
}

/// The program is there and its unpack ended whole: one cut off (full disk, crash) is unpacked again from its zip.
fn unpacked(exe: &Path) -> bool {
    exe.is_file() && exe.with_file_name(net::UNPACKED).is_file()
}

/// A free port on 127.0.0.1.
pub fn free_port() -> Result<u16, String> {
    let l = std::net::TcpListener::bind("127.0.0.1:0").map_err(|e| format!("No free port on this PC: {e}"))?;
    l.local_addr().map(|a| a.port()).map_err(|e| e.to_string())
}

/// 128 random bits as hex, from the operating system's random hash keys.
fn random_key() -> String {
    use std::hash::{BuildHasher, Hasher};
    let part = || std::collections::hash_map::RandomState::new().build_hasher().finish();
    format!("{:016x}{:016x}", part(), part())
}

/// The arguments for `spec`: llama.cpp fits the layers to the free memory of the card and PC itself (`--fit`).
pub fn args(spec: &Spec, port: u16) -> Vec<String> {
    let mut a: Vec<String> =
        ["--host", "127.0.0.1", "--port", &port.to_string(), "--jinja", "-np", "1"].iter().map(|s| s.to_string()).collect();
    a.extend(["-m".into(), spec.model.display().to_string(), "-c".into(), "16384".into(), "--fit".into(), "on".into()]);
    a.extend(["--no-webui".into(), "-a".into(), "local".into()]);
    if let Some(p) = &spec.mmproj {
        a.extend(["--mmproj".into(), p.display().to_string()]);
    }
    if spec.no_thinking {
        a.extend(["--reasoning-budget".into(), "0".into()]);
    }
    a
}

/// Starts `exe` hidden, tied to the app's life, and waits until it answers; then one tiny request warms it, so the
/// person's first request does not pay the graphics card's one-time setup (about 8 s on an Arc B580).
async fn start(exe: &Path, spec: &Spec, dir: &Path, stops: u64) -> Result<Running, String> {
    let (port, key) = (free_port()?, random_key());
    let log = std::fs::File::create(dir.join("server.log")).map_err(|e| e.to_string())?;
    let mut c = Command::new(exe);
    c.args(args(spec, port))
        .env("LLAMA_API_KEY", &key) // not on the command line, where other programs can read it
        .stdin(std::process::Stdio::null())
        .stdout(log.try_clone().map_err(|e| e.to_string())?)
        .stderr(log);
    c.creation_flags(0x0800_0000); // no console window
    c.kill_on_drop(true);
    let mut child = c.spawn().map_err(|e| format!("Could not start the program that runs your model: {e}"))?;
    super::job::tie(&child);
    let base = format!("http://127.0.0.1:{port}");
    let client = net::client(&base);
    for _ in 0..600 {
        if STOPS.load(SeqCst) != stops {
            let _ = child.kill().await;
            return Err(sc_brain::model::CANCELLED.into());
        }
        if let Ok(Some(end)) = child.try_wait() {
            return Err(ended(end.code(), &dir.join("server.log")));
        }
        if client.get(format!("{base}/health")).bearer_auth(&key).send().await.is_ok_and(|r| r.status().is_success()) {
            let warm = serde_json::json!({"model": "local", "max_tokens": 1, "messages": [{"role": "user", "content": "Hi"}]});
            let _ = client.post(format!("{base}/v1/chat/completions")).bearer_auth(&key).json(&warm).send().await;
            return Ok(Running { spec: spec.clone(), base, key, child });
        }
        tokio::time::sleep(Duration::from_millis(250)).await;
    }
    let _ = child.kill().await;
    Err("Your model took more than 2.5 minutes to load, so I stopped it.".into())
}

/// Why it ended before it answered. 0xC0000135 and 0xC0000139 are Windows' own "a DLL was not
/// found" and "a DLL lacks a function".
fn ended(code: Option<i32>, log: &Path) -> String {
    if code.is_some_and(|c| [0xC000_0135, 0xC000_0139].contains(&(c as u32))) {
        return LACKS_PARTS.into();
    }
    format!("{WONT_START} {}", last_line(log))
}

/// The last line llama-server wrote that names a problem, for the one-sentence reason.
fn last_line(log: &Path) -> String {
    let text = std::fs::read_to_string(log).unwrap_or_default();
    let bad = text.lines().rev().find(|l| l.contains(" E ") || l.to_lowercase().contains("error"));
    bad.map(|l| format!("It said: {}", l.split(": ").last().unwrap_or(l).trim())).unwrap_or_default()
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    #[test]
    fn an_unused_model_ends_after_ten_minutes_unless_kept_ready() {
        let t = std::time::Instant::now();
        assert!(!idle_too_long(false, Some(t), t + Duration::from_secs(599)));
        assert!(idle_too_long(false, Some(t), t + IDLE));
        assert!(!idle_too_long(true, Some(t), t + Duration::from_secs(3600)));
        assert!(!idle_too_long(false, None, t + IDLE), "nothing running");
    }

    /// A server program for tests, in place of llama-server.
    pub static FAKE: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();

    /// A server that never answers: Stop ends the request at once, Quit does not wait, and the load ends itself.
    #[tokio::test]
    async fn stop_and_quit_do_not_wait_for_a_model_that_never_loads() {
        let dir = std::env::temp_dir().join(format!("sc-never-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let fake = dir.join("never.cmd");
        std::fs::write(&fake, "@ping -n 30 127.0.0.1 >nul\r\n").unwrap();
        std::fs::write(dir.join(net::UNPACKED), b"").unwrap();
        FAKE.set(fake).unwrap();
        let m = super::super::Local::new("never", dir.join("m.gguf"), None, Some(1.0));
        let cancel = sc_brain::model::Cancel::default();
        let t = std::time::Instant::now();
        let mut tell = |_: &str| {};
        let (r, _) = tokio::join!(sc_brain::model::Model::load(&m, &cancel, &mut tell), async {
            tokio::time::sleep(Duration::from_millis(1500)).await;
            cancel.cancel();
        });
        assert_eq!(r, Err(sc_brain::model::CANCELLED.to_string()));
        assert!(t.elapsed() < Duration::from_secs(3), "Stop waited {:?}", t.elapsed());
        assert!(state().try_lock().is_err(), "the load goes on after Stop");
        let t = std::time::Instant::now();
        sc_brain::model::Model::stop(&m).await;
        assert!(t.elapsed() < Duration::from_millis(200), "Quit waited {:?}", t.elapsed());
        let freed = tokio::time::timeout(Duration::from_secs(2), state().lock()).await;
        assert!(freed.is_ok_and(|s| s.run.is_none()), "the load did not end itself after Quit");
    }

    /// r33rc: a llama-server.exe left by an unpack that was cut off is not run as if whole.
    #[test]
    fn a_half_unpacked_program_is_not_taken_as_ready() {
        let dir = std::env::temp_dir().join(format!("sc-half-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let exe = dir.join("llama-server.exe");
        std::fs::write(&exe, b"MZ").unwrap();
        assert!(!unpacked(&exe));
        std::fs::write(dir.join(net::UNPACKED), b"").unwrap();
        assert!(unpacked(&exe));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A new Windows has no C++ runtime, and llama-server ended at once with 0xC0000135.
    #[tokio::test]
    async fn the_cpp_runtime_goes_beside_the_program_only_where_windows_lacks_it() {
        let dir = std::env::temp_dir().join(format!("sc-parts-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let [src, system, beside] = ["src", "system", "beside"].map(|n| dir.join(n));
        for d in [&src, &system, &beside] {
            std::fs::create_dir_all(d).unwrap();
        }
        let names = |d: &Path| {
            let mut n: Vec<_> = std::fs::read_dir(d).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
            n.sort();
            n
        };
        for f in PARTS.iter().chain(&["mfc140.dll", "AppxManifest.xml"]) {
            std::fs::write(src.join(f), f).unwrap();
        }
        // A zip by its content only, as Microsoft's .appx.
        let zip = |to: &str, files: &[&str]| {
            let mut c = std::process::Command::new(sc_hands::win_exe(r"System32\tar.exe"));
            c.arg("-a").arg("-cf").arg(dir.join("p.zip")).arg("-C").arg(&src).args(files);
            assert!(c.status().unwrap().success());
            std::fs::rename(dir.join("p.zip"), dir.join(to)).unwrap();
            dir.join(to)
        };
        // One short, or cut off: nothing is left beside the program.
        let short = zip("short.appx", &["msvcp140.dll", "mfc140.dll"]);
        assert_eq!(take_parts(&short, &beside).await, Err(LACKS_PARTS.to_string()));
        std::fs::write(dir.join("cut.appx"), b"PK").unwrap();
        assert_eq!(take_parts(&dir.join("cut.appx"), &beside).await, Err(LACKS_PARTS.to_string()));
        assert!(names(&beside).is_empty(), "{:?}", names(&beside));

        assert!(lacks_parts(&beside));
        let all = zip("all.appx", &["msvcp140.dll", "vcruntime140.dll", "vcruntime140_1.dll", "mfc140.dll", "AppxManifest.xml"]);
        take_parts(&all, &beside).await.unwrap();
        assert_eq!(names(&beside), PARTS, "only these three");
        assert!(!lacks_parts(&beside));
        // There already, or in Windows: nothing is fetched and nothing put there.
        parts(&dir, &beside, &system).await.unwrap();
        std::fs::remove_file(beside.join(PARTS[2])).unwrap();
        assert!(lacks_parts(&beside), "one of three is not enough");
        for f in PARTS {
            std::fs::copy(sc_hands::win_exe("System32").join(f), system.join(f)).unwrap();
        }
        assert!(good(version(&system.join(PARTS[0]))) && version(&all).is_none());
        parts(&dir, &beside, &system).await.unwrap();
        assert_eq!(names(&beside), PARTS[..2]);
        assert!(!dir.join("vclibs").exists(), "nothing fetched");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// With 14.30 llama-server crashed with an access violation; the package's 14.39 runs.
    #[test]
    fn an_old_cpp_runtime_in_windows_does_not_count() {
        assert!(!good(Some((14, 30))) && !good(None) && !good(Some((12, 90))));
        assert!(good(Some((14, 39))) && good(Some((14, 52))) && good(Some((15, 0))));
    }

    /// Real download from Microsoft (6.8 MB), not in the normal tests: a folder that stands for a new Windows.
    #[tokio::test]
    #[ignore]
    async fn the_real_package_brings_the_three_files() {
        let dir = std::env::temp_dir().join(format!("sc-vclibs-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("beside")).unwrap();
        // SC_OLD_PARTS: a folder with an old runtime that stands for System32.
        let system = std::env::var_os("SC_OLD_PARTS").map_or(dir.join("no windows"), PathBuf::from);
        println!("Windows has {:?}", version(&system.join(PARTS[0])));
        parts(&dir, &dir.join("beside"), &system).await.unwrap();
        assert_eq!(version(&dir.join("beside").join(PARTS[0])), Some(PARTS_VERSION));
        let size = |p: &str| std::fs::metadata(dir.join("beside").join(p)).unwrap().len();
        assert_eq!(PARTS.map(size), [563_232, 109_088, 39_360]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_missing_windows_part_is_named() {
        assert_eq!(ended(Some(-1073741515), Path::new("no log")), LACKS_PARTS);
        assert_eq!(ended(Some(0xC000_0139_u32 as i32), Path::new("no log")), LACKS_PARTS);
        assert!(ended(Some(1), Path::new("no log")).starts_with("Your model would not start. "));
    }

    #[test]
    fn args_bind_to_this_pc_with_a_key_tools_on_and_thinking_off_for_small_models() {
        let spec = Spec { model: "m.gguf".into(), mmproj: Some("v.gguf".into()), no_thinking: true };
        let a = args(&spec, 5000).join(" ");
        assert!(a.contains("--host 127.0.0.1 --port 5000 --jinja") && !a.contains("key"), "{a}");
        assert!(a.contains("--mmproj v.gguf") && a.contains("--reasoning-budget 0") && a.contains("--fit on"), "{a}");
        let big = Spec { no_thinking: false, mmproj: None, ..spec };
        assert!(!args(&big, 1).join(" ").contains("reasoning"));
        assert_ne!(random_key(), random_key());
        assert_eq!(random_key().len(), 32);
    }
}
