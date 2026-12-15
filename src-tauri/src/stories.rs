//! The user's own stories (situation, task, action, result), shared by all interviews and stored
//! only locally in `%APPDATA%\InterviewHelper\stories.json`. Answers about experience are built
//! on them instead of invented ones.

use std::{path::PathBuf, sync::Mutex};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager};

use crate::{i18n, jsonfile};

/// All stories together, in characters.
pub const MAX_TEXT_CHARS: usize = 40_000;
pub const EVT_STORIES: &str = "stories://changed";

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Story {
    pub id: String,
    pub title: String,
    pub tags: Vec<String>,
    pub situation: String,
    pub task: String,
    pub action: String,
    pub result: String,
    /// One line for the cheat sheet.
    pub short: String,
}

impl Story {
    fn parts(&self) -> [(&'static str, &String); 4] {
        [
            ("story.situation", &self.situation),
            ("story.task", &self.task),
            ("story.action", &self.action),
            ("story.result", &self.result),
        ]
    }

    fn chars(&self) -> usize {
        let count = |s: &String| s.chars().count();
        count(&self.title)
            + count(&self.short)
            + self.tags.iter().map(count).sum::<usize>()
            + self.parts().iter().map(|(_, s)| count(s)).sum::<usize>()
    }

    /// Named and told at least in part, so answers can use it.
    pub fn usable(&self) -> bool {
        !self.title.trim().is_empty() && self.parts().iter().any(|(_, s)| !s.trim().is_empty())
    }

    /// The story as text for a prompt.
    pub fn text(&self) -> String {
        let mut out = format!("### {}", self.title.trim());
        if !self.tags.is_empty() {
            out.push_str(&format!(" [{}]", self.tags.join(", ")));
        }
        for (key, value) in self.parts() {
            if !value.trim().is_empty() {
                out.push_str(&format!("\n{}: {}", i18n::t(key), value.trim()));
            }
        }
        out
    }
}

/// Usable stories in one block, or `None` when there are none.
pub fn block(stories: &[Story]) -> Option<String> {
    let texts: Vec<String> = stories.iter().filter(|s| s.usable()).map(Story::text).collect();
    (!texts.is_empty()).then(|| format!("<stories>\n{}\n</stories>", texts.join("\n\n")))
}

/// The block with the rules for answers during a call (see `crate::llm::source` for the tag).
pub fn prompt_text(stories: &[Story]) -> Option<String> {
    let block = block(stories)?;
    Some(format!("{}\n{block}", i18n::tf("prompt.stories_intro", &[("me", &i18n::t("speaker.me"))])))
}

fn validate(stories: &[Story]) -> Result<(), String> {
    if stories.iter().map(Story::chars).sum::<usize>() > MAX_TEXT_CHARS {
        return Err(i18n::tf("story.err_too_long", &[("max", &MAX_TEXT_CHARS)]));
    }
    Ok(())
}

pub struct StoryStore {
    path: PathBuf,
    data: Mutex<Vec<Story>>,
}

impl StoryStore {
    pub fn load() -> Self {
        Self::load_from(crate::settings::app_data_dir().join("stories.json"))
    }

    fn load_from(path: PathBuf) -> Self {
        let data = jsonfile::load(&path, "stories").unwrap_or_default();
        Self { path, data: Mutex::new(data) }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Vec<Story>> {
        self.data.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn all(&self) -> Vec<Story> {
        self.lock().clone()
    }

    /// Applies a change and saves it; on any error nothing changes.
    fn change(&self, f: impl FnOnce(&mut Vec<Story>)) -> Result<(), String> {
        let mut guard = self.lock();
        let mut next = guard.clone();
        f(&mut next);
        validate(&next)?;
        jsonfile::save(&self.path, &next).map_err(|e| e.to_string())?;
        *guard = next;
        Ok(())
    }

    /// Deletes the file and forgets every story.
    pub fn clear(&self) -> std::io::Result<()> {
        self.lock().clear();
        match std::fs::remove_file(&self.path) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        }
    }
}

pub fn emit(app: &AppHandle) {
    let _ = app.emit(EVT_STORIES, app.state::<StoryStore>().all());
}

#[tauri::command]
pub fn get_stories(store: tauri::State<'_, StoryStore>) -> Vec<Story> {
    store.all()
}

#[tauri::command]
pub fn new_story(app: AppHandle) -> Result<Story, String> {
    let story = Story { id: crate::presets::new_id(), ..Default::default() };
    app.state::<StoryStore>().change(|all| all.push(story.clone()))?;
    emit(&app);
    Ok(story)
}

#[tauri::command]
pub fn save_story(app: AppHandle, story: Story) -> Result<(), String> {
    app.state::<StoryStore>().change(|all| {
        // A late save must not bring a deleted story back.
        if let Some(slot) = all.iter_mut().find(|s| s.id == story.id) {
            *slot = story;
        }
    })?;
    emit(&app);
    Ok(())
}

#[tauri::command]
pub fn delete_story(app: AppHandle, id: String) -> Result<(), String> {
    app.state::<StoryStore>().change(|all| all.retain(|s| s.id != id))?;
    emit(&app);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    fn story(title: &str, action: &str) -> Story {
        Story { id: title.into(), title: title.into(), action: action.into(), ..Default::default() }
    }

    #[test]
    fn prompt_has_only_named_and_told_stories() {
        let stories = [
            Story { tags: vec!["лідерство".into()], ..story("Міграція білінгу", "Подвійний запис") },
            story("", "без назви"),
            story("Порожня", "  "),
        ];
        let text = prompt_text(&stories).unwrap();
        assert!(text.contains("### Міграція білінгу [лідерство]") && text.contains("Подвійний запис"));
        assert!(!text.contains("без назви") && !text.contains("Порожня"));
        assert!(text.contains("<story>"), "answers must name the story they use");
        assert_eq!(prompt_text(&stories[1..]), None);
    }

    #[test]
    fn saved_stories_survive_a_reload_and_huge_ones_are_refused() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("stories.json");
        let store = StoryStore::load_from(path.clone());
        store.change(|all| all.push(story("a", "x"))).unwrap();
        assert!(store.change(|all| all.push(story("b", &"x".repeat(MAX_TEXT_CHARS)))).is_err());
        assert_eq!(StoryStore::load_from(path.clone()).all(), vec![story("a", "x")]);
        store.clear().unwrap();
        assert!(store.all().is_empty() && !path.exists());
    }
}
