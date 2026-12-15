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
        echo::EchoGuard,
    },
    overlay::{AppState, persist, warn},
    secrets::{self, SecretName},
    settings::{AudioSettings, SttProviderKind, SttSettings},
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

/// One running channel.
struct Channel {
    /// Dropping it stops the capture; `None` once its device failed.
    capture: Option<CaptureHandle>,
    /// Tells this run of the channel from the previous ones.
    run: u64,
    /// Id of the device in use, when known.
    device: Option<String>,
    /// The user knows that this channel has no device.
    reported: bool,
}

struct Inner {
    listening: bool,
    /// Bumped on every start/stop so a start that awaited model loading can tell it is stale.
    generation: u64,
    channels: HashMap<Speaker, Channel>,
    /// Kept while listening, so that a channel can move to another device.
    engine: Option<Engine>,
    /// Start of the user's utterance in progress (Unix ms).
    me_since: Option<u64>,
    status: HashMap<Speaker, ChannelStatus>,
}

/// Managed Tauri state.
pub struct SessionManager {
    inner: Mutex<Inner>,
    transcript: Arc<Mutex<TranscriptStore>>,
    echo: Mutex<EchoGuard>,
}

impl Default for SessionManager {
    fn default() -> Self {
        Self {
            inner: Mutex::new(Inner {
                listening: false,
                generation: 0,
                channels: HashMap::new(),
                engine: None,
                me_since: None,
                status: HashMap::from([
                    (Speaker::Me, ChannelStatus::Off),
                    (Speaker::Them, ChannelStatus::Off),
                ]),
            }),
            transcript: Arc::new(Mutex::new(TranscriptStore::default())),
            echo: Mutex::new(EchoGuard::default()),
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
pub enum Engine {
    Deepgram { api_key: String },
    /// Both channels share one decoder state (memory); see `SharedWhisper`.
    Whisper { shared: Arc<SharedWhisper>, vad_model: Option<String> },
}

impl Engine {
    pub fn provider(&self) -> Box<dyn SttProvider> {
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

pub async fn prepare_engine(stt: &SttSettings) -> Result<Engine, String> {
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
    crate::practice::interrupt(app);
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
    {
        let m = manager(app);
        let mut inner = lock(&m.inner);
        if inner.generation != generation {
            return Ok(()); // Paused (or restarted) while the engine was loading.
        }
        inner.engine = Some(engine.clone());
        inner.me_since = None;
    }
    *lock(&manager(app).echo) = EchoGuard::default();

    // Unknown devices are left for the watcher to fill in.
    let devices = capture::list_devices().unwrap_or_default();
    let mut started = 0;
    for speaker in [Speaker::Me, Speaker::Them] {
        let device = capture::resolve(side(&devices, speaker), wanted(&audio, speaker)).map(|d| d.id.clone());
        match start_channel(app, speaker, device, &audio, &stt, &engine) {
            Ok(channel) => {
                let m = manager(app);
                lock(&m.inner).channels.insert(speaker, channel);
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

fn side(devices: &AudioDevices, speaker: Speaker) -> &[capture::AudioDeviceInfo] {
    match speaker {
        Speaker::Me => &devices.inputs,
        Speaker::Them => &devices.outputs,
    }
}

fn wanted(audio: &AudioSettings, speaker: Speaker) -> Option<&str> {
    match speaker {
        Speaker::Me => audio.mic_device.as_deref(),
        Speaker::Them => audio.output_device.as_deref(),
    }
}

/// The device of this run of the channel is gone. The watcher finds another one.
fn channel_failed(app: &AppHandle, speaker: Speaker, run: u64, error: &str) {
    log::warn!("{speaker:?} capture stopped: {error}");
    let capture = {
        let m = manager(app);
        let mut inner = lock(&m.inner);
        match inner.channels.get_mut(&speaker) {
            Some(c) if c.run == run => c.capture.take(),
            _ => return,
        }
    };
    // Called from the capture thread itself, which the handle joins when dropped.
    std::thread::spawn(move || drop(capture));
    set_status(app, speaker, ChannelStatus::Reconnecting);
}

/// Moves channels whose device appeared, disappeared or stopped being the default.
pub fn follow_devices(app: &AppHandle, devices: &AudioDevices) {
    let (audio, stt) = {
        let state = app.state::<AppState>();
        let s = lock(&state.settings);
        (s.audio.clone(), s.stt.clone())
    };
    for speaker in [Speaker::Me, Speaker::Them] {
        let target = capture::resolve(side(devices, speaker), wanted(&audio, speaker));
        let (engine, generation, old) = {
            let m = manager(app);
            let mut inner = lock(&m.inner);
            let Some(engine) = inner.engine.clone() else { return };
            let generation = inner.generation;
            let Some(channel) = inner.channels.get_mut(&speaker) else { continue };
            match target {
                Some(t) if channel.capture.is_some() && channel.device.as_deref() == Some(t.id.as_str()) => continue,
                // Which device it took at the start was not known.
                Some(t) if channel.capture.is_some() && channel.device.is_none() => {
                    channel.device = Some(t.id.clone());
                    continue;
                }
                Some(_) => {}
                None if channel.capture.is_some() => continue,
                None => {
                    let first = !std::mem::replace(&mut channel.reported, true);
                    drop(inner);
                    if first {
                        warn(app, crate::i18n::tf("session.no_device", &[("channel", &speaker_label(speaker))]));
                        set_status(app, speaker, ChannelStatus::Error);
                    }
                    continue;
                }
            }
            (engine, generation, channel.capture.take())
        };
        let Some(target) = target else { continue };
        drop(old);
        match start_channel(app, speaker, Some(target.id.clone()), &audio, &stt, &engine) {
            Ok(channel) => {
                let late = {
                    let m = manager(app);
                    let mut inner = lock(&m.inner);
                    if inner.generation == generation { inner.channels.insert(speaker, channel) } else { Some(channel) }
                };
                drop(late);
                crate::overlay::notify(
                    app,
                    crate::i18n::tf("session.device_changed", &[("channel", &speaker_label(speaker)), ("device", &target.name)]),
                );
            }
            // The device may need a moment after it was plugged in: the next round tries again.
            Err(e) => log::warn!("{speaker:?} on {}: {e}", target.name),
        }
    }
}

fn start_channel(
    app: &AppHandle,
    speaker: Speaker,
    device: Option<String>,
    audio: &AudioSettings,
    stt: &SttSettings,
    engine: &Engine,
) -> Result<Channel, String> {
    static RUNS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    let run = RUNS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let chosen = device.clone().or_else(|| wanted(audio, speaker).map(str::to_owned));
    let (source, language) = match speaker {
        Speaker::Me => (Source::Microphone(chosen), stt.language_me),
        Speaker::Them => (Source::Loopback(chosen), stt.language_them),
    };
    let (chunk_tx, mut chunk_rx) = mpsc::channel::<AudioChunk>(CHANNEL_CAPACITY);
    let error_app = app.clone();
    let capture = capture::start(source, chunk_tx, move |e| channel_failed(&error_app, speaker, run, &e))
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
            lock(&manager(&level_app).echo).push(speaker, &chunk.samples, chunk.at_ms);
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
    Ok(Channel { capture: Some(capture), run, device, reported: false })
}

/// What to do with the user's channel when it may be hearing the speakers.
#[derive(Debug, PartialEq)]
enum Verdict {
    Keep,
    /// Not shown yet: it looks like an echo so far.
    Hold,
    /// The utterance is over and was an echo.
    Drop,
}

fn judge(app: &AppHandle, event: &SttEvent) -> Verdict {
    let now = crate::transcript::now_ms();
    let m = manager(app);
    let since = {
        let mut inner = lock(&m.inner);
        let since = *inner.me_since.get_or_insert(now);
        if matches!(event, SttEvent::UtteranceEnd | SttEvent::Transcript { speech_final: true, .. }) {
            inner.me_since = None;
        }
        since
    };
    if !lock(&app.state::<AppState>().settings).audio.drop_echo {
        return Verdict::Keep;
    }
    // Speech is noticed a little after it began.
    let echo = || lock(&m.echo).is_echo(since.saturating_sub(300), now);
    match event {
        SttEvent::Transcript { is_final: false, .. } if echo() => Verdict::Hold,
        SttEvent::UtteranceEnd | SttEvent::Transcript { speech_final: true, .. } if echo() => Verdict::Drop,
        _ => Verdict::Keep,
    }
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
    let speech = matches!(event, SttEvent::Transcript { .. } | SttEvent::UtteranceEnd | SttEvent::SpeechStarted);
    let verdict = if speaker == Speaker::Me && speech { judge(app, &event) } else { Verdict::Keep };
    let update = match verdict {
        Verdict::Keep => lock(transcript).apply(speaker, &event),
        Verdict::Hold => return,
        Verdict::Drop => {
            log::info!("echo of the speakers left out");
            lock(transcript).discard(speaker)
        }
    };
    let Some(segment) = update else { return };
    let finished_question =
        (speaker == Speaker::Them && segment.closed).then(|| segment.final_text.clone());
    let finished_line = segment.closed && !segment.final_text.is_empty();
    if let Err(e) = app.emit(EVT_TRANSCRIPT, segment) {
        log::error!("failed to emit transcript update: {e}");
    }
    if let Some(text) = finished_question.filter(|t| !t.is_empty()) {
        crate::answer::on_them_utterance(app, text);
    }
    if finished_line {
        crate::history::record(app);
    }
}

pub fn stop(app: &AppHandle) {
    let (channels, engine) = {
        let m = manager(app);
        let mut inner = lock(&m.inner);
        inner.listening = false;
        inner.generation += 1;
        for status in inner.status.values_mut() {
            *status = ChannelStatus::Off;
        }
        (std::mem::take(&mut inner.channels), inner.engine.take())
    };
    // Dropping the handles stops capture threads; the STT sessions then close themselves.
    drop(channels);
    drop(engine);
    emit_state(app);
    schedule_model_unload(app);
}

/// Releases the Whisper model if listening stays paused for `UNLOAD_AFTER_PAUSE`.
pub fn schedule_model_unload(app: &AppHandle) {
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
    pub drop_echo: bool,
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
        drop_echo: s.audio.drop_echo,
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
        s.audio.drop_echo = config.drop_echo;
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
