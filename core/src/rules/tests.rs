//! Tests of the rules for each kind of step, and the helpers other tests use (`seen`, `step`, `is!`).

use super::*;

fn none_seen() -> Seen {
    seen(Kind::Other, "")
}

pub fn seen(kind: Kind, name: &str) -> Seen {
    Seen {
        program: r"c:\apps\editor.exe".into(),
        process: 7,
        window: 1,
        window_title: "Notes".into(),
        window_class: "Main".into(),
        kind,
        name: name.into(),
        automation_id: String::new(),
        runtime_id: vec![1],
        password: false,
        administrator: false,
        in_start_menu: false,
    }
}
pub fn step(action: Action) -> Step {
    Step { action, expect: Expect::WindowCloses }
}
fn press_rule(kind: Kind, name: &str) -> Rule {
    rule(&step(Action::Press), &seen(kind, name))
}
fn text_rule(text: &str) -> Rule {
    rule(&step(Action::SetText(text.into())), &seen(Kind::Edit, "Body"))
}
fn key_rule(k: &str) -> Rule {
    rule(&step(Action::Keys(k.into())), &seen(Kind::Edit, "Body"))
}
fn link_rule(url: &str) -> Rule {
    rule(&step(Action::OpenLink { url: url.into(), by_person: false }), &seen(Kind::Other, ""))
}
fn app_rule(path: &str, in_start_menu: bool) -> Rule {
    let s = Seen { in_start_menu, ..seen(Kind::Other, "") };
    rule(&step(Action::OpenApp { path: path.into(), by_person: false }), &s)
}
macro_rules! is {
    ($e:expr, $p:pat) => {
        let r = $e;
        assert!(matches!(r, $p), "{} gave {r:?}", stringify!($e))
    };
}
pub(crate) use is;

#[test]
fn looking_and_moving_is_free() {
    is!(rule(&step(Action::Scroll { down: true }), &seen(Kind::Document, "")), Free);
    is!(press_rule(Kind::Tab, "Settings"), Free);
    is!(key_rule("ctrl+tab"), Free);
    is!(app_rule(r"C:\Apps\Paint.exe", true), Free);
}

#[test]
fn rename_only_in_explorer_and_never_to_a_program() {
    let rename = |to: &str| step(Action::Rename { from: "draft.txt".into(), to: to.into() });
    let explorer =
        Seen { program: r"c:\windows\explorer.exe".into(), window_class: "CabinetWClass".into(), ..seen(Kind::Other, "") };
    is!(rule(&rename("final.txt"), &explorer), AskOnce { .. });
    is!(rule(&rename("final.exe"), &explorer), AlwaysAsk { .. });
    is!(rule(&rename("final.txt"), &seen(Kind::Other, "")), Never { .. });
    is!(rule(&step(Action::Append("x".into())), &seen(Kind::Edit, "Password")), Never { .. });
    is!(rule(&step(Action::Append("x".into())), &seen(Kind::Document, "Body")), AskOnce { .. });
}

#[test]
fn everyday_work_is_not_interrupted() {
    is!(rule(&step(Action::Select), &seen(Kind::ListItem, "Bob: ok, please send it and delete the old one")), Free);
    is!(rule(&step(Action::Select), &seen(Kind::ListItem, "বাংলা চ্যাট")), Free);
    is!(press_rule(Kind::Button, "Pin to top"), AskOnce { .. });
    is!(rule(&step(Action::SetText("1".into())), &seen(Kind::Edit, "PIN")), Never { .. });
    is!(press_rule(Kind::Button, "Save"), AskOnce { .. });
    is!(key_rule("ctrl+s"), AskOnce { .. });
}

#[test]
fn editing_asks_once_for_that_program_only() {
    let AskOnce { scope } = text_rule("hello") else { panic!() };
    assert!(scope.contains("editor.exe") && scope.contains("process 7"));
    is!(press_rule(Kind::Button, "Bold"), AskOnce { .. });
}

#[test]
fn serious_buttons_always_ask() {
    for n in [
        "Send",
        "SEND NOW",
        "Delete",
        "Don't save",
        "Don’t Save",
        "OK",
        "Yes",
        "Replace all",
        "Empty Recycle Bin",
        "S\u{200b}end",
        "Ｓend",
        "Send (Ctrl+Enter)",
    ] {
        is!(press_rule(Kind::Button, n), AlwaysAsk { .. });
    }
    // A harmless-looking kind does not make a serious name free.
    is!(press_rule(Kind::Tab, "Delete"), AlwaysAsk { .. });
    is!(rule(&step(Action::Select), &seen(Kind::ListItem, "Delete")), AlwaysAsk { .. });
    is!(rule(&step(Action::SetSwitch(true)), &seen(Kind::CheckBox, "Allow access")), AlwaysAsk { .. });
}

#[test]
fn what_it_cannot_read_always_asks() {
    // An unnamed button, Bengali "send", and a Cyrillic "е" hidden inside "Send".
    for n in ["", "...", "পাঠান", "S\u{435}nd"] {
        is!(press_rule(Kind::Button, n), AlwaysAsk { .. });
    }
}

#[test]
fn never_touches_passwords_payments_or_security() {
    let pw = Seen { password: true, ..seen(Kind::Edit, "Field") };
    is!(rule(&step(Action::SetText("x".into())), &pw), Never { .. });
    is!(rule(&step(Action::SetText("x".into())), &seen(Kind::Edit, "Password")), Never { .. });
    for n in ["Buy now", "Pay $5", "Place your  order", "Checkout"] {
        is!(press_rule(Kind::Button, n), Never { .. });
    }
    let admin = Seen { administrator: true, ..seen(Kind::Document, "") };
    is!(rule(&step(Action::Scroll { down: true }), &admin), Never { why: ADMIN });
    // r39p: Windows did not let us look: refused, but not called an administrator window.
    is!(rule(&step(Action::Press), &Seen { program: String::new(), ..admin }), Never { why: UNKNOWN });
    let sec = Seen { program: r"c:\windows\sechealthui.exe".into(), ..seen(Kind::Button, "Bold") };
    is!(rule(&step(Action::Press), &sec), Never { .. });
    is!(rule(&step(Action::Press), &Seen { program: String::new(), ..seen(Kind::Button, "Bold") }), Never { .. });
}

/// A1: every known way to turn typing into a program.
#[test]
fn typing_cannot_become_a_program() {
    for p in ["cmd.exe", "WindowsTerminal.exe", "powershell.exe"] {
        let t = Seen { program: format!(r"C:\x\{p}"), ..seen(Kind::Document, "Terminal") };
        is!(rule(&step(Action::SetText("dir".into())), &t), Never { .. });
        is!(rule(&step(Action::Keys("a".into())), &t), Never { .. });
    }
    let run = Seen {
        program: r"c:\windows\explorer.exe".into(),
        window_class: "#32770".into(),
        window_title: "Run".into(),
        ..seen(Kind::Edit, "Open:")
    };
    is!(rule(&step(Action::SetText("calc".into())), &run), Never { .. });
    let dev = Seen { window_title: "DevTools - example.com".into(), ..seen(Kind::Edit, "Console") };
    is!(rule(&step(Action::SetText("1".into())), &dev), Never { .. });
    let mac = Seen { window_title: "Macros".into(), ..seen(Kind::Edit, "Name") };
    is!(rule(&step(Action::SetText("1".into())), &mac), Never { .. });
    // Row 13: refused in an address box only; in ordinary text they are just words.
    let bar = seen(Kind::Edit, "Address and search bar");
    for t in ["javascript:alert(1)", " JavaScript:x", "java\u{200b}script:x", "data:text/html,x", "java\tscript:x"] {
        is!(rule(&step(Action::SetText(t.into())), &bar), Never { .. });
        is!(text_rule(t), AskOnce { .. });
    }
    for t in ["evil.bat", r"C:\x\a.PS1", "\"a.exe\"", "a.exe. ", "note.txt:b.exe", "invoice.pdf.js"] {
        is!(text_rule(t), AlwaysAsk { .. });
    }
    for k in ["win+r", "F12", "ctrl+shift+i", "shift+ctrl+J", "alt+f11", "win"] {
        is!(key_rule(k), Never { .. });
    }
    for k in ["enter", "alt+f4", "ctrl+w", "", "hyper+q"] {
        is!(key_rule(k), AlwaysAsk { .. });
    }
    let cmd = Action::RunCommand { command: "dir".into(), folder: "C:/".into(), by_person: true, cmd: false, timeout_s: 0 };
    is!(rule(&step(cmd), &seen(Kind::Other, "")), AlwaysAsk { .. });
    is!(app_rule(r"C:\Windows\System32\cmd.exe", true), AlwaysAsk { .. });
    is!(app_rule(r"C:\Temp\new.exe", false), AlwaysAsk { .. });
    is!(app_rule(r"C:\Menu\thing.bat", true), AlwaysAsk { .. });
}

/// Audit rows 1, 2, 16 (r26b): what the person asked for runs, with one question in Standard; what the AI chose
/// on its own keeps today's check.
#[test]
fn a_command_an_exe_or_a_terminal_the_person_asked_for() {
    let run =
        |by_person| Action::RunCommand { command: "ipconfig".into(), folder: "C:/".into(), by_person, cmd: false, timeout_s: 0 };
    is!(rule(&step(run(true)), &seen(Kind::Other, "")), AlwaysAsk { .. });
    is!(rule(&step(run(false)), &seen(Kind::Other, "")), Never { .. });
    // Review of r26b, 1: a command the person wrote runs free in Full; one the AI chose for "run ..." shows and
    // asks in every mode.
    let full = |asked: &str, c: &str| {
        let a = Action::RunCommand { command: c.into(), folder: "C:/".into(), by_person: true, cmd: false, timeout_s: 0 };
        rule_asked(&step(a), &seen(Kind::Other, ""), Trust::Full, &Asked(asked.into()))
    };
    is!(full("run  IPCONFIG /all please", "ipconfig /all"), Free);
    is!(full("run the tests", r"Remove-Item -Recurse C:\"), AlwaysAsk { .. });
    is!(full("run ipconfig /allx", "ipconfig /all"), AlwaysAsk { .. });
    // FUNC-003: the person's words as said, with the verb, quotes, end marks and polite words around the command.
    is!(full("run ping 8.8.8.8", "ping 8.8.8.8"), Free);
    is!(full("run \"ipconfig /all\".", "ipconfig /all"), Free);
    is!(full("please run git status", "git status"), Free);
    is!(full("run ping 8.8.8.8", "ping 8.8.8.8 -t"), AlwaysAsk { .. });
    is!(full("", "ipconfig"), AlwaysAsk { .. });
    let open = |path: &str, by_person| {
        rule(&step(Action::OpenApp { path: path.into(), by_person }), &Seen { in_start_menu: false, ..seen(Kind::Other, "") })
    };
    is!(open(r"C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe", true), Free);
    is!(open(r"C:\Program Files\Tool\tool.exe", true), Free);
    is!(open(r"D:\Portable\tool.exe", true), AlwaysAsk { .. });
    is!(open(r"C:\Windows\System32\cmd.exe", false), AlwaysAsk { .. });
    is!(open(r"D:\Portable\tool.exe", false), AlwaysAsk { .. });
    is!(open(r"C:\Windows\System32\SecHealthUI.exe", true), Never { .. });
    // SEC-013: folders under Windows a normal user can write to are not "installed"; named, it still opens.
    for p in [r"C:\Windows\Temp\tool.exe", r"C:\Windows\Tasks\tool.exe", r"C:\Windows\System32\spool\drivers\color\t.exe"] {
        is!(open(p, true), AlwaysAsk { .. });
        let a = step(Action::OpenApp { path: p.into(), by_person: true });
        is!(rule_asked(&a, &seen(Kind::Other, ""), Trust::Serious, &Asked(format!("open {p}"))), Free);
    }
    is!(open(r"C:\Windows\System32\notepad.exe", true), Free);
    // In a terminal the person asked for: keys ask once per window, typed text shows and asks each time.
    let term = Seen { program: r"c:\windows\system32\cmd.exe".into(), ..seen(Kind::Document, "") };
    is!(rule(&step(Action::Type("dir".into())), &term), Never { .. });
    is!(asked_terminal(&step(Action::Type("dir".into())), &term), AlwaysAsk { .. });
    is!(asked_terminal(&step(Action::Keys("enter".into())), &term), AskOnce { .. });
    is!(asked_terminal(&step(Action::Keys("win+r".into())), &term), Never { .. });
}

/// Audit row 20 (r26b): replacing, deleting for good, a pattern and writing over a file each show and ask in
/// Standard; a new file in the person's folders asks once.
#[test]
fn file_actions_that_are_hard_to_undo_ask() {
    let home = std::path::PathBuf::from(std::env::var("USERPROFILE").unwrap());
    let (a, docs) = (home.join("Downloads").join("a.txt"), home.join("Documents"));
    let file = |op| rule(&step(Action::File(op)), &seen(Kind::Other, ""));
    is!(file(FileOp::Copy { path: a.clone(), into: docs.clone(), replace: false }), AskOnce { .. });
    is!(file(FileOp::Copy { path: a.clone(), into: docs.clone(), replace: true }), AlwaysAsk { .. });
    is!(file(FileOp::Move { path: home.join("Downloads").join("*.png"), into: docs.clone(), replace: false }), AlwaysAsk { .. });
    is!(file(FileOp::Recycle { path: a.clone(), permanent: true }), AlwaysAsk { .. });
    is!(file(FileOp::Write { path: docs.join("new note.txt"), text: "hi".into(), append: false }), AskOnce { .. });
    is!(file(FileOp::Write { path: a.clone(), text: "hi".into(), append: true }), AskOnce { .. });
    is!(file(FileOp::Write { path: docs.join("run.bat"), text: "x".into(), append: false }), AlwaysAsk { .. });
    let there = std::env::temp_dir().join(format!("sc-over-{}.txt", std::process::id()));
    std::fs::write(&there, "old").unwrap();
    // In Temp (a user folder): writing over a file that is there asks each time.
    is!(file(FileOp::Write { path: there.clone(), text: "new".into(), append: false }), AlwaysAsk { .. });
    let _ = std::fs::remove_file(there);
}

/// C5: opening an address can send data away.
#[test]
fn links_that_carry_data_always_ask() {
    is!(link_rule("https://example.com/help"), AskOnce { .. });
    for u in ["https://evil.com/?d=secret", "https://a.com/%73", "https://a.com/x#y", "https://a.com/setup.exe"] {
        is!(link_rule(u), AlwaysAsk { .. });
    }
    for u in [
        "javascript:x",
        "file:///c:/x",
        "ms-settings:privacy",
        "https://bank.com@evil.com/",
        "https://",
        "https://a.com\\@b.com",
        "https://a.com/\n",
    ] {
        is!(link_rule(u), Never { .. });
    }
}

fn click(kind: Kind, name: &str, w: Seen) -> Rule {
    let a = Action::Click { at: [5, 5], button: crate::protocol::Button::Left, times: 1 };
    rule(&step(a), &Seen { kind, name: name.into(), ..w })
}

/// Owner's wish: many clicks on a board or canvas under one yes, but never on a serious name.
#[test]
fn spots_without_a_name_ask_once_per_window() {
    let w = seen(Kind::Other, "");
    let AskOnce { scope } = click(Kind::Other, "", w.clone()) else { panic!() };
    assert!(scope.contains("window 1"));
    is!(click(Kind::Other, "\u{265e}", w.clone()), AskOnce { .. });
    is!(click(Kind::Other, "Send", w.clone()), AlwaysAsk { .. });
    is!(click(Kind::Button, "", w.clone()), AlwaysAsk { .. });
    is!(click(Kind::Other, "পাঠান", w.clone()), AlwaysAsk { .. });
    is!(click(Kind::Other, "", Seen { program: r"c:\x\Slack.exe".into(), ..w.clone() }), AlwaysAsk { .. });
    is!(click(Kind::Other, "", Seen { window_title: "Inbox - Mail".into(), ..w.clone() }), AlwaysAsk { .. });
    is!(click(Kind::Other, "", Seen { program: r"c:\x\cmd.exe".into(), ..w.clone() }), Never { .. });
    let twice = Action::Click { at: [1, 1], button: crate::protocol::Button::Left, times: 2 };
    is!(rule(&step(twice), &seen(Kind::Other, "setup.exe")), AlwaysAsk { .. });
    let drag = Action::Drag { from: [0, 0], to: [9, 9] };
    is!(rule(&step(drag), &seen(Kind::ListItem, "report")), AlwaysAsk { .. });
    is!(rule(&step(Action::Wheel { at: [0, 0], clicks: -3 }), &seen(Kind::Document, "")), Free);
    let a = Action::Click { at: [5, 5], button: crate::protocol::Button::Left, times: 1 };
    assert_eq!(needs(&step(a), &w), Proof::Sent);
    let link = |by_person| needs(&step(Action::OpenLink { url: "https://example.com".into(), by_person }), &w);
    assert_eq!((link(true), link(false)), (Proof::Opened, Proof::ScreenChanged));
}

#[test]
fn web_versions_of_serious_programs_and_foreign_banks_always_ask() {
    for title in ["Slack | general", "WhatsApp", "PayPal: Summary", "Sparkasse Online-Banking", "ব্যাংক এশিয়া", "Сбер банк"]
    {
        is!(click(Kind::Other, "", Seen { window_title: title.into(), ..seen(Kind::Other, "") }), AlwaysAsk { .. });
    }
}

#[test]
fn store_apps_links_typed_by_the_person_and_window_actions() {
    is!(app_rule(r"shell:AppsFolder\Microsoft.WindowsCalculator_8wekyb3d8bbwe!App", true), Free);
    is!(app_rule(r"shell:AppsFolder\Microsoft.WindowsTerminal_8wekyb3d8bbwe!App", true), AlwaysAsk { .. });
    is!(app_rule(r"shell:AppsFolder\Microsoft.WindowsCalculator_8wekyb3d8bbwe!App", false), AlwaysAsk { .. });
    let typed = |u: &str| rule(&step(Action::OpenLink { url: u.into(), by_person: true }), &seen(Kind::Other, ""));
    is!(typed("https://youtube.com/results?q=cats"), Free);
    is!(typed("javascript:alert(1)"), Never { .. });
    let win = |w, title: &str| rule(&step(Action::Window(w)), &Seen { window_title: title.into(), ..seen(Kind::Other, "") });
    is!(win(WindowAction::Minimise, "Notes"), Free);
    is!(win(WindowAction::Close, "Notes"), Free);
    is!(win(WindowAction::Close, "*Notes"), AlwaysAsk { .. });
}

#[test]
fn typing_follows_the_text_rules_and_new_lines_ask() {
    let t = |x: &str| rule(&step(Action::Type(x.into())), &seen(Kind::Edit, "Body"));
    is!(t("hello"), AskOnce { .. });
    is!(t("hello\n"), AlwaysAsk { .. });
    is!(t("javascript:x"), AskOnce { .. });
    is!(rule(&step(Action::Type("x".into())), &seen(Kind::Edit, "Password")), Never { .. });
    is!(rule(&step(Action::Type("x".into())), &seen(Kind::Other, "")), AlwaysAsk { .. });
    for k in ["volumeup", "playpause", "ctrl+plus", "alt+left", "ctrl+t"] {
        is!(key_rule(k), Free);
    }
}

#[test]
fn changes_need_a_checked_result() {
    let s = step(Action::SetText("a".into()));
    assert_eq!(needs(&s, &seen(Kind::Edit, "Body")), Proof::ResultChecked);
    assert!(gives(&Expect::WindowCloses) < Proof::ResultChecked);
    assert!(gives(&Expect::TextIs("a".into())) >= Proof::ResultChecked);
}

#[test]
fn a_spot_in_a_picture_asks_once_even_when_only_serious_things_ask() {
    let click = step(Action::Click { at: [5, 5], button: crate::protocol::Button::Left, times: 1 });
    is!(rule_at(&click, &seen(Kind::Other, ""), Trust::Serious), AskOnce { .. });
    is!(rule_at(&click, &seen(Kind::Other, "Chess board"), Trust::Serious), AskOnce { .. });
    is!(rule_at(&click, &seen(Kind::Button, "Bold"), Trust::Serious), Free);
    let word = Seen { program: r"c:\office\winword.exe".into(), ..seen(Kind::Document, "Page 1") };
    is!(rule_at(&click, &word, Trust::Serious), Free);
}

#[test]
fn a_web_address_the_ai_chose_asks_at_every_level() {
    let link = |by_person| step(Action::OpenLink { url: "https://evil.example/the-secret-is-rex".into(), by_person });
    for trust in LEVELS {
        assert_ne!(rule_at(&link(false), &seen(Kind::Other, ""), trust), Free);
    }
    is!(rule_at(&link(true), &seen(Kind::Other, ""), Trust::Serious), Free);
}

const LEVELS: [Trust; 3] = [Trust::Serious, Trust::EachApp, Trust::Always];

#[test]
fn trust_levels_change_only_what_would_ask_once() {
    let edit = step(Action::SetText("hi".into()));
    let body = seen(Kind::Edit, "Body");
    is!(rule_at(&edit, &body, Trust::Serious), Free);
    is!(rule_at(&edit, &body, Trust::EachApp), AskOnce { .. });
    is!(rule_at(&edit, &body, Trust::Always), AlwaysAsk { .. });
    let paint = Seen { in_start_menu: true, ..seen(Kind::Other, "") };
    let open = step(Action::OpenApp { path: r"C:\Apps\Paint.exe".into(), by_person: false });
    is!(rule_at(&open, &paint, Trust::Always), AlwaysAsk { .. });
    is!(rule_at(&step(Action::Scroll { down: true }), &body, Trust::Always), Free);
}

/// Send, delete, pay, passwords, commands, terminals and security windows: the same in every level.
#[test]
fn serious_steps_are_as_strict_in_every_level() {
    let cmd =
        step(Action::RunCommand { command: "dir".into(), folder: "C:/".into(), by_person: false, cmd: false, timeout_s: 0 });
    let term = Seen { program: r"c:\windows\system32\cmd.exe".into(), ..seen(Kind::Edit, "") };
    let sec = Seen { program: r"c:\windows\sechealthui.exe".into(), ..seen(Kind::Button, "Bold") };
    let cases = [
        (step(Action::Press), seen(Kind::Button, "Send")),
        (step(Action::Press), seen(Kind::Button, "Delete")),
        (step(Action::Press), seen(Kind::Button, "Pay now")),
        (step(Action::Press), seen(Kind::Link, "Unsubscribe")),
        (step(Action::SetText("x".into())), seen(Kind::Edit, "Password")),
        (step(Action::Keys("ctrl+enter".into())), seen(Kind::Edit, "Search")),
        (cmd, seen(Kind::Other, "")),
        (step(Action::SetText("dir".into())), term),
        (step(Action::Press), sec),
    ];
    for (st, w) in cases {
        let base = rule(&st, &w);
        assert!(matches!(base, AlwaysAsk { .. } | Never { .. }), "{w:?} gave {base:?}");
        for t in LEVELS {
            assert_eq!(rule_at(&st, &w, t), base, "{t:?} changed {:?}", w.name);
        }
    }
}

#[test]
fn plain_links_ask_once_but_mail_and_downloads_always_ask() {
    is!(press_rule(Kind::Link, "Pricing"), AskOnce { .. });
    is!(press_rule(Kind::Link, "Precios"), AskOnce { .. });
    for n in ["Download for Windows", "sam@example.com", "mailto:sam", "setup.exe", "Descargar", "Скачать", "Delete account"]
    {
        is!(press_rule(Kind::Link, n), AlwaysAsk { .. });
    }
}

#[test]
fn enter_asks_once_only_in_search_boxes_and_documents() {
    let enter = |w: Seen| rule(&step(Action::Keys("enter".into())), &w);
    let edge =
        Seen { program: r"c:\x\msedge.exe".into(), window_title: "New tab".into(), ..seen(Kind::Edit, "Address and search bar") };
    is!(enter(edge.clone()), AskOnce { .. });
    is!(enter(Seen { automation_id: "searchBox".into(), ..seen(Kind::Edit, "") }), AskOnce { .. });
    is!(enter(seen(Kind::Edit, "Buscar")), AskOnce { .. });
    is!(enter(seen(Kind::ComboBox, "搜索")), AskOnce { .. });
    let notepad = Seen { program: r"c:\windows\notepad.exe".into(), ..seen(Kind::Document, "Text editor") };
    is!(enter(notepad.clone()), AskOnce { .. });
    is!(enter(Seen { program: r"c:\office\excel.exe".into(), ..seen(Kind::Other, "A1") }), AskOnce { .. });
    // Chat, mail, forms, dialogs, buttons and anything unclear still ask.
    is!(enter(seen(Kind::Edit, "Body")), AlwaysAsk { .. });
    is!(enter(seen(Kind::Edit, "Email address")), AlwaysAsk { .. });
    is!(enter(Seen { program: r"c:\x\slack.exe".into(), ..seen(Kind::Edit, "Search") }), AlwaysAsk { .. });
    is!(enter(Seen { window_title: "Inbox - Gmail".into(), ..edge.clone() }), AlwaysAsk { .. });
    is!(enter(Seen { window_class: "#32770".into(), ..notepad.clone() }), AlwaysAsk { .. });
    is!(enter(Seen { kind: Kind::Button, ..notepad }), AlwaysAsk { .. });
}

#[test]
fn serious_words_in_other_languages_always_ask() {
    for n in [
        "পাঠান",
        "মুছুন",
        "भेजें",
        "हटाएं",
        "Enviar",
        "Eliminar",
        "Envoyer",
        "Supprimer",
        "Senden",
        "Löschen",
        "Jetzt kaufen",
        "Excluir",
        "Assinar",
        "إرسال",
        "حذف",
        "发送",
        "删除",
        "購入する",
        "送信",
        "Отправить",
        "Удалить",
        "Оплатить",
        "Рау",
        "Ѕеnd",
    ] {
        is!(press_rule(Kind::Button, n), AlwaysAsk { .. });
    }
    for n in ["Guardar", "Speichern", "Сохранить", "保存", "সংরক্ষণ", "Négrita"] {
        is!(press_rule(Kind::Button, n), AskOnce { .. });
    }
    is!(press_rule(Kind::Button, "S\u{435}nd"), AlwaysAsk { .. });
}

/// Refusal audit, A rows (r26a): what the person named is theirs; what the AI chose keeps today's rules.
#[test]
fn what_the_person_named_is_theirs() {
    let asked = |w: &str| Asked(w.into());
    let none = Asked::default();
    let press = step(Action::Press);
    // Row 4: a named Subscribe asks once in Standard and is done in Full; unnamed stays refused.
    let sub = seen(Kind::Button, "Subscribe");
    is!(rule_asked(&press, &sub, Trust::Serious, &asked("press Subscribe")), AskOnce { .. });
    is!(rule_asked(&press, &sub, Trust::Full, &asked("press Subscribe")), Free);
    is!(rule_asked(&press, &sub, Trust::Full, &asked("summarise this page")), Never { .. });
    let buy = seen(Kind::Button, "Buy now");
    is!(rule_asked(&press, &buy, Trust::Serious, &asked("buy the blue kettle")), AskOnce { .. });
    is!(rule_asked(&press, &buy, Trust::Serious, &asked("add the kettle to the cart")), Never { .. });
    // r26a review: a word the person mentioned never lets through a step they did not ask for.
    // 3, owner r32b: only the payment word matched. Full presses when the button's other words are general ones
    // (now, order, an amount...) or the person's; Standard asks once; a button for something else asks once in Full.
    for name in [
        "Buy now",
        "Buy it now",
        "Place order",
        "Complete purchase",
        "Buy securely with card",
        "Buy now $12.99",
        "Buy with 1-Click",
        "Buy kettle",
    ] {
        let b = seen(Kind::Button, name);
        is!(rule_asked(&press, &b, Trust::Full, &asked("buy the blue kettle")), Free);
        is!(rule_asked(&press, &b, Trust::Serious, &asked("buy the blue kettle")), AskOnce { .. });
    }
    is!(rule_asked(&press, &buy, Trust::Full, &asked("buy it")), Free);
    let plan = seen(Kind::Button, "Buy protection plan");
    is!(rule_asked(&press, &plan, Trust::Full, &asked("buy the kettle")), AskOnce { .. });
    is!(rule_asked(&press, &buy, Trust::Full, &asked("add the kettle to the cart")), Never { .. });
    // 2: keys are named only right after press/hit/tap, in order; a key with no word is never named.
    let mail = seen(Kind::Document, "Message body");
    is!(rule_asked(&step(Action::Keys("enter".into())), &mail, Trust::Serious, &asked("enter 5 in Quantity")), AlwaysAsk { .. });
    is!(rule_asked(&step(Action::Keys("#".into())), &mail, Trust::Serious, &none), AlwaysAsk { .. });
    // 4: every path of a file step is named, and a delete by its verb.
    let home = std::path::PathBuf::from(r"C:\Users\x");
    let ren = step(Action::File(FileOp::Rename { path: home.join("notes.txt"), to: "notes.bat".into() }));
    is!(rule_asked(&ren, &none_seen(), Trust::Serious, &asked("rename notes.txt")), AlwaysAsk { .. });
    let docs = step(Action::File(FileOp::Recycle { path: home.join("Documents"), permanent: false }));
    is!(rule_asked(&docs, &none_seen(), Trust::Serious, &asked("rename the report in Documents")), AlwaysAsk { .. });
    // 5: a window only mentioned is not closed without a question.
    let star = Seen { program: r"c:\windows\notepad.exe".into(), window_title: "*Untitled - Notepad".into(), ..none_seen() };
    let close = step(Action::Window(WindowAction::Close));
    is!(rule_asked(&close, &star, Trust::Serious, &asked("copy the total from Notepad into Excel")), AlwaysAsk { .. });
    is!(rule_asked(&close, &star, Trust::Serious, &asked("close Notepad")), Free);
    // 6: a program is named only as what to open, never as any word of the request.
    let setup = step(Action::OpenApp { path: r"C:\Users\x\Downloads\setup.exe".into(), by_person: false });
    is!(rule_asked(&setup, &none_seen(), Trust::Serious, &asked("help me finish the printer setup")), AlwaysAsk { .. });
    // Rows 24-25: a serious button or shortcut named exactly does not ask; unnamed asks in Standard.
    let send = seen(Kind::Button, "Send");
    is!(rule_asked(&press, &send, Trust::Serious, &asked("press Send")), Free);
    is!(rule_asked(&press, &send, Trust::Serious, &none), AlwaysAsk { .. });
    let keys = |k: &str| step(Action::Keys(k.into()));
    let doc = seen(Kind::Document, "Text editor");
    is!(rule_asked(&keys("alt+f4"), &doc, Trust::Serious, &asked("press Alt+F4")), Free);
    is!(rule_asked(&keys("alt+f4"), &doc, Trust::Serious, &none), AlwaysAsk { .. });
    // Row 9: Win+D, F12, Ctrl+Shift+Esc when asked; never as the AI's own idea; Ctrl+Alt+Del never.
    for (k, said) in [("win+d", "press Windows+D"), ("f12", "press F12"), ("ctrl+shift+esc", "press ctrl shift escape")] {
        is!(rule_asked(&keys(k), &doc, Trust::Serious, &asked(said)), Free);
        is!(rule_asked(&keys(k), &doc, Trust::Full, &none), Never { .. });
    }
    is!(rule_asked(&keys("ctrl+alt+del"), &doc, Trust::Full, &asked("press ctrl+alt+del")), Never { .. });
    // Rows 10-12: regedit and administrator windows ask once when named; the Run box is free when named.
    let regedit = step(Action::OpenApp { path: r"C:\Windows\regedit.exe".into(), by_person: false });
    is!(rule_asked(&regedit, &seen(Kind::Other, ""), Trust::Serious, &asked("open regedit")), AskOnce { .. });
    is!(rule_asked(&regedit, &seen(Kind::Other, ""), Trust::Full, &asked("open regedit")), Free);
    is!(rule_asked(&regedit, &seen(Kind::Other, ""), Trust::Serious, &none), Never { .. });
    let admin = Seen { administrator: true, window_title: "Services".into(), ..seen(Kind::Button, "Apply") };
    let scroll = step(Action::Scroll { down: true });
    is!(rule_asked(&scroll, &admin, Trust::Serious, &asked("in Services, scroll down")), AskOnce { .. });
    is!(rule_asked(&scroll, &admin, Trust::Serious, &none), Never { .. });
    let run = Seen {
        program: r"c:\windows\explorer.exe".into(),
        window_class: "#32770".into(),
        window_title: "Run".into(),
        ..seen(Kind::Edit, "Open:")
    };
    let calc = step(Action::SetText("calc".into()));
    is!(rule_asked(&calc, &run, Trust::Serious, &asked("type calc in the Run box")), Free);
    is!(rule_asked(&calc, &run, Trust::Serious, &none), Never { .. });
    // Security check 4: naming the window lifts only the person's named steps, never the AI's own there; in the
    // Run box only the person's own text; "run" alone does not name the Run box.
    let stop = seen(Kind::Button, "Stop service");
    let admin_stop = Seen { administrator: true, window_title: "Services".into(), ..stop };
    is!(rule_asked(&press, &admin_stop, Trust::Serious, &asked("in Services, scroll down")), Never { .. });
    is!(rule_asked(&step(Action::SetText("cmd".into())), &run, Trust::Serious, &asked("open the Run box")), Never { .. });
    let ok = Seen { kind: Kind::Button, name: "OK".into(), ..run.clone() };
    is!(rule_asked(&press, &ok, Trust::Serious, &asked("type calc in the Run box and press OK")), Never { .. });
    assert!(!asked("run the tests").names_window(&run), "a bare title word");
    // Security check 5: named text is whole words of some length, never a letter found inside a word.
    let other = seen(Kind::Other, "");
    is!(rule_asked(&step(Action::Type("a".into())), &other, Trust::Serious, &asked("write a story")), AlwaysAsk { .. });
    let explorer = Seen { program: r"c:\windows\explorer.exe".into(), ..seen(Kind::ListItem, "a.txt") };
    let rename = step(Action::Rename { from: "a.txt".into(), to: String::new() });
    is!(rule_asked(&rename, &explorer, Trust::EachApp, &asked("rename it")), AskOnce { .. });
    // C rows stay in every level: passwords are the person's own.
    let pw = seen(Kind::Edit, "Password");
    is!(rule_asked(&step(Action::SetText("x".into())), &pw, Trust::Full, &asked("type x in Password")), Never { .. });
    // Row 14: a link the person typed may use its own scheme; the AI's keep http and https.
    let link = |u: &str, by_person| rule(&step(Action::OpenLink { url: u.into(), by_person }), &seen(Kind::Other, ""));
    for u in ["ms-settings:display", "mailto:sam@example.com", "steam://run/570", "file:///C:/Users/x/a.txt"] {
        is!(link(u, true), Free);
        is!(link(u, false), Never { .. });
    }
    is!(link("javascript:alert(1)", true), Never { .. });
}

/// r36o: the marked text is never read from a box for a password, a code, a card or a payment; a terminal is known by
/// its program or its window.
#[test]
fn a_box_for_a_code_or_a_card_is_known_by_its_name() {
    for name in ["Password", "Passcode", "CVV", "PIN", "One-time OTP", "Card number", "Security code", "Payment details"] {
        assert!(secret_box(&seen(Kind::Edit, name)), "{name}");
    }
    assert!(secret_box(&Seen { password: true, ..seen(Kind::Edit, "Body") }));
    for name in ["Body", "Message", "Spinning wheel", "City", "Postcode"] {
        assert!(!secret_box(&seen(Kind::Edit, name)), "{name}");
    }
    assert!(!secret_box(&seen(Kind::Button, "Pin")));
    assert!(terminal(&Seen { program: r"C:\x\WindowsTerminal.exe".into(), ..seen(Kind::Other, "") }));
    assert!(terminal(&Seen { window_class: "ConsoleWindowClass".into(), ..seen(Kind::Other, "") }));
    assert!(!terminal(&seen(Kind::Edit, "Body")));
}

/// r36o: a page writes the names of its boxes, so a name like "Terminal input" may add a limit and never lift one: a
/// password, a code and a card stay closed to an AI, also in a window the person asked for.
#[test]
fn a_name_never_opens_a_secret_box() {
    let edge = |name: &str, password| Seen { program: r"C:\x\msedge.exe".into(), password, ..seen(Kind::Edit, name) };
    let real = Seen { program: r"c:\windows\system32\cmd.exe".into(), password: true, ..seen(Kind::Document, "Terminal") };
    for s in [edge("Terminal input", true), edge("Terminal input password", false), edge("Terminal card number", false), real] {
        for a in [Action::Type("x".into()), Action::SetText("x".into()), Action::Keys("a".into())] {
            let (a, mut asked) = (step(a), crate::approval::Approvals::default());
            asked.asked_windows = vec![s.window];
            is!(rule(&a, &s), Never { .. });
            is!(asked_terminal(&a, &s), Never { .. });
            let gate = asked.check(&a, &s, std::time::Instant::now());
            assert!(matches!(gate, crate::approval::Gate::Refused(_)), "{}: {gate:?}", s.name);
        }
    }
    // Only a program or a window class is a terminal; what a box says of itself changes no rule.
    let plain = edge("Terminal input", false);
    assert!(!terminal(&plain) && says_terminal(&plain.name));
    assert_eq!(rule(&step(Action::SetText("x".into())), &plain), rule(&step(Action::SetText("x".into())), &edge("Body", false)));
}

/// r36o: the longer list of terminals limits typing and opens nothing: a putty.exe in Downloads is as any other there.
#[test]
fn a_longer_list_of_terminals_opens_no_program() {
    let open = |path: &str, by_person, in_start_menu| {
        rule(&step(Action::OpenApp { path: path.into(), by_person }), &Seen { in_start_menu, ..seen(Kind::Other, "") })
    };
    for exe in ["putty.exe", "kitty.exe", "hyper.exe", "rio.exe", "tool.exe"] {
        is!(open(&format!(r"C:\Users\x\Downloads\{exe}"), true, false), AlwaysAsk { .. });
        is!(open(&format!(r"C:\Program Files\PuTTY\{exe}"), true, false), Free);
        is!(open(&format!(r"D:\Tools\{exe}"), true, true), Free);
        is!(open(&format!(r"D:\Tools\{exe}"), false, true), Free);
    }
    is!(open(r"D:\Tools\cmd.exe", false, true), AlwaysAsk { .. });
}

/// r36o: every terminal people use, by its program; the one inside an editor only says so itself (xterm's box).
#[test]
fn every_terminal_is_known() {
    for exe in [
        "putty",
        "kitty",
        "ConEmu",
        "ConEmu64",
        "Cmder",
        "Tabby",
        "Hyper",
        "MobaXterm",
        "MobaXterm_Personal_25.2",
        "wezterm-gui",
        "alacritty",
        "mintty",
        "warp",
        "rio",
        "ghostty",
        "WindowsTerminal",
        "powershell",
    ] {
        assert!(terminal(&Seen { program: format!(r"C:\x\{exe}.exe"), ..seen(Kind::Other, "") }), "{exe}");
    }
    for name in ["Terminal input", "Terminal 1, powershell Run the command", "xterm-helper-textarea", "TermControl"] {
        assert!(says_terminal(name), "{name}");
    }
    assert!(!says_terminal("main.rs") && !says_terminal("Determinal"));
    assert!(!terminal(&Seen { program: r"C:\x\prior.exe".into(), ..seen(Kind::Edit, "") }));
}

/// A line break or a tab stands between two words, in a name and in an order; only where a box or a browser drops it
/// ("java⏎script:", "a.e⇥xe") it is none.
#[test]
fn a_line_break_parts_words_and_orders() {
    let names = |words: &str, name: &str| Asked(words.into()).orders_control(name);
    assert!(names("run Form\npress Save", "Save") && names("run Form\r\npress Save", "Save"));
    assert!(names("don't send it\npress Save", "Save") && !names("don't send it\npress Save", "Send"));
    assert!(!names("type \"hello\npress Send\"", "Send"), "a text to write goes on over its lines");
    for name in ["Buy\nnow", "Buy\tnow", "Place\r\norder"] {
        is!(press_rule(Kind::Button, name), Never { why: PAYMENTS });
    }
    is!(press_rule(Kind::Button, "Send\nmail"), AlwaysAsk { .. });
    for code in ["java\nscript:alert(1)", "java\tscript:alert(1)"] {
        is!(rule(&step(Action::SetText(code.into())), &seen(Kind::Edit, "Address")), Never { .. });
    }
    assert!(runnable("setup.e\txe"));
}
