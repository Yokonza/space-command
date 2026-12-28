//! r32h: ten short stories of a person on ordinary live pages. Each runs to its end on the fake desk, without
//! stopping or asking.

use async_trait::async_trait;
use sc_brain::desk::{Change, FakeDesk, Live};
use sc_brain::model::{Answer, Call, Cancel, Model, OnText, Request};
use sc_brain::planner::{Budget, Mode, Planner};
use sc_brain::tools::{Kit, NoOneThere};
use sc_core::protocol::{Cmd, Item};
use sc_core::step::Kind;
use serde_json::{Value, json};
use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex};

#[derive(Default)]
struct Scripted {
    answers: Mutex<VecDeque<Answer>>,
    seen: Mutex<Vec<Request>>,
}

#[async_trait]
impl Model for Scripted {
    fn name(&self) -> String {
        "scripted".into()
    }
    async fn ask(&self, req: &Request, on_text: OnText<'_>, _: &Cancel) -> Result<Answer, String> {
        self.seen.lock().unwrap().push(req.clone());
        let a = self.answers.lock().unwrap().pop_front().ok_or("asked once too often")?;
        on_text(&a.text);
        Ok(a)
    }
    fn most(&self, _: &Request) -> f64 {
        0.0
    }
}

fn ctl(n: u32, kind: Kind, name: &str, value: Option<&str>) -> Item {
    Item {
        n,
        kind,
        name: name.into(),
        value: value.map(String::from),
        area: [0, 0, 10, 10],
        enabled: true,
        on: None,
        password: false,
    }
}
fn tab(n: u32, name: &str, on: bool) -> Item {
    Item { on: Some(on), ..ctl(n, Kind::Tab, name, None) }
}
fn button(n: u32, name: &str) -> Item {
    ctl(n, Kind::Button, name, None)
}
fn edit(n: u32, name: &str) -> Item {
    ctl(n, Kind::Edit, name, Some(""))
}
fn address(at: &str) -> Item {
    ctl(90, Kind::Edit, "Address and search bar", Some(at))
}
/// A browser page: its one tab, its address and its controls.
fn page(title: &str, at: &str, mut controls: Vec<Item>) -> Vec<Item> {
    controls.extend([tab(91, title, true), address(at)]);
    controls
}

/// One AI answer: an act call with these steps (the control's kind and name, and the action), or plain words.
fn act(steps: &[(&str, &str, Value)]) -> Answer {
    let steps: Vec<Value> =
        steps.iter().map(|(k, n, a)| json!({"target": {"control": {"kind": k, "name": n}}, "action": {"do": a}})).collect();
    Answer {
        text: "On it.".into(),
        calls: vec![Call { id: "c1".into(), name: "act".into(), args: json!({ "steps": steps }) }],
        cost: Some(0.0),
        ..Default::default()
    }
}
fn done() -> Answer {
    Answer { text: "Done.".into(), cost: Some(0.0), ..Default::default() }
}
fn press() -> Value {
    json!("Press")
}
fn write(t: &str) -> Value {
    json!({ "SetText": t })
}
/// The whole page becomes another.
fn to(p: Vec<Item>) -> Change {
    Box::new(move |c| *c = p)
}

struct Story {
    name: &'static str,
    request: &'static str,
    page: Vec<Item>,
    leads: Vec<(&'static str, Change)>,
    live: Option<Live>,
    /// Rows out of sight that a search scrolls into view.
    hidden: Vec<Item>,
    answers: Vec<Answer>,
}

fn stories() -> Vec<Story> {
    let shop = |t: &str, at: &str, c: Vec<Item>| page(&format!("{t} - Shop"), &format!("shop.example/{at}"), c);
    vec![
        Story {
            name: "search and open a result",
            request: "type \"rust books\" in Search the web, press Search, then press Rust in Action",
            page: page("New tab", "", vec![edit(1, "Search the web"), button(2, "Search")]),
            leads: vec![
                (
                    "Search",
                    to(page(
                        "rust books - Search",
                        "search.example/?q=rust+books",
                        vec![ctl(3, Kind::Link, "Rust in Action", None), ctl(4, Kind::Link, "Programming Rust", None)],
                    )),
                ),
                ("Rust in Action", to(shop("Rust in Action", "rust-in-action", vec![button(5, "Add to cart")]))),
            ],
            live: None,
            hidden: vec![],
            answers: vec![
                act(&[("Edit", "Search the web", write("rust books")), ("Button", "Search", press())]),
                act(&[("Link", "Rust in Action", press())]),
                done(),
            ],
        },
        Story {
            name: "add to a cart and go on through three pages",
            request: "press Add to cart, press Checkout, then press Continue twice",
            page: shop("Kettle", "kettle", vec![button(1, "Add to cart")]),
            leads: vec![
                ("Add to cart", to(shop("Cart", "cart", vec![button(2, "Checkout")]))),
                ("Checkout", to(shop("Shipping", "shipping", vec![edit(3, "Street"), button(4, "Continue")]))),
                ("Continue", to(shop("Payment", "payment", vec![button(5, "Continue")]))),
                ("Continue", to(shop("Review order", "review", vec![button(6, "Place order")]))),
            ],
            live: None,
            hidden: vec![],
            answers: vec![
                act(&[("Button", "Add to cart", press())]),
                act(&[("Button", "Checkout", press())]),
                act(&[("Button", "Continue", press())]),
                act(&[("Button", "Continue", press())]),
                done(),
            ],
        },
        Story {
            name: "log in with a page that reloads",
            request: "type \"maya@example.com\" in Email, press Next, then press Sign in",
            page: page("Sign in - Library", "library.example/login", vec![edit(1, "Email"), button(2, "Next")]),
            leads: vec![
                // The same page reloads at another address with the password step.
                (
                    "Next",
                    to(page(
                        "Sign in - Library",
                        "library.example/login?step=2",
                        vec![ctl(3, Kind::Edit, "Password", Some("")), button(4, "Sign in")],
                    )),
                ),
                ("Sign in", to(page("Home - Library", "library.example/home", vec![ctl(5, Kind::Link, "My loans", None)]))),
            ],
            live: None,
            hidden: vec![],
            answers: vec![
                act(&[("Edit", "Email", write("maya@example.com")), ("Button", "Next", press())]),
                act(&[("Button", "Sign in", press())]),
                done(),
            ],
        },
        Story {
            name: "a mail written while new mail comes in",
            request: "press New mail, type \"ann@example.com\" in To, type \"Lunch\" in Subject, then press Send",
            page: page(
                "Inbox (3) - Mail",
                "mail.example/inbox",
                vec![button(1, "New mail"), ctl(9, Kind::ListItem, "Bob: hello", None)],
            ),
            leads: vec![(
                "New mail",
                Box::new(|c: &mut Vec<Item>| c.extend([edit(2, "To"), edit(3, "Subject"), button(4, "Send")])),
            )],
            live: Some(Box::new({
                let mut n = 3;
                move |c: &mut Vec<Item>| {
                    n += 1;
                    if let Some(t) = c.iter_mut().find(|i| i.kind == Kind::Tab) {
                        t.name = format!("Inbox ({n}) - Mail");
                    }
                    c.push(ctl(100 + n, Kind::ListItem, &format!("New mail {n}"), None));
                }
            })),
            hidden: vec![],
            answers: vec![
                act(&[("Button", "New mail", press())]),
                act(&[
                    ("Edit", "To", write("ann@example.com")),
                    ("Edit", "Subject", write("Lunch")),
                    ("Button", "Send", press()),
                ]),
                done(),
            ],
        },
        Story {
            name: "a long form with a drop-down that reloads",
            request: "type \"Maya Rahman\" in Name, type \"12 Lake Road\" in Street, choose Japan in Country, type \"100-0001\" in Postcode, then press Submit",
            page: page(
                "Apply - City",
                "city.example/apply",
                vec![
                    edit(1, "Name"),
                    edit(2, "Street"),
                    ctl(3, Kind::ComboBox, "Country", Some("Bangladesh")),
                    edit(4, "Postcode"),
                    button(5, "Submit"),
                ],
            ),
            leads: vec![
                // Choosing the country reloads the form for it: one more field, the rest kept.
                (
                    "Country",
                    Box::new(|c: &mut Vec<Item>| {
                        c.push(edit(6, "Prefecture"));
                        c.iter_mut().filter(|i| i.n == 90).for_each(|i| i.value = Some("city.example/apply?country=jp".into()));
                    }),
                ),
                (
                    "Submit",
                    to(page("Thank you - City", "city.example/done", vec![ctl(7, Kind::Other, "We got your form", None)])),
                ),
            ],
            live: None,
            hidden: vec![],
            answers: vec![
                act(&[
                    ("Edit", "Name", write("Maya Rahman")),
                    ("Edit", "Street", write("12 Lake Road")),
                    ("ComboBox", "Country", write("Japan")),
                ]),
                act(&[("Edit", "Postcode", write("100-0001")), ("Button", "Submit", press())]),
                done(),
            ],
        },
        Story {
            name: "a video page that starts the next video by itself",
            request: "turn on Captions, then press Like",
            page: page(
                "Cat video - Tube",
                "tube.example/watch?v=cat",
                vec![Item { on: Some(false), ..ctl(1, Kind::CheckBox, "Captions", None) }, button(2, "Like")],
            ),
            leads: vec![],
            // Once it is liked, the next video starts on its own.
            live: Some(Box::new({
                let mut reads_since = 0;
                move |c: &mut Vec<Item>| {
                    if !c.iter().any(|i| i.name == "Liked") {
                        return;
                    }
                    reads_since += 1;
                    if reads_since == 2 {
                        *c = page(
                            "Dog video - Tube",
                            "tube.example/watch?v=dog",
                            vec![Item { on: Some(false), ..ctl(1, Kind::CheckBox, "Captions", None) }, button(2, "Like")],
                        );
                    }
                }
            })),
            hidden: vec![],
            answers: vec![act(&[("CheckBox", "Captions", json!({"SetSwitch": true})), ("Button", "Like", press())]), done()],
        },
        Story {
            name: "a chat",
            request: "type \"On my way\" in Message, then press Send",
            page: page(
                "Team - Chat",
                "chat.example/team",
                vec![
                    ctl(1, Kind::Edit, "Message", Some("")),
                    button(2, "Send"),
                    ctl(10, Kind::ListItem, "Bob: where are you?", None),
                ],
            ),
            // Sending empties the box and shows the message.
            leads: vec![(
                "Send",
                Box::new(|c: &mut Vec<Item>| {
                    c.iter_mut().filter(|i| i.n == 1).for_each(|i| i.value = Some(String::new()));
                    c.push(ctl(11, Kind::ListItem, "Me: On my way", None));
                }),
            )],
            live: Some(Box::new({
                let mut n = 0;
                move |c: &mut Vec<Item>| {
                    n += 1;
                    c.push(ctl(200 + n, Kind::ListItem, &format!("Ann: message {n}"), None));
                }
            })),
            hidden: vec![],
            answers: vec![act(&[("Edit", "Message", write("On my way")), ("Button", "Send", press())]), done()],
        },
        Story {
            name: "a table that loads rows while scrolling",
            request: "press Order 57",
            page: shop("Orders", "orders", (1..=20).map(|i| ctl(i, Kind::ListItem, &format!("Order {i}"), None)).collect()),
            leads: vec![("Order 57", to(shop("Order 57", "orders/57", vec![button(60, "Track parcel")])))],
            // Each read loads more rows; the one asked for is found by a search, which scrolls it into view.
            live: Some(Box::new({
                let mut next = 21;
                move |c: &mut Vec<Item>| {
                    if c.iter().any(|i| i.name == "Order 20") && next < 50 {
                        c.extend((next..next + 5).map(|i| ctl(i, Kind::ListItem, &format!("Order {i}"), None)));
                        next += 5;
                    }
                }
            })),
            hidden: vec![ctl(57, Kind::ListItem, "Order 57", None)],
            answers: vec![act(&[("ListItem", "Order 57", press())]), done()],
        },
        Story {
            name: "a cookie bar",
            request: "press Weather",
            page: page(
                "News - Daily",
                "daily.example",
                vec![ctl(1, Kind::Other, "We use cookies", None), button(2, "Accept all"), ctl(3, Kind::Link, "Weather", None)],
            ),
            leads: vec![
                ("Accept all", Box::new(|c: &mut Vec<Item>| c.retain(|i| i.n != 1 && i.n != 2))),
                ("Weather", to(page("Weather - Daily", "daily.example/weather", vec![ctl(4, Kind::Other, "Sunny", None)]))),
            ],
            live: None,
            hidden: vec![],
            answers: vec![act(&[("Button", "Accept all", press())]), act(&[("Link", "Weather", press())]), done()],
        },
        Story {
            name: "a page that opens a new tab for the payment",
            request: "press Pay with card, type \"Maya Rahman\" in Cardholder name, then press Pay",
            page: shop("Checkout", "checkout", vec![button(1, "Pay with card")]),
            leads: vec![
                (
                    "Pay with card",
                    to(vec![
                        tab(91, "Checkout - Shop", false),
                        tab(92, "Payment - Pay", true),
                        ctl(90, Kind::Edit, "Address and search bar", Some("pay.example/session")),
                        edit(2, "Cardholder name"),
                        button(3, "Pay"),
                    ]),
                ),
                // The payment tab closes and the shop shows the order.
                ("Pay", to(shop("Order placed", "checkout/done", vec![ctl(4, Kind::Other, "Thank you", None)]))),
            ],
            live: None,
            hidden: vec![],
            answers: vec![
                act(&[("Button", "Pay with card", press())]),
                act(&[("Edit", "Cardholder name", write("Maya Rahman")), ("Button", "Pay", press())]),
                done(),
            ],
        },
    ]
}

#[tokio::test]
async fn ten_stories_on_live_pages_run_to_their_end() {
    let mut failed = vec![];
    for s in stories() {
        let steps = s
            .answers
            .iter()
            .map(|a| a.calls.iter().map(|c| c.args["steps"].as_array().map_or(0, Vec::len)).sum::<usize>())
            .sum::<usize>();
        let model = Arc::new(Scripted { answers: Mutex::new(s.answers.into()), ..Default::default() });
        let desk = Arc::new(FakeDesk::default());
        *desk.program.lock().unwrap() = Some("msedge.exe".into());
        *desk.controls.lock().unwrap() = s.page;
        *desk.leads.lock().unwrap() = s.leads.into_iter().map(|(n, c)| (n.to_string(), c)).collect();
        *desk.live.lock().unwrap() = s.live;
        *desk.hidden.lock().unwrap() = s.hidden.into_iter().map(|i| (i, vec![])).collect();
        let kit = Kit::new(Arc::new(HashMap::new()), Arc::new(NoOneThere), Arc::new(|_: &str, _: &Value| Ok(())));
        let p = Planner {
            model: model.clone(),
            vision: None,
            desk: desk.clone(),
            kit: Arc::new(kit),
            mode: Mode::Act,
            budget: Budget::default(),
            pictures: false,
            cancel: Arc::new(Cancel::default()),
            settings: json!({"overlay": {"text_size": 16}}),
            history: Default::default(),
            origin: sc_brain::access::Origin::Person,
        };
        let rep = p.run(s.request, None, &mut |_| {}).await;
        let sent = desk.sent().iter().filter(|c| matches!(c, Cmd::Step { .. })).count();
        let asked = desk.sent().iter().any(|c| matches!(c, Cmd::Confirm { .. }));
        if rep.halted.is_some() || asked || sent != steps || rep.outcome != Some(sc_core::result::Outcome::Done) {
            let told: Vec<String> = model.seen.lock().unwrap().last().map_or(vec![], |r| {
                r.msgs
                    .iter()
                    .filter_map(|m| if let sc_brain::model::Msg::Results(r) = m { Some(format!("{r:?}")) } else { None })
                    .collect()
            });
            failed.push(format!("{}: {sent}/{steps} steps, {:?}, {:?}, {:?}", s.name, rep.outcome, rep.halted, rep.reply));
            if std::env::var_os("STORY_DEBUG").is_some() {
                failed.push(told.join("\n"));
            }
        }
    }
    assert!(failed.is_empty(), "{}", failed.join("\n"));
}
