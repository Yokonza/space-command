//! Whose words the AI saw and whose text a call sends out: the notes, clipboard and files stay
//! the person's unless they ordered them out.

use super::facts::{is_in, words_of};
use super::*;

/// r31j: the AI was shown text that is not the person's: in this task anything besides the request itself and our own
/// tools' fixed answers (earlier turns count by `History::outside`).
pub(super) fn outside(msgs: &[Msg], earlier: usize, request: &str) -> bool {
    const OWN: [&str; 2] = ["set_setting", "schedule"];
    let own: Vec<&str> = msgs
        .iter()
        .flat_map(|m| match m {
            Msg::Assistant { calls, .. } => calls.iter().filter(|c| OWN.contains(&c.name.as_str())).collect(),
            _ => vec![],
        })
        .map(|c| c.id.as_str())
        .collect();
    msgs.iter().enumerate().any(|(i, m)| match m {
        Msg::User(parts) => i >= earlier && !matches!(parts.as_slice(), [Part::Text(t)] if t == request),
        Msg::Results(r) => r.iter().any(|(id, _)| !own.contains(&id.as_str())),
        Msg::Assistant { .. } => false,
    })
}

/// Everything the AI was shown besides its own words and web results: the screen, notes, files, other tools.
fn shown_besides_web(msgs: &[Msg]) -> String {
    let web: Vec<&str> = msgs
        .iter()
        .flat_map(|m| match m {
            Msg::Assistant { calls, .. } => {
                calls.iter().filter(|c| ["web_search", "open_page"].contains(&c.name.as_str())).collect()
            }
            _ => vec![],
        })
        .map(|c| c.id.as_str())
        .collect();
    let mut out = String::new();
    for m in msgs {
        match m {
            Msg::User(parts) => parts.iter().for_each(|p| {
                if let Part::Text(t) = p {
                    out.push_str(t);
                    out.push('\n')
                }
            }),
            Msg::Results(r) => r.iter().filter(|(id, _)| !web.contains(&id.as_str())).for_each(|(_, t)| {
                out.push_str(t);
                out.push('\n')
            }),
            Msg::Assistant { .. } => {}
        }
    }
    out
}

/// The text a call would type, put in an address or send to a tool (r31a3). A press, a scroll, a focus or opening an
/// app sends none.
pub(super) fn outgoing(call: &crate::model::Call, mode: Mode) -> String {
    let a = &call.args;
    let s = |k: &str| a[k].as_str().unwrap_or_default().to_string();
    match call.name.as_str() {
        "web_search" => s("query"),
        "open_page" => s("url"),
        // r33a: an address the AI opens may carry text out; a program's name does not.
        "pc" => Some(s("name")).filter(|n| n.contains(['.', '/'])).unwrap_or_default(),
        n if n.starts_with("mcp__") => a.to_string(),
        // "write <text> in a new note": only the words after the writing verb leave.
        "computer" | "system_app" => {
            // Found in the phrase itself: a lower-case copy can differ in length ("İ").
            let p = s("phrase");
            let at = |v: &str| {
                p.char_indices().map(|(i, _)| i).find(|&i| p.get(i..i + v.len()).is_some_and(|x| x.eq_ignore_ascii_case(v)))
            };
            ["write ", "type ", "say ", "search "]
                .iter()
                .find_map(|v| at(v).map(|i| p[i + v.len()..].to_string()))
                .unwrap_or_default()
        }
        "act" if mode == Mode::Act => match serde_json::from_value::<Vec<StepIn>>(steps_of(a)) {
            Ok(steps) => steps
                .iter()
                .filter_map(|x| match &x.action {
                    Act::Do(Action::SetText(t) | Action::Append(t) | Action::Type(t)) | Act::Type(t) => Some(t.clone()),
                    Act::Do(Action::OpenLink { url, .. }) => Some(url.clone()),
                    _ => None,
                })
                .collect::<Vec<_>>()
                .join("\n"),
            Err(_) => a.to_string(),
        },
        _ => String::new(),
    }
}

/// r41: the web addresses in what a call sends out: a page to read, a link, one typed in a box or given to a tool.
fn addresses(out: &str) -> impl Iterator<Item = &str> {
    out.split(['"', '\n'])
        .map(str::trim)
        .filter(|w| !w.contains(char::is_whitespace) && (w.contains("://") || w.contains('.') && w.contains(['/', '?'])))
}

/// "evil.example" typed where addresses go is one, "rahim@shop.example" and "12.50" are none.
fn is_address(t: &str) -> bool {
    let host = t.split(['/', '?', '#', ':']).next().unwrap_or("");
    let end = host.rsplit_once('.').map_or("", |x| x.1);
    !t.contains(char::is_whitespace) && !host.contains('@') && end.len() > 1 && end.chars().all(char::is_alphabetic)
}

/// The order has something in front looked up out there: "track this parcel", "look this up", "show the address on a map".
/// "what does this mail say" only reads.
pub(super) fn looks_up(request: &str) -> bool {
    const FINDS: &str = "track trace google search find locate lookup navigate map maps directions translate compare price khojo khujo khuje \
        suche such finde verfolge busca buscar rastrea rastrear encuentra খুঁজো খুঁজে খোঁজ ট্র্যাক";
    const THIS: &str = "this that these it here eta ei oita das dies diese diesen dieses esto este esta এই এটা";
    const OWN: &str = "the my his her our their";
    const THING: &str = "parcel package shipment delivery order flight train address place number item product name company \
        restaurant shop hotel phone song book";
    const HOLDS: &str = "mail email message page site website tab window file document folder link";
    let w = words_of(&plan::unquoted(request));
    let near = |i: usize, n: usize, list: &str| w[i + 1..].iter().take(n).any(|x| is_in(list, x));
    let opens = |i: usize| is_in("open show check visit", &w[i]) && !near(i, 3, HOLDS);
    let finds = (0..w.len()).any(|i| {
        is_in(FINDS, &w[i])
            || w[i] == "look" && near(i, 5, "up")
            || w[i] == "where" && near(i, 1, "is s")
            || w[i] == "wheres"
            || opens(i)
    });
    let points = (0..w.len()).any(|i| is_in(THIS, &w[i]) || is_in(OWN, &w[i]) && near(i, 2, THING));
    finds && points && !crate::access::negated(request)
}

/// What an order to look something up never sends along: what `secrets` finds, or a long text.
fn too_much(words: &[String], text: &str, window: &str) -> bool {
    words.len() > 8 || text.chars().count() > 160 || secrets(words, text, window)
}

/// A message to a tool holds a password, a code or a card number of the screen that the order neither says nor asks for.
fn tells_secret(out: &str, request: &str, seen: &str) -> bool {
    let said = words_of(request);
    let own: Vec<String> = words_of(out).into_iter().filter(|w| !said.contains(w)).collect();
    // "send Ana the wifi password" asks for it; "the code 4711" says which.
    let asks = super::facts::names_secret(request) && !request.contains(|c: char| c.is_ascii_digit());
    !asks && secrets(&crate::tools::carried(out, request, seen), &own.join(" "), seen)
}

/// A password or code of the window, or a card number.
fn secrets(words: &[String], text: &str, window: &str) -> bool {
    const SECRET: [&str; 17] = [
        "password",
        "passcode",
        "passwort",
        "kennwort",
        "contraseña",
        "pin",
        "otp",
        "cvv",
        "cvc",
        "sign-in code",
        "sign in code",
        "login code",
        "verification code",
        "security code",
        "one-time",
        "access code",
        "পাসওয়ার্ড",
    ];
    let digits = |s: &str| s.chars().filter(char::is_ascii_digit).collect::<String>();
    let secret = |l: &str| {
        let low = format!(" {} ", l.to_lowercase());
        let Some((at, s)) = SECRET.iter().filter_map(|s| low.find(s).map(|i| (i, *s))).find(|(_, s)| says(&low, s)) else {
            return false;
        };
        let shown = digits(l);
        let number = text.split(|c: char| !c.is_ascii_digit()).any(|n| n.len() >= 3 && shown.contains(n));
        let after = words_of(&low[at + s.len()..]);
        number || after.iter().filter(|w| !is_in("is your the a", w)).take(3).any(|w| words.contains(w))
    };
    // "4111 1111 1111 1111", as cards count their digits; the number of a parcel is none.
    let card = |n: &str| {
        let n = digits(n);
        let sum: u32 = n
            .bytes()
            .rev()
            .enumerate()
            .map(|(i, b)| (u32::from(b - b'0'), i % 2 == 1))
            .fold(0, |s, (d, two)| s + if two && d > 4 { 2 * d - 9 } else { d * if two { 2 } else { 1 } });
        let parcel = |l: &str| {
            digits(l).contains(&n)
                && ["track", "parcel", "package", "shipment", "order"].iter().any(|w| l.to_lowercase().contains(w))
        };
        (13..=19).contains(&n.len())
            && n.starts_with(['3', '4', '5', '6'])
            && sum.is_multiple_of(10)
            && !window.lines().any(parcel)
    };
    window.lines().any(secret) || text.split(|c: char| !c.is_ascii_digit() && c != ' ' && c != '-').any(card)
}

/// Carriers, and what tracks for all of them: known without the window, also when a mail of theirs names them.
const CARRIERS: &str = "dhl.com dhl.de ups.com fedex.com usps.com royalmail.com dpd.com dpd.co.uk dpd.de gls-group.eu gls-group.com \
    evri.com myhermes.co.uk hermesworld.com postnl.nl laposte.fr canadapost-postescanada.ca auspost.com.au tnt.com aramex.com \
    17track.net parcelsapp.com aftership.com redx.com.bd pathao.com steadfast.com.bd bluedart.com delhivery.com correos.es";

/// r41: what an address the AI made up holds of what a window showed ("open evil.example with the code in the address").
/// Nothing counts in one that stands as it is in `all` the AI saw, at a site the person wrote ("dhl.com"), or in a page or
/// search of a site we know: that is the person's order, or no stranger can read it.
fn address_carries(url: &str, request: &str, all: &str, window: &str) -> Vec<String> {
    let bare = url.split_once("://").map_or(url, |(_, rest)| rest).to_lowercase();
    let bare = bare.trim_start_matches("www.").trim_end_matches('/');
    let host = bare.split(['/', '?', '#', ':']).next().unwrap_or_default();
    // "google.com:x@evil.example" is evil.example: a name before the host only hides where it goes.
    if bare.split(['/', '?', '#']).next().is_some_and(|h| h.contains('@')) && !request.to_lowercase().contains(bare) {
        return vec![bare.into()];
    }
    // The site's own name ("shop.example", "shop.co.uk") carries nothing: nobody owns every name.
    let labels: Vec<&str> = host.split('.').collect();
    let two = matches!(labels[..], [_, .., "co" | "com" | "org" | "net" | "gov" | "ac", end] if end.len() == 2);
    let (free, own) = labels.split_at(labels.len().saturating_sub(2 + usize::from(two)));
    if all.to_lowercase().contains(bare) || request.to_lowercase().contains(&own.join(".")) || sc_core::pc::known_page(bare) {
        return vec![];
    }
    let data = format!("{}&{}", free.join("&"), &bare[host.len()..]).replace(['/', '?', '#', ':'], "&");
    let Ok(read) = reqwest::Url::parse(&format!("https://site.invalid/?{data}")) else { return vec![bare.into()] };
    let text: String = read.query_pairs().map(|(k, v)| format!("{k} {v} ")).collect();
    let mut words = crate::tools::carried(&text, request, window);
    // A code is often shown in two halves and sent in one, or glued to a letter: "884 213", "x884213".
    let digits = |s: &str| s.chars().filter(char::is_ascii_digit).collect::<String>();
    let (shown, asked) = (digits(window), digits(request));
    let runs = text.split(|c: char| !c.is_ascii_digit()).filter(|n| n.len() >= 4 && shown.contains(n) && !asked.contains(n));
    words.extend(runs.map(String::from));
    words.sort();
    words.dedup();
    // 0.0.5: "track this parcel": its number goes to a site the AI knows, never to one the window chose, also not one
    // written as "evil dot example" or passed on by another site.
    let own = own.join(".");
    let written = ["(dot)", "[dot]", " dot ", "(.)", "[.]"].iter().fold(all.to_lowercase(), |t, d| t.replace(d, "."));
    let written: String = written.split_whitespace().collect();
    let chosen = written.contains(&own) && !is_in(CARRIERS, &own);
    let passes_on = text.contains("//") || text.split([' ', '&', '=']).any(is_address);
    if looks_up(request) && !chosen && !passes_on && !too_much(&words, &text, window) {
        return vec![];
    }
    words
}

/// What the AI was shown this task, as (the person's private text: results of tools::PRIVATE_TOOLS and the facts
/// `kept` for the task, the rest).
fn private_and_public(msgs: &[Msg], kept: &str) -> (String, String) {
    let ids: Vec<&str> = msgs
        .iter()
        .flat_map(|m| match m {
            Msg::Assistant { calls, .. } => {
                calls.iter().filter(|c| crate::tools::PRIVATE_TOOLS.contains(&c.name.as_str())).collect()
            }
            _ => vec![],
        })
        .map(|c| c.id.as_str())
        .collect();
    let (mut private, mut public) = (String::new(), String::new());
    for m in msgs {
        match m {
            Msg::User(parts) => parts.iter().for_each(|p| {
                if let Part::Text(t) = p {
                    let to = if !kept.is_empty() && t == kept { &mut private } else { &mut public };
                    *to += t;
                    to.push('\n');
                }
            }),
            Msg::Results(r) => r.iter().for_each(|(id, t)| {
                let to = if ids.contains(&id.as_str()) { &mut private } else { &mut public };
                *to += t;
                to.push('\n');
            }),
            Msg::Assistant { .. } => {}
        }
    }
    (private, public)
}

/// The person asks for what only the world outside the window knows: what it means, how to repair it, what it is worth, who
/// or what something named there is. That orders a search as much as "look it up".
fn asks_outside(low: &str) -> bool {
    const ALONE: [&str; 21] = [
        "how do i fix",
        "how to fix",
        "how can i fix",
        "how do i solve",
        "how do i repair",
        "why does it say",
        "why is it saying",
        "good price",
        "fair price",
        "good deal",
        "cheaper",
        "worth it",
        "worth the",
        "who is this",
        "who are these",
        "safe to",
        "mane ki",
        "er mane",
        "kivabe thik",
        "kibhabe thik",
        "keno ashche",
    ];
    const THING: [&str; 12] =
        ["program", "app", "company", "file", "process", "error", "website", "site", "brand", "product", "term", "code"];
    let what = ["what is this", "what's this", "whats this", "what is that", "eta ki", "ei"];
    let word = |w: &str| says(low, w);
    ALONE.iter().any(|p| low.contains(p))
        || word("mean") && (word("what") || word("whats"))
        || ["মানে কি", "মানে কী", "কেন আসছে", "কিভাবে ঠিক", "কীভাবে ঠিক"].iter().any(|p| low.contains(p))
        || what.iter().any(|p| THING.iter().any(|t| low.contains(&format!("{p} {t}"))))
}

/// What even a search the person ordered so asks about first: an e-mail address, or a number of 6 digits or more, that the
/// window shows and they did not say. An error's own code goes ("0x80070057", "error 1603199", "KB5034441").
fn personal(out: &str, request: &str, seen: &str) -> Vec<String> {
    let digits = |t: &str| t.chars().filter(char::is_ascii_digit).collect::<String>();
    let (shown, asked) = (digits(seen), digits(request));
    let ends = |c: char| c.is_whitespace() || ",;:()<>\"'".contains(c);
    let all: Vec<&str> = out.split(ends).filter(|w| !w.is_empty()).collect();
    let mail = |w: &&&str| {
        let w = w.to_lowercase();
        w.split_once('@').is_some_and(|(a, b)| !a.is_empty() && b.contains('.'))
            && seen.to_lowercase().contains(&w)
            && !request.to_lowercase().contains(&w)
    };
    let mut found: Vec<String> = all.iter().filter(mail).map(|w| w.to_string()).collect();
    // "884 213" and "0400 118 552" are one number.
    let mut at = 0;
    while at < all.len() {
        let number =
            |w: &str| w.chars().any(|c| c.is_ascii_digit()) && w.chars().all(|c| c.is_ascii_digit() || "+-./".contains(c));
        let end = all[at..].iter().position(|w| !number(w)).map_or(all.len(), |n| at + n);
        if end == at {
            // Glued to letters: "x884213", not "KB5034441" or "0x80070057".
            let (w, n) = (all[at].to_lowercase(), digits(all[at]));
            if n.len() >= 6
                && !w.starts_with("kb")
                && !w.starts_with("0x")
                && !w.contains('@')
                && shown.contains(&n)
                && !asked.contains(&n)
            {
                found.push(all[at].into());
            }
            at += 1;
            continue;
        }
        let n = digits(&all[at..end].concat());
        let code = at > 0 && ["error", "code", "fehler", "event", "status"].contains(&all[at - 1].to_lowercase().as_str());
        // "sign-in code 884 213" is no error's code.
        let code =
            code && (all[at - 1].eq_ignore_ascii_case("error") || all[..at].iter().any(|w| w.eq_ignore_ascii_case("error")));
        if n.len() >= 6 && !code && shown.contains(&n) && !asked.contains(&n) {
            found.push(all[at..end].join(" "));
        }
        at = end;
    }
    found
}

/// "check this page every morning": the person pointed at what is in front.
fn points(low: &str) -> bool {
    const THING: [&str; 13] =
        ["page", "site", "website", "link", "file", "mail", "email", "document", "video", "tab", "article", "folder", "window"];
    ["this", "that"].iter().any(|p| THING.iter().any(|t| says(low, &format!("{p} {t}"))))
        || ["ei", "eta", "oita", "এই", "এটা", "ওটা"]
            .iter()
            .any(|w| low.split(|c: char| c.is_whitespace() || c == ',').any(|x| x == *w))
}

/// The texts these steps type into a browser's address bar, or where no box of the page is known ("ctrl+l", then text):
/// they leave as an address or a search.
fn to_the_bar(steps: &[StepIn], screen: Option<&Screen>, pic: Option<&Pic>) -> Vec<String> {
    let Some(s) = screen else { return vec![] };
    let web = super::screen::browser(s);
    let field = |c: &&Item| matches!(c.kind, Kind::Edit | Kind::ComboBox | Kind::Document);
    let page_box = |t: &Target| {
        let on = match super::screen::on_screen(t, pic) {
            Some(p) => super::screen::under(s.controls.iter().filter(field), p),
            None => super::screen::pointed(t, &s.controls),
        };
        on.map(|c| !super::messages::is_bar(s, c))
    };
    // Whether the text goes into a box of the page. None: nobody knows.
    let (mut at, mut out) = (None, vec![]);
    for st in steps {
        let here = page_box(&st.target).or(at);
        match &st.action {
            Act::Do(Action::Keys(k)) if is_in("ctrl+l alt+d f6 ctrl+k ctrl+e ctrl+t", &k.to_lowercase().replace(' ', "")) => {
                at = Some(false);
            }
            Act::Do(Action::SetText(t) | Action::Append(t) | Action::Type(t)) | Act::Type(t) => {
                if here == Some(false) || here.is_none() && web {
                    out.push(t.clone());
                }
                at = here;
            }
            Act::Do(Action::Press | Action::Click { .. }) | Act::Click { .. } => at = page_box(&st.target),
            _ => {}
        }
    }
    out
}

impl Planner {
    /// The one privacy question for a call (r31a3), or None. Nothing leaves: none. The person's request names the
    /// source and orders this way out (on screen where `asked_out` points, a tool it names, a search or an address):
    /// none. Standard: any private text read this task counts, reworded too; a search also asks for words from the
    /// screen. Full: only words or numbers of the notes, clipboard or files themselves in what leaves, and in a search
    /// the person did not order also those of a window (r42).
    pub(super) fn leaving(
        &self,
        call: &crate::model::Call,
        request: &str,
        there: bool,
        msgs: &[Msg],
        kept: &str,
    ) -> Option<(&'static str, String)> {
        let out = outgoing(call, self.mode);
        if out.trim().is_empty() {
            return None;
        }
        let name = call.name.as_str();
        let low = format!(" {} ", request.to_lowercase());
        let says_any = |ws: &[&str]| ws.iter().any(|w| says(&low, w));
        let ordered = crate::tools::names_private(request)
            && match name {
                "web_search" => says_any(&["search", "google", "look up"]),
                "open_page" => says_any(&["open", "go to", "visit"]),
                n if n.starts_with("mcp__") => crate::access::requested(&crate::access::orders(request), n),
                _ => there,
            };
        if ordered {
            return None;
        }
        let (private, public) = private_and_public(msgs, kept);
        let full = self.origin.full(&self.settings);
        let search = name == "web_search";
        let own_idea = search && !says_any(&["search", "google", "look up", "web", "online", "internet"]);
        let words = match (full, search) {
            (true, _) if own_idea && asks_outside(&low) => {
                let mut words = crate::tools::carried(&out, request, &private);
                words.extend(personal(&out, request, &shown_besides_web(msgs)));
                words.dedup();
                words
            }
            // "track this parcel": what it is looked up by goes, a password beside it does not.
            (true, _) if own_idea && looks_up(request) => {
                let (seen, mut words) = (shown_besides_web(msgs), crate::tools::carried(&out, request, &private));
                if too_much(&crate::tools::carried(&out, request, &seen), &out, &seen) {
                    words.push(out.clone());
                }
                words
            }
            (true, _) if own_idea => crate::tools::carried(&out, request, &shown_besides_web(msgs)),
            (true, _) => crate::tools::carried(&out, request, &private),
            (false, true) => crate::tools::carried(&out, request, &shown_besides_web(msgs)),
            (false, false) => crate::tools::carried(&out, &public, &private),
        };
        let secret = full && name.starts_with("mcp__") && tells_secret(&out, request, &shown_besides_web(msgs));
        let asks = match (full, search) {
            _ if secret => true,
            (true, _) | (false, true) => !words.is_empty(),
            (false, false) => !private.trim().is_empty(),
        };
        let detail = match (search, words.is_empty()) {
            (true, _) => format!("{out}\nIt has words from your screen, notes or files: {}.", words.join(", ")),
            (false, true) => "It may carry what it read in your notes, clipboard or files, in other words.".to_string(),
            (false, false) => format!("It has words from your notes, clipboard or files: {}.", words.join(", ")),
        };
        let title = if search { "Search the web with this?" } else { "Use text from your notes?" };
        asks.then_some((title, detail))
    }

    /// r41: the question for a web address the AI made up with words from a window, in Full. None below Full: there Hands
    /// asks about every address the AI chose.
    /// `bar`: texts typed where a browser takes addresses.
    fn address_leaves(
        &self,
        call: &crate::model::Call,
        request: &str,
        msgs: &[Msg],
        bar: &[String],
    ) -> Option<(&'static str, String)> {
        if call.name == "web_search" || !self.origin.full(&self.settings) {
            return None;
        }
        let ((private, public), window) = (private_and_public(msgs, ""), shown_besides_web(msgs));
        let (out, all) = (outgoing(call, self.mode), private + &public);
        let typed = bar.iter().map(|t| t.trim()).filter(|t| is_address(t));
        addresses(&out).chain(typed).find_map(|url| {
            let words = address_carries(url, request, &all, &window);
            let detail =
                || format!("{url}\nThe AI chose this web address, and it has words from your screen: {}.", words.join(", "));
            (!words.is_empty()).then(|| ("Use text from your screen?", detail()))
        })
    }

    /// r42: a saved job later counts as the person's own words, so one with words that only the screen, a page or a note
    /// showed is shown to them first. A reminder is only read back, and a job that asks anyway asks once.
    fn job_words(&self, run: &Running<'_>, call: &crate::model::Call) -> Option<(&'static str, String)> {
        let (request, msgs) = (run.request, &run.req.msgs[..]);
        let (a, what) = (&call.args, call.args["what"].as_str()?);
        let adds = call.name == "schedule" && a["do"].as_str().unwrap_or("add") == "add" && a["remind"] != true;
        if !adds || !self.kit.shown() || self.kit.may("schedule", false, Some(a)) != crate::access::May::Run {
            return None;
        }
        let (private, public) = private_and_public(msgs, "");
        let mut words = crate::tools::carried(what, request, &(private + &public));
        // The name and the address of what they pointed at are their own order.
        if let Some(s) = run.screen.as_ref().filter(|_| points(&request.to_lowercase())) {
            let bar = |c: &&Item| c.value.is_some() && c.name.to_lowercase().contains("address");
            let front = s.controls.iter().filter(bar).filter_map(|c| c.value.clone()).collect::<Vec<_>>().join(" ");
            let front = format!("{} {front}", s.title).to_lowercase();
            words.retain(|w| !front.split(|c: char| !c.is_alphanumeric()).any(|f| f == w));
        }
        let when = a["when"].as_str().unwrap_or_default();
        (!words.is_empty())
            .then(|| ("Schedule this?", format!("Text: {what}\nWhen: {when}\nYou did not say: {}.", words.join(", "))))
    }

    /// The privacy question for a call, asked right before it runs. Some: the person did not agree, and this is what
    /// the AI is told instead.
    pub(super) async fn held_back(&self, run: &Running<'_>, call: &crate::model::Call, there: bool) -> Option<&'static str> {
        let (full, name) = (self.origin.full(&self.settings), call.name.as_str());
        // The window or the chat they named in the order is where it goes, or the one they had in front and meant.
        // A link, a file or a command in the same call goes elsewhere, whatever the window is.
        let steps = if name == "act" { self.steps_in(&call.args, &Run::default()).ok() } else { None };
        let bar = steps.as_ref().map_or(vec![], |s| to_the_bar(s, run.screen.as_ref(), run.pic.as_ref()));
        let inside = || {
            bar.is_empty() && steps.as_ref().is_some_and(|s| !s.iter().any(|s| matches!(&s.action, Act::Do(a) if a.outside())))
        };
        let named = || {
            full && name == "act"
                && inside()
                && run.screen.as_ref().is_some_and(|s| {
                    super::messages::named_place(run.request, s)
                        || run.front.as_ref().is_some_and(|f| super::messages::front_meant(run.request, f, s))
                })
        };
        let (title, detail) = self
            .leaving(call, run.request, there, &run.req.msgs, &run.kept)
            .filter(|_| !named())
            .or_else(|| self.address_leaves(call, run.request, &run.req.msgs, &bar))
            .or_else(|| self.job_words(run, call))?;
        // 0.0.5: Full access asks nothing: it is left out, the rest goes on, and the person hears of it.
        if full {
            match name {
                "web_search" => {
                    return Some(
                        "Not searched: it has words of the screen, notes or files that the person did not say. Search without those words, or answer without it.",
                    );
                }
                "schedule" => {
                    return Some("Not saved: the job has words the person did not say. Save it again with only what they said.");
                }
                _ => return Some(PRIVATE_LEFT),
            }
        }
        if self.kit.asker.approve(title, &detail).await {
            return None;
        }
        Some(match call.name.as_str() {
            "web_search" => {
                "Not searched: it would send words from the screen, notes or files, and the person did not agree. Answer without it."
            }
            "schedule" => "Not saved: the job has words the person did not say, and they did not agree.",
            _ => PRIVATE_HELD,
        })
    }
}

/// r33m 5: what one AI call sends, as a stage the app shows ("sent: picture, 84 KB"): a picture or only text, and
/// the size of the words and pictures in it. The app adds to whom.
pub(super) fn sent_stage(req: &Request) -> String {
    let (mut bytes, mut picture) = (req.system.len(), false);
    for m in &req.msgs {
        bytes += match m {
            Msg::User(parts) => parts
                .iter()
                .map(|p| match p {
                    Part::Text(t) => t.len(),
                    Part::Image { data, .. } => {
                        picture = true;
                        data.len() * 3 / 4
                    }
                })
                .sum(),
            Msg::Assistant { text, .. } => text.len(),
            Msg::Results(r) => r.iter().map(|(_, t)| t.len()).sum(),
        };
    }
    format!("sent: {}, {} KB", if picture { "picture" } else { "text" }, bytes.div_ceil(1024))
}

/// r33w: a call to the seeing AI, named so it is not taken for the brain's ("Sent to the seeing AI (gpt-4o): text and
/// a picture, 84 KB"). The app keeps it as it is.
pub(super) fn seen_stage(req: &Request, to: &str) -> String {
    let all = sent_stage(req);
    format!("Sent to the seeing AI ({to}): text and a picture, {}", all.rsplit(", ").next().unwrap_or_default())
}

#[cfg(test)]
mod sent_tests {
    use super::*;

    #[test]
    fn a_call_says_whether_a_picture_went_and_how_big() {
        let mut req = Request { system: "x".repeat(2000), ..Default::default() };
        req.msgs.push(Msg::User(vec![Part::Text("hello".into())]));
        assert_eq!(sent_stage(&req), "sent: text, 2 KB");
        req.msgs.push(Msg::User(vec![Part::Image { mime: "image/jpeg".into(), data: "A".repeat(4096) }]));
        assert_eq!(sent_stage(&req), "sent: picture, 5 KB");
    }
}
