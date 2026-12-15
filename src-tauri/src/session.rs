//! Listening session: wires capture → STT → transcript for both speakers and reports state
//! to the UI. Listening starts paused (Deepgram bills streamed audio).

use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager};
use tokio::sync::mpsc;

use crate::{
    audio::{
        AudioChunk,
        capture::{self, AudioDevices, CaptureHandle, Source},
    },
    overlay::{AppState, persist, warn},
    secrets::{self, SecretName},
    settings::{SttProviderKind, SttSettings},
    stt::{
        Speaker, SttEvent, SttLanguage, SttProvider,
        deepgram::DeepgramProvider,
        whisper::{SharedWhisper, WhisperProvider},
        whisper_model,
    },
    transcript::{SegmentView, TranscriptStore},
};

pub const EVT_TRANSCRIPT: &str = "transcript://update";
pub const EVT_TRANSCRIPT_CLEARED: &str = "transcript://cleared";
pub const EVT_LEVEL: &str = "audio://level";
pub const EVT_SESSION: &str = "session://state";

/// Chunks buffered between capture and STT (5 s); older audio is dropped if STT stalls.
const CHANNEL_CAPACITY: usize = 50;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ChannelStatus {
    Off,
    Connecting,
    Live,
    Reconnecting,
    Error,
}

#[derive(Debug, Clone, Serialize)]
pub struct SessionState {
    pub listening: bool,
    pub me: ChannelStatus,
    pub them: ChannelStatus,
}

/// Sends a level reading to every window (status bar meters, setup wizard).
pub fn emit_level(app: &AppHandle, speaker: Speaker, level: f32) {
    let _ = app.emit(EVT_LEVEL, LevelEvent { speaker, level });
}

#[derive(Debug, Clone, Serialize)]
struct LevelEvent {
    speaker: Speaker,
    level: f32,
}

struct Inner {
    listening: bool,
    /// Bumped on every start/stop so a start that awaited model loading can tell it is stale.
    generation: u64,
    captures: HashMap<Speaker, CaptureHandle>,
    status: HashMap<Speaker, ChannelStatus>,
}

/// Managed Tauri state.
pub struct SessionManager {
    inner: Mutex<Inner>,
    transcript: Arc<Mutex<TranscriptStore>>,
}

impl Default for SessionManager {
    fn default() -> Self {
        Self {
            inner: Mutex::new(Inner {
                listening: false,
                generation: 0,
                captures: HashMap::new(),
                status: HashMap::from([
                    (Speaker::Me, ChannelStatus::Off),
                    (Speaker::Them, ChannelStatus::Off),
                ]),
            }),
            transcript: Arc::new(Mutex::new(TranscriptStore::default())),
        }
    }
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|p| p.into_inner())
}

impl SessionManager {
    fn snapshot(&self) -> SessionState {
        let inner = lock(&self.inner);
        let st = |s| inner.status.get(&s).copied().unwrap_or(ChannelStatus::Off);
        SessionState { listening: inner.listening, me: st(Speaker::Me), them: st(Speaker::Them) }
    }

    /// Final transcript text of closed utterances (used by later stages).
    pub fn transcript(&self) -> Arc<Mutex<TranscriptStore>> {
        self.transcript.clone()
    }
}

fn manager(app: &AppHandle) -> tauri::State<'_, SessionManager> {
    app.state::<SessionManager>()
}

fn emit_state(app: &AppHandle) {
    let snapshot = manager(app).snapshot();
    if let Err(e) = app.emit(EVT_SESSION, snapshot) {
        log::error!("failed to emit session state: {e}");
    }
}

fn set_status(app: &AppHandle, speaker: Speaker, status: ChannelStatus) {
    {
        let m = manager(app);
        let mut inner = lock(&m.inner);
        // A stale task must not resurrect a channel after the user paused.
        if !inner.listening && status != ChannelStatus::Off {
            return;
        }
        inner.status.insert(speaker, status);
    }
    emit_state(app);
}

fn speaker_label(speaker: Speaker) -> String {
    crate::i18n::t(match speaker {
        Speaker::Me => "speaker.me",
        Speaker::Them => "speaker.them",
    })
}

/// Which recogniser the channels of one listening run use.
#[derive(Clone)]
enum Engine {
    Deepgram { api_key: String },
    /// Both channels share one decoder state (memory); see `SharedWhisper`.
    Whisper { shared: Arc<SharedWhisper>, vad_model: Option<String> },
}

impl Engine {
    fn provider(&self) -> Box<dyn SttProvider> {
        match self {
            Engine::Deepgram { api_key } => Box::new(DeepgramProvider::new(api_key.clone())),
            Engine::Whisper { shared, vad_model } => {
                Box::new(WhisperProvider::new(shared.clone(), vad_model.clone()))
            }
        }
    }
}

/// After this long paused, the Whisper model and its buffers (~2.6 GB of committed memory,
/// mostly GPU-backed) are released; the next start reloads them in about a second.
const UNLOAD_AFTER_PAUSE: std::time::Duration = std::time::Duration::from_secs(60);

async fn prepare_engine(stt: &SttSettings) -> Result<Engine, String> {
    match stt.provider {
        SttProviderKind::Deepgram => {
            let api_key = secrets::get(SecretName::Deepgram)
                .map_err(|e| crate::i18n::tf("session.err_read_deepgram", &[("e", &e)]))?
                .ok_or_else(|| crate::i18n::t("session.err_no_deepgram"))?;
            Ok(Engine::Deepgram { api_key })
        }
        SttProviderKind::Whisper => {
            // Loading a model takes a second or more and blocks; keep it off async workers.
            let id = stt.whisper_model.clone();
            let shared = tauri::async_runtime::spawn_blocking(move || {
                whisper_model::load(&id).and_then(SharedWhisper::new)
            })
            .await
            .map_err(|e| e.to_string())??;
            let vad_model =
                whisper_model::vad_model_path().map(|p| p.to_string_lossy().into_owned());
            Ok(Engine::Whisper { shared, vad_model })
        }
    }
}

pub async fn start(app: &AppHandle) -> Result<(), String> {
    let generation = {
        let m = manager(app);
        let mut inner = lock(&m.inner);
        if inner.listening {
            return Ok(());
        }
        inner.listening = true;
        inner.generation += 1;
        for status in inner.status.values_mut() {
            *status = ChannelStatus::Connecting;
        }
        inner.generation
    };
    // The main window's level check must not double the meters (or hold the devices).
    crate::audio_test::stop(app);
    emit_state(app);

    let (audio, stt) = {
        let state = app.state::<AppState>();
        let s = lock(&state.settings);
        (s.audio.clone(), s.stt.clone())
    };
    let engine = match prepare_engine(&stt).await {
        Ok(e) => e,
        Err(e) => {
            stop(app);
            return Err(e);
        }
    };
    if lock(&manager(app).inner).generation != generation {
        return Ok(()); // Paused (or restarted) while the engine was loading.
    }

    let channels = [
        (Speaker::Me, Source::Microphone(audio.mic_device), stt.language_me),
        (Speaker::Them, Source::Loopback(audio.output_device), stt.language_them),
    ];
    let mut started = 0;
    for (speaker, source, language) in channels {
        match start_channel(app, speaker, source, language, &engine) {
            Ok(handle) => {
                let m = manager(app);
                lock(&m.inner).captures.insert(speaker, handle);
                started += 1;
            }
            Err(e) => {
                warn(app, crate::i18n::tf("session.err_channel", &[("channel", &speaker_label(speaker)), ("e", &e)]));
                set_status(app, speaker, ChannelStatus::Error);
            }
        }
    }
    if started == 0 {
        stop(app);
        return Err(crate::i18n::t("session.err_no_channels"));
    }
    emit_state(app);
    Ok(())
}

fn start_channel(
    app: &AppHandle,
    speaker: Speaker,
    source: Source,
    language: SttLanguage,
    engine: &Engine,
) -> Result<CaptureHandle, String> {
    let (chunk_tx, mut chunk_rx) = mpsc::channel::<AudioChunk>(CHANNEL_CAPACITY);
    let error_app = app.clone();
    let capture = capture::start(source, chunk_tx, move |e| {
        warn(&error_app, crate::i18n::tf("session.err_audio", &[("channel", &speaker_label(speaker)), ("e", &e)]));
        set_status(&error_app, speaker, ChannelStatus::Error);
    })
    .map_err(|e| e.to_string())?;

    set_status(app, speaker, ChannelStatus::Connecting);
    let (pcm_tx, pcm_rx) = mpsc::channel::<Vec<i16>>(CHANNEL_CAPACITY);
    let (ev_tx, mut ev_rx) = mpsc::unbounded_channel::<SttEvent>();
    let provider = engine.provider();
    log::info!("starting {} STT for {speaker:?} ({language:?})", provider.name());
    tauri::async_runtime::spawn(provider.session(language, pcm_rx, ev_tx));

    // Capture → level meter + STT. Ends when the capture stops; dropping `pcm_tx` then lets
    // the STT session finish the stream gracefully.
    let level_app = app.clone();
    tauri::async_runtime::spawn(async move {
        while let Some(chunk) = chunk_rx.recv().await {
            let _ = level_app.emit(EVT_LEVEL, LevelEvent { speaker, level: chunk.level });
            if pcm_tx.try_send(chunk.samples).is_err() {
                log::warn!("STT for {speaker:?} is lagging; dropping audio");
            }
        }
        let _ = level_app.emit(EVT_LEVEL, LevelEvent { speaker, level: 0.0 });
    });

    // STT events → transcript / status. Ends when the STT session ends.
    let event_app = app.clone();
    let transcript = manager(app).transcript();
    tauri::async_runtime::spawn(async move {
        while let Some(event) = ev_rx.recv().await {
            handle_stt_event(&event_app, &transcript, speaker, event);
        }
    });
    Ok(capture)
}

fn handle_stt_event(
    app: &AppHandle,
    transcript: &Mutex<TranscriptStore>,
    speaker: Speaker,
    event: SttEvent,
) {
    match &event {
        SttEvent::Connected => set_status(app, speaker, ChannelStatus::Live),
        SttEvent::Reconnecting { attempt, reason } => {
            set_status(app, speaker, ChannelStatus::Reconnecting);
            if *attempt == 1 {
                warn(app, crate::i18n::tf("session.reconnecting", &[("channel", &speaker_label(speaker))]));
            }
            log::warn!("STT {speaker:?} reconnecting ({attempt}): {reason}");
        }
        SttEvent::Warning(msg) => warn(app, msg.clone()),
        SttEvent::Fatal(msg) => {
            set_status(app, speaker, ChannelStatus::Error);
            warn(app, format!("STT «{}»: {msg}", speaker_label(speaker)));
        }
        SttEvent::Transcript { .. } | SttEvent::UtteranceEnd | SttEvent::SpeechStarted => {}
    }
    if speaker == Speaker::Them && event == SttEvent::SpeechStarted {
        crate::answer::on_them_speech_started(app);
    }
    let update = lock(transcript).apply(speaker, &event);
    let Some(segment) = update else { return };
    let finished_question =
        (speaker == Speaker::Them && segment.closed).then(|| segment.final_text.clone());
    let finished_line = (segment.closed && !segment.final_text.is_empty())
        .then(|| (segment.speaker, segment.final_text.clone()));
    if let Err(e) = app.emit(EVT_TRANSCRIPT, segment) {
        log::error!("failed to emit transcript update: {e}");
    }
    if let Some(text) = finished_question.filter(|t| !t.is_empty()) {
        crate::answer::on_them_utterance(app, text);
    }
    if let Some((who, text)) = finished_line {
        crate::history::record_segment(app, who, &text);
    }
}

pub fn stop(app: &AppHandle) {
    let captures = {
        let m = manager(app);
        let mut inner = lock(&m.inner);
        inner.listening = false;
        inner.generation += 1;
        for status in inner.status.values_mut() {
            *status = ChannelStatus::Off;
        }
        std::mem::take(&mut inner.captures)
    };
    // Dropping the handles stops capture threads; the STT sessions then close themselves.
    drop(captures);
    emit_state(app);
    schedule_model_unload(app);
}

/// Releases the Whisper model if listening stays paused for `UNLOAD_AFTER_PAUSE`.
fn schedule_model_unload(app: &AppHandle) {
    let generation = lock(&manager(app).inner).generation;
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(UNLOAD_AFTER_PAUSE).await;
        let still_paused = {
            let m = manager(&app);
            let inner = lock(&m.inner);
            !inner.listening && inner.generation == generation
        };
        if still_paused {
            whisper_model::unload();
        }
    });
}

/// Hotkey / button entry point; never blocks the caller.
pub fn toggle(app: &AppHandle) {
    let listening = lock(&manager(app).inner).listening;
    if listening {
        stop(app);
    } else {
        let app = app.clone();
        tauri::async_runtime::spawn(async move {
            if let Err(e) = start(&app).await {
                warn(&app, e);
            }
        });
    }
}

pub fn clear(app: &AppHandle) {
    let m = manager(app);
    lock(&m.transcript).clear();
    crate::answer::on_cleared(app);
    crate::history::new_session(app);
    if let Err(e) = app.emit(EVT_TRANSCRIPT_CLEARED, ()) {
        log::error!("failed to emit transcript clear: {e}");
    }
}

pub fn is_listening(app: &AppHandle) -> bool {
    lock(&manager(app).inner).listening
}

pub fn language_them(app: &AppHandle) -> SttLanguage {
    lock(&app.state::<AppState>().settings).stt.language_them
}

/// Changes the other person's language; a running session restarts only if it really changed.
pub fn set_language_them(app: &AppHandle, language: SttLanguage) {
    {
        let state = app.state::<AppState>();
        let mut s = lock(&state.settings);
        if s.stt.language_them == language {
            return;
        }
        s.stt.language_them = language;
    }
    persist(app);
    restart_if_listening(app);
}

fn restart_if_listening(app: &AppHandle) {
    if lock(&manager(app).inner).listening {
        stop(app);
        let app = app.clone();
        tauri::async_runtime::spawn(async move {
            if let Err(e) = start(&app).await {
                warn(&app, e);
            }
        });
    }
}

// ---- Tauri commands -------------------------------------------------------------------------

#[tauri::command]
pub async fn start_listening(app: AppHandle) -> Result<(), String> {
    start(&app).await
}

#[tauri::command]
pub fn stop_listening(app: AppHandle) {
    stop(&app);
}

#[tauri::command]
pub fn get_session_state(state: tauri::State<'_, SessionManager>) -> SessionState {
    state.snapshot()
}

#[tauri::command]
pub fn get_transcript(state: tauri::State<'_, SessionManager>) -> Vec<SegmentView> {
    lock(&state.transcript).segments()
}

#[tauri::command]
pub fn clear_transcript(app: AppHandle) {
    clear(&app);
}

#[tauri::command]
pub async fn list_audio_devices() -> Result<AudioDevices, String> {
    // Enumeration touches COM and can be slow; keep it off the main thread.
    tauri::async_runtime::spawn_blocking(capture::list_devices)
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| e.to_string())
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AudioConfig {
    pub mic_device: Option<String>,
    pub output_device: Option<String>,
    pub provider: SttProviderKind,
    pub whisper_model: String,
    pub language_me: SttLanguage,
    pub language_them: SttLanguage,
}

#[tauri::command]
pub fn get_audio_config(state: tauri::State<'_, AppState>) -> AudioConfig {
    let s = lock(&state.settings);
    AudioConfig {
        mic_device: s.audio.mic_device.clone(),
        output_device: s.audio.output_device.clone(),
        provider: s.stt.provider,
        whisper_model: s.stt.whisper_model.clone(),
        language_me: s.stt.language_me,
        language_them: s.stt.language_them,
    }
}

#[tauri::command]
pub fn set_audio_config(app: AppHandle, config: AudioConfig) -> Result<(), String> {
    if whisper_model::spec(&config.whisper_model).is_none() {
        return Err(crate::i18n::tf("whisper.err_unknown_model", &[("id", &config.whisper_model)]));
    }
    {
        let state = app.state::<AppState>();
        let mut s = lock(&state.settings);
        s.audio.mic_device = config.mic_device;
        s.audio.output_device = config.output_device;
        s.stt.provider = config.provider;
        s.stt.whisper_model = config.whisper_model;
        s.stt.language_me = config.language_me;
        s.stt.language_them = config.language_them;
    }
    persist(&app);
    crate::readiness::emit(&app);
    restart_if_listening(&app);
    Ok(())
}

// ---- Whisper models -------------------------------------------------------------------------

pub const EVT_MODEL_DOWNLOAD: &str = "whisper://download";

#[derive(Debug, Clone, Serialize)]
struct DownloadProgress {
    id: String,
    received: u64,
    total: u64,
}

static DOWNLOADING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

#[tauri::command]
pub fn list_whisper_models() -> Vec<whisper_model::ModelInfo> {
    whisper_model::list()
}

/// Downloads a model on the user's explicit request; progress goes out as
/// `whisper://download` events. One download at a time.
#[tauri::command]
pub async fn download_whisper_model(app: AppHandle, id: String) -> Result<(), String> {
    use std::sync::atomic::Ordering;
    let spec = whisper_model::spec(&id).ok_or_else(|| crate::i18n::tf("whisper.err_unknown_model", &[("id", &id)]))?;
    if DOWNLOADING.swap(true, Ordering::SeqCst) {
        return Err(crate::i18n::t("session.err_download_busy"));
    }
    let result = whisper_model::download(spec, |received, total| {
        let _ = app.emit(EVT_MODEL_DOWNLOAD, DownloadProgress { id: id.clone(), received, total });
    })
    .await;
    DOWNLOADING.store(false, Ordering::SeqCst);
    crate::readiness::emit(&app);
    result
}
