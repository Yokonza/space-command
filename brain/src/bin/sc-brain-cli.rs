//! Test program: `sc-brain-cli ask "..." --provider X [--model M] [--desk fake|pipe] [--pipe NAME]
//! [--mode act|guide|ask] [--effort low]`. With `--desk pipe`, the Hands secret is read from stdin.
//! Prints each stage with its time.

use sc_brain::cli_agent::{Agent, CliAgent};
use sc_brain::desk::{Desk, FakeDesk};
use sc_brain::keys::{CredentialManager, Keys};
use sc_brain::model::{Cancel, Model};
use sc_brain::planner::{Budget, Mode, Planner, Update};
use sc_brain::providers::{Http, PRESETS};
use sc_brain::tools::{Approver, HandsApprover, Kit, NoOneThere};
use serde_json::{Value, json};
use std::io::Write;
use std::sync::Arc;
use std::time::Instant;

fn model(provider: &str, name: Option<String>, effort: Option<String>, base: Option<String>) -> Result<Arc<dyn Model>, String> {
    if let Some((_, a)) = Agent::ALL.iter().find(|(n, _)| *n == provider) {
        return Ok(Arc::new(CliAgent::new(*a, name)?));
    }
    let (api, url, key_id) = match PRESETS.iter().find(|p| p.0 == provider) {
        Some(p) => (p.1, base.unwrap_or(p.2.to_string()), p.3),
        None if provider == "custom" => (sc_brain::providers::Api::Chat, base.ok_or("custom needs --base")?, "custom"),
        None => {
            let names: Vec<&str> = PRESETS.iter().map(|p| p.0).chain(Agent::ALL.iter().map(|a| a.0)).collect();
            return Err(format!("Unknown provider. Choose one of: {}, custom", names.join(", ")));
        }
    };
    let key = if key_id.is_empty() {
        None
    } else {
        Some(
            CredentialManager
                .get(key_id)
                .ok_or(format!("No key saved for {provider} (Credential Manager: SpaceCommand/{key_id})."))?,
        )
    };
    let name = name.or((provider == "anthropic").then(|| "claude-opus-5-5".into())).ok_or("Give --model for this provider.")?;
    let mut h = Http::new(api, &url, &name, key);
    h.effort = effort;
    Ok(Arc::new(h))
}

#[tokio::main]
async fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().map(String::as_str) != Some("ask") || args.len() < 2 {
        eprintln!(
            "usage: sc-brain-cli ask \"text\" --provider X [--model M] [--desk fake|pipe] [--pipe NAME] [--mode act|guide|ask] [--effort low] [--base URL]"
        );
        std::process::exit(2);
    }
    let flag = |f: &str| args.iter().position(|a| a == f).and_then(|i| args.get(i + 1)).cloned();
    if let Err(e) = run(&args[1], flag).await {
        eprintln!("error: {e}");
        std::process::exit(1);
    }
}

async fn run(text: &str, flag: impl Fn(&str) -> Option<String>) -> Result<(), String> {
    let start = Instant::now();
    let ms = move || start.elapsed().as_millis();
    let provider = flag("--provider").unwrap_or("ollama".into());
    let model = model(&provider, flag("--model"), flag("--effort"), flag("--base"))?;
    println!("[{:>6} ms] brain: {}", ms(), model.name());
    let desk: Arc<dyn Desk> = match flag("--desk").as_deref().unwrap_or("fake") {
        "fake" => Arc::new(FakeDesk::default()),
        #[cfg(windows)]
        "pipe" => {
            let mut secret = String::new();
            std::io::stdin().read_line(&mut secret).map_err(|e| e.to_string())?;
            let name = flag("--pipe").ok_or("--desk pipe needs --pipe NAME")?;
            let (c, _events) = sc_brain::hands_client::HandsClient::connect(&name, secret.trim()).await?;
            Arc::new(c)
        }
        other => return Err(format!("unknown desk {other}")),
    };
    println!("[{:>6} ms] desk ready", ms());
    let mode = match flag("--mode").as_deref().unwrap_or("act") {
        "ask" => Mode::Ask,
        "guide" => Mode::Guide,
        _ => Mode::Act,
    };
    // On the fake desk nobody can answer, so every question is a no.
    let approver: Arc<dyn Approver> =
        if flag("--desk").as_deref() == Some("pipe") { Arc::new(HandsApprover(desk.clone())) } else { Arc::new(NoOneThere) };
    let kit = Kit::new(
        Arc::new(CredentialManager),
        approver,
        Arc::new(|p: &str, v: &Value| {
            println!("\n[setting] {p} = {v}");
            Ok(())
        }),
    );
    let planner = Planner {
        model,
        vision: None,
        desk,
        kit: Arc::new(kit),
        mode,
        budget: Budget::default(),
        pictures: false,
        cancel: Arc::new(Cancel::default()),
        settings: json!({}),
        history: Default::default(),
        // A developer tool, not the person's own words.
        origin: sc_brain::access::Origin::Agent,
    };
    let warm = planner.warm();
    let report = planner
        .run(text, Some(warm), &mut |u| match u {
            Update::Say(t) => {
                print!("{t}");
                let _ = std::io::stdout().flush();
            }
            Update::Stage(s, at) => println!("\n[{:>6} ms] {s}", at.as_millis()),
            Update::Guide { steps, .. } => println!("\n[guide] {steps}"),
            Update::Setting(p, v) => println!("\n[setting] {p} = {v}"),
            Update::Watch { title, until, .. } => println!("\n[watch] {title} until {until:?} (the CLI does not keep watching)"),
            Update::Step { what, proven } => println!("\n[step] {what} (proven: {proven})"),
            Update::Activity(_) => {}
            Update::Target(t) => println!("\n[target] {t}"),
            Update::Schedule(a, done) => {
                println!("\n[schedule] {a} (the CLI keeps no schedule)");
                let _ = done.set("The command line keeps no schedule, so nothing changed.".into());
            }
        })
        .await;
    println!(
        "[{:>6} ms] outcome {:?}, AI replies {}, steps {}, cost ${:.4}{}",
        ms(),
        report.outcome,
        report.calls,
        report.steps,
        report.cost,
        report.halted.map(|h| format!(", stopped: {h}")).unwrap_or_default()
    );
    Ok(())
}
