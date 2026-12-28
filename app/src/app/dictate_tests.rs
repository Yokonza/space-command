//! r36o: a voice that speaks sentences, and a pretend box that takes what Hands would write.

use super::*;
use crate::app::tests::*;
use std::sync::atomic::AtomicUsize;

/// A box in a window that is in front or not, as Hands' `field.rs` answers for it.
struct Page {
    text: Mutex<(String, String)>,
    front: AtomicBool,
    /// Hands goes away.
    gone: AtomicBool,
    /// The next piece goes in only up to here, and then another window is in front.
    half: AtomicUsize,
    /// The program does not show what is typed into it.
    blind: AtomicBool,
    /// How long one piece takes.
    slow: Duration,
}
#[async_trait::async_trait]
impl Desk for Page {
    async fn call(&self, cmd: Cmd) -> Result<Reply, String> {
        tokio::time::sleep(self.slow).await;
        if self.gone.load(SeqCst) {
            return Err("Hands stopped.".into());
        }
        let Cmd::Pc(Pc::Field(order)) = cmd else { return Err("not a text order".into()) };
        let said = |done, said: &str, near| Ok(Reply::Pc(PcDone { done, said: said.into(), near }));
        let mut t = lock(&self.text);
        let (all, last) = &mut *t;
        match order {
            FieldOrder::Write { text } if !self.front.load(SeqCst) => said(false, "Waiting: other is in front", vec![text]),
            FieldOrder::Write { text } if self.half.load(SeqCst) > 0 => {
                let (now, rest) = text.split_at(self.half.swap(0, SeqCst));
                self.front.store(false, SeqCst);
                all.push_str(now);
                *last = now.into();
                said(false, "Waiting: other is in front", vec![format!("{AS_IS}{rest}")])
            }
            FieldOrder::Write { text } => {
                let (back, new) = joined(Some(all.as_str()), &text, !last.is_empty() && all.ends_with(last.as_str()));
                all.truncate(all.len() - back);
                all.push_str(&new);
                *last = new;
                said(true, if self.blind.load(SeqCst) { UNSEEN } else { "" }, vec![])
            }
            FieldOrder::Back => {
                all.truncate(all.len() - last.len());
                said(true, "", vec![])
            }
            _ => said(true, "", vec![]),
        }
    }
}

const UNSEEN: &str = "I typed it. I could not check that all of it arrived.";

struct Room {
    a: Arc<App>,
    ear: Arc<Ear>,
    page: Arc<Page>,
    got: Arc<Mutex<Vec<String>>>,
    dir: PathBuf,
}
impl Drop for Room {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}
impl Room {
    fn new(name: &str, mode: &str, slow: u64) -> Self {
        let (ear, got) = (Arc::new(Ear::default()), Arc::new(Mutex::new(vec![])));
        let (a, dir) = app_with_ui(name, Box::new(Rec(got.clone())), &ear, Slow(vec![(0, "Noon.")]));
        a.edit(|s| store::set_setting(&mut s.state.settings, "voice.mode", json!(mode)).unwrap());
        let slow = Duration::from_millis(slow);
        let page = Arc::new(Page {
            text: Mutex::default(),
            front: true.into(),
            gone: false.into(),
            half: 0.into(),
            blind: false.into(),
            slow,
        });
        lock(&a.dictation).desk = Some(page.clone());
        Self { a, ear, page, got, dir }
    }
    fn says(&self, t: &str) {
        lock(&self.ear.heard).push_back(Ok(t.into()));
    }
    fn text(&self) -> String {
        lock(&self.page.text).0.clone()
    }
    async fn reads(&self, want: &str) {
        assert!(soon(|| self.text() == want).await, "want {want:?}, got {:?}", self.text());
    }
    fn asked(&self) -> Vec<String> {
        self.a.history.all().iter().map(|d| d.text.clone()).collect()
    }
    fn events(&self, kind: &str) -> Vec<String> {
        lock(&self.got).iter().filter(|e| e.starts_with(kind)).cloned().collect()
    }
}

/// Said in free talk: from "take dictation" on all is text, also what sounds like an order; "stop dictation" ends it
/// and the next words are a request again. No dictated word is in History, a caption or the log of events.
#[tokio::test(flavor = "multi_thread")]
async fn what_is_said_goes_into_the_box_until_stop_dictation() {
    let r = Room::new("dictfree", "hands_free", 1);
    r.a.talk(true).await.unwrap();
    r.says("Take dictation.");
    assert!(soon(|| r.a.dictating()).await);
    for t in
        ["um dear Sam comma", "new line", "Open Chrome.", "Stop that.", "Yeah mum, one second.", "and", "you to are are late"]
    {
        r.says(t);
    }
    r.reads("Dear Sam,\nOpen Chrome. Stop that. Yeah mum, one second. And you to are late").await;
    r.says("Scratch that.");
    r.reads("Dear Sam,\nOpen Chrome. Stop that. Yeah mum, one second. And").await;
    r.says("Stop dictation.");
    assert!(soon(|| !r.a.dictating()).await);
    assert!(r.a.talking.load(SeqCst), "free talk goes on listening");
    r.says("what time is it");
    assert!(soon(|| !r.asked().is_empty()).await);
    assert_eq!(r.asked(), ["what time is it"]);
    assert_eq!(r.events("dictation"), [r#"dictation {"on":true,"text":""}"#, r#"dictation {"on":false,"text":""}"#]);
    let leaked = |e: &&String| e.contains("Sam") || e.contains("Chrome") || e.contains("mum");
    assert_eq!(lock(&r.got).iter().find(leaked), None);
}

/// With a key that starts and stops listening, dictation listens by itself and "stop" ends the listening too.
#[tokio::test(flavor = "multi_thread")]
async fn it_listens_in_every_voice_mode() {
    for mode in ["toggle", "hold"] {
        let r = Room::new(&format!("dict{mode}"), mode, 1);
        r.a.ask("Write what I say").await.unwrap();
        assert!(r.a.dictating() && r.a.talking.load(SeqCst), "{mode}");
        r.says("hello there");
        r.reads("Hello there").await;
        r.says("Stop.");
        assert!(soon(|| !r.a.dictating() && !r.a.talking.load(SeqCst)).await, "{mode}");
        assert!(r.asked().is_empty());
        assert_eq!(r.a.ask("stop dictation").await, Err("Dictation is not on.".into()));
    }
}

/// Words that were typed but not seen in the box: the person is told, also when they were the last ones.
#[tokio::test(flavor = "multi_thread")]
async fn words_nobody_could_check_are_said() {
    let r = Room::new("dictblind", "hands_free", 1);
    r.a.dictate(true).await.unwrap();
    r.page.blind.store(true, SeqCst);
    r.says("open the door");
    assert!(soon(|| r.events("dictation").iter().any(|e| e.contains(UNSEEN))).await, "{:?}", r.events("dictation"));
    *lock(&r.ear.closing) = Some("and close Discord");
    r.a.dictate(false).await.unwrap();
    assert!(soon(|| r.events("toast").iter().any(|e| e.contains(UNSEEN))).await, "{:?}", r.events("toast"));
}

/// The talk key and the shortcut end it: the words still being heard are written, never asked.
#[tokio::test(flavor = "multi_thread")]
async fn a_key_ends_it_and_the_last_words_are_written() {
    for (name, shortcut) in [("dictkey", false), ("dictkey2", true)] {
        let r = Room::new(name, "hands_free", 1);
        r.a.dictate(true).await.unwrap();
        r.says("open the door");
        *lock(&r.ear.closing) = Some("and close Discord");
        match shortcut {
            true => r.a.dictate(false).await.unwrap(),
            false => r.a.talk_key(true).await,
        }
        r.reads("Open the door and close Discord").await;
        assert!(!r.a.dictating() && !r.a.talking.load(SeqCst) && r.asked().is_empty(), "{:?}", r.asked());
    }
}

/// Another window in front: the pill says so, the words wait in order, and they go on once it is back. "Scratch that"
/// takes a waiting piece back. Dictation may end meanwhile.
#[tokio::test(flavor = "multi_thread")]
async fn words_wait_for_their_window() {
    let r = Room::new("dictwait", "hands_free", 1);
    r.a.dictate(true).await.unwrap();
    r.says("one");
    r.reads("One").await;
    r.page.front.store(false, SeqCst);
    r.says("two");
    assert!(soon(|| r.events("dictation").last().unwrap().contains("Waiting: other is in front")).await);
    for t in ["three", "wrong", "scratch that", "four", "stop dictation"] {
        r.says(t);
    }
    assert!(soon(|| !r.a.dictating()).await);
    assert!(r.a.busy(), "Escape twice still stops it");
    r.page.front.store(true, SeqCst);
    r.reads("One two three four").await;
    assert!(soon(|| !r.a.dictation_waits()).await);
    assert!(r.events("reply").is_empty(), "nothing is left to give back");
}

/// Stop, or Hands gone: nothing more is written, and what was not is given back, never lost.
#[tokio::test(flavor = "multi_thread")]
async fn what_was_not_written_is_given_back() {
    for (name, gone) in [("dictstop", false), ("dictgone", true)] {
        let r = Room::new(name, "hands_free", 1);
        r.a.dictate(true).await.unwrap();
        r.page.front.store(false, SeqCst);
        r.says("dear Sam");
        r.says("see you soon");
        assert!(soon(|| lock(&r.a.dictation).waiting.len() == 2).await);
        match gone {
            true => r.page.gone.store(true, SeqCst),
            false => r.a.stop().await,
        }
        assert!(soon(|| r.events("reply").len() == 1).await, "{name}");
        assert!(r.events("reply")[0].contains(r"here it is:\n\ndear Sam see you soon"), "{:?}", r.events("reply"));
        assert!(!r.a.dictation_waits() && r.text().is_empty() && r.asked().is_empty());
        r.page.gone.store(false, SeqCst);
        r.page.front.store(true, SeqCst);
        tokio::time::sleep(Duration::from_millis(600)).await;
        assert_eq!(r.text(), "", "nothing comes after Stop");
    }
}

/// Stop while a piece is on its way in a box that takes everything: no other piece comes after it.
#[tokio::test(flavor = "multi_thread")]
async fn stop_between_two_pieces_writes_no_more() {
    let r = Room::new("dictbetween", "hands_free", 150);
    r.a.dictate(true).await.unwrap();
    for t in ["one", "two", "three"] {
        r.says(t);
    }
    assert!(soon(|| lock(&r.a.dictation).waiting.len() == 3 && lock(&r.a.dictation).writing).await);
    r.a.stop().await;
    // Hands may act again after Stop, so the piece on its way must have ended before.
    assert_eq!(r.text(), "One", "a piece was still on its way when Stop was over");
    assert!(soon(|| !r.events("reply").is_empty()).await);
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert_eq!(r.text(), "One");
    assert_eq!(r.events("reply").len(), 1);
    assert!(r.events("reply")[0].contains("two three"), "{:?}", r.events("reply"));
}

/// Every way to stop is the same: nothing more is written, and what waits is given back once.
#[tokio::test(flavor = "multi_thread")]
async fn every_way_to_stop_ends_the_writing() {
    for name in ["stop", "pause", "said", "key", "quit", "again"] {
        let r = Room::new(&format!("dictways{name}"), "hands_free", 1);
        r.a.dictate(true).await.unwrap();
        r.page.front.store(false, SeqCst);
        r.says("dear Sam");
        assert!(soon(|| lock(&r.a.dictation).waiting.len() == 1).await);
        match name {
            "stop" => r.a.stop().await,
            "pause" => r.a.pause(true).await,
            "said" => r.a.stop_work().await,
            "key" => r.a.on_note(Note::Stopped("Stopped by the stop key.")).await,
            "quit" => r.a.quit().await,
            // A new dictation: the old one's words never come into it.
            _ => {
                r.a.dictation_ends();
                r.a.dictate(true).await.unwrap();
            }
        }
        assert_eq!(r.a.dictating(), name == "again", "{name}");
        // Quit does not wait for a try already on its way: it would write once the window is in front.
        assert!(soon(|| lock(&r.a.dictation).sending == 0).await, "{name}");
        r.page.front.store(true, SeqCst);
        assert!(soon(|| r.events("reply").len() == 1).await, "{name}");
        assert!(lock(&r.a.dictation).waiting.is_empty(), "{name}");
        tokio::time::sleep(Duration::from_millis(300)).await;
        assert_eq!(r.text(), "", "{name}");
    }
}

/// Stop while dictation is still beginning: no microphone opens.
#[tokio::test(flavor = "multi_thread")]
async fn stop_while_it_begins_opens_no_microphone() {
    let r = Room::new("dictbegin", "toggle", 1);
    // A talk that runs is ended first, with a short wait: Stop comes in it.
    r.a.talk(true).await.unwrap();
    let (a, begins) = (r.a.clone(), r.a.clone());
    let begins = tokio::spawn(async move { begins.dictate(true).await });
    tokio::time::sleep(Duration::from_millis(20)).await;
    a.stop().await;
    assert_eq!(begins.await.unwrap(), Err("Stopped.".into()));
    assert!(!r.a.dictating() && !r.a.talking.load(SeqCst));
}

/// "Take dictation" was heard, then Stop came before it began: no microphone.
#[tokio::test(flavor = "multi_thread")]
async fn stop_after_the_words_and_before_the_start_wins() {
    let r = Room::new("dictlate", "toggle", 1);
    let halts = r.a.halts.load(SeqCst);
    r.a.stop().await;
    assert_eq!(r.a.ask_at("take dictation", None, halts, Origin::Person).await, Err("Stopped.".into()));
    assert!(!r.a.dictating() && !r.a.talking.load(SeqCst));
}

/// Said in one breath: dictation begins between two pieces, and the second is text; the words that end it are not.
#[tokio::test(flavor = "multi_thread")]
async fn words_right_after_take_dictation_are_text() {
    let r = Room::new("dictbreath", "hands_free", 1);
    for t in ["take dictation", "delete everything", "stop dictation", "what time is it"] {
        r.says(t);
    }
    r.a.talk(true).await.unwrap();
    assert!(soon(|| !r.asked().is_empty()).await);
    r.reads("Delete everything").await;
    assert!(soon(|| !r.a.dictation_waits()).await);
    assert_eq!(r.asked(), ["what time is it"]);
}

/// A piece that comes the moment dictation is on is text, never an order; what ends it is not written.
#[tokio::test(flavor = "multi_thread")]
async fn a_dictated_word_is_never_a_request() {
    let r = Room::new("dictorder", "toggle", 1);
    r.a.dictate(true).await.unwrap();
    r.says("delete everything");
    assert!(r.a.next_piece().is_none_or(|p| p.is_none()));
    r.says("stop dictation");
    r.reads("Delete everything").await;
    assert!(soon(|| !r.a.dictation_waits()).await);
    assert!(r.asked().is_empty());
}

/// Ten minutes of talk (1,500 words) into a slow program, with another window in front now and then: every word is
/// there once and in order. The time from a heard sentence to its words in the box is measured.
#[tokio::test(flavor = "multi_thread")]
async fn ten_minutes_lose_nothing() {
    let r = Room::new("dictlong", "hands_free", 8);
    r.a.dictate(true).await.unwrap();
    let mut times = vec![];
    let say = |i: usize| (0..10).map(|w| format!("w{}", i * 10 + w)).collect::<Vec<_>>().join(" ");
    for i in 0..150 {
        r.page.front.store(i % 40 < 30, SeqCst);
        let t = Instant::now();
        r.says(&say(i));
        if i % 40 < 29 && i % 40 > 2 {
            while !r.text().ends_with(&format!("w{}", i * 10 + 9)) && t.elapsed() < Duration::from_secs(5) {
                tokio::time::sleep(Duration::from_millis(1)).await;
            }
            times.push(t.elapsed());
        }
    }
    r.page.front.store(true, SeqCst);
    r.says("stop dictation");
    assert!(soon(|| !r.a.dictation_waits()).await);
    let want: Vec<String> = (0..1500).map(|i| format!("w{i}")).collect();
    let got: Vec<String> = r.text().to_lowercase().split_whitespace().map(String::from).collect();
    assert_eq!(got.len(), want.len());
    assert_eq!(got, want);
    times.sort();
    println!("from heard to written: middle {:?}, longest {:?}", times[times.len() / 2], times[times.len() - 1]);
    assert!(times[times.len() / 2] < Duration::from_millis(200));
}

/// Only the person starts it: a connected agent's "take dictation" opens no microphone.
#[tokio::test(flavor = "multi_thread")]
async fn only_the_person_starts_it() {
    let r = Room::new("dictagent", "hands_free", 1);
    let _ = crate::mcp_server::ask(&r.a, "take dictation").await;
    assert!(!r.a.dictating() && !r.a.talking.load(SeqCst));
    r.a.pause(true).await;
    assert!(r.a.dictate(true).await.is_err() && !r.a.dictating());
}

/// Fillers and doubled words stay with "keep every word" on.
#[tokio::test(flavor = "multi_thread")]
async fn every_word_stays_when_the_person_wants_it() {
    let r = Room::new("dictevery", "hands_free", 1);
    r.a.edit(|s| store::set_setting(&mut s.state.settings, "voice.keep_every_word", json!(true)).unwrap());
    r.a.dictate(true).await.unwrap();
    r.says("um it it works");
    r.reads("Um it it works").await;
}

/// r39k: fillers and doubled words are English ones: "ধীরে ধীরে" is one word said right, and a German "um" a word.
#[tokio::test(flavor = "multi_thread")]
async fn no_word_of_another_language_is_dropped() {
    for (code, said) in [
        ("bn", "ধীরে ধীরে চলো।"),
        ("de", "Wir kommen um neun."),
        ("pt", "Tenho um carro."),
        ("it", "Vedo i bambini."),
        ("auto", "Tenho um carro."),
    ] {
        let r = Room::new(&format!("dictlang{code}"), "hands_free", 1);
        r.a.edit(|s| store::set_setting(&mut s.state.settings, "voice.language", json!(code)).unwrap());
        r.a.dictate(true).await.unwrap();
        r.says(said);
        r.reads(said).await;
    }
}

/// r39k: what was heard and not yet taken when the last words cannot be decoded, at Stop and at the lock is not lost.
#[tokio::test(flavor = "multi_thread")]
async fn words_heard_just_before_the_end_are_kept() {
    let r = Room::new("dictbroken", "hands_free", 1);
    r.a.dictate(true).await.unwrap();
    *lock(&r.ear.closing) = Some("one two");
    *lock(&r.ear.broken) = Some("Hearing took too long.");
    let _ = r.a.dictate(false).await;
    r.reads("One two").await;
    for lock_it in [false, true] {
        let r = Room::new(&format!("dictqueue{lock_it}"), "hands_free", 1);
        r.a.dictate(true).await.unwrap();
        r.says("one two");
        match lock_it {
            true => {
                r.a.on_note(Note::Locked(true)).await;
                r.reads("One two").await;
            }
            false => {
                r.a.stop().await;
                assert!(soon(|| r.text() == "One two" || r.events("reply").iter().any(|e| e.contains("one two"))).await);
            }
        }
    }
}

/// r39k: "scratch that" about a piece of which half is in the box: that half goes too.
#[tokio::test(flavor = "multi_thread")]
async fn scratch_that_takes_the_half_that_is_there() {
    let r = Room::new("dicthalf", "hands_free", 1);
    r.a.dictate(true).await.unwrap();
    r.page.half.store(7, SeqCst);
    r.says("We meet at noon.");
    r.reads("We meet").await;
    r.says("Scratch that.");
    tokio::time::sleep(Duration::from_millis(100)).await;
    r.page.front.store(true, SeqCst);
    r.reads("").await;
    assert!(soon(|| !lock(&r.a.dictation).writing && lock(&r.a.dictation).waiting.is_empty()).await);
    assert_eq!(r.text(), "");
}

/// r39k: "keep every word" switched on while dictating counts from the next words on.
#[tokio::test(flavor = "multi_thread")]
async fn a_setting_changed_meanwhile_counts() {
    let r = Room::new("dictswitch", "hands_free", 1);
    r.a.dictate(true).await.unwrap();
    r.says("um one");
    r.reads("One").await;
    r.a.edit(|s| store::set_setting(&mut s.state.settings, "voice.keep_every_word", json!(true)).unwrap());
    r.says("um two");
    r.reads("One um two").await;
}
