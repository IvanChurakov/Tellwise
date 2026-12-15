//! Screenshots for Claude: capture (monitor / active window / region), shrinking and the shots
//! waiting to be sent together. Nothing is written to disk.

use base64::{Engine as _, engine::general_purpose::STANDARD as B64};
use image::{DynamicImage, RgbaImage, imageops::FilterType};
use serde::{Deserialize, Serialize};

/// Longest side sent to Claude (larger images are downscaled by the API anyway).
pub const MAX_SIDE: u32 = 1568;
pub const THUMB_SIDE: u32 = 320;
pub const JPEG_QUALITY: u8 = 85;
/// Shots sent with one question.
pub const MAX_SHOTS: usize = 5;
/// Selections smaller than this (physical px) are treated as a cancelled click.
pub const MIN_SELECTION: u32 = 8;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CaptureMode {
    #[default]
    Monitor,
    Window,
    Region,
}

/// An image ready for the Messages API.
#[derive(Debug, Clone, PartialEq)]
pub struct PreparedImage {
    pub jpeg_base64: String,
    pub width: u32,
    pub height: u32,
}

/// Size that fits within `max` on the longest side, keeping the aspect ratio; never upscales.
pub fn fit_within(width: u32, height: u32, max: u32) -> (u32, u32) {
    let longest = width.max(height);
    if longest <= max {
        return (width, height);
    }
    let scale = |v: u32| ((u64::from(v) * u64::from(max) + u64::from(longest) / 2) / u64::from(longest)).max(1) as u32;
    if width >= height { (max, scale(height)) } else { (scale(width), max) }
}

fn shrink(image: &RgbaImage, max: u32) -> DynamicImage {
    let (w, h) = fit_within(image.width(), image.height(), max);
    let img = DynamicImage::ImageRgba8(image.clone());
    if (w, h) == image.dimensions() { img } else { img.resize_exact(w, h, FilterType::Triangle) }
}

fn encode_jpeg(image: &DynamicImage, quality: u8) -> Result<Vec<u8>, String> {
    let mut buf = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut buf, quality)
        .encode_image(&image.to_rgb8())
        .map_err(|e| crate::i18n::tf("shot.err_compress", &[("e", &e)]))?;
    Ok(buf)
}

pub fn prepare(image: &RgbaImage) -> Result<PreparedImage, String> {
    let small = shrink(image, MAX_SIDE);
    let jpeg = encode_jpeg(&small, JPEG_QUALITY)?;
    Ok(PreparedImage { jpeg_base64: B64.encode(jpeg), width: small.width(), height: small.height() })
}

/// Small JPEG preview as a `data:` URL for the overlay.
pub fn thumbnail_data_url(image: &RgbaImage) -> Result<String, String> {
    let jpeg = encode_jpeg(&shrink(image, THUMB_SIDE), 70)?;
    Ok(format!("data:image/jpeg;base64,{}", B64.encode(jpeg)))
}

/// A rectangle the user dragged in the region window, in CSS pixels of that window.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
pub struct Selection {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PixelRect {
    pub x: u32,
    pub y: u32,
    pub w: u32,
    pub h: u32,
}

/// Converts a CSS-pixel selection (any drag direction) into a physical-pixel rectangle inside
/// an image of `image_w`×`image_h`. `None` if it is too small after clamping.
pub fn selection_to_pixels(sel: Selection, scale: f64, image_w: u32, image_h: u32) -> Option<PixelRect> {
    let to_px = |v: f64, max: u32| (v * scale).round().clamp(0.0, f64::from(max)) as u32;
    let (x0, x1) = (sel.x.min(sel.x + sel.w), sel.x.max(sel.x + sel.w));
    let (y0, y1) = (sel.y.min(sel.y + sel.h), sel.y.max(sel.y + sel.h));
    let (px0, px1) = (to_px(x0, image_w), to_px(x1, image_w));
    let (py0, py1) = (to_px(y0, image_h), to_px(y1, image_h));
    let (w, h) = (px1 - px0, py1 - py0);
    (w >= MIN_SELECTION && h >= MIN_SELECTION).then_some(PixelRect { x: px0, y: py0, w, h })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn img(w: u32, h: u32) -> RgbaImage {
        RgbaImage::from_fn(w, h, |x, y| image::Rgba([(x % 256) as u8, (y % 256) as u8, 128, 255]))
    }

    #[test]
    fn fit_keeps_aspect_and_never_upscales() {
        assert_eq!(fit_within(2560, 1440, 1568), (1568, 882));
        assert_eq!(fit_within(1440, 2560, 1568), (882, 1568));
        assert_eq!(fit_within(800, 600, 1568), (800, 600));
        assert_eq!(fit_within(5120, 1440, 1568), (1568, 441));
        assert_eq!(fit_within(1, 4000, 1568), (1, 1568));
    }

    #[test]
    fn prepare_shrinks_and_encodes_jpeg() {
        let p = prepare(&img(2560, 1440)).unwrap();
        assert_eq!((p.width, p.height), (1568, 882));
        let bytes = B64.decode(&p.jpeg_base64).unwrap();
        assert_eq!(&bytes[..3], &[0xFF, 0xD8, 0xFF], "JPEG magic");
        assert!(bytes.len() < 5 * 1024 * 1024, "well under the API image limit");
    }

    #[test]
    fn prepare_keeps_small_images() {
        let p = prepare(&img(640, 480)).unwrap();
        assert_eq!((p.width, p.height), (640, 480));
    }

    #[test]
    fn thumbnail_is_small_jpeg_data_url() {
        let url = thumbnail_data_url(&img(1920, 1080)).unwrap();
        assert!(url.starts_with("data:image/jpeg;base64,"));
        let bytes = B64.decode(&url["data:image/jpeg;base64,".len()..]).unwrap();
        let decoded = image::load_from_memory(&bytes).unwrap();
        assert_eq!((decoded.width(), decoded.height()), (320, 180));
    }

    #[test]
    fn selection_scales_to_physical_pixels() {
        let sel = Selection { x: 100.0, y: 50.0, w: 200.0, h: 100.0 };
        assert_eq!(selection_to_pixels(sel, 1.5, 3840, 2160), Some(PixelRect { x: 150, y: 75, w: 300, h: 150 }));
        assert_eq!(selection_to_pixels(sel, 1.0, 1920, 1080), Some(PixelRect { x: 100, y: 50, w: 200, h: 100 }));
    }

    #[test]
    fn backwards_drag_is_normalised() {
        let sel = Selection { x: 300.0, y: 150.0, w: -200.0, h: -100.0 };
        assert_eq!(selection_to_pixels(sel, 1.0, 1920, 1080), Some(PixelRect { x: 100, y: 50, w: 200, h: 100 }));
    }

    #[test]
    fn selection_is_clamped_to_the_image() {
        let sel = Selection { x: -50.0, y: 1000.0, w: 400.0, h: 500.0 };
        assert_eq!(selection_to_pixels(sel, 1.0, 1920, 1080), Some(PixelRect { x: 0, y: 1000, w: 350, h: 80 }));
    }

    #[test]
    fn tiny_or_outside_selection_is_none() {
        assert_eq!(selection_to_pixels(Selection { x: 10.0, y: 10.0, w: 3.0, h: 50.0 }, 1.0, 1920, 1080), None);
        assert_eq!(selection_to_pixels(Selection { x: 5000.0, y: 10.0, w: 100.0, h: 100.0 }, 1.0, 1920, 1080), None);
    }
}

// ---- capture and the pending shot ----------------------------------------------------------

use std::sync::Mutex;

use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindowBuilder};

use crate::overlay::{AppState, OVERLAY_LABEL, warn};

pub const EVT_PENDING: &str = "screenshot://pending";
pub const REGION_LABEL: &str = "region";
/// Time for the compositor to drop the hidden overlay before capturing.
const HIDE_SETTLE: std::time::Duration = std::time::Duration::from_millis(150);

/// What the overlay shows for a pending shot.
#[derive(Debug, Clone, Serialize)]
pub struct PendingView {
    pub id: u64,
    pub thumbnail: String,
    pub width: u32,
    pub height: u32,
}

struct RegionSession {
    frozen: RgbaImage,
}

#[derive(Default)]
pub struct ScreenshotManager {
    pending: Mutex<Vec<(PreparedImage, PendingView)>>,
    region: Mutex<Option<RegionSession>>,
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|p| p.into_inner())
}

fn manager(app: &AppHandle) -> tauri::State<'_, ScreenshotManager> {
    app.state::<ScreenshotManager>()
}

fn cursor_position() -> (i32, i32) {
    let mut p = windows::Win32::Foundation::POINT::default();
    // SAFETY: plain out-parameter call.
    let _ = unsafe { windows::Win32::UI::WindowsAndMessaging::GetCursorPos(&mut p) };
    (p.x, p.y)
}

/// Runs `capture` with the overlay out of the picture. With capture protection on, the OS
/// already excludes it; otherwise it is hidden for the moment of capture.
fn without_overlay<T>(app: &AppHandle, capture: impl FnOnce() -> T) -> T {
    let protected = lock(&app.state::<AppState>().settings).capture_protection;
    let overlay = app.get_webview_window(OVERLAY_LABEL);
    let hide = !protected && overlay.as_ref().is_some_and(|w| w.is_visible().unwrap_or(false));
    if hide && let Some(w) = &overlay {
        let _ = w.hide();
        std::thread::sleep(HIDE_SETTLE);
    }
    let out = capture();
    if hide && let Some(w) = &overlay {
        let _ = w.show();
    }
    out
}

fn monitor_under_cursor() -> Result<xcap::Monitor, String> {
    let (x, y) = cursor_position();
    xcap::Monitor::from_point(x, y)
        .or_else(|_| {
            xcap::Monitor::all().and_then(|all| {
                let primary = all.iter().position(|m| m.is_primary().unwrap_or(false)).unwrap_or(0);
                all.into_iter().nth(primary).ok_or(xcap::XCapError::new("no monitors"))
            })
        })
        .map_err(|e| crate::i18n::tf("shot.err_monitor", &[("e", &e)]))
}

fn capture_monitor() -> Result<RgbaImage, String> {
    monitor_under_cursor()?.capture_image().map_err(|e| crate::i18n::tf("shot.err_capture", &[("e", &e)]))
}

/// The foreground window, unless it is ours; then the monitor under the cursor.
fn capture_active_window() -> Result<RgbaImage, String> {
    let own_pid = std::process::id();
    let focused = xcap::Window::all().ok().and_then(|all| {
        all.into_iter().find(|w| {
            w.is_focused().unwrap_or(false)
                && w.pid().map(|p| p != own_pid).unwrap_or(false)
                && !w.is_minimized().unwrap_or(true)
        })
    });
    match focused {
        Some(w) => w.capture_image().map_err(|e| crate::i18n::tf("shot.err_window", &[("e", &e)])),
        None => capture_monitor(),
    }
}

fn views(app: &AppHandle) -> Vec<PendingView> {
    lock(&manager(app).pending).iter().map(|(_, v)| v.clone()).collect()
}

fn emit_pending(app: &AppHandle) {
    let _ = app.emit(EVT_PENDING, views(app));
}

/// Refuses before anything is captured: one shot too many would be taken for nothing.
fn check_room(app: &AppHandle) -> Result<(), String> {
    if lock(&manager(app).pending).len() >= MAX_SHOTS {
        return Err(crate::i18n::tf("shot.err_too_many", &[("max", &MAX_SHOTS)]));
    }
    Ok(())
}

fn add_pending(app: &AppHandle, image: &RgbaImage) -> Result<(), String> {
    static IDS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    let prepared = prepare(image)?;
    let id = IDS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let view = PendingView { id, thumbnail: thumbnail_data_url(image)?, width: prepared.width, height: prepared.height };
    check_room(app)?;
    lock(&manager(app).pending).push((prepared, view));
    emit_pending(app);
    // Make sure the user sees the thumbnail.
    if let Some(w) = app.get_webview_window(OVERLAY_LABEL)
        && !w.is_visible().unwrap_or(true)
    {
        let _ = w.show();
    }
    Ok(())
}

/// Hotkey/command entry point; capture runs off the UI thread.
pub fn take(app: &AppHandle, mode: CaptureMode) {
    let app = app.clone();
    std::thread::spawn(move || {
        let result = check_room(&app).and_then(|()| match mode {
            CaptureMode::Monitor => without_overlay(&app, capture_monitor).and_then(|img| add_pending(&app, &img)),
            CaptureMode::Window => without_overlay(&app, capture_active_window).and_then(|img| add_pending(&app, &img)),
            CaptureMode::Region => start_region(&app),
        });
        if let Err(e) = result {
            warn(&app, e);
        }
    });
}

fn start_region(app: &AppHandle) -> Result<(), String> {
    if lock(&manager(app).region).is_some() || app.get_webview_window(REGION_LABEL).is_some() {
        return Ok(()); // A selection is already in progress.
    }
    let monitor = monitor_under_cursor()?;
    let frozen = without_overlay(app, || monitor.capture_image())
        .map_err(|e| crate::i18n::tf("shot.err_capture", &[("e", &e)]))?;
    let scale = f64::from(monitor.scale_factor().unwrap_or(1.0));
    let (x, y) = (monitor.x().unwrap_or(0), monitor.y().unwrap_or(0));
    let (w, h) = (monitor.width().unwrap_or(frozen.width()), monitor.height().unwrap_or(frozen.height()));
    *lock(&manager(app).region) = Some(RegionSession { frozen });

    let protected = lock(&app.state::<AppState>().settings).capture_protection;
    let built = WebviewWindowBuilder::new(app, REGION_LABEL, WebviewUrl::App("index.html?view=region".into()))
        .title(crate::i18n::t("window.region_title"))
        .position(f64::from(x) / scale, f64::from(y) / scale)
        .inner_size(f64::from(w) / scale, f64::from(h) / scale)
        .decorations(false)
        .resizable(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .shadow(false)
        .focused(true)
        .visible(false)
        .content_protected(protected)
        .build();
    let window = match built {
        Ok(w) => w,
        Err(e) => {
            *lock(&manager(app).region) = None;
            return Err(crate::i18n::tf("shot.err_region_open", &[("e", &e)]));
        }
    };
    // Keep the transient selection window out of Alt+Tab, like the overlay. Window
    // subclassing only works on the thread that owns the window, i.e. the main thread.
    let shown = window.clone();
    let queued = window.run_on_main_thread(move || {
        #[cfg(windows)]
        if let Ok(hwnd) = shown.hwnd()
            && let Err(e) = crate::win32::install_tool_window_guard(hwnd)
        {
            log::warn!("region window style: {e}");
        }
        let _ = shown.show();
        let _ = shown.set_focus();
    });
    if let Err(e) = queued {
        log::warn!("region window: {e}");
        let _ = window.show();
        let _ = window.set_focus();
    }
    Ok(())
}

fn close_region(app: &AppHandle) {
    if let Some(w) = app.get_webview_window(REGION_LABEL) {
        let _ = w.close();
    }
}

/// Takes the pending shots (for sending), oldest first.
pub fn take_pending(app: &AppHandle) -> Vec<PreparedImage> {
    let taken = std::mem::take(&mut *lock(&manager(app).pending));
    if !taken.is_empty() {
        emit_pending(app);
    }
    taken.into_iter().map(|(img, _)| img).collect()
}

pub fn has_pending(app: &AppHandle) -> bool {
    !lock(&manager(app).pending).is_empty()
}

// ---- Tauri commands -------------------------------------------------------------------------

#[tauri::command]
pub fn take_screenshot(app: AppHandle, mode: Option<CaptureMode>) {
    let mode = mode.unwrap_or_else(|| lock(&app.state::<AppState>().settings).screenshot.default_mode);
    take(&app, mode);
}

/// The frozen monitor image for the region window, as a JPEG data URL.
#[tauri::command]
pub fn region_background(state: tauri::State<'_, ScreenshotManager>) -> Result<String, String> {
    let region = lock(&state.region);
    let frozen = &region.as_ref().ok_or_else(|| crate::i18n::t("shot.err_no_region"))?.frozen;
    let mut buf = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut buf, 90)
        .encode_image(&DynamicImage::ImageRgba8(frozen.clone()).to_rgb8())
        .map_err(|e| e.to_string())?;
    Ok(format!("data:image/jpeg;base64,{}", B64.encode(buf)))
}

/// Ends region selection; `None` cancels.
#[tauri::command]
pub fn finish_region(app: AppHandle, selection: Option<Selection>) -> Result<(), String> {
    let scale = app.get_webview_window(REGION_LABEL).and_then(|w| w.scale_factor().ok()).unwrap_or(1.0);
    close_region(&app);
    let Some(session) = lock(&manager(&app).region).take() else { return Ok(()) };
    let Some(sel) = selection else { return Ok(()) };
    let Some(rect) = selection_to_pixels(sel, scale, session.frozen.width(), session.frozen.height()) else {
        return Ok(()); // Too small: treated as a cancelled click.
    };
    let cropped = image::imageops::crop_imm(&session.frozen, rect.x, rect.y, rect.w, rect.h).to_image();
    add_pending(&app, &cropped)
}

#[tauri::command]
pub fn get_pending_screenshots(app: AppHandle) -> Vec<PendingView> {
    views(&app)
}

/// Removes one shot, or all of them.
#[tauri::command]
pub fn discard_screenshot(app: AppHandle, id: Option<u64>) {
    lock(&manager(&app).pending).retain(|(_, v)| id.is_some_and(|id| v.id != id));
    emit_pending(&app);
}

/// Whether screenshots are answered as a coding task (approach, code, complexity).
#[tauri::command]
pub fn get_screenshot_code(state: tauri::State<'_, AppState>) -> bool {
    lock(&state.settings).screenshot.code
}

#[tauri::command]
pub fn set_screenshot_code(app: AppHandle, code: bool) {
    lock(&app.state::<AppState>().settings).screenshot.code = code;
    crate::overlay::persist(&app);
}

#[tauri::command]
pub fn get_screenshot_mode(state: tauri::State<'_, AppState>) -> CaptureMode {
    lock(&state.settings).screenshot.default_mode
}

#[tauri::command]
pub fn set_screenshot_mode(app: AppHandle, mode: CaptureMode) {
    lock(&app.state::<AppState>().settings).screenshot.default_mode = mode;
    crate::overlay::persist(&app);
}
