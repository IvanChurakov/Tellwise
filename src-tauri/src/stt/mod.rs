//! Speech-to-text provider abstraction. A provider turns a stream of 16 kHz mono PCM16 chunks
//! into `SttEvent`s; it owns its connection, reconnects on its own and ends when the audio
//! sender is dropped.

pub mod cleanup;
pub mod deepgram;
pub mod gemini;
pub mod vad;
pub mod whisper;
pub mod whisper_model;
#[cfg(test)]
mod deepgram_tests;

use std::{future::Future, pin::Pin};

use serde::{Deserialize, Serialize};
use tokio::sync::mpsc;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Speaker {
    Me,
    Them,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SttLanguage {
    Uk,
    En,
    No,
    #[default]
    Auto,
}

#[derive(Debug, Clone, PartialEq)]
pub enum SttEvent {
    Transcript { text: String, is_final: bool, speech_final: bool },
    UtteranceEnd,
    SpeechStarted,
    Connected,
    Reconnecting { attempt: u32, reason: String },
    /// Non-fatal provider message (e.g. a rejected control message); the stream stays open.
    Warning(String),
    /// Unrecoverable (bad key, rejected parameters); the session has ended.
    Fatal(String),
    /// The service's limit or the money on the account ran out; the session has ended.
    Limit(String),
}

pub type SessionFuture = Pin<Box<dyn Future<Output = ()> + Send + 'static>>;

pub trait SttProvider: Send + Sync {
    fn name(&self) -> &'static str;

    /// Builds the session future. It runs until `audio` is closed (then finishes the stream
    /// gracefully) or a fatal error occurs (then sends `SttEvent::Fatal` or `Limit`).
    fn session(
        &self,
        language: SttLanguage,
        audio: mpsc::Receiver<Vec<i16>>,
        events: mpsc::UnboundedSender<SttEvent>,
    ) -> SessionFuture;
}
