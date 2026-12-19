//! Post-processing for local Whisper output: strips sound annotations and drops the phrases
//! Whisper is known to hallucinate on silence or noise (subtitle credits, "thanks for watching").

/// Whole-utterance phrases that Whisper produces from silence; compared after normalisation.
const PHANTOMS: &[&str] = &[
    "дякую за перегляд",
    "дякуємо за перегляд",
    "дякую за перегляд підписуйтесь на канал",
    "субтитри зроблено спільнотою amaraorg",
    "субтитри створено спільнотою amaraorg",
    "продовження в наступній серії",
    "редактор субтитрів",
    "спасибо за просмотр",
    "продолжение следует",
    "субтитры сделал dimatorzok",
    "субтитры создавал dimatorzok",
    "thank you for watching",
    "thanks for watching",
    "subtitles by the amaraorg community",
    "please subscribe",
    "teksting av nicolai winther",
    "undertekster av aimedia",
    "takk for at du så på",
    "takk for at dere så på",
    "sottotitoli creati dalla comunità amaraorg",
    "sottotitoli a cura di qtss",
    "grazie per la visione",
    "grazie per laverci seguito",
    "you",
    // A lone "thanks" is the most common phantom on music and noise; as a real reply in an
    // interview it carries nothing worth answering.
    "дякую",
    "дякую вам",
    "спасибо",
    "thank you",
    "thanks",
    "takk",
    "tusen takk",
    "grazie",
    "grazie mille",
    "grazie a tutti",
];

pub fn clean_transcript(text: &str) -> String {
    let stripped = strip_annotations(text);
    let collapsed = stripped.split_whitespace().collect::<Vec<_>>().join(" ");
    let key = normalise(&collapsed);
    if key.is_empty() || PHANTOMS.contains(&key.as_str()) {
        return String::new();
    }
    collapsed
}

/// Removes `[...]`, `(...)`, `*...*` annotations and music symbols.
fn strip_annotations(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut closing: Option<char> = None;
    for c in text.chars() {
        match closing {
            Some(end) if c == end => closing = None,
            Some(_) => {}
            None => match c {
                '[' => closing = Some(']'),
                '(' => closing = Some(')'),
                '*' => closing = Some('*'),
                '♪' | '♫' | '♬' => {}
                _ => out.push(c),
            },
        }
    }
    out
}

/// Lowercase letters/digits and single spaces only, for phantom matching.
fn normalise(text: &str) -> String {
    text.chars()
        .filter_map(|c| {
            if c.is_alphanumeric() {
                Some(c.to_lowercase().next().unwrap_or(c))
            } else if c.is_whitespace() {
                Some(' ')
            } else {
                None
            }
        })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_normal_text() {
        assert_eq!(clean_transcript("  Розкажіть про свій досвід.  "), "Розкажіть про свій досвід.");
    }

    #[test]
    fn drops_known_phantoms() {
        for t in [
            "Дякую за перегляд!",
            "Thank you for watching.",
            "Субтитри зроблено спільнотою Amara.org",
            " you",
            "Продовження в наступній серії...",
            "Дякую!",
            "Thank you.",
            "Дякую.",
            "Undertekster av Ai-Media",
            "Takk for at du så på!",
            "Tusen takk.",
            "Sottotitoli creati dalla comunità Amara.org",
            "Grazie per la visione!",
            "Grazie mille.",
        ] {
            assert_eq!(clean_transcript(t), "", "{t}");
        }
    }

    #[test]
    fn phantom_inside_real_sentence_is_kept() {
        assert_eq!(
            clean_transcript("Я скажу: дякую за перегляд резюме."),
            "Я скажу: дякую за перегляд резюме."
        );
    }

    #[test]
    fn strips_annotations() {
        assert_eq!(clean_transcript("[BLANK_AUDIO]"), "");
        assert_eq!(clean_transcript("(музика) Добрий день [Music]"), "Добрий день");
        assert_eq!(clean_transcript("♪ ♪"), "");
        assert_eq!(clean_transcript("*сміється* Так, звісно."), "Так, звісно.");
    }

    #[test]
    fn collapses_whitespace() {
        assert_eq!(clean_transcript("Так,\n  звісно"), "Так, звісно");
    }
}
