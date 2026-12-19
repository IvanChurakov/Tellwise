//! Conversation logic for answers: question detection and the token-bounded context window.

use crate::llm::prompt::{PromptContext, TranscriptLine};

/// Verbatim transcript kept in requests.
pub const VERBATIM_BUDGET: usize = 6_000;
/// Above this, the oldest verbatim part should be summarised.
pub const SUMMARISE_ABOVE: usize = 8_000;
/// Hard cap if summarisation keeps failing: older lines are dropped.
pub const HARD_CAP: usize = 16_000;
/// The cached prefix moves only after this many tokens of new closed lines.
pub const STABLE_STEP: usize = 1_500;

/// Rough token estimate for Ukrainian, English, Norwegian or Italian text (no network call).
pub fn estimate_tokens(text: &str) -> usize {
    text.chars().count() / 3 + 1
}

/// Heuristic from the design (§5.3): a question mark, or an interrogative opening; at least
/// three words either way.
pub fn is_question(text: &str) -> bool {
    let text = text.trim();
    if text.split_whitespace().count() < 3 {
        return false;
    }
    if text.trim_end_matches(|c: char| c == '.' || c == '!' || c == '…' || c.is_whitespace()).ends_with('?') {
        return true;
    }
    let lower = text.to_lowercase();
    let start = lower.trim_start_matches(|c: char| !c.is_alphanumeric());
    let mut words = start.split(|c: char| !c.is_alphanumeric() && c != '\'').filter(|w| !w.is_empty());
    let Some(mut first) = words.next() else { return false };
    // "А чому…", "And how…": skip one leading conjunction.
    if LEAD_INS.contains(&first) {
        match words.next() {
            Some(w) => first = w,
            None => return false,
        }
    }
    let second = words.next().unwrap_or("");
    QUESTION_WORDS.contains(&first)
        || QUESTION_PHRASES.iter().any(|(a, b)| *a == first && *b == second)
}

const LEAD_INS: &[&str] = &["а", "і", "й", "та", "так", "and", "so", "ok", "okay", "og", "så", "men", "e", "quindi", "allora", "ma"];

const QUESTION_WORDS: &[&str] = &[
    // Ukrainian
    "що", "як", "чому", "навіщо", "нащо", "коли", "де", "куди", "звідки", "хто", "кого", "кому",
    "який", "яка", "яке", "які", "якого", "якої", "яким", "якими", "скільки", "чи", "розкажіть",
    "розкажи", "поясніть", "поясни", "опишіть", "опиши", "наведіть", "наведи", "порівняйте",
    "порівняй", "назвіть", "назви", "уявіть",
    // English
    "what", "how", "why", "when", "where", "who", "whom", "whose", "which", "can", "could",
    "would", "will", "should", "do", "does", "did", "is", "are", "was", "were", "have", "has",
    "explain", "describe", "compare", "imagine",
    // Norwegian
    "hva", "hvordan", "hvorfor", "når", "hvor", "hvem", "hvilken", "hvilket", "hvilke", "kan", "kunne", "vil", "ville",
    "skal", "har", "hadde", "synes", "tror", "fortell", "forklar", "beskriv", "sammenlign", "nevn", "tenk",
    // Italian
    "che", "cosa", "come", "perché", "perchè", "perche", "quando", "dove", "chi", "quale", "quali", "quanto", "quanti",
    "quanta", "quante", "puoi", "può", "potresti", "potrebbe", "sai", "hai", "ha", "sei", "è", "raccontami", "raccontaci",
    "parlami", "parlaci", "descrivi", "descrivimi", "spiega", "spiegami", "spieghi", "confronta", "immagina", "elenca",
];

// "er" alone is also an English hesitation ("Er, I think…").
const QUESTION_PHRASES: &[(&str, &str)] = &[
    ("tell", "me"), ("walk", "me"), ("talk", "me"), ("er", "du"), ("er", "det"), ("er", "dere"), ("var", "det"), ("var", "du"),
    ("gjør", "du"), ("gjør", "dere"),
    ("mi", "racconti"), ("mi", "parli"), ("mi", "spieghi"), ("mi", "descrivi"), ("ci", "racconti"), ("ci", "parli"), ("ci", "spieghi"),
];

/// Work for the summariser: compress `lines` (absolute indices `from..upto`) into a new
/// cumulative summary.
#[derive(Debug, Clone, PartialEq)]
pub struct SummaryJob {
    pub upto: usize,
    pub previous: Option<String>,
    pub lines: Vec<TranscriptLine>,
}

#[derive(Debug, Default)]
pub struct ContextWindow {
    summary: Option<String>,
    /// Closed lines before this index are represented by `summary`.
    summarised_upto: usize,
    /// Closed lines before this index form the cached (stable) block.
    stable_end: usize,
}

impl ContextWindow {
    /// `closed`: all finished utterances, oldest first (indices are stable for the session);
    /// `open`: utterances still being spoken.
    pub fn build(&mut self, closed: &[TranscriptLine], open: &[TranscriptLine]) -> PromptContext {
        let start = self.summarised_upto.min(closed.len());
        let suffix = suffix_tokens(closed);
        let open_tokens = total_tokens(open);
        // Never send more than HARD_CAP, even if summaries keep failing: drop the oldest.
        let mut from = start;
        while from < closed.len() && suffix[from] + open_tokens > HARD_CAP {
            from += 1;
        }
        self.stable_end = self.stable_end.clamp(from, closed.len());
        // Move the cached boundary only in large steps, so most requests reuse the cache.
        if self.stable_end == from || suffix[self.stable_end] > STABLE_STEP {
            self.stable_end = closed.len();
        }
        let mut recent = closed[self.stable_end..].to_vec();
        recent.extend_from_slice(open);
        PromptContext {
            summary: self.summary.clone(),
            stable: closed[from..self.stable_end].to_vec(),
            recent,
            theses: false,
        }
    }

    /// What to summarise next, if the verbatim part has grown past `SUMMARISE_ABOVE`.
    pub fn pending_summary(&self, closed: &[TranscriptLine]) -> Option<SummaryJob> {
        let start = self.summarised_upto.min(closed.len());
        let suffix = suffix_tokens(closed);
        if suffix[start] <= SUMMARISE_ABOVE {
            return None;
        }
        let upto = (start..closed.len()).find(|&i| suffix[i] <= VERBATIM_BUDGET).unwrap_or(closed.len());
        Some(SummaryJob {
            upto,
            previous: self.summary.clone(),
            lines: closed[start..upto].to_vec(),
        })
    }

    /// Installs a finished summary covering closed lines `..upto`; stale results are ignored.
    pub fn apply_summary(&mut self, upto: usize, summary: String) {
        if upto > self.summarised_upto {
            self.summarised_upto = upto;
            self.summary = Some(summary);
        }
    }

}

fn total_tokens(lines: &[TranscriptLine]) -> usize {
    lines.iter().map(|l| estimate_tokens(&l.text)).sum()
}

/// `suffix[i]` = tokens of `lines[i..]`; `suffix[len]` = 0.
fn suffix_tokens(lines: &[TranscriptLine]) -> Vec<usize> {
    let mut suffix = vec![0; lines.len() + 1];
    for i in (0..lines.len()).rev() {
        suffix[i] = suffix[i + 1] + estimate_tokens(&lines[i].text);
    }
    suffix
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stt::Speaker;

    fn l(text: &str) -> TranscriptLine {
        TranscriptLine { speaker: Speaker::Them, text: text.into() }
    }

    /// A line of roughly `tokens` tokens.
    fn sized(tokens: usize, tag: usize) -> TranscriptLine {
        l(&format!("{tag:05} {}", "x".repeat(tokens * 3)))
    }

    fn total(lines: &[TranscriptLine]) -> usize {
        lines.iter().map(|x| estimate_tokens(&x.text)).sum()
    }

    #[test]
    fn questions_by_mark_or_opening_word() {
        for q in [
            "Що таке borrow checker?",
            "Розкажіть про свій найскладніший проєкт",
            "Як ви вирішуєте конфлікти в команді",
            "Чому ви хочете змінити роботу",
            "Чи працювали ви з Kubernetes",
            "Поясніть різницю між процесом і потоком",
            "What is a race condition",
            "How would you design a cache",
            "Tell me about a time you failed",
            "Can you walk me through your CV",
            "Ви працювали з Rust?",
            "Walk me through your last project",
        ] {
            assert!(is_question(q), "{q}");
        }
    }

    #[test]
    fn italian_questions_by_opening_word() {
        for q in ["Che cos’è un indice", "E come trovi una query lenta", "Perché vuoi lavorare qui", "Raccontami di te", "Mi parli del tuo ultimo progetto", "Hai mai usato Rust"] {
            assert!(is_question(q), "{q}");
        }
        for s in ["Mi chiamo Marco", "Lavoro con Rust da tre anni", "Va bene, grazie", "Ci sentiamo domani"] {
            assert!(!is_question(s), "{s}");
        }
    }

    #[test]
    fn norwegian_questions_by_opening_word() {
        for q in ["Hva er en indeks", "Og hvordan finner du en treg spørring", "Er du vant til Rust", "Fortell om deg selv", "Har du jobbet med dette"] {
            assert!(is_question(q), "{q}");
        }
        for s in ["Er, I think so", "Jeg har jobbet med dette", "Det er en fin løsning", "Vi skriver i morgen"] {
            assert!(!is_question(s), "{s}");
        }
    }

    #[test]
    fn statements_and_short_fragments_are_not_questions() {
        for s in [
            "Добре, дякую.",
            "Я думаю, це гарна ідея.",
            "Окей.",
            "Так?",          // too short
            "Що?",           // too short
            "This is fine",
            "",
        ] {
            assert!(!is_question(s), "{s}");
        }
    }

    #[test]
    fn opening_word_is_matched_after_leading_filler_punctuation() {
        assert!(is_question("— Як би ви масштабували цю систему"));
        assert!(is_question("...а чому саме Rust, а не Go"));
    }

    #[test]
    fn small_history_is_all_stable_except_open() {
        let mut w = ContextWindow::default();
        let closed = vec![l("Розкажіть про себе"), l("Я розробник")];
        let open = vec![l("А що щодо")];
        let c = w.build(&closed, &open);
        assert_eq!(c.summary, None);
        assert_eq!(c.stable, closed);
        assert_eq!(c.recent, open);
    }

    #[test]
    fn stable_block_does_not_move_on_every_new_line() {
        let mut w = ContextWindow::default();
        let mut closed: Vec<_> = (0..4).map(|i| sized(100, i)).collect();
        let first = w.build(&closed, &[]).stable;
        closed.push(sized(100, 99));
        let second = w.build(&closed, &[]);
        assert_eq!(second.stable, first, "prefix must stay byte-identical for the cache");
        assert_eq!(second.recent, vec![sized(100, 99)]);
    }

    #[test]
    fn stable_block_moves_after_a_step_of_new_tokens() {
        let mut w = ContextWindow::default();
        let mut closed: Vec<_> = (0..2).map(|i| sized(100, i)).collect();
        w.build(&closed, &[]);
        for i in 0..20 {
            closed.push(sized(100, 10 + i)); // 2 000 tokens of new lines
        }
        let c = w.build(&closed, &[]);
        assert!(c.recent.is_empty(), "everything closed became stable after the step");
        assert_eq!(c.stable.len(), closed.len());
    }

    #[test]
    fn summary_job_appears_above_threshold_and_keeps_budget_verbatim() {
        let w = ContextWindow::default();
        let closed: Vec<_> = (0..90).map(|i| sized(100, i)).collect(); // ~9 000 tokens
        let job = w.pending_summary(&closed).expect("job");
        assert_eq!(job.previous, None);
        let kept = total(&closed[job.upto..]);
        assert!(kept <= VERBATIM_BUDGET, "{kept}");
        assert!(kept > VERBATIM_BUDGET - 200, "{kept}");
        assert_eq!(job.lines, closed[..job.upto].to_vec());
        assert!(ContextWindow::default().pending_summary(&closed[..50]).is_none());
    }

    #[test]
    fn applied_summary_replaces_old_lines() {
        let mut w = ContextWindow::default();
        let closed: Vec<_> = (0..90).map(|i| sized(100, i)).collect();
        let job = w.pending_summary(&closed).unwrap();
        w.apply_summary(job.upto, "Підсумок".into());
        let c = w.build(&closed, &[]);
        assert_eq!(c.summary.as_deref(), Some("Підсумок"));
        assert_eq!(c.stable.first(), closed.get(job.upto));
        assert!(w.pending_summary(&closed).is_none());
        // The next job carries the previous summary forward.
        let mut more = closed.clone();
        more.extend((0..40).map(|i| sized(100, 200 + i)));
        let next = w.pending_summary(&more).unwrap();
        assert_eq!(next.previous.as_deref(), Some("Підсумок"));
        assert_eq!(next.lines.first(), closed.get(job.upto));
    }

    #[test]
    fn two_hour_session_stays_bounded_even_without_summaries() {
        let mut w = ContextWindow::default();
        // ~2 h of talk: 1 800 utterances of ~40 tokens = ~72 000 tokens.
        let closed: Vec<_> = (0..1_800).map(|i| sized(40, i)).collect();
        let c = w.build(&closed, &[sized(40, 9_999)]);
        let sent = total(&c.stable) + total(&c.recent);
        assert!(sent <= HARD_CAP + 100, "{sent}");
        assert_eq!(c.recent.last(), Some(&sized(40, 9_999)), "the newest words are always sent");
    }

    #[test]
    fn reset_forgets_summary_and_boundaries() {
        let mut w = ContextWindow::default();
        w.apply_summary(5, "s".into());
        w = ContextWindow::default();
        let c = w.build(&[l("a")], &[]);
        assert_eq!(c.summary, None);
        assert_eq!(c.stable, vec![l("a")]);
    }
}
