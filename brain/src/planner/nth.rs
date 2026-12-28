//! r39zg: "search otter on Pebble Search in Edge and open the second result": the page's own search box, its button and
//! the result of that number by fixed steps. A small AI has no single step for it and asked what was meant.

use super::*;

/// "the second result", "result number two", "2nd result": which one, and where that part of the order begins.
fn number(low: &str) -> Option<(usize, usize)> {
    const N: [[&str; 3]; 5] = [
        ["first", "1st", "one"],
        ["second", "2nd", "two"],
        ["third", "3rd", "three"],
        ["fourth", "4th", "four"],
        ["fifth", "5th", "five"],
    ];
    let at = ["open ", "click ", "press "].iter().filter_map(|v| low.rfind(v)).max()?;
    let words: Vec<&str> = low[at..].split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).skip(1).collect();
    let which = |w: &str| N.iter().position(|n| n.contains(&w)).map(|i| i + 1).or(w.parse().ok().filter(|n| (1..=9).contains(n)));
    let rest: Vec<&str> = words
        .into_iter()
        .filter(|w| !["the", "on", "result", "link", "number", "no", "please", "pls", "thanks"].contains(w))
        .collect();
    let [one] = rest.as_slice() else { return None };
    low[at..].contains("result").then_some(())?;
    Some((which(one)?, at))
}

/// What to look for: the order's words before the result, without the page's name and the words that only carry it.
/// None: the order says something else as well.
fn query(request: &str, title: &str, end: usize) -> Option<String> {
    let low = request.to_lowercase();
    if low.len() != request.len() || title.is_empty() {
        return None;
    }
    let at = low[..end].rfind(title)?;
    const HEAD: &str = " hey can you could please pls search look find for on in the and then ";
    const TAIL: &str = " on in at the page tab window site edge chrome firefox brave browser and then please pls ";
    let mark = |c: char| !c.is_alphanumeric();
    let strip = |t: &str| -> String {
        let mut words: Vec<&str> = t.split_whitespace().collect();
        let bare = |w: &str| w.trim_matches(mark).to_lowercase();
        while words.last().is_some_and(|w| bare(w).is_empty() || TAIL.contains(&format!(" {} ", bare(w)))) {
            words.pop();
        }
        while words.first().is_some_and(|w| bare(w).is_empty() || HEAD.contains(&format!(" {} ", bare(w)))) {
            words.remove(0);
        }
        words.join(" ").trim_matches(|c: char| mark(c) && !"+#\"".contains(c)).to_string()
    };
    // "on the Pebble Search page look for pond": after the name, "page" only says what it is.
    let after = request[at + title.len()..end].trim_start();
    let after = ["page", "tab", "window", "site"].iter().find_map(|w| after.strip_prefix(w)).unwrap_or(after);
    let after = after.trim_start().strip_prefix("in Edge").unwrap_or(after);
    match (strip(&request[..at]), strip(after)) {
        (q, r) | (r, q) if r.is_empty() && !q.is_empty() && !q.contains([',', ';', '.']) => Some(q),
        _ => None,
    }
}

/// The page's links from the top, each name once.
fn links(controls: &[Item]) -> Vec<&Item> {
    let mut out: Vec<&Item> =
        controls.iter().filter(|c| c.kind == Kind::Link && c.enabled && !c.name.trim().is_empty()).collect();
    out.sort_by_key(|c| (c.area[1], c.area[0]));
    let mut seen = std::collections::HashSet::new();
    out.retain(|c| seen.insert(c.name.trim().to_string()));
    out
}

impl Planner {
    /// None: any other order, or a page with no such box and button: nothing was done yet.
    pub(super) async fn nth_result(&self, run: &mut Running<'_>) -> Option<()> {
        let whole = run.request;
        let (n, at) = number(&whole.to_lowercase())?;
        // The steps go by the person's words before "click the 2nd result": no button here has that name.
        run.request = whole.get(..at)?;
        let done = self.search_steps(run, whole, n, at).await;
        run.request = whole;
        done
    }

    async fn search_steps(&self, run: &mut Running<'_>, whole: &str, n: usize, at: usize) -> Option<()> {
        let s = run
            .screen
            .as_ref()
            .filter(|_| self.mode == Mode::Act && run.report.ran.is_empty() && !run.blind && run.done_first.is_none())?;
        let title = s.title.split(" - ").next().unwrap_or(&s.title).trim().to_lowercase();
        let q = query(whole, &title, at)?;
        let search =
            |c: &&Item| c.enabled && c.name.to_lowercase().contains("search") && !c.name.to_lowercase().contains("address");
        let boxes: Vec<&Item> =
            s.controls.iter().filter(search).filter(|c| matches!(c.kind, Kind::Edit | Kind::ComboBox)).collect();
        let [field] = boxes.as_slice() else { return None };
        let (window, id, top) = (s.window, field.n, field.area[1]);
        let button = |s: &Screen| {
            let near = s.controls.iter().filter(search).filter(|c| c.kind == Kind::Button && (c.area[1] - top).abs() <= 40);
            near.min_by_key(|c| c.name.len()).map(|c| (c.n, c.name.clone()))
        };
        button(s)?;
        let old: Vec<String> = links(&s.controls).iter().map(|c| c.name.clone()).collect();
        self.plan_step(run, Target::Number(id), Action::SetText(q.clone())).await?;
        if run.report.halted.is_some() {
            return Some(());
        }
        let Some((go, go_name)) = run.screen.as_ref().and_then(button) else {
            run.report.halted = Some(format!("I wrote {q}, but the Search button is gone."));
            return Some(());
        };
        self.plan_step(run, Target::Number(go), Action::Press).await?;
        let until = Instant::now() + Duration::from_secs(5);
        let found = loop {
            if run.report.halted.is_some() {
                return Some(());
            }
            let new = |s: &Screen| -> Vec<(u32, String)> {
                links(&s.controls).iter().filter(|c| !old.contains(&c.name)).map(|c| (c.n, c.name.clone())).collect()
            };
            let now = run.screen.as_ref().map(new).unwrap_or_default();
            if now.len() >= n || Instant::now() > until {
                break now;
            }
            tokio::time::sleep(Duration::from_millis(250)).await;
            if let Ok(s) = self.screen_now(Some(window), run.bound).await {
                run.screen = Some(s);
            }
        };
        // Each part of the order has its step; the ledger proves them. Not the text: Hands saw it written, and the page
        // the result opens has no such box.
        let press = |name| Effect::Press { name };
        run.effects = vec![press(go_name)];
        let values = vec![(whole.to_lowercase(), q.clone())];
        run.source = Some(super::plan::Source { values, price: None });
        run.covered = true;
        let link = found.get(n - 1).cloned();
        run.effects.extend(link.iter().map(|(_, l)| press(l.clone())));
        run.order = vec![0; run.effects.len()];
        let Some((link, _)) = link else {
            run.stuck = true;
            run.report.halted = Some(format!("I searched for {}, but I see {} results, not {n}.", clean(&q), found.len()));
            return Some(());
        };
        self.plan_step(run, Target::Number(link), Action::Press).await?;
        Some(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_search_and_the_number_are_read() {
        for (said, want) in [
            ("search otter on Pebble Search in Edge and open the second result", Some(("otter", 2))),
            ("on the Pebble Search page look for pond, then click the 2nd result", Some(("pond", 2))),
            ("pebble search: train. open result number two", Some(("train", 2))),
            ("search for Pebble art on Pebble Search and open the first result", Some(("Pebble art", 1))),
            ("search otter on Pebble Search and open the second result and save it", None),
            ("press Bold, search otter on Pebble Search and open the second result", None),
            ("search otter on Pebble Search and open the last result", None),
            ("search otter on Pebble Search", None),
        ] {
            let got = number(&said.to_lowercase()).and_then(|(n, at)| Some((query(said, "pebble search", at)?, n)));
            assert_eq!(got, want.map(|(q, n)| (q.to_string(), n)), "{said}");
        }
    }
}
