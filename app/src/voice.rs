//! Hearing and speaking, over sc-voice. Roles pick the engines; they load in the background, so no
//! window ever waits, and leave memory after `QUIET` with no use (they load again as the person talks). `SC_VOICE_FILE=<wav>` feeds a sound file through the same path as
//! the microphone (the `Source` trait), for tests without a microphone.

use sc_voice::idle::{Idle, IdleHear};
use sc_voice::listen::listen_early;
use sc_voice::speak::{Sherpa, Speak};
use sc_voice::{Hear, Source, Speaker, Vad, hear, listen};
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// The talk key with nothing to hear with (r31y): what is missing, what works now, and the first hearing model's
/// size from the catalog. Voice opens on Connections for its one click.
pub fn need_download() -> String {
    let d = crate::net::catalog().downloads.iter().find(|d| d.id == HEAR_ORDER[0]);
    let mb = d.map_or(0, |d| d.files.iter().map(|f| f.size).sum::<u64>()) as f64 / 1e6;
    format!("I can't hear you yet: that needs a voice model ({mb:.0} MB, one click). You can type to me now.")
}

/// Free talk with only the person's own hearing folder: what is missing and where it comes from (r39f).
const NO_DETECTOR: &str = "Your hearing model needs one small file more to hear when you stop talking (silero_vad.onnx). It comes with each of our hearing models: get the smallest one in Connections, Voice. Yours stays chosen.";

pub trait Voice: Send + Sync {
    /// New roles or voice settings. Cheap when nothing changed; loading happens in the background.
    fn configure(&self, _: &Cfg) {}
    /// Where a trouble while loading is told: nobody waits for that.
    fn tell(&self, _: Tell) {}
    /// Who hears the id of a model that could not be opened.
    fn unread(&self, _: Tell) {}
    /// Opens the microphone and starts listening. `hands_free` hears sentence after sentence.
    fn start(&self, hands_free: bool) -> Result<(), String>;
    /// Loudness 0..1 right now.
    fn level(&self) -> f32;
    /// Listening has begun but the hearing model still loads: the sound waits for it, so `level` says nothing yet.
    fn getting_ready(&self) -> bool {
        false
    }
    /// Words so far, while the person still talks.
    fn partial(&self) -> Option<String>;
    /// Key up: closes the microphone and gives the words ("" when too short or nothing was said).
    fn r#final(&self) -> Result<String, String>;
    /// Hands-free: the next finished sentence.
    fn next_heard(&self) -> Option<Result<String, String>> {
        None
    }
    /// Dictation (r36o): what is heard is text for a box, so none of it is left out, and no name is put in its place.
    fn dictate(&self, _on: bool) {}
    /// More text of the reply being spoken; it is spoken sentence by sentence.
    fn say(&self, text: &str) -> Result<(), String>;
    /// The reply is complete: speak the rest.
    fn say_end(&self) {}
    /// Loudness 0..1 of our own speech while speaking; `None` when silent.
    fn speak_level(&self) -> Option<f32> {
        None
    }
    /// When the speakers played the first sound of the current reply.
    fn first_sound(&self) -> Option<Instant> {
        None
    }
    /// A reply may be spoken soon: load the voice now, so its first word does not wait.
    fn ready(&self) {}
    /// True once after the person talked over our voice in hands-free (the voice is already silenced).
    fn talked_over(&self) -> bool {
        false
    }
    /// Silences speech at once and drops the rest of the reply.
    fn hush(&self) {}
    /// Stops listening and speaking at once.
    fn stop(&self);
    /// Plain words on what is loaded, for `--check`.
    fn check(&self) -> Result<String, String> {
        Err("No voice.".into())
    }
}

/// What the voice needs from settings and roles.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Cfg {
    pub models: PathBuf,
    pub hear: Option<String>,
    pub speak: Option<String>,
    pub mic: Option<String>,
    pub language: String,
    pub terms: Vec<String>,
    pub speed: f32,
    pub volume: f32,
    pub device_only: bool,
}

/// Hearing engines in the order they are picked when no role is chosen: the one that keeps the app
/// under its memory limit first, then the most accurate (docs/BENCHMARK.md, "Hearing models (18 Dec)").
const HEAR_ORDER: [&str; 6] = [
    "moonshine-base-v2",
    "moonshine-tiny-int8",
    "parakeet-tdt-0.6b-v3-int8",
    "sensevoice-small-int8",
    "whisper-base.en",
    "whisper-large-v3-turbo-q5_0",
];
/// Speaking voices the same way: Piper medium first, as Kokoro alone needs about 680 MB while it speaks. Kristin before
/// Lessac, whose recordings are for research use only (A7).
const SPEAK_ORDER: [&str; 4] = ["piper-kristin-medium", "piper-lessac-medium", "piper-lessac-high", "kokoro-multi-lang-v1_1"];

/// A voice model leaves memory after this long with no use: with every model held, the app was
/// ~1370 MB private against a ~1100 MB limit (docs/BENCHMARK.md, "Soak, 2 hours").
const QUIET: Duration = Duration::from_secs(30);

/// Hearing that loads again (from the same settings) after it was dropped.
fn idle_hear(h: Option<Box<dyn Hear>>, c: Cfg, open: OpenHear) -> IdleEars {
    let make = move || open(&c)?.map(|e| e.1).ok_or_else(|| "The hearing model is no longer downloaded.".to_string());
    Idle::new(h, QUIET, make)
}

/// Opens the engine of `id`. A model of ours keeps its marks only when it could be read (`net::loading`), and
/// `unread` hears of one that could not.
fn opened<T>(
    c: &Cfg,
    id: Option<&str>,
    unread: &Mutex<Option<Tell>>,
    open: impl FnOnce() -> Result<T, String>,
) -> Result<T, String> {
    let ours = id.filter(|id| !Path::new(id).is_absolute());
    let folder = ours.map(|id| c.models.join(id));
    folder.as_deref().inspect(|f| crate::net::loading(f));
    let r = open();
    match (&r, ours) {
        (Ok(_), _) => drop(folder.inspect(|f| crate::net::loaded(f))),
        (Err(_), Some(id)) => {
            if let Some(unread) = &*lock(unread) {
                unread(id);
            }
        }
        _ => {}
    }
    r
}

/// The first sentence is always slow, so a voice that loads again pays it at once, silently.
fn warmed(mut e: Box<dyn Speak>) -> Box<dyn Speak> {
    let _ = e.speak("Ready.", &mut |_, _| true);
    e
}

/// The folder of a downloaded model, or `None` if it is not there or not complete.
/// Looks in `<models>/<id>`, one folder below it (archives unpack into one), and folders whose name
/// contains the id, also under `<models>/voice`.
pub fn model_dir(models: &Path, id: &str) -> Option<PathBuf> {
    // The person's own model: the role holds its folder (r33l); its files say what it is.
    let own = Path::new(id);
    if own.is_absolute() {
        return sc_voice::family::detect(own).filter(|m| m.why.is_none()).map(|_| own.to_path_buf());
    }
    let ready = |d: &Path| {
        sc_voice::family::detect(d).is_some_and(|m| m.why.is_none())
            || d.join("tokens.txt").exists()
            || std::fs::read_dir(d).is_ok_and(|rd| rd.flatten().any(|e| e.file_name().to_string_lossy().starts_with("ggml-")))
    };
    let subdirs = |d: &Path| -> Vec<PathBuf> {
        std::fs::read_dir(d).map(|rd| rd.flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect()).unwrap_or_default()
    };
    [models.to_path_buf(), models.join("voice")].iter().find_map(|root| {
        let mut c = vec![root.join(id)];
        c.extend(subdirs(&root.join(id)));
        c.extend(subdirs(root).into_iter().filter(|p| p.file_name().is_some_and(|n| n.to_string_lossy().contains(id))));
        c.into_iter().find(|d| ready(d))
    })
}

/// `--try-voice <folder> <models folder>`: opens the person's own voice model and uses it once, in a process of its
/// own. A file that is no speech model can end the process that loads it, and that must never be the app.
pub fn try_own(args: &[String]) -> i32 {
    let [_, dir, models] = args else { return 2 };
    let dir = Path::new(dir);
    sc_voice::speak::set_models(Path::new(models));
    let r = match sc_voice::family::detect(dir) {
        Some(m) if m.kind == "hear" => hear::open_dir(dir, "en").and_then(|mut h| {
            h.start();
            h.feed(&[0.0; 16_000]);
            h.finish().map(drop)
        }),
        _ => sc_voice::speak::open_dir(dir, 1.0).and_then(|mut s| s.speak("Ready.", &mut |_, _| true)),
    };
    if let Err(e) = &r {
        println!("{e}");
    }
    r.is_err() as i32
}

/// Runs `try_own` and waits for it. Err: one sentence for the person.
pub async fn try_own_apart(exe: &Path, dir: &Path, models: &Path) -> Result<(), String> {
    let mut c = tokio::process::Command::new(exe);
    c.arg("--try-voice").arg(dir).arg(models).creation_flags(0x0800_0000).kill_on_drop(true);
    let bad = |why: &str| format!("This model did not work here, so your voice stays as it was. {why}").trim().to_string();
    match tokio::time::timeout(Duration::from_secs(90), c.output()).await {
        Ok(Ok(o)) if o.status.success() => Ok(()),
        Ok(Ok(o)) => Err(bad(String::from_utf8_lossy(&o.stdout).lines().last().unwrap_or(""))),
        Ok(Err(e)) => Err(bad(&e.to_string())),
        Err(_) => Err(bad("It took longer than 90 seconds to start.")),
    }
}

/// Why the person's own model folder cannot run, in one sentence.
fn own_why(id: &str) -> Option<String> {
    let p = Path::new(id);
    p.is_absolute().then(|| match sc_voice::family::detect(p) {
        Some(m) => m.why.unwrap_or_default(),
        None if !p.is_dir() => format!(
            "I can't find the folder {id}. It moved, or its drive is not plugged in. Choose it again in Connections, Voice."
        ),
        None => format!("I can't use the folder {id}: it has no voice model I know."),
    })
}

/// Catalog ids of the online hearing services. Each one's key is saved under the same id.
const CLOUD_HEAR: [&str; 3] = ["openai-voice", "groq-whisper", "deepgram"];

/// OpenAI ends its speech models on 6 January 2027 (00:00 UTC). Its replacement only answers as a chat model and,
/// in OpenAI's words, "may not match your text word for word", so new users cannot pick it (F-16).
const OPENAI_SPEECH_ENDS: u64 = 1_799_193_600;
const OPENAI_SPEECH_GONE: &str = "OpenAI stopped this voice on 6 January 2027. Pick another voice in Settings.";

fn openai_speech_gone(now: std::time::SystemTime) -> bool {
    now.duration_since(std::time::UNIX_EPOCH).is_ok_and(|d| d.as_secs() >= OPENAI_SPEECH_ENDS)
}

const DEVICE_ONLY: &str = "This voice works over the internet, and you chose to keep everything on this PC.";

/// The chosen ear, or the best one on disk.
fn hear_id(c: &Cfg) -> Option<String> {
    let found = || HEAR_ORDER.into_iter().find(|id| model_dir(&c.models, id).is_some()).map(String::from);
    c.hear.clone().or_else(found)
}

/// Opens the hearing engine the role names (or the best one on disk). `Ok(None)` = nothing downloaded.
fn open_hear(c: &Cfg) -> Result<Option<Engine>, String> {
    use sc_brain::keys::Keys;
    if let Some(id) = &c.hear
        && CLOUD_HEAR.contains(&id.as_str())
    {
        if c.device_only {
            return Err(DEVICE_ONLY.into());
        }
        let k = sc_brain::keys::CredentialManager.get(id).ok_or("I can't hear you yet: the key for that voice service is missing. You can type to me now. Add it in Connections, Voice.")?;
        return Ok(Some((id.clone(), Box::new(hear::Cloud::new(id, &k, &c.language)?))));
    }
    let Some(id) = &hear_id(c) else { return Ok(None) };
    let dir = model_dir(&c.models, id).ok_or_else(|| own_why(id).unwrap_or(format!("I can't hear you with {id} yet: it is not downloaded. You can type to me now. Download it in Connections, Voice, On this PC.")))?;
    // Windows' older onnxruntime.dll would crash the whole app on the first sherpa-onnx call.
    dll_check()?;
    Ok(Some((id.to_string(), hear::open(id, &dir, &c.language)?)))
}

/// The chosen voice, or the best one on disk, or Windows' own.
fn speak_id(c: &Cfg) -> String {
    let found = || SPEAK_ORDER.into_iter().find(|id| model_dir(&c.models, id).is_some());
    c.speak.clone().unwrap_or_else(|| found().unwrap_or("windows-voices").into())
}

fn open_speak(c: &Cfg) -> Result<(String, Box<dyn Speak>), String> {
    use sc_brain::keys::Keys;
    let id = speak_id(c);
    let (base, rest) = id.split_once(':').unwrap_or((&id, ""));
    let e: Box<dyn Speak> = match base {
        "windows-voices" => Box::new(sc_voice::speak::Windows::open((!rest.is_empty()).then_some(rest), c.speed)?),
        "elevenlabs" | "openai-voice" | "deepgram" | "groq-whisper" => {
            if c.device_only {
                return Err(DEVICE_ONLY.into());
            }
            if base == "openai-voice" && openai_speech_gone(std::time::SystemTime::now()) {
                return Err(OPENAI_SPEECH_GONE.into());
            }
            let k = sc_brain::keys::CredentialManager.get(base).ok_or("I can't speak with that voice service yet: its key is missing. Replies still show as text. Add it in Connections, Voice.")?;
            Box::new(sc_voice::speak::Online::new(base, &k, rest)?)
        }
        _ => {
            let dir = model_dir(&c.models, &id).ok_or_else(|| own_why(&id).unwrap_or(format!("I can't speak with {id} yet: it is not downloaded. Replies still show as text. Download it in Connections, Voice, On this PC.")))?;
            dll_check()?;
            if Path::new(&id).is_absolute() {
                Box::new(Spelled(sc_voice::speak::open_dir(&dir, c.speed)?))
            } else {
                Box::new(Spelled(Box::new(Sherpa::open(&dir, 0, c.speed)?)))
            }
        }
    };
    Ok((id, e))
}

/// Kokoro and Piper skip numbers they have no word for ("366"), so numbers are spelled out first.
/// A long sentence is made clause by clause, so its first words play sooner.
struct Spelled(Box<dyn Speak>);

impl Speak for Spelled {
    fn speak(&mut self, text: &str, out: &mut dyn FnMut(&[f32], u32) -> bool) -> Result<(), String> {
        let mut going = true;
        for part in clauses(&spell_numbers(text)) {
            self.0.speak(&part, &mut |s, r| {
                going = out(s, r);
                going
            })?;
            if !going {
                break;
            }
        }
        Ok(())
    }
}

/// Splits at commas, keeping every piece at least four words long so speech does not sound choppy, and
/// splits a piece over `MAX_WORDS` into even parts.
fn clauses(text: &str) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    for piece in text.split_inclusive(", ") {
        match out.last_mut() {
            Some(last) if last.split_whitespace().count() < 4 => last.push_str(piece),
            _ => out.push(piece.to_string()),
        }
    }
    // A short tail joins the clause before it.
    if out.len() > 1 && out.last().is_some_and(|l| l.split_whitespace().count() < 4) {
        let tail = out.pop().unwrap_or_default();
        out.last_mut().expect("len > 1").push_str(&tail);
    }
    // A voice keeps the memory its longest piece needed: Piper medium 395 MB up to 16 words, 661 MB at 24.
    out.into_iter()
        .flat_map(|c| {
            let w: Vec<&str> = c.split_whitespace().collect();
            let size = w.len().div_ceil(w.len().div_ceil(MAX_WORDS).max(1)).max(1);
            w.chunks(size).map(|p| p.join(" ")).collect::<Vec<_>>()
        })
        .collect()
}

/// The longest piece a voice is given at once.
const MAX_WORDS: usize = 12;

/// "366 days" -> "three hundred sixty six days". Whole numbers below a trillion; "1,200" too.
/// Longer digit runs are read digit by digit.
pub fn spell_numbers(text: &str) -> String {
    const ONES: [&str; 20] = [
        "zero",
        "one",
        "two",
        "three",
        "four",
        "five",
        "six",
        "seven",
        "eight",
        "nine",
        "ten",
        "eleven",
        "twelve",
        "thirteen",
        "fourteen",
        "fifteen",
        "sixteen",
        "seventeen",
        "eighteen",
        "nineteen",
    ];
    const TENS: [&str; 10] = ["", "", "twenty", "thirty", "forty", "fifty", "sixty", "seventy", "eighty", "ninety"];
    fn tail(n: u64) -> String {
        if n == 0 { String::new() } else { words(n) }
    }
    fn words(n: u64) -> String {
        match n {
            0..20 => ONES[n as usize].into(),
            20..100 => format!("{} {}", TENS[n as usize / 10], tail(n % 10)),
            100..1000 => format!("{} hundred {}", ONES[n as usize / 100], tail(n % 100)),
            _ => {
                let (big, name) = [(1_000_000_000, "billion"), (1_000_000, "million"), (1000, "thousand")]
                    .into_iter()
                    .find(|(b, _)| n >= *b)
                    .expect("n >= 1000");
                format!("{} {name} {}", words(n / big), tail(n % big))
            }
        }
        .trim()
        .into()
    }
    let digits = |s: &str| s.chars().map(|d| ONES[d as usize - '0' as usize]).collect::<Vec<_>>().join(" ");
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if !c.is_ascii_digit() {
            out.push(c);
            continue;
        }
        let mut run = c.to_string();
        // Thousands commas: "1,200" but not "1, 2".
        while let Some(&d) = chars.peek() {
            if d.is_ascii_digit() {
                run.push(d);
                chars.next();
            } else if d == ',' && chars.clone().nth(1).is_some_and(|x| x.is_ascii_digit()) {
                chars.next();
            } else {
                break;
            }
        }
        match run.parse::<u64>() {
            Ok(n) if run.len() <= 12 && !(run.len() > 1 && run.starts_with('0')) => out.push_str(&words(n)),
            _ => out.push_str(&digits(&run)),
        }
        // "3.5" -> "three point five".
        if chars.peek() == Some(&'.') && chars.clone().nth(1).is_some_and(|x| x.is_ascii_digit()) {
            chars.next();
            let mut frac = String::new();
            while let Some(d) = chars.next_if(char::is_ascii_digit) {
                frac.push(d);
            }
            out.push_str(" point ");
            out.push_str(&digits(&frac));
        }
    }
    out
}

/// A source that ends when `stop` is set. A sound file keeps giving silence after its end, like a
/// microphone, until key up.
struct Held {
    inner: Box<dyn Source>,
    stop: Arc<AtomicBool>,
    fed: Arc<AtomicUsize>,
    /// The microphone drains and ends by itself once `stop` (its closer) is set.
    is_mic: bool,
    /// Why the sound broke off. It ends there first, so the words said until then are decoded (r39k).
    fault: Option<String>,
}

impl Source for Held {
    fn next(&mut self) -> Result<Option<Vec<f32>>, String> {
        if !self.is_mic && self.stop.load(Relaxed) {
            return Ok(None);
        }
        let next = self.inner.next().unwrap_or_else(|e| {
            self.fault = Some(e);
            None
        });
        let b = match next {
            Some(b) => b,
            None if self.fault.is_some() => return Ok(None),
            None if self.is_mic => return Ok(None),
            None => {
                std::thread::sleep(Duration::from_millis(20));
                vec![0.0; 320]
            }
        };
        self.fed.fetch_add(b.len(), Relaxed);
        Ok(Some(b))
    }
    /// The microphone's own measurement, so talk-over keeps its echo threshold (review 11, #5).
    fn echo_left(&self) -> f32 {
        self.inner.echo_left()
    }
}

/// The longest the last words may take to decode after the key goes up (about 150 ms normally).
const DECODE_WAIT: Duration = Duration::from_secs(15);

/// The thread's result, or None when it has not ended within `limit` (it is left to end on its own).
fn join_within<T>(h: std::thread::JoinHandle<T>, limit: Duration) -> Option<std::thread::Result<T>> {
    let end = Instant::now() + limit;
    while !h.is_finished() {
        if Instant::now() > end {
            return None;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    Some(h.join())
}

struct Turn {
    stop: Arc<AtomicBool>,
    fed: Arc<AtomicUsize>,
    /// The model is there and the sound is being read.
    ready: Arc<AtomicBool>,
    done: std::thread::JoinHandle<Result<Option<String>, String>>,
}

type Slot<T> = Arc<Mutex<Option<(String, T)>>>;
type Engine = (String, Box<dyn Hear>);
type IdleVoice = Idle<Box<dyn Speak>>;
type IdleEars = Idle<Box<dyn Hear>>;
/// `open_hear`; tests put their own in its place.
type OpenHear = Arc<dyn Fn(&Cfg) -> Result<Option<Engine>, String> + Send + Sync>;
type Tell = Box<dyn Fn(&str) + Send + Sync>;

/// Where loading an engine stands.
#[derive(Clone, Debug, Default, PartialEq)]
enum Load {
    /// Nothing downloaded to load.
    #[default]
    Missing,
    Loading,
    Ready(String),
    Failed(String),
}

pub struct RealVoice {
    cfg: Arc<Mutex<Cfg>>,
    file: Option<PathBuf>,
    hear: Slot<Box<dyn Hear>>,
    hear_state: Arc<Mutex<Load>>,
    speaker: Slot<Arc<Speaker>>,
    speak_state: Arc<Mutex<Load>>,
    voice: Arc<Mutex<Option<IdleVoice>>>,
    ears: Arc<Mutex<Option<IdleEars>>>,
    turn: Mutex<Option<Turn>>,
    level: Arc<AtomicU32>,
    partial: Arc<Mutex<Option<String>>>,
    heard: Arc<Mutex<VecDeque<Result<String, String>>>>,
    speak_level: Arc<AtomicU32>,
    /// A reply is being spoken: since its first text, until hushed or a second after its end
    /// (the speaker picks text up a moment later, so `busy` alone would end too early).
    reply: Mutex<Option<Option<Instant>>>,
    over: Arc<AtomicBool>,
    dictating: Arc<AtomicBool>,
    open: OpenHear,
    tell: Arc<Mutex<Option<Tell>>>,
    unread: Arc<Mutex<Option<Tell>>>,
    /// The settings of the last ear that could be read.
    worked: Arc<Mutex<Option<Cfg>>>,
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// Less sound than this after key down is a slip of the finger, not a request.
const MIN_SAMPLES: usize = sc_voice::audio::RATE as usize / 4;

impl RealVoice {
    pub fn new(file: Option<PathBuf>) -> Self {
        Self {
            cfg: Arc::new(Mutex::new(Cfg { language: "en".into(), speed: 1.0, volume: 1.0, ..Default::default() })),
            file,
            hear: Arc::default(),
            hear_state: Arc::default(),
            open: Arc::new(open_hear),
            tell: Arc::default(),
            unread: Arc::default(),
            worked: Arc::default(),
            speaker: Arc::default(),
            speak_state: Arc::default(),
            voice: Arc::default(),
            ears: Arc::default(),
            turn: Mutex::default(),
            level: Arc::default(),
            partial: Arc::default(),
            heard: Arc::default(),
            speak_level: Arc::default(),
            reply: Mutex::default(),
            over: Arc::default(),
            dictating: Arc::default(),
        }
    }

    fn source(&self, mic: Option<&str>) -> Result<Held, String> {
        let fed = Arc::new(AtomicUsize::new(0));
        // Started by the wake word: its microphone's sound from the end of the phrase on, so the words said right
        // after it are not lost while a microphone opens (r25f). It ends at key up, as a file does.
        if let Some(t) = sc_voice::wake::claim() {
            return Ok(Held { inner: Box::new(t), stop: Arc::default(), fed, is_mic: false, fault: None });
        }
        Ok(match &self.file {
            Some(f) => Held {
                inner: Box::new(sc_voice::Samples::new(sc_voice::audio::read_wav(f)?, true)),
                stop: Arc::default(),
                fed,
                is_mic: false,
                fault: None,
            },
            None => {
                let m = sc_voice::Mic::open(mic)?;
                Held { stop: m.closer(), inner: Box::new(m), fed, is_mic: true, fault: None }
            }
        })
    }

    fn speaker(&self) -> Option<Arc<Speaker>> {
        lock(&self.speaker).as_ref().map(|(_, s)| s.clone())
    }
}

/// An ear by name, with its engine once that is read.
type Ear = (String, Option<Box<dyn Hear>>);

/// The ear and its model, read now.
fn read(open: &OpenHear, c: &Cfg) -> Result<Option<Ear>, String> {
    Ok(open(c)?.map(|(id, h)| (id, Some(h))))
}

/// Puts the engine back after a turn, unless a newer one was loaded meanwhile.
fn put_back(slot: &Slot<Box<dyn Hear>>, e: Engine) {
    let mut s = lock(slot);
    if s.is_none() {
        *s = Some(e);
    }
}

impl Voice for RealVoice {
    fn tell(&self, t: Tell) {
        *lock(&self.tell) = Some(t);
    }

    fn unread(&self, t: Tell) {
        *lock(&self.unread) = Some(t);
    }

    fn configure(&self, c: &Cfg) {
        sc_voice::speak::set_models(&c.models);
        // By its name, so a model found on disk and then chosen is the same one, not loaded twice.
        let c = &Cfg { hear: hear_id(c), speak: Some(speak_id(c)), ..c.clone() };
        let old = std::mem::replace(&mut *lock(&self.cfg), c.clone());
        if old == *c {
            return;
        }
        if let Some(s) = self.speaker() {
            s.set_volume(c.volume);
        }
        // At the start of the app a model on disk waits for its first use (28 Dec: both were read at every start, half a
        // gigabyte and more, and left again unused). One the person chooses now is read now, so its trouble shows now.
        let at_start = old.models.as_os_str().is_empty();
        let waits = |id: &Option<String>| at_start && id.as_ref().is_some_and(|id| model_dir(&c.models, id).is_some());
        // A model that just finished downloading is picked up even when the settings stay the same.
        let hear_changed = (&old.models, &old.hear, &old.language, old.device_only)
            != (&c.models, &c.hear, &c.language, c.device_only)
            || matches!(*lock(&self.hear_state), Load::Missing);
        let speak_changed = (&old.models, &old.speak, old.speed, old.device_only)
            != (&c.models, &c.speak, c.speed, c.device_only)
            || matches!(*lock(&self.speak_state), Load::Missing);
        if hear_changed {
            let (slot, st, c, ears) = (self.hear.clone(), self.hear_state.clone(), c.clone(), self.ears.clone());
            let (open, tell, worked, unread) = (self.open.clone(), self.tell.clone(), self.worked.clone(), self.unread.clone());
            let open: OpenHear = Arc::new(move |c: &Cfg| opened(c, c.hear.as_deref(), &unread, || open(c)));
            let waits = waits(&c.hear);
            *lock(&st) = Load::Loading;
            std::thread::spawn(move || {
                // The slot stays locked while loading, so a turn that starts now waits for the new engine.
                let mut s = lock(&slot);
                // The old model goes first: with Parakeet the two together took 1.8 GB.
                *s = None;
                if let Some(old) = lock(&ears).take() {
                    old.unload();
                }
                let first = if waits { Ok(c.hear.clone().map(|id| (id, None))) } else { read(&open, &c) };
                let (mut r, mut c) = (first, c);
                // The new one cannot be read: the last one that could comes back, but never a voice service, which the
                // person left.
                if let Err(e) = &r
                    && let Some(w) = lock(&worked).clone().filter(|w| w.hear.as_deref().is_some_and(|h| !CLOUD_HEAR.contains(&h)))
                    && let Ok(Some(h)) = read(&open, &w)
                {
                    if let Some(tell) = &*lock(&tell) {
                        tell(&format!("{e} I still hear you with the one from before."));
                    }
                    (c, r) = (w, Ok(Some(h)));
                }
                if let Ok(Some(_)) = &r {
                    *lock(&worked) = Some(c.clone());
                }
                *lock(&st) = match &r {
                    Ok(Some((id, _))) => Load::Ready(id.clone()),
                    Ok(None) => Load::Missing,
                    Err(e) => Load::Failed(e.clone()),
                };
                *s = r.ok().flatten().map(|(id, h)| {
                    let i = idle_hear(h, c, open);
                    *lock(&ears) = Some(i.clone());
                    (id, Box::new(IdleHear::new(i)) as Box<dyn Hear>)
                });
            });
        }
        if speak_changed {
            let (slot, st, lvl, c) = (self.speaker.clone(), self.speak_state.clone(), self.speak_level.clone(), c.clone());
            let (voice, tell, now, unread) = (self.voice.clone(), self.tell.clone(), self.cfg.clone(), self.unread.clone());
            let open = move |c: &Cfg| opened(c, c.speak.as_deref(), &unread, || open_speak(c));
            let waits = waits(&c.speak);
            *lock(&st) = Load::Loading;
            std::thread::spawn(move || {
                let first = if waits { Ok((speak_id(&c), None)) } else { open(&c).map(|(id, e)| (id, Some(e))) };
                let r = first.and_then(|(id, e)| {
                    let c2 = c.clone();
                    let idle = Idle::new(e, QUIET, move || open(&c2).map(|(_, e)| warmed(e)));
                    *lock(&voice) = Some(idle.clone());
                    let note = move |t: &str| {
                        if let Some(tell) = &*lock(&tell) {
                            tell(t);
                        }
                    };
                    let language = move || lock(&now).language.clone();
                    let e = crate::tongue::beside(&id, Box::new(idle), Box::new(language), c.speed, Box::new(note));
                    let s = Speaker::new(e, move |l| lvl.store(l.to_bits(), Relaxed))?;
                    // Warm up silently: the first sentence pays the model's start-up cost, not the person.
                    if !waits {
                        s.set_volume(0.0);
                        s.say("Ready.");
                        s.end();
                        let t0 = Instant::now();
                        std::thread::sleep(Duration::from_millis(50));
                        while s.busy() && t0.elapsed() < Duration::from_secs(10) {
                            std::thread::sleep(Duration::from_millis(20));
                        }
                        s.stop();
                    }
                    s.set_volume(c.volume);
                    Ok((id, Arc::new(s)))
                });
                *lock(&st) = match r {
                    Ok((id, s)) => {
                        *lock(&slot) = Some((id.clone(), s));
                        Load::Ready(id)
                    }
                    Err(e) => Load::Failed(e),
                };
            });
        }
    }

    fn start(&self, hands_free: bool) -> Result<(), String> {
        if let Some(s) = self.speaker() {
            s.stop();
        }
        // One model in memory at a time: the voice leaves while the person talks (hands-free keeps it, to answer
        // between sentences). Both together took the app over its limit (docs/BENCHMARK.md, "Hearing models").
        if let (false, Some(v)) = (hands_free, lock(&self.voice).clone()) {
            std::thread::spawn(move || v.unload());
        }
        self.stop_listening();
        let c = lock(&self.cfg).clone();
        // Nothing to hear with: say so plainly. A load still running is fine; the turn waits for it.
        match lock(&self.hear_state).clone() {
            Load::Missing => return Err(need_download()),
            Load::Failed(e) => return Err(e),
            Load::Loading | Load::Ready(_) => {}
        }
        // The model loads while the person speaks, from before the microphone is open.
        if let Some(e) = lock(&self.ears).clone() {
            std::thread::spawn(move || {
                if !e.loaded() {
                    e.warm()
                }
            });
        }
        let mut src = self.source(c.mic.as_deref())?;
        let (stop, fed) = (src.stop.clone(), src.fed.clone());
        *lock(&self.partial) = None;
        let (slot, level, partial, heard) = (self.hear.clone(), self.level.clone(), self.partial.clone(), self.heard.clone());
        let vad_file = vad_file(&c.models, c.hear.as_deref());
        let muted = self.speaker().map(|s| s.speaking()).unwrap_or_default();
        // Program and site names a small model splits ("you to", r33c), then the person's own words, which win.
        let terms = c.terms.clone();
        // Dictation keeps "you to" as said; only the person's own words count there.
        let dictating = self.dictating.clone();
        let fixed = move |t: &str| match dictating.load(Relaxed) {
            true => hear::fix_terms(t, &terms),
            false => hear::fix_terms(&hear::fix_names(t), &terms),
        };
        let dictating = self.dictating.clone();
        let (spk, over) = (self.speaker(), self.over.clone());
        let (stop2, said) = (stop.clone(), heard.clone());
        let ears = self.ears.clone();
        let ready = Arc::new(AtomicBool::new(false));
        let reads = ready.clone();
        let work = move || -> Result<Option<String>, String> {
            // Waits while the engine loads, or while the last turn still hands it back.
            let t0 = Instant::now();
            let (mut id, mut eng) = loop {
                if let Some(e) = lock(&slot).take() {
                    break e;
                }
                if t0.elapsed() > Duration::from_secs(5) {
                    return Err("Hearing is not ready. Try again.".into());
                }
                std::thread::sleep(Duration::from_millis(10));
            };
            reads.store(true, Relaxed);
            let mut on = |e: sc_voice::Event| match e {
                sc_voice::Event::Level(l) => level.store(l.to_bits(), Relaxed),
                sc_voice::Event::Heard { text, done: false } => *lock(&partial) = Some(text),
                sc_voice::Event::Heard { .. } => {}
                // Silenced here, not on the app's next look, so it stops within one sound buffer.
                sc_voice::Event::TalkOver => {
                    if let Some(s) = &spk {
                        s.stop();
                    }
                    over.store(true, Relaxed);
                }
            };
            let r = if hands_free {
                // The model stays while free talk is on: no answer waits for it to load again.
                let hold = || lock(&ears).as_ref().map(|e| e.hold());
                let mut _held = hold();
                let mut vad = match vad_file
                    .ok_or(NO_DETECTOR.to_string())
                    .and_then(|f| Vad::open(&f, 0.25)) // a look after 250 ms, the end after 600 ms (listen::REST)
                {
                    Ok(v) => v,
                    Err(e) => {
                        put_back(&slot, (id, eng));
                        return Err(e);
                    }
                };
                let mut ears = crate::early::Ears::default();
                let mut r = Ok(None);
                while !stop2.load(Relaxed) {
                    match listen_early(&mut src, eng.as_mut(), Some(&mut vad), &muted, &mut on, &|t| {
                        if dictating.load(Relaxed) { crate::early::long(t) } else { crate::early::acts_now(&fixed(t)) }
                    }) {
                        // Far quieter than the person: a film, a call or someone in the next room. Dropped unseen.
                        Ok(Some(h)) => {
                            let t = fixed(&h.text);
                            // Half an order is none; half a dictated sentence is what was said.
                            if dictating.load(Relaxed) || src.fault.is_none() && ears.hears(h.level, &t) {
                                lock(&heard).push_back(Ok(t));
                            }
                        }
                        Ok(None) if src.fault.is_none() => break,
                        Ok(None) => {}
                        Err(e) => {
                            r = Err(e);
                            break;
                        }
                    }
                    if let Some(e) = src.fault.take() {
                        r = Err(e);
                        break;
                    }
                    // Another ear was chosen meanwhile: the next sentence is for that one.
                    if let Some(newer) = slot.try_lock().ok().and_then(|mut s| s.take()) {
                        (id, eng) = newer;
                        _held = hold();
                    }
                }
                r
            } else {
                let r = listen(&mut src, eng.as_mut(), None, &AtomicBool::new(false), &mut on);
                src.fault.take().map_or(r, Err).map(|h| h.map(|h| fixed(&h.text)))
            };
            level.store(0f32.to_bits(), Relaxed);
            put_back(&slot, (id, eng));
            r
        };
        let done = std::thread::spawn(move || {
            let r = work();
            // Hands-free has no key-up to collect it, so an error goes where the app looks (kimi #16).
            if let (true, Err(e)) = (hands_free, &r) {
                lock(&said).push_back(Err(e.clone()));
            }
            r
        });
        *lock(&self.turn) = Some(Turn { stop, fed, ready, done });
        Ok(())
    }

    fn level(&self) -> f32 {
        f32::from_bits(self.level.load(Relaxed))
    }

    fn getting_ready(&self) -> bool {
        lock(&self.turn).as_ref().is_some_and(|t| !t.ready.load(Relaxed) && !t.done.is_finished())
    }

    fn partial(&self) -> Option<String> {
        lock(&self.partial).clone()
    }

    fn r#final(&self) -> Result<String, String> {
        let Some(t) = lock(&self.turn).take() else { return Ok(String::new()) };
        t.stop.store(true, Relaxed);
        // The load has limits of its own; the wait for the words starts after it.
        while *lock(&self.hear_state) == Load::Loading && !t.done.is_finished() {
            std::thread::sleep(Duration::from_millis(20));
        }
        let fed = t.fed.clone();
        let r = join_within(t.done, DECODE_WAIT).ok_or("Hearing took too long, so I stopped it. Try again.")?;
        let r = r.map_err(|_| "Hearing stopped unexpectedly.".to_string())?;
        // A slip of the finger or silence: nothing happens, and it is not an error.
        Ok(if fed.load(Relaxed) < MIN_SAMPLES { String::new() } else { r?.unwrap_or_default().trim().to_string() })
    }

    fn next_heard(&self) -> Option<Result<String, String>> {
        lock(&self.heard).pop_front()
    }

    fn dictate(&self, on: bool) {
        self.dictating.store(on, Relaxed);
    }

    fn say(&self, text: &str) -> Result<(), String> {
        if let Load::Failed(e) = lock(&self.speak_state).clone() {
            return Err(e);
        }
        let s = self.speaker().ok_or("The voice is still loading.")?;
        if let Some(e) = s.error() {
            return Err(e);
        }
        s.say(text);
        lock(&self.reply).get_or_insert(None);
        Ok(())
    }

    fn say_end(&self) {
        if let Some(s) = self.speaker() {
            s.end();
        }
        if let Some(r) = lock(&self.reply).as_mut() {
            *r = Some(Instant::now());
        }
    }

    fn speak_level(&self) -> Option<f32> {
        let s = self.speaker()?;
        let open = lock(&self.reply).is_some_and(|end| end.is_none_or(|t| t.elapsed() < Duration::from_secs(1)));
        (open || s.busy() || s.speaking().load(Relaxed)).then(|| f32::from_bits(self.speak_level.load(Relaxed)))
    }

    fn first_sound(&self) -> Option<Instant> {
        self.speaker()?.first_sound()
    }

    fn ready(&self) {
        // Hearing makes room for the voice first, unless the person is still talking (hands-free).
        let ears = lock(&self.ears).clone().filter(|_| lock(&self.turn).is_none());
        let voice = lock(&self.voice).clone();
        std::thread::spawn(move || {
            if let Some(e) = ears {
                e.unload();
            }
            if let Some(v) = voice {
                let _ = v.with(|_| ());
            }
        });
    }

    fn talked_over(&self) -> bool {
        self.over.swap(false, Relaxed)
    }

    fn hush(&self) {
        if let Some(s) = self.speaker() {
            s.stop();
        }
        *lock(&self.reply) = None;
    }

    fn stop(&self) {
        self.hush();
        self.stop_listening();
    }

    fn check(&self) -> Result<String, String> {
        // Loading runs in the background; `--check` may wait for it.
        let (t0, mut read) = (Instant::now(), false);
        loop {
            let (h, s) = (lock(&self.hear_state).clone(), lock(&self.speak_state).clone());
            match (h, s) {
                (Load::Failed(e), _) | (_, Load::Failed(e)) => return Err(e),
                (Load::Ready(_) | Load::Missing, Load::Ready(_)) if !read => {
                    // Read now what waited for its first use. The slot is locked until the ears are in place.
                    drop(lock(&self.hear));
                    let (ears, voice) = (lock(&self.ears).clone(), lock(&self.voice).clone());
                    ears.map_or(Ok(()), |e| e.with(|_| ()))?;
                    voice.map_or(Ok(()), |v| v.with(|_| ()))?;
                    read = true;
                }
                (Load::Ready(h), Load::Ready(s)) => return Ok(format!("hears with {h}, speaks with {s}")),
                (Load::Missing, Load::Ready(s)) => return Ok(format!("speaks with {s}; hearing needs one download")),
                _ if t0.elapsed() > Duration::from_secs(60) => return Err("The voice did not load within a minute.".into()),
                _ => std::thread::sleep(Duration::from_millis(100)),
            }
        }
    }
}

impl RealVoice {
    fn stop_listening(&self) {
        if let Some(t) = lock(&self.turn).take() {
            t.stop.store(true, Relaxed);
            // The turn thread ends on its own; its engine goes back to the slot.
        }
        self.level.store(0f32.to_bits(), Relaxed);
        lock(&self.heard).clear();
    }
}

pub fn pick() -> Box<dyn Voice> {
    Box::new(RealVoice::new(std::env::var_os("SC_VOICE_FILE").map(PathBuf::from)))
}

/// The folder of this program. Our DLLs must be here.
fn exe_dir() -> Option<PathBuf> {
    std::env::current_exe().ok()?.parent().map(Path::to_path_buf)
}

pub const DLLS: [&str; 4] =
    ["onnxruntime.dll", "onnxruntime_providers_shared.dll", "sherpa-onnx-c-api.dll", "sherpa-onnx-cxx-api.dll"];

/// The voice DLLs sit beside the exe, and the onnxruntime.dll this process loaded is ours, not
/// Windows' older copy in System32 (which crashes sherpa-onnx).
/// Every voice DLL is in `dir`. The fix named works for both the installed and the portable app (review 8b, #13).
fn all_beside(dir: &Path) -> Result<(), String> {
    let missing: Vec<&str> = DLLS.into_iter().filter(|d| !dir.join(d).exists()).collect();
    if missing.is_empty() {
        return Ok(());
    }
    Err(format!(
        "Voice needs {} in {}. Install Space Command again, or unzip the whole portable folder, not only the program.",
        missing.join(", "),
        dir.display()
    ))
}

pub fn dll_check() -> Result<String, String> {
    use windows::Win32::System::LibraryLoader::{GetModuleFileNameW, GetModuleHandleW};
    let dir = exe_dir().ok_or("Cannot find the program folder.")?;
    all_beside(&dir)?;
    // SAFETY: looks up an already loaded module by name and reads its path into our buffer.
    let path = unsafe {
        let h = GetModuleHandleW(windows::core::w!("onnxruntime.dll")).map_err(|_| "onnxruntime.dll is not loaded.")?;
        let mut buf = [0u16; 1024];
        let n = GetModuleFileNameW(Some(h), &mut buf) as usize;
        PathBuf::from(String::from_utf16_lossy(&buf[..n]))
    };
    let ours = path.parent().is_some_and(|p| p.eq(&dir) || p.to_string_lossy().eq_ignore_ascii_case(&dir.to_string_lossy()));
    if ours { Ok("all there".into()) } else { Err(format!("Another program's voice file is in the way: {}", path.display())) }
}

/// The sentence detector for hands-free: beside the hearing model, else any of our model folders has the same file
/// (it comes with every hearing download), so the person's own model folder works too (r35u).
fn vad_file(models: &Path, hear: Option<&str>) -> Option<PathBuf> {
    let beside = hear.or(Some(HEAR_ORDER[0])).and_then(|id| model_dir(models, id)).map(|d| d.join("silero_vad.onnx"));
    let ours = std::fs::read_dir(models).into_iter().flatten().flatten().map(|e| e.path().join("silero_vad.onnx"));
    [beside, Some(models.join("silero_vad.onnx")), Some(models.join("voice").join("silero_vad.onnx"))]
        .into_iter()
        .flatten()
        .chain(ours)
        .find(|p| p.exists())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_own_hearing_folder_takes_the_sentence_detector_from_our_models() {
        let models = tmp("vad");
        let own = tmp("vad-own");
        assert_eq!(vad_file(&models, Some(own.to_str().unwrap())), None);
        std::fs::create_dir_all(models.join("moonshine-tiny-int8")).unwrap();
        std::fs::write(models.join("moonshine-tiny-int8/silero_vad.onnx"), b"x").unwrap();
        assert_eq!(vad_file(&models, Some(own.to_str().unwrap())), Some(models.join("moonshine-tiny-int8/silero_vad.onnx")));
        let _ = std::fs::remove_dir_all(&models);
        let _ = std::fs::remove_dir_all(&own);
    }

    /// r31y point 4: the talk key with nothing to hear with says what is missing, what works now, and its size.
    #[test]
    fn no_ear_says_what_is_missing_and_that_typing_works() {
        assert_eq!(
            need_download(),
            "I can't hear you yet: that needs a voice model (112 MB, one click). You can type to me now."
        );
    }

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("sc-app-voice-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn openai_speech_ends_on_6_january_2027() {
        use std::time::{Duration, UNIX_EPOCH};
        assert!(!openai_speech_gone(UNIX_EPOCH + Duration::from_secs(OPENAI_SPEECH_ENDS - 1)));
        assert!(openai_speech_gone(UNIX_EPOCH + Duration::from_secs(OPENAI_SPEECH_ENDS)));
    }

    /// Review 8b, #13: the DLLs voice needs are the ones the installer and portable package ship, and a missing
    /// one names the folder and a fix that works for both.
    #[test]
    fn voice_dlls_are_shipped_and_a_missing_one_says_where() {
        let shipped: serde_json::Value = serde_json::from_str(include_str!("../tauri.release.json")).unwrap();
        let shipped = shipped["bundle"]["resources"].as_object().unwrap();
        assert!(DLLS.iter().all(|d| shipped.values().any(|v| v == d)), "{shipped:?}");
        let dir = tmp("dlls");
        let e = all_beside(&dir).unwrap_err();
        assert!(e.contains("onnxruntime.dll") && e.contains(&dir.display().to_string()) && e.contains("portable"), "{e}");
        assert!(!e.contains("Reinstall Space Command."), "{e}");
        DLLS.iter().for_each(|d| std::fs::write(dir.join(d), b"").unwrap());
        assert_eq!(all_beside(&dir), Ok(()));
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Review 11, #5: the hold keeps the echo measurement of the microphone under it.
    #[test]
    fn held_keeps_the_echo_measurement() {
        struct Echo;
        impl Source for Echo {
            fn next(&mut self) -> Result<Option<Vec<f32>>, String> {
                Ok(Some(vec![0.0; 320]))
            }
            fn echo_left(&self) -> f32 {
                0.2
            }
        }
        // r39k: a microphone pulled out ends the sound first, so what was said is decoded; then the reason is told.
        struct Gone;
        impl Source for Gone {
            fn next(&mut self) -> Result<Option<Vec<f32>>, String> {
                Err("The microphone is gone.".into())
            }
        }
        let mut gone =
            Held { inner: Box::new(Gone), stop: Default::default(), fed: Default::default(), is_mic: true, fault: None };
        assert_eq!((gone.next(), gone.fault), (Ok(None), Some("The microphone is gone.".into())));
        let held = Held { inner: Box::new(Echo), stop: Default::default(), fed: Default::default(), is_mic: true, fault: None };
        assert_eq!(held.echo_left(), 0.2);
    }

    /// Review 8b, #10: a decoder that never ends does not hold the key-up forever.
    #[test]
    fn a_decoder_that_never_ends_is_not_waited_on() {
        let h = std::thread::spawn(|| std::thread::sleep(Duration::from_secs(5)));
        let t = Instant::now();
        assert!(super::join_within(h, Duration::from_millis(100)).is_none());
        assert!(t.elapsed() < Duration::from_secs(4), "not waited for the 5 s decoder");
        assert!(super::join_within(std::thread::spawn(|| 7), Duration::from_secs(1)).is_some_and(|r| r.unwrap() == 7));
    }

    /// r33l: a role may hold the folder of the person's own model; a folder with no model says so in one sentence.
    #[test]
    fn the_persons_own_model_folder_is_used_by_its_files() {
        let d = tmp("own-voice");
        for f in ["encoder.int8.onnx", "decoder.int8.onnx", "joiner.int8.onnx", "tokens.txt"] {
            std::fs::write(d.join(f), b"x").unwrap();
        }
        let id = d.to_string_lossy().into_owned();
        assert_eq!(model_dir(Path::new("C:/nowhere"), &id), Some(d.clone()));
        let empty = tmp("own-empty");
        let e = empty.to_string_lossy().into_owned();
        assert_eq!(model_dir(Path::new("C:/nowhere"), &e), None);
        assert!(own_why(&e).unwrap().contains("no voice model"), "{:?}", own_why(&e));
        let gone = d.join("moved away").to_string_lossy().into_owned();
        assert!(own_why(&gone).unwrap().contains("can't find the folder"), "{:?}", own_why(&gone));
        let _ = std::fs::remove_dir_all(d);
        let _ = std::fs::remove_dir_all(empty);
    }

    #[test]
    fn model_folders_are_found_only_when_complete() {
        let m = tmp("dirs");
        assert_eq!(model_dir(&m, "kokoro-multi-lang-v1_1"), None);
        // A download unpacked one folder down, and the debug layout under voice/.
        let a = m.join("parakeet-tdt-0.6b-v3-int8").join("sherpa-onnx-nemo-parakeet-tdt-0.6b-v3-int8");
        std::fs::create_dir_all(&a).unwrap();
        assert_eq!(model_dir(&m, "parakeet-tdt-0.6b-v3-int8"), None, "no tokens.txt yet");
        std::fs::write(a.join("tokens.txt"), "").unwrap();
        assert_eq!(model_dir(&m, "parakeet-tdt-0.6b-v3-int8"), Some(a));
        let b = m.join("voice").join("kokoro-multi-lang-v1_1");
        std::fs::create_dir_all(&b).unwrap();
        std::fs::write(b.join("tokens.txt"), "").unwrap();
        assert_eq!(model_dir(&m, "kokoro-multi-lang-v1_1"), Some(b));
        let _ = std::fs::remove_dir_all(m);
    }

    /// A light PC downloads only Piper medium, never Kokoro: its catalog files carry the word list.
    #[test]
    fn piper_finds_its_word_list_in_its_own_download() {
        let m = tmp("piper-alone");
        let d = crate::net::catalog().downloads.iter().find(|d| d.id == SPEAK_ORDER[0]).unwrap();
        let voice = m.join(&d.id).join("vits-piper-en_US-kristin-medium");
        std::fs::create_dir_all(&voice).unwrap();
        // The archive unpacks to `voice`; loose files stay beside it, as `net::download` saves them.
        for f in d.files.iter().filter(|f| !f.url.ends_with(".tar.bz2")) {
            std::fs::write(m.join(&d.id).join(f.url.rsplit('/').next().unwrap()), "hello h ə l O\n").unwrap();
        }
        let r = sc_voice::speak::piper_lexicon(&voice, &voice.join("lexicon.txt"));
        assert!(r.is_ok() && voice.join("lexicon.txt").exists(), "{r:?}");
        let _ = std::fs::remove_dir_all(m);
    }

    #[test]
    fn with_nothing_downloaded_hearing_asks_for_one_download_and_speaking_uses_windows() {
        let c = Cfg { models: tmp("none"), language: "en".into(), speed: 1.0, ..Default::default() };
        assert!(open_hear(&c).unwrap().is_none());
        assert_eq!(open_speak(&c).map(|(id, _)| id).unwrap(), "windows-voices");
        let cloud = Cfg { hear: Some("deepgram".into()), speak: Some("elevenlabs".into()), device_only: true, ..c };
        assert_eq!(open_hear(&cloud).err().unwrap(), DEVICE_ONLY);
        assert_eq!(open_speak(&cloud).err().unwrap(), DEVICE_ONLY);
    }

    /// Every role a voice connection declares in the catalog opens an engine here, by its catalog id.
    /// "Only this PC" stops cloud engines before any key is read.
    #[test]
    fn every_catalog_voice_role_has_an_engine() {
        let base = Cfg { models: tmp("roles"), language: "en".into(), speed: 1.0, device_only: true, ..Default::default() };
        for c in crate::net::catalog().connectors.iter().filter(|c| c.kind == "voice") {
            for role in &c.roles {
                let id = Some(c.id.clone());
                let r = match role.as_str() {
                    "hear" => open_hear(&Cfg { hear: id, ..base.clone() }).map(|_| ()),
                    "speak" => open_speak(&Cfg { speak: id, ..base.clone() }).map(|_| ()),
                    other => panic!("{} has role {other}", c.id),
                };
                assert!(r.is_ok() || r == Err(DEVICE_ONLY.into()), "{} {role}: {r:?}", c.id);
            }
        }
    }

    #[test]
    fn a_tap_of_the_key_is_ignored() {
        let d = tmp("tap");
        let f = d.join("a.wav");
        std::fs::write(&f, sc_voice::audio::wav_bytes(&vec![0.3; 16000], 16000)).unwrap();
        let v = RealVoice::new(Some(f));
        *lock(&v.hear) = Some(("count".into(), Box::new(Count)));
        *lock(&v.cfg) = Cfg { hear: Some("count".into()), ..Default::default() };
        *lock(&v.hear_state) = Load::Ready("count".into());
        v.start(false).unwrap();
        // Key up at once: under 250 ms of sound.
        assert_eq!(v.r#final().unwrap(), "");
        assert!(lock(&v.hear).is_some(), "the engine goes back for the next turn");
        v.start(false).unwrap();
        std::thread::sleep(Duration::from_millis(400));
        assert_eq!(v.r#final().unwrap(), "heard");
    }

    /// r39v: a big model still loading when the person taps and talks.
    #[test]
    fn while_the_model_loads_it_says_so_and_the_words_are_kept() {
        let d = tmp("loading");
        let f = d.join("a.wav");
        std::fs::write(&f, sc_voice::audio::wav_bytes(&vec![0.3; 32000], 16000)).unwrap();
        let v = RealVoice::new(Some(f));
        *lock(&v.hear_state) = Load::Loading;
        let slot = v.hear.clone();
        let mut loading = lock(&slot);
        v.start(false).unwrap();
        std::thread::sleep(Duration::from_millis(300));
        assert!(v.getting_ready() && v.level() == 0.0);
        *loading = Some(("count".into(), Box::new(Count)));
        drop(loading);
        std::thread::sleep(Duration::from_millis(400));
        assert!(!v.getting_ready() && v.level() > 0.0);
        assert_eq!(v.r#final().unwrap(), "heard");
        // Key up before the model was there: the sound is read only after it.
        let (stop, fed, ready) = (Arc::default(), Arc::new(AtomicUsize::new(0)), Arc::default());
        let late = fed.clone();
        let done = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(200));
            late.store(16000, Relaxed);
            Ok(Some("close paint".into()))
        });
        *lock(&v.turn) = Some(Turn { stop, fed, ready, done });
        assert_eq!(v.r#final().unwrap(), "close paint");
    }

    #[test]
    fn numbers_are_spoken_as_words() {
        assert_eq!(
            spell_numbers("A leap year has 366 days, with February 29."),
            "A leap year has three hundred sixty six days, with February twenty nine."
        );
        assert_eq!(spell_numbers("1,200 people, 1, 2 and 0"), "one thousand two hundred people, one, two and zero");
        assert_eq!(spell_numbers("In 2026 call 007"), "In two thousand twenty six call zero zero seven");
        assert_eq!(spell_numbers("Pi is 3.14. End."), "Pi is three point one four. End.");
    }

    #[test]
    fn long_sentences_are_made_clause_by_clause() {
        assert_eq!(
            clauses("Water boils at one hundred degrees, at sea level, at standard atmospheric pressure."),
            ["Water boils at one hundred degrees,", "at sea level, at standard atmospheric pressure."]
        );
        assert_eq!(clauses("Yes, it is."), ["Yes, it is."]);
        // No comma: still at most 12 words a piece, in even parts (a voice's memory grows with the piece).
        let long = "one two three four five six seven eight nine ten eleven twelve thirteen fourteen fifteen sixteen seventeen.";
        let parts = clauses(long);
        assert_eq!(
            parts,
            ["one two three four five six seven eight nine", "ten eleven twelve thirteen fourteen fifteen sixteen seventeen."]
        );
        assert_eq!(parts.join(" "), long);
        assert!(clauses(&"word ".repeat(40)).iter().all(|p| p.split_whitespace().count() <= 12));
    }

    struct Count;
    impl Hear for Count {
        fn start(&mut self) {}
        fn feed(&mut self, _: &[f32]) -> Option<String> {
            None
        }
        fn finish(&mut self) -> Result<String, String> {
            Ok("heard".into())
        }
    }

    /// 26 Dec: another hearing model (or language) was loaded beside the old one: 1843 MB with Parakeet, and the old one
    /// stayed 30 s more. The old one is gone before the new one is read.
    #[test]
    fn the_old_ear_leaves_before_the_new_one_loads() {
        struct Old(Arc<Mutex<Load>>, Arc<AtomicBool>);
        impl Hear for Old {
            fn start(&mut self) {}
            fn feed(&mut self, _: &[f32]) -> Option<String> {
                None
            }
            fn finish(&mut self) -> Result<String, String> {
                Ok(String::new())
            }
        }
        impl Drop for Old {
            fn drop(&mut self) {
                self.1.store(matches!(*lock(&self.0), Load::Loading), Relaxed);
            }
        }
        let v = RealVoice::new(None);
        let while_loading = Arc::new(AtomicBool::new(false));
        let old: Box<dyn Hear> = Box::new(Old(v.hear_state.clone(), while_loading.clone()));
        let idle: IdleEars = Idle::new(Some(old), Duration::from_secs(60), || Err("not again".into()));
        *lock(&v.ears) = Some(idle.clone());
        *lock(&v.hear) = Some(("old".into(), Box::new(IdleHear::new(idle.clone()))));
        *lock(&v.hear_state) = Load::Ready("old".into());
        let before = lock(&v.cfg).clone();
        v.configure(&Cfg {
            hear: Some("not-there".into()),
            models: std::env::temp_dir().join("sc-no-models"),
            speak: Some("windows-voices".into()),
            ..before
        });
        let t = Instant::now();
        while !matches!(*lock(&v.hear_state), Load::Failed(_)) && t.elapsed() < Duration::from_secs(10) {
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(!idle.loaded(), "the old model is still in memory");
        assert!(while_loading.load(Relaxed), "it left only after the new one was read");
    }

    type Said = Arc<Mutex<Vec<String>>>;

    /// A voice whose ears open without a model: "bad" cannot be read; every opening is noted.
    fn opening() -> (RealVoice, Said, Said) {
        let (opened, told) = (Arc::new(Mutex::new(vec![])), Arc::new(Mutex::new(vec![])));
        let (o, t) = (opened.clone(), told.clone());
        let mut v = RealVoice::new(None);
        v.open = Arc::new(move |c| {
            let id = c.hear.clone().unwrap_or("first".into());
            lock(&o).push(format!("{id} {}", c.language));
            if id == "bad" { Err("It is damaged.".into()) } else { Ok(Some((id, Box::new(Count) as Box<dyn Hear>))) }
        });
        *lock(&v.tell) = Some(Box::new(move |s| lock(&t).push(s.into())));
        (v, opened, told)
    }
    fn settle(v: &RealVoice, c: Cfg) -> Load {
        v.configure(&Cfg { speak: Some("windows-voices".into()), ..c });
        let t = Instant::now();
        while *lock(&v.hear_state) == Load::Loading && t.elapsed() < Duration::from_secs(10) {
            std::thread::sleep(Duration::from_millis(5));
        }
        let _all_done = lock(&v.hear);
        lock(&v.hear_state).clone()
    }
    fn ear(id: &str, language: &str) -> Cfg {
        Cfg { hear: Some(id.into()), language: language.into(), ..Default::default() }
    }

    /// 26 Dec: the old ear goes first, so when the new one cannot be read the old one comes back, and that is said.
    #[test]
    fn an_ear_that_cannot_be_read_leaves_the_one_before() {
        let (v, _, told) = opening();
        assert_eq!(settle(&v, ear("good", "en")), Load::Ready("good".into()));
        assert!(lock(&told).is_empty());
        assert_eq!(settle(&v, ear("bad", "en")), Load::Ready("good".into()));
        assert!(lock(&v.hear).is_some());
        assert_eq!(*lock(&told), ["It is damaged. I still hear you with the one from before."]);
        // Once more with the damaged one still chosen.
        assert_eq!(settle(&v, ear("bad", "de")), Load::Ready("good".into()));
        // Nothing before it: the plain reason, as always.
        let (v, _, told) = opening();
        assert_eq!(settle(&v, ear("bad", "en")), Load::Failed("It is damaged.".into()));
        assert!(lock(&told).is_empty());
        // A voice service the person left is never listened with again unasked.
        let (v, _, _) = opening();
        assert_eq!(settle(&v, ear("deepgram", "en")), Load::Ready("deepgram".into()));
        assert_eq!(settle(&v, ear("bad", "en")), Load::Failed("It is damaged.".into()));
    }

    /// A model's folder in `models`, as whole as `model_dir` asks, with the marks of its last sum.
    fn on_disk(models: &Path, id: &str) -> PathBuf {
        let d = models.join(id);
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("tokens.txt"), "").unwrap();
        std::fs::write(d.join(".checked"), "").unwrap();
        d
    }

    /// 28 Dec: both voice models were read at every start and left again after 30 s unused.
    #[test]
    fn at_the_start_a_model_waits_for_the_talk_key() {
        let models = tmp("at-start");
        let marks = on_disk(&models, "good").join(".checked");
        let f = models.join("a.wav");
        std::fs::write(&f, sc_voice::audio::wav_bytes(&vec![0.3; 16000], 16000)).unwrap();
        let (mut v, opened, _) = opening();
        v.file = Some(f);
        assert_eq!(settle(&v, Cfg { models: models.clone(), ..ear("good", "en") }), Load::Ready("good".into()));
        assert!(lock(&opened).is_empty(), "read before anyone talked");
        v.start(false).unwrap();
        let t = Instant::now();
        while lock(&opened).is_empty() && t.elapsed() < Duration::from_secs(5) {
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(!lock(&opened).is_empty() && v.turn.lock().unwrap().is_some(), "it loads while the key is down");
        std::thread::sleep(Duration::from_millis(400));
        assert_eq!(v.r#final().unwrap(), "heard");
        assert_eq!(lock(&opened).len(), 1);
        assert!(marks.exists(), "it could be read, so its sum still counts");
        // Chosen by the person now: read at once, so a trouble shows at once.
        assert_eq!(settle(&v, Cfg { models: models.clone(), ..ear("good", "de") }), Load::Ready("good".into()));
        assert_eq!(lock(&opened).len(), 2);
        let _ = std::fs::remove_dir_all(models);
    }

    /// One that cannot be read at its first use says why, loses its marks and is named, so its files are summed again.
    #[test]
    fn a_model_that_cannot_be_read_at_its_first_use_is_named() {
        let models = tmp("unread");
        let marks = on_disk(&models, "bad").join(".checked");
        let (v, ..) = opening();
        let named: Said = Arc::default();
        let n = named.clone();
        v.unread(Box::new(move |id| lock(&n).push(id.into())));
        assert_eq!(settle(&v, Cfg { models: models.clone(), ..ear("bad", "en") }), Load::Ready("bad".into()));
        assert!(marks.exists());
        // "Check this PC" reads it, without a word said.
        assert_eq!(v.check(), Err("It is damaged.".into()));
        assert_eq!(*lock(&named), ["bad"]);
        assert!(!marks.exists());
        // The same for a voice: these files are no Piper.
        let marks = on_disk(&models, SPEAK_ORDER[0]).join(".checked");
        let v = RealVoice::new(None);
        let n = named.clone();
        v.unread(Box::new(move |id| lock(&n).push(id.into())));
        v.configure(&Cfg { models: models.clone(), language: "en".into(), speed: 1.0, ..Default::default() });
        let t = Instant::now();
        while *lock(&v.speak_state) == Load::Loading && t.elapsed() < Duration::from_secs(10) {
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(*lock(&v.speak_state), Load::Ready(SPEAK_ORDER[0].into()), "not read at the start");
        assert!(marks.exists());
        assert!(v.check().is_err());
        assert_eq!(*lock(&named), ["bad", SPEAK_ORDER[0]]);
        assert!(!marks.exists());
        let _ = std::fs::remove_dir_all(models);
    }

    /// 26 Dec: the first model on disk was loaded, then loaded again when the same one turned out to be the chosen one.
    #[test]
    fn the_same_ear_found_and_then_chosen_loads_once() {
        let models = tmp("same-ear");
        std::fs::create_dir_all(models.join(HEAR_ORDER[2])).unwrap();
        std::fs::write(models.join(HEAR_ORDER[2]).join("tokens.txt"), "").unwrap();
        let (v, opened, _) = opening();
        settle(&v, Cfg { models: models.clone(), ..Default::default() });
        settle(&v, Cfg { models, hear: Some(HEAR_ORDER[2].into()), ..Default::default() });
        // Read at its first use.
        lock(&v.ears).clone().unwrap().with(|_| ()).unwrap();
        let opened = lock(&opened).clone();
        assert_eq!(opened.len(), 1, "{opened:?}");
    }
}
