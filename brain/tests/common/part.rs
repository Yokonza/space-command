//! A stand-in for the local AI that is asked one part of an order at a time (r42, B5).
use sc_brain::model::{Msg, Part, Request};
use serde_json::{Value, json};
use std::collections::VecDeque;
use std::sync::Mutex;

/// Works off scripted lists of steps: a part gets the next step that shares a word with it (`[a, b]`: both at once), the same
/// part asked again the same answer until told that it did not work, and a part no step belongs to gets none.
#[derive(Default)]
pub struct ByPart(Mutex<Now>);

#[derive(Default)]
struct Now {
    list: String,
    steps: VecDeque<Value>,
    last: (String, Value),
    given: Vec<Value>,
    label: String,
}

pub fn text_of(r: &Request) -> String {
    let of = |m: &Msg| match m {
        Msg::User(p) => p.iter().filter_map(|x| if let Part::Text(t) = x { Some(t.as_str()) } else { None }).collect(),
        _ => String::new(),
    };
    r.msgs.iter().map(of).collect::<Vec<_>>().join("\n")
}

/// "write|Body|hi", "press|Bold", "close", "copy|Body|Bill: Customer", "" (no step), "press|Bold + press|Bold" (one part).
pub fn list(steps: &[&str]) -> String {
    let one = |s: &str| {
        let p: Vec<&str> = s.trim().split('|').collect();
        match p.as_slice() {
            ["copy", c, f] => json!({"do": "copy", "control": c, "from": f}),
            [d, c, t] => json!({"do": d, "control": c, "text": t}),
            [d, c] => json!({"do": d, "control": c}),
            _ => json!({"do": p[0]}),
        }
    };
    let part = |s: &&str| match s.is_empty() {
        true => json!([]),
        false => s.split(" + ").map(one).collect(),
    };
    json!({"steps": steps.iter().map(part).collect::<Vec<Value>>()}).to_string()
}

fn flat(t: &str) -> String {
    t.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" ")
}

/// The order's words, each with the part whose text or control (`known`) has it; any other word goes to the next such part.
pub fn split(order: &str, known: &[String]) -> Vec<String> {
    let known: Vec<String> = known.iter().map(|k| format!(" {} ", flat(k))).collect();
    let (mut own, mut wait, mut last) = (vec![String::new(); known.len()], String::new(), 0);
    for w in order.split_whitespace() {
        wait += &format!("{w} ");
        let has = |i: &usize| !flat(w).is_empty() && known[*i].contains(&format!(" {} ", flat(w)));
        if let Some(i) = (last..known.len()).chain(0..last).find(has) {
            own[i] += &std::mem::take(&mut wait);
            last = i;
        }
    }
    own[last] += &wait;
    own.iter().map(|w| w.trim().to_string()).collect()
}

/// One entry of the list of parts, as the AI answers it.
pub fn entry(words: &str, does: &str, control: &str, text: &str) -> Value {
    let value = match does {
        "write" | "add" => text,
        "choose" if control != text => text,
        "compose" => "(own)",
        "clear" => "(empty)",
        "forbid" => "(not)",
        "on" | "off" => does,
        _ => "",
    };
    json!({"words": words, "control": if does == "other" { "" } else { control }, "value": value})
}

/// The order's parts as an AI names them that reads it as the scripted steps do. None: another question.
pub fn parts(r: &Request, script: &Mutex<VecDeque<String>>) -> Option<String> {
    let asked = text_of(r);
    // Which other window the order takes a value from: none, unless the script says so.
    if r.system.starts_with("A person gives an order for the window in front") {
        let own =
            script.lock().unwrap().iter().find(|a| a.starts_with(r#"{"from":"#) && asked.contains(&a[9..a.len() - 2])).cloned();
        // By its number in the list, as asked.
        let title = own.map(|a| serde_json::from_str::<Value>(&a).unwrap()["from"].as_str().unwrap().to_string());
        let n = title.and_then(|t| asked.lines().find_map(|l| l.split_once(". ").filter(|l| l.1 == t).map(|l| l.0.to_string())));
        return Some(json!({"from": n.unwrap_or("none".into())}).to_string());
    }
    let order = asked.split("Order: ").nth(1).filter(|_| r.system.starts_with("A person gave an order for the window below"))?;
    let script = script.lock().unwrap();
    // A list of parts in the script is this AI's own reading.
    if let Some(own) = script.iter().find(|a| a.starts_with(r#"{"parts""#)) {
        return Some(own.clone());
    }
    let one = |s: &Value| if s.is_array() { s.as_array().unwrap().clone() } else { vec![s.clone()] };
    let mut steps: Vec<Value> = vec![];
    // Each list the script still holds adds what those before it left out.
    for l in script.iter().filter(|a| a.starts_with(r#"{"steps""#)) {
        let list: Vec<Value> =
            serde_json::from_str::<Value>(l).unwrap()["steps"].as_array().unwrap().iter().flat_map(one).collect();
        let new: Vec<Value> = list.into_iter().filter(|s| !steps.contains(s)).collect();
        steps.extend(new);
    }
    let of = |s: &Value, k: &str| s[k].as_str().unwrap_or("").to_string();
    let known: Vec<String> = steps.iter().map(|s| ["do", "control", "text", "from"].map(|k| of(s, k)).join(" ")).collect();
    let part = |(s, words): (&Value, String)| {
        let (text, does) = (of(s, "text"), of(s, "do"));
        let said = format!(" {} ", flat(order)).contains(&format!(" {} ", flat(&text)));
        let does = match does.as_str() {
            "write" | "set" if said => "write",
            "write" | "set" | "copy" => "compose",
            "tick" => "on",
            "untick" => "off",
            "clear" | "press" | "choose" => &does,
            _ => "other",
        };
        entry(&words, does, &of(s, "control"), &text)
    };
    if steps.is_empty() {
        return Some("{}".into());
    }
    Some(json!({"parts": steps.iter().zip(split(order, &known)).map(part).collect::<Vec<_>>()}).to_string())
}

impl ByPart {
    /// Its answer to a question of the loop; None: another question. `script` holds the lists still to come.
    pub fn answer(&self, r: &Request, script: &Mutex<VecDeque<String>>) -> Option<String> {
        let (asked, mut now) = (text_of(r), self.0.lock().unwrap());
        let after = |key: &str| asked.split(key).nth(1).map(|t| t.lines().next().unwrap_or("").to_string());
        if r.system.starts_with("Give the one value") {
            let lines: Vec<&str> = asked.lines().collect();
            let at = lines.iter().position(|l| l.starts_with(&now.label))?;
            let own = lines[at][now.label.len()..].trim_start_matches(':').trim();
            return Some(json!({"value": if own.is_empty() { lines[at + 1] } else { own }}).to_string());
        }
        if r.system.starts_with("A person gave an order for a window. You see one part") {
            let (part, button) = (after("The part: ")?.to_lowercase(), after("The button: ")?.to_lowercase());
            return Some(json!({"asked": part.contains(button.split(' ').next()?)}).to_string());
        }
        let part = after("The part to do now: ").filter(|_| r.system.starts_with("You carry out one part"))?;
        if part == now.last.0 && !asked.contains("did not work") {
            return Some(now.last.1.to_string());
        }
        let words = |t: &str| t.to_lowercase().split(|c: char| !c.is_alphanumeric()).map(String::from).collect::<Vec<_>>();
        let said = words(&part);
        let of = |s: &Value| {
            let all = if s.is_array() { s.as_array().unwrap().clone() } else { vec![s.clone()] };
            let has = |s: &Value, k: &str| words(s[k].as_str().unwrap_or("")).iter().any(|w| !w.is_empty() && said.contains(w));
            all.iter().any(|s| ["do", "control", "text", "from"].iter().any(|k| has(s, k)))
        };
        let next = loop {
            if let Some(i) = now.steps.iter().position(of) {
                break now.steps.remove(i);
            }
            let mut script = script.lock().unwrap();
            let Some(i) = script.iter().position(|a| a.starts_with(r#"{"steps""#)) else {
                // An earlier step named once more, as such an AI does.
                break now.given.iter().find(|s| of(s)).cloned();
            };
            let list = script.remove(i).unwrap();
            if list != now.list {
                now.steps = serde_json::from_str::<Value>(&list).unwrap()["steps"].as_array().unwrap().clone().into();
                now.list = list;
            }
        };
        now.given.extend(next.clone());
        let next = match next {
            Some(Value::Array(all)) => all,
            one => one.into_iter().collect(),
        };
        let mut steps = vec![];
        for s in &next {
            let (text, mut from) = (s["text"].as_str().unwrap_or("").to_string(), String::new());
            let value = match s["do"].as_str().unwrap() {
                "write" | "set" => text,
                "clear" => "(empty)".into(),
                "tick" => "on".into(),
                "untick" => "off".into(),
                "copy" => {
                    let (window, label) = s["from"].as_str().unwrap().split_once(": ").unwrap();
                    let others = after("Other windows: ").unwrap_or_default();
                    from = others.split("; ").find(|t| t.starts_with(window)).unwrap_or("").into();
                    now.label = label.into();
                    label.into()
                }
                _ => String::new(),
            };
            let control = match s["do"].as_str().unwrap() {
                "undo" => "(take back the last step)",
                "close" => "(close this window)",
                _ => s["control"].as_str().unwrap(),
            };
            steps.push(json!({"control": control, "value": value, "from": from}));
        }
        now.last = (part, json!({"steps": steps}));
        Some(now.last.1.to_string())
    }
}
