//! A voice model that loads when used and is dropped after `quiet` with no use, so hearing and speaking
//! cost memory only around the moments the person talks or listens.
use crate::{Hear, Speak};
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

type Make<T> = Arc<dyn Fn() -> Result<T, String> + Send + Sync>;

pub struct Idle<T> {
    make: Make<T>,
    slot: Arc<Mutex<Option<T>>>,
    used: Arc<AtomicU64>,
    /// Counts loads, so a turn can tell the model it started on from one loaded since.
    loads: Arc<AtomicU64>,
    quiet: Duration,
}

impl<T> Clone for Idle<T> {
    fn clone(&self) -> Self {
        Self {
            make: self.make.clone(),
            slot: self.slot.clone(),
            used: self.used.clone(),
            loads: self.loads.clone(),
            quiet: self.quiet,
        }
    }
}

impl<T: Send + 'static> Idle<T> {
    /// `loaded` is a model already made by `make` (so its errors showed at once), or None.
    pub fn new(loaded: Option<T>, quiet: Duration, make: impl Fn() -> Result<T, String> + Send + Sync + 'static) -> Self {
        let i =
            Self { make: Arc::new(make), slot: Arc::new(Mutex::new(loaded)), used: Arc::default(), loads: Arc::default(), quiet };
        i.touch();
        i
    }

    fn lock(&self) -> MutexGuard<'_, Option<T>> {
        self.slot.lock().unwrap_or_else(|p| p.into_inner())
    }

    pub fn loaded(&self) -> bool {
        self.lock().is_some()
    }

    /// Runs `f` on the model, loading it first when it was dropped.
    pub fn with<R>(&self, f: impl FnOnce(&mut T) -> R) -> Result<R, String> {
        let mut s = self.lock();
        // Counted before the work too, so an unload timer that waited on the lock sees this use.
        self.used.fetch_add(1, Relaxed);
        if s.is_none() {
            *s = Some((self.make)()?);
            self.loads.fetch_add(1, Relaxed);
        }
        let r = f(s.as_mut().expect("just loaded"));
        drop(s);
        self.touch();
        Ok(r)
    }

    /// Loads in the background, so a use that comes soon does not wait.
    pub fn warm(&self) {
        let me = self.clone();
        std::thread::spawn(move || me.with(|_| ()));
    }

    /// Free talk went on (r39o): loads now, so the first words do not wait for it, and the model stays until the guard
    /// is dropped; the quiet time counts from there. One dropped by `unload` meanwhile is not loaded again here.
    pub fn hold(&self) -> Held<T> {
        let (me, on) = (self.clone(), Arc::new(()));
        let held = Arc::downgrade(&on);
        std::thread::spawn(move || {
            let _ = me.with(|_| ());
            while held.strong_count() > 0 && me.loaded() {
                me.touch();
                std::thread::sleep(me.quiet / 3);
            }
        });
        Held { idle: self.clone(), _on: on }
    }

    /// Drops the model now (a use in progress finishes first), so another can take its memory.
    pub fn unload(&self) {
        let mut s = self.lock();
        self.used.fetch_add(1, Relaxed);
        s.take();
    }

    /// Marks a use and drops the model once `quiet` passes with no newer use.
    fn touch(&self) {
        let n = self.used.fetch_add(1, Relaxed) + 1;
        let (used, slot, quiet) = (self.used.clone(), self.slot.clone(), self.quiet);
        std::thread::spawn(move || {
            std::thread::sleep(quiet);
            let mut s = slot.lock().unwrap_or_else(|p| p.into_inner());
            if used.load(Relaxed) == n {
                s.take();
            }
        });
    }
}

/// Keeps a model loaded, see `Idle::hold`.
pub struct Held<T: Send + 'static> {
    idle: Idle<T>,
    _on: Arc<()>,
}

impl<T: Send + 'static> Drop for Held<T> {
    fn drop(&mut self) {
        self.idle.touch();
    }
}

/// Hearing over `Idle`. Every word of a turn is kept until its text is ready (REL-001): a model that was
/// loaded at the start hears them as they come (partial text); any other model hears the whole turn at the end.
pub struct IdleHear {
    idle: Idle<Box<dyn Hear>>,
    buf: Vec<f32>,
    /// The load the turn started on, while that model hears it live.
    live: Option<u64>,
    /// When the quiet time was last set anew by this turn.
    touched: Instant,
}

impl IdleHear {
    pub fn new(idle: Idle<Box<dyn Hear>>) -> Self {
        Self { idle, buf: Vec::new(), live: None, touched: Instant::now() }
    }
}

impl Hear for IdleHear {
    fn start(&mut self) {
        self.buf.clear();
        // Never waits here: a model still loading is caught up from the buffer in `finish`.
        self.live = match self.idle.slot.try_lock() {
            Ok(mut s) => s.as_mut().map(|h| {
                // A use: an unload timer from the last turn should not drop the model mid-sentence. The quiet time starts
                // anew instead of never: many turns are not finished (free talk's look past a pause, a key with no words).
                self.idle.touch();
                self.touched = Instant::now();
                h.start();
                self.idle.loads.load(Relaxed)
            }),
            Err(_) => None,
        };
        if self.live.is_none() {
            self.idle.warm();
        }
    }
    fn feed(&mut self, samples: &[f32]) -> Option<String> {
        // Kept even when live, in case the model is dropped underneath (5 min at most: 19 MB).
        self.buf.extend_from_slice(samples);
        let start = self.live?;
        let mut s = self.idle.lock();
        match s.as_mut() {
            Some(h) if self.idle.loads.load(Relaxed) == start => {
                if self.touched.elapsed() > self.idle.quiet / 3 {
                    self.idle.touch();
                    self.touched = Instant::now();
                }
                h.feed(samples)
            }
            _ => {
                self.live = None;
                None
            }
        }
    }
    fn finish(&mut self) -> Result<String, String> {
        let (live, buf) = (self.live.take(), std::mem::take(&mut self.buf));
        let loads = self.idle.loads.clone();
        self.idle.with(|h| {
            // A model loaded after the turn began never heard it: it hears the whole turn now.
            if live != Some(loads.load(Relaxed)) {
                h.start();
                h.feed(&buf);
            }
            h.finish()
        })?
    }
}

impl Speak for Idle<Box<dyn Speak>> {
    fn speak(&mut self, text: &str, out: &mut dyn FnMut(&[f32], u32) -> bool) -> Result<(), String> {
        self.with(|v| v.speak(text, out))?
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicUsize;

    struct Echo(Vec<f32>);
    impl Hear for Echo {
        fn start(&mut self) {
            self.0.clear();
        }
        fn feed(&mut self, s: &[f32]) -> Option<String> {
            self.0.extend_from_slice(s);
            Some(self.0.len().to_string())
        }
        fn finish(&mut self) -> Result<String, String> {
            Ok(self.0.len().to_string())
        }
    }

    fn counted(loads: &Arc<AtomicUsize>, quiet: u64) -> Idle<Box<dyn Hear>> {
        let l = loads.clone();
        Idle::new(None, Duration::from_millis(quiet), move || {
            l.fetch_add(1, Relaxed);
            std::thread::sleep(Duration::from_millis(50));
            Ok(Box::new(Echo(vec![])) as Box<dyn Hear>)
        })
    }

    #[test]
    fn loads_on_use_hears_everything_and_unloads_when_quiet() {
        let loads = Arc::new(AtomicUsize::new(0));
        let idle = counted(&loads, 150);
        assert!(!idle.loaded(), "nothing loads before it is used");
        let mut h = IdleHear::new(idle.clone());
        // Cold: the words wait while it loads, none is lost.
        h.start();
        assert_eq!(h.feed(&[0.0; 100]), None);
        h.feed(&[0.0; 20]);
        assert_eq!(h.finish().unwrap(), "120");
        assert!(idle.loaded());
        // Warm: partial text as the words come, no second load.
        h.start();
        assert_eq!(h.feed(&[0.0; 7]).as_deref(), Some("7"));
        assert_eq!(h.finish().unwrap(), "7");
        assert_eq!(loads.load(Relaxed), 1);
        std::thread::sleep(Duration::from_millis(400));
        assert!(!idle.loaded(), "dropped after the quiet time");
        h.start();
        h.feed(&[0.0; 3]);
        assert_eq!(h.finish().unwrap(), "3");
        assert_eq!(loads.load(Relaxed), 2);
    }

    /// r39o: on a weak PC a model dropped between two orders took 2.7 s to load again. 26 Dec: so a big one stays too.
    #[test]
    fn free_talk_loads_at_once_and_keeps_the_model_until_it_ends() {
        let loads = Arc::new(AtomicUsize::new(0));
        let idle = counted(&loads, 300);
        let mut h = IdleHear::new(idle.clone());
        let held = idle.hold();
        std::thread::sleep(Duration::from_millis(100));
        assert!(idle.loaded(), "loaded before the first word");
        for _ in 0..3 {
            h.start();
            h.feed(&[0.0; 5]);
            assert_eq!(h.finish().unwrap(), "5");
            h.start(); // the look past the pause, which nothing ends
            std::thread::sleep(Duration::from_millis(500));
        }
        assert_eq!(loads.load(Relaxed), 1, "a pause longer than the quiet time loads nothing again");
        drop(held);
        // The quiet time counts from the end of free talk: a turn in it finds the model there.
        std::thread::sleep(Duration::from_millis(240));
        assert!(idle.loaded());
        h.start();
        assert_eq!(h.finish().unwrap(), "0");
        assert_eq!(loads.load(Relaxed), 1);
        std::thread::sleep(Duration::from_millis(700));
        assert!(!idle.loaded(), "gone after the quiet time");
    }

    /// Another ear was chosen in the middle of free talk: the old one, dropped for it, is not loaded again beside it.
    #[test]
    fn a_model_dropped_for_another_is_not_loaded_again_by_free_talk() {
        let loads = Arc::new(AtomicUsize::new(0));
        let idle = counted(&loads, 150);
        let _held = idle.hold();
        std::thread::sleep(Duration::from_millis(100));
        idle.unload();
        std::thread::sleep(Duration::from_millis(300));
        assert!(!idle.loaded());
        assert_eq!(loads.load(Relaxed), 1);
    }

    /// 26 Dec: free talk starts the model once more after each sentence, in case the person goes on, and nothing ends that
    /// turn; so Parakeet (750 MB) never left. The same for a talk key pressed with nothing said.
    #[test]
    fn a_turn_that_never_ends_does_not_keep_the_model() {
        let loads = Arc::new(AtomicUsize::new(0));
        let idle = counted(&loads, 150);
        // Loaded already, so no late warm-up sets the timer by chance.
        idle.with(|_| ()).unwrap();
        let mut h = IdleHear::new(idle.clone());
        h.start();
        h.feed(&[0.0; 5]);
        h.finish().unwrap();
        h.start();
        h.feed(&[0.0; 5]);
        std::thread::sleep(Duration::from_millis(600));
        assert!(!idle.loaded(), "dropped after the quiet time");
        h.feed(&[0.0; 5]);
        assert_eq!(h.finish().unwrap(), "10", "and still no word is lost");
    }

    #[test]
    fn unload_frees_at_once_and_the_next_use_loads_again() {
        let loads = Arc::new(AtomicUsize::new(0));
        let idle = counted(&loads, 60_000);
        idle.with(|_| ()).unwrap();
        idle.unload();
        assert!(!idle.loaded());
        let mut h = IdleHear::new(idle.clone());
        h.start();
        h.feed(&[0.0; 5]);
        assert_eq!(h.finish().unwrap(), "5");
        assert_eq!(loads.load(Relaxed), 2);
    }

    /// REL-001: the model dropped mid-turn (an unload, or a timer armed by a late use) loses no words.
    #[test]
    fn a_model_dropped_mid_turn_loses_no_words() {
        let loads = Arc::new(AtomicUsize::new(0));
        let idle = counted(&loads, 100);
        idle.with(|_| ()).unwrap();
        let mut h = IdleHear::new(idle.clone());
        h.start();
        assert_eq!(h.feed(&[0.0; 10]).as_deref(), Some("10"), "live");
        idle.unload();
        h.feed(&[0.0; 5]);
        assert_eq!(h.finish().unwrap(), "15");
        // A use during the turn (a late warm) arms the quiet timer under a live turn.
        h.start();
        h.feed(&[0.0; 10]);
        idle.with(|_| ()).unwrap();
        for _ in 0..20 {
            h.feed(&[0.0; 10]);
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(h.finish().unwrap(), "210");
    }

    #[test]
    fn a_long_turn_is_not_unloaded_under_the_speaker() {
        for _ in 0..20 {
            let loads = Arc::new(AtomicUsize::new(0));
            let mut h = IdleHear::new(counted(&loads, 500));
            h.start();
            h.finish().unwrap();
            let (mut last, mut gap) = (std::time::Instant::now(), Duration::ZERO);
            h.start();
            for _ in 0..80 {
                h.feed(&[0.0; 10]);
                std::thread::sleep(Duration::from_millis(10));
                gap = gap.max(last.elapsed());
                last = std::time::Instant::now();
            }
            assert_eq!(h.finish().unwrap(), "800");
            // A busy PC held this test up for as long as real quiet: that turn proves nothing, so another one.
            if gap.max(last.elapsed()) < Duration::from_millis(250) {
                assert_eq!(loads.load(Relaxed), 1);
                return;
            }
        }
        panic!("this PC never ran one turn without a long pause");
    }
}
