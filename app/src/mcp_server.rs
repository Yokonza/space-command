//! `space-command --mcp`: a small MCP server on standard input and output, for other agents.
//! Every step goes through Hands, with the same rules, journal, proof and approvals as the app:
//! a yes still comes only from the person at the screen. What the agent sends is never a yes.
//! While the app is open it owns the screen, so `--mcp` only carries the lines to it over a private pipe (A3).

use crate::app::{App, Origin, Ui, lock};
use sc_brain::desk::Desk;
use sc_brain::model::Cancel;
use sc_brain::planner::{screen_text, step_schemas};
use sc_core::protocol::{Act, Cmd, Reply, Target};
use sc_core::step::{Action, Expect};
use sc_hands::pipe::{Line, PREFIX, Pipe, same_secret};
use serde::Deserialize;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

/// Draws nothing: each `ask` gets its own reply through `App::ask_for`.
struct Quiet;

impl Ui for Quiet {
    fn emit(&self, _: &str, _: Value) {}
    fn show_main(&self, _: &str) {}
    fn show_bar(&self, _: bool) {}
    fn show_overlay(&self, _: bool) {}
    fn refresh(&self, _: &crate::store::AppState) {}
}

#[derive(Deserialize)]
struct StepIn {
    target: Target,
    action: Act,
    #[serde(default)]
    expect: Option<Expect>,
}

struct Server {
    app: Arc<App>,
    /// The newest read_window: (read, window). Numbers in do_step come from it.
    read: Mutex<Option<(u64, u64)>>,
    /// Ends what this agent started, never the person's or another agent's; a new one after each stop.
    halt: Mutex<Arc<Cancel>>,
    /// The person's app starts, so this process gives way to it.
    yields: Arc<Cancel>,
}

const YIELDED: &str = "Stopped: the person opened Space Command.";

/// Only the person's own words vouch for a program, a link or a command, never another agent's.
fn not_the_persons(act: &mut Act) {
    // Every action by name: a new one must say here whether it carries the person's word.
    let Act::Do(a) = act else { return };
    match a {
        Action::OpenApp { by_person, .. } | Action::OpenLink { by_person, .. } | Action::RunCommand { by_person, .. } => {
            *by_person = false
        }
        Action::Press
        | Action::SetText(_)
        | Action::SetSwitch(_)
        | Action::Select
        | Action::Scroll { .. }
        | Action::Keys(_)
        | Action::Click { .. }
        | Action::Hover { .. }
        | Action::Drag { .. }
        | Action::HoldKeys { .. }
        | Action::HoldButton { .. }
        | Action::Type(_)
        | Action::Wheel { .. }
        | Action::Window(_)
        | Action::Append(_)
        | Action::Rename { .. }
        | Action::File(_) => {}
    }
}

pub fn tools() -> Value {
    let (target, action, expect) = step_schemas();
    json!([
        {"name": "read_window", "description": "Reads the window in front as numbered controls. Read only.",
         "inputSchema": {"type": "object", "properties": {}}},
        {"name": "do_step", "description": "Does one step in the window from the newest read_window, through Space Command's rules. Serious steps ask the person at the screen; no answer is no. Numbers from an older reading are refused.",
         "inputSchema": {"type": "object", "properties": {"target": target, "action": action, "expect": expect}, "required": ["target", "action"]}},
        {"name": "ask", "description": "Gives a whole request to Space Command and returns its reply. It runs as another agent's request, not the person's: in Standard access even when Full is on, and serious steps ask the person at the screen. No answer is no.",
         "inputSchema": {"type": "object", "properties": {"text": {"type": "string"}}, "required": ["text"]}},
        {"name": "stop", "description": "Stops what you asked Space Command to do. The person's own requests go on.", "inputSchema": {"type": "object", "properties": {}}},
    ])
}

impl Server {
    fn new(app: Arc<App>) -> Self {
        Self { app, read: Mutex::default(), halt: Mutex::default(), yields: Arc::default() }
    }

    fn halt(&self) {
        std::mem::take(&mut *lock(&self.halt)).cancel();
    }

    async fn call(&self, name: &str, args: &Value) -> Result<String, String> {
        let s = self.app.state();
        let paused = s.paused;
        match name {
            // The agent that asks is usually not on this PC.
            "read_window" | "do_step" | "ask" if s.settings["privacy"]["device_only"] == true => {
                Err("Space Command is set to Only this PC, so it does not answer other agents.".into())
            }
            "read_window" => match self.app.agents_turn(self.app.hands.call(Cmd::Read { window: None })).await?? {
                Reply::Controls { read, window, title, program, controls } => {
                    *lock(&self.read) = Some((read, window));
                    Ok(screen_text(window, &title, &program, &controls))
                }
                other => Err(format!("Hands gave an odd answer: {other:?}")),
            },
            "do_step" if paused => Err("Space Command is paused. The person must resume it first.".into()),
            "do_step" => {
                let Some((read, window)) = *lock(&self.read) else { return Err("Call read_window first.".into()) };
                let mut s: StepIn =
                    serde_json::from_value(args.clone()).map_err(|e| format!("That step is not in the right form: {e}"))?;
                not_the_persons(&mut s.action);
                let task = format!("mcp{}", sc_core::new_id());
                let h = &self.app.hands;
                let halt = lock(&self.halt).clone();
                let work = async {
                    h.begin(&task, "A step from another agent", 1, window, Origin::Agent, "").await?;
                    let mut step = std::pin::pin!(h.call(Cmd::Step {
                        task: task.clone(),
                        n: 1,
                        read: Some(read),
                        window,
                        target: s.target,
                        action: s.action,
                        expect: s.expect,
                    }));
                    let result = tokio::select! {
                        r = &mut step => r,
                        _ = halt.wait() => {
                            self.app.stop_agents_step().await;
                            step.await
                        }
                    };
                    Ok::<_, String>((result, h.call(Cmd::End { task, planned: 1 }).await))
                };
                let (result, end) = self.app.agents_turn(work).await??;
                let result = match result?.opened().0 {
                    Reply::Step(r) => format!("{r:?}"),
                    other => format!("{other:?}"),
                };
                // Only a proven Done is a success; anything else comes back as an error the caller must see (review 7, #8).
                let done = matches!(end, Ok(Reply::Ended { outcome: sc_core::result::Outcome::Done, .. }));
                let outcome = match end {
                    Ok(Reply::Ended { outcome, .. }) => format!("{outcome:?}"),
                    _ => "Unknown: please read the window".into(),
                };
                let said = format!("Step: {result}. Outcome: {outcome}. Call read_window again before the next step.");
                if done { Ok(said) } else { Err(said) }
            }
            "ask" => {
                let (app, text) = (self.app.clone(), args["text"].as_str().unwrap_or("").to_string());
                let halt = lock(&self.halt).clone();
                let (tx, rx) = tokio::sync::oneshot::channel();
                // On its own: this task also runs what waits in line after it, which a stop here must not end.
                let run = tokio::spawn(async move { app.ask_for(&text, Some(tx)).await });
                let answer = async {
                    match rx.await {
                        Ok(r) => r,
                        Err(_) => Err(match run.await {
                            Ok(Err(e)) => e,
                            _ => "It was stopped before it ran.".into(),
                        }),
                    }
                };
                // The answer dropped unread ends the request, waiting or running (`ask_at`).
                tokio::select! {
                    r = answer => r,
                    _ = halt.wait() => Err("Stopped.".into()),
                }
            }
            "stop" => {
                self.halt();
                Ok("Stopped.".into())
            }
            _ => Err(format!("There is no tool called {name}.")),
        }
    }

    /// One JSON-RPC message in, at most one out.
    async fn handle(&self, msg: Value) -> Option<Value> {
        let id = msg.get("id")?.clone();
        let result = match msg["method"].as_str().unwrap_or("") {
            "initialize" => json!({
                "protocolVersion": msg["params"]["protocolVersion"].as_str().unwrap_or("2025-06-18"),
                "capabilities": {"tools": {}},
                "serverInfo": {"name": "space-command", "version": env!("CARGO_PKG_VERSION")},
            }),
            "ping" => json!({}),
            "tools/list" => json!({"tools": tools()}),
            "tools/call" => {
                let p = &msg["params"];
                let (text, error) = match self.call(p["name"].as_str().unwrap_or(""), &p["arguments"]).await {
                    Ok(t) => (t, false),
                    Err(e) if self.yields.is_on() => {
                        (format!("{YIELDED} {}", e.trim_start_matches("Stopped.")).trim().into(), true)
                    }
                    Err(e) => (e, true),
                };
                json!({"content": [{"type": "text", "text": text}], "isError": error})
            }
            m => {
                return Some(json!({"jsonrpc": "2.0", "id": id, "error": {"code": -32601, "message": format!("No method {m}")}}));
            }
        };
        Some(json!({"jsonrpc": "2.0", "id": id, "result": result}))
    }
}

/// Its own reply, even when it waits in line behind another request (review 4, point 15).
/// A failure stays a failure, so MCP marks it `isError` (review 5, point 15).
pub(crate) async fn ask(app: &App, text: &str) -> Result<String, String> {
    let (tx, rx) = tokio::sync::oneshot::channel();
    app.ask_for(text, Some(tx)).await?;
    rx.await.map_err(|_| "It was stopped before it ran.".to_string())?
}

/// Where the open app says how to reach it: the pipe and the word for one agent, new for each. The folder is this
/// user's own, and so is the pipe.
pub fn door_file() -> PathBuf {
    crate::store::dir().join("agents-door.json")
}

/// Answers other agents while the app is open, each over a pipe of its own.
pub fn open_door(app: Arc<App>, file: PathBuf) {
    let rt = tokio::runtime::Handle::current();
    std::thread::spawn(move || {
        loop {
            let (name, secret) = (format!("{PREFIX}agents{}", crate::hands::secret(20)), crate::hands::secret(40));
            let word = json!({"pipe": name, "secret": secret}).to_string();
            let guest = Pipe::create(&name).and_then(|p| {
                crate::store::write_safely(&file, word.as_bytes()).map_err(|e| e.to_string())?;
                // Windows reads the longest wait as no end.
                p.accept(Duration::from_millis(u32::MAX.into()))?;
                Ok(p)
            });
            let Ok(pipe) = guest else {
                std::thread::sleep(Duration::from_secs(5));
                continue;
            };
            let (app, rt) = (app.clone(), rt.clone());
            std::thread::spawn(move || talk_with(Arc::new(pipe), &secret, app, &rt));
        }
    });
}

/// One agent, until it goes. The word first, then its lines; what it started ends with it.
fn talk_with(pipe: Arc<Pipe>, secret: &str, app: Arc<App>, rt: &tokio::runtime::Handle) {
    let mut lines = pipe.reader();
    if !matches!(lines.next_line(), Line::Text(s) if same_secret(&s, secret)) {
        return;
    }
    let server = Arc::new(Server::new(app));
    while let Line::Text(line) = lines.next_line() {
        let Ok(msg) = serde_json::from_str::<Value>(&line) else { continue };
        let (server, pipe) = (server.clone(), pipe.clone());
        rt.spawn(async move {
            if let Some(r) = server.handle(msg).await {
                let _ = tokio::task::spawn_blocking(move || pipe.send(&r.to_string())).await;
            }
        });
    }
    server.halt();
}

/// Carries lines between the agent and the open app until either side closes. `Err`: no app answers there.
pub(crate) async fn carry<R, W>(file: &Path, wait: Duration, mut from: R, mut to: W) -> Result<i32, ()>
where
    R: tokio::io::AsyncRead + Unpin,
    W: tokio::io::AsyncWrite + Unpin,
{
    // The app may be starting, or making the pipe for the next agent right now.
    let t = std::time::Instant::now();
    while t.elapsed() < wait {
        let door = std::fs::read(file).ok().and_then(|b| serde_json::from_slice::<Value>(&b).ok()).unwrap_or_default();
        let (name, secret) = (door["pipe"].as_str().unwrap_or(""), door["secret"].as_str().unwrap_or(""));
        if name.starts_with(PREFIX)
            && let Ok(pipe) = tokio::net::windows::named_pipe::ClientOptions::new().open(name)
        {
            let (mut said, mut say) = tokio::io::split(pipe);
            if say.write_all(format!("{secret}\n").as_bytes()).await.is_ok() {
                return Ok(tokio::select! {
                    _ = tokio::io::copy(&mut from, &mut say) => 0,
                    _ = tokio::io::copy(&mut said, &mut to) => {
                        eprintln!("Space Command was closed.");
                        1
                    }
                });
            }
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    Err(())
}

/// Serves until standard input closes. Each call runs on its own, so `stop` works while `ask` runs.
pub async fn serve() -> i32 {
    if !crate::win::hold(crate::ACTING) {
        return carried(&door_file(), Duration::from_secs(3), tokio::io::stdin(), tokio::io::stdout()).await;
    }
    let yields = gives_way(crate::ACTING);
    let app = App::new(Box::new(Quiet), crate::voice::pick());
    app.check_models();
    app.start_hands();
    app.warm();
    let ready = tokio::select! {
        r = crate::wait_hands(&app) => r,
        _ = yields.wait() => true,
    };
    if !ready {
        eprintln!("Hands did not start.");
        return 1;
    }
    serve_until(app, yields, crate::ACTING, &door_file(), tokio::io::stdin(), tokio::io::stdout()).await
}

/// `serve` for a test's own process: its own lock, door and app.
#[cfg(test)]
pub(crate) async fn serve_with(app: Arc<App>, lock: &str, door: &Path) -> i32 {
    assert!(crate::win::hold(lock));
    serve_until(app, gives_way(lock), lock, door, tokio::io::stdin(), tokio::io::stdout()).await
}

/// On when the person's app wants the lock this process holds.
fn gives_way(lock: &str) -> Arc<Cancel> {
    let yields = Arc::new(Cancel::default());
    let y = yields.clone();
    crate::win::when_wanted(lock, move || y.cancel());
    yields
}

async fn carried<R, W>(door: &Path, wait: Duration, from: R, to: W) -> i32
where
    R: tokio::io::AsyncRead + Unpin,
    W: tokio::io::AsyncWrite + Unpin,
{
    carry(door, wait, from, to).await.unwrap_or_else(|()| {
        eprintln!("{}", crate::BUSY);
        1
    })
}

/// Answers the agent itself until it goes, or until the person's app starts: then what runs here ends, the lock goes
/// to the app, and the agent's next lines go to it as from the start.
async fn serve_until<R, W>(app: Arc<App>, yields: Arc<Cancel>, lock: &str, door: &Path, from: R, to: W) -> i32
where
    R: tokio::io::AsyncRead + Unpin,
    W: tokio::io::AsyncWrite + Unpin + Send + 'static,
{
    let server = Arc::new(Server { yields: yields.clone(), ..Server::new(app) });
    let out = Arc::new(tokio::sync::Mutex::new(to));
    let (mut from, mut line) = (BufReader::new(from), vec![]);
    let mut calls = tokio::task::JoinSet::new();
    loop {
        // A line cut in two by the change stays whole: its beginning is in `line`.
        tokio::select! {
            biased;
            _ = yields.wait() => break,
            r = from.read_until(b'\n', &mut line) => if !r.is_ok_and(|n| n > 0) {
                server.app.stop().await;
                return 0;
            },
        }
        let msg = serde_json::from_slice::<Value>(&std::mem::take(&mut line));
        while calls.try_join_next().is_some() {}
        let Ok(msg) = msg else { continue };
        let (server, out) = (server.clone(), out.clone());
        calls.spawn(async move {
            if let Some(r) = server.handle(msg).await {
                let mut o = out.lock().await;
                let _ = o.write_all(format!("{r}\n").as_bytes()).await;
                let _ = o.flush().await;
            }
        });
    }
    server.halt();
    // Each call says how it ended. Whatever still hangs after this ends with its Hands.
    let ended = async { while calls.join_next().await.is_some() {} };
    let late = tokio::time::timeout(Duration::from_secs(3), ended).await.is_err();
    let _ = tokio::time::timeout(Duration::from_millis(1500), server.app.quit()).await;
    server.app.hands.end().await;
    if late {
        let _ = tokio::time::timeout(Duration::from_secs(1), async { while calls.join_next().await.is_some() {} }).await;
        calls.shutdown().await;
    }
    crate::win::let_go(lock);
    // The app still has to make its windows before it opens the door.
    let rest = tokio::io::AsyncReadExt::chain(std::io::Cursor::new(line), from);
    let mut to = out.lock().await;
    carried(door, Duration::from_secs(20), rest, &mut *to).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn by_the_person_never_comes_from_outside() {
        for json in [
            json!({"do": {"OpenApp": {"path": "C:/x/setup.exe", "by_person": true}}}),
            json!({"do": {"OpenLink": {"url": "https://a.example", "by_person": true}}}),
            json!({"do": {"RunCommand": {"command": "x", "folder": "C:/", "by_person": true}}}),
        ] {
            let mut act: Act = serde_json::from_value(json).unwrap();
            not_the_persons(&mut act);
            assert!(!format!("{act:?}").contains("by_person: true"), "{act:?}");
        }
    }
}
