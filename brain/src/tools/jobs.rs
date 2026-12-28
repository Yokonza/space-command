//! Work handed on: a job for a coding agent, and a call to an MCP server.

use super::*;

impl Kit {
    /// A job for a coding agent, after the person's yes; with the app there it ends as a card.
    pub(super) async fn hand_to_agent(&self, a: &Value, cancel: &Cancel) -> Result<String, String> {
        // The person's choice in Connections wins over the agent the AI named.
        let who = match self.coder() {
            Some(c) => c,
            None => field(a, "agent")?,
        };
        let agent = match who {
            "codex" => Agent::Codex,
            "claude-code" => Agent::Claude,
            other => return Err(format!("{other} cannot take jobs yet.")),
        };
        let (folder, job) = (field(a, "folder")?, field(a, "job")?);
        self.cleared("hand_to_agent", false, &json!({"agent": who, "folder": folder, "job": job})).await?;
        *self.last_job.lock().expect("job") = Some(folder.into());
        // With the app there, the job runs on in the background and ends as a card.
        if let Some(card) = self.on_card.clone() {
            let stop = self.jobs.lock().expect("jobs").clone();
            // Stopped while approving: the app stops the request before it replaces `jobs` (review 8b, #6).
            if cancel.is_on() {
                return Err("Stopped.".into());
            }
            let (who, folder, job, agents) = (who.to_string(), folder.to_string(), job.to_string(), self.agents.clone());
            tokio::spawn(async move {
                let (end, word, said) = match agents.run(agent, Path::new(&folder), &job, &stop).await {
                    Ok(s) => ("done", "finished", format!("{s}\n(Its word is not proof. Check the files and tests.)")),
                    Err(_) if stop.is_on() => ("stopped", "stopped", "You stopped it.".into()),
                    Err(e) => ("failed", "failed", e),
                };
                card(&format!("{who} {word}: {job}"), &said, end);
            });
            return Ok("It runs in the background. Tell the person a card shows the result when it ends.".into());
        }
        let said = self.agents.run(agent, Path::new(folder), job, cancel).await?;
        Ok(info("agent (its word is not proof; check the files and tests)", &said))
    }

    /// A call to an MCP server's tool, after its approval; one that may have happened is never sent again.
    pub(super) async fn mcp_call(&self, n: &str, a: &Value) -> Result<String, String> {
        let (server, tool) = n[5..].split_once("__").ok_or("Unknown tool.")?;
        let m = self.mcp.iter().find(|m| m.server == server).ok_or("That MCP server is not connected.")?;
        let t = m.tools.iter().find(|t| t.name == tool).ok_or("Unknown tool.")?;
        let key = format!("{n} {a}");
        if self.unsure.lock().expect("unsure").contains(&key) {
            return Err("I am not sure the same call earlier happened, so I will not send it again. Tell the person.".into());
        }
        self.cleared(n, t.read_only, a).await?;
        match tokio::time::timeout(self.mcp_timeout, m.call(tool, a.clone())).await {
            Ok(Ok(r)) => Ok(info(&format!("mcp {server}"), &r)),
            Ok(Err(f)) if !f.lost => Err(f.why),
            Ok(Err(f)) => {
                self.unsure.lock().expect("unsure").push(key);
                Err(format!("{} I am not sure the call happened; do not repeat it.", f.why))
            }
            Err(_) => {
                self.unsure.lock().expect("unsure").push(key);
                Err(format!("{server} did not answer in time. I am not sure it happened; do not repeat it."))
            }
        }
    }
}
