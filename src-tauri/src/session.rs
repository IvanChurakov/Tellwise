//! Listening session: wires capture → STT → transcript for both speakers and reports state
//! to the UI. Listening starts paused (Deepgram bills streamed audio).

use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
};

use futures_util::{
    FutureExt,
    future::{BoxFuture, Shared},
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
    order::{self, Why},
    overlay::{AppState, persist, warn},
    secrets::{self, SecretName},
    settings::{AudioSettings, SttProviderKind, SttSettings},
    stt::{
        Speaker, SttEvent, SttLanguage, SttProvider,
        deepgram::DeepgramProvider,
        gemini::GeminiProvider,
        whisper::{SharedWhisper, WhisperProvider},
        whisper_model,
    },
    transcript::{SegmentView, TranscriptStore, now_ms},
};

pub const EVT_TRANSCRIPT: &str = "transcript://update";
/// Payload: whether it can be undone.
pub const EVT_TRANSCRIPT_CLEARED: &str = "transcript://cleared";
/// Payload: the whole transcript.
pub const EVT_TRANSCRIPT_RESTORED: &str = "transcript://restored";
pub const EVT_LEVEL: &str = "audio://level";
pub const EVT_SESSION: &str = "session://state";

/// Chunks buffered between capture and STT (5 s); older audio is dropped if STT stalls.
const CHANNEL_CAPACITY: usize = 50;
/// The same while another engine is loading after a failure (30 s; Whisper may need 10).
const LOADING_CAPACITY: usize = 300;
/// After so many failed reconnections another engine takes over, if there is one.
const GIVE_UP_AFTER: u32 = 3;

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
    /// How long this conversation was listened to before `since_ms`, and (while listening)
    /// since when (Unix ms).
    pub listened_ms: u64,
    pub since_ms: Option<u64>,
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
    /// Known once it has loaded.
    engine: Option<SttProviderKind>,
}

struct Inner {
    listening: bool,
    listened_ms: u64,
    since_ms: Option<u64>,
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
    cleared: Mutex<Option<Cleared>>,
}

/// A conversation that was cleared a moment ago, in case it was a slip.
struct Cleared {
    token: u64,
    transcript: TranscriptStore,
    answers: crate::answer::Kept,
    history: crate::history::Current,
    cost: (crate::cost::SessionCost, bool),
    listened_ms: u64,
}

/// How long "Undo" is offered; then the conversation is gone for good.
const UNDO_FOR: std::time::Duration = std::time::Duration::from_secs(30);

impl Default for SessionManager {
    fn default() -> Self {
        Self {
            inner: Mutex::new(Inner {
                listening: false,
                listened_ms: 0,
                since_ms: None,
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
            cleared: Mutex::new(None),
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
        SessionState { listening: inner.listening, listened_ms: inner.listened_ms, since_ms: inner.since_ms, me: st(Speaker::Me), them: st(Speaker::Them) }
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
    Gemini { api_key: String },
    /// Both channels share one decoder state (memory); see `SharedWhisper`.
    Whisper { shared: Arc<SharedWhisper>, vad_model: Option<String> },
}

impl Engine {
    pub fn kind(&self) -> SttProviderKind {
        match self {
            Engine::Deepgram { .. } => SttProviderKind::Deepgram,
            Engine::Gemini { .. } => SttProviderKind::Gemini,
            Engine::Whisper { .. } => SttProviderKind::Whisper,
        }
    }

    pub fn provider(&self) -> Box<dyn SttProvider> {
        match self {
            Engine::Deepgram { api_key } => Box::new(DeepgramProvider::new(api_key.clone())),
            Engine::Gemini { api_key } => Box::new(GeminiProvider::new(api_key.clone())),
            Engine::Whisper { shared, vad_model } => {
                Box::new(WhisperProvider::new(shared.clone(), vad_model.clone()))
            }
        }
    }
}

/// After this long paused, the Whisper model and its buffers (~2.6 GB of committed memory,
/// mostly GPU-backed) are released; the next start reloads them in about a second.
const UNLOAD_AFTER_PAUSE: std::time::Duration = std::time::Duration::from_secs(60);

async fn prepare_engine(kind: SttProviderKind, stt: &SttSettings) -> Result<Engine, String> {
    match kind {
        SttProviderKind::Gemini => {
            let api_key = secrets::get(SecretName::Google)
                .map_err(|e| e.to_string())?
                .ok_or_else(|| crate::i18n::t("session.err_no_google"))?;
            Ok(Engine::Gemini { api_key })
        }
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

/// The first engine in the user's order that can start.
pub async fn choose_engine(app: &AppHandle) -> Result<Engine, String> {
    let stt = {
        let state = app.state::<AppState>();
        lock(&state.settings).stt.clone()
    };
    let mut kinds = order::usable_engines(app);
    if kinds.is_empty() {
        kinds.push(stt.provider); // Explains what it lacks.
    }
    let mut first_error = None;
    for kind in kinds {
        match prepare_engine(kind, &stt).await {
            Ok(engine) => return Ok(engine),
            Err(e) => {
                log::warn!("{kind:?} cannot start: {e}");
                first_error.get_or_insert(e);
            }
        }
    }
    Err(first_error.unwrap_or_default())
}

/// An engine that may still be loading; audio waits for it.
type ComingEngine = Shared<BoxFuture<'static, Option<Engine>>>;

fn at_once(engine: Engine) -> ComingEngine {
    std::future::ready(Some(engine)).boxed().shared()
}

pub async fn start(app: &AppHandle) -> Result<(), String> {
    let generation = {
        let m = manager(app);
        let mut inner = lock(&m.inner);
        if inner.listening {
            return Ok(());
        }
        inner.listening = true;
        inner.since_ms = Some(now_ms());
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
    let engine = match choose_engine(app).await {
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
        match start_channel(app, speaker, device, &audio, &stt, at_once(engine.clone())) {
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
        match start_channel(app, speaker, Some(target.id.clone()), &audio, &stt, at_once(engine)) {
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
    engine: ComingEngine,
) -> Result<Channel, String> {
    static RUNS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    let run = RUNS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let kind = engine.peek().and_then(|e| e.as_ref().map(Engine::kind));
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
    // While the engine is loading, words wait here instead of being lost.
    let capacity = if engine.peek().is_some() { CHANNEL_CAPACITY } else { LOADING_CAPACITY };
    let (pcm_tx, pcm_rx) = mpsc::channel::<Vec<i16>>(capacity);
    let (ev_tx, mut ev_rx) = mpsc::unbounded_channel::<SttEvent>();
    let engine_app = app.clone();
    tauri::async_runtime::spawn(async move {
        let Some(engine) = engine.await else { return };
        let provider = engine.provider();
        log::info!("starting {} STT for {speaker:?} ({language:?})", provider.name());
        if let Some(c) = lock(&manager(&engine_app).inner).channels.get_mut(&speaker) {
            c.engine = Some(engine.kind());
        }
        provider.session(language, pcm_rx, ev_tx).await;
    });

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
            // A run that was replaced may still deliver its last words, but not its troubles.
            let trouble = matches!(event, SttEvent::Fatal(_) | SttEvent::Limit(_) | SttEvent::Reconnecting { .. } | SttEvent::Connected);
            if trouble && !is_current(&event_app, speaker, run) {
                continue;
            }
            handle_stt_event(&event_app, &transcript, speaker, event);
        }
    });
    Ok(Channel { capture: Some(capture), run, device, reported: false, engine: kind })
}

fn is_current(app: &AppHandle, speaker: Speaker, run: u64) -> bool {
    // A run that is not listed yet has just started: Whisper is ready at once.
    lock(&manager(app).inner).channels.get(&speaker).is_none_or(|c| c.run <= run)
}

/// The engine behind `speaker` failed: both channels move to the next one in the user's order.
/// They listen on at once, and the new engine catches up when it is ready. Returns false if
/// there is no other engine.
fn next_engine(app: &AppHandle, speaker: Speaker, why: Why) -> bool {
    let (failed, generation) = {
        let m = manager(app);
        let inner = lock(&m.inner);
        // Nothing is known while the next engine is loading: it has already been taken care of.
        let listed = inner.channels.get(&speaker).map(|c| c.engine.or(inner.engine.as_ref().map(Engine::kind)));
        let Some(failed) = listed.flatten() else { return true };
        (failed, inner.generation)
    };
    let others: Vec<SttProviderKind> =
        order::usable_engines(app).into_iter().filter(|k| *k != failed && order::engine_works(app, *k)).collect();
    if others.is_empty() {
        if why != Why::Busy {
            order::engine_failed(app, failed, why);
        }
        return false;
    }
    let old = {
        let m = manager(app);
        let mut inner = lock(&m.inner);
        if inner.generation != generation {
            return true;
        }
        inner.engine = None; // The device watcher waits too.
        std::mem::take(&mut inner.channels)
    };
    order::engine_failed(app, failed, why);

    let (audio, stt) = {
        let state = app.state::<AppState>();
        let s = lock(&state.settings);
        (s.audio.clone(), s.stt.clone())
    };
    let devices: HashMap<Speaker, Option<String>> = old.iter().map(|(s, c)| (*s, c.device.clone())).collect();
    // Dropping the captures ends the old sessions, which then deliver their last words.
    std::thread::spawn(move || drop(old));

    let loading_app = app.clone();
    let loading_stt = stt.clone();
    let coming: ComingEngine = async move {
        for kind in others {
            match prepare_engine(kind, &loading_stt).await {
                Ok(engine) => {
                    let m = manager(&loading_app);
                    let mut inner = lock(&m.inner);
                    if inner.generation != generation {
                        return None; // Paused meanwhile.
                    }
                    inner.engine = Some(engine.clone());
                    drop(inner);
                    let reason = crate::i18n::t(match why {
                        Why::Limit => "switch.limit",
                        Why::BadKey => "switch.key",
                        Why::Busy => "switch.network",
                    });
                    crate::overlay::notify(
                        &loading_app,
                        crate::i18n::tf("switch.voice", &[("to", &order::engine_name(kind)), ("from", &order::engine_name(failed)), ("reason", &reason)]),
                    );
                    return Some(engine);
                }
                Err(e) => log::warn!("{kind:?} cannot take over: {e}"),
            }
        }
        if lock(&manager(&loading_app).inner).generation == generation {
            stop(&loading_app);
            warn(&loading_app, crate::i18n::t("session.err_no_engine"));
        }
        None
    }
    .boxed()
    .shared();
    // Load even if no channel could be started.
    tauri::async_runtime::spawn(coming.clone());

    for (speaker, device) in devices {
        match start_channel(app, speaker, device, &audio, &stt, coming.clone()) {
            Ok(channel) => {
                let late = {
                    let m = manager(app);
                    let mut inner = lock(&m.inner);
                    if inner.generation == generation { inner.channels.insert(speaker, channel) } else { Some(channel) }
                };
                drop(late);
            }
            Err(e) => {
                warn(app, crate::i18n::tf("session.err_channel", &[("channel", &speaker_label(speaker)), ("e", &e)]));
                set_status(app, speaker, ChannelStatus::Error);
            }
        }
    }
    true
}

/// The user reordered the engines: listen with the first one that works now.
pub fn engine_order_changed(app: &AppHandle) {
    let current = lock(&manager(app).inner).engine.as_ref().map(Engine::kind);
    if current.is_some() && order::usable_engines(app).first().copied() != current {
        restart_if_listening(app);
    }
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
            if *attempt == GIVE_UP_AFTER {
                next_engine(app, speaker, Why::Busy);
            }
        }
        SttEvent::Warning(msg) => warn(app, msg.clone()),
        SttEvent::Fatal(msg) | SttEvent::Limit(msg) => {
            let why = if matches!(event, SttEvent::Limit(_)) { Why::Limit } else { Why::BadKey };
            if !next_engine(app, speaker, why) {
                set_status(app, speaker, ChannelStatus::Error);
                warn(app, format!("STT «{}»: {msg}", speaker_label(speaker)));
            }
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
        if let Some(since) = inner.since_ms.take() {
            inner.listened_ms += now_ms().saturating_sub(since);
        }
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
    let transcript = lock(&m.transcript).take();
    let answers = crate::answer::take(app);
    let can_undo = !transcript.is_empty() || !answers.is_empty();
    let listened_ms = {
        let mut inner = lock(&m.inner);
        let since = inner.since_ms;
        if since.is_some() {
            inner.since_ms = Some(now_ms());
        }
        std::mem::take(&mut inner.listened_ms) + since.map_or(0, |s| now_ms().saturating_sub(s))
    };
    static TOKENS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let token = TOKENS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let cleared = Cleared {
        token,
        transcript,
        answers,
        history: crate::history::new_session(app),
        cost: crate::cost::take(app),
        listened_ms,
    };
    // An empty conversation must not push out the one that can still be brought back.
    if can_undo {
        *lock(&m.cleared) = Some(cleared);
        let app = app.clone();
        tauri::async_runtime::spawn(async move {
            tokio::time::sleep(UNDO_FOR).await;
            let m = manager(&app);
            let mut kept = lock(&m.cleared);
            if kept.as_ref().is_some_and(|c| c.token == token) {
                *kept = None;
            }
        });
    }
    if let Err(e) = app.emit(EVT_TRANSCRIPT_CLEARED, can_undo) {
        log::error!("failed to emit transcript clear: {e}");
    }
    emit_state(app);
}

/// Nothing of a cleared conversation may stay ("Delete all my data").
pub fn forget_cleared(app: &AppHandle) {
    *lock(&manager(app).cleared) = None;
}

/// "Undo" after clearing: the conversation is back, with what was said since.
#[tauri::command]
pub fn restore_conversation(app: AppHandle) -> Result<(), String> {
    let m = manager(&app);
    let old = lock(&m.cleared).take().ok_or_else(|| crate::i18n::t("session.err_restore"))?;
    let segments = {
        let mut t = lock(&m.transcript);
        t.put_back(old.transcript);
        t.segments()
    };
    lock(&m.inner).listened_ms += old.listened_ms;
    crate::answer::put_back(&app, old.answers);
    crate::cost::put_back(&app, old.cost);
    crate::history::put_back(&app, old.history);
    let _ = app.emit(EVT_TRANSCRIPT_RESTORED, segments);
    emit_state(&app);
    Ok(())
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
    #[serde(default)]
    pub auto_languages: Vec<SttLanguage>,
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
        auto_languages: s.stt.auto_languages.clone(),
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
        s.order.put_first(config.provider);
        s.stt.provider = config.provider;
        s.stt.whisper_model = config.whisper_model;
        s.stt.language_me = config.language_me;
        s.stt.language_them = config.language_them;
        s.stt.auto_languages = crate::stt::normalise_auto(&config.auto_languages);
        crate::stt::set_auto(&s.stt.auto_languages);
    }
    persist(&app);
    order::changed(&app);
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
    order::changed(&app);
    result
}
