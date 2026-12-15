//! The user's context profile (résumé, vacancy, company, notes and files), stored only locally in
//! `%APPDATA%\InterviewHelper\profile.json` and sent to Claude with answers of presets that use it.
//! Text goes into the cached system prompt; PDFs go as `document` blocks before the transcript.

use std::{path::PathBuf, sync::Mutex};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tauri::{AppHandle, Emitter, Manager};

use crate::{i18n, jsonfile};

/// All text of the profile together (fields and text files), in characters.
pub const MAX_TEXT_CHARS: usize = 60_000;
pub const MAX_PDFS: usize = 3;
/// Raw PDF size (the stored base64 is about 4/3 of it).
pub const MAX_PDF_BYTES: usize = 4 * 1024 * 1024;

pub const EVT_PROFILE: &str = "profile://changed";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FileKind {
    Text,
    Pdf,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProfileFile {
    pub name: String,
    pub kind: FileKind,
    /// The text itself, or base64 for PDFs.
    pub content: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Profile {
    /// Résumé / experience.
    pub about: String,
    pub job: String,
    pub company: String,
    pub notes: String,
    pub files: Vec<ProfileFile>,
}

/// Why a profile cannot be saved; the message is for the user.
pub fn validate(profile: &Profile) -> Result<(), String> {
    let text_chars: usize = [&profile.about, &profile.job, &profile.company, &profile.notes]
        .iter()
        .map(|s| s.chars().count())
        .sum::<usize>()
        + profile.files.iter().filter(|f| f.kind == FileKind::Text).map(|f| f.content.chars().count()).sum::<usize>();
    if text_chars > MAX_TEXT_CHARS {
        return Err(i18n::tf("profile.err_text_too_long", &[("max", &MAX_TEXT_CHARS.to_string())]));
    }
    let pdfs: Vec<_> = profile.files.iter().filter(|f| f.kind == FileKind::Pdf).collect();
    if pdfs.len() > MAX_PDFS {
        return Err(i18n::tf("profile.err_too_many_pdfs", &[("max", &MAX_PDFS.to_string())]));
    }
    if let Some(big) = pdfs.iter().find(|f| f.content.len() / 4 * 3 > MAX_PDF_BYTES) {
        return Err(i18n::tf("profile.err_pdf_too_big", &[("name", &big.name), ("mb", &(MAX_PDF_BYTES >> 20).to_string())]));
    }
    Ok(())
}

impl Profile {
    pub fn is_empty(&self) -> bool {
        [&self.about, &self.job, &self.company, &self.notes].iter().all(|s| s.trim().is_empty())
            && self.files.iter().all(|f| f.content.trim().is_empty())
    }

    /// The text part for the system prompt, or `None` when there is nothing to add.
    pub fn system_text(&self) -> Option<String> {
        let mut parts = Vec::new();
        for (key, text) in [
            ("profile.section_about", &self.about),
            ("profile.section_job", &self.job),
            ("profile.section_company", &self.company),
            ("profile.section_notes", &self.notes),
        ] {
            if !text.trim().is_empty() {
                parts.push(format!("## {}\n{}", i18n::t(key), text.trim()));
            }
        }
        for f in self.files.iter().filter(|f| f.kind == FileKind::Text && !f.content.trim().is_empty()) {
            parts.push(format!("## {}\n{}", f.name, f.content.trim()));
        }
        let has_pdfs = self.files.iter().any(|f| f.kind == FileKind::Pdf);
        if parts.is_empty() && !has_pdfs {
            return None;
        }
        let mut text = i18n::tf("prompt.profile_intro", &[("me", &i18n::t("speaker.me"))]);
        if !parts.is_empty() {
            text.push_str(&format!("\n<profile>\n{}\n</profile>", parts.join("\n\n")));
        }
        Some(text)
    }

    /// PDF files as `document` blocks; the last one carries a cache breakpoint.
    pub fn document_blocks(&self) -> Vec<Value> {
        let mut blocks: Vec<Value> = self
            .files
            .iter()
            .filter(|f| f.kind == FileKind::Pdf && !f.content.is_empty())
            .map(|f| {
                json!({
                    "type": "document",
                    "source": { "type": "base64", "media_type": "application/pdf", "data": f.content },
                    "title": f.name,
                })
            })
            .collect();
        if let Some(last) = blocks.last_mut() {
            last["cache_control"] = json!({ "type": "ephemeral" });
        }
        blocks
    }
}

pub fn default_path() -> PathBuf {
    crate::settings::app_data_dir().join("profile.json")
}

pub struct ProfileStore {
    path: PathBuf,
    profile: Mutex<Profile>,
}

impl ProfileStore {
    pub fn load() -> Self {
        Self::load_from(default_path())
    }

    pub fn load_from(path: PathBuf) -> Self {
        let profile = jsonfile::load(&path, "profile").unwrap_or_default();
        Self { path, profile: Mutex::new(profile) }
    }

    pub fn get(&self) -> Profile {
        self.profile.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    fn set(&self, profile: Profile) -> Result<(), String> {
        validate(&profile)?;
        jsonfile::save(&self.path, &profile).map_err(|e| e.to_string())?;
        *self.profile.lock().unwrap_or_else(|e| e.into_inner()) = profile;
        Ok(())
    }

    /// Vacancy and company moved to an interview card (see `crate::interviews`).
    pub fn forget_job(&self) -> Result<(), String> {
        self.set(Profile { job: String::new(), company: String::new(), ..self.get() })
    }

    /// Deletes the file and forgets the profile.
    pub fn clear(&self) -> std::io::Result<()> {
        *self.profile.lock().unwrap_or_else(|e| e.into_inner()) = Profile::default();
        match std::fs::remove_file(&self.path) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        }
    }
}

#[tauri::command]
pub fn get_profile(store: tauri::State<'_, ProfileStore>) -> Profile {
    store.get()
}

#[tauri::command]
pub fn set_profile(app: AppHandle, profile: Profile) -> Result<(), String> {
    app.state::<ProfileStore>().set(profile.clone())?;
    let _ = app.emit(EVT_PROFILE, profile);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(name: &str, kind: FileKind, content: &str) -> ProfileFile {
        ProfileFile { name: name.into(), kind, content: content.into() }
    }

    #[test]
    fn empty_profile_adds_nothing() {
        let p = Profile { notes: "   ".into(), ..Default::default() };
        assert!(p.is_empty());
        assert_eq!(p.system_text(), None);
        assert!(p.document_blocks().is_empty());
    }

    #[test]
    fn system_text_has_filled_sections_and_text_files_only() {
        let p = Profile {
            about: "5 років Rust".into(),
            company: "Acme".into(),
            files: vec![file("cv.md", FileKind::Text, "# CV"), file("cv.pdf", FileKind::Pdf, "QUJD")],
            ..Default::default()
        };
        let t = p.system_text().unwrap();
        assert!(t.contains("<profile>") && t.contains("5 років Rust") && t.contains("Acme"));
        assert!(t.contains("## cv.md\n# CV"));
        assert!(!t.contains("QUJD"), "PDFs are not inlined as text");
        assert!(!t.contains(&i18n::t("profile.section_job")), "empty sections are left out");
    }

    #[test]
    fn pdf_only_profile_still_explains_the_documents() {
        let p = Profile { files: vec![file("cv.pdf", FileKind::Pdf, "QUJD")], ..Default::default() };
        let t = p.system_text().unwrap();
        assert!(!t.contains("<profile>"));
    }

    #[test]
    fn document_blocks_cache_only_the_last_pdf() {
        let p = Profile {
            files: vec![
                file("a.pdf", FileKind::Pdf, "QQ=="),
                file("n.txt", FileKind::Text, "x"),
                file("b.pdf", FileKind::Pdf, "Qg=="),
            ],
            ..Default::default()
        };
        let blocks = p.document_blocks();
        assert_eq!(blocks.len(), 2);
        assert_eq!(blocks[0]["source"]["media_type"], "application/pdf");
        assert_eq!(blocks[0]["title"], "a.pdf");
        assert!(blocks[0].get("cache_control").is_none());
        assert_eq!(blocks[1]["cache_control"]["type"], "ephemeral");
    }

    #[test]
    fn validate_enforces_limits() {
        let ok = Profile { about: "a".repeat(MAX_TEXT_CHARS), ..Default::default() };
        assert!(validate(&ok).is_ok());
        let long = Profile {
            about: "a".repeat(MAX_TEXT_CHARS),
            files: vec![file("x.txt", FileKind::Text, "b")],
            ..Default::default()
        };
        assert!(validate(&long).is_err());
        let many = Profile { files: (0..=MAX_PDFS).map(|i| file(&format!("{i}.pdf"), FileKind::Pdf, "QQ==")).collect(), ..Default::default() };
        assert!(validate(&many).is_err());
        let big = Profile {
            files: vec![file("big.pdf", FileKind::Pdf, &"A".repeat(MAX_PDF_BYTES / 3 * 4 + 8))],
            ..Default::default()
        };
        assert!(validate(&big).unwrap_err().contains("big.pdf"));
    }
}
