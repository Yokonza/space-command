//! The pipe to the app: reads each message, answers Stop and Resume at once, and queues the rest for the worker.

use super::*;

/// Starts Hands. Standard input gives the pipe name, then the secret, one per line.
pub fn run() -> Result<(), String> {
    let mut lines = std::io::stdin().lines();
    let mut next = || lines.next().and_then(Result::ok).unwrap_or_default();
    let (name, secret) = (next(), next());
    if secret.len() < 32 {
        return Err("the secret must be at least 32 characters".into());
    }
    let parent = Arc::new(Parent::find()?);
    APP.store(parent.pid, std::sync::atomic::Ordering::SeqCst);
    let pipe = Arc::new(Pipe::create(name.trim())?);
    // If App disappears, let go of everything and stop.
    std::thread::spawn({
        let parent = parent.clone();
        move || {
            parent.wait();
            input::release_ours();
            crate::record::finish();
            crate::exit(0)
        }
    });
    // Another program that comes first is put out unheard, and App still gets its turn.
    let until = std::time::Instant::now() + Duration::from_secs(30);
    while pipe.accept(until.saturating_duration_since(std::time::Instant::now()))? != parent.pid {
        pipe.put_out()?;
    }
    let mut lines = pipe.reader();
    let hello = match lines.next_line() {
        Line::Text(t) => serde_json::from_str::<Ask>(&t).ok(),
        _ => None,
    };
    match hello {
        Some(Ask { id, cmd: Cmd::Hello { secret: s } }) if same_secret(&s, secret.trim()) => {
            send(&pipe, Tell::Reply { id, ok: Reply::Done })
        }
        _ => return Err("the first message was not a correct hello".into()),
    }

    std::thread::spawn(recover_journals);
    let stop = Arc::new(Stop::default());
    let (tell, events) = channel::<Event>();
    hooks::start(stop.clone(), tell.clone())?;
    std::thread::spawn({
        let pipe = pipe.clone();
        move || {
            for e in events {
                send(&pipe, Tell::Event(e));
            }
        }
    });
    // Resumed goes the way Stopped goes, so it never overtakes it (r32g).
    let in_order = tell.clone();
    let (work, jobs) = channel::<(Ask, u64)>();
    std::thread::spawn({
        let (pipe, stop) = (pipe.clone(), stop.clone());
        move || {
            let mut hands = Hands::new(stop.clone(), tell);
            hands.pc = crate::pc::Index::start();
            for (Ask { id, cmd }, came) in jobs {
                let answer = match stale(&cmd, came, stop.generation()) {
                    true => Err("you pressed stop after this was asked, so it was not done".into()),
                    false => {
                        hands.asked = Some(came);
                        hands.handle(cmd)
                    }
                };
                send(
                    &pipe,
                    match answer {
                        Ok(ok) => Tell::Reply { id, ok },
                        Err(why) => Tell::Failed { id, why },
                    },
                );
            }
        }
    });

    // r42: this thread never writes. An App that reads nothing fills the pipe, and a write from here then kept the next
    // Stop unread.
    let (say, answers) = channel::<Tell>();
    std::thread::spawn({
        let pipe = pipe.clone();
        move || {
            for t in answers {
                send(&pipe, t);
            }
        }
    });
    let answer = |t: Tell| {
        let _ = say.send(t);
    };
    let mut last_id = 0;
    loop {
        let text = match lines.next_line() {
            Line::Text(t) => t,
            Line::TooLong => return Err("a message was too long".into()),
            Line::Closed => {
                input::release_ours();
                crate::record::finish();
                crate::page::close_all();
                return Ok(());
            }
        };
        let Ok(ask) = serde_json::from_str::<Ask>(&text) else {
            answer(Tell::Failed { id: 0, why: "I could not read that message".into() });
            continue;
        };
        // Every message has a new, higher number, so an old one cannot be sent again.
        if ask.id <= last_id {
            answer(Tell::Failed { id: ask.id, why: "this message number was already used".into() });
            continue;
        }
        last_id = ask.id;
        match ask.cmd {
            Cmd::Stop => {
                hooks::halt(StopBy::App);
                input::release_ours();
                // An open question closes as a no.
                approve::close_all();
                answer(Tell::Reply { id: ask.id, ok: Reply::Done });
            }
            Cmd::Resume => {
                stop.resume();
                let _ = in_order.send(Event::Resumed);
                answer(Tell::Reply { id: ask.id, ok: Reply::Done });
            }
            Cmd::Hello { .. } => answer(Tell::Failed { id: ask.id, why: "already connected".into() }),
            _ => {
                let _ = work.send((ask, stop.generation()));
            }
        }
    }
}

/// Work that waited in the queue while a stop came is thrown away, even after Resume (review 2).
/// Looking, reading, ending a task and ending a recording are still answered; a search may scroll, so it is not (review 13, #6),
/// and a screenshot is not taken after a Stop either (SEC-014).
fn stale(cmd: &Cmd, came: u64, now: u64) -> bool {
    came != now
        && matches!(
            cmd.inner(),
            Cmd::Begin { .. }
                | Cmd::Step { .. }
                | Cmd::Replay { .. }
                | Cmd::Instant { .. }
                | Cmd::Pc(_)
                | Cmd::Confirm { .. }
                | Cmd::Record { on: true, .. }
                | Cmd::Find { .. }
                | Cmd::Capture { .. }
        )
}

fn send(pipe: &Pipe, t: Tell) {
    if let Ok(line) = serde_json::to_string(&t) {
        // A failed write means App is gone; the reading side notices and ends.
        let _ = pipe.send(&line);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Review 2: work that waited while a stop came is thrown away, even after Resume.
    #[test]
    fn work_queued_before_a_stop_is_thrown_away() {
        let step = Cmd::Instant { text: "scroll down".into(), window: None };
        assert!(stale(&step, 0, 1));
        assert!(!stale(&step, 1, 1));
        assert!(!stale(&Cmd::End { task: "t".into(), planned: 1 }, 0, 1), "a task can still be ended");
        assert!(!stale(&Cmd::Read { window: None }, 0, 1));
        // Review 9c, #1: a recording asked before a Stop never starts after it; ending one is still answered.
        assert!(stale(&Cmd::Record { on: true, keep: true }, 0, 1));
        assert!(!stale(&Cmd::Record { on: false, keep: false }, 0, 1));
        // Review 13, #6: a search asked before a Stop may scroll, so it is thrown away too.
        assert!(stale(&Cmd::Find { window: None, text: "a".into(), kind: None, within: None, max: None }, 0, 1));
        // SEC-014: a screenshot asked before a Stop is not taken after it, also one sent in a task.
        let shot = Cmd::Capture { area: Capture::Screen, name: None };
        assert!(stale(&shot, 0, 1));
        assert!(stale(&Cmd::In { task: "t".into(), ask: Box::new(shot) }, 0, 1));
    }
}
