mod ahead;
mod answer;
mod backup;
mod bank;
mod autostart;
mod audio;
mod audio_test;
mod conversation;
mod cost;
mod debrief;
mod devices;
mod key_check;
mod export;
mod geometry;
mod history;
mod i18n;
mod ics;
mod interviews;
mod hotkeys;
mod tray;
mod updater;
mod jsonfile;
mod llm;
mod layouts;
mod order;
mod overlay;
mod practice;
mod prep;
mod presets;
mod reminder;
mod privacy;
mod profile;
mod readiness;
mod screenshot;
mod secrets;
mod session;
mod settings;
mod stories;
mod stt;
mod transcript;
mod call;
#[cfg(windows)]
mod win32;

pub fn run() {
    // Data kept under the app's old name moves to the new folder before anything reads it.
    settings::migrate_legacy_dir();
    secrets::migrate_legacy();
    // Before anything builds user-visible text (starter presets, tray, warnings).
    let saved_language = settings::load_migrated(&settings::default_path()).language;
    i18n::set_current(i18n::resolve(saved_language.as_deref(), &i18n::system_locale()));

    // Cards first take over the vacancy an older profile may hold.
    let profile = profile::ProfileStore::load();
    let interviews = interviews::InterviewStore::load(&profile);

    tauri::Builder::default()
        // Must come first: a second launch just brings the running overlay forward.
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            overlay::relaunched(app);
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
        .manage(profile)
        .manage(interviews)
        .manage(stories::StoryStore::load())
        .manage(bank::BankStore::load())
        .manage(updater::Pending::default())
        .manage(call::CallState::default())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .manage(cost::CostTracker::default())
        .manage(screenshot::ScreenshotManager::default())
        .manage(audio_test::AudioTest::default())
        .manage(order::Rests::default())
        .manage(practice::Practice::default())
        .manage(history::Recorder::new(history::sessions_dir()))
        .setup(|app| {
            autostart::migrate_legacy();
            autostart::refresh();
            devices::watch(app.handle());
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
            overlay::open_main,
            overlay::toggle_camera_line,
            practice::count_fillers,
            hotkeys::hotkey_clashes,
            overlay::show_overlay,
            overlay::quit_app,
            overlay::get_theme,
            readiness::get_readiness,
            call::finish_call,
            call::get_call,
            call::return_to_call,
            call::get_last_call,
            call::dismiss_last_call,
            call::discard_last_call,
            call::take_reminder,
            call::open_call_link,
            export::export_current_session,
            order::get_order,
            order::set_order,
            order::set_effort,
            audio_test::start_audio_test,
            audio_test::start_preflight_audio,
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
            session::restore_conversation,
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
            screenshot::get_pending_screenshots,
            screenshot::get_screenshot_code,
            screenshot::set_screenshot_code,
            screenshot::discard_screenshot,
            screenshot::get_screenshot_mode,
            screenshot::set_screenshot_mode,
            answer::stop_answer,
            answer::cancel_pending_answer,
            answer::ask,
            answer::regenerate_answer,
            answer::answer_prepared,
            backup::export_backup,
            backup::read_backup,
            backup::import_backup,
            ics::read_invite,
            debrief::summarise_meeting,
            bank::get_bank,
            updater::check_update,
            updater::install_update,
            bank::mark_known,
            debrief::meeting_markdown_of,
            debrief::save_meeting_summary,
            overlay::set_remind_mins,
            export::export_session,
            export::export_saved_session,
            history::list_sessions,
            history::get_session,
            history::search_sessions,
            history::delete_session,
            history::keep_session,
            history::save_letter,
            debrief::debrief_session,
            debrief::write_letter,
            debrief::add_weak_question,
            debrief::next_stage_card,
            practice::practice_sources,
            practice::practice_questions,
            practice::practice_open,
            practice::practice_listen,
            practice::practice_cancel,
            practice::practice_finish,
            practice::practice_review,
            practice::practice_summary,
            practice::practice_close,
            practice::save_practice_draft,
            cost::get_session_cost,
            key_check::check_api_key,
            key_check::open_key_console,
            autostart::set_autostart,
            privacy::delete_all_data,
            profile::get_profile,
            profile::set_profile,
            interviews::get_interviews,
            interviews::new_interview,
            interviews::save_interview,
            interviews::delete_interview,
            interviews::duplicate_interview,
            interviews::set_active_interview,
            interviews::start_interview,
            stories::get_stories,
            stories::new_story,
            stories::save_story,
            stories::delete_story,
            prep::generate_questions,
            prep::redraft_question,
            prep::add_question,
            prep::save_question,
            prep::delete_question,
            prep::save_sheet,
            prep::complete_story,
            answer::get_answer_settings,
            answer::set_answer_settings,
            answer::get_presets,
            answer::save_preset,
            answer::new_preset_id,
            answer::delete_preset,
            answer::duplicate_preset,
            answer::set_active_preset,
            answer::reset_presets,
            answer::export_presets,
            answer::read_presets,
            answer::import_presets,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Tellwise");
}
