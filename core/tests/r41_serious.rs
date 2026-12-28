//! r41: what a step must show can never be more than such a step can give. Hands compares `needs` with what it saw
//! (act.rs `keep`); while a press of OK or the Enter key asked for a checked result, every job stopped there.
use sc_core::protocol::Button;
use sc_core::result::Proof;
use sc_core::rules::{gives, needs};
use sc_core::step::{Action, Expect, Kind, Seen, Step};

fn seen(kind: Kind, name: &str, program: &str) -> Seen {
    Seen {
        program: program.into(),
        process: 1,
        window: 1,
        window_title: "App".into(),
        window_class: "W".into(),
        kind,
        name: name.into(),
        automation_id: String::new(),
        runtime_id: vec![],
        password: false,
        administrator: false,
        in_start_menu: false,
    }
}

#[test]
fn a_press_or_a_key_can_always_count_as_done() {
    let shows = Expect::Shows { control: "c".into(), text: "t".into() };
    let mut never = vec![];
    // `plain`: with nothing expected, "it was sent" is enough. Else a change of the window is asked for, and no more.
    let mut row = |what: &str, action: Action, s: Seen, plain: bool| {
        let step = |expect: Expect| Step { action: action.clone(), expect };
        let nothing = needs(&step(Expect::Nothing), &s);
        let least = if plain { Proof::Sent } else { Proof::ScreenChanged };
        if nothing > least || gives(&shows) < needs(&step(shows.clone()), &s) {
            never.push(format!("{what}: {nothing:?}"));
        }
    };
    let button = |n: &str| seen(Kind::Button, n, "app.exe");
    for n in ["Save note", "Next", "Play", "Add to cart"] {
        row(n, Action::Press, button(n), true);
    }
    for n in ["OK", "Yes", "Continue", "Cancel", "Send", "Submit", "Accept", "Sign in", "Allow", "Update", "Join"] {
        row(n, Action::Press, button(n), false);
    }
    for k in ["down", "tab", "esc", "ctrl+a", "ctrl+c", "ctrl+v", "ctrl+s", "ctrl+b", "enter", "ctrl+enter", "delete", "alt+f4"] {
        for program in ["app.exe", "notepad.exe"] {
            row(k, Action::Keys(k.into()), seen(Kind::Edit, "Body", program), false);
        }
    }
    row("type", Action::Type("hello".into()), seen(Kind::Edit, "Body", "app.exe"), false);
    let click = |at| Action::Click { at, button: Button::Left, times: 1 };
    row("click a point", click([5, 5]), seen(Kind::Other, "", "app.exe"), true);
    row("click a point on Send", click([5, 5]), button("Send"), false);
    row("hold keys", Action::HoldKeys { keys: "w".into(), ms: 500 }, seen(Kind::Other, "", "game.exe"), false);
    assert!(never.is_empty(), "these stop the task though they went through: {never:?}");
}

/// What can be checked still must be: a text, a switch.
#[test]
fn what_can_be_read_back_is_still_checked() {
    let field = seen(Kind::Edit, "Body", "app.exe");
    let text = Step { action: Action::SetText("hi".into()), expect: Expect::Nothing };
    let switch = Step { action: Action::SetSwitch(true), expect: Expect::Nothing };
    assert_eq!(needs(&text, &field), Proof::ResultChecked);
    assert_eq!(needs(&switch, &seen(Kind::CheckBox, "Wrap", "app.exe")), Proof::ResultChecked);
}
