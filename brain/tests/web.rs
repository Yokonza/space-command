//! The page reader's network guard, against local fake servers.

mod common;
use common::serve;
use sc_brain::tools::web_client;
use std::sync::atomic::{AtomicU16, Ordering::SeqCst};

static ALLOWED_PORT: AtomicU16 = AtomicU16::new(0);

fn only_allowed_port(url: &str) -> Result<(), String> {
    let port = ALLOWED_PORT.load(SeqCst);
    if url.contains(&format!(":{port}/")) || url.ends_with(&format!(":{port}")) { Ok(()) } else { Err("refused".into()) }
}

#[tokio::test]
async fn every_redirect_hop_is_checked() {
    let (inside, hit) = serve(|_, _| ("HTTP/1.1 200 OK".into(), "secret".into())).await;
    let (outside, _) = serve(move |_, _| (format!("HTTP/1.1 302 Found\r\nlocation: {inside}/admin"), String::new())).await;
    ALLOWED_PORT.store(outside.rsplit(':').next().unwrap().parse().unwrap(), SeqCst);
    let r = web_client(only_allowed_port).get(format!("{outside}/")).send().await;
    assert!(r.is_err(), "{r:?}");
    assert!(hit.lock().unwrap().is_empty(), "the redirect target was never contacted");
}

#[tokio::test]
async fn names_that_point_to_this_pc_are_refused() {
    let (url, hit) = serve(|_, _| ("HTTP/1.1 200 OK".into(), "local".into())).await;
    let local = url.replace("127.0.0.1", "localhost");
    let r = web_client(|_| Ok(())).get(local).send().await;
    assert!(r.is_err(), "{r:?}");
    assert!(hit.lock().unwrap().is_empty());
}
