//! An answer built on one of the user's stories starts with `<story>title</story>` (asked for in
//! `crate::stories::prompt_text`). This takes that line out of the stream, so the text shown,
//! copied and saved never contains it.

const OPEN: &str = "<story>";
const CLOSE: &str = "</story>";
/// Longer than any sensible title: then it is not our tag, show the text as it is.
const MAX_TAG_CHARS: usize = 300;

#[derive(Debug, PartialEq)]
enum State {
    /// Still may be the tag; the text is held back.
    Holding(String),
    /// The tag ended; drop the line break after it.
    TrimNext,
    Passing,
}

/// What one delta gives: the story used (at most once) and the text to show.
#[derive(Debug, Default, PartialEq)]
pub struct Chunk {
    pub source: Option<String>,
    pub text: String,
}

pub struct SourceTag {
    state: State,
    titles: Vec<String>,
}

impl SourceTag {
    /// `titles`: the stories the prompt offered. Without any the text passes through untouched.
    pub fn new(titles: Vec<String>) -> Self {
        let state = if titles.is_empty() { State::Passing } else { State::Holding(String::new()) };
        Self { state, titles }
    }

    pub fn push(&mut self, delta: &str) -> Chunk {
        match &mut self.state {
            State::Passing => Chunk { source: None, text: delta.to_owned() },
            State::TrimNext => {
                let text = delta.trim_start().to_owned();
                if !text.is_empty() {
                    self.state = State::Passing;
                }
                Chunk { source: None, text }
            }
            State::Holding(held) => {
                held.push_str(delta);
                let seen = held.trim_start();
                if let Some(inner) = seen.strip_prefix(OPEN) {
                    if let Some(end) = inner.find(CLOSE) {
                        let source = known(&self.titles, &inner[..end]);
                        let text = inner[end + CLOSE.len()..].trim_start().to_owned();
                        self.state = if text.is_empty() { State::TrimNext } else { State::Passing };
                        return Chunk { source, text };
                    }
                    if inner.chars().count() <= MAX_TAG_CHARS {
                        return Chunk::default();
                    }
                } else if OPEN.starts_with(seen) {
                    return Chunk::default();
                }
                let text = std::mem::take(held);
                self.state = State::Passing;
                Chunk { source: None, text }
            }
        }
    }

    /// Text still held when the stream ends.
    pub fn finish(&mut self) -> String {
        match std::mem::replace(&mut self.state, State::Passing) {
            State::Holding(held) => held,
            _ => String::new(),
        }
    }
}

/// The story's own title, if the model named a real one.
fn known(titles: &[String], name: &str) -> Option<String> {
    let name = name.trim().to_lowercase();
    titles.iter().find(|t| t.trim().to_lowercase() == name).cloned()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(titles: &[&str], deltas: &[&str]) -> (Option<String>, String) {
        let mut tag = SourceTag::new(titles.iter().map(|t| t.to_string()).collect());
        let (mut source, mut text) = (None, String::new());
        for d in deltas {
            let c = tag.push(d);
            source = source.or(c.source);
            text.push_str(&c.text);
        }
        text.push_str(&tag.finish());
        (source, text)
    }

    #[test]
    fn tag_is_removed_however_it_is_split() {
        let whole = "<story>Міграція білінгу</story>\n\n**Найважче** було так.";
        let want = (Some("Міграція білінгу".to_string()), "**Найважче** було так.".to_string());
        assert_eq!(run(&["Міграція білінгу"], &[whole]), want);
        let chars: Vec<String> = whole.chars().map(String::from).collect();
        let chars: Vec<&str> = chars.iter().map(String::as_str).collect();
        assert_eq!(run(&["Міграція білінгу"], &chars), want);
        assert_eq!(run(&["міграція білінгу "], &[whole]).0.as_deref(), Some("міграція білінгу "));
    }

    #[test]
    fn ordinary_answers_pass_untouched() {
        assert_eq!(run(&["a"], &["Так", ", звісно"]), (None, "Так, звісно".into()));
        assert_eq!(run(&["a"], &["<st", "rong>x"]), (None, "<strong>x".into()));
        assert_eq!(run(&["a"], &["<sto"]), (None, "<sto".into()), "held text is not lost");
        assert_eq!(run(&[], &["<story>a</story>x"]), (None, "<story>a</story>x".into()));
    }

    #[test]
    fn an_unknown_story_is_hidden_but_not_named() {
        assert_eq!(run(&["a"], &["<story>вигадана</story>\nТекст"]), (None, "Текст".into()));
    }

    #[test]
    fn an_endless_tag_is_shown_as_text() {
        let long = format!("<story>{}", "x".repeat(MAX_TAG_CHARS + 1));
        assert_eq!(run(&["a"], &[&long]), (None, long.clone()));
    }
}
