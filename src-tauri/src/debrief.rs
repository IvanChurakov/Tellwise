//! After a call: what went well, which answers to improve, what was agreed, a thank-you letter,
//! and the card for the next stage. Claude points at transcript lines by number; quotes and times
//! are taken from those lines here, so they are always real.

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tauri::{AppHandle, Manager};

use crate::{
    history::{self, Line, Recorder, Session, local},
    i18n,
    interviews::{self, Interview, InterviewStore},
    prep::{self, DraftQuestion, Topic, ask_json, ensure_model, object, request},
    profile::{Profile, ProfileStore},
    stories::{self, Story, StoryStore},
    stt::{SttLanguage, Speaker},
};

/// Longer quotes are cut: the transcript is one click away.
const MAX_QUOTE_CHARS: usize = 220;

/// An answer worth improving.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Weak {
    pub topic: Topic,
    pub question: String,
    /// Index of the line to show in the transcript.
    pub line: Option<usize>,
    /// The user's own words from that moment.
    pub quote: String,
    pub issue: String,
    pub advice: String,
    /// A better answer for the card's questions.
    pub answer: String,
    pub story: String,
    /// Already in the card's questions.
    pub added: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Debrief {
    pub summary: String,
    pub weak: Vec<Weak>,
    pub strong: Vec<String>,
    pub agreed: Vec<String>,
    /// How many lines it covered: more lines since then mean it is out of date.
    pub lines: usize,
}

#[derive(Debug, Deserialize)]
struct RawWeak {
    topic: Topic,
    question: String,
    question_line: i64,
    answer_line: i64,
    issue: String,
    advice: String,
    answer: String,
    story: String,
}

#[derive(Debug, Deserialize)]
struct RawDebrief {
    summary: String,
    weak: Vec<RawWeak>,
    strong: Vec<String>,
    agreed: Vec<String>,
}

/// What a work meeting came to.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct MeetingSummary {
    pub decisions: Vec<String>,
    pub tasks: Vec<MeetingTask>,
    pub open: Vec<String>,
    /// How many lines it covered.
    pub lines: usize,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct MeetingTask {
    /// Empty: nobody was named.
    pub who: String,
    pub what: String,
    /// As it was said ("by Friday"), or empty.
    pub due: String,
}

fn meeting_schema() -> Value {
    let text = json!({ "type": "string" });
    let list = json!({ "type": "array", "items": { "type": "string" } });
    let task = object(json!({ "who": text, "what": text, "due": text }));
    object(json!({ "decisions": list, "tasks": { "type": "array", "items": task }, "open": list }))
}

fn build_meeting_request(card: Option<&Interview>, lines: &[Line]) -> Value {
    let me = i18n::t("speaker.me");
    let system = context(i18n::tf("prompt.meeting_system", &[("me", &me)]), &Profile::default(), &[], card);
    let task = i18n::tf("prompt.meeting_task", &[("me", &me), ("transcript", &numbered(lines))]);
    request(system, Vec::new(), task, meeting_schema(), 4_000)
}

/// The summary as Markdown, to paste into notes or a chat.
pub fn meeting_markdown(title: &str, when: &str, s: &MeetingSummary) -> String {
    let mut out = format!("# {title}\n{when}\n");
    let mut section = |name: &str, items: Vec<String>| {
        if !items.is_empty() {
            out.push_str(&format!("\n## {name}\n"));
            for item in items {
                out.push_str(&item);
                out.push('\n');
            }
        }
    };
    section(&i18n::t("meeting.decisions"), s.decisions.iter().map(|d| format!("- {d}")).collect());
    section(
        &i18n::t("meeting.tasks"),
        s.tasks
            .iter()
            .map(|t| {
                let who = if t.who.trim().is_empty() { String::new() } else { format!("**{}** — ", t.who.trim()) };
                let due = if t.due.trim().is_empty() { String::new() } else { format!(" ({})", t.due.trim()) };
                format!("- [ ] {who}{}{due}", t.what.trim())
            })
            .collect(),
    );
    section(&i18n::t("meeting.open"), s.open.iter().map(|q| format!("- {q}")).collect());
    out
}

#[derive(Debug, Deserialize)]
struct RawLetter {
    letter: String,
}

fn debrief_schema() -> Value {
    let text = json!({ "type": "string" });
    let list = json!({ "type": "array", "items": { "type": "string" } });
    let weak = object(json!({
        "topic": { "type": "string", "enum": ["technical", "experience", "company"] },
        "question": text,
        "question_line": { "type": "integer", "description": "Number of the line with the question" },
        "answer_line": { "type": "integer", "description": "Number of the candidate's line that shows the problem" },
        "issue": text, "advice": text, "answer": text,
        "story": { "type": "string", "description": "Exact title of a story that fits, or an empty string" },
    }));
    object(json!({ "summary": text, "weak": { "type": "array", "items": weak }, "strong": list, "agreed": list }))
}

/// The transcript with line numbers and times.
fn numbered(lines: &[Line]) -> String {
    lines
        .iter()
        .enumerate()
        .map(|(n, l)| {
            let who = i18n::t(if l.speaker == Speaker::Me { "speaker.me" } else { "speaker.them" });
            format!("{n} [{} {who}] {}", local(l.at_ms).format("%H:%M"), l.text.trim())
        })
        .collect::<Vec<_>>()
        .join("\n")
}

pub fn context(system: String, profile: &Profile, stories: &[Story], card: Option<&Interview>) -> String {
    let parts = [profile.system_text(), card.and_then(Interview::card_text), stories::block(stories)];
    std::iter::once(system).chain(parts.into_iter().flatten()).collect::<Vec<_>>().join("\n\n")
}

fn build_request(profile: &Profile, stories: &[Story], card: Option<&Interview>, lines: &[Line]) -> Value {
    let me = i18n::t("speaker.me");
    let system = context(i18n::tf("prompt.debrief_system", &[("me", &me)]), profile, stories, card);
    let task = i18n::tf("prompt.debrief_task", &[("me", &me), ("transcript", &numbered(lines))]);
    request(system, profile.document_blocks(), task, debrief_schema(), 12_000)
}

fn build_letter_request(
    profile: &Profile,
    card: Option<&Interview>,
    session: &Session,
    language: SttLanguage,
) -> Value {
    let me = i18n::t("speaker.me");
    let system = context(i18n::tf("prompt.letter_system", &[("me", &me)]), profile, &[], card);
    let language = i18n::t(match language {
        SttLanguage::Uk => "prompt.letter_lang_uk",
        SttLanguage::En => "prompt.letter_lang_en",
        SttLanguage::No => "prompt.letter_lang_no",
        SttLanguage::It => "prompt.letter_lang_it",
        SttLanguage::Auto => "prompt.letter_lang_auto",
    });
    let mut task = i18n::tf("prompt.letter_task", &[("language", &language), ("transcript", &numbered(&session.lines))]);
    if !session.letter.trim().is_empty() {
        task.push_str(&format!("\n\n{}", i18n::tf("prompt.letter_again", &[("letter", &session.letter.trim())])));
    }
    request(system, Vec::new(), task, object(json!({ "letter": { "type": "string" } })), 3_000)
}

pub fn cut(text: &str) -> String {
    let text = text.trim();
    if text.chars().count() <= MAX_QUOTE_CHARS {
        return text.to_owned();
    }
    format!("{}…", text.chars().take(MAX_QUOTE_CHARS).collect::<String>().trim_end())
}

/// Turns line numbers into quotes; a number that points nowhere sensible gives no quote.
fn resolve(raw: RawDebrief, lines: &[Line]) -> Debrief {
    let at = |n: i64| usize::try_from(n).ok().filter(|n| *n < lines.len());
    let weak = raw
        .weak
        .into_iter()
        .filter(|w| !w.question.trim().is_empty())
        .map(|w| {
            let answer_line = at(w.answer_line).filter(|n| lines[*n].speaker == Speaker::Me);
            Weak {
                topic: w.topic,
                question: w.question.trim().to_owned(),
                line: at(w.question_line).or(answer_line),
                quote: answer_line.map(|n| cut(&lines[n].text)).unwrap_or_default(),
                issue: w.issue.trim().trim_end_matches('.').to_owned(),
                advice: w.advice.trim().to_owned(),
                answer: w.answer.trim().to_owned(),
                story: w.story.trim().to_owned(),
                added: false,
            }
        })
        .collect();
    let clean = |list: Vec<String>| list.into_iter().map(|s| s.trim().to_owned()).filter(|s| !s.is_empty()).collect();
    Debrief {
        summary: raw.summary.trim().to_owned(),
        weak,
        strong: clean(raw.strong),
        agreed: clean(raw.agreed),
        lines: lines.len(),
    }
}

fn as_question(w: &Weak) -> DraftQuestion {
    DraftQuestion {
        topic: w.topic,
        question: w.question.clone(),
        answer: w.answer.clone(),
        story: w.story.clone(),
        needs_story: w.answer.trim().is_empty(),
    }
}

// ---- Tauri commands -------------------------------------------------------------------------

/// The card the conversation belonged to, as it is now (it may have been deleted).
fn card_of(app: &AppHandle, session: &Session) -> Option<Interview> {
    let id = &session.card.as_ref()?.id;
    app.state::<InterviewStore>().snapshot().interviews.into_iter().find(|i| i.id == *id)
}

/// Writes the debrief into the conversation; returns what it cost, in USD.
#[tauri::command]
pub async fn debrief_session(app: AppHandle, id: String) -> Result<f64, String> {
    ensure_model(&app)?;
    let session = app.state::<Recorder>().load(&id)?;
    if session.lines.is_empty() {
        return Err(i18n::t("export.err_empty"));
    }
    let body = build_request(
        &app.state::<ProfileStore>().get(),
        &app.state::<StoryStore>().all(),
        card_of(&app, &session).as_ref(),
        &session.lines,
    );
    let (raw, usd) = ask_json::<RawDebrief>(&app, &body).await?;
    let debrief = resolve(raw, &session.lines);
    if !session.practice {
        let card = session.card.as_ref();
        let results = debrief
            .weak
            .iter()
            .map(|w| crate::bank::Result {
                question: w.question.clone(),
                topic: w.topic,
                card_id: card.map(|c| c.id.clone()),
                card: card.map(|c| c.company.trim().to_owned()).unwrap_or_default(),
                strong: false,
                gist: w.issue.clone(),
                said: w.quote.clone(),
                better: w.answer.clone(),
                source: crate::bank::Source::Call,
            })
            .collect();
        crate::bank::record(&app, results);
    }
    app.state::<Recorder>().edit(&id, |s| s.debrief = Some(debrief))?;
    history::emit(&app);
    Ok(usd)
}

#[tauri::command]
pub async fn write_letter(app: AppHandle, id: String, language: SttLanguage) -> Result<String, String> {
    ensure_model(&app)?;
    let session = app.state::<Recorder>().load(&id)?;
    let body = build_letter_request(&app.state::<ProfileStore>().get(), card_of(&app, &session).as_ref(), &session, language);
    let (raw, _) = ask_json::<RawLetter>(&app, &body).await?;
    let letter = raw.letter.trim().to_owned();
    app.state::<Recorder>().edit(&id, |s| s.letter = letter.clone())?;
    Ok(letter)
}

/// Writes what a work meeting decided into the conversation; returns what it cost, in USD.
#[tauri::command]
pub async fn summarise_meeting(app: AppHandle, id: String) -> Result<f64, String> {
    ensure_model(&app)?;
    let session = app.state::<Recorder>().load(&id)?;
    if session.lines.is_empty() {
        return Err(i18n::t("export.err_empty"));
    }
    let body = build_meeting_request(card_of(&app, &session).as_ref(), &session.lines);
    let (mut summary, usd) = ask_json::<MeetingSummary>(&app, &body).await?;
    summary.lines = session.lines.len();
    app.state::<Recorder>().edit(&id, |s| s.meeting = Some(summary))?;
    history::emit(&app);
    Ok(usd)
}

fn meeting_text(session: &Session) -> Result<String, String> {
    let summary = session.meeting.as_ref().ok_or_else(|| i18n::t("meeting.err_none"))?;
    let title = session.card.as_ref().map(|c| c.company.trim()).filter(|t| !t.is_empty()).unwrap_or_default().to_owned();
    let when = local(session.started_ms()).format("%Y-%m-%d %H:%M").to_string();
    Ok(meeting_markdown(if title.is_empty() { &when } else { &title }, &when, summary))
}

/// The meeting summary as Markdown, for copying.
#[tauri::command]
pub fn meeting_markdown_of(app: AppHandle, id: String) -> Result<String, String> {
    meeting_text(&app.state::<Recorder>().load(&id)?)
}

/// Saves the meeting summary as a Markdown file and shows it in Explorer.
#[tauri::command]
pub fn save_meeting_summary(app: AppHandle, id: String) -> Result<String, String> {
    let session = app.state::<Recorder>().load(&id)?;
    let text = meeting_text(&session)?;
    let name = format!("meeting-{}.md", local(session.started_ms()).format("%Y-%m-%d_%H-%M"));
    crate::export::write_file(&app, &name, &text)
}

/// Puts the better answer into the card's questions.
#[tauri::command]
pub fn add_weak_question(app: AppHandle, id: String, index: usize) -> Result<(), String> {
    let session = app.state::<Recorder>().load(&id)?;
    let weak = session.debrief.as_ref().and_then(|d| d.weak.get(index)).ok_or_else(|| i18n::t("prep.err_missing"))?;
    let card = session.card.as_ref().ok_or_else(|| i18n::t("interview.err_missing"))?;
    let stories = app.state::<StoryStore>().all();
    interviews::change_card(&app, &card.id, |c| Ok(prep::merge(c, vec![as_question(weak)], &stories)))?;
    app.state::<Recorder>().edit(&id, |s| {
        if let Some(w) = s.debrief.as_mut().and_then(|d| d.weak.get_mut(index)) {
            w.added = true;
        }
    })
}

/// A card for the next stage that already holds the answers to improve.
#[tauri::command]
pub fn next_stage_card(app: AppHandle, interview_id: String) -> Result<Interview, String> {
    let weak: Vec<DraftQuestion> = app
        .state::<Recorder>()
        .all()
        .iter()
        .filter(|s| s.card.as_ref().is_some_and(|c| c.id == interview_id))
        .flat_map(|s| s.debrief.iter().flat_map(|d| d.weak.iter().map(as_question)).collect::<Vec<_>>())
        .collect();
    let stories = app.state::<StoryStore>().all();
    let copy = interviews::duplicate_interview(app.clone(), interview_id)?;
    interviews::change_card(&app, &copy.id, |c| {
        prep::merge(c, weak, &stories);
        Ok(c.clone())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(speaker: Speaker, text: &str) -> Line {
        Line { speaker, text: text.into(), at_ms: 1_700_000_000_000 }
    }

    fn lines() -> Vec<Line> {
        vec![line(Speaker::Them, "Slow query?"), line(Speaker::Me, "Logs, then indexes."), line(Speaker::Them, "By Thursday.")]
    }

    fn raw(question_line: i64, answer_line: i64) -> RawDebrief {
        serde_json::from_value(json!({
            "summary": " Добре. ", "strong": ["", "Білінг"], "agreed": ["До четверга"],
            "weak": [{ "topic": "technical", "question": "Slow query?", "question_line": question_line, "answer_line": answer_line,
                "issue": "Немає порядку.", "advice": "Почніть зі статистики.", "answer": "First, statistics.", "story": "" }],
        }))
        .unwrap()
    }

    #[test]
    fn quotes_come_from_the_transcript() {
        let d = resolve(raw(0, 1), &lines());
        assert_eq!((d.weak[0].line, d.weak[0].quote.as_str()), (Some(0), "Logs, then indexes."));
        assert_eq!((d.summary.as_str(), d.strong.len(), d.lines), ("Добре.", 1, 3));
        assert_eq!(d.weak[0].issue, "Немає порядку");
    }

    #[test]
    fn wrong_line_numbers_give_no_quote() {
        for (q, a) in [(-1, 99), (7, 2), (50, -3)] {
            let d = resolve(raw(q, a), &lines());
            assert_eq!((d.weak[0].line, d.weak[0].quote.as_str()), (None, ""), "{q} {a}");
        }
        assert_eq!(resolve(raw(-1, 1), &lines()).weak[0].line, Some(1), "the answer's line will do");
    }

    #[test]
    fn long_quotes_are_cut() {
        let long = vec![line(Speaker::Me, &"слово ".repeat(100))];
        let d = resolve(raw(0, 0), &long);
        assert!(d.weak[0].quote.ends_with('…') && d.weak[0].quote.chars().count() <= MAX_QUOTE_CHARS + 1);
    }

    #[test]
    fn request_numbers_the_lines_and_closes_the_schema() {
        let card = Interview { company: "Acme".into(), ..Default::default() };
        let r = build_request(&Profile::default(), &[], Some(&card), &lines());
        let task = r["messages"][0]["content"][0]["text"].as_str().unwrap();
        assert!(task.contains("\n1 [") && task.contains("] Logs, then indexes."));
        assert!(r["system"][0]["text"].as_str().unwrap().contains("Acme"));
        let weak = &r["output_config"]["format"]["schema"]["properties"]["weak"]["items"];
        assert_eq!(weak["additionalProperties"], false);
        assert_eq!(weak["required"].as_array().unwrap().len(), 8);
    }

    #[test]
    fn another_letter_shows_the_previous_one() {
        let mut s = Session { lines: lines(), ..Default::default() };
        let text = |s: &Session| build_letter_request(&Profile::default(), None, s, SttLanguage::En).to_string();
        assert!(!text(&s).contains("Dear Sarah"));
        s.letter = "Dear Sarah".into();
        assert!(text(&s).contains("Dear Sarah"));
    }

    #[test]
    fn a_weak_answer_without_a_draft_asks_for_a_story() {
        let w = Weak { question: "Q".into(), ..Default::default() };
        assert!(as_question(&w).needs_story);
        assert!(!as_question(&Weak { answer: "A".into(), ..w }).needs_story);
    }

    #[test]
    fn meeting_summary_reads_as_markdown_with_owners_and_dates() {
        let s = MeetingSummary {
            decisions: vec!["Перемикаємо по 10 %".into()],
            tasks: vec![MeetingTask { who: "Марко".into(), what: "дедуплікація".into(), due: "до 23 груд.".into() }, MeetingTask { what: "графік".into(), ..Default::default() }],
            open: Vec::new(),
            lines: 3,
        };
        let md = meeting_markdown("Sync", "2026-12-19 16:30", &s);
        assert!(md.starts_with("# Sync\n2026-12-19 16:30\n"));
        assert!(md.contains("- Перемикаємо по 10 %"));
        assert!(md.contains("- [ ] **Марко** — дедуплікація (до 23 груд.)\n- [ ] графік\n"));
        assert!(!md.contains(&i18n::t("meeting.open")), "empty parts are left out");
        let body = build_meeting_request(None, &[]);
        assert!(body["output_config"]["format"]["schema"]["properties"]["tasks"].is_object());
    }
}
