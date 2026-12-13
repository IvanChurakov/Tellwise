//! Global hotkeys: action enum, validation and registration.

use std::{collections::HashMap, str::FromStr, sync::Mutex};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager, Runtime};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutEvent, ShortcutState};

use crate::settings::HotkeyMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HotkeyAction {
    ToggleVisibility,
    AnswerNow,
    Screenshot,
    ScreenshotRegion,
    StopGeneration,
    ToggleClickThrough,
    OpacityUp,
    OpacityDown,
    NextPreset,
    PrevPreset,
    TogglePause,
    ClearSession,
}

impl HotkeyAction {
    /// Name shown to the user in warnings.
    pub fn label(self) -> &'static str {
        match self {
            Self::ToggleVisibility => "«Показати / сховати оверлей»",
            Self::AnswerNow => "«Відповісти зараз»",
            Self::Screenshot => "«Скріншот»",
            Self::ScreenshotRegion => "«Скріншот області»",
            Self::StopGeneration => "«Зупинити відповідь»",
            Self::ToggleClickThrough => "«Click-through»",
            Self::OpacityUp => "«Прозорість +»",
            Self::OpacityDown => "«Прозорість −»",
            Self::NextPreset => "«Наступний пресет»",
            Self::PrevPreset => "«Попередній пресет»",
            Self::TogglePause => "«Слухати / пауза»",
            Self::ClearSession => "«Очистити сесію»",
        }
    }
}

/// Result of validating a hotkey map before registering it.
#[derive(Debug, Default)]
pub struct RegistrationPlan {
    pub bindings: Vec<(HotkeyAction, Shortcut)>,
    pub warnings: Vec<String>,
}

/// Pairs of actions bound to the same key combination (modifier order and case ignored).
/// Unparseable accelerators are ignored here; `plan_registration` reports them.
#[cfg_attr(not(test), allow(dead_code))] // used by the settings screen (stage e)
pub fn find_conflicts(map: &HotkeyMap) -> Vec<(HotkeyAction, HotkeyAction)> {
    let parsed: Vec<(HotkeyAction, u32)> = map
        .iter()
        .filter_map(|(action, accel)| parse(accel).map(|s| (action, s.id())))
        .collect();
    let mut conflicts = Vec::new();
    for (i, (a, id_a)) in parsed.iter().enumerate() {
        for (b, id_b) in &parsed[i + 1..] {
            if id_a == id_b {
                conflicts.push((*a, *b));
            }
        }
    }
    conflicts
}

/// Parses every binding; skips empty ones silently, invalid ones and duplicates with a warning.
/// The first action in `HotkeyMap::iter` order wins a duplicated combination.
pub fn plan_registration(map: &HotkeyMap) -> RegistrationPlan {
    let mut plan = RegistrationPlan::default();
    let mut owner: HashMap<u32, HotkeyAction> = HashMap::new();
    for (action, accel) in map.iter() {
        if accel.trim().is_empty() {
            continue;
        }
        let Some(shortcut) = parse(accel) else {
            plan.warnings.push(format!("Некоректна гаряча клавіша «{accel}» для {}", action.label()));
            continue;
        };
        if let Some(first) = owner.get(&shortcut.id()) {
            plan.warnings.push(format!(
                "«{accel}» вже призначено для {}; для {} пропущено",
                first.label(),
                action.label()
            ));
            continue;
        }
        owner.insert(shortcut.id(), action);
        plan.bindings.push((action, shortcut));
    }
    plan
}

/// Maps registered shortcut ids to actions; managed as Tauri state.
#[derive(Default)]
pub struct HotkeyBindings(pub Mutex<HashMap<u32, HotkeyAction>>);

/// Registers all hotkeys, replacing any previous registration. Returns user-facing warnings
/// (invalid, duplicate or already-taken shortcuts); never fails as a whole.
pub fn register_all<R: Runtime>(app: &AppHandle<R>, map: &HotkeyMap) -> Vec<String> {
    let plan = plan_registration(map);
    let mut warnings = plan.warnings;
    let gs = app.global_shortcut();
    if let Err(e) = gs.unregister_all() {
        warnings.push(format!("Не вдалося зняти попередні гарячі клавіші: {e}"));
    }
    let mut ids = HashMap::new();
    for (action, shortcut) in plan.bindings {
        match gs.register(shortcut) {
            Ok(()) => {
                ids.insert(shortcut.id(), action);
            }
            Err(e) => warnings.push(format!(
                "Гаряча клавіша «{}» для {} недоступна (можливо, зайнята іншою програмою): {e}",
                shortcut.into_string(),
                action.label()
            )),
        }
    }
    if let Some(state) = app.try_state::<HotkeyBindings>() {
        *state.0.lock().unwrap_or_else(|p| p.into_inner()) = ids;
    }
    warnings
}

/// Looks up the action for a pressed shortcut. Released events are ignored.
pub fn action_for_event<R: Runtime>(
    app: &AppHandle<R>,
    shortcut: &Shortcut,
    event: &ShortcutEvent,
) -> Option<HotkeyAction> {
    if event.state() != ShortcutState::Pressed {
        return None;
    }
    let state = app.try_state::<HotkeyBindings>()?;
    let map = state.0.lock().unwrap_or_else(|p| p.into_inner());
    map.get(&shortcut.id()).copied()
}

fn parse(accel: &str) -> Option<Shortcut> {
    Shortcut::from_str(accel.trim()).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_conflicts_in_defaults() {
        assert!(find_conflicts(&HotkeyMap::default()).is_empty());
    }

    #[test]
    fn all_defaults_parse() {
        let plan = plan_registration(&HotkeyMap::default());
        assert!(plan.warnings.is_empty(), "{:?}", plan.warnings);
        assert_eq!(plan.bindings.len(), 12);
    }

    #[test]
    fn conflicts_detected_case_and_order_insensitive() {
        // Same combination as toggle_click_through ("Ctrl+Alt+T").
        let map = HotkeyMap { clear_session: "alt+ctrl+t".into(), ..Default::default() };
        assert_eq!(
            find_conflicts(&map),
            vec![(HotkeyAction::ToggleClickThrough, HotkeyAction::ClearSession)]
        );
    }

    #[test]
    fn duplicate_skipped_with_warning_first_wins() {
        let mut map = HotkeyMap::default();
        map.clear_session = map.toggle_click_through.clone();
        let plan = plan_registration(&map);
        assert_eq!(plan.bindings.len(), 11);
        assert!(plan.bindings.iter().any(|(a, _)| *a == HotkeyAction::ToggleClickThrough));
        assert!(!plan.bindings.iter().any(|(a, _)| *a == HotkeyAction::ClearSession));
        assert_eq!(plan.warnings.len(), 1);
        assert!(plan.warnings[0].contains("«Click-through»"), "{}", plan.warnings[0]);
        assert!(plan.warnings[0].contains("«Очистити сесію»"), "{}", plan.warnings[0]);
    }

    #[test]
    fn invalid_accelerator_skipped_with_warning() {
        let map = HotkeyMap { answer_now: "Ctrl+Alt+NoSuchKey".into(), ..Default::default() };
        let plan = plan_registration(&map);
        assert_eq!(plan.bindings.len(), 11);
        assert_eq!(plan.warnings.len(), 1);
        assert!(plan.warnings[0].contains("NoSuchKey"));
    }

    #[test]
    fn empty_binding_is_disabled_silently() {
        let map = HotkeyMap { toggle_pause: "  ".into(), ..Default::default() };
        let plan = plan_registration(&map);
        assert_eq!(plan.bindings.len(), 11);
        assert!(plan.warnings.is_empty());
    }
}
