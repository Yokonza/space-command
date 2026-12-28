//! One listening turn: sound from a `Source`, loudness 30 times a second, end of speech
//! (key up, or Silero VAD in hands-free mode), text from a `Hear` engine.
use crate::audio::{LEVEL_STEP, RATE, Source, level};
use crate::hear::Hear;
use sherpa_onnx as so;
use std::collections::VecDeque;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::time::{Duration, Instant};

/// What a listening turn tells the app. Names follow the app's `level` and `heard` events.
#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    /// Microphone loudness 0..1, 30 times a second.
    Level(f32),
    /// Text heard so far (`done` = false) or the final text.
    Heard { text: String, done: bool },
    /// The person started talking while our voice played: stop it now (hands-free only).
    TalkOver,
}

/// The result of one turn.
#[derive(Debug, Clone)]
pub struct Heard {
    pub text: String,
    /// From the end of speech (key up, or the VAD's decision) to the final text.
    pub delay: Duration,
    /// How loud the speech was, in dB of full scale over its voiced 20 ms frames (hands-free; 0 for push-to-talk).
    pub level: f32,
}

/// Speech this much quieter than the person's usual level is someone else: a film, a call, another room (r33l).
pub const QUIETER_DB: f32 = 8.0;
/// Speech at most this much under the usual level moves it.
const TEACHES_DB: f32 = 4.0;

/// Learns the person's usual speech level from what they say, and tells speech far quieter than it apart.
#[derive(Default, Clone, Copy)]
pub struct Gate {
    usual: Option<f32>,
}
impl Gate {
    /// True when speech at `level` dB is the person's. Only accepted speech moves the usual level.
    pub fn hears(&mut self, level: f32) -> bool {
        match self.usual {
            Some(u) if level < u - QUIETER_DB => false,
            Some(u) => {
                // Only speech near the usual level teaches it, so softer speech for a while never lowers the bar.
                if level > u - TEACHES_DB {
                    self.usual = Some(u * 0.8 + level * 0.2);
                }
                true
            }
            None => {
                self.usual = Some(level);
                true
            }
        }
    }
}

/// dB of full scale of the louder 20 ms frames (the voiced ones), so pauses do not make speech look quiet.
pub fn speech_db(s: &[f32]) -> f32 {
    let mut frames: Vec<f32> = s.chunks(320).map(|f| f.iter().map(|x| x * x).sum::<f32>() / f.len() as f32).collect();
    frames.sort_by(|a, b| b.total_cmp(a));
    let top = &frames[..frames.len().div_ceil(2)];
    let mean = top.iter().sum::<f32>() / top.len().max(1) as f32;
    10.0 * mean.max(1e-10).log10()
}

/// Silero voice activity detection: tells when the person stopped talking.
pub struct Vad(so::VoiceActivityDetector);

impl Vad {
    /// `model` is `silero_vad.onnx`. `silence` is how long a pause ends the sentence (plan: 0.3 to 0.5 s).
    pub fn open(model: &Path, silence: f32) -> Result<Self, String> {
        let c = so::VadModelConfig {
            silero_vad: so::SileroVadModelConfig {
                model: Some(model.to_string_lossy().into_owned()),
                threshold: 0.5,
                min_silence_duration: silence,
                min_speech_duration: 0.2,
                window_size: 512,
                max_speech_duration: 30.0,
            },
            sample_rate: RATE as i32,
            num_threads: 1,
            ..Default::default()
        };
        so::VoiceActivityDetector::create(&c, 60.0).map(Self).ok_or_else(|| format!("Cannot load {}", model.display()))
    }
}

/// One recording is at most 5 minutes; then it ends and what was heard is used.
pub const MAX_TURN: usize = RATE as usize * 300;

/// While our voice plays, the person's speech must keep at least this much of the sound once ours is taken out
/// (`Source::echo_left`); less is our own voice coming back from the speakers.
pub const LEFT_MIN: f32 = 0.25;

/// Hands-free: after the VAD's short pause (the app opens it with 0.25 s) the words are heard once; a complete order
/// acts at once, anything else waits this much more silence (0.6 s in all), and new speech in it continues the sentence.
pub const REST: usize = RATE as usize * 35 / 100;

/// Hands-free keeps this much sound from before the VAD noticed speech, so the first word is whole.
const PRE_ROLL: usize = RATE as usize * 3 / 10;

/// Runs one turn and returns what was heard; `None` if no speech came before the source ended.
///
/// - Push-to-talk (`vad` = `None`): everything the source gives is speech; the source ending is key up.
/// - Hands-free (`vad` = `Some`): waits for speech, keeps a 300 ms pre-roll, ends at the VAD's pause.
///   While `muted` is set (our own voice is playing), speech that is not our echo (`LEFT_MIN`) and lasts the VAD's
///   minimum (200 ms, so a cough or a knock does not count) sends `Event::TalkOver` and is heard as a request.
pub fn listen(
    src: &mut dyn Source,
    hear: &mut dyn Hear,
    vad: Option<&mut Vad>,
    muted: &AtomicBool,
    on: &mut dyn FnMut(Event),
) -> Result<Option<Heard>, String> {
    listen_early(src, hear, vad, muted, on, &|_| false)
}

/// As `listen`; hands-free, `early` gets the words heard at the VAD's short pause and says whether they act now.
pub fn listen_early(
    src: &mut dyn Source,
    hear: &mut dyn Hear,
    vad: Option<&mut Vad>,
    muted: &AtomicBool,
    on: &mut dyn FnMut(Event),
    early: &dyn Fn(&str) -> bool,
) -> Result<Option<Heard>, String> {
    let mut lv = Vec::with_capacity(LEVEL_STEP);
    let mut level_step = |b: &[f32], on: &mut dyn FnMut(Event)| {
        for &s in b {
            lv.push(s);
            if lv.len() == LEVEL_STEP {
                on(Event::Level(level(&lv)));
                lv.clear();
            }
        }
    };
    let Some(vad) = vad else {
        hear.start();
        let (mut any, mut fed) = (false, 0);
        while fed < MAX_TURN {
            let Some(mut b) = src.next()? else { break };
            b.truncate(MAX_TURN - fed);
            fed += b.len();
            any = true;
            level_step(&b, on);
            if let Some(t) = hear.feed(&b) {
                on(Event::Heard { text: t, done: false });
            }
        }
        if !any {
            return Ok(None);
        }
        return finish(hear, Instant::now(), on).map(Some);
    };
    vad.0.reset();
    let mut pre: VecDeque<f32> = VecDeque::with_capacity(PRE_ROLL);
    let (mut talking, mut fed, mut over) = (false, 0, false);
    // All sound given to `hear` this sentence, to hear it again after a look; the pause's text, when, and its length.
    let mut kept: Vec<f32> = Vec::new();
    let mut pause: Option<(String, Instant, usize)> = None;
    while let Some(b) = src.next()? {
        let ours = muted.load(Relaxed);
        if !ours || talking {
            level_step(&b, on);
        }
        vad.0.accept_waveform(&b);
        if !talking {
            if vad.0.detected() && (!ours || src.echo_left() >= LEFT_MIN && voiced(pre.iter().chain(&b).copied())) {
                talking = true;
                hear.start();
                let head: Vec<f32> = pre.drain(..).collect();
                hear.feed(&head);
                kept = head;
            } else {
                // Our own voice coming back is forgotten, so it cannot end a later sentence early.
                if ours && (vad.0.detected() || !vad.0.is_empty()) {
                    vad.0.reset();
                }
                pre.extend(&b);
                let over = pre.len().saturating_sub(PRE_ROLL);
                pre.drain(..over);
                continue;
            }
        }
        if ours && !over {
            over = true;
            on(Event::TalkOver);
        }
        if let Some(t) = hear.feed(&b) {
            on(Event::Heard { text: t, done: false });
        }
        fed += b.len();
        kept.extend_from_slice(&b);
        if fed >= MAX_TURN {
            return finish(hear, Instant::now(), on).map(Some);
        }
        if vad.0.detected() {
            pause = None; // speech again: the same sentence goes on
        }
        if !vad.0.is_empty() {
            vad.0.clear();
            let end = Instant::now();
            let text = hear.finish()?;
            if early(&text) {
                on(Event::Heard { text: text.clone(), done: true });
                return Ok(Some(Heard { text, delay: end.elapsed(), level: speech_db(&kept) }));
            }
            hear.start();
            hear.feed(&kept);
            pause = Some((text, end, 0));
        }
        if let Some((text, end, n)) = &mut pause {
            *n += b.len();
            // Only silence came after the look, so its text is the sentence: no second hearing.
            if *n >= REST {
                let (text, end) = (std::mem::take(text), *end);
                on(Event::Heard { text: text.clone(), done: true });
                return Ok(Some(Heard { text, delay: end.elapsed(), level: speech_db(&kept) }));
            }
        }
    }
    // The source ended (hands-free switched off) while talking: use what we have.
    if talking { finish(hear, Instant::now(), on).map(Some) } else { Ok(None) }
}

/// True when the last 200 ms sound like a voice: most loud 20 ms frames repeat at a pitch of 80 to 400 Hz.
/// A cough, a knock or a hiss do not, though Silero sometimes calls them speech.
fn voiced(s: impl DoubleEndedIterator<Item = f32>) -> bool {
    let mut tail: Vec<f32> = s.rev().take(RATE as usize / 5).collect();
    tail.reverse();
    let (mut loud, mut pitched) = (0, 0);
    for f in tail.as_chunks::<320>().0 {
        let e: f32 = f.iter().map(|x| x * x).sum();
        if e < 320.0 * 1e-5 {
            continue;
        }
        loud += 1;
        let best = (40..200)
            .map(|lag| {
                let (a, b) = (&f[lag..], &f[..f.len() - lag]);
                let num: f32 = a.iter().zip(b).map(|(x, y)| x * y).sum();
                num / (a.iter().map(|x| x * x).sum::<f32>() * b.iter().map(|x| x * x).sum::<f32>()).sqrt().max(1e-9)
            })
            .fold(0.0, f32::max);
        pitched += (best > 0.5) as usize;
    }
    loud > 0 && pitched * 2 >= loud
}

fn finish(hear: &mut dyn Hear, end: Instant, on: &mut dyn FnMut(Event)) -> Result<Heard, String> {
    let text = hear.finish()?;
    on(Event::Heard { text: text.clone(), done: true });
    Ok(Heard { text, delay: end.elapsed(), level: 0.0 })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio::Samples;

    /// Counts what it is fed, so tests can see the path without a model.
    struct Count(usize);
    impl Hear for Count {
        fn start(&mut self) {
            self.0 = 0;
        }
        fn feed(&mut self, s: &[f32]) -> Option<String> {
            self.0 += s.len();
            None
        }
        fn finish(&mut self) -> Result<String, String> {
            Ok(self.0.to_string())
        }
    }

    #[test]
    fn push_to_talk_hears_everything_and_reports_loudness_30_a_second() {
        let mut src = Samples::new(vec![0.1; RATE as usize], false);
        let mut ev = Vec::new();
        let h = listen(&mut src, &mut Count(0), None, &AtomicBool::new(false), &mut |e| ev.push(e)).unwrap().unwrap();
        assert_eq!(h.text, RATE.to_string());
        assert_eq!(ev.iter().filter(|e| matches!(e, Event::Level(_))).count(), 30);
        assert_eq!(ev.last(), Some(&Event::Heard { text: RATE.to_string(), done: true }));
    }

    #[test]
    fn a_recording_ends_after_five_minutes_and_is_used() {
        let mut src = Samples::new(vec![0.1; MAX_TURN + RATE as usize], false);
        let h = listen(&mut src, &mut Count(0), None, &AtomicBool::new(false), &mut |_| {}).unwrap().unwrap();
        assert_eq!(h.text, MAX_TURN.to_string());
    }

    #[test]
    fn a_voice_has_pitch_and_a_hiss_does_not() {
        let tone: Vec<f32> = (0..3200).map(|i| (i as f32 * 0.07).sin() * 0.3 + (i as f32 * 0.21).sin() * 0.1).collect();
        assert!(voiced(tone.into_iter()));
        let mut seed = 3u32;
        let hiss: Vec<f32> = (0..3200)
            .map(|_| {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                (seed as f32 / u32::MAX as f32 - 0.5) * 0.5
            })
            .collect();
        assert!(!voiced(hiss.into_iter()));
        assert!(!voiced(vec![0.0; 3200].into_iter()), "silence is not a voice");
    }

    /// r33l: a film or a call 10 dB or more under the person is not the person; the person's own ups and downs are.
    #[test]
    fn far_quieter_speech_is_someone_else() {
        let mut g = Gate::default();
        assert!(g.hears(-20.0), "the first sentence sets the level");
        for l in [-23.0, -17.0, -24.0, -19.0] {
            assert!(g.hears(l), "the person, a bit softer or louder: {l}");
        }
        for l in [-30.0, -35.0, -40.0] {
            assert!(!g.hears(l), "10, 15, 20 dB under: {l}");
        }
        assert!(g.hears(-21.0), "the person again");
        // The person softer for a while must not teach the gate to let a film 10 dB under in (r33l clips).
        for _ in 0..10 {
            assert!(g.hears(-26.0));
        }
        assert!(!g.hears(-30.5), "a film 10 dB under the person's usual level");
        let tone: Vec<f32> = (0..16000).map(|i| (i as f32 * 0.05).sin() * 0.1).collect();
        assert!((speech_db(&tone) + 23.0).abs() < 0.5, "{}", speech_db(&tone));
    }

    #[test]
    fn empty_source_hears_nothing() {
        let mut src = Samples::new(vec![], false);
        assert!(listen(&mut src, &mut Count(0), None, &AtomicBool::new(false), &mut |_| {}).unwrap().is_none());
    }
}
