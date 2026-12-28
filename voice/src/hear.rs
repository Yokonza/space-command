//! Hearing: speech to text. Every engine sits behind `Hear` and stays warm (whisper.cpp: while in use).
use crate::audio::{RATE, wav_bytes};
use sherpa_onnx as so;
use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// One engine. `start`, then `feed` while the person talks, then `finish` at the end of speech.
pub trait Hear: Send {
    fn start(&mut self);
    /// 16 kHz mono samples. Returns new partial text when the engine streams.
    fn feed(&mut self, samples: &[f32]) -> Option<String>;
    /// The final text of what was fed since `start`.
    fn finish(&mut self) -> Result<String, String>;
}

/// Half the processor's threads, 2 to 8. SC_FAKE_CORES: tests only, to stand for a weaker PC (`checks/weak.py`).
pub(crate) fn threads() -> i32 {
    let fake = std::env::var("SC_FAKE_CORES").ok().and_then(|v| v.parse().ok());
    let n = fake.or(std::thread::available_parallelism().ok().map(|n| n.get() as i32)).unwrap_or(8);
    (n / 2).clamp(2, 8)
}

/// Finds one file in `dir` whose name starts with `prefix` and ends with `suffix`, preferring int8.
fn find(dir: &Path, prefix: &str, suffix: &str) -> Result<String, String> {
    let mut hits: Vec<PathBuf> = std::fs::read_dir(dir)
        .map_err(|e| format!("Cannot open {}: {e}", dir.display()))?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with(prefix) && n.ends_with(suffix)))
        .collect();
    hits.sort_by_key(|p| !p.to_string_lossy().contains("int8"));
    hits.first()
        .map(|p| p.to_string_lossy().into_owned())
        .ok_or_else(|| format!("{prefix}*{suffix} is missing in {}", dir.display()))
}

/// Opens a local engine by its catalog id from the folder the app downloaded it to.
/// `language` is a code like "en", or "auto".
pub fn open(id: &str, dir: &Path, language: &str) -> Result<Box<dyn Hear>, String> {
    if id.starts_with("whisper") {
        return warm(Box::new(Whisper::open(dir, id, language)?));
    }
    open_dir(dir, language)
}

/// Opens any hearing model folder `family::detect` knows.
pub fn open_dir(dir: &Path, language: &str) -> Result<Box<dyn Hear>, String> {
    use crate::family::Family;
    let m = crate::family::detect(dir)
        .filter(|m| m.kind == "hear")
        .ok_or_else(|| format!("No hearing model I know is in {}.", dir.display()))?;
    if let Some(why) = m.why {
        return Err(why);
    }
    let h: Box<dyn Hear> = match m.family {
        Family::WhisperGgml => Box::new(Whisper::with(m.files[1].clone(), &m.files[0], language)),
        Family::StreamingTransducer | Family::StreamingParaformer => Box::new(Streaming::open(&m)?),
        _ => Box::new(Offline::open(&m, language)?),
    };
    warm(h)
}

/// The first decode is always slow, so pay it now and not on the person's first sentence.
fn warm(mut h: Box<dyn Hear>) -> Result<Box<dyn Hear>, String> {
    h.start();
    h.feed(&vec![0.0; RATE as usize / 2]);
    h.finish()?;
    Ok(h)
}

fn path(p: &Path) -> Option<String> {
    Some(p.to_string_lossy().into_owned())
}

/// Whole-utterance sherpa-onnx engines: Whisper, Moonshine, Parakeet and other transducers, SenseVoice, Paraformer.
pub struct Offline {
    rec: so::OfflineRecognizer,
    buf: Vec<f32>,
}

impl Offline {
    fn open(m: &crate::family::Model, language: &str) -> Result<Self, String> {
        use crate::family::Family;
        let f: Vec<Option<String>> = m.files.iter().map(|p| path(p)).collect();
        let lang = if language.is_empty() || language == "auto" { None } else { Some(language.to_string()) };
        let mut c = so::OfflineRecognizerConfig::default();
        let cm = &mut c.model_config;
        cm.tokens = f.last().cloned().flatten();
        cm.num_threads = threads();
        match m.family {
            Family::Whisper => {
                (cm.whisper.encoder, cm.whisper.decoder) = (f[0].clone(), f[1].clone());
                // English-only models (tiny.en) take no language.
                let en_only = m.files[0].to_string_lossy().contains(".en-");
                cm.whisper.language = if en_only { None } else { lang };
                cm.whisper.task = Some("transcribe".into());
            }
            Family::Moonshine if f.len() == 5 => {
                let ms = &mut cm.moonshine;
                (ms.preprocessor, ms.encoder, ms.uncached_decoder, ms.cached_decoder) =
                    (f[0].clone(), f[1].clone(), f[2].clone(), f[3].clone());
            }
            Family::Moonshine => (cm.moonshine.encoder, cm.moonshine.merged_decoder) = (f[0].clone(), f[1].clone()),
            Family::SenseVoice => {
                cm.sense_voice.model = f[0].clone();
                cm.sense_voice.language = Some(lang.unwrap_or_else(|| "auto".into()));
                cm.sense_voice.use_itn = true;
            }
            Family::Paraformer => cm.paraformer.model = f[0].clone(),
            _ => {
                let t = &mut cm.transducer;
                (t.encoder, t.decoder, t.joiner) = (f[0].clone(), f[1].clone(), f[2].clone());
                let w = m.files[0].to_string_lossy().to_lowercase();
                if w.contains("nemo") || w.contains("parakeet") {
                    cm.model_type = Some("nemo_transducer".into());
                }
            }
        }
        let rec = so::OfflineRecognizer::create(&c).ok_or_else(|| format!("Cannot load this {:?} hearing model.", m.family))?;
        Ok(Self { rec, buf: Vec::new() })
    }
}

impl Hear for Offline {
    fn start(&mut self) {
        self.buf.clear();
    }
    fn feed(&mut self, samples: &[f32]) -> Option<String> {
        self.buf.extend_from_slice(samples);
        None
    }
    fn finish(&mut self) -> Result<String, String> {
        let s = self.rec.create_stream();
        // A little silence after the last word helps transducers emit it.
        self.buf.extend(std::iter::repeat_n(0.0, RATE as usize / 5));
        s.accept_waveform(RATE as i32, &self.buf);
        self.rec.decode(&s);
        Ok(s.get_result().map(|r| r.text.trim().to_string()).unwrap_or_default())
    }
}

/// Streaming Zipformer or Paraformer: decodes while the person talks and gives partial text.
pub struct Streaming {
    rec: so::OnlineRecognizer,
    stream: Option<so::OnlineStream>,
    last: String,
}

impl Streaming {
    fn open(m: &crate::family::Model) -> Result<Self, String> {
        let f: Vec<Option<String>> = m.files.iter().map(|p| path(p)).collect();
        let mut c = so::OnlineRecognizerConfig::default();
        let cm = &mut c.model_config;
        if m.family == crate::family::Family::StreamingParaformer {
            (cm.paraformer.encoder, cm.paraformer.decoder) = (f[0].clone(), f[1].clone());
        } else {
            (cm.transducer.encoder, cm.transducer.decoder, cm.transducer.joiner) = (f[0].clone(), f[1].clone(), f[2].clone());
        }
        cm.tokens = f.last().cloned().flatten();
        cm.num_threads = threads();
        let rec = so::OnlineRecognizer::create(&c).ok_or_else(|| format!("Cannot load this {:?} hearing model.", m.family))?;
        Ok(Self { rec, stream: None, last: String::new() })
    }
    fn text(&self) -> String {
        self.stream.as_ref().and_then(|s| self.rec.get_result(s)).map(|r| r.text.trim().to_string()).unwrap_or_default()
    }
}

impl Hear for Streaming {
    fn start(&mut self) {
        self.stream = Some(self.rec.create_stream());
        self.last.clear();
    }
    fn feed(&mut self, samples: &[f32]) -> Option<String> {
        let s = self.stream.as_ref()?;
        s.accept_waveform(RATE as i32, samples);
        while self.rec.is_ready(s) {
            self.rec.decode(s);
        }
        let t = self.text();
        (t != self.last).then(|| {
            self.last = t.clone();
            t
        })
    }
    fn finish(&mut self) -> Result<String, String> {
        let s = self.stream.as_ref().ok_or("Not started.")?;
        s.accept_waveform(RATE as i32, &vec![0.0; RATE as usize * 3 / 10]);
        s.input_finished();
        while self.rec.is_ready(s) {
            self.rec.decode(s);
        }
        let t = self.text();
        self.stream = None;
        Ok(t.to_lowercase())
    }
}

/// `near`: the server is on this PC, so Windows' proxy is never used.
fn http(near: bool) -> reqwest::blocking::Client {
    #[allow(deprecated)] // ring: no C build tools here for aws-lc
    let _ = rustls::crypto::ring::default_provider().install_default();
    // A large whisper.cpp model without a graphics card needs 20 to 40 s for one short order (r39t).
    let b = reqwest::blocking::Client::builder().timeout(Duration::from_secs(if near { 120 } else { 30 }));
    if near { b.no_proxy() } else { b }.build().expect("HTTP client")
}

fn post_wav(
    rb: reqwest::blocking::RequestBuilder,
    form: reqwest::blocking::multipart::Form,
    wav: Vec<u8>,
) -> Result<serde_json::Value, String> {
    let part = reqwest::blocking::multipart::Part::bytes(wav)
        .file_name("speech.wav")
        .mime_str("audio/wav")
        .map_err(|e| e.to_string())?;
    let r = rb.multipart(form.part("file", part)).send().map_err(|e| format!("Hearing service: {e}"))?;
    let status = r.status();
    let v: serde_json::Value = r.json().map_err(|e| format!("Hearing service answered badly: {e}"))?;
    if !status.is_success() {
        return Err(format!(
            "Hearing service said {status}: {}",
            v["error"]["message"].as_str().or(v["error"].as_str()).unwrap_or("")
        ));
    }
    Ok(v)
}

/// whisper.cpp: the official prebuilt `whisper-server.exe`, one local request per sentence. The
/// server commits about 4x its model in private memory (650 MB for tiny.en) whatever the flags, so it
/// starts when the person starts talking (0.5 s, hidden by their speech) and ends after `quiet`.
/// It dies with us (Windows job object).
pub struct Whisper {
    exe: PathBuf,
    model: String,
    server: Arc<Mutex<Option<Server>>>,
    used: Arc<AtomicU64>,
    language: String,
    http: reqwest::blocking::Client,
    buf: Vec<f32>,
    /// How long the server stays loaded after its last use.
    pub quiet: Duration,
}

struct Server {
    child: Child,
    _job: Job,
    url: String,
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Whisper {
    /// `dir` holds `whisper-server.exe` (or its parent does) and the `ggml-<size>.bin` models.
    pub fn open(dir: &Path, id: &str, language: &str) -> Result<Self, String> {
        let size = id.trim_start_matches("whisper-");
        let model = find(dir, &format!("ggml-{size}"), ".bin")?;
        let exe = [dir.join("whisper-server.exe"), dir.join("Release").join("whisper-server.exe")]
            .into_iter()
            .find(|p| p.exists())
            .ok_or_else(|| format!("whisper-server.exe is missing in {}", dir.display()))?;
        Ok(Self::with(exe, Path::new(&model), language))
    }

    /// whisper.cpp at `exe` with the ggml `model` file.
    pub fn with(exe: PathBuf, model: &Path, language: &str) -> Self {
        Self {
            exe,
            model: model.to_string_lossy().into_owned(),
            server: Arc::default(),
            used: Arc::default(),
            language: language.into(),
            http: http(true),
            buf: Vec::new(),
            quiet: Duration::from_secs(30),
        }
    }

    /// True while the server process is loaded.
    pub fn loaded(&self) -> bool {
        self.lock().is_some()
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Option<Server>> {
        self.server.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// Starts the server if it is not running and returns its address. Does not wait for it.
    fn launch(&self, s: &mut Option<Server>) -> Result<String, String> {
        if let Some(sv) = s.as_mut()
            && sv.child.try_wait().ok().flatten().is_none()
        {
            return Ok(sv.url.clone());
        }
        let port = std::net::TcpListener::bind("127.0.0.1:0").and_then(|l| l.local_addr()).map_err(|e| e.to_string())?.port();
        let mut cmd = Command::new(&self.exe);
        cmd.args(["-m", &self.model, "--host", "127.0.0.1", "--port", &port.to_string(), "-t", &threads().to_string()])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null());
        let (child, job) = Job::start(&mut cmd).map_err(|e| format!("Cannot start whisper.cpp: {e}"))?;
        let url = format!("http://127.0.0.1:{port}");
        *s = Some(Server { _job: job, child, url: url.clone() });
        Ok(url)
    }

    /// Marks a use and unloads the server once `quiet` passes with no newer use.
    fn touch(&self) {
        let n = self.used.fetch_add(1, Relaxed) + 1;
        let (used, server, quiet) = (self.used.clone(), self.server.clone(), self.quiet);
        std::thread::spawn(move || {
            std::thread::sleep(quiet);
            // Checked under the lock `finish` holds for its request, so a request in flight is never cut.
            let mut s = server.lock().unwrap_or_else(|p| p.into_inner());
            if used.load(Relaxed) == n {
                s.take();
            }
        });
    }
}

impl Hear for Whisper {
    fn start(&mut self) {
        self.buf.clear();
        let _ = self.launch(&mut self.lock()); // a failure shows in `finish`
        self.touch();
    }
    fn feed(&mut self, samples: &[f32]) -> Option<String> {
        self.buf.extend_from_slice(samples);
        None
    }
    fn finish(&mut self) -> Result<String, String> {
        let mut s = self.lock();
        let url = self.launch(&mut s)?;
        let t0 = Instant::now();
        while self.http.get(&url).send().is_err() {
            let dead = s.as_mut().is_none_or(|s| s.child.try_wait().ok().flatten().is_some());
            if t0.elapsed() > Duration::from_secs(60) || dead {
                return Err("whisper.cpp did not start.".into());
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        let lang = if self.language.is_empty() { "auto".to_string() } else { self.language.clone() };
        let form = reqwest::blocking::multipart::Form::new()
            .text("response_format", "json")
            .text("temperature", "0")
            .text("language", lang);
        let v = post_wav(self.http.post(format!("{url}/inference")), form, wav_bytes(&self.buf, RATE));
        self.touch();
        drop(s);
        Ok(v?["text"].as_str().unwrap_or("").trim().to_string())
    }
}

impl Drop for Whisper {
    fn drop(&mut self) {
        self.lock().take();
    }
}

/// A Windows job object that kills the child when we end, even if we crash.
struct Job(#[cfg(windows)] Option<windows::Win32::Foundation::HANDLE>);

impl Job {
    /// Starts `cmd` with no console window inside a new job.
    fn start(cmd: &mut Command) -> Result<(Child, Self), String> {
        #[cfg(windows)]
        {
            // SAFETY: a job handle and a live child handle, both ours.
            Self::start_with(cmd, |job, child| unsafe {
                windows::Win32::System::JobObjects::AssignProcessToJobObject(job, child)
            })
        }
        #[cfg(not(windows))]
        {
            Ok((cmd.spawn().map_err(|e| e.to_string())?, Self()))
        }
    }

    /// `start` with the step that puts the child in the job given (tests make it fail).
    #[cfg(windows)]
    fn start_with(
        cmd: &mut Command,
        assign: impl FnOnce(windows::Win32::Foundation::HANDLE, windows::Win32::Foundation::HANDLE) -> windows::core::Result<()>,
    ) -> Result<(Child, Self), String> {
        use std::os::windows::io::AsRawHandle;
        use std::os::windows::process::CommandExt;
        use windows::Win32::Foundation::HANDLE;
        use windows::Win32::System::JobObjects::*;
        cmd.creation_flags(0x0800_0000 | 0x4); // no console window, CREATE_SUSPENDED: held until it is in the job
        let mut child = cmd.spawn().map_err(|e| e.to_string())?;
        // SAFETY: plain Win32 calls on a job we own and a live child handle.
        let held = unsafe {
            CreateJobObjectW(None, None).map(|job| Self(Some(job))).and_then(|j| {
                let mut info = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
                info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
                let job = j.0.unwrap_or_default();
                SetInformationJobObject(
                    job,
                    JobObjectExtendedLimitInformation,
                    &info as *const _ as *const _,
                    size_of_val(&info) as u32,
                )?;
                assign(job, HANDLE(child.as_raw_handle()))?;
                Ok(j)
            })
        };
        // Never run outside the job: a child that cannot be held is stopped before its first instruction.
        match held.map_err(|e| e.to_string()).and_then(|j| resume(child.id()).map(|()| j)) {
            Ok(j) => Ok((child, j)),
            Err(e) => {
                let stop = match child.kill().and_then(|()| child.wait()) {
                    Ok(_) => "so it was stopped".to_string(),
                    Err(k) => format!("and it could not be stopped either ({k})"),
                };
                Err(format!("Windows would not hold it in a job ({e}), {stop}."))
            }
        }
    }
}

/// Lets every thread of process `pid` run: a child started suspended runs only now.
#[cfg(windows)]
fn resume(pid: u32) -> Result<(), String> {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Diagnostics::ToolHelp::*;
    use windows::Win32::System::Threading::{OpenThread, ResumeThread, THREAD_SUSPEND_RESUME};
    // SAFETY: a snapshot and thread handles opened and closed here; the entry has its size set.
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0).map_err(|e| e.to_string())?;
        let mut t = THREADENTRY32 { dwSize: size_of::<THREADENTRY32>() as u32, ..Default::default() };
        let mut resumed = false;
        let mut more = Thread32First(snap, &mut t).is_ok();
        while more {
            if t.th32OwnerProcessID == pid
                && let Ok(h) = OpenThread(THREAD_SUSPEND_RESUME, false, t.th32ThreadID)
            {
                resumed |= ResumeThread(h) != u32::MAX;
                let _ = CloseHandle(h);
            }
            more = Thread32Next(snap, &mut t).is_ok();
        }
        let _ = CloseHandle(snap);
        if resumed { Ok(()) } else { Err("its threads could not be started".into()) }
    }
}

#[cfg(windows)]
impl Drop for Job {
    fn drop(&mut self) {
        if let Some(h) = self.0 {
            // SAFETY: closing our own handle once.
            let _ = unsafe { windows::Win32::Foundation::CloseHandle(h) };
        }
    }
}

// SAFETY: the job handle is only closed, once, in Drop.
unsafe impl Send for Job {}

/// Cloud hearing: OpenAI, Groq or Deepgram, with the person's own key. Sends one WAV per sentence.
pub struct Cloud {
    service: String,
    key: String,
    language: String,
    http: reqwest::blocking::Client,
    buf: Vec<f32>,
}

impl Cloud {
    /// `service` is the connection id: `openai-voice`, `groq-whisper` or `deepgram`.
    pub fn new(service: &str, key: &str, language: &str) -> Result<Self, String> {
        if !["openai-voice", "groq-whisper", "deepgram"].contains(&service) {
            return Err(format!("Unknown hearing service {service}."));
        }
        let http = http(false);
        Ok(Self { service: service.into(), key: key.into(), language: language.into(), http, buf: Vec::new() })
    }
}

impl Hear for Cloud {
    fn start(&mut self) {
        self.buf.clear();
    }
    fn feed(&mut self, samples: &[f32]) -> Option<String> {
        self.buf.extend_from_slice(samples);
        None
    }
    fn finish(&mut self) -> Result<String, String> {
        let wav = wav_bytes(&self.buf, RATE);
        let lang = (!self.language.is_empty() && self.language != "auto").then(|| self.language.clone());
        if self.service == "deepgram" {
            let mut url = "https://api.deepgram.com/v1/listen?model=nova-3&smart_format=true".to_string();
            if let Some(l) = &lang {
                url += &format!("&language={l}");
            }
            let r = self
                .http
                .post(url)
                .header("Authorization", format!("Token {}", self.key))
                .header("Content-Type", "audio/wav")
                .body(wav)
                .send();
            let r = r.map_err(|e| format!("Deepgram: {e}"))?;
            let status = r.status();
            let v: serde_json::Value = r.json().map_err(|e| format!("Deepgram answered badly: {e}"))?;
            if !status.is_success() {
                return Err(format!("Deepgram said {status}."));
            }
            return Ok(v["results"]["channels"][0]["alternatives"][0]["transcript"].as_str().unwrap_or("").trim().to_string());
        }
        let (url, model) = if self.service == "groq-whisper" {
            ("https://api.groq.com/openai/v1/audio/transcriptions", "whisper-large-v3-turbo")
        } else {
            ("https://api.openai.com/v1/audio/transcriptions", "gpt-4o-mini-transcribe")
        };
        let mut form = reqwest::blocking::multipart::Form::new().text("model", model).text("response_format", "json");
        if let Some(l) = lang {
            form = form.text("language", l);
        }
        let v = post_wav(self.http.post(url).bearer_auth(&self.key), form, wav)?;
        Ok(v["text"].as_str().unwrap_or("").trim().to_string())
    }
}

/// Programs and sites people name in orders, which small models split into common words ("you to").
pub const NAMES: [&str; 32] = [
    "YouTube",
    "Discord",
    "Instagram",
    "WhatsApp",
    "Telegram",
    "Spotify",
    "Netflix",
    "Chrome",
    "Firefox",
    "Notepad",
    "After Effects",
    "Premiere Pro",
    "Photoshop",
    "Illustrator",
    "Codex",
    "Claude",
    "ChatGPT",
    "Gmail",
    "Outlook",
    "OBS Studio",
    "VS Code",
    "Steam",
    "TikTok",
    "Twitter",
    "Facebook",
    "Reddit",
    "GitHub",
    "Excel",
    "PowerPoint",
    "File Explorer",
    "Task Manager",
    "Calculator",
];

/// Puts the person's own words (`voice.terms`: names, products) back where the engine heard
/// something spelled close to them.
/// A term of n letters may differ by n/4 edits, so short words must match exactly (case aside).
pub fn fix_terms(text: &str, terms: &[String]) -> String {
    let mut words: Vec<String> = text.split_whitespace().map(String::from).collect();
    for term in terms {
        let n = term.split_whitespace().count();
        let want = term.to_lowercase();
        let allowed = want.chars().count() / 4;
        let mut i = 0;
        while n > 0 && i + n <= words.len() {
            let w = &words[i..i + n];
            let core = |s: &String| s.trim_matches(|c: char| !c.is_alphanumeric()).to_lowercase();
            let heard = w.iter().map(core).collect::<Vec<_>>().join(" ");
            if edits(&heard, &want) <= allowed {
                let head = w[0].len() - w[0].trim_start_matches(|c: char| !c.is_alphanumeric()).len();
                let last = &w[n - 1];
                let tail = last.trim_end_matches(|c: char| !c.is_alphanumeric()).len();
                let fixed = format!("{}{term}{}", &w[0][..head], &last[tail..]);
                words.splice(i..i + n, [fixed]);
            }
            i += 1;
        }
    }
    words.join(" ")
}

/// Puts program and site names (`NAMES`) back where a small model wrote them as other words ("you to", "not pad"),
/// only in an order to a program or site that the names make plain as core hears it (`orders_as_said`), and never
/// over words that already name something there. "turn off the power point" and "open clause 5" stay as said.
pub fn fix_names(text: &str) -> String {
    let known = sc_core::pc::Known { programs: NAMES.map(String::from).into(), profiles: vec![], ..Default::default() };
    let mut words: Vec<String> = text.split_whitespace().map(String::from).collect();
    let mut i = 0;
    while i < words.len() {
        // The longest run of words that is a name wins.
        let found = [3, 2, 1].into_iter().find_map(|span| {
            let heard: String = words.get(i..i + span)?.iter().map(|w| letters(w)).collect();
            NAMES.iter().find(|name| near_name(&heard, &letters(name), span)).map(|name| (span, name))
        });
        if let Some((span, name)) = found {
            let last = &words[i + span - 1];
            let tail = &last[last.trim_end_matches(|c: char| !c.is_alphanumeric()).len()..];
            let fixed = format!("{name}{tail}");
            words.splice(i..i + span, [fixed]);
        }
        i += 1;
    }
    let fixed = words.join(" ");
    let said = |t: &str| sc_core::pc::orders_as_said(t, &known);
    match said(&fixed) {
        Some(o) if said(text).is_none_or(|t| t == o) => fixed,
        _ => text.to_string(),
    }
}

fn letters(s: &str) -> String {
    s.chars().filter(|c| c.is_alphanumeric()).collect::<String>().to_lowercase()
}

/// `heard` (the letters of `span` words) is `want`: exactly, or nearly when the name has 6 letters or more. Nearly: a quarter of the letters may differ, or its ending is cut off ("youto" for "youtube").
fn near_name(heard: &str, want: &str, span: usize) -> bool {
    let (n, len) = (heard.chars().count(), want.chars().count());
    let start: String = want.chars().take(n).collect();
    let cut = span > 1 && len >= 7 && n < len && n >= len * 2 / 3 && edits(heard, &start) <= 1;
    // One whole word two letters off is often a real word ("telegraph", "photoshoot"), so it may differ by one.
    let near = if span == 1 { 1 } else { len / 4 };
    heard == want || (len >= 6 && (edits(heard, want) <= near || cut))
}

/// Levenshtein distance by letters.
fn edits(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.chars().enumerate() {
        let mut prev = row[0];
        row[0] = i + 1;
        for j in 0..b.len() {
            let cur = row[j + 1];
            row[j + 1] = (prev + usize::from(ca != b[j])).min(row[j] + 1).min(cur + 1);
            prev = cur;
        }
    }
    row[b.len()]
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Review 8, B21: whisper-server runs no code before it is in its job, and never runs outside one.
    #[cfg(windows)]
    #[test]
    fn whisper_server_runs_nothing_before_its_job() {
        let dir = std::env::temp_dir().join(format!("sc-voice-job-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mark = dir.join("ran");
        let _ = std::fs::remove_file(&mark);
        let mut cmd = Command::new("cmd");
        cmd.args(["/c", "echo x>ran"]).current_dir(&dir);
        let m = mark.clone();
        let (mut c, job) = Job::start_with(&mut cmd, |j, h| {
            std::thread::sleep(Duration::from_millis(500));
            assert!(!m.exists(), "ran before it was in the job");
            // SAFETY: handles from start_with.
            unsafe { windows::Win32::System::JobObjects::AssignProcessToJobObject(j, h) }
        })
        .unwrap();
        assert!(job.0.is_some() && c.wait().unwrap().success() && mark.exists(), "runs once in the job");
        let _ = std::fs::remove_file(&mark);
        let r = Job::start_with(&mut cmd, |_, _| Err(windows::Win32::Foundation::ERROR_ACCESS_DENIED.into()));
        assert!(r.is_err(), "refused, not run outside the job");
        std::thread::sleep(Duration::from_millis(500));
        assert!(!mark.exists(), "never ran");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn everyday_sentences_are_left_alone() {
        let mut wrong = vec![];
        for s in [
            "I want you to close Discord",
            "I need you to open Chrome",
            "Can I ask you to stop?",
            "What's up?",
            "what is up with my PC",
            "message my team",
            "calculate five plus five",
            "open the cloud folder",
            "stream the video",
            "start a stream",
            "what's the clause",
            "open my notebook",
            "that is excellent",
            "close the index",
            "open the photos",
            "it is up to you to decide",
            "thank you too",
            "the discount is wrong",
            "turn on dark mode",
            "reedit the text",
            "read it to me",
            "the outlook is good",
            "telegraph",
            "tell them I excel at this",
            "write a note",
            "crop the photo",
            "the chrome wheels",
            "steam the rice",
            "what sap is this",
            "is it hot outside",
            "get hub caps",
            "tick tock goes the clock",
            "face the book",
            "I told you to be quiet",
            "do you two agree",
            "open file",
            "illustrate a cat",
            "open the documents",
            "the fire is out",
            "spot if I am wrong",
            "net fix",
            "how are you today",
            "open this court file",
            "call my mate",
            "open the telegraph",
            "open the photoshoot folder",
            "open the illustration I made",
            "open the calculation sheet",
        ] {
            let got = fix_names(s);
            if got.to_lowercase() != s.to_lowercase() {
                wrong.push(format!("{s} -> {got}"));
            }
        }
        assert!(wrong.is_empty(), "{wrong:#?}");
    }

    /// r33c: "Open YouTube" was heard as "Open you to". Names said as two short words come back as the name.
    #[test]
    fn names_heard_as_separate_words_come_back() {
        assert_eq!(fix_names("Open you to"), "Open YouTube");
        assert_eq!(fix_names("open you tube."), "open YouTube.");
        assert_eq!(fix_names("What is two plus two?"), "What is two plus two?", "seen in the built app");
        assert_eq!(fix_names("close dis cord"), "close Discord");
        assert_eq!(fix_names("Open what's app"), "Open WhatsApp");
        assert_eq!(fix_names("open after effects"), "open After Effects");
        assert_eq!(fix_names("open the door to the garden"), "open the door to the garden", "nothing near");
        assert_eq!(fix_names("open it to me"), "open it to me");
        assert_eq!(fix_names("go to you to and close the calculater"), "go to YouTube and close the Calculator");
        assert_eq!(fix_names("Open what's up."), "Open WhatsApp.");
    }

    /// r34a: a name comes back only in an order to a program or site that it makes plain, never in other speech.
    #[test]
    fn names_are_fixed_only_in_orders_to_a_program() {
        let fixed = [
            ("open discorde", "open Discord"),
            ("close not pad", "close Notepad"),
            ("Open you to", "Open YouTube"),
            ("open you tube.", "open YouTube."),
            ("close dis cord", "close Discord"),
            ("Open what's app", "Open WhatsApp"),
            ("open after effects", "open After Effects"),
            ("go to you to and close the calculater", "go to YouTube and close the Calculator"),
            ("Open what's up.", "Open WhatsApp."),
            ("switch to spotifi", "switch to Spotify"),
            ("minimise tele gram", "minimise Telegram"),
            ("open the calculater", "open the Calculator"),
            ("close fire fox", "close Firefox"),
            ("open insta gram", "open Instagram"),
            ("open power point", "open PowerPoint"),
            ("close photo shop", "close Photoshop"),
            ("kill task manger", "kill Task Manager"),
            ("maximize chat gpt", "maximize ChatGPT"),
            ("open git hub", "open GitHub"),
            ("open v s code", "open VS Code"),
        ];
        let kept = [
            "turn off the power point",
            "open clause 5",
            "close clause 3 of the contract",
            "open the cloud folder",
            "I want you to close Discord",
            "it is up to you to decide",
            "the outlook is good",
            "I love you tube videos",
            "tell them I excel at this",
            "open the telegraph",
            "open the photoshoot folder",
            "turn off the steam",
            "what is the power point of this",
            "search for you to",
            "play dis cord music",
            "don't open discorde",
            "how do I close not pad",
            "write a note in the not pad",
            "open the door to the garden",
            "minimise the power of the photo shop",
        ];
        let table = fixed.into_iter().chain(kept.map(|s| (s, s)));
        let wrong: Vec<String> = table
            .filter(|(s, want)| fix_names(s) != *want)
            .map(|(s, want)| format!("{s} -> {} (want {want})", fix_names(s)))
            .collect();
        assert!(wrong.is_empty(), "{wrong:#?}");
    }

    #[test]
    fn close_spellings_become_the_persons_own_terms() {
        let t: Vec<String> = ["Kubernetes", "Space Command", "Figma", "Kat"].map(String::from).into();
        assert_eq!(fix_terms("Open kubernetis, then space comand.", &t), "Open Kubernetes, then Space Command.");
        assert_eq!(fix_terms("Ask figma and kat", &t), "Ask Figma and Kat");
        // Too far apart, or short words that only look alike, stay as heard.
        assert_eq!(fix_terms("open the cat and fig map", &t), "open the cat and fig map");
        assert_eq!(fix_terms("hello", &[]), "hello");
    }

    #[test]
    fn find_prefers_int8_and_names_what_is_missing() {
        let d = std::env::temp_dir().join(format!("sc-voice-find-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        for f in ["encoder.onnx", "encoder.int8.onnx", "tokens.txt"] {
            std::fs::write(d.join(f), "").unwrap();
        }
        assert!(find(&d, "encoder", ".onnx").unwrap().ends_with("encoder.int8.onnx"));
        assert!(find(&d, "joiner", ".onnx").unwrap_err().contains("joiner*.onnx is missing"));
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn unknown_cloud_service_is_refused() {
        assert!(Cloud::new("somewhere", "k", "en").is_err());
    }
}
