//! "Export" after a call: the transcript and the answers as one Markdown file in
//! `Documents\Tellwise\`, shown in Explorer. Written only when the user asks.

use std::path::PathBuf;

use chrono::{DateTime, Local};
use serde::Deserialize;
use tauri::{AppHandle, Manager};

use crate::{
    history::{Line, Recorder, SavedAnswer, format_answer, format_header, format_segment, local},
    i18n,
    session::SessionManager,
};

#[derive(Debug, Clone, Deserialize)]
pub struct ExportAnswer {
    pub preset: String,
    pub question: Option<String>,
    pub text: String,
}

impl From<SavedAnswer> for ExportAnswer {
    fn from(a: SavedAnswer) -> Self {
        Self { preset: a.preset, question: a.question, text: a.text }
    }
}

/// The whole file: header, the transcript in order, then the answers in order.
pub fn compose(at: DateTime<Local>, lines: &[Line], answers: &[ExportAnswer]) -> String {
    let mut out = format_header(at);
    out.push_str(&format!("## {}\n\n", i18n::t("export.transcript")));
    for l in lines.iter().filter(|l| !l.text.trim().is_empty()) {
        out.push_str(&format_segment(l.speaker, l.text.trim(), local(l.at_ms)));
    }
    let answers: Vec<_> = answers.iter().filter(|a| !a.text.trim().is_empty()).collect();
    if !answers.is_empty() {
        out.push_str(&format!("## {}\n\n", i18n::t("export.answers")));
        for a in answers {
            out.push_str(&format_answer(&a.preset, a.question.as_deref(), &a.text));
            out.push('\n');
        }
    }
    out
}

fn export_dir(app: &AppHandle) -> Result<PathBuf, String> {
    let docs = app.path().document_dir().map_err(|e| e.to_string())?;
    Ok(docs.join("Tellwise"))
}

/// Writes the export and selects it in Explorer; returns the file path.
#[tauri::command]
pub fn export_session(app: AppHandle, answers: Vec<ExportAnswer>) -> Result<String, String> {
    let lines: Vec<Line> = {
        let session = app.state::<SessionManager>();
        let store = session.transcript();
        let t = store.lock().unwrap_or_else(|e| e.into_inner());
        t.segments()
            .into_iter()
            .map(|s| Line { speaker: s.speaker, text: format!("{} {}", s.final_text.trim(), s.interim_text.trim()), at_ms: s.at_ms })
            .collect()
    };
    if lines.iter().all(|l| l.text.trim().is_empty()) && answers.is_empty() {
        return Err(i18n::t("export.err_empty"));
    }
    write(&app, Local::now(), &lines, &answers)
}

/// The conversation in memory, answers included, from the main window after a call.
#[tauri::command]
pub fn export_current_session(app: AppHandle) -> Result<String, String> {
    let answers: Vec<ExportAnswer> = crate::history::current_answers(&app).into_iter().map(Into::into).collect();
    export_session(app, answers)
}

/// The same export for a conversation from the history.
#[tauri::command]
pub fn export_saved_session(app: AppHandle, id: String) -> Result<String, String> {
    let session = app.state::<Recorder>().load(&id)?;
    let at = local(session.started_ms());
    let answers: Vec<ExportAnswer> = session.answers.into_iter().map(Into::into).collect();
    write(&app, at, &session.lines, &answers)
}

fn write(app: &AppHandle, at: DateTime<Local>, lines: &[Line], answers: &[ExportAnswer]) -> Result<String, String> {
    write_file(app, &at.format("interview-%Y-%m-%d_%H-%M-%S.md").to_string(), &compose(at, lines, answers))
}

/// Writes a file the user asked for and selects it in Explorer; returns its path.
pub fn write_file(app: &AppHandle, name: &str, text: &str) -> Result<String, String> {
    let dir = export_dir(app)?;
    let failed = |e: std::io::Error| i18n::tf("export.err_write", &[("e", &e.to_string())]);
    std::fs::create_dir_all(&dir).map_err(failed)?;
    let path = dir.join(name);
    std::fs::write(&path, text).map_err(failed)?;
    reveal(&path);
    Ok(path.display().to_string())
}

/// Opens Explorer with the file selected (best effort).
fn reveal(path: &std::path::Path) {
    let arg = format!("/select,{}", path.display());
    if let Err(e) = std::process::Command::new("explorer").arg(arg).spawn() {
        log::warn!("explorer: {e}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stt::Speaker;

    fn line(n: u64, speaker: Speaker, text: &str) -> Line {
        Line { speaker, text: text.into(), at_ms: 1_700_000_000_000 + n * 1000 }
    }

    #[test]
    fn compose_has_transcript_then_answers_and_skips_empty_parts() {
        let at = local(1_700_000_000_000);
        let md = compose(
            at,
            &[line(1, Speaker::Them, "Що таке Rc?"), line(2, Speaker::Me, " "), line(3, Speaker::Me, "Лічильник посилань")],
            &[
                ExportAnswer { preset: "Tech".into(), question: Some("Що таке Rc?".into()), text: "Спільне володіння.".into() },
                ExportAnswer { preset: "Tech".into(), question: None, text: "  ".into() },
            ],
        );
        let transcript = md.find(&i18n::t("export.transcript")).unwrap();
        let answers = md.find(&i18n::t("export.answers")).unwrap();
        assert!(transcript < answers);
        assert!(md.contains("Що таке Rc?") && md.contains("Лічильник посилань"));
        assert_eq!(md.matches("> **ШІ**").count(), 1);
        assert_eq!(md.matches(&format!("{}:**", i18n::t("speaker.me"))).count(), 1, "empty segment left out");
    }

    #[test]
    fn compose_without_answers_has_no_answers_heading() {
        let md = compose(local(0), &[line(1, Speaker::Me, "Привіт")], &[]);
        assert!(!md.contains(&i18n::t("export.answers")));
    }
}
