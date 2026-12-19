//! Deepgram live streaming (`/v1/listen`, nova-3).

use std::{collections::VecDeque, time::Duration};

use futures_util::{SinkExt, StreamExt};
use serde::Deserialize;
use tokio::{
    net::TcpStream,
    sync::mpsc,
    time::{Instant, sleep_until},
};
use tokio_tungstenite::{
    MaybeTlsStream, WebSocketStream, connect_async,
    tungstenite::{
        Error as WsError, Message,
        client::IntoClientRequest,
        http::{HeaderValue, header::AUTHORIZATION},
    },
};

use super::{SessionFuture, SttEvent, SttLanguage, SttProvider};

pub const DEFAULT_BASE_URL: &str = "wss://api.deepgram.com/v1/listen";

/// Query string for 16 kHz mono linear16 with interim results and end-of-speech signals.
pub fn build_url(base: &str, language: SttLanguage, auto: &[SttLanguage]) -> String {
    let lang = match language.code() {
        Some(code) => format!("language={code}"),
        None => {
            let hints: Vec<String> = auto.iter().filter_map(|l| l.code()).map(|c| format!("&language_hint={c}")).collect();
            format!("language=multi{}", hints.concat())
        }
    };
    format!(
        "{base}?model=nova-3&encoding=linear16&sample_rate={rate}&channels=1\
         &interim_results=true&punctuate=true&smart_format=true&endpointing=300\
         &utterance_end_ms=1000&vad_events=true&{lang}",
        rate = crate::audio::TARGET_RATE
    )
}

/// Parses one server text frame. `Ok(None)` = valid but irrelevant (Metadata, ignored
/// UtteranceEnd, unknown types).
pub fn parse_message(text: &str) -> Result<Option<SttEvent>, serde_json::Error> {
    let envelope: Envelope = serde_json::from_str(text)?;
    Ok(match envelope.kind.as_str() {
        "Results" => {
            let r: Results = serde_json::from_str(text)?;
            let text = r
                .channel
                .alternatives
                .into_iter()
                .next()
                .map(|a| a.transcript)
                .unwrap_or_default();
            Some(SttEvent::Transcript { text, is_final: r.is_final, speech_final: r.speech_final })
        }
        "UtteranceEnd" => {
            let u: UtteranceEnd = serde_json::from_str(text)?;
            (u.last_word_end >= 0.0).then_some(SttEvent::UtteranceEnd)
        }
        "SpeechStarted" => Some(SttEvent::SpeechStarted),
        "Error" => {
            let e: ErrorMsg = serde_json::from_str(text)?;
            Some(SttEvent::Warning(format!("Deepgram: {}", e.description)))
        }
        _ => None,
    })
}

/// Reconnect delay for the n-th consecutive attempt (1-based): 0.5, 1, 2, 4, 8, 8, … s.
#[cfg(test)]
pub fn backoff(attempt: u32) -> Duration {
    backoff_with(Duration::from_millis(500), attempt)
}

fn backoff_with(unit: Duration, attempt: u32) -> Duration {
    unit * (1u32 << attempt.saturating_sub(1).min(4))
}

#[derive(Deserialize)]
struct Envelope {
    #[serde(rename = "type")]
    kind: String,
}

#[derive(Deserialize)]
struct Results {
    #[serde(default)]
    is_final: bool,
    #[serde(default)]
    speech_final: bool,
    channel: ResultsChannel,
}

#[derive(Deserialize)]
struct ResultsChannel {
    #[serde(default)]
    alternatives: Vec<Alternative>,
}

#[derive(Deserialize)]
struct Alternative {
    #[serde(default)]
    transcript: String,
}

#[derive(Deserialize)]
struct UtteranceEnd {
    last_word_end: f64,
}

#[derive(Deserialize)]
struct ErrorMsg {
    #[serde(default)]
    description: String,
}

/// Send `KeepAlive` when no audio went out for this long (server closes after ~12 s idle).
pub const KEEPALIVE_AFTER: Duration = Duration::from_secs(4);
/// Audio kept while disconnected: 2 s of 100 ms chunks.
pub const MAX_BUFFERED_CHUNKS: usize = 20;
/// How long to wait for final results after `CloseStream`.
const CLOSE_DRAIN_TIMEOUT: Duration = Duration::from_secs(3);

pub struct DeepgramProvider {
    api_key: String,
    base_url: String,
    keepalive_after: Duration,
    backoff_unit: Duration,
}

impl DeepgramProvider {
    pub fn new(api_key: impl Into<String>) -> Self {
        Self {
            api_key: api_key.into(),
            base_url: DEFAULT_BASE_URL.into(),
            keepalive_after: KEEPALIVE_AFTER,
            backoff_unit: Duration::from_millis(500),
        }
    }

    #[cfg(test)]
    pub(super) fn for_test(api_key: &str, base_url: String) -> Self {
        Self {
            api_key: api_key.into(),
            base_url,
            keepalive_after: Duration::from_millis(150),
            backoff_unit: Duration::from_millis(20),
        }
    }
}

impl SttProvider for DeepgramProvider {
    fn name(&self) -> &'static str {
        "Deepgram"
    }

    fn session(
        &self,
        language: SttLanguage,
        audio: mpsc::Receiver<Vec<i16>>,
        events: mpsc::UnboundedSender<SttEvent>,
    ) -> SessionFuture {
        let session = Session {
            url: build_url(&self.base_url, language, &super::auto()),
            api_key: self.api_key.clone(),
            keepalive_after: self.keepalive_after,
            backoff_unit: self.backoff_unit,
            audio,
            events,
            pending: VecDeque::new(),
        };
        Box::pin(session.run())
    }
}

type Ws = WebSocketStream<MaybeTlsStream<TcpStream>>;

enum PumpEnd {
    /// Audio channel closed: the stream was finished gracefully.
    Stopped,
    Disconnected(String),
}

enum ConnectError {
    Fatal(String),
    Limit(String),
    Retry(String),
}

struct Session {
    url: String,
    api_key: String,
    keepalive_after: Duration,
    backoff_unit: Duration,
    audio: mpsc::Receiver<Vec<i16>>,
    events: mpsc::UnboundedSender<SttEvent>,
    /// Audio not yet delivered (produced while disconnected), oldest first.
    pending: VecDeque<Vec<i16>>,
}

impl Session {
    async fn run(mut self) {
        let mut attempt = 0u32;
        loop {
            let reason = match self.connect().await {
                Ok(ws) => {
                    attempt = 0;
                    self.emit(SttEvent::Connected);
                    match self.pump(ws).await {
                        PumpEnd::Stopped => return,
                        PumpEnd::Disconnected(reason) => reason,
                    }
                }
                Err(ConnectError::Fatal(msg)) => {
                    self.emit(SttEvent::Fatal(msg));
                    return;
                }
                Err(ConnectError::Limit(msg)) => {
                    self.emit(SttEvent::Limit(msg));
                    return;
                }
                Err(ConnectError::Retry(reason)) => reason,
            };
            attempt += 1;
            log::warn!("Deepgram disconnected (attempt {attempt}): {reason}");
            self.emit(SttEvent::Reconnecting { attempt, reason });
            if !self.buffer_for(backoff_with(self.backoff_unit, attempt)).await {
                return; // Stopped while disconnected: nothing left to finish.
            }
        }
    }

    fn emit(&self, event: SttEvent) {
        // The receiver only disappears when the app is shutting the session down.
        let _ = self.events.send(event);
    }

    fn buffer(&mut self, chunk: Vec<i16>) {
        if self.pending.len() == MAX_BUFFERED_CHUNKS {
            self.pending.pop_front();
        }
        self.pending.push_back(chunk);
    }

    /// Waits `delay` while buffering incoming audio. Returns false if the audio channel closed.
    async fn buffer_for(&mut self, delay: Duration) -> bool {
        let deadline = tokio::time::sleep(delay);
        tokio::pin!(deadline);
        loop {
            tokio::select! {
                () = &mut deadline => return true,
                chunk = self.audio.recv() => match chunk {
                    Some(c) => self.buffer(c),
                    None => return false,
                },
            }
        }
    }

    async fn connect(&self) -> Result<Ws, ConnectError> {
        let mut request = self
            .url
            .as_str()
            .into_client_request()
            .map_err(|e| ConnectError::Fatal(crate::i18n::tf("deepgram.err_url", &[("e", &e)])))?;
        let auth = HeaderValue::from_str(&format!("Token {}", self.api_key))
            .map_err(|_| ConnectError::Fatal(crate::i18n::t("deepgram.err_key_chars")))?;
        request.headers_mut().insert(AUTHORIZATION, auth);
        match connect_async(request).await {
            Ok((ws, _)) => Ok(ws),
            Err(WsError::Http(resp)) => {
                let status = resp.status();
                let body = resp
                    .body()
                    .as_deref()
                    .map(|b| String::from_utf8_lossy(b).chars().take(300).collect::<String>())
                    .unwrap_or_default();
                Err(match status.as_u16() {
                    401 | 403 => ConnectError::Fatal(crate::i18n::t("deepgram.err_unauthorized")),
                    400 => ConnectError::Fatal(crate::i18n::tf("deepgram.err_bad_request", &[("body", &body)])),
                    402 => ConnectError::Limit(crate::i18n::t("deepgram.err_payment")),
                    _ => ConnectError::Retry(format!("HTTP {status}: {body}")),
                })
            }
            Err(e) => Err(ConnectError::Retry(e.to_string())),
        }
    }

    async fn pump(&mut self, ws: Ws) -> PumpEnd {
        let (mut sink, mut stream) = ws.split();

        while let Some(chunk) = self.pending.pop_front() {
            if let Err(e) = sink.send(Message::binary(pcm_bytes(&chunk))).await {
                self.pending.push_front(chunk);
                return PumpEnd::Disconnected(e.to_string());
            }
        }

        let mut last_sent = Instant::now();
        loop {
            let keepalive_at = last_sent + self.keepalive_after;
            tokio::select! {
                chunk = self.audio.recv() => match chunk {
                    Some(c) => {
                        if let Err(e) = sink.send(Message::binary(pcm_bytes(&c))).await {
                            self.buffer(c);
                            return PumpEnd::Disconnected(e.to_string());
                        }
                        last_sent = Instant::now();
                    }
                    None => {
                        self.finish(&mut sink, &mut stream).await;
                        return PumpEnd::Stopped;
                    }
                },
                msg = stream.next() => match msg {
                    Some(Ok(Message::Text(text))) => self.handle_text(&text),
                    Some(Ok(Message::Close(frame))) => {
                        return PumpEnd::Disconnected(crate::i18n::tf("deepgram.err_closed_by_server", &[("frame", &format!("{frame:?}"))]));
                    }
                    Some(Ok(_)) => {} // Ping/Pong/Binary: tungstenite answers pings itself.
                    Some(Err(e)) => return PumpEnd::Disconnected(e.to_string()),
                    None => return PumpEnd::Disconnected(crate::i18n::t("deepgram.err_closed")),
                },
                () = sleep_until(keepalive_at) => {
                    if let Err(e) = sink.send(Message::text(KEEPALIVE)).await {
                        return PumpEnd::Disconnected(e.to_string());
                    }
                    last_sent = Instant::now();
                }
            }
        }
    }

    /// Sends `CloseStream` and forwards the remaining results until the server closes.
    async fn finish(
        &self,
        sink: &mut futures_util::stream::SplitSink<Ws, Message>,
        stream: &mut futures_util::stream::SplitStream<Ws>,
    ) {
        if sink.send(Message::text(CLOSE_STREAM)).await.is_err() {
            return;
        }
        let drain = async {
            while let Some(Ok(msg)) = stream.next().await {
                match msg {
                    Message::Text(text) => self.handle_text(&text),
                    Message::Close(_) => break,
                    _ => {}
                }
            }
        };
        if tokio::time::timeout(CLOSE_DRAIN_TIMEOUT, drain).await.is_err() {
            log::warn!("Deepgram did not close the stream in time");
        }
        let _ = sink.close().await;
    }

    fn handle_text(&self, text: &str) {
        match parse_message(text) {
            Ok(Some(event)) => self.emit(event),
            Ok(None) => {}
            Err(e) => log::warn!("unparseable Deepgram message ({e}): {text:.200}"),
        }
    }
}

const KEEPALIVE: &str = r#"{"type":"KeepAlive"}"#;
const CLOSE_STREAM: &str = r#"{"type":"CloseStream"}"#;

fn pcm_bytes(samples: &[i16]) -> Vec<u8> {
    samples.iter().flat_map(|s| s.to_le_bytes()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn url_monolingual_uk() {
        let url = build_url(DEFAULT_BASE_URL, SttLanguage::Uk, &[]);
        assert!(url.starts_with("wss://api.deepgram.com/v1/listen?"));
        for p in [
            "model=nova-3",
            "encoding=linear16",
            "sample_rate=16000",
            "channels=1",
            "interim_results=true",
            "punctuate=true",
            "smart_format=true",
            "endpointing=300",
            "utterance_end_ms=1000",
            "vad_events=true",
            "language=uk",
        ] {
            assert!(url.contains(p), "missing {p} in {url}");
        }
        assert!(!url.contains("language_hint"));
    }

    #[test]
    fn url_english() {
        assert!(build_url(DEFAULT_BASE_URL, SttLanguage::En, &[]).contains("language=en"));
        assert!(build_url(DEFAULT_BASE_URL, SttLanguage::No, &[]).ends_with("&language=no"));
        assert!(build_url(DEFAULT_BASE_URL, SttLanguage::It, &[]).ends_with("&language=it"));
    }

    #[test]
    fn url_auto_uses_multi_with_hints() {
        let url = build_url(DEFAULT_BASE_URL, SttLanguage::Auto, &[SttLanguage::Uk, SttLanguage::It]);
        assert!(url.ends_with("&language=multi&language_hint=uk&language_hint=it"), "{url}");
        assert!(!url.contains("language_hint=no"), "only the chosen ones");
    }

    const FINAL: &str = r#"{"type":"Results","channel_index":[0,1],"duration":2.91,"start":2.84,
        "is_final":true,"speech_final":true,"channel":{"alternatives":[{"transcript":"Привіт, світе.",
        "confidence":0.98,"words":[{"word":"привіт","start":2.92,"end":3.32,"confidence":0.97}]}]},
        "metadata":{"request_id":"x","model_info":{"name":"","version":"","arch":""},"model_uuid":"u"},
        "from_finalize":false}"#;

    #[test]
    fn parse_results_final() {
        assert_eq!(
            parse_message(FINAL).unwrap(),
            Some(SttEvent::Transcript {
                text: "Привіт, світе.".into(),
                is_final: true,
                speech_final: true
            })
        );
    }

    #[test]
    fn parse_results_interim() {
        let msg = r#"{"type":"Results","is_final":false,"speech_final":false,"start":0,"duration":1,
            "channel":{"alternatives":[{"transcript":"при","confidence":0.5,"words":[]}]}}"#;
        assert_eq!(
            parse_message(msg).unwrap(),
            Some(SttEvent::Transcript { text: "при".into(), is_final: false, speech_final: false })
        );
    }

    #[test]
    fn parse_results_without_alternatives_is_empty_text() {
        let msg = r#"{"type":"Results","is_final":true,"speech_final":true,"channel":{"alternatives":[]}}"#;
        assert_eq!(
            parse_message(msg).unwrap(),
            Some(SttEvent::Transcript { text: String::new(), is_final: true, speech_final: true })
        );
    }

    #[test]
    fn parse_utterance_end() {
        let msg = r#"{"channel":[0,1],"last_word_end":2.395,"type":"UtteranceEnd"}"#;
        assert_eq!(parse_message(msg).unwrap(), Some(SttEvent::UtteranceEnd));
    }

    #[test]
    fn parse_utterance_end_minus_one_ignored() {
        let msg = r#"{"channel":[0,1],"last_word_end":-1,"type":"UtteranceEnd"}"#;
        assert_eq!(parse_message(msg).unwrap(), None);
    }

    #[test]
    fn parse_speech_started() {
        let msg = r#"{"type":"SpeechStarted","channel":[0],"timestamp":1.5}"#;
        assert_eq!(parse_message(msg).unwrap(), Some(SttEvent::SpeechStarted));
    }

    #[test]
    fn parse_metadata_ignored() {
        let msg = r#"{"type":"Metadata","transaction_key":"deprecated","request_id":"r","sha256":"s",
            "created":"2024-08-29T22:37:55.202Z","duration":0.0,"channels":0}"#;
        assert_eq!(parse_message(msg).unwrap(), None);
    }

    #[test]
    fn parse_error_message() {
        let msg = r#"{"type":"Error","variant":"SchemaError","description":"bad message","message":"{}"}"#;
        assert_eq!(
            parse_message(msg).unwrap(),
            Some(SttEvent::Warning("Deepgram: bad message".into()))
        );
    }

    #[test]
    fn parse_garbage_is_error() {
        assert!(parse_message("not json").is_err());
    }

    #[test]
    fn backoff_sequence() {
        let ms: Vec<u128> = (1..=7).map(|n| backoff(n).as_millis()).collect();
        assert_eq!(ms, vec![500, 1000, 2000, 4000, 8000, 8000, 8000]);
    }
}
