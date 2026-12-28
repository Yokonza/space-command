//! The real desk: one JSON line per message over Hands' private pipe.

use crate::desk::Desk;
use async_trait::async_trait;
use sc_core::protocol::{Act, Ask, Cmd, Event, MAX_LINE, Reply, Tell};
use sc_core::step::Action;
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::SeqCst};
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncWrite, AsyncWriteExt, BufReader};
use tokio::sync::{Mutex, mpsc, oneshot};

/// The error when Hands does not answer in time. For a step this means "unknown".
pub const TIMED_OUT: &str = "Hands did not answer in time.";

type Waiting = Arc<Mutex<HashMap<u64, oneshot::Sender<Result<Reply, String>>>>>;

pub struct HandsClient {
    writer: Mutex<Box<dyn AsyncWrite + Send + Unpin>>,
    waiting: Waiting,
    next: AtomicU64,
    closed: Arc<AtomicBool>,
    /// Longest wait for one answer.
    pub timeout: Duration,
    /// For anything that may wait on the person's approval (60 s inside Hands): longer, so a
    /// late yes never acts after the brain gave up.
    pub slow_timeout: Duration,
}

impl HandsClient {
    /// Connects to `\\.\pipe\<name>` and says hello. Events (stop key, approvals) arrive on the receiver.
    #[cfg(windows)]
    pub async fn connect(name: &str, secret: &str) -> Result<(Self, mpsc::UnboundedReceiver<Event>), String> {
        let pipe = tokio::net::windows::named_pipe::ClientOptions::new()
            .open(format!(r"\\.\pipe\{name}"))
            .map_err(|e| format!("Hands is not running ({e})."))?;
        Self::over(pipe, secret).await
    }

    /// Works over any byte stream, so tests can use an in-memory pipe.
    pub async fn over<S: AsyncRead + AsyncWrite + Send + 'static>(
        stream: S,
        secret: &str,
    ) -> Result<(Self, mpsc::UnboundedReceiver<Event>), String> {
        let (read, write) = tokio::io::split(stream);
        let waiting: Waiting = Arc::default();
        let (events, rx) = mpsc::unbounded_channel();
        let w = waiting.clone();
        let closed = Arc::new(AtomicBool::new(false));
        let gone = closed.clone();
        tokio::spawn(async move {
            let mut lines = BufReader::new(read).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                if line.len() > MAX_LINE {
                    break;
                }
                let Ok(tell) = serde_json::from_str::<Tell>(&line) else { continue };
                let (id, answer) = match tell {
                    Tell::Reply { id, ok } => (id, Ok(ok)),
                    Tell::Failed { id, why } => (id, Err(why)),
                    Tell::Event(e) => {
                        let _ = events.send(e);
                        continue;
                    }
                };
                if let Some(tx) = w.lock().await.remove(&id) {
                    let _ = tx.send(answer);
                }
            }
            // Hands went away: every waiting request fails instead of hanging.
            gone.store(true, SeqCst);
            for (_, tx) in w.lock().await.drain() {
                let _ = tx.send(Err("Hands stopped.".into()));
            }
        });
        let c = Self {
            writer: Mutex::new(Box::new(write)),
            waiting,
            next: AtomicU64::new(1),
            closed,
            timeout: Duration::from_secs(60),
            slow_timeout: Duration::from_secs(90),
        };
        c.call(Cmd::Hello { secret: secret.into() }).await?;
        Ok((c, rx))
    }
}

#[async_trait]
impl Desk for HandsClient {
    async fn call(&self, cmd: Cmd) -> Result<Reply, String> {
        let wait = match &cmd {
            // A command may run as long as the person allowed it (r26b).
            Cmd::Step { action: Act::Do(Action::RunCommand { timeout_s, .. }), .. } => {
                self.slow_timeout + command_time(*timeout_s)
            }
            Cmd::Step { .. } | Cmd::Replay { .. } | Cmd::Confirm { .. } => self.slow_timeout,
            _ => self.timeout,
        };
        let mut sent = None;
        // One deadline for the whole call. The number is taken under the writer lock, so numbers
        // reach Hands in order.
        let r = tokio::time::timeout(wait, async {
            let mut w = self.writer.lock().await;
            if self.closed.load(SeqCst) {
                return Err("Hands stopped.".to_string());
            }
            let id = self.next.fetch_add(1, SeqCst);
            let mut line = serde_json::to_string(&Ask { id, cmd }).map_err(|e| e.to_string())?;
            line.push('\n');
            let (tx, rx) = oneshot::channel();
            self.waiting.lock().await.insert(id, tx);
            sent = Some(id);
            let wrote = async {
                w.write_all(line.as_bytes()).await?;
                w.flush().await
            };
            if let Err(e) = wrote.await {
                return Err(format!("Could not reach Hands: {e}"));
            }
            drop(w);
            rx.await.unwrap_or_else(|_| Err("Hands stopped.".into()))
        })
        .await;
        let r = r.unwrap_or_else(|_| Err(TIMED_OUT.into()));
        if r.is_err()
            && let Some(id) = sent
        {
            self.waiting.lock().await.remove(&id);
        }
        r
    }
}

/// The longest a command may run: Hands' rule (0: a minute, at most an hour).
fn command_time(seconds: u32) -> Duration {
    Duration::from_secs(if seconds == 0 { 60 } else { u64::from(seconds.min(3600)) })
}

#[cfg(test)]
mod tests {
    use super::*;
    use sc_core::protocol::StopBy;

    #[test]
    fn a_command_is_waited_for_as_long_as_it_may_run() {
        assert_eq!(command_time(0), Duration::from_secs(60));
        assert_eq!(command_time(600), Duration::from_secs(600));
        assert_eq!(command_time(99_999), Duration::from_secs(3600));
    }

    /// A pretend Hands on the other end of an in-memory pipe.
    #[tokio::test]
    async fn answers_find_their_question_and_events_pass_through() {
        let (ours, theirs) = tokio::io::duplex(64 * 1024);
        tokio::spawn(async move {
            let (r, mut w) = tokio::io::split(theirs);
            let mut lines = BufReader::new(r).lines();
            while let Ok(Some(l)) = lines.next_line().await {
                let ask: Ask = serde_json::from_str(&l).unwrap();
                let tell = match ask.cmd {
                    Cmd::Hello { secret } if secret == "s3cret" => Tell::Reply { id: ask.id, ok: Reply::Done },
                    Cmd::Hello { .. } => Tell::Failed { id: ask.id, why: "wrong secret".into() },
                    Cmd::Routines => {
                        let ev = serde_json::to_string(&Tell::Event(Event::Stopped { by: StopBy::Key })).unwrap();
                        w.write_all(format!("{ev}\n").as_bytes()).await.unwrap();
                        Tell::Reply { id: ask.id, ok: Reply::Routines(vec!["a".into()]) }
                    }
                    _ => Tell::Failed { id: ask.id, why: "no".into() },
                };
                w.write_all(format!("{}\n", serde_json::to_string(&tell).unwrap()).as_bytes()).await.unwrap();
            }
        });
        let (c, mut events) = HandsClient::over(ours, "s3cret").await.unwrap();
        assert_eq!(c.call(Cmd::Routines).await, Ok(Reply::Routines(vec!["a".into()])));
        assert_eq!(events.recv().await, Some(Event::Stopped { by: StopBy::Key }));
        assert_eq!(c.call(Cmd::Windows).await, Err("no".into()));
    }

    /// Hands answers a question for the person late: a step may wait longer than a read.
    #[tokio::test]
    async fn approvals_get_more_time_than_reads() {
        let (ours, theirs) = tokio::io::duplex(64 * 1024);
        tokio::spawn(async move {
            let (r, mut w) = tokio::io::split(theirs);
            let mut lines = BufReader::new(r).lines();
            while let Ok(Some(l)) = lines.next_line().await {
                let ask: Ask = serde_json::from_str(&l).unwrap();
                if !matches!(ask.cmd, Cmd::Hello { .. }) {
                    tokio::time::sleep(Duration::from_millis(150)).await;
                }
                let tell = Tell::Reply { id: ask.id, ok: Reply::Answer(true) };
                w.write_all(format!("{}\n", serde_json::to_string(&tell).unwrap()).as_bytes()).await.unwrap();
            }
        });
        let (mut c, _) = HandsClient::over(ours, "x").await.unwrap();
        c.timeout = Duration::from_millis(50);
        c.slow_timeout = Duration::from_millis(400);
        assert_eq!(c.call(Cmd::Windows).await, Err(TIMED_OUT.into()));
        let ask = Cmd::Confirm { title: "t".into(), detail: "d".into() };
        assert_eq!(c.call(ask).await, Ok(Reply::Answer(true)));
    }

    /// Hands answers hello, then stops reading: a write that never ends still times out, and
    /// request numbers reach Hands in increasing order.
    #[tokio::test]
    async fn a_stuck_pipe_times_out_and_numbers_go_out_in_order() {
        let (ours, theirs) = tokio::io::duplex(256);
        let (tx, rx) = oneshot::channel::<Vec<u64>>();
        tokio::spawn(async move {
            let (r, mut w) = tokio::io::split(theirs);
            let mut lines = BufReader::new(r).lines();
            let mut ids = vec![];
            while let Ok(Some(l)) = lines.next_line().await {
                let ask: Ask = serde_json::from_str(&l).unwrap();
                ids.push(ask.id);
                if matches!(ask.cmd, Cmd::Hello { .. }) {
                    let tell = Tell::Reply { id: ask.id, ok: Reply::Done };
                    w.write_all(format!("{}\n", serde_json::to_string(&tell).unwrap()).as_bytes()).await.unwrap();
                }
                if ids.len() == 9 {
                    break;
                }
            }
            let _ = tx.send(ids);
            std::future::pending::<()>().await;
        });
        let (mut c, _) = HandsClient::over(ours, "x").await.unwrap();
        c.timeout = Duration::from_millis(300);
        let c = Arc::new(c);
        let calls: Vec<_> = (0..8)
            .map(|_| {
                let c = c.clone();
                tokio::spawn(async move { c.call(Cmd::Windows).await })
            })
            .collect();
        for h in calls {
            assert_eq!(h.await.unwrap(), Err(TIMED_OUT.into()));
        }
        let ids = rx.await.unwrap();
        assert!(ids.windows(2).all(|p| p[0] < p[1]), "{ids:?}");
        // Now nobody reads: one long line fills the pipe, and the call still ends on time.
        let big = Cmd::Instant { text: "x".repeat(10_000), window: None };
        let t = std::time::Instant::now();
        assert_eq!(c.call(big).await, Err(TIMED_OUT.into()));
        assert!(t.elapsed() < Duration::from_secs(2));
    }

    #[tokio::test]
    async fn a_dead_hands_fails_quickly() {
        let (ours, theirs) = tokio::io::duplex(1024);
        drop(theirs);
        assert!(HandsClient::over(ours, "x").await.is_err());
    }
}
