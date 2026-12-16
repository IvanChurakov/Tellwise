//! One request, several models in order: when one fails, the next takes over, even in the middle
//! of an answer. It is shown what was already on the screen, because the user may have begun to
//! say it.

use serde_json::{Value, json};

use super::{
    claude::{ClaudeClient, LlmError, LlmEvent, StreamOutcome},
    gemini::GeminiClient,
    models::{Effort, Model, Provider},
    prompt::supports_fallback,
};
use crate::i18n;

pub enum Client {
    Claude(ClaudeClient),
    Gemini(GeminiClient),
}

impl Client {
    pub fn new(provider: Provider, api_key: String) -> Self {
        match provider {
            Provider::Anthropic => Client::Claude(ClaudeClient::new(api_key)),
            Provider::Google => Client::Gemini(GeminiClient::new(api_key)),
        }
    }

    async fn stream(&self, body: &Value, on_event: impl FnMut(LlmEvent)) -> Result<StreamOutcome, LlmError> {
        match self {
            Client::Claude(c) => c.stream(body, on_event).await,
            Client::Gemini(c) => c.stream(body, on_event).await,
        }
    }
}

pub struct Candidate {
    pub model: &'static Model,
    pub effort: Effort,
    pub client: Client,
}

#[derive(Debug, PartialEq)]
pub enum RelayEvent<'a> {
    Text(String),
    /// `from` failed and `to` starts over: what was received so far no longer counts.
    Switched { from: &'static Model, to: &'static Model, error: &'a LlmError, had_text: bool },
}

#[derive(Debug, PartialEq)]
pub struct Relayed {
    pub outcome: StreamOutcome,
    pub model: &'static Model,
}

/// The last model's error, when all failed.
#[derive(Debug, PartialEq)]
pub struct RelayError {
    pub error: LlmError,
    pub model: &'static Model,
}

impl std::fmt::Display for RelayError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.error.describe(self.model.provider.name()))
    }
}

/// `body` for this model and its depth, with the beginning another one wrote.
fn for_model(body: &Value, model: &Model, effort: Effort, begun: &str) -> Value {
    let effort = model.at_most(effort);
    let mut body = body.clone();
    body["model"] = json!(model.id);
    body["output_config"]["effort"] = json!(effort.name());
    // The limit in the request is for the text alone.
    body["max_tokens"] = json!(body["max_tokens"].as_u64().unwrap_or(1024) + effort.room());
    if let Some(o) = body.as_object_mut() {
        if supports_fallback(model.id) {
            o.insert("fallbacks".into(), json!("default"));
        } else {
            o.remove("fallbacks");
        }
    }
    if !begun.trim().is_empty() {
        let note = i18n::tf("prompt.take_over", &[("me", &i18n::t("speaker.me")), ("begun", &begun.trim())]);
        let last = body["messages"].as_array_mut().and_then(|m| m.last_mut());
        match last.map(|m| &mut m["content"]) {
            Some(Value::Array(blocks)) => blocks.push(json!({ "type": "text", "text": note })),
            Some(Value::String(text)) => text.push_str(&format!("\n\n{note}")),
            _ => {}
        }
    }
    body
}

/// Asks the candidates in turn. `keep_start`: show the next model what was already written.
/// `on_fail` learns about every failure (to rest that model for a while).
pub async fn relay(
    candidates: &[Candidate],
    body: &Value,
    keep_start: bool,
    mut on_fail: impl FnMut(&'static Model, &LlmError),
    mut on_event: impl FnMut(RelayEvent),
) -> Result<Relayed, Option<RelayError>> {
    let mut begun = String::new();
    let mut last: Option<RelayError> = None;
    // Whose key was refused or ran out of money: the other models behind it would fail too.
    let mut dead: Vec<Provider> = Vec::new();
    for c in candidates {
        if dead.contains(&c.model.provider) {
            continue;
        }
        if let Some(failed) = &last {
            on_event(RelayEvent::Switched { from: failed.model, to: c.model, error: &failed.error, had_text: !begun.is_empty() });
        }
        let request = for_model(body, c.model, c.effort, if keep_start { &begun } else { "" });
        let mut text = String::new();
        let result = c
            .client
            .stream(&request, |e| {
                if let LlmEvent::TextDelta(t) = e {
                    text.push_str(&t);
                    on_event(RelayEvent::Text(t));
                }
            })
            .await;
        match result {
            Ok(outcome) => return Ok(Relayed { outcome, model: c.model }),
            Err(error) => {
                log::warn!("{} failed: {error}", c.model.id);
                on_fail(c.model, &error);
                if matches!(error, LlmError::Unauthorized | LlmError::Quota { until_ms: None }) {
                    dead.push(c.model.provider);
                }
                // Two failures in a row: the longer beginning is the one the user could read.
                if text.len() > begun.len() {
                    begun = text;
                }
                last = Some(RelayError { error, model: c.model });
            }
        }
    }
    Err(last)
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;
    use crate::llm::{
        fake_server::{Reply, Server, serve, sse},
        models::find,
    };

    fn claude(server: &Server) -> Candidate {
        let client = ClaudeClient::with_url("k", &server.url, Duration::from_millis(1));
        Candidate { model: find("claude-sonnet-5-5").unwrap(), effort: Effort::Low, client: Client::Claude(client) }
    }

    fn gemini(server: &Server) -> Candidate {
        let client = GeminiClient::with_url("g-key", &server.url, Duration::from_millis(1));
        Candidate { model: find("gemini-4-hydrogen").unwrap(), effort: Effort::Low, client: Client::Gemini(client) }
    }

    fn body() -> Value {
        json!({ "model": "", "max_tokens": 100, "stream": true, "messages": [{ "role": "user", "content": [{ "type": "text", "text": "Q?" }] }] })
    }

    fn gemini_stream(texts: &[&str], finished: bool) -> Reply {
        let mut events: Vec<String> =
            texts.iter().map(|t| json!({ "candidates": [{ "content": { "parts": [{ "text": t }] } }] }).to_string()).collect();
        if finished {
            events.push(json!({ "candidates": [{ "finishReason": "STOP" }], "usageMetadata": { "promptTokenCount": 9, "candidatesTokenCount": 3 } }).to_string());
        }
        Reply { status: "200 OK", headers: vec![], body: sse(&events.iter().map(String::as_str).collect::<Vec<_>>()) }
    }

    fn claude_stream(text: &str) -> Reply {
        Reply {
            status: "200 OK",
            headers: vec![],
            body: sse(&[
                r#"{"type":"message_start","message":{"model":"m","usage":{"input_tokens":1,"output_tokens":1}}}"#,
                &json!({ "type": "content_block_delta", "delta": { "type": "text_delta", "text": text } }).to_string(),
                r#"{"type":"message_delta","delta":{"stop_reason":"end_turn"},"usage":{"output_tokens":7}}"#,
                r#"{"type":"message_stop"}"#,
            ]),
        }
    }

    #[derive(Default)]
    struct Screen {
        text: String,
        switches: Vec<(String, String, bool)>,
        failed: Vec<String>,
    }

    async fn run(candidates: &[Candidate], keep: bool) -> (Result<Relayed, Option<RelayError>>, Screen) {
        let mut s = Screen::default();
        let failed = std::cell::RefCell::new(Vec::new());
        let result = relay(
            candidates,
            &body(),
            keep,
            |m, _| failed.borrow_mut().push(m.id.to_owned()),
            |e| match e {
                RelayEvent::Text(t) => s.text.push_str(&t),
                RelayEvent::Switched { from, to, had_text, .. } => {
                    s.text.clear();
                    s.switches.push((from.id.into(), to.id.into(), had_text));
                }
            },
        )
        .await;
        s.failed = failed.into_inner();
        (result, s)
    }

    #[tokio::test]
    async fn the_first_model_answers_when_it_can() {
        let (g, c) = (serve(vec![gemini_stream(&["При", "віт"], true)]).await, serve(vec![]).await);
        let (result, screen) = run(&[gemini(&g), claude(&c)], true).await;
        let done = result.unwrap();
        assert_eq!((done.model.id, done.outcome.usage.output_tokens, screen.text.as_str()), ("gemini-4-hydrogen", 3, "Привіт"));
        assert!(screen.switches.is_empty() && c.requests.lock().unwrap().is_empty());
        let request = g.requests.lock().unwrap()[0].clone();
        assert!(request.starts_with("POST /v1/messages/gemini-4-hydrogen:streamGenerateContent?alt=sse "), "{request}");
        assert!(request.to_lowercase().contains("x-goog-api-key: g-key"));
        assert!(!request.lines().next().unwrap().contains("g-key"), "the key stays out of the address");
    }

    #[tokio::test]
    async fn the_next_model_rewrites_an_answer_that_broke_off() {
        let (g, c) = (serve(vec![gemini_stream(&["Спершу я б"], false)]).await, serve(vec![claude_stream("Спершу я б подивився")]).await);
        let (result, screen) = run(&[gemini(&g), claude(&c)], true).await;
        assert_eq!(result.unwrap().model.id, "claude-sonnet-5-5");
        assert_eq!(screen.text, "Спершу я б подивився", "nothing of the first attempt is left");
        assert_eq!(screen.switches, [("gemini-4-hydrogen".into(), "claude-sonnet-5-5".into(), true)]);
        assert_eq!(screen.failed, ["gemini-4-hydrogen"]);
        let request = c.requests.lock().unwrap()[0].clone();
        assert!(request.contains("Спершу я б") && request.contains("<begun>") && request.contains("claude-sonnet-5-5") && request.contains("fallbacks"));
    }

    #[tokio::test]
    async fn a_limit_hands_over_before_anything_is_shown() {
        let limit = Reply { status: "429 Too Many Requests", headers: vec![], body: "{}".into() };
        let (g, c) = (serve(vec![limit]).await, serve(vec![claude_stream("ok")]).await);
        let (result, screen) = run(&[gemini(&g), claude(&c)], true).await;
        assert!(result.is_ok());
        assert!(!screen.switches[0].2);
        assert!(!c.requests.lock().unwrap()[0].contains("<begun>"));
    }

    #[tokio::test]
    async fn a_refused_key_is_not_tried_again_with_another_model() {
        let refused = Reply { status: "403 Forbidden", headers: vec![], body: "{}".into() };
        let (g, c) = (serve(vec![refused.clone(), refused]).await, serve(vec![claude_stream("ok")]).await);
        let lite = Candidate { model: find("gemini-3.5-flash-lite").unwrap(), ..gemini(&g) };
        let (result, screen) = run(&[gemini(&g), lite, claude(&c)], true).await;
        assert!(result.is_ok());
        assert_eq!(screen.switches, [("gemini-4-hydrogen".into(), "claude-sonnet-5-5".into(), false)]);
        assert_eq!(g.requests.lock().unwrap().len(), 1);
    }

    #[tokio::test]
    async fn when_all_fail_the_last_error_is_told() {
        let bad = |status| Reply { status, headers: vec![], body: "{}".into() };
        let (g, c) = (serve(vec![bad("403 Forbidden")]).await, serve(vec![bad("401 Unauthorized")]).await);
        let (result, screen) = run(&[gemini(&g), claude(&c)], true).await;
        let e = result.unwrap_err().unwrap();
        assert_eq!((e.model.id, &e.error), ("claude-sonnet-5-5", &LlmError::Unauthorized));
        assert!(e.to_string().contains("Anthropic"));
        assert_eq!(screen.failed.len(), 2);
        assert_eq!(run(&[], true).await.0, Err(None));
    }

    #[test]
    fn each_model_thinks_as_deep_as_it_was_told_and_has_room_for_it() {
        let of = |id: &str, e| {
            let mut asked = body();
            asked["output_config"] = json!({ "format": "kept" });
            let r = for_model(&asked, find(id).unwrap(), e, "");
            assert_eq!(r["output_config"]["format"], "kept");
            (r["output_config"]["effort"].as_str().unwrap().to_owned(), r["max_tokens"].as_u64().unwrap())
        };
        assert_eq!(of("claude-opus-5-5", Effort::Low), ("low".into(), 100 + 4_096));
        assert_eq!(of("claude-opus-5-5", Effort::XHigh), ("xhigh".into(), 100 + 32_768));
        assert_eq!(of("gemini-3.8-flash", Effort::XHigh), ("high".into(), 100 + 16_384), "as deep as it can");
    }

    #[test]
    fn only_models_that_support_them_get_fallbacks() {
        let of = |id: &str| for_model(&body(), find(id).unwrap(), Effort::Low, "").get("fallbacks").is_some();
        assert!(of("claude-sonnet-5-5") && !of("claude-haiku-5-5") && !of("gemini-4-hydrogen"));
    }
}
