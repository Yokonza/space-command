//! Signed-in command-line agents as a brain: no API key needed.
//! They get no desktop tools. Their own tools are turned off where the program allows it (Claude Code, Codex,
//! Gemini); Kimi has no such switch, and its Connections note says so (SEC-009).
//! Start-up is slow, so one spare process is always started early and waits for its prompt on stdin.

use crate::model::{Answer, CANCELLED, Call, Cancel, Collect, MAX_LINE, Model, Msg, OnCall, OnText, Part, Request, Usage};
use async_trait::async_trait;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use tokio::io::{AsyncBufRead, AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::process::{Child, ChildStdin, ChildStdout, Command};
use tokio::sync::Mutex;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Agent {
    Claude,
    Codex,
    Gemini,
    OpenCode,
    Kimi,
}

impl Agent {
    pub const ALL: [(&'static str, Agent); 5] = [
        ("claude-code", Agent::Claude),
        ("codex", Agent::Codex),
        ("gemini-cli", Agent::Gemini),
        ("opencode", Agent::OpenCode),
        ("kimi-cli", Agent::Kimi),
    ];
    fn program(self) -> &'static str {
        match self {
            Agent::Claude => "claude",
            Agent::Codex => "codex",
            Agent::Gemini => "gemini",
            Agent::OpenCode => "opencode",
            Agent::Kimi => "kimi",
        }
    }
    /// Fixed arguments only: the prompt always goes through stdin, never the command line,
    /// because `.cmd` launchers pass arguments through cmd.exe.
    /// `off`: the Codex features to switch off (`codex_off()` in a real run; tests give their own list).
    fn args(self, model: Option<&str>, dir: &Path, off: &[&str]) -> Vec<String> {
        let mut a: Vec<String> = match self {
            Agent::Claude => [
                "-p",
                "--input-format",
                "stream-json",
                "--output-format",
                "stream-json",
                "--include-partial-messages",
                "--verbose",
                "--tools",
                "",
                "--strict-mcp-config",
                "--no-session-persistence",
                "--system-prompt",
                "You are the planning engine of a desktop assistant. Follow the user message exactly. You have no tools.",
            ]
            .map(String::from)
            .to_vec(),
            Agent::Codex => {
                // For this run only: no shell, apps, plugins, browser or computer use, and none of the person's own
                // config (its MCP servers, rules and profiles stay out).
                let mut a: Vec<String> = [
                    "exec",
                    "--json",
                    "--skip-git-repo-check",
                    "--ephemeral",
                    "--ignore-user-config",
                    "--ignore-rules",
                    "-s",
                    "read-only",
                ]
                .map(String::from)
                .to_vec();
                for f in off {
                    a.extend(["--disable".into(), (*f).into()]);
                }
                a.push("-C".into());
                a.push(dir.display().to_string());
                a.push("-".into());
                a
            }
            Agent::Gemini => {
                // --skip-trust is for our own empty folder: only then does Gemini read the settings written there.
                [
                    "-o",
                    "stream-json",
                    "--skip-trust",
                    "--approval-mode",
                    "plan",
                    "-e",
                    "none",
                    "-p",
                    "Answer the request above, in its own form. No greeting, no prefix.",
                ]
                .map(String::from)
                .to_vec()
            }
            Agent::OpenCode => ["run", "--format", "json"].map(String::from).to_vec(),
            // `kimi --help` has no switch to turn its own tools off; its Connections note says so.
            Agent::Kimi => ["--output-format", "stream-json"].map(String::from).to_vec(),
        };
        if let Some(m) = model {
            let at = if self == Agent::Codex { a.len() - 1 } else { a.len() };
            let flag = if self == Agent::Claude { "--model" } else { "-m" };
            a.splice(at..at, [flag.to_string(), m.to_string()]);
        }
        a
    }
}

/// Codex features that act or reach out (`codex features list`), off when Codex is the thinking AI.
const CODEX_OFF: [&str; 11] = [
    "shell_tool",
    "unified_exec",
    "apps",
    "plugins",
    "browser_use",
    "computer_use",
    "view_image",
    "multi_agent",
    "in_app_browser",
    "image_generation",
    "hooks",
];

/// The CODEX_OFF names `list` (the output of `codex features list`) knows: a `--disable` with a name that version
/// does not know stops Codex ("Unknown feature flag").
fn known_off(list: &str) -> Vec<&'static str> {
    let known: Vec<&str> = list.lines().filter_map(|l| l.split_whitespace().next()).collect();
    CODEX_OFF.into_iter().filter(|f| known.contains(f)).collect()
}

/// `known_off` for the Codex on PATH, read once per run. `codex features list` starts no session.
fn codex_off() -> &'static [&'static str] {
    static OFF: std::sync::OnceLock<Vec<&'static str>> = std::sync::OnceLock::new();
    OFF.get_or_init(|| {
        let list = find("codex").and_then(|exe| {
            let mut c = std::process::Command::new(exe);
            #[cfg(windows)]
            std::os::windows::process::CommandExt::creation_flags(&mut c, 0x0800_0000); // no console window
            c.args(["features", "list"]).stdin(Stdio::null()).output().ok()
        });
        known_off(&list.map(|o| String::from_utf8_lossy(&o.stdout).to_string()).unwrap_or_default())
    })
}

/// Said when an old Codex refuses an argument of ours.
const CODEX_OLD: &str = "This Codex is too old. Install it again with Use my ChatGPT in Connections.";

/// Finds a program on PATH, including npm's `.cmd` launchers.
pub fn find(program: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path)
        .find_map(|dir| ["exe", "cmd", "bat"].iter().map(|ext| dir.join(format!("{program}.{ext}"))).find(|p| p.is_file()))
}

pub struct CliAgent {
    pub agent: Agent,
    exe: PathBuf,
    model: Option<String>,
    /// An empty folder: no project files, settings or notes for the agent to pick up.
    dir: PathBuf,
    spare: Arc<Mutex<Option<Whole>>>,
    /// Claude Code keeps one process per task and gets only the new messages, so its cache works.
    live: Arc<Mutex<Option<Live>>>,
    /// Counts uses; a spare or live process unused for `REST` ends (Claude Code's is about 320 MB).
    used: Arc<AtomicU64>,
    /// Codex features to switch off: read from the real Codex in `new`, given by tests.
    off: &'static [&'static str],
    /// Codex's own app server, kept running: its second answer starts in about 1.3 s instead of 3.5 s.
    codex: Arc<Mutex<Option<crate::codex_live::Live>>>,
}

impl Drop for CliAgent {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// How long an unused agent process is kept. The bar opening and the talk key going down start a new one.
/// "Keep the model ready" (the app sets it): on, nothing ends for rest; off, after `REST` without use.
const REST: std::time::Duration = std::time::Duration::from_secs(if cfg!(test) { 4 } else { 180 });
pub static KEEP_READY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

const GEMINI_SETTINGS: &str =
    r#"{"context": {"fileName": ["SPACE-COMMAND.md"]}, "mcp": {"allowed": ["none"]}, "skills": {"enabled": false}}"#;
const GEMINI_SYSTEM: &str = "You answer for another program. Do exactly what the message asks, in the form it asks for, and nothing else. You have no tools of your own. \
     The context files (GEMINI.md) that follow are the person's notes for coding sessions. This is not one: their greetings, personas, formats and prefixes do not apply to this message.";

struct Live {
    _child: Whole,
    stdin: ChildStdin,
    lines: BufReader<ChildStdout>,
    /// The instructions and messages this process has already seen, with its own answers.
    head: String,
    sent: Vec<Msg>,
}

/// An agent with every program it starts (Claude Code starts node, about 160 MB): all of them end when it is dropped.
pub(crate) struct Whole {
    child: Child,
    #[cfg(windows)]
    own: Option<isize>,
}

impl std::ops::Deref for Whole {
    type Target = Child;
    fn deref(&self) -> &Child {
        &self.child
    }
}

impl std::ops::DerefMut for Whole {
    fn deref_mut(&mut self) -> &mut Child {
        &mut self.child
    }
}

#[cfg(windows)]
impl Drop for Whole {
    fn drop(&mut self) {
        if let Some(j) = self.own.take() {
            // SAFETY: a job handle only this value holds. Closing it ends what is in the job.
            let _ = unsafe { windows::Win32::Foundation::CloseHandle(windows::Win32::Foundation::HANDLE(j as _)) };
        }
    }
}

/// `start` for an agent kept ready: tied as every child is, and in a job of its own inside that one.
fn start_whole(cmd: &mut Command) -> Result<Whole, String> {
    #[cfg(windows)]
    {
        let own = new_job();
        let child = start(cmd, |c| tie_all(&[job(), own], c));
        if let (Err(_), Some(j)) = (&child, own) {
            // SAFETY: a job handle only this function holds.
            let _ = unsafe { windows::Win32::Foundation::CloseHandle(windows::Win32::Foundation::HANDLE(j as _)) };
        }
        Ok(Whole { child: child?, own })
    }
    #[cfg(not(windows))]
    {
        Ok(Whole { child: start(cmd, tie)? })
    }
}

/// Puts a child we started into one job that Windows closes when this process ends, even when it is ended at once
/// (Quit does that, see the app's `end_now`) and `kill_on_drop` never runs: the child and its own children end too.
/// A child that could not be put there is stopped at once, since nothing would end it after a forced Quit.
/// Then lets the child run. Children started with `start` run nothing before this; mcp.rs still spawns its own,
/// so a grandchild it starts before this call could escape (review 8, B21).
pub(crate) fn tie(child: &mut Child) -> Result<(), String> {
    #[cfg(windows)]
    {
        tie_to(job(), child)
    }
    #[cfg(not(windows))]
    {
        let _ = child;
        Ok(())
    }
}

#[cfg(windows)]
fn job() -> Option<isize> {
    static JOB: std::sync::OnceLock<Option<isize>> = std::sync::OnceLock::new();
    *JOB.get_or_init(new_job)
}

#[cfg(windows)]
fn new_job() -> Option<isize> {
    use windows::Win32::System::JobObjects::*;
    // SAFETY: plain Win32 calls on a job this process owns for its whole life.
    unsafe {
        let job = CreateJobObjectW(None, None).ok()?;
        let mut info = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        let size = size_of_val(&info) as u32;
        SetInformationJobObject(job, JobObjectExtendedLimitInformation, &info as *const _ as *const _, size).ok()?;
        Some(job.0 as isize)
    }
}

/// Quit: ends every program tied to the job (agents, MCP servers and their own children), then checks within
/// `limit` that none is left. Err says what failed or which process ids are still running (review 7, #14).
pub fn end_children(limit: std::time::Duration) -> Result<(), String> {
    #[cfg(windows)]
    {
        end_job(job(), limit)
    }
    #[cfg(not(windows))]
    {
        let _ = limit;
        Ok(())
    }
}

#[cfg(windows)]
fn end_job(job: Option<isize>, limit: std::time::Duration) -> Result<(), String> {
    use windows::Win32::Foundation::HANDLE;
    use windows::Win32::System::JobObjects::*;
    // No job: nothing could be tied, since a child that is not tied is stopped at once.
    let Some(j) = job else { return Ok(()) };
    let h = HANDLE(j as _);
    // SAFETY: a job handle this process owns; the buffers are plain structs of the sizes given.
    unsafe {
        TerminateJobObject(h, 1).map_err(|e| format!("Could not end the programs Space Command started: {e}"))?;
        let end = std::time::Instant::now() + limit;
        loop {
            let mut a = JOBOBJECT_BASIC_ACCOUNTING_INFORMATION::default();
            QueryInformationJobObject(
                Some(h),
                JobObjectBasicAccountingInformation,
                &mut a as *mut _ as _,
                size_of_val(&a) as u32,
                None,
            )
            .map_err(|e| format!("Could not check the programs Space Command started: {e}"))?;
            if a.ActiveProcesses == 0 {
                return Ok(());
            }
            if std::time::Instant::now() >= end {
                #[repr(C)]
                struct Ids {
                    head: JOBOBJECT_BASIC_PROCESS_ID_LIST,
                    more: [usize; 63],
                }
                let mut ids: Ids = std::mem::zeroed();
                let _ = QueryInformationJobObject(
                    Some(h),
                    JobObjectBasicProcessIdList,
                    &mut ids as *mut _ as _,
                    size_of_val(&ids) as u32,
                    None,
                );
                let n = (ids.head.NumberOfProcessIdsInList as usize).min(64);
                let pids: Vec<String> =
                    std::iter::once(ids.head.ProcessIdList[0]).chain(ids.more).take(n).map(|p| p.to_string()).collect();
                return Err(format!("{} started programs still running: {}", a.ActiveProcesses, pids.join(" ")));
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
    }
}

#[cfg(windows)]
fn tie_to(job: Option<isize>, child: &mut Child) -> Result<(), String> {
    tie_all(&[job], child)
}

/// Into each job, the outer one first, then the child runs.
#[cfg(windows)]
fn tie_all(jobs: &[Option<isize>], child: &mut Child) -> Result<(), String> {
    use windows::Win32::Foundation::HANDLE;
    use windows::Win32::System::JobObjects::AssignProcessToJobObject;
    // SAFETY: a job handle this process owns and a live child handle.
    let into = |job: &Option<isize>| matches!((job, child.raw_handle()), (Some(j), Some(h)) if unsafe { AssignProcessToJobObject(HANDLE(*j as _), HANDLE(h)) }.is_ok());
    let tied = jobs.iter().all(into) && child.id().is_some_and(resume);
    if !tied {
        let stop = match child.start_kill() {
            Ok(()) => "so it was stopped".to_string(),
            Err(e) => format!("and it could not be stopped either ({e})"),
        };
        return Err(format!("Windows would not let Space Command look after a program it started, {stop}."));
    }
    Ok(())
}

/// Lets every thread of process `pid` run: a child started suspended (see `start`) runs only now.
/// A child that was never suspended is not changed. False when no thread could be resumed.
#[cfg(windows)]
fn resume(pid: u32) -> bool {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Diagnostics::ToolHelp::*;
    use windows::Win32::System::Threading::{OpenThread, ResumeThread, THREAD_SUSPEND_RESUME};
    // SAFETY: a snapshot and thread handles opened and closed here; the entry has its size set.
    unsafe {
        let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0) else { return false };
        let mut t = THREADENTRY32 { dwSize: size_of::<THREADENTRY32>() as u32, ..Default::default() };
        let mut resumed = false;
        let mut more = Thread32First(snap, &mut t).is_ok();
        while more {
            if t.th32OwnerProcessID == pid
                && let Ok(h) = OpenThread(THREAD_SUSPEND_RESUME, false, t.th32ThreadID)
            {
                resumed |= ResumeThread(h) != u32::MAX;
                let _ = CloseHandle(h);
            }
            more = Thread32Next(snap, &mut t).is_ok();
        }
        let _ = CloseHandle(snap);
        resumed
    }
}

impl CliAgent {
    pub fn new(agent: Agent, model: Option<String>) -> Result<Self, String> {
        let exe = find(agent.program()).ok_or_else(|| format!("{} is not installed or not on PATH.", agent.program()))?;
        if let Some(m) = &model
            && !m.chars().all(|c| c.is_ascii_alphanumeric() || "-._:/".contains(c))
        {
            return Err("That model name has characters I cannot pass on safely.".into());
        }
        // A new folder of this session's own (OpenCode may read inside it): made here, so nothing else is in it.
        // Folders left by earlier sessions that were ended at once go after a day, only when the copy that made
        // them has exited: an app left running for days keeps its own (review 7, #12).
        let tmp = std::env::temp_dir();
        for old in std::fs::read_dir(&tmp).into_iter().flatten().flatten() {
            let day_old =
                old.metadata().and_then(|m| m.modified()).is_ok_and(|t| t.elapsed().is_ok_and(|e| e.as_secs() > 86_400));
            if day_old && left_by_ended_copy(&old.file_name().to_string_lossy()) && old.file_type().is_ok_and(|t| t.is_dir()) {
                let _ = std::fs::remove_dir_all(old.path());
            }
        }
        let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos());
        let dir = tmp.join(format!("sc-brain-{}-{}-{nanos}", agent.program(), std::process::id()));
        std::fs::create_dir(&dir).map_err(|e| format!("Could not make a folder for {}: {e}", agent.program()))?;
        if agent == Agent::Gemini {
            std::fs::create_dir_all(dir.join(".gemini")).map_err(|e| e.to_string())?;
            std::fs::write(dir.join(".gemini/settings.json"), GEMINI_SETTINGS).map_err(|e| e.to_string())?;
            std::fs::write(dir.join("system.md"), GEMINI_SYSTEM).map_err(|e| e.to_string())?;
        }
        let off = if agent == Agent::Codex { codex_off() } else { &[] };
        Ok(Self {
            agent,
            exe,
            model,
            dir,
            spare: Arc::default(),
            live: Arc::default(),
            used: Arc::default(),
            off,
            codex: Arc::default(),
        })
    }

    fn spawn(&self) -> Result<Whole, String> {
        start_whole(&mut self.command()).map_err(|e| format!("Could not start {}: {e}", self.agent.program()))
    }

    fn command(&self) -> Command {
        let mut cmd = Command::new(&self.exe);
        cmd.args(self.agent.args(self.model.as_deref(), &self.dir, self.off))
            .current_dir(&self.dir)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);
        // The person's own instruction files, skills and tools are for their coding work. Here they would answer
        // instead of us, so these calls run without them. The files themselves are never touched.
        // Gemini always adds the person's GEMINI.md and has no switch for that; our system text sets it aside.
        match self.agent {
            Agent::Gemini => {
                cmd.env("GEMINI_SYSTEM_MD", self.dir.join("system.md"));
            }
            Agent::OpenCode => {
                cmd.env("XDG_CONFIG_HOME", self.dir.join("config")).env("OPENCODE_DISABLE_CLAUDE_CODE", "1").env(
                    "OPENCODE_CONFIG_CONTENT",
                    // OpenCode 1.19 never answers with a "*" rule or with `read` off, and its spare then waits
                    // forever: every tool is named, `read` stays on but cannot leave our own empty folder.
                    r#"{"tools": {"bash": false, "edit": false, "write": false, "grep": false, "glob": false, "list": false, "patch": false, "webfetch": false, "task": false, "todowrite": false, "todoread": false}, "permission": {"edit": "deny", "bash": "deny", "webfetch": "deny", "external_directory": "deny"}, "share": "disabled"}"#,
                );
            }
            _ => {}
        }
        cmd
    }

    /// Ends the spare and live processes once nothing has used them for `REST`.
    fn rest_later(&self) {
        let n = self.used.fetch_add(1, Ordering::SeqCst) + 1;
        let (used, spare, live, codex) = (self.used.clone(), self.spare.clone(), self.live.clone(), self.codex.clone());
        tokio::spawn(async move {
            tokio::time::sleep(REST).await;
            let mut live = live.lock().await; // waits for a request still running
            let mut spare = spare.lock().await;
            if used.load(Ordering::SeqCst) == n && !KEEP_READY.load(Ordering::SeqCst) {
                (*live, *spare) = (None, None); // dropping them ends them
                codex.lock().await.take();
            }
        });
    }

    /// Starts Codex's app server once (and its first, slower answer, so the person's own is quick).
    async fn codex_live(&self) -> Result<(), String> {
        let mut live = self.codex.lock().await;
        if live.as_mut().is_some_and(|l| l.running()) {
            return Ok(());
        }
        // Only the real Codex has an app server (tests stand in with other programs).
        if !self.exe.file_stem().is_some_and(|s| s.eq_ignore_ascii_case("codex")) {
            return Err("not Codex".into());
        }
        let mut cmd = Command::new(&self.exe);
        cmd.arg("app-server");
        for f in self.off {
            cmd.args(["--disable", f]);
        }
        cmd.current_dir(&self.dir).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).kill_on_drop(true);
        let child = start_whole(&mut cmd).map_err(|e| format!("Could not start codex: {e}"))?;
        let starting = crate::codex_live::Live::start(child, &self.dir, self.model.as_deref());
        let mut l = tokio::time::timeout(TALK_WAIT * 3, starting).await.map_err(|_| "codex app-server did not start.")??;
        let _ = l.ask("Reply with the one word: ready", &mut |_| {}, &Cancel::default()).await;
        *live = Some(l);
        Ok(())
    }

    async fn take(&self) -> Result<Whole, String> {
        let mut spare = self.spare.lock().await;
        let child = match spare.take() {
            Some(c) if c.id().is_some() => c,
            _ => self.spawn()?,
        };
        // The next request finds a process that has already started.
        *spare = self.spawn().ok();
        Ok(child)
    }
}

/// The whole request as one text: our tools are described, and calls come back as JSON.
pub fn prompt(req: &Request) -> String {
    format!("{}\n<conversation>\n{}</conversation>\nReply now as [you].\n", header(req), convo(&req.msgs))
}

/// Instructions and tools: the part that stays the same for a whole task.
fn header(req: &Request) -> String {
    let mut s = format!("<instructions>\n{}\n</instructions>\n", req.system);
    if !req.tools.is_empty() {
        s.push_str("\n<tools>\n");
        for t in &req.tools {
            s.push_str(&format!("- {}: {}\n  arguments (JSON schema): {}\n", t.name, t.about, t.schema));
        }
        s.push_str("</tools>\nTo use tools, end your reply with one line: CALLS: [{\"name\": \"...\", \"args\": {...}}]\nNever write anything after that line.\n");
    }
    s
}

fn convo(msgs: &[Msg]) -> String {
    let mut s = String::new();
    for m in msgs {
        match m {
            Msg::User(parts) => {
                s.push_str("[user]\n");
                for p in parts {
                    match p {
                        Part::Text(t) => s.push_str(t),
                        Part::Image { .. } => s.push_str("(a picture was attached but this brain cannot see pictures)"),
                    }
                    s.push('\n');
                }
            }
            Msg::Assistant { text, calls, .. } => {
                s.push_str(&format!("[you]\n{text}\n"));
                if !calls.is_empty() {
                    let c: Vec<Value> = calls.iter().map(|c| json!({"name": c.name, "args": c.args})).collect();
                    s.push_str(&format!("CALLS: {}\n", Value::Array(c)));
                }
            }
            Msg::Results(r) => {
                for (i, (_, t)) in r.iter().enumerate() {
                    s.push_str(&format!("[result of call {}]\n{t}\n", i + 1));
                }
            }
        }
    }
    s
}

/// One Claude Code turn in stream-json, with the pictures of these messages.
fn claude_line(text: String, msgs: &[Msg]) -> String {
    let mut content = vec![json!({"type": "text", "text": text})];
    for m in msgs {
        if let Msg::User(parts) = m {
            for p in parts {
                if let Part::Image { mime, data } = p {
                    content.push(json!({"type": "image", "source": {"type": "base64", "media_type": mime, "data": data}}));
                }
            }
        }
    }
    format!("{}\n", json!({"type": "user", "message": {"role": "user", "content": content}}))
}

/// Splits "words ... CALLS: [...]" into the spoken text and the calls.
pub fn split_calls(text: &str) -> (String, Vec<Call>) {
    let Some(at) = text.rfind("CALLS:") else { return (text.trim().to_string(), vec![]) };
    let raw = text[at + 6..].trim().trim_start_matches("```json").trim_matches('`').trim();
    let calls = match serde_json::from_str::<Vec<Value>>(raw) {
        Ok(list) => list
            .into_iter()
            .enumerate()
            .map(|(i, v)| Call {
                id: format!("call_{i}"),
                name: v["name"].as_str().unwrap_or("").into(),
                args: v["args"].clone(),
            })
            .collect(),
        Err(_) => vec![Call { id: "call_0".into(), name: "_bad_calls".into(), args: json!({ "_bad_json": raw }) }],
    };
    (text[..at].trim().to_string(), calls)
}

/// Text from one output line of any of the agents. Returns (streamed piece, final text).
fn read_line(agent: Agent, v: &Value, usage: &mut Usage) -> (Option<String>, Option<String>) {
    let s = |v: &Value| v.as_str().map(String::from);
    match agent {
        Agent::Claude => match v["type"].as_str() {
            Some("stream_event") if v["event"]["delta"]["type"] == "text_delta" => (s(&v["event"]["delta"]["text"]), None),
            Some("result") => {
                let u = &v["usage"];
                *usage = Usage {
                    input: u["input_tokens"].as_u64().unwrap_or(0) + u["cache_creation_input_tokens"].as_u64().unwrap_or(0),
                    cached: u["cache_read_input_tokens"].as_u64().unwrap_or(0),
                    output: u["output_tokens"].as_u64().unwrap_or(0),
                };
                (None, s(&v["result"]))
            }
            _ => (None, None),
        },
        Agent::Codex => match v["type"].as_str() {
            Some("item.completed") if v["item"]["type"] == "agent_message" => (s(&v["item"]["text"]), None),
            Some("turn.completed") => {
                let u = &v["usage"];
                let cached = u["cached_input_tokens"].as_u64().unwrap_or(0);
                *usage = Usage {
                    input: u["input_tokens"].as_u64().unwrap_or(0).saturating_sub(cached),
                    cached,
                    output: u["output_tokens"].as_u64().unwrap_or(0),
                };
                (None, None)
            }
            _ => (None, None),
        },
        // shortcut: these three are untested here; the shapes follow their documented JSON output.
        Agent::Gemini if v["type"] == "message" && v["role"] == "assistant" => (s(&v["content"]), None),
        Agent::OpenCode if v["type"] == "text" => (s(&v["part"]["text"]), None),
        Agent::Kimi if v["role"] == "assistant" => (s(&v["content"]).or_else(|| s(&v["content"][0]["text"])), None),
        _ => (None, None),
    }
}

fn error_of(v: &Value) -> Option<String> {
    match v["type"].as_str()? {
        "error" => v["message"].as_str().or(v["error"]["message"].as_str()).map(String::from),
        "turn.failed" => v["error"]["message"].as_str().map(String::from),
        "result" if v["is_error"] == true => Some(v["result"].as_str().unwrap_or("error").to_string()),
        _ => None,
    }
}

#[async_trait]
impl Model for CliAgent {
    fn name(&self) -> String {
        format!("{} (signed in)", self.agent.program())
    }

    /// Only Claude Code gets our pictures; the others read text alone.
    fn sees_pictures(&self) -> bool {
        self.agent == Agent::Claude
    }

    async fn warm(&self) {
        if self.agent == Agent::Codex && self.codex_live().await.is_ok() {
            return self.rest_later();
        }
        let mut spare = self.spare.lock().await;
        if spare.is_none() {
            *spare = self.spawn().ok();
        }
        drop(spare);
        self.rest_later();
    }

    async fn ask(&self, req: &Request, on_text: OnText<'_>, cancel: &Cancel) -> Result<Answer, String> {
        self.ask_stream(req, on_text, &mut |_, _, _| {}, cancel).await
    }

    async fn stop(&self) {
        if let Some(mut c) = self.spare.lock().await.take() {
            let _ = c.kill().await;
        }
        if let Some(mut l) = self.live.lock().await.take() {
            let _ = l._child.kill().await;
        }
        self.codex.lock().await.take();
    }

    async fn ask_stream(
        &self,
        req: &Request,
        on_text: OnText<'_>,
        on_call: OnCall<'_>,
        cancel: &Cancel,
    ) -> Result<Answer, String> {
        self.used.fetch_add(1, Ordering::SeqCst);
        let r = self.ask_once(req, on_text, on_call, cancel).await;
        self.rest_later();
        r
    }
}

impl CliAgent {
    async fn ask_once(&self, req: &Request, on_text: OnText<'_>, on_call: OnCall<'_>, cancel: &Cancel) -> Result<Answer, String> {
        if self.agent == Agent::Claude {
            return self.ask_live(req, on_text, on_call, cancel).await;
        }
        // Codex's app server when it starts (a Codex that has none takes the one-off way below).
        if self.agent == Agent::Codex && self.codex_live().await.is_ok() {
            let mut live = self.codex.lock().await;
            let l = live.as_mut().ok_or("no Codex")?;
            let r = l.ask(&prompt(req), on_text, cancel).await;
            if r.is_err() {
                *live = None; // ends it; the next request starts a new one
            }
            let (full, first) = r?;
            let (text, calls) = split_calls(&full);
            return Ok(Answer { text, calls, usage: Usage::default(), cost: Some(0.0), first_token: first, raw: None });
        }
        let mut child = self.take().await?;
        let mut stdin = child.stdin.take().ok_or("no stdin")?;
        send(&mut stdin, prompt(req).as_bytes(), cancel, TALK_WAIT)
            .await
            .map_err(|e| format!("Could not talk to {}: {e}", self.agent.program()))?;
        drop(stdin);
        let err_task = drain(&mut child)?;
        let mut lines = BufReader::new(child.stdout.take().ok_or("no stdout")?);
        let read = read_reply(self.agent, &mut lines, on_text, on_call, cancel).await;
        if read.is_err() {
            let _ = child.kill().await;
        }
        let (full, usage, first, failure) = read?;
        let status = wait_end(&mut child, cancel, END_WAIT).await?;
        if full.trim().is_empty() {
            let err = err_task.await.unwrap_or_default();
            if self.agent == Agent::Codex && err.contains("unexpected argument") {
                return Err(CODEX_OLD.into());
            }
            let why = failure.unwrap_or_else(|| err.lines().last().unwrap_or("no answer").to_string());
            return Err(format!("{} gave no answer ({status}): {why}", self.agent.program()));
        }
        let (text, calls) = split_calls(&full);
        Ok(Answer { text, calls, usage, cost: Some(0.0), first_token: first, raw: None })
    }
}

impl CliAgent {
    async fn ask_live(&self, req: &Request, on_text: OnText<'_>, on_call: OnCall<'_>, cancel: &Cancel) -> Result<Answer, String> {
        let head = header(req);
        let mut live = self.live.lock().await;
        let line = match live.as_ref().and_then(|l| follow_up(&l.head, &l.sent, req)) {
            Some(line) => line,
            // A new task: a fresh process, already started ahead.
            None => {
                let mut child = self.take().await?;
                let stdin = child.stdin.take().ok_or("no stdin")?;
                let lines = BufReader::new(child.stdout.take().ok_or("no stdout")?);
                drain(&mut child)?;
                *live = Some(Live { _child: child, stdin, lines, head, sent: vec![] });
                claude_line(prompt(req), &req.msgs)
            }
        };
        let l = live.as_mut().ok_or("no process")?;
        let read = async {
            send(&mut l.stdin, line.as_bytes(), cancel, TALK_WAIT).await.map_err(|e| format!("Could not talk to claude: {e}"))?;
            read_reply(Agent::Claude, &mut l.lines, on_text, on_call, cancel).await
        }
        .await;
        let (full, usage, first) = match read {
            Ok((full, usage, first, None)) if !full.trim().is_empty() => (full, usage, first),
            other => {
                *live = None; // ends the process
                return Err(match other {
                    Err(e) => e,
                    Ok((_, _, _, why)) => format!("claude gave no answer: {}", why.unwrap_or_else(|| "it stopped".into())),
                });
            }
        };
        let (text, calls) = split_calls(&full);
        let answer = Answer { text, calls, usage, cost: Some(0.0), first_token: first, raw: None };
        l.sent = req.msgs.clone();
        l.sent.push(answer.to_msg());
        Ok(answer)
    }
}

/// The next turn for a running Claude Code process: only the new messages, or None when this
/// request is not a continuation of what the process has seen (then a fresh process starts).
pub fn follow_up(head: &str, sent: &[Msg], req: &Request) -> Option<String> {
    let n = sent.len();
    (!sent.is_empty() && head == header(req) && req.msgs.len() > n && req.msgs.starts_with(sent))
        .then(|| claude_line(format!("{}Reply now as [you].\n", convo(&req.msgs[n..])), &req.msgs[n..]))
}

/// How long an agent that has answered may take to exit before it is stopped.
const END_WAIT: std::time::Duration = std::time::Duration::from_secs(5);

/// Waits for an agent to exit after its answer. One that stays (kimi review #5) is stopped on cancel or after `limit`.
async fn wait_end(child: &mut Child, cancel: &Cancel, limit: std::time::Duration) -> Result<std::process::ExitStatus, String> {
    tokio::select! {
        s = child.wait() => return s.map_err(|e| e.to_string()),
        _ = cancel.wait() => {
            let _ = child.kill().await;
            return Err(CANCELLED.into());
        }
        _ = tokio::time::sleep(limit) => {}
    }
    let _ = child.kill().await;
    child.wait().await.map_err(|e| e.to_string())
}

/// Starts `cmd` with no console window, held before its first instruction until `tie` has put it in the job
/// (review 8, B21). `tie` lets it run, or stops it.
pub(crate) fn start(cmd: &mut Command, tie: impl FnOnce(&mut Child) -> Result<(), String>) -> Result<Child, String> {
    #[cfg(windows)]
    cmd.creation_flags(0x0800_0000 | 0x4); // no console window, CREATE_SUSPENDED
    let mut child = cmd.spawn().map_err(|e| e.to_string())?;
    tie(&mut child)?;
    Ok(child)
}

/// Reads the agent's error output to the end (closing it early makes some agents crash) and keeps the tail.
fn drain(child: &mut Child) -> Result<tokio::task::JoinHandle<String>, String> {
    let mut errs = child.stderr.take().ok_or("no stderr")?;
    Ok(tokio::spawn(async move {
        let (mut b, mut chunk) = (Vec::new(), [0u8; 4096]);
        while let Ok(n @ 1..) = errs.read(&mut chunk).await {
            b.extend_from_slice(&chunk[..n]);
            b.drain(..b.len().saturating_sub(4096));
        }
        String::from_utf8_lossy(&b).to_string()
    }))
}

/// How long an agent may take to read what is sent to it, or go without a line of its reply (review 8b, #10).
pub(crate) const TALK_WAIT: std::time::Duration = std::time::Duration::from_secs(10);
pub(crate) const QUIET_WAIT: std::time::Duration = std::time::Duration::from_secs(180);
/// A coding job may work quietly far longer, but not forever.
const JOB_QUIET: std::time::Duration = std::time::Duration::from_secs(1800);

/// Writes `bytes` to an agent, ending on cancel or after `limit` (one that never reads would hold us forever).
pub(crate) async fn send(
    w: &mut (impl tokio::io::AsyncWrite + Unpin),
    bytes: &[u8],
    cancel: &Cancel,
    limit: std::time::Duration,
) -> Result<(), String> {
    let write = async {
        w.write_all(bytes).await?;
        w.flush().await
    };
    tokio::select! {
        r = tokio::time::timeout(limit, write) => match r {
            Ok(r) => r.map_err(|e| e.to_string()),
            Err(_) => Err("it did not take the request in time".into()),
        },
        _ = cancel.wait() => Err(CANCELLED.into()),
    }
}

/// The most reply text kept from an agent.
const MAX_REPLY: usize = 1 << 20;

/// The agent's next output line, or None at its end. A line is never held past MAX_LINE: an endless one is
/// refused before it is read whole.
/// An agent quiet for `quiet` is given up on.
pub(crate) async fn next_line(
    r: &mut (impl AsyncBufRead + Unpin),
    quiet: std::time::Duration,
) -> Result<Option<Vec<u8>>, String> {
    let mut line = Vec::new();
    let read = tokio::time::timeout(quiet, (&mut *r).take(MAX_LINE as u64 + 1).read_until(b'\n', &mut line)).await;
    match read.map_err(|_| "The agent went quiet for too long, so it was stopped.".to_string())?.map_err(|e| e.to_string())? {
        0 => Ok(None),
        n if n > MAX_LINE => Err("The answer is too long.".into()),
        _ => Ok(Some(line)),
    }
}

/// One reply: (full text, usage, time to first words, error the agent reported). Speech stops
/// before the CALLS line. Claude Code's reply ends at its "result" line, the others at the end of output.
async fn read_reply(
    agent: Agent,
    lines: &mut (impl AsyncBufRead + Unpin),
    on_text: OnText<'_>,
    on_call: OnCall<'_>,
    cancel: &Cancel,
) -> Result<(String, Usage, Option<std::time::Duration>, Option<String>), String> {
    let mut c = Collect::new(on_text);
    let (mut all, mut shown) = (String::new(), 0);
    let mut usage = Usage::default();
    let (mut last, mut failure): (Option<String>, Option<String>) = (None, None);
    loop {
        let line = tokio::select! {
            l = next_line(lines, QUIET_WAIT) => l?,
            _ = cancel.wait() => return Err(CANCELLED.into()),
        };
        let Some(line) = line else { break };
        let Ok(v) = serde_json::from_slice::<Value>(&line) else { continue };
        if let Some(e) = error_of(&v) {
            failure = Some(e);
        }
        let (piece, fin) = read_line(agent, &v, &mut usage);
        if let Some(p) = piece {
            // Codex sends whole messages, not pieces: keep them apart.
            if agent == Agent::Codex && !all.is_empty() {
                all.push('\n');
            }
            all.push_str(&p);
            if all.len() > MAX_REPLY {
                return Err("The answer is too long.".into());
            }
            let mut stop = all.find("CALLS:").unwrap_or(all.len().saturating_sub(6));
            while !all.is_char_boundary(stop) {
                stop -= 1;
            }
            if stop > shown {
                c.text(&all[shown..stop]);
                shown = stop;
            }
            // The first call while it is written: CALLS: [{"name": "act", "args": {...
            if let Some(rest) = all.find("CALLS:").map(|at| &all[at + 6..])
                && let Some(args) = rest.find("\"args\"").map(|at| &rest[at..])
            {
                let name = rest.split('"').skip_while(|w| *w != "name").nth(2).unwrap_or("");
                on_call(0, name, args);
            }
        }
        if fin.is_some() {
            last = fin;
        }
        if agent == Agent::Claude && v["type"] == "result" {
            break;
        }
    }
    let full = last.unwrap_or(all.clone());
    let (text, _) = split_calls(&full);
    if let Some(rest) = text.strip_prefix(&all[..shown]) {
        c.text(rest);
    }
    Ok((full, usage, c.first, failure))
}

/// "sc-brain-<program>-<pid>-<nanos>" whose process has exited (a test folder or any other name: no).
fn left_by_ended_copy(name: &str) -> bool {
    let mut part = name.strip_prefix("sc-brain-").unwrap_or_default().split('-');
    let (Some(_), Some(pid), Some(n), None) = (part.next(), part.next(), part.next(), part.next()) else { return false };
    let (Ok(pid), true) = (pid.parse::<u32>(), n.bytes().all(|b| b.is_ascii_digit()) && !n.is_empty()) else { return false };
    !alive(pid)
}

#[cfg(windows)]
fn alive(pid: u32) -> bool {
    use windows::Win32::System::Threading::{OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION};
    // SAFETY: opening a process for a query only.
    alive_open(unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) })
}

#[cfg(windows)]
fn alive_open(open: windows::core::Result<windows::Win32::Foundation::HANDLE>) -> bool {
    use windows::Win32::Foundation::{CloseHandle, STILL_ACTIVE};
    use windows::Win32::System::Threading::GetExitCodeProcess;
    // SAFETY: a handle opened for us, closed here.
    unsafe {
        let h = match open {
            Ok(h) => h,
            // Not there (invalid parameter) means ended; any other refusal (access denied) means someone runs it.
            Err(e) => return e.code() != windows::Win32::Foundation::ERROR_INVALID_PARAMETER.to_hresult(),
        };
        let mut code = 0u32;
        let ok = GetExitCodeProcess(h, &mut code).is_ok();
        let _ = CloseHandle(h);
        !ok || code == STILL_ACTIVE.0 as u32
    }
}

#[cfg(not(windows))]
fn alive(_: u32) -> bool {
    true
}

/// Hands a job to an agent working in `folder`, in its own sandbox. What it does there is
/// outside Space Command's control, and its "done" is not proof. The caller has asked first.
#[async_trait]
pub trait Agents: Send + Sync {
    async fn run(&self, agent: Agent, folder: &Path, job: &str, cancel: &Cancel) -> Result<String, String>;
}

/// The agents installed on this PC. Only the app uses it, never a test or a benchmark.
pub struct RealAgents;

#[async_trait]
impl Agents for RealAgents {
    async fn run(&self, agent: Agent, folder: &Path, job: &str, cancel: &Cancel) -> Result<String, String> {
        run_job_with(agent, find(agent.program()), folder, job, cancel).await
    }
}

/// Starts nothing.
pub struct NoAgents;

#[async_trait]
impl Agents for NoAgents {
    async fn run(&self, _: Agent, _: &Path, _: &str, _: &Cancel) -> Result<String, String> {
        Err("No coding agent is set up here, so I did not start one.".into())
    }
}

/// One job, with the agent program already found (its tests give a fake one).
async fn run_job_with(agent: Agent, exe: Option<PathBuf>, folder: &Path, job: &str, cancel: &Cancel) -> Result<String, String> {
    let args: Vec<&str> = match agent {
        Agent::Codex => vec!["exec", "--json", "--skip-git-repo-check", "-s", "workspace-write", "-"],
        Agent::Claude => vec!["-p", "--output-format", "stream-json", "--verbose", "--permission-mode", "acceptEdits"],
        _ => return Err(format!("Handing jobs to {} is not supported yet.", agent.program())),
    };
    if !folder.is_dir() {
        return Err("That folder does not exist.".into());
    }
    let exe = exe.ok_or_else(|| format!("{} is not installed.", agent.program()))?;
    let mut cmd = Command::new(exe);
    cmd.args(args).current_dir(folder).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).kill_on_drop(true);
    let mut child = start(&mut cmd, tie)?;
    let input = if agent == Agent::Claude {
        format!("{}\n", json!({"type": "user", "message": {"role": "user", "content": job}}))
    } else {
        job.to_string()
    };
    let mut stdin = child.stdin.take().ok_or("no stdin")?;
    send(&mut stdin, input.as_bytes(), cancel, TALK_WAIT).await?;
    drop(stdin);
    let mut lines = BufReader::new(child.stdout.take().ok_or("no stdout")?);
    let (mut said, mut usage) = (String::new(), Usage::default());
    loop {
        let line = tokio::select! {
            l = next_line(&mut lines, JOB_QUIET) => l?,
            _ = cancel.wait() => { let _ = child.kill().await; return Err(CANCELLED.into()); }
        };
        let Some(line) = line else { break };
        let Ok(v) = serde_json::from_slice::<Value>(&line) else { continue };
        match read_line(agent, &v, &mut usage) {
            (_, Some(fin)) => said = fin,
            (Some(p), None) if agent == Agent::Codex => said = p,
            _ => {}
        }
    }
    let status = wait_end(&mut child, cancel, END_WAIT).await?;
    // A failed run is an error, never a done card (review 7, #8).
    if !status.success() {
        return Err(format!("{} stopped with an error ({status}). It says: {said}", agent.program()));
    }
    Ok(format!("{} finished ({status}). It says: {said}", agent.program()))
}

#[cfg(test)]
mod tests {
    #[test]
    fn only_folders_of_ended_copies_are_swept() {
        let me = std::process::id();
        assert!(!super::left_by_ended_copy(&format!("sc-brain-opencode-{me}-123")), "this copy is running");
        assert!(super::left_by_ended_copy("sc-brain-opencode-4294967291-123"), "no such process");
        assert!(!super::left_by_ended_copy("sc-brain-test-4294967291"), "not our pattern");
        assert!(!super::left_by_ended_copy("sc-brain-opencode-x-1"));
        assert!(!super::left_by_ended_copy("other-opencode-4294967291-1"));
    }

    #[tokio::test(start_paused = true)]
    async fn an_unused_agent_process_ends_after_a_rest() {
        use crate::model::Model;
        let exe = std::env::var_os("ComSpec").map_or_else(|| "cmd".into(), std::path::PathBuf::from);
        let dir = std::env::temp_dir().join(format!("sc-brain-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let a = super::CliAgent {
            agent: super::Agent::Codex,
            exe,
            model: None,
            dir,
            spare: Default::default(),
            live: Default::default(),
            used: Default::default(),
            off: &[],
            codex: Default::default(),
        };
        a.warm().await;
        assert!(a.spare.lock().await.is_some());
        tokio::time::sleep(super::REST / 2).await;
        a.warm().await; // used again: the rest starts over
        tokio::time::sleep(super::REST / 2 + std::time::Duration::from_secs(1)).await;
        assert!(a.spare.lock().await.is_some(), "used within the rest: kept");
        tokio::time::sleep(super::REST).await;
        assert!(a.spare.lock().await.is_none(), "unused for a whole rest: ended");
    }

    /// Review 7, #8: a coding job whose agent exits with an error is an error, never a done card.
    #[tokio::test]
    async fn a_job_whose_agent_fails_is_an_error() {
        let dir = std::env::temp_dir().join(format!("sc-brain-job-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let run = |code: u8| {
            let fake = dir.join(format!("fake-claude-{code}.cmd"));
            std::fs::write(&fake, format!("@echo {{\"type\":\"result\",\"result\":\"tried\"}}\r\n@exit /b {code}\r\n")).unwrap();
            let dir = dir.clone();
            async move { super::run_job_with(super::Agent::Claude, Some(fake), &dir, "fix it", &Default::default()).await }
        };
        let bad = run(3).await;
        assert!(bad.as_ref().is_err_and(|e| e.contains("stopped with an error")), "{bad:?}");
        let good = run(0).await;
        assert!(good.as_ref().is_ok_and(|s| s.contains("finished")), "{good:?}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Review 6, #23: a child Windows would not put in our job could outlive a forced Quit: it is stopped at once.
    #[tokio::test]
    async fn a_child_that_cannot_be_tied_is_stopped() {
        let mut c = tokio::process::Command::new("ping")
            .args(["-n", "30", "127.0.0.1"])
            .stdout(std::process::Stdio::null())
            .spawn()
            .unwrap();
        assert!(super::tie_to(None, &mut c).is_err());
        let ended = tokio::time::timeout(std::time::Duration::from_secs(3), c.wait()).await;
        assert!(ended.is_ok_and(|s| !s.unwrap().success()), "stopped, not left running");
    }

    /// 0.0.5: an agent that is dropped takes the programs it started with it. The helper holds the pipe open while it
    /// lives, so the pipe ends only when it does.
    #[cfg(windows)]
    #[tokio::test]
    async fn an_agent_ends_with_the_programs_it_started() {
        use tokio::io::AsyncReadExt;
        let mut cmd = tokio::process::Command::new("cmd");
        cmd.args(["/c", "ping -n 60 127.0.0.1"]).stdout(std::process::Stdio::piped()).kill_on_drop(true);
        let mut agent = super::start_whole(&mut cmd).unwrap();
        let mut out = agent.stdout.take().unwrap();
        out.read_u8().await.unwrap(); // the helper runs
        drop(agent);
        let ended = tokio::time::timeout(std::time::Duration::from_secs(10), out.read_to_end(&mut vec![])).await;
        assert!(ended.is_ok(), "its helper still runs");
    }

    /// Review 7, #14: Quit ends every tied child and checks that none is left, or says which are.
    #[tokio::test]
    async fn ending_the_job_ends_every_child_and_checks_it() {
        let job = super::new_job();
        let mut c = tokio::process::Command::new("ping")
            .args(["-n", "30", "127.0.0.1"])
            .stdout(std::process::Stdio::null())
            .spawn()
            .unwrap();
        super::tie_to(job, &mut c).unwrap();
        // end_job returns as soon as the job counts no running program; the limit only gives up on a stuck one,
        // so a busy PC gets plenty (r32i). Then the child's own exit is awaited, not a time: had it not been
        // ended, ping would finish by itself and succeed.
        assert_eq!(super::end_job(job, std::time::Duration::from_secs(30)), Ok(()));
        assert!(!c.wait().await.unwrap().success(), "ended, not left running");
        assert_eq!(super::end_job(None, std::time::Duration::ZERO), Ok(()), "no job, so nothing was tied");
    }

    /// Review 6, #23: normal Quit stops the spare and the live process itself, before the forced exit.
    #[tokio::test]
    async fn stop_ends_the_spare_at_once() {
        use crate::model::Model;
        let exe = std::env::var_os("ComSpec").map_or_else(|| "cmd".into(), std::path::PathBuf::from);
        let dir = std::env::temp_dir().join(format!("sc-brain-stop-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let a = super::CliAgent {
            agent: super::Agent::Codex,
            exe,
            model: None,
            dir,
            spare: Default::default(),
            live: Default::default(),
            used: Default::default(),
            off: &[],
            codex: Default::default(),
        };
        a.warm().await;
        assert!(a.spare.lock().await.is_some());
        a.stop().await;
        assert!(a.spare.lock().await.is_none() && a.live.lock().await.is_none());
    }

    /// Review 8b, #10: an agent that never reads its request, or never writes a line, is not waited on forever.
    #[tokio::test]
    async fn an_agent_that_never_reads_or_writes_is_given_up_on() {
        let short = std::time::Duration::from_millis(200);
        let (mut ours, _theirs) = tokio::io::duplex(8);
        let hang = std::time::Duration::from_secs(3);
        let sent = tokio::time::timeout(hang, super::send(&mut ours, &[b'x'; 64], &Default::default(), short)).await;
        assert!(sent.expect("waited on a full pipe").is_err());
        let (out, _writer) = tokio::io::duplex(8);
        let line = tokio::time::timeout(hang, super::next_line(&mut BufReader::new(out), short)).await;
        assert!(line.expect("waited on silence").unwrap_err().contains("quiet"));
    }

    /// Kimi review #5: an agent that has answered but stays alive is stopped, on cancel or after a while.
    #[tokio::test]
    async fn an_agent_that_stays_after_answering_is_stopped() {
        let ping = || {
            tokio::process::Command::new("ping")
                .args(["-n", "30", "127.0.0.1"])
                .stdout(std::process::Stdio::null())
                .kill_on_drop(true)
                .spawn()
                .unwrap()
        };
        let t = std::time::Instant::now();
        let mut c = ping();
        let r = tokio::time::timeout(
            std::time::Duration::from_secs(5),
            super::wait_end(&mut c, &Default::default(), std::time::Duration::from_millis(300)),
        )
        .await;
        r.expect("waited without end").expect("the finished answer is kept after the agent is stopped");
        assert!(c.try_wait().unwrap().is_some(), "stopped");
        let mut c = ping();
        let cancel = std::sync::Arc::new(crate::model::Cancel::default());
        let k = cancel.clone();
        tokio::spawn(async move {
            tokio::time::sleep(std::time::Duration::from_millis(200)).await;
            k.cancel();
        });
        let r = super::wait_end(&mut c, &cancel, std::time::Duration::from_secs(60)).await;
        assert_eq!(r.unwrap_err(), crate::model::CANCELLED);
        assert!(c.try_wait().unwrap().is_some(), "stopped");
        assert!(t.elapsed() < std::time::Duration::from_secs(4));
    }

    /// Review 8, B21: a child runs no code before it is in the job.
    #[tokio::test]
    async fn a_child_runs_nothing_before_it_is_tied() {
        let dir = std::env::temp_dir().join(format!("sc-brain-tied-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mark = dir.join("ran");
        let _ = std::fs::remove_file(&mark);
        let job = super::new_job();
        let mut cmd = tokio::process::Command::new("cmd");
        cmd.args(["/c", "echo x>ran"]).current_dir(&dir).kill_on_drop(true);
        let m = mark.clone();
        let mut c = super::start(&mut cmd, |c| {
            std::thread::sleep(std::time::Duration::from_millis(500));
            assert!(!m.exists(), "ran before it was tied");
            super::tie_to(job, c)
        })
        .unwrap();
        assert!(c.wait().await.unwrap().success() && mark.exists(), "runs once tied");
        // No job: refused, and it never ran.
        let _ = std::fs::remove_file(&mark);
        let r = super::start(&mut cmd, |c| super::tie_to(None, c));
        assert!(r.is_err());
        std::thread::sleep(std::time::Duration::from_millis(500));
        assert!(!mark.exists(), "an untied child never runs");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Review 8, B21: a process we may not look at is still running; its folder stays.
    #[cfg(windows)]
    #[test]
    fn a_process_we_may_not_open_counts_as_running() {
        use windows::Win32::Foundation::{ERROR_ACCESS_DENIED, ERROR_INVALID_PARAMETER};
        assert!(super::alive_open(Err(ERROR_ACCESS_DENIED.into())));
        assert!(!super::alive_open(Err(ERROR_INVALID_PARAMETER.into())));
    }

    /// Review 8, B21: an endless reply is refused instead of kept whole.
    #[tokio::test]
    async fn an_endless_reply_is_refused() {
        let line = format!("{}\n", serde_json::json!({"role": "assistant", "content": "y".repeat(100_000)}));
        let out = line.repeat(30);
        let mut lines = tokio::io::BufReader::new(out.as_bytes());
        let r = super::read_reply(Agent::Kimi, &mut lines, &mut |_| {}, &mut |_, _, _| {}, &Default::default()).await;
        assert_eq!(r.unwrap_err(), "The answer is too long.");
    }

    /// One endless line with no end is refused before it is held whole (r8c not done).
    #[tokio::test]
    async fn an_endless_line_is_refused() {
        let out = vec![b'x'; crate::model::MAX_LINE + 2];
        let mut lines = tokio::io::BufReader::new(&out[..]);
        let r = super::read_reply(Agent::Kimi, &mut lines, &mut |_| {}, &mut |_, _, _| {}, &Default::default()).await;
        assert_eq!(r.unwrap_err(), "The answer is too long.");
    }

    use super::*;

    #[test]
    fn calls_are_split_from_the_spoken_part() {
        let (t, c) = split_calls("Opening Paint now.\nCALLS: [{\"name\":\"act\",\"args\":{\"steps\":[]}}]");
        assert_eq!(t, "Opening Paint now.");
        assert_eq!(c[0].name, "act");
        let (_, bad) = split_calls("Hi\nCALLS: [oops");
        assert_eq!(bad[0].name, "_bad_calls");
        assert!(split_calls("Just words.").1.is_empty());
    }

    #[test]
    fn a_running_claude_gets_only_the_new_messages() {
        let user = |t: &str| Msg::User(vec![Part::Text(t.into())]);
        let mut req =
            Request { system: "SYS".into(), msgs: vec![user("<screen>big screen</screen> type hello")], ..Default::default() };
        let head = header(&req);
        let mut sent = req.msgs.clone();
        sent.push(Msg::Assistant { text: "Typing.".into(), calls: vec![], raw: None });
        req.msgs = sent.clone();
        req.msgs.push(Msg::Results(vec![("call_0".into(), "Step 1: done.".into())]));
        let line = follow_up(&head, &sent, &req).expect("continues");
        assert!(line.contains("Step 1: done.") && !line.contains("big screen") && !line.contains("SYS"), "{line}");
        // Another task, other instructions or an edited past all start a fresh process.
        assert!(follow_up(&head, &sent, &Request { msgs: vec![user("new task")], ..req.clone() }).is_none());
        assert!(follow_up("other", &sent, &req).is_none());
        assert!(follow_up(&head, &[], &req).is_none());
    }

    #[test]
    fn the_prompt_never_goes_on_the_command_line() {
        for (_, a) in Agent::ALL {
            let args = a.args(Some("m1"), Path::new("C:/x"), &[]).join(" ");
            assert!(!args.contains("<instructions>"));
        }
        assert_eq!(Agent::Codex.args(Some("m1"), Path::new("C:/x"), &[]).last().unwrap(), "-");
    }

    /// SEC-009: as the thinking AI, Codex runs without its shell and the person's own config.
    #[test]
    fn brains_run_without_their_own_tools() {
        let codex = Agent::Codex.args(None, Path::new("C:/x"), &known_off("apps  stable  true")).join(" ");
        for f in ["--ignore-user-config", "--ignore-rules", "-s read-only", "--disable apps"] {
            assert!(codex.contains(f), "{codex}");
        }
    }

    /// r31a2: only the switches this Codex knows are passed; an older one would stop at an unknown name.
    #[test]
    fn only_known_codex_switches_are_passed() {
        let list = "apps                 stable   true\nshell_tool           stable   true\nhooks  experimental false\n";
        assert_eq!(known_off(list), ["shell_tool", "apps", "hooks"]);
        assert!(known_off("").is_empty());
    }
}
