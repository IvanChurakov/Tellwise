//! Streaming client for the Anthropic Messages API (raw HTTPS + SSE; no official Rust SDK).

use std::time::Duration;

use futures_util::StreamExt;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::{prompt::FALLBACK_BETA, sse::SseParser};

pub const API_URL: &str = "https://api.anthropic.com/v1/messages";
pub const API_VERSION: &str = "2026-10-21";
/// One retry for overloaded/5xx responses before any text streamed.
const RETRY_DELAY: Duration = Duration::from_secs(1);

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Usage {
    pub input_tokens: u64,
    pub output_tokens: u64,
    pub cache_read_input_tokens: u64,
    pub cache_creation_input_tokens: u64,
}

#[derive(Debug, Clone, PartialEq)]
pub enum LlmEvent {
    /// The model serving the stream (may be a fallback model).
    Started { model: String },
    TextDelta(String),
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct StreamOutcome {
    pub stop_reason: Option<String>,
    pub usage: Usage,
}

#[derive(Debug, Clone, PartialEq)]
pub enum LlmError {
    Unauthorized,
    RateLimited { retry_after: Option<u64> },
    /// The day's requests (`until_ms`: when they start anew) or the money ran out.
    Quota { until_ms: Option<u64> },
    Overloaded,
    Http { status: u16, message: String },
    Network(String),
    Stream(String),
}

impl LlmError {
    /// For the user; `service`: the company that answered.
    pub fn describe(&self, service: &str) -> String {
        use crate::i18n::tf;
        match self {
            Self::Unauthorized => tf("claude.err_unauthorized", &[("service", &service)]),
            Self::RateLimited { retry_after: Some(s) } => tf("claude.err_rate_limited_retry", &[("service", &service), ("s", s)]),
            Self::RateLimited { retry_after: None } => tf("claude.err_rate_limited", &[("service", &service)]),
            Self::Quota { .. } => tf("claude.err_quota", &[("service", &service)]),
            Self::Overloaded => tf("claude.err_overloaded", &[("service", &service)]),
            Self::Http { status, message } => tf("claude.err_api", &[("service", &service), ("status", status), ("message", message)]),
            Self::Network(e) => tf("claude.err_network", &[("service", &service), ("e", e)]),
            Self::Stream(e) => tf("claude.err_stream", &[("e", e)]),
        }
    }
}

impl std::fmt::Display for LlmError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.describe("API"))
    }
}

impl std::error::Error for LlmError {}

/// What one SSE payload means for the stream.
#[derive(Debug, Clone, PartialEq)]
pub enum Parsed {
    Event(LlmEvent),
    Start { model: String, usage: Usage },
    Delta { stop_reason: Option<String>, output_tokens: Option<u64> },
    Stop,
    Ignore,
}

pub fn parse_event(data: &str) -> Result<Parsed, LlmError> {
    let v: Value = serde_json::from_str(data).map_err(|e| LlmError::Stream(format!("bad event: {e}")))?;
    let u64_at = |v: &Value, k: &str| v.get(k).and_then(Value::as_u64).unwrap_or(0);
    Ok(match v["type"].as_str().unwrap_or_default() {
        "message_start" => {
            let m = &v["message"];
            let u = &m["usage"];
            Parsed::Start {
                model: m["model"].as_str().unwrap_or_default().to_owned(),
                usage: Usage {
                    input_tokens: u64_at(u, "input_tokens"),
                    output_tokens: u64_at(u, "output_tokens"),
                    cache_read_input_tokens: u64_at(u, "cache_read_input_tokens"),
                    cache_creation_input_tokens: u64_at(u, "cache_creation_input_tokens"),
                },
            }
        }
        "content_block_delta" if v["delta"]["type"] == "text_delta" => Parsed::Event(
            LlmEvent::TextDelta(v["delta"]["text"].as_str().unwrap_or_default().to_owned()),
        ),
        "message_delta" => Parsed::Delta {
            stop_reason: v["delta"]["stop_reason"].as_str().map(str::to_owned),
            output_tokens: v["usage"]["output_tokens"].as_u64(),
        },
        "message_stop" => Parsed::Stop,
        "error" => {
            let msg = v["error"]["message"].as_str().unwrap_or("unknown error");
            return Err(LlmError::Stream(msg.to_owned()));
        }
        // ping, content_block_start/stop (text, thinking, fallback switch points), thinking
        // deltas: nothing to show.
        _ => Parsed::Ignore,
    })
}

pub struct ClaudeClient {
    http: reqwest::Client,
    url: String,
    api_key: String,
    retry_delay: Duration,
}

impl ClaudeClient {
    pub fn new(api_key: impl Into<String>) -> Self {
        Self::with_url(api_key, API_URL, RETRY_DELAY)
    }

    pub(crate) fn with_url(api_key: impl Into<String>, url: &str, retry_delay: Duration) -> Self {
        let http = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(10))
            .build()
            .expect("TLS backend available");
        Self { http, url: url.into(), api_key: api_key.into(), retry_delay }
    }

    /// Sends a streaming request; `on_event` receives text as it arrives. Cancel by dropping
    /// (aborting) the future.
    pub async fn stream(
        &self,
        body: &Value,
        mut on_event: impl FnMut(LlmEvent),
    ) -> Result<StreamOutcome, LlmError> {
        let mut attempt = 0;
        let response = loop {
            attempt += 1;
            match self.send(body).await {
                Err(LlmError::Overloaded) if attempt == 1 => tokio::time::sleep(self.retry_delay).await,
                other => break other?,
            }
        };

        let mut outcome = StreamOutcome::default();
        let mut parser = SseParser::default();
        let mut bytes = response.bytes_stream();
        while let Some(chunk) = bytes.next().await {
            let chunk = chunk.map_err(|e| LlmError::Stream(e.to_string()))?;
            for data in parser.push(&chunk) {
                match parse_event(&data)? {
                    Parsed::Start { model, usage } => {
                        outcome.usage = usage;
                        on_event(LlmEvent::Started { model });
                    }
                    Parsed::Event(e) => on_event(e),
                    Parsed::Delta { stop_reason, output_tokens } => {
                        if stop_reason.is_some() {
                            outcome.stop_reason = stop_reason;
                        }
                        if let Some(n) = output_tokens {
                            outcome.usage.output_tokens = n;
                        }
                    }
                    Parsed::Stop => return Ok(outcome),
                    Parsed::Ignore => {}
                }
            }
        }
        // The connection ended without message_stop.
        if outcome.stop_reason.is_some() {
            Ok(outcome)
        } else {
            Err(LlmError::Stream(crate::i18n::t("claude.err_closed")))
        }
    }

    async fn send(&self, body: &Value) -> Result<reqwest::Response, LlmError> {
        let mut request = self
            .http
            .post(&self.url)
            .header("x-api-key", &self.api_key)
            .header("anthropic-version", API_VERSION)
            .header("content-type", "application/json")
            .json(body);
        if body.get("fallbacks").is_some() {
            request = request.header("anthropic-beta", FALLBACK_BETA);
        }
        let response = request.send().await.map_err(|e| LlmError::Network(e.to_string()))?;
        let status = response.status();
        if status.is_success() {
            return Ok(response);
        }
        let retry_after = response
            .headers()
            .get("retry-after")
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.trim().parse::<u64>().ok());
        let text = response.text().await.unwrap_or_default();
        let detail = serde_json::from_str::<ErrorBody>(&text).ok().map(|b| b.error);
        Err(match status.as_u16() {
            401 | 403 => LlmError::Unauthorized,
            // Prepaid money ran out: told as a bad request.
            400 if text.contains("credit balance") => LlmError::Quota { until_ms: None },
            402 => LlmError::Quota { until_ms: None },
            429 => LlmError::RateLimited { retry_after },
            529 => LlmError::Overloaded,
            s if s >= 500 => LlmError::Overloaded,
            s => LlmError::Http {
                status: s,
                message: detail
                    .map(|d| if d.message.is_empty() { d.kind } else { d.message })
                    .unwrap_or_else(|| text.chars().take(300).collect()),
            },
        })
    }
}

#[derive(Deserialize)]
struct ErrorBody {
    error: ErrorDetail,
}

#[derive(Deserialize)]
struct ErrorDetail {
    #[serde(rename = "type", default)]
    kind: String,
    #[serde(default)]
    message: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_text_delta() {
        let d = r#"{"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"Привіт"}}"#;
        assert_eq!(parse_event(d).unwrap(), Parsed::Event(LlmEvent::TextDelta("Привіт".into())));
    }

    #[test]
    fn thinking_and_other_deltas_are_ignored() {
        let d = r#"{"type":"content_block_delta","index":0,"delta":{"type":"thinking_delta","thinking":"..."}}"#;
        assert_eq!(parse_event(d).unwrap(), Parsed::Ignore);
        assert_eq!(parse_event(r#"{"type":"ping"}"#).unwrap(), Parsed::Ignore);
        let start = r#"{"type":"content_block_start","index":1,"content_block":{"type":"fallback","from":{"model":"a"},"to":{"model":"b"}}}"#;
        assert_eq!(parse_event(start).unwrap(), Parsed::Ignore);
    }

    #[test]
    fn parses_message_start_model_and_usage() {
        let d = r#"{"type":"message_start","message":{"id":"m","model":"claude-sonnet-5-5","usage":{"input_tokens":12,"cache_read_input_tokens":900,"cache_creation_input_tokens":0,"output_tokens":1}}}"#;
        assert_eq!(
            parse_event(d).unwrap(),
            Parsed::Start {
                model: "claude-sonnet-5-5".into(),
                usage: Usage { input_tokens: 12, output_tokens: 1, cache_read_input_tokens: 900, cache_creation_input_tokens: 0 },
            }
        );
    }

    #[test]
    fn parses_message_delta_and_stop() {
        let d = r#"{"type":"message_delta","delta":{"stop_reason":"end_turn"},"usage":{"output_tokens":42}}"#;
        assert_eq!(
            parse_event(d).unwrap(),
            Parsed::Delta { stop_reason: Some("end_turn".into()), output_tokens: Some(42) }
        );
        assert_eq!(parse_event(r#"{"type":"message_stop"}"#).unwrap(), Parsed::Stop);
    }

    #[test]
    fn error_event_is_an_error() {
        let d = r#"{"type":"error","error":{"type":"overloaded_error","message":"Overloaded"}}"#;
        assert_eq!(parse_event(d), Err(LlmError::Stream("Overloaded".into())));
    }

    #[test]
    fn rate_limit_message_mentions_retry_after() {
        assert!(LlmError::RateLimited { retry_after: Some(12) }.to_string().contains("12 с"));
        assert!(!LlmError::RateLimited { retry_after: None }.to_string().contains(" с"));
    }
}
