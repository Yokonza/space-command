//! The read-only web: search, opening a page, and the checks that keep a page from reaching this PC's network.

use super::*;

impl Kit {
    pub(super) async fn web_search(&self, q: &str) -> Result<String, String> {
        let key = self.keys.get("brave").ok_or("Web search is not connected yet. Add a Brave Search key in Connections.")?;
        let r: Value = self
            .web
            .get("https://api.search.brave.com/res/v1/web/search")
            .query(&[("q", q), ("count", "5")])
            .header("X-Subscription-Token", key)
            .timeout(Duration::from_secs(10))
            .send()
            .await
            .map_err(|e| format!("Web search failed: {e}"))?
            .json()
            .await
            .map_err(|e| format!("Web search failed: {e}"))?;
        let hits: Vec<String> = r["web"]["results"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|h| {
                format!(
                    "{}\n{}\n{}",
                    h["title"].as_str().unwrap_or(""),
                    h["url"].as_str().unwrap_or(""),
                    h["description"].as_str().unwrap_or("")
                )
            })
            .collect();
        let urls = r["web"]["results"].as_array().into_iter().flatten().filter_map(|h| h["url"].as_str().map(String::from));
        self.known.lock().expect("known").extend(urls);
        Ok(info("web search", &hits.join("\n\n")))
    }

    pub(super) async fn open_page(&self, url: &str) -> Result<String, String> {
        let request = self.task.lock().expect("task").1.clone();
        let user_named = urls_in(&request).iter().any(|u| u.trim_end_matches('/') == url.trim_end_matches('/'));
        if user_named {
            check_named_url(url)?
        } else {
            check_url(url)?
        };
        // Any address can carry data away, even in its path (plan C5). Only ones the person
        // wrote, or that this task's search found, open without asking.
        let known = self.known.lock().expect("known").iter().any(|k| k.trim_end_matches('/') == url.trim_end_matches('/'));
        if !known && !self.approver.approve("Open this web address?", &format!("{url}\nIt could send data to that site.")).await {
            return Err("You said no, or did not answer, so I did not open it.".into());
        }
        let client = if user_named { &self.named_web } else { &self.web };
        let mut resp =
            client.get(url).timeout(Duration::from_secs(15)).send().await.map_err(|e| format!("Could not open the page: {e}"))?;
        let mut body = Vec::new();
        while let Some(c) = resp.chunk().await.map_err(|e| e.to_string())? {
            body.extend_from_slice(&c);
            if body.len() > self.limit("page_bytes", 10_000_000) {
                break;
            }
        }
        let text: String = page_text(&String::from_utf8_lossy(&body)).chars().take(self.limit("page_chars", 100_000)).collect();
        Ok(info(url, &text))
    }
}

pub(super) fn urls_in(text: &str) -> Vec<String> {
    text.split_whitespace()
        .filter(|w| w.starts_with("https://") || w.starts_with("http://"))
        .map(|w| w.trim_end_matches(['.', ',', ';', ')', '"', '\'', '!', '?']).to_string())
        .collect()
}

/// Loopback, private, link-local, shared (100.64/10), multicast, and IPv4 inside IPv6.
pub fn is_private(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v) => {
            let o = v.octets();
            v.is_private()
                || v.is_loopback()
                || v.is_link_local()
                || v.is_unspecified()
                || v.is_broadcast()
                || v.is_multicast()
                || o[0] == 0
                || (o[0] == 100 && (o[1] & 0xc0) == 64)
        }
        IpAddr::V6(v) => {
            let s = v.segments();
            v.is_loopback()
                || v.is_unspecified()
                || v.is_multicast()
                || (s[0] & 0xfe00) == 0xfc00
                || (s[0] & 0xffc0) == 0xfe80
                || v.to_ipv4_mapped().is_some()
                || s[..6] == [0, 0, 0, 0, 0, 0]
        }
    }
}

/// Resolves names itself and refuses private addresses, so the client connects only to what was checked.
struct PublicOnly;

impl reqwest::dns::Resolve for PublicOnly {
    fn resolve(&self, name: reqwest::dns::Name) -> reqwest::dns::Resolving {
        Box::pin(async move {
            let addrs: Vec<SocketAddr> = tokio::net::lookup_host((name.as_str(), 0)).await?.collect();
            if addrs.is_empty() || addrs.iter().any(|a| is_private(a.ip())) {
                return Err("this site points to a private or local address".into());
            }
            Ok(Box::new(addrs.into_iter()) as reqwest::dns::Addrs)
        })
    }
}

/// For pages and search: every redirect hop passes `check`.
pub(super) fn client(check: fn(&str) -> Result<(), String>, public_only: bool) -> reqwest::Client {
    let _ = crate::model::http(""); // installs the TLS provider
    let policy = reqwest::redirect::Policy::custom(move |hop| {
        let same_host = hop.previous().first().is_some_and(|u| u.host_str() == hop.url().host_str());
        if hop.previous().len() >= 5 {
            hop.error("too many redirects")
        } else if !public_only && !same_host {
            hop.error("the page sent me to another site")
        } else if let Err(e) = check(hop.url().as_str()) {
            hop.error(e)
        } else {
            hop.follow()
        }
    });
    let builder = reqwest::Client::builder().redirect(policy).no_proxy().connect_timeout(Duration::from_secs(10));
    let builder = if public_only { builder.dns_resolver(Arc::new(PublicOnly)) } else { builder };
    builder.build().expect("TLS setup")
}

pub fn web_client(check: fn(&str) -> Result<(), String>) -> reqwest::Client {
    client(check, true)
}

pub(super) fn named_web_client() -> reqwest::Client {
    client(check_named_url, false)
}

/// Plain public web addresses only: no files, no local or private network.
pub fn check_url(url: &str) -> Result<(), String> {
    check_url_with(url, true)
}

/// The exact address the person wrote may be on their own computer or network.
pub(super) fn check_named_url(url: &str) -> Result<(), String> {
    check_url_with(url, false)
}

pub(super) fn check_url_with(url: &str, public_only: bool) -> Result<(), String> {
    let lower = url.to_ascii_lowercase();
    let rest = lower
        .strip_prefix("https://")
        .or_else(|| lower.strip_prefix("http://"))
        .ok_or("Only normal web addresses can be opened.")?;
    let host = rest.split(['/', '?', '#']).next().unwrap_or("");
    if host.contains('@') || url.chars().any(|c| c.is_whitespace() || c.is_control() || c == '\\') {
        return Err("This web address hides its real site.".into());
    }
    let name = host.rsplit_once(':').filter(|(_, p)| p.chars().all(|c| c.is_ascii_digit())).map_or(host, |(h, _)| h);
    let name = name.trim_start_matches('[').trim_end_matches(']');
    if name.is_empty() {
        return Err("Only normal web addresses can be opened.".into());
    }
    if !public_only {
        return Ok(());
    }
    let private = match name.parse::<IpAddr>() {
        Ok(ip) => is_private(ip),
        // Names are resolved and checked again by `PublicOnly` when connecting.
        Err(_) => name == "localhost" || name.ends_with(".local") || name.ends_with(".localhost") || !name.contains('.'),
    };
    if private { Err("I only open public web pages.".into()) } else { Ok(()) }
}

/// Rough HTML to text: drops scripts, styles and tags.
pub fn page_text(html: &str) -> String {
    let mut out = String::new();
    let lower = html.to_ascii_lowercase();
    let mut i = 0;
    while i < html.len() {
        if lower[i..].starts_with("<script") || lower[i..].starts_with("<style") {
            let end = if lower[i..].starts_with("<script") { "</script>" } else { "</style>" };
            i = lower[i..].find(end).map_or(html.len(), |e| i + e + end.len());
        } else if html[i..].starts_with('<') {
            i = html[i..].find('>').map_or(html.len(), |e| i + e + 1);
            out.push(' ');
        } else {
            let next = html[i..].find('<').map_or(html.len(), |e| i + e);
            out.push_str(&html[i..next]);
            i = next;
        }
    }
    let out = out
        .replace("&nbsp;", " ")
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'");
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}
