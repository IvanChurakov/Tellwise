//! "Export" after a call: the transcript and the answers as one Markdown file in
//! `Documents\Interview Helper\`, shown in Explorer. Written only when the user asks.

use std::path::PathBuf;

use chrono::{DateTime, Local, TimeZone};
use serde::Deserialize;
use tauri::{AppHandle, Manager};

use crate::{
    history::{format_answer, format_header, format_segment},
    i18n,
    session::SessionManager,
    transcript::SegmentView,
};

#[derive(Debug, Clone, Deserialize)]
pub struct ExportAnswer {
    pub preset: String,
    pub question: Option<String>,
    pub text: String,
}

fn local(ms: u64) -> DateTime<Local> {
    Local.timestamp_millis_opt(ms as i64).single().unwrap_or_else(Local::now)
}

/// The whole file: header, the transcript in order, then the answers in order.
pub fn compose(at: DateTime<Local>, segments: &[SegmentView], answers: &[ExportAnswer]) -> String {
    let mut out = format_header(at);
    out.push_str(&format!("## {}\n\n", i18n::t("export.transcript")));
    for s in segments {
        let text = format!("{} {}", s.final_text.trim(), s.interim_text.trim());
        if !text.trim().is_empty() {
            out.push_str(&format_segment(s.speaker, text.trim(), local(s.at_ms)));
        }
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
    Ok(docs.join("Interview Helper"))
}

/// Writes the export and selects it in Explorer; returns the file path.
#[tauri::command]
pub fn export_session(app: AppHandle, answers: Vec<ExportAnswer>) -> Result<String, String> {
    let segments = {
        let session = app.state::<SessionManager>();
        let store = session.transcript();
        let t = store.lock().unwrap_or_else(|e| e.into_inner());
        t.segments()
    };
    if segments.iter().all(|s| s.final_text.trim().is_empty() && s.interim_text.trim().is_empty()) && answers.is_empty() {
        return Err(i18n::t("export.err_empty"));
    }
    let now = Local::now();
    let dir = export_dir(&app)?;
    std::fs::create_dir_all(&dir).map_err(|e| i18n::tf("export.err_write", &[("e", &e.to_string())]))?;
    let path = dir.join(now.format("interview-%Y-%m-%d_%H-%M-%S.md").to_string());
    std::fs::write(&path, compose(now, &segments, &answers))
        .map_err(|e| i18n::tf("export.err_write", &[("e", &e.to_string())]))?;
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

    fn seg(id: u64, speaker: Speaker, final_text: &str, interim: &str) -> SegmentView {
        SegmentView {
            id,
            speaker,
            final_text: final_text.into(),
            interim_text: interim.into(),
            closed: interim.is_empty(),
            at_ms: 1_700_000_000_000 + id * 1000,
        }
    }

    #[test]
    fn compose_has_transcript_then_answers_and_skips_empty_parts() {
        let at = local(1_700_000_000_000);
        let md = compose(
            at,
            &[seg(1, Speaker::Them, "Що таке Rc?", ""), seg(2, Speaker::Me, "", ""), seg(3, Speaker::Me, "Лічильник", "посилань")],
            &[
                ExportAnswer { preset: "Tech".into(), question: Some("Що таке Rc?".into()), text: "Спільне володіння.".into() },
                ExportAnswer { preset: "Tech".into(), question: None, text: "  ".into() },
            ],
        );
        let transcript = md.find(&i18n::t("export.transcript")).unwrap();
        let answers = md.find(&i18n::t("export.answers")).unwrap();
        assert!(transcript < answers);
        assert!(md.contains("Що таке Rc?") && md.contains("Лічильник посилань"));
        assert_eq!(md.matches("> **Claude**").count(), 1);
        assert_eq!(md.matches(&format!("{}:**", i18n::t("speaker.me"))).count(), 1, "empty segment left out");
    }

    #[test]
    fn compose_without_answers_has_no_answers_heading() {
        let md = compose(local(0), &[seg(1, Speaker::Me, "Привіт", "")], &[]);
        assert!(!md.contains(&i18n::t("export.answers")));
    }
}
