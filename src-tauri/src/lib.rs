use tauri::Manager;

mod answer;
mod autostart;
mod audio;
mod audio_test;
mod conversation;
mod cost;
mod key_check;
mod export;
mod geometry;
mod history;
mod i18n;
mod hotkeys;
mod tray;
mod jsonfile;
mod llm;
mod overlay;
mod presets;
mod privacy;
mod profile;
mod readiness;
mod screenshot;
mod secrets;
mod session;
mod settings;
mod stt;
mod transcript;
#[cfg(windows)]
mod win32;

pub fn run() {
    // Before anything builds user-visible text (starter presets, tray, warnings).
    let saved_language = settings::load_migrated(&settings::default_path()).language;
    i18n::set_current(i18n::resolve(saved_language.as_deref(), &i18n::system_locale()));

    tauri::Builder::default()
        // Must come first: a second launch just brings the running overlay forward.
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            if let Some(w) = app.get_webview_window(overlay::OVERLAY_LABEL) {
                let _ = w.show();
            }
        }))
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
        .manage(profile::ProfileStore::load())
        .manage(cost::CostTracker::default())
        .manage(screenshot::ScreenshotManager::default())
        .manage(audio_test::AudioTest::default())
        .manage(history::HistoryWriter::new(history::sessions_dir()))
        .setup(|app| {
            autostart::refresh();
            overlay::setup(app.handle())
        })
        .on_window_event(overlay::on_window_event)
        .invoke_handler(tauri::generate_handler![
            overlay::get_overlay_state,
            overlay::take_pending_warnings,
            overlay::set_opacity,
            overlay::step_text_scale,
            overlay::step_answer_scale,
            overlay::set_layout,
            overlay::set_click_through,
            overlay::set_capture_protection,
            overlay::hide_overlay,
            overlay::get_app_flags,
            overlay::set_show_tray,
            overlay::set_save_history,
            overlay::open_settings,
            overlay::quit_app,
            overlay::get_theme,
            readiness::get_readiness,
            audio_test::start_audio_test,
            audio_test::stop_audio_test,
            audio_test::play_test_tone,
            overlay::open_onboarding,
            overlay::finish_onboarding,
            overlay::get_language,
            overlay::set_language,
            overlay::set_theme,
            overlay::get_hotkeys,
            overlay::default_hotkeys,
            overlay::set_hotkeys,
            overlay::suspend_hotkeys,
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
            answer::cancel_pending_answer,
            answer::ask,
            answer::summarize_call,
            export::export_session,
            cost::get_session_cost,
            key_check::check_api_key,
            key_check::open_key_console,
            autostart::set_autostart,
            privacy::delete_all_data,
            profile::get_profile,
            profile::set_profile,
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
