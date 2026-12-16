//! Streaming client for Google's Gemini API (`streamGenerateContent`, raw HTTPS + SSE). It takes
//! the same request the Claude client does and translates it, so the rest of the app builds one
//! kind of request.

use std::time::Duration;

use chrono::{Datelike, Days, NaiveDate, TimeZone, Utc, Weekday};
use futures_util::StreamExt;
use serde_json::{Value, json};

use super::{
    claude::{LlmError, LlmEvent, StreamOutcome, Usage},
    sse::SseParser,
};

pub const API_URL: &str = "https://generativelanguage.googleapis.com/v1beta/models";
/// One retry for overloaded/5xx responses before any text streamed.
const RETRY_DELAY: Duration = Duration::from_secs(1);

fn part(block: &Value) -> Option<Value> {
    let source = &block["source"];
    match block["type"].as_str()? {
        "text" => Some(json!({ "text": block["text"] })),
        "image" | "document" => Some(json!({ "inlineData": { "mimeType": source["media_type"], "data": source["data"] } })),
        _ => None,
    }
}

/// Text blocks of a Claude request: a plain string or a list.
fn parts(content: &Value) -> Vec<Value> {
    match content {
        Value::String(text) => vec![json!({ "text": text })],
        Value::Array(blocks) => blocks.iter().filter_map(part).collect(),
        _ => Vec::new(),
    }
}

/// The Gemini request for a Claude one.
pub fn translate(body: &Value) -> Value {
    let contents: Vec<Value> = body["messages"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|m| {
            let role = if m["role"] == "assistant" { "model" } else { "user" };
            json!({ "role": role, "parts": parts(&m["content"]) })
        })
        .collect();
    let effort = body["output_config"]["effort"].as_str().unwrap_or("medium");
    // Only Flash-Lite can think this little; elsewhere the level is refused.
    let level = match effort {
        "low" if body["model"].as_str().is_some_and(|m| m.ends_with("flash-lite")) => "MINIMAL",
        "low" => "LOW",
        "medium" => "MEDIUM",
        "xhigh" => "XHIGH",
        _ => "HIGH",
    };
    let mut config = json!({
        "maxOutputTokens": body["max_tokens"].as_u64().unwrap_or(1024),
        "thinkingConfig": { "thinkingLevel": level },
    });
    if let Some(schema) = body["output_config"]["format"].get("schema") {
        config["responseMimeType"] = json!("application/json");
        config["responseJsonSchema"] = schema.clone();
    }
    let mut out = json!({ "contents": contents, "generationConfig": config });
    let system = parts(&body["system"]);
    if !system.is_empty() {
        out["systemInstruction"] = json!({ "parts": system });
    }
    out
}

/// When the daily quotas start anew: midnight in California.
pub fn quota_reset_ms(now_ms: u64) -> u64 {
    let Some(now) = Utc.timestamp_millis_opt(now_ms as i64).single() else { return now_ms };
    let offset = |day: NaiveDate| if summer_time(day) { 7 } else { 8 };
    let today = (now - chrono::TimeDelta::hours(offset(now.date_naive()))).date_naive();
    let tomorrow = today.checked_add_days(Days::new(1)).unwrap_or(today);
    let midnight = tomorrow.and_hms_opt(0, 0, 0).unwrap_or_default().and_utc();
    (midnight + chrono::TimeDelta::hours(offset(tomorrow))).timestamp_millis() as u64
}

/// US summer time: from the second Sunday of March to the first Sunday of November.
fn summer_time(day: NaiveDate) -> bool {
    let sunday = |month, nth| NaiveDate::from_weekday_of_month_opt(day.year(), month, Weekday::Sun, nth).unwrap_or(day);
    day >= sunday(3, 2) && day < sunday(11, 1)
}

/// What an error response means. Google answers `400` for a bad key and explains a `429` in the
/// details: which quota ended and when to try again.
pub fn classify(status: u16, text: &str, now_ms: u64) -> LlmError {
    let body: Value = serde_json::from_str(text).unwrap_or_default();
    // A stream wraps the same object in a list.
    let error = if body.is_array() { &body[0]["error"] } else { &body["error"] };
    let details = error["details"].as_array().cloned().unwrap_or_default();
    let message = error["message"].as_str().unwrap_or_default();
    let bad_key = details.iter().any(|d| d["reason"] == "API_KEY_INVALID");
    match status {
        400 if bad_key => LlmError::Unauthorized,
        401 | 403 => LlmError::Unauthorized,
        402 => LlmError::Quota { until_ms: None },
        429 => {
            let daily = details
                .iter()
                .flat_map(|d| d["violations"].as_array().cloned().unwrap_or_default())
                .any(|v| v["quotaId"].as_str().is_some_and(|q| q.contains("PerDay")));
            if daily {
                return LlmError::Quota { until_ms: Some(quota_reset_ms(now_ms)) };
            }
            let retry_after = details
                .iter()
                .find_map(|d| d["retryDelay"].as_str())
                .and_then(|s| s.trim_end_matches('s').parse::<f64>().ok())
                .map(|s| s.ceil() as u64);
            LlmError::RateLimited { retry_after }
        }
        s if s >= 500 => LlmError::Overloaded,
        s => {
            let message = if message.is_empty() { text.chars().take(300).collect() } else { message.to_owned() };
            LlmError::Http { status: s, message }
        }
    }
}

#[derive(Debug, Default, PartialEq)]
pub struct Chunk {
    pub text: String,
    pub stop_reason: Option<String>,
    pub usage: Option<Usage>,
}

/// One SSE payload. Stop reasons are named as Claude names them.
pub fn parse_chunk(data: &str, now_ms: u64) -> Result<Chunk, LlmError> {
    let v: Value = serde_json::from_str(data).map_err(|e| LlmError::Stream(format!("bad event: {e}")))?;
    if v.get("error").is_some() {
        let code = v["error"]["code"].as_u64().unwrap_or(500) as u16;
        return Err(classify(code, data, now_ms));
    }
    let candidate = &v["candidates"][0];
    let text = candidate["content"]["parts"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|p| p["thought"] != true)
        .filter_map(|p| p["text"].as_str())
        .collect();
    let blocked = v["promptFeedback"]["blockReason"].as_str().is_some();
    let stop_reason = match candidate["finishReason"].as_str() {
        _ if blocked => Some("refusal"),
        None | Some("FINISH_REASON_UNSPECIFIED") => None,
        Some("STOP") => Some("end_turn"),
        Some("MAX_TOKENS") => Some("max_tokens"),
        Some("SAFETY" | "PROHIBITED_CONTENT" | "BLOCKLIST" | "SPII" | "RECITATION") => Some("refusal"),
        Some(other) => return Err(LlmError::Stream(other.to_owned())),
    };
    let usage = v.get("usageMetadata").map(|u| {
        let n = |k: &str| u[k].as_u64().unwrap_or(0);
        let cached = n("cachedContentTokenCount");
        Usage {
            input_tokens: n("promptTokenCount").saturating_sub(cached),
            output_tokens: n("candidatesTokenCount") + n("thoughtsTokenCount"),
            cache_read_input_tokens: cached,
            cache_creation_input_tokens: 0,
        }
    });
    Ok(Chunk { text, stop_reason: stop_reason.map(str::to_owned), usage })
}

pub struct GeminiClient {
    http: reqwest::Client,
    url: String,
    api_key: String,
    retry_delay: Duration,
}

impl GeminiClient {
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

    /// Like `ClaudeClient::stream`, with the same kind of `body`.
    pub async fn stream(&self, body: &Value, mut on_event: impl FnMut(LlmEvent)) -> Result<StreamOutcome, LlmError> {
        let now = crate::transcript::now_ms;
        let model = body["model"].as_str().unwrap_or_default();
        let request = translate(body);
        let mut attempt = 0;
        let response = loop {
            attempt += 1;
            match self.send(model, &request).await {
                Err(LlmError::Overloaded) if attempt == 1 => tokio::time::sleep(self.retry_delay).await,
                other => break other?,
            }
        };
        on_event(LlmEvent::Started { model: model.to_owned() });

        let mut outcome = StreamOutcome::default();
        let mut parser = SseParser::default();
        let mut bytes = response.bytes_stream();
        while let Some(chunk) = bytes.next().await {
            let chunk = chunk.map_err(|e| LlmError::Stream(e.to_string()))?;
            for data in parser.push(&chunk) {
                let c = parse_chunk(&data, now())?;
                if !c.text.is_empty() {
                    on_event(LlmEvent::TextDelta(c.text));
                }
                // Every chunk carries the totals so far.
                if let Some(usage) = c.usage {
                    outcome.usage = usage;
                }
                if c.stop_reason.is_some() {
                    outcome.stop_reason = c.stop_reason;
                }
            }
        }
        if outcome.stop_reason.is_some() { Ok(outcome) } else { Err(LlmError::Stream(crate::i18n::t("claude.err_closed"))) }
    }

    async fn send(&self, model: &str, request: &Value) -> Result<reqwest::Response, LlmError> {
        let response = self
            .http
            .post(format!("{}/{model}:streamGenerateContent?alt=sse", self.url))
            // In a header, never in the address: addresses end up in logs.
            .header("x-goog-api-key", &self.api_key)
            .json(request)
            .send()
            .await
            .map_err(|e| LlmError::Network(e.without_url().to_string()))?;
        let status = response.status();
        if status.is_success() {
            return Ok(response);
        }
        let text = response.text().await.unwrap_or_default();
        Err(classify(status.as_u16(), &text, crate::transcript::now_ms()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(s: &str) -> u64 {
        chrono::DateTime::parse_from_rfc3339(s).unwrap().timestamp_millis() as u64
    }

    #[test]
    fn a_claude_request_becomes_a_gemini_one() {
        let body = json!({
            "model": "gemini-4-hydrogen", "max_tokens": 1000, "stream": true, "fallbacks": "default",
            "output_config": { "effort": "low", "format": { "type": "json_schema", "schema": { "type": "object" } } },
            "system": [{ "type": "text", "text": "rules", "cache_control": { "type": "ephemeral" } }],
            "messages": [{ "role": "user", "content": [
                { "type": "document", "source": { "type": "base64", "media_type": "application/pdf", "data": "UERG" }, "title": "cv.pdf" },
                { "type": "image", "source": { "type": "base64", "media_type": "image/jpeg", "data": "SlBH" } },
                { "type": "text", "text": "question", "cache_control": { "type": "ephemeral" } },
            ] }],
        });
        assert_eq!(
            translate(&body),
            json!({
                "systemInstruction": { "parts": [{ "text": "rules" }] },
                "contents": [{ "role": "user", "parts": [
                    { "inlineData": { "mimeType": "application/pdf", "data": "UERG" } },
                    { "inlineData": { "mimeType": "image/jpeg", "data": "SlBH" } },
                    { "text": "question" },
                ] }],
                "generationConfig": {
                    "maxOutputTokens": 1000, "thinkingConfig": { "thinkingLevel": "LOW" },
                    "responseMimeType": "application/json", "responseJsonSchema": { "type": "object" },
                },
            })
        );
    }

    #[test]
    fn plain_text_content_and_flash_lite_thinking() {
        let out = translate(&json!({ "model": "gemini-3.5-flash-lite", "max_tokens": 600, "output_config": { "effort": "low" },
            "system": "short", "messages": [{ "role": "user", "content": "hi" }] }));
        assert_eq!(out["contents"][0]["parts"], json!([{ "text": "hi" }]));
        assert_eq!(out["systemInstruction"]["parts"][0]["text"], "short");
        assert_eq!(out["generationConfig"]["thinkingConfig"]["thinkingLevel"], "MINIMAL");
        let deep = translate(&json!({ "model": "gemini-4-hydrogen", "output_config": { "effort": "xhigh" }, "messages": [] }));
        assert_eq!(deep["generationConfig"]["thinkingConfig"]["thinkingLevel"], "XHIGH");
        assert!(out["generationConfig"].get("responseMimeType").is_none());
    }

    #[test]
    fn chunks_give_text_without_thoughts_and_totals() {
        let c = parse_chunk(
            r#"{"candidates":[{"content":{"role":"model","parts":[{"text":"hmm","thought":true},{"text":"При"},{"text":"віт"}]}}],
                "usageMetadata":{"promptTokenCount":100,"cachedContentTokenCount":40,"candidatesTokenCount":5,"thoughtsTokenCount":7}}"#,
            0,
        )
        .unwrap();
        assert_eq!((c.text.as_str(), c.stop_reason), ("Привіт", None));
        let u = c.usage.unwrap();
        assert_eq!((u.input_tokens, u.cache_read_input_tokens, u.output_tokens), (60, 40, 12));
    }

    #[test]
    fn stop_reasons_are_named_as_claude_names_them() {
        let stop = |json: &str| parse_chunk(json, 0).map(|c| c.stop_reason);
        assert_eq!(stop(r#"{"candidates":[{"finishReason":"STOP"}]}"#).unwrap().as_deref(), Some("end_turn"));
        assert_eq!(stop(r#"{"candidates":[{"finishReason":"MAX_TOKENS"}]}"#).unwrap().as_deref(), Some("max_tokens"));
        assert_eq!(stop(r#"{"candidates":[{"finishReason":"SAFETY"}]}"#).unwrap().as_deref(), Some("refusal"));
        assert_eq!(stop(r#"{"promptFeedback":{"blockReason":"OTHER"}}"#).unwrap().as_deref(), Some("refusal"));
        assert!(matches!(stop(r#"{"candidates":[{"finishReason":"OTHER"}]}"#), Err(LlmError::Stream(_))));
        assert!(matches!(stop(r#"{"error":{"code":503,"message":"busy"}}"#), Err(LlmError::Overloaded)));
    }

    /// The exact answer the live API gives to a made-up key (December 2026).
    const BAD_KEY: &str = r#"{"error":{"code":400,"message":"API key not valid. Please pass a valid API key.","status":"INVALID_ARGUMENT",
        "details":[{"@type":"type.googleapis.com/google.rpc.ErrorInfo","reason":"API_KEY_INVALID","domain":"googleapis.com"}]}}"#;

    #[test]
    fn errors_say_what_to_do_next() {
        let now = at("2026-12-15T20:00:00Z");
        assert_eq!(classify(400, BAD_KEY, now), LlmError::Unauthorized);
        assert_eq!(classify(403, "{}", now), LlmError::Unauthorized);
        assert!(matches!(classify(400, r#"{"error":{"message":"Unknown name"}}"#, now), LlmError::Http { status: 400, message } if message == "Unknown name"));
        let limit = |quota: &str| {
            json!({ "error": { "code": 429, "details": [
                { "@type": "type.googleapis.com/google.rpc.QuotaFailure", "violations": [{ "quotaId": quota }] },
                { "@type": "type.googleapis.com/google.rpc.RetryInfo", "retryDelay": "36.4s" },
            ] } })
            .to_string()
        };
        assert_eq!(classify(429, &limit("GenerateRequestsPerMinutePerProjectPerModel-FreeTier"), now), LlmError::RateLimited { retry_after: Some(37) });
        assert_eq!(
            classify(429, &limit("GenerateRequestsPerDayPerProjectPerModel-FreeTier"), now),
            LlmError::Quota { until_ms: Some(at("2026-12-16T08:00:00Z")) }
        );
        assert_eq!(classify(429, "", now), LlmError::RateLimited { retry_after: None });
        assert_eq!(classify(503, "", now), LlmError::Overloaded);
    }

    #[test]
    fn quotas_start_anew_at_midnight_in_california() {
        assert_eq!(quota_reset_ms(at("2026-12-16T07:59:00Z")), at("2026-12-16T08:00:00Z"));
        assert_eq!(quota_reset_ms(at("2026-12-16T08:01:00Z")), at("2026-12-17T08:00:00Z"));
        assert_eq!(quota_reset_ms(at("2026-07-01T12:00:00Z")), at("2026-07-02T07:00:00Z"));
    }
}
