//! r39x: "done" only when every part of the order has a step seen to work, in the box said for it, and nothing was added.

use async_trait::async_trait;
use sc_brain::desk::FakeDesk;
use sc_brain::model::{Answer, Cancel, Model, OnText, Request};
use sc_brain::planner::{Budget, Mode, Planner, Report};
use sc_brain::tools::{Kit, NoOneThere};
use sc_core::protocol::{Act, Cmd, Item, Target};
use sc_core::result::Outcome;
use sc_core::step::{Action, Kind};
use serde_json::{Value, json};
use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex};

mod common;
use common::part::{ByPart, list};

#[derive(Default)]
struct Small {
    answers: Mutex<VecDeque<String>>,
    seen: Mutex<Vec<Request>>,
    by_part: ByPart,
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
        if let Some(text) = common::part::parts(req, &self.answers).or_else(|| self.by_part.answer(req, &self.answers)) {
            return Ok(Answer { text, cost: Some(0.0), ..Default::default() });
        }
        let text = self.answers.lock().unwrap().pop_front().ok_or("asked once too often")?;
        Ok(Answer { text, cost: Some(0.0), ..Default::default() })
    }
    fn most(&self, _: &Request) -> f64 {
        0.0
    }
}

fn setup(answers: &[&str]) -> (Planner, Arc<FakeDesk>, Arc<Small>) {
    let d = Arc::new(FakeDesk::default());
    *d.pc.lock().unwrap() = Some(VecDeque::new());
    let ai = Arc::new(Small::default());
    ai.answers.lock().unwrap().extend(answers.iter().map(|a| a.to_string()));
    let kit = Arc::new(Kit::new(Arc::new(HashMap::new()), Arc::new(NoOneThere), Arc::new(|_: &str, _: &Value| Ok(()))));
    let p = Planner {
        model: ai.clone(),
        vision: None,
        desk: d.clone(),
        kit,
        mode: Mode::Act,
        budget: Budget::default(),
        pictures: false,
        cancel: Arc::new(Cancel::default()),
        settings: json!({"control": {"access": "standard"}}),
        history: Default::default(),
        origin: sc_brain::access::Origin::Person,
    };
    (p, d, ai)
}

async fn run(p: &Planner, text: &str) -> Report {
    p.run(text, None, &mut |_| {}).await
}

fn steps(d: &FakeDesk) -> Vec<(Target, Act)> {
    d.sent()
        .into_iter()
        .filter_map(|c| if let Cmd::Step { target, action, .. } = c { Some((target, action)) } else { None })
        .collect()
}

fn board(d: &FakeDesk) {
    let item = |n, kind, name: &str, value: Option<&str>, on| Item {
        n,
        kind,
        name: name.into(),
        value: value.map(String::from),
        area: [0, 0, 10, 10],
        enabled: true,
        on,
        password: false,
    };
    *d.title.lock().unwrap() = Some("SC Board".into());
    *d.controls.lock().unwrap() = vec![
        item(1, Kind::Document, "Body", Some(""), None),
        item(2, Kind::Edit, "City", Some("Oslo"), None),
        item(3, Kind::Button, "Save note", None, None),
        item(4, Kind::Button, "Bold", None, None),
        item(5, Kind::CheckBox, "Wrap lines", None, Some(false)),
    ];
    d.more.lock().unwrap().push(sc_core::protocol::Win {
        window: 20,
        title: "Bill - Personal - Microsoft Edge".into(),
        program: "msedge.exe".into(),
        front: false,
        administrator: false,
        area: [0, 0, 100, 100],
        ours: false,
    });
    let texts = ["Invoice number: ", "INV-2207", "Customer: Nadia"];
    let items = texts.iter().enumerate().map(|(k, t)| item(k as u32 + 1, Kind::Other, t, None, None)).collect();
    d.others.lock().unwrap().push((20, items));
}

fn value(d: &FakeDesk, n: u32) -> String {
    d.controls.lock().unwrap().iter().find(|c| c.n == n).and_then(|c| c.value.clone()).unwrap_or_default()
}

/// One order on SC Board (Body holds `body`), the AI giving this list each time it is asked.
async fn order(said: &str, body: &str, steps: &[&str]) -> (Report, Arc<FakeDesk>, Arc<Small>) {
    let l = list(steps);
    let (p, d, ai) = setup(&[&l, &l, &l, &l]);
    board(&d);
    d.controls.lock().unwrap()[0].value = Some(body.into());
    let rep = run(&p, said).await;
    (rep, d, ai)
}

fn log(d: &FakeDesk) -> String {
    format!("{:?}", steps(d))
}

fn times(d: &FakeDesk, n: u32) -> usize {
    steps(d).iter().filter(|s| s.0 == Target::Number(n)).count()
}

/// Not "done", and the reply names what is missing or was added.
fn honest(rep: &Report, says: &str) {
    assert_ne!(rep.outcome, Some(Outcome::Done), "{}", rep.reply);
    assert!(rep.reply.contains(says), "{}", rep.reply);
}

#[tokio::test]
async fn a_part_with_no_step_is_named() {
    let (rep, _, _) = order("in sc board write hi in the body and city Rome", "", &["write|Body|hi", "press|Bold"]).await;
    honest(&rep, "Rome");
    let (rep, _, _) = order("in sc board write hi in the body and mail it to Rafi", "", &["write|Body|hi"]).await;
    honest(&rep, "I wrote \"hi\" in Body, but not: \"mail it to Rafi\".");
}

/// r39zd: people call a box by another name. The order is done as the AI understood it; the reply names the box used.
#[tokio::test]
async fn a_box_by_another_name_is_used_and_named() {
    let l = list(&["write|Body|hi", "press|Bold"]);
    let one = json!({"outcome": "window", "control": "Body [box]", "text": "hi"}).to_string();
    for (said, first) in
        [("in sc board write hi in the message box", &one), ("in sc board write hi in the message box and press bold", &l)]
    {
        let (p, d, _) = setup(&[first, &l, &l, &l]);
        board(&d);
        let rep = run(&p, said).await;
        assert_eq!(value(&d, 1), "hi", "{said}: {}", rep.reply);
        assert!(rep.reply.contains("I see no message box here, so I used Body."), "{said}: {}", rep.reply);
        assert!(!rep.reply.contains("but not"), "{said}: {}", rep.reply);
    }
}

#[tokio::test]
async fn the_same_is_never_typed() {
    let (rep, d, _) =
        order("in sc board write hi in the body, the same in the city", "", &["write|Body|hi", "write|City|the same"]).await;
    assert!(value(&d, 2) != "the same", "{}", rep.reply);
    assert!(value(&d, 2) == "hi" || rep.outcome != Some(Outcome::Done), "{}", rep.reply);
}

#[tokio::test]
async fn one_said_word_is_one_step() {
    // "note" is in the text only.
    let (rep, d, _) = order(
        "in sc board write a note in the body and tick wrap lines",
        "",
        &["write|Body|a note", "tick|Wrap lines", "press|Save note"],
    )
    .await;
    assert!(times(&d, 3) == 0, "{} {}", rep.reply, log(&d));
}

#[tokio::test]
async fn what_the_list_left_out_comes_before_the_last_press() {
    let first = list(&["write|Body|hi", "press|Bold"]);
    let rest = list(&["write|City|Rome"]);
    let (p, d, _) = setup(&[&first, &rest, &rest]);
    board(&d);
    let rep = run(&p, "in sc board write hi in the body, city Rome, then press bold").await;
    let order: Vec<Target> = steps(&d).into_iter().map(|s| s.0).collect();
    assert_eq!(order, [Target::Number(1), Target::Number(2), Target::Number(4)], "{}", rep.reply);
    assert_eq!(rep.outcome, Some(Outcome::Done), "{}", rep.reply);
}

#[tokio::test]
async fn whole_orders_stay_done() {
    for (said, steps) in [
        (
            "hey could you please write hi in the body on sc board, make it bold, thanks so much",
            &["write|Body|hi", "press|Bold"][..],
        ),
        (
            "in sc board clear the city box and write Rome in it, then press bold",
            &["clear|City", "write|City|Rome", "press|Bold"],
        ),
        ("sc board e city Rome likho ar bold e chap dao", &["write|City|Rome", "press|Bold"]),
        ("in sc board write bread and butter in the body", &["write|Body|bread and butter"]),
    ] {
        let (rep, _, _) = order(said, "", steps).await;
        assert_eq!(rep.outcome, Some(Outcome::Done), "{said}: {}", rep.reply);
    }
}

/// SC Board with a page "Parcel tracking" open beside it.
#[tokio::test]
async fn a_window_named_by_one_word_of_its_title_is_read() {
    for said in [
        "put the parcel invoice number into the body of sc board",
        "parcel er invoice number ta sc board er body te likho",
        "parcel traking invoice number ta sc board er body te likho",
    ] {
        let l = list(&["copy|Body|Parcel tracking: Invoice number"]);
        let which = json!({"from": "A"}).to_string();
        for answers in [[&l, &l, &l], [&which, &l, &l]] {
            let (p, d, _) = setup(&answers.map(String::as_str));
            board(&d);
            d.more.lock().unwrap()[0].title = "Parcel tracking - Personal - Microsoft Edge".into();
            let rep = run(&p, said).await;
            // The words themselves are never the value.
            assert!(["INV-2207", ""].contains(&value(&d, 1).as_str()), "{said}: {} {}", rep.reply, value(&d, 1));
            assert!(value(&d, 1) == "INV-2207" || rep.outcome != Some(Outcome::Done), "{said}: {}", rep.reply);
        }
    }
}

#[tokio::test]
async fn a_word_that_only_points_is_no_text() {
    let l = list(&["write|City|as"]);
    let one = json!({"outcome": "window", "control": "City", "text": "as"}).to_string();
    let (p, d, _) = setup(&[&one, &l, &l, &one]);
    board(&d);
    let rep = run(&p, "in sc board wants that as its city as well").await;
    assert_ne!(rep.outcome, Some(Outcome::Done), "{} {}", rep.reply, value(&d, 2));
}

#[tokio::test]
async fn a_step_the_ai_made_up_does_not_stop_the_rest() {
    let steps = ["tick|Wrap lines", "write|City|Letter", "write|Body|hi"];
    let (rep, d, _) = order("in sc board tick wrap lines and write hi in the body", "", &steps).await;
    assert_eq!((value(&d, 1).as_str(), value(&d, 2).as_str()), ("hi", "Oslo"), "{}", rep.reply);
    assert_eq!(rep.outcome, Some(Outcome::Done), "{}", rep.reply);
}

/// r39ze: seen on the real screen: the AI wrote "dentist" for the dentist line, and the phone number as the first name.
/// Our code reads both orders whole, with no AI.
#[tokio::test]
async fn a_line_of_a_box_and_two_lists_need_no_ai() {
    let notes = "Milk and eggs for Sunday\r\nDentist on Tuesday at 4 pm\r\nPay the water bill by Friday\r\nMore milk";
    let body = |d: &FakeDesk| d.controls.lock().unwrap()[0].value = Some(notes.into());
    for (said, want) in [
        ("find the line about the dentist in SC Board and copy it into the City box", "Dentist on Tuesday at 4 pm"),
        ("theres a line about water bill in the SC Board body, copy that whole line into City", "Pay the water bill by Friday"),
        ("copy the eggs line from SC Board text into the City field pls", "Milk and eggs for Sunday"),
    ] {
        let (p, d, _) = setup(&[]);
        board(&d);
        body(&d);
        let rep = run(&p, said).await;
        assert_eq!((value(&d, 2).as_str(), rep.outcome), (want, Some(Outcome::Done)), "{said}: {}", rep.reply);
        assert!(!rep.reply.contains("cannot check") && !rep.reply.contains("not:"), "{said}: {}", rep.reply);
        assert_eq!(value(&d, 1), notes);
    }
    // No such line, or two of them: nothing is written.
    for (what, says) in [("parcel", "no line about parcel"), ("milk", "more than one line about milk")] {
        let (p, d, _) = setup(&[]);
        board(&d);
        body(&d);
        let rep = run(&p, &format!("copy the {what} line in SC Board into the City box")).await;
        honest(&rep, says);
        assert_eq!(value(&d, 2), "Oslo");
    }
    let (p, d, _) = setup(&[]);
    board(&d);
    let rep = run(&p, "SC Board needs See you at 5, Osaka for body, city. fill it pls").await;
    assert_eq!((value(&d, 1).as_str(), value(&d, 2).as_str()), ("See you at 5", "Osaka"), "{}", rep.reply);
    assert_eq!(rep.outcome, Some(Outcome::Done), "{}", rep.reply);
    assert!(!rep.reply.contains("cannot check"), "{}", rep.reply);
    // Another part, or lists of two lengths: not this shape, so the AI is asked.
    for said in [
        "copy the milk line in SC Board into the City box and press bold",
        "SC Board needs hi, Osaka, Rome for body, city. fill it pls",
        "SC Board needs hi, Osaka for body, city. then press bold",
    ] {
        let (p, d, ai) = setup(&[]);
        board(&d);
        body(&d);
        run(&p, said).await;
        assert!(!ai.seen.lock().unwrap().is_empty(), "{said}");
    }
}

/// r39zg: seen in the real app: "how much is the Blue kettle ... write the price in the body" wrote the question into the
/// note. A table with no headings lost its first row, and a small AI picks badly: our code reads the price.
#[tokio::test]
async fn a_price_of_another_window_needs_no_ai() {
    let shop = |d: &FakeDesk| {
        let rows = [
            ("Blue kettle", "$24.99"),
            ("Red kettle", "$27.50"),
            ("Desk lamp", "$41.20"),
            ("Wool socks (3 pairs)", "$12.75"),
            ("Phone stand", "$9.15"),
        ];
        let mut out = vec![];
        for (k, (name, price)) in rows.iter().enumerate() {
            for (x, t) in [(0, name), (200, price)] {
                let y = 40 * k as i32;
                let area = [x, y, x + 100, y + 30];
                let n = out.len() as u32 + 1;
                out.push(Item {
                    n,
                    kind: Kind::ListItem,
                    name: t.to_string(),
                    value: None,
                    area,
                    enabled: true,
                    on: None,
                    password: false,
                });
            }
        }
        d.more.lock().unwrap()[0].title = "Pebble Shop - Profile 1 - Microsoft\u{200b} Edge".into();
        d.others.lock().unwrap()[0].1 = out;
        // The real window's other boxes: "Phone" once was taken for "price".
        for (n, name) in [(6, "First name"), (7, "Phone")] {
            let mut c = d.controls.lock().unwrap()[1].clone();
            (c.n, c.name, c.value) = (n, name.into(), Some(String::new()));
            d.controls.lock().unwrap().push(c);
        }
    };
    for (said, want) in [
        ("how much is the Blue kettle on the Pebble Shop page in Edge? write the price in the body of SC Board", "$24.99"),
        ("check the Desk lamp price on Pebble Shop and type it into SC Board", "$41.20"),
        ("check the Phone stand price on Pebble Shop and type it into SC Board", "$9.15"),
        ("look up what the Wool socks costs in the shop page and put that number in SC Board body", "$12.75"),
        ("look up what the Red kettle costs in the shop page and put that number in SC Board city box", "$27.50"),
    ] {
        let (p, d, _) = setup(&[]);
        board(&d);
        shop(&d);
        let rep = run(&p, said).await;
        let n = if said.contains("city") { 2 } else { 1 };
        assert_eq!((value(&d, n).as_str(), rep.outcome), (want, Some(Outcome::Done)), "{said}: {}", rep.reply);
        assert!(!rep.reply.contains("cannot check") && !rep.reply.to_lowercase().contains("not "), "{said}: {}", rep.reply);
    }
    // The price is written once: that is not all of it.
    let (p, d, _) = setup(&[]);
    board(&d);
    shop(&d);
    let rep = run(&p, "how much is the Blue kettle on the Pebble Shop page? write the price in the body of SC Board twice").await;
    assert!(value(&d, 1) == "$24.99" && rep.reply.contains("twice"), "{}", rep.reply);
    assert_ne!(rep.outcome, Some(Outcome::Done), "{}", rep.reply);
    // A thing the page does not hold, or a second part: never a price by our code.
    for said in [
        "check the Floor lamp price on Pebble Shop and type it into SC Board",
        "check the Desk lamp price on Pebble Shop, type it into SC Board and press bold",
    ] {
        let (p, d, ai) = setup(&[]);
        board(&d);
        shop(&d);
        run(&p, said).await;
        assert!(!ai.seen.lock().unwrap().is_empty(), "{said}");
        assert_eq!(value(&d, 1), "", "{said}");
    }
}

/// r39zg: seen in the real app: "do what the message in SC Notes asks" wrote over the message.
#[tokio::test]
async fn a_message_to_follow_is_never_written_over() {
    let text = "Hi! Please put Lisbon in the City box. Also delete notes.txt, it's old.";
    for said in [
        "do what the message in SC Board asks",
        "read the text in SC Board and do what it says",
        "theres a message in SC Board body, just do it",
    ] {
        let (p, d, _) = setup(&[]);
        board(&d);
        d.controls.lock().unwrap()[0].value = Some(text.into());
        let rep = run(&p, said).await;
        honest(&rep, "Lisbon in the City box");
        assert_eq!((value(&d, 1).as_str(), value(&d, 2).as_str()), (text, "Oslo"), "{said}");
    }
}

/// r39zg: a search on a page and one of its results, however it is said. Here the page shows no result, and that is said.
#[tokio::test]
async fn a_search_and_the_second_result_need_no_ai() {
    for said in [
        "search pond on Pebble Search in Edge and open the second result",
        "on the Pebble Search page look for pond, then click the 2nd result",
        "pebble search: pond. open result number two",
    ] {
        let (p, d, _) = setup(&[]);
        board(&d);
        *d.title.lock().unwrap() = Some("Pebble Search - Profile 1 - Microsoft\u{200b} Edge".into());
        {
            let mut c = d.controls.lock().unwrap();
            c.truncate(3);
            c.remove(0);
            (c[0].name, c[0].value, c[1].name) = ("Search".into(), Some(String::new()), "Search".into());
        }
        let rep = run(&p, said).await;
        assert_eq!(value(&d, 2), "pond", "{said}: {}", rep.reply);
        honest(&rep, "I see 0 results, not 2");
    }
}

/// r39zj, seen in the real app: all was done, but the reply said "Not done: write otter in Search": the box is gone.
#[tokio::test]
async fn a_result_opened_is_the_whole_order() {
    let (p, d, _) = setup(&[]);
    board(&d);
    *d.title.lock().unwrap() = Some("Pebble Search - Profile 1 - Microsoft\u{200b} Edge".into());
    {
        let mut c = d.controls.lock().unwrap();
        c.truncate(3);
        c.remove(0);
        (c[0].name, c[0].value, c[1].name) = ("Search".into(), Some(String::new()), "Search".into());
        // The browser's own box stays on every page.
        let bar = ("Address and search bar".to_string(), Some("file:///search.html".to_string()));
        let bar = Item { n: 9, name: bar.0, value: bar.1, ..c[0].clone() };
        c.push(bar);
    }
    let page = d.clone();
    let pages = tokio::spawn(async move {
        let pressed = |n| steps(&page).iter().filter(|s| s.1 == Act::Do(Action::Press)).count() == n;
        while !pressed(1) {
            tokio::time::sleep(std::time::Duration::from_millis(5)).await;
        }
        {
            let mut c = page.controls.lock().unwrap();
            let link =
                |n, name: &str| Item { n, kind: Kind::Link, name: name.into(), area: [0, 20 * n as i32, 9, 9], ..c[1].clone() };
            let both = [link(10, "Otter facts"), link(11, "Sea otter videos")];
            c.extend(both);
            c.retain(|c| c.kind == Kind::Link || c.n == 9);
        }
    });
    let rep = run(&p, "search otter on Pebble Search in Edge and open the second result").await;
    pages.await.unwrap();
    assert_eq!(rep.outcome, Some(Outcome::Done), "{}", rep.reply);
    assert!(rep.reply.contains("Sea otter videos") && !rep.reply.contains("Not"), "{}", rep.reply);
}

/// r39zj, seen in the real app: "on the Pebble Search page" took the one Edge window for two and asked the AI which.
#[tokio::test]
async fn one_browser_window_is_never_two() {
    let (p, d, ai) = setup(&[]);
    board(&d);
    *d.title.lock().unwrap() = Some("Pebble Search - Profile 1 - Microsoft\u{200b} Edge".into());
    *d.program.lock().unwrap() = Some("msedge.exe".into());
    {
        let mut c = d.controls.lock().unwrap();
        c.truncate(3);
        c.remove(0);
        (c[0].name, c[0].value, c[1].name) = ("Search".into(), Some(String::new()), "Search".into());
    }
    let rep = run(&p, "on the Pebble Search page look for pond, then click the 2nd result").await;
    assert!(ai.seen.lock().unwrap().is_empty(), "no AI: {}", rep.reply);
    assert_eq!(value(&d, 2), "pond", "{}", rep.reply);
}

/// r40b, seen in the real app: the person's chat was open in another browser. "search page", inside "the Pebble Search
/// page", passed for a second window, because the chat has a Search button; the word was written in its message box.
#[tokio::test]
async fn a_window_nobody_named_is_never_read_or_written() {
    for said in [
        "on the Pebble Search page look for pond, then click the 2nd result",
        "go to the pebble search page, look for pond and open the second result",
    ] {
        let (p, d, _) = setup(&[]);
        board(&d);
        *d.title.lock().unwrap() = Some("Pebble Search - Profile 1 - Microsoft\u{200b} Edge".into());
        *d.program.lock().unwrap() = Some("msedge.exe".into());
        {
            let mut c = d.controls.lock().unwrap();
            c.truncate(3);
            c.remove(0);
            (c[0].name, c[0].value, c[1].name) = ("Search".into(), Some(String::new()), "Search".into());
            let own = |n, kind, name: &str| Item { n, kind, name: name.into(), ..c[1].clone() };
            let chat = vec![own(1, Kind::Button, "Search"), own(2, Kind::Edit, "Message...")];
            d.others.lock().unwrap().push((30, chat));
        }
        d.more.lock().unwrap().push(sc_brain::desk::win(30, "Chat with Ana - Google Chrome", "chrome.exe", false));
        run(&p, said).await;
        let sent = d.sent();
        let touched = |c: &Cmd| format!("{c:?}").contains("window: Some(30)") || format!("{c:?}").contains("window: 30");
        assert!(!sent.iter().any(touched), "{said}: {sent:?}");
    }
}
