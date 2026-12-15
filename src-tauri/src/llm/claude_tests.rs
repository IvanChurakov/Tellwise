//! `ClaudeClient` against a local fake HTTP server.

use std::{
    sync::{Arc, Mutex},
    time::Duration,
};

use serde_json::json;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
};

use super::claude::{ClaudeClient, LlmError, LlmEvent};
use crate::prep::{Drafts, Topic, ask_json};

/// One canned response: status line + headers + body.
#[derive(Clone)]
struct Reply {
    status: &'static str,
    headers: Vec<(&'static str, &'static str)>,
    body: String,
}

fn sse(events: &[&str]) -> String {
    events.iter().map(|e| format!("event: x\ndata: {e}\n\n")).collect()
}

fn ok_stream(texts: &[&str]) -> Reply {
    let mut events = vec![
        r#"{"type":"message_start","message":{"model":"claude-sonnet-5-5","usage":{"input_tokens":10,"cache_read_input_tokens":500,"output_tokens":1}}}"#.to_string(),
    ];
    for t in texts {
        events.push(json!({"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":t}}).to_string());
    }
    events.push(r#"{"type":"message_delta","delta":{"stop_reason":"end_turn"},"usage":{"output_tokens":7}}"#.into());
    events.push(r#"{"type":"message_stop"}"#.into());
    let refs: Vec<&str> = events.iter().map(String::as_str).collect();
    Reply { status: "200 OK", headers: vec![("content-type", "text/event-stream")], body: sse(&refs) }
}

fn error_reply(status: &'static str, kind: &str, headers: Vec<(&'static str, &'static str)>) -> Reply {
    Reply {
        status,
        headers,
        body: json!({"type":"error","error":{"type":kind,"message":"nope"}}).to_string(),
    }
}

struct Server {
    url: String,
    /// Raw request heads received, in order.
    requests: Arc<Mutex<Vec<String>>>,
}

async fn serve(replies: Vec<Reply>) -> Server {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}/v1/messages", listener.local_addr().unwrap());
    let requests = Arc::new(Mutex::new(Vec::new()));
    let log = requests.clone();
    tokio::spawn(async move {
        for reply in replies {
            let Ok((mut sock, _)) = listener.accept().await else { return };
            let head = read_request(&mut sock).await;
            log.lock().unwrap().push(head);
            let mut out = format!("HTTP/1.1 {}\r\nconnection: close\r\n", reply.status);
            for (k, v) in &reply.headers {
                out.push_str(&format!("{k}: {v}\r\n"));
            }
            out.push_str(&format!("content-length: {}\r\n\r\n", reply.body.len()));
            out.push_str(&reply.body);
            let _ = sock.write_all(out.as_bytes()).await;
            let _ = sock.shutdown().await;
        }
    });
    Server { url, requests }
}

async fn read_request(sock: &mut TcpStream) -> String {
    let mut buf = Vec::new();
    let mut chunk = [0u8; 4096];
    loop {
        let n = sock.read(&mut chunk).await.unwrap();
        buf.extend_from_slice(&chunk[..n]);
        let text = String::from_utf8_lossy(&buf).to_string();
        if let Some(end) = text.find("\r\n\r\n") {
            let len = text[..end]
                .lines()
                .find_map(|l| l.to_lowercase().strip_prefix("content-length:").map(|v| v.trim().parse::<usize>().unwrap()))
                .unwrap_or(0);
            if buf.len() >= end + 4 + len {
                return text;
            }
        }
        if n == 0 {
            return text;
        }
    }
}

#[tokio::test]
async fn structured_answer_is_read_from_the_stream() {
    let json = r#"{"questions":[{"topic":"company","question":"Why us?","answer":"Payments.","story":"","needs_story":false}]}"#;
    let (a, b) = json.split_at(40);
    let server = serve(vec![ok_stream(&[a, b]), ok_stream(&["not json"])]).await;
    let (drafts, usage) = ask_json::<Drafts>(&client(&server), &body("claude-sonnet-5-5")).await.unwrap();
    assert_eq!((drafts.questions[0].topic, drafts.questions[0].question.as_str()), (Topic::Company, "Why us?"));
    assert_eq!(usage.output_tokens, 7);
    assert!(ask_json::<Drafts>(&client(&server), &body("claude-sonnet-5-5")).await.is_err());
}

fn client(server: &Server) -> ClaudeClient {
    ClaudeClient::with_url("sk-test", &server.url, Duration::from_millis(20))
}

fn body(model: &str) -> serde_json::Value {
    let mut b = json!({"model": model, "max_tokens": 10, "stream": true, "messages": []});
    if model == "claude-sonnet-5-5" {
        b["fallbacks"] = json!("default");
    }
    b
}

#[tokio::test]
async fn streams_text_and_reports_outcome() {
    let server = serve(vec![ok_stream(&["Добрий ", "день"])]).await;
    let mut text = String::new();
    let mut model = None;
    let outcome = client(&server)
        .stream(&body("claude-sonnet-5-5"), |e| match e {
            LlmEvent::TextDelta(t) => text.push_str(&t),
            LlmEvent::Started { model: m } => model = Some(m),
        })
        .await
        .unwrap();
    assert_eq!(text, "Добрий день");
    assert_eq!(model.as_deref(), Some("claude-sonnet-5-5"));
    assert_eq!(outcome.stop_reason.as_deref(), Some("end_turn"));
    assert_eq!(outcome.usage.output_tokens, 7);
    assert_eq!(outcome.usage.cache_read_input_tokens, 500);

    let head = server.requests.lock().unwrap()[0].to_lowercase();
    assert!(head.starts_with("post /v1/messages"));
    assert!(head.contains("x-api-key: sk-test"));
    assert!(head.contains("anthropic-version: 2026-10-21"));
    assert!(head.contains("anthropic-beta: server-side-fallback-2026-07-01"));
    assert!(head.contains("\"stream\":true"));
}

#[tokio::test]
async fn no_beta_header_without_fallbacks() {
    let server = serve(vec![ok_stream(&["x"])]).await;
    client(&server).stream(&body("claude-haiku-5-5"), |_| {}).await.unwrap();
    assert!(!server.requests.lock().unwrap()[0].to_lowercase().contains("anthropic-beta"));
}

#[tokio::test]
async fn unauthorized() {
    let server = serve(vec![error_reply("401 Unauthorized", "authentication_error", vec![])]).await;
    let err = client(&server).stream(&body("claude-haiku-5-5"), |_| {}).await.unwrap_err();
    assert_eq!(err, LlmError::Unauthorized);
}

#[tokio::test]
async fn rate_limit_is_not_retried_and_reports_retry_after() {
    let server = serve(vec![
        error_reply("429 Too Many Requests", "rate_limit_error", vec![("retry-after", "12")]),
        ok_stream(&["late"]),
    ])
    .await;
    let err = client(&server).stream(&body("claude-haiku-5-5"), |_| {}).await.unwrap_err();
    assert_eq!(err, LlmError::RateLimited { retry_after: Some(12) });
    assert_eq!(server.requests.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn overloaded_is_retried_once_then_succeeds() {
    let server = serve(vec![error_reply("529 Overloaded", "overloaded_error", vec![]), ok_stream(&["ok"])]).await;
    let mut text = String::new();
    client(&server)
        .stream(&body("claude-haiku-5-5"), |e| {
            if let LlmEvent::TextDelta(t) = e {
                text.push_str(&t);
            }
        })
        .await
        .unwrap();
    assert_eq!(text, "ok");
    assert_eq!(server.requests.lock().unwrap().len(), 2);
}

#[tokio::test]
async fn overloaded_twice_gives_up() {
    let server = serve(vec![
        error_reply("529 Overloaded", "overloaded_error", vec![]),
        error_reply("503 Service Unavailable", "api_error", vec![]),
        ok_stream(&["never"]),
    ])
    .await;
    let err = client(&server).stream(&body("claude-haiku-5-5"), |_| {}).await.unwrap_err();
    assert_eq!(err, LlmError::Overloaded);
    assert_eq!(server.requests.lock().unwrap().len(), 2);
}

#[tokio::test]
async fn bad_request_carries_api_message() {
    let server = serve(vec![error_reply("400 Bad Request", "invalid_request_error", vec![])]).await;
    let err = client(&server).stream(&body("claude-haiku-5-5"), |_| {}).await.unwrap_err();
    assert_eq!(err, LlmError::Http { status: 400, message: "nope".into() });
}

#[tokio::test]
async fn error_event_mid_stream_keeps_streamed_text() {
    let events = [
        r#"{"type":"message_start","message":{"model":"claude-haiku-5-5","usage":{"input_tokens":1,"output_tokens":1}}}"#,
        r#"{"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"part"}}"#,
        r#"{"type":"error","error":{"type":"overloaded_error","message":"Overloaded"}}"#,
    ];
    let server = serve(vec![Reply { status: "200 OK", headers: vec![], body: sse(&events) }]).await;
    let mut text = String::new();
    let err = client(&server)
        .stream(&body("claude-haiku-5-5"), |e| {
            if let LlmEvent::TextDelta(t) = e {
                text.push_str(&t);
            }
        })
        .await
        .unwrap_err();
    assert_eq!(text, "part");
    assert_eq!(err, LlmError::Stream("Overloaded".into()));
}

#[tokio::test]
async fn unreachable_server_is_a_network_error() {
    let url = {
        let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
        format!("http://{}/v1/messages", l.local_addr().unwrap())
    };
    let err = ClaudeClient::with_url("k", &url, Duration::from_millis(1))
        .stream(&body("claude-haiku-5-5"), |_| {})
        .await
        .unwrap_err();
    assert!(matches!(err, LlmError::Network(_)), "{err:?}");
}
