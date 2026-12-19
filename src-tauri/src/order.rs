//! Which model or speech engine does each kind of work, in the user's order ("Models & voice").
//! The first one that can work is used. One that ran into a limit or a refused key rests, and
//! the next takes over.

use std::{
    collections::{BTreeMap, HashMap},
    sync::Mutex,
};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager};

use crate::{
    i18n,
    llm::{
        claude::LlmError,
        models::{self, Effort, MODELS, Model, Provider},
        relay::{Candidate, Client},
    },
    overlay::{AppState, persist},
    secrets::{self, SecretName},
    settings::SttProviderKind,
    stt::whisper_model,
    transcript::now_ms,
};

pub const EVT_ORDER: &str = "order://changed";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Group {
    /// Answers during a conversation.
    Live,
    /// Preparation, debrief, practice.
    Prep,
    /// Speech to text.
    Voice,
}

/// What is switched on, most wanted first. Everything else is off.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct OrderSettings {
    pub live: Vec<String>,
    pub prep: Vec<String>,
    /// Empty only in files written before the order existed.
    pub voice: Vec<SttProviderKind>,
    /// How deep each model thinks, if the user chose it (by model id).
    pub live_effort: BTreeMap<String, Effort>,
    pub prep_effort: BTreeMap<String, Effort>,
}

impl Default for OrderSettings {
    fn default() -> Self {
        Self {
            live: vec!["claude-sonnet-5-5".into(), "claude-haiku-5-5".into()],
            prep: vec!["claude-sonnet-5-5".into()],
            voice: Vec::new(),
            live_effort: BTreeMap::new(),
            prep_effort: BTreeMap::new(),
        }
    }
}

const ENGINES: [SttProviderKind; 3] = [SttProviderKind::Gemini, SttProviderKind::Deepgram, SttProviderKind::Whisper];

fn unique<T: PartialEq + Clone>(list: &[T], known: impl Fn(&T) -> bool) -> Vec<T> {
    let mut out: Vec<T> = Vec::new();
    for x in list {
        if known(x) && !out.contains(x) {
            out.push(x.clone());
        }
    }
    out
}

impl OrderSettings {
    /// Drops what this version does not know; nothing may stay empty.
    pub fn normalise(&mut self, provider: SttProviderKind) {
        let default = Self::default();
        for (list, fallback) in [(&mut self.live, default.live), (&mut self.prep, default.prep)] {
            *list = unique(list, |id| models::find(id).is_some());
            if list.is_empty() {
                *list = fallback;
            }
        }
        for efforts in [&mut self.live_effort, &mut self.prep_effort] {
            efforts.retain(|id, _| models::find(id).is_some());
        }
        self.voice = unique(&self.voice, |_| true);
        if self.voice.is_empty() {
            self.voice = vec![provider];
        }
    }

    /// Speed matters in a conversation, quality in preparation.
    pub fn effort(&self, group: Group, model: &Model) -> Effort {
        let (chosen, usual) =
            if group == Group::Live { (&self.live_effort, Effort::Low) } else { (&self.prep_effort, Effort::Medium) };
        model.at_most(chosen.get(model.id).copied().unwrap_or(usual))
    }

    /// The engine chosen outside the board (setup wizard) becomes the first.
    pub fn put_first(&mut self, engine: SttProviderKind) {
        if self.voice.first() != Some(&engine) {
            self.voice.retain(|e| *e != engine);
            self.voice.insert(0, engine);
        }
    }
}

// ---- who rests ------------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Why {
    Limit,
    BadKey,
    Busy,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Rest {
    why: Why,
    until_ms: u64,
}

/// Managed state: what must not be asked for a while. Forgotten when the app closes.
#[derive(Default)]
pub struct Rests(Mutex<HashMap<String, Rest>>);

const MINUTE: u64 = 60_000;

/// Whom a failure concerns (one model, or everything behind the key) and for how long.
fn rest_for(model: &Model, error: &LlmError, now: u64) -> Option<(String, Rest)> {
    let one = model.id.to_owned();
    let all = key_rest(model.provider.key());
    Some(match error {
        LlmError::Unauthorized => (all, Rest { why: Why::BadKey, until_ms: u64::MAX }),
        LlmError::RateLimited { retry_after } => {
            (one, Rest { why: Why::Limit, until_ms: now + retry_after.map_or(MINUTE, |s| s.max(5) * 1000) })
        }
        LlmError::Quota { until_ms: Some(until) } => (one, Rest { why: Why::Limit, until_ms: *until }),
        // The money ran out, not the requests: nothing behind this key works.
        LlmError::Quota { until_ms: None } => (all, Rest { why: Why::Limit, until_ms: now + 60 * MINUTE }),
        LlmError::Overloaded => (one, Rest { why: Why::Busy, until_ms: now + MINUTE / 2 }),
        LlmError::Http { .. } | LlmError::Network(_) | LlmError::Stream(_) => return None,
    })
}

fn key_rest(name: SecretName) -> String {
    format!("key:{name:?}")
}

fn engine_rest(engine: SttProviderKind) -> String {
    format!("voice:{engine:?}")
}

fn key_of(engine: SttProviderKind) -> Option<SecretName> {
    match engine {
        SttProviderKind::Deepgram => Some(SecretName::Deepgram),
        SttProviderKind::Gemini => Some(SecretName::Google),
        SttProviderKind::Whisper => None,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum State {
    Ok,
    NoKey,
    BadKey,
    Limit,
    Busy,
    /// Whisper without its model file.
    NoModel,
}

/// The state behind any of `names`, and when it ends.
fn resting(rests: &HashMap<String, Rest>, names: &[String], now: u64) -> Option<(State, Option<u64>)> {
    names.iter().filter_map(|n| rests.get(n)).find(|r| r.until_ms > now).map(|r| match r.why {
        Why::Limit => (State::Limit, Some(r.until_ms)),
        Why::BadKey => (State::BadKey, None),
        Why::Busy => (State::Busy, Some(r.until_ms)),
    })
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|p| p.into_inner())
}

fn has_key(name: SecretName) -> bool {
    matches!(secrets::get(name), Ok(Some(_)))
}

fn model_state(app: &AppHandle, model: &Model) -> (State, Option<u64>) {
    if !has_key(model.provider.key()) {
        return (State::NoKey, None);
    }
    let names = [key_rest(model.provider.key()), model.id.to_owned()];
    resting(&lock(&app.state::<Rests>().0), &names, now_ms()).unwrap_or((State::Ok, None))
}

fn engine_state(app: &AppHandle, engine: SttProviderKind) -> (State, Option<u64>) {
    let mut names = vec![engine_rest(engine)];
    match key_of(engine) {
        Some(key) if !has_key(key) => return (State::NoKey, None),
        Some(key) => names.push(key_rest(key)),
        None => {
            let wanted = lock(&app.state::<AppState>().settings).stt.whisper_model.clone();
            if !whisper_model::list().iter().any(|m| m.id == wanted && m.downloaded) {
                return (State::NoModel, None);
            }
        }
    }
    resting(&lock(&app.state::<Rests>().0), &names, now_ms()).unwrap_or((State::Ok, None))
}

fn rest(app: &AppHandle, name: String, rest: Rest) {
    lock(&app.state::<Rests>().0).insert(name, rest);
    changed(app);
}

pub fn model_failed(app: &AppHandle, model: &Model, error: &LlmError) {
    if let Some((name, r)) = rest_for(model, error, now_ms()) {
        rest(app, name, r);
    }
}

pub fn engine_failed(app: &AppHandle, engine: SttProviderKind, why: Why) {
    // Speech limits are not explained by the services; an hour is a careful guess.
    let (name, until_ms) = match (why, key_of(engine)) {
        (Why::BadKey, Some(key)) => (key_rest(key), u64::MAX),
        (Why::Busy, _) => (engine_rest(engine), now_ms() + MINUTE),
        _ => (engine_rest(engine), now_ms() + 60 * MINUTE),
    };
    rest(app, name, Rest { why, until_ms });
}

/// What a new key switches on when nothing else could answer: the best of its models and, for
/// Google, the one with the larger free quota behind it.
fn starters(key: SecretName) -> &'static [&'static str] {
    match key {
        SecretName::Anthropic => &["claude-sonnet-5-5"],
        SecretName::Google => &["gemini-4-hydrogen", "gemini-3.5-flash-lite"],
        SecretName::Deepgram => &[],
    }
}

fn switch_on_starters(app: &AppHandle, key: SecretName) {
    let lacking: Vec<Group> =
        [Group::Live, Group::Prep].into_iter().filter(|g| has_key(key) && usable_models(app, *g, "").is_empty()).collect();
    if lacking.is_empty() {
        return;
    }
    {
        let state = app.state::<AppState>();
        let mut s = lock(&state.settings);
        for group in lacking {
            let list = if group == Group::Live { &mut s.order.live } else { &mut s.order.prep };
            list.extend(starters(key).iter().map(|id| (*id).to_owned()));
            *list = unique(list, |_| true);
        }
    }
    persist(app);
}

/// "Check" next to the key: a refused one must not be tried first.
pub fn key_checked(app: &AppHandle, key: SecretName, valid: bool) {
    let name = key_rest(key);
    let known_bad = lock(&app.state::<Rests>().0).get(&name).is_some_and(|r| r.why == Why::BadKey);
    if !valid && !known_bad {
        rest(app, name, Rest { why: Why::BadKey, until_ms: u64::MAX });
    } else if valid && known_bad {
        key_changed(app, key);
    }
}

/// A key was added, changed or removed: everything behind it gets another chance.
pub fn key_changed(app: &AppHandle, key: SecretName) {
    lock(&app.state::<Rests>().0).retain(|name, _| {
        let model = models::find(name).is_some_and(|m| m.provider.key() == key);
        let engine = ENGINES.iter().any(|e| *name == engine_rest(*e) && key_of(*e) == Some(key));
        !model && !engine && *name != key_rest(key)
    });
    switch_on_starters(app, key);
    changed(app);
}

/// Tells every window; what is ready depends on the order too.
pub fn changed(app: &AppHandle) {
    let _ = app.emit(EVT_ORDER, view(app));
    crate::readiness::emit(app);
}

// ---- who works ------------------------------------------------------------------------------

/// Those that can work now, in order. If all of them rest, they are tried anyway: a limit may
/// have ended early, and a mistake here must not leave the user without an answer.
fn usable<T: Copy>(all: &[T], state: impl Fn(T) -> State) -> Vec<T> {
    let of = |wanted: &[State]| all.iter().copied().filter(|x| wanted.contains(&state(*x))).collect::<Vec<T>>();
    let ready = of(&[State::Ok]);
    if ready.is_empty() { of(&[State::Limit, State::Busy, State::BadKey]) } else { ready }
}

fn settings(app: &AppHandle) -> OrderSettings {
    lock(&app.state::<AppState>().settings).order.clone()
}

/// `pinned`: the model a preset insists on; it comes before the board.
fn ids(order: &[String], pinned: &str) -> Vec<&'static Model> {
    let mut all: Vec<&'static Model> = models::find(pinned).into_iter().collect();
    for m in order.iter().filter_map(|id| models::find(id)) {
        if !all.contains(&m) {
            all.push(m);
        }
    }
    all
}

pub fn usable_models(app: &AppHandle, group: Group, pinned: &str) -> Vec<&'static Model> {
    let order = settings(app);
    let list = if group == Group::Live { &order.live } else { &order.prep };
    usable(&ids(list, pinned), |m| model_state(app, m).0)
}

fn candidates(models: Vec<&'static Model>, effort: impl Fn(&Model) -> Effort) -> Vec<Candidate> {
    models
        .into_iter()
        .filter_map(|model| {
            let key = secrets::get(model.provider.key()).ok().flatten()?;
            Some(Candidate { model, effort: effort(model), client: Client::new(model.provider, key) })
        })
        .collect()
}

pub fn plan(app: &AppHandle, group: Group, pinned: &str) -> Vec<Candidate> {
    let order = settings(app);
    candidates(usable_models(app, group, pinned), |m| order.effort(group, m))
}

/// Anthropic's and Google's smallest models.
const SMALL: [&str; 2] = ["claude-haiku-5-5", "gemini-3.5-flash-lite"];

/// One of the smallest models: asking it for a quick start gains nothing.
pub fn is_small(model: &Model) -> bool {
    SMALL.contains(&model.id)
}

/// Small models for the running summary, only of the companies that answer anyway.
pub fn plan_summary(app: &AppHandle) -> Vec<Candidate> {
    let mut small: Vec<&'static Model> = Vec::new();
    for m in usable_models(app, Group::Live, "") {
        let id = match m.provider {
            Provider::Anthropic => SMALL[0],
            Provider::Google => SMALL[1],
        };
        if let Some(s) = models::find(id).filter(|s| !small.contains(s)) {
            small.push(s);
        }
    }
    candidates(small, |_| Effort::Low)
}

pub fn usable_engines(app: &AppHandle) -> Vec<SttProviderKind> {
    usable(&settings(app).voice, |e| engine_state(app, e).0)
}

pub fn engine_works(app: &AppHandle, engine: SttProviderKind) -> bool {
    engine_state(app, engine).0 == State::Ok
}

pub fn engine_name(engine: SttProviderKind) -> &'static str {
    match engine {
        SttProviderKind::Deepgram => "Deepgram",
        SttProviderKind::Whisper => "Whisper",
        SttProviderKind::Gemini => "Gemini Transcribe",
    }
}

/// What happened to a model, to finish the sentence "{model}: …".
pub fn reason(error: &LlmError) -> String {
    i18n::t(match error {
        LlmError::Unauthorized => "switch.key",
        LlmError::RateLimited { .. } | LlmError::Quota { .. } => "switch.limit",
        LlmError::Overloaded => "switch.busy",
        LlmError::Network(_) => "switch.network",
        LlmError::Stream(_) => "switch.broke",
        LlmError::Http { .. } => "switch.error",
    })
}

// ---- the board ------------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Card {
    id: String,
    label: &'static str,
    /// A rough hour of interview.
    usd_per_hour: f64,
    free_tier: bool,
    state: State,
    until_ms: Option<u64>,
    /// How deep it thinks and the levels it knows; nothing for speech.
    effort: Option<Effort>,
    efforts: Vec<Effort>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct GroupView {
    id: Group,
    on: Vec<Card>,
    off: Vec<Card>,
}

fn engine_id(engine: SttProviderKind) -> String {
    format!("{engine:?}").to_lowercase()
}

fn view(app: &AppHandle) -> Vec<GroupView> {
    let order = settings(app);
    let model = |group: Group, m: &'static Model| {
        let (state, until_ms) = model_state(app, m);
        Card {
            id: m.id.into(),
            label: m.label,
            usd_per_hour: m.hour_usd(),
            free_tier: m.free_tier,
            state,
            until_ms,
            effort: Some(order.effort(group, m)),
            efforts: m.efforts(),
        }
    };
    let engine = |e: SttProviderKind| {
        let (state, until_ms) = engine_state(app, e);
        // Two channels, streaming, pay as you go (December 2026).
        let usd_per_hour = match e {
            SttProviderKind::Deepgram => 0.58,
            SttProviderKind::Gemini => 0.61,
            SttProviderKind::Whisper => 0.0,
        };
        Card {
            id: engine_id(e),
            label: engine_name(e),
            usd_per_hour,
            free_tier: e == SttProviderKind::Gemini,
            state,
            until_ms,
            effort: None,
            efforts: Vec::new(),
        }
    };
    let models = |id: Group, on: &[String]| {
        let on = ids(on, "");
        let off = MODELS.iter().filter(|m| !on.contains(m)).map(|m| model(id, m)).collect();
        GroupView { id, on: on.into_iter().map(|m| model(id, m)).collect(), off }
    };
    vec![
        models(Group::Live, &order.live),
        models(Group::Prep, &order.prep),
        GroupView {
            id: Group::Voice,
            on: order.voice.iter().copied().map(engine).collect(),
            off: ENGINES.iter().copied().filter(|e| !order.voice.contains(e)).map(engine).collect(),
        },
    ]
}

#[tauri::command]
pub fn get_order(app: AppHandle) -> Vec<GroupView> {
    view(&app)
}

/// `ids`: what is on, most wanted first.
#[tauri::command]
pub fn set_order(app: AppHandle, group: Group, ids: Vec<String>) -> Result<(), String> {
    let voice: Vec<SttProviderKind> = ids.iter().filter_map(|id| ENGINES.iter().copied().find(|e| engine_id(*e) == *id)).collect();
    let models = unique(&ids, |id| models::find(id).is_some());
    if (group == Group::Voice && voice.is_empty()) || (group != Group::Voice && models.is_empty()) {
        return Err(i18n::t("order.err_empty"));
    }
    {
        let state = app.state::<AppState>();
        let mut s = lock(&state.settings);
        match group {
            Group::Live => s.order.live = models,
            Group::Prep => s.order.prep = models,
            Group::Voice => s.order.voice = unique(&voice, |_| true),
        }
        s.stt.provider = s.order.voice[0];
    }
    persist(&app);
    changed(&app);
    if group == Group::Voice {
        crate::session::engine_order_changed(&app);
    }
    Ok(())
}

/// How deep `id` thinks in this group.
#[tauri::command]
pub fn set_effort(app: AppHandle, group: Group, id: String, effort: Effort) {
    let Some(model) = models::find(&id) else { return };
    {
        let state = app.state::<AppState>();
        let mut s = lock(&state.settings);
        let efforts = match group {
            Group::Live => &mut s.order.live_effort,
            Group::Prep => &mut s.order.prep_effort,
            Group::Voice => return,
        };
        efforts.insert(id, model.at_most(effort));
    }
    persist(&app);
    changed(&app);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn model(id: &str) -> &'static Model {
        models::find(id).unwrap()
    }

    #[test]
    fn an_older_file_keeps_its_engine_and_unknown_names_go() {
        let mut o = OrderSettings { live: vec!["gone".into(), "gemini-4-hydrogen".into(), "gemini-4-hydrogen".into()], prep: vec!["gone".into()], ..Default::default() };
        o.normalise(SttProviderKind::Whisper);
        assert_eq!(o.live, ["gemini-4-hydrogen"]);
        assert_eq!(o.prep, OrderSettings::default().prep);
        assert_eq!(o.voice, [SttProviderKind::Whisper]);
        o.put_first(SttProviderKind::Deepgram);
        o.put_first(SttProviderKind::Whisper);
        assert_eq!(o.voice, [SttProviderKind::Whisper, SttProviderKind::Deepgram]);
    }

    #[test]
    fn each_group_remembers_how_deep_a_model_thinks() {
        let json = r#"{"live_effort":{"claude-opus-5-5":"high","gemini-3.8-flash":"xhigh","gone":"low"}}"#;
        let mut o: OrderSettings = serde_json::from_str(json).unwrap();
        o.normalise(SttProviderKind::Whisper);
        assert_eq!(o.live_effort.len(), 2);
        let (opus, flash) = (model("claude-opus-5-5"), model("gemini-3.8-flash"));
        assert_eq!((o.effort(Group::Live, opus), o.effort(Group::Prep, opus)), (Effort::High, Effort::Medium));
        assert_eq!(o.effort(Group::Live, flash), Effort::High, "as deep as it can");
        assert_eq!(o.effort(Group::Live, model("claude-haiku-5-5")), Effort::Low);
    }

    #[test]
    fn a_failure_rests_the_model_or_everything_behind_the_key() {
        let (flash, now) = (model("gemini-3.8-flash"), 1_000_000);
        let of = |e: LlmError| rest_for(flash, &e, now);
        assert_eq!(of(LlmError::RateLimited { retry_after: Some(37) }).unwrap(), (flash.id.into(), Rest { why: Why::Limit, until_ms: now + 37_000 }));
        assert_eq!(of(LlmError::Quota { until_ms: Some(9) }).unwrap().1.until_ms, 9);
        assert_eq!(of(LlmError::Unauthorized).unwrap(), ("key:Google".into(), Rest { why: Why::BadKey, until_ms: u64::MAX }));
        assert_eq!(of(LlmError::Quota { until_ms: None }).unwrap().0, "key:Google");
        assert!(of(LlmError::Network("x".into())).is_none(), "no connection says nothing about the model");
    }

    #[test]
    fn a_rest_ends_on_time() {
        let rests = HashMap::from([("m".to_owned(), Rest { why: Why::Limit, until_ms: 100 })]);
        let names = ["key:Google".to_owned(), "m".to_owned()];
        assert_eq!(resting(&rests, &names, 99), Some((State::Limit, Some(100))));
        assert_eq!(resting(&rests, &names, 100), None);
    }

    #[test]
    fn the_order_skips_those_that_cannot_work() {
        let state = |x: u8| [State::Limit, State::NoKey, State::Ok, State::Ok][x as usize];
        assert_eq!(usable(&[0, 1, 2, 3], state), [2, 3]);
        assert_eq!(usable(&[3, 0, 2], state), [3, 2]);
        assert_eq!(usable(&[1, 0], state), [0], "better a resting one than none");
        assert!(usable(&[1], state).is_empty());
    }

    #[test]
    fn every_default_is_a_real_model() {
        let default = OrderSettings::default();
        let mut all: Vec<&str> = default.live.iter().chain(&default.prep).map(String::as_str).collect();
        all.extend(starters(SecretName::Anthropic));
        all.extend(starters(SecretName::Google));
        all.extend(SMALL);
        for id in all {
            assert!(models::find(id).is_some(), "{id}");
        }
    }

    #[test]
    fn a_pinned_model_comes_before_the_board() {
        let order = ["claude-sonnet-5-5".to_owned(), "gemini-4-hydrogen".to_owned()];
        let of = |pinned: &str| ids(&order, pinned).iter().map(|m| m.id).collect::<Vec<_>>();
        assert_eq!(of(""), ["claude-sonnet-5-5", "gemini-4-hydrogen"]);
        assert_eq!(of("gemini-4-hydrogen"), ["gemini-4-hydrogen", "claude-sonnet-5-5"]);
        assert_eq!(of("claude-opus-5-5").len(), 3);
    }
}
