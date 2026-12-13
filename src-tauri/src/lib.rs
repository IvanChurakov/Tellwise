mod geometry;
mod hotkeys;
mod overlay;
mod settings;
#[cfg(windows)]
mod win32;

pub fn run() {
    tauri::Builder::default()
        .plugin(
            tauri_plugin_log::Builder::default()
                .level(log::LevelFilter::Info)
                .build(),
        )
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|app, shortcut, event| {
                    if let Some(action) = hotkeys::action_for_event(app, shortcut, &event) {
                        overlay::handle_hotkey(app, action);
                    }
                })
                .build(),
        )
        .setup(|app| overlay::setup(app.handle()))
        .on_window_event(overlay::on_window_event)
        .invoke_handler(tauri::generate_handler![
            overlay::get_overlay_state,
            overlay::take_pending_warnings,
            overlay::set_opacity,
            overlay::set_click_through,
            overlay::set_capture_protection,
            overlay::hide_overlay,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Interview Helper");
}
