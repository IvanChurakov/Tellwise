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
    It,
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

impl SttLanguage {
    /// The languages that can be spoken; `Auto` picks among some of them.
    pub const SPOKEN: [SttLanguage; 4] = [SttLanguage::Uk, SttLanguage::En, SttLanguage::No, SttLanguage::It];

    /// ISO 639-1, as Deepgram and Whisper name it.
    pub fn code(self) -> Option<&'static str> {
        match self {
            SttLanguage::Uk => Some("uk"),
            SttLanguage::En => Some("en"),
            SttLanguage::No => Some("no"),
            SttLanguage::It => Some("it"),
            SttLanguage::Auto => None,
        }
    }
}

/// The languages "Auto" picks among (settings › Audio); read when a session starts.
static AUTO: std::sync::RwLock<Vec<SttLanguage>> = std::sync::RwLock::new(Vec::new());

pub const DEFAULT_AUTO: [SttLanguage; 3] = [SttLanguage::Uk, SttLanguage::En, SttLanguage::No];

/// Spoken languages only, each once, in the app's order; never empty.
pub fn normalise_auto(list: &[SttLanguage]) -> Vec<SttLanguage> {
    let kept: Vec<SttLanguage> = SttLanguage::SPOKEN.into_iter().filter(|l| list.contains(l)).collect();
    if kept.is_empty() { DEFAULT_AUTO.to_vec() } else { kept }
}

pub fn set_auto(list: &[SttLanguage]) {
    *AUTO.write().unwrap_or_else(|p| p.into_inner()) = normalise_auto(list);
}

pub fn auto() -> Vec<SttLanguage> {
    let list = AUTO.read().unwrap_or_else(|p| p.into_inner()).clone();
    if list.is_empty() { DEFAULT_AUTO.to_vec() } else { list }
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
