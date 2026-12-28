//! Each provider against a recorded stream on a local fake server.

mod common;
use common::{serve, sse};
use sc_brain::model::{CANCELLED, Call, Cancel, Model, Msg, Part, Price, Request, Tool, Usage};
use sc_brain::providers::{Api, Http};
use serde_json::{Value, json};
use std::time::{Duration, Instant};

const OK_SSE: &str = "HTTP/1.1 200 OK\r\ncontent-type: text/event-stream";

fn req() -> Request {
    Request {
        system: "SYS".into(),
        tools: vec![Tool { name: "act".into(), about: "do".into(), schema: json!({"type": "object"}) }],
        msgs: vec![
            Msg::User(vec![Part::Text("hi".into()), Part::Image { mime: "image/jpeg".into(), data: "AAAA".into() }]),
            Msg::Assistant {
                text: "ok".into(),
                calls: vec![Call { id: "c1".into(), name: "act".into(), args: json!({"x": 1}) }],
                raw: None,
            },
            Msg::Results(vec![("c1".into(), "done".into())]),
            Msg::User(vec![Part::Text("next".into())]),
        ],
        max_tokens: 100,
        format: None,
    }
}

async fn ask(m: &Http) -> (Result<sc_brain::model::Answer, String>, String) {
    let mut said = String::new();
    let r = m.ask(&req(), &mut |t: &str| said.push_str(t), &Cancel::default()).await;
    (r, said)
}

fn body(seen: &common::Seen) -> (String, Value) {
    let (h, b) = seen.lock().unwrap()[0].clone();
    (h.to_lowercase(), serde_json::from_str(&b).unwrap())
}

#[tokio::test]
async fn anthropic_streams_text_tools_thinking_and_usage() {
    let stream = sse(&[
        r#"{"type":"message_start","message":{"usage":{"input_tokens":10,"cache_creation_input_tokens":5,"cache_read_input_tokens":100}}}"#,
        r#"{"type":"content_block_start","index":0,"content_block":{"type":"thinking","thinking":""}}"#,
        r#"{"type":"content_block_delta","index":0,"delta":{"type":"signature_delta","signature":"SIG"}}"#,
        r#"{"type":"content_block_stop","index":0}"#,
        r#"{"type":"content_block_start","index":1,"content_block":{"type":"text","text":""}}"#,
        r#"{"type":"content_block_delta","index":1,"delta":{"type":"text_delta","text":"Typing "}}"#,
        r#"{"type":"content_block_delta","index":1,"delta":{"type":"text_delta","text":"now."}}"#,
        r#"{"type":"content_block_stop","index":1}"#,
        r#"{"type":"content_block_start","index":2,"content_block":{"type":"tool_use","id":"tu1","name":"act","input":{}}}"#,
        r#"{"type":"content_block_delta","index":2,"delta":{"type":"input_json_delta","partial_json":"{\"steps\":"}}"#,
        r#"{"type":"content_block_delta","index":2,"delta":{"type":"input_json_delta","partial_json":"[1]}"}}"#,
        r#"{"type":"content_block_stop","index":2}"#,
        r#"{"type":"message_delta","delta":{"stop_reason":"tool_use"},"usage":{"output_tokens":20}}"#,
        r#"{"type":"message_stop"}"#,
    ]);
    let (url, seen) = serve(move |_, _| (OK_SSE.into(), stream.clone())).await;
    let mut m = Http::new(Api::Anthropic, &format!("{url}/v1"), "claude-opus-5-5", Some("KEY".into()));
    m.price = Some(Price { input: 4.0, cached: 0.2, output: 20.0 });
    let mut partial = vec![];
    let mut on_call = |i, n: &str, s: &str| partial.push(format!("{i} {n} {s}"));
    m.ask_stream(&req(), &mut |_: &str| {}, &mut on_call, &Cancel::default()).await.unwrap();
    assert_eq!(partial, ["2 act ", "2 act {\"steps\":", "2 act {\"steps\":[1]}"], "tool calls are shown while written");
    let (a, said) = ask(&m).await;
    let a = a.unwrap();
    assert_eq!(said, "Typing now.");
    assert_eq!(a.text, "Typing now.");
    assert_eq!(a.calls, [Call { id: "tu1".into(), name: "act".into(), args: json!({"steps": [1]}) }]);
    assert_eq!(a.usage, Usage { input: 15, cached: 100, output: 20 });
    assert!(a.cost.unwrap() > 0.0 && a.first_token.is_some());
    // Thinking goes back unchanged on the next turn.
    assert_eq!(a.raw.as_ref().unwrap()[0]["signature"], "SIG");

    let (head, b) = body(&seen);
    assert!(
        head.starts_with("post /v1/messages")
            && head.contains("x-api-key: key")
            && head.contains("anthropic-version: 2026-10-21")
    );
    assert!(head.contains("server-side-fallback-2026-07-01") && b["fallbacks"] == "default");
    assert_eq!(b["system"][0]["cache_control"]["type"], "ephemeral");
    assert_eq!(b["tools"][0]["eager_input_streaming"], true);
    let msgs = b["messages"].as_array().unwrap();
    assert_eq!(msgs.len(), 3, "tool results and new words form one user turn: {msgs:?}");
    assert_eq!(msgs[0]["content"][1]["source"]["media_type"], "image/jpeg");
    assert_eq!(msgs[1]["content"][1]["type"], "tool_use");
    assert_eq!(msgs[2]["content"][0]["type"], "tool_result");
    assert_eq!(msgs[2]["content"][1]["text"], "next");
}

#[tokio::test]
async fn openai_responses() {
    let stream = sse(&[
        r#"{"type":"response.output_item.done","item":{"type":"reasoning","encrypted_content":"ENC"}}"#,
        r#"{"type":"response.output_text.delta","delta":"Sure."}"#,
        r#"{"type":"response.output_item.done","item":{"type":"function_call","call_id":"f1","name":"act","arguments":"{\"a\":2}"}}"#,
        r#"{"type":"response.completed","response":{"usage":{"input_tokens":50,"input_tokens_details":{"cached_tokens":40},"output_tokens":7}}}"#,
    ]);
    let (url, seen) = serve(move |_, _| (OK_SSE.into(), stream.clone())).await;
    let m = Http::new(Api::Responses, &format!("{url}/v1"), "gpt-x", Some("K".into()));
    let a = ask(&m).await.0.unwrap();
    assert_eq!(a.text, "Sure.");
    assert_eq!(a.calls[0].args, json!({"a": 2}));
    assert_eq!(a.usage, Usage { input: 10, cached: 40, output: 7 });
    let (head, b) = body(&seen);
    assert!(head.starts_with("post /v1/responses") && head.contains("authorization: bearer k"));
    assert_eq!(b["instructions"], "SYS");
    assert_eq!(b["input"][0]["content"][1]["type"], "input_image");
    assert_eq!(b["input"][2]["type"], "function_call");
    assert_eq!(b["input"][3]["type"], "function_call_output");
}

#[tokio::test]
async fn openai_compatible_chat() {
    let stream = format!(
        "{}data: [DONE]\n\n",
        sse(&[
            r#"{"choices":[{"delta":{"content":"On "}}]}"#,
            r#"{"choices":[{"delta":{"content":"it.","tool_calls":[{"index":0,"id":"x1","function":{"name":"act","arguments":"{\"s\""}}]}}]}"#,
            r#"{"choices":[{"delta":{"tool_calls":[{"index":0,"function":{"arguments":":3}"}}]}}]}"#,
            r#"{"choices":[],"usage":{"prompt_tokens":30,"completion_tokens":4,"prompt_tokens_details":{"cached_tokens":10}}}"#,
        ])
    );
    let (url, seen) = serve(move |_, _| (OK_SSE.into(), stream.clone())).await;
    let m = Http::new(Api::Chat, &format!("{url}/v1"), "deepseek-chat", Some("K".into()));
    let a = ask(&m).await.0.unwrap();
    assert_eq!(a.text, "On it.");
    assert_eq!(a.calls, [Call { id: "x1".into(), name: "act".into(), args: json!({"s": 3}) }]);
    assert_eq!(a.usage, Usage { input: 20, cached: 10, output: 4 });
    let (head, b) = body(&seen);
    assert!(head.starts_with("post /v1/chat/completions"));
    assert_eq!(b["stream_options"]["include_usage"], true);
    assert_eq!(b["messages"][1]["content"][1]["type"], "image_url");
    assert_eq!(b["messages"][2]["tool_calls"][0]["function"]["arguments"], "{\"x\":1}");
    assert_eq!(b["messages"][3]["role"], "tool");
    assert_eq!(b["messages"][4]["content"], "next", "plain text stays a string");
}

#[tokio::test]
async fn ollama_ndjson() {
    let stream = [
        r#"{"message":{"role":"assistant","content":"Hi "}}"#,
        r#"{"message":{"role":"assistant","content":"there","tool_calls":[{"function":{"name":"act","arguments":{"n":1}}}]}}"#,
        r#"{"done":true,"prompt_eval_count":12,"eval_count":3}"#,
    ]
    .join("\n")
        + "\n";
    let (url, seen) = serve(move |_, _| ("HTTP/1.1 200 OK\r\ncontent-type: application/x-ndjson".into(), stream.clone())).await;
    let m = Http::new(Api::Ollama, &url, "qwen3", None);
    let a = ask(&m).await.0.unwrap();
    assert_eq!(a.text, "Hi there");
    assert_eq!(a.calls[0].args, json!({"n": 1}));
    assert_eq!(a.usage.input, 12);
    let (_, b) = body(&seen);
    assert_eq!(b["messages"][1]["images"][0], "AAAA");
    assert_eq!(b["messages"][3]["tool_name"], "act");
    assert_eq!(b["keep_alive"], "30m");
}

/// Review 8b, #12: a priced service that reports no usage is charged the most the call could cost, never 0.
#[tokio::test]
async fn usage_not_reported_is_charged_as_the_most() {
    let stream = sse(&[r#"{"choices":[{"delta":{"content":"Hi"},"finish_reason":"stop"}]}"#, "[DONE]"]);
    let (url, _) = serve(move |_, _| (OK_SSE.into(), stream.clone())).await;
    let mut m = Http::new(Api::Chat, &format!("{url}/v1"), "deepseek-chat", Some("K".into()));
    m.price = Some(Price { input: 4.0, cached: 0.2, output: 20.0 });
    let most = m.most(&req());
    assert!(most > 0.0);
    let a = ask(&m).await.0.unwrap();
    assert_eq!(a.usage, Usage::default());
    assert_eq!(a.cost, Some(most));
}

/// Review 11, #10: a finished call that counted its input but sent no output count is charged the most output.
#[tokio::test]
async fn missing_output_count_is_never_confirmed_zero() {
    let streams = [
        (
            Api::Anthropic,
            sse(&[
                r#"{"type":"message_start","message":{"usage":{"input_tokens":100}}}"#,
                r#"{"type":"message_delta","delta":{"stop_reason":"end_turn"},"usage":{}}"#,
                r#"{"type":"message_stop"}"#,
            ]),
        ),
        (Api::Responses, sse(&[r#"{"type":"response.completed","response":{"usage":{"input_tokens":100}}}"#])),
        (
            Api::Chat,
            sse(&[r#"{"choices":[{"delta":{"content":"Hi"},"finish_reason":"stop"}],"usage":{"prompt_tokens":100}}"#, "[DONE]"]),
        ),
    ];
    let price = Price { input: 4.0, cached: 0.2, output: 20.0 };
    let want = price.cost(Usage { input: 100, cached: 0, output: req().most().output });
    for (api, stream) in streams {
        let (url, _) = serve(move |_, _| (OK_SSE.into(), stream.clone())).await;
        let mut m = Http::new(api, &format!("{url}/v1"), "m", Some("K".into()));
        m.price = Some(price);
        assert_eq!(ask(&m).await.0.unwrap().cost, Some(want));
    }
}

#[tokio::test]
async fn errors_are_short_sentences() {
    let (url, _) =
        serve(|_, _| ("HTTP/1.1 401 Unauthorized\r\ncontent-type: application/json".into(), r#"{"error":"bad key"}"#.into()))
            .await;
    let m = Http::new(Api::Chat, &url, "m", Some("K".into()));
    let e = ask(&m).await.0.unwrap_err();
    assert!(e.contains("401"), "{e}");
}

#[tokio::test]
async fn cancel_stops_a_waiting_request_at_once() {
    // A server that accepts and never answers.
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", l.local_addr().unwrap());
    tokio::spawn(async move {
        let mut keep = vec![];
        while let Ok((s, _)) = l.accept().await {
            keep.push(s);
        }
    });
    let m = Http::new(Api::Chat, &url, "m", None);
    let cancel = std::sync::Arc::new(Cancel::default());
    let c = cancel.clone();
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(100)).await;
        c.cancel();
    });
    let t = Instant::now();
    let r = m.ask(&req(), &mut |_: &str| {}, &cancel).await;
    assert_eq!(r.unwrap_err(), CANCELLED);
    assert!(t.elapsed() < Duration::from_secs(2));
}

#[tokio::test]
async fn a_broken_local_tool_call_is_tried_once_more() {
    let n = std::sync::atomic::AtomicUsize::new(0);
    let (url, seen) = serve(move |_, _| match n.fetch_add(1, std::sync::atomic::Ordering::SeqCst) {
        0 => ("HTTP/1.1 500 Internal Server Error".into(), r#"{"error":"XML syntax error on line 10"}"#.into()),
        _ => ("HTTP/1.1 200 OK".into(), "{\"message\":{\"content\":\"Hi\"}}\n{\"done\":true}\n".into()),
    })
    .await;
    let m = Http::new(Api::Ollama, &url, "qwen3", None);
    assert_eq!(ask(&m).await.0.unwrap().text, "Hi");
    assert_eq!(seen.lock().unwrap().len(), 2);
}

/// f28: a cold local model is loaded first, with its own wait, and the person is told why it takes long.
#[tokio::test]
async fn a_cold_ollama_model_is_loaded_first_and_the_person_is_told() {
    let ndjson = "HTTP/1.1 200 OK\r\ncontent-type: application/x-ndjson";
    let (url, seen) = serve(move |head, _| match head.split_whitespace().nth(1).unwrap_or("") {
        "/api/ps" => (ndjson.into(), r#"{"models":[{"name":"other:latest","model":"other:latest"}]}"#.into()),
        _ => (ndjson.into(), "{\"done\":true}\n".into()),
    })
    .await;
    let m = Http::new(Api::Ollama, &url, "holo4", None);
    let mut told = String::new();
    m.load(&Cancel::default(), &mut |t: &str| told.push_str(t)).await.unwrap();
    assert_eq!(told, "Loading holo4 for the first time, this can take a minute.");
    let heads: Vec<String> = seen.lock().unwrap().iter().map(|(h, _)| h.lines().next().unwrap_or("").to_string()).collect();
    assert!(heads[0].contains("/api/ps") && heads[1].contains("/api/generate"), "{heads:?}");
    // Already loaded: no words, no load call.
    let (url, seen) =
        serve(move |_, _| (ndjson.into(), r#"{"models":[{"name":"holo4:latest","model":"holo4:latest"}]}"#.into())).await;
    let m = Http::new(Api::Ollama, &url, "holo4", None);
    let mut told = String::new();
    m.load(&Cancel::default(), &mut |t: &str| told.push_str(t)).await.unwrap();
    assert!(told.is_empty());
    assert_eq!(seen.lock().unwrap().len(), 1);
}

/// f28: Stop still works while a model loads.
#[tokio::test]
async fn stop_works_while_a_model_loads() {
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", l.local_addr().unwrap());
    tokio::spawn(async move {
        let mut held = vec![];
        loop {
            let Ok((mut s, _)) = l.accept().await else { return };
            let mut b = [0u8; 4096];
            let n = tokio::io::AsyncReadExt::read(&mut s, &mut b).await.unwrap_or(0);
            if String::from_utf8_lossy(&b[..n]).contains("/api/ps") {
                let body = r#"{"models":[]}"#;
                let r = format!("HTTP/1.1 200 OK\r\ncontent-length: {}\r\n\r\n{body}", body.len());
                let _ = tokio::io::AsyncWriteExt::write_all(&mut s, r.as_bytes()).await;
            }
            held.push(s); // the load never answers
        }
    });
    let m = Http::new(Api::Ollama, &url, "holo4", None);
    let cancel = std::sync::Arc::new(Cancel::default());
    let c = cancel.clone();
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(300)).await;
        c.cancel();
    });
    let t = Instant::now();
    let r = m.load(&cancel, &mut |_: &str| {}).await;
    assert_eq!(r, Err(CANCELLED.to_string()));
    assert!(t.elapsed() < Duration::from_secs(3));
}

/// Review 9, "cold loading twice": warm-up and the planner's load share one load request per cold model.
#[tokio::test]
async fn a_cold_model_gets_one_load_request() {
    let ndjson = "HTTP/1.1 200 OK\r\ncontent-type: application/x-ndjson";
    let loaded = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let l = loaded.clone();
    let (url, seen) = serve(move |head, _| match head.split_whitespace().nth(1).unwrap_or("") {
        "/api/ps" if l.load(std::sync::atomic::Ordering::SeqCst) => {
            (ndjson.into(), r#"{"models":[{"name":"holo4:latest","model":"holo4:latest"}]}"#.into())
        }
        "/api/ps" => (ndjson.into(), r#"{"models":[]}"#.into()),
        _ => {
            std::thread::sleep(Duration::from_millis(300));
            l.store(true, std::sync::atomic::Ordering::SeqCst);
            (ndjson.into(), "{\"done\":true}\n".into())
        }
    })
    .await;
    let m = Http::new(Api::Ollama, &url, "holo4", None);
    let (_, loaded_ok) = tokio::join!(m.warm(), async {
        tokio::time::sleep(Duration::from_millis(50)).await;
        m.load(&Cancel::default(), &mut |_: &str| {}).await
    });
    loaded_ok.unwrap();
    let loads = seen.lock().unwrap().iter().filter(|(h, _)| h.contains("/api/generate")).count();
    assert_eq!(loads, 1);
}

/// Review 9, #12: text is held at 2 bytes a token, and a failed or stopped stream still costs something: what the
/// service counted, the rest as the most it could. A request the service refused outright costs nothing.
#[tokio::test]
async fn a_broken_or_stopped_stream_is_still_charged() {
    let r = Request { system: "x".repeat(1000), max_tokens: 10, ..Default::default() };
    assert_eq!(r.most(), Usage { input: 500, cached: 0, output: 10 });
    let price = Price { input: 1e6, cached: 0.0, output: 1e6 };
    // Cut off after the service counted 7 input tokens: 7 + 100 output tokens (unknown, so the most).
    let start = r#"{"type":"message_start","message":{"usage":{"input_tokens":7,"output_tokens":1}}}"#;
    let (url, _) = serve(move |_, _| (OK_SSE.into(), sse(&[start]))).await;
    let mut m = Http::new(Api::Anthropic, &url, "claude-x", Some("K".into()));
    m.price = Some(price);
    let e = ask(&m).await.0.unwrap_err();
    assert_eq!(m.failed_cost(&req(), &e), 107.0, "{e}");
    // Stopped before anything came back: the most it could cost.
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", l.local_addr().unwrap());
    tokio::spawn(async move {
        let mut keep = vec![];
        while let Ok((s, _)) = l.accept().await {
            keep.push(s);
        }
    });
    let mut m = Http::new(Api::Chat, &url, "m", None);
    m.price = Some(price);
    let cancel = std::sync::Arc::new(Cancel::default());
    let c = cancel.clone();
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(100)).await;
        c.cancel();
    });
    let e = m.ask(&req(), &mut |_: &str| {}, &cancel).await.unwrap_err();
    assert_eq!(m.failed_cost(&req(), &e), m.most(&req()));
    // Refused with an error status: not billed.
    let (url, _) = serve(|_, _| ("HTTP/1.1 401 Unauthorized".into(), "no".into())).await;
    let mut m = Http::new(Api::Chat, &url, "m", None);
    m.price = Some(price);
    let e = ask(&m).await.0.unwrap_err();
    assert_eq!(m.failed_cost(&req(), &e), 0.0);
}

/// SEC-010: an AI service that answers with a redirect never passes the key to another address.
#[tokio::test]
async fn a_redirect_never_carries_the_key() {
    let (other, other_seen) = common::serve(|_, _| ("HTTP/1.1 200 OK".into(), String::new())).await;
    let to = format!("{other}/v1/chat/completions");
    let (url, _) = common::serve(move |_, _| (format!("HTTP/1.1 307 Temporary Redirect\r\nlocation: {to}"), String::new())).await;
    let m = Http::new(Api::Chat, &format!("{url}/v1"), "m", Some("SECRET-KEY".into()));
    let (r, _) = ask(&m).await;
    assert!(r.is_err());
    assert!(other_seen.lock().unwrap().is_empty(), "the redirect was followed");
}
