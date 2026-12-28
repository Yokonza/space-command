//! r33y: an agent's order takes the person's quick path under the agent's rules; a window by its title; a file named
//! with its folder that is not there gets one short question.

use async_trait::async_trait;
use sc_brain::access::Origin;
use sc_brain::desk::FakeDesk;
use sc_brain::model::{Answer, Cancel, Model, OnText, Request};
use sc_brain::planner::{Budget, Mode, Planner, Report};
use sc_brain::tools::{Kit, NoOneThere};
use sc_core::pc::{Pc, Place, What, WindowTo};
use sc_core::protocol::{Act, Cmd, Win};
use sc_core::step::{Action, FileOp};
use serde_json::{Value, json};
use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex};
use std::time::Duration;

#[derive(Default)]
struct NoAi(Mutex<usize>, bool);

#[async_trait]
impl Model for NoAi {
    fn name(&self) -> String {
        "no ai".into()
    }
    async fn ask(&self, _: &Request, _: OnText<'_>, _: &Cancel) -> Result<Answer, String> {
        *self.0.lock().unwrap() += 1;
        Err("the AI was asked".into())
    }
    fn small(&self) -> bool {
        self.1
    }
    fn most(&self, _: &Request) -> f64 {
        0.0
    }
}

fn planner(desk: &Arc<FakeDesk>, kit: &Arc<Kit>, origin: Origin) -> (Planner, Arc<NoAi>) {
    let ai = Arc::new(NoAi::default());
    let p = Planner {
        model: ai.clone(),
        vision: None,
        desk: desk.clone(),
        kit: kit.clone(),
        mode: Mode::Act,
        budget: Budget::default(),
        pictures: false,
        cancel: Arc::new(Cancel::default()),
        settings: json!({"control": {"access": "standard"}}),
        history: Default::default(),
        origin,
    };
    (p, ai)
}

fn kit() -> Arc<Kit> {
    Arc::new(Kit::new(Arc::new(HashMap::new()), Arc::new(NoOneThere), Arc::new(|_: &str, _: &Value| Ok(()))))
}

fn desk() -> Arc<FakeDesk> {
    let d = Arc::new(FakeDesk::default());
    *d.pc.lock().unwrap() = Some(VecDeque::new());
    d.more.lock().unwrap().push(Win {
        window: 50,
        title: "SC Notes".into(),
        program: "testwin.exe".into(),
        front: false,
        administrator: false,
        area: [0, 0, 400, 300],
        ours: false,
    });
    d
}

fn orders(d: &FakeDesk) -> Vec<Pc> {
    d.sent().into_iter().filter_map(|c| if let Cmd::Pc(p) = c { Some(p) } else { None }).collect()
}

async fn run(p: &Planner, text: &str) -> Report {
    p.run(text, None, &mut |_| {}).await
}

/// Hands has said what is installed (asked in the background on the first request).
async fn known(k: &Arc<Kit>) {
    let d = desk();
    let (p, _) = planner(&d, k, Origin::Person);
    run(&p, "hello").await;
    tokio::time::sleep(Duration::from_millis(20)).await;
}

#[tokio::test]
async fn an_agents_order_takes_the_quick_path() {
    let k = kit();
    known(&k).await;
    let d = desk();
    let (p, ai) = planner(&d, &k, Origin::Agent);
    let rep = run(&p, "open notepad").await;
    assert_eq!(orders(&d), vec![Pc::Open { what: What::App("Notepad".into()), place: Place::default() }], "{}", rep.reply);
    assert_eq!(*ai.0.lock().unwrap(), 0, "the AI was asked");
}

#[tokio::test]
async fn what_only_the_person_may_do_stays_so() {
    let k = kit();
    known(&k).await;
    let d = desk();
    let (p, _) = planner(&d, &k, Origin::Agent);
    let rep = run(&p, "shut down the pc").await;
    assert!(orders(&d).is_empty(), "{:?}", orders(&d));
    assert!(rep.reply.contains("only the person"), "{}", rep.reply);
}

#[tokio::test]
async fn a_window_by_its_title() {
    let k = kit();
    known(&k).await;
    for (text, to) in [("minimise sc notes", WindowTo::Smallest), ("put sc notes on the left half", WindowTo::Left)] {
        let d = desk();
        let (p, ai) = planner(&d, &k, Origin::Person);
        run(&p, text).await;
        assert_eq!(orders(&d), vec![Pc::Window { what: What::App("SC Notes".into()), to }], "{text}");
        assert_eq!(*ai.0.lock().unwrap(), 0, "{text}");
    }
}

/// r39zf: "I found no draft1.txt, draft2.txt and draft3.txt" though all three lay there (rename1 in the real app).
#[tokio::test]
async fn several_files_named_are_all_renamed_without_an_ai() {
    let dir = std::env::temp_dir().join(format!("sc-r39zf-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    for f in ["draft1.txt", "draft2.txt", "draft3.txt"] {
        std::fs::write(dir.join(f), b"x").unwrap();
    }
    for (origin, small) in [(Origin::Person, false), (Origin::Person, true), (Origin::Agent, true)] {
        let (d, k) = (desk(), kit());
        let (mut p, _) = planner(&d, &k, origin);
        let ai = Arc::new(NoAi(Mutex::new(0), small));
        p.model = ai.clone();
        let said = format!("rename draft1.txt, draft2.txt and draft3.txt in {} to jan.txt, feb.txt and mar.txt", dir.display());
        let rep = run(&p, &said).await;
        let ops: Vec<String> = d
            .sent()
            .into_iter()
            .filter_map(|c| match c {
                Cmd::Step { action: Act::Do(Action::File(FileOp::Rename { path, to })), .. } => {
                    Some(format!("{} {to}", path.file_name()?.to_string_lossy()))
                }
                _ => None,
            })
            .collect();
        assert_eq!(ops, ["draft1.txt jan.txt", "draft2.txt feb.txt", "draft3.txt mar.txt"], "{}", rep.reply);
        assert_eq!(rep.outcome, Some(sc_core::result::Outcome::Done), "{}", rep.reply);
        assert_eq!(*ai.0.lock().unwrap(), 0, "the AI was asked");
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

#[tokio::test]
async fn a_missing_file_gets_one_short_question() {
    let dir = std::env::temp_dir().join(format!("sc-r33y-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let (d, k) = (desk(), kit());
    let (p, ai) = planner(&d, &k, Origin::Person);
    let rep = run(&p, &format!("rename nope.txt to x.txt in {}", dir.display())).await;
    assert_eq!(rep.reply, format!("I found no nope.txt in {}. Which file do you mean?", dir.display()));
    assert!(!d.sent().iter().any(|c| matches!(c, Cmd::Step { .. })));
    assert_eq!(*ai.0.lock().unwrap(), 0);
    std::fs::remove_dir_all(&dir).unwrap();
}
