//! Sound in and out: the `Source` trait, the microphone, sound files, the player and loudness.
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use sherpa_onnx::LinearResampler;
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use std::sync::{Arc, Mutex, mpsc};
use std::time::{Duration, Instant};

/// Everything inside the crate runs at 16 kHz mono.
pub const RATE: u32 = 16_000;
/// Samples in one loudness step: 30 steps a second.
pub const LEVEL_STEP: usize = (RATE / 30) as usize;

/// Where heard sound comes from. The microphone, a sound file and synthetic speech all use this,
/// so tests go through exactly the same path as a real voice.
pub trait Source: Send {
    /// Next block of 16 kHz mono samples. `Ok(None)` when the source has ended (key up, end of file).
    fn next(&mut self) -> Result<Option<Vec<f32>>, String>;
    /// How much of the sound is left after our own voice is taken out (see `Aec::left`). 1 = none of ours known.
    fn echo_left(&self) -> f32 {
        1.0
    }
}

/// Echo canceller taps: 128 ms at 16 kHz, the room's main echoes plus timing error.
const TAPS: usize = 2048;
/// NLMS step: converges in about a second of speech and stays steady while the person talks over it.
const MU: f32 = 0.2;

/// Takes our own voice out of the microphone (NLMS adaptive filter on what the speakers played).
/// Kept between turns: the room changes little, so it starts already fitted.
pub struct Aec {
    w: Vec<f32>,
    /// What was played, twice over, so the last `TAPS` samples are always one slice (newest first).
    x: Vec<f32>,
    pos: usize,
    power: f32,
    /// Smoothed energy of the mic before and after removal, while our voice plays.
    raw: f32,
    out: f32,
    /// Samples of our voice seen: the filter is fitted after about one second.
    seen: usize,
    /// Samples since our voice last played.
    quiet: usize,
    /// Samples in a row with much left over: the person talking over us, or the room changed.
    busy: usize,
    /// Mic energy over the last ~20 ms, and the share of what was played that reaches the mic (echo return).
    fast: f32,
    erl: f32,
}

impl Default for Aec {
    fn default() -> Self {
        Self {
            w: vec![0.0; TAPS],
            x: vec![0.0; 2 * TAPS],
            pos: 0,
            power: 0.0,
            raw: 0.0,
            out: 0.0,
            seen: 0,
            quiet: usize::MAX,
            busy: 0,
            fast: 0.0,
            erl: 0.0,
        }
    }
}

impl Aec {
    /// Removes from `mic` what the room made of `played` (same length; `played[i]` left the speakers as `mic[i]` came in).
    pub fn clean(&mut self, mic: &mut [f32], played: &[f32]) {
        const SMOOTH: f32 = 1.0 / 1600.0; // 100 ms
        for (d, &r) in mic.iter_mut().zip(played) {
            self.pos = (self.pos + TAPS - 1) % TAPS;
            let old = self.x[self.pos];
            self.x[self.pos] = r;
            self.x[self.pos + TAPS] = r;
            self.power = (self.power + r * r - old * old).max(0.0);
            self.quiet = if r.abs() > QUIET { 0 } else { self.quiet.saturating_add(1) };
            if self.quiet > TAPS {
                continue;
            }
            self.seen += 1;
            let win = &self.x[self.pos..self.pos + TAPS];
            let e = *d - self.w.iter().zip(win).map(|(w, x)| w * x).sum::<f32>();
            // Double talk (the mic louder than our echo can make it): hold the filter, or it learns to take the
            // person out too. It reacts in a few ms, before the filter does. Held over 2 s, the room changed.
            let played = self.power / TAPS as f32;
            self.fast += (*d * *d - self.fast) / 320.0;
            self.busy = if self.seen > RATE as usize && self.fast > 2.0 * self.erl * played + 1e-6 { self.busy + 1 } else { 0 };
            if self.busy == 0 || self.busy > 2 * RATE as usize {
                self.erl += (*d * *d / (played + 1e-6) - self.erl) / RATE as f32;
                let g = MU * e / (self.power + 1e-3);
                self.w.iter_mut().zip(win).for_each(|(w, x)| *w += g * x);
            }
            self.raw += (*d * *d - self.raw) * SMOOTH;
            self.out += (e * e - self.out) * SMOOTH;
            *d = e;
        }
    }

    /// Energy left after removal over energy before, the last ~100 ms: about 1 when the person talks, small when it
    /// is only our voice. 0 until the filter is fitted (then our voice cannot be told apart), 1 when ours is not playing.
    pub fn left(&self) -> f32 {
        match () {
            _ if self.quiet > TAPS => 1.0,
            _ if self.seen < RATE as usize => 0.0,
            _ => (self.out / self.raw.max(1e-9)).min(1.0),
        }
    }
}

/// Our voice as the speakers play it, at 16 kHz, from sample `start` (16 kHz ticks of the audio clock).
struct Played {
    start: u64,
    q: VecDeque<f32>,
}
static PLAYED: Mutex<Played> = Mutex::new(Played { start: 0, q: VecDeque::new() });
static AEC: Mutex<Option<Aec>> = Mutex::new(None);
static LEFT: AtomicU32 = AtomicU32::new(0x3f80_0000); // 1.0

/// 16 kHz tick of an audio clock moment (cpal's WASAPI times all come from the same system counter).
fn tick(t: cpal::StreamInstant) -> u64 {
    (t.duration_since(cpal::StreamInstant::ZERO).as_nanos() * RATE as u128 / 1_000_000_000) as u64
}

/// The speakers will play `s` (16 kHz) from moment `at`.
fn played(at: cpal::StreamInstant, s: &[f32]) {
    let at = tick(at);
    let mut p = PLAYED.lock().unwrap_or_else(|e| e.into_inner());
    let end = p.start + p.q.len() as u64;
    // Small timing jitter keeps the stream whole; a real gap (or the first sound) starts it again.
    if p.q.is_empty() || at.abs_diff(end) > RATE as u64 / 50 {
        p.q.clear();
        p.start = at;
    }
    p.q.extend(s);
    let over = p.q.len().saturating_sub(RATE as usize);
    p.q.drain(..over);
    p.start += over as u64;
}

/// Takes our own voice out of what the microphone caught at `at`.
fn unecho(at: cpal::StreamInstant, mic: &mut [f32]) {
    // Paired 10 ms early, so an audio clock that runs a little late still leaves the echo after its cause.
    let from = tick(at).saturating_sub(RATE as u64 / 100);
    let p = PLAYED.lock().unwrap_or_else(|e| e.into_inner());
    let r: Vec<f32> = (from..from + mic.len() as u64)
        .map(|i| i.checked_sub(p.start).and_then(|k| p.q.get(k as usize)).copied().unwrap_or(0.0))
        .collect();
    drop(p);
    let mut a = AEC.lock().unwrap_or_else(|e| e.into_inner());
    let a = a.get_or_insert_with(Aec::default);
    a.clean(mic, &r);
    LEFT.store(a.left().to_bits(), Relaxed);
}

/// Loudness 0..1: RMS on a -60..0 dB scale.
pub fn level(samples: &[f32]) -> f32 {
    if samples.is_empty() {
        return 0.0;
    }
    let rms = (samples.iter().map(|s| s * s).sum::<f32>() / samples.len() as f32).sqrt();
    ((20.0 * rms.max(1e-9).log10() + 60.0) / 60.0).clamp(0.0, 1.0)
}

/// Converts mono samples between rates (one shot).
pub fn resample(samples: &[f32], from: u32, to: u32) -> Vec<f32> {
    if from == to {
        return samples.to_vec();
    }
    LinearResampler::create(from as i32, to as i32).map_or_else(Vec::new, |r| r.resample(samples, true))
}

/// Reads a WAV file as 16 kHz mono.
pub fn read_wav(path: &std::path::Path) -> Result<Vec<f32>, String> {
    let r = hound::WavReader::open(path).map_err(|e| format!("Cannot read {}: {e}", path.display()))?;
    wav_samples(r)
}

/// Decodes WAV bytes (for example from Windows' voices) as mono at their own rate.
pub fn wav_samples<R: std::io::Read>(r: hound::WavReader<R>) -> Result<Vec<f32>, String> {
    let s = r.spec();
    let ch = s.channels.max(1) as usize;
    let all: Vec<f32> = match s.sample_format {
        hound::SampleFormat::Float => r.into_samples::<f32>().collect::<Result<_, _>>(),
        hound::SampleFormat::Int => {
            let scale = (1i64 << (s.bits_per_sample - 1)) as f32;
            r.into_samples::<i32>().map(|x| x.map(|v| v as f32 / scale)).collect::<Result<_, _>>()
        }
    }
    .map_err(|e| format!("Bad sound file: {e}"))?;
    let mono: Vec<f32> = all.chunks(ch).map(|c| c.iter().sum::<f32>() / ch as f32).collect();
    Ok(resample(&mono, s.sample_rate, RATE))
}

/// 16-bit mono WAV bytes, for cloud services and saved test sentences.
pub fn wav_bytes(samples: &[f32], rate: u32) -> Vec<u8> {
    let spec = hound::WavSpec { channels: 1, sample_rate: rate, bits_per_sample: 16, sample_format: hound::SampleFormat::Int };
    let mut out = std::io::Cursor::new(Vec::new());
    {
        let mut w = hound::WavWriter::new(&mut out, spec).expect("writing to memory");
        for s in samples {
            w.write_sample((s.clamp(-1.0, 1.0) * 32767.0) as i16).expect("writing to memory");
        }
        w.finalize().expect("writing to memory");
    }
    out.into_inner()
}

/// Sound already in memory: a file or synthetic speech. `realtime` paces it like a microphone.
pub struct Samples {
    data: Vec<f32>,
    pos: usize,
    realtime: bool,
    started: Option<Instant>,
}

impl Samples {
    pub fn new(data: Vec<f32>, realtime: bool) -> Self {
        Self { data, pos: 0, realtime, started: None }
    }
}

impl Source for Samples {
    fn next(&mut self) -> Result<Option<Vec<f32>>, String> {
        const BLOCK: usize = 320; // 20 ms, like a microphone
        if self.pos >= self.data.len() {
            return Ok(None);
        }
        if self.realtime {
            let t0 = *self.started.get_or_insert_with(Instant::now);
            let due = t0 + Duration::from_secs_f64(self.pos as f64 / RATE as f64);
            std::thread::sleep(due.saturating_duration_since(Instant::now()));
        }
        let end = (self.pos + BLOCK).min(self.data.len());
        let block = self.data[self.pos..end].to_vec();
        self.pos = end;
        Ok(Some(block))
    }
}

/// Names of the microphones Windows knows, default first.
pub fn mics() -> Vec<String> {
    let host = cpal::default_host();
    let default = host.default_input_device().and_then(|d| d.description().ok()).map(|d| d.name().to_string());
    let mut names: Vec<String> = host
        .input_devices()
        .map(|ds| ds.filter_map(|d| d.description().ok().map(|d| d.name().to_string())).collect())
        .unwrap_or_default();
    if let Some(d) = default {
        names.retain(|n| *n != d);
        names.insert(0, d);
    }
    names
}

/// The speakers sound goes to now (Windows' default output), as Windows names them.
pub fn speakers() -> Option<String> {
    cpal::default_host().default_output_device()?.description().ok().map(|d| d.name().to_string())
}

fn input_device(name: Option<&str>) -> Result<cpal::Device, String> {
    let host = cpal::default_host();
    // Windows' default only when nothing is chosen: never record through a mic the person did not pick.
    match name {
        None => host.default_input_device().ok_or_else(|| "No microphone found.".to_string()),
        Some(n) => host
            .input_devices()
            .ok()
            .and_then(|mut ds| ds.find(|d| d.description().is_ok_and(|x| x.name() == n)))
            .ok_or_else(|| format!("I cannot find the microphone \"{n}\". Plug it in or choose another one.")),
    }
}

/// The microphone. The stream is open only while this value lives; dropping it closes it.
pub struct Mic {
    rx: mpsc::Receiver<Result<Vec<f32>, String>>,
    stop: Arc<AtomicBool>,
    /// Disconnects when the recording thread has dropped the stream.
    gone: mpsc::Receiver<()>,
}

/// Blocks waiting for `next`: about 2 minutes of sound, as a big hearing model may still load while the person talks
/// (r39v). When full (nobody reads), new sound is dropped.
const MIC_QUEUE: usize = 12_000;

impl Mic {
    /// Opens the microphone (`None` = Windows' default) and starts recording at once.
    pub fn open(name: Option<&str>) -> Result<Self, String> {
        let name = name.map(str::to_string);
        let (tx, rx) = mpsc::sync_channel(MIC_QUEUE);
        let (ready_tx, ready_rx) = mpsc::channel();
        let (gone_tx, gone) = mpsc::channel::<()>();
        let stop = Arc::new(AtomicBool::new(false));
        let stop2 = stop.clone();
        // cpal streams cannot move between threads, so one thread owns it for its whole life.
        std::thread::spawn(move || {
            let _gone = gone_tx; // dropped last, after the stream
            let run = || -> Result<cpal::Stream, String> {
                let dev = input_device(name.as_deref())?;
                let cfg = dev.default_input_config().map_err(|e| format!("Microphone: {e}"))?;
                let (ch, rate) = (cfg.channels() as usize, cfg.sample_rate());
                let rs = LinearResampler::create(rate as i32, RATE as i32);
                let (tx_data, tx_err) = (tx.clone(), tx.clone());
                let mut stream_cfg = cfg.config();
                stream_cfg.buffer_size = cpal::BufferSize::Default;
                // shortcut: asks for f32, which Windows' shared mode always gives; add i16 if a driver refuses.
                let stream = dev
                    .build_input_stream::<f32, _, _>(
                        stream_cfg,
                        move |data: &[f32], info: &cpal::InputCallbackInfo| {
                            let mono: Vec<f32> = data.chunks(ch).map(|c| c.iter().sum::<f32>() / ch as f32).collect();
                            let mut out = match &rs {
                                Some(r) if rate != RATE => r.resample(&mono, false),
                                _ => mono,
                            };
                            unecho(info.timestamp().capture, &mut out);
                            let _ = tx_data.try_send(Ok(out));
                        },
                        move |e: cpal::Error| {
                            if passing(&e) {
                                return;
                            }
                            let msg = if e.kind() == cpal::ErrorKind::DeviceNotAvailable {
                                "The microphone was unplugged.".to_string()
                            } else {
                                format!("Microphone: {e}")
                            };
                            let _ = tx_err.try_send(Err(msg));
                        },
                        None,
                    )
                    .map_err(|e| format!("Cannot open the microphone: {e}"))?;
                stream.play().map_err(|e| format!("Cannot start the microphone: {e}"))?;
                Ok(stream)
            };
            match run() {
                Ok(stream) => {
                    let _ = ready_tx.send(Ok(()));
                    while !stop2.load(Relaxed) {
                        std::thread::sleep(Duration::from_millis(10));
                    }
                    drop(stream);
                }
                Err(e) => {
                    let _ = ready_tx.send(Err(e));
                }
            }
        });
        ready_rx.recv().map_err(|_| "The microphone thread ended.".to_string())??;
        Ok(Self { rx, stop, gone })
    }

    /// Ends recording (push-to-talk key up) and returns once the stream is really closed, at most
    /// 300 ms later. `next` then drains what is left and returns `None`.
    pub fn close(&self) -> Result<(), String> {
        self.stop.store(true, Relaxed);
        match self.gone.recv_timeout(Duration::from_millis(300)) {
            Err(mpsc::RecvTimeoutError::Timeout) => Err("The microphone did not close in time. It may still be on.".into()),
            _ => Ok(()),
        }
    }

    /// A handle that ends recording from another thread.
    pub fn closer(&self) -> Arc<AtomicBool> {
        self.stop.clone()
    }
}

impl Drop for Mic {
    fn drop(&mut self) {
        self.stop.store(true, Relaxed);
    }
}

impl Source for Mic {
    fn echo_left(&self) -> f32 {
        f32::from_bits(LEFT.load(Relaxed))
    }

    fn next(&mut self) -> Result<Option<Vec<f32>>, String> {
        loop {
            match self.rx.recv_timeout(Duration::from_millis(20)) {
                Ok(r) => return r.map(Some),
                Err(mpsc::RecvTimeoutError::Timeout) if !self.stop.load(Relaxed) => continue,
                // Closed and drained.
                Err(_) => return Ok(None),
            }
        }
    }
}

/// Sound waiting to play, and why the speakers stopped working (if they did).
#[derive(Default)]
struct Out {
    q: VecDeque<f32>,
    fault: Option<String>,
    /// When the speakers took the first sample louder than `QUIET` since the last `stop`.
    heard: Option<std::time::Instant>,
    /// When the speakers last asked for sound, or sound started waiting: see `Player::stuck`.
    moved: Option<std::time::Instant>,
}

/// Quieter than this is silence (about -48 dB).
pub(crate) const QUIET: f32 = 0.004;

impl Out {
    /// The next sample for the speakers (silence when none waits).
    fn take(&mut self) -> f32 {
        let s = self.q.pop_front().unwrap_or(0.0);
        if self.heard.is_none() && s.abs() > QUIET {
            self.heard = Some(std::time::Instant::now());
        }
        s
    }
}

/// Most seconds of sound the player holds; makers wait (see `Speaker`) long before this.
pub const MAX_QUEUED: u32 = 60;

/// Plays sound and reports its loudness. One output stream, opened once and kept.
pub struct Player {
    queue: Arc<Mutex<Out>>,
    level: Arc<AtomicU32>,
    rate: u32,
    /// Wakes the speakers from their rest (true: the stream failed, open a new one); closed when the player goes.
    came: mpsc::Sender<bool>,
}

impl Player {
    /// Opens the default speakers.
    pub fn open() -> Result<Self, String> {
        let queue = Arc::new(Mutex::new(Out::default()));
        let lvl = Arc::new(AtomicU32::new(0));
        let (came_tx, came_rx) = mpsc::channel();
        let (ready_tx, ready_rx) = mpsc::channel();
        let (q, lv) = (queue.clone(), lvl.clone());
        std::thread::spawn(move || match output(&q, &lv, None) {
            Ok((stream, cfg)) => {
                let _ = ready_tx.send(Ok(cfg.sample_rate));
                rest(&came_rx, &q, Duration::from_secs(5), stream, || output(&q, &lv, Some(cfg)).map(|(s, _)| s));
            }
            Err(e) => {
                let _ = ready_tx.send(Err(e));
            }
        });
        let rate = ready_rx.recv().map_err(|_| "The speaker thread ended.".to_string())??;
        Ok(Self { queue, level: lvl, rate, came: came_tx })
    }

    /// A player with no speakers behind it, for tests.
    #[cfg(test)]
    pub(crate) fn silent(rate: u32) -> Self {
        let (came, _) = mpsc::channel();
        Self { queue: Default::default(), level: Default::default(), rate, came }
    }

    /// Sound comes soon: speakers at rest open now, while it is still being made, and ones that failed get another try.
    pub(crate) fn wake(&self) {
        let broken = self.queue.lock().unwrap_or_else(|p| p.into_inner()).fault.take().is_some();
        let _ = self.came.send(broken);
    }

    /// Queues mono samples made at `rate`.
    pub fn play(&self, samples: &[f32], rate: u32) -> Result<(), String> {
        self.play_if(samples, rate, || true).map(|_| ())
    }

    /// Queues the samples only if `still` says yes, asked under the queue lock, so a `stop` cannot
    /// slip in between the question and the queueing. Ok(false) = not wanted any more.
    /// Err = the speakers stopped working (nothing is queued then).
    pub fn play_if(&self, samples: &[f32], rate: u32, still: impl FnOnce() -> bool) -> Result<bool, String> {
        let s = resample(samples, rate, self.rate);
        let mut o = self.queue.lock().unwrap_or_else(|p| p.into_inner());
        if let Some(f) = &o.fault {
            return Err(f.clone());
        }
        if !still() {
            return Ok(false);
        }
        if o.q.is_empty() {
            o.moved = Some(std::time::Instant::now());
            let _ = self.came.send(false);
        }
        let room = (MAX_QUEUED * self.rate) as usize - o.q.len().min((MAX_QUEUED * self.rate) as usize);
        o.q.extend(s.into_iter().take(room));
        Ok(true)
    }

    /// Why the speakers stopped working, if they did.
    pub fn fault(&self) -> Option<String> {
        self.queue.lock().unwrap_or_else(|p| p.into_inner()).fault.clone()
    }

    /// When the speakers really played the first sound since the last `stop` (the callback took it).
    pub fn first_sound(&self) -> Option<std::time::Instant> {
        self.queue.lock().unwrap_or_else(|p| p.into_inner()).heard
    }

    /// Seconds of sound still waiting.
    pub fn pending(&self) -> f32 {
        self.queue.lock().unwrap_or_else(|p| p.into_inner()).q.len() as f32 / self.rate as f32
    }

    /// Drops everything not yet played; silence from the next buffer on.
    pub fn stop(&self) {
        let mut o = self.queue.lock().unwrap_or_else(|p| p.into_inner());
        o.q.clear();
        o.heard = None;
        drop(o);
        self.level.store(0, Relaxed);
    }

    /// Sound waits but the speakers have taken none for `limit`: a device that stopped without an error.
    /// Then nothing would ever drain, and the voice would seem to talk (and mute listening) forever (review 8b, #10).
    pub fn stuck(&self, limit: Duration) -> bool {
        let o = self.queue.lock().unwrap_or_else(|p| p.into_inner());
        !o.q.is_empty() && o.moved.is_some_and(|m| m.elapsed() > limit)
    }

    /// Ends playback as a failure, as a speaker error does.
    pub fn give_up(&self, why: &str) {
        fail(&self.queue, why.into());
    }

    /// Loudness of what is playing now, 0..1.
    pub fn level(&self) -> f32 {
        if self.pending() == 0.0 { 0.0 } else { f32::from_bits(self.level.load(Relaxed)) }
    }
}

/// The default speakers of this moment, playing from `q`. `same`: as the stream before, so what waits in the queue keeps
/// its rate; Windows converts it for speakers with another one.
fn output(
    q: &Arc<Mutex<Out>>,
    lv: &Arc<AtomicU32>,
    same: Option<cpal::StreamConfig>,
) -> Result<(cpal::Stream, cpal::StreamConfig), String> {
    let dev = cpal::default_host().default_output_device().ok_or("No speakers found.")?;
    let sc = match same {
        Some(c) => c,
        // Small buffers keep "stop" under 100 ms.
        None => cpal::StreamConfig {
            buffer_size: cpal::BufferSize::Default,
            ..dev.default_output_config().map_err(|e| format!("Speakers: {e}"))?.config()
        },
    };
    let (ch, rate) = (sc.channels as usize, sc.sample_rate);
    let (q, lv, qe) = (q.clone(), lv.clone(), q.clone());
    let mut win = Vec::with_capacity(rate as usize / 30);
    let rs = LinearResampler::create(rate as i32, RATE as i32);
    let mut mono = Vec::new();
    let stream = dev
        .build_output_stream::<f32, _, _>(
            sc,
            move |out: &mut [f32], info: &cpal::OutputCallbackInfo| {
                let mut o = q.lock().unwrap_or_else(|p| p.into_inner());
                mono.clear();
                for frame in out.chunks_mut(ch) {
                    let s = o.take();
                    frame.fill(s);
                    mono.push(s);
                    win.push(s);
                    if win.len() >= rate as usize / 30 {
                        lv.store(level(&win).to_bits(), Relaxed);
                        win.clear();
                    }
                }
                o.moved = Some(std::time::Instant::now());
                drop(o);
                match &rs {
                    Some(r) if rate != RATE => played(info.timestamp().playback, &r.resample(&mono, false)),
                    _ => played(info.timestamp().playback, &mono),
                }
            },
            move |e: cpal::Error| {
                if passing(&e) {
                    return;
                }
                let msg = if e.kind() == cpal::ErrorKind::DeviceNotAvailable {
                    "The speakers were unplugged.".to_string()
                } else {
                    format!("Speakers: {e}")
                };
                fail(&qe, msg);
            },
            None,
        )
        .map_err(|e| format!("Cannot open the speakers: {e}"))?;
    stream.play().map_err(|e| format!("Cannot start the speakers: {e}"))?;
    Ok((stream, sc))
}

/// Until the player goes: closes the speakers after `quiet` (twice at most) with nothing to play and opens the ones of
/// that moment for the next sound. Playing silence woke this process 100 times a second as long as the app was open.
fn rest<S>(came: &mpsc::Receiver<bool>, out: &Mutex<Out>, quiet: Duration, stream: S, open: impl Fn() -> Result<S, String>) {
    let (mut stream, mut silent) = (Some(stream), false);
    loop {
        let next = match stream {
            Some(_) => came.recv_timeout(quiet),
            None => came.recv().map_err(|_| mpsc::RecvTimeoutError::Disconnected),
        };
        match next {
            Ok(broken) => {
                silent = false;
                if broken {
                    stream = None; // closed before the new one opens
                }
                if stream.is_none() {
                    stream = open().map_err(|e| fail(out, e)).ok();
                }
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {
                // Two looks: the first may come right between two sentences of one answer.
                let empty = out.lock().unwrap_or_else(|p| p.into_inner()).q.is_empty();
                if empty && silent {
                    stream = None;
                }
                silent = empty;
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => return,
        }
    }
}

/// The speakers failed: say why and drop what was waiting, so nothing piles up.
fn fail(out: &Mutex<Out>, why: String) {
    let mut o = out.lock().unwrap_or_else(|p| p.into_inner());
    o.q.clear();
    o.fault = Some(why);
}

/// A stream error that leaves the stream running: a few lost samples (a busy PC), or Windows moving the
/// default device. Ending listening or speech for it lost whole requests on a loaded PC.
fn passing(e: &cpal::Error) -> bool {
    matches!(e.kind(), cpal::ErrorKind::Xrun | cpal::ErrorKind::DeviceChanged)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn our_echo_is_taken_out_and_the_person_is_kept() {
        // Speech-like: a gliding tone with a pitch wobble; the room delays it 20 ms and adds a wall at 35 ms.
        let ours: Vec<f32> =
            (0..RATE as usize * 3).map(|i| (i as f32 * 0.05 + (i as f32 * 0.003).sin() * 4.0).sin() * 0.3).collect();
        let room = |i: usize| if i >= 560 { 0.5 * ours[i - 320] - 0.2 * ours[i - 560] } else { 0.0 };
        let mut a = Aec::default();
        assert_eq!(a.left(), 1.0, "nothing played: all of it is the person");
        let mut mic: Vec<f32> = (0..ours.len()).map(room).collect();
        a.clean(&mut mic, &ours);
        let tail = &mic[mic.len() - RATE as usize / 2..];
        let echo = (0..RATE as usize / 2).map(|k| room(ours.len() - RATE as usize / 2 + k)).collect::<Vec<_>>();
        let db = |x: &[f32]| 10.0 * (x.iter().map(|v| v * v).sum::<f32>() / x.len() as f32).log10();
        assert!(db(&echo) - db(tail) > 20.0, "only {:.1} dB taken out", db(&echo) - db(tail));
        assert!(a.left() < 0.1, "{}", a.left());
        // The person talks over it: their voice stays and `left` rises.
        let person: Vec<f32> = (0..RATE as usize / 2).map(|i| (i as f32 * 0.11).sin() * 0.2).collect();
        let mut mic: Vec<f32> = (0..person.len()).map(|i| room(i + RATE as usize) + person[i]).collect();
        a.clean(&mut mic, &ours[RATE as usize..RATE as usize * 3 / 2]);
        assert!(a.left() > crate::listen::LEFT_MIN, "{}", a.left());
    }

    #[test]
    fn speakers_that_take_nothing_are_stuck() {
        let p = Player::silent(RATE);
        p.play(&[0.5; 100], RATE).unwrap();
        assert!(!p.stuck(Duration::from_millis(100)));
        std::thread::sleep(Duration::from_millis(150));
        assert!(p.stuck(Duration::from_millis(100)));
        p.give_up("The speakers stopped playing.");
        assert_eq!(p.pending(), 0.0);
        assert!(p.fault().is_some() && !p.stuck(Duration::ZERO));
    }

    /// A player whose speakers are only counted: each opening is told, with how many are open then.
    fn counted(quiet: Duration, open: fn() -> Result<(), String>) -> (Player, mpsc::Receiver<usize>, Arc<()>) {
        let (came, rx) = mpsc::channel();
        let p = Player { came, ..Player::silent(RATE) };
        let (tx, opened) = mpsc::channel();
        let (q, one) = (p.queue.clone(), Arc::new(()));
        let o = one.clone();
        std::thread::spawn(move || {
            rest(&rx, &q, quiet, o.clone(), || {
                open()?;
                let s = o.clone();
                let _ = tx.send(Arc::strong_count(&o) - 2); // less the test's and this one
                Ok(s)
            })
        });
        (p, opened, one)
    }
    const SOON: Duration = Duration::from_secs(2);

    #[test]
    fn the_speakers_rest_after_silence_and_the_present_ones_open_for_the_next_sound() {
        let quiet = Duration::from_millis(200);
        let (p, opened, one) = counted(quiet, || Ok(()));
        let open = || Arc::strong_count(&one) - 2;
        std::thread::sleep(quiet * 3);
        assert_eq!(open(), 0, "silence still plays");
        p.play(&[0.5; 100], RATE).unwrap();
        assert_eq!(opened.recv_timeout(SOON), Ok(1));
        assert_eq!(p.pending(), 100.0 / RATE as f32, "the first sound waits whole for them");
        std::thread::sleep(quiet * 3);
        assert_eq!(open(), 1, "closed with sound waiting");
        // Between two sentences of one answer they stay open; a stop closes nothing at once either.
        for _ in 0..6 {
            p.stop();
            assert_eq!(p.pending(), 0.0);
            std::thread::sleep(quiet / 2);
            p.play(&[0.5; 100], RATE).unwrap();
        }
        assert!(opened.try_recv().is_err(), "opened again between sentences");
        p.stop();
        std::thread::sleep(quiet * 3);
        assert_eq!(open(), 0);
        p.wake();
        assert_eq!(opened.recv_timeout(SOON), Ok(1), "they open before the sound is made");
    }

    /// The sound after a rest is laid at its own moment on the audio clock, not behind what played before it.
    #[test]
    fn our_voice_after_a_rest_still_lines_up_with_the_microphone() {
        let at = |ms: u64| cpal::StreamInstant::new(1000 + ms / 1000, (ms % 1000) as u32 * 1_000_000);
        played(at(0), &[0.1; 1600]);
        played(at(100), &[0.2; 1600]);
        let next = |ms: u64| {
            let p = PLAYED.lock().unwrap();
            p.q.get(usize::try_from(tick(at(ms)).checked_sub(p.start)?).ok()?).copied()
        };
        assert_eq!((next(50), next(150)), (Some(0.1), Some(0.2)), "one after the other");
        assert_eq!(next(9_000), None, "nothing plays during the rest");
        played(at(12_345), &[0.3; 1600]);
        assert_eq!((next(12_344), next(12_345), next(12_444)), (None, Some(0.3), Some(0.3)));
    }

    /// The first look may come when the last of a sentence is still on its way out of the speakers.
    #[test]
    fn a_sentence_that_ended_just_before_the_look_is_not_cut() {
        let quiet = Duration::from_millis(400);
        let (p, _opened, one) = counted(quiet, || Ok(()));
        p.play(&[0.5; 100], RATE).unwrap();
        std::thread::sleep(quiet * 3 / 4);
        p.queue.lock().unwrap().q.clear(); // the last sample was taken; the look comes in 100 ms
        std::thread::sleep(quiet * 3 / 4);
        assert_eq!(Arc::strong_count(&one) - 2, 1, "closed at the first look");
        std::thread::sleep(quiet);
        assert_eq!(Arc::strong_count(&one) - 2, 0, "still open after a whole quiet time");
    }

    #[test]
    fn speakers_that_failed_are_tried_again_for_the_next_sentence() {
        let (p, opened, _one) = counted(SOON, || Ok(()));
        fail(&p.queue, "The speakers were unplugged.".into());
        assert!(p.play(&[0.5; 10], RATE).is_err());
        p.wake();
        assert_eq!(opened.recv_timeout(SOON), Ok(1), "a new stream, the broken one closed first");
        assert_eq!(p.play(&[0.5; 10], RATE), Ok(()));
        // None there: it is said, and nothing waits.
        let (p, ..) = counted(Duration::from_millis(20), || Err("No speakers found.".into()));
        std::thread::sleep(Duration::from_millis(200));
        p.play(&[0.5; 10], RATE).unwrap();
        std::thread::sleep(Duration::from_millis(200));
        assert_eq!((p.fault().as_deref(), p.pending()), (Some("No speakers found."), 0.0));
    }

    #[test]
    fn a_stop_during_the_turn_check_leaves_nothing_queued() {
        let p = Arc::new(Player::silent(RATE));
        let turn = Arc::new(std::sync::atomic::AtomicU64::new(0));
        let mut stopper = None;
        let r = p.play_if(&[0.5; 100], RATE, || {
            let ok = turn.load(Relaxed) == 0; // the maker checks: still this turn
            let (p2, t2) = (p.clone(), turn.clone());
            // Stop arrives right after the check, as `Speaker::stop` does it.
            stopper = Some(std::thread::spawn(move || {
                t2.fetch_add(1, Relaxed);
                p2.stop();
            }));
            std::thread::sleep(Duration::from_millis(50));
            ok
        });
        stopper.unwrap().join().unwrap();
        assert_eq!(r, Ok(true));
        assert_eq!(p.pending(), 0.0, "old speech survived stop");
    }

    /// Review 7, #18: first sound is when the speakers' callback takes the first sample that is not silence.
    #[test]
    fn first_sound_is_the_first_loud_sample_the_speakers_take() {
        let p = Player::silent(RATE);
        p.play(&[0.0, 0.001, 0.5, 0.5], RATE).unwrap();
        let mut o = p.queue.lock().unwrap();
        o.take();
        o.take();
        assert!(o.heard.is_none(), "silence is not sound");
        let before = std::time::Instant::now();
        o.take();
        assert!(o.heard.is_some_and(|t| t >= before));
        let first = o.heard;
        o.take();
        assert_eq!(o.heard, first, "only the first one counts");
        drop(o);
        assert_eq!(p.first_sound(), first);
        p.stop();
        assert_eq!(p.first_sound(), None, "a new reply starts a new measure");
    }

    #[test]
    fn dead_speakers_drop_pending_sound_and_say_why() {
        let p = Player::silent(RATE);
        p.play(&[0.5; 1600], RATE).unwrap();
        fail(&p.queue, "The speakers were unplugged.".into());
        assert_eq!(p.pending(), 0.0);
        assert_eq!(p.play(&[0.5; 10], RATE), Err("The speakers were unplugged.".into()));
        assert_eq!(p.pending(), 0.0);
        assert_eq!(p.fault().as_deref(), Some("The speakers were unplugged."));
    }

    #[test]
    fn the_player_holds_at_most_a_minute() {
        let p = Player::silent(RATE);
        p.play(&vec![0.1; RATE as usize * (MAX_QUEUED as usize + 10)], RATE).unwrap();
        assert!(p.pending() <= MAX_QUEUED as f32, "{}", p.pending());
    }

    #[test]
    fn a_chosen_microphone_that_is_missing_is_an_error_not_another_mic() {
        let e = input_device(Some("No Such Microphone 7f3a")).expect_err("must not fall back");
        assert!(e.contains("No Such Microphone 7f3a") && e.contains("cannot find"), "{e}");
    }

    #[test]
    fn loudness_scale() {
        assert_eq!(level(&[]), 0.0);
        assert_eq!(level(&[0.0; 100]), 0.0);
        assert!((level(&[1.0; 100]) - 1.0).abs() < 1e-6);
        let half = level(&[0.03; 100]); // about -30 dB
        assert!(half > 0.4 && half < 0.6, "{half}");
    }

    #[test]
    fn samples_come_in_20ms_blocks_then_end() {
        let mut s = Samples::new(vec![0.1; 700], false);
        let sizes: Vec<usize> = std::iter::from_fn(|| s.next().unwrap()).map(|b| b.len()).collect();
        assert_eq!(sizes, [320, 320, 60]);
    }

    #[test]
    fn wav_round_trip_at_another_rate() {
        let tone: Vec<f32> = (0..8000).map(|i| (i as f32 * 0.05).sin() * 0.5).collect();
        let bytes = wav_bytes(&tone, 8000);
        let back = wav_samples(hound::WavReader::new(std::io::Cursor::new(bytes)).unwrap()).unwrap();
        assert!((back.len() as i64 - 16000).abs() < 50, "{}", back.len());
    }
}
