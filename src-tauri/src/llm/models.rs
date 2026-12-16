//! Every model the app can ask, whose it is and what it costs (USD per million tokens).

use chrono::{Local, NaiveDate};
use serde::{Deserialize, Serialize};

use crate::secrets::SecretName;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Provider {
    Anthropic,
    Google,
}

impl Provider {
    pub fn name(self) -> &'static str {
        match self {
            Provider::Anthropic => "Anthropic",
            Provider::Google => "Google",
        }
    }

    pub fn key(self) -> SecretName {
        match self {
            Provider::Anthropic => SecretName::Anthropic,
            Provider::Google => SecretName::Google,
        }
    }
}

/// How long a model thinks before it answers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Effort {
    Low,
    Medium,
    High,
    XHigh,
}

impl Effort {
    pub const ALL: [Effort; 4] = [Effort::Low, Effort::Medium, Effort::High, Effort::XHigh];

    /// As Claude's API calls it.
    pub fn name(self) -> &'static str {
        match self {
            Effort::Low => "low",
            Effort::Medium => "medium",
            Effort::High => "high",
            Effort::XHigh => "xhigh",
        }
    }

    /// Thoughts count against the output limit, so they get tokens of their own: otherwise a
    /// model that thought for long would be cut off in the middle of its answer.
    pub fn room(self) -> u64 {
        match self {
            Effort::Low => 4_096,
            Effort::Medium => 8_192,
            Effort::High => 16_384,
            Effort::XHigh => 32_768,
        }
    }

    /// One level less, for the moments when the user is waiting in front of the screen.
    pub fn quicker(self) -> Self {
        match self {
            Effort::Low | Effort::Medium => Effort::Low,
            Effort::High => Effort::Medium,
            Effort::XHigh => Effort::High,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Price {
    pub input: f64,
    pub output: f64,
    pub cache_read: f64,
}

#[derive(Debug, PartialEq)]
pub struct Model {
    pub id: &'static str,
    pub label: &'static str,
    pub provider: Provider,
    price: Price,
    /// Google lets it be used without paying, within its limits.
    pub free_tier: bool,
    deepest: Effort,
}

const fn claude(id: &'static str, label: &'static str, input: f64, output: f64, cache_read: f64) -> Model {
    Model { id, label, provider: Provider::Anthropic, price: Price { input, output, cache_read }, free_tier: false, deepest: Effort::XHigh }
}

const fn gemini(id: &'static str, label: &'static str, input: f64, output: f64, cache_read: f64, free_tier: bool, deepest: Effort) -> Model {
    Model { id, label, provider: Provider::Google, price: Price { input, output, cache_read }, free_tier, deepest }
}

/// In the order the lists show them.
pub const MODELS: &[Model] = &[
    claude("claude-sonnet-5-5", "Claude Sonnet 5.5", 2.0, 10.0, 0.10),
    claude("claude-opus-5-5", "Claude Opus 5.5", 4.0, 20.0, 0.20),
    claude("claude-haiku-5-5", "Claude Haiku 5.5", 0.10, 0.50, 0.01),
    gemini("gemini-4-hydrogen", "Gemini 4 Hydrogen", 1.50, 7.50, 0.075, true, Effort::XHigh),
    gemini("gemini-4-carbon", "Gemini 4 Carbon", 4.0, 20.0, 0.20, false, Effort::High),
    gemini(FLASH, "Gemini 3.8 Flash", 0.75, 3.75, 0.075, true, Effort::High),
    gemini("gemini-3.5-flash-lite", "Gemini 3.5 Flash-Lite", 0.30, 2.50, 0.03, true, Effort::High),
];

const FLASH: &str = "gemini-3.8-flash";

/// Google doubles the price of 3.8 Flash from this day.
fn flash_doubles() -> NaiveDate {
    NaiveDate::from_ymd_opt(2027, 1, 1).unwrap_or_default()
}

pub fn find(id: &str) -> Option<&'static Model> {
    MODELS.iter().find(|m| m.id == id)
}

impl Model {
    /// The levels this model knows.
    pub fn efforts(&self) -> Vec<Effort> {
        Effort::ALL.into_iter().filter(|e| *e <= self.deepest).collect()
    }

    pub fn at_most(&self, effort: Effort) -> Effort {
        effort.min(self.deepest)
    }

    pub fn price(&self) -> Price {
        self.price_on(Local::now().date_naive())
    }

    fn price_on(&self, day: NaiveDate) -> Price {
        let p = self.price;
        if self.id == FLASH && day >= flash_doubles() {
            return Price { input: p.input * 2.0, output: p.output * 2.0, cache_read: p.cache_read * 2.0 };
        }
        p
    }

    /// A rough hour of interview: 30 answers of 6,000 tokens in and 500 out, nothing cached.
    pub fn hour_usd(&self) -> f64 {
        let p = self.price();
        (180_000.0 * p.input + 15_000.0 * p.output) / 1_000_000.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_model_is_not_asked_for_more_than_it_knows() {
        let (sonnet, flash) = (find("claude-sonnet-5-5").unwrap(), find(FLASH).unwrap());
        assert_eq!((sonnet.efforts().len(), flash.efforts().len()), (4, 3));
        assert_eq!((sonnet.at_most(Effort::XHigh), flash.at_most(Effort::XHigh)), (Effort::XHigh, Effort::High));
        assert_eq!(Effort::ALL.map(Effort::quicker), [Effort::Low, Effort::Low, Effort::Medium, Effort::High]);
        for e in Effort::ALL {
            assert_eq!(serde_json::to_value(e).unwrap(), e.name(), "settings and API agree");
        }
    }

    #[test]
    fn ids_are_unique_and_the_label_says_whose_model_it_is() {
        for (n, m) in MODELS.iter().enumerate() {
            assert!(MODELS[n + 1..].iter().all(|o| o.id != m.id), "{}", m.id);
            let family = if m.provider == Provider::Google { "gemini" } else { "claude" };
            assert!(m.id.starts_with(family) && m.label.to_lowercase().starts_with(family));
            assert!(m.price.cache_read < m.price.input && m.price.input < m.price.output);
        }
        assert!(find("gpt").is_none());
    }

    #[test]
    fn flash_costs_twice_as_much_from_the_new_year() {
        let flash = find(FLASH).unwrap();
        let day = |y, m, d| NaiveDate::from_ymd_opt(y, m, d).unwrap();
        assert_eq!(flash.price_on(day(2026, 12, 31)).input, 0.75);
        assert_eq!(flash.price_on(day(2027, 1, 1)).output, 7.5);
        assert_eq!(MODELS[0].price_on(day(2027, 1, 1)).input, 2.0);
    }

    #[test]
    fn an_hour_is_priced_like_thirty_answers() {
        assert!((find("claude-sonnet-5-5").unwrap().hour_usd() - 0.51).abs() < 1e-9);
    }
}
