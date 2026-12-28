//! History and activity: past requests, receipts, money spent and usage.

use super::*;
use crate::store::Spent;

/// The sum of these amounts. Rust's own sum of nothing is -0.0, and the pages would show the minus.
fn total<'a>(spent: impl Iterator<Item = &'a Spent>) -> f64 {
    spent.map(|s| s.usd).sum::<f64>() + 0.0
}

/// Money spent in the person's own month, counted on this PC's clock as `spent_today` counts the day (FUNC-007).
fn month_usd(all: &[Spent], now: &str, local: &dyn Fn(i64) -> i64) -> f64 {
    let month = |when: &str| store::local_day(when, local).map(|d| d[..7].to_string());
    let this = month(now);
    total(all.iter().filter(|d| month(&d.when) == this))
}

/// r33w: who got what (the Privacy page), newest first: each send of the last requests, with when.
fn who_got(all: &[Done]) -> Vec<Value> {
    let sends = all.iter().flat_map(|d| d.stages.iter().map(move |(s, _)| (d, s)));
    sends
        .filter(|(_, s)| s.starts_with("Sent to ") || s.starts_with("Stays on this PC"))
        .take(12)
        .map(|(d, s)| json!({"when": d.when, "line": s}))
        .collect()
}

/// The last 14 daily totals on the person's own clock, oldest first.
fn daily_usd(all: &[Done], spent: &[Spent], now: std::time::SystemTime, local: &dyn Fn(i64) -> i64) -> Vec<Value> {
    (0..14)
        .rev()
        .map(|i| {
            let day = store::local_day(&store::iso(now - Duration::from_secs(i * 86400)), local).unwrap_or_default();
            let on = |when: &str| store::local_day(when, local).as_deref() == Some(day.as_str());
            let usd = total(spent.iter().filter(|s| on(&s.when)));
            json!({"date": day, "usd": usd, "tasks": all.iter().filter(|d| on(&d.when)).count()})
        })
        .collect()
}

impl App {
    pub(super) fn history_days(&self) -> u64 {
        self.get("/general/keep_history_days").as_u64().unwrap_or(30)
    }

    /// Money spent since midnight on this PC's clock (FUNC-007).
    pub(super) fn spent_today(&self) -> f64 {
        use crate::schedule::Zone;
        let local = |t| crate::schedule::Here.local(t);
        let today = store::local_day(&store::now(), &local);
        total(self.history.spent().iter().filter(|s| store::local_day(&s.when, &local) == today))
    }

    pub fn history(&self, query: &str) -> Vec<Value> {
        let q = query.to_lowercase();
        self.history
            .all()
            .iter()
            .filter(|d| !d.text.is_empty() && d.text.to_lowercase().contains(&q))
            .map(|d| json!({"id": d.id, "text": d.text, "when": d.when, "outcome": d.outcome, "ms": d.ms, "usd": d.usd, "checks": d.checks}))
            .collect()
    }

    pub fn receipt(&self, task: &str) -> Result<Value, String> {
        let all = self.history.all();
        let d = all.iter().find(|d| d.id == task).ok_or("No receipt for that task.")?;
        Ok(json!({"task": d.id, "title": d.text, "outcome": d.outcome, "steps": d.steps, "usd": d.usd, "ms": d.ms,
            "trace": d.trace, "checks": d.checks}))
    }

    /// "Delete my history": every request and receipt, what was said, Hands' journals and its undo list. What was spent
    /// stays, and so do routines and memory. A running task goes on, and its entry comes after it as usual.
    pub async fn forget_history(&self) -> Result<(), String> {
        let undo = self.hands.call(Cmd::ForgetUndo).await;
        for turns in [&self.turns, &self.agent_turns] {
            lock(turns).1.clear();
        }
        lock(&self.said_beside).clear();
        self.history.prune(0).map_err(|e| format!("Your history was not deleted: {}", store::plain_io(&e)))?;
        store::prune_journals(&hands_dir(&self.dir), 0);
        self.prune_rows(0).map_err(|e| format!("Your history is deleted, but the list of rows is not. {e}"))?;
        self.ui.emit("forgotten", Value::Null);
        undo.map(drop).map_err(|e| format!("Your history is deleted, but the list for Undo is not. Try again. {e}"))
    }

    /// Offers to take back what the person's order just did, with one button. `since`: when it began, in seconds since
    /// 1970; something older is not what they mean now.
    pub(super) async fn offer_undo(&self, since: u64) {
        if let Ok(Reply::CanUndo { what: Some(what), at }) = self.hands.call(Cmd::CanUndo).await
            && at >= since
        {
            self.ui.emit("undo", json!({"what": what, "at": at}));
        }
    }

    /// That button. Something newer was done meanwhile: that is offered instead, and nothing is taken back.
    pub async fn undo_offered(&self, what: &str, at: u64) -> Result<(), String> {
        if lock(&self.saved).state.paused {
            return Err("Space Command is paused. Resume it first.".into());
        }
        let stop = lock(&self.beside).clone();
        match self.hands.call(Cmd::CanUndo).await? {
            Reply::CanUndo { what: Some(w), at: t } if w == what && t == at => {}
            Reply::CanUndo { what: Some(w), at: t } => {
                self.ui.emit("undo", json!({"what": w, "at": t}));
                self.toast("Something newer was done since. Undo now takes that back.", "info");
                return Ok(());
            }
            _ => return Err("That cannot be taken back any more.".into()),
        }
        self.ui.emit("undo", Value::Null);
        self.beside_a_task("undo that", stop).await;
        Ok(())
    }

    pub fn usage(&self) -> Value {
        let (all, spent) = (self.history.all(), self.history.spent());
        let now = std::time::SystemTime::now();
        let days = daily_usd(&all, &spent, now, &|t| {
            use crate::schedule::Zone;
            crate::schedule::Here.local(t)
        });
        let mut by: BTreeMap<String, Vec<u64>> = BTreeMap::new();
        for d in all.iter() {
            for (s, ms) in &d.stages {
                by.entry(s.clone()).or_default().push(*ms);
            }
        }
        let speed: Vec<Value> = by
            .into_iter()
            .map(|(stage, mut v)| {
                v.sort_unstable();
                let at = |p: f64| v[((v.len() - 1) as f64 * p).round() as usize];
                json!({"stage": stage, "p50_ms": at(0.5), "p95_ms": at(0.95)})
            })
            .collect();
        let mut whole: Vec<u64> = all.iter().map(|d| d.ms).filter(|ms| *ms > 0).collect();
        whole.sort_unstable();
        json!({
            "usual_ms": whole.get(whole.len().saturating_sub(1) / 2),
            "today_usd": self.spent_today(),
            "month_usd": month_usd(&spent, &store::now(), &|t| {
                use crate::schedule::Zone;
                crate::schedule::Here.local(t)
            }),
            "days": days, "speed": speed, "sent": who_got(&all),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::tests::*;

    /// Seen in the room: with nothing spent Home said "-$0.00", as the sum of no amounts is -0.0.
    #[test]
    fn nothing_spent_is_zero_without_a_minus() {
        let dir = std::env::temp_dir().join(format!("sc-zero-{}", std::process::id()));
        let a = App::at(dir.clone(), Box::new(NoUi), Box::new(Mute));
        let u = a.usage();
        let all = [&u["today_usd"], &u["month_usd"], &u["days"][0]["usd"]].map(|v| v.to_string());
        assert_eq!(all, ["0.0", "0.0", "0.0"]);
        let _ = std::fs::remove_dir_all(dir);
    }

    /// FUNC-007 nit: an evening request just before midnight UTC counts in the person's month where it is already
    /// the 1st, and the month before no longer does.
    #[test]
    fn the_month_total_counts_by_the_local_month() {
        let done = |when: &str, usd: f64| Spent { id: when.into(), when: when.into(), usd };
        let all = [done("2026-11-30T20:00:00Z", 1.0), done("2026-11-30T10:00:00Z", 2.0)];
        let ten_hours_ahead = |t: i64| t + 10 * 3600;
        assert_eq!(month_usd(&all, "2026-12-01T01:00:00Z", &ten_hours_ahead), 1.0);
    }

    #[test]
    fn the_daily_chart_counts_by_the_local_day() {
        let done = |when: &str, usd: f64| Spent { id: when.into(), when: when.into(), usd };
        let all = [done("2026-12-21T20:30:00Z", 1.0), done("2026-12-21T12:00:00Z", 2.0)];
        let plus_six = |t: i64| t + 6 * 3600;
        let now = std::time::UNIX_EPOCH + Duration::from_secs(1_797_945_605);
        let days = daily_usd(&[], &all, now, &plus_six);
        let day = |date: &str| days.iter().find(|d| d["date"] == date).unwrap();
        assert_eq!(day("2026-12-22")["usd"], json!(1.0), "after midnight here, still yesterday in UTC");
        assert_eq!(day("2026-12-21")["usd"], json!(2.0));
    }

    /// r33w: the Privacy page's "Who gets what": the newest sends first, to whom and how large, with when.
    #[test]
    fn who_got_what_lists_each_send_newest_first() {
        let done = |when: &str, stages: &[&str]| Done {
            id: when.into(),
            text: String::new(),
            when: when.into(),
            outcome: "Explained".into(),
            ms: 0,
            usd: 0.0,
            steps: vec![],
            stages: stages.iter().map(|s| (s.to_string(), 5)).collect(),
            trace: vec![],
            hands_task: None,
            private: false,
            person: false,
            window: None,
            checks: vec![],
        };
        let all = [
            done(
                "2026-12-22T10:00:00Z",
                &["Sent to the seeing AI (gpt-4o): text and a picture, 84 KB", "Sent to Claude: text only, 3 KB"],
            ),
            done("2026-12-22T09:00:00Z", &["AI reply 1 ended", "Stays on this PC: text only, 1 KB"]),
        ];
        let got = who_got(&all);
        assert_eq!(got.len(), 3);
        assert_eq!(
            got[0],
            json!({"when": "2026-12-22T10:00:00Z", "line": "Sent to the seeing AI (gpt-4o): text and a picture, 84 KB"})
        );
        assert_eq!(got[2]["line"], "Stays on this PC: text only, 1 KB");
    }
}
