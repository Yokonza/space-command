//! Servers on this PC or the home network are reached directly, never through Windows' proxy.

use std::net::IpAddr;

/// The host of `url` is this PC or the home network: loopback, a private or link-local address,
/// a name without a dot, or one ending in `.local`, `.lan`, `.home.arpa`, `.localhost`.
pub fn near(url: &str) -> bool {
    let rest = url.split_once("://").map_or(url, |(_, r)| r);
    let auth = rest.split(['/', '?', '#']).next().unwrap_or("");
    let hostport = auth.rsplit_once('@').map_or(auth, |(_, h)| h);
    let host = match hostport.strip_prefix('[') {
        Some(v6) => v6.split(']').next().unwrap_or(""),
        None => hostport.split(':').next().unwrap_or(""),
    }
    .to_ascii_lowercase();
    match host.parse::<IpAddr>() {
        Ok(IpAddr::V4(ip)) => ip.is_loopback() || ip.is_private() || ip.is_link_local(),
        Ok(IpAddr::V6(ip)) => {
            let s = ip.segments()[0];
            ip.is_loopback() || (s & 0xfe00) == 0xfc00 || (s & 0xffc0) == 0xfe80
        }
        Err(_) => {
            !host.is_empty()
                && (!host.contains('.') || [".local", ".lan", ".home.arpa", ".localhost"].iter().any(|e| host.ends_with(e)))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::near;

    #[test]
    fn this_pc_and_home_are_near_the_cloud_is_not() {
        for u in [
            "http://127.0.0.1:11434",
            "http://localhost:8080/v1",
            "http://LOCALHOST",
            "http://[::1]:9000/x",
            "http://192.168.1.20:11434",
            "http://10.0.0.5",
            "http://nas:11434",
            "http://box.local/api",
            "http://user:pw@172.16.3.4:80",
        ] {
            assert!(near(u), "{u}");
        }
        for u in ["https://api.openai.com/v1", "https://8.8.8.8", "https://api.groq.com", "https://localhost.evil.com", ""] {
            assert!(!near(u), "{u}");
        }
    }
}
