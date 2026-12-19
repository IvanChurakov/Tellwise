//! Preparation for an interview: likely questions with draft answers, the cheat sheet, and help
//! with writing a story. Claude returns JSON by schema; it may use only the experience the user
//! gave and must say when there is none.

use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::{Value, json};
use tauri::{AppHandle, Manager};

use crate::{
    i18n,
    interviews::{self, Interview, InterviewStore},
    llm::relay::{Candidate, RelayEvent, relay},
    order::{self, Group},
    profile::{Profile, ProfileStore},
    stories::{self, Story, StoryStore},
    stt::SttLanguage,
};

pub const MAX_QUESTIONS: usize = 80;
const MAX_QUESTION_CHARS: usize = 1_000;
const MAX_ANSWER_CHARS: usize = 6_000;
const MAX_FACTS_CHARS: usize = 4_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Topic {
    #[default]
    Technical,
    Experience,
    Company,
    /// Added by the user.
    Own,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct PrepQuestion {
    pub id: String,
    pub topic: Topic,
    pub question: String,
    pub answer: String,
    pub story_id: Option<String>,
    /// The user has no story that answers it.
    pub needs_story: bool,
    /// Shown on the cheat sheet.
    pub pinned: bool,
}

/// What the cheat sheet shows besides pinned questions and the card's own questions.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Sheet {
    /// Numbers and facts, one per line.
    pub facts: String,
    pub stories: Vec<String>,
}

/// Prepared answers for the prompt of a running interview.
pub fn prepared_answers(questions: &[PrepQuestion]) -> Option<String> {
    let lines: Vec<String> = questions
        .iter()
        .filter(|q| !q.question.trim().is_empty() && !q.answer.trim().is_empty())
        .map(|q| format!("- {}\n  {}", q.question.trim(), q.answer.trim().replace('\n', "\n  ")))
        .collect();
    (!lines.is_empty()).then(|| lines.join("\n"))
}

// ---- what Claude returns --------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct DraftQuestion {
    pub topic: Topic,
    pub question: String,
    pub answer: String,
    /// Title of the story used, or "".
    pub story: String,
    pub needs_story: bool,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Drafts {
    pub questions: Vec<DraftQuestion>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Redraft {
    pub answer: String,
    pub story: String,
    pub needs_story: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StoryDraft {
    pub title: String,
    pub situation: String,
    pub task: String,
    pub action: String,
    pub result: String,
    pub short: String,
    /// Questions to the user about what the story lacks.
    pub missing: Vec<String>,
}

pub fn object(properties: Value) -> Value {
    let required: Vec<String> = properties.as_object().map(|o| o.keys().cloned().collect()).unwrap_or_default();
    json!({ "type": "object", "properties": properties, "required": required, "additionalProperties": false })
}

fn answer_fields() -> Value {
    json!({
        "answer": { "type": "string" },
        "story": { "type": "string", "description": "Exact title of the story used, or an empty string" },
        "needs_story": { "type": "boolean", "description": "True if the question is about experience the user has not described" },
    })
}

fn drafts_schema() -> Value {
    let mut fields = answer_fields();
    fields["topic"] = json!({ "type": "string", "enum": ["technical", "experience", "company"] });
    fields["question"] = json!({ "type": "string" });
    object(json!({ "questions": { "type": "array", "items": object(fields) } }))
}

fn story_schema() -> Value {
    let text = json!({ "type": "string" });
    object(json!({
        "title": text, "situation": text, "task": text, "action": text, "result": text, "short": text,
        "missing": { "type": "array", "items": { "type": "string" } },
    }))
}

// ---- requests -------------------------------------------------------------------------------

pub enum Ask<'a> {
    /// The first set, or more questions besides the existing ones.
    Questions,
    /// Another draft for one question (or the first one, for the user's own).
    Answer(&'a PrepQuestion),
}

/// A streaming request whose answer is JSON by `schema`.
pub fn request(system: String, mut content: Vec<Value>, task: String, schema: Value, max_tokens: u32) -> Value {
    content.push(json!({ "type": "text", "text": task }));
    json!({
        "max_tokens": max_tokens,
        "stream": true,
        "output_config": { "format": { "type": "json_schema", "schema": schema } },
        "system": [{ "type": "text", "text": system, "cache_control": { "type": "ephemeral" } }],
        "messages": [{ "role": "user", "content": content }],
    })
}

pub fn build_request(profile: &Profile, stories: &[Story], card: &Interview, ask: &Ask) -> Value {
    let me = i18n::t("speaker.me");
    let language = i18n::t(match card.language_them {
        SttLanguage::Uk => "prompt.prep_lang_uk",
        SttLanguage::En => "prompt.prep_lang_en",
        SttLanguage::No => "prompt.prep_lang_no",
        SttLanguage::It => "prompt.prep_lang_it",
        SttLanguage::Auto => "prompt.prep_lang_auto",
    });
    let mut system = format!("{}\n{language}", i18n::tf("prompt.prep_system", &[("me", &me)]));
    for part in [profile.system_text(), card.card_text(), stories::block(stories)].into_iter().flatten() {
        system.push_str("\n\n");
        system.push_str(&part);
    }
    match ask {
        Ask::Questions => {
            let existing: Vec<String> =
                card.prep.iter().filter(|q| !q.question.trim().is_empty()).map(|q| format!("- {}", q.question.trim())).collect();
            let task = if existing.is_empty() {
                i18n::tf("prompt.prep_first", &[("me", &me)])
            } else {
                i18n::tf("prompt.prep_more", &[("me", &me), ("existing", &existing.join("\n"))])
            };
            request(system, profile.document_blocks(), task, drafts_schema(), 16_000)
        }
        Ask::Answer(q) => {
            let task = if q.answer.trim().is_empty() {
                i18n::tf("prompt.prep_answer", &[("question", &q.question.trim())])
            } else {
                i18n::tf("prompt.prep_redraft", &[("question", &q.question.trim()), ("answer", &q.answer.trim())])
            };
            request(system, profile.document_blocks(), task, object(answer_fields()), 4_000)
        }
    }
}

pub fn build_story_request(story: &Story) -> Value {
    let system = i18n::tf("prompt.story_system", &[("me", &i18n::t("speaker.me"))]);
    let mut text = story.text();
    if !story.short.trim().is_empty() {
        text.push_str(&format!("\n{}: {}", i18n::t("story.short"), story.short.trim()));
    }
    request(system, Vec::new(), i18n::tf("prompt.story_task", &[("story", &text)]), story_schema(), 4_000)
}

/// Reads a finished JSON answer.
pub fn read_json<T: DeserializeOwned>(text: &str, stop_reason: Option<&str>) -> Result<T, String> {
    match stop_reason {
        Some("refusal") => return Err(i18n::t("answer.refusal")),
        Some("max_tokens") => return Err(i18n::t("prep.err_cut")),
        _ => {}
    }
    serde_json::from_str(text).map_err(|e| {
        log::warn!("prep: unreadable answer ({e})");
        i18n::t("prep.err_unreadable")
    })
}

/// Sends the request to the first model of "preparation" that can work and reads the JSON
/// answer; returns it with the cost in USD.
pub async fn ask_json<T: DeserializeOwned>(app: &AppHandle, body: &Value) -> Result<(T, f64), String> {
    ask(app, body, order::plan(app, Group::Prep, "")).await
}

/// The same when the user is waiting in front of the screen: one level less deep.
pub async fn ask_quick<T: DeserializeOwned>(app: &AppHandle, body: &Value) -> Result<(T, f64), String> {
    let mut candidates = order::plan(app, Group::Prep, "");
    for c in &mut candidates {
        c.effort = c.effort.quicker();
    }
    ask(app, body, candidates).await
}

async fn ask<T: DeserializeOwned>(app: &AppHandle, body: &Value, candidates: Vec<Candidate>) -> Result<(T, f64), String> {
    let mut text = String::new();
    let result = relay(&candidates, body, false, |m, e| order::model_failed(app, m, e), |e| match e {
        RelayEvent::Text(t) => text.push_str(&t),
        RelayEvent::Switched { from, to, error, .. } => {
            text.clear();
            let args: [(&str, &dyn std::fmt::Display); 3] = [("to", &to.label), ("from", &from.label), ("reason", &order::reason(error))];
            crate::overlay::notify(app, i18n::tf("switch.continued", &args));
        }
    })
    .await;
    let done = result.map_err(|e| e.map_or_else(|| i18n::t("answer.err_no_key"), |e| e.to_string()))?;
    let parsed = read_json(&text, done.outcome.stop_reason.as_deref())?;
    Ok((parsed, crate::cost::usd(done.model.id, &done.outcome.usage)))
}

fn story_id(stories: &[Story], title: &str) -> Option<String> {
    let title = title.trim().to_lowercase();
    stories.iter().find(|s| !title.is_empty() && s.title.trim().to_lowercase() == title).map(|s| s.id.clone())
}

/// Adds new questions to the card, skipping blanks and ones it already has.
pub fn merge(card: &mut Interview, drafts: Vec<DraftQuestion>, stories: &[Story]) -> usize {
    let key = |s: &str| s.trim().to_lowercase();
    let mut added = 0;
    for d in drafts {
        let known = card.prep.iter().any(|q| key(&q.question) == key(&d.question));
        if d.question.trim().is_empty() || known || card.prep.len() >= MAX_QUESTIONS {
            continue;
        }
        card.prep.push(PrepQuestion {
            id: crate::presets::new_id(),
            topic: d.topic,
            question: d.question.trim().to_owned(),
            answer: d.answer.trim().to_owned(),
            story_id: story_id(stories, &d.story),
            needs_story: d.needs_story,
            pinned: false,
        });
        added += 1;
    }
    added
}

// ---- Tauri commands -------------------------------------------------------------------------

/// Stops early, before anything is read or built, if no model has a key.
pub fn ensure_model(app: &AppHandle) -> Result<(), String> {
    if order::usable_models(app, Group::Prep, "").is_empty() { Err(i18n::t("answer.err_no_key")) } else { Ok(()) }
}

fn card(app: &AppHandle, id: &str) -> Result<Interview, String> {
    let all = app.state::<InterviewStore>().snapshot().interviews;
    all.into_iter().find(|i| i.id == id).ok_or_else(|| i18n::t("interview.err_missing"))
}

#[derive(Debug, Clone, Serialize)]
pub struct Generated {
    pub added: usize,
    pub usd: f64,
}

#[tauri::command]
pub async fn generate_questions(app: AppHandle, interview_id: String) -> Result<Generated, String> {
    ensure_model(&app)?;
    let stories = app.state::<StoryStore>().all();
    let body = {
        let card = card(&app, &interview_id)?;
        build_request(&app.state::<ProfileStore>().get(), &stories, &card, &Ask::Questions)
    };
    let (drafts, usd) = ask_json::<Drafts>(&app, &body).await?;
    let added = interviews::change_card(&app, &interview_id, |c| Ok(merge(c, drafts.questions, &stories)))?;
    Ok(Generated { added, usd })
}

/// A new draft for one question; the text in the field is replaced.
#[tauri::command]
pub async fn redraft_question(app: AppHandle, interview_id: String, question_id: String) -> Result<PrepQuestion, String> {
    ensure_model(&app)?;
    let stories = app.state::<StoryStore>().all();
    let body = {
        let card = card(&app, &interview_id)?;
        let q = card.prep.iter().find(|q| q.id == question_id).ok_or_else(|| i18n::t("prep.err_missing"))?;
        build_request(&app.state::<ProfileStore>().get(), &stories, &card, &Ask::Answer(q))
    };
    let (draft, _) = ask_json::<Redraft>(&app, &body).await?;
    interviews::change_card(&app, &interview_id, |c| {
        let q = c.prep.iter_mut().find(|q| q.id == question_id).ok_or_else(|| i18n::t("prep.err_missing"))?;
        q.answer = draft.answer.trim().to_owned();
        q.story_id = story_id(&stories, &draft.story);
        q.needs_story = draft.needs_story;
        Ok(q.clone())
    })
}

/// Adds an empty question of the user's own.
#[tauri::command]
pub fn add_question(app: AppHandle, interview_id: String) -> Result<PrepQuestion, String> {
    interviews::change_card(&app, &interview_id, |c| {
        if c.prep.len() >= MAX_QUESTIONS {
            return Err(i18n::tf("prep.err_too_many", &[("max", &MAX_QUESTIONS)]));
        }
        let q = PrepQuestion { id: crate::presets::new_id(), topic: Topic::Own, ..Default::default() };
        c.prep.push(q.clone());
        Ok(q)
    })
}

#[tauri::command]
pub fn save_question(app: AppHandle, interview_id: String, question: PrepQuestion) -> Result<(), String> {
    if question.question.chars().count() > MAX_QUESTION_CHARS || question.answer.chars().count() > MAX_ANSWER_CHARS {
        return Err(i18n::tf("prep.err_too_long", &[("max", &MAX_ANSWER_CHARS)]));
    }
    interviews::change_card(&app, &interview_id, |c| {
        // A late save must not bring a deleted question back.
        if let Some(slot) = c.prep.iter_mut().find(|q| q.id == question.id) {
            *slot = question;
        }
        Ok(())
    })
}

#[tauri::command]
pub fn delete_question(app: AppHandle, interview_id: String, question_id: String) -> Result<(), String> {
    interviews::change_card(&app, &interview_id, |c| {
        c.prep.retain(|q| q.id != question_id);
        Ok(())
    })
}

#[tauri::command]
pub fn save_sheet(app: AppHandle, interview_id: String, sheet: Sheet) -> Result<(), String> {
    if sheet.facts.chars().count() > MAX_FACTS_CHARS {
        return Err(i18n::tf("prep.err_too_long", &[("max", &MAX_FACTS_CHARS)]));
    }
    interviews::change_card(&app, &interview_id, |c| {
        c.sheet = sheet;
        Ok(())
    })
}

/// Claude puts what the user wrote into the story's fields. Nothing is saved here: the form
/// shows the result and can undo it.
#[tauri::command]
pub async fn complete_story(app: AppHandle, story: Story) -> Result<StoryDraft, String> {
    let (draft, _) = ask_json::<StoryDraft>(&app, &build_story_request(&story)).await?;
    Ok(draft)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn draft(question: &str, story: &str) -> DraftQuestion {
        DraftQuestion { topic: Topic::Experience, question: question.into(), answer: "a".into(), story: story.into(), needs_story: false }
    }

    fn stories() -> Vec<Story> {
        vec![Story { id: "s1".into(), title: "Білінг".into(), action: "Outbox".into(), ..Default::default() }]
    }

    #[test]
    fn request_asks_for_json_by_a_closed_schema() {
        let card = Interview { job: "Rust".into(), language_them: SttLanguage::En, ..Default::default() };
        let profile = Profile { about: "5 років Rust".into(), ..Default::default() };
        let r = build_request(&profile, &stories(), &card, &Ask::Questions);
        assert_eq!(r["output_config"]["format"]["type"], "json_schema");
        let schema = &r["output_config"]["format"]["schema"];
        assert_eq!(schema["additionalProperties"], false);
        let item = &schema["properties"]["questions"]["items"];
        assert_eq!(item["additionalProperties"], false);
        assert_eq!(item["required"].as_array().unwrap().len(), 5);
        let system = r["system"][0]["text"].as_str().unwrap();
        assert!(system.contains("5 років Rust") && system.contains("Outbox") && system.contains("Rust"));
        assert!(!system.contains("<story>"), "the call-time tag rule does not belong here");
        for banned in ["temperature", "thinking", "tool_choice"] {
            assert!(r.get(banned).is_none());
        }
    }

    #[test]
    fn later_runs_list_the_existing_questions() {
        let mut card = Interview { job: "Rust".into(), ..Default::default() };
        merge(&mut card, vec![draft("Що таке Pin?", "")], &[]);
        let r = build_request(&Profile::default(), &[], &card, &Ask::Questions);
        assert!(r["messages"][0]["content"][0]["text"].as_str().unwrap().contains("- Що таке Pin?"));
    }

    #[test]
    fn merge_links_stories_and_skips_blanks_and_repeats() {
        let mut card = Interview::default();
        let added = merge(&mut card, vec![draft("Q1", " білінг "), draft("  ", ""), draft("q1 ", ""), draft("Q2", "вигадана")], &stories());
        assert_eq!(added, 2);
        assert_eq!(card.prep[0].story_id.as_deref(), Some("s1"));
        assert_eq!(card.prep[1].story_id, None, "an unknown story is not linked");
        assert_ne!(card.prep[0].id, card.prep[1].id);
    }

    #[test]
    fn prepared_answers_skip_unanswered_questions() {
        let q = |question: &str, answer: &str| PrepQuestion { question: question.into(), answer: answer.into(), ..Default::default() };
        assert_eq!(prepared_answers(&[q("Чому ми?", ""), q("", "x")]), None);
        assert_eq!(prepared_answers(&[q("Чому ми?", "Бо\nAPI")]).unwrap(), "- Чому ми?\n  Бо\n  API");
    }

    #[test]
    fn story_request_carries_what_the_user_wrote() {
        let r = build_story_request(&stories()[0]);
        let text = r["messages"][0]["content"][0]["text"].as_str().unwrap();
        assert!(text.contains("Білінг") && text.contains("Outbox"));
        assert_eq!(r["output_config"]["format"]["schema"]["properties"]["missing"]["type"], "array");
    }
}
