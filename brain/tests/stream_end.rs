//! How a model stream ends: cut off, incomplete, stalled or oversized answers are errors, never success.

mod common;
use common::{serve, sse};
use sc_brain::model::{CANCELLED, Cancel, Model, Msg, Part, Request};
use sc_brain::providers::{Api, Http};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

const OK_SSE: &str = "HTTP/1.1 200 OK\r\ncontent-type: text/event-stream";

fn req() -> Request {
    Request {
        system: "S".into(),
        tools: vec![],
        msgs: vec![Msg::User(vec![Part::Text("hi".into())])],
        max_tokens: 10,
        format: None,
    }
}

async fn ask(m: &Http, cancel: &Cancel) -> Result<String, String> {
    m.ask(&req(), &mut |_: &str| {}, cancel).await.map(|a| a.text)
}

async fn ask_with(api: Api, body: String) -> Result<String, String> {
    ask_up_to(10, api, body).await
}

async fn ask_up_to(max_tokens: u32, api: Api, body: String) -> Result<String, String> {
    let (url, _) = serve(move |_, _| (OK_SSE.into(), body.clone())).await;
    let m = Http::new(api, &url, "m", Some("K".into()));
    m.ask(&Request { max_tokens, ..req() }, &mut |_: &str| {}, &Cancel::default()).await.map(|a| a.text)
}

/// A server that sends `head` (status and headers, plus any body start) and then keeps the socket open silently.
async fn stall(head: &'static str) -> String {
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", l.local_addr().unwrap());
    tokio::spawn(async move {
        let mut keep = vec![];
        while let Ok((mut s, _)) = l.accept().await {
            let mut b = [0u8; 4096];
            let _ = s.read(&mut b).await;
            let _ = s.write_all(head.as_bytes()).await;
            keep.push(s);
        }
    });
    url
}

fn cancel_soon() -> Arc<Cancel> {
    let cancel = Arc::new(Cancel::default());
    let c = cancel.clone();
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(150)).await;
        c.cancel();
    });
    cancel
}

#[tokio::test]
async fn a_stream_without_its_end_marker_is_cut_off() {
    let cut = "The answer was cut off.";
    let a = sse(&[r#"{"type":"content_block_start","index":0,"content_block":{"type":"text","text":""}}"#]);
    assert_eq!(ask_with(Api::Anthropic, a).await.unwrap_err(), cut);
    let r = sse(&[r#"{"type":"response.output_text.delta","delta":"Half"}"#]);
    assert_eq!(ask_with(Api::Responses, r).await.unwrap_err(), cut);
    let c = sse(&[r#"{"choices":[{"delta":{"content":"Half"}}]}"#]);
    assert_eq!(ask_with(Api::Chat, c).await.unwrap_err(), cut);
    let o = r#"{"message":{"role":"assistant","content":"Half"}}"#.to_string() + "\n";
    assert_eq!(ask_with(Api::Ollama, o).await.unwrap_err(), cut);
}

#[tokio::test]
async fn complete_streams_still_pass() {
    let a = sse(&[
        r#"{"type":"content_block_start","index":0,"content_block":{"type":"text","text":""}}"#,
        r#"{"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"Ok"}}"#,
        r#"{"type":"message_stop"}"#,
    ]);
    assert_eq!(ask_with(Api::Anthropic, a).await.unwrap(), "Ok");
    let r = sse(&[r#"{"type":"response.output_text.delta","delta":"Ok"}"#, r#"{"type":"response.completed","response":{}}"#]);
    assert_eq!(ask_with(Api::Responses, r).await.unwrap(), "Ok");
    let c = sse(&[r#"{"choices":[{"delta":{"content":"Ok"}}]}"#]) + "data: [DONE]\n\n";
    assert_eq!(ask_with(Api::Chat, c).await.unwrap(), "Ok");
    let o = r#"{"message":{"content":"Ok"}}"#.to_string() + "\n" + r#"{"done":true}"# + "\n";
    assert_eq!(ask_with(Api::Ollama, o).await.unwrap(), "Ok");
}

/// r36e: the words of an answer the length limit cut are kept and the cut is said; a cut action is never taken; with
/// a short limit of ours only the first words are read, so nothing is added.
#[tokio::test]
async fn an_answer_cut_by_the_length_limit_says_so_and_never_acts() {
    let done = "data: [DONE]\n\n";
    let anthropic = |block: &str, delta: &str| {
        sse(&[
            &format!(r#"{{"type":"content_block_start","index":0,"content_block":{block}}}"#),
            &format!(r#"{{"type":"content_block_delta","index":0,"delta":{delta}}}"#),
            r#"{"type":"message_delta","delta":{"stop_reason":"max_tokens"}}"#,
            r#"{"type":"message_stop"}"#,
        ])
    };
    let limit = r#"{"type":"response.incomplete","response":{"incomplete_details":{"reason":"max_output_tokens"}}}"#;
    let words = [
        (Api::Anthropic, anthropic(r#"{"type":"text","text":""}"#, r#"{"type":"text_delta","text":"Half"}"#)),
        (Api::Chat, sse(&[r#"{"choices":[{"delta":{"content":"Half"},"finish_reason":"length"}]}"#]) + done),
        (Api::Ollama, r#"{"message":{"content":"Half"},"done":true,"done_reason":"length"}"#.to_string() + "\n"),
        (Api::Responses, sse(&[r#"{"type":"response.output_text.delta","delta":"Half"}"#, limit])),
    ];
    for (api, body) in words {
        let long = ask_up_to(4096, api, body.clone()).await.unwrap();
        assert!(long.starts_with("Half\n") && long.contains("go on"), "{long}");
        assert_eq!(ask_up_to(10, api, body).await.unwrap(), "Half");
    }
    let acts = [
        (
            Api::Anthropic,
            anthropic(
                r#"{"type":"tool_use","id":"a","name":"act","input":{}}"#,
                r#"{"type":"input_json_delta","partial_json":"{\"text\":\"Ha"}"#,
            ),
        ),
        (
            Api::Chat,
            sse(&[r#"{"choices":[{"delta":{"tool_calls":[{"index":0,"id":"a","function":{"name":"act","arguments":"{\"te"}}]},"finish_reason":"length"}]}"#])
                + done,
        ),
        (
            Api::Ollama,
            r#"{"message":{"tool_calls":[{"function":{"name":"act","arguments":{"text":"Ha"}}}]},"done":true,"done_reason":"length"}"#
                .to_string()
                + "\n",
        ),
    ];
    for (api, body) in acts {
        let e = ask_up_to(4096, api, body).await.unwrap_err();
        assert!(e.contains("unfinished step"), "{e}");
    }
}

#[tokio::test]
async fn an_incomplete_response_is_a_distinct_error() {
    let r = sse(&[
        r#"{"type":"response.output_text.delta","delta":"Half"}"#,
        r#"{"type":"response.incomplete","response":{"incomplete_details":{"reason":"content_filter"}}}"#,
    ]);
    let e = ask_with(Api::Responses, r).await.unwrap_err();
    assert!(e.starts_with("The answer was not finished") && e.contains("content_filter"), "{e}");
}

#[tokio::test]
async fn a_stalled_error_body_ends_on_cancel() {
    let url = stall("HTTP/1.1 500 Internal Server Error\r\ncontent-length: 100000\r\n\r\nslow").await;
    let m = Http::new(Api::Chat, &url, "m", None);
    let t = Instant::now();
    let r = tokio::time::timeout(Duration::from_secs(5), ask(&m, &cancel_soon())).await;
    assert_eq!(r.expect("blocked on the error body").unwrap_err(), CANCELLED);
    assert!(t.elapsed() < Duration::from_secs(2));
}

#[tokio::test]
async fn a_huge_error_body_is_cut_short() {
    let big = "x".repeat(2_000_000);
    let (url, _) = serve(move |_, _| ("HTTP/1.1 500 Internal Server Error".into(), big.clone())).await;
    let e = ask(&Http::new(Api::Chat, &url, "m", None), &Cancel::default()).await.unwrap_err();
    assert!(e.contains("500") && e.len() < 400, "{}", e.len());
}

#[tokio::test]
async fn an_endless_line_is_refused() {
    // 9 MB without a newline: past the one line limit shared with MCP (model::MAX_LINE, 8 MB), the buffer stops growing.
    let body = format!("data: {}", "y".repeat(9_000_000));
    let e = ask_with(Api::Chat, body).await.unwrap_err();
    assert!(e.contains("too much on one line"), "{e}");
}
