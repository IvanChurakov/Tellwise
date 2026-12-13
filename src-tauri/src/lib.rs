mod answer;
mod audio;
mod conversation;
mod geometry;
mod hotkeys;
mod jsonfile;
mod llm;
mod overlay;
mod presets;
mod screenshot;
mod secrets;
mod session;
mod settings;
mod stt;
mod transcript;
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
        .manage(session::SessionManager::default())
        .manage(answer::AnswerManager::load())
        .manage(screenshot::ScreenshotManager::default())
        .setup(|app| overlay::setup(app.handle()))
        .on_window_event(overlay::on_window_event)
        .invoke_handler(tauri::generate_handler![
            overlay::get_overlay_state,
            overlay::take_pending_warnings,
            overlay::set_opacity,
            overlay::set_click_through,
            overlay::set_capture_protection,
            overlay::hide_overlay,
            secrets::api_key_status,
            secrets::set_api_key,
            secrets::delete_api_key,
            session::start_listening,
            session::stop_listening,
            session::get_session_state,
            session::get_transcript,
            session::clear_transcript,
            session::list_audio_devices,
            session::get_audio_config,
            session::set_audio_config,
            session::list_whisper_models,
            session::download_whisper_model,
            answer::answer_now,
            answer::send_screenshot,
            screenshot::take_screenshot,
            screenshot::region_background,
            screenshot::finish_region,
            screenshot::get_pending_screenshot,
            screenshot::discard_screenshot,
            screenshot::get_screenshot_mode,
            screenshot::set_screenshot_mode,
            answer::stop_answer,
            answer::get_answer_settings,
            answer::set_answer_settings,
            answer::get_presets,
            answer::save_preset,
            answer::new_preset_id,
            answer::delete_preset,
            answer::duplicate_preset,
            answer::set_active_preset,
            answer::reset_presets,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Interview Helper");
}
