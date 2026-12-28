//! Wake word: a small keyword spotter (sherpa-onnx KWS, zipformer 3.3M, Apache 2.0) listens on this PC for
//! "Hey Space Command" while the setting is on. Nothing leaves the PC while it waits; only after the phrase does a
//! normal turn start, exactly as the talk key does, and end on silence (`EndOfTurn`).
use crate::audio::{RATE, Source};
use sherpa_onnx as so;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Arc, Mutex, mpsc};
use std::time::{Duration, Instant};

/// The model's id in the download catalog; its files unpack under `<models>/<MODEL_ID>/`.
pub const MODEL_ID: &str = "kws-gigaspeech-3.3m";

/// The folder with the model's `tokens.txt` and `bpe.model`, if it is downloaded.
pub fn model_dir(models: &Path) -> Option<PathBuf> {
    let root = models.join(MODEL_ID);
    let below = std::fs::read_dir(&root).into_iter().flatten().flatten().map(|e| e.path());
    std::iter::once(root.clone()).chain(below).find(|d| d.join("tokens.txt").exists() && d.join("bpe.model").exists())
}

/// Word pieces with their scores, read from the model's sentencepiece `bpe.model` (a protobuf).
pub struct Pieces(HashMap<String, f32>);

impl Pieces {
    pub fn read(bpe_model: &Path) -> Result<Self, String> {
        let b = std::fs::read(bpe_model).map_err(|e| format!("Cannot read {}: {e}", bpe_model.display()))?;
        Self::parse(&b).ok_or_else(|| format!("{} is damaged. Download the wake word model again.", bpe_model.display()))
    }

    fn parse(b: &[u8]) -> Option<Self> {
        fn varint(b: &[u8], i: &mut usize) -> Option<u64> {
            let mut v = 0u64;
            for shift in (0..64).step_by(7) {
                let x = *b.get(*i)?;
                *i += 1;
                v |= u64::from(x & 0x7f) << shift;
                if x & 0x80 == 0 {
                    return Some(v);
                }
            }
            None
        }
        // Each field: (number, wire type, bytes for length-delimited, value otherwise).
        fn fields(b: &[u8]) -> Option<Vec<(u64, &[u8], u64)>> {
            let (mut i, mut out) = (0, vec![]);
            while i < b.len() {
                let key = varint(b, &mut i)?;
                let (n, v) = match key & 7 {
                    0 => (&b[0..0], varint(b, &mut i)?),
                    1 => (b.get(i..i + 8).inspect(|_| i += 8)?, 0),
                    2 => {
                        let len = varint(b, &mut i)? as usize;
                        (b.get(i..i + len).inspect(|_| i += len)?, 0)
                    }
                    5 => (b.get(i..i + 4).inspect(|_| i += 4)?, 0),
                    _ => return None,
                };
                out.push((key >> 3, n, v));
            }
            Some(out)
        }
        let mut map = HashMap::new();
        for (n, piece, _) in fields(b)? {
            if n != 1 {
                continue; // trainer and normalizer specs
            }
            let (mut text, mut score, mut kind) = (None, 0.0, 1);
            for (f, bytes, v) in fields(piece)? {
                match f {
                    1 => text = Some(String::from_utf8(bytes.to_vec()).ok()?),
                    2 => score = f32::from_le_bytes(bytes.try_into().ok()?),
                    3 => kind = v,
                    _ => {}
                }
            }
            // Normal and user-defined pieces; not <unk>, control or unused ones.
            if let (Some(t), 1 | 4) = (text, kind) {
                map.insert(t, score);
            }
        }
        (!map.is_empty()).then_some(Self(map))
    }

    /// The phrase as the model's pieces, the way sentencepiece cuts it (best total score, per word).
    /// `None` when a letter has no piece (the model knows English letters only).
    pub fn encode(&self, phrase: &str) -> Option<String> {
        let mut out = vec![];
        for word in phrase.split_whitespace() {
            let w: Vec<char> =
                format!("▁{}", word.to_uppercase()).chars().filter(|c| *c == '\'' || !c.is_ascii_punctuation()).collect();
            if w.len() == 1 {
                continue; // punctuation only: a lone "▁" would match every word (review #3)
            }
            // best[i]: the best score of a cut of w[..i], and where its last piece starts.
            let mut best: Vec<Option<(f32, usize)>> = vec![None; w.len() + 1];
            best[0] = Some((0.0, 0));
            for end in 1..=w.len() {
                for start in 0..end {
                    let (Some((s, _)), Some(p)) = (best[start], self.0.get(&w[start..end].iter().collect::<String>())) else {
                        continue;
                    };
                    if best[end].is_none_or(|(b, _)| s + p > b) {
                        best[end] = Some((s + p, start));
                    }
                }
            }
            best[w.len()]?;
            let (mut cut, mut end) = (vec![], w.len());
            while end > 0 {
                let start = best[end]?.1;
                cut.push(w[start..end].iter().collect::<String>());
                end = start;
            }
            out.extend(cut.into_iter().rev());
        }
        (!out.is_empty()).then(|| out.join(" "))
    }
}

/// How sure the spotter must be: higher hears fewer false alarms and misses more. Tuned on our test speech
/// (docs/BENCHMARK.md, "Wake word").
const THRESHOLD: f32 = 0.25;
const BOOST: f32 = 1.0;

/// The keyword spotter with its own stream. Feed it 16 kHz sound; it says which phrase it heard.
pub struct Spotter {
    kws: so::KeywordSpotter,
    stream: so::OnlineStream,
    phrases: Vec<String>,
    /// The last `KEEP` samples fed, and how many this stream has had: the spotter says a phrase about 0.45 s after
    /// it ends, so the words said after it are here, not lost (seen 19 Dec: "open paint" was gone).
    recent: std::collections::VecDeque<f32>,
    fed: usize,
}

const KEEP: usize = RATE as usize * 2;

impl Spotter {
    /// `dir` from `model_dir`. Phrases the model cannot spell are left out; none left is an error.
    pub fn open(dir: &Path, phrases: &[String]) -> Result<Self, String> {
        let pieces = Pieces::read(&dir.join("bpe.model"))?;
        let mut lines = vec![];
        let mut kept = vec![];
        for p in phrases {
            if let Some(t) = pieces.encode(p) {
                lines.push(format!("{t} :{BOOST} #{THRESHOLD} @{}", kept.len()));
                kept.push(p.clone());
            }
        }
        if kept.is_empty() {
            return Err("The wake word needs a phrase in English letters, like Hey Space Command.".into());
        }
        let file = |stem: &str| -> Result<String, String> {
            std::fs::read_dir(dir)
                .map_err(|e| e.to_string())?
                .flatten()
                .map(|e| e.path())
                .find(|p| {
                    p.file_name()
                        .is_some_and(|n| n.to_string_lossy().starts_with(stem) && n.to_string_lossy().ends_with(".int8.onnx"))
                })
                .map(|p| p.to_string_lossy().into_owned())
                .ok_or(format!("The wake word model has no {stem} file. Download it again."))
        };
        let mut c = so::KeywordSpotterConfig::default();
        c.model_config.transducer.encoder = Some(file("encoder")?);
        c.model_config.transducer.decoder = Some(file("decoder")?);
        c.model_config.transducer.joiner = Some(file("joiner")?);
        c.model_config.tokens = Some(dir.join("tokens.txt").to_string_lossy().into_owned());
        c.model_config.num_threads = 1;
        c.keywords_buf = Some(lines.join("\n"));
        let kws = so::KeywordSpotter::create(&c).ok_or("Cannot load the wake word model.")?;
        let stream = kws.create_stream();
        Ok(Self { kws, stream, phrases: kept, recent: Default::default(), fed: 0 })
    }

    /// The phrase heard in this block, if any, with the sound after it that was already fed.
    /// After a hit the stream starts over, so one phrase is one hit.
    pub fn feed(&mut self, samples: &[f32]) -> Option<(String, Vec<f32>)> {
        self.stream.accept_waveform(RATE as i32, samples);
        self.fed += samples.len();
        self.recent.extend(samples);
        let extra = self.recent.len().saturating_sub(KEEP);
        self.recent.drain(..extra);
        while self.kws.is_ready(&self.stream) {
            self.kws.decode(&self.stream);
            if let Some(r) = self.kws.get_result(&self.stream).filter(|r| !r.keyword.is_empty()) {
                // Times count from this stream's start. The cut is at the last word piece's time: a cut 0.1 s later
                // already lost the start of a quick "open" ("unpaint", 19 Dec).
                let end = (r.timestamps.last().copied().unwrap_or(0.0) * RATE as f32) as usize;
                let first = self.fed - self.recent.len();
                let after: Vec<f32> = self.recent.iter().skip(end.saturating_sub(first)).copied().collect();
                let hit = r.keyword.parse::<usize>().ok().and_then(|i| self.phrases.get(i).cloned());
                self.reset();
                return hit.map(|p| (p, after));
            }
        }
        None
    }

    /// Forget what was heard so far (after a turn: our own reply must not count).
    pub fn reset(&mut self) {
        self.stream = self.kws.create_stream();
        self.recent.clear();
        self.fed = 0;
    }
}

/// A turn that starts within this long after the phrase gets the sound from then on; later, it opens its own.
const UNCLAIMED: Duration = Duration::from_secs(3);

/// The sound after the phrase, from the wake word's microphone: the turn reads it instead of opening its own, so the
/// words said right after the phrase are not lost while a microphone opens (`claim`).
pub struct Tap {
    rx: mpsc::Receiver<Vec<f32>>,
    claimed: Arc<AtomicBool>,
}

impl Source for Tap {
    fn next(&mut self) -> Result<Option<Vec<f32>>, String> {
        Ok(self.rx.recv().ok())
    }
}

static HANDOFF: Mutex<Option<Tap>> = Mutex::new(None);

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|p| p.into_inner())
}

/// Takes back a tap nobody claimed, but only this thread's own: an older wait ending must not drop a newer one's.
fn drop_own(claimed: &Arc<AtomicBool>) {
    let mut h = lock(&HANDOFF);
    if h.as_ref().is_some_and(|t| Arc::ptr_eq(&t.claimed, claimed)) {
        *h = None;
    }
}

/// The sound since the wake word was heard, for the turn it starts. `None`: no phrase was heard just now.
pub fn claim() -> Option<Tap> {
    let t = lock(&HANDOFF).take()?;
    t.claimed.store(true, Relaxed);
    Some(t)
}

/// Waits for the wake word on its own thread until dropped. `busy`: a turn or our own voice is on, so sound is
/// read and dropped (never spotted). `heard` runs on that thread for each phrase heard; `lost` once if the
/// microphone fails or closes while waiting.
pub struct Waiting {
    stop: Arc<AtomicBool>,
    closer: Option<Arc<AtomicBool>>,
}

impl Waiting {
    pub fn start(
        mut src: Box<dyn Source>,
        closer: Option<Arc<AtomicBool>>,
        mut spot: Spotter,
        busy: impl Fn() -> bool + Send + 'static,
        mut heard: impl FnMut(String) + Send + 'static,
        lost: impl FnOnce(String) + Send + 'static,
    ) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let stop2 = stop.clone();
        std::thread::spawn(move || {
            let mut was_busy = false;
            // After a hit, the sound goes to the turn through `claim` (until it ends, or nobody claims it in 3 s).
            let mut tap: Option<(mpsc::Sender<Vec<f32>>, Instant, Arc<AtomicBool>)> = None;
            while !stop2.load(Relaxed) {
                let b = match src.next() {
                    Ok(Some(b)) => b,
                    // The microphone failed or closed by itself: say so, never stop waiting silently (review #2).
                    r => {
                        if !stop2.load(Relaxed) {
                            lost(r.err().unwrap_or_else(|| "The microphone closed.".into()));
                        }
                        break;
                    }
                };
                if let Some((tx, at, claimed)) = &tap {
                    if (claimed.load(Relaxed) || at.elapsed() < UNCLAIMED) && tx.send(b).is_ok() {
                        continue;
                    }
                    drop_own(&claimed.clone());
                    tap = None;
                    was_busy = true;
                    continue;
                }
                if busy() {
                    was_busy = true;
                    continue;
                }
                if std::mem::take(&mut was_busy) {
                    spot.reset();
                }
                if let Some((p, after)) = spot.feed(&b) {
                    let (tx, rx) = mpsc::channel();
                    let claimed = Arc::new(AtomicBool::new(false));
                    let _ = tx.send(after);
                    *lock(&HANDOFF) = Some(Tap { rx, claimed: claimed.clone() });
                    tap = Some((tx, Instant::now(), claimed));
                    heard(p);
                }
            }
            if let Some((_, _, claimed)) = tap {
                drop_own(&claimed);
            }
        });
        Self { stop, closer }
    }
}

impl Drop for Waiting {
    fn drop(&mut self) {
        self.stop.store(true, Relaxed);
        if let Some(c) = &self.closer {
            c.store(true, Relaxed);
        }
    }
}

/// Ends a turn started by the wake word, from the microphone's loudness (0..1, about 30 a second): after speech,
/// `QUIET` of quiet ends it; no speech within `WAIT` ends it with nothing; `LONGEST` ends it in any case.
#[derive(Default)]
pub struct EndOfTurn {
    floor: Option<f32>,
    spoke: bool,
    quiet: f32,
    total: f32,
}

const QUIET: f32 = 0.8;
const WAIT: f32 = 5.0;
const LONGEST: f32 = 30.0;
/// Speech is this much louder than the quietest moment so far (0.15 of the 60 dB scale = 9 dB).
const ABOVE: f32 = 0.15;

impl EndOfTurn {
    /// `dt`: seconds since the last level. True when the turn should end now.
    pub fn ended(&mut self, level: f32, dt: f32) -> bool {
        self.total += dt;
        let floor = self.floor.map_or(level, |f| f.min(level));
        self.floor = Some(floor);
        if level > floor + ABOVE {
            self.spoke = true;
            self.quiet = 0.0;
        } else {
            self.quiet += dt;
        }
        (self.spoke && self.quiet >= QUIET) || (!self.spoke && self.total >= WAIT) || self.total >= LONGEST
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_turn_ends_after_speech_then_quiet() {
        let mut e = EndOfTurn::default();
        let dt = 1.0 / 30.0;
        assert!(!(0..10).any(|_| e.ended(0.2, dt)), "quiet start ended it");
        assert!(!(0..30).any(|_| e.ended(0.6, dt)), "speech ended it");
        let n = (0..60).position(|_| e.ended(0.22, dt)).expect("never ended after speech");
        assert!((22..=26).contains(&n), "ended after {n} quiet steps");
        let mut e = EndOfTurn::default();
        let n = (0..200).position(|_| e.ended(0.2, dt));
        assert!(matches!(n, Some(149 | 150)), "no speech: ends after 5 s, not {n:?}");
    }

    #[test]
    fn pieces_are_read_from_a_sentencepiece_model() {
        // Two pieces: ("▁HE", -1.0) and ("Y", -2.0), plus an <unk> (type 2) that is never used.
        let piece = |t: &str, s: f32, kind: u8| {
            let mut p = vec![0x0a, t.len() as u8];
            p.extend(t.as_bytes());
            p.push(0x15);
            p.extend(s.to_le_bytes());
            p.extend([0x18, kind]);
            let mut f = vec![0x0a, p.len() as u8];
            f.extend(p);
            f
        };
        let mut b = piece("<unk>", 0.0, 2);
        b.extend(piece("▁HE", -1.0, 1));
        b.extend(piece("Y", -2.0, 1));
        b.extend(piece("▁", -3.0, 1));
        let p = Pieces::parse(&b).unwrap();
        assert_eq!(p.0.len(), 3);
        // Punctuation alone would be a lone "▁", which matches every word (r25f review #3).
        assert_eq!(p.encode("..."), None);
        assert_eq!(p.encode("hey - hey"), Some("▁HE Y ▁HE Y".into()));
        assert_eq!(p.encode("hey"), Some("▁HE Y".into()));
        assert_eq!(p.encode("hex"), None);
    }
}
