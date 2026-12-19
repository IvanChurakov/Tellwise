//! The question bank: every question met in preparation, practice and real conversations, and
//! when to come back to it. A good answer pushes the next time further away (1, 3, 7, 14, 30
//! days); a weak one brings it back to tomorrow.

use std::{path::PathBuf, sync::Mutex};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager};

use crate::{interviews::InterviewStore, jsonfile, prep::Topic};

pub const EVT_BANK: &str = "bank://changed";
const DAY_MS: u64 = 24 * 60 * 60 * 1000;
pub const INTERVALS_DAYS: [u64; 5] = [1, 3, 7, 14, 30];
const TOP: u8 = 4;
/// Attempts kept per question.
const MAX_ATTEMPTS: usize = 12;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Source {
    #[default]
    Practice,
    /// A real conversation's debrief.
    Call,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Attempt {
    pub at_ms: u64,
    pub strong: bool,
    /// The verdict in a few words.
    pub gist: String,
    pub source: Source,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Item {
    /// The question in lower case: one item per question.
    pub key: String,
    pub question: String,
    pub topic: Topic,
    pub card_id: Option<String>,
    /// Where it comes from, as shown ("Acme").
    pub card: String,
    /// The user's best answer so far, or a suggested one until there is a good one.
    pub best: String,
    /// `best` is the user's own words.
    pub best_is_mine: bool,
    pub attempts: Vec<Attempt>,
    /// Position in INTERVALS_DAYS.
    pub level: u8,
    pub due_ms: Option<u64>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct BankFile {
    pub items: Vec<Item>,
}

pub fn key(question: &str) -> String {
    question.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase()
}

/// One answer to a question.
#[derive(Debug, Clone, Default)]
pub struct Result {
    pub question: String,
    pub topic: Topic,
    pub card_id: Option<String>,
    pub card: String,
    pub strong: bool,
    pub gist: String,
    /// What the user said.
    pub said: String,
    /// A better answer, when there is one.
    pub better: String,
    pub source: Source,
}

impl BankFile {
    pub fn record(&mut self, r: Result, now_ms: u64) {
        let k = key(&r.question);
        if k.is_empty() {
            return;
        }
        let i = match self.items.iter().position(|i| i.key == k) {
            Some(i) => i,
            None => {
                self.items.push(Item { key: k, question: r.question.trim().to_owned(), topic: r.topic, ..Default::default() });
                self.items.len() - 1
            }
        };
        let item = &mut self.items[i];
        if r.card_id.is_some() {
            item.card_id = r.card_id;
            item.card = r.card;
        }
        item.attempts.push(Attempt { at_ms: now_ms, strong: r.strong, gist: r.gist, source: r.source });
        if item.attempts.len() > MAX_ATTEMPTS {
            item.attempts.remove(0);
        }
        if r.strong {
            item.level = if item.due_ms.is_none() { 0 } else { (item.level + 1).min(TOP) };
            if !r.said.trim().is_empty() {
                item.best = r.said.trim().to_owned();
                item.best_is_mine = true;
            }
        } else {
            item.level = 0;
            if !item.best_is_mine && !r.better.trim().is_empty() {
                item.best = r.better.trim().to_owned();
            }
        }
        item.due_ms = Some(now_ms + INTERVALS_DAYS[usize::from(item.level)] * DAY_MS);
    }

    /// "Mark as known": the longest interval.
    pub fn known(&mut self, k: &str, now_ms: u64, question: &str, topic: Topic) {
        let i = match self.items.iter().position(|i| i.key == k) {
            Some(i) => i,
            None => {
                self.items.push(Item { key: k.to_owned(), question: question.to_owned(), topic, ..Default::default() });
                self.items.len() - 1
            }
        };
        let item = &mut self.items[i];
        item.level = TOP;
        item.due_ms = Some(now_ms + INTERVALS_DAYS[usize::from(TOP)] * DAY_MS);
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum State {
    /// Never answered.
    New,
    /// The last answer was weak.
    Weak,
    Learning,
    Known,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct View {
    #[serde(flatten)]
    pub item: Item,
    pub state: State,
    /// Its time has come.
    pub due: bool,
}

fn view(item: Item, now_ms: u64) -> View {
    let state = match item.attempts.last() {
        _ if item.level >= TOP => State::Known,
        None => State::New,
        Some(a) if !a.strong => State::Weak,
        Some(_) => State::Learning,
    };
    let due = item.due_ms.is_some_and(|d| d <= now_ms);
    View { item, state, due }
}

/// What the bank holds plus the cards' prepared questions not answered yet; due ones first.
pub fn list(file: &BankFile, cards: &[crate::interviews::Interview], now_ms: u64) -> Vec<View> {
    let mut items = file.items.clone();
    for card in cards.iter().filter(|c| c.kind == crate::interviews::Kind::Interview) {
        for q in &card.prep {
            let k = key(&q.question);
            if k.is_empty() || items.iter().any(|i| i.key == k) {
                continue;
            }
            items.push(Item {
                key: k,
                question: q.question.trim().to_owned(),
                topic: q.topic,
                card_id: Some(card.id.clone()),
                card: card.company.trim().to_owned(),
                best: q.answer.trim().to_owned(),
                ..Default::default()
            });
        }
    }
    let mut views: Vec<View> = items.into_iter().map(|i| view(i, now_ms)).collect();
    views.sort_by_key(|v| (!v.due, v.state == State::Known, std::cmp::Reverse(v.item.attempts.last().map_or(0, |a| a.at_ms))));
    views
}

pub struct BankStore {
    path: PathBuf,
    data: Mutex<BankFile>,
}

impl BankStore {
    pub fn load() -> Self {
        let path = crate::settings::app_data_dir().join("bank.json");
        let data = jsonfile::load(&path, "question bank").unwrap_or_default();
        Self { path, data: Mutex::new(data) }
    }

    fn change(&self, f: impl FnOnce(&mut BankFile)) {
        let mut guard = self.data.lock().unwrap_or_else(|e| e.into_inner());
        f(&mut guard);
        if let Err(e) = jsonfile::save(&self.path, &*guard) {
            log::warn!("question bank: {e}");
        }
    }

    fn snapshot(&self) -> BankFile {
        self.data.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }
}

/// Keeps answers from practice and debriefs.
pub fn record(app: &AppHandle, results: Vec<Result>) {
    if results.is_empty() {
        return;
    }
    let now = crate::transcript::now_ms();
    app.state::<BankStore>().change(|b| {
        for r in results {
            b.record(r, now);
        }
    });
    let _ = app.emit(EVT_BANK, ());
}

#[tauri::command]
pub fn get_bank(app: AppHandle) -> Vec<View> {
    let cards = app.state::<InterviewStore>().snapshot().interviews;
    list(&app.state::<BankStore>().snapshot(), &cards, crate::transcript::now_ms())
}

#[tauri::command]
pub fn mark_known(app: AppHandle, key: String, question: String, topic: Topic) {
    let now = crate::transcript::now_ms();
    app.state::<BankStore>().change(|b| b.known(&key, now, &question, topic));
    let _ = app.emit(EVT_BANK, ());
}

#[cfg(test)]
mod tests {
    use super::*;

    fn answer(strong: bool) -> Result {
        Result { question: "Розкажіть про конфлікт".into(), strong, gist: "ok".into(), said: "Я сказав".into(), better: "Краще так".into(), ..Default::default() }
    }

    #[test]
    fn good_answers_push_the_next_time_further_and_a_weak_one_brings_it_back() {
        let mut b = BankFile::default();
        let day = |d: u64| d * DAY_MS;
        b.record(answer(true), 0);
        assert_eq!((b.items[0].level, b.items[0].due_ms), (0, Some(day(1))));
        b.record(answer(true), day(1));
        assert_eq!((b.items[0].level, b.items[0].due_ms), (1, Some(day(1) + day(3))));
        b.record(answer(true), day(4));
        b.record(answer(true), day(11));
        b.record(answer(true), day(25));
        b.record(answer(true), day(55));
        assert_eq!(b.items[0].level, TOP, "never past the longest interval");
        b.record(answer(false), day(85));
        assert_eq!((b.items[0].level, b.items[0].due_ms), (0, Some(day(86))));
        assert_eq!(b.items.len(), 1, "one item per question, whatever the spaces and case");
    }

    #[test]
    fn keeps_the_users_good_words_over_a_suggestion() {
        let mut b = BankFile::default();
        b.record(answer(false), 0);
        assert_eq!((b.items[0].best.as_str(), b.items[0].best_is_mine), ("Краще так", false));
        b.record(answer(true), 1);
        assert_eq!((b.items[0].best.as_str(), b.items[0].best_is_mine), ("Я сказав", true));
        b.record(answer(false), 2);
        assert_eq!(b.items[0].best, "Я сказав", "a later weak answer does not replace it");
    }

    #[test]
    fn lists_due_first_with_cards_questions_as_new() {
        let mut b = BankFile::default();
        b.record(Result { question: "Old".into(), strong: true, ..Default::default() }, 0);
        b.record(Result { question: "Weak one".into(), strong: false, ..Default::default() }, 0);
        b.known("known", 0, "Known", Topic::Technical);
        let card = crate::interviews::Interview {
            id: "c".into(),
            company: "Acme".into(),
            prep: vec![
                crate::prep::PrepQuestion { question: "Prepared".into(), answer: "Draft".into(), ..Default::default() },
                crate::prep::PrepQuestion { question: "weak ONE".into(), ..Default::default() },
            ],
            ..Default::default()
        };
        let views = list(&b, &[card], 2 * DAY_MS);
        let summary: Vec<(&str, State, bool)> = views.iter().map(|v| (v.item.question.as_str(), v.state, v.due)).collect();
        assert_eq!(summary.len(), 4, "a card's question already in the bank is not listed twice");
        assert!(summary[..2].iter().all(|s| s.2), "due ones first: {summary:?}");
        assert!(summary.contains(&("Prepared", State::New, false)));
        assert!(summary.contains(&("Weak one", State::Weak, true)));
        assert_eq!(summary.last().unwrap().1, State::Known);
        assert_eq!(views.iter().find(|v| v.item.question == "Prepared").unwrap().item.best, "Draft");
    }
}
