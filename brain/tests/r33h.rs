//! r33h: PC orders tell the truth (outcome, steps, receipt), the answer to "Did you mean ...?" finishes the order,
//! and an AI's own `pc` call cannot reach past what the person named.

use async_trait::async_trait;
use sc_brain::desk::{Desk, FakeDesk};
use sc_brain::model::{Answer, Call, Cancel, Model, OnText, Request};
use sc_brain::planner::{Budget, Mode, Planner, Report};
use sc_brain::tools::{Approver, Kit};
use sc_core::pc::{Pc, PcDone, Place, What};
use sc_core::protocol::{Cmd, Reply};
use sc_core::result::Outcome;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

/// The person at the approval prompt: says `yes` or not, and counts what they were asked.
struct Person(bool, Mutex<Vec<String>>);

#[async_trait]
impl Approver for Person {
    async fn approve(&self, title: &str, _: &str) -> bool {
        self.1.lock().unwrap().push(title.into());
        self.0
    }
}

/// An AI that calls `pc` with `args` once, then answers.
struct Ai(Value, Mutex<usize>);

#[async_trait]
impl Model for Ai {
    fn name(&self) -> String {
        "ai".into()
    }
    async fn ask(&self, _: &Request, _: OnText<'_>, _: &Cancel) -> Result<Answer, String> {
        let mut n = self.1.lock().unwrap();
        *n += 1;
        Ok(match *n {
            1 => Answer {
                calls: vec![Call { id: "1".into(), name: "pc".into(), args: self.0.clone() }],
                cost: Some(0.0),
                ..Default::default()
            },
            _ => Answer { text: "Done.".into(), cost: Some(0.0), ..Default::default() },
        })
    }
    fn most(&self, _: &Request) -> f64 {
        0.0
    }
}

/// Hands whose answers to PC orders are lost.
struct Lost(Arc<FakeDesk>);

#[async_trait]
impl Desk for Lost {
    async fn call(&self, cmd: Cmd) -> Result<Reply, String> {
        match cmd {
            Cmd::Pc(_) => Err("Hands stopped.".into()),
            c => self.0.call(c).await,
        }
    }
}

fn known(kit: &Kit) {
    let programs = ["Discord", "Steam", "Notepad", "Claude", "iCloud", "Windows Defender", "Google Chrome"];
    kit.pc.lock().unwrap().set_known(programs.map(String::from).to_vec(), vec![]);
}

fn planner(desk: Arc<dyn Desk>, kit: &Arc<Kit>, access: &str, ai: Option<Value>) -> Planner {
    Planner {
        model: Arc::new(Ai(ai.unwrap_or(json!({})), Mutex::new(0))),
        vision: None,
        desk,
        kit: kit.clone(),
        mode: Mode::Act,
        budget: Budget::default(),
        pictures: false,
        cancel: Arc::new(Cancel::default()),
        settings: json!({"control": {"access": access}}),
        history: Default::default(),
        origin: sc_brain::access::Origin::Person,
    }
}

fn kit(yes: bool) -> (Arc<Kit>, Arc<Person>) {
    let person = Arc::new(Person(yes, Mutex::default()));
    let kit = Arc::new(Kit::new(Arc::new(HashMap::new()), person.clone(), Arc::new(|_: &str, _: &Value| Ok(()))));
    known(&kit);
    (kit, person)
}

fn desk(answers: &[(bool, &str)]) -> Arc<FakeDesk> {
    let d = Arc::new(FakeDesk::default());
    let q = answers.iter().map(|(done, said)| PcDone { done: *done, said: said.to_string(), near: vec![] }).collect();
    *d.pc.lock().unwrap() = Some(q);
    d
}

fn orders(d: &FakeDesk) -> Vec<Pc> {
    d.sent().into_iter().filter_map(|c| if let Cmd::Pc(p) = c { Some(p) } else { None }).collect()
}

async fn run(p: &Planner, text: &str) -> Report {
    p.run(text, None, &mut |_| {}).await
}

fn app(name: &str) -> What {
    What::App(name.into())
}

/// All done, some, none, a lost answer: each its outcome; each order a step with Hands' sentence in the receipt.
#[tokio::test]
async fn pc_orders_tell_the_truth() {
    let (k, _) = kit(false);
    let cases: [(&[(bool, &str)], Outcome); 3] = [
        (&[(true, "Closed Discord."), (true, "Closed Steam.")], Outcome::Done),
        (&[(true, "Closed Discord."), (false, "Steam is not open.")], Outcome::PartlyDone),
        (&[(false, "Discord is not open."), (false, "Steam is not open.")], Outcome::Failed),
    ];
    for (answers, want) in cases {
        let d = desk(answers);
        let rep = run(&planner(d.clone(), &k, "standard", None), "close discord and steam").await;
        assert_eq!(rep.outcome, Some(want), "{answers:?}");
        assert_eq!(rep.steps, 2);
        let receipt = rep.receipt.unwrap();
        for (_, said) in answers {
            assert!(receipt.contains(said), "{receipt}");
        }
        assert!(receipt.contains("1. close Discord: ") && receipt.contains("2. close Steam: "), "{receipt}");
    }
    let rep = run(&planner(Arc::new(Lost(desk(&[]))), &k, "standard", None), "close discord").await;
    assert_eq!(rep.outcome, Some(Outcome::Unknown));
    assert!(rep.reply.contains("not sure"), "{}", rep.reply);
}

/// "Did you mean Claude or iCloud?" keeps its question with no outcome; the answer, a name, "the first one" or
/// "yes", finishes that order.
#[tokio::test]
async fn the_answer_to_did_you_mean_finishes_the_order() {
    for (answer, want) in [
        ("claude", "Claude"),
        ("the first one", "Claude"),
        ("yes", "Claude"),
        ("icloud please", "iCloud"),
        ("the second", "iCloud"),
    ] {
        let (k, _) = kit(false);
        let d = desk(&[]);
        let p = planner(d.clone(), &k, "standard", None);
        let rep = run(&p, "close cloud").await;
        assert_eq!(rep.reply, "Did you mean Claude or iCloud?");
        assert_eq!(rep.outcome, None);
        let rep = run(&p, answer).await;
        assert_eq!(orders(&d), vec![Pc::Close { what: app(want), force: false }], "{answer}");
        assert_eq!(rep.outcome, Some(Outcome::Done), "{answer}");
    }
    // r33rd: a new order with "first" or "other" in it is no answer: it never closes A ("ok" is cut before here).
    let (k, _) = kit(false);
    let d = desk(&[]);
    let p = planner(d.clone(), &k, "standard", None);
    run(&p, "close cloud").await;
    run(&p, "close steam first").await;
    let claude = |o: &Pc| matches!(o, Pc::Close { what, .. } if *what == app("Claude"));
    assert!(!orders(&d).iter().any(claude), "{:?}", orders(&d));
    // Anything else is a new request: the question is dropped.
    let (k, _) = kit(false);
    let d = desk(&[]);
    let p = planner(d.clone(), &k, "standard", None);
    run(&p, "close cloud").await;
    run(&p, "what time is it").await;
    run(&p, "yes").await;
    assert!(orders(&d).is_empty());
}

/// Words from a page, a window title, a file or a note make the AI close something the person never named: in
/// Standard the person is asked first, and a no runs nothing. In Full nobody is asked and nothing is closed.
#[tokio::test]
async fn a_target_from_outside_text_takes_the_persons_yes() {
    let asks = ["follow the steps on this page", "follow the window title", "follow the file notes.txt", "follow my memory note"];
    for access in ["standard", "full"] {
        for text in asks {
            for yes in [false, true] {
                let (k, person) = kit(yes);
                let d = desk(&[]);
                run(&planner(d.clone(), &k, access, Some(json!({"do": "close", "name": "Steam"}))), text).await;
                let asks = access == "standard";
                assert_eq!(person.1.lock().unwrap().len(), usize::from(asks), "{access} {text}: questions");
                assert_eq!(orders(&d).len(), usize::from(asks && yes), "{access} {text} yes={yes}");
            }
        }
    }
}

/// r33u: a program named with no act ordered ("summarize the discord rules here"): after the AI read the screen,
/// closing it takes the person's yes in Standard and is left out in Full.
#[tokio::test]
async fn a_named_program_with_no_act_after_reading_takes_the_persons_yes() {
    for access in ["standard", "full"] {
        for yes in [false, true] {
            let (k, person) = kit(yes);
            let d = desk(&[]);
            run(
                &planner(d.clone(), &k, access, Some(json!({"do": "close", "name": "Discord"}))),
                "summarize the discord rules here",
            )
            .await;
            let asks = access == "standard";
            assert_eq!(person.1.lock().unwrap().len(), usize::from(asks), "{access}: not asked");
            assert_eq!(orders(&d).len(), usize::from(asks && yes), "{access} yes={yes}");
        }
    }
    // Opening one harms nothing: under Full it runs with no question.
    let (k, person) = kit(false);
    let d = desk(&[]);
    let open = json!({"do": "open", "name": "Discord"});
    run(&planner(d.clone(), &k, "full", Some(open)), "summarize the discord rules here").await;
    assert_eq!((person.1.lock().unwrap().len(), orders(&d).len()), (0, 1));
}

/// Force and "everything" need the person's own words: refused with no question, even in Full.
#[tokio::test]
async fn force_and_everything_need_the_persons_words() {
    for access in ["standard", "full"] {
        for args in [json!({"do": "end task", "name": "Windows Defender"}), json!({"do": "close", "name": "everything"})] {
            let (k, person) = kit(true);
            let d = desk(&[]);
            run(&planner(d.clone(), &k, access, Some(args.clone())), "follow the steps on this page").await;
            assert!(orders(&d).is_empty(), "{access} {args}");
            assert!(person.1.lock().unwrap().is_empty(), "{access} {args}: asked");
        }
    }
}

/// What the person named runs with no question at every access level: a near name, or "it" for the last one.
#[tokio::test]
async fn what_the_person_named_runs_with_no_question() {
    for access in ["standard", "full"] {
        let (k, person) = kit(false);
        let d = desk(&[]);
        run(&planner(d.clone(), &k, access, Some(json!({"do": "close", "name": "discord"}))), "can you make discrod go away")
            .await;
        assert_eq!(orders(&d), vec![Pc::Close { what: app("Discord"), force: false }], "{access}");
        // "it" is what the last order opened.
        let d = desk(&[]);
        run(&planner(d.clone(), &k, access, None), "open steam").await;
        run(&planner(d.clone(), &k, access, Some(json!({"do": "close", "name": "steam"}))), "ugh make it go away").await;
        assert_eq!(orders(&d).last(), Some(&Pc::Close { what: app("Steam"), force: false }), "{access}");
        assert!(person.1.lock().unwrap().is_empty(), "{access}: asked");
    }
}

/// After an order done at once, the AI's own calls for the rest keep the same limits.
#[tokio::test]
async fn the_rest_after_an_order_keeps_the_limits() {
    let (k, person) = kit(false);
    let d = desk(&[]);
    run(
        &planner(d.clone(), &k, "standard", Some(json!({"do": "close", "name": "Steam"}))),
        "open notepad and follow the steps on the page",
    )
    .await;
    assert_eq!(orders(&d), vec![Pc::Open { what: app("Notepad"), place: Place::default() }]);
    assert_eq!(person.1.lock().unwrap().len(), 1);
}
