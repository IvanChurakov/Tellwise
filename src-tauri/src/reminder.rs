//! A reminder shortly before a card's time, in the overlay only: a Windows notification would
//! show in a shared screen and stay in the notification centre.

use std::{collections::HashSet, time::Duration};

use chrono::{Local, NaiveDateTime};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};

use crate::{
    i18n,
    interviews::{Interview, InterviewStore, Kind},
};

pub const EVT_REMINDER: &str = "reminder://due";
const EVERY: Duration = Duration::from_secs(30);
const FIRST: Duration = Duration::from_secs(20);

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Due {
    pub id: String,
    pub title: String,
    /// "15:00".
    pub time: String,
    pub link: Option<String>,
    pub minutes: i64,
}

fn at(card: &Interview) -> Option<NaiveDateTime> {
    NaiveDateTime::parse_from_str(card.at.as_deref()?, "%Y-%m-%dT%H:%M").ok()
}

/// Cards whose time comes within `before` minutes, not yet started.
pub fn due(cards: &[Interview], now: NaiveDateTime, before: u32) -> Vec<Due> {
    if before == 0 {
        return Vec::new();
    }
    cards
        .iter()
        .filter(|c| !c.no_reminder)
        .filter_map(|c| {
            let when = at(c)?;
            let minutes = (when - now).num_seconds().div_euclid(60) + i64::from((when - now).num_seconds() % 60 != 0);
            (0..=i64::from(before)).contains(&minutes).then(|| {
                let name = if c.company.trim().is_empty() { i18n::t("interview.untitled") } else { c.company.trim().to_owned() };
                let title = match c.kind {
                    Kind::Meeting => name,
                    Kind::Interview => format!("{name}, {}", i18n::t(&format!("stage.{}", serde_json::to_value(c.stage).ok()?.as_str()?))),
                };
                Some(Due { id: c.id.clone(), title, time: when.format("%H:%M").to_string(), link: crate::ics::link_in(&c.notes), minutes })
            })?
        })
        .collect()
}

/// Checks every half minute; each card and time is reminded of once.
pub fn start(app: &AppHandle) {
    let app = app.clone();
    let spawned = std::thread::Builder::new().name("reminders".into()).spawn(move || {
        let mut sent: HashSet<(String, String)> = HashSet::new();
        // The overlay must be listening first, or the reminder would be lost.
        std::thread::sleep(FIRST);
        loop {
            let before = app.state::<crate::overlay::AppState>().settings.lock().map(|s| s.remind_mins).unwrap_or(0);
            let cards = app.state::<InterviewStore>().snapshot().interviews;
            for d in due(&cards, Local::now().naive_local(), before) {
                let at = cards.iter().find(|c| c.id == d.id).and_then(|c| c.at.clone()).unwrap_or_default();
                if sent.insert((d.id.clone(), at)) {
                    crate::overlay::show_for_reminder(&app);
                    if let Err(e) = app.emit(EVT_REMINDER, d) {
                        log::warn!("reminder: {e}");
                    }
                }
            }
            std::thread::sleep(EVERY);
        }
    });
    if let Err(e) = spawned {
        log::warn!("reminders: {e}");
    }
}

/// "Check everything": the main window on the card's pre-call check.
#[tauri::command]
pub fn open_check(app: AppHandle, id: String) {
    crate::overlay::open_main_window(&app, Some("interviews"), Some(&id));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn card(id: &str, at: &str) -> Interview {
        Interview { id: id.into(), company: "Acme".into(), at: Some(at.into()), notes: "Дзвінок: https://meet.google.com/x-y".into(), ..Default::default() }
    }

    #[test]
    fn reminds_within_the_minutes_before_and_not_after_the_start() {
        let now = NaiveDateTime::parse_from_str("2026-12-22T14:50", "%Y-%m-%dT%H:%M").unwrap();
        let cards = [card("in10", "2026-12-22T15:00"), card("in11", "2026-12-22T15:01"), card("now", "2026-12-22T14:50"), card("past", "2026-12-22T14:49")];
        let due = due(&cards, now, 10);
        let ids: Vec<&str> = due.iter().map(|d| d.id.as_str()).collect();
        assert_eq!(ids, ["in10", "now"]);
        assert_eq!((due[0].time.as_str(), due[0].minutes), ("15:00", 10));
        assert_eq!(due[0].link.as_deref(), Some("https://meet.google.com/x-y"));
    }

    #[test]
    fn stays_quiet_when_off_or_without_a_time() {
        let now = NaiveDateTime::parse_from_str("2026-12-22T14:55", "%Y-%m-%dT%H:%M").unwrap();
        let mut quiet = card("q", "2026-12-22T15:00");
        quiet.no_reminder = true;
        let no_time = Interview { id: "n".into(), ..Default::default() };
        assert!(due(&[quiet, no_time], now, 10).is_empty());
        assert!(due(&[card("a", "2026-12-22T15:00")], now, 0).is_empty());
    }
}
