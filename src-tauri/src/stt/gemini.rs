//! Google's live transcription (`gemini-transcribe-live-1`) over the Live API WebSocket.
//!
//! A session lasts ten minutes, so the connection is renewed before that, in a pause between
//! phrases; audio waits in its channel meanwhile and nothing is lost. The server ends a phrase
//! when it hears silence, and drops clients that send nothing: loopback delivers no audio while
//! nothing plays, so gaps are filled with silence.

use std::time::Duration;

use base64::{Engine as _, engine::general_purpose::STANDARD as B64};
use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use tokio::{
    net::TcpStream,
    sync::mpsc,
    time::{Instant, sleep_until},
};
use tokio_tungstenite::{
    MaybeTlsStream, WebSocketStream, connect_async,
    tungstenite::{Message, client::IntoClientRequest, http::HeaderValue},
};

use super::{SessionFuture, SttEvent, SttLanguage, SttProvider};
use crate::i18n;

pub const DEFAULT_URL: &str =
    "wss://generativelanguage.googleapis.com/ws/google.ai.generativelanguage.v1beta.GenerativeService.BidiGenerateContent";
const MODEL: &str = "models/gemini-transcribe-live-1";

#[derive(Clone, Copy)]
struct Timing {
    /// From here the connection is renewed at the first pause…
    renew_after: Duration,
    /// …and here at any moment.
    renew_by: Duration,
    /// No audio for this long is silence.
    gap: Duration,
    /// Silence sent after speech stops, enough to end the phrase.
    trailing: Duration,
    /// Then just a little of it this often, so that the server does not hang up (120 s).
    keepalive: Duration,
    backoff: Duration,
    /// How long to wait for the last words of a phrase.
    drain: Duration,
}

const TIMING: Timing = Timing {
    renew_after: Duration::from_secs(510),
    renew_by: Duration::from_secs(580),
    gap: Duration::from_millis(400),
    trailing: Duration::from_millis(2_000),
    keepalive: Duration::from_secs(30),
    backoff: Duration::from_millis(500),
    drain: Duration::from_secs(3),
};

/// Codes as Google's table spells them. They are hints: speech in other languages still works.
fn codes(language: SttLanguage, auto: &[SttLanguage]) -> Vec<&'static str> {
    let one = |l: SttLanguage| match l {
        SttLanguage::Uk => Some("uk-UA"),
        SttLanguage::En => Some("en-US"),
        SttLanguage::No => Some("nb-NO"),
        SttLanguage::It => Some("it-IT"),
        SttLanguage::Auto => None,
    };
    match one(language) {
        Some(code) => vec![code],
        None => auto.iter().copied().filter_map(one).collect(),
    }
}

pub fn setup(codes: &[&str]) -> Value {
    json!({ "setup": {
        "model": MODEL,
        "generationConfig": { "responseModalities": ["TEXT"] },
        "inputAudioTranscription": { "languageCodes": codes },
    } })
}

fn audio(samples: &[i16]) -> Message {
    let bytes: Vec<u8> = samples.iter().flat_map(|s| s.to_le_bytes()).collect();
    Message::text(json!({ "realtimeInput": { "audio": { "data": B64.encode(bytes), "mimeType": "audio/pcm;rate=16000" } } }).to_string())
}

#[derive(Debug, PartialEq)]
pub enum Heard {
    Ready,
    /// The phrase so far.
    Interim(String),
    /// The finished phrase.
    Final(String),
    /// The server is about to hang up.
    GoAway,
    Other,
}

pub fn parse(text: &str) -> Heard {
    let Ok(v) = serde_json::from_str::<Value>(text) else { return Heard::Other };
    let content = &v["serverContent"];
    if v.get("setupComplete").is_some() {
        Heard::Ready
    } else if v.get("goAway").is_some() {
        Heard::GoAway
    } else if let Some(t) = content["inputTranscription"]["text"].as_str() {
        Heard::Final(t.trim().to_owned())
    } else if let Some(t) = content["interimInputTranscription"]["text"].as_str() {
        Heard::Interim(t.trim().to_owned())
    } else {
        Heard::Other
    }
}

/// Why a connection ended.
#[derive(Debug, PartialEq)]
enum End {
    /// The audio channel closed and the last words are in.
    Stopped,
    /// Time for a new connection.
    Renew,
    /// The language list was not accepted: let the server detect the language itself.
    NoHints,
    Fatal(String),
    Limit(String),
    Retry(String),
}

/// The server explains itself in the close frame (a bad key is 1007, an ended quota 1011).
fn closed(code: u16, reason: &str, hints: bool) -> End {
    let r = reason.to_lowercase();
    let says = |words: &[&str]| words.iter().any(|w| r.contains(w));
    if says(&["api key", "permission denied", "unauthenticated", "credential"]) {
        End::Fatal(i18n::tf("claude.err_unauthorized", &[("service", &"Google")]))
    } else if says(&["quota", "exhausted", "rate limit", "billing", "prepay", "429"]) {
        End::Limit(i18n::tf("claude.err_quota", &[("service", &"Google")]))
    } else if code == 1007 && hints {
        End::NoHints
    } else if code == 1007 || (code == 1008 && !says(&["inactivity"])) {
        End::Fatal(i18n::tf("claude.err_api", &[("service", &"Google"), ("status", &code), ("message", &reason)]))
    } else {
        End::Retry(format!("{code} {reason}"))
    }
}

pub struct GeminiProvider {
    api_key: String,
    url: String,
    timing: Timing,
}

impl GeminiProvider {
    pub fn new(api_key: impl Into<String>) -> Self {
        Self { api_key: api_key.into(), url: DEFAULT_URL.into(), timing: TIMING }
    }
}

impl SttProvider for GeminiProvider {
    fn name(&self) -> &'static str {
        "Gemini"
    }

    fn session(&self, language: SttLanguage, audio: mpsc::Receiver<Vec<i16>>, events: mpsc::UnboundedSender<SttEvent>) -> SessionFuture {
        let session = Session {
            url: self.url.clone(),
            api_key: self.api_key.clone(),
            codes: codes(language, &super::auto()),
            timing: self.timing,
            audio,
            events,
            phrase: None,
        };
        Box::pin(session.run())
    }
}

type Ws = WebSocketStream<MaybeTlsStream<TcpStream>>;

struct Session {
    url: String,
    api_key: String,
    codes: Vec<&'static str>,
    timing: Timing,
    audio: mpsc::Receiver<Vec<i16>>,
    events: mpsc::UnboundedSender<SttEvent>,
    /// The phrase being spoken, as last heard.
    phrase: Option<String>,
}

impl Session {
    async fn run(mut self) {
        let mut attempt = 0u32;
        let mut announced = false;
        loop {
            let end = match self.connect().await {
                Ok(ws) => {
                    if !announced {
                        self.emit(SttEvent::Connected);
                    }
                    announced = true;
                    attempt = 0;
                    self.pump(ws).await
                }
                Err(end) => end,
            };
            match end {
                End::Stopped => return,
                End::Renew => log::info!("Gemini transcription: new connection"),
                End::NoHints => {
                    log::warn!("Gemini transcription refused the language hints");
                    self.codes.clear();
                }
                End::Fatal(msg) => return self.emit(SttEvent::Fatal(msg)),
                End::Limit(msg) => return self.emit(SttEvent::Limit(msg)),
                End::Retry(reason) => {
                    self.close_phrase();
                    announced = false;
                    attempt += 1;
                    self.emit(SttEvent::Reconnecting { attempt, reason });
                    tokio::time::sleep(self.timing.backoff * (1 << (attempt - 1).min(4))).await;
                    if self.audio.is_closed() {
                        return;
                    }
                }
            }
        }
    }

    fn emit(&self, event: SttEvent) {
        let _ = self.events.send(event);
    }

    /// Words that never got their final form are kept as they were heard.
    fn close_phrase(&mut self) {
        if let Some(text) = self.phrase.take() {
            self.emit(SttEvent::Transcript { text, is_final: true, speech_final: true });
        }
    }

    fn take_in(&mut self, heard: Heard) {
        match heard {
            Heard::Interim(text) if !text.is_empty() => {
                if self.phrase.is_none() {
                    self.emit(SttEvent::SpeechStarted);
                }
                self.phrase = Some(text.clone());
                self.emit(SttEvent::Transcript { text, is_final: false, speech_final: false });
            }
            Heard::Final(text) => {
                if self.phrase.take().is_none() && !text.is_empty() {
                    self.emit(SttEvent::SpeechStarted);
                }
                self.emit(SttEvent::Transcript { text, is_final: true, speech_final: true });
            }
            _ => {}
        }
    }

    fn end_of(&self, frame: Option<(u16, String)>) -> End {
        let (code, reason) = frame.unwrap_or((1006, String::new()));
        closed(code, &reason, !self.codes.is_empty())
    }

    async fn connect(&self) -> Result<Ws, End> {
        let retry = |e: &dyn std::fmt::Display| End::Retry(e.to_string());
        let mut request = self.url.as_str().into_client_request().map_err(|e| retry(&e))?;
        let key = HeaderValue::from_str(&self.api_key)
            .map_err(|_| End::Fatal(i18n::tf("claude.err_unauthorized", &[("service", &"Google")])))?;
        // In a header, never in the address: addresses end up in logs.
        request.headers_mut().insert("x-goog-api-key", key);
        let opening = async {
            let (mut ws, _) = connect_async(request).await.map_err(|e| retry(&e))?;
            ws.send(Message::text(setup(&self.codes).to_string())).await.map_err(|e| retry(&e))?;
            loop {
                match ws.next().await {
                    Some(Ok(Message::Close(f))) => return Err(self.end_of(f.map(|f| (f.code.into(), f.reason.to_string())))),
                    Some(Ok(msg)) => {
                        if msg.to_text().is_ok_and(|t| parse(t) == Heard::Ready) {
                            return Ok(ws);
                        }
                    }
                    Some(Err(e)) => return Err(retry(&e)),
                    None => return Err(self.end_of(None)),
                }
            }
        };
        tokio::time::timeout(Duration::from_secs(10), opening).await.unwrap_or_else(|e| Err(retry(&e)))
    }

    async fn pump(&mut self, ws: Ws) -> End {
        let t = self.timing;
        let (mut sink, mut stream) = ws.split();
        let opened = Instant::now();
        let mut renew_by = opened + t.renew_by;
        let mut renew_after = opened + t.renew_after;
        let mut last_sent = opened;
        let mut silence = Duration::ZERO;
        loop {
            let now = Instant::now();
            if now >= renew_by || (now >= renew_after && self.phrase.is_none()) {
                self.finish(&mut sink, &mut stream).await;
                return End::Renew;
            }
            let quiet = silence >= t.trailing;
            let fill_at = last_sent + if quiet { t.keepalive } else { t.gap };
            tokio::select! {
                chunk = self.audio.recv() => match chunk {
                    Some(samples) => {
                        silence = Duration::ZERO;
                        last_sent = Instant::now();
                        if let Err(e) = sink.send(audio(&samples)).await {
                            return End::Retry(e.to_string());
                        }
                    }
                    None => {
                        self.finish(&mut sink, &mut stream).await;
                        return End::Stopped;
                    }
                },
                msg = stream.next() => match msg {
                    Some(Ok(Message::Close(f))) => return self.end_of(f.map(|f| (f.code.into(), f.reason.to_string()))),
                    Some(Ok(msg)) => match msg.to_text().map(parse) {
                        Ok(Heard::GoAway) => {
                            renew_after = now;
                            renew_by = renew_by.min(now + t.drain);
                        }
                        Ok(heard) => self.take_in(heard),
                        Err(_) => {}
                    },
                    Some(Err(e)) => return End::Retry(e.to_string()),
                    None => return self.end_of(None),
                },
                () = sleep_until(fill_at.min(renew_by)) => {
                    if Instant::now() < fill_at {
                        continue;
                    }
                    let gap = if quiet { Duration::from_millis(100) } else { t.gap };
                    silence += gap;
                    last_sent = Instant::now();
                    if let Err(e) = sink.send(audio(&vec![0; gap.as_millis() as usize * 16])).await {
                        return End::Retry(e.to_string());
                    }
                }
            }
        }
    }

    /// Says that the audio is over and waits for the end of the phrase, if one is open.
    async fn finish(
        &mut self,
        sink: &mut futures_util::stream::SplitSink<Ws, Message>,
        stream: &mut futures_util::stream::SplitStream<Ws>,
    ) {
        let end = json!({ "realtimeInput": { "audioStreamEnd": true } }).to_string();
        if sink.send(Message::text(end)).await.is_ok() {
            // Without an open phrase only the very last word can still be on its way.
            let until = Instant::now() + if self.phrase.is_some() { self.timing.drain } else { self.timing.drain / 4 };
            while let Ok(Some(Ok(msg))) = tokio::time::timeout_at(until, stream.next()).await {
                let heard = msg.to_text().map(parse).unwrap_or(Heard::Other);
                let done = matches!(heard, Heard::Final(_));
                self.take_in(heard);
                if done {
                    break;
                }
            }
        }
        self.close_phrase();
        let _ = sink.close().await;
    }
}

#[cfg(test)]
mod tests {
    use tokio::{net::TcpListener, time::timeout};
    use tokio_tungstenite::{
        accept_hdr_async,
        tungstenite::{
            handshake::server::{Request, Response},
            protocol::{CloseFrame, frame::coding::CloseCode},
        },
    };

    use super::*;

    const T: Duration = Duration::from_secs(5);

    struct Fake {
        listener: TcpListener,
        audio: mpsc::Sender<Vec<i16>>,
        events: mpsc::UnboundedReceiver<SttEvent>,
        task: tokio::task::JoinHandle<()>,
    }

    impl Fake {
        async fn new(language: SttLanguage, change: impl FnOnce(&mut Timing)) -> Self {
            let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let mut timing = Timing { backoff: Duration::from_millis(10), drain: Duration::from_millis(400), ..TIMING };
            change(&mut timing);
            let provider = GeminiProvider { api_key: "g-key".into(), url: format!("ws://{}/live", listener.local_addr().unwrap()), timing };
            let (audio, audio_rx) = mpsc::channel(64);
            let (tx, events) = mpsc::unbounded_channel();
            let task = tokio::spawn(provider.session(language, audio_rx, tx));
            Self { listener, audio, events, task }
        }

        /// Accepts a connection and answers its setup; returns the socket, key, address and setup.
        async fn accept(&self) -> (WebSocketStream<TcpStream>, String, String, Value) {
            let (tcp, _) = timeout(T, self.listener.accept()).await.expect("no connection").unwrap();
            let (mut key, mut uri) = (String::new(), String::new());
            let mut ws = accept_hdr_async(tcp, |req: &Request, resp: Response| {
                key = req.headers().get("x-goog-api-key").map(|v| v.to_str().unwrap().to_owned()).unwrap_or_default();
                uri = req.uri().to_string();
                Ok(resp)
            })
            .await
            .unwrap();
            let setup = read(&mut ws).await;
            (ws, key, uri, setup)
        }

        async fn ready(&self) -> WebSocketStream<TcpStream> {
            let (mut ws, ..) = self.accept().await;
            // The real server answers in binary frames.
            ws.send(Message::binary(r#"{"setupComplete":{}}"#)).await.unwrap();
            ws
        }

        async fn event(&mut self) -> SttEvent {
            timeout(T, self.events.recv()).await.expect("no event").expect("closed")
        }
    }

    async fn read(ws: &mut WebSocketStream<TcpStream>) -> Value {
        loop {
            match timeout(T, ws.next()).await.expect("no frame").unwrap().unwrap() {
                Message::Text(t) => return serde_json::from_str(&t).unwrap(),
                Message::Ping(_) | Message::Pong(_) => {}
                other => panic!("{other:?}"),
            }
        }
    }

    async fn say(ws: &mut WebSocketStream<TcpStream>, field: &str, text: &str) {
        ws.send(Message::text(json!({ "serverContent": { field: { "text": text } } }).to_string())).await.unwrap();
    }

    async fn close(ws: &mut WebSocketStream<TcpStream>, code: u16, reason: &'static str) {
        ws.close(Some(CloseFrame { code: CloseCode::from(code), reason: reason.into() })).await.unwrap();
    }

    fn transcript(text: &str, done: bool) -> SttEvent {
        SttEvent::Transcript { text: text.into(), is_final: done, speech_final: done }
    }

    #[tokio::test]
    async fn sends_setup_then_audio_and_reports_phrases() {
        let mut f = Fake::new(SttLanguage::Uk, |_| {}).await;
        let (mut ws, key, uri, setup) = f.accept().await;
        assert_eq!((key.as_str(), uri.as_str()), ("g-key", "/live"));
        assert_eq!(setup["setup"]["model"], MODEL);
        assert_eq!(setup["setup"]["inputAudioTranscription"]["languageCodes"], json!(["uk-UA"]));
        ws.send(Message::text(r#"{"setupComplete":{}}"#)).await.unwrap();
        assert_eq!(f.event().await, SttEvent::Connected);
        f.audio.send(vec![1, -2]).await.unwrap();
        let sent = read(&mut ws).await;
        assert_eq!(sent["realtimeInput"]["audio"], json!({ "data": B64.encode([1, 0, 254, 255]), "mimeType": "audio/pcm;rate=16000" }));
        say(&mut ws, "interimInputTranscription", "Розкажіть").await;
        say(&mut ws, "inputTranscription", " Розкажіть про себе. ").await;
        assert_eq!(f.event().await, SttEvent::SpeechStarted);
        assert_eq!(f.event().await, transcript("Розкажіть", false));
        assert_eq!(f.event().await, transcript("Розкажіть про себе.", true));
    }

    #[tokio::test]
    async fn stopping_waits_for_the_last_words() {
        let mut f = Fake::new(SttLanguage::En, |_| {}).await;
        let mut ws = f.ready().await;
        f.event().await;
        say(&mut ws, "interimInputTranscription", "and that").await;
        f.event().await;
        f.event().await;
        let Fake { audio, mut events, task, .. } = f;
        drop(audio);
        loop {
            if read(&mut ws).await["realtimeInput"]["audioStreamEnd"] == true {
                break;
            }
        }
        say(&mut ws, "inputTranscription", "and that is all").await;
        assert_eq!(timeout(T, events.recv()).await.unwrap(), Some(transcript("and that is all", true)));
        timeout(T, task).await.unwrap().unwrap();
    }

    #[tokio::test]
    async fn a_new_connection_replaces_the_old_one_between_phrases() {
        let mut f = Fake::new(SttLanguage::En, |t| t.renew_after = Duration::from_millis(200)).await;
        let mut first = f.ready().await;
        assert_eq!(f.event().await, SttEvent::Connected);
        say(&mut first, "interimInputTranscription", "half a").await;
        f.event().await;
        f.event().await;
        tokio::time::sleep(Duration::from_millis(300)).await;
        say(&mut first, "inputTranscription", "half a phrase").await;
        assert_eq!(f.event().await, transcript("half a phrase", true));
        let mut second = f.ready().await;
        say(&mut second, "inputTranscription", "next").await;
        assert_eq!(f.event().await, SttEvent::SpeechStarted, "no reconnecting notice in between");
        assert_eq!(f.event().await, transcript("next", true));
    }

    #[tokio::test]
    async fn gaps_are_filled_with_silence_that_then_fades_to_a_keepalive() {
        let f = Fake::new(SttLanguage::En, |t| {
            t.gap = Duration::from_millis(40);
            t.trailing = Duration::from_millis(80);
            t.keepalive = Duration::from_millis(300);
        })
        .await;
        let mut ws = f.ready().await;
        let began = Instant::now();
        for _ in 0..3 {
            let data = read(&mut ws).await["realtimeInput"]["audio"]["data"].as_str().unwrap().to_owned();
            assert!(B64.decode(data).unwrap().iter().all(|b| *b == 0));
        }
        assert!(began.elapsed() >= Duration::from_millis(350), "{:?}", began.elapsed());
    }

    #[tokio::test]
    async fn the_close_reason_decides_what_happens_next() {
        let mut f = Fake::new(SttLanguage::Auto, |_| {}).await;
        let (mut ws, _, _, setup) = f.accept().await;
        assert_eq!(setup["setup"]["inputAudioTranscription"]["languageCodes"].as_array().unwrap().len(), 3);
        close(&mut ws, 1007, "Request contains an invalid argument.").await;
        let (mut ws, _, _, setup) = f.accept().await;
        assert_eq!(setup["setup"]["inputAudioTranscription"]["languageCodes"], json!([]), "without hints then");
        ws.send(Message::text(r#"{"setupComplete":{}}"#)).await.unwrap();
        assert_eq!(f.event().await, SttEvent::Connected);
        close(&mut ws, 1011, "You exceeded your current quota").await;
        assert!(matches!(f.event().await, SttEvent::Limit(m) if m.contains("Google")));
    }

    #[tokio::test]
    async fn a_dropped_connection_comes_back_and_keeps_the_words() {
        let mut f = Fake::new(SttLanguage::En, |_| {}).await;
        let mut ws = f.ready().await;
        f.event().await;
        say(&mut ws, "interimInputTranscription", "cut off").await;
        f.event().await;
        f.event().await;
        close(&mut ws, 1011, "Internal error").await;
        assert_eq!(f.event().await, transcript("cut off", true));
        assert!(matches!(f.event().await, SttEvent::Reconnecting { attempt: 1, .. }));
        let _ws = f.ready().await;
        assert_eq!(f.event().await, SttEvent::Connected);
    }

    #[test]
    fn a_bad_key_is_fatal_and_inactivity_is_not() {
        // The exact words the live server uses for a made-up key (December 2026).
        assert!(matches!(closed(1007, "API key not valid. Please pass a valid API key.", true), End::Fatal(_)));
        assert!(matches!(closed(1008, "Permission denied on the service.", true), End::Fatal(_)));
        assert!(matches!(closed(1008, "Session closed due to client inactivity.", true), End::Retry(_)));
        assert!(matches!(closed(1007, "invalid argument", false), End::Fatal(_)));
        assert!(matches!(closed(1006, "", true), End::Retry(_)));
    }
}
