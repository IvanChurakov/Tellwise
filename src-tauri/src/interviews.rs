//! Interview cards (company, role, stage, vacancy, notes…), stored only locally in
//! `%APPDATA%\Tellwise\interviews.json`. The active card joins the cached system prompt
//! and sets the preset and the other person's language.

use std::{
    path::{Path, PathBuf},
    sync::Mutex,
};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager};

use crate::{
    i18n, jsonfile,
    prep::{PrepQuestion, Sheet, prepared_answers},
    profile::ProfileStore,
    stt::SttLanguage,
};

/// All text of one card together, in characters.
pub const MAX_TEXT_CHARS: usize = 60_000;
pub const EVT_INTERVIEWS: &str = "interviews://changed";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Stage {
    Hr,
    #[default]
    Technical,
    Behavioral,
    SystemDesign,
    Final,
    Other,
}

impl Stage {
    fn key(self) -> &'static str {
        match self {
            Stage::Hr => "stage.hr",
            Stage::Technical => "stage.technical",
            Stage::Behavioral => "stage.behavioral",
            Stage::SystemDesign => "stage.system_design",
            Stage::Final => "stage.final",
            Stage::Other => "stage.other",
        }
    }

    /// What usually comes after this stage ("duplicate for the next stage").
    fn next(self) -> Self {
        match self {
            Stage::Hr => Stage::Technical,
            Stage::Technical => Stage::Behavioral,
            Stage::Behavioral => Stage::SystemDesign,
            Stage::SystemDesign | Stage::Final => Stage::Final,
            Stage::Other => Stage::Other,
        }
    }
}

/// What a card is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    #[default]
    Interview,
    /// A work meeting: title, participants and agenda; no preparation or practice.
    Meeting,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Interview {
    pub id: String,
    pub kind: Kind,
    /// No reminder before its time.
    pub no_reminder: bool,
    pub company: String,
    pub role: String,
    pub stage: Stage,
    /// Local date and time as the form gives it ("2026-12-15T15:00").
    pub at: Option<String>,
    pub preset_id: Option<String>,
    pub language_them: SttLanguage,
    pub job: String,
    pub notes: String,
    /// The user's questions to them, one per line.
    pub questions: String,
    /// Likely questions with draft answers (see `crate::prep`).
    pub prep: Vec<PrepQuestion>,
    pub sheet: Sheet,
}

impl Interview {
    fn texts(&self) -> [&String; 5] {
        [&self.company, &self.role, &self.job, &self.notes, &self.questions]
    }

    /// The card for answers during the interview: what it is about plus the prepared answers.
    pub fn prompt_text(&self) -> Option<String> {
        let prepared = prepared_answers(&self.prep).map(|lines| {
            format!("{}\n<prepared>\n{lines}\n</prepared>", i18n::tf("prompt.prepared_intro", &[("me", &i18n::t("speaker.me"))]))
        });
        let parts: Vec<String> = [self.card_text(), prepared].into_iter().flatten().collect();
        (!parts.is_empty()).then(|| parts.join("\n\n"))
    }

    /// The card as a block for a system prompt; `None` when there is nothing to tell.
    pub fn card_text(&self) -> Option<String> {
        if self.texts().iter().all(|s| s.trim().is_empty()) {
            return None;
        }
        let me = i18n::t("speaker.me");
        if self.kind == Kind::Meeting {
            return self.meeting_text(&me);
        }
        let mut lines = Vec::new();
        for (key, value) in [("interview.company", &self.company), ("interview.role", &self.role)] {
            if !value.trim().is_empty() {
                lines.push(format!("{}: {}", i18n::t(key), value.trim()));
            }
        }
        lines.push(format!("{}: {}", i18n::t("interview.stage"), i18n::t(self.stage.key())));
        let mut body = lines.join("\n");
        for (title, value) in [
            (i18n::t("interview.job"), &self.job),
            (i18n::t("interview.notes"), &self.notes),
            (i18n::tf("prompt.interview_questions", &[("me", &me)]), &self.questions),
        ] {
            if !value.trim().is_empty() {
                body.push_str(&format!("\n\n## {title}\n{}", value.trim()));
            }
        }
        Some(format!("{}\n<interview>\n{body}\n</interview>", i18n::tf("prompt.interview_intro", &[("me", &me)])))
    }

    /// A meeting for a system prompt: company holds the title, role the participants and notes
    /// the agenda.
    fn meeting_text(&self, me: &str) -> Option<String> {
        let mut body = Vec::new();
        for (key, value) in [("meeting.title", &self.company), ("meeting.people", &self.role), ("meeting.agenda", &self.notes)] {
            if !value.trim().is_empty() {
                body.push(format!("## {}\n{}", i18n::t(key), value.trim()));
            }
        }
        (!body.is_empty()).then(|| format!("{}\n<meeting>\n{}\n</meeting>", i18n::tf("prompt.meeting_intro", &[("me", &me)]), body.join("\n\n")))
    }

    fn validate(&self) -> Result<(), String> {
        if self.texts().iter().map(|s| s.chars().count()).sum::<usize>() > MAX_TEXT_CHARS {
            return Err(i18n::tf("interview.err_too_long", &[("max", &MAX_TEXT_CHARS)]));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Interviews {
    pub interviews: Vec<Interview>,
    pub active_id: Option<String>,
}

impl Interviews {
    pub fn active(&self) -> Option<&Interview> {
        self.get(self.active_id.as_deref()?)
    }

    fn get(&self, id: &str) -> Option<&Interview> {
        self.interviews.iter().find(|i| i.id == id)
    }

    /// Replaces the card with the same id, or adds it.
    fn upsert(&mut self, interview: Interview) -> Result<(), String> {
        interview.validate()?;
        match self.interviews.iter_mut().find(|i| i.id == interview.id) {
            Some(slot) => *slot = interview,
            None => self.interviews.push(interview),
        }
        Ok(())
    }

    /// `upsert` that keeps the stored questions and cheat sheet.
    fn upsert_form(&mut self, mut interview: Interview) -> Result<(), String> {
        if let Some(stored) = self.get(&interview.id) {
            interview.prep = stored.prep.clone();
            interview.sheet = stored.sheet.clone();
        }
        self.upsert(interview)
    }

    fn delete(&mut self, id: &str) {
        self.interviews.retain(|i| i.id != id);
        if self.active_id.as_deref() == Some(id) {
            self.active_id = None;
        }
    }

    /// A copy for the next stage: same company, texts and cheat sheet, no date. The questions
    /// stay behind: they were for the old stage.
    fn duplicate(&mut self, id: &str, new_id: String) -> Result<Interview, String> {
        let source = self.get(id).ok_or_else(|| i18n::t("interview.err_missing"))?;
        let copy = Interview { id: new_id, stage: source.stage.next(), at: None, prep: Vec::new(), ..source.clone() };
        self.interviews.push(copy.clone());
        Ok(copy)
    }

    fn set_active(&mut self, id: Option<String>) -> Result<(), String> {
        if let Some(id) = &id
            && self.get(id).is_none()
        {
            return Err(i18n::t("interview.err_missing"));
        }
        self.active_id = id;
        Ok(())
    }
}

/// Before cards existed the profile held one vacancy and company; they become a card.
fn card_from_profile(job: &str, company: &str, id: String) -> Option<Interview> {
    let parts: Vec<&str> = [job.trim(), company.trim()].into_iter().filter(|s| !s.is_empty()).collect();
    (!parts.is_empty()).then(|| Interview { id, job: parts.join("\n\n"), ..Default::default() })
}

pub struct InterviewStore {
    path: PathBuf,
    data: Mutex<Interviews>,
}

impl InterviewStore {
    pub fn load(profile: &ProfileStore) -> Self {
        Self::load_from(crate::settings::app_data_dir().join("interviews.json"), profile)
    }

    fn load_from(path: PathBuf, profile: &ProfileStore) -> Self {
        let data = if path.exists() {
            jsonfile::load(&path, "interviews").unwrap_or_default()
        } else {
            migrate(&path, profile)
        };
        Self { path, data: Mutex::new(data) }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Interviews> {
        self.data.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn snapshot(&self) -> Interviews {
        self.lock().clone()
    }

    pub fn active(&self) -> Option<Interview> {
        self.lock().active().cloned()
    }

    /// Applies a change and saves it; on any error nothing changes.
    fn change<T>(&self, f: impl FnOnce(&mut Interviews) -> Result<T, String>) -> Result<T, String> {
        let mut guard = self.lock();
        let mut next = guard.clone();
        let out = f(&mut next)?;
        jsonfile::save(&self.path, &next).map_err(|e| e.to_string())?;
        *guard = next;
        Ok(out)
    }

    /// Deletes the file and forgets every card.
    pub fn clear(&self) -> std::io::Result<()> {
        *self.lock() = Interviews::default();
        match std::fs::remove_file(&self.path) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        }
    }
}

/// Moves the profile's vacancy into a card. The profile loses it only once the card is saved.
fn migrate(path: &Path, profile: &ProfileStore) -> Interviews {
    let old = profile.get();
    let Some(card) = card_from_profile(&old.job, &old.company, crate::presets::new_id()) else {
        return Interviews::default();
    };
    let data = Interviews { active_id: Some(card.id.clone()), interviews: vec![card] };
    if let Err(e) = jsonfile::save(path, &data) {
        log::warn!("interviews: {e}");
        return Interviews::default();
    }
    if let Err(e) = profile.forget_job() {
        log::warn!("profile: {e}");
    }
    data
}

pub fn emit(app: &AppHandle) {
    let _ = app.emit(EVT_INTERVIEWS, app.state::<InterviewStore>().snapshot());
}

fn change<T>(app: &AppHandle, f: impl FnOnce(&mut Interviews) -> Result<T, String>) -> Result<T, String> {
    let out = app.state::<InterviewStore>().change(f)?;
    emit(app);
    Ok(out)
}

/// Changes one card in place (questions, cheat sheet).
pub fn change_card<T>(app: &AppHandle, id: &str, f: impl FnOnce(&mut Interview) -> Result<T, String>) -> Result<T, String> {
    change(app, |s| {
        let card = s.interviews.iter_mut().find(|i| i.id == id).ok_or_else(|| i18n::t("interview.err_missing"))?;
        f(card)
    })
}

/// Makes the active card's preset and language the current ones.
fn apply_active(app: &AppHandle) {
    let Some(card) = app.state::<InterviewStore>().active() else { return };
    if let Some(id) = card.preset_id {
        // The preset may have been deleted since; then the current one stays.
        if let Err(e) = crate::answer::set_active_preset(app.clone(), id) {
            log::info!("interview preset: {e}");
        }
    }
    crate::session::set_language_them(app, card.language_them);
}

// ---- Tauri commands -------------------------------------------------------------------------

#[tauri::command]
pub fn get_interviews(store: tauri::State<'_, InterviewStore>) -> Interviews {
    store.snapshot()
}

/// Adds an empty card with the preset and language in use now.
#[tauri::command]
pub fn new_interview(app: AppHandle, kind: Option<Kind>) -> Result<Interview, String> {
    let card = Interview {
        id: crate::presets::new_id(),
        kind: kind.unwrap_or_default(),
        preset_id: Some(crate::answer::active_preset_id(&app)),
        language_them: crate::session::language_them(&app),
        ..Default::default()
    };
    change(&app, |s| s.upsert(card.clone()))?;
    Ok(card)
}

/// Saves the card's form. Questions and the cheat sheet are edited elsewhere (also while this
/// form is open), so the stored ones are kept.
#[tauri::command]
pub fn save_interview(app: AppHandle, interview: Interview) -> Result<(), String> {
    let applied = (interview.preset_id.clone(), interview.language_them);
    let before = app.state::<InterviewStore>().active().filter(|a| a.id == interview.id);
    change(&app, |s| s.upsert_form(interview))?;
    // Editing the active card's preset or language takes effect at once.
    if before.is_some_and(|b| (b.preset_id, b.language_them) != applied) {
        apply_active(&app);
    }
    Ok(())
}

#[tauri::command]
pub fn delete_interview(app: AppHandle, id: String) -> Result<(), String> {
    change(&app, |s| {
        s.delete(&id);
        Ok(())
    })
}

#[tauri::command]
pub fn duplicate_interview(app: AppHandle, id: String) -> Result<Interview, String> {
    change(&app, |s| s.duplicate(&id, crate::presets::new_id()))
}

#[tauri::command]
pub fn set_active_interview(app: AppHandle, id: Option<String>) -> Result<(), String> {
    change(&app, |s| s.set_active(id))?;
    apply_active(&app);
    Ok(())
}

/// "Start the interview": the card becomes active, the overlay appears and listening starts.
/// `fresh` drops the transcript and answers of the previous conversation first.
#[tauri::command]
pub async fn start_interview(app: AppHandle, id: Option<String>, fresh: bool) -> Result<(), String> {
    set_active_interview(app.clone(), id)?;
    if fresh {
        crate::session::clear(&app);
    }
    crate::overlay::show(&app);
    crate::session::start(&app).await?;
    // Before closing: the main window closes for good only when no call runs.
    crate::call::begin(&app);
    crate::overlay::close_main_window(&app);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::profile::Profile;
    use tempfile::tempdir;

    fn card(id: &str) -> Interview {
        Interview { id: id.into(), company: "Acme".into(), ..Default::default() }
    }

    #[test]
    fn prompt_text_has_filled_parts_only() {
        let full = Interview {
            role: "Senior Rust Engineer".into(),
            stage: Stage::SystemDesign,
            job: "PostgreSQL, 5+ років".into(),
            questions: "Як влаштовані чергування?".into(),
            ..card("a")
        };
        let text = full.prompt_text().unwrap();
        assert!(text.contains("<interview>") && text.contains("Acme") && text.contains("Senior Rust Engineer"));
        assert!(text.contains(&i18n::t("stage.system_design")));
        assert!(text.contains("PostgreSQL, 5+ років") && text.contains("Як влаштовані чергування?"));
        assert!(!text.contains(&format!("## {}", i18n::t("interview.notes"))), "{text}");
    }

    #[test]
    fn blank_card_adds_nothing_to_the_prompt() {
        assert_eq!(Interview { id: "a".into(), company: "  ".into(), ..Default::default() }.prompt_text(), None);
    }

    #[test]
    fn upsert_replaces_by_id_and_rejects_huge_text() {
        let mut s = Interviews::default();
        s.upsert(card("a")).unwrap();
        s.upsert(Interview { company: "Globex".into(), ..card("a") }).unwrap();
        assert_eq!(s.interviews.len(), 1);
        assert_eq!(s.interviews[0].company, "Globex");
        assert!(s.upsert(Interview { job: "x".repeat(MAX_TEXT_CHARS + 1), ..card("b") }).is_err());
    }

    #[test]
    fn form_saves_keep_questions_made_meanwhile() {
        let q = PrepQuestion { id: "q".into(), question: "Чому ми?".into(), answer: "Бо API".into(), ..Default::default() };
        let stored = Interview { prep: vec![q], ..card("a") };
        let mut s = Interviews { interviews: vec![stored], active_id: None };
        s.upsert_form(Interview { role: "Lead".into(), ..card("a") }).unwrap();
        assert_eq!(s.interviews[0].role, "Lead");
        assert_eq!(s.interviews[0].prep.len(), 1);
        assert!(s.interviews[0].prompt_text().unwrap().contains("<prepared>\n- Чому ми?\n  Бо API"));
        assert!(!s.interviews[0].card_text().unwrap().contains("Бо API"));
        assert!(s.duplicate("a", "b".into()).unwrap().prep.is_empty());
    }

    #[test]
    fn deleting_the_active_card_leaves_none_active() {
        let mut s = Interviews { interviews: vec![card("a"), card("b")], active_id: Some("a".into()) };
        s.delete("b");
        assert_eq!(s.active_id.as_deref(), Some("a"));
        s.delete("a");
        assert_eq!(s.active_id, None);
        assert!(s.set_active(Some("gone".into())).is_err());
    }

    #[test]
    fn duplicate_moves_to_the_next_stage_without_a_date() {
        let source = Interview { stage: Stage::Hr, at: Some("2026-12-15T15:00".into()), job: "Rust".into(), ..card("a") };
        let mut s = Interviews { interviews: vec![source], active_id: None };
        let copy = s.duplicate("a", "b".into()).unwrap();
        assert_eq!((copy.id.as_str(), copy.stage, copy.at.clone()), ("b", Stage::Technical, None));
        assert_eq!((copy.company.as_str(), copy.job.as_str()), ("Acme", "Rust"));
        assert_eq!(s.interviews.len(), 2);
    }

    #[test]
    fn old_profile_vacancy_becomes_the_active_card_once() {
        let dir = tempdir().unwrap();
        let profile_path = dir.path().join("profile.json");
        let old = Profile { about: "Rust".into(), job: "Backend".into(), company: "Fintech".into(), ..Default::default() };
        jsonfile::save(&profile_path, &old).unwrap();
        let profile = ProfileStore::load_from(profile_path.clone());
        let path = dir.path().join("interviews.json");

        let store = InterviewStore::load_from(path.clone(), &profile);
        let active = store.active().expect("migrated card");
        assert_eq!(active.job, "Backend\n\nFintech");
        assert_eq!((profile.get().about.as_str(), profile.get().job.as_str()), ("Rust", ""));
        assert_eq!(ProfileStore::load_from(profile_path).get().company, "", "saved to disk too");
        assert_eq!(InterviewStore::load_from(path, &profile).snapshot(), store.snapshot());
    }

    #[test]
    fn empty_profile_gives_no_cards_and_a_failed_change_keeps_the_old_data() {
        let dir = tempdir().unwrap();
        let profile = ProfileStore::load_from(dir.path().join("profile.json"));
        let store = InterviewStore::load_from(dir.path().join("interviews.json"), &profile);
        assert_eq!(store.snapshot(), Interviews::default());
        store.change(|s| s.upsert(card("a"))).unwrap();
        let before = store.snapshot();
        let failed = store.change(|s| {
            s.delete("a");
            Err::<(), _>("no".into())
        });
        assert!(failed.is_err());
        assert_eq!(store.snapshot(), before);
    }

    #[test]
    fn a_meeting_tells_the_model_its_title_people_and_agenda() {
        let m = Interview { kind: Kind::Meeting, company: "Sync".into(), role: "Оля, Марко".into(), notes: "1. Статус".into(), ..Default::default() };
        let text = m.card_text().unwrap();
        assert!(text.contains("<meeting>") && text.contains("Sync") && text.contains("Оля, Марко") && text.contains("1. Статус"));
        assert!(!text.contains("<interview>"));
        assert!(Interview { kind: Kind::Meeting, ..Default::default() }.card_text().is_none());
    }
}
