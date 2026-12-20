//! Overlay window controller: visibility, opacity, click-through, capture protection,
//! geometry persistence. Rust owns this state and pushes it to the UI as `overlay://state`.

use std::{
    path::PathBuf,
    sync::{
        Mutex,
        atomic::{AtomicU64, Ordering},
    },
    time::Duration,
};

use serde::Serialize;
use tauri::{
    AppHandle, Emitter, Manager, PhysicalPosition, PhysicalSize, State, WebviewWindow, Window,
    WindowEvent,
};

use crate::{
    geometry::{self, Rect},
    hotkeys::{self, HotkeyAction, HotkeyBindings},
    settings::{self, Settings, WindowGeometry, clamp_opacity},
};

pub const OVERLAY_LABEL: &str = "overlay";
pub const EVT_STATE: &str = "overlay://state";
pub const EVT_WARNING: &str = "overlay://warning";
pub const EVT_HOTKEY: &str = "hotkey://action";

const GEOMETRY_SAVE_DEBOUNCE: Duration = Duration::from_millis(500);
const TOPMOST_INTERVAL: Duration = Duration::from_secs(2);
const DEFAULT_SIZE: (u32, u32) = (460, 620);

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct OverlayState {
    pub opacity: f64,
    pub click_through: bool,
    pub capture_protection: bool,
    pub text_scale: f64,
    pub answer_scale: f64,
    pub layout: crate::settings::LayoutSettings,
    /// The overlay is the strip under the webcam.
    pub camera_line: bool,
}

pub struct AppState {
    pub settings: Mutex<Settings>,
    pub settings_path: PathBuf,
    /// Never persisted: starting in click-through mode would lock the user out of the window.
    pub click_through: Mutex<bool>,
    /// Warnings raised before the UI could listen (e.g. hotkeys taken at startup).
    pub pending_warnings: Mutex<Vec<String>>,
    geometry_generation: AtomicU64,
    /// Where the overlay was before it became the camera line; `Some` while it is one.
    camera: Mutex<Option<Rect>>,
}

impl AppState {
    pub fn new(settings: Settings, settings_path: PathBuf) -> Self {
        Self {
            settings: Mutex::new(settings),
            settings_path,
            click_through: Mutex::new(false),
            pending_warnings: Mutex::new(Vec::new()),
            geometry_generation: AtomicU64::new(0),
            camera: Mutex::new(None),
        }
    }

    fn snapshot(&self) -> OverlayState {
        let s = lock(&self.settings);
        OverlayState {
            opacity: s.opacity,
            click_through: *lock(&self.click_through),
            capture_protection: s.capture_protection,
            text_scale: s.text_scale,
            answer_scale: s.answer_scale,
            layout: s.layout.clone(),
            camera_line: lock(&self.camera).is_some(),
        }
    }
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|p| p.into_inner())
}

/// Moves opacity by whole 10 % steps, clamped to 10–100 %, without float drift.
pub fn step_opacity(current: f64, delta_steps: i32) -> f64 {
    let tenths = if current.is_nan() { 10 } else { (current * 10.0).round() as i32 };
    f64::from((tenths + delta_steps).clamp(1, 10)) / 10.0
}

fn overlay_window(app: &AppHandle) -> Option<WebviewWindow> {
    app.get_webview_window(OVERLAY_LABEL)
}

/// A message for the user; `action` names a fix the toast can offer ("setup" = setup wizard).
#[derive(Debug, Clone, Serialize)]
pub struct Warning {
    pub message: String,
    pub action: Option<&'static str>,
}

pub(crate) fn warn(app: &AppHandle, message: impl Into<String>) {
    warn_with(app, message, None);
}

pub(crate) fn warn_with(app: &AppHandle, message: impl Into<String>, action: Option<&'static str>) {
    let warning = Warning { message: message.into(), action };
    log::warn!("{}", warning.message);
    if app.emit(EVT_WARNING, &warning).is_err() {
        lock(&app.state::<AppState>().pending_warnings).push(warning.message);
    }
}

/// The overlay has to ask before the app closes; payload: `Unfinished`.
pub const EVT_ASK_QUIT: &str = "quit://ask";

/// Something changed that needs no action; the toast closes by itself.
pub const EVT_NOTICE: &str = "overlay://notice";

pub(crate) fn notify(app: &AppHandle, message: String) {
    log::info!("{message}");
    let _ = app.emit(EVT_NOTICE, message);
}

fn emit_state(app: &AppHandle) {
    let snapshot = app.state::<AppState>().snapshot();
    if let Err(e) = app.emit(EVT_STATE, snapshot) {
        log::error!("failed to emit overlay state: {e}");
    }
}

pub(crate) fn persist(app: &AppHandle) {
    let state = app.state::<AppState>();
    let settings = lock(&state.settings).clone();
    if let Err(e) = settings::save(&state.settings_path, &settings) {
        warn(app, crate::i18n::tf("settings.err_save", &[("e", &e)]));
    }
}

/// Called once from `Builder::setup` on the main thread.
pub fn setup(app: &AppHandle) -> Result<(), Box<dyn std::error::Error>> {
    let path = settings::default_path();
    let mut loaded = settings::load(&path);
    let hotkeys_moved = loaded.hotkeys.upgrade();
    crate::stt::set_auto(&loaded.stt.auto_languages);
    if hotkeys_moved && let Err(e) = settings::save(&path, &loaded) {
        log::warn!("settings: {e}");
    }
    app.manage(AppState::new(loaded.clone(), path));
    app.manage(HotkeyBindings::default());

    let window = overlay_window(app).ok_or("overlay window is missing from tauri.conf.json")?;

    restore_geometry(&window, loaded.window);
    window.set_content_protected(loaded.capture_protection)?;

    #[cfg(windows)]
    {
        let hwnd = window.hwnd()?;
        crate::win32::install_tool_window_guard(hwnd)?;
        let raw = hwnd.0 as isize;
        std::thread::Builder::new()
            .name("topmost-keeper".into())
            .spawn(move || {
                loop {
                    std::thread::sleep(TOPMOST_INTERVAL);
                    crate::win32::reassert_topmost(raw);
                }
            })?;
    }

    apply_theme(app, loaded.theme);
    // The overlay waits hidden for a call; the app opens on the main window (Windows' sign-in
    // start opens nothing and only keeps reminders).
    if !loaded.onboarded {
        open_onboarding_window(app);
    } else if !crate::autostart::started_by_windows() {
        open_main_window(app, Some("home"), None);
    }
    if loaded.show_tray
        && let Err(e) = crate::tray::apply(app, true)
    {
        log::warn!("tray icon: {e}");
    }

    crate::reminder::start(app);
    let warnings = hotkeys::register_all(app, &loaded.hotkeys);
    for w in &warnings {
        log::warn!("{w}");
    }
    lock(&app.state::<AppState>().pending_warnings).extend(warnings);
    if hotkeys_moved && loaded.onboarded {
        lock(&app.state::<AppState>().pending_warnings).push(crate::i18n::t("hotkeys.moved"));
    }

    Ok(())
}

/// Monitors (physical pixels) and the index of the primary one.
fn monitor_rects(window: &WebviewWindow) -> (Vec<Rect>, usize) {
    let monitors: Vec<Rect> = window
        .available_monitors()
        .unwrap_or_default()
        .iter()
        .map(|m| Rect {
            x: m.position().x,
            y: m.position().y,
            w: m.size().width,
            h: m.size().height,
        })
        .collect();
    let primary = window
        .primary_monitor()
        .ok()
        .flatten()
        .and_then(|p| monitors.iter().position(|m| m.x == p.position().x && m.y == p.position().y))
        .unwrap_or(0);
    (monitors, primary)
}

fn window_rect(window: &WebviewWindow) -> Option<Rect> {
    let pos = window.outer_position().ok()?;
    let size = window.outer_size().ok()?;
    Some(Rect { x: pos.x, y: pos.y, w: size.width, h: size.height })
}

fn place(window: &WebviewWindow, r: Rect) {
    if let Err(e) = window.set_position(PhysicalPosition::new(r.x, r.y)) {
        log::warn!("failed to move {}: {e}", window.label());
    }
}

/// Keyboard move (40 px, scaled to the monitor's DPI).
fn move_overlay(app: &AppHandle, dx: i32, dy: i32) {
    let Some(window) = overlay_window(app) else { return };
    let Some(r) = window_rect(&window) else { return };
    let scale = window.scale_factor().unwrap_or(1.0);
    let step = (40.0 * scale).round() as i32;
    let (monitors, _) = monitor_rects(&window);
    place(&window, geometry::moved(r, dx * step, dy * step, &monitors));
}

/// Normal size limits of the overlay (tauri.conf.json); the camera line is smaller.
const MIN_SIZE: (f64, f64) = (300.0, 360.0);

/// Moves the overlay into a strip under the webcam, or back where it was.
#[tauri::command]
pub fn toggle_camera_line(app: AppHandle) {
    let Some(window) = overlay_window(&app) else { return };
    let state = app.state::<AppState>();
    let saved = lock(&state.camera).take();
    if let Some(r) = saved {
        let _ = window.set_min_size(Some(tauri::LogicalSize::new(MIN_SIZE.0, MIN_SIZE.1)));
        let _ = window.set_size(PhysicalSize::new(r.w, r.h));
        place(&window, r);
    } else {
        let Some(r) = window_rect(&window) else { return };
        let (monitors, _) = monitor_rects(&window);
        let Some(monitor) = geometry::monitor_of(r, &monitors) else { return };
        let strip = geometry::camera_strip(monitor, window.scale_factor().unwrap_or(1.0));
        *lock(&state.camera) = Some(r);
        let _ = window.set_min_size(Some(tauri::LogicalSize::new(240.0, 90.0)));
        let _ = window.set_size(PhysicalSize::new(strip.w, strip.h));
        place(&window, strip);
        if !window.is_visible().unwrap_or(true)
            && let Err(e) = show_without_stealing_focus(&app, &window)
        {
            log::warn!("camera line: {e}");
        }
    }
    emit_state(&app);
}

fn snap_overlay(app: &AppHandle) {
    let Some(window) = overlay_window(app) else { return };
    let Some(r) = window_rect(&window) else { return };
    let (monitors, _) = monitor_rects(&window);
    if let Some(m) = geometry::monitor_of(r, &monitors) {
        place(&window, geometry::next_corner(r, m));
    }
}

/// Pulls the overlay back if its monitor went away while it was hidden.
fn ensure_on_screen(window: &WebviewWindow) {
    let Some(r) = window_rect(window) else { return };
    let (monitors, primary) = monitor_rects(window);
    let fitted = geometry::fit_to_monitors(r, &monitors, primary);
    if fitted != r {
        let _ = window.set_size(PhysicalSize::new(fitted.w, fitted.h));
        place(window, fitted);
    }
}

fn restore_geometry(window: &WebviewWindow, saved: Option<WindowGeometry>) {
    let (monitors, primary) = monitor_rects(window);
    let Some(primary_rect) = monitors.get(primary).copied() else {
        return; // No monitor info: keep Tauri's default placement.
    };

    let target = match saved {
        Some(g) => geometry::fit_to_monitors(
            Rect { x: g.x, y: g.y, w: g.width, h: g.height },
            &monitors,
            primary,
        ),
        None => geometry::default_rect(primary_rect, DEFAULT_SIZE.0, DEFAULT_SIZE.1),
    };
    if let Err(e) = window.set_size(PhysicalSize::new(target.w, target.h)) {
        log::error!("failed to set overlay size: {e}");
    }
    if let Err(e) = window.set_position(PhysicalPosition::new(target.x, target.y)) {
        log::error!("failed to set overlay position: {e}");
    }
}

/// Debounced save of the overlay's position and size.
pub fn on_window_event(window: &Window, event: &WindowEvent) {
    if window.label() == SETTINGS_LABEL {
        // With no call the main window is the app: closing it quits (asking first if a
        // conversation would be lost). During a call it only closes.
        if let WindowEvent::CloseRequested { api, .. } = event
            && !crate::call::is_active(window.app_handle())
        {
            api.prevent_close();
            ask_quit(window.app_handle());
        }
        return;
    }
    if window.label() != OVERLAY_LABEL {
        return;
    }
    if let WindowEvent::CloseRequested { api, .. } = event {
        // Alt+F4 ends the call; the overlay itself stays for the next one.
        api.prevent_close();
        if crate::call::is_active(window.app_handle()) {
            crate::call::finish(window.app_handle());
        } else {
            hide(window.app_handle());
        }
        return;
    }
    if !matches!(event, WindowEvent::Moved(_) | WindowEvent::Resized(_)) {
        return;
    }
    let app = window.app_handle().clone();
    let generation = app.state::<AppState>().geometry_generation.fetch_add(1, Ordering::SeqCst) + 1;
    std::thread::spawn(move || {
        std::thread::sleep(GEOMETRY_SAVE_DEBOUNCE);
        let state = app.state::<AppState>();
        if state.geometry_generation.load(Ordering::SeqCst) != generation {
            return; // A newer move/resize superseded this one.
        }
        if lock(&state.camera).is_some() {
            return; // The camera line is not the overlay's own place.
        }
        let Some(window) = overlay_window(&app) else { return };
        if window.is_minimized().unwrap_or(false) {
            return;
        }
        let (Ok(pos), Ok(size)) = (window.outer_position(), window.outer_size()) else {
            return;
        };
        lock(&state.settings).window = Some(WindowGeometry {
            x: pos.x,
            y: pos.y,
            width: size.width,
            height: size.height,
        });
        persist(&app);
    });
}

pub fn toggle_visibility(app: &AppHandle) {
    let Some(window) = overlay_window(app) else { return };
    let result = match window.is_visible() {
        Ok(true) => window.hide(),
        Ok(false) => {
            ensure_on_screen(&window);
            show_without_stealing_focus(app, &window)
        }
        Err(e) => Err(e),
    };
    if let Err(e) = result {
        warn(app, crate::i18n::tf("overlay.err_toggle", &[("e", &e)]));
    }
}

/// Shows the overlay, then hands focus back to whatever window had it (e.g. the call app):
/// Tao activates the window on every show after the first one.
fn show_without_stealing_focus(app: &AppHandle, window: &WebviewWindow) -> tauri::Result<()> {
    #[cfg(windows)]
    let previous = crate::win32::foreground_window();
    window.show()?;
    #[cfg(windows)]
    app.run_on_main_thread(move || crate::win32::set_foreground(previous))?;
    #[cfg(not(windows))]
    let _ = app;
    Ok(())
}

pub const SETTINGS_LABEL: &str = "settings";

/// A secondary app window (settings, setup wizard): never on the taskbar, in Alt+Tab or with
/// native chrome; capture protection and theme follow the settings.
pub struct AppWindowSpec {
    pub label: &'static str,
    /// The `view` query value, with any further parameters ("settings&section=general").
    pub view: String,
    pub title_key: &'static str,
    pub size: (f64, f64),
    pub min_size: (f64, f64),
}

/// The overlay stays above everything, so a new window must not open underneath it.
fn place_beside_overlay(app: &AppHandle, window: &WebviewWindow) {
    let Some(overlay) = overlay_window(app) else { return };
    let (monitors, _) = monitor_rects(&overlay);
    let Some(at) = window_rect(&overlay) else { return };
    let (Some(monitor), Ok(size)) = (geometry::monitor_of(at, &monitors), window.outer_size()) else { return };
    let avoid = overlay.is_visible().unwrap_or(false).then_some(at);
    place(window, geometry::centred_beside(size.width, size.height, avoid, monitor));
}

/// Opens the window, or brings it to the front if it is already open.
pub fn open_app_window(app: &AppHandle, spec: AppWindowSpec) {
    if let Some(w) = app.get_webview_window(spec.label) {
        let _ = w.unminimize();
        let _ = w.show();
        // Windows refuses a plain focus change from the tray or the overlay;
        // a brief topmost brings the window up without stealing focus for good.
        let _ = w.set_always_on_top(true);
        let _ = w.set_always_on_top(false);
        let _ = w.set_focus();
        return;
    }
    let (protected, theme) = {
        let state = app.state::<AppState>();
        let s = lock(&state.settings);
        (s.capture_protection, s.theme)
    };
    // Building a webview from a sync command or event handler deadlocks on Windows
    // (WebView2), so build it off the calling thread.
    let app = app.clone();
    std::thread::spawn(move || {
        let built = tauri::WebviewWindowBuilder::new(
            &app,
            spec.label,
            tauri::WebviewUrl::App(format!("index.html?view={}", spec.view).into()),
        )
        .title(crate::i18n::t(spec.title_key))
        // Never native chrome: the page draws its own title bar (WindowTitleBar.svelte).
        .decorations(false)
        .shadow(true)
        .skip_taskbar(true)
        .visible(false)
        .inner_size(spec.size.0, spec.size.1)
        .min_inner_size(spec.min_size.0, spec.min_size.1)
        .center()
        .content_protected(protected)
        .build();
        let window = match built {
            Ok(w) => w,
            Err(e) => return warn(&app, crate::i18n::tf("overlay.err_open_settings", &[("e", &e)])),
        };
        let _ = window.set_theme(native_theme(theme));
        place_beside_overlay(&app, &window);
        // Recording hotkeys may have suspended them; never leave them off.
        let handle = app.clone();
        window.on_window_event(move |event| {
            if matches!(event, tauri::WindowEvent::Destroyed) {
                crate::audio_test::stop(&handle);
                crate::practice::close(&handle);
                let map = lock(&handle.state::<AppState>().settings).hotkeys.clone();
                for w in hotkeys::register_all(&handle, &map) {
                    warn(&handle, w);
                }
            }
        });
        // Out of Alt+Tab like the overlay; subclassing must run on the window's (main) thread.
        let shown = window.clone();
        let _ = window.run_on_main_thread(move || {
            #[cfg(windows)]
            if let Ok(hwnd) = shown.hwnd()
                && let Err(e) = crate::win32::install_tool_window_guard(hwnd)
            {
                log::warn!("{} window style: {e}", shown.label());
            }
            let _ = shown.show();
            let _ = shown.set_focus();
        });
    });
}

pub const ONBOARDING_LABEL: &str = "onboarding";

/// Opens (or focuses) the first-run setup wizard.
pub fn open_onboarding_window(app: &AppHandle) {
    open_app_window(
        app,
        AppWindowSpec {
            label: ONBOARDING_LABEL,
            view: "onboarding".into(),
            title_key: "window.onboarding_title",
            size: (640.0, 640.0),
            min_size: (560.0, 520.0),
        },
    );
}

#[tauri::command]
pub fn open_onboarding(app: AppHandle) {
    open_onboarding_window(&app);
}

/// The wizard was finished or skipped: don't show it at startup again.
#[tauri::command]
pub fn finish_onboarding(app: AppHandle) {
    lock(&app.state::<AppState>().settings).onboarded = true;
    persist(&app);
    crate::audio_test::stop(&app);
    if let Some(w) = app.get_webview_window(ONBOARDING_LABEL) {
        let _ = w.close();
    }
    open_main_window(&app, None, None);
}

/// Asks an open main window to switch to a section.
pub const EVT_SECTION: &str = "main://section";

/// What an open main window should show.
#[derive(Debug, Clone, Serialize)]
struct SectionEvent<'a> {
    section: &'a str,
    /// The conversation to open in "History".
    session: Option<&'a str>,
}

/// Opens (or focuses) the main window, on `section` (and a saved conversation) if given.
pub fn open_main_window(app: &AppHandle, section: Option<&str>, session: Option<&str>) {
    if let Some(section) = section {
        let _ = app.emit_to(SETTINGS_LABEL, EVT_SECTION, SectionEvent { section, session });
    }
    open_app_window(
        app,
        AppWindowSpec {
            label: SETTINGS_LABEL,
            view: format!(
                "settings{}{}",
                section.map(|s| format!("&section={s}")).unwrap_or_default(),
                session.map(|s| format!("&session={s}")).unwrap_or_default()
            ),
            title_key: "window.main_title",
            size: (980.0, 720.0),
            min_size: (780.0, 520.0),
        },
    );
}

pub fn close_main_window(app: &AppHandle) {
    if let Some(w) = app.get_webview_window(SETTINGS_LABEL) {
        let _ = w.close();
    }
}

/// Shows the overlay if it is hidden.
pub fn show(app: &AppHandle) {
    if let Some(window) = overlay_window(app)
        && !window.is_visible().unwrap_or(false)
    {
        toggle_visibility(app);
    }
}

/// The app was launched again: the overlay during a call, the main window otherwise.
pub fn relaunched(app: &AppHandle) {
    if crate::call::is_active(app) {
        show(app);
    } else {
        open_main_window(app, Some("home"), None);
    }
}

/// Hides the overlay (the call, if any, goes on).
pub fn hide(app: &AppHandle) {
    if let Some(w) = overlay_window(app)
        && let Err(e) = w.hide()
    {
        log::warn!("overlay hide: {e}");
    }
}

/// The overlay's show/hide during a call; with no call there is nothing to show, so the main
/// window comes up instead.
pub fn toggle_or_open(app: &AppHandle) {
    if crate::call::is_active(app) {
        toggle_visibility(app);
    } else {
        open_main_window(app, Some("home"), None);
    }
}

#[tauri::command]
pub fn show_overlay(app: AppHandle) {
    show(&app);
}

pub fn apply_click_through(app: &AppHandle, enabled: bool) -> Result<(), String> {
    let window = overlay_window(app).ok_or("overlay window missing")?;
    window
        .set_ignore_cursor_events(enabled)
        .map_err(|e| crate::i18n::tf("overlay.err_click_through", &[("e", &e)]))?;
    *lock(&app.state::<AppState>().click_through) = enabled;
    emit_state(app);
    Ok(())
}

pub fn apply_opacity(app: &AppHandle, opacity: f64) {
    lock(&app.state::<AppState>().settings).opacity = opacity;
    emit_state(app);
    persist(app);
}

pub fn apply_capture_protection(app: &AppHandle, enabled: bool) -> Result<(), String> {
    let window = overlay_window(app).ok_or("overlay window missing")?;
    window
        .set_content_protected(enabled)
        .map_err(|e| crate::i18n::tf("overlay.err_capture_protection", &[("e", &e)]))?;
    for (label, w) in app.webview_windows() {
        if label != OVERLAY_LABEL {
            let _ = w.set_content_protected(enabled);
        }
    }
    lock(&app.state::<AppState>().settings).capture_protection = enabled;
    emit_state(app);
    persist(app);
    Ok(())
}

/// Dispatches a global hotkey. Actions owned by later stages are forwarded to the UI.
pub fn handle_hotkey(app: &AppHandle, action: HotkeyAction) {
    match action {
        HotkeyAction::ToggleVisibility => toggle_or_open(app),
        HotkeyAction::FinishCall => crate::call::finish(app),
        HotkeyAction::ToggleClickThrough => {
            let current = *lock(&app.state::<AppState>().click_through);
            if let Err(e) = apply_click_through(app, !current) {
                warn(app, e);
            }
        }
        HotkeyAction::OpacityUp | HotkeyAction::OpacityDown => {
            let delta = if action == HotkeyAction::OpacityUp { 1 } else { -1 };
            let current = lock(&app.state::<AppState>().settings).opacity;
            apply_opacity(app, step_opacity(current, delta));
        }
        HotkeyAction::TextBigger => apply_text_scale(app, 1),
        HotkeyAction::TextSmaller => apply_text_scale(app, -1),
        HotkeyAction::MoveLeft => move_overlay(app, -1, 0),
        HotkeyAction::MoveRight => move_overlay(app, 1, 0),
        HotkeyAction::MoveUp => move_overlay(app, 0, -1),
        HotkeyAction::MoveDown => move_overlay(app, 0, 1),
        HotkeyAction::SnapCorner => snap_overlay(app),
        HotkeyAction::CameraLine => toggle_camera_line(app.clone()),
        HotkeyAction::OpenMain => open_main_window(app, None, None),
        HotkeyAction::TogglePause if crate::call::is_active(app) => crate::session::toggle(app),
        // With no call, «Слухати» starts one without a card.
        HotkeyAction::TogglePause => {
            let app = app.clone();
            tauri::async_runtime::spawn(async move {
                if let Err(e) = crate::interviews::start_interview(app.clone(), None, true).await {
                    warn(&app, e);
                }
            });
        }
        HotkeyAction::ClearSession => crate::session::clear(app),
        HotkeyAction::StopGeneration => crate::answer::stop(app),
        HotkeyAction::Screenshot => {
            let mode = lock(&app.state::<AppState>().settings).screenshot.default_mode;
            crate::screenshot::take(app, mode);
        }
        HotkeyAction::ScreenshotRegion => crate::screenshot::take(app, crate::screenshot::CaptureMode::Region),
        HotkeyAction::NextPreset => crate::answer::cycle_preset(app, 1),
        HotkeyAction::PrevPreset => crate::answer::cycle_preset(app, -1),
        other => {
            if let Err(e) = app.emit(EVT_HOTKEY, other) {
                log::error!("failed to forward hotkey {other:?}: {e}");
            }
        }
    }
}

// ---- Tauri commands -------------------------------------------------------------------------

#[tauri::command]
pub fn get_overlay_state(state: State<'_, AppState>) -> OverlayState {
    state.snapshot()
}

#[tauri::command]
pub fn take_pending_warnings(state: State<'_, AppState>) -> Vec<String> {
    std::mem::take(&mut *lock(&state.pending_warnings))
}

#[tauri::command]
pub fn set_opacity(app: AppHandle, value: f64) {
    apply_opacity(&app, clamp_opacity(value));
}

/// `delta_steps` in tenths (+1 bigger, -1 smaller); 0 just re-applies the current scale.
#[tauri::command]
pub fn step_text_scale(app: AppHandle, delta_steps: i32) {
    apply_text_scale(&app, delta_steps);
}

pub fn apply_text_scale(app: &AppHandle, delta_steps: i32) {
    {
        let state = app.state::<AppState>();
        let mut s = lock(&state.settings);
        s.text_scale = crate::settings::step_text_scale(s.text_scale, delta_steps);
    }
    emit_state(app);
    persist(app);
}

#[tauri::command]
pub fn step_answer_scale(app: AppHandle, delta_steps: i32) {
    {
        let state = app.state::<AppState>();
        let mut s = lock(&state.settings);
        s.answer_scale = crate::settings::step_answer_scale(s.answer_scale, delta_steps);
    }
    emit_state(&app);
    persist(&app);
}

#[tauri::command]
pub fn set_layout(app: AppHandle, layout: crate::settings::LayoutSettings) {
    {
        let state = app.state::<AppState>();
        let mut s = lock(&state.settings);
        s.layout = crate::settings::LayoutSettings {
            transcript_share: crate::settings::clamp_share(layout.transcript_share),
            ..layout
        };
    }
    emit_state(&app);
    persist(&app);
}

#[tauri::command]
pub fn set_click_through(app: AppHandle, enabled: bool) -> Result<(), String> {
    apply_click_through(&app, enabled)
}

#[tauri::command]
pub fn set_capture_protection(app: AppHandle, enabled: bool) -> Result<(), String> {
    apply_capture_protection(&app, enabled)
}

#[tauri::command]
pub fn hide_overlay(app: AppHandle) -> Result<(), String> {
    overlay_window(&app)
        .ok_or("overlay window missing")?
        .hide()
        .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::{MAX_OPACITY, MIN_OPACITY};

    #[test]
    fn every_section_the_windows_ask_for_can_be_opened() {
        // The same names as `openMain` in ipc.ts and the main window's tabs.
        for id in ["general", "hotkeys", "keys", "audio", "models"] {
            let section: MainSection = serde_json::from_value(serde_json::json!(id)).unwrap();
            assert_eq!(section.id(), if id == "keys" { "models" } else { id });
        }
    }

    #[test]
    fn step_opacity_up_from_09_is_1() {
        assert_eq!(step_opacity(0.9, 1), 1.0);
    }

    #[test]
    fn step_opacity_clamps_high() {
        assert_eq!(step_opacity(1.0, 5), 1.0);
    }

    #[test]
    fn step_opacity_clamps_low() {
        assert_eq!(step_opacity(0.1, -3), 0.1);
    }

    #[test]
    fn step_opacity_no_drift() {
        let mut o = 0.1;
        for _ in 0..9 {
            o = step_opacity(o, 1);
        }
        assert_eq!(o, 1.0);
        for _ in 0..9 {
            o = step_opacity(o, -1);
        }
        assert_eq!(o, 0.1);
    }

    #[test]
    fn step_opacity_from_slider_value_snaps_to_grid() {
        // 0.47 from the slider + one step → 0.6 (rounds to 0.5 first).
        assert_eq!(step_opacity(0.47, 1), 0.6);
    }

    #[test]
    fn clamp_opacity_bounds_and_resolution() {
        assert_eq!(clamp_opacity(0.0), MIN_OPACITY);
        assert_eq!(clamp_opacity(7.0), MAX_OPACITY);
        assert_eq!(clamp_opacity(0.456), 0.46);
        assert_eq!(clamp_opacity(f64::NAN), MAX_OPACITY);
    }
}

// ---- app-level settings and lifecycle ---------------------------------------------------------

#[derive(Debug, Clone, Serialize, serde::Deserialize)]
pub struct AppFlags {
    pub show_tray: bool,
    pub save_history: bool,
    pub history_dir: String,
    pub autostart: bool,
    pub open_main_on_start: bool,
    pub remind_mins: u32,
}

#[tauri::command]
pub fn get_app_flags(state: State<'_, AppState>) -> AppFlags {
    let s = lock(&state.settings);
    AppFlags {
        show_tray: s.show_tray,
        save_history: s.save_history,
        history_dir: crate::history::sessions_dir().to_string_lossy().into_owned(),
        autostart: crate::autostart::is_enabled(),
        open_main_on_start: s.open_main_on_start,
        remind_mins: s.remind_mins,
    }
}

#[tauri::command]
pub fn set_remind_mins(app: AppHandle, minutes: u32) {
    lock(&app.state::<AppState>().settings).remind_mins = minutes.min(120);
    persist(&app);
}

#[tauri::command]
pub fn set_show_tray(app: AppHandle, enabled: bool) -> Result<(), String> {
    crate::tray::apply(&app, enabled)?;
    lock(&app.state::<AppState>().settings).show_tray = enabled;
    persist(&app);
    Ok(())
}

#[tauri::command]
pub fn set_save_history(app: AppHandle, enabled: bool) {
    lock(&app.state::<AppState>().settings).save_history = enabled;
    persist(&app);
    // From now on means this conversation too.
    crate::history::record(&app);
}

/// Sections other windows may ask for.
#[derive(Debug, Clone, Copy, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
/// The sections other windows send the user to (see `openMain` in ipc.ts).
pub enum MainSection {
    General,
    Hotkeys,
    Keys,
    Audio,
    Models,
}

impl MainSection {
    fn id(self) -> &'static str {
        match self {
            MainSection::General => "general",
            MainSection::Hotkeys => "hotkeys",
            // Keys sit on the models board, next to the models that need them.
            MainSection::Keys => "models",
            MainSection::Audio => "audio",
            MainSection::Models => "models",
        }
    }
}

#[tauri::command]
pub fn open_main(app: AppHandle, section: Option<MainSection>) {
    open_main_window(&app, section.map(MainSection::id), None);
}

/// What closing the app now would interrupt or lose.
#[derive(Debug, Clone, Copy, Serialize)]
pub struct Unfinished {
    listening: bool,
    unsaved: bool,
}

fn unfinished(app: &AppHandle) -> Option<Unfinished> {
    let u = Unfinished { listening: crate::session::is_listening(app), unsaved: crate::history::unsaved(app) };
    (u.listening || u.unsaved).then_some(u)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Leaving {
    Discard,
    /// Save the conversation first, also with history off.
    Save,
}

/// Closes the app, or returns what the window has to ask about first (`how` is the answer).
#[tauri::command]
pub fn quit_app(app: AppHandle, how: Option<Leaving>) -> Result<Option<Unfinished>, String> {
    match how {
        None => {
            if let Some(u) = unfinished(&app) {
                return Ok(Some(u));
            }
        }
        Some(Leaving::Save) => {
            crate::history::keep(&app)?;
        }
        Some(Leaving::Discard) => {}
    }
    quit(&app);
    Ok(None)
}

/// The same from where nothing can be asked (tray, Alt+F4): the overlay asks.
pub fn ask_quit(app: &AppHandle) {
    match unfinished(app) {
        // The question goes where the user is: the overlay during a call, else the main window.
        Some(u) if crate::call::is_active(app) => {
            show(app);
            let _ = app.emit_to(OVERLAY_LABEL, EVT_ASK_QUIT, u);
        }
        Some(u) => {
            open_main_window(app, None, None);
            let _ = app.emit_to(SETTINGS_LABEL, EVT_ASK_QUIT, u);
        }
        None => quit(app),
    }
}

/// Exits the whole process (not hide/minimise): stops listening and the current answer first.
pub fn quit(app: &AppHandle) {
    crate::session::stop(app);
    crate::answer::stop(app);
    app.exit(0);
}

#[tauri::command]
pub fn get_hotkeys(state: State<'_, AppState>) -> crate::settings::HotkeyMap {
    lock(&state.settings).hotkeys.clone()
}

#[tauri::command]
pub fn default_hotkeys() -> crate::settings::HotkeyMap {
    crate::settings::HotkeyMap::default()
}

/// Saves and re-registers hotkeys; returns warnings (invalid, duplicate or taken combos).
#[tauri::command]
pub fn set_hotkeys(app: AppHandle, hotkeys: crate::settings::HotkeyMap) -> Vec<String> {
    let warnings = hotkeys::register_all(&app, &hotkeys);
    lock(&app.state::<AppState>().settings).hotkeys = hotkeys.clone();
    persist(&app);
    let _ = app.emit(EVT_HOTKEYS, hotkeys);
    warnings
}

/// Suspends global hotkeys while the settings window records a new combination
/// (otherwise a combination already in use would fire instead of being recorded).
#[tauri::command]
pub fn suspend_hotkeys(app: AppHandle, suspended: bool) -> Vec<String> {
    use tauri_plugin_global_shortcut::GlobalShortcutExt;
    if suspended {
        if let Err(e) = app.global_shortcut().unregister_all() {
            return vec![crate::i18n::tf("hotkeys.err_suspend", &[("e", &e)])];
        }
        return Vec::new();
    }
    let map = lock(&app.state::<AppState>().settings).hotkeys.clone();
    hotkeys::register_all(&app, &map)
}

pub const EVT_THEME: &str = "theme://changed";
pub const EVT_HOTKEYS: &str = "hotkeys://changed";

fn native_theme(mode: crate::settings::ThemeMode) -> Option<tauri::Theme> {
    match mode {
        crate::settings::ThemeMode::System => None,
        crate::settings::ThemeMode::Light => Some(tauri::Theme::Light),
        crate::settings::ThemeMode::Dark => Some(tauri::Theme::Dark),
    }
}

/// Applies the theme to native window chrome (settings title bar, WebView colour scheme).
pub fn apply_theme(app: &AppHandle, mode: crate::settings::ThemeMode) {
    for (_, w) in app.webview_windows() {
        let _ = w.set_theme(native_theme(mode));
    }
}

#[tauri::command]
pub fn get_theme(state: State<'_, AppState>) -> crate::settings::ThemeMode {
    lock(&state.settings).theme
}

#[tauri::command]
pub fn set_theme(app: AppHandle, mode: crate::settings::ThemeMode) {
    lock(&app.state::<AppState>().settings).theme = mode;
    persist(&app);
    apply_theme(&app, mode);
    let _ = app.emit(EVT_THEME, mode);
}

pub const EVT_LANGUAGE: &str = "language://changed";

#[derive(Debug, Clone, Serialize)]
pub struct LanguageOption {
    pub code: &'static str,
    pub name: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct LanguageInfo {
    /// "system" or a language code.
    pub choice: String,
    /// The language in effect.
    pub resolved: &'static str,
    pub available: Vec<LanguageOption>,
}

fn language_info(choice: Option<&str>) -> LanguageInfo {
    LanguageInfo {
        choice: choice.and_then(crate::i18n::supported).unwrap_or("system").to_string(),
        resolved: crate::i18n::current(),
        available: crate::i18n::languages()
            .into_iter()
            .map(|(code, name)| LanguageOption { code, name })
            .collect(),
    }
}

#[tauri::command]
pub fn get_language(state: State<'_, AppState>) -> LanguageInfo {
    language_info(lock(&state.settings).language.as_deref())
}

/// `choice`: "system" or a bundled language code. Applies to every window, the tray and new text.
#[tauri::command]
pub fn set_language(app: AppHandle, choice: String) -> LanguageInfo {
    let saved = crate::i18n::supported(&choice).map(str::to_owned);
    if saved.is_none() && choice != "system" {
        // Not a language of this app: change nothing.
        let current = lock(&app.state::<AppState>().settings).language.clone();
        return language_info(current.as_deref());
    }
    let resolved = crate::i18n::resolve(saved.as_deref(), &crate::i18n::system_locale());
    crate::i18n::set_current(resolved);
    let show_tray = {
        let state = app.state::<AppState>();
        let mut s = lock(&state.settings);
        s.language = saved.clone();
        s.show_tray
    };
    persist(&app);
    if show_tray {
        crate::tray::rebuild(&app);
    }
    if let Some(w) = app.get_webview_window(SETTINGS_LABEL) {
        let _ = w.set_title(&crate::i18n::t("window.main_title"));
    }
    crate::answer::relocalize_presets(&app);
    let _ = app.emit(EVT_LANGUAGE, resolved);
    language_info(saved.as_deref())
}
