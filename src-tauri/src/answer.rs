//! Answer orchestration: one Claude generation at a time, triggered automatically (the
//! interviewer finished a question), manually (hotkey/button) or for selected text.
//! Events to the UI: `answer://start|delta|done|error`, `presets://changed`.

use std::{
    collections::VecDeque,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
};

use serde::Serialize;
use crate::i18n;
use tauri::{AppHandle, Emitter, Manager, async_runtime::JoinHandle};

use crate::{
    ahead::Prepared,
    conversation::{ContextWindow, is_question},
    llm::{
        claude::Usage,
        models,
        relay::{RelayEvent, relay},
        source::SourceTag,
        prompt::{self, Task, build_request, build_summary_request},
    },
    order::{self, Group},
    overlay::{AppState, warn},
    presets::{Preset, PresetError, PresetStore},
    session::SessionManager,
    settings::{AnswerSettings, AutoSensitivity},
    transcript::now_ms,
};

pub const EVT_START: &str = "answer://start";
pub const EVT_DELTA: &str = "answer://delta";
/// The answer is built on one of the user's stories: `{ id, title }`.
pub const EVT_SOURCE: &str = "answer://source";
/// Another model took over and starts from the beginning: `{ id, model, note }`.
pub const EVT_SWITCHED: &str = "answer://switched";
pub const EVT_DONE: &str = "answer://done";
/// A detected question is waiting out the debounce: `{ question }`, or `null` when it was
/// answered, replaced or cancelled.
pub const EVT_PENDING: &str = "answer://pending";
pub const EVT_ANSWER_SETTINGS: &str = "answer://settings";

#[derive(Debug, Clone, Serialize)]
struct PendingEvent {
    question: String,
}
pub const EVT_ERROR: &str = "answer://error";
/// A small model's first sentence for an answer that is still coming.
pub const EVT_OPENER: &str = "answer://opener";
/// Answers prepared for likely follow-up questions.
pub const EVT_AHEAD: &str = "answer://ahead";

#[derive(Debug, Clone, Serialize)]
struct OpenerEvent {
    id: u64,
    model: String,
    text: String,
}

#[derive(Debug, Clone, Serialize)]
struct AheadEvent {
    id: u64,
    items: Vec<Prepared>,
}
pub const EVT_PRESETS: &str = "presets://changed";

/// Wait this long after the interviewer stops before answering (they may continue).
const AUTO_DEBOUNCE: std::time::Duration = std::time::Duration::from_millis(600);

#[derive(Debug, Clone, Copy, Serialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum Trigger {
    Auto,
    Manual,
    Selection,
    Screenshot,
    /// A typed question or a quick action under an answer.
    Ask,
}

#[derive(Debug, Clone, Serialize)]
struct StartEvent {
    id: u64,
    trigger: Trigger,
    preset: String,
    model: String,
    question: Option<String>,
    /// Prepared ahead, shown at once.
    prepared: bool,
}

#[derive(Debug, Clone, Serialize)]
struct DeltaEvent {
    id: u64,
    text: String,
}

#[derive(Debug, Clone, Serialize)]
struct SourceEvent {
    id: u64,
    title: String,
}

#[derive(Debug, Clone, Serialize)]
struct SwitchedEvent {
    id: u64,
    model: String,
    note: String,
}

#[derive(Debug, Clone, Serialize)]
struct DoneEvent {
    id: u64,
    stop_reason: Option<String>,
    stopped: bool,
    usage: Usage,
}

#[derive(Debug, Clone, Serialize)]
struct ErrorEvent {
    id: u64,
    message: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct PresetsSnapshot {
    presets: Vec<Preset>,
    active_id: String,
    models: Vec<ModelOption>,
}

#[derive(Debug, Clone, Serialize)]
struct ModelOption {
    id: &'static str,
    label: String,
}

/// Whether a finished interviewer utterance should start an automatic answer.
pub fn should_auto_answer(settings: &AnswerSettings, text: &str) -> bool {
    if !settings.auto || text.trim().is_empty() {
        return false;
    }
    match settings.sensitivity {
        AutoSensitivity::Questions => is_question(text),
        AutoSensitivity::Any => text.split_whitespace().count() >= 2,
    }
}

/// What an answer was asked with, to ask it again.
struct Asked {
    id: u64,
    trigger: Trigger,
    task: Task,
    question: Option<String>,
    images: Vec<String>,
}

/// The overlay keeps as many answers.
const MAX_ASKED: usize = 50;
/// Screenshots are big; only the latest requests keep theirs.
const MAX_ASKED_IMAGES: usize = 3;

fn remember(asked: &mut VecDeque<Asked>, new: Asked) {
    asked.push_back(new);
    if asked.len() > MAX_ASKED {
        asked.pop_front();
    }
    for old in asked.iter_mut().rev().filter(|a| !a.images.is_empty()).skip(MAX_ASKED_IMAGES) {
        old.images = Vec::new();
    }
}

struct Inner {
    next_id: u64,
    asked: VecDeque<Asked>,
    current: Option<(u64, JoinHandle<()>)>,
    /// Bumped on every interviewer speech start / utterance; a pending auto answer fires
    /// only if it is still the latest.
    debounce_token: u64,
    window: ContextWindow,
    summarising: bool,
    /// The quick first sentence and the answers ahead of the current answer.
    side: Vec<JoinHandle<()>>,
    /// Answers to likely follow-up questions, and the model that wrote them.
    prepared: Vec<Prepared>,
    prepared_by: &'static str,
}

pub struct AnswerManager {
    inner: Mutex<Inner>,
    presets: Mutex<PresetStore>,
}

impl AnswerManager {
    pub fn load() -> Self {
        Self {
            inner: Mutex::new(Inner {
                next_id: 0,
                asked: VecDeque::new(),
                current: None,
                debounce_token: 0,
                window: ContextWindow::default(),
                summarising: false,
                side: Vec::new(),
                prepared: Vec::new(),
                prepared_by: "",
            }),
            presets: Mutex::new(load_presets()),
        }
    }
}

/// Loads presets; untouched starters follow the interface language (it may have changed).
fn load_presets() -> PresetStore {
    let mut store = PresetStore::load(&crate::presets::default_path());
    if store.relocalize_starters(i18n::current())
        && let Err(e) = store.save()
    {
        log::warn!("presets: {e}");
    }
    store
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|p| p.into_inner())
}

fn manager(app: &AppHandle) -> tauri::State<'_, AnswerManager> {
    app.state::<AnswerManager>()
}

fn answer_settings(app: &AppHandle) -> AnswerSettings {
    let state = app.state::<AppState>();
    let s = lock(&state.settings);
    s.answer.clone()
}

// ---- triggers from the session --------------------------------------------------------------

/// The interviewer started speaking: a pending automatic answer is no longer wanted.
pub fn on_them_speech_started(app: &AppHandle) {
    let m = manager(app);
    lock(&m.inner).debounce_token += 1;
}

/// The interviewer finished an utterance.
pub fn on_them_utterance(app: &AppHandle, text: String) {
    let settings = answer_settings(app);
    if !should_auto_answer(&settings, &text) {
        return;
    }
    let tracker = app.state::<crate::cost::CostTracker>();
    if tracker.snapshot().over(settings.session_budget_usd) {
        if tracker.take_budget_warning(settings.session_budget_usd) {
            warn(app, i18n::tf("cost.budget_reached", &[("usd", &format!("{:.2}", settings.session_budget_usd))]));
        }
        return;
    }
    let token = {
        let m = manager(app);
        let mut inner = lock(&m.inner);
        inner.debounce_token += 1;
        inner.debounce_token
    };
    emit(app, EVT_PENDING, Some(PendingEvent { question: text.clone() }));
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(AUTO_DEBOUNCE).await;
        let still_latest = lock(&manager(&app).inner).debounce_token == token;
        if still_latest {
            emit(&app, EVT_PENDING, None::<PendingEvent>);
            let prepared = {
                let m = manager(&app);
                let mut inner = lock(&m.inner);
                crate::ahead::pick(&inner.prepared, &text).map(|i| inner.prepared.remove(i))
            };
            // A new question replaces whatever is being answered.
            match prepared {
                Some(p) => show_prepared(&app, text, p, Trigger::Auto),
                None => start(&app, Trigger::Auto, Task::Question { question: text.clone() }, Some(text), Vec::new()),
            }
        }
    });
}

/// What a conversation was answered with, to bring it back.
pub struct Kept {
    window: ContextWindow,
    asked: VecDeque<Asked>,
}

impl Kept {
    pub fn is_empty(&self) -> bool {
        self.asked.is_empty()
    }
}

/// The transcript was cleared: stop answering and forget the context.
pub fn take(app: &AppHandle) -> Kept {
    stop(app);
    let m = manager(app);
    let mut inner = lock(&m.inner);
    inner.prepared.clear();
    Kept { window: std::mem::take(&mut inner.window), asked: std::mem::take(&mut inner.asked) }
}

/// The transcript is back, with what was said since behind it: the old boundaries still hold.
pub fn put_back(app: &AppHandle, mut old: Kept) {
    let m = manager(app);
    let mut inner = lock(&m.inner);
    old.asked.append(&mut inner.asked);
    inner.asked = old.asked;
    inner.window = old.window;
}

// ---- generation -----------------------------------------------------------------------------

fn active_preset(app: &AppHandle) -> Preset {
    let m = manager(app);
    let p = lock(&m.presets);
    p.active().clone()
}

/// No model can answer: there is no key for any of them.
fn no_model(app: &AppHandle, trigger: Trigger) {
    // Auto answers stay quiet: the overlay already shows this (readiness).
    if trigger != Trigger::Auto {
        crate::overlay::warn_with(app, i18n::t("answer.err_no_key"), Some("setup"));
    }
}

fn start(app: &AppHandle, trigger: Trigger, task: Task, question: Option<String>, images: Vec<String>) {
    let preset = active_preset(app);
    let mut candidates = order::plan(app, Group::Live, &preset.model);
    for c in &mut candidates {
        c.effort = prompt::effort(&preset, &task, c.effort);
    }
    let Some(first) = candidates.first().map(|c| c.model) else {
        return no_model(app, trigger);
    };
    let lines = conversation_lines(app);
    let settings = answer_settings(app);
    // Answers to be said aloud get a quick first line and answers ahead.
    let spoken = matches!(task, Task::Question { .. } | Task::Recent { .. } | Task::Selection { .. });

    let m = manager(app);
    let mut inner = lock(&m.inner);
    let (body, titles) = base_body(app, &preset, &mut inner, &lines, &task, &images, settings.theses);
    let ahead_base = (settings.ahead && spoken).then(|| base_body(app, &preset, &mut inner, &lines, &task, &[], false).0);
    stop_current(app, &mut inner);
    inner.next_id += 1;
    let id = inner.next_id;
    emit(
        app,
        EVT_START,
        StartEvent { id, trigger, preset: preset.name.clone(), model: first.label.into(), question: question.clone(), prepared: false },
    );
    let started = Arc::new(AtomicBool::new(false));
    if settings.opener && spoken && !order::is_small(first) {
        let handle = spawn_opener(app, id, prompt::opener_request(body.clone()), started.clone());
        inner.side.push(handle);
    }

    let task_app = app.clone();
    let preset_name = preset.name.clone();
    let history_question = history_question(&task);
    remember(&mut inner.asked, Asked { id, trigger, task, question, images });
    let handle = tauri::async_runtime::spawn(async move {
        let delta_app = task_app.clone();
        let mut full_text = String::new();
        let mut tag = SourceTag::new(titles.clone());
        let fail_app = task_app.clone();
        let result = relay(&candidates, &body, true, |m, e| order::model_failed(&fail_app, m, e), |event| match event {
                RelayEvent::Text(text) => {
                    let chunk = tag.push(&text);
                    if let Some(title) = chunk.source {
                        emit(&delta_app, EVT_SOURCE, SourceEvent { id, title });
                    }
                    if !chunk.text.is_empty() {
                        started.store(true, Ordering::Relaxed);
                        full_text.push_str(&chunk.text);
                        emit(&delta_app, EVT_DELTA, DeltaEvent { id, text: chunk.text });
                    }
                }
                RelayEvent::Switched { from, to, error, had_text } => {
                    full_text.clear();
                    tag = SourceTag::new(titles.clone());
                    let key = if had_text { "switch.rewritten" } else { "switch.answered" };
                    let note = i18n::tf(key, &[("to", &to.label), ("from", &from.label), ("reason", &order::reason(error))]);
                    emit(&delta_app, EVT_SWITCHED, SwitchedEvent { id, model: to.label.into(), note });
                }
            })
            .await;
        let held = tag.finish();
        if !held.is_empty() {
            full_text.push_str(&held);
            emit(&task_app, EVT_DELTA, DeltaEvent { id, text: held });
        }
        crate::history::record_answer(&task_app, &preset_name, history_question.as_deref(), &prompt::strip_theses(&full_text));
        match result {
            Ok(done) => {
                let outcome = done.outcome;
                crate::cost::add(&task_app, done.model.id, &outcome.usage);
                log::info!(
                    "answer {id} ({}): {:?}, in {} (cache read {}, write {}), out {}",
                    done.model.id,
                    outcome.stop_reason,
                    outcome.usage.input_tokens,
                    outcome.usage.cache_read_input_tokens,
                    outcome.usage.cache_creation_input_tokens,
                    outcome.usage.output_tokens
                );
                emit(
                    &task_app,
                    EVT_DONE,
                    DoneEvent { id, stop_reason: outcome.stop_reason, stopped: false, usage: outcome.usage },
                );
                if let Some(base) = ahead_base.filter(|_| !full_text.trim().is_empty()) {
                    spawn_ahead(&task_app, id, base, crate::llm::prompt::strip_theses(&full_text));
                }
            }
            Err(e) => {
                let message = e.map(|e| e.to_string()).unwrap_or_default();
                emit(&task_app, EVT_ERROR, ErrorEvent { id, message });
            }
        }
        finish(&task_app, id);
        maybe_summarise(&task_app);
    });
    inner.current = Some((id, handle));
}

/// What was said so far: the part that will not change and the part that still may.
fn conversation_lines(app: &AppHandle) -> (Vec<prompt::TranscriptLine>, Vec<prompt::TranscriptLine>) {
    let session = app.state::<SessionManager>();
    let store = session.transcript();
    let t = lock(&store);
    (t.closed_lines(), t.open_lines())
}

/// The request for an answer to `task`, and the titles of the stories it may rely on.
fn base_body(
    app: &AppHandle,
    preset: &Preset,
    inner: &mut Inner,
    lines: &(Vec<prompt::TranscriptLine>, Vec<prompt::TranscriptLine>),
    task: &Task,
    images: &[String],
    theses: bool,
) -> (serde_json::Value, Vec<String>) {
    let mut ctx = inner.window.build(&lines.0, &lines.1);
    ctx.theses = theses;
    let profile = app.state::<crate::profile::ProfileStore>().get();
    let interview = app.state::<crate::interviews::InterviewStore>().active().and_then(|i| i.prompt_text());
    let stories = app.state::<crate::stories::StoryStore>().all();
    let context: Vec<String> = [interview, crate::stories::prompt_text(&stories)].into_iter().flatten().collect();
    let context = (!context.is_empty()).then(|| context.join("\n\n"));
    let titles = if preset.use_profile {
        stories.into_iter().filter(|s| s.usable()).map(|s| s.title).collect()
    } else {
        Vec::new()
    };
    (build_request(preset, Some(&profile), context.as_deref(), &ctx, task, images), titles)
}

/// Stops the answer being written and what runs beside it.
fn stop_current(app: &AppHandle, inner: &mut Inner) {
    if let Some((old_id, handle)) = inner.current.take() {
        handle.abort();
        emit(app, EVT_DONE, DoneEvent { id: old_id, stop_reason: None, stopped: true, usage: Usage::default() });
    }
    for handle in inner.side.drain(..) {
        handle.abort();
    }
}

/// A small model's first sentence, shown until the answer itself starts arriving.
fn spawn_opener(app: &AppHandle, id: u64, body: serde_json::Value, started: Arc<AtomicBool>) -> JoinHandle<()> {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let candidates = order::plan_summary(&app);
        let mut text = String::new();
        let mut model = candidates.first().map(|c| c.model.label).unwrap_or_default();
        let result = relay(&candidates, &body, false, |m, e| order::model_failed(&app, m, e), |e| match e {
            RelayEvent::Text(t) => {
                text.push_str(&t);
                // Too late: the answer itself is on screen.
                if !started.load(Ordering::Relaxed) {
                    emit(&app, EVT_OPENER, OpenerEvent { id, model: model.into(), text: text.clone() });
                }
            }
            RelayEvent::Switched { to, .. } => {
                text.clear();
                model = to.label;
            }
        })
        .await;
        if let Ok(done) = result {
            crate::cost::add(&app, done.model.id, &done.outcome.usage);
        }
    })
}

/// After an answer: likely follow-up questions with short answers, kept for the next question.
fn spawn_ahead(app: &AppHandle, id: u64, base: serde_json::Value, answer: String) {
    let app2 = app.clone();
    let handle = tauri::async_runtime::spawn(async move {
        let app = app2;
        let body = prompt::ahead_request(base, &answer);
        let candidates = order::plan_summary(&app);
        let mut text = String::new();
        let result = relay(&candidates, &body, false, |m, e| order::model_failed(&app, m, e), |e| match e {
            RelayEvent::Text(t) => text.push_str(&t),
            RelayEvent::Switched { .. } => text.clear(),
        })
        .await;
        let Ok(done) = result else { return };
        crate::cost::add(&app, done.model.id, &done.outcome.usage);
        let items = crate::ahead::parse(&text);
        if items.is_empty() {
            log::warn!("answers ahead: nothing usable came back");
            return;
        }
        {
            let m = manager(&app);
            let mut inner = lock(&m.inner);
            inner.prepared = items.clone();
            inner.prepared_by = done.model.label;
        }
        emit(&app, EVT_AHEAD, AheadEvent { id, items });
    });
    lock(&manager(app).inner).side.push(handle);
}

/// Shows an answer prepared ahead at once, as if it had just been written. `trigger`: Auto when
/// the interviewer asked it (it may wait while the last answer is read), Ask when picked.
fn show_prepared(app: &AppHandle, question: String, p: Prepared, trigger: Trigger) {
    let preset = active_preset(app);
    let ahead = answer_settings(app).ahead;
    let lines = conversation_lines(app);
    let task = Task::Question { question: question.clone() };
    let id = {
        let m = manager(app);
        let mut inner = lock(&m.inner);
        stop_current(app, &mut inner);
        inner.prepared.clear();
        inner.next_id += 1;
        let id = inner.next_id;
        let model = i18n::tf("answer.prepared_by", &[("model", &inner.prepared_by)]);
        emit(app, EVT_START, StartEvent { id, trigger, preset: preset.name.clone(), model, question: Some(question.clone()), prepared: true });
        emit(app, EVT_DELTA, DeltaEvent { id, text: p.answer.clone() });
        emit(app, EVT_DONE, DoneEvent { id, stop_reason: None, stopped: false, usage: Usage::default() });
        remember(&mut inner.asked, Asked { id, trigger, task: task.clone(), question: Some(question.clone()), images: Vec::new() });
        let base = ahead.then(|| base_body(app, &preset, &mut inner, &lines, &task, &[], false).0);
        drop(inner);
        crate::history::record_answer(app, &preset.name, Some(&question), &p.answer);
        if let Some(base) = base {
            spawn_ahead(app, id, base, p.answer.clone());
        }
        id
    };
    log::info!("answer {id}: prepared ahead");
}

/// Shows one of the answers prepared ahead (the overlay's list).
#[tauri::command]
pub fn answer_prepared(app: AppHandle, index: usize) -> Result<(), String> {
    let p = {
        let m = manager(&app);
        let mut inner = lock(&m.inner);
        if index >= inner.prepared.len() {
            return Err(i18n::t("answer.prepared_gone"));
        }
        inner.prepared.remove(index)
    };
    show_prepared(&app, p.question.clone(), p, Trigger::Ask);
    Ok(())
}

/// What the history file names as the question for an answer.
fn history_question(task: &Task) -> Option<String> {
    match task {
        Task::Question { question } => Some(question.clone()),
        Task::Selection { text } => Some(text.clone()),
        Task::FollowUp { question, .. } => Some(question.clone()),
        Task::Screenshot { note, .. } => Some(match note {
            Some(n) => i18n::tf("history.screenshot_note", &[("note", n)]),
            None => i18n::t("history.screenshot"),
        }),
        Task::Recent { .. } => None,
    }
}

fn finish(app: &AppHandle, id: u64) {
    let m = manager(app);
    let mut inner = lock(&m.inner);
    if inner.current.as_ref().is_some_and(|(cur, _)| *cur == id) {
        inner.current = None;
    }
}

/// Folds old transcript into the summary in the background when the verbatim part is large.
fn maybe_summarise(app: &AppHandle) {
    let closed = {
        let session = app.state::<SessionManager>();
        let store = session.transcript();
        let t = lock(&store);
        t.closed_lines()
    };
    let job = {
        let m = manager(app);
        let mut inner = lock(&m.inner);
        if inner.summarising {
            return;
        }
        let Some(job) = inner.window.pending_summary(&closed) else { return };
        inner.summarising = true;
        job
    };
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let body = build_summary_request(job.previous.as_deref(), &job.lines);
        let mut text = String::new();
        let candidates = order::plan_summary(&app);
        let result = relay(&candidates, &body, false, |m, e| order::model_failed(&app, m, e), |e| match e {
            RelayEvent::Text(t) => text.push_str(&t),
            RelayEvent::Switched { .. } => text.clear(),
        })
        .await;
        let m = manager(&app);
        let mut inner = lock(&m.inner);
        inner.summarising = false;
        match result {
            Ok(done) => {
                crate::cost::add(&app, done.model.id, &done.outcome.usage);
                if text.trim().is_empty() {
                    log::warn!("summary came back empty");
                } else {
                    inner.window.apply_summary(job.upto, text);
                }
            }
            Err(e) => log::warn!("summary failed: {}", e.map(|e| e.to_string()).unwrap_or_default()),
        }
    });
}

pub fn stop(app: &AppHandle) {
    cancel_pending(app);
    let current = {
        let m = manager(app);
        let mut inner = lock(&m.inner);
        inner.debounce_token += 1;
        for handle in inner.side.drain(..) {
            handle.abort();
        }
        inner.current.take()
    };
    if let Some((id, handle)) = current {
        handle.abort();
        emit(app, EVT_DONE, DoneEvent { id, stop_reason: None, stopped: true, usage: Usage::default() });
    }
}

fn emit<T: Serialize + Clone>(app: &AppHandle, event: &str, payload: T) {
    if let Err(e) = app.emit(event, payload) {
        log::error!("failed to emit {event}: {e}");
    }
}

// ---- presets --------------------------------------------------------------------------------

fn snapshot(store: &PresetStore) -> PresetsSnapshot {
    PresetsSnapshot {
        presets: store.list().to_vec(),
        active_id: store.active().id.clone(),
        models: models::MODELS.iter().map(|m| ModelOption { id: m.id, label: m.label.into() }).collect(),
    }
}

/// Applies a change to the presets, saves them and tells the UI.
fn change_presets<T>(
    app: &AppHandle,
    f: impl FnOnce(&mut PresetStore) -> Result<T, PresetError>,
) -> Result<T, String> {
    let m = manager(app);
    let mut store = lock(&m.presets);
    let out = f(&mut store).map_err(|e| e.to_string())?;
    if let Err(e) = store.save() {
        warn(app, i18n::tf("answer.err_save_presets", &[("e", &e)]));
    }
    emit(app, EVT_PRESETS, snapshot(&store));
    Ok(out)
}

/// Interface language changed: starter presets the user never edited switch with it.
pub fn relocalize_presets(app: &AppHandle) {
    let _ = change_presets(app, |s| {
        s.relocalize_starters(i18n::current());
        Ok(())
    });
}

pub fn cycle_preset(app: &AppHandle, delta: i32) {
    let _ = change_presets(app, |s| {
        s.cycle(delta);
        Ok(())
    });
}

/// Drops the detected question that is still waiting to be answered (Esc / ✕ in the overlay).
pub fn cancel_pending(app: &AppHandle) {
    lock(&manager(app).inner).debounce_token += 1;
    emit(app, EVT_PENDING, None::<PendingEvent>);
}

// ---- Tauri commands -------------------------------------------------------------------------

/// A typed question or quick action; `previous` is the answer shown (for "shorter", "example"…).
#[tauri::command]
pub fn ask(app: AppHandle, question: String, previous: Option<String>) -> Result<(), String> {
    let question = question.trim().to_string();
    if question.is_empty() {
        return Ok(());
    }
    // A screenshot waiting to be sent goes with the question (the 📷 button in the ask field).
    if crate::screenshot::has_pending(&app) && send_pending_screenshots(&app, Some(question.clone())) {
        return Ok(());
    }
    let previous = previous.filter(|p| !p.trim().is_empty());
    start(&app, Trigger::Ask, Task::FollowUp { question: question.clone(), previous }, Some(question), Vec::new());
    Ok(())
}

/// Asks for the answer again, with the conversation and the preset as they are now.
#[tauri::command]
pub fn regenerate_answer(app: AppHandle, id: u64) -> Result<(), String> {
    let again = {
        let m = manager(&app);
        let inner = lock(&m.inner);
        inner
            .asked
            .iter()
            .find(|a| a.id == id)
            .map(|a| (a.trigger, a.task.clone(), a.question.clone(), a.images.clone()))
    };
    let (trigger, task, question, images) = again.ok_or_else(|| i18n::t("answer.err_too_old"))?;
    if trigger == Trigger::Screenshot && images.is_empty() {
        return Err(i18n::t("answer.err_too_old"));
    }
    // Asked for by hand, whatever started it the first time: a missing key must be reported.
    let trigger = if trigger == Trigger::Auto { Trigger::Manual } else { trigger };
    start(&app, trigger, task, question, images);
    Ok(())
}

#[tauri::command]
pub fn cancel_pending_answer(app: AppHandle) {
    cancel_pending(&app);
}

/// Sends the pending screenshots together, with an optional note.
pub fn send_pending_screenshots(app: &AppHandle, note: Option<String>) -> bool {
    // Without a key they stay where they are: taking them again would cost the user time.
    if !crate::screenshot::has_pending(app) {
        return false;
    }
    if order::usable_models(app, Group::Live, &active_preset(app).model).is_empty() {
        no_model(app, Trigger::Screenshot);
        return true;
    }
    let images: Vec<String> = crate::screenshot::take_pending(app).into_iter().map(|i| i.jpeg_base64).collect();
    if images.is_empty() {
        return false;
    }
    let note = note.filter(|n| !n.trim().is_empty());
    let code = lock(&app.state::<AppState>().settings).screenshot.code;
    start(app, Trigger::Screenshot, Task::Screenshot { note: note.clone(), code }, note, images);
    true
}

#[tauri::command]
pub fn send_screenshot(app: AppHandle, note: Option<String>) -> Result<(), String> {
    if send_pending_screenshots(&app, note) { Ok(()) } else { Err(i18n::t("shot.err_nothing_to_send")) }
}

/// Manual answer: a pending screenshot first, then the selected transcript text, else the
/// last N seconds of conversation.
#[tauri::command]
pub fn answer_now(app: AppHandle, selection: Option<String>) {
    if crate::screenshot::has_pending(&app) && send_pending_screenshots(&app, None) {
        return;
    }
    match selection.filter(|s| !s.trim().is_empty()) {
        Some(text) => start(&app, Trigger::Selection, Task::Selection { text: text.clone() }, Some(text), Vec::new()),
        None => {
            let window_ms = u64::from(answer_settings(&app).manual_window_secs) * 1000;
            let excerpt = {
                let session = app.state::<SessionManager>();
                let store = session.transcript();
                let t = lock(&store);
                prompt::format_lines(&t.lines_since(now_ms().saturating_sub(window_ms)))
            };
            start(&app, Trigger::Manual, Task::Recent { excerpt }, None, Vec::new());
        }
    }
}

#[tauri::command]
pub fn stop_answer(app: AppHandle) {
    stop(&app);
}

#[tauri::command]
pub fn get_answer_settings(state: tauri::State<'_, AppState>) -> AnswerSettings {
    lock(&state.settings).answer.clone()
}

/// A key for answers came: the "no key" banner may show again if it ever goes missing.
pub fn key_added(app: &AppHandle) {
    let saved = {
        let state = app.state::<AppState>();
        let mut s = lock(&state.settings);
        if s.answer.key_banner {
            return;
        }
        s.answer.key_banner = true;
        s.answer.clone()
    };
    crate::overlay::persist(app);
    emit(app, EVT_ANSWER_SETTINGS, saved);
}

#[tauri::command]
pub fn set_answer_settings(app: AppHandle, settings: AnswerSettings) {
    let budget = if settings.session_budget_usd.is_finite() { settings.session_budget_usd.clamp(0.0, 1000.0) } else { 0.0 };
    let saved = AnswerSettings {
        manual_window_secs: settings.manual_window_secs.clamp(10, 600),
        pace_after_secs: settings.pace_after_secs.clamp(60, 300),
        session_budget_usd: budget,
        ..settings
    };
    lock(&app.state::<AppState>().settings).answer = saved.clone();
    crate::overlay::persist(&app);
    if !saved.auto {
        cancel_pending(&app);
    }
    if !saved.ahead {
        lock(&manager(&app).inner).prepared.clear();
    }
    emit(&app, EVT_ANSWER_SETTINGS, saved);
}

#[tauri::command]
pub fn get_presets(state: tauri::State<'_, AnswerManager>) -> PresetsSnapshot {
    snapshot(&lock(&state.presets))
}

#[tauri::command]
pub fn save_preset(app: AppHandle, preset: Preset) -> Result<(), String> {
    change_presets(&app, |s| s.upsert(preset))
}

#[tauri::command]
pub fn new_preset_id() -> String {
    crate::presets::new_id()
}

#[tauri::command]
pub fn delete_preset(app: AppHandle, id: String) -> Result<(), String> {
    change_presets(&app, |s| s.delete(&id))
}

#[tauri::command]
pub fn duplicate_preset(app: AppHandle, id: String) -> Result<Preset, String> {
    change_presets(&app, |s| s.duplicate(&id))
}

pub fn active_preset_id(app: &AppHandle) -> String {
    let m = manager(app);
    let presets = lock(&m.presets);
    presets.active().id.clone()
}

#[tauri::command]
pub fn set_active_preset(app: AppHandle, id: String) -> Result<(), String> {
    change_presets(&app, |s| s.set_active(&id))
}

/// Writes every preset to one file in Documents; returns its path.
#[tauri::command]
pub fn export_presets(app: AppHandle) -> Result<String, String> {
    let json = {
        let m = manager(&app);
        let store = lock(&m.presets);
        crate::presets::to_share(store.list())
    };
    let name = chrono::Local::now().format("presets-%Y-%m-%d_%H-%M-%S.json").to_string();
    crate::export::write_file(&app, &name, &json)
}

/// What a preset file holds; nothing is changed.
#[tauri::command]
pub fn read_presets(app: AppHandle, text: String) -> Result<Vec<crate::presets::Incoming>, String> {
    let m = manager(&app);
    let store = lock(&m.presets);
    store.incoming(&text).map(|all| all.into_iter().map(|(i, _)| i).collect())
}

/// Adds the chosen presets of a file (by position) next to the user's own; returns how many.
#[tauri::command]
pub fn import_presets(app: AppHandle, text: String, chosen: Vec<usize>) -> Result<usize, String> {
    let incoming = {
        let m = manager(&app);
        let store = lock(&m.presets);
        store.incoming(&text)?
    };
    change_presets(&app, |s| s.import(incoming, &chosen))
}

#[tauri::command]
pub fn reset_presets(app: AppHandle) -> Result<(), String> {
    change_presets(&app, |s| {
        s.reset();
        Ok(())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_latest_requests_and_images_are_remembered() {
        let mut asked = VecDeque::new();
        for id in 0..60 {
            let images = if id % 2 == 0 { vec!["img".to_string(); 2] } else { Vec::new() };
            remember(&mut asked, Asked { id, trigger: Trigger::Screenshot, task: Task::Screenshot { note: None, code: false }, question: None, images });
        }
        assert_eq!((asked.len(), asked[0].id), (MAX_ASKED, 10));
        let with_image: Vec<u64> = asked.iter().filter(|a| !a.images.is_empty()).map(|a| a.id).collect();
        assert_eq!(with_image, [54, 56, 58]);
    }

    #[test]
    fn auto_answers_questions_only_by_default() {
        let s = AnswerSettings::default();
        assert!(should_auto_answer(&s, "Що таке замикання в JavaScript?"));
        assert!(!should_auto_answer(&s, "Добре, дякую, зрозуміло."));
        assert!(!should_auto_answer(&s, "   "));
    }

    #[test]
    fn any_sensitivity_answers_every_real_phrase() {
        let s = AnswerSettings { sensitivity: AutoSensitivity::Any, ..AnswerSettings::default() };
        assert!(should_auto_answer(&s, "Добре, дякую, зрозуміло."));
        assert!(!should_auto_answer(&s, "Ага"));
    }

    #[test]
    fn auto_off_never_answers() {
        let s = AnswerSettings { auto: false, ..AnswerSettings::default() };
        assert!(!should_auto_answer(&s, "Що таке замикання?"));
    }
}
