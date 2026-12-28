//! A part of an order that is to happen only on a condition or at a later time ("save it if the total is under 100"), or not
//! at all, in the languages of `facts::TONGUES`. The AI that works sees the window and may judge it; the list of parts does
//! not, so nothing is done from the list for such a part.

use super::facts::words_of;
use super::*;

/// A condition, as it is said. " x" ends in a space: whole words.
#[rustfmt::skip]
const IF: &[&str] = &[
    "if", "unless", "only when", "when", "whenever", "once", "as soon as", "as long as", "so long as", "until", "till",
    "provided", "providing", "assuming", "supposing", "suppose", "given that", "in case", "on condition that", "on the condition that",
    "in the event", "the moment",
    "falls", "wenn", "sobald", "solange", "bis", "es sei denn", "außer", "sofern", "vorausgesetzt", "sollte", "sollten",
    "si", "cuando", "a menos que", "en cuanto", "hasta que", "siempre que", "siempre y cuando", "en caso de", "salvo que",
    "con tal de que", "a condición de que", "mientras",
    "jodi", "jokhon", "jotokkhon", "na hole", "agar", "jab", "jab tak",
    "যদি", "যখন", "যতক্ষণ", "না হলে", "अगर", "यदि", "जब",
];

/// A later time, or the person's own hands first.
#[rustfmt::skip]
const LATER: &[&str] = &[
    "later", "tomorrow", "after i", "after we", "after you", "after he", "after she", "after they", "after the", "after my",
    "tonight", "myself", "später", "morgen", "nachdem", "selbst", "más tarde", "mas tarde", "mañana", "después de que",
    "yo mismo", "yo misma", "pore", "kal", "nije", "baad mein", "baad me", "khud", "পরে", "কাল", "আগামীকাল", "নিজে",
    "बाद में", "कल", "खुद",
];

/// "if you don't mind", "if possible": said to be kind.
#[rustfmt::skip]
const KIND: &[&str] = &[
    "if you don t mind", "if you dont mind", "if you do not mind", "if you can", "if you could", "if you would", "if you please",
    "if possible", "if it s possible", "if you like", "if that s ok", "wenn möglich", "wenn es geht", "wenn du kannst",
    "si puedes", "si es posible", "si no te importa", "jodi paro", "jodi paren", "agar ho sake", "যদি পারো", "यदि संभव हो", "अगर हो सके",
];

/// Before these words the thing said is another: "after that" and "then" put parts in order, "to tomorrow" is a value.
#[rustfmt::skip]
const NOT_LATER: &[&str] = &["tar", "er", "এর", "তার", "guten", "to", "for", "is", "date", "auf", "am", "für", "para", "de", "la", "por"];

/// The words without "if you don't mind", whose "don't" forbids nothing.
pub(super) fn unkind(t: &str) -> String {
    ["if you don't mind", "if you dont mind", "if you do not mind"].iter().fold(t.to_string(), |t, k| t.replace(k, " "))
}

fn has(text: &str, w: &str) -> Option<usize> {
    format!(" {text} ").find(&format!(" {w} "))
}

/// Words before which a later time or an "if" is part of what is told: "a mail saying the meeting is tomorrow".
#[rustfmt::skip]
const TELLS: &[&str] = &[
    "say", "says", "saying", "ask", "asks", "asking", "tell", "tells", "telling", "about", "called", "named", "titled", "know",
    "wonder", "dass", "ob", "que", "ki", "je", "bole", "bolo",
];

/// How many words from `i` on are a time said in words, 0 for none: "at half past six", "at quarter to nine", "at six
/// o'clock", "in twenty minutes", "tomorrow morning at ten".
pub(super) fn spoken<T: AsRef<str>>(words: &[T], i: usize) -> usize {
    const COUNT: &str = "one two three four five six seven eight nine ten eleven twelve fifteen twenty thirty forty fifty";
    const SPAN: &str = "minute minutes min mins hour hours hr hrs day days week weeks month months";
    let raw = |k: usize| words.get(i + k).map_or("", |w| w.as_ref());
    let w = |k: usize| raw(k).trim_matches(|c: char| !c.is_alphanumeric());
    let of = |k: usize, l: &str| facts::is_in(l, w(k));
    let number = |k: usize| of(k, COUNT) || w(k).starts_with(|c: char| c.is_ascii_digit());
    let hour = |k: usize| number(k) || of(k, "noon midnight");
    let at = match w(0) {
        "at" => {
            let a = 1 + usize::from(w(1) == "a");
            // "at ten to six", "at ten minutes to six"
            let to = 2 + usize::from(of(2, "minute minutes"));
            // "at one point", "at two of them": only a mark, a "that" or the end makes the bare word an hour.
            let ends =
                raw(1).ends_with([':', ',']) || of(2, "that saying today tomorrow tonight in hello hi hey") || w(2).is_empty();
            match () {
                _ if of(1, "noon midnight") => 2,
                _ if w(1) == "half" && w(2) == "past" && number(3) => 4,
                _ if w(1) == "half" && number(2) => 3,
                _ if w(a) == "quarter" && of(a + 1, "to past before after") && hour(a + 2) => a + 3,
                _ if number(1) && of(to, "to past before after") && hour(to + 1) => to + 2,
                _ if number(1) && w(2) == "o" && w(3) == "clock" => 4,
                _ if number(1) && of(2, "o'clock oclock am pm sharp") || of(1, COUNT) && of(2, COUNT) => 3,
                _ if of(1, COUNT) && ends => 2,
                _ => 0,
            }
        }
        "in" => {
            let small = |k: &usize| number(*k) || of(*k, "a an half few couple of quarter");
            let n = 1 + (1..6).take_while(small).count();
            if n > 1 && of(n, SPAN) { n + 1 } else { 0 }
        }
        "tomorrow" | "tonight" => 1,
        _ => return 0,
    };
    let part = |k: usize| of(k, "morning afternoon evening night");
    let at = match at {
        0 => return 0,
        n if part(n) => n + 1,
        n if w(n) == "in" && w(n + 1) == "the" && part(n + 2) => n + 3,
        n => n,
    };
    at + spoken(words, i + at)
}

/// "at 5pm", "in an hour", "next week", "on friday", when these are the last words.
fn clock(words: &[String]) -> Option<usize> {
    const DAYS: &str = "monday tuesday wednesday thursday friday saturday sunday noon midnight";
    const SPAN: &str = "minute minutes min mins hour hours day days week weeks month months";
    let of = |w: &str, l: &str| facts::is_in(l, w);
    let n = words.len();
    let time = |w: &str| of(w, DAYS) || w.starts_with(|c: char| c.is_ascii_digit());
    let w = |back: usize| n.checked_sub(back).and_then(|i| words.get(i)).map_or("", String::as_str);
    match () {
        _ if w(3) == "in" && of(w(1), SPAN) => Some(n - 3),
        _ if w(2) == "next" && (of(w(1), SPAN) || of(w(1), DAYS)) => Some(n - 2),
        _ if ["at", "on"].contains(&w(2)) && time(w(1)) => Some(n - 2),
        _ if w(3) == "at" && time(w(2)) && ["am", "pm", "o", "00", "15", "30", "45"].contains(&w(1)) => Some(n - 3),
        // "at half past six"; in "reply that dinner is at eight" it is told.
        _ => (0..n).find(|i| spoken(words, *i) == n - i).filter(|i| !words[..*i].iter().any(|w| of(w, "that is are was"))),
    }
}

/// The clause that begins at `i` is about our own work in this order, and that is done by then: "when you are done", "once
/// it is filled in", "after filling in the name". Someone else in it ("when Rina is done", "when I am done") is not us, and
/// an answer that comes ("once you get a reply") is not our work.
/// `prior`: a part before it is our own work, so "that" and "it" are that work.
fn ours(words: &[String], i: usize, prior: bool) -> bool {
    const YOU: &str = "you u du tu usted tumi tomar tui apni apnar aap aapka tum tumhara তুমি তোমার আপনি আপনার तुम तुम्हारा आप आपका";
    const REST: &str = "are re have ve ll s is it its that this they all everything each been has had to be got will bist hast sind ist \
        alles das es hayas has hayan esté esta este está todo todos lo ya se se sob shob eta kaj jokhon tokhon jab tab sab kaam yeh সব এটা \
        কাজ যখন जब सब काम यह";
    // Stems of what we do: "fill", "filled", "filling".
    const WORK: &[&str] = &[
        "fill", "typ", "writ", "tick", "check", "press", "click", "sav", "add", "enter", "attach", "cop", "select", "clos",
        "open", "put", "set", "insert", "chang", "updat", "delet", "remov", "renam",
    ];
    const DONE: &str = "done finished finish complete completed through fertig erledigt termines terminado termine acabes acabado listo sesh shesh \
        শেষ khatam pura poora पूरा खत्म";
    const MORE: &str = "ausgefüllt angekreuzt eingetragen geschrieben getippt gespeichert rellenado rellenes completado escrito marcado hecho hoye \
        hobe likha lekha likhe lekhe puron ho kar bhar likh হয়ে হবে পূরণ লেখা हो कर भर लिख";
    const ENDS: [&str; 16] = ["", "e", "s", "es", "ed", "d", "ing", "ning", "ting", "ten", "ied", "y", "ying", "en", "t", "ted"];
    let is = |l: &str, w: &str| facts::is_in(l, w);
    let does = |w: &str| WORK.iter().any(|s| w.strip_prefix(s).is_some_and(|e| ENDS.contains(&e)));
    let rest = &words[i + 1..];
    // "when that is all in", "once everything is in".
    if let Some((_, r)) = rest.split_last().filter(|(l, _)| *l == "in")
        && r.iter().any(|w| is("all everything", w))
        && r.iter().all(|w| is(REST, w))
    {
        return true;
    }
    // "tumi jokhon ...": who it is may stand before.
    let mut you = i > 0 && is(YOU, &words[i - 1]);
    for (k, w) in rest.iter().enumerate() {
        let (done, work) = (is(DONE, w), does(w) || is(MORE, w));
        if done || work {
            let gerund = k == 0 && w.ends_with("ing");
            // "when it is done" may be anybody's; "when done" and "when everything is done" are ours.
            let whole =
                k == 0 || rest[..k].iter().any(|x| is("everything all alles todo todos sob shob sab সব सब kaj kaam কাজ काम", x));
            // "once it is filled in by Rina".
            let by = rest[k..].iter().any(|x| ["by", "von", "por"].contains(&x.as_str()));
            // "once it is filled in" is; "when it is saved" may be somebody's or the program's.
            let filled =
                is(MORE, w) || ["fill", "typ", "writ", "tick", "enter", "attach", "insert"].iter().any(|s| w.starts_with(s));
            // "when that is done"; "when it is done printing" is the program's.
            let that = prior && k > 0 && !rest.get(k + 1).is_some_and(|x| x.ends_with("ing"));
            return (you || gerund || whole || that || filled && k > 0) && !by;
        }
        you |= is(YOU, w);
        if !is(YOU, w) && !is(REST, w) {
            return false;
        }
    }
    false
}

/// What a condition is about: "provided the total ...".
const WHAT: &str = "the it its that this there these those he she they all everything no my your our a an";

/// The verb ends the condition, with no "if". Bangla has it in the ending: "5 er kom thakle", "uttor dile", "থাকলে". Hindi
/// has a verb and "to", "par" or "hi": "kam ho to", "jawab mile to", "hone par", "aate hi". Where that condition begins.
fn behind(words: &[String], tongue: usize, prior: bool) -> Option<usize> {
    // Only verbs, so that "file", "title" and "google" are none.
    const STEMS: &str = "thak kor ge ash as pe di ni bol dekh lag ho par chai jai lekh likh khul uth por bujh jan bhor chap tip dhor rakh \
        patha pathai bar kom nam nem cholb sho shun kin bech fel mil man rajiho din thik bosh bos dhuk ber pouch pouchh \
        থাক কর গে আস পে দি নি বল দেখ লাগ হ পার চাই যাই লেখ লিখ খুল উঠ পড় বুঝ জান ভর চাপ টিপ ধর রাখ পাঠা পাঠাই বাড় কম নাম শুন কিন বেচ ফেল মিল মান বস ঢুক পৌঁছ";
    const VERBS: &str = "ho hai hain hua hui hue hoga hogi honge hota hoti hote jaye jaaye jae jaaen jayen jayega gaya gayi gaye gya gyi kare \
        karein karen kiya mile milta milti mila mili aaye aye aya aaya aayi dikhe dikhta dikhti dikhaye rahe raha rahi lage laga lagi \
        bole bola boli kahe kaha bataye tha thi diya diye di de liya liye bhare likha likhe khule \
        हो है हैं हुआ हुई हुए होगा होगी होता होती जाए जाये जाएं गया गई गए करे करें किया मिले मिलता मिला मिली आए आये आया आई दिखे दिखता रहे रहा रही लगे लगा \
        बोले बोला कहे कहा था थी दिया दे लिया भरे लिखा खुले";
    let is = |l: &str, w: &str| facts::is_in(l, w);
    // A verb in English says no tongue: "total 100 er kom hole save it".
    let some = |l: &str| words.iter().any(|w| is(l, w));
    let bangla = [1, 3].contains(&tongue) || tongue == 0 && some("er kom beshi theke hoye jodi thake hoy");
    let hindi = [2, 4].contains(&tongue) || tongue == 0 && some("ka ki ke ko se kam zyada jyada hai hain agar aur");
    let stem =
        |w: &str| ["ile", "le", "lei", "িলে", "ইলে", "লে", "লেই"].iter().any(|e| w.strip_suffix(e).is_some_and(|v| is(STEMS, v)));
    let ends = |h: usize| {
        let (w, before) = (words[h].as_str(), words[h - 1].as_str());
        // "mile" is Hindi's, and a mile.
        bangla && stem(w) && w != "mile"
            || bangla
                && is("tahole taile tobei তাহলে তবেই", w)
                && is("hoy thake ase ache dey pay bole dekhay na হয় থাকে আসে আছে দেয় পায় বলে না", before)
            // "thik hai to", "ok hai to": well then.
            || hindi && is("to toh tab tabhi तो तब तभी", w) && is(VERBS, before) && !(h == 2 && is("thik theek ok okay accha acha ठीक अच्छा", &words[0]))
            || hindi
                && (["par", "pe", "पर"].contains(&w) && (before.ends_with("ne") || before.ends_with("ने"))
                    || ["hi", "ही"].contains(&w) && (before.ends_with("te") || before.ends_with("ते")))
                && !is("apne saamne samne kone अपने सामने कोने", before)
    };
    // "save korle bhalo hoy", "kar de to accha hoga": said to be kind.
    const GOOD: &str = "bhalo valo khushi accha acha achha badhiya behtar ভালো খুশি अच्छा बढ़िया बेहतर";
    let kind = |h: usize| words.get(h + 1).is_some_and(|w| is(GOOD, w));
    let h = (1..words.len()).find(|&h| ends(h) && !kind(h))?;
    // "save koro total 100 er kom hole": it begins behind the order. "bondho thakle" is no order.
    let last = h.saturating_sub(1 + usize::from(!stem(&words[h])));
    let begins = words[..last].iter().rposition(|w| facts::orders_word(w)).map_or(0, |i| i + 1);
    // "tick kora thakle", "checked hai to": how it is, and not what we did.
    let state =
        words[h].starts_with("thak") || words[h].starts_with("থাক") || is("hai hain rahe tha thi है हैं रहे था थी", &words[h - 1]);
    let marks = ["tick", "check", "select", "mark", "open", "clos", "sav", "sent", "send"];
    let went = is("gele felle গেলে ফেললে", &words[h]) || is("gaya gayi diya liya gya गया गई दिया लिया", &words[h - 1]);
    let marked = words[begins..h].iter().any(|w| marks.iter().any(|m| w.starts_with(m))) && !prior && !went;
    // "kaj sesh hole", "likha hoye gele", "bhar diya to": our own work, as with "jokhon" before it. A place may stand first.
    let from = if ["in", "on"].contains(&words[begins].as_str()) { h.saturating_sub(3)..h - 1 } else { begins..begins + 1 };
    // "form bhar diya to": filled in by us, when nobody else is named ("Rina ne ...").
    let filled = went
        && h > 1
        && !words.iter().any(|w| is("ne ने", w))
        && is("bhar likh likhe lekhe bhore ভরে লিখে भर लिख", &words[h - if hindi { 2 } else { 1 }]);
    let own = filled
        || !state && !marked && from.into_iter().any(|f| ours(&[&["jokhon".to_string()], &words[f..h]].concat(), 0, prior));
    (!own).then_some(begins)
}

/// The order of the words says it: "should the total be ...", "ist die Summe unter 100, ...", "de ser menos de 100, ...".
/// `comma`: another part of the sentence follows.
fn ahead(words: &[String], tongue: usize, comma: bool) -> Option<usize> {
    let is = |l: &str, i: usize| words.get(i).is_some_and(|w| facts::is_in(l, w));
    let should = (0..words.len()).find(|&i| words[i] == "should" && is(WHAT, i + 1) && (i > 0 || words.len() > 3));
    let begins = words.iter().position(|w| !facts::is_in("und dann and then y luego", w))?;
    // "in sc board ist die Summe ...": a place may stand first; "in der Liste ist Maya markiert" tells how it is.
    let placed = is("in on", begins) && !is("der die das dem den", begins + 1);
    should.or_else(|| {
        (begins..words.len())
            .filter(|i| *i == begins || placed && (begins + 2..begins + 5).contains(i))
            .find(|i| verb_first(words, tongue, comma, *i))
    })
}

/// A German or Spanish condition begins at `first`.
fn verb_first(words: &[String], tongue: usize, comma: bool, first: usize) -> bool {
    let is = |l: &str, i: usize| words.get(i).is_some_and(|w| facts::is_in(l, w));
    let german = || {
        tongue == 6
            && comma
            && !is("gut ok okay klar recht", first + 1)
            && is(
                "ist sind hat haben steht stehen liegt liegen wird kommt gibt passt stimmt beträgt zeigt bleibt ergibt fällt war wäre",
                first,
            )
    };
    let infinitive = |i: usize| words.get(i).is_some_and(|w| ["ar", "er", "ir"].iter().any(|e| w.len() > 2 && w.ends_with(e)));
    let spanish = || tongue == 5 && words[first] == "de" && infinitive(first + 1 + usize::from(is("no", first + 1)));
    // "al llegar la respuesta"; "al terminar" is our own end.
    let al = || tongue == 5 && words[first] == "al" && infinitive(first + 1) && !is("terminar acabar", first + 1);
    german() || spanish() || al()
}

/// Where in these words of a clause the condition or the later time begins, and whether it is a later time. `harm`: what
/// waits would send, delete or lose something.
fn at(words: &[String], harm: bool, prior: bool, tongue: usize, comma: bool) -> Option<(usize, bool)> {
    let mut text = words.join(" ");
    for k in KIND {
        text = text.replace(k, "_ ".repeat(k.split(' ').count()).trim_end());
    }
    let word = |i: usize| text[..i].split_whitespace().count();
    let when = IF.iter().filter_map(|w| Some((word(has(&text, w)?), *w))).filter(|(i, w)| {
        let next = words.get(i + 1).map_or("", String::as_str);
        match *w {
            // "press it once": the one time.
            "once" => !["", "and", "then", "in", "on", "please", "more", "again"].contains(&next),
            // "open till Friday", "bis 5 Uhr": a value.
            "until" | "till" | "bis" => words.len() > i + 2 && !next.starts_with(|c: char| c.is_ascii_digit()),
            // "the address provided", "save it in case the PC crashes", "in case I forget": no condition.
            "provided" | "providing" | "assuming" | "supposing" | "suppose" => facts::is_in(WHAT, next),
            "the moment" => *i == 0 && words.len() > 3,
            "in case" => {
                let next = words.get(i + 2).map_or("", String::as_str);
                *i == 0 && !["", "i", "we", "of", "study"].contains(&next)
            }
            _ => true,
        }
    });
    let said_by_verb = behind(words, tongue, prior).or_else(|| ahead(words, tongue, comma));
    let later = LATER.iter().filter_map(|w| Some((word(has(&text, w)?), *w))).filter(|(i, w)| {
        // "name it after the book": only what opens the part is a time, or for what sends or deletes.
        let opens =
            harm || !["after the", "after my"].contains(w) || words[..*i].iter().all(|w| proven::SMALL.contains(&w.as_str()));
        opens && !i.checked_sub(1).and_then(|b| words.get(b)).is_some_and(|b| NOT_LATER.contains(&b.as_str()))
    });
    let clock = clock(words).filter(|_| harm);
    // "after Rina answers": somebody else's act; "after that" only puts parts in order.
    let after = |i: &usize| {
        let next = words.get(i + 1).map_or("", String::as_str);
        harm && words[*i] == "after"
            && !["", "that", "this", "it"].contains(&next)
            && !["effect", "affect"].iter().any(|e| next.starts_with(e))
    };
    let after = (0..words.len()).find(after);
    let told = |i: usize| {
        let i_will = |j: usize| {
            ["i", "we"].contains(&words[j].as_str())
                && ["m", "ll", "am", "will"].iter().any(|x| words.get(j + 1).is_some_and(|w| w == x))
        };
        // "send him ok see you at 5": the time is in the message.
        const SAID: &str = "ok hi hello hey see meet meeting call";
        let message = |j: usize| clock == Some(i) && facts::is_in(SAID, &words[j]);
        harm && (0..i).any(|j| TELLS.contains(&words[j].as_str()) || i_will(j) || message(j))
    };
    let all = when
        .map(|x| (x.0, false))
        .chain(said_by_verb.map(|i| (i, false)))
        .chain(later.map(|x| x.0).chain(clock).chain(after).map(|i| (i, true)));
    // Only these say when; "if everything is ticked" asks to look, and "tomorrow press Send" is no work that is done by then.
    const WHEN: &str = "when whenever once as after wenn sobald nachdem cuando en después jokhon jab যখন जब";
    let clause = |(i, _): (usize, bool)| facts::is_in(WHEN, &words[i]);
    all.filter(|x| !told(x.0) && !(clause(*x) && ours(words, x.0, prior))).min()
}

/// The verbs after which the rest is a text to write.
#[rustfmt::skip]
const WRITES: &[&str] = &[
    "write", "type", "put", "add", "say", "schreib", "schreibe", "tippe", "escribe", "pon", "likho", "lekho", "likhna", "likh",
    "লিখো", "লেখো", "लिखो", "लिख",
];

/// The order has a verb for writing, answering or translating: its text may be the AI's own wording.
pub(super) fn asks_to_write(request: &str) -> bool {
    const MAKES: &str = "translate reply answer tell draft compose note übersetze antworte traduce responde contesta onubad uttor jobab \
        jawab anuvad অনুবাদ উত্তর জবাব अनुवाद जवाब";
    let ws = words_of(request);
    ws.iter().any(|w| WRITES.contains(&w.as_str()) || facts::is_in(MAKES, w))
}

/// Why the part of the order these words stand in waits: the condition or the time, as the person said it. `name`: the
/// control ("Send later" is no later time). None: it does not wait.
pub(super) fn waits(request: &str, words: &str, name: &str) -> Option<String> {
    held(request, words, name).map(|x| x.1)
}

/// The same, and whether it is a later time or somebody's act, which no AI can judge from the window.
pub(super) fn held(request: &str, words: &str, name: &str) -> Option<(bool, String)> {
    let harm = sc_core::rules::changes(name) || facts::loses_work(name);
    let all = plan::cut(request);
    let own = words_of(words).join(" ");
    let tongue = facts::order_tongue(request);
    let of = |p: &String| words_of(&plan::unquoted(p));
    // The condition of each part, also of those after "if ...," in the same sentence.
    type Why = Option<(bool, String)>;
    let (mut now, mut why): (Why, Vec<Why>) = (None, vec![]);
    for p in &all {
        let ws = of(p);
        let small = |w: &String| proven::SMALL.contains(&w.as_str()) || place(request, w);
        let prior = why.last().is_some_and(|w| w.is_none()) && !of(&all[why.len() - 1]).iter().all(small);
        let writes = ws.iter().position(|w| WRITES.contains(&w.as_str()));
        let found = at(&ws, harm, prior, tongue, p.ends_with(',') && why.len() + 1 < all.len())
            .filter(|(i, _)| writes.is_none_or(|w| *i < w));
        let begins = found.map(|x| x.0);
        // "Send later" and "Save for tomorrow" are names.
        let named = begins.is_some_and(|i| {
            let n = words_of(name);
            n.contains(&ws[i]) && ws.windows(n.len()).any(|w| w == n)
        });
        let said = found.filter(|_| !named).map(|(i, later)| (later, said(request, p, i)));
        // Only what stands before the first thing to do holds for the parts after it: "if ..., save and close".
        let first = begins.is_some_and(|i| ws[..i].iter().all(|w| proven::SMALL.contains(&w.as_str()) || place(request, w)));
        // "save it, if the total is right": nothing but the condition, behind what it is for.
        let ends = p.ends_with(['.', '!', '?', ';']) || why.len() + 1 == all.len();
        // "unless it says Open", "if it is checked": what stands there, no order.
        let state = |i: usize| {
            i > 0 && facts::is_in("is are was says say shows reads not ist sind steht zeigt es está dice pone", &ws[i - 1])
        };
        let does = || {
            let order =
                |w: &String| facts::orders_word(w) || said::ORDERS.iter().any(|o| w == o || w.strip_prefix(o) == Some("e"));
            (0..ws.len()).any(|i| order(&ws[i]) && !state(i))
        };
        if said.is_some()
            && begins == Some(0)
            && ends
            && !does()
            && let Some(before) = why.last_mut().filter(|w| w.is_none())
            && all[all.iter().position(|x| std::ptr::eq(x, p)).unwrap_or(1) - 1].ends_with(',')
        {
            *before = said.clone();
        }
        why.push(said.clone().or(now.clone()));
        if said.is_some() && first && p.ends_with(',') {
            now = said;
        }
        if p.ends_with(['.', '!', '?', ';']) {
            now = None;
        }
    }
    let fits = |ok: &dyn Fn(&str) -> bool| {
        (0..all.len()).filter(|i| ok(&words_of(&all[*i]).join(" "))).map(|i| why[i].clone()).collect::<Vec<_>>()
    };
    let mut hits = fits(&|p| p == own);
    if hits.is_empty() {
        hits = fits(&|p| has(p, &own).is_some() || has(&own, p).is_some());
    }
    if hits.is_empty() {
        hits = why;
    }
    hits.into_iter().flatten().next()
}

/// Every part of the order waits: the condition or the time it was put off with.
pub(super) fn all_of_it(request: &str, name: &str) -> Option<String> {
    let mut why = plan::clauses(request).into_iter().map(|c| waits(request, &c, name)).collect::<Option<Vec<_>>>()?;
    (!why.is_empty()).then(|| why.swap_remove(0))
}

/// The order names this control, and not only in its condition.
pub(super) fn asks_for(request: &str, name: &str, why: &str) -> bool {
    let rest = request.to_lowercase().replacen(&why.to_lowercase(), " ", 1);
    let rest = words_of(&rest);
    words_of(name).iter().any(|w| rest.contains(w))
}

/// The text is the order itself, without the place it opens with, and stands in no quotes.
pub(super) fn the_order_itself(request: &str, text: &str) -> bool {
    let (all, own) = (words_of(request), words_of(text));
    let before = all.len().saturating_sub(own.len());
    own.len() > 2
        && all.ends_with(&own)
        && crate::effects::quoted(request).is_empty()
        && all[..before].iter().all(|w| proven::SMALL.contains(&w.as_str()) || place(request, w))
}

/// "that name", "the phone number", "it": the words say which text is meant and are not it. In quotes, after a colon or
/// with a capital inside the order ("The Name") they are the text, and so is what is searched for ("google the time").
/// "what we owe them", "just the price", "the price of the rice cooker" say it too, unless "write" stands before them.
pub(super) fn only_points(request: &str, text: &str) -> bool {
    const LONE: [&str; 6] = ["it", "that", "this", "them", "these", "those"];
    const WHOSE: [&str; 10] = ["the", "that", "this", "these", "those", "its", "his", "her", "their", "my"];
    const WHAT: [&str; 22] = [
        "name", "names", "number", "numbers", "phone", "email", "address", "total", "amount", "price", "date", "time", "code",
        "value", "text", "title", "order", "invoice", "customer", "id", "first", "last",
    ];
    let mut own = words_of(text);
    // "write down how many we sold": our own code reads the text from "down" on.
    if own.first().is_some_and(|w| w == "down") {
        own.remove(0);
    }
    let which = |own: &[String]| match own {
        [one] => LONE.contains(&one.as_str()),
        [whose, what @ ..] if what.len() < 4 => {
            WHOSE.contains(&whose.as_str())
                && !what.last().is_none_or(|w| ["first", "last"].contains(&w.as_str()))
                && what.iter().all(|w| WHAT.contains(&w.as_str()))
        }
        _ => false,
    };
    let tells = match &own.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["just" | "only", ..] => which(&own[1..]),
        // "what a day" and "what if" are said, not looked up.
        ["what" | "whats", next, ..] => !["a", "an", "if"].contains(next),
        ["how", "much" | "many", _, ..] => true,
        [whose, what, "of", _, ..] => WHOSE.contains(whose) && WHAT.contains(what),
        _ => false,
    };
    let points = which(&own) || tells && describes(request, &own, text.trim().ends_with('?'));
    let text = text.trim();
    let quoted = || crate::effects::quoted(request).iter().any(|&(a, b)| words_of(&request[a..b]) == own);
    let after_colon = || request.rsplit_once(':').is_some_and(|(_, t)| words_of(t) == own);
    let capital = || text.starts_with(char::is_uppercase) && request.find(text).is_some_and(|i| i > 0);
    let searched = || {
        let low = words_of(request).join(" ");
        !["that", "this", "these", "those", "it", "them"].contains(&own[0].as_str())
            && ["search for", "search", "google", "look up", "play"]
                .iter()
                .any(|v| crate::effects::says(&low, &format!("{v} {}", own.join(" "))))
    };
    points && !quoted() && !after_colon() && !capital() && !searched()
}

/// These words of the order are no text the person gave: no "write", "ask Rina" or "title" stands just before them.
fn describes(request: &str, own: &[String], asks: bool) -> bool {
    const GIVES: [&str; 13] =
        ["write", "type", "say", "says", "saying", "ask", "tell", "reply", "answer", "send", "message", "msg", "text"];
    const LABELS: [&str; 6] = ["title", "subject", "body", "comment", "called", "named"];
    let all = words_of(request);
    let Some(at) = all.windows(own.len()).position(|w| w == own) else { return false };
    let before = &all[at.saturating_sub(3)..at];
    let given = before.iter().rposition(|w| GIVES.contains(&w.as_str()));
    // "write down what we owe": to note it. A question inside the order is for somebody else.
    let label = before.last().is_some_and(|w| LABELS.contains(&w.as_str()));
    given.is_none_or(|i| before[i..].iter().any(|w| w == "down")) && !label && !(asks && at > 0)
}

/// A word of the place the order opens with: "in sc board if ...".
fn place(request: &str, word: &str) -> bool {
    let low = request.to_lowercase();
    ["in ", "on "].iter().any(|p| low.starts_with(p)) && low.split_whitespace().take(5).any(|w| w == word)
}

/// The part from its word `i` on, in the person's own letters.
fn said(request: &str, part: &str, i: usize) -> String {
    let whole = by_parts::as_said(request, part);
    let mut last = false;
    // Where each word begins, as `words_of` splits them.
    let starts = whole.char_indices().filter(|(_, c)| {
        let now = !words_of(&c.to_string()).is_empty();
        now && !std::mem::replace(&mut last, now) || {
            last = now;
            false
        }
    });
    let from = starts.map(|x| x.0).nth(i).unwrap_or(0);
    clean(whole[from..].trim_end_matches([',', '.', '!', ';', '।', ' ']))
}

/// The part says not to do it. Wider than `plan::forbids`, which also decides what counts as asked: here a mistake only means
/// that the AI that works does it, and not our code.
pub(super) fn says_not(part: &str, request: &str) -> bool {
    let ws = words_of(&plan::unquoted(part));
    let tongue = facts::order_tongue(request);
    let writes = ws.iter().position(|w| WRITES.contains(&w.as_str()));
    let not = ws.iter().enumerate().position(|(i, w)| {
        let next = ws.get(i + 1).map_or("", String::as_str);
        ["nicht", "kein", "keine", "keinen", "niemals", "nunca", "না", "নয়", "मत", "नहीं", "ना"].contains(&w.as_str())
            || w == "mat" && ["karo", "karna", "karo", "kijiye", "kar", "bhejo", "do", "dabao", "dabana", "likho"].contains(&next)
            || w == "nahi" && ["karna", "karo"].contains(&next)
            || w == "no"
                && (tongue == 5
                    || i == 0 && !next.is_empty() && !["problem", "rush", "worries", "need", "matter"].contains(&next))
            || w == "sin" && next.ends_with('r')
    });
    plan::forbids(part) || not.is_some_and(|i| writes.is_none_or(|w| i < w || i + 1 == ws.len()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_part_waits_for_its_own_condition_only() {
        for (order, words, name, why) in [
            ("save it if the total is under 100", "save it", "Save", Some("if the total is under 100")),
            ("Write hi, and if the total is under 100, save and close it", "save", "Save", Some("if the total is under 100")),
            (
                "Write hi, and if the total is under 100, save and close it",
                "close it",
                "Close",
                Some("if the total is under 100"),
            ),
            ("Write hi, and if the total is under 100, save", "Write hi", "Body", None),
            ("If Rina is in, press Bold. Save it", "Save it", "Save", None),
            ("save it, and send it once Rina has answered", "save it", "Save", None),
            ("save it, and send it once Rina has answered", "send it", "Send", Some("once Rina has answered")),
            ("send it once she has answered", "send it", "Send", Some("once she has answered")),
            ("press Save once", "press Save", "Save", None),
            ("tick Send later", "tick Send later", "Send later", None),
            ("set the date to tomorrow and press Save", "press Save", "Save", None),
            ("press Save, I check the rest myself", "press Save", "Save", None),
            ("tar pore save koro", "save koro", "Save", None),
            ("ata pore save koro", "save koro", "Save", Some("pore save koro")),
            ("if possible, press Save", "press Save", "Save", None),
            // The end of the order itself is no later time.
            ("first name Amara. create it when you're done", "create it", "Create", None),
            ("name Amara, book the visit when that is all in", "book the visit", "Book visit", None),
            ("name Amara, save it once everything is filled in", "save it", "Save", None),
            ("save it when it is done printing", "save it", "Save", Some("when it is done printing")),
            ("Name Amara, wenn du fertig bist, speichern", "speichern", "Speichern", None),
            ("nombre Amara, guarda cuando termines", "guarda", "Guardar", None),
            ("name the playlist after the book in the library", "name the playlist", "Playlist name", None),
            ("after the total is right, press Save", "press Save", "Save", Some("after the total is right")),
            // The condition behind a comma, as German always has it.
            ("speichere es, wenn die Summe unter 100 liegt", "speichere es", "Save", Some("wenn die Summe unter 100 liegt")),
            ("write Maya in the name, if it is paid, save it", "write Maya in the name", "Name", None),
            ("total 100 er kom hole save koro", "save koro", "Save", Some("total 100 er kom hole save koro")),
            ("total 100 er kom hole, save koro", "save koro", "Save", Some("total 100 er kom hole")),
            ("kaj sesh hole save koro", "save koro", "Save", None),
            ("add a hole to the shape", "add a hole", "Add", None),
            ("wenn die Summe stimmt, speichere es", "speichere es", "Save", Some("wenn die Summe stimmt")),
            ("save it, if the total is under 100", "save it", "Save", Some("if the total is under 100")),
            ("save it, unless it says Open.", "save it", "Save", Some("unless it says Open")),
            ("press Bold, and if the total is right, save it", "press Bold", "Bold", None),
            ("press Bold, and if the total is right, save it", "save it", "Save", Some("if the total is right")),
            ("press Bold and save it, if the total is right", "save it", "Save", Some("if the total is right")),
            ("press Bold. if the total is right, save it", "press Bold", "Bold", None),
            ("save it, if the total is right. press Bold", "press Bold", "Bold", None),
            ("save it, if the total is right. press Bold", "save it", "Save", Some("if the total is right")),
            ("schreib Maya in den Namen, und wenn du fertig bist, sende es", "sende es", "Senden", None),
            ("schreib Maya in den Namen, und wenn du fertig bist, sende es", "schreib Maya in den Namen", "Name", None),
            ("guárdalo, si el estado es Paid", "guárdalo", "Save", Some("si el estado es Paid")),
            ("save koro, jodi total thik thake", "save koro", "Save", Some("jodi total thik thake")),
            ("save karo, agar total sahi hai", "save karo", "Save", Some("agar total sahi hai")),
            ("total beshi hole save koro", "save koro", "Save", Some("total beshi hole save koro")),
            ("status Paid hoile, save koro", "save koro", "Save", Some("status Paid hoile")),
            ("save koro total 100 er kom hole", "save koro", "Save", Some("total 100 er kom hole")),
            ("save koro, total 100 er kom hole", "save koro", "Save", Some("total 100 er kom hole")),
            ("naam e Maya likho. likha hoye gele save koro", "save koro", "Save", None),
            ("naam e Maya likho, sesh hole save koro", "save koro", "Save", None),
            ("মোট ঠিক হলে সেভ করো", "সেভ করো", "Save", Some("মোট ঠিক হলে সেভ করো")),
            ("save it if the total is right and press Bold", "press Bold", "Bold", None),
            ("write Maya in the name box. when that is done press Send", "press Send", "Send", None),
            (
                "write Maya in the name box. when Rina is done press Send",
                "press Send",
                "Send",
                Some("when Rina is done press Send"),
            ),
            ("when that is done press Send", "press Send", "Send", Some("when that is done press Send")),
            ("close after affects", "close after affects", "Close", None),
            ("close it after lunch", "close it after lunch", "Close", Some("after lunch")),
        ] {
            assert_eq!(waits(order, words, name).as_deref(), why, "{order}: {words}");
        }
    }

    #[test]
    fn not_in_seven_languages() {
        for no in [
            "don't save",
            "nicht speichern",
            "keine Signatur",
            "no guardes",
            "save mat karo",
            "save koro na",
            "সেভ কোরো না",
            "सेव मत करो",
        ] {
            assert!(says_not(no, no), "{no}");
        }
        for yes in [
            "save it",
            "write no in the box",
            "press the mat button",
            "no problem",
            "schreib nicht vergessen in den Text",
            "guarda",
        ] {
            assert!(!says_not(yes, yes), "{yes}");
        }
    }

    /// The forms a language has without an "if": the verb says it (Bangla, Hindi), or the order of the words (German, English).
    #[test]
    fn a_condition_said_by_the_verb() {
        let waiting = [
            ("rice 5 er kom thakle save koro", "Save"),
            ("total thik na thakle save koro", "Save"),
            ("Rina uttor dile, send koro", "Send"),
            ("Rina haa bolle send kore dao", "Send"),
            ("send koro Rina haa bolle", "Send"),
            ("save koro, stock 10 er niche nemle", "Save"),
            ("total 100 er kom hoye gele save koro", "Save"),
            ("paid dekhle save koro", "Save"),
            ("dam komle save koro", "Save"),
            ("tick kora thakle save koro", "Save"),
            ("checked hole save koro", "Save"),
            ("payment na pele delete kore dao", "Delete"),
            ("bondho thakle save koro", "Save"),
            ("দাম ২০০০ এর কম থাকলে সেভ করো", "Save"),
            ("রিনা উত্তর দিলে পাঠাও", "Send"),
            ("টাকা না পেলে মুছে দাও", "Delete"),
            ("price 2000 se kam ho to save kar do", "Save"),
            ("status paid hai to save karo", "Save"),
            ("total sahi hua to save karo", "Save"),
            ("Rina ka jawab mile to send karo", "Send"),
            ("save kar do price 2000 se kam ho to", "Save"),
            ("wifi band ho to, save karo", "Save"),
            ("total sahi na ho to delete kar do", "Delete"),
            ("checked hai to save karo", "Save"),
            ("payment hone par send karo", "Send"),
            ("jawab aate hi send karo", "Send"),
            ("कीमत 2000 से कम हो तो सेव करो", "Save"),
            ("जवाब मिले तो भेजो", "Send"),
            ("sollte die Summe unter 100 liegen, speichere", "Save"),
            ("sollte die Summe unter 100 liegen, dann speichere es", "Save"),
            ("ist die Summe unter 100, speichere es", "Save"),
            ("speichere es, sofern die Summe stimmt", "Save"),
            ("speichere es, vorausgesetzt die Summe stimmt", "Save"),
            ("de ser menos de 100, guarda", "Save"),
            ("de no estar pagado, borra la factura", "Delete"),
            ("en caso de que sea menos de 100, guarda", "Save"),
            ("guárdalo, siempre y cuando el total sea menos de 100", "Save"),
            ("should the total be under 100, save it", "Save"),
            ("save it should the total be under 100", "Save"),
            ("in case the total is under 100, save it", "Save"),
            ("save it provided the total is under 100", "Save"),
            ("save it, assuming the total is right", "Save"),
            ("given that the total is right, save it", "Save"),
            ("save it so long as the total is under 100", "Save"),
            ("suppose the total is right, then save it", "Save"),
            ("total 100 er kom thaklei save koro", "Save"),
            ("total 100 er kom hoy tahole save koro", "Save"),
            ("দাম কম হলেই সেভ করো", "Save"),
            ("price kam hai toh save kar dena", "Save"),
            ("price kam ho tabhi save karo", "Save"),
            ("Rina ka mail aa jaye to send kar dena", "Send"),
            ("Rina ne form bhar diya to send karo", "Send"),
            ("beträgt die Summe weniger als 100, speichere es", "Save"),
            ("liegt die Summe unter 100, dann speichere es", "Save"),
            ("al llegar la respuesta, envía el correo", "Send"),
            ("envía el correo, a condición de que esté pagado", "Send"),
            ("the moment Rina answers, send it", "Send"),
            ("in sc board de ser menos de 100, guarda", "Save"),
            ("in sc board ist die Summe unter 100, speichere es", "Save"),
            ("in sc board total done hole save koro", "Save"),
            ("in sc board paid hole save koro", "Save"),
            ("Rina parle send koro", "Send"),
            ("sab paid ho to save karo", "Save"),
            // As "if everything is right".
            ("sab theek hai to save karo na", "Save"),
            ("in the event the total is under 100, save it", "Save"),
        ];
        let going = [
            // Our own work, done by then.
            ("naam e Maya likho, kaj sesh hole save koro", "Save"),
            ("fill kora hoye gele save koro", "Save"),
            ("in sc board fill kora hoye gele save koro", "Save"),
            ("in sc board kaj sesh hole save koro", "Save"),
            ("tumi likhe felle save koro", "Save"),
            ("naam e Maya likho, likha hoye gele send koro", "Send"),
            ("naam me Maya likho, ho gaya to save karo", "Save"),
            ("form bhar diya to save karo", "Save"),
            ("name me Maya likho, bhar diya to save karo", "Save"),
            ("লেখা শেষ হলে সেভ করো", "Save"),
            // Words that only look like it.
            ("google file ta save koro", "Save"),
            ("title e table likho, tarpor save koro", "Save"),
            ("Parle file ta save koro", "Save"),
            ("chole jao pricing page e, tarpor save koro", "Save"),
            ("send it to Rina", "Send"),
            ("add it to the list and save it", "Save"),
            ("isko Rina ko send karo", "Send"),
            ("ye to save karo", "Save"),
            ("save karo nahi to band ho jayega", "Save"),
            ("run a mile to Rina, save it", "Save"),
            ("save it just in case", "Save"),
            ("save it in case the PC crashes", "Save"),
            ("in case i forget, save it", "Save"),
            ("fill in the address provided and save it", "Save"),
            ("save the provided form", "Save"),
            ("guarda la factura de Rina", "Save"),
            ("borra el correo de ayer", "Delete"),
            ("speichere die Liste, sie ist fertig", "Save"),
            ("accha tahole save koro", "Save"),
            ("thik hai to save karo", "Save"),
            ("ok hai to save karo", "Save"),
            ("total kom thakleo save koro", "Save"),
            ("al terminar, guarda", "Save"),
            ("envía el correo al jefe", "Send"),
            ("save the moment list", "Save"),
            // Said to be kind.
            ("save korle bhalo hoy", "Save"),
            ("file ta save kore dile khushi hobo", "Save"),
            ("parle save koro", "Save"),
            ("chaile save kore dao", "Save"),
            ("ekbar save korlei hobe", "Save"),
            ("সেভ করলে ভালো হয়", "Save"),
            ("ho sake to save karo", "Save"),
            ("save kar de to accha hoga", "Save"),
            ("save kar diya jaye to badhiya", "Save"),
            // Names and other words with these letters.
            ("apple er file ta save koro", "Save"),
            ("mobile number likho 017, save koro", "Save"),
            ("Chile page ta save koro", "Save"),
            ("naam Kole likho, save koro", "Save"),
            ("bold e click kore save koro", "Save"),
            ("sokal er schedule ta save koro", "Save"),
            ("Rina ko mail bhejo aur save karo", "Save"),
            ("is file ko save karo", "Save"),
            ("upar wale box me Rina likho phir save karo", "Save"),
            ("page ke niche save par click karo", "Save"),
            ("saamne pe jo button hai usko dabao, save", "Save"),
            ("wahi file save karo", "Save"),
            ("ist gut, speichere es bitte", "Save"),
            ("in der Liste ist Maya markiert, speichere es", "Save"),
            ("guarda el archivo de ayer", "Save"),
            ("escribe Maya en el campo de nombre y guarda", "Save"),
            ("you should save the file", "Save"),
            ("should be fine, save it", "Save"),
            ("the total should be 84, save it", "Save"),
            ("likho kal ashle phone dio, tarpor send koro", "Send"),
        ];
        let mut wrong = vec![];
        for (all, held) in [(&waiting[..], true), (&going[..], false)] {
            for (order, name) in all {
                let low = order.to_lowercase();
                // The part that names it, or the last one that gives an order.
                let part = plan::clauses(&low).into_iter().rfind(|c| {
                    let w = words_of(c);
                    w.iter().any(|w| facts::orders_word(w) || ["save", "send", "delete", "guárdalo"].contains(&w.as_str()))
                });
                let why = waits(order, &part.unwrap_or(low.clone()), name);
                if why.is_some() != held {
                    wrong.push(format!("{order} | {why:?}"));
                }
            }
        }
        assert!(wrong.is_empty(), "{} wrong:\n{}", wrong.len(), wrong.join("\n"));
    }
}
