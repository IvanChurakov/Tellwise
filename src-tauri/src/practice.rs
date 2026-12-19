//! Practice: the user answers interview questions aloud, one recording per answer, and gets a
//! review of each. Duration and filler words are computed here; the rest is Claude's, as JSON by
//! schema. A run lives in memory and is saved as a conversation only if history is on.

use std::{
    collections::HashSet,
    sync::{Arc, Mutex},
    time::Duration,
};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tauri::{AppHandle, Emitter, Manager};
use tokio::sync::mpsc;

use crate::{
    audio::{
        AudioChunk,
        capture::{self, CaptureHandle, Source},
    },
    debrief::{self, Debrief, Weak},
    history::{self, Line, Recorder, Session, SessionCard},
    i18n,
    interviews::{self, Interview, InterviewStore},
    order::{self, Why},
    overlay::{AppState, warn},
    prep::{self, DraftQuestion, Topic, ask_quick, ensure_model, object, request},
    profile::{Profile, ProfileStore},
    session::{self, Engine},
    stories::{Story, StoryStore},
    stt::{Speaker, SttEvent, SttLanguage},
    transcript::{TranscriptStore, now_ms},
};

pub const EVT_HEARD: &str = "practice://heard";

/// Audio buffered between capture and recognition (5 s).
const CHANNEL_CAPACITY: usize = 50;
/// How long "Done" waits for the recogniser's last words.
const FINISH_TIMEOUT: Duration = Duration::from_secs(20);
const MAX_PLANNED: usize = 15;
const SHORT_MS: u64 = 15_000;
const LONG_MS: u64 = 120_000;

/// A question to practise.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Item {
    /// The card's question it came from.
    pub question_id: Option<String>,
    pub topic: Topic,
    pub question: String,
}

fn key(question: &str) -> String {
    question.trim().to_lowercase()
}

// ---- numbers computed here ------------------------------------------------------------------

/// Never anything but fillers.
const FILLERS: &[&str] = &[
    "um", "umm", "uh", "uhh", "uhm", "erm", "hmm", "eh", "ehm", "ehh", "mmh", "øh", "øhm", "ем", "емм", "е-е", "е-е-е", "ее", "еее", "гм", "ну", "коротше",
];
/// Ordinary words too: they count only between punctuation marks ("and, like, look").
const SET_OFF_FILLERS: &[&str] = &[
    "like", "you know", "i mean", "basically", "actually", "literally", "kind of", "sort of", "er", "liksom", "altså", "på en måte", "ikke sant", "cioè", "tipo", "diciamo", "praticamente", "insomma", "allora", "типу", "значить",
    "в принципі", "власне", "як би", "скажімо так", "так би мовити", "знаєте", "розумієте",
];

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Filler {
    pub word: String,
    pub count: usize,
}

/// Filler words in the recognised text, the most frequent first.
fn fillers(text: &str) -> Vec<Filler> {
    // Dashes written as separate tokens only mark a pause.
    let tokens: Vec<(String, bool)> = text
        .split_whitespace()
        .map(|t| {
            let core = t.trim_matches(|c: char| !c.is_alphanumeric()).to_lowercase();
            (core, t.ends_with(|c: char| !c.is_alphanumeric()))
        })
        .collect();
    let mut found: Vec<Filler> = Vec::new();
    let mut count = |word: &str| match found.iter_mut().find(|f| f.word == word) {
        Some(f) => f.count += 1,
        None => found.push(Filler { word: word.to_owned(), count: 1 }),
    };
    for (n, (core, _)) in tokens.iter().enumerate() {
        if FILLERS.contains(&core.as_str()) {
            count(core);
            continue;
        }
        let after_pause = n == 0 || tokens[n - 1].1;
        let phrase = SET_OFF_FILLERS.iter().find(|p| {
            let words: Vec<&str> = p.split(' ').collect();
            let Some(part) = tokens.get(n..n + words.len()) else { return false };
            let closed = part.iter().position(|t| t.1) == Some(words.len() - 1);
            after_pause && closed && part.iter().zip(&words).all(|(t, w)| t.0 == *w)
        });
        if let Some(p) = phrase {
            count(p);
        }
    }
    found.sort_by_key(|f| std::cmp::Reverse(f.count));
    found
}

/// Filler words in what the user said (the overlay's pace hint).
#[tauri::command]
pub fn count_fillers(text: String) -> Vec<Filler> {
    fillers(&text)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Length {
    Short,
    Ok,
    Long,
}

fn length(ms: u64) -> Length {
    match ms {
        ..SHORT_MS => Length::Short,
        SHORT_MS..=LONG_MS => Length::Ok,
        _ => Length::Long,
    }
}

/// An answer as it was heard, with everything known without Claude.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Heard {
    /// Empty: no speech was recognised.
    pub text: String,
    pub duration_ms: u64,
    pub length: Length,
    pub fillers: Vec<Filler>,
    /// Often enough to be worth mentioning.
    pub many_fillers: bool,
}

fn heard(text: String, duration_ms: u64) -> Heard {
    let fillers = fillers(&text);
    let total: usize = fillers.iter().map(|f| f.count).sum();
    // At least two, and more than one per 40 seconds.
    let many_fillers = total >= 2 && total as u64 * 40_000 > duration_ms;
    Heard { text, duration_ms, length: length(duration_ms), fillers, many_fillers }
}

// ---- what Claude returns --------------------------------------------------------------------

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Mark {
    pub ok: bool,
    pub note: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Review {
    pub point: Mark,
    pub structure: Mark,
    pub specifics: Mark,
    /// Good enough for a real interview.
    pub strong: bool,
    /// The verdict in a few words, for the list at the end.
    pub gist: String,
    /// The verdict and the one thing to change.
    pub lead: String,
    /// A better answer; missing facts are asked for in [brackets].
    pub better: String,
}

fn review_schema() -> Value {
    let text = json!({ "type": "string" });
    let mark = object(json!({ "ok": { "type": "boolean" }, "note": text }));
    object(json!({
        "point": mark, "structure": mark, "specifics": mark,
        "strong": { "type": "boolean" }, "gist": text, "lead": text, "better": text,
    }))
}

#[derive(Debug, Deserialize)]
struct Planned {
    from: i64,
    topic: Topic,
    question: String,
}

#[derive(Debug, Deserialize)]
struct Plan {
    questions: Vec<Planned>,
}

fn plan_schema() -> Value {
    let question = object(json!({
        "from": { "type": "integer", "description": "Number of the question in the list, or 0 for a new one" },
        "topic": { "type": "string", "enum": ["technical", "experience", "company"] },
        "question": { "type": "string" },
    }));
    object(json!({ "questions": { "type": "array", "items": question } }))
}

#[derive(Debug, Deserialize)]
struct RawSummary {
    summary: String,
}

// ---- requests -------------------------------------------------------------------------------

fn plan_request(profile: &Profile, stories: &[Story], card: &Interview, count: usize, asked: &[String]) -> Value {
    let me = i18n::t("speaker.me");
    let system = debrief::context(i18n::tf("prompt.practice_plan_system", &[("me", &me)]), profile, stories, Some(card));
    let bullets = |list: Vec<String>| if list.is_empty() { "-".to_owned() } else { list.join("\n") };
    let known = card.prep.iter().enumerate().map(|(n, q)| format!("{}. {}", n + 1, q.question.trim())).collect();
    let asked = asked.iter().map(|q| format!("- {}", q.trim())).collect();
    let language = i18n::t(match card.language_them {
        SttLanguage::Uk => "prompt.practice_lang_uk",
        SttLanguage::En => "prompt.practice_lang_en",
        SttLanguage::No => "prompt.practice_lang_no",
        SttLanguage::It => "prompt.practice_lang_it",
        SttLanguage::Auto => "prompt.practice_lang_auto",
    });
    let task = i18n::tf(
        "prompt.practice_plan_task",
        &[("count", &count), ("language", &language), ("known", &bullets(known)), ("asked", &bullets(asked))],
    );
    request(system, profile.document_blocks(), task, plan_schema(), 6_000)
}

/// Questions from the card keep their own words and id; repeats are dropped.
fn resolve_plan(plan: Plan, card: &Interview, count: usize, asked: &[String]) -> Vec<Item> {
    let mut seen: HashSet<String> = asked.iter().map(|q| key(q)).collect();
    plan.questions
        .into_iter()
        .map(|p| {
            let known = usize::try_from(p.from - 1).ok().and_then(|n| card.prep.get(n));
            match known {
                Some(q) => Item { question_id: Some(q.id.clone()), topic: q.topic, question: q.question.trim().to_owned() },
                None => Item { question_id: None, topic: p.topic, question: p.question.trim().to_owned() },
            }
        })
        .filter(|i| !i.question.is_empty() && seen.insert(key(&i.question)))
        .take(count)
        .collect()
}

fn review_request(profile: &Profile, stories: &[Story], card: &Interview, item: &Item, answer: &Heard) -> Value {
    let me = i18n::t("speaker.me");
    let system = debrief::context(i18n::tf("prompt.practice_system", &[("me", &me)]), profile, stories, Some(card));
    let seconds = answer.duration_ms / 1000;
    let mut task = i18n::tf(
        "prompt.practice_task",
        &[("me", &me), ("question", &item.question.trim()), ("seconds", &seconds), ("answer", &answer.text)],
    );
    let draft = find(card, item).map(|q| q.answer.trim()).filter(|a| !a.is_empty());
    if let Some(draft) = draft {
        task.push_str(&format!("\n\n{}", i18n::tf("prompt.practice_draft", &[("draft", &draft)])));
    }
    request(system, profile.document_blocks(), task, review_schema(), 5_000)
}

fn summary_request(card: &SessionCard, attempts: &[Attempt]) -> Value {
    let me = i18n::t("speaker.me");
    let reviews: Vec<String> = attempts
        .iter()
        .filter_map(|a| a.review.as_ref().map(|r| (a, r)))
        .map(|(a, r)| format!("- {}\n  {} {}. {}", a.item.question, if r.strong { "[+]" } else { "[-]" }, r.gist, r.lead))
        .collect();
    let role = [card.role.trim(), card.company.trim()].join(", ");
    let task = i18n::tf("prompt.practice_summary_task", &[("role", &role), ("reviews", &reviews.join("\n"))]);
    let schema = object(json!({ "summary": { "type": "string" } }));
    request(i18n::tf("prompt.practice_system", &[("me", &me)]), Vec::new(), task, schema, 2_000)
}

/// The card's question an item stands for.
fn find<'a>(card: &'a Interview, item: &Item) -> Option<&'a prep::PrepQuestion> {
    card.prep
        .iter()
        .find(|q| item.question_id.as_deref() == Some(q.id.as_str()))
        .or_else(|| card.prep.iter().find(|q| key(&q.question) == key(&item.question)))
}

// ---- weak places ----------------------------------------------------------------------------

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Sources {
    /// Answers that went badly in conversations or in practice.
    pub weak: Vec<Item>,
    /// Questions of the card without a draft.
    pub undrafted: Vec<Item>,
}

/// `sessions`: this card's, newest first. A question practised since is judged by that practice.
fn sources(card: &Interview, sessions: &[Session]) -> Sources {
    let mut seen = HashSet::new();
    let mut weak = Vec::new();
    for s in sessions {
        let Some(d) = &s.debrief else { continue };
        for w in &d.weak {
            if !w.question.trim().is_empty() && seen.insert(key(&w.question)) {
                let mut item = Item { question_id: None, topic: w.topic, question: w.question.trim().to_owned() };
                item.question_id = find(card, &item).map(|q| q.id.clone());
                weak.push(item);
            }
        }
        if s.practice {
            seen.extend(s.lines.iter().filter(|l| l.speaker == Speaker::Them).map(|l| key(&l.text)));
        }
    }
    let undrafted = card
        .prep
        .iter()
        .filter(|q| !q.question.trim().is_empty() && q.answer.trim().is_empty())
        .filter(|q| !weak.iter().any(|w| w.question_id.as_deref() == Some(q.id.as_str())))
        .map(|q| Item { question_id: Some(q.id.clone()), topic: q.topic, question: q.question.trim().to_owned() })
        .collect();
    Sources { weak, undrafted }
}

// ---- a run ----------------------------------------------------------------------------------

#[derive(Debug, Clone)]
struct Attempt {
    item: Item,
    heard: Heard,
    ended_ms: u64,
    review: Option<Review>,
}

#[derive(Debug, Clone, Default)]
struct Run {
    card: SessionCard,
    language: SttLanguage,
    attempts: Vec<Attempt>,
    summary: String,
    /// Set once the run is in the history.
    saved: Option<String>,
}

impl Run {
    /// Another try at the same question replaces the first.
    fn add(&mut self, attempt: Attempt) {
        self.attempts.retain(|a| key(&a.item.question) != key(&attempt.item.question));
        self.attempts.push(attempt);
    }

    /// The run as a conversation, its reviews as a debrief.
    fn session(&self) -> Session {
        let lines: Vec<Line> = self
            .attempts
            .iter()
            .flat_map(|a| {
                let asked_ms = a.ended_ms.saturating_sub(a.heard.duration_ms);
                [
                    Line { speaker: Speaker::Them, text: a.item.question.clone(), at_ms: asked_ms },
                    Line { speaker: Speaker::Me, text: a.heard.text.clone(), at_ms: a.ended_ms },
                ]
            })
            .collect();
        let reviewed: Vec<(usize, &Attempt, &Review)> =
            self.attempts.iter().enumerate().filter_map(|(n, a)| a.review.as_ref().map(|r| (n, a, r))).collect();
        let debrief = (!reviewed.is_empty()).then(|| Debrief {
            summary: if self.summary.is_empty() { reviewed.last().map(|r| r.2.lead.clone()).unwrap_or_default() } else { self.summary.clone() },
            weak: reviewed
                .iter()
                .filter(|(_, _, r)| !r.strong)
                .map(|(n, a, r)| Weak {
                    topic: a.item.topic,
                    question: a.item.question.clone(),
                    line: Some(n * 2),
                    quote: debrief::cut(&a.heard.text),
                    issue: r.gist.clone(),
                    advice: r.lead.clone(),
                    answer: r.better.clone(),
                    story: String::new(),
                    added: false,
                })
                .collect(),
            strong: reviewed.iter().filter(|(_, _, r)| r.strong).map(|(_, a, r)| format!("{} {}.", a.item.question, r.gist)).collect(),
            agreed: Vec::new(),
            lines: lines.len(),
        });
        Session { card: Some(self.card.clone()), lines, debrief, practice: true, ..Default::default() }
    }
}

struct Recording {
    capture: CaptureHandle,
    /// Ends when the recogniser has said its last word.
    events: tauri::async_runtime::JoinHandle<()>,
    words: Arc<Mutex<Words>>,
}

#[derive(Default)]
struct Words {
    store: TranscriptStore,
    started_ms: Option<u64>,
}

impl Words {
    /// Returns whether the screen should change.
    fn apply(&mut self, event: &SttEvent, at_ms: u64) -> bool {
        let spoke = match event {
            SttEvent::SpeechStarted => true,
            SttEvent::Transcript { text, .. } => !text.trim().is_empty(),
            _ => false,
        };
        let began = spoke && self.started_ms.is_none();
        if began {
            self.started_ms = Some(at_ms);
        }
        self.store.apply_at(Speaker::Me, event, at_ms).is_some() || began
    }

    fn text(&self) -> String {
        self.store.lines_since(0).iter().map(|l| l.text.trim()).filter(|t| !t.is_empty()).collect::<Vec<_>>().join(" ")
    }
}

#[derive(Default)]
struct State {
    /// Bumped whenever the microphone is turned on or off, so late events are dropped.
    generation: u64,
    engine: Option<Engine>,
    recording: Option<Recording>,
    run: Option<Run>,
}

/// Managed Tauri state.
#[derive(Default)]
pub struct Practice(Mutex<State>);

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|p| p.into_inner())
}

fn with<T>(app: &AppHandle, f: impl FnOnce(&mut State) -> T) -> T {
    f(&mut lock(&app.state::<Practice>().0))
}

#[derive(Debug, Clone, Default, Serialize)]
struct HeardEvent {
    text: String,
    /// Unix ms of the first speech.
    started_ms: Option<u64>,
    /// The microphone is off and this is why.
    error: Option<String>,
}

fn emit(app: &AppHandle, event: HeardEvent) {
    let _ = app.emit(EVT_HEARD, event);
}

/// Turns the microphone off and forgets the unfinished answer.
fn cancel(app: &AppHandle) -> bool {
    let dropped = with(app, |s| {
        s.generation += 1;
        s.recording.take()
    });
    // Dropped outside the lock: it joins the capture thread.
    dropped.is_some()
}

/// A real conversation starts: it needs the microphone and the memory.
pub fn interrupt(app: &AppHandle) {
    let was_on = cancel(app);
    let engine = with(app, |s| s.engine.take());
    drop(engine);
    if was_on {
        emit(app, HeardEvent { error: Some(i18n::t("practice.err_listening")), ..Default::default() });
    }
}

/// The window is closing or everything is being deleted.
pub fn close(app: &AppHandle) {
    cancel(app);
    let was = with(app, |s| (s.run.take(), s.engine.take()));
    if was.1.is_some() {
        session::schedule_model_unload(app);
    }
}

async fn ensure_engine(app: &AppHandle) -> Result<Engine, String> {
    if let Some(engine) = with(app, |s| s.engine.clone()) {
        return Ok(engine);
    }
    let engine = session::choose_engine(app).await?;
    Ok(with(app, |s| {
        // Closed meanwhile: use it, but do not keep the model in memory.
        if s.run.is_some() { s.engine.get_or_insert(engine).clone() } else { engine }
    }))
}

fn refuse_while_listening(app: &AppHandle) -> Result<(), String> {
    if session::is_listening(app) { Err(i18n::t("practice.err_listening")) } else { Ok(()) }
}

fn record(app: &AppHandle, engine: &Engine, language: SttLanguage, generation: u64) -> Result<Recording, String> {
    let mic = {
        let state = app.state::<AppState>();
        lock(&state.settings).audio.mic_device.clone()
    };
    let current = move |app: &AppHandle| with(app, |s| s.generation == generation);

    let (chunk_tx, mut chunk_rx) = mpsc::channel::<AudioChunk>(CHANNEL_CAPACITY);
    let error_app = app.clone();
    let capture = capture::start(Source::Microphone(mic), chunk_tx, move |e| {
        if current(&error_app) {
            emit(&error_app, HeardEvent { error: Some(e), ..Default::default() });
        }
    })
    .map_err(|e| e.to_string())?;

    let (pcm_tx, pcm_rx) = mpsc::channel::<Vec<i16>>(CHANNEL_CAPACITY);
    let (ev_tx, mut ev_rx) = mpsc::unbounded_channel::<SttEvent>();
    tauri::async_runtime::spawn(engine.provider().session(language, pcm_rx, ev_tx));

    let level_app = app.clone();
    tauri::async_runtime::spawn(async move {
        while let Some(chunk) = chunk_rx.recv().await {
            session::emit_level(&level_app, Speaker::Me, chunk.level);
            if pcm_tx.try_send(chunk.samples).is_err() {
                log::warn!("practice: recognition is lagging; dropping audio");
            }
        }
        session::emit_level(&level_app, Speaker::Me, 0.0);
    });

    let kind = engine.kind();
    let words = Arc::new(Mutex::new(Words::default()));
    let (event_app, event_words) = (app.clone(), words.clone());
    let events = tauri::async_runtime::spawn(async move {
        while let Some(event) = ev_rx.recv().await {
            if !current(&event_app) {
                continue;
            }
            match &event {
                SttEvent::Warning(msg) => warn(&event_app, msg.clone()),
                SttEvent::Fatal(msg) | SttEvent::Limit(msg) => {
                    // The next answer starts with the next engine.
                    let why = if matches!(event, SttEvent::Limit(_)) { Why::Limit } else { Why::BadKey };
                    order::engine_failed(&event_app, kind, why);
                    drop(with(&event_app, |s| s.engine.take()));
                    emit(&event_app, HeardEvent { error: Some(msg.clone()), ..Default::default() });
                }
                _ => {}
            }
            let update = {
                let mut w = lock(&event_words);
                w.apply(&event, now_ms()).then(|| HeardEvent { text: w.text(), started_ms: w.started_ms, error: None })
            };
            if let Some(update) = update {
                emit(&event_app, update);
            }
        }
    });
    Ok(Recording { capture, events, words })
}

/// Saves the run if history is on. A run deleted from the history stays deleted.
fn save(app: &AppHandle) {
    if !history::enabled(app) {
        return;
    }
    let Some((session, saved)) = with(app, |s| s.run.as_ref().map(|r| (r.session(), r.saved.clone()))) else { return };
    let recorder = app.state::<Recorder>();
    let result = match saved {
        Some(id) => recorder.edit(&id, |s| *s = Session { id: s.id.clone(), ..session }).or(Ok(())),
        None => recorder.add(session).map(|id| {
            with(app, |s| {
                if let Some(r) = &mut s.run {
                    r.saved = Some(id);
                }
            });
        }),
    };
    match result {
        Ok(()) => history::emit(app),
        Err(e) => warn(app, e),
    }
}

// ---- Tauri commands -------------------------------------------------------------------------

fn card(app: &AppHandle, id: &str) -> Result<Interview, String> {
    let all = app.state::<InterviewStore>().snapshot().interviews;
    all.into_iter().find(|i| i.id == id).ok_or_else(|| i18n::t("interview.err_missing"))
}

#[tauri::command]
pub async fn practice_sources(app: AppHandle, interview_id: String) -> Result<Sources, String> {
    let card = card(&app, &interview_id)?;
    let mut sessions = app.state::<Recorder>().all();
    sessions.retain(|s| s.card.as_ref().is_some_and(|c| c.id == interview_id));
    Ok(sources(&card, &sessions))
}

/// Claude's questions for a whole interview: some from the card, some new, none of `asked`.
#[tauri::command]
pub async fn practice_questions(app: AppHandle, interview_id: String, count: usize, asked: Vec<String>) -> Result<Vec<Item>, String> {
    ensure_model(&app)?;
    let card = card(&app, &interview_id)?;
    let count = count.clamp(1, MAX_PLANNED);
    let body = plan_request(&app.state::<ProfileStore>().get(), &app.state::<StoryStore>().all(), &card, count, &asked);
    let (plan, _) = ask_quick::<Plan>(&app, &body).await?;
    let items = resolve_plan(plan, &card, count, &asked);
    if items.is_empty() { Err(i18n::t("prep.err_unreadable")) } else { Ok(items) }
}

/// Starts a run and loads the recogniser, so that the first answer does not wait for it.
#[tauri::command]
pub async fn practice_open(app: AppHandle, interview_id: String) -> Result<(), String> {
    refuse_while_listening(&app)?;
    let card = card(&app, &interview_id)?;
    let language = match card.language_them {
        SttLanguage::Auto => {
            let state = app.state::<AppState>();
            lock(&state.settings).stt.language_me
        }
        known => known,
    };
    cancel(&app);
    with(&app, |s| s.run = Some(Run { card: SessionCard::from(&card), language, ..Default::default() }));
    ensure_engine(&app).await.map(drop)
}

/// Turns the microphone on for one answer.
#[tauri::command]
pub async fn practice_listen(app: AppHandle) -> Result<(), String> {
    refuse_while_listening(&app)?;
    crate::audio_test::stop(&app);
    cancel(&app);
    let Some((generation, language)) = with(&app, |s| s.run.as_ref().map(|r| (s.generation, r.language))) else {
        return Ok(());
    };
    let engine = ensure_engine(&app).await?;
    if with(&app, |s| s.generation != generation) {
        return Ok(()); // Cancelled while the model was loading.
    }
    let recording = record(&app, &engine, language, generation)?;
    let late = with(&app, |s| {
        if s.generation == generation {
            s.recording = Some(recording);
            None
        } else {
            Some(recording)
        }
    });
    drop(late);
    Ok(())
}

#[tauri::command]
pub async fn practice_cancel(app: AppHandle) {
    cancel(&app);
}

/// "Done": stops the microphone, waits for the last words and remembers the answer.
#[tauri::command]
pub async fn practice_finish(app: AppHandle, item: Item) -> Result<Heard, String> {
    let ended_ms = now_ms();
    let Some(Recording { capture, events, words }) = with(&app, |s| s.recording.take()) else {
        return Ok(heard(String::new(), 0));
    };
    drop(capture);
    if tokio::time::timeout(FINISH_TIMEOUT, events).await.is_err() {
        log::warn!("practice: the recogniser did not finish in time");
    }
    let answer = {
        let w = lock(&words);
        heard(w.text(), ended_ms.saturating_sub(w.started_ms.unwrap_or(ended_ms)))
    };
    if !answer.text.is_empty() {
        with(&app, |s| {
            if let Some(run) = &mut s.run {
                run.add(Attempt { item, heard: answer.clone(), ended_ms, review: None });
            }
        });
        save(&app);
    }
    Ok(answer)
}

#[derive(Debug, Clone, Serialize)]
pub struct Reviewed {
    #[serde(flatten)]
    review: Review,
    usd: f64,
}

/// Claude's review of the answer just given to `question`.
#[tauri::command]
pub async fn practice_review(app: AppHandle, question: String) -> Result<Reviewed, String> {
    ensure_model(&app)?;
    let found = with(&app, |s| {
        let run = s.run.as_ref()?;
        let attempt = run.attempts.iter().find(|a| key(&a.item.question) == key(&question))?;
        Some((run.card.id.clone(), attempt.clone()))
    });
    let (card_id, attempt) = found.ok_or_else(|| i18n::t("prep.err_missing"))?;
    let body = review_request(
        &app.state::<ProfileStore>().get(),
        &app.state::<StoryStore>().all(),
        &card(&app, &card_id)?,
        &attempt.item,
        &attempt.heard,
    );
    let (raw, usd) = ask_quick::<Review>(&app, &body).await?;
    let review = Review { gist: raw.gist.trim().trim_end_matches('.').to_owned(), better: raw.better.trim().to_owned(), ..raw };
    with(&app, |s| {
        let slot = s.run.as_mut().and_then(|r| r.attempts.iter_mut().find(|a| a.ended_ms == attempt.ended_ms));
        if let Some(a) = slot {
            a.review = Some(review.clone());
        }
    });
    save(&app);
    let company = card(&app, &card_id).map(|c| c.company.trim().to_owned()).unwrap_or_default();
    crate::bank::record(
        &app,
        vec![crate::bank::Result {
            question: attempt.item.question.clone(),
            topic: attempt.item.topic,
            card_id: Some(card_id),
            card: company,
            strong: review.strong,
            gist: review.gist.clone(),
            said: attempt.heard.text.clone(),
            better: review.better.clone(),
            source: crate::bank::Source::Practice,
        }],
    );
    Ok(Reviewed { review, usd })
}

/// The conclusion over all reviewed answers; empty when there is too little to conclude from.
#[tauri::command]
pub async fn practice_summary(app: AppHandle) -> Result<String, String> {
    let Some(run) = with(&app, |s| s.run.clone()) else { return Ok(String::new()) };
    if run.attempts.iter().filter(|a| a.review.is_some()).count() < 2 {
        return Ok(String::new());
    }
    let (raw, _) = ask_quick::<RawSummary>(&app, &summary_request(&run.card, &run.attempts)).await?;
    let summary = raw.summary.trim().to_owned();
    with(&app, |s| {
        if let Some(r) = &mut s.run {
            r.summary = summary.clone();
        }
    });
    save(&app);
    Ok(summary)
}

#[tauri::command]
pub async fn practice_close(app: AppHandle) {
    close(&app);
}

fn put_draft(card: &mut Interview, item: &Item, answer: &str) -> Result<(), String> {
    let id = find(card, item).map(|q| q.id.clone());
    if let Some(q) = card.prep.iter_mut().find(|q| Some(&q.id) == id.as_ref()) {
        q.answer = answer.trim().to_owned();
        q.needs_story = false;
        return Ok(());
    }
    let draft = DraftQuestion {
        topic: item.topic,
        question: item.question.clone(),
        answer: answer.to_owned(),
        story: String::new(),
        needs_story: false,
    };
    if prep::merge(card, vec![draft], &[]) == 0 {
        return Err(i18n::tf("prep.err_too_many", &[("max", &prep::MAX_QUESTIONS)]));
    }
    Ok(())
}

/// Makes the better answer the card's draft, adding the question if the card lacks it.
#[tauri::command]
pub fn save_practice_draft(app: AppHandle, interview_id: String, item: Item, answer: String) -> Result<(), String> {
    interviews::change_card(&app, &interview_id, |c| put_draft(c, &item, &answer))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::prep::PrepQuestion;

    fn count(text: &str) -> Vec<(String, usize)> {
        fillers(text).into_iter().map(|f| (f.word, f.count)).collect()
    }

    fn item(question: &str) -> Item {
        Item { question: question.into(), ..Default::default() }
    }

    fn attempt(question: &str, text: &str, strong: Option<bool>) -> Attempt {
        let review = strong.map(|strong| Review { strong, gist: "Суть".into(), lead: "Порада.".into(), better: "Краще".into(), ..Default::default() });
        Attempt { item: item(question), heard: heard(text.into(), 30_000), ended_ms: 1_700_000_100_000, review }
    }

    fn card_with(questions: &[(&str, &str, &str)]) -> Interview {
        let prep = questions
            .iter()
            .map(|(id, q, a)| PrepQuestion { id: (*id).into(), question: (*q).into(), answer: (*a).into(), ..Default::default() })
            .collect();
        Interview { id: "c".into(), prep, ..Default::default() }
    }

    #[test]
    fn ambiguous_fillers_count_only_between_punctuation() {
        assert_eq!(count("Then, like, EXPLAIN on it, and, like, look."), [("like".to_owned(), 2)]);
        assert!(count("I'd like to add an index. It looks like a missing index, I like it.").is_empty());
        assert_eq!(count("You know, it was slow."), [("you know".to_owned(), 1)]);
        assert!(count("Do you know, why? You, know, that").is_empty());
        assert!(count("змінна типу String").is_empty());
        assert_eq!(count("Ну, я, типу, переписав. Ну й усе"), [("ну".to_owned(), 2), ("типу".to_owned(), 1)]);
        assert_eq!(count("Um, I uh... added it"), [("um".to_owned(), 1), ("uh".to_owned(), 1)]);
        assert!(count("").is_empty());
        // "er" hesitates in English and is an ordinary verb in Norwegian.
        assert_eq!(count("Er, yes, it was slow."), [("er".to_owned(), 1)]);
        assert!(count("Jeg er utvikler, og det er en fin jobb.").is_empty());
        assert_eq!(count("Eh, jeg har, liksom, prøvd det."), [("eh".to_owned(), 1), ("liksom".to_owned(), 1)]);
        // Italian: "tipo" and "allora" are also ordinary words.
        assert_eq!(count("Ehm, allora, ho, tipo, aggiunto un indice."), [("ehm".to_owned(), 1), ("allora".to_owned(), 1), ("tipo".to_owned(), 1)]);
        assert!(count("Che tipo di indice? Allora lo aggiungo.").is_empty());
    }

    #[test]
    fn a_few_fillers_in_a_long_answer_are_fine() {
        assert!(heard("Um, yes. Um, no.".into(), 48_000).many_fillers);
        assert!(!heard("Um, yes. Um, no.".into(), 110_000).many_fillers);
        assert!(!heard("Um, yes.".into(), 5_000).many_fillers);
    }

    #[test]
    fn length_has_three_bands() {
        assert_eq!([length(9_000), length(15_000), length(120_000), length(121_000)], [Length::Short, Length::Ok, Length::Ok, Length::Long]);
    }

    #[test]
    fn the_clock_starts_with_the_first_speech() {
        let mut w = Words::default();
        assert!(!w.apply(&SttEvent::Connected, 1));
        assert!(w.apply(&SttEvent::SpeechStarted, 5));
        let piece = |text: &str, fin| SttEvent::Transcript { text: text.into(), is_final: fin, speech_final: fin };
        assert!(w.apply(&piece("First", false), 9));
        assert!(w.apply(&piece("First statistics.", true), 12));
        assert!(w.apply(&piece("Then", false), 20));
        assert_eq!((w.started_ms, w.text().as_str()), (Some(5), "First statistics. Then"));
    }

    #[test]
    fn another_try_replaces_the_first() {
        let mut run = Run::default();
        run.add(attempt("Why Acme?", "one", None));
        run.add(attempt("Slow query?", "two", None));
        run.add(attempt(" why acme? ", "three", None));
        let texts: Vec<_> = run.attempts.iter().map(|a| a.heard.text.as_str()).collect();
        assert_eq!(texts, ["two", "three"]);
    }

    #[test]
    fn a_run_is_saved_as_a_conversation_with_a_debrief() {
        let mut run = Run { card: SessionCard { id: "c".into(), ..Default::default() }, ..Default::default() };
        run.add(attempt("Slow query?", "Statistics first.", Some(true)));
        run.add(attempt("Why Acme?", "Nice company.", Some(false)));
        let s = run.session();
        assert!(s.practice);
        assert_eq!((s.lines.len(), s.lines[2].speaker, s.lines[3].text.as_str()), (4, Speaker::Them, "Nice company."));
        assert!(s.lines[2].at_ms < s.lines[3].at_ms);
        let d = s.debrief.unwrap();
        assert_eq!((d.weak.len(), d.weak[0].line, d.weak[0].quote.as_str(), d.lines), (1, Some(2), "Nice company.", 4));
        assert_eq!(d.strong, ["Slow query? Суть."]);
        run.attempts.iter_mut().for_each(|a| a.review = None);
        assert!(run.session().debrief.is_none(), "not reviewed, so not debriefed");
    }

    #[test]
    fn a_question_answered_well_since_is_no_longer_weak() {
        let card = card_with(&[("q1", "Why Acme?", "Because"), ("q2", "Slow query?", ""), ("q3", "Conflicts?", "")]);
        let weak = |q: &str| Weak { question: q.into(), ..Default::default() };
        let call = Session {
            debrief: Some(Debrief { weak: vec![weak("Why Acme?"), weak("Slow query?"), weak("Deadlocks?")], ..Default::default() }),
            ..Default::default()
        };
        let mut run = Run::default();
        run.add(attempt("why acme?", "x", Some(true)));
        run.add(attempt("Slow query?", "x", Some(false)));
        let s = sources(&card, &[run.session(), call.clone()]);
        let ids: Vec<_> = s.weak.iter().map(|i| (i.question.as_str(), i.question_id.as_deref())).collect();
        assert_eq!(ids, [("Slow query?", Some("q2")), ("Deadlocks?", None)]);
        assert_eq!(s.undrafted.iter().map(|i| i.question.as_str()).collect::<Vec<_>>(), ["Conflicts?"]);
        assert_eq!(sources(&card, &[call]).weak.len(), 3);
    }

    #[test]
    fn a_plan_keeps_the_cards_words_and_drops_repeats() {
        let card = card_with(&[("q1", "Why Acme?", "")]);
        let plan: Plan = serde_json::from_value(json!({ "questions": [
            { "from": 1, "topic": "company", "question": "Why do you want to join Acme?" },
            { "from": 0, "topic": "technical", "question": " Deadlocks? " },
            { "from": 99, "topic": "technical", "question": "deadlocks?" },
            { "from": -5, "topic": "experience", "question": "Already asked" },
            { "from": 0, "topic": "experience", "question": "Conflicts?" },
            { "from": 0, "topic": "experience", "question": "One too many" },
        ] })).unwrap();
        let items = resolve_plan(plan, &card, 3, &["already asked".into()]);
        let got: Vec<_> = items.iter().map(|i| (i.question.as_str(), i.question_id.as_deref())).collect();
        assert_eq!(got, [("Why Acme?", Some("q1")), ("Deadlocks?", None), ("Conflicts?", None)]);
    }

    #[test]
    fn the_review_sees_the_draft_and_closes_the_schema() {
        let card = card_with(&[("q1", "Why Acme?", "Ownership of payments")]);
        let body = review_request(&Profile::default(), &[], &card, &item("why acme?"), &heard("Nice people.".into(), 12_000));
        let task = body["messages"][0]["content"][0]["text"].as_str().unwrap();
        assert!(task.contains("Nice people.") && task.contains("Ownership of payments") && task.contains("12"));
        assert!(!task.contains('{'), "every placeholder is filled: {task}");
        let schema = &body["output_config"]["format"]["schema"];
        assert_eq!(schema["required"].as_array().unwrap().len(), 7);
        assert_eq!(schema["properties"]["point"]["additionalProperties"], false);
        let plan = plan_request(&Profile::default(), &[], &card, 5, &[]);
        assert!(!plan["messages"][0]["content"][0]["text"].as_str().unwrap().contains('{'));
    }

    #[test]
    fn a_better_answer_lands_in_the_card() {
        let mut card = card_with(&[("q1", "Why Acme?", "Old")]);
        put_draft(&mut card, &item("why acme?"), " New ").unwrap();
        put_draft(&mut card, &item("Deadlocks?"), "Lock order").unwrap();
        let got: Vec<_> = card.prep.iter().map(|q| (q.question.as_str(), q.answer.as_str())).collect();
        assert_eq!(got, [("Why Acme?", "New"), ("Deadlocks?", "Lock order")]);
    }
}
