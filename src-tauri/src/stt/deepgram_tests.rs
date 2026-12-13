//! Session tests against a local fake Deepgram WebSocket server.

use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use tokio::{
    net::{TcpListener, TcpStream},
    sync::mpsc,
    time::timeout,
};
use tokio_tungstenite::{
    WebSocketStream, accept_hdr_async,
    tungstenite::{
        Message,
        handshake::server::{ErrorResponse, Request, Response},
        http::StatusCode,
    },
};

use super::deepgram::DeepgramProvider;
use super::{SttEvent, SttLanguage, SttProvider};

const T: Duration = Duration::from_secs(5);

struct Harness {
    listener: TcpListener,
    base_url: String,
}

impl Harness {
    async fn new() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base_url = format!("ws://{}/v1/listen", listener.local_addr().unwrap());
        Self { listener, base_url }
    }

    /// Accepts one connection; returns the socket and the Authorization header it carried.
    async fn accept(&self) -> (WebSocketStream<TcpStream>, String, String) {
        let (tcp, _) = timeout(T, self.listener.accept()).await.expect("no connection").unwrap();
        let mut auth = String::new();
        let mut uri = String::new();
        let ws = accept_hdr_async(tcp, |req: &Request, resp: Response| {
            auth = req
                .headers()
                .get("authorization")
                .map(|v| v.to_str().unwrap().to_owned())
                .unwrap_or_default();
            uri = req.uri().to_string();
            Ok(resp)
        })
        .await
        .unwrap();
        (ws, auth, uri)
    }

    async fn reject(&self, status: StatusCode) {
        let (tcp, _) = timeout(T, self.listener.accept()).await.expect("no connection").unwrap();
        let _ = accept_hdr_async(tcp, |_: &Request, _: Response| {
            let mut err = ErrorResponse::new(Some("nope".into()));
            *err.status_mut() = status;
            Err(err)
        })
        .await;
    }
}

fn start(
    h: &Harness,
) -> (mpsc::Sender<Vec<i16>>, mpsc::UnboundedReceiver<SttEvent>, tokio::task::JoinHandle<()>) {
    let provider = DeepgramProvider::for_test("secret-key", h.base_url.clone());
    let (audio_tx, audio_rx) = mpsc::channel(64);
    let (ev_tx, ev_rx) = mpsc::unbounded_channel();
    let task = tokio::spawn(provider.session(SttLanguage::Uk, audio_rx, ev_tx));
    (audio_tx, ev_rx, task)
}

async fn next_event(rx: &mut mpsc::UnboundedReceiver<SttEvent>) -> SttEvent {
    timeout(T, rx.recv()).await.expect("no event").expect("event channel closed")
}

async fn next_binary(ws: &mut WebSocketStream<TcpStream>) -> Vec<u8> {
    loop {
        match timeout(T, ws.next()).await.expect("no frame").unwrap().unwrap() {
            Message::Binary(b) => return b.to_vec(),
            Message::Text(_) | Message::Ping(_) | Message::Pong(_) => continue,
            other => panic!("unexpected frame {other:?}"),
        }
    }
}

async fn next_text(ws: &mut WebSocketStream<TcpStream>) -> String {
    loop {
        match timeout(T, ws.next()).await.expect("no frame").unwrap().unwrap() {
            Message::Text(t) => return t.to_string(),
            Message::Binary(_) | Message::Ping(_) | Message::Pong(_) => continue,
            other => panic!("unexpected frame {other:?}"),
        }
    }
}

fn pcm_bytes(samples: &[i16]) -> Vec<u8> {
    samples.iter().flat_map(|s| s.to_le_bytes()).collect()
}

#[tokio::test]
async fn sends_auth_header_url_and_audio() {
    let h = Harness::new().await;
    let (audio, mut events, _task) = start(&h);
    let (mut ws, auth, uri) = h.accept().await;
    assert_eq!(auth, "Token secret-key");
    assert!(uri.contains("language=uk") && uri.contains("encoding=linear16"), "{uri}");
    assert_eq!(next_event(&mut events).await, SttEvent::Connected);

    audio.send(vec![1, -2, 3]).await.unwrap();
    assert_eq!(next_binary(&mut ws).await, pcm_bytes(&[1, -2, 3]));
}

#[tokio::test]
async fn emits_transcripts() {
    let h = Harness::new().await;
    let (_audio, mut events, _task) = start(&h);
    let (mut ws, _, _) = h.accept().await;
    assert_eq!(next_event(&mut events).await, SttEvent::Connected);
    ws.send(Message::text(
        r#"{"type":"Results","is_final":true,"speech_final":true,"channel":{"alternatives":[{"transcript":"Добрий день"}]}}"#,
    ))
    .await
    .unwrap();
    assert_eq!(
        next_event(&mut events).await,
        SttEvent::Transcript { text: "Добрий день".into(), is_final: true, speech_final: true }
    );
}

#[tokio::test]
async fn idle_sends_keepalive() {
    let h = Harness::new().await;
    let (_audio, _events, _task) = start(&h);
    let (mut ws, _, _) = h.accept().await;
    let text = next_text(&mut ws).await;
    assert_eq!(text, r#"{"type":"KeepAlive"}"#);
}

#[tokio::test]
async fn reconnects_and_flushes_buffer() {
    let h = Harness::new().await;
    let (audio, mut events, _task) = start(&h);

    let (mut ws1, _, _) = h.accept().await;
    assert_eq!(next_event(&mut events).await, SttEvent::Connected);
    audio.send(vec![10]).await.unwrap();
    assert_eq!(next_binary(&mut ws1).await, pcm_bytes(&[10]));
    ws1.close(None).await.unwrap();
    drop(ws1);

    match next_event(&mut events).await {
        SttEvent::Reconnecting { attempt: 1, .. } => {}
        other => panic!("expected Reconnecting, got {other:?}"),
    }
    // Audio produced while disconnected must arrive after reconnecting.
    audio.send(vec![20]).await.unwrap();
    let (mut ws2, _, _) = h.accept().await;
    assert_eq!(next_event(&mut events).await, SttEvent::Connected);
    assert_eq!(next_binary(&mut ws2).await, pcm_bytes(&[20]));
}

#[tokio::test]
async fn stop_sends_close_stream_and_drains_results() {
    let h = Harness::new().await;
    let (audio, mut events, task) = start(&h);
    let (mut ws, _, _) = h.accept().await;
    assert_eq!(next_event(&mut events).await, SttEvent::Connected);

    drop(audio);
    assert_eq!(next_text(&mut ws).await, r#"{"type":"CloseStream"}"#);
    ws.send(Message::text(
        r#"{"type":"Results","is_final":true,"speech_final":true,"channel":{"alternatives":[{"transcript":"останнє"}]}}"#,
    ))
    .await
    .unwrap();
    ws.close(None).await.unwrap();

    assert_eq!(
        next_event(&mut events).await,
        SttEvent::Transcript { text: "останнє".into(), is_final: true, speech_final: true }
    );
    timeout(T, task).await.expect("session did not end").unwrap();
}

#[tokio::test]
async fn unauthorized_is_fatal_without_retry() {
    let h = Harness::new().await;
    let (_audio, mut events, task) = start(&h);
    h.reject(StatusCode::UNAUTHORIZED).await;
    match next_event(&mut events).await {
        SttEvent::Fatal(msg) => assert!(msg.contains("ключ"), "{msg}"),
        other => panic!("expected Fatal, got {other:?}"),
    }
    timeout(T, task).await.expect("session did not end").unwrap();
    // No second attempt.
    assert!(timeout(Duration::from_millis(300), h.listener.accept()).await.is_err());
}

#[tokio::test]
async fn bad_request_is_fatal() {
    let h = Harness::new().await;
    let (_audio, mut events, task) = start(&h);
    h.reject(StatusCode::BAD_REQUEST).await;
    match next_event(&mut events).await {
        SttEvent::Fatal(msg) => assert!(msg.contains("параметр"), "{msg}"),
        other => panic!("expected Fatal, got {other:?}"),
    }
    timeout(T, task).await.expect("session did not end").unwrap();
}

#[tokio::test]
async fn unreachable_server_retries_and_stops_when_audio_closes() {
    // Bind then drop to get a port nobody listens on.
    let url = {
        let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
        format!("ws://{}/v1/listen", l.local_addr().unwrap())
    };
    let provider = DeepgramProvider::for_test("k", url);
    let (audio_tx, audio_rx) = mpsc::channel(4);
    let (ev_tx, mut ev_rx) = mpsc::unbounded_channel();
    let task = tokio::spawn(provider.session(SttLanguage::En, audio_rx, ev_tx));
    match next_event(&mut ev_rx).await {
        SttEvent::Reconnecting { attempt: 1, .. } => {}
        other => panic!("expected Reconnecting, got {other:?}"),
    }
    drop(audio_tx);
    timeout(T, task).await.expect("session did not end").unwrap();
}
