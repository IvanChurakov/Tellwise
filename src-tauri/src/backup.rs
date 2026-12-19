//! Moving everything to another computer: one file with the chosen parts. API keys never go
//! into it (they live in Windows Credential Manager), nor does what only fits this machine
//! (audio devices, the window's place).

use std::path::Path;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use tauri::{AppHandle, Manager};

use crate::i18n;

pub const VERSION: u64 = 1;
const APP: &str = "Tellwise";
/// Transfer files made before the app was renamed to Tellwise.
const LEGACY_APP: &str = "Interview Helper";

/// What goes into the file.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Parts {
    /// Cards with their preparation, and the question bank.
    pub cards: bool,
    /// "About me" and "My experience".
    pub me: bool,
    /// Answer styles and settings.
    pub styles: bool,
    /// Saved conversations (transcripts).
    pub history: bool,
}

fn names(parts: Parts) -> Vec<&'static str> {
    let mut out = Vec::new();
    if parts.cards {
        out.extend(["interviews.json", "bank.json"]);
    }
    if parts.me {
        out.extend(["profile.json", "stories.json"]);
    }
    if parts.styles {
        out.extend(["presets.json", "settings.json"]);
    }
    out
}

fn read_json(path: &Path) -> Option<Value> {
    serde_json::from_str(&std::fs::read_to_string(path).ok()?).ok()
}

/// Settings without the parts that belong to this machine.
fn portable(mut settings: Value) -> Value {
    if let Some(o) = settings.as_object_mut() {
        o.remove("window");
    }
    if let Some(audio) = settings.get_mut("audio").and_then(Value::as_object_mut) {
        audio.remove("mic_device");
        audio.remove("output_device");
    }
    settings
}

/// The incoming settings with this machine's own parts kept.
fn with_machine(current: &Value, mut incoming: Value) -> Value {
    if let Some(o) = incoming.as_object_mut() {
        if let Some(w) = current.get("window") {
            o.insert("window".into(), w.clone());
        }
        let audio = o.entry("audio").or_insert_with(|| json!({}));
        for key in ["mic_device", "output_device"] {
            if let (Some(a), Some(v)) = (audio.as_object_mut(), current.get("audio").and_then(|c| c.get(key))) {
                a.insert(key.into(), v.clone());
            }
        }
    }
    incoming
}

/// Everything chosen, as one value to write to a file.
pub fn export(dir: &Path, parts: Parts, made_ms: u64) -> Value {
    let mut files = Map::new();
    for name in names(parts) {
        if let Some(v) = read_json(&dir.join(name)) {
            files.insert(name.into(), if name == "settings.json" { portable(v) } else { v });
        }
    }
    let mut sessions = Map::new();
    if parts.history
        && let Ok(entries) = std::fs::read_dir(dir.join("sessions"))
    {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().is_some_and(|e| e == "json")
                && let (Some(name), Some(v)) = (path.file_name().and_then(|n| n.to_str()), read_json(&path))
            {
                sessions.insert(name.into(), v);
            }
        }
    }
    json!({ "app": APP, "version": VERSION, "made_ms": made_ms, "parts": parts, "files": files, "sessions": sessions })
}

/// Reads a file made by `export`.
pub fn parse(text: &str) -> Result<Value, String> {
    let v: Value = serde_json::from_str(text).map_err(|_| i18n::t("backup.err_file"))?;
    if (v["app"] != APP && v["app"] != LEGACY_APP) || !v["files"].is_object() {
        return Err(i18n::t("backup.err_file"));
    }
    if v["version"].as_u64().unwrap_or(0) > VERSION {
        return Err(i18n::t("backup.err_newer"));
    }
    Ok(v)
}

/// What a file holds, for the user to decide.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Contents {
    pub cards: usize,
    /// Of them, already here (they will be updated).
    pub cards_here: usize,
    pub questions: usize,
    pub stories: usize,
    pub profile: bool,
    pub styles: usize,
    pub settings: bool,
    pub sessions: usize,
    pub parts: Parts,
}

fn ids(list: &Value, key: &str) -> Vec<String> {
    list.as_array().map(|a| a.iter().filter_map(|i| i[key].as_str().map(str::to_owned)).collect()).unwrap_or_default()
}

pub fn contents(dir: &Path, backup: &Value) -> Contents {
    let f = &backup["files"];
    let incoming = ids(&f["interviews.json"]["interviews"], "id");
    let here = read_json(&dir.join("interviews.json")).map(|v| ids(&v["interviews"], "id")).unwrap_or_default();
    Contents {
        cards: incoming.len(),
        cards_here: incoming.iter().filter(|i| here.contains(i)).count(),
        questions: f["bank.json"]["items"].as_array().map_or(0, Vec::len),
        stories: f["stories.json"].as_array().map_or(0, Vec::len),
        profile: f.get("profile.json").is_some(),
        styles: f["presets.json"]["presets"].as_array().map_or(0, Vec::len),
        settings: f.get("settings.json").is_some(),
        sessions: backup["sessions"].as_object().map_or(0, Map::len),
        parts: serde_json::from_value(backup["parts"].clone()).unwrap_or_default(),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    /// Items with the same id are updated, the rest stays.
    Merge,
    /// What the file holds takes the place of what is here.
    Replace,
}

/// The current list with incoming items put in place of those with the same `key`, new ones after.
fn merge_list(current: &Value, incoming: &Value, key: &str) -> Value {
    let mut out: Vec<Value> = current.as_array().cloned().unwrap_or_default();
    for item in incoming.as_array().into_iter().flatten() {
        match out.iter_mut().find(|c| c[key] == item[key] && !item[key].is_null()) {
            Some(slot) => *slot = item.clone(),
            None => out.push(item.clone()),
        }
    }
    Value::Array(out)
}

/// `field` of the current object holds the merged list; the rest of the current object stays.
fn merge_in(current: Value, incoming: &Value, field: &str, key: &str) -> Value {
    let mut out = if current.is_object() { current } else { incoming.clone() };
    let merged = merge_list(&out[field], &incoming[field], key);
    out[field] = merged;
    out
}

fn merged(name: &str, current: Option<Value>, incoming: &Value, mode: Mode) -> Value {
    if name == "settings.json" {
        return with_machine(&current.unwrap_or(Value::Null), incoming.clone());
    }
    let Some(current) = current.filter(|_| mode == Mode::Merge) else { return incoming.clone() };
    match name {
        "interviews.json" => merge_in(current, incoming, "interviews", "id"),
        "presets.json" => merge_in(current, incoming, "presets", "id"),
        "bank.json" => merge_in(current, incoming, "items", "key"),
        "stories.json" => merge_list(&current, incoming, "id"),
        _ => incoming.clone(),
    }
}

fn write_json(path: &Path, value: &Value) -> Result<(), String> {
    let failed = |e: std::io::Error| i18n::tf("backup.err_write", &[("e", &e.to_string())]);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(failed)?;
    }
    let text = serde_json::to_string_pretty(value).map_err(|e| i18n::tf("backup.err_write", &[("e", &e.to_string())]))?;
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, text).map_err(failed)?;
    std::fs::rename(&tmp, path).map_err(failed)
}

/// Writes what the file holds into `dir`.
pub fn import(dir: &Path, backup: &Value, mode: Mode) -> Result<(), String> {
    let known = names(Parts { cards: true, me: true, styles: true, history: false });
    for (name, incoming) in backup["files"].as_object().into_iter().flatten() {
        // Only the app's own files, never a path from the file.
        let Some(name) = known.iter().find(|k| **k == name.as_str()) else { continue };
        let path = dir.join(name);
        write_json(&path, &merged(name, read_json(&path), incoming, mode))?;
    }
    let sessions = backup["sessions"].as_object().filter(|s| !s.is_empty());
    if let Some(sessions) = sessions {
        let sdir = dir.join("sessions");
        if mode == Mode::Replace
            && let Ok(entries) = std::fs::read_dir(&sdir)
        {
            for entry in entries.flatten().filter(|e| e.path().extension().is_some_and(|x| x == "json")) {
                let _ = std::fs::remove_file(entry.path());
            }
        }
        for (name, session) in sessions {
            let safe = Path::new(name).file_name().filter(|n| n.to_string_lossy().ends_with(".json"));
            if let Some(file) = safe {
                write_json(&sdir.join(file), session)?;
            }
        }
    }
    Ok(())
}

// ---- commands -------------------------------------------------------------------------------

#[tauri::command]
pub fn export_backup(app: AppHandle, parts: Parts) -> Result<String, String> {
    let value = export(&crate::settings::app_data_dir(), parts, crate::transcript::now_ms());
    let text = serde_json::to_string(&value).map_err(|e| i18n::tf("backup.err_write", &[("e", &e.to_string())]))?;
    let name = format!("tellwise-{}.twbackup", chrono::Local::now().format("%Y-%m-%d"));
    crate::export::write_file(&app, &name, &text)
}

#[tauri::command]
pub fn read_backup(text: String) -> Result<Contents, String> {
    Ok(contents(&crate::settings::app_data_dir(), &parse(&text)?))
}

/// Imports and restarts, so that every part of the app reads the new files.
#[tauri::command]
pub fn import_backup(app: AppHandle, text: String, mode: Mode) -> Result<(), String> {
    let backup = parse(&text)?;
    let dir = crate::settings::app_data_dir();
    import(&dir, &backup, mode)?;
    // What the app still holds must not be written over the new files before the restart.
    let state = app.state::<crate::overlay::AppState>();
    *state.settings.lock().unwrap_or_else(|p| p.into_inner()) = crate::settings::load(&state.settings_path);
    let app = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(1200));
        app.restart();
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    fn put(dir: &Path, name: &str, v: Value) {
        write_json(&dir.join(name), &v).unwrap();
    }

    fn here() -> tempfile::TempDir {
        let d = tempdir().unwrap();
        put(d.path(), "interviews.json", json!({ "interviews": [{ "id": "a", "company": "Acme" }, { "id": "b", "company": "Old" }], "active_id": "a" }));
        put(d.path(), "settings.json", json!({ "window": { "x": 1 }, "audio": { "mic_device": "mic1", "output_device": "out1", "drop_echo": true }, "opacity": 0.5 }));
        put(d.path(), "stories.json", json!([{ "id": "s1", "title": "One" }]));
        put(d.path(), "sessions/2026-12-01.json", json!({ "lines": [] }));
        d
    }

    #[test]
    fn export_takes_only_what_was_chosen_and_never_this_machine() {
        let d = here();
        let all = export(d.path(), Parts { cards: true, me: true, styles: true, history: false }, 7);
        assert_eq!(all["files"]["interviews.json"]["interviews"].as_array().unwrap().len(), 2);
        assert!(all["files"]["settings.json"].get("window").is_none());
        assert!(all["files"]["settings.json"]["audio"].get("mic_device").is_none());
        assert_eq!(all["files"]["settings.json"]["audio"]["drop_echo"], true);
        assert_eq!(all["sessions"], json!({}), "conversations only when asked");
        let only_me = export(d.path(), Parts { me: true, ..Default::default() }, 7);
        assert!(only_me["files"].get("interviews.json").is_none() && only_me["files"].get("stories.json").is_some());
        let history = export(d.path(), Parts { history: true, ..Default::default() }, 7);
        assert!(history["sessions"].get("2026-12-01.json").is_some());
    }

    #[test]
    fn reading_refuses_other_files_and_newer_versions() {
        assert!(parse("{}").is_err());
        assert!(parse("not json").is_err());
        assert!(parse(r#"{"app":"Tellwise","version":99,"files":{}}"#).is_err());
        assert!(parse(r#"{"app":"Tellwise","version":1,"files":{}}"#).is_ok());
        assert!(parse(r#"{"app":"Interview Helper","version":1,"files":{}}"#).is_ok(), "made before the rename");
        assert!(parse(r#"{"app":"Other","version":1,"files":{}}"#).is_err());
    }

    #[test]
    fn merge_updates_same_ids_and_keeps_the_rest() {
        let d = here();
        let backup = json!({ "app": APP, "version": 1, "files": {
            "interviews.json": { "interviews": [{ "id": "b", "company": "New" }, { "id": "c", "company": "Globex" }], "active_id": "c" },
            "settings.json": { "opacity": 0.9, "audio": { "drop_echo": false } },
            "stories.json": [{ "id": "s2", "title": "Two" }],
        }, "sessions": { "2026-12-05.json": { "lines": [] } } });
        let c = contents(d.path(), &backup);
        assert_eq!((c.cards, c.cards_here, c.stories, c.sessions), (2, 1, 1, 1));
        import(d.path(), &backup, Mode::Merge).unwrap();
        let cards = read_json(&d.path().join("interviews.json")).unwrap();
        let names: Vec<&str> = cards["interviews"].as_array().unwrap().iter().map(|i| i["company"].as_str().unwrap()).collect();
        assert_eq!(names, ["Acme", "New", "Globex"]);
        assert_eq!(cards["active_id"], "a", "the current choice stays");
        let s = read_json(&d.path().join("settings.json")).unwrap();
        assert_eq!((s["opacity"].clone(), s["audio"]["mic_device"].clone(), s["window"]["x"].clone()), (json!(0.9), json!("mic1"), json!(1)));
        assert_eq!(read_json(&d.path().join("stories.json")).unwrap().as_array().unwrap().len(), 2);
        assert!(d.path().join("sessions/2026-12-01.json").exists() && d.path().join("sessions/2026-12-05.json").exists());
    }

    #[test]
    fn replace_takes_the_file_and_never_writes_outside() {
        let d = here();
        let backup = json!({ "app": APP, "version": 1, "files": {
            "interviews.json": { "interviews": [{ "id": "c" }], "active_id": null },
            "../evil.json": { "x": 1 },
        }, "sessions": { "../../escape.json": {}, "2026-12-09.json": {} } });
        import(d.path(), &backup, Mode::Replace).unwrap();
        assert_eq!(read_json(&d.path().join("interviews.json")).unwrap()["interviews"].as_array().unwrap().len(), 1);
        assert!(!d.path().join("../evil.json").exists() && !d.path().join("evil.json").exists());
        assert!(!d.path().join("sessions/2026-12-01.json").exists(), "old conversations replaced");
        assert!(d.path().join("sessions/escape.json").exists() && d.path().join("sessions/2026-12-09.json").exists());
    }
}
