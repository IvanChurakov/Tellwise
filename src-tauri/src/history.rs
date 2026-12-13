//! Optional local session history (off by default): finished transcript lines and Claude's
//! final answers appended to `%APPDATA%\InterviewHelper\sessions\YYYY-MM-DD_HH-MM-SS.md`.
//! Never audio or images.

use std::{
    fs::{self, OpenOptions},
    io::Write,
    path::{Path, PathBuf},
    sync::Mutex,
};

use chrono::{DateTime, Local};

use crate::stt::Speaker;

pub fn sessions_dir() -> PathBuf {
    crate::settings::app_data_dir().join("sessions")
}

pub fn file_name(at: DateTime<Local>) -> String {
    at.format("%Y-%m-%d_%H-%M-%S.md").to_string()
}

pub fn format_header(at: DateTime<Local>) -> String {
    let date = at.format("%Y-%m-%d %H:%M").to_string();
    format!("{}\n\n", crate::i18n::tf("history.header", &[("date", &date)]))
}

pub fn format_segment(speaker: Speaker, text: &str, at: DateTime<Local>) -> String {
    let who = crate::i18n::t(match speaker {
        Speaker::Me => "speaker.me",
        Speaker::Them => "speaker.them",
    });
    format!("**{} {who}:** {}\n\n", at.format("%H:%M:%S"), text.trim())
}

pub fn format_answer(preset: &str, question: Option<&str>, text: &str) -> String {
    let mut head = format!("> **Claude** · {preset}");
    if let Some(q) = question.filter(|q| !q.trim().is_empty()) {
        head.push_str(&format!(" · «{}»", q.trim()));
    }
    let body: String = text.trim().lines().map(|l| format!("> {l}\n")).collect();
    format!("{head}\n>\n{body}\n")
}

/// Appends to one file per session; a new session starts after `new_session`.
pub struct HistoryWriter {
    dir: PathBuf,
    current: Mutex<Option<PathBuf>>,
}

impl HistoryWriter {
    pub fn new(dir: PathBuf) -> Self {
        Self { dir, current: Mutex::new(None) }
    }

    pub fn new_session(&self) {
        *self.current.lock().unwrap_or_else(|p| p.into_inner()) = None;
    }

    /// Appends `text`, creating the session file (with a header) on first use.
    pub fn append(&self, text: &str, now: DateTime<Local>) -> std::io::Result<PathBuf> {
        let mut current = self.current.lock().unwrap_or_else(|p| p.into_inner());
        let path = match current.as_ref() {
            Some(p) => p.clone(),
            None => {
                fs::create_dir_all(&self.dir)?;
                let p = self.dir.join(file_name(now));
                append_to(&p, &format_header(now))?;
                *current = Some(p.clone());
                p
            }
        };
        append_to(&path, text)?;
        Ok(path)
    }
}

fn append_to(path: &Path, text: &str) -> std::io::Result<()> {
    let mut f = OpenOptions::new().create(true).append(true).open(path)?;
    f.write_all(text.as_bytes())
}

// ---- app wiring -----------------------------------------------------------------------------

use tauri::{AppHandle, Manager};

fn enabled(app: &AppHandle) -> bool {
    let state = app.state::<crate::overlay::AppState>();
    let s = state.settings.lock().unwrap_or_else(|p| p.into_inner());
    s.save_history
}

fn write(app: &AppHandle, text: String) {
    if !enabled(app) {
        return;
    }
    if let Err(e) = app.state::<HistoryWriter>().append(&text, Local::now()) {
        crate::overlay::warn(app, crate::i18n::tf("history.err_write", &[("e", &e)]));
    }
}

pub fn record_segment(app: &AppHandle, speaker: Speaker, text: &str) {
    write(app, format_segment(speaker, text, Local::now()));
}

pub fn record_answer(app: &AppHandle, preset: &str, question: Option<&str>, text: &str) {
    if !text.trim().is_empty() {
        write(app, format_answer(preset, question, text));
    }
}

/// The transcript was cleared: the next line starts a new file.
pub fn new_session(app: &AppHandle) {
    app.state::<HistoryWriter>().new_session();
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    fn at(h: u32, m: u32, s: u32) -> DateTime<Local> {
        Local.with_ymd_and_hms(2026, 12, 13, h, m, s).unwrap()
    }

    #[test]
    fn file_name_is_sortable_local_time() {
        assert_eq!(file_name(at(9, 5, 7)), "2026-12-13_09-05-07.md");
    }

    #[test]
    fn segment_line_has_time_and_speaker() {
        assert_eq!(
            format_segment(Speaker::Them, " Розкажіть про себе ", at(14, 2, 9)),
            "**14:02:09 Співрозмовник:** Розкажіть про себе\n\n"
        );
        assert!(format_segment(Speaker::Me, "Я", at(1, 2, 3)).contains("**01:02:03 Я:**"));
    }

    #[test]
    fn answer_block_is_quoted_with_preset_and_question() {
        let s = format_answer("Технічна", Some("Що таке RAII?"), "Рядок 1\nРядок 2");
        assert!(s.starts_with("> **Claude** · Технічна · «Що таке RAII?»\n"));
        assert!(s.contains("> Рядок 1\n> Рядок 2\n"));
        assert!(s.ends_with("\n\n"));
        assert!(!format_answer("P", None, "x").contains("«"));
    }

    #[test]
    fn writer_creates_one_file_per_session_with_header() {
        let dir = tempfile::tempdir().unwrap();
        let w = HistoryWriter::new(dir.path().join("sessions"));
        let first = w.append("a\n", at(10, 0, 0)).unwrap();
        let same = w.append("b\n", at(10, 0, 5)).unwrap();
        assert_eq!(first, same);
        let text = fs::read_to_string(&first).unwrap();
        assert!(text.starts_with(&format_header(at(10, 0, 0))));
        assert!(text.ends_with("a\nb\n"));
        w.new_session();
        let second = w.append("c\n", at(11, 0, 0)).unwrap();
        assert_ne!(first, second);
        assert_eq!(second.file_name().unwrap(), "2026-12-13_11-00-00.md");
    }
}
