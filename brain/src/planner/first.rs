//! r35a: "play lofi", "search youtube for lofi and open the first result", "play the first video": after the search
//! page opened, its first result is pressed by fixed steps, with or without an AI. The page is read, the first link to
//! the site's own player is taken (ads and other sites are skipped: their links lead elsewhere), pressed as any
//! checked step, and the address bar must then show a player's page.

use super::*;

/// A player's page: a video, a song or an episode.
fn player(url: &str) -> bool {
    let u = url.to_lowercase();
    let own = ["youtube.com/watch?", "netflix.com/watch/", "open.spotify.com/track/", "open.spotify.com/episode/"];
    own.iter().any(|p| u.contains(p)) && !u.contains("googleadservices") && !u.contains("doubleclick")
}

/// A search page of a player site, still loading or shown.
fn searching(url: &str) -> bool {
    let u = url.to_lowercase();
    ["youtube.com/results?", "netflix.com/search", "open.spotify.com/search/"].iter().any(|p| u.contains(p))
}

/// The address the browser shows: its address bar's text.
fn address(controls: &[Item]) -> Option<&str> {
    controls.iter().filter(|c| c.kind == Kind::Edit).filter_map(|c| c.value.as_deref()).find(|v| player(v) || searching(v))
}

/// The first result from the top: a link to the player, not marked as an ad.
pub(super) fn first(controls: &[Item]) -> Option<&Item> {
    let ad = |c: &Item| {
        let n = c.name.to_lowercase();
        n.starts_with("ad ") || n.contains("sponsored") || n.contains("promoted")
    };
    let mut links: Vec<&Item> = controls
        .iter()
        .filter(|c| {
            c.kind == Kind::Link && c.enabled && c.value.as_deref().is_some_and(player) && !ad(c) && !c.name.trim().is_empty()
        })
        .collect();
    links.sort_by_key(|c| (c.area[1], c.area[0]));
    links.first().copied()
}

impl Planner {
    /// None: the first result was pressed here (or could not be), and the task ends; Some: not a play, or no result
    /// to be seen, and the AI (when there is one) gets it as before.
    pub(super) async fn first_result(&self, run: &mut Running<'_>, on: &mut (dyn FnMut(Update) + Send)) -> Option<()> {
        if self.mode != Mode::Act || !run.done_first.as_ref().is_some_and(|d| d.rest.ends_with(sc_core::pc::PLAY)) {
            return Some(());
        }
        // No window to look in: the AI gets it.
        let Some(window) = run.screen.as_ref().map(|s| s.window) else { return Some(()) };
        // The search page may still load: read again for a few seconds while its address is a search.
        let until = Instant::now() + Duration::from_secs(6);
        let n = loop {
            let s = run.screen.as_ref()?;
            if let Some(c) = first(&s.controls) {
                break c.n;
            }
            if Instant::now() > until || !address(&s.controls).is_some_and(searching) {
                return Some(());
            }
            tokio::time::sleep(Duration::from_millis(300)).await;
            let Ok(s) = self.screen_now(Some(window), run.bound).await else { return Some(()) };
            run.screen = Some(s);
        };
        let name = run.screen.as_ref()?.controls.iter().find(|c| c.n == n).map(|c| clean(&c.name)).unwrap_or_default();
        // r35h: a player shown before the press ("play the first video" on a video's page) proves nothing.
        let before = run.screen.as_ref().and_then(|s| address(&s.controls)).map(str::to_string);
        let step = json!({"steps": [{"target": Target::Number(n), "action": Act::Do(Action::Press)}]});
        let flow =
            self.act(&step, Run::default(), &mut run.screen, &mut run.task, &mut run.limits, &mut run.report, run.request).await;
        run.acted = true;
        // The player's page, seen in the address bar.
        let until = Instant::now() + Duration::from_secs(5);
        let opened = loop {
            let now = self.screen_now(Some(window), run.bound).await.ok();
            if now.as_ref().is_some_and(|s| address(&s.controls).is_some_and(|a| player(a) && Some(a) != before.as_deref())) {
                run.screen = now;
                break true;
            }
            if Instant::now() > until {
                break false;
            }
            tokio::time::sleep(Duration::from_millis(250)).await;
        };
        let halted = matches!(flow, Flow::Halt(_));
        let said = match (opened, &flow) {
            (_, Flow::Halt(why)) => format!("I could not press the first result: {why}"),
            (true, _) => format!("Playing {name}."),
            (false, _) => format!("I pressed {name}, but the player's page did not open."),
        };
        run.report.halted = (!opened || halted).then(|| said.clone());
        run.report.reply = [run.pc_said.join(" "), said].join(" ").trim().to_string();
        on(Update::Say(run.report.reply.clone()));
        run.stage(on, "first result pressed by fixed steps");
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(n: u32, kind: Kind, name: &str, value: &str, y: i32) -> Item {
        Item {
            n,
            kind,
            name: name.into(),
            value: Some(value.into()),
            area: [0, y, 10, 10],
            enabled: true,
            on: None,
            password: false,
        }
    }

    /// r35a: on our own page of search results: the ad and the other site are skipped, the first video is taken.
    #[test]
    fn the_first_result_skips_ads_and_other_sites() {
        let page = [
            item(1, Kind::Edit, "Address and search bar", "youtube.com/results?search_query=lofi", 0),
            item(2, Kind::Link, "Sponsored: Buy now", "https://www.youtube.com/watch?v=ad", 100),
            item(3, Kind::Link, "Lofi shop", "https://www.googleadservices.com/pagead/aclk?x=youtube.com/watch?v=1", 120),
            item(4, Kind::Link, "Filters", "https://www.youtube.com/results?search_query=lofi&sp=1", 130),
            item(6, Kind::Link, "lofi hip hop radio", "https://www.youtube.com/watch?v=jfKfPfyJRdk", 300),
            item(5, Kind::Link, "Chill lofi mix", "https://www.youtube.com/watch?v=abc", 200),
        ];
        assert_eq!(first(&page).map(|c| c.n), Some(5));
        assert!(address(&page).is_some_and(searching));
        assert!(first(&page[..4]).is_none(), "only ads and filters: nothing to press");
        assert!(player("youtube.com/watch?v=abc") && !player("youtube.com/results?search_query=x"));
    }
}
