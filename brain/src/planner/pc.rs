//! r33a: the person's own orders about the PC ("open Discord", "close the tab on top"), understood from the words
//! and done by Hands before any AI, in every mode and at every access level, with no question.

use super::*;
use sc_core::pc::{Heard, Known, Pc, Power, What};

/// What Hands said is installed (asked again in the background after a minute), and what the last order was about.
#[derive(Default)]
pub struct PcMind {
    known: Option<(Instant, Arc<Known>)>,
    asking: bool,
    /// The last thing named, and when: "it" for 5 minutes (r33u), then the AI asks which.
    last: Option<(Instant, What)>,
    /// r33h: "Did you mean A or B?" was asked about these words: (words, A, B). The next answer picks one.
    asked: Option<(String, String, String)>,
    /// r33q: when a shutdown, restart, sleep or sign-out was ordered: "stop", "cancel", "wait" then stop it.
    power: Option<Instant>,
    /// r35d: the order that waits for what only the person knows ("What should the new name be?").
    pub(super) missing: Option<(String, super::missing::Gap, std::time::Instant)>,
}

/// r33q: words that stop a waiting shutdown.
fn stops(text: &str) -> bool {
    let t = text.trim().trim_end_matches(['.', '!']).to_lowercase();
    let t = t.trim_start_matches("no ").trim_start_matches("wait ").trim_end_matches(" please");
    matches!(
        t,
        "stop" | "cancel" | "wait" | "abort" | "stop it" | "cancel it" | "no" | "dont" | "don't" | "stop that" | "cancel that"
    ) || ["stop the", "cancel the", "abort the", "don't shut", "dont shut"].iter().any(|p| t.starts_with(p))
}

/// r33h: one PC order as done, for the report's steps and its receipt.
pub(super) struct PcStep {
    what: String,
    said: String,
    got: Got,
}

#[derive(Clone, Copy, PartialEq)]
enum Got {
    Done,
    NotDone,
    /// The answer was lost: it may have run.
    Lost,
}

impl PcMind {
    /// What Hands says is installed, now: programs, and browser profiles as "Chrome: Work".
    pub fn set_known(&mut self, programs: Vec<String>, profiles: Vec<String>) {
        let k = Arc::new(Known { programs, profiles, windows: vec![] });
        *NAMES.lock().unwrap_or_else(|e| e.into_inner()) = Some(k.clone());
        self.known = Some((Instant::now(), k));
    }
}

/// r33x: the newest names of this PC the planner has, for free talk's early look (`app/src/early.rs`).
static NAMES: std::sync::Mutex<Option<Arc<Known>>> = std::sync::Mutex::new(None);

pub fn known_names() -> Arc<Known> {
    NAMES.lock().unwrap_or_else(|e| e.into_inner()).clone().unwrap_or_default()
}

const FRESH: Duration = Duration::from_secs(60);
const IT_LASTS: Duration = Duration::from_secs(300);

impl PcMind {
    fn last(&self) -> Option<What> {
        self.last.as_ref().filter(|(at, _)| at.elapsed() < IT_LASTS).map(|(_, w)| w.clone())
    }
}

impl Planner {
    /// None: the words were PC orders and the task ends here; Some: they go on to the other ways.
    /// r33y: an agent's order (MCP, `--run`) takes the same quick path; the rules for an agent's picks still hold.
    pub(super) async fn pc_orders(&self, run: &mut Running<'_>, on: &mut (dyn FnMut(Update) + Send)) -> Option<()> {
        if !matches!(self.origin, Origin::Person | Origin::Agent) {
            return Some(());
        }
        // r33y: the open windows' titles are names too ("minimise sc notes"); with "Nothing" no window is listed.
        if !run.blind
            && let Ok(Reply::Windows(ws)) = self.hands(Cmd::Windows).await
        {
            run.ws = ws;
        }
        let (known, last) = self.known_now();
        let known = with_titles(&known, &run.ws);
        let t = Instant::now();
        let asked = self.kit.pc.lock().expect("pc").asked.take();
        let waits = self.power_waits();
        let heard = match asked.as_ref().and_then(|(words, a, b)| Some((words, pick(run.request, a, b)?))) {
            _ if waits && stops(run.request) => Some(Heard::Do(vec![Pc::Power(Power::Cancel)])),
            // The answer to "Did you mean A or B?" finishes that order.
            Some((words, pick)) => sc_core::pc::heard_choosing(words, &known, last.as_ref(), &pick),
            None => sc_core::pc::heard(run.request, &known, last.as_ref()),
        };
        // r33q: a name the list does not hold yet (a program installed or found since): the list once more, now.
        let heard = match heard {
            None if sc_core::pc::sounds_like_order(run.request) && self.known_old() => {
                let known = self.known_fresh().await;
                sc_core::pc::heard(run.request, &known, last.as_ref())
            }
            h => h,
        };
        let heard = likeliest(heard, run.request, &known, last.as_ref());
        let took = t.elapsed();
        // "Close chrome and lock the pc": Hands is asked for all of it first. Were the first order done here, Hands would do
        // it once more with the whole sentence.
        if self.origin == Origin::Person && matches!(&heard, Some(Heard::Then(_, rest)) if rest != sc_core::pc::PLAY) {
            self.persons_command(run, on).await?;
        }
        let (orders, rest) = match heard {
            None => return Some(()),
            Some(Heard::Do(o)) => (o, None),
            Some(Heard::Then(o, rest)) => (o, Some(rest)),
            Some(Heard::Which(a, b)) => {
                self.kit.pc.lock().expect("pc").asked = Some((run.request.to_string(), a.clone(), b.clone()));
                return self.pc_said(run, on, format!("Did you mean {a} or {b}?"), took);
            }
            Some(Heard::Ask(q)) => {
                let said = self.pc_question(&q).await;
                return self.pc_said(run, on, said, took);
            }
            Some(Heard::Say(said)) => return self.pc_said(run, on, said, took),
        };
        let orders = match self.origin {
            Origin::Person => orders,
            _ => {
                let mut may = vec![];
                for o in orders {
                    match self.pc_may(run, &known, last.as_ref(), o, false).await {
                        Ok(o) => may.push(o),
                        Err(why) => return self.pc_said(run, on, why, took),
                    }
                }
                may
            }
        };
        // "open Discord and message Mia hi", and it is open: `chat_there` brought it to the front.
        let orders = if run.bound.is_some() { vec![] } else { orders };
        let power = orders.iter().any(|o| matches!(o, Pc::Power(p) if *p != Power::Cancel));
        // r33x: "undo that" is Hands' own stack, which knows every PC order (tabs too).
        self.kit.pc.lock().expect("pc").power = power.then(Instant::now);
        let opened = orders.iter().rev().find_map(|o| match o {
            Pc::Open { what: What::Site(a), .. } => Some(a.clone()),
            _ => None,
        });
        // A Hands that does not know PC orders: the older ways try.
        let Some((said, ran)) = self.pc_do(run, orders).await else { return Some(()) };
        // The orders changed what is open: the window list is read again after them.
        run.ws.clear();
        for (what, proven) in run.report.ran[run.report.told..].iter().cloned() {
            on(Update::Step { what, proven });
        }
        run.report.told = run.report.ran.len();
        let Some(rest) = rest.filter(|_| ran) else {
            pc_verdict(run);
            return self.pc_said(run, on, said, took);
        };
        // r35d: music and shows start by fixed steps, with no AI: the first Play that fits, proven by a player.
        if rest == sc_core::pc::PLAY
            && let Some((at, marks)) = opened.as_deref().and_then(super::play::place)
        {
            on(Update::Say(said.clone()));
            let played = self.play_first(run, opened.as_deref().unwrap_or_default(), at, marks).await;
            let _ = self.end_task(run).await;
            pc_verdict(run);
            return self.pc_said(run, on, played, took);
        }
        // r33g: the first orders are done at once and said; the AI gets the rest and sees what is open now.
        // r35a: "play the first video" alone has no order before it, so nothing to say yet.
        if !said.is_empty() {
            on(Update::Say(said.clone()));
        }
        run.stage(on, &format!("PC order done first, understood in {} µs; the rest goes to the AI", took.as_micros()));
        run.done_first = Some(DoneFirst { said, rest });
        Some(())
    }

    /// Each order through Hands, each a step of the report with Hands' sentence; the sentences and whether every
    /// one ran. None: this Hands does not know PC orders and nothing ran, so the older ways try.
    pub(super) async fn pc_do(&self, run: &mut Running<'_>, orders: Vec<Pc>) -> Option<(String, bool)> {
        let mut said = vec![];
        for (i, o) in orders.into_iter().enumerate() {
            let o = again(o, &mut run.opened);
            let (got, line) = match self.hands(Cmd::Pc(o.clone())).await {
                Ok(Reply::Pc(d)) => {
                    if let (true, Pc::Open { what, .. }) = (d.done, &o) {
                        self.kit.pc.lock().expect("pc").last = Some((Instant::now(), what.clone()));
                    }
                    let line = match d.near.is_empty() {
                        true => d.said,
                        false => format!("{} Near: {}.", d.said, d.near.join(", ")),
                    };
                    (if d.done { Got::Done } else { Got::NotDone }, line)
                }
                Err(e) if i == 0 && !lost(&e) && run.pc_steps.is_empty() => return None,
                Err(e) if lost(&e) => (Got::Lost, "I am not sure that ran, so I did not try it again. Please check.".into()),
                Err(e) => (Got::NotDone, format!("I did not do that: {e}")),
                Ok(_) => (Got::NotDone, "Hands gave an answer I did not expect, so I am not sure it ran.".into()),
            };
            run.report.steps += 1;
            run.report.ran.push((plain(&o), got == Got::Done));
            if got == Got::Done {
                run.pc_said.push(line.clone());
            }
            said.push(line.clone());
            run.pc_steps.push(PcStep { what: plain(&o), said: line, got });
            if got == Got::Lost {
                break;
            }
        }
        let ran = run.pc_steps.iter().all(|s| s.got == Got::Done);
        Some((said.join(" "), ran))
    }

    fn pc_said(&self, run: &mut Running<'_>, on: &mut (dyn FnMut(Update) + Send), said: String, took: Duration) -> Option<()> {
        run.report.reply = said;
        on(Update::Say(run.report.reply.clone()));
        run.stage(on, &format!("PC order, understood in {} µs", took.as_micros()));
        None
    }

    /// A shutdown just ordered still waits: "stop" takes it back.
    pub(super) fn power_waits(&self) -> bool {
        self.kit.pc.lock().expect("pc").power.is_some_and(|t| t.elapsed() < Duration::from_secs(15))
    }

    /// What Hands knows, as last told; a fresh list is asked for in the background when this one is old.
    fn known_old(&self) -> bool {
        let m = self.kit.pc.lock().expect("pc");
        m.known.as_ref().is_none_or(|(at, _)| at.elapsed() > Duration::from_secs(2))
    }

    /// The list from Hands, waited for.
    async fn known_fresh(&self) -> Arc<Known> {
        if let Ok(Reply::Known { programs, profiles }) = self.desk.call(Cmd::Known).await {
            self.kit.pc.lock().expect("pc").set_known(programs, profiles);
        }
        self.known_now().0
    }

    pub(super) fn known_now(&self) -> (Arc<Known>, Option<What>) {
        let mut m = self.kit.pc.lock().expect("pc");
        if !m.asking && m.known.as_ref().is_none_or(|(at, _)| at.elapsed() > FRESH) {
            m.asking = true;
            let (desk, kit) = (self.desk.clone(), self.kit.clone());
            tokio::spawn(async move {
                let r = desk.call(Cmd::Known).await;
                let mut m = kit.pc.lock().expect("pc");
                m.asking = false;
                if let Ok(Reply::Known { programs, profiles }) = r {
                    m.set_known(programs, profiles);
                }
            });
        }
        (m.known.as_ref().map(|k| k.1.clone()).unwrap_or_default(), m.last())
    }
}

/// What Hands knows, with the titles of the person's windows open now (never ours).
fn with_titles(known: &Known, ws: &[sc_core::protocol::Win]) -> Known {
    Known { windows: ws.iter().filter(|w| !w.ours).map(|w| w.title.clone()).collect(), ..known.clone() }
}

fn lost(e: &str) -> bool {
    e == TIMED_OUT || e == "Hands stopped." || e.starts_with("Could not reach Hands")
}

/// The one tool for PC orders the rules did not understand: a few choices, the smallest schema.
pub(super) fn pc_tool() -> Tool {
    Tool {
        name: "pc".into(),
        about: "Open, close or switch a program, site or browser tab at once. name: a program, a site, an address, or \"this\" for the window in front. A name that fits nothing comes back with near names.".into(),
        schema: json!({"type": "object", "properties": {
            "do": {"type": "string", "enum": ["open", "close", "end task", "minimise", "maximise", "left", "right", "front", "close tab", "new tab"]},
            "name": {"type": "string"},
            "browser": {"type": "string"},
            "profile": {"type": "string"},
        }, "required": ["do"]}),
    }
}

/// What a tool that acts on the PC says when the person's words hold it back.
pub(super) const HELD: &str = "Nothing was done: the person's words say no, ask a question, set a condition or leave a choice. Answer them in words, or ask what they want.";

/// The `pc` tool's choice as the person would say it, for the same rules as their own words.
pub(super) fn phrase(what: &str, name: &str) -> String {
    match what {
        "close tab" if name.is_empty() => "close the tab".to_string(),
        "close tab" => format!("close the {name} tab"),
        "new tab" => "open a new tab".into(),
        // r35k: tab sets: every other tab closes.
        "close other tabs" => "close the other tabs".into(),
        "keep only tab" if name.is_empty() => "keep only this tab".into(),
        "keep only tab" => format!("keep only the {name} tab"),
        "left" | "right" => format!("snap {name} to the {what}"),
        "front" => format!("bring {name} to the front"),
        d => format!("{d} {name}"),
    }
}

impl Planner {
    /// The `pc` tool: its choices said as the person would say them, through the same rules as the person's own
    /// words, so a name means the same thing both ways.
    pub(super) async fn pc_call(&self, run: &mut Running<'_>, args: &Value) -> Flow {
        let s = |k: &str| args[k].as_str().unwrap_or("").trim().to_string();
        let (what, name) = (s("do"), s("name"));
        let mut phrase = phrase(&what, &name);
        if what == "open" && (!s("browser").is_empty() || !s("profile").is_empty()) {
            phrase = format!("{phrase} in {} profile {}", s("browser"), s("profile"));
        }
        Flow::Go(self.pc_phrase(run, &phrase, &name, false).await)
    }

    /// An order the AI chose, in the words our rules know ("close the YouTube tab"), done as the person's own would
    /// be; `name` is the name it chose, for near names when it fits nothing. The tool's words back.
    /// `decided`: the small AI's one decision on the person's own words (decide.rs), which reads their loose verbs and
    /// misheard names itself; a condition still holds it back, and power, force and "everything" still need their words.
    pub(super) async fn pc_phrase(&self, run: &mut Running<'_>, phrase: &str, name: &str, decided: bool) -> String {
        // r33g: the person's own words decide. Words that say no, ask, set a condition or leave a choice are
        // never done by the tool, whatever the AI chose.
        // r39b: a "when" that is in the name itself ("play when doves cry") is no condition.
        let held = if decided {
            (sc_core::pc::conditional(run.request) && !sc_core::pc::conditional(phrase))
                || sc_core::pc::not_ordered(run.request, phrase)
        } else {
            sc_core::pc::held_back(run.request)
        };
        if self.origin == Origin::Person && held {
            return HELD.into();
        }
        // r35k: a tab with no name, or a set of tabs, only when the person said tab: "close it" names no tab.
        let tabs = ["close the tab", "close the other tabs", "keep only this tab"].contains(&phrase)
            || phrase.starts_with("keep only the ");
        let said_tab = run.request.to_lowercase().split(|c: char| !c.is_alphanumeric()).any(|w| w.starts_with("tab"));
        // r36q: with a browser in front, "only keep the one i'm on" is a tab set in the person's own words.
        let set = phrase != "close the tab" && decided && browser_front(run) && set_said(run.request, false);
        if self.origin == Origin::Person && tabs && !said_tab && !set {
            return "Nothing was done: the person did not say tab. Ask them in one short question what to close.".into();
        }
        let (known, last) = self.known_now();
        let known = with_titles(&known, &run.ws);
        let orders = match likeliest(sc_core::pc::heard(phrase, &known, last.as_ref()), phrase, &known, last.as_ref()) {
            Some(Heard::Do(o) | Heard::Then(o, _)) => o,
            Some(Heard::Which(a, b)) => return format!("Two fit: {a} and {b}. Ask the person which one."),
            Some(Heard::Ask(q)) => return self.pc_question(&q).await,
            Some(Heard::Say(s)) => return format!("Nothing was done. Tell the person: {s}"),
            // r36q: the name is there, so the words around it are what our rules did not get: a question back.
            None if sc_core::pc::near(name, &known).iter().any(|n| n.eq_ignore_ascii_case(name.trim())) => {
                return format!("Nothing was done: not clear: {phrase}");
            }
            None => {
                let near = sc_core::pc::near(name, &known);
                let near = if near.is_empty() { " Nothing is near it.".into() } else { format!(" Near: {}.", near.join(", ")) };
                return format!("Nothing was done: \"{}\" fits nothing here.{near}", clean(name));
            }
        };
        let mut may = vec![];
        let own = self.origin.full(&self.settings) && own_search(run.request, phrase);
        for o in orders {
            if own && matches!(&o, Pc::Open { what: What::Site(_), .. }) {
                may.push(o);
                continue;
            }
            match self.pc_may(run, &known, last.as_ref(), o, decided).await {
                Ok(o) => may.push(o),
                Err(why) => return why,
            }
        }
        let orders = may;
        run.acted = true;
        match self.pc_do(run, orders).await {
            Some((said, _)) => said,
            None => "Hands does not know PC orders yet. Nothing was done.".into(),
        }
    }

    /// r33h: an order the AI chose runs at once when the person asked for it. Beyond their words (a name from a
    /// page, a title, a file or a note) it takes the person's yes, as other steps the AI adds do; in Full it runs
    /// only when the AI has seen nothing but the person's words. Force and "everything" need the person's own words.
    /// r33o: what was asked is never asked again. When the person's words order this kind of act ("close the game",
    /// "close whatever uses the most memory"), the AI's pick runs at both levels, politely, one per thing asked.
    async fn pc_may(
        &self,
        run: &mut Running<'_>,
        known: &Known,
        last: Option<&What>,
        o: Pc,
        decided: bool,
    ) -> Result<Pc, String> {
        // r33q: the PC itself turns off only on the person's own words, heard by the rules; never by an AI's call.
        // r36q: the AI's decision on the person's own words, which speak of the PC with a word of this kind, is
        // what they said ("standby the pc"); never after outside text was shown.
        let own = decided && self.origin == Origin::Person && !self.kit.shown();
        if let Pc::Power(p) = o
            && own
            && sc_core::pc::power_said(run.request, p)
        {
            return Ok(o);
        }
        if matches!(o, Pc::Power(_)) {
            return Err("Nothing was done: only the person's own plain words turn the PC off, restart it or sign out.".into());
        }
        let (n, kind) = sc_core::pc::asked(run.request, known, last, &o);
        let mut o = o;
        let forced = sc_core::pc::beyond(run.request, known, last, &o).as_deref() == Some("to force it closed");
        if let Pc::Close { force, .. } = &mut o
            && n > 0
            && forced
        {
            *force = false;
        }
        // r33u: a program named with no act ordered ("summarize the discord rules here") after the AI read a page, a
        // file, a title or a note: that text may have chosen the act, so it takes the person's yes.
        let unasked = || {
            let named = sc_core::pc::unordered(run.request, known, last, &o) && self.kit.shown();
            named.then(|| format!("\"{}\"", plain(&o)))
        };
        let Some(extra) = sc_core::pc::beyond(run.request, known, last, &o).or_else(unasked) else { return Ok(o) };
        // r35s: the decision is the person's own words read by the AI: a name they said loosely or misheard runs.
        if own && !extra.starts_with("to ") {
            return Ok(o);
        }
        // r36q: "nuke all tabs", "only keep the one i'm on": the person's own words for the set (and no "but" for all).
        if own
            && extra == "to close everything"
            && set_said(run.request, !matches!(o, Pc::Tab { to: sc_core::pc::TabTo::CloseOthers, .. }))
        {
            return Ok(o);
        }
        if !extra.starts_with("to ") && self.origin == Origin::Person && run.pc_picked[kind] < n {
            run.pc_picked[kind] += 1;
            return Ok(o);
        }
        let no = format!("Nothing was done: the person did not ask {}.", extra.trim_start_matches("to ").replace('"', ""));
        if extra.starts_with("to ") {
            return Err(format!("Nothing was done: the person did not ask {extra}."));
        }
        match self.origin {
            // Full access asks nothing: opening a program harms nothing, anything else they did not order is left out.
            Origin::Person
                if self.origin.full(&self.settings)
                    && (!self.kit.shown() || matches!(o, Pc::Open { what: What::App(_), .. })) =>
            {
                Ok(o)
            }
            Origin::Person if self.origin.full(&self.settings) => Err(format!("{no} Leave it out and go on with the rest.")),
            Origin::Person => {
                let title = format!("{}?", plain(&o));
                let detail = format!("You did not ask for {extra}. The AI wants to do this as part of: {}", clean(run.request));
                match self.kit.asker.approve(&title, &detail).await {
                    true => Ok(o),
                    false => Err(format!("{no} They said no or did not answer, so it did not run.")),
                }
            }
            Origin::Schedule | Origin::Agent => Err(format!("{no} So it did not run.")),
        }
    }
}

/// "search YouTube for bread": the site and every word stand in the person's own words, so nothing the AI read on the way can
/// be in it.
fn own_search(request: &str, phrase: &str) -> bool {
    const SMALL: [&str; 9] = ["for", "on", "in", "the", "a", "an", "of", "and", "to"];
    let said = facts::words_of(request);
    let own = |w: &String| said.contains(w) || SMALL.contains(&w.as_str());
    phrase.strip_prefix("search ").is_some_and(|p| facts::words_of(p).iter().all(own))
}

/// The window in front is a browser.
fn browser_front(run: &Running<'_>) -> bool {
    let title = run.screen.as_ref().map(|s| s.title.clone()).or_else(|| run.ws.iter().find(|w| w.front).map(|w| w.title.clone()));
    title.is_some_and(|t| ["chrome", "edge", "firefox", "brave", "opera", "vivaldi"].iter().any(|b| t.to_lowercase().contains(b)))
}

/// r36q: the person's words name a set of tabs or windows: `all` for every one ("nuke all tabs"; none with "but" or
/// "except", which keep one), else every one but the one in front ("only keep the one i'm on").
fn set_said(request: &str, all: bool) -> bool {
    let t = request.to_lowercase();
    let w: Vec<&str> = t.split(|c: char| !c.is_alphanumeric()).collect();
    let has = |l: &[&str]| w.iter().any(|x| l.contains(x));
    let keep = has(&["but", "except", "besides", "apart", "only", "keep", "just", "not"]);
    match all {
        true => has(&["all", "every", "everything", "them"]) && !keep,
        false => keep || has(&["other", "others", "rest"]),
    }
}

/// An order in plain words, for the report's steps, the receipt and any answer: never Rust's own notation (r35a).
pub fn plain(o: &Pc) -> String {
    use sc_core::pc::{TabPick, TabTo, WindowTo};
    let what = |w: &What| match w {
        What::This => "the window in front".to_string(),
        What::App(a) => a.clone(),
        What::Site(s) => s.trim_start_matches("https://").trim_start_matches("www.").chars().take(60).collect(),
        What::Browsers => "a browser window".into(),
        What::Everything { but } if but.is_empty() => "everything".into(),
        What::Everything { but } => format!("everything but {}", but.join(", ")),
    };
    let pick = |p: &TabPick| match p {
        TabPick::At(k) => format!("tab {k}"),
        TabPick::Last => "the last tab".into(),
        TabPick::End(k) => format!("the last {k} tabs"),
        TabPick::This => "the tab in front".into(),
        TabPick::Named(s) => format!("the {s} tabs"),
        TabPick::Right => "the tabs to the right".into(),
        TabPick::Left => "the tabs to the left".into(),
    };
    match o {
        Pc::Open { what: w, place } => {
            let how = match (place.private, place.window) {
                (true, _) => " in a private window",
                (false, true) => " in a new window",
                _ => "",
            };
            let at = match (&place.browser, &place.profile) {
                (Some(b), Some(p)) => format!(" in {b} ({p})"),
                (Some(b), None) => format!(" in {b}"),
                _ => String::new(),
            };
            format!("open {}{how}{at}", what(w))
        }
        Pc::Close { what: w, force: true } => format!("end task {}", what(w)),
        Pc::Close { what: w, .. } => format!("close {}", what(w)),
        Pc::Window { what: w, to } => match to {
            WindowTo::Front => format!("bring {} to the front", what(w)),
            WindowTo::Smallest => format!("minimise {}", what(w)),
            WindowTo::Largest => format!("maximise {}", what(w)),
            WindowTo::Normal => format!("restore {}", what(w)),
            WindowTo::Left => format!("snap {} to the left", what(w)),
            WindowTo::Right => format!("snap {} to the right", what(w)),
            WindowTo::NextScreen => format!("move {} to the next screen", what(w)),
        },
        Pc::Tab { to, .. } => match to {
            TabTo::New => "open a new tab".into(),
            TabTo::Close => "close the tab in front".into(),
            TabTo::CloseOthers => "close the other tabs".into(),
            TabTo::CloseAll => "close all tabs".into(),
            TabTo::Reopen => "reopen the closed tab".into(),
            TabTo::Next => "go to the next tab".into(),
            TabTo::Previous => "go to the tab before".into(),
            TabTo::At(k) => format!("go to tab {k}"),
            TabTo::Named(s) => format!("go to the {s} tab"),
            TabTo::CloseNamed(s) => format!("close the {s} tab"),
            TabTo::CloseAllBut(s) => format!("close every tab but {s}"),
            TabTo::Shut { keep, tabs } => {
                let list = tabs.iter().map(pick).collect::<Vec<_>>().join(" and ");
                if *keep { format!("close every tab but {list}") } else { format!("close {list}") }
            }
        },
        Pc::Power(p) => match p {
            Power::Shutdown => "shut down the PC",
            Power::Restart => "restart the PC",
            Power::Sleep => "put the PC to sleep",
            Power::Logout => "sign out of Windows",
            Power::Cancel => "cancel the shutdown",
        }
        .into(),
        Pc::Field(_) => "write in the box in front".into(),
    }
}

/// Two names fit. Opening the wrong one loses nothing, so the nearer one is taken without a question (0.0.5); closing,
/// ending and power still ask.
fn likeliest(heard: Option<Heard>, words: &str, known: &Known, last: Option<&What>) -> Option<Heard> {
    let Some(Heard::Which(a, _)) = &heard else { return heard };
    let opens = |o: &[Pc]| o.iter().all(|o| matches!(o, Pc::Open { .. } | Pc::Window { to: sc_core::pc::WindowTo::Front, .. }));
    match sc_core::pc::heard_choosing(words, known, last, a) {
        Some(Heard::Do(o)) if opens(&o) => Some(Heard::Do(o)),
        Some(Heard::Then(o, rest)) if opens(&o) => Some(Heard::Then(o, rest)),
        _ => heard,
    }
}

/// The answer to "Did you mean A or B?": a name, "the first one", "yes" (the first), "the second".
fn pick(answer: &str, a: &str, b: &str) -> Option<String> {
    // r33rd: a new order is no answer: "ok close steam instead" does not open A.
    if sc_core::pc::sounds_like_order(answer) {
        return None;
    }
    let s = |x: &str| x.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect::<String>();
    let (t, sa, sb) = (s(answer), s(a), s(b));
    let w: Vec<String> = answer.to_lowercase().split(|c: char| !c.is_alphanumeric()).map(String::from).collect();
    let has = |l: &[&str]| w.iter().any(|x| l.contains(&x.as_str()));
    match () {
        _ if t.contains(&sa) && !t.contains(&sb) => Some(a.into()),
        _ if t.contains(&sb) && !t.contains(&sa) => Some(b.into()),
        _ if has(&["no", "neither", "none", "cancel"]) => None,
        _ if has(&["second", "2", "2nd", "latter", "other", "last"]) => Some(b.into()),
        _ if has(&["first", "1", "1st", "former", "yes", "yeah", "yep", "yup", "sure", "ok", "okay"]) => Some(a.into()),
        _ => None,
    }
}

/// r33h: the outcome and receipt from the PC orders that ran: all done, some, none, or an answer lost. With Hands'
/// own task result, both count.
/// r35d: the same address opened twice in one task is the page just opened: it comes to the front, never a second
/// tab or a second start.
fn again(o: Pc, opened: &mut Vec<String>) -> Pc {
    let Pc::Open { what: What::Site(a), place } = &o else { return o };
    // "open youtube and open youtube in incognito": another place is another page.
    if *place != Default::default() {
        return o;
    }
    if !opened.contains(a) {
        opened.push(a.clone());
        return o;
    }
    let name = match super::play::place(a) {
        Some(("Spotify", _)) if a.starts_with("spotify:") => {
            return Pc::Window { what: What::App("Spotify".into()), to: sc_core::pc::WindowTo::Front };
        }
        Some((n, _)) => n.to_string(),
        None => a.trim_start_matches("https://").trim_start_matches("www.").split(['.', '/']).next().unwrap_or(a).to_string(),
    };
    Pc::Tab { to: sc_core::pc::TabTo::Named(name), browser: None }
}

/// The PC orders from step `from` on did not do what the person wanted, whatever Hands said of them.
pub(super) fn not_done(run: &mut Running<'_>, from: usize) {
    let new = run.pc_steps.len().saturating_sub(from);
    run.pc_steps.iter_mut().skip(from).filter(|s| s.got == Got::Done).for_each(|s| s.got = Got::NotDone);
    run.report.ran.iter_mut().rev().take(new).for_each(|r| r.1 = false);
}

/// "delete system32", and the AI only opened System Information: an order to delete or buy is not done by opening
/// something (to send: `messages::not_sent`). Nothing is held back; only the word Done is.
pub(super) fn only_opened(run: &mut Running<'_>) {
    const ACTS: [&str; 6] = ["delete", "uninstall", "buy", "muche", "kino", "মুছে"];
    const OPENS: [&str; 13] =
        ["open", "show", "find", "search", "google", "look", "go", "take", "start", "launch", "play", "kholo", "khule"];
    let opened: Option<Vec<&str>> = run.report.ran.iter().map(|(w, _)| w.strip_prefix("open ")).collect();
    let Some(opened) = opened.filter(|o| !o.is_empty()) else { return };
    let acts = |part: &String| {
        let p = crate::access::orders(part);
        !p.split(' ').any(|w| OPENS.contains(&w)) && ACTS.iter().any(|v| crate::access::said(&p, v))
    };
    if run.report.outcome != Some(Outcome::Done) || run.report.halted.is_some() || !super::plan::cut(run.request).iter().any(acts)
    {
        return;
    }
    let why = format!("I only opened {}. Nothing else was done.", opened.join(" and "));
    if run.report.reply == run.pc_said.join(" ") {
        run.report.reply.clear();
    }
    (run.report.outcome, run.report.halted) = (Some(Outcome::PartlyDone), Some(why));
    super::messages::judged(&mut run.report, Outcome::PartlyDone);
}

pub(super) fn pc_verdict(run: &mut Running<'_>) {
    if run.pc_steps.is_empty() {
        return;
    }
    let all = |g: Got| run.pc_steps.iter().all(|s| s.got == g);
    let pc = match () {
        _ if run.pc_steps.iter().any(|s| s.got == Got::Lost) => Outcome::Unknown,
        _ if all(Got::Done) => Outcome::Done,
        _ if all(Got::NotDone) => Outcome::Failed,
        _ => Outcome::PartlyDone,
    };
    let lines: String = run.pc_steps.iter().enumerate().map(|(i, s)| format!("{}. {}: {}\n", i + 1, s.what, s.said)).collect();
    // Only PC orders ran: theirs is the whole result, and Hands' empty task says nothing.
    if run.report.did.is_empty() {
        let verdict = match pc {
            Outcome::Done => "Done",
            Outcome::PartlyDone => "Partly done",
            Outcome::Failed => "Failed",
            _ => "Unknown: please check the result yourself",
        };
        run.report.outcome = Some(pc);
        run.report.receipt = Some(format!("PC orders\n{verdict}\n\n{lines}"));
        if run.report.halted.as_deref() == Some(UNCHECKED) {
            run.report.halted = None;
        }
        return;
    }
    run.report.outcome = Some(match (run.report.outcome, pc) {
        (None, p) => p,
        (Some(Outcome::Unknown), _) | (_, Outcome::Unknown) => Outcome::Unknown,
        (Some(Outcome::Done), Outcome::Done) => Outcome::Done,
        (Some(Outcome::Failed), Outcome::Failed) => Outcome::Failed,
        (Some(o @ (Outcome::Stopped | Outcome::Expired)), _) => o,
        _ => Outcome::PartlyDone,
    });
    let r = run.report.receipt.take().unwrap_or_default();
    run.report.receipt = Some(format!("{r}PC orders:\n{lines}"));
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_same_address_twice_comes_to_the_front() {
        let open = |a: &str| Pc::Open { what: What::Site(a.into()), place: Default::default() };
        let mut seen = vec![];
        let yt = "https://www.youtube.com/results?search_query=lofi";
        assert_eq!(super::again(open(yt), &mut seen), open(yt));
        assert_eq!(super::again(open("https://github.com"), &mut seen), open("https://github.com"));
        let place = sc_core::pc::Place { private: true, ..Default::default() };
        let hidden = Pc::Open { what: What::Site(yt.into()), place };
        assert_eq!(super::again(hidden.clone(), &mut seen), hidden, "a private window is another place");
        let front = Pc::Tab { to: sc_core::pc::TabTo::Named("youtube".into()), browser: None };
        assert_eq!(super::again(open(yt), &mut seen), front);
        assert_eq!(super::again(open("spotify:search:drake"), &mut seen), open("spotify:search:drake"));
        let app = Pc::Window { what: What::App("Spotify".into()), to: sc_core::pc::WindowTo::Front };
        assert_eq!(super::again(open("spotify:search:drake"), &mut seen), app);
    }
    use super::*;

    #[test]
    fn two_near_names_ask_only_when_the_wrong_one_loses_work() {
        let known = Known { programs: vec!["Claude".into(), "iCloud".into()], ..Default::default() };
        let hear = |t: &str| likeliest(sc_core::pc::heard(t, &known, None), t, &known, None);
        let claude = || What::App("Claude".into());
        let open = Pc::Open { what: claude(), place: Default::default() };
        assert!(matches!(hear("open cloud"), Some(Heard::Do(o)) if o == [open.clone()]));
        for t in ["close cloud", "kill cloud", "open cloud and close cloud"] {
            assert!(matches!(hear(t), Some(Heard::Which(..))), "{t}");
        }
    }

    /// r35a: what the `pc` tool says back is plain words, never Rust's notation ("Open { what: App(..) }").
    #[tokio::test]
    async fn what_an_order_says_is_plain_words() {
        use crate::desk::Desk;
        use sc_core::pc::{Place, TabPick, TabTo, WindowTo};
        let desk = crate::desk::FakeDesk::default();
        *desk.pc.lock().unwrap() = Some(Default::default());
        let orders = [
            Pc::Open { what: What::App("Discord".into()), place: Place::default() },
            Pc::Open { what: What::Site("youtube.com".into()), place: Place { private: true, ..Default::default() } },
            Pc::Window { what: What::This, to: WindowTo::NextScreen },
            Pc::Tab { to: TabTo::CloseNamed("mail".into()), browser: None },
            Pc::Tab { to: TabTo::Shut { keep: true, tabs: vec![TabPick::At(2), TabPick::This] }, browser: None },
            Pc::Power(Power::Sleep),
        ];
        for o in orders {
            let Ok(Reply::Pc(d)) = desk.call(Cmd::Pc(o.clone())).await else { panic!("no answer") };
            for said in [d.said, plain(&o)] {
                assert!(!said.contains(['{', '}', '"']) && !said.contains("Some") && !said.contains("::"), "{said}");
            }
        }
    }

    /// r33u: "it" is the last thing named for 5 minutes; after that the AI asks which.
    #[test]
    fn it_is_forgotten_after_five_minutes() {
        let discord = What::App("Discord".into());
        let mut m = PcMind { last: Some((Instant::now(), discord.clone())), ..Default::default() };
        assert_eq!(m.last(), Some(discord.clone()));
        m.last = Instant::now().checked_sub(IT_LASTS).map(|t| (t, discord));
        assert_eq!(m.last(), None);
    }
}
