//! Setup wizard's audio check: both channels captured without transcription, levels sent as
//! the usual `audio://level` events, plus a test tone for the call-audio channel.

use std::sync::Mutex;

use tauri::{AppHandle, Manager};
use tokio::sync::mpsc;

use crate::{
    audio::{
        AudioChunk,
        capture::{self, CaptureHandle, Source},
    },
    session,
    stt::Speaker,
};

/// Both capture handles while a check runs; dropping them stops capture.
#[derive(Default)]
pub struct AudioTest(Mutex<Option<(CaptureHandle, CaptureHandle)>>);

fn lock(t: &AudioTest) -> std::sync::MutexGuard<'_, Option<(CaptureHandle, CaptureHandle)>> {
    t.0.lock().unwrap_or_else(|p| p.into_inner())
}

fn start_one(app: &AppHandle, speaker: Speaker, source: Source) -> Result<CaptureHandle, String> {
    let (tx, mut rx) = mpsc::channel::<AudioChunk>(64);
    let handle = capture::start(source, tx, |e| log::warn!("audio check: {e}")).map_err(|e| e.to_string())?;
    let level_app = app.clone();
    tauri::async_runtime::spawn(async move {
        while let Some(chunk) = rx.recv().await {
            session::emit_level(&level_app, speaker, chunk.level);
        }
        session::emit_level(&level_app, speaker, 0.0);
    });
    Ok(handle)
}

/// Stops listening (one capture per device at a time) and starts the check.
#[tauri::command]
pub fn start_audio_test(app: AppHandle, mic: Option<String>, output: Option<String>) -> Result<(), String> {
    session::stop(&app);
    start(&app, mic, output)
}

/// The main window's level meters: like the wizard's check, but never interrupts a session
/// (whose own levels feed the meters then).
#[tauri::command]
pub fn start_preflight_audio(app: AppHandle, mic: Option<String>, output: Option<String>) -> Result<(), String> {
    if session::is_listening(&app) {
        return Ok(());
    }
    start(&app, mic, output)
}

fn start(app: &AppHandle, mic: Option<String>, output: Option<String>) -> Result<(), String> {
    stop(app);
    let me = start_one(app, Speaker::Me, Source::Microphone(mic))?;
    let them = start_one(app, Speaker::Them, Source::Loopback(output))?;
    *lock(&app.state::<AudioTest>()) = Some((me, them));
    Ok(())
}

pub fn stop(app: &AppHandle) {
    let taken = lock(&app.state::<AudioTest>()).take();
    drop(taken);
}

#[tauri::command]
pub fn stop_audio_test(app: AppHandle) {
    stop(&app);
}

#[tauri::command]
pub fn play_test_tone(output: Option<String>) -> Result<(), String> {
    capture::play_test_tone(output, 1200).map_err(|e| e.to_string())
}
