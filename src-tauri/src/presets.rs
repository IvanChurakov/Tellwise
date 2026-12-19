//! System-prompt presets stored in `%APPDATA%\InterviewHelper\presets.json`.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::{
    i18n, jsonfile,
    llm::models::{self, Effort},
};

/// No model of its own: the order in "Models & voice" decides.
pub const BY_ORDER: &str = "";
/// What every preset was made with before that order existed.
const OLD_DEFAULT: &str = "claude-sonnet-5-5";

fn known_model(id: &str) -> bool {
    id == BY_ORDER || models::find(id).is_some()
}

pub const MAX_TOKENS_RANGE: std::ops::RangeInclusive<u32> = 64..=16_000;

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
    No,
    It,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Preset {
    pub id: String,
    pub name: String,
    pub prompt: String,
    /// A model that goes before the order, or empty.
    #[serde(default)]
    pub model: String,
    #[serde(default = "default_max_tokens")]
    pub max_tokens: u32,
    /// How deep to think; `None`: as the board says for the model.
    #[serde(default)]
    pub effort: Option<Effort>,
    #[serde(default)]
    pub length: Length,
    #[serde(default)]
    pub language: AnswerLanguage,
    /// Send the context profile with this preset's answers.
    #[serde(default = "default_true")]
    pub use_profile: bool,
}

fn default_true() -> bool {
    true
}

fn default_max_tokens() -> u32 {
    1024
}

/// 2: presets may leave the model to the order. 3: and the depth to the board.
const VERSION: u32 = 3;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct PresetFile {
    version: u32,
    active_id: String,
    presets: Vec<Preset>,
}

/// A preset file larger than this was not written by the app.
const MAX_SHARED_BYTES: usize = 1_000_000;
const MAX_SHARED: usize = 100;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum IncomingStatus {
    New,
    /// The user already has exactly this one.
    Same,
    /// The user has another preset with this name: the copy gets its own name.
    Differs,
}

/// A preset found in a file, as the import list shows it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Incoming {
    pub name: String,
    pub status: IncomingStatus,
}

/// The file the app writes for sharing: the presets and nothing else about the user.
pub fn to_share(presets: &[Preset]) -> String {
    let list: Vec<serde_json::Value> = presets
        .iter()
        .filter_map(|p| serde_json::to_value(p).ok())
        .map(|mut v| {
            if let Some(o) = v.as_object_mut() {
                o.remove("id");
            }
            v
        })
        .collect();
    serde_json::to_string_pretty(&serde_json::json!({ "app": "Interview Helper", "version": 2, "presets": list })).unwrap_or_default()
}

/// "Fast" was what every preset had and is what the board starts with: not a choice.
fn leave_depth_to_board(p: &mut Preset) {
    p.effort = p.effort.filter(|e| *e != Effort::Low);
}

/// Reads a shared file. Presets without a name or a prompt are skipped; a model this version
/// does not know becomes the default one.
fn from_share(text: &str) -> Result<Vec<Preset>, String> {
    let bad = || i18n::t("presets.err_file");
    if text.len() > MAX_SHARED_BYTES {
        return Err(bad());
    }
    let file: serde_json::Value = serde_json::from_str(text.trim_start_matches('\u{feff}')).map_err(|_| bad())?;
    let old = file["version"].as_u64().unwrap_or(1) < 2;
    let presets: Vec<Preset> = file["presets"]
        .as_array()
        .ok_or_else(bad)?
        .iter()
        .take(MAX_SHARED)
        .filter_map(|v| {
            let mut v = v.clone();
            v.as_object_mut()?.insert("id".into(), new_id().into());
            let mut p: Preset = serde_json::from_value(v).ok()?;
            if !known_model(&p.model) {
                p.model = BY_ORDER.into();
            }
            if old {
                leave_depth_to_board(&mut p);
            }
            p.max_tokens = p.max_tokens.clamp(*MAX_TOKENS_RANGE.start(), *MAX_TOKENS_RANGE.end());
            validate(&p).ok()?;
            Some(p)
        })
        .collect();
    if presets.is_empty() { Err(bad()) } else { Ok(presets) }
}

#[derive(Debug, PartialEq)]
pub enum PresetError {
    NotFound,
    LastPreset,
    Invalid(String),
}

impl std::fmt::Display for PresetError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&match self {
            Self::NotFound => i18n::t("presets.err_not_found"),
            Self::LastPreset => i18n::t("presets.err_last"),
            Self::Invalid(reason) => i18n::tf("presets.err_invalid", &[("reason", reason)]),
        })
    }
}

impl std::error::Error for PresetError {}

/// Starter presets, named and written in the current interface language.
pub fn default_presets() -> Vec<Preset> {
    let p = |id: &str, length: Length, effort: Option<Effort>, max_tokens: u32| Preset {
        id: id.into(),
        name: i18n::t(&format!("preset.{id}.name")),
        prompt: i18n::t(&format!("preset.{id}.prompt")),
        model: BY_ORDER.into(),
        max_tokens,
        effort,
        length,
        language: AnswerLanguage::Auto,
        // Translation needs no résumé.
        use_profile: id != "translate-uk-en",
    };
    vec![
        p("tech-interview", Length::Concise, None, 1024),
        p("behavioral-star", Length::Concise, None, 1024),
        p("translate-uk-en", Length::Concise, None, 768),
        p("call-summary", Length::Detailed, Some(Effort::Medium), 2048),
        p("general", Length::Concise, None, 1024),
    ]
}

/// Texts starters had in earlier versions (id, name, prompt): still not the user's own words.
const OLD_STARTERS: &[(&str, &str, &str)] = &[
    (
        "translate-uk-en",
        "Переклад UA↔EN",
        "Перекладай останню репліку співрозмовника: з англійської — українською, з української — англійською. Видай лише переклад природною мовою, без пояснень. Якщо репліка — питання до кандидата, після перекладу додай один рядок із короткою відповіддю мовою оригіналу.",
    ),
    (
        "translate-uk-en",
        "Translation UA↔EN",
        "Translate the other person’s last line: English into Ukrainian, Ukrainian into English. Output only a natural translation, no explanations. If the line is a question to the candidate, add one line after the translation with a short answer in the original language.",
    ),
];

fn starter_file() -> PresetFile {
    let presets = default_presets();
    PresetFile { version: VERSION, active_id: presets[0].id.clone(), presets }
}

fn validate(p: &Preset) -> Result<(), PresetError> {
    if p.id.trim().is_empty() {
        return Err(PresetError::Invalid(i18n::t("presets.err_empty_id")));
    }
    if p.name.trim().is_empty() {
        return Err(PresetError::Invalid(i18n::t("presets.err_empty_name")));
    }
    if p.prompt.trim().is_empty() {
        return Err(PresetError::Invalid(i18n::t("presets.err_empty_prompt")));
    }
    if !known_model(&p.model) {
        return Err(PresetError::Invalid(i18n::tf("presets.err_unknown_model", &[("model", &p.model)])));
    }
    if !MAX_TOKENS_RANGE.contains(&p.max_tokens) {
        return Err(PresetError::Invalid(i18n::tf(
            "presets.err_max_tokens",
            &[("min", MAX_TOKENS_RANGE.start()), ("max", MAX_TOKENS_RANGE.end())],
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
        if file.version < VERSION {
            // Nobody chose Sonnet: it was simply there. Any other model was a choice.
            if file.version < 2 {
                file.presets.iter_mut().filter(|p| p.model == OLD_DEFAULT).for_each(|p| p.model = BY_ORDER.into());
            }
            file.presets.iter_mut().for_each(leave_depth_to_board);
            file.version = VERSION;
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
        copy.name = i18n::tf("presets.copy_name", &[("name", &copy.name)]);
        self.file.presets.insert(i + 1, copy.clone());
        Ok(copy)
    }

    /// The presets of a shared file, compared with the user's.
    pub fn incoming(&self, text: &str) -> Result<Vec<(Incoming, Preset)>, String> {
        let status = |p: &Preset| {
            if self.file.presets.iter().any(|own| *own == Preset { id: own.id.clone(), ..p.clone() }) {
                IncomingStatus::Same
            } else if self.file.presets.iter().any(|own| own.name == p.name) {
                IncomingStatus::Differs
            } else {
                IncomingStatus::New
            }
        };
        Ok(from_share(text)?.into_iter().map(|p| (Incoming { name: p.name.clone(), status: status(&p) }, p)).collect())
    }

    /// Adds the chosen ones (by position) after the user's own, which never change.
    pub fn import(&mut self, incoming: Vec<(Incoming, Preset)>, chosen: &[usize]) -> Result<usize, PresetError> {
        let mut added = 0;
        for (n, (info, mut preset)) in incoming.into_iter().enumerate() {
            if !chosen.contains(&n) || info.status == IncomingStatus::Same {
                continue;
            }
            if info.status == IncomingStatus::Differs {
                preset.name = i18n::tf("presets.copy_name", &[("name", &preset.name)]);
            }
            self.upsert(preset)?;
            added += 1;
        }
        Ok(added)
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

    /// Starter presets the user never edited switch to `lang`; edited ones stay as they are.
    /// Returns whether anything changed.
    pub fn relocalize_starters(&mut self, lang: &str) -> bool {
        let mut changed = false;
        for p in &mut self.file.presets {
            let (name_key, prompt_key) = (format!("preset.{}.name", p.id), format!("preset.{}.prompt", p.id));
            let untouched = i18n::languages().iter().any(|(code, _)| {
                p.name == i18n::t_in(code, &name_key) && p.prompt == i18n::t_in(code, &prompt_key)
            }) || OLD_STARTERS.contains(&(p.id.as_str(), p.name.as_str(), p.prompt.as_str()));
            if !untouched {
                continue; // not a starter, or edited by the user
            }
            let (name, prompt) = (i18n::t_in(lang, &name_key), i18n::t_in(lang, &prompt_key));
            if p.name != name || p.prompt != prompt {
                p.name = name;
                p.prompt = prompt;
                changed = true;
            }
        }
        changed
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
    fn untouched_starters_follow_the_interface_language_edited_ones_stay() {
        let (_dir, mut s) = store();
        let edited = s.list()[1].id.clone();
        let mut p = s.list()[1].clone();
        p.prompt = "Мій власний промпт".into();
        s.upsert(p).unwrap();

        assert!(s.relocalize_starters("en"));
        let tech = s.list().iter().find(|p| p.id == "tech-interview").unwrap();
        assert_eq!(tech.name, i18n::t_in("en", "preset.tech-interview.name"));
        assert_eq!(tech.prompt, i18n::t_in("en", "preset.tech-interview.prompt"));
        let kept = s.list().iter().find(|p| p.id == edited).unwrap();
        assert_eq!(kept.prompt, "Мій власний промпт");
        assert_eq!(kept.name, i18n::t_in("uk", &format!("preset.{edited}.name")));

        assert!(s.relocalize_starters("uk"));
        let tech = s.list().iter().find(|p| p.id == "tech-interview").unwrap();
        assert_eq!(tech.name, i18n::t_in("uk", "preset.tech-interview.name"));
        assert!(!s.relocalize_starters("uk"), "nothing left to change");
    }

    #[test]
    fn starters_of_an_earlier_version_get_the_new_text() {
        for (id, name, prompt) in OLD_STARTERS {
            let (_dir, mut s) = store();
            let old = Preset { name: (*name).into(), prompt: (*prompt).into(), ..s.list().iter().find(|p| p.id == *id).unwrap().clone() };
            s.upsert(old.clone()).unwrap();
            assert!(s.relocalize_starters("no"));
            let p = s.list().iter().find(|p| p.id == *id).unwrap();
            assert_eq!(p.prompt, i18n::t_in("no", "preset.translate-uk-en.prompt"));
            s.upsert(Preset { name: "Мій".into(), ..old }).unwrap();
            s.relocalize_starters("en");
            assert_eq!(s.list().iter().find(|p| p.id == *id).unwrap().name, "Мій");
        }
    }

    #[test]
    fn older_presets_leave_the_model_to_the_order_unless_it_was_chosen() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("presets.json");
        let preset = |id: &str, model: &str| format!(r#"{{"id":"{id}","name":"N","prompt":"P","model":"{model}"}}"#);
        let file = |version: u32| format!(r#"{{"version":{version},"active_id":"a","presets":[{},{}]}}"#, preset("a", OLD_DEFAULT), preset("b", "claude-opus-5-5"));
        fs::write(&path, file(1)).unwrap();
        let s = PresetStore::load(&path);
        assert_eq!((s.list()[0].model.as_str(), s.list()[1].model.as_str()), (BY_ORDER, "claude-opus-5-5"));
        fs::write(&path, file(2)).unwrap();
        assert_eq!(PresetStore::load(&path).list()[0].model, OLD_DEFAULT, "chosen since");
    }

    #[test]
    fn older_presets_leave_the_depth_to_the_board_unless_it_was_chosen() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("presets.json");
        let list = r#"[{"id":"a","name":"N","prompt":"P","effort":"low"},{"id":"b","name":"M","prompt":"P","effort":"high"}]"#;
        let of = |version: u32| {
            fs::write(&path, format!(r#"{{"version":{version},"active_id":"a","presets":{list}}}"#)).unwrap();
            PresetStore::load(&path).list().iter().map(|p| p.effort).collect::<Vec<_>>()
        };
        assert_eq!(of(2), [None, Some(Effort::High)]);
        assert_eq!(of(3), [Some(Effort::Low), Some(Effort::High)], "chosen since");
        let shared = |version: u32| from_share(&format!(r#"{{"version":{version},"presets":{list}}}"#)).unwrap()[0].effort;
        assert_eq!((shared(1), shared(2)), (None, Some(Effort::Low)));
    }

    #[test]
    fn a_shared_file_comes_back_as_it_was() {
        let (_dir, mine) = store();
        let text = to_share(mine.list());
        assert!(!text.contains("active_id") && !text.contains("\"id\""));
        let back = mine.incoming(&text).unwrap();
        assert_eq!(back.len(), 5);
        assert!(back.iter().all(|(i, _)| i.status == IncomingStatus::Same));
    }

    #[test]
    fn import_adds_the_chosen_and_never_changes_the_users_own() {
        let (_dir, mut s) = store();
        let before = s.list().to_vec();
        let mut shared = vec![before[0].clone(), before[1].clone(), before[2].clone()];
        shared[1].prompt = "Інший промпт".into();
        shared[2].name = "System design".into();
        let incoming = s.incoming(&to_share(&shared)).unwrap();
        let statuses: Vec<_> = incoming.iter().map(|(i, _)| i.status).collect();
        assert_eq!(statuses, [IncomingStatus::Same, IncomingStatus::Differs, IncomingStatus::New]);
        assert_eq!(s.import(incoming.clone(), &[0, 1, 7]).unwrap(), 1);
        assert_eq!(s.list()[..5], before[..]);
        let added = &s.list()[5];
        assert_eq!(added.prompt, "Інший промпт");
        assert!(added.name.starts_with(&before[1].name) && added.name != before[1].name);
        assert!(before.iter().all(|p| p.id != added.id));
        assert_eq!(s.import(incoming, &[2]).unwrap(), 1);
        assert_eq!(s.list()[6].name, "System design");
    }

    #[test]
    fn unusable_files_are_refused_and_odd_presets_repaired() {
        let (_dir, s) = store();
        for bad in ["", "{oops", "[]", "{}", r#"{"presets": 5}"#, r#"{"presets": [{"name": "x"}, 3, {"name": " ", "prompt": "y"}]}"#] {
            assert!(s.incoming(bad).is_err(), "{bad}");
        }
        assert!(s.incoming(&" ".repeat(MAX_SHARED_BYTES + 1)).is_err());
        let odd = "\u{feff}{\"presets\": [{\"id\": \"tech-interview\", \"name\": \"N\", \"prompt\": \"P\", \"model\": \"gone\", \"max_tokens\": 999999}]}";
        let (_, p) = &s.incoming(odd).unwrap()[0];
        assert_eq!((p.model.as_str(), p.max_tokens), (BY_ORDER, 16_000));
        assert_ne!(p.id, "tech-interview", "a file cannot overwrite a preset by its id");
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
            assert_eq!(p.model, BY_ORDER);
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
        assert_eq!(s.active().model, BY_ORDER); // missing fields take defaults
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
