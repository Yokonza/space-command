//! Several controls of one name ("Delete" beside Anna and beside Bob), and an AI that only says the name: the person's
//! words pick the row. When they name none and the step does harm in a wrong row, it is asked, with the rows by name.

use super::facts::{Offer, is_in, loses_work, order_tongue, says_yes, words_of};
use super::*;

/// What our code says about them, by the languages of `facts::TONGUES`. {c}: the control, {r}: the rows, {x}: one of them.
struct Says {
    twice: &'static str,
    often: &'static str,
    /// {w}: what was said of them and none shows.
    missing: &'static str,
    /// {r}: whose the only one is, and the order says that it stays.
    stays: &'static str,
    /// {w}: the name in the order, which stands nowhere here.
    only: &'static str,
    beside: &'static str,
    number: &'static str,
    and: &'static str,
    more: &'static str,
}

const SAYS: [Says; 7] = [
    Says {
        twice: "{c} is here twice: {r}. Which one?",
        often: "{c} is here {n} times: {r}. Which one?",
        missing: "I see no \"{w}\" beside any {c} here: {r}. Which one?",
        stays: "The only {c} here is {r}, and that one is to stay. I pressed nothing.",
        only: "The only {c} here is {r}, not {w}. Press it?",
        beside: "beside {x}",
        number: "number {x}",
        and: " and ",
        more: "{x} more",
    },
    Says {
        twice: "{c} এখানে দুবার আছে: {r}। কোনটা?",
        often: "{c} এখানে {n} বার আছে: {r}। কোনটা?",
        missing: "কোনো {c} এর পাশে \"{w}\" দেখছি না: {r}। কোনটা?",
        stays: "এখানে একমাত্র {c} টা {r}, আর ওটা থাকবে। আমি কিছু চাপিনি।",
        only: "এখানে একমাত্র {c} টা {r}, {w} এর না। চাপব?",
        beside: "{x} এর পাশে",
        number: "{x} নম্বর",
        and: " আর ",
        more: "আরও {x}টা",
    },
    Says {
        twice: "{c} यहाँ दो बार है: {r}। कौन सा?",
        often: "{c} यहाँ {n} बार है: {r}। कौन सा?",
        missing: "यहाँ किसी {c} के पास \"{w}\" नहीं दिखता: {r}। कौन सा?",
        stays: "यहाँ एक ही {c} है, {r}, और वह रहेगा। मैंने कुछ नहीं दबाया।",
        only: "यहाँ एक ही {c} है, {r}, {w} का नहीं। दबाऊँ?",
        beside: "{x} के पास",
        number: "नंबर {x}",
        and: " और ",
        more: "{x} और",
    },
    Says {
        twice: "{c} ekhane dui bar ache: {r}. Konta?",
        often: "{c} ekhane {n} bar ache: {r}. Konta?",
        missing: "Kono {c} er pashe \"{w}\" dekhchi na: {r}. Konta?",
        stays: "Ekhane ekmatro {c} ta {r}, ar oita thakbe. Ami kichu chapi ni.",
        only: "Ekhane ekmatro {c} ta {r}, {w} er na. Chapbo?",
        beside: "{x} er pashe",
        number: "number {x}",
        and: " ar ",
        more: "aro {x} ta",
    },
    Says {
        twice: "{c} yahan do baar hai: {r}. Kaun sa?",
        often: "{c} yahan {n} baar hai: {r}. Kaun sa?",
        missing: "Yahan kisi {c} ke paas \"{w}\" nahi dikhta: {r}. Kaun sa?",
        stays: "Yahan ek hi {c} hai, {r}, aur woh rahega. Maine kuch nahi dabaya.",
        only: "Yahan ek hi {c} hai, {r}, {w} ka nahi. Dabaun?",
        beside: "{x} ke paas",
        number: "number {x}",
        and: " aur ",
        more: "{x} aur",
    },
    Says {
        twice: "{c} está aquí dos veces: {r}. ¿Cuál?",
        often: "{c} está aquí {n} veces: {r}. ¿Cuál?",
        missing: "No veo \"{w}\" junto a ningún {c} aquí: {r}. ¿Cuál?",
        stays: "El único {c} aquí está {r}, y ese se queda. No he pulsado nada.",
        only: "El único {c} aquí está {r}, no es de {w}. ¿Lo pulso?",
        beside: "junto a {x}",
        number: "número {x}",
        and: " y ",
        more: "{x} más",
    },
    Says {
        twice: "{c} gibt es hier zweimal: {r}. Welches?",
        often: "{c} gibt es hier {n}-mal: {r}. Welches?",
        missing: "Ich sehe hier neben keinem {c} \"{w}\": {r}. Welches?",
        stays: "Das einzige {c} hier ist {r}, und das soll bleiben. Ich habe nichts gedrückt.",
        only: "Das einzige {c} hier ist {r}, nicht {w}. Soll ich es drücken?",
        beside: "neben {x}",
        number: "Nummer {x}",
        and: " und ",
        more: "{x} weitere",
    },
];

/// The controls a step goes to, and what else is to be done about it.
pub(super) enum Twins {
    /// And which one it was, for the person, when they named none.
    One(Item, Option<String>),
    /// "delete both".
    All(Vec<Item>),
    /// Not clear, and harm in a wrong row.
    Ask(Unclear),
    /// It is for later, or on a condition: said, and not done now.
    Wait(String),
    /// The AI's list has the step once more than the order says it: the row meant is done.
    Skip,
}

pub(super) struct Unclear {
    these: Vec<Item>,
    /// Words of the order that no row shows ("spam").
    missing: String,
    /// The parts of the order after this one, which wait for no answer.
    rest: String,
}

/// The question that waits for its answer.
#[derive(Debug)]
pub(super) struct Which {
    tongue: usize,
    name: String,
    /// Each step as it would run, and the words of its row.
    options: Vec<(Offer, Row)>,
    /// Said after the answer: what is not done.
    rest: String,
}

pub(super) enum Said {
    /// Another order.
    New,
    Not,
    These(Vec<Offer>),
    Again(Which),
}

#[derive(Debug, Clone)]
struct Row {
    label: Option<String>,
    words: Vec<String>,
}

/// What stands beside a control in its row, or, when no text does, right above it, as on a card. Of several of one name
/// on one line each has what stands between the one before and itself.
pub(super) fn beside<'a>(all: &'a [Item], c: &Item) -> Vec<&'a Item> {
    let high = |o: &Item| o.area[3] - o.area[1];
    let there = || all.iter().filter(|o| o.area != [0; 4] && o.area != c.area && high(o) <= 3 * high(c).max(1));
    let level = |o: &&Item| (c.area[1]..=c.area[3]).contains(&((o.area[1] + o.area[3]) / 2));
    let twin = |o: &&Item| o.kind == c.kind && o.name == c.name;
    let before = there().filter(level).filter(twin).filter(|o| o.area[2] <= c.area[0]).map(|o| o.area[2]).max();
    let after = there().filter(level).filter(twin).any(|o| o.area[0] >= c.area[2]);
    let own = |o: &&Item| before.is_none_or(|x| o.area[0] >= x) && !(after && o.area[0] >= c.area[2]);
    let mut row: Vec<&Item> = there().filter(level).filter(own).filter(|o| !twin(o)).collect();
    row.sort_by_key(|o| o.area[0]);
    if !row.iter().any(|o| tells(o)) {
        let above = there().filter(|o| tells(o) && o.area[3] <= c.area[1] && o.area[0] < c.area[2] && c.area[0] < o.area[2]);
        row.extend(above.max_by_key(|o| o.area[3]));
    }
    row
}

fn tells(o: &Item) -> bool {
    o.kind != Kind::Button && !o.password && o.name.chars().any(char::is_alphanumeric)
}

impl Row {
    fn of(all: &[Item], c: &Item) -> Self {
        let own = words_of(&c.name);
        let row = beside(all, c);
        let label = row.iter().find(|o| tells(o)).map(|o| clean(o.name.trim()).chars().take(40).collect::<String>());
        let held = row.iter().filter(|o| !o.password).flat_map(|o| [Some(o.name.as_str()), o.value.as_deref()]).flatten();
        let mut words: Vec<String> = held.flat_map(words_of).filter(|w| !own.contains(w) && !small(w)).collect();
        words.dedup();
        Self { label, words }
    }
}

/// A word that names no row.
fn small(w: &str) -> bool {
    const MORE: &str = "delete remove open close send pay buy save edit reply er ta ti ke ka ki ko der die das den dem des el la lo los las un una de del \
        y und aur ar eta seta oita ise use esto eso";
    proven::SMALL.contains(&w) || is_in(MORE, w)
}

/// The word of a row, also with an ending on it ("bobs", "bober").
fn is_word(said: &str, w: &str) -> bool {
    const ENDS: &str = "s er r ta ke erta ti এর র টা কে টি রটা এরটা";
    said == w || w.chars().count() > 2 && said.strip_prefix(w).is_some_and(|e| is_in(ENDS, e))
}

/// "the second", "the last one", "shesherta": which of `n`. `alone`: the words answer our question, so "last" or "2" is enough.
pub(super) fn place(w: &[String], n: usize, alone: bool) -> Option<usize> {
    const ENGLISH: [&str; 5] = ["first 1st top", "second 2nd", "third 3rd", "fourth 4th", "last bottom"];
    const OTHER: [&str; 5] = [
        "প্রথম প্রথমটা prothom prothomta पहला पहली pehla pehli primera erste ersten erstes",
        "দ্বিতীয় দ্বিতীয়টা ditiyo ditiyota दूसरा दूसरी दूसरे dusra dusri dusre segundo segunda zweite zweiten zweites",
        "তৃতীয় তৃতীয়টা tritiyo tritiyota तीसरा तीसरी teesra teesri tercero tercera dritte dritten drittes",
        "চতুর্থ চতুর্থটা choturtho chauthi chautha चौथा चौथी cuarto cuarta vierte vierten viertes",
        "শেষ শেষের শেষেরটা shesh sesh shesher shesherta आखिरी आख़िरी aakhri akhri última último ultimo ultima letzte letzten letztes",
    ];
    let at = (0..w.len()).find_map(|i| {
        let near = alone || i > 0 && w[i - 1] == "the" || w.get(i + 1).is_some_and(|x| x == "one");
        // One letter of Bangla is written in two ways.
        let one = w[i].replace('\u{09df}', "\u{09af}\u{09bc}");
        (0..5).find(|&k| near && is_in(ENGLISH[k], &one) || is_in(&OTHER[k].replace('\u{09df}', "\u{09af}\u{09bc}"), &one))
    });
    let at = at.map(|k| if k == 4 { n.wrapping_sub(1) } else { k });
    let digit = || w.iter().find_map(|x| x.parse::<usize>().ok()).and_then(|d| d.checked_sub(1)).filter(|_| alone);
    at.or_else(digit).filter(|&k| k < n)
}

/// "all", "both": every row is meant. Not "for all", "in all chats", "that's all", "sab ko": there it belongs to something else.
fn all_said(w: &[String]) -> bool {
    const BEFORE: &str = "for to with in at from by reply tell that thats s is are para a con por de en an für mit bei von";
    const AFTER: &str = "ko ke ki ka er ra jonno jonne को के की का এর জন্য জন্যে";
    (0..w.len()).any(|i| {
        (is_in(ALL, &w[i]) || is_in(BOTH, &w[i]))
            && !(i > 0 && is_in(BEFORE, &w[i - 1]))
            && !w.get(i + 1).is_some_and(|x| is_in(AFTER, x))
    })
}

const ALL: &str = "all every alle todos todas shob sob shobgulo sobgulo sab সব সবগুলো सभी सब";
const BOTH: &str = "both beide beiden ambos ambas duto dutoi duita dono donon দুটো দুটোই दोनों";

/// "all except Bob", "not Bob": the row named is the one that is not meant.
fn except(w: &[String]) -> bool {
    const BUT: &str = "except excluding but besides without not never außer ausser nicht excepto menos salvo no chara bade baad siva sivay chhodkar \
        nahi ছাড়া ছাড়া বাদে না छोड़कर सिवाय नहीं";
    w.iter().any(|x| is_in(BUT, x))
}

/// The rows a part of the order names as those that stay: "except Bob", "keep Bob", "Bob chara". `all`: the whole order; a
/// word that it also says of the others ("not the mail from Anna") tells nothing.
fn stay(rows: &[Row], part: &str, all: &str) -> Vec<usize> {
    const AFTER: &str = "except excluding but besides without not never no dont außer ausser nicht excepto menos salvo";
    const KEEP: &str =
        "keep leave spare rekho rakho rakhun rakh rakhna behalte behalten lass deja dejar conserva রাখো রাখুন रखो रखना";
    let w = words_of(part);
    let side = if w.iter().any(|x| is_in(KEEP, x)) {
        &w[..]
    } else if let Some(i) = w.iter().position(|x| is_in(AFTER, x)) {
        &w[i + 1..]
    } else if let Some(i) = w.iter().rposition(|x| except(std::slice::from_ref(x))) {
        &w[..i]
    } else {
        return vec![];
    };
    let count = |of: &[String], x: &String| of.iter().filter(|y| *y == x).count();
    let whole = words_of(all);
    let only = |x: &String| !small(x) && count(&whole, x) == count(side, x);
    let named = |r: &Row| side.iter().any(|x| only(x) && r.words.iter().any(|y| is_word(x, y)));
    (0..rows.len()).filter(|&i| named(&rows[i])).collect()
}

/// What is said of the rows and no row shows: "spam" of "delete all spam".
fn left(rows: &[Row], said: &[String], name: &str) -> Vec<String> {
    const ROWS: &str =
        "rows ones lines entries items two three dui tin do teen zwei drei dos tres beside next near neben junto al gulo gula";
    let own = words_of(name);
    let known = |x: &String| {
        let one = std::slice::from_ref(x);
        small(x)
            || own.contains(x)
            || is_in(ROWS, x)
            || is_in(ALL, x)
            || is_in(BOTH, x)
            || place(one, rows.len(), true).is_some()
            || facts::orders_word(x)
            || sc_core::rules::changes(x)
            || rows.iter().any(|r| r.words.iter().any(|y| is_word(x, y)))
    };
    said.iter().filter(|x| !known(x)).cloned().collect()
}

/// The rows these words name, when each word that tells rows apart names one: "Anna, Bob".
fn each_named(rows: &[Row], said: &[String]) -> Option<Vec<usize>> {
    let has = |w: &String| (0..rows.len()).filter(|&i| rows[i].words.iter().any(|x| is_word(w, x))).collect::<Vec<_>>();
    let told: Vec<Vec<usize>> =
        said.iter().filter(|w| !small(w)).map(has).filter(|h| !h.is_empty() && h.len() < rows.len()).collect();
    (!told.is_empty() && told.iter().all(|h| h.len() == 1)).then(|| told.concat())
}

/// The rows these words fit, best known first: named by a word the others lack, by all the words said of it, or by its place.
/// Empty: they name none.
fn fitting(rows: &[Row], said: &[String], alone: bool) -> Vec<usize> {
    let has = |r: &Row, w: &String| r.words.iter().any(|x| is_word(w, x));
    // Words that some rows have and others do not.
    let telling: Vec<(&String, usize)> = said
        .iter()
        .filter(|w| !small(w))
        .map(|w| (w, rows.iter().filter(|r| has(r, w)).count()))
        .filter(|x| x.1 > 0 && x.1 < rows.len())
        .collect();
    let having = |ok: &dyn Fn(&Row) -> bool| (0..rows.len()).filter(|&i| ok(&rows[i])).collect::<Vec<_>>();
    let mut fit = having(&|r| telling.iter().any(|(w, n)| *n == 1 && has(r, w)));
    if fit.is_empty() && !telling.is_empty() {
        fit = having(&|r| telling.iter().all(|(w, _)| has(r, w)));
        if fit.is_empty() {
            fit = having(&|r| telling.iter().any(|(w, _)| has(r, w)));
        }
    }
    match fit.len() {
        0 => place(said, rows.len(), alone).into_iter().collect(),
        // "the last one of Anna"; and "Bob, the first one" that is not Bob's fits two.
        1 => match place(said, rows.len(), false) {
            Some(k) if k != fit[0] => vec![fit[0], k],
            _ => fit,
        },
        n => place(said, n, false).map_or(fit.clone(), |k| vec![fit[k]]),
    }
}

/// The rows of a part that says nothing but whose they are: the "Bob" of "delete Anna and Bob", not "pay Bob" or "not Bob".
fn only_named(rows: &[Row], part: &str) -> Option<Vec<usize>> {
    const THE: &str = "the a an of from s one row too also please der die das von auch el la de también ta er ke ko ki";
    let w = words_of(part);
    let of_row = |x: &String| rows.iter().any(|r| r.words.iter().any(|y| is_word(x, y)));
    w.iter().all(|x| is_in(THE, x) || of_row(x)).then(|| each_named(rows, &w))?
}

/// The part of an order that is about a control.
struct Part {
    /// Its own words. None: which part that is, is not clear.
    own: Option<Vec<String>>,
    /// All words up to it, for "... and delete it"; or the whole of an order that has one part.
    more: Option<Vec<String>>,
    /// The parts after it. None: not clear.
    after: Option<Vec<String>>,
    /// How many parts name the control.
    named: usize,
}

/// The part that names this control, or does such a thing: the one after `done` others.
fn part(request: &str, name: &str, done: usize) -> Part {
    const IT: &str = "it that this them him her eta seta oita das es ihn sie lo la ise use usko esto eso এটা ওটা সেটা इसे उसे";
    let all = plan::clauses(request);
    let mut own = words_of(name);
    // A name of nothing but common words ("Done", "Note") is called by those.
    if own.iter().any(|w| !proven::SMALL.contains(&w.as_str())) {
        own.retain(|w| !proven::SMALL.contains(&w.as_str()));
    }
    let calls = |c: &str| words_of(c).iter().any(|w| own.contains(w));
    let mut mine: Vec<usize> = (0..all.len()).filter(|&i| calls(&all[i])).collect();
    if mine.is_empty() {
        mine = (0..all.len()).filter(|&i| sc_core::rules::changes(&all[i])).collect();
        if mine.len() != 1 {
            mine.clear();
        }
    }
    let named = mine.len();
    let Some(&at) = mine.get(done) else {
        let more = (all.len() < 2 || done > 0).then(|| words_of(request));
        return Part { own: None, more, after: (all.len() < 2).then(Vec::new), named };
    };
    let own = words_of(&all[at]);
    let more = own.iter().any(|w| is_in(IT, w)).then(|| words_of(&all[..=at].join(" ")));
    Part { own: Some(own), more, after: Some(all[at + 1..].to_vec()), named }
}

/// The controls of the kind and name of `c`, from the top, and their rows.
fn alike<'a>(s: &'a Screen, c: &Item) -> (Vec<&'a Item>, Vec<Row>) {
    let same = |o: &&Item| o.enabled && !o.password && o.kind == c.kind && o.name.trim() == c.name.trim();
    let mut all: Vec<&Item> = s.controls.iter().filter(same).collect();
    all.sort_by_key(|o| (o.area[1], o.area[0]));
    let rows = all.iter().map(|o| Row::of(&s.controls, o)).collect();
    (all, rows)
}

/// Sends, deletes, pays or loses work. A window's own Close stands beside any other: what "Close" means is not asked.
fn harms(c: &Item) -> bool {
    !facts::frame(c) && harm(c)
}

/// By its name. To set a box, a list or a switch sends nothing: "Format", "Send later".
fn harm(c: &Item) -> bool {
    let sets = matches!(c.kind, Kind::Edit | Kind::Document | Kind::ComboBox | Kind::CheckBox | Kind::RadioButton);
    !sets && (sc_core::rules::changes(c.name.trim()) || loses_work(c.name.trim()))
}

/// What a large AI is told before a step that does harm and that the order puts off. A condition it may judge from the
/// window, once it was told of it (`told`); a later time or somebody's act not.
pub(super) fn not_now(request: &str, c: &Item, told: &mut bool) -> Option<String> {
    let name = c.name.trim();
    let p = part(&request.to_lowercase(), name, 0);
    if !harm(c) || p.named > 1 {
        return None;
    }
    let own = p.own.map_or(request.to_lowercase(), |w| w.join(" "));
    match waits::held(request, &own, name)? {
        (true, why) => Some(format!(
            "the person said \"{why}\", so \"{}\" is not for now. Tell them so; do nothing in its place.",
            clean(name)
        )),
        (false, _) if std::mem::replace(told, true) => None,
        (false, why) => Some(format!(
            "the person said \"{why}\". Give \"{}\" again only if the window shows that it is so; else tell them that it is not, or that you cannot see it.",
            clean(name)
        )),
    }
}

/// Each of that name had its step, and no later part of the order asks for another.
pub(super) fn swept(run: &Running<'_>, name: &str, done: usize) -> bool {
    run.swept.iter().any(|n| n == name) && part(&run.request.to_lowercase(), name, done).own.is_none()
}

/// The name in this part of the order that stands nowhere in the window, when beside its only control there is another
/// name: "Bob" of "delete Bob" for a "Delete" beside Anna. In doubt none: an ordinary order is not held up.
fn another(run: &Running<'_>, s: &Screen, c: &Item, part: &[String]) -> Option<String> {
    const PLACE: &str = "in on at via using with";
    const FORM: &str = "to cc bcc from subject message text body total amount price draft drafts attachment attachments note notes status date sent \
        saved ready new inbox";
    let title = |w: &str| w.chars().next().is_some_and(char::is_uppercase) && w.chars().nth(1).is_some_and(char::is_lowercase);
    let row = beside(&s.controls, c);
    let label = row.iter().find(|o| tells(o))?.name.trim();
    let level = |o: &&&Item| o.area[1] < c.area[3] && c.area[1] < o.area[3];
    let its_name = label.split_whitespace().all(|w| title(w) && !is_in(FORM, &w.to_lowercase()));
    // Every noun has a capital in German; a box in the row makes the text its label.
    let form = row.iter().any(|o| matches!(o.kind, Kind::Edit | Kind::ComboBox | Kind::Document))
        || row.iter().filter(level).count() == 0;
    if !its_name || form || order_tongue(run.request) == 6 {
        return None;
    }
    let wrote = run.report.did.iter().filter_map(|d| match &d.action {
        Act::Do(Action::SetText(t) | Action::Append(t)) | Act::Type(t) => Some(t.as_str()),
        _ => None,
    });
    let held = s.controls.iter().filter(|o| !o.password).flat_map(|o| [Some(o.name.as_str()), o.value.as_deref()]).flatten();
    let there = held.chain(wrote).chain([s.title.as_str(), s.program.as_str()]).collect::<Vec<_>>().join(" ").to_lowercase();
    let words: Vec<&str> = run.request.split_whitespace().collect();
    let bare =
        |w: &str| w.trim_matches(|c: char| !c.is_alphanumeric()).trim_end_matches("'s").trim_end_matches("\u{2019}s").to_string();
    let name = |i: usize| {
        let (w, before) = (bare(words[i]), words[i - 1]);
        let low = w.to_lowercase();
        let named = title(&w) && !before.ends_with(['.', '!', '?', ':']) && !is_in(PLACE, &before.to_lowercase());
        (named && !small(&low) && part.contains(&low) && !there.contains(&low)).then_some(w)
    };
    (1..words.len()).find_map(name)
}

/// The controls of the name of `item` that this part of the order is for: "write late in the note of Rina" is about Rina's
/// Note. Empty when it is not clear which, as what stands in another row proves nothing.
pub(super) fn meant(run: &Running<'_>, item: &Item, own: &str, text: &str) -> Vec<Item> {
    let Some(s) = run.screen.as_ref() else { return vec![] };
    let (all, rows) = alike(s, item);
    if all.len() < 2 {
        return vec![item.clone()];
    }
    let bare = |t: &str| t.to_lowercase().replacen(&text.to_lowercase(), " ", usize::from(!text.is_empty()));
    let p = part(&bare(run.request), item.name.trim(), 0);
    let more = if p.named < 2 { p.own.or(p.more) } else { None };
    for words in [Some(words_of(&bare(own))), more].into_iter().flatten() {
        let fit = fitting(&rows, &words, false);
        if all_said(&words) || fit.len() == 1 {
            let these: Vec<usize> = if fit.is_empty() { (0..all.len()).collect() } else { fit };
            return these.into_iter().map(|i| all[i].clone()).collect();
        }
    }
    vec![]
}

/// `item` is the control the AI's step would take: the first of its name. `done`: steps of this order that went to one of
/// that name before. `text`: what is written there, no word about the row.
pub(super) fn twins(run: &Running<'_>, item: Item, does: &str, text: &str, done: usize) -> Twins {
    let Some(s) = run.screen.as_ref() else { return Twins::One(item, None) };
    let (all, rows) = alike(s, &item);
    let name = item.name.trim();
    let low = run.request.to_lowercase();
    let low = if text.is_empty() { low } else { low.replacen(&text.to_lowercase(), " ", 1) };
    let p = part(&low, name, done);
    let (mut fit, mut every, mut said) = (vec![], false, &vec![]);
    for words in [&p.own, &p.more].into_iter().flatten() {
        (fit, every, said) = (fitting(&rows, words, false), all_said(words), words);
        if !fit.is_empty() || every {
            break;
        }
    }
    // "send it when Rina has answered": a small AI cannot judge that, and a later time nobody can.
    let own = p.own.as_ref().map_or(low.clone(), |w| w.join(" "));
    if let Some(why) = harm(&item).then(|| waits::waits(run.request, &own, name)).flatten() {
        return Twins::Wait(format!("I did not press {}: you said \"{why}\".", clean(name)));
    }
    let writes = ["write", "set", "copy", "clear"].contains(&does);
    let differ = rows.iter().any(|r| r.words != rows[0].words);
    let serious = harms(&item) || writes && differ;
    // One was chosen before, and no part of the order is about another one.
    let chosen = run.twinned.iter().any(|n| n == name);
    let named = |r: &Row| words_of(&low).iter().any(|w| !small(w) && r.words.iter().any(|x| is_word(w, x)));
    if chosen && serious && done > 0 && p.own.is_none() && !rows.iter().any(named) {
        return Twins::Skip;
    }
    let stays = |c: &String| !stay(&rows, c, &low).is_empty();
    // "no signature, and send it": what stands beside a lone Send may be a choice in the letter, not somebody's row.
    let removes = ["delete", "remove", "discard", "clear", "erase"].iter().any(|v| crate::effects::says(&name.to_lowercase(), v));
    let of_rows = all.len() > 1 || removes || words_of(&low).iter().any(|w| is_in(ALL, w));
    let kept = serious && of_rows && plan::clauses(&low).iter().any(stays);
    let rest = p.after.as_ref().map_or("That was only this step of your order.".to_string(), |after| {
        let after: Vec<&str> =
            after.iter().filter(|c| !stays(c)).map(|c| c.trim_end_matches([',', '.', ';', '!', ' '])).collect();
        if after.is_empty() { String::new() } else { format!("I did not do the rest: {}.", after.join("; ")) }
    });
    if all.len() < 2 {
        let other = if harms(&item) && !kept && !except(said) {
            p.own.as_ref().and_then(|own| another(run, s, &item, own))
        } else {
            None
        };
        if !kept && other.is_none() {
            return Twins::One(item, None);
        }
        let rest = if kept { String::new() } else { rest };
        return Twins::Ask(Unclear { these: vec![item], missing: other.unwrap_or_default(), rest });
    }
    // "delete Anna and Bob": the parts after it that only name rows.
    let after: Vec<usize> = p.after.iter().flatten().map_while(|c| only_named(&rows, c)).flatten().collect();
    let joined = !after.is_empty()
        && each_named(&rows, said).is_some_and(|own| {
            fit = [own, after].concat();
            fit.sort_unstable();
            fit.dedup();
            true
        });
    let of = |fit: &[usize]| fit.iter().map(|&i| all[i].clone()).collect::<Vec<_>>();
    let any: Vec<usize> = if fit.is_empty() { (0..all.len()).collect() } else { fit.clone() };
    let ask = |these: &[usize], missing: String| Twins::Ask(Unclear { these: of(these), missing, rest: rest.clone() });
    // "delete Anna, or Bob": one of them, and it is not said which.
    let or = |c: &String| words_of(c).first().is_some_and(|w| is_in("or oder o ba othoba athoba ya বা অথবা या", w));
    if every && kept || (except(said) || p.after.iter().flatten().next().is_some_and(or)) && (serious || every) {
        return ask(&(0..all.len()).collect::<Vec<_>>(), String::new());
    }
    match fit.as_slice() {
        [one] => Twins::One(all[*one].clone(), None),
        _ if every || joined => {
            let missing = if every { left(&rows, said, name).join(" ") } else { String::new() };
            let two = !said.iter().any(|x| is_in(BOTH, x)) || any.len() == 2;
            if missing.is_empty() && two { Twins::All(of(&any)) } else { ask(&any, missing) }
        }
        _ if serious => ask(&any, String::new()),
        _ => {
            // As the AI's step went before: the first; of two that fit, the next one each time.
            let first = if fit.is_empty() { &item } else { all[fit[done.min(fit.len() - 1)]] };
            let label = Row::of(&s.controls, first).label.filter(|_| differ && !facts::frame(first));
            Twins::One(first.clone(), label.map(|l| format!("That was {} beside {l}.", clean(name))))
        }
    }
}

/// A large AI gives the number of its control: the reason, when that is another row's than the one the order names, for a
/// step that does harm there. In doubt none: the AI may know more than our words do.
pub(super) fn wrong_row(s: &Screen, request: &str, c: &Item) -> Option<String> {
    let (all, rows) = alike(s, c);
    let p = part(&request.to_lowercase(), c.name.trim(), 0);
    if !harms(c) || all.len() < 2 || p.named > 1 {
        return None;
    }
    let words = [&p.own, &p.more].into_iter().flatten();
    let (said, fit) = words.map(|w| (w, fitting(&rows, w, false))).find(|x| !x.1.is_empty())?;
    let more = p.after.iter().flatten().any(|c| !fitting(&rows, &words_of(c), false).is_empty());
    let [one] = fit.as_slice() else { return None };
    let own = all.iter().position(|o| o.n == c.n)?;
    if *one == own || more || except(said) || all_said(said) {
        return None;
    }
    let (name, not, right) = (clean(c.name.trim()), rows[own].label.as_ref()?, rows[*one].label.as_ref()?);
    Some(format!("{} \"{name}\" is beside {not}, and the person named {right}: that one is number {}.", c.n, all[*one].n))
}

impl Unclear {
    pub(super) fn first(&self) -> Option<Item> {
        self.these.first().cloned()
    }
}

impl Which {
    /// `missing`: what no row shows. Of a single one nothing is asked: it is the one that stays.
    fn question(&self, missing: &str) -> String {
        let t = &SAYS[self.tongue];
        let n = self.options.len();
        let labels: Vec<Option<&String>> = self.options.iter().map(|o| o.1.label.as_ref()).collect();
        // Rows that read the same are told apart by their place.
        let apart = labels.iter().all(|l| l.is_some() && labels.iter().filter(|x| *x == l).count() == 1);
        let row = |i: usize| match labels[i].filter(|_| apart) {
            Some(l) => t.beside.replace("{x}", l),
            None => t.number.replace("{x}", &(i + 1).to_string()),
        };
        let mut rows: Vec<String> = (0..n.min(if n > 5 { 4 } else { 5 })).map(row).collect();
        if n > rows.len() {
            rows.push(t.more.replace("{x}", &(n - rows.len()).to_string()));
        }
        let last = rows.pop().unwrap_or_default();
        let said = match n {
            1 if missing.is_empty() => t.stays,
            1 => t.only,
            _ if !missing.is_empty() => t.missing,
            2 => t.twice,
            _ => t.often,
        };
        let said = said.replace("{w}", &clean(missing)).replace("{n}", &n.to_string()).replace("{c}", &self.name);
        let and = if rows.is_empty() { "" } else { t.and };
        said.replace("{r}", &format!("{}{and}{last}", rows.join(", ")))
    }

    /// What the person's next words mean for it.
    fn answer(self, words: &str) -> Said {
        const NOT: &str = "no none neither nothing cancel nein keine keins keinen nada ninguno ninguna na nahi nahin konotai না কোনোটা নয় नहीं कोई कुछ";
        const AROUND: &str =
            "beside next near neben junto al er ta pasher pashe wala wali ke paas এর পাশের পাশে के पास वाला वाली bitte por favor of";
        let w = words_of(words);
        if !w.is_empty() && w.iter().all(|x| is_in(NOT, x) || small(x)) && w.iter().any(|x| is_in(NOT, x)) {
            return Said::Not;
        }
        // Of a single one "Press it?" was asked: a yes, or something new.
        const YES: &str = "yes yep yeah sure ok okay ja si sí claro ha hae haa hya haan han ji হ্যাঁ হ্যা হাঁ हाँ हां जी";
        if self.options.len() == 1 {
            let yes = says_yes(words) || w.iter().any(|x| is_in(YES, x)) && w.iter().all(|x| is_in(YES, x) || small(x));
            return if yes { Said::These(self.options.into_iter().map(|o| o.0).collect()) } else { Said::New };
        }
        let rows: Vec<Row> = self.options.iter().map(|o| o.1.clone()).collect();
        let own = words_of(&self.name);
        let every = all_said(&w);
        let about = |x: &String| {
            let one = std::slice::from_ref(x);
            small(x)
                || except(one)
                || is_in(AROUND, x)
                || own.contains(x)
                || is_in(ALL, x)
                || is_in(BOTH, x)
                || place(one, rows.len(), true).is_some()
                || rows.iter().any(|r| r.words.iter().any(|y| is_word(x, y)))
        };
        if !w.iter().all(about) || w.is_empty() {
            return Said::New;
        }
        // "all but Bob" names the one that is to stay.
        if except(&w) || plan::clauses(words).iter().any(|c| !stay(&rows, c, words).is_empty()) {
            return Said::Again(self);
        }
        let parts = plan::clauses(words);
        let named: Option<Vec<_>> = parts.iter().map(|c| only_named(&rows, c)).collect();
        let several = named.filter(|n| n.len() > 1).map(|n| n.concat());
        let both = several.is_some();
        let fit = several.unwrap_or_else(|| fitting(&rows, &w, true));
        let take = |of: &[usize], from: Self| -> Vec<(Offer, Row)> {
            from.options.into_iter().enumerate().filter(|(i, _)| of.contains(i)).map(|x| x.1).collect()
        };
        match fit.as_slice() {
            [_] => Said::These(take(&fit, self).into_iter().map(|o| o.0).collect()),
            _ if w.iter().any(|x| is_in(BOTH, x)) && rows.len() != 2 && fit.len() != 2 => Said::Again(self),
            [] if every => Said::These(self.options.into_iter().map(|o| o.0).collect()),
            _ if every || both => Said::These(take(&fit, self).into_iter().map(|o| o.0).collect()),
            [] => Said::Again(self),
            _ => {
                let (tongue, name, rest) = (self.tongue, self.name.clone(), self.rest.clone());
                Said::Again(Self { tongue, name, rest, options: take(&fit, self) })
            }
        }
    }
}

impl Planner {
    /// Nothing is pressed; it is said, and the other parts go on.
    pub(super) fn hold(&self, run: &mut Running<'_>, said: String) {
        run.stuck = true;
        run.beside_said.push(said);
    }

    /// The question is put and nothing is done; what each answer would do is kept for the person's next words.
    /// `add`: the text goes after what a box holds.
    pub(super) fn ask_which(&self, run: &mut Running<'_>, what: Unclear, act: &Action, add: bool) {
        let Unclear { these, missing, rest } = what;
        let Some(s) = run.screen.as_ref() else { return };
        let options = these.iter().map(|c| (Offer::chosen(s, c, for_box(act, c, add)), Row::of(&s.controls, c))).collect();
        let which = Which { tongue: order_tongue(run.request), name: clean(these[0].name.trim()), options, rest };
        (run.stuck, run.report.halted) = (true, Some(which.question(&missing)));
        if self.origin == Origin::Person && (which.options.len() > 1 || !missing.is_empty()) {
            self.history.lock().expect("history").which = Some(which);
        }
    }

    /// "delete both": one after the other, each looked for again, as the rows move up.
    pub(super) async fn each_of(&self, run: &mut Running<'_>, these: Vec<Item>, act: &Action, add: bool) -> Option<()> {
        // The AI's list may have one step for each of them: they are all done here.
        run.swept.push(these.first()?.name.trim().to_string());
        let s = run.screen.as_ref()?;
        let steps: Vec<Offer> = these.iter().map(|c| Offer::chosen(s, c, for_box(act, c, add))).collect();
        for step in steps {
            let Some(n) = run.screen.as_ref().and_then(|s| step.find(s)) else {
                run.report.halted = Some("The window changed, so I stopped before the next one.".into());
                break;
            };
            self.plan_step(run, Target::Number(n), step.action().clone()).await?;
            if run.report.halted.is_some() {
                break;
            }
        }
        Some(())
    }

    /// The person's words after "Which one?". None: they are another order, and the question is over.
    pub(super) async fn answered(&self, request: &str, on: &mut (dyn FnMut(Update) + Send)) -> Option<Report> {
        let which = self.history.lock().expect("history").which.take()?;
        let open = self.origin == Origin::Person && self.mode == Mode::Act && which.options[0].0.fresh(Instant::now());
        let rest = which.rest.clone();
        let tell = |r: &mut Report, on: &mut (dyn FnMut(Update) + Send)| {
            if !rest.is_empty() {
                on(Update::Say(format!(" {rest}")));
                r.reply = format!("{} {rest}", r.reply.trim());
            }
        };
        let not = "I changed nothing.";
        let reply = match which.answer(request) {
            _ if !open => return None,
            Said::New => return None,
            Said::Not => not.to_string(),
            Said::Again(which) => {
                let q = which.question("");
                self.history.lock().expect("history").which = Some(which);
                q
            }
            Said::These(steps) => {
                let mut all: Option<Report> = None;
                for step in steps {
                    if all.is_some() {
                        on(Update::Say(" ".into()));
                    }
                    let r = self.do_offered(request, step, on).await;
                    let over = r.halted.is_some() || r.steps == 0;
                    all = Some(match all {
                        None => r,
                        Some(mut a) => {
                            a.reply = format!("{} {}", a.reply.trim(), r.reply.trim());
                            a.steps += r.steps;
                            a.did.extend(r.did);
                            a.ran.extend(r.ran);
                            (a.outcome, a.halted, a.receipt) = (r.outcome, r.halted, r.receipt.or(a.receipt));
                            a
                        }
                    });
                    if over {
                        break;
                    }
                }
                if let Some(r) = &mut all {
                    tell(r, on);
                }
                return all;
            }
        };
        on(Update::Say(reply.clone()));
        let mut r = Report { reply, ..Default::default() };
        if r.reply == not {
            tell(&mut r, on);
        }
        Some(r)
    }

    /// A harmless step where no row was named: which one it was.
    pub(super) fn say_beside(&self, run: &mut Running<'_>, on: &mut (dyn FnMut(Update) + Send)) {
        // Two parts may wait for the same, and another way may have said it already.
        run.beside_said.dedup();
        run.beside_said.retain(|s| !run.report.reply.contains(s));
        if run.report.halted.is_none() && !run.beside_said.is_empty() {
            let space = if run.report.reply.is_empty() { "" } else { " " };
            let more = format!("{space}{}", run.beside_said.join(" "));
            on(Update::Say(more.clone()));
            run.report.reply.push_str(&more);
            // Nothing was done, and that is no answer that went well.
            if run.stuck && run.report.outcome.is_none() {
                run.report.halted = Some(run.report.reply.clone());
            }
        }
    }
}

/// What is done to this one of them: a text goes after what the box holds, when it is to be added.
fn for_box(act: &Action, c: &Item, add: bool) -> Action {
    let filled = c.value.as_deref().is_some_and(|v| !v.trim().is_empty());
    match act {
        Action::SetText(t) | Action::Append(t) if add && filled => Action::Append(t.clone()),
        Action::Append(t) => Action::SetText(t.clone()),
        a => a.clone(),
    }
}
