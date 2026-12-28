//! r36o: dictation. While it is on, what is heard goes as text into the box that has the cursor (Hands writes it and
//! sees where the cursor is). Words wait here while another window is in front, and none is lost. They are never a
//! request, and never in History, a caption or a log.

use super::*;
use sc_core::dictate::{AS_IS, Part, joined, parts};
use sc_core::pc::{FieldOrder, Pc, PcDone};

/// After dictation ended, words that still wait for their window are given back in a reply after this long.
const LAST: Duration = Duration::from_secs(120);
/// How often a piece that waits is tried again.
const AGAIN: Duration = Duration::from_millis(250);

#[derive(Default)]
pub(super) struct Dictation {
    on: bool,
    /// Counts dictations: the writer of an older one stops.
    round: u64,
    waiting: VecDeque<Part>,
    /// The first of `waiting` is on its way to Hands.
    writing: bool,
    /// Pieces on their way to Hands, of this dictation and an older one.
    sending: usize,
    /// It ended: what still waits is given back at this moment.
    until: Option<Instant>,
    /// Stop was pressed: the writer sends no other piece. Not `halts`: a locked PC raises that too, and there the words
    /// wait for the person.
    stopped: bool,
    /// What the pill shows now.
    shown: (bool, String),
    #[cfg(test)]
    pub(super) desk: Option<Arc<dyn Desk>>,
}

impl Dictation {
    /// Takes one heard sentence. True: it ends the dictation.
    fn add(&mut self, parts: Vec<Part>) -> bool {
        for p in parts {
            match p {
                Part::End => return true,
                // Not written yet: "scratch that" takes it out of the line.
                Part::Back
                    if self.waiting.len() > usize::from(self.writing) && matches!(self.waiting.back(), Some(Part::Text(_))) =>
                {
                    // Half of it is in the box already: that half goes out too.
                    if matches!(self.waiting.pop_back(), Some(Part::Text(t)) if t.starts_with(AS_IS)) {
                        self.waiting.push_back(Part::Back);
                    }
                }
                p => self.waiting.push_back(p),
            }
        }
        false
    }
}

/// Pieces as one text, as they would have gone into an empty box.
fn whole(pieces: impl IntoIterator<Item = Part>) -> String {
    pieces.into_iter().fold(String::new(), |mut all, p| {
        if let Part::Text(t) = p {
            let (back, t) = match all.is_empty() {
                true => (0, t.trim_start_matches([AS_IS, ' ']).to_string()),
                false => joined(Some(&all), &t, true),
            };
            let keep = all.chars().count() - back.min(all.chars().count());
            all = all.chars().take(keep).collect::<String>() + &t;
        }
        all
    })
}

impl App {
    pub(crate) fn dictating(&self) -> bool {
        lock(&self.dictation).on
    }

    /// It is on, or words still wait for their window.
    pub(super) fn dictation_waits(&self) -> bool {
        let d = lock(&self.dictation);
        d.on || !d.waiting.is_empty()
    }

    /// By the settings as they are now. "Detect" may be any language, so no word is dropped there.
    fn heard_parts(&self, heard: &str) -> Vec<Part> {
        parts(heard, self.get("/voice/keep_every_word") == true, self.get("/voice/language") == "en")
    }

    fn desk(&self) -> Arc<dyn Desk> {
        #[cfg(test)]
        if let Some(d) = &lock(&self.dictation).desk {
            return d.clone();
        }
        self.hands.clone()
    }

    /// "Take dictation" and "stop dictation", said or typed, and the shortcut. It listens on this PC in every voice
    /// mode, also when the talk key opens a live call.
    pub async fn dictate(&self, on: bool) -> Result<(), String> {
        self.dictate_since(on, self.halts.load(SeqCst)).await
    }

    /// The same, asked for when `halts` was read: a Stop since then wins.
    /// Boxed: the listening loop waits for it, and it can start that loop.
    pub(super) fn dictate_since(
        &self,
        on: bool,
        halts: u64,
    ) -> std::pin::Pin<Box<dyn Future<Output = Result<(), String>> + Send + '_>> {
        Box::pin(self.dictate_now(on, halts))
    }

    async fn dictate_now(&self, on: bool, halts: u64) -> Result<(), String> {
        if !on {
            return match self.dictating() {
                false => Err("Dictation is not on.".into()),
                // The words said just now are still being heard: they are written too.
                true if self.talking.load(SeqCst) => self.talk_here(false).await,
                true => {
                    self.dictation_ends();
                    Ok(())
                }
            };
        }
        if self.dictating() {
            return Ok(());
        }
        if lock(&self.saved).state.paused {
            return Err("Space Command is paused. Resume it first.".into());
        }
        if self.halts.load(SeqCst) != halts {
            return Err("Stopped.".into());
        }
        self.ui.show_bar(false);
        // The wake word's silence does not end this listening.
        self.key_took.store(true, SeqCst);
        if self.live_on() || self.talking.load(SeqCst) && self.get("/voice/mode") != "hands_free" {
            self.live_stop();
            self.voice.stop();
            self.talking.store(false, SeqCst);
            // The loop that listened until now sees it and ends.
            tokio::time::sleep(Duration::from_millis(60)).await;
        }
        let (round, left) = {
            let mut d = lock(&self.dictation);
            // Stop came meanwhile: the microphone stays closed.
            if self.halts.load(SeqCst) != halts {
                return Err("Stopped.".into());
            }
            // What an earlier dictation could not write yet; the piece on its way is its writer's.
            let on_its_way = usize::from(d.writing);
            let left: Vec<Part> = d.waiting.drain(..).skip(on_its_way).collect();
            (d.on, d.round, d.writing, d.until, d.stopped) = (true, d.round + 1, false, None, false);
            (d.round, left)
        };
        self.give_back(whole(left));
        // "Again" after it is not about the order before it (r39g).
        lock(&self.turns).1.order_over();
        self.voice.dictate(true);
        if !self.talking.load(SeqCst)
            && let Err(e) = self.talk_here(true).await
        {
            self.dictation_stops();
            return Err(e);
        }
        if self.halts.load(SeqCst) != halts {
            self.voice.stop();
            self.talking.store(false, SeqCst);
            self.dictation_stops();
            return Err("Stopped.".into());
        }
        self.mood("listening");
        self.show_dictation("");
        tokio::spawn(write(self.me(), round));
        Ok(())
    }

    /// The one place that takes a heard piece, under the dictation's lock: while it is on the piece is its text, and
    /// `Some(None)` comes back; else it is the caller's, as a request.
    pub(super) fn next_piece(&self) -> Option<Option<Result<String, String>>> {
        let (end, lost) = {
            let mut d = lock(&self.dictation);
            match self.voice.next_heard()? {
                r if !d.on => return Some(Some(r)),
                Ok(t) => (d.add(self.heard_parts(&t)), None),
                Err(e) => (false, Some(e)),
            }
        };
        if let Some(e) = &lost {
            self.toast(e, "warn");
            self.voice.stop();
            self.talking.store(false, SeqCst);
        }
        if end || lost.is_some() {
            self.dictation_ends();
        }
        Some(None)
    }

    /// The talk key ended it: what is still queued is written, then `last`.
    pub(super) fn dictate_last(&self, last: &str) {
        while self.dictating() && self.next_piece().is_some() {}
        {
            let mut d = lock(&self.dictation);
            if d.on {
                d.add(self.heard_parts(last));
            }
        }
        self.dictation_ends();
    }

    /// Hands may act again after a Stop: only once the piece that was on its way has ended, or it would still arrive.
    /// While Hands is stopped that is at once; a write that already began takes at most its own limit.
    pub(super) async fn resume_hands(&self) {
        while lock(&self.dictation).sending > 0 {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        self.hands.resume().await;
    }

    /// Dictation ends; what was said is still written. Talk freely goes on listening for orders.
    pub(super) fn dictation_ends(&self) {
        {
            let mut d = lock(&self.dictation);
            if !std::mem::take(&mut d.on) {
                return;
            }
            d.until = Some(Instant::now() + LAST);
        }
        self.voice.dictate(false);
        if self.talking.load(SeqCst) && self.get("/voice/mode") == "hands_free" && self.live_maker().is_none() {
            self.mood("listening");
        } else {
            self.voice.stop();
            if self.talking.swap(false, SeqCst) {
                self.sound(false);
            }
            self.mood("idle");
        }
        self.show_dictation("");
    }

    /// Stop: nothing more is written, and what was not is given back.
    pub(super) fn dictation_stops(&self) {
        // What was heard and not taken yet is given back too.
        while self.dictating() && self.next_piece().is_some() {}
        {
            let mut d = lock(&self.dictation);
            if !std::mem::take(&mut d.on) && d.waiting.is_empty() {
                return;
            }
            d.stopped = true;
        }
        self.voice.dictate(false);
        self.show_dictation("");
    }

    /// The pill: that it is dictating, or why the words wait.
    fn show_dictation(&self, why: &str) {
        let now = {
            let mut d = lock(&self.dictation);
            let now = (d.on, why.to_string());
            if d.shown == now {
                return;
            }
            d.shown = now.clone();
            now
        };
        self.ui.emit("dictation", json!({"on": now.0, "text": now.1}));
    }

    fn give_back(&self, text: String) {
        if !text.trim().is_empty() {
            let text = format!("Not written, so here it is:\n\n{}", text.trim_start());
            self.ui.emit("reply", json!({"id": format!("dictated{}", sc_core::new_id()), "text": text, "done": true}));
        }
    }
}

/// Writes what was said, piece by piece, until the dictation ended and nothing waits any more.
async fn write(me: Arc<App>, round: u64) {
    let desk = me.desk();
    let order = async |o| match desk.call(Cmd::Pc(Pc::Field(o))).await {
        Ok(Reply::Pc(d)) => Ok(d),
        Ok(_) => Err("Hands gave an odd answer.".to_string()),
        Err(e) => Err(e),
    };
    // Hands restarted would not know the window any more, so a lost answer ends it.
    let mut lost = order(FieldOrder::Start).await.map(|d| me.show_dictation(if d.done { "" } else { &d.said })).err();
    while lost.is_none() {
        let part = {
            let mut d = lock(&me.dictation);
            if d.round != round {
                return;
            }
            if d.stopped {
                break;
            }
            let part = d.waiting.front().cloned();
            if part.is_none() && !d.on {
                break;
            }
            d.writing = part.is_some();
            d.sending += usize::from(part.is_some());
            part
        };
        let Some(part) = part else {
            tokio::time::sleep(Duration::from_millis(15)).await;
            continue;
        };
        let back = part == Part::Back;
        let r = order(match part.clone() {
            Part::Text(text) => FieldOrder::Write { text },
            _ => FieldOrder::Back,
        });
        let PcDone { done, said, near } = match r.await {
            Ok(d) => d,
            Err(e) => {
                lost = Some(e.clone());
                PcDone { done: false, said: e, near: vec![] }
            }
        };
        let rest = near.into_iter().next().map_or(part, Part::Text);
        let over = {
            let mut d = lock(&me.dictation);
            d.sending -= 1;
            if d.round != round {
                drop(d);
                return me.give_back(whole((!done && !back).then_some(rest)));
            }
            d.writing = false;
            match done || back {
                true => _ = d.waiting.pop_front(),
                false => d.waiting[0] = rest,
            }
            // A locked PC shows nobody a reply: the words wait for the person to come back.
            let away = me.locked();
            d.until.is_some_and(|t| Instant::now() >= t && !away)
        };
        if back && !done {
            me.toast(&said, "info");
            continue;
        }
        // Written, but Hands may have a word on it: it could not see the text in the box.
        let unsure = done && !back && !said.is_empty();
        if unsure && !lock(&me.dictation).on {
            me.toast(&said, "warn"); // the last words: the line of the dictation is about to go
        }
        me.show_dictation(if done && !unsure { "" } else { &said });
        if over && !done {
            break;
        }
        if !done {
            tokio::time::sleep(AGAIN).await;
        }
    }
    let left: Vec<Part> = {
        let mut d = lock(&me.dictation);
        if d.round != round {
            return;
        }
        d.waiting.drain(..).collect()
    };
    if let Some(e) = lost {
        me.dictation_ends();
        me.toast(&format!("Dictation ended: {e}"), "warn");
    }
    me.show_dictation("");
    me.give_back(whole(left));
}

#[cfg(test)]
#[path = "dictate_tests.rs"]
mod tests;
