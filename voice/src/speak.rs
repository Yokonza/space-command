//! Speaking: text to speech, sentence by sentence while the reply still arrives, stoppable at once.
use crate::audio::{Player, QUIET};
use sherpa_onnx as so;
use std::collections::HashMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{
    AtomicBool, AtomicU32, AtomicU64,
    Ordering::{Acquire, Relaxed, Release},
};
use std::sync::{Arc, Mutex, mpsc};
use std::time::Duration;

/// One voice engine.
pub trait Speak: Send {
    /// Makes speech for `text`, handing mono chunks and their sample rate to `out` as they are ready.
    /// `out` returns false when the speech was stopped; the engine then ends early.
    fn speak(&mut self, text: &str, out: &mut dyn FnMut(&[f32], u32) -> bool) -> Result<(), String>;
}

/// Piper/VITS, Kokoro, Matcha or Kitten through sherpa-onnx, from a model folder.
pub struct Sherpa {
    tts: so::OfflineTts,
    config: so::GenerationConfig,
    /// Words the lexicon knows (Kokoro). Without eSpeak, sherpa-onnx skips any other word.
    known: Known,
}

/// Each word a list knows and its last sound, which decides how a regular ending sounds.
type Known = HashMap<String, char>;

/// Words Kokoro's lists leave out, in its own symbols. The first six are the sounds of regular endings: "opened" is said
/// as "open" and one of them (`ending`), because the lists have no "opened", "copied", "renamed" or "apps".
const EXTRA: &str = "zqs s
zqz z
zqiz ᵻ z
zqt t
zqd d
zqid ᵻ d
spotify s p ˈ ɑ ɾ ə f ˌ I
whatsapp w ˈ ʌ t s ˌ æ p
wifi w ˈ I f ˌ I
usb j ˌ u ˌ ɛ s b ˈ i
hdmi ˌ A ʧ d ˌ i ˌ ɛ m ˈ I
tiktok t ˈ ɪ k t ˌ ɑ k
powershell p ˈ W ə ɹ ʃ ˌ ɛ l
wikipedia w ˌ ɪ k ə p ˈ i d i ə
pinterest p ˈ ɪ n t ɹ ə s t
canva k ˈ æ n v ə
uber ˈ u b ə ɹ
";

impl Sherpa {
    /// `voice` is the speaker number (Kokoro has many; Piper has one). `speed` 1.0 is normal.
    /// Any voice family `family::detect` knows: Piper/VITS, Kokoro, Matcha, Kitten.
    pub fn open(dir: &Path, voice: i32, speed: f32) -> Result<Self, String> {
        use crate::family::Family;
        let m = crate::family::detect(dir)
            .filter(|m| m.kind == "speak")
            .ok_or_else(|| format!("No voice model I know is in {}.", dir.display()))?;
        if let Some(why) = m.why {
            return Err(why);
        }
        let dir = m.files[0].parent().unwrap_or(dir);
        let path = |p: &PathBuf| Some(p.to_string_lossy().into_owned());
        let file = |n: &str| dir.join(n).exists().then(|| dir.join(n).to_string_lossy().into_owned());
        let mut known = Known::new();
        let mut c = so::OfflineTtsConfig { max_num_sentences: 1, silence_scale: 0.2, ..Default::default() };
        c.model.num_threads = crate::hear::threads();
        match m.family {
            Family::Kokoro => {
                let k = &mut c.model.kokoro;
                (k.model, k.voices, k.tokens) = (path(&m.files[0]), path(&m.files[1]), path(&m.files[2]));
                k.dict_dir = file("dict");
                // US English first; the British list fills its gaps ("minutes" is only there).
                let mut lex: Vec<String> = ["lexicon-us-en.txt", "lexicon-gb-en.txt"].into_iter().filter_map(file).collect();
                if !lex.is_empty() {
                    lex.extend(extra_list());
                }
                for l in &lex {
                    learn(&mut known, l)?;
                }
                // Older English-only Kokoro (v0.19) has eSpeak's sounds and no list of its own.
                k.lexicon = Some(if lex.is_empty() { ipa_lexicon(dir, &mut known)? } else { lex.join(",") });
                k.length_scale = 1.0;
            }
            Family::Kitten => {
                let k = &mut c.model.kitten;
                (k.model, k.voices, k.tokens) = (path(&m.files[0]), path(&m.files[1]), path(&m.files[2]));
                k.lexicon = Some(ipa_lexicon(dir, &mut known)?);
                k.length_scale = 1.0;
            }
            Family::Matcha => {
                let k = &mut c.model.matcha;
                (k.acoustic_model, k.vocoder, k.tokens) = (path(&m.files[0]), path(&m.files[1]), path(&m.files[2]));
                k.lexicon = Some(ipa_lexicon(dir, &mut known)?);
                k.noise_scale = 0.667;
                k.length_scale = 1.0;
            }
            _ => {
                let v = &mut c.model.vits;
                (v.model, v.tokens) = (path(&m.files[0]), path(&m.files[1]));
                v.lexicon = Some(ipa_lexicon(dir, &mut known)?);
                v.noise_scale = 0.667;
                v.noise_scale_w = 0.8;
                v.length_scale = 1.0;
            }
        }
        let tts = so::OfflineTts::create(&c).ok_or_else(|| format!("Cannot load the voice in {}", dir.display()))?;
        let config = so::GenerationConfig { sid: voice, speed, ..Default::default() };
        Ok(Self { tts, config, known })
    }
}

/// Opens any voice model folder `family::detect` knows.
pub fn open_dir(dir: &Path, speed: f32) -> Result<Box<dyn Speak>, String> {
    Ok(Box::new(Sherpa::open(dir, 0, speed)?))
}

/// The app's models folder. Word lists are looked for there too, and one made for a voice outside it is kept there:
/// the person's own folder is never written to.
static MODELS: Mutex<Option<PathBuf>> = Mutex::new(None);

pub fn set_models(dir: &Path) {
    *MODELS.lock().unwrap_or_else(|e| e.into_inner()) = Some(dir.to_path_buf());
}

fn models() -> Option<PathBuf> {
    MODELS.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

/// `dir`'s eSpeak-style word list (Piper, Matcha, Kitten), made from Kokoro's when missing; its words go to `known`.
fn ipa_lexicon(dir: &Path, known: &mut Known) -> Result<String, String> {
    let mut lex = dir.join("lexicon.txt");
    if !lex.exists() {
        if let Some(m) = models().filter(|m| !dir.starts_with(m)) {
            lex = m.join("own-voices-lexicon.txt");
        }
        if !lex.exists() {
            piper_lexicon(dir, &lex)?;
        }
    }
    let said = lex.to_string_lossy().into_owned();
    learn(known, &said)?;
    // A list we made before it had the endings is made again. A list that came with the voice stays as it is.
    if !known.contains_key("zqd") && models().is_some_and(|m| lex.starts_with(m)) && piper_lexicon(dir, &lex).is_ok() {
        learn(known, &said)?;
    }
    Ok(said)
}

/// `EXTRA` as a list of its own in the models folder, for a voice that reads several lists (Kokoro).
fn extra_list() -> Option<String> {
    let p = models()?.join("own-words.txt");
    std::fs::write(&p, EXTRA).ok()?;
    Some(p.to_string_lossy().into_owned())
}

impl Speak for Sherpa {
    fn speak(&mut self, text: &str, out: &mut dyn FnMut(&[f32], u32) -> bool) -> Result<(), String> {
        let mut said = if self.known.is_empty() { text.to_string() } else { known_words(&unquoted(text), &self.known) };
        // With no closing mark Kokoro swallows the last word ("lives in" -> "live"); a comma keeps it
        // and keeps the voice up for the words that follow.
        if !said.trim_end().ends_with(|c: char| c.is_ascii_punctuation()) {
            said.push(',');
        }
        let a = self
            .tts
            .generate_with_config(&said, &self.config, None::<fn(&[f32], f32) -> bool>)
            .ok_or("The voice could not speak that.")?;
        out(trim(a.samples(), a.sample_rate() as u32, text), a.sample_rate() as u32);
        Ok(())
    }
}

fn learn(known: &mut Known, lexicon: &str) -> Result<(), String> {
    let t = std::fs::read_to_string(lexicon).map_err(|e| format!("Cannot read {lexicon}: {e}"))?;
    known.extend(t.lines().filter_map(|l| {
        let mut w = l.split_whitespace();
        Some((w.next()?.to_lowercase(), w.last()?.chars().last()?))
    }));
    Ok(())
}

/// Kokoro's English word list near `dir`: in Piper's own download (`<models>/<id>/lexicon-us-en.txt`),
/// or in Kokoro's folder (`<models>/voice/<kokoro>`, `<models>/<id>/<kokoro>`).
pub(crate) fn lexicon_source(dir: &Path) -> Option<PathBuf> {
    let below = |d: &Path| -> Vec<PathBuf> { std::fs::read_dir(d).into_iter().flatten().flatten().map(|e| e.path()).collect() };
    dir.ancestors()
        .skip(1)
        .take(2)
        .map(Path::to_path_buf)
        .chain(models())
        .flat_map(|d| below(&d))
        .flat_map(|d| std::iter::once(d.clone()).chain(below(&d)))
        .map(|d| d.join("lexicon-us-en.txt"))
        .find(|p| p.exists())
}

/// sherpa-onnx 2 dropped eSpeak (GPL), so a Piper voice needs a word list with its sounds. We make
/// one from Kokoro's English lexicon (Apache 2.0), spelling out Kokoro's short symbols in the IPA
/// that Piper knows. Piper's own download carries that 6 MB list, so Kokoro (365 MB) is not needed.
pub fn piper_lexicon(dir: &Path, to: &Path) -> Result<(), String> {
    let src = lexicon_source(dir).ok_or("This Piper voice is missing its word list. Download the voice again.")?;
    let t = std::fs::read_to_string(&src).map_err(|e| e.to_string())?;
    fn sounds(p: &str) -> &str {
        match p {
            "A" => "e ɪ",
            "I" => "a ɪ",
            "O" => "o ʊ",
            "W" => "a ʊ",
            "Y" => "ɔ ɪ",
            "ᵊ" => "ə",
            "ʤ" => "d ʒ",
            "ʧ" => "t ʃ",
            p => p,
        }
    }
    let out: String = EXTRA
        .lines()
        .chain(t.lines())
        .filter_map(|l| {
            let mut w = l.split_whitespace();
            let word = w.next()?;
            Some(format!("{word} || {}\n", w.map(sounds).collect::<Vec<_>>().join(" ")))
        })
        .collect();
    let tmp = to.with_extension("txt.part");
    std::fs::write(&tmp, out).and_then(|_| std::fs::rename(&tmp, to)).map_err(|e| format!("Cannot write the word list: {e}"))
}

/// Kokoro's word list splits text at spaces only: a quote mark or bracket stuck to a word ("Thank) made it unknown
/// and it was dropped. Those marks become spaces; curly apostrophes become straight ones ("don’t" is a known word).
fn unquoted(text: &str) -> String {
    text.chars()
        .map(|c| match c {
            '‘' | '’' => '\'',
            '"' | '“' | '”' | '«' | '»' | '(' | ')' | '[' | ']' | '{' | '}' => ' ',
            c => c,
        })
        .collect()
}

/// A regular form the list lacks as its stem and the sound of its ending: "opened" -> "open zqd", "apps" -> "app zqs".
fn ending(w: &str, known: &Known) -> Option<String> {
    if !known.contains_key("zqd") {
        return None;
    }
    let stem = |ends: &[(&str, &str)]| {
        ends.iter().find_map(|(end, back)| {
            let stem = format!("{}{back}", w.strip_suffix(end)?);
            let last = *known.get(&stem).filter(|_| stem.len() > 1)?;
            Some((stem, last))
        })
    };
    let hard = |c: char| "ptkfθ".contains(c);
    let hiss = |c: char| "szʃʒʧʤ".contains(c);
    let (stem, end) = match stem(&[("s", ""), ("'s", ""), ("es", ""), ("ies", "y")]) {
        Some((s, c)) => (
            s,
            if hiss(c) {
                "zqiz"
            } else if hard(c) {
                "zqs"
            } else {
                "zqz"
            },
        ),
        None => {
            let (s, c) = stem(&[("d", ""), ("ed", ""), ("ied", "y")])?;
            (
                s,
                if "td".contains(c) {
                    "zqid"
                } else if hard(c) || "sʃʧ".contains(c) {
                    "zqt"
                } else {
                    "zqd"
                },
            )
        }
    };
    Some(format!("{stem} {end}"))
}

/// Rewrites words the lexicon lacks: a regular form as stem and ending, any other as known pieces ("Lofi" -> "lo fi"),
/// so none is dropped.
fn known_words(text: &str, known: &Known) -> String {
    let mut out = String::new();
    let mut word = String::new();
    let flush = |w: &mut String, out: &mut String| {
        let lw = w.to_lowercase();
        if w.is_empty() || known.contains_key(&lw) {
            out.push_str(w);
        } else if let Some(said) = ending(&lw, known) {
            out.push_str(&said);
        } else {
            let mut rest = lw.as_str();
            let mut parts = Vec::new();
            while !rest.is_empty() {
                let n = (1..=rest.len()).rev().filter(|&n| rest.is_char_boundary(n)).find(|&n| known.contains_key(&rest[..n]));
                let n = n.unwrap_or_else(|| rest.chars().next().map_or(1, char::len_utf8));
                parts.push(&rest[..n]);
                rest = &rest[n..];
            }
            out.push_str(&parts.join(" "));
        }
        w.clear();
    };
    for c in text.chars() {
        if c.is_alphabetic() || c == '\'' {
            word.push(c);
        } else {
            flush(&mut word, &mut out);
            out.push(c);
        }
    }
    flush(&mut word, &mut out);
    out
}

/// Windows' own voices (WinRT), ready at once with nothing to download.
#[cfg(windows)]
pub struct Windows {
    synth: windows::Media::SpeechSynthesis::SpeechSynthesizer,
}

#[cfg(windows)]
// SAFETY: the synthesizer is an agile WinRT object; it is used from one thread at a time.
unsafe impl Send for Windows {}

#[cfg(windows)]
impl Windows {
    /// `voice` picks the first installed voice whose name contains it (any voice if `None`).
    pub fn open(voice: Option<&str>, speed: f32) -> Result<Self, String> {
        use windows::Media::SpeechSynthesis::SpeechSynthesizer;
        let e = |e: windows::core::Error| format!("Windows voice: {}", e.message());
        com();
        let synth = SpeechSynthesizer::new().map_err(e)?;
        if let Some(want) = voice {
            let v = SpeechSynthesizer::AllVoices()
                .map_err(e)?
                .into_iter()
                .find(|v| v.DisplayName().is_ok_and(|n| n.to_string_lossy().contains(want)))
                .ok_or_else(|| format!("No Windows voice called {want}."))?;
            synth.SetVoice(&v).map_err(e)?;
        }
        synth.Options().and_then(|o| o.SetSpeakingRate(speed as f64)).map_err(e)?;
        Ok(Self { synth })
    }

    /// A voice that reads the language `lang` ("de"): the one whose name contains `name`, else the one chosen in Windows,
    /// else any. None: Windows has no voice for it.
    pub fn reading(lang: &str, name: &str, speed: f32) -> Option<Self> {
        use windows::Media::SpeechSynthesis::SpeechSynthesizer;
        com();
        let fits = |tag: String| tag.split('-').next().is_some_and(|l| l.eq_ignore_ascii_case(lang));
        let mut all: Vec<_> = SpeechSynthesizer::AllVoices().ok()?.into_iter().collect();
        all.retain(|v| v.Language().is_ok_and(|l| fits(l.to_string_lossy())));
        let usual = SpeechSynthesizer::DefaultVoice().and_then(|v| v.Id()).ok();
        let named = |v: &&windows::Media::SpeechSynthesis::VoiceInformation| {
            !name.is_empty() && v.DisplayName().is_ok_and(|n| n.to_string_lossy().contains(name))
        };
        let v = all.iter().find(named).or_else(|| all.iter().find(|v| v.Id().ok() == usual)).or(all.first())?;
        let synth = SpeechSynthesizer::new().ok()?;
        synth.SetVoice(v).ok()?;
        synth.Options().and_then(|o| o.SetSpeakingRate(speed as f64)).ok()?;
        Some(Self { synth })
    }

    /// Names of the installed voices.
    pub fn voices() -> Vec<String> {
        com();
        windows::Media::SpeechSynthesis::SpeechSynthesizer::AllVoices()
            .map(|vs| vs.into_iter().filter_map(|v| v.DisplayName().ok().map(|n| n.to_string_lossy())).collect())
            .unwrap_or_default()
    }
}

#[cfg(windows)]
fn com() {
    use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoIncrementMTAUsage, CoInitializeEx};
    // The shared apartment lives as long as the process (r32c): the `windows` crate keeps the speech factory it made
    // there, and when the last thread in it ended (a tokio worker, a test thread) the next use of it crashed.
    static KEEP: std::sync::Once = std::sync::Once::new();
    // SAFETY: plain COM calls; the cookie is never released, on purpose.
    KEEP.call_once(|| drop(unsafe { CoIncrementMTAUsage() }));
    // SAFETY: joining the multithreaded apartment; a repeat call is harmless.
    let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
}

#[cfg(windows)]
impl Speak for Windows {
    fn speak(&mut self, text: &str, out: &mut dyn FnMut(&[f32], u32) -> bool) -> Result<(), String> {
        use windows::Storage::Streams::DataReader;
        let e = |e: windows::core::Error| format!("Windows voice: {}", e.message());
        com();
        let stream = self.synth.SynthesizeTextToStreamAsync(&windows::core::HSTRING::from(text)).map_err(e)?.join().map_err(e)?;
        let size = stream.Size().map_err(e)? as u32;
        let reader = DataReader::CreateDataReader(&stream.GetInputStreamAt(0).map_err(e)?).map_err(e)?;
        reader.LoadAsync(size).map_err(e)?.join().map_err(e)?;
        let mut wav = vec![0u8; size as usize];
        reader.ReadBytes(&mut wav).map_err(e)?;
        let r = hound::WavReader::new(std::io::Cursor::new(wav)).map_err(|e| format!("Windows voice: {e}"))?;
        let rate = crate::audio::RATE;
        let samples = crate::audio::wav_samples(r)?;
        out(trim(&samples, rate, text), rate);
        Ok(())
    }
}

/// An online voice, streamed: the first sound plays while the rest is still being made.
/// ElevenLabs, OpenAI and Deepgram send raw 16-bit PCM; Groq sends WAV, whose header is skipped.
pub struct Online {
    name: &'static str,
    url: String,
    auth: (&'static str, String),
    /// The JSON body; the text goes in under `field`.
    body: serde_json::Value,
    field: &'static str,
    wav: bool,
    /// The most characters one request may carry.
    max: usize,
    http: reqwest::blocking::Client,
}

impl Online {
    /// `service` is the connection id; `voice` empty means the service's own default voice.
    pub fn new(service: &str, key: &str, voice: &str) -> Result<Self, String> {
        use serde_json::json;
        let v = |d: &'static str| if voice.is_empty() { d.to_string() } else { voice.to_string() };
        let bearer = ("authorization", format!("Bearer {key}"));
        let (name, url, auth, body, field, wav, max) = match service {
            // "Rachel", one of ElevenLabs' own stock voices.
            "elevenlabs" => (
                "ElevenLabs",
                format!(
                    "https://api.elevenlabs.io/v1/text-to-speech/{}/stream?output_format=pcm_24000",
                    v("21m00Tcm4TlvDzEMPAKF")
                ),
                ("xi-api-key", key.to_string()),
                json!({ "model_id": "eleven_flash_v2_5" }),
                "text",
                false,
                5000,
            ),
            // PCM here is 24 kHz 16-bit little-endian, sent in chunks as it is made.
            "openai-voice" => (
                "OpenAI",
                "https://api.openai.com/v1/audio/speech".into(),
                bearer,
                json!({ "model": "gpt-4o-mini-tts", "voice": v("marin"), "response_format": "pcm" }),
                "input",
                false,
                4096,
            ),
            "deepgram" => (
                "Deepgram",
                format!(
                    "https://api.deepgram.com/v1/speak?model={}&encoding=linear16&sample_rate=24000&container=none",
                    v("aura-2-thalia-en")
                ),
                ("authorization", format!("Token {key}")),
                json!({}),
                "text",
                false,
                2000,
            ),
            // Orpheus answers only in WAV.
            "groq-whisper" => (
                "Groq",
                "https://api.groq.com/openai/v1/audio/speech".into(),
                bearer,
                json!({ "model": "canopylabs/orpheus-v1-english", "voice": v("troy"), "response_format": "wav", "sample_rate": 24000 }),
                "input",
                true,
                200,
            ),
            _ => return Err(format!("{service} cannot speak.")),
        };
        #[allow(deprecated)] // ring: no C build tools here for aws-lc
        let _ = rustls::crypto::ring::default_provider().install_default();
        let http = reqwest::blocking::Client::builder().timeout(Duration::from_secs(60)).build().expect("HTTP client");
        Ok(Self { name, url, auth, body, field, wav, max, http })
    }
}

/// Where the samples start in a WAV file, and their rate. None until the header has fully arrived.
fn wav_start(b: &[u8]) -> Option<(usize, u32)> {
    let mut rate = 24_000;
    let mut i = 12;
    while i + 8 <= b.len() {
        let size = u32::from_le_bytes(b[i + 4..i + 8].try_into().ok()?) as usize;
        match &b[i..i + 4] {
            b"data" => return Some((i + 8, rate)),
            b"fmt " => rate = u32::from_le_bytes(b.get(i + 12..i + 16)?.try_into().ok()?),
            _ => {}
        }
        i += 8 + size + size % 2;
    }
    None
}

/// Cuts text into pieces of at most `max` bytes, at spaces where it can.
fn pieces(text: &str, max: usize) -> Vec<&str> {
    let mut out = vec![];
    let mut rest = text.trim();
    while rest.len() > max {
        let mut end = max;
        while !rest.is_char_boundary(end) {
            end -= 1;
        }
        let cut = rest[..end].rfind(' ').filter(|&i| i > 0).unwrap_or(end);
        out.push(rest[..cut].trim());
        rest = rest[cut..].trim_start();
    }
    out.push(rest);
    out
}

impl Speak for Online {
    fn speak(&mut self, text: &str, out: &mut dyn FnMut(&[f32], u32) -> bool) -> Result<(), String> {
        let mut going = true;
        for p in pieces(text, self.max) {
            self.speak_one(p, &mut |s, r| {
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

impl Online {
    fn speak_one(&mut self, text: &str, out: &mut dyn FnMut(&[f32], u32) -> bool) -> Result<(), String> {
        let name = self.name;
        let mut body = self.body.clone();
        body[self.field] = text.into();
        // The key goes only in the header; errors carry the status, never the request.
        let mut r = self
            .http
            .post(&self.url)
            .header(self.auth.0, &self.auth.1)
            .json(&body)
            .send()
            .map_err(|e| format!("{name}: {}", e.without_url()))?;
        if !r.status().is_success() {
            return Err(format!("{name} said {}.", r.status()));
        }
        let mut rate = 24_000;
        let mut head = self.wav.then(Vec::new);
        let mut buf = vec![0u8; 4800];
        let mut odd: Option<u8> = None;
        loop {
            let n = r.read(&mut buf).map_err(|e| format!("{name}: {e}"))?;
            if n == 0 {
                return Ok(());
            }
            let mut bytes: Vec<u8> = odd.take().into_iter().chain(buf[..n].iter().copied()).collect();
            if let Some(h) = &mut head {
                h.extend_from_slice(&bytes);
                let Some((at, r)) = wav_start(h) else { continue };
                rate = r;
                bytes = h.split_off(at);
                head = None;
            }
            if bytes.len() % 2 == 1 {
                odd = bytes.pop();
            }
            let s: Vec<f32> = bytes.chunks(2).map(|b| i16::from_le_bytes([b[0], b[1]]) as f32 / 32768.0).collect();
            if !out(&s, rate) {
                return Ok(());
            }
        }
    }
}

/// Cuts the silence an engine puts around speech down to a short lead-in and a natural pause, so
/// the first sound comes sooner and chunks play back to back. Speech itself is never cut.
fn trim<'a>(s: &'a [f32], rate: u32, text: &str) -> &'a [f32] {
    let pause = match text.trim_end().chars().last() {
        Some('.' | '!' | '?' | ';' | ':') => 0.25,
        Some(',') => 0.1,
        _ => 0.02, // cut early inside a clause: the next words follow at once
    };
    let Some(a) = s.iter().position(|x| x.abs() > QUIET) else { return &[] };
    let b = s.iter().rposition(|x| x.abs() > QUIET).unwrap_or(a);
    let keep = |secs: f32| (secs * rate as f32) as usize;
    &s[a.saturating_sub(keep(0.03))..(b + 1 + keep(pause)).min(s.len())]
}

/// Where the first clause of a reply ends: the first comma or full stop with at least three words
/// before it, or after six words when at least three more follow (or may still come), so speech
/// starts before a long first sentence is made.
fn first_clause(buf: &str, all: bool) -> Option<usize> {
    let mut words = 0;
    for (i, _) in buf.char_indices().filter(|&(i, c)| c.is_whitespace() && i > 0 && !buf[..i].ends_with(char::is_whitespace)) {
        words += 1;
        if words >= 3 && buf[..i].ends_with([',', '.', '!', '?', ';']) {
            return Some(i);
        }
        if words == 6 {
            let rest: Vec<&str> = buf[i..].split_whitespace().collect();
            let end = rest.iter().position(|w| w.ends_with(['.', '!', '?', ';']));
            let n = end.map_or(rest.len(), |e| e + 1);
            return (n >= 3 || end.is_none() && !all).then_some(i);
        }
    }
    None
}

/// Cuts finished sentences off the front of `buf`. With `all`, the rest is a sentence too.
/// While `first` is set, the first piece is cut early (see `first_clause`), and `first` is cleared.
pub fn sentences(buf: &mut String, all: bool, first: &mut bool) -> Vec<String> {
    let mut out = Vec::new();
    loop {
        let early = if *first { first_clause(buf, all) } else { None };
        let cut = early.or_else(|| {
            buf.char_indices().zip(buf.chars().skip(1).chain([' '])).find_map(|((i, c), next)| {
                let end = matches!(c, '.' | '!' | '?' | ';' | '\n') && next.is_whitespace();
                (end && (all || i + c.len_utf8() < buf.len())).then_some(i + c.len_utf8())
            })
        });
        // Very long text with no full stop is cut at a comma, so speech starts early.
        let cut = cut.or_else(|| {
            if buf.len() <= 160 {
                return None;
            }
            let mut end = 120;
            while !buf.is_char_boundary(end) {
                end -= 1;
            }
            buf[..end].rfind([',', ' ']).map(|i| i + 1)
        });
        let Some(i) = cut else { break };
        *first = false;
        let s: String = buf.drain(..i).collect();
        if !s.trim().is_empty() {
            out.push(s.trim().to_string());
        }
    }
    if all && !buf.trim().is_empty() {
        out.push(buf.trim().to_string());
        *first = false;
    }
    if all {
        buf.clear();
    }
    out
}

enum Msg {
    Text(u64, String),
    End(u64),
}

/// Speaks a reply as it streams in. One per app; keeps the voice loaded and the speakers open.
pub struct Speaker {
    tx: mpsc::Sender<Msg>,
    turn: Arc<AtomicU64>,
    player: Arc<Player>,
    busy: Arc<AtomicBool>,
    speaking: Arc<AtomicBool>,
    volume: Arc<AtomicU32>,
    alive: Arc<AtomicBool>,
    error: Arc<Mutex<Option<String>>>,
    /// Watches the loudness; parked while nothing is said.
    meter: std::thread::Thread,
}

impl Speaker {
    /// `on_level` gets the loudness of the speech being played, 0..1, 30 times a second while it plays
    /// (and one 0 when it ends), so the character can move with the real voice.
    pub fn new(engine: Box<dyn Speak>, on_level: impl Fn(f32) + Send + 'static) -> Result<Self, String> {
        Ok(Self::on(Player::open()?, engine, on_level))
    }

    fn on(player: Player, mut engine: Box<dyn Speak>, on_level: impl Fn(f32) + Send + 'static) -> Self {
        let player = Arc::new(player);
        let (tx, rx) = mpsc::channel::<Msg>();
        let turn = Arc::new(AtomicU64::new(0));
        let busy = Arc::new(AtomicBool::new(false));
        let speaking = Arc::new(AtomicBool::new(false));
        let volume = Arc::new(AtomicU32::new(1f32.to_bits()));
        let alive = Arc::new(AtomicBool::new(true));
        let error = Arc::new(Mutex::new(None));
        let (p, b, s, a, er) = (player.clone(), busy.clone(), speaking.clone(), alive.clone(), error.clone());
        let meter = std::thread::spawn(move || {
            while a.load(Relaxed) {
                if p.stuck(Duration::from_secs(3)) {
                    p.give_up("The speakers stopped playing.");
                    *er.lock().unwrap_or_else(|p| p.into_inner()) = Some("The speakers stopped playing.".into());
                }
                // In this order: a maker that is done has its sound in the queue, so none is missed before the rest.
                let making = b.load(Acquire);
                let playing = p.pending() > 0.0;
                // The speakers failed after all of the sentence was handed to them.
                if s.load(Relaxed)
                    && let Some(why) = p.fault()
                {
                    *er.lock().unwrap_or_else(|p| p.into_inner()) = Some(why);
                }
                if playing {
                    on_level(p.level());
                } else if s.load(Relaxed) && !making {
                    on_level(0.0);
                }
                s.store(playing || making, Relaxed);
                if playing || making {
                    std::thread::sleep(Duration::from_millis(33));
                } else {
                    std::thread::park(); // until the maker starts on a sentence, or the speaker goes
                }
            }
        });
        let (meter, wake) = (meter.thread().clone(), meter.thread().clone());
        let (p, t, b, v, er) = (player.clone(), turn.clone(), busy.clone(), volume.clone(), error.clone());
        std::thread::spawn(move || {
            let (mut buf, mut cur, mut first) = (String::new(), 0, true);
            for m in rx {
                let (id, text, all) = match m {
                    Msg::Text(id, s) => (id, s, false),
                    Msg::End(id) => (id, String::new(), true),
                };
                // A new reply, or one that was stopped: nothing of the old one may be said.
                if id != cur {
                    buf.clear();
                    cur = id;
                    first = true;
                }
                if id != t.load(Relaxed) {
                    continue;
                }
                buf.push_str(&text);
                for s in sentences(&mut buf, all, &mut first) {
                    b.store(true, Relaxed);
                    wake.unpark();
                    p.wake();
                    let mut fault = None;
                    let r = engine.speak(&s, &mut |chunk, rate| {
                        // Bounded: wait while two seconds are already queued.
                        while p.pending() > 2.0 && id == t.load(Relaxed) && p.fault().is_none() {
                            std::thread::sleep(Duration::from_millis(20));
                        }
                        let vol = f32::from_bits(v.load(Relaxed));
                        let c: Vec<f32> = chunk.iter().map(|x| x * vol).collect();
                        // The turn is checked under the queue lock, so after `stop` no old sample gets in.
                        p.play_if(&c, rate, || id == t.load(Relaxed)).unwrap_or_else(|e| {
                            fault = Some(e);
                            false
                        })
                    });
                    b.store(false, Release);
                    if let Some(e) = fault.or(r.err()) {
                        *er.lock().unwrap_or_else(|p| p.into_inner()) = Some(e);
                        break;
                    }
                    if id != t.load(Relaxed) {
                        break;
                    }
                }
            }
        });
        Self { tx, turn, player, busy, speaking, volume, alive, error, meter }
    }

    /// When the speakers played the first sound of this reply (see `Player::first_sound`).
    pub fn first_sound(&self) -> Option<std::time::Instant> {
        self.player.first_sound()
    }

    /// Starts a new reply, dropping anything still unsaid from the last one.
    pub fn begin(&self) {
        self.stop();
    }

    /// More text of the current reply, as it arrives.
    pub fn say(&self, text: &str) {
        let _ = self.tx.send(Msg::Text(self.turn.load(Relaxed), text.into()));
    }

    /// The reply is complete: speak what is left.
    pub fn end(&self) {
        let _ = self.tx.send(Msg::End(self.turn.load(Relaxed)));
    }

    /// Silence now: the person talked or pressed stop. Takes effect within one sound buffer.
    pub fn stop(&self) {
        self.turn.fetch_add(1, Relaxed);
        self.player.stop();
    }

    /// True while speaking or making speech. Give it to `listen` as `muted` in hands-free mode.
    pub fn speaking(&self) -> Arc<AtomicBool> {
        self.speaking.clone()
    }

    /// True while sound is still queued or being made (instant, unlike `speaking`).
    pub fn busy(&self) -> bool {
        self.busy.load(Relaxed) || self.player.pending() > 0.0
    }

    /// Why speech failed since the last call (dead speakers, a voice error), in plain words.
    pub fn error(&self) -> Option<String> {
        self.error.lock().unwrap_or_else(|p| p.into_inner()).take()
    }

    /// 0..1.
    pub fn set_volume(&self, v: f32) {
        self.volume.store(v.clamp(0.0, 1.0).to_bits(), Relaxed);
    }
}

impl Drop for Speaker {
    fn drop(&mut self) {
        self.stop();
        self.alive.store(false, Relaxed);
        self.meter.unpark();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_speaker_at_rest_wakes_for_the_next_sentence() {
        struct Tone;
        impl Speak for Tone {
            fn speak(&mut self, _: &str, out: &mut dyn FnMut(&[f32], u32) -> bool) -> Result<(), String> {
                out(&[0.5; 1600], 16_000);
                Ok(())
            }
        }
        let (tx, level) = mpsc::channel();
        let s = Speaker::on(Player::silent(16_000), Box::new(Tone), move |l| {
            let _ = tx.send(l);
        });
        let next = || level.recv_timeout(Duration::from_millis(500));
        for _ in 0..2 {
            assert!(next().is_err(), "it reports while nothing is said");
            s.say("Hello there.");
            s.end();
            assert!(next().is_ok() && next().is_ok(), "nobody woke it");
            assert!(s.speaking().load(Relaxed));
            s.stop();
            while next().is_ok() {}
            assert!(!s.speaking().load(Relaxed));
        }
    }

    #[test]
    fn long_text_is_cut_at_spaces_to_fit_one_request() {
        assert_eq!(pieces("one two three", 8), ["one two", "three"]);
        assert_eq!(pieces("short", 200), ["short"]);
        assert!(pieces(&"é".repeat(150), 200).iter().all(|p| p.len() <= 200));
    }

    #[test]
    fn wav_samples_start_after_every_header_chunk() {
        let mut w = b"RIFF\xff\xff\xff\xffWAVEfmt \x10\0\0\0\x01\0\x01\0\xc0\x5d\0\0".to_vec();
        w.extend([0; 8]);
        assert_eq!(wav_start(&w), None, "header not complete yet");
        w.extend(b"LIST\x03\0\0\0abc\0data\xff\xff\xff\xff\x01\x02");
        assert_eq!(wav_start(&w), Some((w.len() - 2, 24_000)));
    }

    #[test]
    fn a_quote_mark_stuck_to_a_word_does_not_drop_it() {
        let known: Known = ["thank", "you", "don't"].map(|w| (w.to_string(), 'x')).into();
        let said = known_words(&unquoted("Working on \"Thank you\" (don’t)"), &known);
        assert!(said.split_whitespace().any(|w| w == "Thank") && said.contains("don't"), "{said}");
    }

    #[test]
    fn unknown_words_become_known_pieces() {
        let known: Known = ["spot", "if", "y", "play", "on"].map(|w| (w.to_string(), 'x')).into();
        assert_eq!(known_words("Play on Spotify.", &known), "Play on spot if y.");
    }

    /// Kokoro's lists have no "opened", "copied" or "minutes". They were said as letters: "open E D Notepad".
    #[test]
    fn a_regular_ending_is_a_sound_and_never_letters() {
        let t = std::env::temp_dir().join(format!("sc-endings-{}", std::process::id()));
        std::fs::create_dir_all(t.join("voice")).unwrap();
        let list = "open ˈ O p ᵊ n\ncopy k ˈ ɑ p i\ndelete d ə l ˈ i t\nminute m ˈ ɪ n ə t\napp ˈ æ p\nwatch w ˈ ɑ ʧ\n\
                    page p ˈ A ʤ\nperson p ˈ ɜ ɹ s ᵊ n\nrename ɹ i n ˈ A m\nnotepad n ˈ O t p ˌ æ d\n";
        std::fs::write(t.join("voice").join("lexicon-us-en.txt"), list).unwrap();
        let lex = t.join("voice").join("lexicon.txt");
        piper_lexicon(&t.join("voice").join("piper"), &lex).unwrap();
        let mut known = Known::new();
        learn(&mut known, &lex.to_string_lossy()).unwrap();
        let _ = std::fs::remove_dir_all(&t);
        for (text, said) in [
            ("Opened Notepad.", "open zqd Notepad."),
            ("copied", "copy zqd"),
            ("deleted", "delete zqid"),
            ("renamed", "rename zqd"),
            ("minutes", "minute zqs"),
            ("apps", "app zqs"),
            ("watched", "watch zqt"),
            ("pages", "page zqiz"),
            ("person's", "person zqz"),
            ("Spotify", "Spotify"),
        ] {
            assert_eq!(known_words(text, &known), said, "{text}");
        }
    }

    #[test]
    fn sentences_wait_for_the_end_of_each_one() {
        let mut b = String::from("Opening Notepad. Now I type");
        assert_eq!(sentences(&mut b, false, &mut false), ["Opening Notepad."]);
        assert_eq!(b, " Now I type");
        b.push_str(" hello. Done");
        assert_eq!(sentences(&mut b, false, &mut false), ["Now I type hello."]);
        assert_eq!(sentences(&mut b, true, &mut false), ["Done"]);
        assert!(b.is_empty());
    }

    #[test]
    fn numbers_and_names_with_dots_stay_whole() {
        let mut b = String::from("Version 2.5 is ready.");
        assert!(sentences(&mut b, false, &mut false).is_empty(), "the last full stop may still be followed by more");
        assert_eq!(sentences(&mut b, true, &mut false), ["Version 2.5 is ready."]);
    }

    #[test]
    fn long_text_without_a_full_stop_is_cut_early() {
        let mut b = "word, ".repeat(40);
        let first = sentences(&mut b, false, &mut false);
        assert!(!first.is_empty() && first[0].len() <= 120);
    }

    #[test]
    fn a_long_unicode_reply_does_not_cut_inside_a_character() {
        let text = format!("{}é", "a".repeat(119)).repeat(2);
        let mut b = text.clone();
        let out = sentences(&mut b, true, &mut false);
        assert_eq!(out, [text]);
        assert!(b.is_empty());
    }

    #[test]
    fn the_first_clause_of_a_reply_is_cut_early() {
        let first = |t: &str, all: bool| {
            let mut b = t.to_string();
            let mut f = true;
            let out = sentences(&mut b, all, &mut f);
            (out, b, f)
        };
        // Six words, more coming: speak them now.
        let (out, rest, f) = first("I can open Notepad and type hello world for you", false);
        assert_eq!((out, rest.as_str(), f), (vec!["I can open Notepad and type".to_string()], " hello world for you", false));
        // A comma after three words or more.
        assert_eq!(first("Water boils at sea level, at one hundred degrees", false).0, ["Water boils at sea level,"]);
        // Too short to stand alone, or a tail too short to say alone: whole sentence.
        assert_eq!(first("Sure, I will open it now. Then", false).0, ["Sure, I will open it now."]);
        assert_eq!(first("I can open Notepad and type hello.", true).0, ["I can open Notepad and type hello."]);
        assert_eq!(first("I have not saved anything yet.", true).0, ["I have not saved anything yet."]);
        // Only the first piece of a reply is cut early.
        let mut b = String::from("One two three four five six seven eight nine. A b c d e f g h");
        assert_eq!(sentences(&mut b, false, &mut false), ["One two three four five six seven eight nine."]);
    }

    #[test]
    fn silence_around_speech_is_cut_to_a_short_lead_in_and_a_pause() {
        let mut s = vec![0.0; 200];
        s.extend([0.5, 0.001, 0.5]);
        s.extend(vec![0.002; 800]);
        let t = trim(&s, 1000, "Hello.");
        assert_eq!((t.len(), t[30]), (30 + 3 + 250, 0.5));
        assert_eq!(trim(&s, 1000, "Hello,").len(), 30 + 3 + 100);
        assert_eq!(trim(&s, 1000, "Hello and").len(), 30 + 3 + 20, "a cut inside a clause gets no pause");
        assert!(trim(&[0.0; 50], 1000, "...").is_empty());
    }

    #[test]
    fn piper_finds_kokoros_word_list_as_the_app_unpacks_downloads() {
        // The app unpacks each download into <models>/<id>/<archive folder>.
        let m = std::env::temp_dir().join(format!("sc-piper-lex-{}", std::process::id()));
        let kokoro = m.join("kokoro-multi-lang-v1_1").join("kokoro-multi-lang-v1_1");
        let piper = m.join("piper-lessac-medium").join("vits-piper-en_US-lessac-medium");
        std::fs::create_dir_all(&kokoro).unwrap();
        std::fs::create_dir_all(&piper).unwrap();
        std::fs::write(kokoro.join("lexicon-us-en.txt"), "hello h ə l O\n").unwrap();
        let r = piper_lexicon(&piper, &piper.join("lexicon.txt"));
        let lex = std::fs::read_to_string(piper.join("lexicon.txt")).unwrap_or_default();
        let _ = std::fs::remove_dir_all(&m);
        assert_eq!(r, Ok(()));
        assert!(lex.ends_with("\nhello || h ə l o ʊ\n") && lex.starts_with("zqs || s\n"), "{lex}");
    }

    /// The person's own voice on another drive uses the word list of a voice the app has, and nothing is written there.
    #[test]
    fn an_own_voice_far_away_gets_its_word_list_and_its_folder_stays_as_it_was() {
        let t = std::env::temp_dir().join(format!("sc-own-lex-{}", std::process::id()));
        let (models, own) = (t.join("app").join("models"), t.join("far").join("a").join("b").join("my-voice"));
        std::fs::create_dir_all(models.join("piper-lessac-medium")).unwrap();
        std::fs::create_dir_all(&own).unwrap();
        std::fs::write(models.join("piper-lessac-medium").join("lexicon-us-en.txt"), "hello h ə l O\n").unwrap();
        assert_eq!(lexicon_source(&own), None);
        set_models(&models);
        let mut known = Known::new();
        let r = ipa_lexicon(&own, &mut known);
        let left = std::fs::read_dir(&own).unwrap().count();
        *MODELS.lock().unwrap() = None;
        let _ = std::fs::remove_dir_all(&t);
        assert!(r.as_ref().is_ok_and(|l| Path::new(l).starts_with(&models)), "{r:?}");
        assert!(known.contains_key("hello"));
        assert_eq!(left, 0, "the person's folder was changed");
    }

    #[test]
    #[cfg(windows)]
    fn windows_reads_a_language_only_with_a_voice_for_it() {
        assert!(Windows::reading("xx", "", 1.0).is_none());
        // Whatever is installed here reads its own language.
        let v = windows::Media::SpeechSynthesis::SpeechSynthesizer::DefaultVoice().unwrap();
        let tag = v.Language().unwrap().to_string_lossy();
        let mut w = Windows::reading(tag.split('-').next().unwrap(), "", 1.0).expect("a voice");
        assert_eq!(w.synth.Voice().unwrap().Id().unwrap(), v.Id().unwrap());
        let mut n = 0;
        w.speak("Hello.", &mut |s, _| {
            n += s.len();
            true
        })
        .unwrap();
        assert!(n > 0);
    }
}
