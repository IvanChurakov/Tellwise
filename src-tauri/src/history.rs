//! Conversations: the current one in memory, and saved ones as
//! `%APPDATA%\Tellwise\sessions\YYYY-MM-DD_HH-MM-SS.json`. A conversation reaches the disk
//! only if history is on (off by default) or the user kept it for a debrief. Never audio or images.

use std::{
    fs,
    path::{Path, PathBuf},
    sync::Mutex,
};

use chrono::{DateTime, Local, TimeZone};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager};

use crate::{
    conversation::is_question,
    debrief::Debrief,
    i18n,
    interviews::{Interview, InterviewStore, Stage},
    stt::Speaker,
};

pub const EVT_SESSIONS: &str = "sessions://changed";

pub fn sessions_dir() -> PathBuf {
    crate::settings::app_data_dir().join("sessions")
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Line {
    pub speaker: Speaker,
    pub text: String,
    /// Unix ms when the line ended.
    pub at_ms: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SavedAnswer {
    pub at_ms: u64,
    pub preset: String,
    pub question: Option<String>,
    pub text: String,
}

/// What the interview card was when the conversation took place.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SessionCard {
    pub id: String,
    #[serde(default)]
    pub kind: crate::interviews::Kind,
    pub company: String,
    pub role: String,
    pub stage: Stage,
}

impl From<&Interview> for SessionCard {
    fn from(i: &Interview) -> Self {
        Self { id: i.id.clone(), kind: i.kind, company: i.company.clone(), role: i.role.clone(), stage: i.stage }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Session {
    /// File name without the extension; empty until saved.
    pub id: String,
    pub card: Option<SessionCard>,
    pub lines: Vec<Line>,
    pub answers: Vec<SavedAnswer>,
    pub debrief: Option<Debrief>,
    pub letter: String,
    /// Questions came from the app, not from an interviewer (see `crate::practice`).
    pub practice: bool,
    /// What a work meeting decided (see `crate::debrief`).
    pub meeting: Option<crate::debrief::MeetingSummary>,
}

impl Session {
    fn is_empty(&self) -> bool {
        self.lines.is_empty() && self.answers.is_empty()
    }

    fn times(&self) -> impl Iterator<Item = u64> {
        self.lines.iter().map(|l| l.at_ms).chain(self.answers.iter().map(|a| a.at_ms))
    }

    pub fn started_ms(&self) -> u64 {
        self.times().min().unwrap_or(0)
    }

    fn ended_ms(&self) -> u64 {
        self.times().max().unwrap_or(0)
    }
}

pub fn local(ms: u64) -> DateTime<Local> {
    Local.timestamp_millis_opt(ms as i64).single().unwrap_or_else(Local::now)
}

// ---- Markdown pieces, shared with the export ------------------------------------------------

pub fn format_header(at: DateTime<Local>) -> String {
    let date = at.format("%Y-%m-%d %H:%M").to_string();
    format!("{}\n\n", i18n::tf("history.header", &[("date", &date)]))
}

pub fn format_segment(speaker: Speaker, text: &str, at: DateTime<Local>) -> String {
    let who = i18n::t(match speaker {
        Speaker::Me => "speaker.me",
        Speaker::Them => "speaker.them",
    });
    format!("**{} {who}:** {}\n\n", at.format("%H:%M:%S"), text.trim())
}

pub fn format_answer(preset: &str, question: Option<&str>, text: &str) -> String {
    let mut head = format!("> **{}** · {preset}", i18n::t("export.by"));
    if let Some(q) = question.filter(|q| !q.trim().is_empty()) {
        head.push_str(&format!(" · «{}»", q.trim()));
    }
    let body: String = text.trim().lines().map(|l| format!("> {l}\n")).collect();
    format!("{head}\n>\n{body}\n")
}

// ---- numbers computed here, not by Claude ---------------------------------------------------

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Stats {
    /// The user's share of all words, in percent.
    pub my_share: u8,
    pub questions: usize,
    /// From the end of their line to the end of the user's last line before they speak again.
    pub longest_answer_ms: u64,
}

pub fn stats(lines: &[Line]) -> Stats {
    let words = |who: Speaker| -> usize {
        lines.iter().filter(|l| l.speaker == who).map(|l| l.text.split_whitespace().count()).sum()
    };
    let (me, them) = (words(Speaker::Me), words(Speaker::Them));
    let mut longest = 0;
    let mut asked_at = None;
    for l in lines {
        match l.speaker {
            Speaker::Them => asked_at = Some(l.at_ms),
            Speaker::Me => {
                if let Some(from) = asked_at {
                    longest = longest.max(l.at_ms.saturating_sub(from));
                }
            }
        }
    }
    Stats {
        my_share: (me * 100).checked_div(me + them).unwrap_or(0) as u8,
        questions: lines.iter().filter(|l| l.speaker == Speaker::Them && is_question(&l.text)).count(),
        longest_answer_ms: longest,
    }
}

// ---- store ----------------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Summary {
    pub id: String,
    pub started_ms: u64,
    pub ended_ms: u64,
    pub card: Option<SessionCard>,
    /// The debrief's conclusion, if there is one.
    pub conclusion: Option<String>,
    pub practice: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Hit {
    pub id: String,
    pub count: usize,
    pub snippet: String,
}

#[derive(Default)]
pub struct Current {
    session: Session,
    /// The user kept this conversation although history is off.
    keep: bool,
    /// The user deleted it: later lines must not save it again.
    dropped: bool,
}

pub struct Recorder {
    dir: PathBuf,
    current: Mutex<Current>,
}

/// Ids come from the webview and become file names.
fn valid_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 40 && id.bytes().all(|b| b.is_ascii_digit() || b == b'-' || b == b'_')
}

fn missing() -> String {
    i18n::t("history.err_missing")
}

impl Recorder {
    pub fn new(dir: PathBuf) -> Self {
        Self { dir, current: Mutex::new(Current::default()) }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Current> {
        self.current.lock().unwrap_or_else(|p| p.into_inner())
    }

    fn path(&self, id: &str) -> PathBuf {
        self.dir.join(format!("{id}.json"))
    }

    fn write(&self, session: &mut Session) -> Result<(), String> {
        if session.id.is_empty() {
            session.id = local(session.started_ms()).format("%Y-%m-%d_%H-%M-%S").to_string();
        }
        crate::jsonfile::save(&self.path(&session.id), session).map_err(|e| i18n::tf("history.err_write", &[("e", &e)]))
    }

    /// The conversation as it is now. Returns whether it was saved for the first time.
    fn update(&self, lines: Vec<Line>, card: Option<SessionCard>, enabled: bool) -> Result<bool, String> {
        let mut cur = self.lock();
        cur.session.lines = lines;
        if card.is_some() {
            cur.session.card = card;
        }
        if cur.session.is_empty() || cur.dropped || !(enabled || cur.keep) {
            return Ok(false);
        }
        let first = cur.session.id.is_empty();
        self.write(&mut cur.session)?;
        Ok(first)
    }

    fn add_answer(&self, answer: SavedAnswer) {
        self.lock().session.answers.push(answer);
    }

    fn mark_kept(&self) {
        let mut cur = self.lock();
        cur.keep = true;
        cur.dropped = false;
    }

    fn current_id(&self) -> String {
        self.lock().session.id.clone()
    }

    /// The transcript was cleared: the next line starts another conversation.
    fn new_session(&self) -> Current {
        std::mem::take(&mut *self.lock())
    }

    /// Clearing was undone: what came since belongs to the old conversation.
    fn put_back(&self, old: Current) {
        let mut cur = self.lock();
        let new = std::mem::replace(&mut *cur, old);
        if !new.session.id.is_empty() && new.session.id != cur.session.id {
            let _ = fs::remove_file(self.path(&new.session.id));
        }
        cur.session.answers.extend(new.session.answers);
        cur.keep |= new.keep;
    }

    /// There is something to lose: neither saved nor thrown away by the user.
    fn unsaved(&self) -> bool {
        let cur = self.lock();
        cur.session.id.is_empty() && !cur.dropped
    }

    /// Everything was deleted: the rest of a running conversation is not saved either.
    fn forget(&self) {
        *self.lock() = Current { dropped: true, ..Default::default() };
    }

    fn read(&self, id: &str) -> Result<Session, String> {
        if !valid_id(id) {
            return Err(missing());
        }
        read_file(&self.path(id)).ok_or_else(missing)
    }

    pub fn load(&self, id: &str) -> Result<Session, String> {
        let cur = self.lock();
        if !id.is_empty() && cur.session.id == id { Ok(cur.session.clone()) } else { self.read(id) }
    }

    /// Saves a conversation that is not the running one; returns its id.
    pub fn add(&self, mut session: Session) -> Result<String, String> {
        let _cur = self.lock();
        session.id.clear();
        self.write(&mut session)?;
        Ok(session.id)
    }

    /// Changes a saved conversation, the running one included.
    pub fn edit(&self, id: &str, f: impl FnOnce(&mut Session)) -> Result<(), String> {
        let mut cur = self.lock();
        if !id.is_empty() && cur.session.id == id {
            f(&mut cur.session);
            return self.write(&mut cur.session);
        }
        let mut session = self.read(id)?;
        f(&mut session);
        self.write(&mut session)
    }

    fn delete(&self, id: &str) -> Result<(), String> {
        if !valid_id(id) {
            return Err(missing());
        }
        let mut cur = self.lock();
        if cur.session.id == id {
            cur.session.id.clear();
            cur.session.debrief = None;
            cur.session.letter.clear();
            cur.keep = false;
            cur.dropped = true;
        }
        match fs::remove_file(self.path(id)) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.to_string()),
            _ => Ok(()),
        }
    }

    /// Every saved conversation, newest first. Unreadable files are skipped.
    pub fn all(&self) -> Vec<Session> {
        let _cur = self.lock();
        let mut all: Vec<Session> = fs::read_dir(&self.dir)
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|x| x == "json"))
            .filter_map(|p| read_file(&p))
            .collect();
        all.sort_by(|a, b| b.id.cmp(&a.id));
        all
    }
}

fn read_file(path: &Path) -> Option<Session> {
    let bytes = fs::read(path).ok()?;
    match serde_json::from_slice::<Session>(&bytes) {
        Ok(s) => {
            // The file name is the truth: it is what the id must lead back to.
            let id = path.file_stem()?.to_str()?.to_owned();
            valid_id(&id).then_some(Session { id, ..s })
        }
        Err(e) => {
            log::warn!("session {}: {e}", path.display());
            None
        }
    }
}

fn summary(s: &Session) -> Summary {
    Summary {
        id: s.id.clone(),
        started_ms: s.started_ms(),
        ended_ms: s.ended_ms(),
        card: s.card.clone(),
        conclusion: s.debrief.as_ref().map(|d| d.summary.clone()),
        practice: s.practice,
    }
}

/// Up to about 110 characters around the first match.
fn snippet(text: &str, needle: &str) -> String {
    let lower = text.to_lowercase();
    let at = lower.find(needle).map_or(0, |b| lower[..b].chars().count());
    let mut from = at.saturating_sub(30);
    if from > 0 {
        // Start at a whole word.
        from += text.chars().skip(from).take(at - from).position(char::is_whitespace).map_or(0, |n| n + 1);
    }
    let cut: String = text.chars().skip(from).take(110).collect();
    let more = text.chars().count() > from + 110;
    format!("{}{}{}", if from > 0 { "…" } else { "" }, cut.trim(), if more { "…" } else { "" })
}

fn search(sessions: &[Session], query: &str) -> Vec<Hit> {
    let needle = query.trim().to_lowercase();
    if needle.is_empty() {
        return Vec::new();
    }
    sessions
        .iter()
        .filter_map(|s| {
            let texts: Vec<&str> =
                s.lines.iter().map(|l| l.text.as_str()).chain(s.answers.iter().map(|a| a.text.as_str())).collect();
            let found: Vec<&&str> = texts.iter().filter(|t| t.to_lowercase().contains(&needle)).collect();
            let named = s.card.as_ref().is_some_and(|c| c.company.to_lowercase().contains(&needle));
            (named || !found.is_empty()).then(|| Hit {
                id: s.id.clone(),
                count: found.len(),
                snippet: found.first().map(|t| snippet(t, &needle)).unwrap_or_default(),
            })
        })
        .collect()
}

// ---- app wiring -----------------------------------------------------------------------------

fn recorder(app: &AppHandle) -> tauri::State<'_, Recorder> {
    app.state::<Recorder>()
}

pub fn enabled(app: &AppHandle) -> bool {
    let state = app.state::<crate::overlay::AppState>();
    let s = state.settings.lock().unwrap_or_else(|p| p.into_inner());
    s.save_history
}

pub fn emit(app: &AppHandle) {
    let _ = app.emit(EVT_SESSIONS, ());
}

fn current_lines(app: &AppHandle) -> Vec<Line> {
    let session = app.state::<crate::session::SessionManager>();
    let store = session.transcript();
    let t = store.lock().unwrap_or_else(|e| e.into_inner());
    t.segments()
        .into_iter()
        .map(|s| Line { speaker: s.speaker, text: format!("{} {}", s.final_text.trim(), s.interim_text.trim()).trim().to_owned(), at_ms: s.at_ms })
        .filter(|l| !l.text.is_empty())
        .collect()
}

/// How many lines the conversation in memory has.
pub fn current_line_count(app: &AppHandle) -> usize {
    current_lines(app).len()
}

/// The answers given during the conversation in memory.
pub fn current_answers(app: &AppHandle) -> Vec<SavedAnswer> {
    recorder(app).lock().session.answers.clone()
}

/// Takes in the latest transcript and saves the conversation if it should be saved.
pub fn record(app: &AppHandle) {
    let card = app.state::<InterviewStore>().active().as_ref().map(SessionCard::from);
    match recorder(app).update(current_lines(app), card, enabled(app)) {
        Ok(true) => emit(app),
        Ok(false) => {}
        Err(e) => crate::overlay::warn(app, e),
    }
}

pub fn record_answer(app: &AppHandle, preset: &str, question: Option<&str>, text: &str) {
    if text.trim().is_empty() {
        return;
    }
    recorder(app).add_answer(SavedAnswer {
        at_ms: crate::transcript::now_ms(),
        preset: preset.to_owned(),
        question: question.map(str::to_owned),
        text: text.to_owned(),
    });
    record(app);
}

pub fn new_session(app: &AppHandle) -> Current {
    recorder(app).new_session()
}

pub fn put_back(app: &AppHandle, old: Current) {
    recorder(app).put_back(old);
    record(app);
    emit(app);
}

/// Something was said and would be gone after the app closes.
pub fn unsaved(app: &AppHandle) -> bool {
    !current_lines(app).is_empty() && recorder(app).unsaved()
}

/// Saves this conversation whatever the history setting is; returns its id.
pub fn keep(app: &AppHandle) -> Result<String, String> {
    if current_lines(app).is_empty() {
        return Err(i18n::t("export.err_empty"));
    }
    recorder(app).mark_kept();
    record(app);
    let id = recorder(app).current_id();
    if id.is_empty() { Err(missing()) } else { Ok(id) } // Writing failed; `record` has said why.
}

pub fn forget(app: &AppHandle) {
    recorder(app).forget();
    emit(app);
}

#[tauri::command]
pub async fn list_sessions(app: AppHandle) -> Vec<Summary> {
    recorder(&app).all().iter().map(summary).collect()
}

#[derive(Debug, Clone, Serialize)]
pub struct SessionView {
    #[serde(flatten)]
    session: Session,
    started_ms: u64,
    ended_ms: u64,
    stats: Stats,
}

#[tauri::command]
pub async fn get_session(app: AppHandle, id: String) -> Result<SessionView, String> {
    let session = recorder(&app).load(&id)?;
    Ok(SessionView {
        started_ms: session.started_ms(),
        ended_ms: session.ended_ms(),
        stats: stats(&session.lines),
        session,
    })
}

#[tauri::command]
pub async fn search_sessions(app: AppHandle, query: String) -> Vec<Hit> {
    search(&recorder(&app).all(), &query)
}

#[tauri::command]
pub fn delete_session(app: AppHandle, id: String) -> Result<(), String> {
    recorder(&app).delete(&id)?;
    emit(&app);
    Ok(())
}

#[tauri::command]
pub fn save_letter(app: AppHandle, id: String, text: String) -> Result<(), String> {
    recorder(&app).edit(&id, |s| s.letter = text)
}

/// "Debrief" after a call: saves this conversation whatever the history setting is, and opens it.
#[tauri::command]
pub fn keep_session(app: AppHandle) -> Result<(), String> {
    let id = keep(&app)?;
    crate::overlay::open_main_window(&app, Some("history"), Some(&id));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    const T: u64 = 1_700_000_000_000;

    fn line(speaker: Speaker, text: &str, at: u64) -> Line {
        Line { speaker, text: text.into(), at_ms: T + at * 1000 }
    }

    fn talk() -> Vec<Line> {
        vec![
            line(Speaker::Them, "Що таке borrow checker?", 10),
            line(Speaker::Me, "Він стежить за", 15),
            line(Speaker::Me, "володінням і позиками", 40),
            line(Speaker::Them, "Добре, дякую", 45),
            line(Speaker::Me, "Прошу", 47),
        ]
    }

    fn recorder() -> (tempfile::TempDir, Recorder) {
        let dir = tempdir().unwrap();
        let r = Recorder::new(dir.path().join("sessions"));
        (dir, r)
    }

    #[test]
    fn undoing_a_clear_joins_the_two_halves_in_one_file() {
        let dir = tempdir().unwrap();
        let r = Recorder::new(dir.path().to_owned());
        let answer = |text: &str, at: u64| SavedAnswer { at_ms: T + at * 1000, preset: "P".into(), question: None, text: text.into() };
        r.add_answer(answer("one", 2));
        assert!(r.unsaved());
        r.update(vec![line(Speaker::Them, "a", 1)], None, true).unwrap();
        assert!(!r.unsaved());
        let (first, old) = (r.current_id(), r.new_session());
        r.add_answer(answer("two", 61));
        r.update(vec![line(Speaker::Them, "b", 60)], None, true).unwrap();
        assert_ne!(r.current_id(), first);
        r.put_back(old);
        r.update(vec![line(Speaker::Them, "a", 1), line(Speaker::Them, "b", 60)], None, true).unwrap();
        let all = r.all();
        assert_eq!((all.len(), all[0].id.as_str()), (1, first.as_str()));
        assert_eq!((all[0].lines.len(), all[0].answers.len()), (2, 2));
    }

    #[test]
    fn nothing_is_written_while_history_is_off() {
        let (_dir, r) = recorder();
        assert!(!r.update(talk(), None, false).unwrap());
        r.add_answer(SavedAnswer { at_ms: T, preset: "P".into(), question: None, text: "x".into() });
        assert!(!r.dir.exists() && r.all().is_empty());
        r.mark_kept();
        assert!(r.update(talk(), None, false).unwrap(), "kept on request");
        assert_eq!(r.all()[0].lines.len(), 5);
        assert_eq!(r.all()[0].answers.len(), 1, "answers from before are there too");
    }

    #[test]
    fn one_file_per_conversation_and_edits_survive_later_lines() {
        let (_dir, r) = recorder();
        let card = Some(SessionCard { id: "a".into(), company: "Acme".into(), ..Default::default() });
        assert!(r.update(talk()[..1].to_vec(), card, true).unwrap());
        let id = r.current_id();
        r.edit(&id, |s| s.letter = "Hi".into()).unwrap();
        assert!(!r.update(talk(), None, true).unwrap());
        let saved = r.load(&id).unwrap();
        assert_eq!((saved.letter.as_str(), saved.lines.len()), ("Hi", 5));
        assert_eq!(saved.card.unwrap().company, "Acme", "switching to no card keeps the card");
        drop(r.new_session());
        r.update(vec![line(Speaker::Me, "інша", 5000)], None, true).unwrap();
        assert_eq!(r.all().len(), 2);
        assert_eq!(r.all()[1].id, id, "newest first");
        r.edit(&id, |s| s.letter = "Bye".into()).unwrap();
        assert_eq!(r.load(&id).unwrap().letter, "Bye");
    }

    #[test]
    fn a_deleted_running_conversation_does_not_come_back() {
        let (_dir, r) = recorder();
        r.update(talk(), None, true).unwrap();
        r.delete(&r.current_id()).unwrap();
        r.update(talk(), None, true).unwrap();
        assert!(r.all().is_empty());
        r.forget();
        r.update(talk(), None, true).unwrap();
        assert!(r.all().is_empty());
        r.mark_kept();
        assert!(r.update(talk(), None, false).unwrap(), "unless the user asks to keep it");
    }

    #[test]
    fn ids_cannot_leave_the_folder() {
        let (dir, r) = recorder();
        fs::write(dir.path().join("secret.json"), "{}").unwrap();
        for id in ["../secret", "..\\secret", "", "a/b", "C:secret"] {
            assert!(r.load(id).is_err() && r.delete(id).is_err() && r.edit(id, |_| {}).is_err(), "{id}");
        }
        assert!(dir.path().join("secret.json").exists());
    }

    #[test]
    fn broken_files_are_skipped() {
        let (_dir, r) = recorder();
        r.update(talk(), None, true).unwrap();
        fs::write(r.dir.join("2026-01-01_00-00-00.json"), "{oops").unwrap();
        fs::write(r.dir.join("2026-01-01_00-00-01.md"), "# old").unwrap();
        assert_eq!(r.all().len(), 1);
    }

    #[test]
    fn stats_count_words_questions_and_the_longest_answer() {
        let s = stats(&talk());
        assert_eq!(s.questions, 1);
        assert_eq!(s.longest_answer_ms, 30_000);
        assert_eq!(s.my_share, (7 * 100 / 13) as u8);
        assert_eq!(stats(&[]), Stats::default());
    }

    #[test]
    fn search_finds_lines_and_companies_in_any_case() {
        let acme = SessionCard { company: "Acme".into(), ..Default::default() };
        let all = [
            Session { id: "1".into(), lines: talk(), ..Default::default() },
            Session { id: "2".into(), card: Some(acme), ..Default::default() },
        ];
        let hits = search(&all, " BORROW ");
        assert_eq!((hits.len(), hits[0].count, hits[0].snippet.as_str()), (1, 1, "Що таке borrow checker?"));
        assert_eq!(search(&all, "acme")[0].id, "2");
        assert!(search(&all, "  ").is_empty());
        let long = format!("{} Знайди мене {}", "слово ".repeat(20), "ще ".repeat(60));
        let cut = snippet(&long, "знайди");
        assert!(cut.starts_with("…слово "), "{cut}");
        assert!(cut.starts_with('…') && cut.ends_with('…') && cut.contains("Знайди мене"));
    }

    #[test]
    fn markdown_pieces() {
        let at = Local.with_ymd_and_hms(2026, 12, 13, 14, 2, 9).unwrap();
        assert_eq!(format_segment(Speaker::Them, " Розкажіть про себе ", at), "**14:02:09 Співрозмовник:** Розкажіть про себе\n\n");
        let s = format_answer("Технічна", Some("Що таке RAII?"), "Рядок 1\nРядок 2");
        assert!(s.starts_with("> **ШІ** · Технічна · «Що таке RAII?»\n") && s.contains("> Рядок 1\n> Рядок 2\n"));
        assert!(!format_answer("P", None, "x").contains("«"));
    }
}
