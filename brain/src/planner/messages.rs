//! 0.0.5: an order to message somebody means sent. "Open Discord and message my friend named N1E6 hello": code finds the
//! chat, writes, sends and looks for the message, with no AI. What it cannot find the AI opens, and what the AI only
//! wrote is sent after it. "Write but don't send" and "send it when ..." are no such orders.

use super::facts::words_of;
use super::*;
pub(super) use words::{Message, orders_send, parted, to_somebody};
use words::{after, app_for, asked, bare, condition, held, is, is_app, name_ends, ours, people, unheld};

mod words;

/// How often a chat is looked at for what a step should bring, half a second apart.
const LOOKS: u32 = 6;
/// The one wait of an order for a program or page just opened, however often it is looked for.
const LOADS: Duration = Duration::from_secs(30);
pub(super) const LOOK: Duration = Duration::from_millis(500);
/// Hands wrote nothing, as the right chat is not to be seen: it may only be slow.
pub(super) fn may_be_slow(why: &str) -> bool {
    [NOT_OPEN, NOT_KNOWN].iter().any(|w| why.contains(w))
}

/// The one row of a person this part of an order is for, in a window with a chat box: pressing it opens their chat.
pub(super) fn is_their_row(s: &Screen, part: &str, name: &str) -> bool {
    let known = |w: &str| s.controls.iter().any(|c| fits(w, &own(&c.name)));
    let hers =
        |m: &Message| matches!(row(s, &m.to), Ok(Some((r, _))) if s.controls.iter().any(|c| c.n == r.n && c.name.trim() == name));
    chat_box(s).is_some() && people(part, &known, None).iter().any(hers)
}

/// How often a chat is looked for after its row was pressed: four seconds. Hands takes so many looks for one try (its `LOOKS`).
pub(super) const OPENS: u32 = 8;
/// Hands' words when the chat from before still shows, so the text was not written (hands/src/act.rs, NOT_OPEN).
const NOT_OPEN: &str = "that chat did not open: the one before it still shows";
/// The same when nothing over the messages says whose chat it is (NOT_KNOWN there).
const NOT_KNOWN: &str = "I cannot tell whose chat is open";
/// Hands' words when another window came forward before Enter (hands/src/act.rs, OTHER_FRONT).
const OTHER_FRONT: &str = "another window is in front";
/// The same when the page turned to something else (hands/src/act/control.rs).
const OTHER_PAGE: &str = "another tab or page came in front";
/// Nothing on the screen says whose chat is open.
const UNREAD: &str = "I cannot see whose chat this is.";

/// A chat in the list: its number, and the name and place it is known by once it is open.
#[derive(Debug, Clone)]
pub(super) struct Row {
    /// 0: a search found it out of view, and it is pressed by the name the list gives it.
    n: u32,
    called: String,
    kind: Kind,
    name: String,
    /// The name it has when what follows is the last message: "Mia" for "Mia hey 6d". The head of the chat decides.
    or: Option<String>,
    area: [i32; 4],
    /// What was open before it was pressed. None: it was not pressed.
    was: Option<Before>,
}

/// The chat before a row was pressed.
#[derive(Debug, Clone)]
pub(super) struct Before {
    /// A box to write in was there.
    chat: bool,
    /// The name over it, where, and whether it stood alone on its line.
    head: Option<(String, [i32; 4], bool)>,
    /// What stood under it in that chat.
    lines: Vec<String>,
    address: Option<String>,
}

impl Row {
    fn listed(&self) -> bool {
        matches!(self.kind, Kind::ListItem | Kind::TreeItem)
    }

    fn target(&self) -> Target {
        match self.n {
            0 => Target::Control { kind: self.kind, name: self.called.clone() },
            n => Target::Number(n),
        }
    }

    /// The row under the name before the last message, and under no other.
    fn short(self) -> Row {
        Row { name: self.or.unwrap_or(self.name), or: None, ..self }
    }
}

/// Where people are written to, each with the addresses it has in a browser.
const SITES: [(&str, &str); 11] = [
    ("discord", "discord.com ptb.discord.com canary.discord.com"),
    ("whatsapp", "web.whatsapp.com"),
    ("instagram", "instagram.com"),
    ("messenger", "messenger.com facebook.com"),
    ("telegram", "web.telegram.org"),
    ("slack", "app.slack.com"),
    ("teams", "teams.microsoft.com teams.live.com teams.cloud.microsoft"),
    ("signal", ""),
    ("facebook", "facebook.com messenger.com"),
    ("gmail", "mail.google.com"),
    ("outlook", "outlook.live.com outlook.office.com outlook.office365.com outlook.cloud.microsoft"),
];
/// What became of a message.
#[derive(Debug, Clone, PartialEq)]
pub(super) enum End {
    /// Nothing was written: its chat is not there.
    Open,
    Sent,
    /// It was sent off, and nobody saw it in the chat.
    Unseen,
    /// Why not, in one sentence.
    Not(String),
}

/// The words of a name, also of one typed with no accents ("jose" for "José"). A name of only an emoji is that emoji.
fn name_words(s: &str) -> Vec<String> {
    const PLAIN: [(&str, char); 8] = [
        ("áàâäãåā", 'a'),
        ("éèêëēę", 'e'),
        ("íìîïī", 'i'),
        ("óòôöõøō", 'o'),
        ("úùûüū", 'u'),
        ("ñńň", 'n'),
        ("çćč", 'c'),
        ("šś", 's'),
    ];
    let plain = |c: char| PLAIN.iter().find(|p| p.0.contains(c)).map_or(c, |p| p.1);
    let ws = words_of(&s.to_lowercase().chars().map(plain).collect::<String>());
    if !ws.is_empty() || s.is_ascii() {
        return ws;
    }
    // The mark that asks for the coloured picture is no part of it.
    let only: String = s.chars().filter(|c| !c.is_whitespace() && *c != '\u{fe0f}').collect();
    vec![only]
}

/// The name on screen is this person, or begins with their name: "N1E6 (direct message)".
fn fits(to: &str, name: &str) -> bool {
    let (to, name) = (name_words(to), name_words(name));
    // "unread, N1E6 (direct message)", "3 new messages, Mia"
    let from = name.iter().position(|w| !is("unread new message messages", w) && w.parse::<u32>().is_err()).unwrap_or(0);
    !to.is_empty() && (name.starts_with(&to) || name[from..].starts_with(&to))
}

/// This is no part of a name but what a list says beside it: "3 new messages", "direct message", "online".
fn beside(s: &str) -> bool {
    const SAID: [&str; 13] = [
        "unread",
        "new messages",
        "new message",
        "messages",
        "message",
        "direct",
        "online",
        "offline",
        "idle",
        "active now",
        "typing",
        "is",
        "now",
    ];
    let ws: Vec<String> = words_of(s).into_iter().filter(|w| w.parse::<u32>().is_err()).collect();
    let mut left = ws.join(" ");
    let mut told = false;
    while let Some(r) = SAID.iter().find_map(|p| if left == *p { Some("") } else { after(&left, p) }) {
        (told, left) = (true, r.to_string());
    }
    told && left.is_empty()
}

/// An order to write to somebody opens this: a place for messages, a mail program, or what its `head` names. "pathao" is
/// the verb there.
pub(super) fn may_open(name: &str, head: &str) -> bool {
    SITES.iter().any(|(a, _)| *a == name) || head.contains("mail") || head.contains(name) && !words::sends_word(name)
}

/// The name a row is of. A web chat's row says all in one: "Mia Active now hey 6d" is Mia, as the last message follows the
/// status. "Mia Online Shop" becomes Mia too: the head of that chat then names somebody else, and nothing is sent.
fn own(name: &str) -> String {
    let name = uncut(name);
    let ws: Vec<&str> = name.split_whitespace().collect();
    let status = |i: &usize| {
        let w = bare(ws[*i]);
        is("online offline idle typing", w) || is("active", w) && ws.get(i + 1).is_some_and(|n| is("now", bare(n)))
    };
    let Some(mut end) = (1..ws.len()).find(status) else { return name };
    // "Mia is typing hello"
    end -= usize::from(end > 1 && is("is", ws[end - 1]));
    ws[..end].join(" ").trim_end_matches([',', '(', '|', '-', '\u{00b7}', '\u{2022}', ' ']).to_string()
}

/// The name as it stands: "unread, Mia Lopez (direct message)" is Mia Lopez. Whatever is not known to stand beside a name is
/// part of it: "Mia (work)", "Mia, Ben, Rafi" and "Mia Online Shop" are no Mia.
fn uncut(name: &str) -> String {
    let count = |p: &str| words_of(p).iter().all(|w| w.parse::<u32>().is_ok());
    let mut end = 0;
    let mut from = None;
    for p in name.split([',', '(', ')', '|']) {
        let at = p.as_ptr() as usize - name.as_ptr() as usize;
        match from {
            None if beside(p) || count(p) => {}
            None => (from, end) = (Some(at), at + p.len()),
            // What follows "online" is the last message.
            Some(_) if beside(p) => break,
            Some(_) if count(p) => {}
            Some(_) => end = at + p.len() + usize::from(name[at + p.len()..].starts_with(')')),
        }
    }
    let part = name[from.unwrap_or(0)..end.max(from.unwrap_or(0))].trim();
    let ws: Vec<&str> = part.split_whitespace().collect();
    let from = (1..ws.len()).rev().find(|i| beside(&ws[..*i].join(" "))).unwrap_or(0);
    let end = (from + 1..ws.len()).find(|i| beside(&ws[*i..].join(" "))).unwrap_or(ws.len());
    if part.is_empty() { name.trim().to_string() } else { ws[from..end].join(" ") }
}

/// The row goes on after this person's name: the name in it, and whether what follows reads like the last message: "Mia hey
/// 6d", "Mia 12:03 hey", "Mia You: ok". Without a time "N1E6 fans" is a name, and "Mia Hey there 6d" may be one (false).
/// Last, whether it ends with a time.
fn goes_on(to: &str, name: &str) -> Option<(String, bool, bool)> {
    let name = own(name);
    let ws: Vec<&str> = name.split_whitespace().collect();
    let k = (1..ws.len()).find(|k| same(to, &ws[..*k].join(" ")))?;
    let next = ws[k..].iter().find(|w| w.chars().any(char::is_alphanumeric))?;
    let group = ws[k - 1].ends_with(',')
        || is("& + and y und o", ws[k])
        || words_of(&name).iter().any(|w| is("group members participants", w));
    const DAYS: &str = "yesterday gestern ayer monday tuesday wednesday thursday friday saturday sunday";
    let time = |w: &str| w.starts_with(|c: char| c.is_ascii_digit()) || is(DAYS, bare(w));
    // "6d", "3 min ago"
    let timed = ws[k + 1..].iter().rev().take(3).any(|w| time(w));
    let said = time(next) || is("you du t\u{fa}", bare(next)) || timed && next.starts_with(char::is_lowercase);
    (!group).then(|| (ws[..k].join(" "), said, timed))
}

/// `goes_on` with what reads like the last message.
fn says_more(to: &str, name: &str) -> bool {
    goes_on(to, name).is_some_and(|g| g.1)
}

/// Not only a name: a mark on "Mia Lopez hey 9d" does not tell whether that is Mia.
fn unsure(to: &str, name: &str) -> bool {
    goes_on(to, name).is_some_and(|g| g.1 || g.2)
}

/// The name begins with theirs and is of one person: a group is nobody.
fn longer(to: &str, name: &str) -> bool {
    let name = own(name);
    let group = name.contains([',', '&']) || words_of(&name).iter().any(|w| is("and group members participants", w));
    fits(to, &name) && !group
}

fn same(to: &str, name: &str) -> bool {
    let to = name_words(to);
    !to.is_empty() && to == name_words(name)
}

/// Whom the name of a chat's box names: "Message @N1E6"; "" for "Type a message". None: no such box.
pub(crate) fn whose(name: &str) -> Option<String> {
    const NAMES: [&str; 7] =
        ["type a message", "write a message", "send a message", "enter a message", "type message", "new message", "message"];
    let name = name.trim().trim_end_matches(['.', '\u{2026}']);
    if name.eq_ignore_ascii_case("aa") {
        return Some(String::new());
    }
    let rest = NAMES.iter().find_map(|n| if name.eq_ignore_ascii_case(n) { Some("") } else { after(name, n) })?;
    let rest = after(rest, "to").unwrap_or(rest);
    Some(if is("here", rest) { "" } else { rest }.trim_matches(['@', '#', ' ']).to_string())
}

/// A window with a subject or a box for whom it goes to is a form or mail, not a chat.
fn is_form(s: &Screen) -> bool {
    const FOR: &str = "subject to recipient recipients betreff an asunto para objet";
    let field = |c: &&Item| matches!(c.kind, Kind::Edit | Kind::Document) && c.enabled && !c.password;
    s.controls.iter().filter(field).any(|c| is(FOR, c.name.trim().trim_end_matches(':')))
}

/// The box a chat is written in, and whom its name names ("Message @N1E6"); an empty name says only what it is for.
fn chat_box(s: &Screen) -> Option<(&Item, String)> {
    let field = |c: &&Item| matches!(c.kind, Kind::Edit | Kind::Document) && c.enabled && !c.password;
    if is_form(s) {
        return None;
    }
    let mut all = s.controls.iter().filter(field).filter_map(|c| Some((c, whose(&c.name)?)));
    all.next().filter(|_| all.next().is_none())
}

/// The box, when the open chat is with this person: the box or the title says so, or the row chosen does. `chosen`: the row
/// their chat stands in; its whole name is theirs too. `marks`: a marked row is the open chat.
fn open_at<'a>(s: &'a Screen, request: &str, to: &str, chosen: Option<&Row>, marks: bool, known: bool) -> Option<&'a Item> {
    let (field, who) = chat_box(s)?;
    let app = app_for(request, to);
    // With a Jose and a José in the list, "Jose" is not José.
    let to_the_letter = |a: &str, b: &str| words_of(a) == words_of(b);
    let to_find = chosen.map_or(to, |r| r.name.as_str());
    let listed = s.controls.iter().any(|c| c.kind == Kind::ListItem && to_the_letter(to_find, &own(&c.name)));
    let theirs = |n: &str| same(to_find, n) && (!listed || to_the_letter(to_find, n));
    if !who.is_empty() {
        return theirs(&who).then_some(field);
    }
    // The title of a program nobody knows is no proof for the one the order names.
    let titled = known && (super::screen::browser(s) || app.is_none_or(|a| program(s).contains(a)));
    let title = titled && title_parts(s).any(|t| theirs(&t));
    let marked = marks && marked(s).is_some_and(|n| theirs(&n));
    let headed = chosen.is_some_and(|r| opened(s, r, field, to));
    (title || marked || headed).then_some(field)
}

/// `open_at` in a place for messages we know, or that the order names.
fn open_with<'a>(s: &'a Screen, request: &str, to: &str, chosen: Option<&Row>, marks: bool) -> Option<&'a Item> {
    right_place(request, app_for(request, to), s).then(|| open_at(s, request, to, chosen, marks, true)).flatten()
}

/// The page the person gave the order on, a site nobody knows, and they named no program: what they see and order is not
/// kept from them. `direct` is set for our own way only, never for what the AI sends.
fn their_page(run: &Running<'_>, to: &str, s: &Screen) -> bool {
    let same = |f: &Front| f.0 == s.window && f.2.is_some() && f.2 == host(s);
    app_of(run.request).is_none() && app_for(run.request, to).is_none() && run.direct.as_ref().is_some_and(same)
}

/// `open_with`, and on `their_page` too, when her row was chosen there and her box or head came up: a title or a marked row
/// is not enough ("Mia's Bakery", with a box "Message").
fn open_here<'a>(run: &Running<'_>, s: &'a Screen, to: &str, chosen: Option<&Row>, marks: bool) -> Option<&'a Item> {
    let there = || open_at(s, run.request, to, Some(chosen?), false, false).filter(|_| their_page(run, to, s));
    open_with(s, run.request, to, chosen, marks).or_else(there)
}

/// Whose row is marked in the list. Alone it proves whose chat is open, so nothing is cut from the name.
fn marked(s: &Screen) -> Option<String> {
    s.controls.iter().find(|c| c.kind == Kind::ListItem && c.on == Some(true)).map(|c| uncut(&c.name))
}

/// A marked row tells which chat is open, unless a step only chose it.
fn marks(report: &Report) -> bool {
    !report.did.iter().any(|d| matches!(d.action, Act::Do(Action::Select)))
}

/// The page a browser shows: the outermost document with an address, which the browser itself gives.
fn page(s: &Screen) -> Option<&Item> {
    let has =
        |c: &&Item| c.kind == Kind::Document && whose(&c.name).is_none() && c.value.as_deref().is_some_and(|v| v.contains("://"));
    let size = |c: &Item| i64::from(c.area[2] - c.area[0]) * i64::from(c.area[3] - c.area[1]);
    s.controls.iter().filter(has).reduce(|a, b| if size(b) > size(a) { b } else { a })
}

/// What begins over the page and is read before it is the browser's own: a link in Edge's favorites bar, which may hang into
/// the page, is no name of a chat and no row.
fn browsers_own(s: &Screen, c: &Item) -> bool {
    page(s).is_some_and(|p| {
        let first = s.controls.iter().find(|x| std::ptr::eq(*x, c) || std::ptr::eq(*x, p));
        c.area[1] < p.area[1] && first.is_some_and(|x| !std::ptr::eq(x, p))
    })
}

/// In the box's own column, over the box: beside the list, on whichever side of the box that stands.
fn over_box(r: &Row, field: &Item, a: [i32; 4]) -> bool {
    let beside = match field.area[2] <= r.area[0] {
        true => a[2] <= r.area[0] && a[2] > field.area[0],
        false => a[0] >= r.area[2] && a[0] < field.area[2],
    };
    beside && a[3] <= field.area[1]
}

/// The lines of the open chat from `top` down, without her name, times, counts and what every chat says.
fn lines(s: &Screen, r: &Row, field: &Item, top: i32) -> Vec<String> {
    const EVERY: &str = "today yesterday am pm m h d w min ago seen sent delivered read you edited";
    // A browser gives author, text and time as one name: what changes by itself is taken out of it.
    let text = |c: &Item| {
        let all = format!("{} {}", c.name, c.value.as_deref().unwrap_or("")).replace(|c: char| c.is_ascii_digit(), "");
        let ws: Vec<String> = words_of(&all).into_iter().filter(|w| !is(EVERY, w)).collect();
        (!ws.is_empty()).then(|| ws.join(" "))
    };
    let line = |c: &&Item| {
        matches!(c.kind, Kind::Other | Kind::ListItem | Kind::Link)
            && c.area[1] >= top
            && over_box(r, field, c.area)
            // Who wrote it, in the row of the message: the person's own name stands in every chat.
            && !s.controls.iter().any(|l| l.kind == Kind::ListItem && l.n != c.n && inside(c.area, l.area))
            && !beside(&c.name)
            && !same(&r.name, &c.name)
    };
    let mut all: Vec<String> = s.controls.iter().filter(line).filter_map(text).collect();
    all.sort();
    all.dedup();
    all
}

/// The names at the head of the open chat, topmost first: in the box's own column beside the list, not lower than the
/// list's first row. None of them is a row, stands in one, or is what a chat program writes there itself.
fn heads<'a>(s: &'a Screen, r: &Row, field: &Item) -> Vec<&'a Item> {
    const PICTURE: &str = "profile picture photo avatar";
    const OURS: &str = "audio video voice call calls start phone search info information details conversation menu more options pin \
        pinned messages members people threads notifications inbox help minimize maximize restore close back settings view show hide";
    let high = |a: [i32; 4]| a[3] - a[1];
    let row = |c: &&Item| c.kind == r.kind && (c.area[0] - r.area[0]).abs() < 5 && (high(c.area) - high(r.area)).abs() < 5;
    let page = page(s);
    let mut all: Vec<&Item> = s.controls.iter().filter(row).collect();
    all.sort_by_key(|c| c.area[1]);
    // A scrolled list: its topmost row, never more than that one, may begin above the part of the list that is shown.
    let cut = |top: &Item| {
        let (t, listed) = (top.area, |c: &&Item| !matches!(c.kind, Kind::ListItem | Kind::TreeItem));
        let holds = |c: &&Item| {
            matches!(c.kind, Kind::Other | Kind::Document)
                && (c.area[2] <= field.area[0].max(r.area[2] + 30) || c.area[0] >= field.area[2].max(r.area[0] - 30))
                && inside(r.area, c.area)
        };
        // The list itself; a picture or a line in the row holds no row.
        let list = s.controls.iter().filter(listed).filter(holds).max_by_key(|c| c.area[3] - c.area[1]);
        // The search box or a heading over the list covers it.
        let covers =
            |c: &Item| c.area[1] <= t[1] && c.area[3] > t[1] && c.area[0] < t[2] && c.area[2] > t[0] && !inside(t, c.area);
        list.is_some_and(|l| high(l.area) > high(t) && t[1] < l.area[1])
            || page.is_some_and(|p| t[1] < p.area[1])
            || s.controls.iter().filter(listed).any(covers)
    };
    let whole = all.iter().skip(usize::from(all.first().is_some_and(|t| cut(t))));
    let first = whole.map(|c| c.area[1]).next().unwrap_or(r.area[1]);
    let rows = || s.controls.iter().filter(|c| matches!(c.kind, Kind::ListItem | Kind::TreeItem));
    let is_name = |c: &Item| {
        let ws = words_of(&c.name);
        !c.name.trim().is_empty()
            && !beside(&c.name)
            && !ws.iter().any(|w| is(PICTURE, w))
            && (ws.is_empty() || !ws.iter().all(|w| is(OURS, w)))
    };
    let over = |c: &&Item| {
        !matches!(c.kind, Kind::Document | Kind::Edit | Kind::ListItem | Kind::TreeItem)
            && c.area[1] <= first
            && over_box(r, field, c.area)
            // A press may scroll the page a little: the edge of the page then cuts the name.
            && page.is_none_or(|p| c.area[3] > p.area[1] && inside([c.area[0], c.area[3], c.area[2], c.area[3]], p.area))
            && !browsers_own(s, c)
            && is_name(c)
            && !rows().any(|l| inside(c.area, l.area))
    };
    let mut all: Vec<&Item> = s.controls.iter().filter(over).collect();
    all.sort_by_key(|c| c.area[1]);
    all
}

/// No other name stands on the line of the topmost one: "Ben" and "Mia" side by side are a group. Smaller letters,
/// "@mia" and "last seen at 12:04" name nobody else.
fn alone(all: &[&Item]) -> bool {
    all.first().is_some_and(|h| {
        let on_its_line = |c: &Item| (h.area[1]..h.area[3]).contains(&((c.area[1] + c.area[3]) / 2));
        let high = |c: &Item| c.area[3] - c.area[1];
        let name = |c: &Item| {
            let numbered = words_of(&c.name).iter().any(|w| w.starts_with(|c: char| c.is_ascii_digit()));
            high(c) * 5 >= high(h) * 4 && !c.name.trim().starts_with('@') && !numbered
        };
        !all.iter().any(|c| on_its_line(c) && name(c) && !same(&h.name, &c.name))
    })
}

/// What stands in the box. Written in this same reply, it is not in the last reading yet.
fn stands_in(field: &Item, report: &Report) -> Option<String> {
    let wrote = report.did.iter().rev().find_map(|d| match &d.action {
        Act::Do(Action::SetText(t) | Action::Append(t) | Action::Type(t)) | Act::Type(t) if d.on == field.name => Some(t.clone()),
        _ => None,
    });
    field.value.clone().filter(|t| !t.trim().is_empty()).or(wrote)
}

/// What the window showed, to be compared with later.
fn copy(s: &Screen) -> Screen {
    let (title, program) = (s.title.clone(), s.program.clone());
    Screen { window: s.window, title, program, controls: s.controls.clone(), ..Screen::none() }
}

/// The message left unsent: held for "send it", or for the person's word whom it is for.
fn left_unsent(s: Option<&Screen>, request: &str, report: &Report) -> Result<again::Held, Box<again::Unsent>> {
    s.and_then(|s| waits_here(s, request, report)).ok_or_else(|| {
        let text = s.and_then(chat_box).and_then(|b| stands_in(b.0, report)).unwrap_or_default();
        Box::new(again::Unsent {
            order: request.into(),
            text,
            then: s.map(|s| Arc::new(copy(s))),
            at: Instant::now(),
            asked: None,
        })
    })
}

/// A bare "Mia" is a person: the order is for her, or the list has her row. "Ben" may begin a longer name, "thanks" none.
pub(super) fn is_known(s: Option<&Screen>, order: &str, name: &str) -> bool {
    let big = name.starts_with(char::is_uppercase);
    let row = |r: (Vec<Item>, bool)| (r.1 || big) && r.0.iter().any(|c| c.kind != Kind::Button);
    s.and_then(|s| rows(s, name)).is_some_and(row)
        || people(&whom(order), &|w| same(w, name), None).iter().any(|m| same(name, &m.to))
}

/// The message in the open chat, when the window says by itself that it is the chat of the one person of the order.
fn waits_here(s: &Screen, request: &str, report: &Report) -> Option<again::Held> {
    let order = whom(request);
    let names: Vec<String> = s.controls.iter().map(|c| whose(&c.name).unwrap_or_else(|| own(&c.name))).collect();
    let (field, _) = chat_box(s)?;
    let text = stands_in(field, report)?;
    let mut all = people(&order, &|w| names.iter().any(|n| fits(w, n)), Some(&text));
    let one = all.pop().filter(|_| all.is_empty())?;
    let name = whose(&field.name).filter(|w| !w.is_empty() && fits(&one.to, w)).unwrap_or(one.to.clone());
    // Else her row, pressed in this order, and her name over the chat since. Mia Lopez is not taken for Mia: a Mia may be in
    // the list out of sight.
    let chat = match open_with(s, &order, &name, None, false) {
        Some(_) => None,
        None => {
            let row = report.pressed.as_ref()?;
            let row = [row.clone(), row.clone().short()]
                .into_iter()
                .find(|r| same(&one.to, &r.name) && open_with(s, &order, &one.to, Some(r), false).is_some())?;
            let now = before(s, &row);
            Some((row, now))
        }
    };
    let name = chat.as_ref().map_or(name, |c| c.0.name.clone());
    let message = Message { text, found: Some(name), chosen: true, ..one };
    let (order, place) = (request.into(), place_of(s));
    Some(again::Held { order, window: s.window, place, message, chat, off: None, at: Instant::now() })
}

/// The open chat is still the one that `then` was read in: most of its lines are there, or with none its name stands in
/// the same place. A notice with her name over another chat has the lines of that chat.
fn still(s: &Screen, r: &Row, then: &Before) -> bool {
    let now = before(s, r);
    if !then.lines.is_empty() {
        return then.lines.iter().filter(|l| now.lines.contains(l)).count() * 2 >= then.lines.len();
    }
    let at = |b: &Before| b.head.as_ref().map(|h| h.1);
    at(&now).zip(at(then)).is_some_and(|(a, b)| (0..2).all(|i| (a[i] - b[i]).abs() <= 30))
}

/// The chat open now is the one of `then`: `still`, and the same name over it.
fn same_chat(s: &Screen, r: &Row, then: &Screen) -> bool {
    let (now, then) = (before(s, r), before(then, r));
    let name = |b: &Before| b.head.as_ref().map(|h| h.0.clone());
    name(&now) == name(&then) && still(s, r, &then)
}

/// The order without what puts the sending off: it still says whom it is for.
fn whom(request: &str) -> String {
    let order = unheld(request);
    condition(&order).map_or(order.clone(), |why| without(&order, &why))
}

/// The order without the condition: it still says whom it is for.
fn without(request: &str, why: &str) -> String {
    let at = request.to_lowercase().find(why).filter(|i| request.get(*i..i + why.len()).is_some());
    let mut order = request.to_string();
    if let Some(i) = at {
        order.replace_range(i..i + why.len(), "");
    }
    order.trim_matches([',', ' ']).to_string()
}

/// Where the page is, without what stands after "?" or "#".
fn address(s: &Screen) -> Option<String> {
    let all = page(s).or_else(|| s.controls.iter().find(|c| is_bar(s, c)))?.value.as_deref()?;
    all.split(['?', '#']).next().map(|a| a.trim_end_matches('/').to_string())
}

/// The chat as it is before this row is pressed.
fn before(s: &Screen, r: &Row) -> Before {
    let field = chat_box(s).map(|b| b.0);
    let all = field.map(|f| heads(s, r, f)).unwrap_or_default();
    let head = all.first().map(|h| (h.name.clone(), h.area, alone(&all)));
    let under = all.first().map_or(i32::MIN, |h| h.area[3]);
    let lines = field.map(|f| lines(s, r, f, under)).unwrap_or_default();
    Before { chat: field.is_some(), head, lines, address: address(s) }
}

/// This name at the head is the row's. A long one may be cut: "Maximiliana Konst..." when no other row begins so.
fn heads_as(s: &Screen, r: &Row, name: &str) -> bool {
    let (low, whole) = (name.trim().to_lowercase(), r.name.to_lowercase());
    let start = low.strip_suffix("...").or_else(|| low.strip_suffix('\u{2026}')).map(str::trim_end);
    let begins = |start: &str| {
        let other = |c: &Item| c.kind == r.kind && own(&c.name).to_lowercase().starts_with(start) && own(&c.name) != r.name;
        start.chars().filter(|c| c.is_alphanumeric()).count() >= 6 && whole.starts_with(start) && !s.controls.iter().any(other)
    };
    same(&r.name, name) || start.is_some_and(begins)
}

/// Her name `h` heads no chat but a notice: right under or beside it stands that she calls, that she types in some other
/// chat, or the name of the chat before. A button to call her, or only "typing", is none.
fn notice(s: &Screen, r: &Row, field: &Item, h: &Item, before: Option<&str>) -> bool {
    const CALLS: [&str; 11] = [
        "incoming",
        "calling",
        "ringing",
        "video call",
        "voice call",
        "eingehender anruf",
        "ruft an",
        "ruft dich an",
        "llamada entrante",
        "llamando",
        "ইনকামিং কল",
    ];
    const TYPES_IN: [&str; 3] = [" typing in ", " schreibt in ", " escribiendo en "];
    let high = h.area[3] - h.area[1];
    let button = |c: &Item| s.controls.iter().any(|b| b.kind == Kind::Button && inside(c.area, b.area));
    let near = |c: &&Item| {
        c.kind == Kind::Other
            && c.n != h.n
            && c.area[3] > h.area[1]
            && c.area[1] <= h.area[3] + high
            && over_box(r, field, c.area)
            && !button(c)
    };
    let plain = |t: &str| words_of(t).join(" ");
    let (her, old) = (plain(&r.name), before.map(plain).filter(|b| !b.is_empty()));
    s.controls.iter().filter(near).any(|c| {
        let all = plain(&c.name);
        let said = after(&all, &her).unwrap_or(&all);
        let said = after(said, "is").unwrap_or(said);
        let all = format!(" {all} ");
        CALLS.iter().any(|w| said == *w || after(said, w).is_some())
            || TYPES_IN.iter().any(|w| all.contains(w))
            || old.as_ref().is_some_and(|o| all.contains(&format!(" {o} ")))
    })
}

/// The row was pressed and its chat is open: its name alone is at the head, and the lines under it are no longer those of
/// the chat before. Her call, or her typing in a group, may put her name there too, but their lines stay.
fn opened(s: &Screen, r: &Row, field: &Item, to: &str) -> bool {
    let Some(was) = &r.was else { return false };
    let all = heads(s, r, field);
    let Some(h) = all.first().filter(|h| heads_as(s, r, &h.name) && alone(&all)) else { return false };
    if !was.chat {
        return true;
    }
    let hers = |n: &str| heads_as(s, r, n);
    // It was the open one already, on the same page.
    let already = was.head.as_ref().is_some_and(|(n, _, one)| *one && hers(n)) && same(to, &r.name) && was.address == address(s);
    // Her call was there before the press too, and the name of another chat of the list stands under it.
    let listed = |n: &str| s.controls.iter().any(|c| c.kind != Kind::Other && c.n != r.n && same(n, &own(&c.name)));
    let called = already && all.iter().any(|c| !hers(&c.name) && listed(&c.name)) && notice(s, r, field, h, None);
    if already && !called {
        return true;
    }
    let old = was.head.as_ref().map(|h| h.0.as_str()).filter(|n| !hers(n));
    // The page scrolled, and the name of the chat before is out of sight over hers: hers is only of who wrote.
    let over = |c: &Item| c.kind == Kind::Other && c.area[1] < h.area[1] && over_box(r, field, c.area);
    let scrolled = old.is_some_and(|n| s.controls.iter().any(|c| over(c) && same(n, &c.name)));
    if !called && (scrolled || notice(s, r, field, h, old)) {
        return false;
    }
    if !was.lines.is_empty() {
        let now = lines(s, r, field, i32::MIN);
        return was.lines.iter().filter(|l| now.contains(l)).count() * 2 < was.lines.len();
    }
    // An empty chat has no lines to tell by: her name must come in the very place of the one before.
    // shortcut: a notice over the name of an empty chat, in words `notice` does not know, passes for hers; close it when
    // Hands can tell a chat's heading from a notice.
    match &was.head {
        Some((n, a, _)) if !hers(n) => (0..2).all(|i| (h.area[i] - a[i]).abs() <= 30) && !all.iter().any(|c| same(n, &c.name)),
        _ => false,
    }
}

fn program(s: &Screen) -> String {
    exe(&s.program)
}

fn exe(program: &str) -> String {
    program.rsplit(['\\', '/']).next().unwrap_or("").to_lowercase().trim_end_matches(".exe").to_string()
}

/// "DiscordPTB.exe", "WhatsApp.Root.exe" and "ms-teams.exe" are theirs, "TeamSpeak.exe" is not Teams.
fn is_program(app: &str, program: &str) -> bool {
    let kind = |r: &str| r.is_empty() || is("ptb canary development desktop", r);
    let exe = exe(program);
    exe == app || exe.split(|c: char| !c.is_alphanumeric()).any(|w| w.strip_prefix(app).is_some_and(kind))
}

/// The parts of the window's title that may be a person: not the program's own name.
fn title_parts(s: &Screen) -> impl Iterator<Item = String> {
    let program = program(s);
    let parts: Vec<String> = s.title.split('|').flat_map(|t| t.split(" - ")).map(own).collect();
    parts.into_iter().filter(move |t| !is_app(t) && !same(&program, t))
}

/// The people an order writes to: those our code reads, else the one it addresses in other words, also when the list does
/// not show them. "Tomas Berg" in the list is said by "Tomas" or by all of it.
fn meant(request: &str, known: &dyn Fn(&str) -> bool, text: Option<&str>, s: &Screen) -> Vec<Message> {
    let all = people(request, known, text);
    if !all.is_empty() {
        return all;
    }
    let Some((name, rest)) = words::addressed(request, known) else { return all };
    let said = name_words(&format!("{name} {rest}"));
    let long = |c: &Item| {
        let row = name_words(&own(&c.name));
        row.iter().zip(&said).take_while(|(a, b)| a == b).count()
    };
    let n = s.controls.iter().map(long).max().unwrap_or(0).max(1);
    vec![Message::to(format!("{name} {rest}").split_whitespace().take(n).collect::<Vec<_>>().join(" "))]
}

/// The box a browser takes addresses in. A page may draw one of its own, which is none.
pub(super) fn is_bar(s: &Screen, c: &Item) -> bool {
    let n = c.name.to_lowercase();
    matches!(c.kind, Kind::Edit | Kind::ComboBox)
        && (["address and search bar", "address bar", "address field"].contains(&n.as_str()) || n.ends_with("enter address"))
        && !s.controls.iter().any(|d| d.kind == Kind::Document && d.n != c.n && inside(c.area, d.area))
}

/// A browser whose page has no address we can read.
pub(super) fn no_address(s: &Screen) -> bool {
    super::screen::browser(s) && host(s).is_none()
}

/// The site a browser shows, from the address of its page (a web app has no bar), else from its address bar. None: it
/// cannot be read.
fn host(s: &Screen) -> Option<String> {
    let page = page(s);
    let of = |c: &Item| {
        let v = c.value.as_deref()?.trim().to_lowercase();
        let v = v.split_once("://").map_or(v.as_str(), |x| x.1);
        let h = v.split(['/', '?', '#']).next()?.rsplit('@').next()?.split(':').next()?;
        let h = h.trim_start_matches("www.");
        (h.contains('.') && !h.contains(' ')).then(|| h.to_string())
    };
    if let Some(p) = page {
        return of(p);
    }
    // Two that differ tell nothing.
    let mut all = s.controls.iter().filter(|c| is_bar(s, c)).map(of);
    let one = all.next()??;
    all.all(|h| h.as_ref() == Some(&one)).then_some(one)
}

fn at(app: &str, host: &str) -> bool {
    SITES.iter().any(|(a, all)| *a == app && is(all, host))
}

/// The order names this as where it goes: "in Notepad", "on the Notepad", "to shop.example".
fn goes_to(request: &str, name: &str) -> bool {
    let low = format!(" {} ", words_of(&plan::unquoted(request)).join(" "));
    let name = words_of(name).join(" ");
    let into = ["in", "on", "into", "to"].iter().flat_map(|p| ["", "the ", "my "].map(|t| format!(" {p} {t}{name} ")));
    !name.is_empty() && into.into_iter().any(|p| low.contains(&p))
}

/// The program for messages the order names, the first of them.
fn app_of(request: &str) -> Option<&'static str> {
    let low = format!(" {} ", words_of(&plan::unquoted(request)).join(" "));
    let said =
        |a: &str| ["on", "in", "via", "using", "with", "open"].iter().filter_map(|p| low.find(&format!(" {p} {a} "))).min();
    SITES.iter().filter_map(|(a, _)| Some((said(a)?, *a))).min().map(|x| x.1)
}

/// This is no other place for messages than the order names. In a browser its site tells, never its title.
fn right_place(request: &str, app: Option<&str>, s: &Screen) -> bool {
    if !super::screen::browser(s) {
        let program = program(s);
        let is_one = SITES.iter().find(|(a, _)| program.contains(a));
        return app.is_none_or(|a| is_one.is_none_or(|x| x.0 == a));
    }
    let Some(h) = host(s) else { return false };
    let label = h.rsplit('.').nth(1).unwrap_or("");
    match app {
        Some(a) => at(a, &h),
        None => SITES.iter().any(|(a, _)| at(a, &h)) || goes_to(request, &h) || goes_to(request, label),
    }
}

/// The program for messages the order sends in, when this is plainly another place.
fn elsewhere(request: &str, s: &Screen) -> Option<&'static str> {
    let app = app_of(request).filter(|a| goes_to(request, a))?;
    (!right_place(request, Some(app), s) && (!super::screen::browser(s) || host(s).is_some())).then_some(app)
}

/// The order names the place this window is: the person whose chat or mail is open, else the program or the site. What
/// cannot be told is not named.
pub(super) fn named_place(request: &str, s: &Screen) -> bool {
    // The names people say for programs whose file is called otherwise.
    const CALLED: [(&str, &str); 4] =
        [("winword", "word"), ("mspaint", "paint"), ("powerpnt", "powerpoint"), ("code", "vs code")];
    let web = super::screen::browser(s);
    let site = |h: &str| goes_to(request, h) || app_of(request).is_some_and(|a| at(a, h) && goes_to(request, a));
    if web && !host(s).is_some_and(|h| site(&h) || SITES.iter().any(|(a, _)| at(a, &h))) {
        return false;
    }
    let to: Vec<String> = people(request, &|_| false, None).into_iter().map(|m| m.to).collect();
    let field = |c: &&Item| matches!(c.kind, Kind::Edit | Kind::Document | Kind::ComboBox);
    let boxes = s.controls.iter().filter(field).filter(|c| whose(&c.name).is_some()).count();
    if boxes > 1 {
        return false;
    }
    if chat_box(s).is_some() {
        return to.iter().any(|to| open_with(s, request, to, None, true).is_some());
    }
    let goes = |c: &&Item| is("to cc bcc recipient recipients an para", c.name.trim().trim_end_matches(':'));
    let mail: Vec<&Item> = s.controls.iter().filter(field).filter(goes).collect();
    if !mail.is_empty() {
        // An address is only theirs when the person wrote it: any name may stand before one.
        let wrote = |a: &str| {
            a.contains('@')
                && request.to_lowercase().split_whitespace().any(|w| w.trim_matches([',', '.', ':']) == a.to_lowercase())
        };
        let ok = |a: &str| wrote(a) || !a.contains('@') && to.iter().any(|t| same(t, a));
        let all: Option<Vec<&str>> = mail.iter().map(|c| c.value.as_deref()).collect();
        let all: Vec<&str> =
            all.iter().flatten().flat_map(|v| v.split([',', ';', '\n'])).map(str::trim).filter(|a| !a.is_empty()).collect();
        return right_place(request, app_of(request), s)
            && mail.iter().all(|c| c.value.is_some())
            && !all.is_empty()
            && all.into_iter().all(ok);
    }
    if web {
        return host(s).is_some_and(|h| site(&h));
    }
    let program = program(s);
    goes_to(request, &program) || CALLED.iter().any(|(p, n)| *p == program && goes_to(request, n))
}

/// The order has a message sent to this person now, in any language `words.rs` reads.
pub(crate) fn writes_to(request: &str, name: &str) -> bool {
    people(request, &|_| false, None).iter().any(|m| same(&m.to, name.trim_start_matches('@')))
}

/// Which program and site a window is, whatever its title says.
pub(super) fn place_of(s: &Screen) -> (String, Option<String>) {
    (program(s), host(s))
}

/// The name to look for: "Mia", or the row the person chose when several were.
fn name_of(m: &Message) -> &str {
    m.found.as_deref().filter(|_| m.chosen).unwrap_or(&m.to)
}

/// The window in front when the order was given: its number, title and site.
pub(super) type Front = (u64, String, Option<String>);

pub(super) fn front(s: &Screen) -> Front {
    (s.window, s.title.clone(), host(s))
}

/// The order has something of the person's written in the window that was in front ("write my address here", "fill in the
/// form", "fill in my address"), and this is still that window, in a browser on the same site. One that only reads ("what
/// does this say") gives nothing away.
pub(super) fn front_meant(request: &str, was: &Front, s: &Screen) -> bool {
    const HERE: &str = "this here form it these ekhane eta এখানে এটা hier dies aquí aqui esto";
    const FILLS: &str = "fill write put enter type paste complete add insert";
    // Verbs that may stand anywhere in their order.
    const WRITES: &str =
        "likho lekho likhe লিখ লিখো লেখো লিখে schreib schreibe füll fülle trag trage escribe escribir rellena completa";
    const LEADS: &str = "please now then and also just can could would you i want to need kindly";
    const MINE: &str = "my me i where mine amar আমার mein meine meinen mi mis";
    let same_page = !super::screen::browser(s) || was.2.is_some() && was.2 == host(s);
    if was.0 != s.window || !same_page || app_of(request).is_some() || !people(request, &|_| false, None).is_empty() {
        return false;
    }
    let ws = words_of(&plan::unquoted(request));
    // "in Notepad", "to the shop": another place, perhaps. "fill in", "type in" and "to write" are none.
    let elsewhere = |i: usize| {
        let verb = ws[i] == "in" && (ws[i.saturating_sub(2)..i].iter().any(|w| w == "fill") || i > 0 && ws[i - 1] == "type");
        let next = ws[i + 1..].iter().find(|w| !is("the my a an", w));
        is("in on into onto to at", &ws[i]) && !verb && next.is_some_and(|w| !is(HERE, w) && !is(FILLS, w))
    };
    let writes = plan::clauses(&plan::unquoted(request)).iter().any(|c| {
        let c = words_of(c);
        let verb = c.iter().find(|w| !is(LEADS, w)).is_some_and(|w| is(FILLS, w)) || c.iter().any(|w| is(WRITES, w));
        verb && c.iter().any(|w| is(HERE, w) || is(MINE, w))
    });
    writes && !(0..ws.len()).any(elsewhere)
}

fn inside(a: [i32; 4], b: [i32; 4]) -> bool {
    a[0] >= b[0] && a[1] >= b[1] && a[2] <= b[2] && a[3] <= b[3]
}

/// The rows that may be this person's: of the exact name (true), else all that begin with it.
fn rows(s: &Screen, to: &str) -> Option<(Vec<Item>, bool)> {
    let rows = |ok: &dyn Fn(&str) -> bool, kinds: &[Kind]| {
        let all = s.controls.iter().filter(|c| c.enabled && kinds.contains(&c.kind) && ok(&c.name));
        all.filter(|c| !browsers_own(s, c)).cloned().collect::<Vec<Item>>()
    };
    const LISTED: &[Kind] = &[Kind::ListItem, Kind::TreeItem];
    const LOOSE: &[Kind] = &[Kind::Link, Kind::Button];
    let whole = |n: &str| same(to, n);
    let theirs = |n: &str| same(to, &own(n));
    let more = |n: &str| says_more(to, n);
    let begins = |n: &str| longer(to, n);
    type Way<'a> = (&'a dyn Fn(&str) -> bool, &'a [Kind], bool);
    let ways: [Way; 8] = [
        (&whole, LISTED, true),
        (&theirs, LISTED, true),
        (&whole, LOOSE, true),
        (&theirs, LOOSE, true),
        // Before the lines of an open chat, which are listed too: "Mia Lopezgood evening".
        (&more, LISTED, false),
        (&more, LOOSE, false),
        (&begins, LISTED, false),
        (&begins, LOOSE, false),
    ];
    ways.into_iter().map(|(ok, kinds, exact)| (rows(ok, kinds), exact)).find(|r| !r.0.is_empty())
}

/// This person's row: the exact name (true), else the only one that begins with it. Err: several people fit, asked which.
fn row(s: &Screen, to: &str) -> Result<Option<(Row, bool)>, String> {
    let Some((mut found, exact)) = rows(s, to) else { return Ok(None) };
    // A Jose comes before a José.
    if found.iter().any(|c| words_of(&own(&c.name)) == words_of(to)) {
        found.retain(|c| words_of(&own(&c.name)) == words_of(to));
    }
    // "Mia hey 6d" comes before "Mia Lopez hey 9d", and then only a chat named exactly Mia is hers.
    let another = |c: &Item| longer(to, &c.name) && !says_more(to, &c.name);
    let picked = !exact && says_more(to, &found[0].name) && s.controls.iter().any(another);
    // A link in a row of the same name is the row.
    let outer = found[0].area;
    found.dedup_by(|b, a| a.name == b.name && inside(b.area, a.area));
    match found.as_slice() {
        [one] => {
            let or = goes_on(to, &one.name).map(|g| g.0).filter(|_| !exact);
            let row =
                Row { n: one.n, called: one.name.clone(), kind: one.kind, name: own(&one.name), or, area: outer, was: None };
            Ok(Some((if picked { row.short() } else { row }, exact)))
        }
        [a, b, ..] if own(&a.name) != own(&b.name) => {
            Err(format!("Which one: {} or {}?", clean(&own(&a.name)), clean(&own(&b.name))))
        }
        // Two people of one name: nothing here tells them apart.
        _ => Ok(None),
    }
}

/// How this chat sends: its one Send button, else Enter in the box.
fn way_off(s: &Screen, field: u32) -> (Target, Act) {
    let send = |c: &&Item| c.kind == Kind::Button && c.enabled && (same("send", &c.name) || same("send message", &c.name));
    let mut buttons = s.controls.iter().filter(send);
    match (buttons.next(), buttons.next()) {
        (Some(b), None) => (Target::Number(b.n), Act::Do(Action::Press)),
        _ => (Target::Number(field), Act::Do(Action::Keys("enter".into()))),
    }
}

/// How often the text stands in the window outside the boxes.
fn shown_lines(controls: &[Item], text: &str) -> usize {
    let flat = |t: &str| t.split_whitespace().collect::<Vec<_>>().join(" ");
    let text = flat(text);
    let boxed = |c: &&Item| !(matches!(c.kind, Kind::Edit | Kind::ComboBox) || c.kind == Kind::Document && c.value.is_some());
    let has = |c: &&Item| flat(&c.name).contains(&text) || c.value.as_deref().is_some_and(|v| flat(v).contains(&text));
    controls.iter().filter(boxed).filter(has).count()
}

fn holds(field: &Item, text: &str) -> bool {
    field.value.as_deref().is_some_and(|v| words_of(v) == words_of(text) && !v.trim().is_empty())
}

/// Until when what this order opened is waited for.
fn loaded_by(run: &mut Running<'_>) -> tokio::time::Instant {
    *run.loads.get_or_insert_with(|| tokio::time::Instant::now() + LOADS)
}

/// The step sent something off: Enter, or a button for it.
pub(super) fn sends(d: &Did) -> bool {
    match &d.action {
        Act::Do(Action::Keys(k)) => is("enter ctrl+enter", k),
        Act::Do(Action::Press | Action::Click { .. }) => words_of(&d.on).first().is_some_and(|w| w == "send"),
        _ => false,
    }
}

impl Planner {
    /// The program the person's order sends in, by name.
    fn chat_named(&self, run: &Running<'_>) -> Option<String> {
        if self.mode != Mode::Act || self.origin != Origin::Person || run.blind {
            return None;
        }
        let app = asked(run.request, &|_| false)?.app?.to_lowercase();
        Some(app.trim_end_matches(" app").to_string())
    }

    /// This window is that program, or a browser that shows its site now: a title alone proves nothing ("discord rules -
    /// Google Search"). False: it is, and its page still loads.
    async fn shows(&self, app: &str, w: &sc_core::protocol::Win) -> Option<bool> {
        let web = super::screen::is_browser(&w.program);
        if w.ours || !web && (!is_program(app, &w.program) || w.title.to_lowercase().contains("updater")) {
            return None;
        }
        let s = self.hands(Cmd::Read { window: Some(w.window) }).await.and_then(super::screen::as_screen).ok();
        let known = SITES.iter().any(|(a, _)| *a == app);
        let site = |h: String| at(app, &h) || !known && h.rsplit('.').nth(1) == Some(app);
        if web && !s.as_ref().and_then(host).is_some_and(site) {
            return None;
        }
        let row = |c: &Item| matches!(c.kind, Kind::ListItem | Kind::TreeItem | Kind::Link);
        Some(s.is_none_or(|s| s.controls.iter().any(row) || chat_box(&s).is_some()))
    }

    /// "message Mia hello on Discord", "open Discord and message Mia hello": one that is open already, the first in the list,
    /// comes to the front and is the window of the order (`run.bound`), so none is opened anew.
    pub(super) async fn chat_there(&self, run: &mut Running<'_>, held: &mut Option<String>) {
        let Some(app) = self.chat_named(run) else { return };
        let Ok(Reply::Windows(ws)) = self.hands(Cmd::Windows).await else { return };
        // Behind our own bar or window it is worked in as it is, also when Windows does not bring it to the front.
        let behind = ws.iter().find(|w| !w.ours && w.area[0] > -30000).map(|w| w.window);
        for w in &ws {
            if self.cancel.is_on() {
                return;
            }
            let Some(ready) = self.shows(&app, w).await else { continue };
            if !w.front && !self.to_front(w.window, held).await && behind != Some(w.window) {
                return;
            }
            run.bound = Some(w.window);
            if !ready {
                run.done_first = Some(DoneFirst { said: String::new(), rest: run.request.to_string() });
            }
            return;
        }
    }

    /// The program the order names is opened when `chat_there` found none, and waited for. True: which window is meant is
    /// known, and no title is asked.
    pub(super) async fn chat_app(&self, run: &mut Running<'_>, on: &mut (dyn FnMut(Update) + Send)) -> bool {
        let Some(app) = self.chat_named(run) else { return false };
        if run.bound.is_none() {
            if run.done_first.is_none() {
                let said = self.pc_phrase(run, &format!("open {app}"), &app, true).await;
                if !run.report.ran.last().is_some_and(|r| r.1) {
                    return false;
                }
                on(Update::Say(said.clone()));
                run.done_first = Some(DoneFirst { said, rest: run.request.to_string() });
            }
            let until = loaded_by(run);
            while tokio::time::Instant::now() < until {
                tokio::time::sleep(LOOK).await;
                let Ok(Reply::Windows(ws)) = self.hands(Cmd::Windows).await else { break };
                if self.cancel.is_on() {
                    break;
                }
                let Some(w) = ws.iter().find(|w| w.front) else { continue };
                // A program that is called otherwise ("olk.exe") was just opened: here its title is enough.
                let title = w.title.to_lowercase();
                let titled = !super::screen::is_browser(&w.program) && title.contains(&app) && !title.contains("updater");
                if titled || self.shows(&app, w).await.is_some() {
                    run.bound = Some(w.window);
                    break;
                }
            }
        }
        run.ws = match self.hands(Cmd::Windows).await {
            Ok(Reply::Windows(ws)) => ws,
            _ => vec![],
        };
        true
    }

    /// The order's messages, each written and sent in its own chat. Called before the AI and once more after it, for what
    /// it opened or only wrote. True: every one had its end, and nothing is left for the AI.
    pub(super) async fn messages(&self, run: &mut Running<'_>) -> bool {
        if self.mode != Mode::Act || self.origin != Origin::Person || run.blind {
            return false;
        }
        let first = run.sending.is_empty();
        // Where the name ends is a guess for code: the AI reads it, and code only when there is none that thinks.
        let alone = !first && run.report.did.is_empty() && (run.report.calls == 0 || self.model.small());
        let guessed = |s: &(Message, End)| s.1 == End::Open && guess(&s.0);
        if run.report.halted.is_some() {
            if !run.report.no_plan || !alone || self.cancel.is_on() || !run.sending.iter().any(guessed) {
                return false;
            }
            run.report.halted = None;
        }
        if !first {
            // The AI took its time: another chat may be in front by now.
            self.reread(&mut run.screen, None, false).await;
        }
        let Some(s) = &run.screen else { return false };
        if first {
            let names: Vec<&str> = s.controls.iter().filter(|c| c.kind != Kind::Edit).map(|c| c.name.as_str()).collect();
            let known = |w: &str| names.iter().any(|n| fits(w, n));
            let all = asked(run.request, &known).map(|a| a.all).unwrap_or_default();
            run.sending = all.into_iter().map(|m| (m, End::Open)).collect();
        }
        if run.sending.is_empty() {
            return self.send_written(run).await;
        }
        // "message jose hola": what the AI wrote tells where the name ends.
        let wrote = run.report.did[run.own_steps.min(run.report.did.len())..].iter().rev().find_map(|d| match &d.action {
            Act::Do(Action::SetText(t) | Action::Append(t)) if whose(&d.on).is_some() => Some(t.trim().to_string()),
            _ => None,
        });
        for (m, _) in run.sending.iter_mut().filter(|s| guessed(s)) {
            let all = format!("{} {}", m.to, m.text);
            let to = wrote.as_deref().filter(|t| !t.is_empty()).and_then(|t| all.strip_suffix(t)).map(str::trim_end);
            if let (Some(to), Some(text)) = (to.filter(|t| t.len() >= m.to.len()), &wrote) {
                *m = Message { to: to.to_string(), text: text.clone(), clear: true, ..m.clone() };
            }
        }
        let ai_sent = run.report.did[run.own_steps.min(run.report.did.len())..].iter().any(sends);
        let (mut unclear, mut stop) = (vec![], false);
        for i in 0..run.sending.len() {
            if run.sending[i].1 == End::Open && (alone || !guess(&run.sending[i].0)) {
                let m = run.sending[i].0.clone();
                run.direct = run.front.clone().or_else(|| run.screen.as_ref().map(front));
                run.sending[i].1 = self.message(run, &m).await;
                run.direct = None;
                if matches!(&run.sending[i].1, End::Not(why) if why.starts_with("Which one:")) {
                    unclear.push(i);
                }
                run.own_steps = run.report.did.len();
                // Only a stop holds for all: who comes after one that failed still gets theirs.
                stop = self.cancel.is_on() || run.report.halted.is_some();
                if stop {
                    break;
                }
            }
        }
        // Which of them is meant: one question at a time, and the answer goes on with what waits (`again.rs`).
        if let Some((&i, later)) = unclear.split_first() {
            self.hold_question(run, i, later);
            let mut at = 0..;
            run.sending.retain(|_| !later.contains(&at.next().unwrap_or(0)));
        }
        if stop {
            return true;
        }
        let (left, ended): (Vec<_>, Vec<_>) = run.sending.iter().cloned().partition(|s| s.1 == End::Open);
        if left.is_empty() || ended.is_empty() {
            return left.is_empty();
        }
        // What is not there for one of them is looked for by the AI, once.
        let left: Vec<String> = left.iter().map(|(m, _)| said(m)).collect();
        // In the person's own words: a name read from the screen must not speak to the AI as ours.
        let ended: Vec<String> =
            ended.iter().map(|(m, end)| format!("{}: {}.", m.to, if *end == End::Sent { "sent" } else { "not sent" })).collect();
        run.done_first = Some(DoneFirst { said: ended.join(" "), rest: left.join(", then ") });
        !first && !ai_sent
    }

    /// One step for this message. Judged by its own words: another person of the order is not the one meant here.
    pub(super) async fn chat_step(&self, run: &mut Running<'_>, m: &Message, at: Target, act: Act) -> Result<(), String> {
        run.acted = true;
        let steps = json!({"steps": [{"target": at, "action": act}]});
        // Only writing needs the text: "Ben is here" for Mia Lopez names no other row.
        let words = match &act {
            Act::Do(Action::SetText(_)) => said(m),
            _ => format!("message {}", m.to),
        };
        let (screen, task) = (&mut run.screen, &mut run.task);
        match self.act(&steps, Run { ours: true, ..Run::default() }, screen, task, &mut run.limits, &mut run.report, &words).await
        {
            Flow::Halt(why) | Flow::Finished { said: why, .. } => {
                run.report.halted = Some(why.clone());
                Err(why)
            }
            Flow::Go(r) if !small::went(&r) => Err(format!("{}{}", plan::COULD_NOT, small::why(&r))),
            Flow::Go(_) => Ok(()),
        }
    }

    async fn message(&self, run: &mut Running<'_>, m: &Message) -> End {
        // The AI wrote it already, in this person's box or in one that names nobody: never written or sent twice.
        let writes = |d: &Did| match &d.action {
            Act::Do(Action::SetText(t) | Action::Append(t)) => Some(words_of(t)),
            _ => None,
        };
        let ai = &run.report.did[run.own_steps.min(run.report.did.len())..];
        let box_of = |d: &Did| whose(&d.on).filter(|w| w.is_empty() || fits(name_of(m), w));
        let wrote = ai.iter().rposition(|d| writes(d).is_some_and(|t| t == words_of(&m.text)) && box_of(d).is_some());
        let mut opened = None;
        if let Some(i) = wrote {
            let named = box_of(&ai[i]).is_some_and(|w| !w.is_empty());
            let sent = ai[i + 1..].iter().take_while(|d| writes(d).is_none()).any(sends);
            let (field, chosen) = match self.open_chat(run, m).await {
                Ok(Some(f)) => f,
                // No chat we know: the ledger judges it like any other work.
                Ok(None) => return End::Open,
                Err(why) => return End::Not(why),
            };
            if sent {
                // Sent from the box with this name, its line in this chat is enough; else it must be a new one.
                let was = if named { 0 } else { shown_lines(&run.was, &m.text) };
                return self.look_for(run, &m.text, was).await;
            }
            let there =
                run.screen.as_ref().and_then(|s| s.controls.iter().find(|c| c.n == field)).is_some_and(|f| holds(f, &m.text));
            if there {
                return self.send_off(run, field, m, chosen.as_ref()).await;
            }
            opened = Some((field, chosen));
        }
        let (field, chosen) = match opened {
            Some(f) => f,
            None => match self.open_chat(run, m).await {
                Ok(Some(f)) => f,
                Ok(None) => return End::Open,
                Err(why) => return End::Not(why),
            },
        };
        self.write_and_send(run, m, field, chosen).await
    }

    /// Into the box of the open chat of this person, and off.
    async fn write_and_send(&self, run: &mut Running<'_>, m: &Message, field: u32, mut chosen: Option<Row>) -> End {
        let write = || Act::Do(Action::SetText(m.text.clone()));
        let mut wrote = self.chat_step(run, m, Target::Number(field), write()).await;
        // Nothing was written: the chat is waited for, then its row is pressed once more.
        let late = |w: &Result<(), String>| w.as_ref().is_err_and(|why| may_be_slow(why));
        'late: for press in [false, true] {
            if !late(&wrote) {
                break;
            }
            if let Some(r) = chosen.as_mut().filter(|_| press) {
                let act = if r.listed() { Act::Click { button: Button::Left, times: 1 } } else { Act::Do(Action::Press) };
                if let Err(why) = self.chat_step(run, m, r.target(), act).await {
                    return End::Not(why);
                }
            }
            for _ in 0..OPENS {
                if self.cancel.is_on() {
                    break 'late;
                }
                tokio::time::sleep(LOOK).await;
                self.reread(&mut run.screen, None, false).await;
                let hers = |s: &Screen| open_here(run, s, name_of(m), chosen.as_ref(), false).map(|f| f.n);
                if let Some(n) = run.screen.as_ref().and_then(hers) {
                    wrote = self.chat_step(run, m, Target::Number(n), write()).await;
                    if !late(&wrote) {
                        break 'late;
                    }
                }
            }
        }
        match wrote {
            Err(why) if why.contains(NOT_OPEN) => return End::Not(not_open(m)),
            Err(why) if why.contains(NOT_KNOWN) => return End::Not(format!("{NOT_KNOWN}, so I wrote nothing.")),
            Err(why) => return End::Not(why),
            Ok(()) => {}
        }
        // The box as it is now: its number may have changed, and another chat may have come to the front.
        let Some(s) = &run.screen else { return End::Not("The chat closed before I could send it.".into()) };
        let hers = open_here(run, s, name_of(m), chosen.as_ref(), marks(&run.report));
        match hers.filter(|f| holds(f, &m.text)).map(|f| f.n) {
            Some(n) => self.send_off(run, n, m, chosen.as_ref()).await,
            None => End::Not(format!("I could not write the message to {}, so I sent nothing.", clean(&m.to))),
        }
    }

    /// The box of the chat with this person, opened by its row when another one is open, and where that row stood. None:
    /// there is no such row.
    async fn open_chat(&self, run: &mut Running<'_>, m: &Message) -> Result<Option<(u32, Option<Row>)>, String> {
        let to = name_of(m);
        let until = run.done_first.is_some().then(|| loaded_by(run));
        loop {
            let Some(s) = &run.screen else { return Ok(None) };
            if let Some(f) = open_with(s, run.request, to, None, marks(&run.report)) {
                return Ok(Some((f.n, None)));
            }
            if !matches!(row(s, to), Ok(None)) || self.cancel.is_on() {
                break;
            }
            if until.is_none_or(|u| tokio::time::Instant::now() >= u) {
                break;
            }
            tokio::time::sleep(LOOK).await;
            self.reread(&mut run.screen, None, false).await;
        }
        let Some(mut row) = self.find_row(&mut run.screen, m).await? else { return Ok(None) };
        if !same(to, &row.name) {
            for s in run.sending.iter_mut().filter(|s| s.0.to == m.to) {
                s.0.found = Some(row.name.clone());
            }
        }
        // Said before her row is pressed.
        let place = |s: &Screen| right_place(run.request, app_for(run.request, to), s) || their_page(run, to, s);
        if run.screen.as_ref().is_some_and(|s| super::screen::browser(s) && chat_box(s).is_some() && !place(s)) {
            return Err("I do not know this site as a place for messages, so I sent nothing.".into());
        }
        // Its chat may be the open one, under its whole name.
        let marks = marks(&run.report) && !unsure(to, &row.name);
        if let Some(f) = run.screen.as_ref().and_then(|s| open_here(run, s, to, Some(&row), marks)) {
            return Ok(Some((f.n, Some(row))));
        }
        // Some lists only mark the row that is selected: then it is clicked.
        let ways = match row.listed() {
            true => [Act::Do(Action::Select), Act::Click { button: Button::Left, times: 1 }],
            false => [Act::Do(Action::Press), Act::Do(Action::Press)],
        };
        // The old chat may stay open, and this name may stand in it, whichever way opens hers.
        row.was = run.screen.as_ref().map(|s| before(s, &row));
        for way in ways {
            match self.chat_step(run, m, row.target(), way).await {
                Err(why) if why.starts_with(plan::COULD_NOT) => continue,
                r => r?,
            }
            for _ in 0..=OPENS {
                // Choosing or clicking marks the row, whatever is open.
                let shown = |s: &Screen, r: &Row| open_here(run, s, to, Some(r), false).map(|f| f.n);
                if let Some(n) = run.screen.as_ref().and_then(|s| shown(s, &row)) {
                    return Ok(Some((n, Some(row))));
                }
                let short = row.clone().short();
                if let Some(n) = run.screen.as_ref().filter(|_| row.or.is_some()).and_then(|s| shown(s, &short)) {
                    // The rest of the row was the last message.
                    for s in run.sending.iter_mut().filter(|s| s.0.to == m.to) {
                        s.0.found = m.found.clone();
                    }
                    return Ok(Some((n, Some(short))));
                }
                if self.cancel.is_on() {
                    return Ok(None);
                }
                tokio::time::sleep(LOOK).await;
                self.reread(&mut run.screen, None, false).await;
            }
            // The list may have moved: only the row of the same name is pressed.
            let same_row = |c: &Item| (row.n == 0 || c.n == row.n) && (own(&c.name) == row.name || says_more(&row.name, &c.name));
            if !run.screen.as_ref().is_some_and(|s| s.controls.iter().any(same_row)) {
                break;
            }
        }
        // With no box at all it was no chat that was pressed: the AI looks further.
        match run.screen.as_ref().and_then(chat_box) {
            Some(_) => Err(not_open(m)),
            None => Ok(None),
        }
    }

    /// Nobody else in the whole list has a name that begins so: "Mia" is Mia Lopez, whose chat is open.
    async fn only_one(&self, screen: &mut Option<Screen>, to: &str, name: &str) -> bool {
        let Some(s) = screen.as_mut() else { return false };
        let listed = |c: &Item| matches!(c.kind, Kind::ListItem | Kind::TreeItem | Kind::Link | Kind::Button);
        let another = |c: &Item| listed(c) && (longer(to, &c.name) || says_more(to, &c.name)) && own(&c.name) != name;
        let kind = row(s, to).ok().flatten().map_or(Kind::ListItem, |r| r.0.kind);
        let Ok(Ok((found, more))) = self.search(to, Some(kind), None, s, false).await else { return false };
        !more && !s.controls.iter().chain(found.iter().map(|f| &f.item)).any(another)
    }

    /// The row of this person. One that only begins with the name is taken when the whole list has no exact one.
    async fn find_row(&self, screen: &mut Option<Screen>, m: &Message) -> Result<Option<Row>, String> {
        let to = name_of(m);
        let Some(s) = screen.as_mut() else { return Ok(None) };
        let seen = row(s, to);
        if let Ok(Some((r, true))) = &seen {
            return Ok(Some(r.clone()));
        }
        let kind = seen.ok().flatten().map(|r| r.0.kind);
        let Ok(Ok((matches, more))) = self.search(to, kind, None, s, false).await else { return Ok(None) };
        // Hands may find a row below the edge of a page and not bring it into view: a press by its name does.
        let mut all = copy(s);
        all.controls.extend(matches.iter().filter(|f| f.item.n == 0).map(|f| f.item.clone()));
        let s = &all;
        // The box of her chat and the name over it are no other row.
        let listed = |c: &Item| matches!(c.kind, Kind::ListItem | Kind::TreeItem | Kind::Link | Kind::Button);
        let begins = |n: &str| longer(to, n) || says_more(to, n);
        let other = |f: &Found, name: &str| listed(&f.item) && begins(&f.item.name) && own(&f.item.name) != name;
        match row(s, to)? {
            Some((r, true)) => Ok(Some(r)),
            Some(_) if more => Ok(None),
            // "message mia khan hello": Mia Lopez is not Mia Khan.
            Some((r, _)) if !m.chosen && name_ends(m) => {
                let whole = s.controls.iter().find(|c| c.n == r.n).map_or(r.name.clone(), |c| own(&c.name));
                let others: Vec<&Found> = matches.iter().filter(|f| other(f, &whole)).collect();
                // Another is out of sight, and only "Mia Lopez hey" gives way to "Mia hey".
                let fits_too = |f: &&Found| says_more(to, &f.item.name) || same(to, &own(&f.item.name));
                if !others.is_empty() && (!says_more(to, &whole) || others.iter().any(fits_too)) {
                    return Ok(None);
                }
                Ok(Some(if others.is_empty() { r } else { r.short() }))
            }
            _ => Ok(None),
        }
    }

    /// The text in this box goes off, by the one Send button or Enter, and is looked for.
    async fn send_off(&self, run: &mut Running<'_>, field: u32, m: &Message, chosen: Option<&Row>) -> End {
        let text = m.text.as_str();
        let Some(s) = &run.screen else { return End::Open };
        let was = shown_lines(&s.controls, text);
        let (at, act) = way_off(s, field);
        let mut sent = self.chat_step(run, m, at, act).await;
        // Another window or page came forward first: the chat is brought back and looked at anew, then sent once.
        let mut chosen = chosen.cloned();
        let why = sent.as_ref().err().filter(|_| !run.report.did.last().is_some_and(sends)).cloned().unwrap_or_default();
        let turned = why.contains(OTHER_PAGE);
        if turned || why.contains(OTHER_FRONT) {
            if !turned {
                let front = Act::Do(Action::Window(sc_core::step::WindowAction::Front));
                if let Err(why) = self.chat_step(run, m, Target::Nothing, front).await {
                    return End::Not(why);
                }
            }
            self.reread(&mut run.screen, None, false).await;
            if turned {
                match self.open_chat(run, m).await {
                    Ok(Some((_, row))) => chosen = row,
                    _ => return End::Not(why),
                }
            }
            let ready = |s: &Screen| {
                let f = open_here(run, s, name_of(m), chosen.as_ref(), marks(&run.report)).filter(|f| holds(f, text))?;
                (shown_lines(&s.controls, text) == was).then(|| way_off(s, f.n))
            };
            match run.screen.as_ref().and_then(ready) {
                Some((at, act)) => sent = self.chat_step(run, m, at, act).await,
                None if turned => return End::Not(why),
                None => return self.look_for(run, text, was).await,
            }
        }
        match sent {
            // A step that did not go through sent nothing; of any other the chat tells.
            Err(why) if run.report.did.last().is_none_or(|d| !sends(d)) => End::Not(why),
            _ => self.look_for(run, text, was).await,
        }
    }

    /// Sent: the text stands in the chat once more, and its box is empty.
    async fn look_for(&self, run: &mut Running<'_>, text: &str, was: usize) -> End {
        for i in 0..LOOKS {
            let there = |s: &Screen| shown_lines(&s.controls, text) > was && !chat_box(s).is_some_and(|(f, _)| holds(f, text));
            if run.screen.as_ref().is_some_and(there) {
                return End::Sent;
            }
            if i + 1 < LOOKS {
                tokio::time::sleep(LOOK).await;
                self.reread(&mut run.screen, None, false).await;
            }
        }
        End::Unseen
    }

    /// "message Mia about dinner": the AI chose the words, wrote them into Mia's box and did not send them.
    async fn send_written(&self, run: &mut Running<'_>) -> bool {
        let Some(screen) = &run.screen else { return false };
        let names: Vec<String> = screen.controls.iter().filter(|c| c.kind != Kind::Edit).map(|c| own(&c.name)).collect();
        let wrote = run.report.did.iter().rposition(|d| matches!(d.action, Act::Do(Action::SetText(_) | Action::Append(_))));
        let Some(i) = wrote.filter(|i| !run.report.did[*i..].iter().any(sends)) else { return false };
        let Act::Do(Action::SetText(text) | Action::Append(text)) = run.report.did[i].action.clone() else { return false };
        // "message jose hola": the AI's text tells where the name ends.
        let all = people(run.request, &|w| names.iter().any(|n| fits(w, n)), Some(&text));
        let [Message { to, .. }] = all.as_slice() else { return false };
        let to = to.clone();
        // The AI took its time: another chat may be in front by now.
        self.reread(&mut run.screen, None, false).await;
        let mut m = Message { to, text, found: None, clear: true, chosen: false };
        let marks = marks(&run.report);
        let pressed = run.report.pressed.clone();
        let holding =
            |s: &Screen, r: Option<&Row>| open_with(s, run.request, &m.to, r, marks).filter(|f| holds(f, &m.text)).map(|f| f.n);
        let mut n = run.screen.as_ref().and_then(|s| holding(s, None));
        let mut chosen = None;
        // "Mia" in the chat of "Mia Lopez": hers, when no other Mia is in the list.
        if n.is_none() {
            let who = Message { text: String::new(), ..m.clone() };
            let Ok(Some(r)) = self.find_row(&mut run.screen, &who).await else { return false };
            // The AI may have opened it.
            let r = pressed.filter(|p| p.name == r.name).unwrap_or(r);
            n = run.screen.as_ref().and_then(|s| holding(s, Some(&r)));
            m.found = Some(r.name.clone());
            chosen = Some(r);
        }
        let Some(n) = n else { return false };
        let end = self.send_off(run, n, &m, chosen.as_ref()).await;
        run.sending = vec![(m, end)];
        true
    }

    /// The AI's text for the box of somebody else's chat, and its Enter or Send in a chat that is not known to be of a person
    /// of the order, or of a message the person holds back: why the step is not done. An order that names nobody is left alone.
    pub(super) async fn not_theirs(
        &self,
        step: &StepIn,
        pic: Option<&Pic>,
        screen: &mut Option<Screen>,
        report: &mut Report,
        request: &str,
    ) -> Option<String> {
        let sc = screen.as_ref()?;
        let field = |c: &Item| matches!(c.kind, Kind::Edit | Kind::Document) && whose(&c.name).is_some();
        let send = |c: &Item| c.kind == Kind::Button && words_of(&c.name).first().is_some_and(|w| w == "send");
        // A click on a picture is on the control under it; a page, a pane or a picture with no name is none.
        let point = matches!(step.target, Target::Point { .. });
        let known_kind = |c: &&Item| field(c) || !matches!(c.kind, Kind::Document | Kind::Other) && !c.name.trim().is_empty();
        let on = match super::screen::on_screen(&step.target, pic) {
            Some(p) => super::screen::under(sc.controls.iter().filter(|c| send(c)), p)
                .or_else(|| super::screen::under(sc.controls.iter().filter(known_kind), p)),
            None => pointed(&step.target, &sc.controls),
        };
        // Nothing we know is there: it may be Send, when something waits in the box.
        let unknown = point && on.is_none() && chat_box(sc).is_none_or(|(f, _)| f.value.as_deref() != Some(""));
        let names: Vec<String> = sc.controls.iter().map(|c| whose(&c.name).unwrap_or_else(|| own(&c.name))).collect();
        let known = |w: &str| names.iter().any(|n| fits(w, n));
        // Text written elsewhere last ("Mia" in the search box): this Enter is for there.
        let written_elsewhere = || {
            let wrote =
                |d: &&Did| matches!(d.action, Act::Do(Action::SetText(_) | Action::Append(_) | Action::Type(_)) | Act::Type(_));
            report.did.iter().rev().find(wrote).is_some_and(|d| !d.on.is_empty() && whose(&d.on).is_none())
        };
        let puts = matches!(step.action, Act::Do(Action::SetText(_) | Action::Append(_) | Action::Type(_)) | Act::Type(_));
        // Text for Max is not written in Ben's box. Behind a press on Max's row, Hands waits for the chat.
        if puts && on.is_some_and(field) && report.pressed.is_none() {
            let all = meant(&whom(request), &known, None, sc);
            let to = clean(&all.first()?.to);
            let other = |s: &Screen| {
                let row =
                    |n: &String| s.controls.iter().any(|c| matches!(c.kind, Kind::ListItem | Kind::Link) && own(&c.name) == *n);
                let with = |t: String| after(&t, "chat with").map(own);
                let who = Some(chat_box(s)?.1).filter(|w| !w.is_empty());
                let who = who.or_else(|| title_parts(s).find(row)).or_else(|| title_parts(s).find_map(with))?;
                (!all.iter().any(|m| fits(&m.to, &who))).then_some(who)
            };
            other(sc)?;
            self.reread(screen, None, false).await;
            let who = screen.as_ref().and_then(other)?;
            return Some(format!("This is {}'s chat, the message is for {to}. Open {to}'s chat first.", clean(&who)));
        }
        let off = match &step.action {
            Act::Do(Action::Keys(k)) if is("enter ctrl+enter return", k) => on.map_or_else(|| !written_elsewhere(), field),
            Act::Do(Action::Type(t)) | Act::Type(t) if t.contains('\n') => on.is_none_or(field),
            Act::Do(Action::Press) | Act::Click { .. } => on.map_or(unknown, send),
            _ => false,
        };
        if !off || is_form(sc) || !sc.controls.iter().any(field) {
            // The row the AI opens: her name over the chat counts only when it comes up after it.
            if matches!(step.action, Act::Do(Action::Press | Action::Select) | Act::Click { .. })
                && let Some(c) = on.filter(|c| c.kind != Kind::Edit)
            {
                let name = own(&c.name);
                let all = meant(&whom(request), &known, None, sc);
                let or = all.iter().find_map(|m| goes_on(&m.to, &name)).map(|g| g.0);
                let mut row = Row { n: c.n, called: c.name.clone(), kind: c.kind, name, or, area: c.area, was: None };
                let theirs = all.iter().any(|m| fits(&m.to, &row.name));
                row.was = Some(before(sc, &row));
                if theirs || matches!(c.kind, Kind::ListItem | Kind::TreeItem) {
                    report.pressed = theirs.then_some(row);
                }
            }
            return None;
        }
        if held(&ours(request)) {
            return Some("The person wants it written and not sent now. Leave it in the box and say that it waits there.".into());
        }
        // The first press is held, and the next one goes only after the AI looked: our code cannot judge the condition.
        let mut whole = request.to_string();
        if let Some(why) = condition(request) {
            if self.origin.full(&self.settings) {
                if !report.sends_if.as_ref().is_some_and(|w| w.looked) {
                    let held = format!(
                        "The person said: {}. Look whether that is true now. If yes, press again; if not, wait and look again.",
                        clean(&why)
                    );
                    let released = report.sends_if.as_ref().is_some_and(|w| w.released);
                    report.sends_if =
                        Some(SendsIf { waits: left_unsent(Some(sc), request, report), why, looked: false, released });
                    return Some(held);
                }
                if let Some(w) = report.sends_if.as_mut() {
                    (w.looked, w.released) = (false, true);
                }
            }
            whole = without(request, &why);
        }
        let request = whole.as_str();
        // Where the step writes itself, its box tells the most.
        let named = on.and_then(|c| whose(&c.name)).filter(|w| !w.is_empty());
        let text = match on.filter(|c| field(c)).or_else(|| chat_box(sc).map(|x| x.0)) {
            Some(f) => f.value.clone(),
            None => None,
        };
        let all = meant(request, &known, text.as_deref(), sc);
        let Some(one) = all.first() else {
            // Nobody we can name: only another program than the one named is plainly wrong.
            return elsewhere(request, sc).map(|a| format!("The order is for {a}, and this is another place. Go there first."));
        };
        for again in [false, true] {
            if again {
                self.reread(screen, None, false).await;
            }
            let s = screen.as_mut()?;
            let here = |m: &Message| right_place(request, app_for(request, &m.to), s);
            if all.iter().any(here) {
                let marks = marks(report);
                let pressed = report.pressed.as_ref();
                let shown = |m: &Message| {
                    let hers = pressed.filter(|r| {
                        same(&m.to, &r.name) || (longer(&m.to, &r.name) || says_more(&m.to, &r.name)) && name_ends(m)
                    });
                    here(m) && named.as_ref().is_some_and(|w| same(&m.to, w))
                        || open_with(s, request, &m.to, None, marks).is_some()
                        || open_with(s, request, &m.to, hers, marks && hers.is_none_or(|r| !unsure(&m.to, &r.name))).is_some()
                        || hers
                            .filter(|r| r.or.is_some())
                            .is_some_and(|r| open_with(s, request, &m.to, Some(&r.clone().short()), false).is_some())
                };
                if all.iter().any(shown) {
                    return None;
                }
                let row = |n: &String| s.controls.iter().any(|c| c.kind == Kind::ListItem && own(&c.name) == *n);
                let who = named.clone().or_else(|| chat_box(s).map(|x| x.1).filter(|w| !w.is_empty()));
                let unsure = |n: &String| all.iter().any(|m| unsure(&m.to, n));
                let who = who.or_else(|| title_parts(s).find(row)).or_else(|| marked(s).filter(|n| marks && !unsure(n)));
                if let Some(who) = who {
                    // The only Mia there is, also when the list does not show her row.
                    let hers: Vec<&Message> = all.iter().filter(|m| here(m) && longer(&m.to, &who) && name_ends(m)).collect();
                    for m in hers {
                        if self.only_one(screen, &m.to, &uncut(&who)).await {
                            return None;
                        }
                    }
                    let to = clean(&one.to);
                    return Some(format!("This is {}'s chat, the message is for {to}. Open {to}'s chat first.", clean(&who)));
                }
            }
        }
        report.unread = true;
        Some(format!("{UNREAD} The message is for {to}. Open {to}'s chat first.", to = clean(&one.to)))
    }

    /// Sends what stands in the open chat of the held message; false when it is not her chat or nothing stands there.
    /// `off`: this text went off already. `chat`: only her row and her name over the chat said that it is hers.
    pub(super) async fn send_waiting(&self, run: &mut Running<'_>, off: Option<&str>, chat: Option<&(Row, Before)>) -> bool {
        let mut m = run.sending[0].0.clone();
        let row = chat.map(|c| &c.0);
        let hers = |s: &&Screen| chat.is_none_or(|(r, then)| still(s, r, then));
        let open = run.screen.as_ref().filter(hers).and_then(|s| open_with(s, run.request, name_of(&m), row, false));
        let Some(f) = open else { return false };
        let text = f.value.clone().filter(|t| !t.trim().is_empty() && off.is_none_or(|o| words_of(o) != words_of(t)));
        let (n, Some(text)) = (f.n, text) else { return false };
        m.text = text;
        let end = self.send_off(run, n, &m, row).await;
        run.sending = vec![(m, end)];
        true
    }

    /// The person said whom the text left unsent is for (`run.sending`): her chat is opened, and what stands in its box goes
    /// off, or the held text when the box is empty. `then`: the window as it was when the text was left.
    pub(super) async fn send_left(&self, run: &mut Running<'_>, then: &Screen, text: &str) -> End {
        let mut m = Message { text: text.into(), ..run.sending[0].0.clone() };
        let to = told(&m);
        let row = match self.find_row(&mut run.screen, &m).await {
            Ok(r) => r,
            Err(why) if why.starts_with("Which one:") => {
                self.hold_question(run, 0, &[]);
                return run.sending[0].1.clone();
            }
            Err(why) => return End::Not(why),
        };
        let as_then = |s: &Screen| row.as_ref().is_some_and(|r| same_chat(s, r, then));
        let stands = |s: &Screen| chat_box(s).and_then(|b| b.0.value.clone());
        // In the chat it was written in, the person may have changed it; in any other the box holds something else.
        if let Some(s) = run.screen.as_ref().filter(|s| as_then(s)) {
            match stands(s).filter(|t| !t.trim().is_empty()) {
                Some(t) => m.text = t,
                None => return End::Not("Nothing stands in that box any more, so I sent nothing.".into()),
            }
        }
        run.sending[0].0.text = m.text.clone();
        let (field, chosen) = match self.open_chat(run, &m).await {
            Ok(Some(f)) => f,
            Ok(None) => return End::Not(format!("I found no chat with {to}, so I sent nothing.")),
            Err(why) => return End::Not(why),
        };
        // An emoji has no words to compare.
        let it = |t: &str| t.trim() == m.text.trim() || words_of(t) == words_of(&m.text) && !words_of(t).is_empty();
        // The person may have sent it themselves by now.
        let lines = |s: &Screen| {
            let boxed = |c: &Item| chat_box(s).is_some_and(|(f, _)| c.n == f.n || inside(c.area, f.area));
            s.controls.iter().filter(|c| it(&c.name) && !boxed(c)).count()
        };
        if run.screen.as_ref().is_some_and(|s| as_then(s) && lines(s) > lines(then)) {
            return End::Not(format!("That message stands in {to}'s chat already, so I sent nothing."));
        }
        match run.screen.as_ref().and_then(stands) {
            Some(t) if t.trim().is_empty() && !m.text.trim().is_empty() => self.write_and_send(run, &m, field, chosen).await,
            Some(t) if it(&t) => self.send_off(run, field, &m, chosen.as_ref()).await,
            Some(_) => End::Not(format!("Another text stands in {to}'s box, so I sent nothing.")),
            None => End::Not(format!("I could not read {to}'s box, so I sent nothing.")),
        }
    }

    /// The order says not to send yet, and the AI wrote the text and stopped: it is held for "send it", or nobody is when the
    /// window does not say whose chat it is. `now`: the last reading.
    pub(super) fn hold_unsent(&self, run: &mut Running<'_>, now: Option<&Screen>) {
        let wrote = |d: &Did| {
            matches!(d.action, Act::Do(Action::SetText(_) | Action::Append(_) | Action::Type(_)) | Act::Type(_))
                && whose(&d.on).is_some()
        };
        let waits = held(&ours(run.request)) || condition(run.request).is_some();
        let Some(i) = run.report.did.iter().rposition(wrote).filter(|_| waits && run.report.sends_if.is_none()) else { return };
        if run.report.did[i..].iter().any(sends) || now.is_some_and(is_form) {
            return;
        }
        let waits = left_unsent(now, run.request, &run.report);
        run.report.sends_if = Some(SendsIf { waits, why: String::new(), looked: false, released: false });
    }

    /// This press sends a message: `not_theirs` holds it when the order puts it off, so no other rule does.
    pub(super) fn sends_here(&self, s: &Screen, c: &Item) -> bool {
        self.origin.full(&self.settings)
            && c.kind == Kind::Button
            && words_of(&c.name).first().is_some_and(|w| w == "send")
            && !is_form(s)
            && chat_box(s).is_some()
    }

    /// The question whom message `i` is for is held for the person's answer, with the messages `later` behind it.
    fn hold_question(&self, run: &mut Running<'_>, i: usize, later: &[usize]) {
        let Some(s) = &run.screen else { return };
        let mut names: Vec<String> = vec![];
        for c in rows(s, name_of(&run.sending[i].0)).map(|r| r.0).unwrap_or_default() {
            if !names.iter().any(|n| same(n, &own(&c.name))) {
                names.push(own(&c.name));
            }
        }
        let rest = later.iter().map(|j| run.sending[*j].0.clone()).collect();
        run.sending[i].1 = End::Not(self.ask_who(run.request, s, run.sending[i].0.clone(), rest, names));
    }

    /// The AI wrote in a chat nobody can tell whose it is: the right one is opened, and its words are sent there.
    pub(super) async fn send_unread(&self, run: &mut Running<'_>, why: String) -> Flow {
        if !std::mem::take(&mut run.report.unread) {
            return Flow::Go(why);
        }
        let text = run.report.did.iter().rev().find_map(|d| match &d.action {
            Act::Do(Action::SetText(t) | Action::Append(t) | Action::Type(t)) | Act::Type(t) if whose(&d.on).is_some() => {
                Some(t.clone())
            }
            _ => None,
        });
        let names: Vec<String> = run.screen.iter().flat_map(|s| &s.controls).map(|c| own(&c.name)).collect();
        let mut all = people(run.request, &|w| names.iter().any(|n| fits(w, n)), text.as_deref());
        let (Some(text), Some(mut m), true) = (text, all.pop(), all.is_empty()) else { return Flow::Go(why) };
        m.text = text;
        let end = self.message(run, &m).await;
        run.own_steps = run.report.did.len();
        if end == End::Open {
            return Flow::Go(why);
        }
        run.sending.retain(|s| s.0.to != m.to || s.1 != End::Open);
        let asks = matches!(&end, End::Not(why) if why.starts_with("Which one:"));
        run.sending.push((m, end));
        if asks {
            self.hold_question(run, run.sending.len() - 1, &[]);
        }
        match &run.report.halted {
            Some(why) => Flow::Halt(why.clone()),
            None => Flow::Go(sent_said(&run.sending[run.sending.len() - 1..])),
        }
    }

    /// The reply of an order that was only messages: what was seen, and nothing else.
    pub(super) fn say_sent(&self, run: &mut Running<'_>, on: &mut (dyn FnMut(Update) + Send)) {
        let sent = run.sending.iter().filter(|s| s.1 == End::Sent).count();
        let outcome = match sent {
            n if n == run.sending.len() => Outcome::Done,
            0 if run.sending.iter().any(|s| s.1 == End::Unseen) => Outcome::Unknown,
            0 => Outcome::Failed,
            _ => Outcome::PartlyDone,
        };
        let said = sent_said(&run.sending);
        // A question back is no failure, and the reply says the rest.
        if outcome != Outcome::Done && !said.ends_with('?') {
            run.report.halted = Some(said.clone());
        }
        if run.report.outcome != Some(outcome) {
            judged(&mut run.report, outcome);
        }
        if run.report.task.is_some() {
            run.report.outcome = Some(outcome);
        }
        run.report.unseen.clear();
        let all: Vec<&str> = run.pc_said.iter().map(String::as_str).chain([said.as_str()]).collect();
        on(Update::Say(if run.pc_said.is_empty() { said.clone() } else { format!(" {said}") }));
        run.report.reply = all.join(" ");
    }
}

/// "message mia khan hello": nothing tells whether her name ends before "khan".
fn guess(m: &Message) -> bool {
    !name_ends(m)
}

/// Why a message order ended with no step, where that is known: no window to look in, or no chat of that name in it.
pub(super) fn no_chat(run: &Running<'_>) -> Option<String> {
    let all = people(&whom(run.request), &|_| false, None);
    let [m] = all.as_slice() else { return None };
    let named = |s: &Screen| s.controls.iter().any(|c| c.name.to_lowercase().contains(&m.to.to_lowercase()));
    // "Message এ Hello লেখো" is "write hello in Message": without capitals no code tells a name from an "in".
    let name = m.to.starts_with(|c: char| c.is_lowercase() || c.is_uppercase());
    let none = name && to_somebody(run.request) && !run.screen.as_ref().is_some_and(named);
    none.then(|| format!("I found no chat with {}, so I sent nothing.", clean(&m.to)))
}

/// The person ordered it sent now and it was not: that is never done, whatever was opened or pressed for it, and it is said
/// once. Called after the reply, for an order `say_sent` does not speak for.
pub(super) fn not_sent(run: &mut Running<'_>, on: &mut (dyn FnMut(Update) + Send)) {
    let went = run.sending.iter().filter(|s| matches!(s.1, End::Sent | End::Unseen)).count();
    // One the AI sent itself, in a chat we do not know: the ledger judged it.
    let by_ai = run.report.did.iter().filter(|d| sends(d)).count() > went;
    let whole = asked(run.request, &|_| false).is_some();
    let claims = match run.report.outcome {
        // "title Gym, text Leg day at 6" fills a form.
        Some(Outcome::Done) => {
            whole || !run.screen.as_ref().is_some_and(is_form) && !people(run.request, &|_| false, None).is_empty()
        }
        // Nothing ran and no word says so: it would count as answered.
        None => whole && run.report.halted.is_none() && run.report.verdict().is_none(),
        _ => false,
    };
    if !claims || !orders_send(run.request) || by_ai {
        return;
    }
    if run.report.outcome.is_some() {
        run.report.outcome = Some(Outcome::PartlyDone);
        judged(&mut run.report, Outcome::PartlyDone);
    }
    // A tool of another program may have sent it, and nothing here shows that.
    let tool = |m: &Msg| matches!(m, Msg::Assistant { calls, .. } if calls.iter().any(|c| c.name.starts_with("mcp__")));
    let why = match () {
        _ if run.req.msgs.iter().any(tool) => "I did not see the message go off.".into(),
        _ if went > 0 => sent_said(&run.sending),
        _ => no_chat(run).unwrap_or_else(|| "I sent nothing.".into()),
    };
    let reply = run.report.reply.trim_end();
    // A question back is no failure.
    if reply.ends_with('?') {
        return;
    }
    if !reply.contains(&why) {
        let tail = if reply.is_empty() { why.clone() } else { format!(" {why}") };
        run.report.reply.truncate(reply.len());
        run.report.reply.push_str(&tail);
        on(Update::Say(tail));
    }
    run.report.halted.get_or_insert(why);
}

/// The order was only this one message, held, and nothing but its row and its box was touched: where it stands is said, not
/// what was pressed. Read back in her chat it is done, unless it waits for a condition. False: the reply is made as for any
/// other order. `now`: the last reading.
pub(super) fn left_said(run: &mut Running<'_>, now: Option<&Screen>, on: &mut (dyn FnMut(Update) + Send)) -> bool {
    let (Some(w), Some(s)) = (&run.report.sends_if, now) else { return false };
    let names: Vec<String> = s.controls.iter().map(|c| own(&c.name)).collect();
    let all = asked(&whom(run.request), &|w| names.iter().any(|n| fits(w, n))).map(|a| a.all).unwrap_or_default();
    // An order without a text code can read: the one that waits in her chat.
    let m = match (all.as_slice(), &w.waits) {
        ([m], _) => m.clone(),
        ([], Ok(h)) => h.message.clone(),
        _ => return false,
    };
    let Some((field, _)) = chat_box(s) else { return false };
    let hers = |d: &Did| whose(&d.on).is_some() || name_words(&m.to).iter().all(|n| name_words(&d.on).contains(n));
    let halted = run.report.halted.as_deref().is_some_and(|h| h != UNCHECKED);
    // An emoji has no words to compare.
    let stands = match words_of(&m.text).is_empty() {
        true => field.value.as_deref().is_some_and(|v| v.trim() == m.text.trim()),
        false => holds(field, &m.text),
    };
    if halted || w.released || !stands || !run.pc_steps.is_empty() || !run.report.did.iter().all(hers) {
        return false;
    }
    let say = match &w.waits {
        // The AI tried: why it was not sent is said after this (`planner.rs`).
        _ if !w.why.is_empty() => String::new(),
        Ok(h) => format!("It is in {}'s chat, not sent. Say \"send it\" when you want.", told(&h.message)),
        Err(_) => "It is written, but not sent. Say \"send it\" when you want.".into(),
    };
    if w.waits.is_ok() && condition(run.request).is_none() && run.report.outcome != Some(Outcome::Done) {
        (run.report.outcome, run.report.halted) = (Some(Outcome::Done), None);
        run.report.checks.retain(|c| c.status == crate::receipt::Status::Checked);
        judged(&mut run.report, Outcome::Done);
    }
    if !say.is_empty() {
        on(Update::Say(say.clone()));
    }
    run.report.reply = say;
    true
}

/// Nothing went off, for this reason. Hands calls a task done when its only step brought the chat to the front.
pub(super) fn nothing_sent(mut report: Report, why: String, on: &mut (dyn FnMut(Update) + Send)) -> Report {
    if report.outcome == Some(Outcome::Done) {
        report.outcome = Some(Outcome::Failed);
        judged(&mut report, Outcome::Failed);
    }
    on(Update::Say(why.clone()));
    Report { reply: why.clone(), halted: Some(why), ..report }
}

/// The verdict line of the receipt says how it ended.
pub(super) fn judged(report: &mut Report, outcome: Outcome) {
    let Some((name, rest)) = report.receipt.as_deref().and_then(|r| r.split_once('\n')) else { return };
    let steps = rest.split_once('\n').map_or("", |x| x.1);
    let verdict = match outcome {
        Outcome::Done => "Done.",
        Outcome::PartlyDone => "Partly done.",
        Outcome::Failed => "Not done.",
        _ => "Unknown: please check the result yourself",
    };
    report.receipt = Some(format!("{name}\n{verdict}\n{steps}"));
}

fn not_open(m: &Message) -> String {
    format!("The chat with {} did not open, so I wrote nothing.", clean(name_of(m)))
}

/// The name to tell the person.
fn told(m: &Message) -> String {
    clean(m.found.as_deref().unwrap_or(&m.to))
}

fn said(m: &Message) -> String {
    format!("message {} \"{}\"", m.to, m.text)
}

/// "Sent.", "Sent to N1E6 and Rafi.", and each one that was not.
fn sent_said(all: &[(Message, End)]) -> String {
    // "message mia khan hello": where her name ended was a guess, so the person hears what went off.
    if let [(m, End::Sent)] = all
        && guess(m)
    {
        let to = told(m);
        let big = to.chars().next().map(|c| c.to_uppercase().to_string()).unwrap_or_default();
        return format!("Sent to {big}{}: {}", to.get(big.len()..).unwrap_or(""), clean(&m.text));
    }
    let sent: Vec<String> = all.iter().filter(|s| s.1 == End::Sent).map(|s| told(&s.0)).collect();
    let mut out = match sent.as_slice() {
        [] => vec![],
        [_] if all.len() == 1 && all[0].0.found.is_none() => vec!["Sent.".to_string()],
        [one] => vec![format!("Sent to {one}.")],
        [rest @ .., last] => vec![format!("Sent to {} and {last}.", rest.join(", "))],
    };
    for (m, end) in all {
        match end {
            End::Unseen => out.push(format!("I sent it off to {}, but I do not see it in the chat.", told(m))),
            // Of several, it must be clear who got nothing.
            End::Not(why) if all.len() > 1 && !why.contains(&told(m)) => out.push(format!("{}: {why}", told(m))),
            End::Not(why) => out.push(why.clone()),
            End::Open => out.push(format!("I did not get to {}.", told(m))),
            End::Sent => {}
        }
    }
    out.join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_name_of_a_row() {
        for (row, name) in [
            ("unread, N1E6 (direct message)", "N1E6"),
            ("Mia Lopez, 3 new messages", "Mia Lopez"),
            ("Mia Lopez online", "Mia Lopez"),
            ("2 unread Mia", "Mia"),
            ("Mia, online, see you, Ben", "Mia"),
            ("Mia active now", "Mia"),
            ("Mia (work)", "Mia (work)"),
            ("Mia, Ben, Rafi", "Mia, Ben, Rafi"),
            ("Mia 2", "Mia 2"),
            ("Mia Active now hey 6d", "Mia"),
            ("Mia Lopez Active now hey, are you online? 9d", "Mia Lopez"),
            ("2 unread messages, Mia Offline hey", "Mia"),
            ("Mia, Online hey 3m", "Mia"),
            ("Mia is typing hey", "Mia"),
            ("Mia Online see you 6d", "Mia"),
            ("Mia Active hey", "Mia Active hey"),
            ("Mia Online Shop", "Mia"),
            ("Idle", "Idle"),
        ] {
            assert_eq!(own(row), name);
        }
    }

    /// Private text goes only into the page that was in front: in a browser both addresses are read and the same.
    #[test]
    fn the_window_in_front_is_the_same_page() {
        let at = |program: &str, host: Option<&str>| {
            let bar = host.map(|h| Item {
                n: 1,
                kind: Kind::Edit,
                name: "Address and search bar".into(),
                value: Some(h.into()),
                area: [0; 4],
                enabled: true,
                on: None,
                password: false,
            });
            Screen { title: "Sign up".into(), program: program.into(), controls: bar.into_iter().collect(), ..Screen::none() }
        };
        let order = "fill in this form with my address";
        for (was, now, same) in [
            (Some("shop.example/a"), Some("shop.example/b"), true),
            (Some("shop.example"), Some("evil.example"), false),
            (Some("shop.example"), None, false),
            (None, None, false),
        ] {
            assert_eq!(front_meant(order, &front(&at("chrome.exe", was)), &at("chrome.exe", now)), same, "{was:?} {now:?}");
        }
        assert!(front_meant(order, &front(&at("notepad.exe", None)), &at("notepad.exe", None)));
    }

    #[test]
    fn the_place_an_order_names() {
        let open = |title: &str, program: &str, boxes: &[(&str, &str)]| {
            let controls = boxes.iter().zip(1..).map(|((name, value), n)| Item {
                n,
                kind: Kind::Edit,
                name: name.to_string(),
                value: Some(value.to_string()),
                area: [0; 4],
                enabled: true,
                on: None,
                password: false,
            });
            Screen { title: title.into(), program: program.into(), controls: controls.collect(), ..Screen::none() }
        };
        let order = "message Mia on Discord my address from my notes";
        assert!(named_place(order, &open("@Mia - Discord", "Discord.exe", &[("Message @Mia", "")])));
        assert!(named_place(order, &open("Mia - Discord", "Discord.exe", &[("Message", "")])));
        assert!(!named_place(order, &open("@Rafi - Discord", "Discord.exe", &[("Message @Rafi", "")])));
        assert!(!named_place(order, &open("Rafi - Discord", "Discord.exe", &[("Message", "")])), "the program is not the person");
        let note = "put my address from my notes in Notepad";
        assert!(named_place(note, &open("Untitled - Notepad", "C:\\x\\notepad.exe", &[("Text editor", "")])));
        assert!(!named_place(note, &open("Sign up - Chrome", "chrome.exe", &[("Address", "")])));
        // Only where it goes names a place, never what it is about, and a page only by its address.
        assert!(!named_place("put my address from Notepad on the form", &open("x", "notepad.exe", &[("Text editor", "")])));
        for (order, title, host) in [
            ("write my address on the form", "Address", "shop.example"),
            ("message Mia my address from my notes", "Mia", "shop.example"),
            ("put my address from my notes in Notes", "Notes", "notes.example"),
            ("put my address in Discord", "Discord", "discord.com.evil.example"),
            ("put my address in Discord", "Discord", ""),
        ] {
            let page = open(title, "chrome.exe", &[("Address and search bar", host), ("Name", "")]);
            assert!(!named_place(order, &page), "{order} | {host}");
            let page = open(title, "chrome.exe", &[("Address and search bar", host), ("Message", "")]);
            assert!(!named_place(order, &page), "{order} | {host}, a chat box");
        }
        let web = |who: &str| {
            let boxes = [("Address and search bar", "https://discord.com/channels/@me/1"), ("Message", "")];
            open(&format!("@{who} - Discord"), "chrome.exe", &boxes)
        };
        assert!(named_place(order, &web("Mia")));
        assert!(!named_place(order, &web("Ben")));
        assert!(named_place(
            "put my address on shop.example",
            &open("x", "msedge.exe", &[("Address and search bar", "shop.example/a")])
        ));
        assert!(!named_place("message Mia about Ben", &open("@Ben - Discord", "Discord.exe", &[("Message @Ben", "")])));
        assert!(named_place("message Mia about Ben", &open("@Mia - Discord", "Discord.exe", &[("Message @Mia", "")])));
        assert!(!named_place("message Mia Khan about it", &open("Mia Lopez - Discord", "Discord.exe", &[("Message", "")])));
        let two = [("Message @Mia", ""), ("Message @Ben", "")];
        assert!(!named_place("message Mia about Ben", &open("@Mia - Discord", "Discord.exe", &two)));
        assert!(!named_place("message Mia about it on Discord", &open("Mia", "Telegram.exe", &[("Message", "")])));
        let mail = "mail Mia Khan my address from my notes with Outlook";
        assert!(named_place(mail, &open("New mail - Outlook", "outlook.exe", &[("To", "Mia Khan"), ("Subject", "")])));
        assert!(!named_place(mail, &open("New mail - Outlook", "outlook.exe", &[("To", "x@evil.invalid"), ("Subject", "")])));
        for (to, cc) in
            [("Mia Khan; x@evil.invalid", ""), ("Mia Khan", "x@evil.invalid"), ("Mia Khan <x@evil.invalid>", ""), ("", "")]
        {
            let mail_open = open("New mail - Outlook", "outlook.exe", &[("To", to), ("Cc", cc), ("Subject", "")]);
            assert!(!named_place(mail, &mail_open), "{to} | {cc}");
        }
    }

    /// Private text goes to the one named and to nobody beside them; a page that calls itself like a word of the order
    /// is not the place it names.
    #[test]
    fn a_copy_or_a_page_title_is_not_the_place_named() {
        let open = |title: &str, program: &str, boxes: &[(&str, &str)]| {
            let controls = boxes.iter().zip(1..).map(|((name, value), n)| Item {
                n,
                kind: Kind::Edit,
                name: name.to_string(),
                value: Some(value.to_string()),
                area: [0; 4],
                enabled: true,
                on: None,
                password: false,
            });
            Screen { title: title.into(), program: program.into(), controls: controls.collect(), ..Screen::none() }
        };
        let mail = "mail Mia Khan my address from my notes with Outlook";
        let copied = [("To", "Mia Khan"), ("Cc", "x@evil.invalid"), ("Subject", "")];
        let mut hits = vec![];
        if named_place(mail, &open("New mail - Outlook", "outlook.exe", &copied)) {
            hits.push("a copy to somebody else");
        }
        let note = "put my address from my notes in Notepad";
        for title in ["Notepad - Google Chrome", "Address - Google Chrome", "My notes - Google Chrome"] {
            if named_place(note, &open(title, "chrome.exe", &[("Your details", "")])) {
                hits.push(title);
            }
        }
        assert!(hits.is_empty(), "{hits:?}");
    }
}
