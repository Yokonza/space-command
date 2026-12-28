//! MCP client, stdio and streamable HTTP. Only tools the person marked read-only in Settings run without asking.
//! A server's own readOnlyHint is never trusted.

use crate::model::{Lines, MAX_LINE};
use serde_json::{Value, json};
use std::process::Stdio;
use tokio::io::{AsyncBufRead, AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::process::{Child, ChildStdin, ChildStdout, Command};
use tokio::sync::Mutex;

pub const VERSION: &str = "2025-06-18";
/// Longest wait for a server to start. Calls are limited by `Kit::mcp_timeout`.
pub const START_LIMIT: std::time::Duration = std::time::Duration::from_secs(20);

#[derive(Debug, Clone)]
pub struct McpTool {
    pub name: String,
    pub about: String,
    pub schema: Value,
    /// Set only by `trust`, from the person's Settings.
    pub read_only: bool,
}

enum Wire {
    Stdio { _child: Child, io: Box<Mutex<(ChildStdin, BufReader<ChildStdout>)>> },
    Http { url: String, bearer: Option<String>, session: Mutex<Option<String>>, client: reqwest::Client },
}

pub struct Mcp {
    pub server: String,
    wire: Wire,
    next: std::sync::atomic::AtomicU64,
    pub tools: Vec<McpTool>,
}

/// Why a call failed, and whether its answer was lost: then the tool may have run all the same.
pub struct Fail {
    pub why: String,
    pub lost: bool,
}

impl Fail {
    /// The server said no, or was never reached.
    fn sure(why: String) -> Self {
        Self { why, lost: false }
    }
}

/// Lost, unless said otherwise.
impl<T: Into<String>> From<T> for Fail {
    fn from(why: T) -> Self {
        Self { why: why.into(), lost: true }
    }
}

impl Mcp {
    pub async fn stdio(server: &str, program: &str, args: &[String]) -> Result<Self, String> {
        let mut cmd = Command::new(program);
        cmd.args(args).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).kill_on_drop(true);
        // Suspended until it is in the kill-on-close job (review 8, B21).
        let mut child = crate::cli_agent::start(&mut cmd, crate::cli_agent::tie)
            .map_err(|e| format!("Could not start MCP server {server}: {e}"))?;
        let stdin = child.stdin.take().ok_or("no stdin")?;
        let lines = BufReader::new(child.stdout.take().ok_or("no stdout")?);
        Self::start(server, Wire::Stdio { _child: child, io: Box::new(Mutex::new((stdin, lines))) }).await
    }

    pub async fn http(server: &str, url: &str, bearer: Option<String>) -> Result<Self, String> {
        let _ = crate::model::http(""); // installs the TLS provider
        // The person chose this address, local ones too. Redirects are never followed.
        let b = reqwest::Client::builder().redirect(reqwest::redirect::Policy::none());
        let client = if sc_core::near::near(url) { b.no_proxy() } else { b }.build().map_err(|e| e.to_string())?;
        let wire = Wire::Http { url: url.into(), bearer, session: Mutex::new(None), client };
        Self::start(server, wire).await
    }

    async fn start(server: &str, wire: Wire) -> Result<Self, String> {
        tokio::time::timeout(START_LIMIT, Self::handshake(server, wire))
            .await
            .map_err(|_| format!("MCP server {server} did not start in time."))?
    }

    async fn handshake(server: &str, wire: Wire) -> Result<Self, String> {
        let mut m = Self { server: server.into(), wire, next: 1.into(), tools: vec![] };
        let init = json!({"protocolVersion": VERSION, "capabilities": {}, "clientInfo": {"name": "space-command", "version": env!("CARGO_PKG_VERSION")}});
        m.request("initialize", init).await.map_err(|f| f.why)?;
        m.send(json!({"jsonrpc": "2.0", "method": "notifications/initialized"})).await?;
        let mut cursor: Option<String> = None;
        loop {
            let params = cursor.as_ref().map_or(json!({}), |c| json!({"cursor": c}));
            let r = m.request("tools/list", params).await.map_err(|f| f.why)?;
            for t in r["tools"].as_array().into_iter().flatten() {
                m.tools.push(McpTool {
                    name: t["name"].as_str().unwrap_or("").into(),
                    about: t["description"].as_str().unwrap_or("").into(),
                    schema: if t["inputSchema"].is_object() { t["inputSchema"].clone() } else { json!({"type": "object"}) },
                    read_only: false,
                });
            }
            cursor = r["nextCursor"].as_str().map(String::from);
            if cursor.is_none() || m.tools.len() > 500 {
                break;
            }
        }
        Ok(m)
    }

    /// Marks the tools the person listed in Settings (comma separated) as read-only: they run without asking.
    pub fn trust(&mut self, names: &str) {
        let names: Vec<&str> = names.split(',').map(str::trim).collect();
        for t in &mut self.tools {
            t.read_only = names.contains(&t.name.as_str());
        }
    }

    /// Text of the tool's answer. The caller asks for approval first when needed.
    pub async fn call(&self, tool: &str, args: Value) -> Result<String, Fail> {
        let r = self.request("tools/call", json!({"name": tool, "arguments": args})).await?;
        let text: Vec<&str> = r["content"].as_array().into_iter().flatten().filter_map(|c| c["text"].as_str()).collect();
        let text = if text.is_empty() { r["structuredContent"].to_string() } else { text.join("\n") };
        if r["isError"] == true { Err(Fail::sure(text)) } else { Ok(text) }
    }

    async fn request(&self, method: &str, params: Value) -> Result<Value, Fail> {
        let id = self.next.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let msg = json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params});
        let answer = match &self.wire {
            Wire::Stdio { io, .. } => {
                let mut io = io.lock().await;
                io.0.write_all(format!("{msg}\n").as_bytes()).await.map_err(|e| e.to_string())?;
                io.0.flush().await.map_err(|e| e.to_string())?;
                answer(&mut io.1, id).await?
            }
            Wire::Http { .. } => self.post(&msg, Some(id)).await?,
        };
        if let Some(e) = answer.get("error") {
            return Err(Fail::sure(format!("MCP server {}: {}", self.server, e["message"].as_str().unwrap_or("error"))));
        }
        Ok(answer["result"].clone())
    }

    async fn send(&self, msg: Value) -> Result<(), String> {
        match &self.wire {
            Wire::Stdio { io, .. } => {
                let mut io = io.lock().await;
                io.0.write_all(format!("{msg}\n").as_bytes()).await.map_err(|e| e.to_string())
            }
            Wire::Http { .. } => self.post(&msg, None).await.map(|_| ()).map_err(|f| f.why),
        }
    }

    async fn post(&self, msg: &Value, id: Option<u64>) -> Result<Value, Fail> {
        let Wire::Http { url, bearer, session, client } = &self.wire else { unreachable!() };
        let mut rb = client
            .post(url)
            .header("Accept", "application/json, text/event-stream")
            .header("MCP-Protocol-Version", VERSION)
            .json(msg);
        if let Some(s) = session.lock().await.as_ref() {
            rb = rb.header("Mcp-Session-Id", s);
        }
        if let Some(b) = bearer {
            rb = rb.bearer_auth(b);
        }
        let mut resp =
            rb.send().await.map_err(|e| Fail { lost: !e.is_connect(), why: format!("Could not reach MCP server: {e}") })?;
        if let Some(s) = resp.headers().get("mcp-session-id").and_then(|v| v.to_str().ok()) {
            *session.lock().await = Some(s.to_string());
        }
        if !resp.status().is_success() {
            return Err(Fail { lost: !resp.status().is_client_error(), why: format!("MCP server answered {}", resp.status()) });
        }
        let Some(id) = id else { return Ok(Value::Null) };
        let sse =
            resp.headers().get("content-type").and_then(|v| v.to_str().ok()).is_some_and(|c| c.starts_with("text/event-stream"));
        let (mut total, mut body, mut lines) = (0, Vec::new(), Lines::default());
        while let Some(chunk) = resp.chunk().await.map_err(|e| e.to_string())? {
            total += chunk.len();
            if total > MAX_ANSWER {
                return Err(TOO_MUCH.into());
            }
            if !sse {
                body.extend_from_slice(&chunk);
                continue;
            }
            for l in lines.push(&chunk).map_err(|_| TOO_MUCH)? {
                if let Some(v) = l.strip_prefix("data:").and_then(|d| serde_json::from_str::<Value>(d.trim()).ok())
                    && v["id"] == id
                {
                    return Ok(v);
                }
            }
        }
        if !sse {
            return serde_json::from_slice(&body).map_err(|e| e.to_string().into());
        }
        Err("The MCP server ended without an answer.".into())
    }
}

/// One answer from an MCP server, with everything it sends before it, may not be bigger than this.
const MAX_ANSWER: usize = 32 << 20;
const TOO_MUCH: &str = "The MCP server sent too much at once, so I stopped reading it.";

/// Reads stdio lines until the answer to `id`, within the line and answer limits (review 8, bug 21).
async fn answer(r: &mut (impl AsyncBufRead + Unpin), id: u64) -> Result<Value, String> {
    let (mut total, mut line) = (0, Vec::new());
    loop {
        line.clear();
        let n = (&mut *r).take(MAX_LINE as u64 + 1).read_until(b'\n', &mut line).await.map_err(|e| e.to_string())?;
        if n == 0 {
            return Err("The MCP server closed.".into());
        }
        total += n;
        if n > MAX_LINE || total > MAX_ANSWER {
            return Err(TOO_MUCH.into());
        }
        if let Ok(v) = serde_json::from_slice::<Value>(&line)
            && v["id"] == id
            && v.get("method").is_none()
        {
            return Ok(v);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn stdio_answers_are_bounded() {
        let ok = b"{\"method\":\"note\"}\n{\"id\":2}\n{\"id\":1}\n".to_vec();
        assert_eq!(answer(&mut &ok[..], 1).await.unwrap()["id"], 1);
        let long = vec![b'x'; MAX_LINE + 1];
        assert_eq!(answer(&mut &long[..], 1).await.unwrap_err(), TOO_MUCH, "one endless line");
        let many = b"{\"id\":9}\n".repeat(MAX_ANSWER / 9 + 1);
        assert_eq!(answer(&mut &many[..], 1).await.unwrap_err(), TOO_MUCH, "lines that never answer");
        assert_eq!(answer(&mut &b""[..], 1).await.unwrap_err(), "The MCP server closed.");
    }
}
