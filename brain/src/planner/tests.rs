//! Tests of the planner's own helpers: cutting text, pages and tabs, steps and pictures.

/// r31j: the text a phrase writes is found in the phrase itself; a lower-case copy of "İ" is longer.
#[test]
fn a_phrase_with_any_letters_is_cut_where_it_says() {
    let call = |p: &str| crate::model::Call { id: "1".into(), name: "system_app".into(), args: serde_json::json!({"phrase": p}) };
    assert_eq!(super::outgoing(&call("İİİ WRITE milk in a new note"), Mode::Act), "milk in a new note");
    assert_eq!(super::outgoing(&call("Write İstanbul trip in a new note"), Mode::Act), "İstanbul trip in a new note");
    assert_eq!(super::outgoing(&call("open paint"), Mode::Act), "");
}

/// r10a2: the AI is told to name each field it fills ("City: Dhaka"), as Hands' replay expects.
/// r25g: "every weekday at 9:00 run X" said another way still reaches the app's schedule, in every mode.
#[test]
fn schedule_is_offered_in_every_mode() {
    for m in [Mode::Act, Mode::Guide, Mode::Ask] {
        for blind in [false, true] {
            assert!(super::offered(m, blind, false, false).iter().any(|t| t.name == "schedule"), "{m:?} {blind}");
        }
    }
}

#[test]
fn run_routine_asks_for_field_colon_text() {
    let tools = super::desk_tools(Mode::Act, false, false);
    let t = tools.iter().find(|t| t.name == "run_routine").unwrap();
    assert!(t.about.contains("\"Field: text\"") && t.about.contains("City: Dhaka"), "{}", t.about);
    assert!(t.schema["properties"]["texts"]["description"].as_str().unwrap().contains("Field: text"));
}

/// Review 9b, #9: the task's own tab decides; without tabs the shared page print decides.
#[test]
fn same_page_needs_the_tasks_own_tab() {
    let sc = |program: &str, title: &str, tabs: &[(&str, bool)]| super::Screen {
        read: 1,
        window: 1,
        title: title.into(),
        program: program.into(),
        controls: tabs
            .iter()
            .map(|(n, on)| Item {
                n: 1,
                kind: Kind::Tab,
                name: (*n).into(),
                value: None,
                area: [0; 4],
                enabled: true,
                on: Some(*on),
                password: false,
            })
            // r17d: a control to know the page by when no tab is read.
            .chain(tabs.is_empty().then(|| Item {
                n: 1,
                kind: Kind::Button,
                name: "Home".into(),
                value: None,
                area: [0; 4],
                enabled: true,
                on: None,
                password: false,
            }))
            .collect(),
        bound: None,
        known: vec![],
        real: vec![],
        top: 0,
        diffs: 0,
        rows: String::new(),
        first: None,
        led: None,
        ran: false,
    };
    let edge = r"C:\x\msedge.exe";
    assert!(!super::same_page(&sc(edge, "Orders", &[]), &sc(edge, "Shop", &[])), "no tab info: the title decides");
    // r32b: no tabs and no address (an installed web app): an unread count in brackets is not the page.
    assert!(super::same_page(&sc(edge, "Inbox (3)", &[]), &sc(edge, "Inbox (4)", &[])));
    assert!(super::same_page(&sc(edge, "(3) Inbox", &[]), &sc(edge, "(12) Inbox", &[])));
    // r32b P4: an installed web app; private text (`first_page`) drops only a count at the very start.
    for (a, b) in [("(3) WhatsApp", "(4) WhatsApp"), ("Inbox (3) - Mail", "Inbox (4) - Mail")] {
        assert!(super::same_page(&sc(edge, a, &[]), &sc(edge, b, &[])), "{a}");
    }
    assert!(super::first_page(&sc(edge, "(3) WhatsApp", &[]), &sc(edge, "(4) WhatsApp", &[])));
    assert!(!super::first_page(&sc(edge, "Invoice (123)", &[]), &sc(edge, "Invoice (456)", &[])));
    // Review 10, #5: digits outside brackets name the document.
    assert!(!super::same_page(&sc(edge, "Invoice 123", &[]), &sc(edge, "Invoice 456", &[])));
    assert!(!super::same_page(&sc(edge, "A", &[("Invoice 123", true)]), &sc(edge, "A", &[("Invoice 456", true)])));
    assert!(!super::same_page(&sc(edge, "A", &[("Orders", false)]), &sc(edge, "A", &[("Orders", false)])), "none chosen");
    assert!(super::same_page(&sc("notepad.exe", "A", &[("x", true)]), &sc("notepad.exe", "B", &[("y", true)])));
    // r15a: two tabs with one title are told apart by their place among the tabs of that title.
    let twins = |first: bool| sc(edge, "A", &[("Orders", first), ("Orders", !first)]);
    assert!(!super::same_page(&twins(true), &twins(false)), "the other Orders tab");
    assert!(super::same_page(&twins(true), &twins(true)));
    // F-14: a tab before it closed, one moved, or a second of that name opened: more than one fits, so not the same.
    assert!(!super::same_page(&sc(edge, "A", &[("Mail", false), ("Orders", true), ("Orders", false)]), &twins(true)));
    let moved = sc(edge, "A", &[("Orders", true), ("Mail", false), ("Orders", false)]);
    assert!(!super::same_page(&sc(edge, "A", &[("Orders", true), ("Orders", false), ("Mail", false)]), &moved));
    assert!(!super::same_page(&sc(edge, "A", &[("Orders", true)]), &twins(true)), "a second Orders opened");
    // One tab of that name: other tabs may open, close or move.
    assert!(super::same_page(&sc(edge, "A", &[("Mail", false), ("Orders", true)]), &sc(edge, "A", &[("Orders", true)])));
}

/// r17d: with no tab list, a browser page keeps its window, address and identity values, and over half its
/// old control names; with nothing to tell pages apart, it is not the same.
#[test]
fn same_title_without_tabs_needs_the_page_print() {
    let item = |kind: Kind, name: &str, value: Option<&str>| Item {
        n: 1,
        kind,
        name: name.into(),
        value: value.map(Into::into),
        area: [0; 4],
        enabled: true,
        on: None,
        password: false,
    };
    let sc = |window: u64, url: &str, extra: &[&str]| super::Screen {
        read: 1,
        window,
        title: "Orders".into(),
        program: "msedge.exe".into(),
        controls: std::iter::once(item(Kind::Edit, "Address and search bar", Some(url)))
            .chain(extra.iter().map(|n| item(Kind::Button, n, None)))
            .filter(|c| c.value.as_deref() != Some(""))
            .collect(),
        bound: None,
        known: vec![],
        real: vec![],
        top: 0,
        diffs: 0,
        rows: String::new(),
        first: None,
        led: None,
        ran: false,
    };
    assert!(super::same_page(&sc(1, "shop/1", &["Pay"]), &sc(1, "shop/1", &["Pay"])));
    assert!(!super::same_page(&sc(1, "shop/1", &["Pay"]), &sc(1, "shop/2", &["Pay"])), "other address");
    assert!(!super::same_page(&sc(1, "shop/1", &["Pay"]), &sc(1, "shop/1", &["Refund"])), "other controls");
    assert!(!super::same_page(&sc(1, "shop/1", &["Pay"]), &sc(2, "shop/1", &["Pay"])), "other window");
    assert!(!super::same_page(&sc(1, "", &[]), &sc(1, "", &[])), "nothing to tell them apart");
}

fn browser_control(n: u32, kind: Kind, name: &str, value: Option<&str>) -> Item {
    Item { n, kind, name: name.into(), value: value.map(Into::into), area: [0; 4], enabled: true, on: None, password: false }
}

fn browser_page(controls: Vec<Item>) -> super::Screen {
    super::Screen {
        read: 1,
        window: 1,
        title: "Inbox".into(),
        program: "msedge.exe".into(),
        controls,
        bound: None,
        known: vec![],
        real: vec![],
        top: 0,
        diffs: 0,
        rows: String::new(),
        first: None,
        led: None,
        ran: false,
    }
}

#[test]
fn editable_controls_count_by_name_and_kind_not_value() {
    let address = || browser_control(8, Kind::Edit, "Address and search bar", Some("shop.example"));
    let before = browser_page(vec![
        address(),
        browser_control(1, Kind::Edit, "Full name", Some("Maya")),
        browser_control(2, Kind::Document, "Note", Some("Old")),
        browser_control(3, Kind::ComboBox, "Country", Some("Japan")),
    ]);
    let changed_values = browser_page(vec![
        address(),
        browser_control(1, Kind::Edit, "Full name", Some("Sam")),
        browser_control(2, Kind::Document, "Note", Some("New")),
        browser_control(3, Kind::ComboBox, "Country", Some("Nepal")),
    ]);
    assert!(super::same_page(&before, &changed_values));
    assert!(super::first_page(&before, &changed_values));

    let mut renamed = browser_page(before.controls.clone());
    renamed.controls[1].name = "Legal name".into();
    assert!(super::same_page(&before, &renamed));
    assert!(super::first_page(&before, &renamed));
    let mut retyped = browser_page(before.controls.clone());
    retyped.controls[1].kind = Kind::Document;
    assert!(super::same_page(&before, &retyped));
}

#[test]
fn duplicate_control_names_count() {
    let address = || browser_control(8, Kind::Edit, "Address and search bar", Some("shop.example"));
    let deletes = |n| (1..=n).map(|n| browser_control(n, Kind::Button, "Delete", None)).collect::<Vec<_>>();
    let before = browser_page([vec![address()], deletes(3)].concat());
    let after = browser_page([vec![address()], deletes(2)].concat());
    assert!(super::same_page(&before, &after));
    assert!(super::first_page(&before, &after));
    let after = browser_page([vec![address()], deletes(1)].concat());
    assert!(!super::same_page(&before, &after), "only half of the old names remain");
    assert!(!super::first_page(&before, &after));
}

#[test]
fn an_initially_empty_identity_filled_by_someone_else_is_another_page() {
    let before = browser_page(vec![
        browser_control(8, Kind::Edit, "Address and search bar", Some("shop.example")),
        browser_control(11, Kind::Edit, "Account name", Some("")),
    ]);
    let after = browser_page(vec![
        browser_control(8, Kind::Edit, "Address and search bar", Some("shop.example")),
        browser_control(11, Kind::Edit, "Account name", Some("Mallory")),
    ]);
    assert!(!super::same_page(&before, &after));
    assert!(!super::first_page(&before, &after));
}

#[test]
fn ordinary_page_changes_stay_on_the_same_page() {
    let base = || {
        vec![
            browser_control(8, Kind::Edit, "Address and search bar", Some("shop.example")),
            browser_control(1, Kind::Button, "Home", None),
        ]
    };
    let rows: Vec<(&str, Vec<Item>, Vec<Item>, bool)> = vec![
        ("toast arrives", base(), [base(), vec![browser_control(2, Kind::Other, "Saved", None)]].concat(), true),
        ("cookie bar goes", [base(), vec![browser_control(2, Kind::Other, "Accept cookies", None)]].concat(), base(), true),
        ("list loads rows", base(), [base(), vec![browser_control(2, Kind::ListItem, "Row 2", None)]].concat(), true),
        (
            "send becomes sending",
            [base(), vec![browser_control(2, Kind::Button, "Send", None)]].concat(),
            [base(), vec![browser_control(2, Kind::Button, "Sending", None)]].concat(),
            true,
        ),
        ("menu opens", base(), [base(), vec![browser_control(2, Kind::MenuItem, "Copy", None)]].concat(), true),
        (
            "clock advances",
            [base(), vec![browser_control(2, Kind::Other, "Clock 10:00", None)]].concat(),
            [base(), vec![browser_control(2, Kind::Other, "Clock 10:01", None)]].concat(),
            true,
        ),
        (
            "ad changes",
            [base(), vec![browser_control(2, Kind::Other, "Ad A", None)]].concat(),
            [base(), vec![browser_control(2, Kind::Other, "Ad B", None)]].concat(),
            true,
        ),
    ];
    for (what, a, b, today) in rows {
        assert_eq!(super::same_page(&browser_page(a), &browser_page(b)), today, "{what}");
    }
    let mut a = browser_page(base());
    let mut b = browser_page(base());
    (a.title, b.title) = ("Inbox (3)".into(), "Inbox (4)".into());
    assert!(super::same_page(&a, &b), "unread count");
}

#[test]
fn a_blinking_tab_title_with_the_same_address_is_the_same_page() {
    let tab = |n, name, on| Item { on: Some(on), ..browser_control(n, Kind::Tab, name, None) };
    let address = || browser_control(8, Kind::Edit, "Address and search bar", Some("shop.example/cart"));
    let before = browser_page(vec![address(), tab(5, "Cart", true), tab(6, "Help", false)]);
    let after = browser_page(vec![address(), tab(5, "Checkout", true), tab(6, "Help", false)]);
    assert!(super::same_page(&before, &after));
    let unread = browser_page(vec![address(), tab(5, "Cart (2)", true), tab(6, "Help", false)]);
    assert!(super::first_page(&before, &unread));
    let other = browser_page(vec![address(), tab(5, "Cart", false), tab(6, "Help", true)]);
    assert!(!super::same_page(&before, &other), "the person chose a tab that was already open");
}

#[test]
fn a_recent_step_accepts_only_a_new_tab_name() {
    let tab = |n, name, on| Item { on: Some(on), ..browser_control(n, Kind::Tab, name, None) };
    let mut old = browser_page(vec![tab(5, "Cart", true), tab(6, "Help", false)]);
    let new = browser_page(vec![tab(5, "Checkout", true), tab(6, "Help", false)]);
    old.led = Some(Instant::now());
    assert!(super::own_turn(&old, &new) && super::still_ours(&old, &new));
    let existing = browser_page(vec![tab(5, "Cart", false), tab(6, "Help", true)]);
    assert!(!super::own_turn(&old, &existing) && !super::still_ours(&old, &existing));
    old.led = Some(Instant::now() - Duration::from_secs(30));
    assert!(!super::still_ours(&old, &new), "30 seconds is too old");
    let (mut no_tabs, fresh) = (browser_page(vec![]), browser_page(vec![]));
    no_tabs.led = Some(Instant::now());
    assert!(super::own_turn(&no_tabs, &fresh) && super::still_ours(&no_tabs, &fresh));
}

#[test]
fn every_page_leading_step_marks_the_recent_turn() {
    let step = |action| StepIn { target: Target::Nothing, action, expect: None, or: Value::Null, aim: None, on: None };
    for action in [
        Act::Do(Action::Press),
        Act::Do(Action::Select),
        Act::Do(Action::Click { at: [0, 0], button: Button::Left, times: 1 }),
        Act::Do(Action::Drag { from: [0, 0], to: [1, 1] }),
        Act::Click { button: Button::Left, times: 1 },
        Act::Drag { to: Box::new(Target::Nothing) },
        Act::Do(Action::Keys("enter".into())),
        Act::Do(Action::Keys("ctrl+tab".into())),
    ] {
        assert!(super::leads_page(&step(action), &None));
    }
    assert!(!super::leads_page(&step(Act::Do(Action::SetText("x".into()))), &None));
    assert!(!super::leads_page(&step(Act::Do(Action::Keys("ctrl+c".into()))), &None));
}

#[test]
fn the_same_title_with_mostly_other_controls_is_another_page() {
    let address = || browser_control(8, Kind::Edit, "Address and search bar", Some("shop.example"));
    let before = browser_page(vec![
        address(),
        browser_control(1, Kind::Button, "Home", None),
        browser_control(2, Kind::Button, "Pay", None),
        browser_control(3, Kind::Button, "Next", None),
    ]);
    let after = browser_page(vec![
        address(),
        browser_control(1, Kind::Button, "Back", None),
        browser_control(2, Kind::Button, "Cancel", None),
        browser_control(3, Kind::Button, "Finish", None),
    ]);
    assert!(!super::same_page(&before, &after));
    assert!(!super::first_page(&before, &after));
}

/// Review 8, ranked #15 / Kimi 19: debug lines keep the shape of a command, never what was typed or read.
#[test]
fn debug_lines_never_hold_private_text() {
    let cmd = Cmd::Step {
        task: "t1".into(),
        n: 1,
        read: Some(2),
        window: 7,
        target: Target::Control { kind: Kind::Edit, name: "Diary \"2026\"".into() },
        action: Act::Do(Action::SetText("my PIN is 4471".into())),
        expect: Some(Expect::TextIs("my PIN is 4471".into())),
    };
    let line = redact(&format!("{cmd:?}"));
    assert!(!line.contains("PIN") && !line.contains("Diary") && !line.contains("2026"), "{line}");
    assert!(line.contains("Step") && line.contains("SetText"), "{line}");
    assert!(!redact(&json!({"text": "hello Sam"}).to_string()).contains("Sam"));
}

use super::*;

#[test]
fn picture_points_map_back_to_exact_screen_pixels() {
    // A 3840 px window on a left monitor, shown 1440 px wide.
    let src = [-3840, -200, 0, 1960];
    assert_eq!(picture_to_screen(src, 1440, 810, 0, 0), [-3839, -199]);
    assert_eq!(picture_to_screen(src, 1440, 810, 1439, 809), [-2, 1958]);
    // Same size: one to one.
    assert_eq!(picture_to_screen([10, 20, 110, 70], 100, 50, 37, 9), [47, 29]);
    assert_eq!(zoom_area(src, 1440, 810, 0, 0, 768), Some([-3840, -200, -3072, 568]));
    assert_eq!(zoom_area(src, 1440, 810, 1440, 0, 768), None);
    // Smaller than the crop: the whole source.
    assert_eq!(zoom_area([0, 0, 300, 200], 300, 200, 150, 100, 768), Some([0, 0, 300, 200]));
}

#[test]
fn only_the_persons_own_words_vouch_for_a_link() {
    assert!(person_wrote("open https://site.com/a?b=1, please", "https://site.com/a?b=1"));
    assert!(person_wrote("Open YouTube.com.", "https://youtube.com/"));
    assert!(!person_wrote("open youtube.com", "https://youtube.com/redirect?to=evil"));
    assert!(!person_wrote("open youtube.com", "http://youtube.com"));
    assert!(!person_wrote("open the link in the mail", "https://evil.com"));
}

#[test]
fn steps_from_small_models_are_understood() {
    let want = json!([{"target": {"number": 1}, "action": {"do": {"SetText": "{hi}"}}}]);
    for sent in [
        json!({"steps": [{"target": {"number": 1}, "action": {"do": {"SetText": "{hi}"}}}]}),
        json!({"target": "{\"number\": 1}", "action": " {\"do\": {\"SetText\": \"{hi}\"}}"}),
        json!({"steps": {"target": {"number": 1}, "action": {"do": {"SetText": "{hi}"}}}}),
        json!({"steps": "[{\"target\": {\"number\": 1}, \"action\": {\"do\": {\"SetText\": \"{hi}\"}}}]"}),
    ] {
        assert_eq!(steps_of(&sent), want, "{sent}");
    }
    // Small models: one flat form. Their texts stay exactly as written, digits too.
    let flat = json!({"steps": [{"number": 1, "do": "write", "text": "007.50"}, {"number": "4", "do": "press"}, {"do": "open_app", "text": "Paint"}]});
    let steps: Vec<StepIn> = serde_json::from_value(steps_of(&flat)).unwrap();
    assert!(matches!(&steps[0].action, Act::Do(Action::SetText(t)) if t == "007.50"));
    assert!(matches!((&steps[1].target, &steps[1].action), (Target::Number(4), Act::Do(Action::Press))));
    assert!(matches!((&steps[2].target, &steps[2].action), (Target::Nothing, Act::Do(Action::OpenApp { .. }))));
    assert!(is_keys("ctrl+shift+s") && is_keys("F5") && !is_keys("5550142") && !is_keys("hello"));
    assert!(matches!(own_result(&steps[0].action), Some(Expect::TextIs(t)) if t == "007.50"));
    assert_eq!(steps_of(&json!({"steps": [{"target": "nothing", "action": {"type": "x"}}]}))[0]["target"], "nothing");
    assert!(serde_json::from_value::<Vec<StepIn>>(steps_of(&json!({}))).is_err());
}

/// Idea 11: guesses on a picture are checked against the text read there (OCR or UIA), never a second AI call.
#[test]
fn picture_guesses_are_checked_by_the_text_at_the_point() {
    let text = |n, name: &str, x| Item {
        n,
        kind: Kind::Other,
        name: name.into(),
        value: None,
        area: [x, 0, x + 50, 20],
        enabled: true,
        on: None,
        password: false,
    };
    let controls = [text(1, "Cancel", 0), text(2, "Print", 100)];
    let pic = Pic { shot: "s1".into(), source: [0, 0, 200, 100], width: 200, height: 100, seen: vec![] };
    let step = |aim: Option<&str>, or: Value| StepIn {
        target: Target::Point { shot: "s1".into(), x: 25, y: 10 },
        action: Act::Click { button: Button::Left, times: 1 },
        expect: None,
        or,
        aim: aim.map(String::from),
        on: None,
    };
    let second = Target::Point { shot: "s1".into(), x: 125, y: 10 };
    assert_eq!(pick(&step(Some("print"), json!([{"x": 125, "y": 10}])), &controls, Some(&pic), "print it"), Ok(Some(second)));
    assert_eq!(
        pick(&step(Some("save"), json!([{"x": 125, "y": 10}])), &controls, Some(&pic), "save it").map_err(|c| c.len()),
        Err(2)
    );
    assert_eq!(pick(&step(None, Value::Null), &controls, Some(&pic), "click it"), Ok(None), "one point, no aim: as before");
}

/// r15a (review 9, #3): every control of the name counts, not only the first three.
#[test]
fn every_control_of_one_name_is_a_candidate() {
    let save = |n, on| Item {
        n,
        kind: Kind::Button,
        name: "Save".into(),
        value: None,
        area: [0, 30 * n as i32, 40, 30 * n as i32 + 20],
        enabled: on,
        on: None,
        password: false,
    };
    let step = StepIn {
        target: Target::Control { kind: Kind::Button, name: "Save".into() },
        action: Act::Do(Action::Press),
        expect: None,
        or: Value::Null,
        aim: None,
        on: None,
    };
    let only_last = [save(1, false), save(2, false), save(3, false), save(4, true)];
    assert_eq!(pick(&step, &only_last, None, "press save"), Ok(Some(Target::Number(4))));
    let first_and_last = [save(1, true), save(2, false), save(3, false), save(4, true)];
    assert_eq!(pick(&step, &first_and_last, None, "press save").map_err(|c| c.len()), Err(2), "two fit: ask");
}

#[test]
fn a_do_not_clause_never_names_a_button() {
    // r26a review, 1: "you don't need to press Send" asks for no Send.
    assert!(!asked_text("type the reply, you don't need to press Send").contains("send"));
    assert!(asked_text("type the reply and press Send").contains("send"));
}

/// "without ..." takes back only what comes after it, never the order before it.
#[test]
fn without_takes_back_only_what_follows() {
    for (order, control) in [
        ("delete Bob without asking", "Delete"),
        ("delete Bob without asking me first", "Delete"),
        ("send it without waiting for me", "Send"),
        ("send the mail without pressing Save", "Send"),
        ("without asking, delete Bob", "Delete"),
        ("jiggesh na kore Bob delete koro", "Delete"),
        ("bina puche Bob delete kar do", "Delete"),
    ] {
        assert_eq!(unasked(control, order), None, "{order}");
    }
    for (order, control) in [
        ("do it without deleting anything", "Delete"),
        ("save it without sending", "Send"),
        ("write the reply without sending it", "Send"),
        ("without sending it save the draft", "Send"),
    ] {
        assert!(unasked(control, order).is_some(), "{order}");
    }
    let asked = |o: &str, w: &str| asked_text(o).contains(w);
    assert!(asked("close it without saving", "close") && !asked("close it without saving", "sav"));
    assert!(asked("send the mail without pressing Save", "send") && !asked("send the mail without pressing Save", "save"));
}

/// Review 8b: every text cutter of the planner and its neighbours over random mixed-script text never panics.
#[test]
fn random_unicode_never_panics_in_text_cutters() {
    let ran = vec![("保存 💾".to_string(), true)];
    for t in crate::effects::random_texts(60_000) {
        let _ = (status_line(&t, &t, Some(&t)), plain_reply(&t), about_screen(&t), page_named(&t), looked_for(&t));
        let _ = (claims_done(&t), claims(&t), sentence_end(&t), no_claims(&t), question(&t), asked_text(&t));
        let _ = (redact(&t), named_window(&t), person_wrote(&t, &t), is_keys(&t), unasked(&t, &t), asked_press(&t));
        let _ = (
            values(&t),
            flat(&t),
            unseen(&t, &t, &t),
            whole(&t, &t),
            sentences(&t),
            clean(&t),
            unbacked(&t, &ran),
            journal_only(&t, &ran),
        );
        let _ = (not_about(&t, &[]), holds(&t, &[]), scoped(&t), watch_hit(&[], &[], &t));
        let _ = (
            crate::files::asked(&t),
            crate::settings::asked("voice.mic", &serde_json::json!(t), &t, &serde_json::json!(t)),
            crate::tools::asked_out(&t),
        );
        let _ = (crate::tools::carried(&t, &t, &t), crate::tools::page_text(&t), crate::tools::info(&t, &t));
    }
}

/// Review 9b, #8 and #11 (r11a): a denial of "1,234" stands; a positive value is not a shown negative one; a
/// suggested value after "so" is not denied.
#[test]
fn review_9b_ask_values() {
    let asked = flat("Is order 1,234 here? Is the total 999.99?");
    assert_eq!(unseen("Order 1,234 is not on this page.", "orders 77 and 78", &asked), None);
    assert!(unseen("The total is 1399.75.", &flat("total: -1399.75"), "").is_some());
    assert_eq!(unseen("The total is -1399.75.", &flat("total: -1399.75"), ""), None);
    assert!(unseen("No discount applies so the total is 999.99.", "total: 1099.99", &asked).is_some());
}

/// Only a "not" that is about pressing this control forbids it; the owner's rule: what was ordered runs.
#[test]
fn a_not_about_something_else_forbids_nothing() {
    let told = |r: &str, n: &str| super::answer::told_not_to(&r.to_lowercase(), n);
    for (request, name) in [
        ("do not press Delete", "Delete"),
        ("don\u{2019}t press the Delete button", "Delete"),
        ("press Archive and never click on Delete", "Delete"),
        ("please do not ever touch Delete", "Delete"),
        ("archive it but don't delete it", "Delete"),
        ("do not press Archive or Delete", "Delete"),
    ] {
        assert!(told(request, name), "{request}");
    }
    for (request, name) in [
        ("don't forget to press Save", "Save"),
        ("if it does not load press Reload", "Reload"),
        ("the music is not playing press Play", "Play"),
        ("do not close the window and press Save", "Save"),
        ("do not press Delete press Archive", "Archive"),
        ("do not press Delete but Archive", "Archive"),
        ("why not press Play", "Play"),
        ("press Not now", "Not now"),
        ("never mind press Cancel", "Cancel"),
    ] {
        assert!(!told(request, name), "{request}");
    }
}

/// r33y (order 24): "and save it" presses the one Save button there; with none, the AI plans it.
#[test]
fn save_it_is_the_one_save_button() {
    let page = |names: &[&str]| {
        browser_page(names.iter().enumerate().map(|(i, n)| browser_control(i as u32 + 1, Kind::Button, n, None)).collect())
    };
    let save = [crate::effects::Effect::Result { verb: "save".into() }];
    let steps = super::direct(&save, &page(&["Bold", "Save note"])).unwrap();
    assert_eq!(steps[0]["target"], serde_json::json!({"number": 2}), "{steps:?}");
    assert!(super::direct(&save, &page(&["Bold"])).is_err());
}

/// r36c (left 22 Dec): in one tab whose name stays, another account is another page, as `first_page` says.
#[test]
fn an_account_switch_in_the_same_tab_is_another_page() {
    let tab = Item { kind: Kind::Tab, on: Some(true), ..browser_control(2, Kind::Tab, "Inbox", None) };
    let page = |account: &str, address: &str| {
        browser_page(vec![
            tab.clone(),
            browser_control(8, Kind::Edit, "Address and search bar", Some(address)),
            browser_control(11, Kind::Edit, "Account name", Some(account)),
        ])
    };
    assert!(!super::same_page(&page("Rina", "mail.example"), &page("Mallory", "mail.example")));
    assert!(!super::first_page(&page("Rina", "mail.example"), &page("Mallory", "mail.example")));
    assert!(super::same_page(&page("Rina", "mail.example"), &page("Rina", "mail.example/inbox/2")), "a new address, one account");
}

/// r36c: `desk_tools` split into small parts offers the same tools as before, in the same order.
#[test]
fn desk_tools_are_the_same_after_the_split() {
    let names = |m, pics, small| super::desk_tools(m, pics, small).iter().map(|t| t.name.clone()).collect::<Vec<_>>().join(" ");
    assert_eq!(names(Mode::Ask, true, false), "");
    assert_eq!(names(Mode::Guide, false, false), "act watch schedule");
    let act = "act pc computer write_file screenshot system_app system_setting hold run_routine watch schedule";
    assert_eq!(names(Mode::Act, false, true), act);
    assert_eq!(names(Mode::Act, true, false), format!("{act} look zoom"));
    let tools = super::desk_tools(Mode::Act, true, false);
    let sizes: usize = tools.iter().map(|t| t.about.len() + t.schema.to_string().len()).sum();
    println!("desk tools size {sizes}");
    assert_eq!(sizes, SIZE, "no description or schema changed");
}
const SIZE: usize = 10094;

/// r36q: "check out" in two words orders the checkout; other words do not.
#[test]
fn check_out_in_two_words_is_asked() {
    assert_eq!(unasked("Proceed to checkout", "proceed to check out"), None);
    assert_eq!(unasked("Proceed to checkout", "show me the cart"), Some("checkout"));
}

/// The end of the AI's answer format is no part of the reply; a bracket of the reply's own stays.
#[test]
fn a_stray_end_of_the_answer_format_goes() {
    for (reply, want) in [
        ("I did not do that. ]", "I did not do that."),
        ("I put it into the backup folder. ]", "I put it into the backup folder."),
        ("Successfully saved. ]}\n", "Saved."),
        ("I opened [draft]. }", "I opened [draft]."),
        ("Opened [draft]", "Opened [draft]"),
        ("a list: [1, 2]", "a list: [1, 2]"),
        ("[It is done.]", "[It is done.]"),
        ("Here:\nfn a() {\n    b.\n}", "Here:\nfn a() {\n    b.\n}"),
        ("The sign you miss is ]", "The sign you miss is ]"),
        ("```\nx. ]\n```", "```\nx. ]\n```"),
        ("Glad to help :]", "Glad to help :]"),
        ("Done.\n", "Done.\n"),
        ("]", "]"),
    ] {
        assert_eq!(plain_reply(reply), want, "{reply:?}");
    }
}
