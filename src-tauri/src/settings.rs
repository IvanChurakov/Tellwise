//! Persistent user settings stored as JSON in `%APPDATA%\Tellwise\settings.json`.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::{hotkeys::HotkeyAction, jsonfile, stt::SttLanguage};

pub const MIN_OPACITY: f64 = 0.1;
pub const MAX_OPACITY: f64 = 1.0;
pub const DEFAULT_OPACITY: f64 = 0.9;

pub type SettingsError = jsonfile::JsonFileError;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct WindowGeometry {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct HotkeyMap {
    pub toggle_visibility: String,
    pub answer_now: String,
    pub screenshot: String,
    pub screenshot_region: String,
    pub stop_generation: String,
    pub toggle_click_through: String,
    pub opacity_up: String,
    pub opacity_down: String,
    pub next_preset: String,
    pub prev_preset: String,
    pub toggle_pause: String,
    pub clear_session: String,
    pub prev_answer: String,
    pub next_answer: String,
    pub text_bigger: String,
    pub text_smaller: String,
    pub move_left: String,
    pub move_right: String,
    pub move_up: String,
    pub move_down: String,
    pub snap_corner: String,
    pub open_main: String,
    pub toggle_sheet: String,
    pub scroll_down: String,
    pub scroll_up: String,
    /// Moves the overlay into a strip under the webcam and back.
    pub camera_line: String,
    /// Ends the call (not a pause): overlay hidden, main window back.
    pub finish_call: String,
}

impl Default for HotkeyMap {
    fn default() -> Self {
        Self {
            toggle_visibility: "Ctrl+Alt+H".into(),
            answer_now: "Ctrl+Alt+Enter".into(),
            screenshot: "Ctrl+Alt+Shift+F".into(),
            screenshot_region: "Ctrl+Alt+Shift+R".into(),
            stop_generation: "Ctrl+Alt+Backspace".into(),
            toggle_click_through: "Ctrl+Alt+Shift+K".into(),
            opacity_up: "Ctrl+Alt+Shift+0".into(),
            opacity_down: "Ctrl+Alt+Shift+9".into(),
            next_preset: "Ctrl+Alt+Shift+M".into(),
            prev_preset: String::new(),
            toggle_pause: "Ctrl+Alt+Shift+V".into(),
            clear_session: "Ctrl+Alt+Shift+Backspace".into(),
            prev_answer: "Ctrl+Alt+Shift+PageUp".into(),
            next_answer: "Ctrl+Alt+Shift+PageDown".into(),
            // Unbound by default: Ctrl+Alt+arrows rotate the screen on some graphics drivers.
            text_bigger: String::new(),
            text_smaller: String::new(),
            // With Shift, so they do not collide with the drivers' screen rotation.
            move_left: "Ctrl+Alt+Shift+Left".into(),
            move_right: "Ctrl+Alt+Shift+Right".into(),
            move_up: "Ctrl+Alt+Shift+Up".into(),
            move_down: "Ctrl+Alt+Shift+Down".into(),
            snap_corner: String::new(),
            open_main: "Ctrl+Alt+J".into(),
            toggle_sheet: "Ctrl+Alt+Shift+G".into(),
            camera_line: "Ctrl+Alt+Shift+H".into(),
            finish_call: "Ctrl+Alt+Shift+End".into(),
            scroll_down: "Ctrl+Alt+PageDown".into(),
            scroll_up: "Ctrl+Alt+PageUp".into(),
        }
    }
}

/// Defaults until December 2026, (field, old, new). The old ones type characters on many keyboard
/// layouts (Ctrl+Alt is AltGr there): ß, á, ö, µ, ], «, ç.
const OLD_DEFAULTS: &[(&str, &str)] = &[
    ("screenshot", "Ctrl+Alt+S"),
    ("screenshot_region", "Ctrl+Alt+A"),
    ("toggle_click_through", "Ctrl+Alt+T"),
    ("opacity_up", "Ctrl+Alt+="),
    ("opacity_down", "Ctrl+Alt+-"),
    ("next_preset", "Ctrl+Alt+]"),
    ("prev_preset", "Ctrl+Alt+["),
    ("toggle_pause", "Ctrl+Alt+P"),
    ("clear_session", "Ctrl+Alt+K"),
    ("prev_answer", "Ctrl+Alt+,"),
    ("next_answer", "Ctrl+Alt+."),
    ("open_main", "Ctrl+Alt+M"),
    ("toggle_sheet", "Ctrl+Alt+G"),
];

impl HotkeyMap {
    /// Bindings still at an old default move to the new one; the user's own stay. Returns
    /// whether anything changed.
    pub fn upgrade(&mut self) -> bool {
        let (Ok(fresh), Ok(mut mine)) = (serde_json::to_value(HotkeyMap::default()), serde_json::to_value(&*self)) else {
            return false;
        };
        let mut changed = false;
        for (field, old) in OLD_DEFAULTS {
            if mine[field] == *old {
                mine[field] = fresh[field].clone();
                changed = true;
            }
        }
        if let (true, Ok(map)) = (changed, serde_json::from_value(mine)) {
            *self = map;
        }
        changed
    }

    /// All bindings in a stable order.
    pub fn iter(&self) -> impl Iterator<Item = (HotkeyAction, &str)> {
        use HotkeyAction::*;
        [
            (ToggleVisibility, self.toggle_visibility.as_str()),
            (AnswerNow, self.answer_now.as_str()),
            (Screenshot, self.screenshot.as_str()),
            (ScreenshotRegion, self.screenshot_region.as_str()),
            (StopGeneration, self.stop_generation.as_str()),
            (ToggleClickThrough, self.toggle_click_through.as_str()),
            (OpacityUp, self.opacity_up.as_str()),
            (OpacityDown, self.opacity_down.as_str()),
            (NextPreset, self.next_preset.as_str()),
            (PrevPreset, self.prev_preset.as_str()),
            (TogglePause, self.toggle_pause.as_str()),
            (ClearSession, self.clear_session.as_str()),
            (PrevAnswer, self.prev_answer.as_str()),
            (NextAnswer, self.next_answer.as_str()),
            (TextBigger, self.text_bigger.as_str()),
            (TextSmaller, self.text_smaller.as_str()),
            (MoveLeft, self.move_left.as_str()),
            (MoveRight, self.move_right.as_str()),
            (MoveUp, self.move_up.as_str()),
            (MoveDown, self.move_down.as_str()),
            (SnapCorner, self.snap_corner.as_str()),
            (OpenMain, self.open_main.as_str()),
            (ToggleSheet, self.toggle_sheet.as_str()),
            (ScrollDown, self.scroll_down.as_str()),
            (ScrollUp, self.scroll_up.as_str()),
            (CameraLine, self.camera_line.as_str()),
            (FinishCall, self.finish_call.as_str()),
        ]
        .into_iter()
    }
}

/// Capture devices by cpal device id; `None` = follow the system default.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct AudioSettings {
    pub mic_device: Option<String>,
    pub output_device: Option<String>,
    /// Leave out what the microphone heard from the speakers (see `crate::audio::echo`).
    pub drop_echo: bool,
}

impl Default for AudioSettings {
    fn default() -> Self {
        Self { mic_device: None, output_device: None, drop_echo: true }
    }
}

/// Speech recognition engine: Deepgram (cloud, light) or local Whisper (free, offline, needs
/// the GPU and ~2.6 GB of committed memory while listening).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SttProviderKind {
    #[default]
    Deepgram,
    Whisper,
    /// Google's live transcription.
    Gemini,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SttSettings {
    pub provider: SttProviderKind,
    pub whisper_model: String,
    pub language_me: SttLanguage,
    pub language_them: SttLanguage,
    /// What "Auto" picks among.
    #[serde(default = "default_auto")]
    pub auto_languages: Vec<SttLanguage>,
}

fn default_auto() -> Vec<SttLanguage> {
    crate::stt::DEFAULT_AUTO.to_vec()
}

impl Default for SttSettings {
    fn default() -> Self {
        Self {
            provider: SttProviderKind::default(),
            whisper_model: crate::stt::whisper_model::DEFAULT_MODEL.into(),
            language_me: SttLanguage::default(),
            language_them: SttLanguage::default(),
            auto_languages: default_auto(),
        }
    }
}

/// When the interviewer finishes, answer only questions or any phrase.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AutoSensitivity {
    #[default]
    Questions,
    Any,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AnswerSettings {
    /// Answer automatically when the interviewer finishes speaking.
    pub auto: bool,
    pub sensitivity: AutoSensitivity,
    /// Manual answers look at this much of the latest conversation.
    pub manual_window_secs: u32,
    /// Auto answers stop once the session's estimated cost reaches this (USD, 0 = no limit).
    pub session_budget_usd: f64,
    /// A new auto answer waits while the one on screen is probably still being read aloud.
    pub hold_reading: bool,
    /// The overlay says when no answer model has a key; × turns this off ("transcript only")
    /// until a key is added or it is turned on again.
    pub key_banner: bool,
    /// The answer follows the user's voice: said words dim, the text scrolls along.
    pub follow_voice: bool,
    /// Answers start with a line of key phrases.
    pub theses: bool,
    /// A quiet sign when the user has been talking for long.
    pub pace_hint: bool,
    /// After how many seconds of the user's own speech it shows.
    pub pace_after_secs: u32,
    /// A small model writes the first sentence while the answer is still coming.
    pub opener: bool,
    /// After each answer a small model prepares answers to likely follow-up questions.
    pub ahead: bool,
}

impl Default for AnswerSettings {
    fn default() -> Self {
        Self { auto: true, sensitivity: AutoSensitivity::default(), manual_window_secs: 60, session_budget_usd: 0.0, hold_reading: true, key_banner: true, follow_voice: true, theses: true, pace_hint: true, pace_after_secs: 120, opener: true, ahead: false }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ScreenshotSettings {
    /// What Ctrl+Alt+S captures.
    pub default_mode: crate::screenshot::CaptureMode,
    /// Answer screenshots as a coding task.
    pub code: bool,
}

/// Colour theme of all windows; `System` follows the Windows app theme.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ThemeMode {
    #[default]
    System,
    Light,
    Dark,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub window: Option<WindowGeometry>,
    pub opacity: f64,
    pub capture_protection: bool,
    pub theme: ThemeMode,
    /// Interface language code ("uk", "en", …); `None` follows Windows.
    pub language: Option<String>,
    /// The first-run setup wizard was completed (or skipped).
    pub onboarded: bool,
    /// Show the main window when the app starts (never on sign-in autostart).
    pub open_main_on_start: bool,
    /// Overlay text size multiplier (0.8–1.6).
    pub text_scale: f64,
    /// Extra size of the answer text on top of `text_scale` (0.8–2.0): it is read at a glance.
    pub answer_scale: f64,
    pub layout: LayoutSettings,
    pub show_tray: bool,
    /// Save transcripts and answers to `sessions\*.md` (off by default).
    pub save_history: bool,
    /// Minutes before a card's time to remind; 0: never.
    pub remind_mins: u32,
    pub hotkeys: HotkeyMap,
    pub audio: AudioSettings,
    pub stt: SttSettings,
    pub answer: AnswerSettings,
    pub screenshot: ScreenshotSettings,
    /// Which models and engines work, in what order; `stt.provider` is its first engine.
    pub order: crate::order::OrderSettings,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            window: None,
            opacity: DEFAULT_OPACITY,
            capture_protection: true,
            theme: ThemeMode::System,
            language: None,
            onboarded: false,
            open_main_on_start: true,
            text_scale: 1.0,
            answer_scale: 1.0,
            layout: LayoutSettings::default(),
            show_tray: false,
            save_history: false,
            remind_mins: 10,
            hotkeys: HotkeyMap::default(),
            audio: AudioSettings::default(),
            stt: SttSettings::default(),
            answer: AnswerSettings::default(),
            screenshot: ScreenshotSettings::default(),
            order: crate::order::OrderSettings::default(),
        }
    }
}

/// `%APPDATA%\Tellwise` (falls back to the current directory if APPDATA is unset).
pub fn app_data_dir() -> PathBuf {
    appdata().join(DATA_DIR)
}

const DATA_DIR: &str = "Tellwise";
/// The folder the app used before it was renamed to Tellwise.
const LEGACY_DATA_DIR: &str = "InterviewHelper";

fn appdata() -> PathBuf {
    std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."))
}

/// Moves the data of the app's old name into the new folder, once, before anything reads it.
pub fn migrate_legacy_dir() {
    match move_legacy(&appdata()) {
        Ok(true) => log::info!("data moved from {LEGACY_DATA_DIR} to {DATA_DIR}"),
        Ok(false) => {}
        Err(e) => log::warn!("could not move {LEGACY_DATA_DIR} to {DATA_DIR}: {e}"),
    }
}

/// Renames `<base>\InterviewHelper` to `<base>\Tellwise` when only the old one exists.
fn move_legacy(base: &Path) -> std::io::Result<bool> {
    let (old, new) = (base.join(LEGACY_DATA_DIR), base.join(DATA_DIR));
    if new.exists() || !old.is_dir() {
        return Ok(false);
    }
    std::fs::rename(&old, &new).map(|()| true)
}

pub fn default_path() -> PathBuf {
    app_data_dir().join("settings.json")
}

/// Loads settings; never fails. Missing file → defaults. Unreadable/corrupt file → defaults,
/// and the bad file is kept as `<name>.bak` so the user's data is not silently lost.
pub fn load(path: &Path) -> Settings {
    let mut s: Settings = jsonfile::load(path, "settings").unwrap_or_default();
    s.opacity = clamp_opacity(s.opacity);
    s.text_scale = step_text_scale(s.text_scale, 0);
    s.answer_scale = step_answer_scale(s.answer_scale, 0);
    s.layout.transcript_share = clamp_share(s.layout.transcript_share);
    if s.layout.transcript_share == OLD_SHARE {
        s.layout.transcript_share = LayoutSettings::default().transcript_share;
    }
    s.order.normalise(s.stt.provider);
    s.stt.provider = s.order.voice[0];
    s.stt.auto_languages = crate::stt::normalise_auto(&s.stt.auto_languages);
    s
}

/// Loads settings and upgrades files written by older versions, once: users who already had
/// settings before interface languages existed keep Ukrainian (`language` missing), and users
/// from before the setup wizard are not sent through it (`onboarded` missing).
pub fn load_migrated(path: &Path) -> Settings {
    let raw: Option<serde_json::Value> = std::fs::read_to_string(path).ok().and_then(|t| serde_json::from_str(&t).ok());
    let mut settings = load(path);
    let Some(obj) = raw.as_ref().and_then(|v| v.as_object()) else { return settings };
    let mut changed = false;
    if !obj.contains_key("language") {
        settings.language = Some("uk".into());
        changed = true;
    }
    if !obj.contains_key("onboarded") {
        settings.onboarded = true;
        changed = true;
    }
    if changed && let Err(e) = save(path, &settings) {
        log::warn!("settings: {e}");
    }
    settings
}

/// Writes settings atomically (temp file + rename).
pub fn save(path: &Path, settings: &Settings) -> Result<(), SettingsError> {
    jsonfile::save(path, settings)
}

/// Clamps opacity to 10–100 % with 1 % resolution; NaN becomes fully opaque.
pub const MIN_TEXT_SCALE: f64 = 0.8;
pub const MAX_TEXT_SCALE: f64 = 1.6;

/// Text size of the overlay, in tenths between 0.8 and 1.6; NaN or junk becomes 1.0.
pub fn step_text_scale(current: f64, delta_steps: i32) -> f64 {
    let tenths = if current.is_finite() { (current * 10.0).round() as i32 } else { 10 };
    let (lo, hi) = ((MIN_TEXT_SCALE * 10.0).round() as i32, (MAX_TEXT_SCALE * 10.0).round() as i32);
    f64::from((tenths + delta_steps).clamp(lo, hi)) / 10.0
}

pub const MAX_ANSWER_SCALE: f64 = 2.0;

/// Answer text size, in tenths between 0.8 and 2.0; NaN or junk becomes 1.0.
pub fn step_answer_scale(current: f64, delta_steps: i32) -> f64 {
    let tenths = if current.is_finite() { (current * 10.0).round() as i32 } else { 10 };
    let (lo, hi) = ((MIN_TEXT_SCALE * 10.0).round() as i32, (MAX_ANSWER_SCALE * 10.0).round() as i32);
    f64::from((tenths + delta_steps).clamp(lo, hi)) / 10.0
}

/// How the overlay splits its height between the transcript and the answer.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct LayoutSettings {
    /// Part of the height for the transcript (0.15–0.85); the answer gets the rest.
    pub transcript_share: f64,
    /// The transcript is folded into one line.
    pub answer_only: bool,
}

impl Default for LayoutSettings {
    fn default() -> Self {
        Self { transcript_share: 0.28, answer_only: false }
    }
}

/// The default until the answer got more room; nobody who has it chose it.
const OLD_SHARE: f64 = 0.4;
pub const MIN_SHARE: f64 = 0.15;
pub const MAX_SHARE: f64 = 0.85;

pub fn clamp_share(value: f64) -> f64 {
    if !value.is_finite() {
        return LayoutSettings::default().transcript_share;
    }
    (value.clamp(MIN_SHARE, MAX_SHARE) * 1000.0).round() / 1000.0
}

pub fn clamp_opacity(value: f64) -> f64 {
    if value.is_nan() {
        return MAX_OPACITY;
    }
    (value.clamp(MIN_OPACITY, MAX_OPACITY) * 100.0).round() / 100.0
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use tempfile::tempdir;

    fn write(path: &Path, s: &str) {
        fs::write(path, s).unwrap();
    }

    #[test]
    fn old_data_folder_moves_to_the_new_name_once() {
        let base = tempdir().unwrap();
        fs::create_dir(base.path().join("InterviewHelper")).unwrap();
        write(&base.path().join("InterviewHelper").join("settings.json"), "{}");
        assert!(move_legacy(base.path()).unwrap());
        assert!(base.path().join("Tellwise").join("settings.json").is_file());
        assert!(!base.path().join("InterviewHelper").exists());
        assert!(!move_legacy(base.path()).unwrap(), "nothing left to move");
    }

    #[test]
    fn new_data_folder_is_never_overwritten() {
        let base = tempdir().unwrap();
        for d in ["InterviewHelper", "Tellwise"] {
            fs::create_dir(base.path().join(d)).unwrap();
            write(&base.path().join(d).join("settings.json"), d);
        }
        assert!(!move_legacy(base.path()).unwrap());
        assert_eq!(fs::read_to_string(base.path().join("Tellwise").join("settings.json")).unwrap(), "Tellwise");
        assert!(base.path().join("InterviewHelper").exists(), "the old folder stays untouched");
    }

    #[test]
    fn missing_file_gives_defaults() {
        let dir = tempdir().unwrap();
        let s = load(&dir.path().join("settings.json"));
        assert_eq!(s.opacity, 0.9);
        assert!(s.capture_protection);
        assert!(!s.show_tray);
        assert!(!s.save_history);
        assert_eq!(s.hotkeys.answer_now, "Ctrl+Alt+Enter");
        assert_eq!(s.window, None);
    }

    /// Loading fills in the order of engines.
    fn with_engine(mut s: Settings) -> Settings {
        s.order.normalise(s.stt.provider);
        s
    }

    #[test]
    fn the_order_starts_with_the_engine_of_an_older_file() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("settings.json");
        write(&path, r#"{"stt":{"provider":"whisper"}}"#);
        assert_eq!(load(&path).order.voice, [SttProviderKind::Whisper]);
        write(&path, r#"{"stt":{"provider":"whisper"},"order":{"voice":["gemini","whisper"]}}"#);
        let s = load(&path);
        assert_eq!((s.stt.provider, s.order.voice.len()), (SttProviderKind::Gemini, 2));
    }

    #[test]
    fn roundtrip_preserves_values() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("settings.json");
        let s = Settings {
            opacity: 0.4,
            capture_protection: false,
            window: Some(WindowGeometry { x: -1200, y: 40, width: 500, height: 700 }),
            hotkeys: HotkeyMap { answer_now: "Ctrl+Shift+Space".into(), ..Default::default() },
            ..Default::default()
        };
        save(&path, &s).unwrap();
        assert_eq!(load(&path), with_engine(s));
    }

    #[test]
    fn save_creates_missing_parent_dir() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("nested").join("settings.json");
        save(&path, &Settings::default()).unwrap();
        assert!(path.exists());
    }

    #[test]
    fn corrupt_file_gives_defaults_and_backup() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("settings.json");
        write(&path, "{ not json");
        let s = load(&path);
        assert_eq!(s, with_engine(Settings::default()));
        let bak = dir.path().join("settings.json.bak");
        assert_eq!(fs::read_to_string(bak).unwrap(), "{ not json");
    }

    #[test]
    fn partial_json_fills_defaults() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("settings.json");
        write(&path, r#"{"opacity":0.5,"hotkeys":{"answer_now":"Ctrl+Alt+Q"}}"#);
        let s = load(&path);
        assert_eq!(s.opacity, 0.5);
        assert!(s.capture_protection);
        assert_eq!(s.hotkeys.answer_now, "Ctrl+Alt+Q");
        assert_eq!(s.hotkeys.screenshot, "Ctrl+Alt+Shift+F");
    }

    #[test]
    fn opacity_clamped_on_load() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("settings.json");
        write(&path, r#"{"opacity":5}"#);
        assert_eq!(load(&path).opacity, 1.0);
        write(&path, r#"{"opacity":0}"#);
        assert_eq!(load(&path).opacity, 0.1);
    }

    #[test]
    fn audio_and_stt_defaults() {
        let s = Settings::default();
        assert_eq!(s.audio.mic_device, None);
        assert_eq!(s.audio.output_device, None);
        assert_eq!(s.stt.language_me, SttLanguage::Auto);
        assert_eq!(s.stt.language_them, SttLanguage::Auto);
        assert_eq!(s.stt.provider, SttProviderKind::Deepgram);
        assert_eq!(s.stt.whisper_model, "large-v3-turbo-q5_0");
    }

    #[test]
    fn whisper_engine_and_model_parse() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("settings.json");
        write(&path, r#"{"stt":{"provider":"whisper","whisper_model":"small"}}"#);
        let s = load(&path);
        assert_eq!(s.stt.provider, SttProviderKind::Whisper);
        assert_eq!(s.stt.whisper_model, "small");
        assert_eq!(s.stt.language_me, SttLanguage::Auto);
    }

    #[test]
    fn screenshot_mode_default_and_parse() {
        use crate::screenshot::CaptureMode;
        assert_eq!(Settings::default().screenshot.default_mode, CaptureMode::Monitor);
        let dir = tempdir().unwrap();
        let path = dir.path().join("settings.json");
        write(&path, r#"{"screenshot":{"default_mode":"region"}}"#);
        assert_eq!(load(&path).screenshot.default_mode, CaptureMode::Region);
    }

    #[test]
    fn theme_defaults_to_system_and_parses() {
        assert_eq!(Settings::default().theme, ThemeMode::System);
        let dir = tempdir().unwrap();
        let path = dir.path().join("settings.json");
        write(&path, r#"{"theme":"light"}"#);
        assert_eq!(load(&path).theme, ThemeMode::Light);
        write(&path, r#"{"theme":"dark"}"#);
        assert_eq!(load(&path).theme, ThemeMode::Dark);
    }

    #[test]
    fn language_defaults_to_windows_and_parses() {
        assert_eq!(Settings::default().language, None);
        let dir = tempdir().unwrap();
        let path = dir.path().join("settings.json");
        write(&path, r#"{"language":"en"}"#);
        assert_eq!(load(&path).language.as_deref(), Some("en"));
    }

    #[test]
    fn existing_users_keep_ukrainian_new_installs_follow_windows() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("settings.json");
        // No file yet: a new install follows Windows and runs the setup wizard.
        let fresh = load_migrated(&path);
        assert_eq!(fresh.language, None);
        assert!(!fresh.onboarded);
        assert!(!path.exists());
        // Settings from before languages and the wizard: Ukrainian kept, wizard skipped, once.
        write(&path, r#"{"opacity":0.8}"#);
        let old = load_migrated(&path);
        assert_eq!(old.language.as_deref(), Some("uk"));
        assert!(old.onboarded);
        assert_eq!(load(&path).language.as_deref(), Some("uk"));
        assert!(load(&path).onboarded);
        assert!((load(&path).opacity - 0.8).abs() < 1e-9);
        // Explicit values are respected: "follow Windows" (null), English, wizard not done.
        write(&path, r#"{"language":null,"onboarded":false}"#);
        let explicit = load_migrated(&path);
        assert_eq!(explicit.language, None);
        assert!(!explicit.onboarded);
        write(&path, r#"{"language":"en","onboarded":true}"#);
        assert_eq!(load_migrated(&path).language.as_deref(), Some("en"));
    }

    #[test]
    fn answer_scale_steps_up_to_double() {
        assert_eq!(Settings::default().answer_scale, 1.0);
        assert_eq!(step_answer_scale(1.9, 1), MAX_ANSWER_SCALE);
        assert_eq!(step_answer_scale(2.0, 1), 2.0);
        assert_eq!(step_answer_scale(0.8, -1), 0.8);
        assert_eq!(step_answer_scale(f64::INFINITY, 0), 1.0);
    }

    #[test]
    fn auto_picks_among_spoken_languages_and_never_none() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("settings.json");
        assert_eq!(load(&path).stt.auto_languages, crate::stt::DEFAULT_AUTO);
        write(&path, r#"{"stt":{"auto_languages":["it","auto","uk","it"]}}"#);
        assert_eq!(load(&path).stt.auto_languages, [SttLanguage::Uk, SttLanguage::It]);
        write(&path, r#"{"stt":{"auto_languages":[]}}"#);
        assert_eq!(load(&path).stt.auto_languages, crate::stt::DEFAULT_AUTO);
    }

    #[test]
    fn old_default_hotkeys_move_and_own_ones_stay() {
        let mut m = HotkeyMap { screenshot: "Ctrl+Alt+S".into(), open_main: "Ctrl+Alt+M".into(), toggle_pause: "Ctrl+Alt+F5".into(), ..Default::default() };
        assert!(m.upgrade());
        assert_eq!((m.screenshot.as_str(), m.open_main.as_str(), m.toggle_pause.as_str()), ("Ctrl+Alt+Shift+F", "Ctrl+Alt+J", "Ctrl+Alt+F5"));
        assert!(!m.upgrade(), "once");
        assert!(!HotkeyMap::default().clone().upgrade());
    }

    #[test]
    fn layout_share_is_clamped_and_old_files_get_defaults() {
        assert_eq!(LayoutSettings::default(), LayoutSettings { transcript_share: 0.28, answer_only: false });
        assert_eq!(clamp_share(0.01), MIN_SHARE);
        assert_eq!(clamp_share(0.99), MAX_SHARE);
        assert_eq!(clamp_share(f64::NAN), 0.28);
        assert_eq!(clamp_share(0.5555), 0.556);
        let dir = tempdir().unwrap();
        let path = dir.path().join("settings.json");
        write(&path, r#"{"layout":{"transcript_share":5},"answer_scale":9}"#);
        let s = load(&path);
        assert_eq!(s.layout.transcript_share, MAX_SHARE);
        assert_eq!(s.answer_scale, MAX_ANSWER_SCALE);
        write(&path, r#"{"layout":{"transcript_share":0.4}}"#);
        assert_eq!(load(&path).layout.transcript_share, 0.28, "the old default");
        write(&path, r#"{"layout":{"transcript_share":0.45}}"#);
        assert_eq!(load(&path).layout.transcript_share, 0.45, "the user's own");
    }

    #[test]
    fn text_scale_steps_in_tenths_within_bounds() {
        assert_eq!(Settings::default().text_scale, 1.0);
        assert_eq!(step_text_scale(1.0, 1), 1.1);
        assert_eq!(step_text_scale(1.0, -1), 0.9);
        assert_eq!(step_text_scale(1.6, 1), MAX_TEXT_SCALE);
        assert_eq!(step_text_scale(0.8, -3), MIN_TEXT_SCALE);
        assert_eq!(step_text_scale(f64::NAN, 0), 1.0);
        assert_eq!(step_text_scale(1.04, 0), 1.0);
        let mut s = 0.8;
        for _ in 0..8 {
            s = step_text_scale(s, 1);
        }
        assert_eq!(s, 1.6);
    }

    #[test]
    fn answer_defaults_and_parse() {
        let d = AnswerSettings::default();
        assert!(d.auto);
        assert_eq!(d.sensitivity, AutoSensitivity::Questions);
        assert_eq!(d.manual_window_secs, 60);
        let dir = tempdir().unwrap();
        let path = dir.path().join("settings.json");
        write(&path, r#"{"answer":{"auto":false,"sensitivity":"any"}}"#);
        let s = load(&path);
        assert!(!s.answer.auto);
        assert_eq!(s.answer.sensitivity, AutoSensitivity::Any);
        assert_eq!(s.answer.manual_window_secs, 60);
    }

    #[test]
    fn settings_from_the_whisper_build_still_load() {
        // Files written while a local Whisper engine existed carry extra stt keys.
        let dir = tempdir().unwrap();
        let path = dir.path().join("settings.json");
        write(
            &path,
            r#"{"opacity":0.7,"stt":{"provider":"whisper","whisper_model":"large-v3-turbo","language_them":"en"}}"#,
        );
        let s = load(&path);
        assert_eq!(s.opacity, 0.7);
        assert_eq!(s.stt.language_them, SttLanguage::En);
        assert!(!dir.path().join("settings.json.bak").exists(), "must not be treated as corrupt");
    }

    #[test]
    fn audio_and_stt_parse() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("settings.json");
        write(
            &path,
            r#"{"audio":{"mic_device":"wasapi:{abc}"},"stt":{"language_them":"en"}}"#,
        );
        let s = load(&path);
        assert_eq!(s.audio.mic_device.as_deref(), Some("wasapi:{abc}"));
        assert_eq!(s.audio.output_device, None);
        assert_eq!(s.stt.language_me, SttLanguage::Auto);
        assert_eq!(s.stt.language_them, SttLanguage::En);
    }

    #[test]
    fn concurrent_saves_all_succeed() {
        let dir = tempdir().unwrap();
        let path = std::sync::Arc::new(dir.path().join("settings.json"));
        let handles: Vec<_> = (0..8)
            .map(|i| {
                let path = path.clone();
                std::thread::spawn(move || {
                    let s = Settings { opacity: 0.1 * f64::from(i % 10 + 1), ..Default::default() };
                    (0..25).map(|_| save(&path, &s)).filter(Result::is_err).count()
                })
            })
            .collect();
        let failures: usize = handles.into_iter().map(|h| h.join().unwrap()).sum();
        assert_eq!(failures, 0);
        assert!(serde_json::from_slice::<Settings>(&fs::read(&*path).unwrap()).is_ok());
    }

    #[test]
    fn save_is_atomic_no_temp_left() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("settings.json");
        save(&path, &Settings::default()).unwrap();
        save(&path, &Settings::default()).unwrap();
        let names: Vec<_> = fs::read_dir(dir.path())
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        assert_eq!(names, vec!["settings.json".to_string()]);
    }
}
