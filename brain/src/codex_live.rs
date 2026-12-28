//! Codex's own app server (`codex app-server`, JSON lines over stdin and stdout), kept running so an answer starts
//! in about 1.3 s: each request is a new, unsaved thread in our empty folder, read only, with no approvals.
//! The person's own MCP servers are turned off for these threads by name (`--ignore-user-config` has no
//! app-server form), and the model is Codex's own default, not the person's coding choice.

use crate::cli_agent::{QUIET_WAIT, TALK_WAIT, next_line, send};
use crate::model::{CANCELLED, Cancel, Collect, OnText};
use serde_json::{Value, json};
use std::path::Path;
use std::time::Duration;
#[cfg(test)]
use std::time::Instant;
use tokio::io::BufReader;
use tokio::process::{ChildStdin, ChildStdout};

const SYSTEM: &str = "You answer for another program. Do exactly what the message asks, in the form it asks for, and nothing else. You have no tools.";

pub struct Live {
    child: crate::cli_agent::Whole,
    stdin: ChildStdin,
    lines: BufReader<ChildStdout>,
    id: u64,
    /// What every thread starts with: model, folder, read only, MCP servers off.
    thread: Value,
}

impl Live {
    pub(crate) async fn start(mut child: crate::cli_agent::Whole, dir: &Path, model: Option<&str>) -> Result<Self, String> {
        let names = mcp_names().ok_or("An MCP server in Codex's config cannot be turned off by name.")?;
        let stdin = child.stdin.take().ok_or("no stdin")?;
        let lines = BufReader::new(child.stdout.take().ok_or("no stdout")?);
        let mut l = Self { child, stdin, lines, id: 0, thread: Value::Null };
        l.call(
            "initialize",
            json!({"clientInfo": {"name": "space-command", "version": env!("CARGO_PKG_VERSION")}, "capabilities": null}),
        )
        .await?;
        l.write(&json!({"method": "initialized"})).await?;
        let model = match model {
            Some(m) => m.to_string(),
            None => default_model(&l.call("model/list", json!({})).await?).ok_or("Codex named no model.")?,
        };
        let off: serde_json::Map<String, Value> =
            names.into_iter().map(|n| (format!("mcp_servers.{n}.enabled"), json!(false))).collect();
        l.thread = json!({"model": model, "cwd": dir, "sandbox": "read-only", "approvalPolicy": "never", "ephemeral": true, "baseInstructions": SYSTEM, "config": off});
        Ok(l)
    }

    pub fn running(&mut self) -> bool {
        matches!(self.child.try_wait(), Ok(None))
    }

    /// One answer: (full text, time to the first words). Speech stops before a CALLS line.
    pub async fn ask(&mut self, text: &str, on_text: OnText<'_>, cancel: &Cancel) -> Result<(String, Option<Duration>), String> {
        let t = self.call("thread/start", self.thread.clone()).await?;
        let thread = t["thread"]["id"].as_str().ok_or("Codex started no thread.")?.to_string();
        let mut c = Collect::new(on_text);
        let input = json!([{"type": "text", "text": text, "text_elements": []}]);
        self.id += 1;
        // Low effort: these are short planning turns, and thinking long only delays the first word.
        self.write(
            &json!({"id": self.id, "method": "turn/start", "params": {"threadId": thread, "input": input, "effort": "low"}}),
        )
        .await?;
        let (mut all, mut shown) = (String::new(), 0);
        loop {
            let v = tokio::select! {
                v = self.next() => v?,
                _ = cancel.wait() => return Err(CANCELLED.into()),
            };
            match v["method"].as_str() {
                Some("item/agentMessage/delta") => {
                    all.push_str(v["params"]["delta"].as_str().unwrap_or(""));
                    let mut stop = all.find("CALLS:").unwrap_or(all.len().saturating_sub(6));
                    while !all.is_char_boundary(stop) {
                        stop -= 1;
                    }
                    if stop > shown {
                        c.text(&all[shown..stop]);
                        shown = stop;
                    }
                }
                Some("error") if v["params"]["willRetry"] != true => {
                    return Err(format!("codex: {}", v["params"]["error"]["message"].as_str().unwrap_or("it stopped")));
                }
                Some("turn/completed") => break,
                _ if v.get("id").is_some_and(|i| i.as_u64() == Some(self.id)) && v.get("error").is_some() => {
                    return Err(format!("codex: {}", v["error"]["message"].as_str().unwrap_or("it refused the request")));
                }
                _ => {}
            }
        }
        if all.trim().is_empty() {
            return Err("codex gave no answer.".into());
        }
        let said = crate::cli_agent::split_calls(&all).0;
        if let Some(rest) = said.strip_prefix(&all[..shown]) {
            c.text(rest);
        }
        Ok((all, c.first))
    }

    async fn write(&mut self, v: &Value) -> Result<(), String> {
        send(&mut self.stdin, format!("{v}\n").as_bytes(), &Cancel::default(), TALK_WAIT)
            .await
            .map_err(|e| format!("Could not talk to codex: {e}"))
    }

    async fn next(&mut self) -> Result<Value, String> {
        loop {
            let line = next_line(&mut self.lines, QUIET_WAIT).await?.ok_or("codex ended.")?;
            if let Ok(v) = serde_json::from_slice::<Value>(&line) {
                return Ok(v);
            }
        }
    }

    /// A request and its answer; notifications in between are passed over.
    async fn call(&mut self, method: &str, params: Value) -> Result<Value, String> {
        self.id += 1;
        self.write(&json!({"id": self.id, "method": method, "params": params})).await?;
        loop {
            let v = self.next().await?;
            if v["id"].as_u64() == Some(self.id) && v.get("method").is_none() {
                return match v.get("error") {
                    Some(e) => Err(format!("codex: {}", e["message"].as_str().unwrap_or("it refused"))),
                    None => Ok(v["result"].clone()),
                };
            }
        }
    }
}

/// The model Codex itself marks as its default.
fn default_model(list: &Value) -> Option<String> {
    let all = list["data"].as_array()?;
    let m = all.iter().find(|m| m["isDefault"] == true).or(all.first())?;
    m["model"].as_str().or(m["id"].as_str()).map(String::from)
}

/// The names of the person's MCP servers (`[mcp_servers.<name>]` in Codex's config), only to turn them off here.
/// None when one is written in a way this does not read: it would stay on, so the one-off way is used, which
/// ignores the whole config.
fn mcp_names() -> Option<Vec<String>> {
    let home = std::env::var_os("CODEX_HOME")
        .map(std::path::PathBuf::from)
        .or_else(|| std::env::var_os("USERPROFILE").map(|h| std::path::PathBuf::from(h).join(".codex")));
    let text = home.and_then(|h| std::fs::read_to_string(h.join("config.toml")).ok()).unwrap_or_default();
    names_in(&text)
}

fn names_in(toml: &str) -> Option<Vec<String>> {
    let mut v = vec![];
    for l in toml.lines().map(str::trim).filter(|l| !l.starts_with('#') && l.contains("mcp_servers")) {
        let name = l.strip_prefix("[mcp_servers.")?.split(']').next()?.split('.').next()?;
        if name.is_empty() || !name.chars().all(|c| c.is_ascii_alphanumeric() || "-_".contains(c)) {
            return None;
        }
        v.push(name.to_string());
    }
    v.dedup();
    Some(v)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mcp_servers_are_named_from_the_config_and_the_default_model_is_codexs_own() {
        let toml = "model = \"x\"\n[mcp_servers.files]\ncommand = \"a\"\n[mcp_servers.files.env]\nK = \"v\"\n[mcp_servers.my-db]\n# mcp_servers\n";
        assert_eq!(names_in(toml).unwrap(), ["files", "my-db"]);
        // One it cannot name would stay on for our threads: then Codex's app server is not used at all.
        for odd in [
            "[mcp_servers.\"odd name\"]",
            "mcp_servers.x.command = \"a\"",
            "mcp_servers = { x = { command = \"a\" } }",
            "[profiles.p.mcp_servers.x]",
        ] {
            assert_eq!(names_in(&format!("{toml}{odd}\n")), None, "{odd}");
        }
        let list = json!({"data": [{"model": "a"}, {"model": "b", "isDefault": true}]});
        assert_eq!(default_model(&list).as_deref(), Some("b"));
        assert_eq!(default_model(&json!({"data": [{"id": "c"}]})).as_deref(), Some("c"));
    }

    /// Real run with this PC's signed-in Codex: `cargo test -p sc-brain codex_live -- --ignored --nocapture`.
    #[tokio::test]
    #[ignore]
    async fn codex_answers_warm_in_under_two_seconds() {
        let a = crate::cli_agent::CliAgent::new(crate::cli_agent::Agent::Codex, None).unwrap();
        let req = crate::model::Request {
            system: "Answer in one short sentence.".into(),
            msgs: vec![crate::model::Msg::User(vec![crate::model::Part::Text("What is the capital of France?".into())])],
            max_tokens: 64,
            ..Default::default()
        };
        let t = Instant::now();
        crate::model::Model::warm(&a).await;
        println!("warm {:?}", t.elapsed());
        let mut firsts = vec![];
        for i in 0..5 {
            let t = Instant::now();
            let r = crate::model::Model::ask(&a, &req, &mut |_| {}, &Cancel::default()).await.unwrap();
            println!("ask {i}: first word {:?}, all {:?}: {}", r.first_token, t.elapsed(), r.text.trim());
            firsts.push(r.first_token.unwrap());
        }
        firsts.sort();
        assert!(firsts[2] < Duration::from_secs(2), "median first word {:?}", firsts[2]);
        crate::model::Model::stop(&a).await;
    }
}
