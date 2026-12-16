//! What the app still needs before listening and answering work, so the overlay can say so
//! up front instead of failing on use. Re-emitted whenever keys, the engine or models change.

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};

use crate::{
    order::{self, Group},
    overlay::AppState,
    secrets::{self, SecretName},
    settings::SttProviderKind,
    stt::whisper_model,
};

pub const EVT_READINESS: &str = "readiness://changed";

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Readiness {
    /// The engine that would listen now, or the first wanted one if none can.
    pub provider: SttProviderKind,
    pub deepgram_key: bool,
    pub google_key: bool,
    pub anthropic_key: bool,
    pub whisper_model_ready: bool,
    /// Whether ▶ can start transcription with any of the engines that are on.
    pub listen_ready: bool,
    /// The model that would answer now and the key it needs; `None`: no key for any of them.
    pub answer_model: Option<&'static str>,
    pub answer_key: Option<SecretName>,
    /// Preparation, debrief and practice have a model with a key.
    pub prep_ready: bool,
}

fn has_key(name: SecretName) -> bool {
    matches!(secrets::get(name), Ok(Some(_)))
}

pub fn current(app: &AppHandle) -> Readiness {
    let (wanted, whisper) = {
        let state = app.state::<AppState>();
        let s = state.settings.lock().unwrap_or_else(|p| p.into_inner());
        (s.stt.provider, s.stt.whisper_model.clone())
    };
    let engine = order::usable_engines(app).first().copied();
    let model = order::usable_models(app, Group::Live, "").first().copied();
    Readiness {
        provider: engine.unwrap_or(wanted),
        deepgram_key: has_key(SecretName::Deepgram),
        google_key: has_key(SecretName::Google),
        anthropic_key: has_key(SecretName::Anthropic),
        whisper_model_ready: whisper_model::list().iter().any(|m| m.id == whisper && m.downloaded),
        listen_ready: engine.is_some(),
        answer_model: model.map(|m| m.label),
        answer_key: model.map(|m| m.provider.key()),
        prep_ready: !order::usable_models(app, Group::Prep, "").is_empty(),
    }
}

pub fn emit(app: &AppHandle) {
    let _ = app.emit(EVT_READINESS, current(app));
}

#[tauri::command]
pub fn get_readiness(app: AppHandle) -> Readiness {
    current(&app)
}
