//! r35d: "play drake on spotify" ends with music: after the search opens, the first "Play" control whose name fits
//! the words is pressed by fixed steps, and a "Pause" control proves a player shows. What cannot be proven is said.
//! YouTube is not here: its first video is the AI's.

use super::*;
use std::time::Duration;

/// The place an address plays in, and the words that mark its window (title or program file).
pub(super) fn place(address: &str) -> Option<(&'static str, &'static [&'static str])> {
    let a = address.to_lowercase();
    Some(match () {
        _ if a.starts_with("spotify:") || a.contains("open.spotify.com") => ("Spotify", &["spotify"]),
        _ if a.contains("music.youtube.com") => ("YouTube Music", &["youtube music"]),
        _ if a.contains("netflix.com") => ("Netflix", &["netflix"]),
        _ if a.contains("soundcloud.com") => ("SoundCloud", &["soundcloud"]),
        _ if a.contains("primevideo.com") => ("Prime Video", &["prime video", "primevideo"]),
        _ => return None,
    })
}

/// The searched words of an address: "spotify:search:drake%20live" is "drake live".
pub(super) fn query(address: &str) -> String {
    let q = match address.split_once("spotify:search:") {
        Some((_, q)) => q,
        None => address.rsplit(['=', '/']).next().unwrap_or(""),
    };
    let (b, mut out, mut i) = (q.as_bytes(), vec![], 0);
    while i < b.len() {
        match b[i] {
            b'+' => out.push(b' '),
            b'%' if q.get(i + 1..i + 3).is_some() => {
                out.push(u8::from_str_radix(&q[i + 1..i + 3], 16).unwrap_or(b' '));
                i += 2;
            }
            c => out.push(c),
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).to_lowercase()
}

#[derive(Debug, PartialEq)]
pub(super) enum Next {
    /// Press this control (Hands' number, its name).
    Press(u32, String),
    /// Nothing to do yet: the page is still loading.
    Wait,
    /// The end: this sentence.
    Say(String),
}

/// The player's own Pause with no title in it: "Pause", "Pause (k)", "Pause (space)".
fn bare_pause(c: &Item) -> bool {
    let n = c.name.trim().to_lowercase();
    matches!(c.kind, Kind::Button | Kind::Other) && (n == "pause" || n.starts_with("pause (") && n.ends_with(')'))
}

fn named(c: &Item, any: &[&str]) -> bool {
    let n = c.name.trim().to_lowercase();
    any.iter().any(|a| n.contains(a))
}

/// What to do on this reading. `pressed`: names already pressed in this task, never pressed twice. `was`: a bare
/// "Pause" showed before the first press (something else was playing), so it proves nothing.
pub(super) fn next(controls: &[Item], words: &str, at: &str, pressed: &[String], was: bool) -> Next {
    const FILL: &[&str] = &["the", "new", "song", "songs", "music", "latest", "best", "top", "and", "some"];
    let key: Vec<&str> = words.split_whitespace().filter(|w| w.len() >= 3 && !FILL.contains(w)).collect();
    let usable: Vec<&Item> = controls.iter().filter(|c| c.enabled && !c.password && !c.name.trim().is_empty()).collect();
    let fits = |c: &Item| key.is_empty() || key.iter().any(|k| c.name.to_lowercase().contains(k));
    let fresh = |c: &Item| !pressed.contains(&c.name);
    let play = |c: &&&Item| {
        let n = c.name.trim().to_lowercase();
        matches!(c.kind, Kind::Button | Kind::Link | Kind::Other | Kind::ListItem)
            && (n.starts_with("play ") || n == "play")
            && !n.starts_with("play all")
    };
    let said = |s: String| Next::Say(s);
    let what = |p: &str| p.trim().strip_prefix("Play ").or_else(|| p.trim().strip_prefix("play ")).unwrap_or(words).to_string();
    let shown = |c: &&Item| {
        let n = c.name.trim().to_lowercase();
        matches!(c.kind, Kind::Button | Kind::Other)
            && (bare_pause(c) && !was || !bare_pause(c) && n.starts_with("pause ") && fits(c))
    };
    if let Some(last) = pressed.last() {
        if usable.iter().any(|c| named(c, &["skip ad", "advertisement"])) {
            return said(format!("An ad plays first on {at}; {} starts after it.", what(last)));
        }
        if usable.iter().any(shown) {
            return said(format!("Playing {} on {at}.", what(last)));
        }
    }
    if usable.iter().any(|c| named(c, &["who's watching", "who is watching", "choose a profile"])) {
        return said(format!("I opened {words} on {at}; press play if it asks who is watching."));
    }
    let login = usable.iter().any(|c| matches!(c.name.trim().to_lowercase().as_str(), "log in" | "login" | "sign in"));
    // A bare "Play" only on a title's own page, after its link: elsewhere it resumes whatever played last.
    let title_page = pressed.last().is_some_and(|p| !p.to_lowercase().starts_with("play"));
    let candidate = usable.iter().filter(play).find(|c| fresh(c) && (fits(c) || (title_page && c.name.trim().len() <= 4)));
    if let (Some(c), false) = (candidate, login && !pressed.is_empty()) {
        return Next::Press(c.n, c.name.clone());
    }
    if login {
        return said(format!("{at} asks you to log in first, so nothing plays yet."));
    }
    if usable.iter().any(|c| named(c, &["no results", "couldn't find", "could not find", "nothing found"])) {
        return said(format!("{at} found nothing for {words}, so nothing plays."));
    }
    // Netflix, Prime Video: the title that fits opens its page, and its Play is pressed next.
    if pressed.is_empty()
        && let Some(c) = usable.iter().filter(|c| c.kind == Kind::Link && !key.is_empty()).find(|c| fits(c) && fresh(c))
    {
        return Next::Press(c.n, c.name.clone());
    }
    Next::Wait
}

impl Planner {
    /// The fixed steps after a play search opened `address`: the sentence that ends the task.
    pub(super) async fn play_first(&self, run: &mut Running<'_>, address: &str, at: &str, marks: &[&str]) -> String {
        let words = query(address);
        let mut pressed: Vec<String> = vec![];
        let mut window = None;
        let mut was = None;
        for _ in 0..16 {
            if window.is_none() {
                window = self.play_window(marks).await;
            }
            if let Some(w) = window
                && let Ok(s) = self.screen_now(Some(w), Some(w)).await
            {
                // What played before anything was pressed: its "Pause" is not this title playing.
                let was = *was.get_or_insert_with(|| s.controls.iter().any(|c| c.enabled && bare_pause(c)));
                match next(&s.controls, &words, at, &pressed, was) {
                    Next::Say(said) => return said,
                    Next::Press(n, name) if pressed.len() < 3 => {
                        run.screen = Some(s);
                        let step = json!({"steps": [{"target": Target::Number(n), "action": Act::Do(Action::Press)}]});
                        let flow = self
                            .act(
                                &step,
                                Run::default(),
                                &mut run.screen,
                                &mut run.task,
                                &mut run.limits,
                                &mut run.report,
                                run.request,
                            )
                            .await;
                        if let Flow::Halt(why) = flow {
                            return format!("I opened {words} on {at}, but pressing {name} did not work: {why}");
                        }
                        pressed.push(name);
                        continue;
                    }
                    _ => {}
                }
            }
            tokio::time::sleep(Duration::from_millis(500)).await;
        }
        match pressed.last() {
            Some(p) => format!("I pressed {p} on {at}, but I could not see it playing. Please check."),
            None => format!("I opened {words} on {at}, but found nothing to press play on. Please press play there."),
        }
    }

    /// The window the place opened in, the one in front first; its task scope is set to it alone.
    async fn play_window(&self, marks: &[&str]) -> Option<u64> {
        let Ok(Reply::Windows(ws)) = self.hands(Cmd::Windows).await else { return None };
        let fits = |w: &&sc_core::protocol::Win| {
            let s = format!("{} {}", w.title, w.program).to_lowercase();
            !w.ours && marks.iter().any(|m| s.contains(m))
        };
        let w = ws.iter().filter(fits).max_by_key(|w| w.front)?.window;
        let id = super::screen::task_id();
        let scope = Cmd::Scope { task: id.clone(), window: Some(w), reach: Reach::Listed, named: true };
        self.hands(scope).await.ok()?;
        *self.kit.scope.lock().expect("scope") = Some(id);
        Some(w)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(n: u32, kind: Kind, name: &str) -> Item {
        Item { n, kind, name: name.into(), value: None, area: [0; 4], enabled: true, on: None, password: false }
    }

    #[test]
    fn the_first_play_that_fits_the_words_is_pressed() {
        assert_eq!(place("spotify:search:drake"), Some(("Spotify", &["spotify"][..])));
        assert_eq!(place("https://www.youtube.com/results?search_query=drake"), None);
        assert_eq!(query("spotify:search:the%20weeknd"), "the weeknd");
        assert_eq!(query("https://soundcloud.com/search?q=lofi+beats"), "lofi beats");
        assert_eq!(query("https://open.spotify.com/search/drake"), "drake");
        // The bar's own "Play" resumes the last song: never the first press.
        let page = [item(1, Kind::Button, "Play"), item(2, Kind::Button, "Play Drake"), item(3, Kind::Button, "Play God's Plan")];
        assert_eq!(next(&page, "drake", "Spotify", &[], false), Next::Press(2, "Play Drake".into()));
        let playing = [item(2, Kind::Button, "Pause Drake")];
        assert_eq!(
            next(&playing, "drake", "Spotify", &["Play Drake".into()], false),
            Next::Say("Playing Drake on Spotify.".into())
        );
        // Not signed in, an ad, no result: one honest sentence.
        let login = [item(2, Kind::Button, "Play Drake"), item(5, Kind::Button, "Log in")];
        assert!(matches!(next(&login, "drake", "Spotify", &["Play Drake".into()], false), Next::Say(s) if s.contains("log in")));
        let ad = [item(4, Kind::Button, "Pause"), item(6, Kind::Button, "Skip ad")];
        assert!(matches!(next(&ad, "drake", "Spotify", &["Play Drake".into()], false), Next::Say(s) if s.contains("ad plays")));
        let none = [item(1, Kind::Button, "Play"), item(7, Kind::Other, "No results found for \"zzqx\"")];
        assert!(matches!(next(&none, "zzqx", "Spotify", &[], false), Next::Say(s) if s.contains("found nothing")));
        // Netflix: the title, then its Play; who is watching is said.
        let search = [item(1, Kind::Link, "Home"), item(2, Kind::Link, "Stranger Things")];
        assert_eq!(next(&search, "stranger things", "Netflix", &[], false), Next::Press(2, "Stranger Things".into()));
        let title = [item(3, Kind::Button, "Play")];
        assert_eq!(next(&title, "stranger things", "Netflix", &["Stranger Things".into()], false), Next::Press(3, "Play".into()));
        let who = [item(4, Kind::Other, "Who's watching?")];
        assert!(matches!(next(&who, "stranger things", "Netflix", &[], false), Next::Say(s) if s.contains("who is watching")));
        // r35g: another song was playing before: the bar's own "Pause" is no proof, a "Pause" of this title is.
        for pause in ["Pause", "Pause (k)", "Pause (space)"] {
            let bar = [item(1, Kind::Button, pause), item(2, Kind::Button, "Play Drake")];
            assert_eq!(next(&bar, "drake", "Spotify", &["Play Drake".into()], true), Next::Wait, "{pause}");
        }
        let row = [item(1, Kind::Button, "Pause"), item(2, Kind::Button, "Pause Drake")];
        assert!(matches!(next(&row, "drake", "Spotify", &["Play Drake".into()], true), Next::Say(s) if s.starts_with("Playing")));
        // Still loading: wait.
        assert_eq!(next(&[item(1, Kind::Link, "Home")], "drake", "Spotify", &[], false), Next::Wait);
    }
}
