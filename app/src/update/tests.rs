//! A fake update server on this PC (127.0.0.1, a free port) and a Tauri app without windows (version 0.1.0).
//! Nothing is installed: `install` is never called here. The key and signatures were made once with
//! `tauri signer` and a throwaway test key, for the file `GOOD` and version 9.0.0.

use super::*;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

const PUBKEY: &str = "dW50cnVzdGVkIGNvbW1lbnQ6IG1pbmlzaWduIHB1YmxpYyBrZXk6IEQ2N0M0N0Q0QTJDRTkyRTQKUldUa2tzNmkxRWQ4MWs1ZEYxclliS25IcVpyZkRQaHFmZ1RQeTlhRmFxQTNHSWV1ZWJJeWNGdVAK";
const GOOD: &[u8] = b"A fake setup for tests. It is never run.\n";
const GOOD_SIG: &str = "dW50cnVzdGVkIGNvbW1lbnQ6IHNpZ25hdHVyZSBmcm9tIHRhdXJpIHNlY3JldCBrZXkKUlVUa2tzNmkxRWQ4MWhlT2JUN1hQRkJzOEFpdDJTMktLbkR3bmo1V2VoL284UDZ1eEV4ZnJTUTIwZkhVenJWN0lDb0kzcHRHNENnSXhtc3FDYmhTSlJ0dytpSTFNYWdRa1E4PQp0cnVzdGVkIGNvbW1lbnQ6IHRpbWVzdGFtcDoxNzk3OTYxNzcyCWZpbGU6Z29vZC5iaW4JdmVyc2lvbjo5LjAuMApYMFZkU1Q2M29SM2pBM3ZwZkF4ckhiZTZVWXk1TVlhQ3IwQU92TkFWRFNzL3FISXphcHBqZ0xYUGFHeHJMcTNYeVRJTTBPN3IxM29QZmw2ZnFUemhEZz09Cg==";
/// A good signature, by the same key, of another file.
const OTHER_SIG: &str = "dW50cnVzdGVkIGNvbW1lbnQ6IHNpZ25hdHVyZSBmcm9tIHRhdXJpIHNlY3JldCBrZXkKUlVUa2tzNmkxRWQ4MXRCMTk0REZCR0NRMDZadHl6QjhOdk1VQWFjTlB0MThkWnNPRUI4TW9ubEhkTG1Za3M0dm04SVp2WlV4SXBUK01neUd6aG5OYjd4ZWxGcTg3bjZFS2c4PQp0cnVzdGVkIGNvbW1lbnQ6IHRpbWVzdGFtcDoxNzk3OTYxNzczCWZpbGU6b3RoZXIuYmluCXZlcnNpb246OS4wLjAKaWZaNGFYMUtZcmVWbmZqVXgzVzZiMU5RZXZQVGh0bEU2UkU4bHp5MVV1ZVpBUVUwUW9EQVZ4Q3hnT0hXVUxaVkg0a01heHE4UllmTnNLMHFENUtNQ2c9PQo=";

/// Serves `/latest.json` (version, signature, file path), `/good.bin`, `/cut.bin` (says 5000 bytes, sends 10 and
/// hangs up) and 404 for anything else. Returns the base address.
async fn server(version: &str, sig: &str, file: &str) -> String {
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", l.local_addr().unwrap());
    let manifest = json!({
        "version": version, "notes": "- Faster replies.\n- A new look for Settings.\n- Fewer clicks.\n- A fourth line.",
        "pub_date": "2026-12-22T00:00:00Z",
        "platforms": {"windows-x86_64": {"signature": sig, "url": format!("{base}/{file}")}}
    })
    .to_string();
    tokio::spawn(async move {
        while let Ok((mut s, _)) = l.accept().await {
            let manifest = manifest.clone();
            tokio::spawn(async move {
                let mut buf = vec![0; 4096];
                let n = s.read(&mut buf).await.unwrap_or(0);
                let req = String::from_utf8_lossy(&buf[..n]);
                let path = req.split_whitespace().nth(1).unwrap_or_default().to_string();
                let (head, body): (String, Vec<u8>) = match path.as_str() {
                    "/latest.json" => (ok(manifest.len()), manifest.into_bytes()),
                    "/good.bin" => (ok(GOOD.len()), GOOD.to_vec()),
                    "/cut.bin" => (ok(5000), GOOD[..10].to_vec()),
                    _ => ("HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".into(), vec![]),
                };
                let _ = s.write_all(head.as_bytes()).await;
                let _ = s.write_all(&body).await;
            });
        }
    });
    base
}

fn ok(len: usize) -> String {
    format!("HTTP/1.1 200 OK\r\nContent-Length: {len}\r\nConnection: close\r\n\r\n")
}

/// The updater a test app gets from its config, pointed at `endpoint`.
fn updater(endpoint: &str) -> Updater {
    let mut ctx = tauri::test::mock_context(tauri::test::noop_assets());
    let conf = json!({"pubkey": PUBKEY, "requireSignedVersion": true, "endpoints": [endpoint]});
    ctx.config_mut().plugins.0.insert("updater".into(), conf);
    let app = tauri::test::mock_builder().plugin(tauri_plugin_updater::Builder::new().build()).build(ctx).unwrap();
    super::updater(app.handle()).expect("a key in the config turns updates on")
}

fn temp(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("sc-update-test-{name}-{}", std::process::id())).join("update");
    let _ = std::fs::remove_dir_all(d.parent().unwrap());
    d
}

#[tokio::test]
async fn a_good_file_is_kept_checked_and_found_again_after_a_restart() {
    let base = server("9.0.0", GOOD_SIG, "good.bin").await;
    let (u, dir) = (updater(&format!("{base}/latest.json")), temp("good"));
    let r = fetch(&u, &dir).await.unwrap().expect("a newer version");
    assert_eq!((r.update.version.as_str(), std::fs::read(dir.join(SETUP)).unwrap()), ("9.0.0", GOOD.to_vec()));
    assert_eq!(notes(r.update.body.as_deref()), ["Faster replies.", "A new look for Settings.", "Fewer clicks."]);
    assert_eq!(restore(&u, &dir).map(|r| r.update.version), Some("9.0.0".into()), "found again at the next start");
    // A file changed on disk after the check is never put in, and is removed: at the next start, and right before
    // it would run (A6).
    assert_eq!(checked(&r).as_deref(), Ok(GOOD));
    std::fs::write(dir.join(SETUP), b"changed").unwrap();
    assert!(checked(&r).unwrap_err().contains("changed") && !dir.exists());
    let _ = fetch(&u, &dir).await.unwrap().expect("loaded again");
    std::fs::write(dir.join(SETUP), b"changed").unwrap();
    assert!(restore(&u, &dir).is_none() && !dir.exists());
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}

#[tokio::test]
async fn a_wrong_signature_keeps_nothing() {
    let base = server("9.0.0", OTHER_SIG, "good.bin").await;
    let (u, dir) = (updater(&format!("{base}/latest.json")), temp("sig"));
    assert!(fetch(&u, &dir).await.is_err());
    assert!(!dir.exists());
}

#[tokio::test]
async fn an_older_or_same_version_is_no_update() {
    let base = server("0.0.1", GOOD_SIG, "good.bin").await;
    let (u, dir) = (updater(&format!("{base}/latest.json")), temp("old"));
    assert!(fetch(&u, &dir).await.unwrap().is_none());
    assert!(!dir.exists());
}

#[tokio::test]
async fn a_cut_download_keeps_nothing() {
    let base = server("9.0.0", GOOD_SIG, "cut.bin").await;
    let (u, dir) = (updater(&format!("{base}/latest.json")), temp("cut"));
    assert!(fetch(&u, &dir).await.is_err());
    assert!(!dir.exists());
}

#[tokio::test]
async fn no_such_page_or_no_server_is_an_error_the_daily_check_keeps_quiet_about() {
    let base = server("9.0.0", GOOD_SIG, "good.bin").await;
    assert!(fetch(&updater(&format!("{base}/nothing.json")), &temp("404")).await.is_err());
    // A port nothing listens on: offline.
    let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = l.local_addr().unwrap().port();
    drop(l);
    assert!(fetch(&updater(&format!("http://127.0.0.1:{port}/latest.json")), &temp("off")).await.is_err());
}

#[test]
fn a_full_disk_keeps_nothing() {
    let dir = temp("full");
    assert!(keep(&dir, GOOD, &json!({}), 1000).unwrap_err().contains("space"));
    assert!(!dir.exists());
    // A write that fails midway (here: the folder is a file) leaves nothing half written.
    std::fs::create_dir_all(dir.parent().unwrap()).unwrap();
    std::fs::write(&dir, b"").unwrap();
    assert!(keep(&dir, GOOD, &json!({}), u64::MAX).is_err());
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}

/// r39b: with "Look for updates" off, a version loaded before once still went in at the next close.
#[test]
fn a_close_puts_nothing_in_with_updates_off() {
    let off = json!({"general": {"auto_update": false}});
    assert!(!at_close(&off, false));
    assert!(at_close(&off, true), "Update now is the person's own");
    assert!(at_close(&json!({"general": {}}), false));
}

/// A6: with "Only this PC" on nothing looks online by itself.
#[test]
fn no_daily_look_with_only_this_pc() {
    assert!(looks(&json!({"general": {}, "privacy": {"device_only": false}})));
    assert!(!looks(&json!({"general": {"auto_update": true}, "privacy": {"device_only": true}})));
    assert!(!looks(&json!({"general": {"auto_update": false}})));
}

#[tokio::test]
async fn without_a_key_or_a_real_address_updates_are_off_and_say_so() {
    for conf in [
        json!({"pubkey": ""}),
        json!({"pubkey": "", "endpoints": ["https://example.org/latest.json"]}),
        json!({"pubkey": PUBKEY, "endpoints": ["https://updates.space-command.invalid/latest.json"]}),
    ] {
        let mut ctx = tauri::test::mock_context(tauri::test::noop_assets());
        ctx.config_mut().plugins.0.insert("updater".into(), conf);
        let app = tauri::test::mock_builder().plugin(tauri_plugin_updater::Builder::new().build()).build(ctx).unwrap();
        assert!(super::updater(app.handle()).is_err());
        assert_eq!(shown(app.handle()), Some(json!({"off": OFF})));
        let said = check_now(app.handle(), &json!({})).await;
        assert_eq!(said, "This is version 0.1.0. Updates start when Space Command is published.");
    }
}
