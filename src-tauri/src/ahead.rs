//! Answers prepared ahead: likely follow-up questions with short answers, and whether the
//! interviewer has just asked one of them.

use serde::Serialize;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Prepared {
    pub question: String,
    pub answer: String,
}

/// "Q: …" / "A: …" pairs, as the model is asked to write them (markdown bold tolerated).
pub fn parse(text: &str) -> Vec<Prepared> {
    let mut out = Vec::new();
    let mut question: Option<String> = None;
    let mut answer: Vec<String> = Vec::new();
    let flush = |q: &mut Option<String>, a: &mut Vec<String>, out: &mut Vec<Prepared>| {
        if let Some(q) = q.take() {
            let a = a.join(" ").trim().to_owned();
            if !q.is_empty() && !a.is_empty() {
                out.push(Prepared { question: q, answer: a });
            }
        }
        a.clear();
    };
    for line in text.lines() {
        let clean = line.trim().trim_start_matches(['*', '-', '#', ' ']).replace("**", "");
        let clean = clean.trim();
        if let Some(q) = clean.strip_prefix("Q:") {
            flush(&mut question, &mut answer, &mut out);
            question = Some(q.trim().to_owned());
        } else if let Some(a) = clean.strip_prefix("A:") {
            answer.push(a.trim().to_owned());
        } else if question.is_some() && !answer.is_empty() && !clean.is_empty() {
            answer.push(clean.to_owned());
        }
    }
    flush(&mut question, &mut answer, &mut out);
    out.truncate(4);
    out
}

/// Lower-case letters and digits; long words keep their start, so forms of a word match.
fn stems(text: &str) -> Vec<String> {
    text.split_whitespace()
        .map(|w| w.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect::<String>())
        .filter(|w| w.chars().count() >= 3 || w.chars().any(|c| c.is_ascii_digit()))
        .map(|w| w.chars().take(5).collect())
        .collect()
}

fn alike(a: &str, b: &str) -> bool {
    a == b || (a.chars().count() >= 4 && b.chars().count() >= 4 && a.chars().take(4).eq(b.chars().take(4)))
}

/// How much of the prepared question was heard, 0–1.
pub fn overlap(prepared: &str, heard: &str) -> f64 {
    let want = stems(prepared);
    let got = stems(heard);
    if want.is_empty() {
        return 0.0;
    }
    let found = want.iter().filter(|w| got.iter().any(|g| alike(w, g))).count();
    found as f64 / want.len() as f64
}

/// The prepared answer for what the interviewer just asked, if one fits well enough.
pub fn pick(prepared: &[Prepared], heard: &str) -> Option<usize> {
    let heard_words = stems(heard).len();
    prepared
        .iter()
        .enumerate()
        .map(|(i, p)| (i, overlap(&p.question, heard), stems(&p.question).len()))
        // Most of the question was said, in at least two real words, and not buried in a long
        // speech about something else.
        .filter(|&(_, o, n)| o >= 0.6 && (o * n as f64).round() >= 2.0 && heard_words <= n * 3 + 4)
        .max_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(i, _, _)| i)
}

#[cfg(test)]
mod tests {
    use super::*;

    const MODEL_TEXT: &str = "Q: А що, якщо Redis упаде?\nA: Тоді пропускаю запити з м'яким лімітом у пам'яті.\n\n**Q:** Як рахувати ліміти для різних тарифів?\n**A:** Ємність беру з тарифу клієнта,\nкешую на хвилину.\n\nQ: Без відповіді\n";

    #[test]
    fn reads_pairs_and_skips_broken_ones() {
        let p = parse(MODEL_TEXT);
        assert_eq!(p.len(), 2);
        assert_eq!(p[0].question, "А що, якщо Redis упаде?");
        assert_eq!(p[1].answer, "Ємність беру з тарифу клієнта, кешую на хвилину.");
        assert!(parse("Просто текст без розмітки").is_empty());
    }

    #[test]
    fn picks_what_was_asked_in_other_words() {
        let p = parse(MODEL_TEXT);
        assert_eq!(pick(&p, "Добре, а якщо раптом Redis впаде, що тоді?"), Some(0));
        assert_eq!(pick(&p, "Як ви рахуєте ліміти для різних тарифів клієнтів?"), Some(1));
    }

    #[test]
    fn leaves_other_questions_to_the_model() {
        let p = parse(MODEL_TEXT);
        assert_eq!(pick(&p, "Розкажіть про ваш досвід з Kafka."), None);
        assert_eq!(pick(&p, "Redis"), None, "one word is not a question");
        let long = "Розкажіть детально, як ви будували систему черг, як моніторили її, хто чергував і що робили, якщо Redis упаде вночі під час релізу на продакшні";
        assert_eq!(pick(&p, long), None, "a long speech about something else");
    }
}
