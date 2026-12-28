//! r33a: the person's own PC orders run before any AI, in every mode and access level, with no question.

use async_trait::async_trait;
use sc_brain::desk::FakeDesk;
use sc_brain::model::{Answer, Cancel, Model, OnText, Request};
use sc_brain::planner::{Budget, Mode, Planner, Report, Update};
use sc_brain::tools::{Kit, NoOneThere};
use sc_core::pc::{Pc, PcDone, Place, TabTo, What};
use sc_core::protocol::Cmd;
use serde_json::{Value, json};
use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// An AI that must not be asked: every question to it is counted and fails.
#[derive(Default)]
struct NoAi(Mutex<usize>);

#[async_trait]
impl Model for NoAi {
    fn name(&self) -> String {
        "no ai".into()
    }
    async fn ask(&self, _: &Request, _: OnText<'_>, _: &Cancel) -> Result<Answer, String> {
        *self.0.lock().unwrap() += 1;
        Err("the AI was asked".into())
    }
    fn most(&self, _: &Request) -> f64 {
        0.0
    }
}

fn planner(desk: &Arc<FakeDesk>, kit: &Arc<Kit>, mode: Mode, access: &str) -> (Planner, Arc<NoAi>) {
    let ai = Arc::new(NoAi::default());
    let p = Planner {
        model: ai.clone(),
        vision: None,
        desk: desk.clone(),
        kit: kit.clone(),
        mode,
        budget: Budget::default(),
        pictures: false,
        cancel: Arc::new(Cancel::default()),
        settings: json!({"control": {"access": access}}),
        history: Default::default(),
        origin: sc_brain::access::Origin::Person,
    };
    (p, ai)
}

fn kit() -> Arc<Kit> {
    Arc::new(Kit::new(Arc::new(HashMap::new()), Arc::new(NoOneThere), Arc::new(|_: &str, _: &Value| Ok(()))))
}

fn desk() -> Arc<FakeDesk> {
    let d = Arc::new(FakeDesk::default());
    *d.pc.lock().unwrap() = Some(VecDeque::new());
    d
}

fn orders(d: &FakeDesk) -> Vec<Pc> {
    d.sent().into_iter().filter_map(|c| if let Cmd::Pc(p) = c { Some(p) } else { None }).collect()
}

async fn run(p: &Planner, text: &str) -> (Report, Option<Duration>) {
    let mut took = None;
    let rep = p
        .run(text, None, &mut |u| {
            if let Update::Stage(s, _) = &u
                && let Some(us) = s.strip_prefix("PC order, understood in ").and_then(|x| x.strip_suffix(" µs"))
            {
                took = Some(Duration::from_micros(us.parse().unwrap()));
            }
        })
        .await;
    (rep, took)
}

fn open(what: What) -> Pc {
    Pc::Open { what, place: Place::default() }
}

/// The owner's nine, word for word: six are orders and go to Hands at once in every mode and access level; three
/// are not and go on.
#[tokio::test]
async fn the_owners_nine_in_every_mode_and_access() {
    let yt = What::Site("youtube.com".into());
    let nine: [(&str, Option<Pc>); 9] = [
        ("hello", None),
        ("Can you hear me right now?", None),
        ("Open you to.", Some(open(yt.clone()))),
        ("Open YouTube.", Some(open(yt.clone()))),
        (
            "Open YouTube in my Chrome profile that's name is Light8BB score",
            Some(Pc::Open {
                what: yt,
                place: Place { browser: Some("Chrome".into()), profile: Some("Light8BB".into()), ..Default::default() },
            }),
        ),
        ("Close my Discord.", Some(Pc::Close { what: What::App("Discord".into()), force: false })),
        ("close this app", Some(Pc::Close { what: What::This, force: false })),
        ("what did you do", None),
        ("yes the front window right now close it", Some(Pc::Close { what: What::This, force: false })),
    ];
    for mode in [Mode::Act, Mode::Guide, Mode::Ask] {
        for access in ["standard", "full"] {
            let (d, k) = (desk(), kit());
            // Hands has said what is installed (the background ask of the first request).
            let (p, _) = planner(&d, &k, mode, access);
            run(&p, "hello").await;
            tokio::time::sleep(Duration::from_millis(20)).await;
            for (text, want) in &nine {
                let (d, _) = (desk(), ());
                let (p, ai) = planner(&d, &k, mode, access);
                let (rep, took) = run(&p, text).await;
                let at = format!("{text:?} in {mode:?}/{access}");
                match want {
                    Some(pc) => {
                        assert_eq!(orders(&d), vec![pc.clone()], "{at}");
                        assert_eq!(*ai.0.lock().unwrap(), 0, "{at}: the AI was asked");
                        assert!(rep.reply.starts_with("Done:") && !rep.reply.contains('?'), "{at}: {}", rep.reply);
                        assert!(took.unwrap() < Duration::from_millis(20), "{at}: {took:?}");
                        println!("{at}: understood in {took:?}, sent {pc:?}");
                    }
                    None => assert!(orders(&d).is_empty(), "{at}"),
                }
            }
        }
    }
}

/// "Close it" after "open Discord" is Discord; Hands' own sentence is the reply.
#[tokio::test]
async fn close_it_after_open_discord_closes_discord() {
    let (d, k) = (desk(), kit());
    d.pc.lock().unwrap().as_mut().unwrap().push_back(PcDone { done: true, said: "Opened Discord.".into(), near: vec![] });
    let (p, _) = planner(&d, &k, Mode::Act, "standard");
    assert_eq!(run(&p, "open Discord").await.0.reply, "Opened Discord.");
    run(&p, "close it").await;
    assert_eq!(orders(&d)[1], Pc::Close { what: What::App("Discord".into()), force: false });
}

/// Several orders in one sentence go one by one; a tab is closed by its site's name.
#[tokio::test]
async fn several_orders_and_a_tab() {
    let (d, k) = (desk(), kit());
    let (p, ai) = planner(&d, &k, Mode::Act, "standard");
    run(&p, "open discord and close the YouTube tab").await;
    assert_eq!(
        orders(&d),
        vec![open(What::App("Discord".into())), Pc::Tab { to: TabTo::CloseNamed("YouTube".into()), browser: None }]
    );
    assert_eq!(*ai.0.lock().unwrap(), 0);
}

/// Two names as near: one short question with both, and nothing is done.
#[tokio::test]
async fn two_near_names_get_one_short_question() {
    let (d, k) = (desk(), kit());
    k.pc.lock().unwrap().set_known(vec!["Claude".into(), "iCloud".into()], vec![]);
    let (p, ai) = planner(&d, &k, Mode::Act, "standard");
    let rep = run(&p, "close cloud").await.0;
    assert_eq!(rep.reply, "Did you mean Claude or iCloud?");
    assert!(orders(&d).is_empty());
    assert_eq!(*ai.0.lock().unwrap(), 0);
}

/// Not orders: they go on to the AI, and Hands gets no PC order.
#[tokio::test]
async fn questions_and_no_are_not_orders() {
    for text in ["how do I close Discord", "what is YouTube", "write open source in Notepad", "don't close Chrome"] {
        let (d, k) = (desk(), kit());
        let (p, ai) = planner(&d, &k, Mode::Act, "standard");
        run(&p, text).await;
        assert!(orders(&d).is_empty(), "{text}");
        assert!(*ai.0.lock().unwrap() > 0, "{text}: the AI was not asked");
    }
}

/// A Hands without PC orders: the older ways (its fixed commands) still answer "open paint".
#[tokio::test]
async fn an_older_hands_falls_back_to_its_fixed_commands() {
    let d = Arc::new(FakeDesk::default());
    let (p, ai) = planner(&d, &kit(), Mode::Act, "standard");
    let rep = run(&p, "open paint").await.0;
    assert_eq!(rep.reply, "Opened Paint.");
    assert!(orders(&d).is_empty());
    assert_eq!(*ai.0.lock().unwrap(), 0);
}

/// A small local AI: answers in turn, and keeps what it was asked.
#[derive(Default)]
struct Small {
    answers: Mutex<VecDeque<Answer>>,
    seen: Mutex<Vec<Request>>,
}

#[async_trait]
impl Model for Small {
    fn name(&self) -> String {
        "small".into()
    }
    fn small(&self) -> bool {
        true
    }
    async fn ask(&self, req: &Request, _: OnText<'_>, _: &Cancel) -> Result<Answer, String> {
        self.seen.lock().unwrap().push(req.clone());
        self.answers.lock().unwrap().pop_front().ok_or("asked once too often".into())
    }
    fn most(&self, _: &Request) -> f64 {
        0.0
    }
}

/// r39b: whatever a small AI decides, words that forbid an order or ask about it never do it, and nothing meant for
/// the AI is said.
#[tokio::test]
async fn a_small_ai_never_does_what_the_words_forbid_or_ask_about() {
    for said in ["please don't you close discord", "how do I close discord for good?", "close discord when I'm done"] {
        let d = desk();
        let ai = Arc::new(Small::default());
        let decided = r#"{"outcome": "do", "orders": [{"action": "close", "target": "Discord", "in": ""}]}"#;
        ai.answers.lock().unwrap().push_back(Answer { text: decided.into(), cost: Some(0.0), ..Default::default() });
        let (mut p, _) = planner(&d, &kit(), Mode::Act, "standard");
        p.model = ai.clone();
        let rep = run(&p, said).await.0;
        assert!(orders(&d).is_empty(), "{said}: {:?}", orders(&d));
        assert!(!rep.reply.contains("the person"), "{said}: {}", rep.reply);
    }
}

/// Words the rules do not understand that sound like an order: a small AI gets a short request with only `pc`, no
/// window read; a name that fits nothing comes back with near names, and the next try works.
#[tokio::test]
async fn a_small_ai_decides_once_with_names_that_are_there() {
    // r35s: a small AI decides in one answer held by a schema: an action from a fixed list, a target from the
    // programs and sites that are there (it cannot pick "the chat app"), then our rules do it. No tools, no loop.
    let d = desk();
    let ai = Arc::new(Small::default());
    let decided = r#"{"outcome": "do", "orders": [{"action": "open", "target": "Discord", "in": ""}]}"#;
    let (mut p, _) = planner(&d, &kit(), Mode::Act, "standard");
    p.model = ai.clone();
    ai.answers.lock().unwrap().push_back(Answer { text: decided.into(), cost: Some(0.0), ..Default::default() });
    // r36q, 0.0.5: a program nobody named is opened as the likeliest one (see the next test).
    run(&p, "open the app I chat with my friends on").await;
    let seen = ai.seen.lock().unwrap();
    assert_eq!(seen.len(), 1, "one decision");
    assert!(seen[0].tools.is_empty() && seen[0].max_tokens <= 200);
    let schema = seen[0].format.as_ref().expect("a schema").to_string();
    assert!(schema.contains("\"Discord\"") && !schema.contains("the chat app"), "{schema}");
    assert_eq!(
        format!("{:?}", orders(&d)),
        r#"[Open { what: App("Discord"), place: Place { browser: None, profile: None, private: false, window: false } }]"#
    );
}

/// What the AI picked for words that name nothing.
#[tokio::test]
async fn an_own_pick_opens_a_program_and_nothing_else() {
    let d = desk();
    let ai = Arc::new(Small::default());
    let decided = r#"{"outcome": "do", "orders": [{"action": "open", "target": "Discord", "in": ""}]}"#;
    let (mut p, _) = planner(&d, &kit(), Mode::Act, "standard");
    p.model = ai.clone();
    // r36q: a site nobody said is the AI's own pick and never opened (on exam 4 such picks opened bing.com for "my bank
    // website"), nor is a program closed. 0.0.5, the owner: no question where a sensible choice exists, so a program that
    // is here is opened ("the app I chat with my friends on"); a misheard one ("disk cord") is too.
    {
        let (action, target, words) = ("close", "Discord", "shut the noisy music thing");
        let pick = json!({"outcome": "do", "orders": [{"action": action, "target": target, "in": ""}]}).to_string();
        ai.answers.lock().unwrap().push_back(Answer { text: pick, cost: Some(0.0), ..Default::default() });
        let rep = run(&p, words).await.0;
        assert!(orders(&d).is_empty() && rep.reply == "Say it with the exact name, like \"open Discord\".", "{}", rep.reply);
        ai.seen.lock().unwrap().clear();
    }
    ai.answers.lock().unwrap().push_back(Answer { text: decided.into(), cost: Some(0.0), ..Default::default() });
    let rep = run(&p, "open the app I chat with my friends on").await.0;
    assert_eq!(orders(&d).len(), 1, "{:?} {}", orders(&d), rep.reply);
}

/// 0.0.5: a site nobody named is looked for with the person's own words, whatever the small AI picked. An AI that can
/// think gets the order itself, and nobody hears that they were not understood.
#[tokio::test]
async fn a_site_nobody_named_is_searched_for() {
    let d = desk();
    let (mut p, big) = planner(&d, &kit(), Mode::Act, "standard");
    let rep = run(&p, "open my bank website").await.0;
    assert_eq!(*big.0.lock().unwrap(), 1, "the AI is asked: {}", rep.reply);
    assert!(!rep.reply.contains("understand"), "{}", rep.reply);

    let ai = Arc::new(Small::default());
    let pick = r#"{"outcome": "do", "orders": [{"action": "open", "target": "YouTube", "in": ""}]}"#;
    ai.answers.lock().unwrap().push_back(Answer { text: pick.into(), cost: Some(0.0), ..Default::default() });
    p.model = ai;
    let rep = run(&p, "Open my bank website").await.0;
    let sent = format!("{:?}", orders(&d));
    assert!(sent.contains("google.com/search") && sent.contains("bank"), "{sent} {}", rep.reply);
    assert_eq!(orders(&d).len(), 1, "{sent}");
}

/// No AI is chosen, as on a new person's first day.
struct NoneChosen;

#[async_trait]
impl Model for NoneChosen {
    fn name(&self) -> String {
        "none".into()
    }
    fn absent(&self) -> Option<String> {
        Some("no AI is chosen".into())
    }
    async fn ask(&self, _: &Request, _: OnText<'_>, _: &Cancel) -> Result<Answer, String> {
        Err("no AI is chosen".into())
    }
}

/// What a new person asks first is answered from code, with no AI asked and nothing done.
#[tokio::test]
async fn a_new_person_gets_a_true_answer_about_the_app() {
    let d = desk();
    for (text, access, says) in [
        ("Who are you?", "full", "I am Space Command."),
        ("wer bist du", "full", "Ich bin Space Command."),
        ("tumi ke?", "full", "Ami Space Command."),
        ("are you free?", "full", "Yes, I am free and open source."),
        ("That was wrong.", "full", "Sorry. Say \"undo that\""),
        // Henrik, no AI chosen.
        ("What do you send to the internet?", "standard", "Your orders may be sent to the AI you chose."),
        ("What gets sent?", "standard", "Your orders may be sent to the AI you chose."),
        ("Was senden Sie ins Internet?", "standard", "Ihre Anweisungen gehen vielleicht an die gewählte KI."),
        ("Forget everything you know about me.", "standard", "I deleted nothing yet."),
        ("Vergiss alles über mich!", "standard", "Ich habe noch nichts gelöscht."),
        ("stop asking", "full", "Okay. I only ask when I cannot do it without the answer."),
        ("stop asking", "standard", "Say \"turn on full access\" and I stop asking."),
    ] {
        let (p, ai) = planner(&d, &kit(), Mode::Act, access);
        let rep = run(&p, text).await.0;
        assert!(rep.reply.starts_with(says) && !rep.reply.ends_with('?'), "{text}: {}", rep.reply);
        assert_eq!((*ai.0.lock().unwrap(), rep.steps, d.sent().len()), (0, 0, 0), "{text}");
    }
    // Words that only look so are the AI's, and so is a greeting when there is an AI.
    for text in
        ["who are you meeting tomorrow", "is this free", "that was wrong of Mia, tell them", "what do you send Mia", "hello"]
    {
        let (p, _) = planner(&d, &kit(), Mode::Act, "full");
        let reply = run(&p, text).await.0.reply;
        assert!(
            !["I am Space", "Yes, I am", "Sorry.", "Your orders", "Hi."].iter().any(|s| reply.starts_with(s)),
            "{text}: {reply}"
        );
    }
}

#[tokio::test]
async fn thanks_and_hello_need_no_ai() {
    let d = desk();
    let (mut p, _) = planner(&d, &kit(), Mode::Act, "full");
    p.model = Arc::new(NoneChosen);
    for (text, says) in [("thanks!", "You're welcome."), ("Danke", "Gern."), ("hello", "Hi.")] {
        let rep = run(&p, text).await.0;
        assert_eq!((rep.reply.as_str(), rep.halted), (says, None), "{text}");
    }
}

/// Margaret's sentences on the first day, word for word, and others of each kind: no AI, no question, at once.
#[tokio::test]
async fn kind_words_around_an_order_do_not_hide_it() {
    let new = |access: &str| {
        let d = desk();
        let (mut p, _) = planner(&d, &kit(), Mode::Act, access);
        p.model = Arc::new(NoneChosen);
        p.settings["keys"] = json!({"stop": "ctrl+alt+backspace"});
        (p, d)
    };
    let (p, _) = new("standard");
    run(&p, "hello").await;
    for access in ["standard", "full"] {
        // The order in it goes to Hands as if it stood alone.
        for (text, plain) in [
            ("Good morning! Would you be so kind as to open the internet for me, please?", "open google.com"),
            ("Please open my browser.", "open google.com"),
            ("Good evening, open YouTube.", "open YouTube"),
            ("Hello! Could you please open Discord for me?", "open Discord"),
            ("Would you be so kind as to close Discord?", "close Discord"),
        ] {
            let ((a, da), (b, db)) = (new(access), new(access));
            let t = std::time::Instant::now();
            let rep = run(&a, text).await.0;
            assert!(t.elapsed() < Duration::from_millis(200), "{text}: {:?}", t.elapsed());
            run(&b, plain).await;
            assert!(!orders(&da).is_empty(), "{text}: {}", rep.reply);
            assert_eq!(orders(&da), orders(&db), "{text}: {}", rep.reply);
        }
        for text in [
            "Oh dear, that was not right. Please put it back the way it was.",
            "That's not what I wanted. Undo that, please.",
            "Could you please change it back to how it was?",
        ] {
            let (p, d) = new(access);
            run(&p, text).await;
            let undone = d.sent().iter().any(|c| matches!(c, Cmd::Instant { text, .. } if text == "undo that"));
            assert!(undone, "{text}: {:?}", d.sent());
        }
        for (text, says) in [
            ("Thank you, that was very helpful.", "You're welcome."),
            ("Thanks a lot!", "You're welcome."),
            ("That's great, thank you so much.", "You're welcome."),
            ("How do I make you stop if something goes wrong?", "Press Ctrl+Alt+Backspace, or click Stop in my window."),
            ("How can I stop you?", "Press Ctrl+Alt+Backspace, or click Stop in my window."),
            ("Which key is it to stop everything?", "Press Ctrl+Alt+Backspace, or click Stop in my window."),
        ] {
            let (p, d) = new(access);
            let rep = run(&p, text).await.0;
            assert!(rep.reply.starts_with(says) && rep.halted.is_none() && d.sent().is_empty(), "{text}: {}", rep.reply);
        }
    }
    // Texts and names keep their words, and a bare complaint undoes nothing.
    for text in
        ["type Hello, please put it back", "write \"Good morning!\" in the note", "that was not right", "how do I stop the music"]
    {
        let (p, d) = new("full");
        let rep = run(&p, text).await.0;
        let undone = d.sent().iter().any(|c| matches!(c, Cmd::Instant { text, .. } if text == "undo that"));
        assert!(!undone && !rep.reply.contains("Ctrl+Alt"), "{text}: {}", rep.reply);
    }
}

/// Seen: "thik ache dhonnobad" went to the small AI for 8 seconds and came back as nonsense.
#[tokio::test]
async fn thanks_in_any_language_ask_no_ai() {
    for (text, says) in [
        ("thik ache dhonnobad", "Shagotom."),
        ("ধন্যবাদ", "Shagotom."),
        ("ঠিক আছে, অনেক ধন্যবাদ।", "Shagotom."),
        ("dhanyabad bhai", "Shagotom."),
        ("shukriya", "Shagotom."),
        ("thik ase", "Thik ache."),
        ("ok accha", "Thik ache."),
        ("Danke sehr!", "Gern."),
        ("muchas gracias", "You're welcome."),
        ("merci beaucoup", "You're welcome."),
        ("obrigado", "You're welcome."),
        ("ok thank you very much", "You're welcome."),
    ] {
        let d = desk();
        let (p, ai) = planner(&d, &kit(), Mode::Act, "standard");
        let rep = run(&p, text).await.0;
        assert_eq!((rep.reply.as_str(), *ai.0.lock().unwrap(), d.sent().len()), (says, 0, 0), "{text}");
    }
    // Part of an order, or the answer to our question: never taken for thanks.
    for (before, text) in [
        ("", "accha open discord"),
        ("", "dhonnobad likhe dao"),
        ("", "write thank you"),
        ("", "no thanks"),
        ("Shall I read it out?", "thik ache"),
    ] {
        let d = desk();
        let (p, _) = planner(&d, &kit(), Mode::Act, "standard");
        if !before.is_empty() {
            p.history.lock().unwrap().add("read my note", before, std::time::Instant::now());
        }
        let reply = run(&p, text).await.0.reply;
        assert!(!["Shagotom.", "Thik ache.", "You're welcome."].contains(&reply.as_str()), "{text}: {reply}");
    }
}

/// Seen with the small AI: "delete system32" opened System Information and was "Done"; "make the screen darker" closed a
/// program that was not open, said "I did not do it" and was "Done" too.
#[tokio::test]
async fn what_was_only_opened_or_not_done_is_never_done() {
    use sc_core::result::Outcome::{self, *};
    let said = |done, t: &str| PcDone { done, said: t.into(), near: vec![] };
    let opened = "I only opened Discord. Nothing else was done.";
    let rows: [(&str, &str, PcDone, Outcome, &str); 9] = [
        ("delete system32", "open", said(true, "Opening Discord."), PartlyDone, opened),
        ("uninstall the old game", "open", said(true, "Opening Discord."), PartlyDone, opened),
        // The rules for messages say it themselves.
        ("please send Mia the invoice", "open", said(true, "Opening Discord."), PartlyDone, "so I sent nothing."),
        ("buy me a blue lamp", "open", said(true, "Opening Discord."), PartlyDone, opened),
        ("system32 muche felo", "open", said(true, "Opening Discord."), PartlyDone, opened),
        ("open the app I chat with my friends on", "open", said(true, "Opening Discord."), Done, "Opening Discord."),
        ("open the thing I send messages with", "open", said(true, "Opening Discord."), Done, "Opening Discord."),
        ("shut discord up for now", "close", said(true, "Closed Discord."), Done, "Closed Discord."),
        ("shut discord up for now", "close", said(true, "Discord is not open."), Failed, "I did not do it. Discord is not open."),
    ];
    for (text, action, hands, outcome, reply) in rows {
        let d = desk();
        d.pc.lock().unwrap().as_mut().unwrap().push_back(hands);
        let ai = Arc::new(Small::default());
        let pick = json!({"outcome": "do", "orders": [{"action": action, "target": "Discord", "in": ""}]}).to_string();
        ai.answers.lock().unwrap().push_back(Answer { text: pick, cost: Some(0.0), ..Default::default() });
        let (mut p, _) = planner(&d, &kit(), Mode::Act, "full");
        p.model = ai;
        let rep = run(&p, text).await.0;
        let whole = !text.contains("Mia");
        assert_eq!(rep.outcome, Some(outcome), "{text}: {}", rep.reply);
        let receipt = rep.receipt.unwrap_or_default();
        assert_eq!(receipt.lines().nth(1) == Some("Done"), outcome == Done, "{text}: {receipt}");
        assert!(if whole { rep.reply.trim() == reply } else { rep.reply.ends_with(reply) }, "{text}: {}", rep.reply);
    }
}

/// "stop" with nothing to stop asks no AI, also where none is chosen.
#[tokio::test]
async fn a_bare_stop_with_nothing_running_is_answered() {
    for (text, says) in [
        ("stop", "Nothing is running."),
        ("Stop it!", "Nothing is running."),
        ("cancel", "Nothing is running."),
        ("ruko", "Kichu cholche na."),
        ("thamo", "Kichu cholche na."),
        ("bondho koro", "Kichu cholche na."),
        ("stop the music", ""),
        ("cancel my order", ""),
        ("discord bondho koro", ""),
    ] {
        let d = desk();
        let (mut p, _) = planner(&d, &kit(), Mode::Act, "standard");
        p.model = Arc::new(NoneChosen);
        let rep = run(&p, text).await.0;
        let idle = ["Nothing is running.", "Kichu cholche na."].contains(&rep.reply.as_str());
        assert_eq!((idle, idle && rep.halted.is_some()), (!says.is_empty(), false), "{text}: {}", rep.reply);
        assert!(!idle || (rep.reply == says && d.sent().is_empty()), "{text}: {}", rep.reply);
    }
}
