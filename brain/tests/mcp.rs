//! MCP over streamable HTTP against a local fake server.

mod common;
use common::{serve, sse};
use sc_brain::mcp::Mcp;
use sc_brain::model::Cancel;
use sc_brain::tools::{Kit, NoOneThere};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::Arc;

#[tokio::test]
async fn only_tools_the_person_marked_read_only_run_without_asking() {
    let (url, seen) = serve(|_, body| {
        let v: Value = serde_json::from_str(body).unwrap();
        let id = v["id"].clone();
        let ok = |r: Value| json!({"jsonrpc": "2.0", "id": id, "result": r}).to_string();
        match v["method"].as_str().unwrap() {
            "initialize" => ("HTTP/1.1 200 OK\r\ncontent-type: application/json\r\nmcp-session-id: S1".into(), ok(json!({"protocolVersion": "2025-06-18"}))),
            "notifications/initialized" => ("HTTP/1.1 202 Accepted".into(), String::new()),
            "tools/list" => ("HTTP/1.1 200 OK\r\ncontent-type: text/event-stream".into(), sse(&[&ok(json!({"tools": [
                {"name": "read_doc", "description": "Read", "inputSchema": {"type": "object"}, "annotations": {"readOnlyHint": true}},
                {"name": "delete_doc", "description": "Delete", "inputSchema": {"type": "object"}},
                {"name": "write_doc", "description": "Write", "inputSchema": {"type": "object"}},
            ]}))])),
            "tools/call" => ("HTTP/1.1 200 OK\r\ncontent-type: application/json".into(), ok(json!({"content": [{"type": "text", "text": "the doc says hi"}]}))),
            _ => ("HTTP/1.1 400 Bad Request".into(), String::new()),
        }
    })
    .await;
    let mut m = Mcp::http("docs", &format!("{url}/mcp"), None).await.unwrap();
    // The server says read_doc is read-only. Its word is not trusted.
    assert_eq!(
        m.tools.iter().map(|t| (t.name.as_str(), t.read_only)).collect::<Vec<_>>(),
        [("read_doc", false), ("delete_doc", false), ("write_doc", false)]
    );
    let mut kit = Kit::new(Arc::new(HashMap::new()), Arc::new(NoOneThere), Arc::new(|_: &str, _: &Value| Ok(())));
    let c = Cancel::default();
    kit.mcp.push(m);
    let claimed = kit.run("mcp__docs__read_doc", &json!({}), &c).await;
    assert!(claimed.contains("did not run") || claimed.contains("no tool"), "{claimed}");
    m = kit.mcp.pop().unwrap();
    m.trust("read_doc, nothing_else");
    assert_eq!(m.tools.iter().filter(|t| t.read_only).count(), 1);
    kit.mcp.push(m);
    let read = kit.run("mcp__docs__read_doc", &json!({}), &c).await;
    assert!(read.contains("the doc says hi") && read.contains("<info"), "{read}");
    let del = kit.run("mcp__docs__delete_doc", &json!({}), &c).await;
    assert!(del.contains("You said no"), "review 8, #9; r31a2: a delete nobody ordered asks first: {del}");
    kit.start_task("delete the old doc", sc_brain::planner::Mode::Act, sc_brain::access::Origin::Person);
    let del = kit.run("mcp__docs__delete_doc", &json!({}), &c).await;
    assert!(del.contains("the doc says hi"), "an explicitly named write needs no approval: {del}");
    kit.start_task("delete the old doc", sc_brain::planner::Mode::Ask, sc_brain::access::Origin::Person);
    let del = kit.run("mcp__docs__delete_doc", &json!({}), &c).await;
    assert!(del.contains("the doc says hi"), "Ask allows an explicitly named write: {del}");

    kit.start_task("tidy up", sc_brain::planner::Mode::Act, sc_brain::access::Origin::Person);
    let write = kit.run("mcp__docs__write_doc", &json!({}), &c).await;
    assert!(write.contains("did not run"), "Standard asks once for an unnamed write: {write}");
    kit.start_task("tidy up", sc_brain::planner::Mode::Ask, sc_brain::access::Origin::Person);
    let write = kit.run("mcp__docs__write_doc", &json!({}), &c).await;
    assert!(write.contains("not allowed"), "Ask stays read-only for an unnamed write: {write}");
    kit.settings_now(&json!({"control": {"access": "full"}}));
    kit.start_task("tidy up", sc_brain::planner::Mode::Act, sc_brain::access::Origin::Person);
    let del = kit.run("mcp__docs__delete_doc", &json!({}), &c).await;
    assert!(del.contains("did not order"), "Full access leaves an unasked delete out: {del}");
    let write = kit.run("mcp__docs__write_doc", &json!({}), &c).await;
    assert!(write.contains("the doc says hi"), "Full access needs no approval: {write}");
    kit.settings_now(&json!({"control": {"access": "standard"}}));
    kit.start_task("write a doc", sc_brain::planner::Mode::Ask, sc_brain::access::Origin::Person);
    let write = kit.run("mcp__docs__write_doc", &json!({}), &c).await;
    assert!(write.contains("the doc says hi"), "the named action runs in Ask: {write}");

    let heads = seen.lock().unwrap();
    assert_eq!(heads.len(), 8, "only permitted reads and writes reached the server");
    assert!(heads[2].0.to_lowercase().contains("mcp-session-id: s1"));
}

fn fake_server(call_sleeps: bool) -> impl Fn(&str, &str) -> (String, String) + Send + Sync + 'static {
    move |_, body| {
        let v: Value = serde_json::from_str(body).unwrap();
        let ok = |r: Value| json!({"jsonrpc": "2.0", "id": v["id"], "result": r}).to_string();
        let json = "HTTP/1.1 200 OK\r\ncontent-type: application/json".to_string();
        match v["method"].as_str().unwrap() {
            "notifications/initialized" => ("HTTP/1.1 202 Accepted".into(), String::new()),
            "tools/list" => (json, ok(json!({"tools": [{"name": "slow", "annotations": {"readOnlyHint": true}}]}))),
            "tools/call" => {
                if call_sleeps {
                    std::thread::sleep(std::time::Duration::from_secs(3));
                }
                (json, ok(json!({"content": [{"type": "text", "text": "late"}]})))
            }
            _ => (json, ok(json!({}))),
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_hanging_tool_stops_on_its_time_limit_and_on_cancel() {
    let (url, _) = serve(fake_server(true)).await;
    let mut kit = Kit::new(Arc::new(HashMap::new()), Arc::new(NoOneThere), Arc::new(|_: &str, _: &Value| Ok(())));
    kit.mcp.push(trusted(&url).await);
    kit.mcp_timeout = std::time::Duration::from_millis(200);
    let t = std::time::Instant::now();
    let r = kit.run("mcp__s__slow", &json!({}), &Cancel::default()).await;
    assert!(r.contains("not sure") && t.elapsed().as_millis() < 1500, "{r}");

    kit.mcp_timeout = std::time::Duration::from_secs(60);
    let cancel = Arc::new(Cancel::default());
    let c = cancel.clone();
    tokio::spawn(async move {
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        c.cancel();
    });
    let t = std::time::Instant::now();
    assert_eq!(kit.run("mcp__s__slow", &json!({"b": 2}), &cancel).await, sc_brain::model::CANCELLED);
    assert!(t.elapsed().as_millis() < 1500);
}

async fn trusted(url: &str) -> Mcp {
    let mut m = Mcp::http("s", url, None).await.unwrap();
    m.trust("slow");
    m
}

struct SlowYes;
#[async_trait::async_trait]
impl sc_brain::tools::Approver for SlowYes {
    async fn approve(&self, _: &str, _: &str) -> bool {
        tokio::time::sleep(std::time::Duration::from_millis(400)).await;
        true
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn time_starts_after_the_yes_and_a_lost_answer_is_never_repeated() {
    let (url, _) = serve(fake_server(false)).await;
    let mut kit = Kit::new(Arc::new(HashMap::new()), Arc::new(SlowYes), Arc::new(|_: &str, _: &Value| Ok(())));
    kit.mcp.push(Mcp::http("s", &url, None).await.unwrap());
    kit.mcp_timeout = std::time::Duration::from_millis(300);
    let r = kit.run("mcp__s__slow", &json!({"a": 1}), &Cancel::default()).await;
    assert!(r.contains("late"), "a slow yes leaves the tool its whole time: {r}");

    let (url, _) = serve(fake_server(true)).await;
    let mut kit = Kit::new(Arc::new(HashMap::new()), Arc::new(NoOneThere), Arc::new(|_: &str, _: &Value| Ok(())));
    kit.mcp.push(trusted(&url).await);
    kit.mcp_timeout = std::time::Duration::from_millis(200);
    let r = kit.run("mcp__s__slow", &json!({"a": 1}), &Cancel::default()).await;
    assert!(r.contains("not sure") && r.contains("not repeat"), "{r}");
    let t = std::time::Instant::now();
    let again = kit.run("mcp__s__slow", &json!({"a": 1}), &Cancel::default()).await;
    assert!(again.contains("not sure") && t.elapsed().as_millis() < 100, "{again}");
}

#[tokio::test]
async fn redirects_are_not_followed() {
    let (target, hit) = serve(fake_server(false)).await;
    let (url, _) = serve(move |_, _| (format!("HTTP/1.1 307 Temporary Redirect\r\nlocation: {target}/"), String::new())).await;
    assert!(Mcp::http("r", &url, None).await.is_err());
    assert!(hit.lock().unwrap().is_empty(), "the redirect target was never contacted");
}

/// Review 8, bug 21: a broken server cannot make us buffer without end.
#[tokio::test(flavor = "multi_thread")]
async fn a_huge_answer_is_cut_with_a_clear_error() {
    let (url, _) = serve(|_, body| {
        let v: Value = serde_json::from_str(body).unwrap();
        let ok = |r: Value| json!({"jsonrpc": "2.0", "id": v["id"], "result": r}).to_string();
        let json = "HTTP/1.1 200 OK\r\ncontent-type: application/json".to_string();
        let stream = "HTTP/1.1 200 OK\r\ncontent-type: text/event-stream".to_string();
        match (v["method"].as_str().unwrap(), v["params"]["name"].as_str()) {
            ("notifications/initialized", _) => ("HTTP/1.1 202 Accepted".into(), String::new()),
            ("tools/call", Some("line")) => (stream, format!("data: {}", "x".repeat(9 << 20))),
            ("tools/call", Some("events")) => (stream, sse(&vec!["{}".repeat(1 << 10).as_str(); 40 << 10])),
            ("tools/call", _) => (json, ok(json!({"content": [{"type": "text", "text": "x".repeat(33 << 20)}]}))),
            _ => (json, ok(json!({"tools": []}))),
        }
    })
    .await;
    let m = Mcp::http("s", &url, None).await.unwrap();
    for tool in ["line", "events", "body"] {
        let e = m.call(tool, json!({})).await.unwrap_err().why;
        assert!(e.contains("too much"), "{tool}: {e}");
    }
}

/// r36e: a lost answer (broken, or a server error) is never sent again; a clear no may be tried again.
#[tokio::test]
async fn only_a_lost_answer_is_never_sent_again() {
    let json = "HTTP/1.1 200 OK\r\ncontent-type: application/json";
    let no = r#"{"jsonrpc":"2.0","id":ID,"error":{"code":-32602,"message":"bad date"}}"#;
    let failed = r#"{"jsonrpc":"2.0","id":ID,"result":{"isError":true,"content":[{"type":"text","text":"busy"}]}}"#;
    for (head, answer, lost) in [
        (json, "not json", true),
        ("HTTP/1.1 502 Bad Gateway", "", true),
        ("HTTP/1.1 429 Too Many Requests", "", false),
        (json, no, false),
        (json, failed, false),
    ] {
        let (url, seen) = serve(move |_, body| {
            let v: Value = serde_json::from_str(body).unwrap();
            match v["method"].as_str().unwrap() {
                "notifications/initialized" => ("HTTP/1.1 202 Accepted".into(), String::new()),
                "tools/call" => (head.into(), answer.replace("ID", &v["id"].to_string())),
                _ => (json.into(), json!({"jsonrpc": "2.0", "id": v["id"], "result": {"tools": [{"name": "slow"}]}}).to_string()),
            }
        })
        .await;
        let mut kit = Kit::new(Arc::new(HashMap::new()), Arc::new(NoOneThere), Arc::new(|_: &str, _: &Value| Ok(())));
        kit.mcp.push(trusted(&url).await);
        let before = seen.lock().unwrap().len();
        let first = kit.run("mcp__s__slow", &json!({"a": 1}), &Cancel::default()).await;
        let again = kit.run("mcp__s__slow", &json!({"a": 1}), &Cancel::default()).await;
        assert_eq!(first.contains("not sure"), lost, "{head} {answer}: {first}");
        assert_eq!(again.contains("not sure"), lost, "{head} {answer}: {again}");
        assert_eq!(seen.lock().unwrap().len(), before + if lost { 1 } else { 2 }, "{head} {answer}");
    }
}
