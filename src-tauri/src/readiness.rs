//! What the app still needs before listening and answering work, so the overlay can say so
//! up front instead of failing on use. Re-emitted whenever keys, the engine or models change.

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};

use crate::{
    overlay::AppState,
    secrets::{self, SecretName},
    settings::SttProviderKind,
    stt::whisper_model,
};

pub const EVT_READINESS: &str = "readiness://changed";

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Readiness {
    pub provider: SttProviderKind,
    pub deepgram_key: bool,
    pub anthropic_key: bool,
    pub whisper_model_ready: bool,
    /// `can_listen()`, precomputed for the overlay.
    pub listen_ready: bool,
}

impl Readiness {
    /// Whether ▶ can start transcription with the chosen engine.
    pub fn can_listen(&self) -> bool {
        match self.provider {
            SttProviderKind::Deepgram => self.deepgram_key,
            SttProviderKind::Whisper => self.whisper_model_ready,
        }
    }
}

fn has_key(name: SecretName) -> bool {
    matches!(secrets::get(name), Ok(Some(_)))
}

pub fn current(app: &AppHandle) -> Readiness {
    let (provider, model) = {
        let state = app.state::<AppState>();
        let s = state.settings.lock().unwrap_or_else(|p| p.into_inner());
        (s.stt.provider, s.stt.whisper_model.clone())
    };
    let mut r = Readiness {
        provider,
        deepgram_key: has_key(SecretName::Deepgram),
        anthropic_key: has_key(SecretName::Anthropic),
        whisper_model_ready: whisper_model::list().iter().any(|m| m.id == model && m.downloaded),
        listen_ready: false,
    };
    r.listen_ready = r.can_listen();
    r
}

pub fn emit(app: &AppHandle) {
    let _ = app.emit(EVT_READINESS, current(app));
}

#[tauri::command]
pub fn get_readiness(app: AppHandle) -> Readiness {
    current(&app)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn r(provider: SttProviderKind, deepgram_key: bool, whisper_model_ready: bool) -> Readiness {
        Readiness { provider, deepgram_key, anthropic_key: false, whisper_model_ready, listen_ready: false }
    }

    #[test]
    fn listening_needs_what_the_chosen_engine_needs() {
        assert!(r(SttProviderKind::Deepgram, true, false).can_listen());
        assert!(!r(SttProviderKind::Deepgram, false, true).can_listen());
        assert!(r(SttProviderKind::Whisper, false, true).can_listen());
        assert!(!r(SttProviderKind::Whisper, true, false).can_listen());
    }
}
