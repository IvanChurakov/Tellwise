//! System-prompt presets stored in `%APPDATA%\InterviewHelper\presets.json`.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::jsonfile;

/// Models offered in presets (id, label).
pub const MODELS: &[(&str, &str)] = &[
    ("claude-sonnet-5-5", "Sonnet 5.5"),
    ("claude-opus-5-5", "Opus 5.5"),
    ("claude-haiku-5-5", "Haiku 5.5 (найшвидша)"),
];
pub const DEFAULT_MODEL: &str = "claude-sonnet-5-5";
pub const MAX_TOKENS_RANGE: std::ops::RangeInclusive<u32> = 64..=16_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Effort {
    #[default]
    Low,
    Medium,
    High,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Length {
    #[default]
    Concise,
    Detailed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AnswerLanguage {
    /// Answer in the language of the question.
    #[default]
    Auto,
    Uk,
    En,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Preset {
    pub id: String,
    pub name: String,
    pub prompt: String,
    #[serde(default = "default_model")]
    pub model: String,
    #[serde(default = "default_max_tokens")]
    pub max_tokens: u32,
    #[serde(default)]
    pub effort: Effort,
    #[serde(default)]
    pub length: Length,
    #[serde(default)]
    pub language: AnswerLanguage,
}

fn default_model() -> String {
    DEFAULT_MODEL.into()
}

fn default_max_tokens() -> u32 {
    1024
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct PresetFile {
    version: u32,
    active_id: String,
    presets: Vec<Preset>,
}

#[derive(Debug, thiserror::Error, PartialEq)]
pub enum PresetError {
    #[error("пресет не знайдено")]
    NotFound,
    #[error("не можна видалити останній пресет")]
    LastPreset,
    #[error("некоректний пресет: {0}")]
    Invalid(String),
}

pub fn default_presets() -> Vec<Preset> {
    let p = |id: &str, name: &str, prompt: &str, length: Length, effort: Effort, max_tokens: u32| Preset {
        id: id.into(),
        name: name.into(),
        prompt: prompt.into(),
        model: DEFAULT_MODEL.into(),
        max_tokens,
        effort,
        length,
        language: AnswerLanguage::Auto,
    };
    vec![
        p(
            "tech-interview",
            "Технічна співбесіда (коротко, по суті)",
            "Ти — непомітний помічник кандидата на технічній співбесіді. Співрозмовник ставить \
             питання, а ти даєш кандидату готову відповідь, яку він скаже своїми словами: суть — \
             у першому реченні, далі 2–4 ключові пункти. Код — лише якщо питання про код, і \
             тоді мінімальний робочий приклад. Без вступів, без повторення питання, без \
             застережень.",
            Length::Concise,
            Effort::Low,
            1024,
        ),
        p(
            "behavioral-star",
            "Behavioral (STAR)",
            "Допоможи відповісти на поведінкове питання за методом STAR: Ситуація, Завдання, \
             Дії, Результат — по одному-два речення на кожен пункт, з конкретикою і вимірюваним \
             результатом. Якщо в транскрипті є факти про досвід кандидата (репліки «Я»), \
             спирайся на них; інакше дай правдоподібний шаблон і познач [у дужках] місця, які \
             кандидат має підставити.",
            Length::Concise,
            Effort::Low,
            1024,
        ),
        p(
            "translate-uk-en",
            "Переклад UA↔EN",
            "Перекладай останню репліку співрозмовника: з англійської — українською, з \
             української — англійською. Видай лише переклад природною мовою, без пояснень. Якщо \
             репліка — питання до кандидата, після перекладу додай один рядок із короткою \
             відповіддю мовою оригіналу.",
            Length::Concise,
            Effort::Low,
            768,
        ),
        p(
            "call-summary",
            "Підсумок дзвінка / action items",
            "Зроби підсумок розмови за транскриптом: ключові теми, домовленості, відкриті \
             питання та action items (хто, що, до коли). Формат — короткі списки під \
             заголовками. Не вигадуй того, чого немає в транскрипті.",
            Length::Detailed,
            Effort::Medium,
            2048,
        ),
        p(
            "general",
            "Загальний асистент",
            "Ти — корисний асистент, що слухає розмову. Відповідай на останнє питання або \
             прохання по суті, коротко і чітко.",
            Length::Concise,
            Effort::Low,
            1024,
        ),
    ]
}

fn starter_file() -> PresetFile {
    let presets = default_presets();
    PresetFile { version: 1, active_id: presets[0].id.clone(), presets }
}

fn validate(p: &Preset) -> Result<(), PresetError> {
    if p.id.trim().is_empty() {
        return Err(PresetError::Invalid("порожній id".into()));
    }
    if p.name.trim().is_empty() {
        return Err(PresetError::Invalid("назва не може бути порожньою".into()));
    }
    if p.prompt.trim().is_empty() {
        return Err(PresetError::Invalid("текст промпта не може бути порожнім".into()));
    }
    if !MODELS.iter().any(|(m, _)| *m == p.model) {
        return Err(PresetError::Invalid(format!("невідома модель {}", p.model)));
    }
    if !MAX_TOKENS_RANGE.contains(&p.max_tokens) {
        return Err(PresetError::Invalid(format!(
            "max_tokens має бути від {} до {}",
            MAX_TOKENS_RANGE.start(),
            MAX_TOKENS_RANGE.end()
        )));
    }
    Ok(())
}

pub fn default_path() -> PathBuf {
    crate::settings::app_data_dir().join("presets.json")
}

pub struct PresetStore {
    path: PathBuf,
    file: PresetFile,
}

impl PresetStore {
    /// Never fails: missing, corrupt or empty files give the starter presets.
    pub fn load(path: &Path) -> Self {
        let mut file: PresetFile = jsonfile::load(path, "presets").unwrap_or_else(starter_file);
        if file.presets.is_empty() {
            file = starter_file();
        }
        if !file.presets.iter().any(|p| p.id == file.active_id) {
            file.active_id = file.presets[0].id.clone();
        }
        Self { path: path.to_owned(), file }
    }

    pub fn save(&self) -> Result<(), jsonfile::JsonFileError> {
        jsonfile::save(&self.path, &self.file)
    }

    pub fn list(&self) -> &[Preset] {
        &self.file.presets
    }

    pub fn active(&self) -> &Preset {
        // `load` and every mutation keep `active_id` pointing at an existing preset.
        self.file
            .presets
            .iter()
            .find(|p| p.id == self.file.active_id)
            .unwrap_or(&self.file.presets[0])
    }

    fn index(&self, id: &str) -> Result<usize, PresetError> {
        self.file.presets.iter().position(|p| p.id == id).ok_or(PresetError::NotFound)
    }

    /// Adds or replaces (by id) after validation.
    pub fn upsert(&mut self, preset: Preset) -> Result<(), PresetError> {
        validate(&preset)?;
        match self.index(&preset.id) {
            Ok(i) => self.file.presets[i] = preset,
            Err(_) => self.file.presets.push(preset),
        }
        Ok(())
    }

    pub fn delete(&mut self, id: &str) -> Result<(), PresetError> {
        let i = self.index(id)?;
        if self.file.presets.len() == 1 {
            return Err(PresetError::LastPreset);
        }
        self.file.presets.remove(i);
        if self.file.active_id == id {
            self.file.active_id = self.file.presets[i.min(self.file.presets.len() - 1)].id.clone();
        }
        Ok(())
    }

    /// Copies a preset right after the original; returns the copy.
    pub fn duplicate(&mut self, id: &str) -> Result<Preset, PresetError> {
        let i = self.index(id)?;
        let mut copy = self.file.presets[i].clone();
        copy.id = new_id();
        copy.name = format!("{} (копія)", copy.name);
        self.file.presets.insert(i + 1, copy.clone());
        Ok(copy)
    }

    pub fn set_active(&mut self, id: &str) -> Result<(), PresetError> {
        self.index(id)?;
        self.file.active_id = id.to_owned();
        Ok(())
    }

    /// Moves the active preset by `delta` positions, wrapping around.
    pub fn cycle(&mut self, delta: i32) -> &Preset {
        let n = self.file.presets.len() as i64;
        let current = self.index(&self.file.active_id.clone()).unwrap_or(0) as i64;
        let next = (current + i64::from(delta)).rem_euclid(n) as usize;
        self.file.active_id = self.file.presets[next].id.clone();
        &self.file.presets[next]
    }

    pub fn reset(&mut self) {
        self.file = starter_file();
    }
}

/// Fresh id for a new or duplicated preset.
pub fn new_id() -> String {
    use std::sync::atomic::{AtomicU32, Ordering};
    static COUNTER: AtomicU32 = AtomicU32::new(0);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or_default();
    format!("p{nanos:x}{:x}", COUNTER.fetch_add(1, Ordering::Relaxed))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use tempfile::tempdir;

    fn store() -> (tempfile::TempDir, PresetStore) {
        let dir = tempdir().unwrap();
        let s = PresetStore::load(&dir.path().join("presets.json"));
        (dir, s)
    }

    #[test]
    fn five_starters_with_unique_ids_and_valid_fields() {
        let presets = default_presets();
        assert_eq!(presets.len(), 5);
        let mut ids: Vec<_> = presets.iter().map(|p| p.id.as_str()).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), 5);
        for p in &presets {
            assert!(!p.name.is_empty() && !p.prompt.is_empty());
            assert!(MODELS.iter().any(|(m, _)| *m == p.model), "{}", p.model);
            assert!(MAX_TOKENS_RANGE.contains(&p.max_tokens));
        }
        let names: Vec<_> = presets.iter().map(|p| p.name.as_str()).collect();
        assert!(names.iter().any(|n| n.contains("Технічна")));
        assert!(names.iter().any(|n| n.contains("STAR")));
        assert!(names.iter().any(|n| n.contains("Переклад")));
        assert!(names.iter().any(|n| n.contains("Підсумок")));
        assert!(names.iter().any(|n| n.contains("Загальний")));
    }

    #[test]
    fn missing_file_gives_starters_and_first_active() {
        let (_d, s) = store();
        assert_eq!(s.list().len(), 5);
        assert_eq!(s.active().id, s.list()[0].id);
    }

    #[test]
    fn roundtrip_keeps_edits_and_active() {
        let (dir, mut s) = store();
        let mut p = s.list()[2].clone();
        p.prompt = "Новий промпт".into();
        s.upsert(p.clone()).unwrap();
        s.set_active(&p.id).unwrap();
        s.save().unwrap();
        let again = PresetStore::load(&dir.path().join("presets.json"));
        assert_eq!(again.active(), &p);
        assert_eq!(again.list().len(), 5);
    }

    #[test]
    fn corrupt_file_gives_starters_and_backup() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("presets.json");
        fs::write(&path, "{ nope").unwrap();
        let s = PresetStore::load(&path);
        assert_eq!(s.list().len(), 5);
        assert!(dir.path().join("presets.json.bak").exists());
    }

    #[test]
    fn empty_list_or_unknown_active_is_repaired() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("presets.json");
        fs::write(&path, r#"{"version":1,"active_id":"x","presets":[]}"#).unwrap();
        assert_eq!(PresetStore::load(&path).list().len(), 5);
        let one = r#"{"version":1,"active_id":"gone","presets":[{"id":"a","name":"A","prompt":"p"}]}"#;
        fs::write(&path, one).unwrap();
        let s = PresetStore::load(&path);
        assert_eq!(s.active().id, "a");
        assert_eq!(s.active().model, DEFAULT_MODEL); // missing fields take defaults
        assert_eq!(s.active().max_tokens, 1024);
    }

    #[test]
    fn upsert_adds_and_validates() {
        let (_d, mut s) = store();
        let p = Preset { id: new_id(), name: "Мій".into(), prompt: "Будь стислим".into(), ..s.list()[0].clone() };
        s.upsert(p.clone()).unwrap();
        assert_eq!(s.list().len(), 6);
        assert!(matches!(s.upsert(Preset { name: "  ".into(), ..p.clone() }), Err(PresetError::Invalid(_))));
        assert!(matches!(s.upsert(Preset { prompt: "".into(), ..p.clone() }), Err(PresetError::Invalid(_))));
        assert!(matches!(s.upsert(Preset { model: "gpt".into(), ..p.clone() }), Err(PresetError::Invalid(_))));
        assert!(matches!(s.upsert(Preset { max_tokens: 10, ..p.clone() }), Err(PresetError::Invalid(_))));
        assert!(matches!(s.upsert(Preset { max_tokens: 99_999, ..p }), Err(PresetError::Invalid(_))));
    }

    #[test]
    fn delete_moves_active_and_refuses_last() {
        let (_d, mut s) = store();
        let first = s.list()[0].id.clone();
        s.delete(&first).unwrap();
        assert_eq!(s.list().len(), 4);
        assert_ne!(s.active().id, first);
        assert_eq!(s.delete("nope"), Err(PresetError::NotFound));
        while s.list().len() > 1 {
            let id = s.list()[0].id.clone();
            s.delete(&id).unwrap();
        }
        let last = s.list()[0].id.clone();
        assert_eq!(s.delete(&last), Err(PresetError::LastPreset));
    }

    #[test]
    fn duplicate_gets_new_id_and_copy_suffix_after_original() {
        let (_d, mut s) = store();
        let orig = s.list()[1].clone();
        let copy = s.duplicate(&orig.id).unwrap();
        assert_ne!(copy.id, orig.id);
        assert_eq!(copy.name, format!("{} (копія)", orig.name));
        assert_eq!(copy.prompt, orig.prompt);
        assert_eq!(s.list()[2].id, copy.id);
        assert_eq!(s.duplicate("nope"), Err(PresetError::NotFound));
    }

    #[test]
    fn cycle_wraps_both_ways() {
        let (_d, mut s) = store();
        let ids: Vec<_> = s.list().iter().map(|p| p.id.clone()).collect();
        assert_eq!(s.cycle(1).id, ids[1]);
        assert_eq!(s.cycle(-2).id, ids[4]);
        assert_eq!(s.cycle(1).id, ids[0]);
    }

    #[test]
    fn set_active_unknown_is_error() {
        let (_d, mut s) = store();
        assert_eq!(s.set_active("nope"), Err(PresetError::NotFound));
    }

    #[test]
    fn reset_restores_starters() {
        let (_d, mut s) = store();
        let id = s.list()[0].id.clone();
        s.delete(&id).unwrap();
        s.reset();
        assert_eq!(s.list().len(), 5);
        assert_eq!(s.active().id, s.list()[0].id);
    }

    #[test]
    fn new_ids_are_unique() {
        let ids: std::collections::HashSet<_> = (0..100).map(|_| new_id()).collect();
        assert_eq!(ids.len(), 100);
    }
}
