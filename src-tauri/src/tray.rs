//! Optional tray icon (off by default): show/hide, settings, quit.

use tauri::{
    AppHandle,
    menu::{Menu, MenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
};

const TRAY_ID: &str = "interview-helper";

/// Creates or removes the tray icon; idempotent.
pub fn apply(app: &AppHandle, show: bool) -> Result<(), String> {
    if !show {
        app.remove_tray_by_id(TRAY_ID);
        return Ok(());
    }
    if app.tray_by_id(TRAY_ID).is_some() {
        return Ok(());
    }
    let toggle = MenuItem::with_id(app, "toggle", crate::i18n::t("tray.toggle"), true, None::<&str>)
        .map_err(|e| e.to_string())?;
    let settings = MenuItem::with_id(app, "settings", crate::i18n::t("tray.settings"), true, None::<&str>)
        .map_err(|e| e.to_string())?;
    let quit = MenuItem::with_id(app, "quit", crate::i18n::t("tray.quit"), true, None::<&str>).map_err(|e| e.to_string())?;
    let menu = Menu::with_items(app, &[&toggle, &settings, &quit]).map_err(|e| e.to_string())?;
    let mut builder = TrayIconBuilder::with_id(TRAY_ID)
        .tooltip("Interview Helper")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id().as_ref() {
            "toggle" => crate::overlay::toggle_visibility(app),
            "settings" => crate::overlay::open_main_window(app, None, None),
            "quit" => crate::overlay::ask_quit(app),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } =
                event
            {
                crate::overlay::toggle_visibility(tray.app_handle());
            }
        });
    if let Some(icon) = app.default_window_icon() {
        builder = builder.icon(icon.clone());
    }
    builder.build(app).map_err(|e| e.to_string())?;
    Ok(())
}

/// Recreates the icon so its menu uses the current language.
pub fn rebuild(app: &AppHandle) {
    app.remove_tray_by_id(TRAY_ID);
    if let Err(e) = apply(app, true) {
        log::warn!("tray icon: {e}");
    }
}
