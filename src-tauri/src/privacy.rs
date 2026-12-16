//! "Delete all my data": API keys, saved session history, interview cards, stories and the
//! profile.
//! Settings and presets stay (they hold no personal data).

use tauri::{AppHandle, Emitter, Manager};

use crate::{
    profile::{EVT_PROFILE, Profile, ProfileStore},
    secrets::{self, SecretName},
};

#[tauri::command]
pub fn delete_all_data(app: AppHandle) -> Result<(), String> {
    let mut errors = Vec::new();
    for name in [SecretName::Anthropic, SecretName::Deepgram, SecretName::Google] {
        if let Err(e) = secrets::delete(name) {
            errors.push(e.to_string());
        }
    }
    let sessions = crate::history::sessions_dir();
    match std::fs::remove_dir_all(&sessions) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => errors.push(format!("{}: {e}", sessions.display())),
        _ => {}
    }
    crate::history::forget(&app);
    crate::session::forget_cleared(&app);
    crate::practice::close(&app);
    if let Err(e) = app.state::<ProfileStore>().clear() {
        errors.push(e.to_string());
    }
    if let Err(e) = app.state::<crate::interviews::InterviewStore>().clear() {
        errors.push(e.to_string());
    }
    if let Err(e) = app.state::<crate::stories::StoryStore>().clear() {
        errors.push(e.to_string());
    }
    crate::stories::emit(&app);
    crate::interviews::emit(&app);
    let _ = app.emit(EVT_PROFILE, Profile::default());
    crate::order::changed(&app);
    if errors.is_empty() { Ok(()) } else { Err(errors.join("; ")) }
}
