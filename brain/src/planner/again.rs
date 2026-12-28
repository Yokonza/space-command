//! The last tasks, for orders that refer back to them: "do the same on Instagram" after "open Discord and message N1E6
//! happy new year", "the same to Rafi", "tell him also ...", "again" after a restart, "what did I ask you before". The new
//! order is written from the old one's own words, with no AI, and then runs as if the person had said it.

use super::messages::Message;
use super::*;
use sc_core::pc::Known;
use sc_core::text::{after, before, find};
use std::ops::Range;

const SITES: &str = include_str!("../../../core/src/pc/sites.txt");
/// How many tasks are kept.
const KEEP: usize = 20;

/// How an order ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ended {
    Done,
    /// It may have gone through: nobody saw it.
    Unsure,
    Not,
}

/// One order of the person: their own words and how it ended, never what was read or answered.
#[derive(Debug, Clone, PartialEq)]
pub struct Past {
    /// Empty: an order whose words are not kept, so "again" is not about the one before it.
    pub asked: String,
    pub ended: Ended,
}

/// What words that refer back come to.
#[derive(Debug, PartialEq)]
pub(super) enum Back {
    /// The order they mean, whole.
    Order(String),
    /// Answered from the list.
    Say(String),
}

impl History {
    /// The person's orders as the history file has them now, oldest first, given before each request: what is deleted there
    /// is forgotten here. "Do the same on Instagram" is kept as the whole order it stood for.
    pub fn recall(&mut self, all: impl IntoIterator<Item = Past>) {
        let known = known_names();
        self.tasks.clear();
        for mut p in all {
            if asks_back(&p.asked) {
                continue;
            }
            if !kept(&p.asked) {
                p.asked.clear();
            } else if let Some(Back::Order(o)) = back(&p.asked, &self.tasks, &known, false) {
                p.asked = o;
            }
            self.tasks.push_back(p);
            if self.tasks.len() > KEEP {
                self.tasks.pop_front();
            }
        }
    }

    /// The last tasks in a few lines for the AI, only when the words refer back and it has no earlier turns to read.
    pub(super) fn before(&self, request: &str) -> Vec<Msg> {
        const BACK: [&str; 13] = [
            "same", "again", "before", "earlier", "last", "him", "her", "them", "also", "too", "previous", "that one", "continue",
        ];
        let low = crate::settings::norm(&request.to_lowercase());
        if self.tasks.is_empty() || !self.turns.is_empty() || !BACK.iter().any(|w| crate::settings::has_in(&low, w)) {
            return vec![];
        }
        let lines: Vec<String> = self
            .tasks
            .iter()
            .rev()
            .filter(|t| !t.asked.is_empty())
            .take(5)
            .map(|t| format!("- {}", short(&t.asked, 200)))
            .collect();
        vec![
            Msg::User(vec![Part::Text(format!("My earlier requests, newest first:\n{}", lines.join("\n")))]),
            Msg::Assistant { text: "Okay.".into(), calls: vec![], raw: None },
        ]
    }
}

fn short(s: &str, n: usize) -> String {
    match s.chars().count() > n {
        true => format!("{}...", s.chars().take(n).collect::<String>().trim_end()),
        false => s.into(),
    }
}

/// The words may be remembered: no password, code or card, nothing of the person's notes, clipboard or files, no private
/// window, and nothing whose text History cut out ("run X with your text").
fn kept(asked: &str) -> bool {
    const PRIVATE: [&str; 5] = ["incognito", "inprivate", "private window", "private tab", "privately"];
    let low = crate::settings::norm(&asked.to_lowercase());
    !(crate::tools::names_private(asked)
        || facts::names_secret(asked)
        || PRIVATE.iter().any(|w| crate::settings::has_in(&low, w))
        || low.ends_with(" with your text ")
        || low.ends_with(" for this task your text "))
}

/// The order just before may have been sent, and these words send it once more.
pub(super) fn twice(request: &str, tasks: &VecDeque<Past>) -> bool {
    const AGAIN: [&str; 8] =
        ["again", "do it again", "do that again", "try again", "repeat that", "repeat it", "send it again", "do the same"];
    let bare = |s: &str| {
        let s = s.trim().trim_end_matches(['.', '!']).to_lowercase();
        s.strip_suffix(" please").unwrap_or(&s).trim_end_matches(',').to_string()
    };
    let r = bare(request);
    let sends = |t: &str| {
        let sent = |e: &Effect| matches!(e, Effect::Result { verb } if ["send", "submit", "post"].contains(&verb.as_str()));
        person(t).is_some() || crate::effects::asked(t).iter().any(sent)
    };
    tasks.back().is_some_and(|t| {
        t.ended == Ended::Unsure && !t.asked.is_empty() && (AGAIN.contains(&r.as_str()) || r == bare(&t.asked)) && sends(&t.asked)
    })
}

/// The tasks, and at their end the running conversation's last order: "the same" is about it while the conversation lasts,
/// also when History keeps none, or only the answer "Mia Khan" for it. A question about the list never tells it.
pub(super) fn with_now(request: &str, tasks: &VecDeque<Past>, now: Option<&(String, Instant)>) -> VecDeque<Past> {
    let mut all = tasks.clone();
    if let Some((w, _)) = now.filter(|w| w.1.elapsed() < History::QUIET && !asks_back(request)) {
        all.push_back(Past { asked: w.clone(), ended: Ended::Not });
    }
    all
}

/// "what did I ask you before", "what was my last request".
fn asks_back(request: &str) -> bool {
    let w = request.trim().trim_end_matches(['.', '!', '?']).to_lowercase();
    let w = w.strip_prefix("and ").unwrap_or(&w);
    if ["why did you do that", "why did you do this", "warum hast du das gemacht", "eta keno korle"].contains(&w) {
        return true;
    }
    let asks = ["what did i ask", "what did i tell you to do", "what have i asked", "what was the last thing i asked"];
    let last = ["what was my last ", "what was my previous ", "what were my last "];
    let thing = ["request", "order", "task", "question", "message to you"];
    asks.iter().any(|a| w.strip_prefix(a).is_some_and(|x| x.split_whitespace().count() <= 5))
        || last.iter().any(|a| w.strip_prefix(a).is_some_and(|x| thing.iter().any(|t| x.starts_with(t))))
}

/// A program on this PC or a site by exactly this name.
fn is_place(name: &str, known: &Known) -> bool {
    let site = SITES.lines().filter(|l| !l.starts_with('#')).filter_map(|l| l.split(" = ").next());
    site.chain(known.programs.iter().map(String::as_str)).any(|n| n.eq_ignore_ascii_case(name))
}

/// Each word of `s` with where it stands, without the marks around it.
fn spans(s: &str) -> Vec<(Range<usize>, &str)> {
    let mut out = vec![];
    let mut at = 0;
    for w in s.split_whitespace() {
        let from = at + s[at..].find(w).unwrap_or(0);
        at = from + w.len();
        let bare = w.trim_matches(|c: char| !c.is_alphanumeric());
        if let Some(i) = w.find(bare).filter(|_| !bare.is_empty()) {
            out.push((from + i..from + i + bare.len(), bare));
        }
    }
    out
}

const NOW: &str = "Say \"press Enter\" to send what is open now.";

/// A message that stands written in its chat and was held for a condition: "send it" sends it from there.
#[derive(Debug, Clone)]
pub(super) struct Held {
    pub(super) order: String,
    pub(super) window: u64,
    pub(super) place: (String, Option<String>),
    pub(super) message: Message,
    /// Her row and her chat as it was, when nothing but the name over it says whose it is.
    pub(super) chat: Option<(messages::Row, messages::Before)>,
    /// It went off already, with this text.
    pub(super) off: Option<String>,
    pub(super) at: Instant,
}

/// A text the AI wrote and left unsent in a chat that does not say whose it is: "send it" asks whom it is for.
#[derive(Clone)]
pub(super) struct Unsent {
    pub(super) order: String,
    pub(super) text: String,
    /// The window as it was then.
    pub(super) then: Option<Arc<Screen>>,
    pub(super) at: Instant,
    /// The question is open since then.
    pub(super) asked: Option<Instant>,
}

impl std::fmt::Debug for Unsent {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Unsent").field("order", &self.order).finish_non_exhaustive()
    }
}

/// "Which one: Mia Khan or Mia Rahman?": what waits for the answer. A name read from the screen stays a name here, and never
/// becomes part of an order.
#[derive(Debug)]
pub(super) struct Who {
    /// The person's own order.
    order: String,
    /// The window it was asked about, and what was in it.
    window: u64,
    place: (String, Option<String>),
    message: Message,
    /// Asked about after this one.
    rest: Vec<Message>,
    /// Those the question named, and whether there are more.
    names: Vec<String>,
    more: bool,
    /// The message stands written already, and this is about it.
    left: Option<Box<Unsent>>,
    at: Instant,
}

/// What the next words mean for our question.
#[derive(Debug)]
pub(super) enum Chose {
    /// It goes to this one.
    One(Box<Who>, String),
    /// Several still fit: asked again.
    Again(String),
}

impl Who {
    const OPEN: Duration = Duration::from_secs(120);

    fn question(&self) -> String {
        let all: Vec<String> = self.names.iter().map(|n| clean(n)).collect();
        let which = match all.as_slice() {
            [rest @ .., last] if !rest.is_empty() => format!("Which one: {} or {last}?", rest.join(", ")),
            _ => "Which one?".into(),
        };
        let later: Vec<String> = self.rest.iter().map(|m| clean(&m.to)).collect();
        let later = if later.is_empty() { String::new() } else { format!("I ask about {} after this. ", later.join(" and ")) };
        let more = if self.more { "There are more than these five. " } else { "" };
        format!("{later}{more}{which}")
    }

    /// "Mia Khan", "the Khan one", "the second", "der erste": which of them. Empty: these are other words.
    fn fits(&self, words: &str) -> Vec<String> {
        const AROUND: &str = "the one i mean meant named called it is its it's to send for please thanks der die das den dem ich meine an bitte \
            jon ta ti ke amar হলো জন টা কে আমি el la los para a por favor";
        let w = facts::words_of(words);
        let whole = |n: &&String| facts::words_of(n) == w;
        if let Some(one) = self.names.iter().find(whole) {
            return vec![one.clone()];
        }
        let has = |n: &str, x: &str| facts::words_of(n).iter().any(|y| y == x);
        let at = twins::place(&w, self.names.len(), true);
        // "the last one" is no "Mia One".
        let names = |x: &str| self.names.iter().any(|n| has(n, x)) && !(at.is_some() && facts::is_in(AROUND, x));
        let (named, rest): (Vec<&String>, Vec<&String>) = w.iter().partition(|x| names(x));
        let other =
            |x: &&&String| !facts::is_in(AROUND, x) && twins::place(std::slice::from_ref(**x), self.names.len(), true).is_none();
        if rest.iter().any(|x| other(&x)) {
            return vec![];
        }
        match at {
            _ if !named.is_empty() => self.names.iter().filter(|n| named.iter().all(|x| has(n, x))).cloned().collect(),
            Some(i) => vec![self.names[i].clone()],
            None => vec![],
        }
    }
}

impl Planner {
    /// Two or more people fit a message (`messages.rs`): it waits here for the person's word, and `rest` after it. Gives the
    /// question. A new one ends the one before.
    pub(super) fn ask_who(
        &self,
        order: &str,
        s: &Screen,
        message: Message,
        rest: Vec<Message>,
        mut names: Vec<String>,
    ) -> String {
        let more = names.len() > 5;
        names.truncate(5);
        let place = messages::place_of(s);
        let who =
            Who { order: order.into(), window: s.window, place, message, rest, names, more, left: None, at: Instant::now() };
        let said = who.question();
        if self.origin == Origin::Person {
            self.history.lock().expect("history").who = Some(who);
        }
        said
    }

    /// The person's words after that question. None: another order, and the question is over.
    pub(super) fn chose(&self, request: &str) -> Option<Chose> {
        let mut who = self.history.lock().expect("history").who.take().filter(|w| w.at.elapsed() < Who::OPEN)?;
        if self.origin != Origin::Person || self.mode != Mode::Act {
            return None;
        }
        match who.fits(request).as_slice() {
            [] => None,
            [one] => Some(Chose::One(Box::new(who), one.clone())),
            fit => {
                (who.names, who.more, who.at) = (fit.to_vec(), false, Instant::now());
                let said = who.question();
                self.history.lock().expect("history").who = Some(who);
                Some(Chose::Again(said))
            }
        }
    }

    /// The window a message waits for is read and comes to the front; the person may be in another one by now. Err(None): it
    /// is gone, or shows another place.
    async fn back_to(&self, run: &mut Running<'_>, window: u64, place: &(String, Option<String>)) -> Result<(), Option<String>> {
        let there = self.hands(Cmd::Read { window: Some(window) }).await.and_then(as_screen).ok();
        let s = there.filter(|s| s.window == window && messages::place_of(s) == *place).ok_or(None)?;
        (run.was, run.bound, run.screen) = (s.controls.clone(), Some(s.window), Some(s));
        let behind =
            matches!(self.hands(Cmd::Windows).await, Ok(Reply::Windows(ws)) if ws.iter().any(|w| w.window == window && !w.front));
        if behind {
            let front = Act::Do(Action::Window(sc_core::step::WindowAction::Front));
            let m = run.sending[0].0.clone();
            if let Err(why) = self.chat_step(run, &m, Target::Nothing, front).await {
                let _ = self.end_task(run).await;
                return Err(Some(why));
            }
            run.own_steps = run.report.did.len();
        }
        Ok(())
    }

    /// "send it" after a message was held. Any other words leave it waiting.
    pub(super) fn sends_held(&self, request: &str) -> Option<Result<Held, String>> {
        const SEND: [&str; 12] = [
            "send it",
            "send",
            "send it off",
            "send the message",
            "send that",
            "schick es ab",
            "schick es",
            "envíalo",
            "envialo",
            "pathao",
            "pathiye dao",
            "পাঠাও",
        ];
        let w: Vec<String> = facts::words_of(request)
            .into_iter()
            .filter(|w| !facts::is_in("ok okay yes please now just already again then go ahead and ja jetzt sí ahora ekhon", w))
            .collect();
        if self.origin != Origin::Person || self.mode != Mode::Act || !SEND.contains(&w.join(" ").as_str()) {
            return None;
        }
        // One that went off is only kept from going twice: later on "send it" means something else.
        let open = |h: &Held| if h.off.is_some() { Who::OPEN } else { Duration::from_secs(3600) };
        let mut h = self.history.lock().expect("history");
        if let Some(left) = h.nobody.as_mut().filter(|n| n.at.elapsed() < Duration::from_secs(3600)) {
            left.asked = Some(Instant::now());
            return Some(Err(format!("Tell me whom it is for and I send it. {NOW}")));
        }
        h.held.take().filter(|h| h.at.elapsed() < open(h)).map(Ok)
    }

    /// The person's answer to "Tell me whom it is for". None: another order, and the question is over.
    pub(super) fn names_whom(&self, request: &str) -> Option<(Box<Unsent>, String)> {
        let left = {
            let mut h = self.history.lock().expect("history");
            let left = h.nobody.as_mut()?;
            left.asked.take().filter(|at| at.elapsed() < Who::OPEN)?;
            let left = left.clone();
            h.who = None;
            left
        };
        let (name, sure) = whom_said(request)?;
        let known = sure || messages::is_known(left.then.as_deref(), &left.order, &name);
        (known && self.origin == Origin::Person && self.mode == Mode::Act).then_some((left, name))
    }

    /// What was left unsent goes to the person now named, or nowhere, and is asked about again.
    pub(super) async fn send_to(&self, mut left: Box<Unsent>, to: Message, on: &mut (dyn FnMut(Update) + Send)) -> Report {
        let order = left.order.clone();
        let mut run = self.running(&order);
        run.sending = vec![(to, messages::End::Open)];
        let gone = "The window of that message is gone, so I sent nothing.";
        run.sending[0].1 = match &left.then {
            None => messages::End::Not(gone.into()),
            Some(then) => match self.back_to(&mut run, then.window, &messages::place_of(then)).await {
                Err(why) => messages::End::Not(why.unwrap_or(gone.into())),
                Ok(()) => self.send_left(&mut run, then, &left.text).await,
            },
        };
        let (message, end) = run.sending[0].clone();
        {
            let mut h = self.history.lock().expect("history");
            match (&left.then, h.who.as_mut()) {
                (Some(s), _) if matches!(end, messages::End::Sent | messages::End::Unseen) => {
                    let (order, window, place) = (order.clone(), s.window, messages::place_of(s));
                    let off = Some(message.text.clone());
                    h.held = Some(Held { order, window, place, message, chat: None, off, at: Instant::now() });
                    h.nobody = None;
                }
                // Two of that name: the answer to "Which one" is about this text.
                (_, Some(who)) => who.left = Some(left),
                _ => {
                    left.asked = Some(Instant::now());
                    h.nobody = Some(left);
                }
            }
        }
        let _ = self.end_task(&mut run).await;
        self.say_sent(&mut run, on);
        run.stage(on, "finished");
        run.report
    }

    /// The held message goes off as it stands in its box now: the person may have changed it. What did not go off waits on,
    /// so that "send it" said again never means another chat, and what did is not sent twice.
    pub(super) async fn send_held(&self, mut held: Held, on: &mut (dyn FnMut(Update) + Send)) -> Report {
        let mut run = self.running(&held.order);
        run.sending = vec![(held.message.clone(), messages::End::Open)];
        let to = clean(&run.sending[0].0.to);
        let gone = match self.back_to(&mut run, held.window, &held.place).await {
            Err(Some(why)) => Some(why),
            Ok(()) if self.send_waiting(&mut run, held.off.as_deref(), held.chat.as_ref()).await => None,
            _ if held.off.is_some() => Some(format!("That message went off to {to} already, so I did not send it again. {NOW}")),
            Err(None) => Some(format!("The window of that message is gone, so I sent nothing. {NOW}")),
            Ok(()) => Some(format!("That message does not stand in {to}'s chat any more, so I sent nothing. {NOW}")),
        };
        if let (None, Some((m, messages::End::Sent | messages::End::Unseen))) = (&gone, run.sending.first()) {
            (held.off, held.at) = (Some(m.text.clone()), Instant::now());
        }
        self.history.lock().expect("history").held = Some(held.clone());
        let _ = self.end_task(&mut run).await;
        if let Some(why) = gone {
            return messages::nothing_sent(run.report, why, on);
        }
        self.say_sent(&mut run, on);
        run.stage(on, "finished");
        run.report
    }

    /// The message goes to the one chosen, in the window it was asked about, or nowhere.
    pub(super) async fn send_chosen(&self, who: Who, name: String, on: &mut (dyn FnMut(Update) + Send)) -> Report {
        if let Some(left) = who.left {
            return self.send_to(left, Message { found: Some(name), chosen: true, ..who.message }, on).await;
        }
        let mut run = self.running(&who.order);
        let typed = format!("message {} {}", who.message.to, who.message.text);
        let first = Message { found: Some(name.clone()), chosen: true, ..who.message };
        run.sending = std::iter::once(first).chain(who.rest).map(|m| (m, messages::End::Open)).collect();
        match self.back_to(&mut run, who.window, &who.place).await {
            Err(None) => {
                return messages::nothing_sent(run.report, "The window I asked about is gone, so I sent nothing.".into(), on);
            }
            Err(Some(why)) => return messages::nothing_sent(run.report, why, on),
            Ok(()) => {}
        }
        let sent = self.messages(&mut run).await;
        // What is seen in the chat tells how it went, as in `whole_task`.
        let _ = self.end_task(&mut run).await;
        if !sent {
            return messages::nothing_sent(
                run.report,
                format!("I could not find {} there, so I sent nothing.", clean(&name)),
                on,
            );
        }
        self.say_sent(&mut run, on);
        // "the same to Ben" is about this one message, in the person's own words.
        self.history.lock().expect("history").last_words =
            follow::repeatable(self.origin, &typed).filter(|_| !typed.contains('"')).map(|w| (w, Instant::now()));
        run.stage(on, "finished");
        run.report
    }
}

/// Whom an answer names when it is nothing else: "Mia", "it is for Mia", "send it to Mia". True: the words around the name
/// say that it is one.
fn whom_said(request: &str) -> Option<(String, bool)> {
    const KIND: &str = "please yes ok okay now just bitte ja jetzt sí ahora";
    const LEADS: [&str; 22] = [
        "send it off to ",
        "send it to ",
        "send that to ",
        "send this to ",
        "send the message to ",
        "send to ",
        "it is for ",
        "it's for ",
        "it’s for ",
        "its for ",
        "this is for ",
        "that is for ",
        "for ",
        "to ",
        "schick es ab an ",
        "schick es an ",
        "es ist für ",
        "für ",
        "envíalo a ",
        "envialo a ",
        "es para ",
        "para ",
    ];
    const TAILS: [&str; 7] = [" ke pathao", " ke pathiye dao", " er jonno", " ke", "কে পাঠাও", "এর জন্য", "কে"];
    // These begin or end other words too.
    const LOOSE: [&str; 2] = ["an ", "a "];
    let mut s = request.trim().trim_end_matches(['.', '!']);
    let kind = |w: &str| facts::is_in(KIND, &w.trim_matches(|c: char| !c.is_alphanumeric()).to_lowercase());
    while let Some((_, rest)) = s.split_once(char::is_whitespace).filter(|x| kind(x.0)) {
        s = rest.trim_start();
    }
    while let Some((rest, _)) = s.rsplit_once(char::is_whitespace).filter(|x| kind(x.1)) {
        s = rest.trim_end().trim_end_matches(',');
    }
    let cut = |all: &[&str]| all.iter().find_map(|l| after(s, l));
    let sure = cut(&LEADS).or_else(|| TAILS.iter().find_map(|t| before(s, t)));
    let name = sure.or_else(|| cut(&LOOSE)).unwrap_or(s).trim();
    let more =
        name.contains([',', ';', ':', '?', '\n']) || name.split_whitespace().any(|w| facts::is_in("and then und dann y", w));
    (!name.is_empty() && !more && name.split_whitespace().count() <= 4).then(|| (name.to_string(), sure.is_some()))
}

/// Where an order names the app or site it is for: "open Discord and ...", "... on Discord".
fn place(asked: &str, known: &Known) -> Option<Range<usize>> {
    const BEFORE: [&str; 9] = ["open", "on", "in", "using", "via", "with", "through", "to", "use"];
    let w = spans(asked);
    (1..w.len()).filter(|&i| BEFORE.contains(&w[i - 1].1.to_lowercase().as_str())).find_map(|i| {
        (1..=3.min(w.len() - i)).rev().map(|n| w[i].0.start..w[i + n - 1].0.end).find(|r| is_place(&asked[r.clone()], known))
    })
}

const SENDS: [&str; 9] = ["message", "text", "dm", "tell", "msg", "email", "mail", "ping", "whatsapp"];
const NOBODY: [&str; 12] = ["me", "us", "him", "her", "them", "it", "the", "a", "an", "my", "this", "that"];

/// Who a message goes to: "message N1E6 happy ...", "send hi to Ann Lee on Discord".
fn person(asked: &str) -> Option<Range<usize>> {
    let w = spans(asked);
    let low: Vec<String> = w.iter().map(|x| x.1.to_lowercase()).collect();
    let name = |i: usize| {
        let big =
            |i: usize| w.get(i).is_some_and(|x| x.1.starts_with(char::is_uppercase) && !x.1.starts_with("I'") && x.1 != "I");
        // "Ann Lee happy": two; "Ann Happy New Year", "Ann Ben is sick": one.
        let does =
            low.get(i + 2).is_some_and(|x| ["is", "was", "has", "had", "will", "can", "said", "wants"].contains(&x.as_str()));
        let two = big(i) && big(i + 1) && !big(i + 2) && !does && asked[w[i].0.end..w[i + 1].0.start].trim().is_empty();
        let first = w.get(i).filter(|_| !NOBODY.contains(&low[i].as_str()))?;
        Some(first.0.start..if two { w[i + 1].0.end } else { first.0.end })
    };
    let verb = (0..w.len()).find(|&i| {
        SENDS.contains(&low[i].as_str())
            && (i == 0 || !["the", "a", "my", "this", "that", "new", "send"].contains(&low[i - 1].as_str()))
    });
    if let Some(v) = verb {
        return name(v + 1 + usize::from(low.get(v + 1).is_some_and(|x| x == "to")));
    }
    let send = low.iter().position(|x| ["send", "say", "write"].contains(&x.as_str()))?;
    let to = (send..w.len()).rev().find(|&i| low[i] == "to")?;
    name(to + 1)
}

/// The person of an order that is for one only: with a second one in it, a changed order would reach them again.
fn only_person(asked: &str) -> Option<Range<usize>> {
    let who = person(asked)?;
    let w = spans(asked);
    let sends = |x: &str| SENDS.contains(&x) || ["send", "say", "write"].contains(&x);
    let low = |i: usize| w.get(i).map_or(String::new(), |x| x.1.to_lowercase());
    let big = |i: usize| w.get(i).is_some_and(|x| x.1.starts_with(char::is_uppercase));
    let first = (0..w.len()).find(|&i| sends(&low(i)))?;
    let next = w.iter().position(|x| x.0.start >= who.end).unwrap_or(w.len());
    let more = (first..w.len()).any(|i| low(i) == "and" && (i == next || big(i + 1) || sends(&low(i + 1)) || low(i + 1) == "to"));
    let listed = asked[who.end..].trim_start().starts_with(',') && big(next);
    // "message Mia: Rafi and Ben are coming": all after the colon is the text.
    let told = asked[who.end..].starts_with(':');
    (told || !more && !listed).then_some(who)
}

fn replaced(s: &str, at: Range<usize>, with: &str) -> String {
    format!("{}{with}{}", &s[..at.start], &s[at.end..])
}

/// "on Instagram", "to Rafi", "to Rafi on Instagram": the place and the person that are new.
fn target(rest: &str, known: &Known) -> Option<(Option<String>, Option<String>)> {
    let rest = rest.trim();
    let bare = |s: &str| {
        let s = s.trim();
        after(s, "the ")
            .and_then(|x| x.to_lowercase().ends_with(" app").then(|| x[..x.len() - 4].to_string()))
            .unwrap_or(s.into())
    };
    let plain = |s: &str| {
        let n = s.split_whitespace().count();
        // "to Rafi tomorrow", "to Rafi but not now": more than whom.
        const MORE: &str =
            "at tomorrow tonight today later soon when if once after before until but not now first with about next";
        let more = facts::words_of(s).iter().skip(1).any(|w| facts::is_in(MORE, w) || w.parse::<u32>().is_ok());
        !more && (1..=3).contains(&n) && !s.starts_with(|c: char| c.is_ascii_digit()) && !s.contains([',', '"', '.', '?'])
    };
    if let Some(p) = ["on ", "in ", "using ", "via "].iter().find_map(|l| after(rest, l)) {
        let p = bare(p);
        return is_place(&p, known).then_some((Some(p), None));
    }
    let who = ["to ", "for ", "with "].iter().find_map(|l| after(rest, l))?;
    let (who, at) = match [" on ", " in "].iter().find_map(|s| find(who, s)) {
        Some(r) => (&who[..r.start], Some(bare(&who[r.end..]))),
        None => (who, None),
    };
    if at.as_ref().is_some_and(|p| !is_place(p, known)) {
        return None;
    }
    let who = bare(who);
    match at {
        None if is_place(&who, known) => Some((Some(who), None)),
        at if plain(&who) && !NOBODY.contains(&who.to_lowercase().as_str()) => Some((at, Some(who))),
        _ => None,
    }
}

/// What the words mean, when they refer to a task before. None: they do not, or only the AI can tell. `fresh`: the
/// planner still has the last order itself, so a bare "again" is its own to repeat.
pub(super) fn back(request: &str, tasks: &VecDeque<Past>, known: &Known, fresh: bool) -> Option<Back> {
    if asks_back(request) {
        let end = |t: &Past| match t.ended {
            Ended::Done => "",
            Ended::Unsure => " (I am not sure it went through)",
            Ended::Not => " (not finished)",
        };
        let one = |t: &Past| format!("\"{}\"{}", short(t.asked.trim_end_matches(['.', '!']), 120), end(t));
        let mut all = tasks.iter().rev().filter(|t| !t.asked.is_empty()).take(3).map(one);
        let hidden = tasks.back().is_some_and(|t| t.asked.is_empty());
        let first = if hidden {
            Some("I did not keep your last request.".into())
        } else {
            all.next().map(|t| format!("You asked: {t}."))
        };
        let more: Vec<String> = all.collect();
        let more = if more.is_empty() { String::new() } else { format!(" Before that: {}.", more.join(", ")) };
        return Some(Back::Say(first.map_or("Nothing yet.".into(), |f| format!("{f}{more}"))));
    }
    let mut r = request.trim().trim_end_matches(['.', '!', '?']).trim();
    while let Some(x) =
        ["please ", "now ", "and ", "then ", "ok ", "okay ", "also ", "can you ", "could you "].iter().find_map(|l| after(r, l))
    {
        r = x.trim_start_matches([',', ' ']);
    }
    while let Some(x) = [" please", " as well", " too", " also", " now"].iter().find_map(|e| before(r, e)) {
        r = x.trim_end_matches([',', ' ']);
    }
    let last = tasks.back().filter(|t| !t.asked.is_empty())?;
    // "tell him also I'm late": the person of the last message, where that one went.
    let said = SENDS.iter().chain(&["send"]).find_map(|v| after(r, &format!("{v} ")));
    let him = said.and_then(|x| ["him ", "her ", "them "].iter().find_map(|p| after(x, p)));
    if let Some(text) = him {
        let text =
            ["also ", "too ", "that "].iter().fold(text.trim(), |t, p| after(t, p).unwrap_or(t)).trim_start_matches([',', ' ']);
        if text.is_empty() || ["the same", "same"].iter().any(|s| text.to_lowercase().starts_with(s)) {
            return None;
        }
        let (task, who) = tasks
            .iter()
            .rev()
            .take(3)
            .take_while(|t| !t.asked.is_empty())
            .find(|t| person(&t.asked).is_some())
            .and_then(|t| only_person(&t.asked).map(|p| (t, p)))?;
        let who = &task.asked[who];
        return Some(Back::Order(match place(&task.asked, known) {
            Some(p) => format!("open {} and message {who} {text}", &task.asked[p]),
            None => format!("message {who} {text}"),
        }));
    }
    // "tell Rafi the same", "message Rafi the same thing": the same to Rafi.
    let same = [" the same", " the same thing", " the same message"];
    let who = said.and_then(|x| same.iter().find_map(|s| before(x, s))).map(|x| format!("to {}", x.trim()));
    let rest = match &who {
        Some(w) => w.as_str(),
        None => [
            "do the same thing",
            "do the same",
            "do it again",
            "do that again",
            "send the same message",
            "send the same thing",
            "send the same text",
            "send the same",
            "the same thing",
            "the same",
            "same thing",
            "same",
            "do that",
            "do it",
            "repeat that",
            "repeat it",
            "send it",
            "send that",
            "again",
        ]
        .iter()
        .find_map(|l| after(r, l).filter(|x| x.is_empty() || x.starts_with(' ')))
        // "also to Rafi", "now to Rafi".
        .or_else(|| after(r, "to ").map(|_| r))?,
    };
    if rest.trim().is_empty() {
        let bare = r.eq_ignore_ascii_case("do it") || r.eq_ignore_ascii_case("do that");
        return (!fresh && !bare).then(|| follow::repeatable(Origin::Person, &last.asked)).flatten().map(Back::Order);
    }
    let (to, who) = target(rest, known)?;
    let mut asked = last.asked.trim_end_matches(['.', '!']).to_string();
    if let Some(who) = who {
        let at = only_person(&asked)?;
        asked = replaced(&asked, at, &who);
    }
    if let Some(to) = to {
        asked = match place(&asked, known) {
            Some(at) => replaced(&asked, at, &to),
            // An order in a window that is still known moves there by its own steps (`follow.rs`).
            None if fresh => return None,
            None => format!("open {to} and {asked}"),
        };
    }
    follow::repeatable(Origin::Person, &asked).map(Back::Order)
}

#[cfg(test)]
mod tests {
    use super::*;

    const HAPPY: &str = "open Discord and message N1E6 happy new year";

    fn known() -> Known {
        Known { programs: ["Notepad", "WordPad", "Discord"].map(String::from).to_vec(), ..Default::default() }
    }

    fn tasks(all: &[&str]) -> VecDeque<Past> {
        all.iter().map(|t| Past { asked: t.to_string(), ended: Ended::Done }).collect()
    }

    fn after_it(last: &str, now: &str) -> Option<String> {
        match back(now, &tasks(&["open Paint", last]), &known(), false)? {
            Back::Order(o) | Back::Say(o) => Some(o),
        }
    }

    #[test]
    fn the_same_goes_to_another_app_or_person() {
        for (last, now, want) in [
            (HAPPY, "do the same on Instagram", "open Instagram and message N1E6 happy new year"),
            (HAPPY, "Now do the same thing for Instagram, please.", "open Instagram and message N1E6 happy new year"),
            (HAPPY, "do it on instagram too", "open instagram and message N1E6 happy new year"),
            (HAPPY, "the same to Rafi", "open Discord and message Rafi happy new year"),
            (HAPPY, "tell Rafi the same", "open Discord and message Rafi happy new year"),
            (HAPPY, "the same to Rafi on WhatsApp", "open WhatsApp and message Rafi happy new year"),
            (HAPPY, "tell him also I'm late", "open Discord and message N1E6 I'm late"),
            (HAPPY, "send it to Rafi too", "open Discord and message Rafi happy new year"),
            (HAPPY, "also to Rafi", "open Discord and message Rafi happy new year"),
            (HAPPY, "now to Rafi please", "open Discord and message Rafi happy new year"),
            (HAPPY, "and to Rafi on WhatsApp", "open WhatsApp and message Rafi happy new year"),
            ("message Mia: Rafi and Ben are coming", "the same to Ben", "message Ben: Rafi and Ben are coming"),
            (HAPPY, "again", HAPPY),
            ("send hi to Ann Lee on Discord", "do the same on Telegram", "send hi to Ann Lee on Telegram"),
            ("send hi to Ann Lee on Discord", "and the same to Bo", "send hi to Bo on Discord"),
            ("message Ann Happy New Year on Discord", "the same to Bo", "message Bo Happy New Year on Discord"),
            ("message Ann hello", "do the same on Instagram", "open Instagram and message Ann hello"),
            ("write hello in Notepad", "do the same in WordPad", "write hello in WordPad"),
        ] {
            assert_eq!(after_it(last, now).as_deref(), Some(want), "{last} / {now}");
        }
    }

    #[test]
    fn other_words_are_no_repeat() {
        for now in [
            "open Instagram",
            "do the same in 5 minutes",
            "do the same in the other window",
            "tell Ann I'm late",
            "message him",
            "the same to him",
            "do it",
            "again and again",
            "same day delivery for this order",
            "to be or not to be",
            "send it to Rafi tomorrow",
            "the same to Rafi at 5",
            "the same to Rafi on Monday",
            "the same to Rafi later",
            "the same to Rafi when he is home",
            "the same to Rafi but not now",
            "the same to Rafi if he asks",
        ] {
            assert_eq!(after_it(HAPPY, now), None, "{now}");
        }
        assert_eq!(after_it("open Paint", "the same to Rafi"), None, "no person to change");
        assert_eq!(after_it("open Paint", "send it to Rafi"), None, "nothing was sent before");
        assert_eq!(after_it("undo that", "again"), None);
        assert_eq!(back("do the same on Instagram", &tasks(&[]), &known(), false), None);
        assert_eq!(back("again", &tasks(&[HAPPY]), &known(), true), None, "the planner repeats the order it still has");
    }

    #[test]
    fn whom_an_answer_names() {
        for (said, name, sure) in [
            ("Mia", "Mia", false),
            ("Mia Khan.", "Mia Khan", false),
            ("yes, to Mia please", "Mia", true),
            ("Send it to Mia now", "Mia", true),
            ("an Mia", "Mia", false),
            ("Es ist für Jörg", "Jörg", true),
            ("মিয়াকে পাঠাও", "মিয়া", true),
            ("Tom", "Tom", false),
        ] {
            assert_eq!(whom_said(said), Some((name.to_string(), sure)), "{said}");
        }
        for said in ["Mia is my sister, open Paint", "to Mia and open Paint", "is it for Mia?", "tell me what the weather is"] {
            assert_eq!(whom_said(said), None, "{said}");
        }
    }

    /// The one the person did not mean gets nothing: several people in the last order, a last order whose words are not
    /// kept, and a name that begins the text.
    #[test]
    fn a_change_of_person_reaches_nobody_else() {
        for last in [
            "message Mia and Ben hello",
            "message Mia, Ben hello",
            "message Mia hello and message Ben hi",
            "message Mia hello and Ben good morning",
            "say hi to Mia and to Ben",
            "send hi to Mia and Ben",
        ] {
            for now in ["the same to Rafi", "tell Rafi the same", "tell him also I'm late"] {
                assert_eq!(after_it(last, now), None, "{last} / {now}");
            }
        }
        let hidden = [Past { asked: HAPPY.into(), ended: Ended::Done }, Past { asked: String::new(), ended: Ended::Done }];
        assert_eq!(back("tell him also I'm late", &hidden.into(), &known(), false), None, "him is whoever that order was for");
        assert_eq!(after_it("tell Mia Ben is sick", "the same to Rafi").as_deref(), Some("tell Rafi Ben is sick"));
    }

    /// The question holds for two minutes, and a new one ends the one before.
    #[test]
    fn a_question_about_two_people_waits_two_minutes() {
        let names = |all: &[&str]| all.iter().map(|n| n.to_string()).collect::<Vec<_>>();
        let to = |to: &str| Message { to: to.into(), text: "hello".into(), found: None, clear: true, chosen: false };
        for (age, open) in [(119, true), (120, false)] {
            let (mut p, _, _) = planner("Okay.");
            p.mode = Mode::Act;
            p.ask_who("message Ben hello", &Screen::none(), to("Ben"), vec![], names(&["Ben One", "Ben Two"]));
            let q = p.ask_who("message Mia hello", &Screen::none(), to("Mia"), vec![], names(&["Mia Khan", "Mia Rahman"]));
            assert_eq!(q, "Which one: Mia Khan or Mia Rahman?");
            let mut h = p.history.lock().unwrap();
            let w = h.who.as_mut().unwrap();
            w.at = w.at.checked_sub(Duration::from_secs(age)).unwrap();
            drop(h);
            let one = p.chose("Khan");
            assert_eq!(
                matches!(&one, Some(Chose::One(w, n)) if w.order == "message Mia hello" && n == "Mia Khan"),
                open,
                "{age}"
            );
            assert!(p.chose("Ben Two").is_none() && p.chose("Khan").is_none());
        }
    }

    #[test]
    fn what_was_asked_before_is_told() {
        let mut t = tasks(&["open Paint", HAPPY]);
        t[0].ended = Ended::Not;
        let say = |t: &VecDeque<Past>| back("What did I ask you before?", t, &known(), false);
        assert_eq!(say(&t), Some(Back::Say(format!("You asked: \"{HAPPY}\". Before that: \"open Paint\" (not finished)."))));
        assert_eq!(say(&tasks(&[])), Some(Back::Say("Nothing yet.".into())));
    }

    #[test]
    fn the_list_is_short_and_goes_to_the_ai_only_when_asked_back() {
        let mut h = History::default();
        h.recall((0..30).map(|i| Past { asked: format!("open page {i}"), ended: Ended::Done }));
        assert_eq!((h.tasks.len(), h.tasks[0].asked.as_str()), (20, "open page 10"));
        assert!(h.before("what is the capital of Peru").is_empty());
        let m = format!("{:?}", h.before("continue the one from before"));
        assert!(m.contains("open page 29") && m.contains("open page 25") && !m.contains("open page 24"), "{m}");
    }

    /// Hears every request; answers with one fixed text.
    struct Hears(Mutex<Vec<Request>>, &'static str);
    #[async_trait::async_trait]
    impl Model for Hears {
        fn name(&self) -> String {
            "hears".into()
        }
        async fn ask(&self, r: &Request, _: crate::model::OnText<'_>, _: &Cancel) -> Result<Answer, String> {
            self.0.lock().unwrap().push(r.clone());
            Ok(Answer { text: self.1.into(), ..Default::default() })
        }
    }

    #[derive(Default)]
    struct App(Mutex<Vec<crate::own::Order>>);
    #[async_trait::async_trait]
    impl crate::own::Own for App {
        async fn ais(&self) -> Vec<crate::own::Ai> {
            vec![]
        }
        async fn routines(&self) -> Vec<String> {
            vec![]
        }
        async fn act(&self, o: &crate::own::Order) -> Result<String, String> {
            self.0.lock().unwrap().push(o.clone());
            Ok("Theme is now dark.".into())
        }
    }

    fn planner(says: &'static str) -> (Planner, Arc<Hears>, Arc<App>) {
        let (model, app) = (Arc::new(Hears(Mutex::default(), says)), Arc::new(App::default()));
        let mut kit = Kit::new(
            Arc::new(std::collections::HashMap::new()),
            Arc::new(crate::tools::AlwaysYes),
            Arc::new(|_: &str, _: &Value| Ok(())),
        );
        kit.own = Some(app.clone());
        let p = Planner {
            model: model.clone(),
            vision: None,
            desk: Arc::new(crate::desk::FakeDesk::default()),
            kit: Arc::new(kit),
            mode: Mode::Ask,
            budget: Budget::default(),
            pictures: false,
            cancel: Default::default(),
            settings: json!({"control": {"access": "full"}, "look": {"theme": "light"}}),
            history: Default::default(),
            origin: Origin::Person,
        };
        (p, model, app)
    }

    #[tokio::test]
    async fn an_order_that_refers_back_reaches_the_ai_whole() {
        let (p, model, _) = planner("Okay.");
        p.history.lock().unwrap().recall([Past { asked: HAPPY.into(), ended: Ended::Done }]);
        p.run("do the same on Instagram", None, &mut |_| {}).await;
        let heard = format!("{:?}", model.0.lock().unwrap());
        assert!(heard.contains("open Instagram and message N1E6 happy new year"), "{heard}");
        let r = p.run("what did I ask you before", None, &mut |_| {}).await;
        assert_eq!(r.reply, format!("You asked: \"{HAPPY}\"."));
        let asked = model.0.lock().unwrap().len();
        let r = p.run("Why did you do that?", None, &mut |_| {}).await;
        assert_eq!(r.reply, format!("You asked: \"{HAPPY}\"."));
        assert_eq!(model.0.lock().unwrap().len(), asked, "no AI makes up a reason");
    }

    /// The history file is the only store: a new planner after a restart has the Discord order, a deleted history has none.
    /// What stood for a whole order is kept whole, so the next one can refer to it too.
    #[test]
    fn a_restart_keeps_the_orders_and_a_deleted_history_none() {
        let past = |t: &str| Past { asked: t.into(), ended: Ended::Done };
        let order = |h: &History, t: &str| match back(t, &h.tasks, &known(), false) {
            Some(Back::Order(o)) => o,
            other => format!("{other:?}"),
        };
        let mut h = History::default();
        h.recall([past(HAPPY)]);
        assert_eq!(order(&h, "do the same on Instagram"), "open Instagram and message N1E6 happy new year");
        h.recall([past(HAPPY), past("do the same on Instagram"), past("what did I ask you before")]);
        assert_eq!(order(&h, "and the same to Rafi"), "open Instagram and message Rafi happy new year");
        h.recall([]);
        assert_eq!(order(&h, "do the same on Instagram"), "None");
    }

    /// History keeps nothing, or not this order: in the running conversation "the same" still moves the last order whole.
    #[tokio::test]
    async fn the_running_conversation_moves_an_order_that_history_does_not_keep() {
        const PIN: &str = "open Discord and message N1E6 the pin code is 4417";
        for (first, kept) in [(HAPPY, vec![]), (PIN, vec![Past { asked: PIN.into(), ended: Ended::Done }])] {
            let (p, model, _) = planner("Okay.");
            p.run(first, None, &mut |_| {}).await;
            let there = first.replace("Discord", "Instagram");
            for (now, want) in [
                ("do the same on Instagram", there.clone()),
                ("do the same on Instagram", there.clone()),
                ("the same to Rafi", there.replace("N1E6", "Rafi")),
            ] {
                p.history.lock().unwrap().recall(kept.clone());
                model.0.lock().unwrap().clear();
                p.run(now, None, &mut |_| {}).await;
                let heard = format!("{:?}", model.0.lock().unwrap());
                assert!(heard.contains(&want) && !heard.contains(" in Instagram"), "{now}: {heard}");
            }
            p.history.lock().unwrap().recall(kept);
            let r = p.run("what did I ask you before", None, &mut |_| {}).await;
            assert!(!r.reply.contains("message"), "not kept, so not told: {}", r.reply);
        }
    }

    #[test]
    fn private_orders_are_not_kept_and_again_is_not_about_the_one_before() {
        for private in [
            "message Ann the wifi password is hunter2",
            "type my pin 4417",
            "send 4111 1111 1111 1111 to Bo",
            "my cvv is 123",
            "open example.com in incognito",
            "open youtube in a private window",
            "message Ann what I copied",
            "run Bench Note with your text",
        ] {
            let mut h = History::default();
            h.recall([HAPPY, private].map(|t| Past { asked: t.into(), ended: Ended::Done }));
            assert_eq!(h.tasks.back().unwrap().asked, "", "{private}");
            assert_eq!(back("again", &h.tasks, &known(), false), None, "{private}");
            assert_eq!(back("do the same on Instagram", &h.tasks, &known(), false), None, "{private}");
            let said = back("what did I ask you before", &h.tasks, &known(), false);
            let want = format!("I did not keep your last request. Before that: \"{HAPPY}\".");
            assert_eq!(said, Some(Back::Say(want)));
        }
    }

    /// An order that did not go through is still taken; one that may have gone out is sent again, and that is said.
    #[tokio::test]
    async fn an_unsure_send_is_said_when_it_is_sent_again() {
        const MAY: &str = "The first one may have gone out too.";
        for (ended, now, says) in [
            (Ended::Unsure, "again", true),
            (Ended::Unsure, "Do it again, please", true),
            (Ended::Unsure, "try again", true),
            (Ended::Unsure, HAPPY, true),
            (Ended::Unsure, "do the same on Instagram", false),
            (Ended::Not, "again", false),
            (Ended::Done, "again", false),
        ] {
            let (p, model, _) = planner("Okay.");
            p.history.lock().unwrap().recall([Past { asked: HAPPY.into(), ended }]);
            let r = p.run(now, None, &mut |_| {}).await;
            assert_eq!(r.reply.starts_with(MAY), says, "{now}: {}", r.reply);
            if now != "try again" {
                let heard = format!("{:?}", model.0.lock().unwrap());
                assert!(heard.contains("message N1E6 happy new year"), "{now}: {heard}");
            }
        }
    }

    #[tokio::test]
    async fn an_order_for_the_app_itself_is_done_first_and_the_rest_goes_on() {
        let (p, model, app) = planner("Four.");
        let r = p.run("switch to dark theme", None, &mut |_| {}).await;
        assert_eq!((r.reply.as_str(), r.halted, model.0.lock().unwrap().len()), ("Theme is now dark.", None, 0), "no AI");
        let r = p.run("switch to dark theme and tell me what two plus two is", None, &mut |_| {}).await;
        assert_eq!(app.0.lock().unwrap().len(), 2);
        assert!(r.reply.starts_with("Theme is now dark. "), "{}", r.reply);
        let heard = format!("{:?}", model.0.lock().unwrap());
        assert!(heard.contains("tell me what two plus two is") && !heard.contains("dark theme"), "{heard}");
    }

    #[tokio::test]
    async fn words_about_the_app_that_code_cannot_read_are_one_short_call() {
        let (p, model, app) = planner(r#"{"pick": ["look theme: dark"]}"#);
        let r = p.run("your theme hurts my eyes at night", None, &mut |_| {}).await;
        assert_eq!((r.reply.as_str(), r.calls, model.0.lock().unwrap().len()), ("Theme is now dark.", 1, 1));
        assert_eq!(*app.0.lock().unwrap(), [crate::own::Order::Set("look.theme", json!("dark"))]);
    }
}
