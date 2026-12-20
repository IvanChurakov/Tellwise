//! A call: from «Почати» to «Завершити». The overlay is on screen only during one; when it
//! ends the main window comes back with what can still be done with the conversation.

use std::sync::{
    Mutex,
    atomic::{AtomicBool, AtomicU64, Ordering},
};

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};

use crate::{history::SessionCard, interviews::InterviewStore, reminder::Due, transcript::now_ms};

/// The main window: a call ended (payload `CallSummary`).
pub const EVT_ENDED: &str = "call://ended";

#[derive(Default)]
pub struct CallState {
    active: AtomicBool,
    started_ms: AtomicU64,
    last: Mutex<Option<CallSummary>>,
    reminder: Mutex<Option<Due>>,
}

/// What the main window shows about the call that just ended.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct CallSummary {
    pub card: Option<SessionCard>,
    pub started_ms: u64,
    pub ended_ms: u64,
    /// Lines said, both sides.
    pub lines: usize,
    pub usd: f64,
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|p| p.into_inner())
}

fn state(app: &AppHandle) -> tauri::State<'_, CallState> {
    app.state::<CallState>()
}

/// A call is running: the overlay belongs on screen and the main window may be closed.
pub fn is_active(app: &AppHandle) -> bool {
    state(app).active.load(Ordering::SeqCst)
}

/// A call has started (listening is on, the overlay shown).
pub fn begin(app: &AppHandle) {
    let s = state(app);
    s.active.store(true, Ordering::SeqCst);
    s.started_ms.store(now_ms(), Ordering::SeqCst);
    *lock(&s.last) = None;
}

/// A summary is worth showing only if something was said.
fn summary(card: Option<SessionCard>, started_ms: u64, ended_ms: u64, lines: usize, usd: f64) -> Option<CallSummary> {
    (lines > 0).then_some(CallSummary { card, started_ms, ended_ms, lines, usd })
}

/// Ends the running call: listening and the answer stop, the overlay goes, the main window
/// comes back on Home. Does nothing when no call runs.
pub fn finish(app: &AppHandle) {
    let s = state(app);
    if !s.active.swap(false, Ordering::SeqCst) {
        return;
    }
    crate::session::stop(app);
    crate::answer::stop(app);
    crate::overlay::hide(app);
    let card = app.state::<InterviewStore>().active().as_ref().map(SessionCard::from);
    let last = summary(
        card,
        s.started_ms.load(Ordering::SeqCst),
        now_ms(),
        crate::history::current_line_count(app),
        app.state::<crate::cost::CostTracker>().snapshot().usd,
    );
    *lock(&s.last) = last.clone();
    crate::overlay::open_main_window(app, Some("home"), None);
    let _ = app.emit(EVT_ENDED, last);
}

/// A reminder is due: it waits for the main window, which opens unless a call is running.
pub fn remind(app: &AppHandle, due: Due) {
    *lock(&state(app).reminder) = Some(due.clone());
    if !is_active(app) {
        crate::overlay::open_main_window(app, Some("home"), None);
    }
    if let Err(e) = app.emit_to(crate::overlay::SETTINGS_LABEL, crate::reminder::EVT_REMINDER, due) {
        log::warn!("reminder: {e}");
    }
}

#[tauri::command]
pub fn finish_call(app: AppHandle) {
    finish(&app);
}

#[tauri::command]
pub fn get_call(app: AppHandle) -> bool {
    is_active(&app)
}

/// The main window was opened mid-call: back to the call. The overlay comes forward and the
/// main window goes, as when the call started. Does nothing when no call runs.
#[tauri::command]
pub fn return_to_call(app: AppHandle) {
    if !is_active(&app) {
        return;
    }
    crate::overlay::show(&app);
    crate::overlay::close_main_window(&app);
}

#[tauri::command]
pub fn get_last_call(app: AppHandle) -> Option<CallSummary> {
    lock(&state(&app).last).clone()
}

/// The «Розмова завершена» card was closed; the conversation stays in memory.
#[tauri::command]
pub fn dismiss_last_call(app: AppHandle) {
    *lock(&state(&app).last) = None;
}

/// «Не зберігати»: the conversation is cleared and the card goes.
#[tauri::command]
pub fn discard_last_call(app: AppHandle) {
    *lock(&state(&app).last) = None;
    crate::session::clear(&app);
}

#[tauri::command]
pub fn take_reminder(app: AppHandle) -> Option<Due> {
    lock(&state(&app).reminder).take()
}

/// The address to hand to the browser: an https link to a known call service, rebuilt from
/// the parsed URL. Anything else (other hosts, IP addresses, credentials, ports, characters a
/// shell could read specially) is refused.
fn openable(url: &str) -> Option<String> {
    let u = tauri::Url::parse(url).ok()?;
    if u.scheme() != "https" || !u.username().is_empty() || u.password().is_some() || u.port().is_some() {
        return None;
    }
    let host = u.domain()?.to_ascii_lowercase();
    if !crate::ics::CALL_HOSTS.iter().any(|h| host == *h || host.ends_with(&format!(".{h}"))) {
        return None;
    }
    let s = u.as_str().to_owned();
    let plain = !s.chars().any(|c| c.is_whitespace() || c.is_control() || matches!(c, '"' | '\\' | '^' | ',' | '`'));
    (s.len() <= 2048 && plain).then_some(s)
}

/// Opens a card's call link in the default browser (ShellExecute "open", no command line).
#[tauri::command]
pub fn open_call_link(url: String) -> Result<(), String> {
    let url = openable(&url).ok_or_else(|| crate::i18n::t("call.err_link"))?;
    open_in_browser(&url)
}

#[cfg(windows)]
fn open_in_browser(url: &str) -> Result<(), String> {
    use windows::{
        Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL},
        core::{HSTRING, PCWSTR, w},
    };
    // SAFETY: every string is NUL-terminated and outlives the call.
    let done = unsafe { ShellExecuteW(None, w!("open"), &HSTRING::from(url), PCWSTR::null(), PCWSTR::null(), SW_SHOWNORMAL) };
    // Values above 32 mean success.
    if done.0 as isize > 32 { Ok(()) } else { Err(format!("ShellExecute: {}", done.0 as isize)) }
}

#[cfg(not(windows))]
fn open_in_browser(_url: &str) -> Result<(), String> {
    Err("not supported".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_https_links_to_call_services_are_opened() {
        assert_eq!(openable("https://meet.google.com/abc-defg-hij").as_deref(), Some("https://meet.google.com/abc-defg-hij"));
        assert!(openable("https://us02web.zoom.us/j/123?pwd=x").is_some());
        assert!(openable("http://meet.google.com/abc").is_none(), "https only");
        assert!(openable("file:///C:/Windows/system32/calc.exe").is_none());
        assert!(openable("https://evil.com/meet.google.com").is_none(), "the host decides, not the path");
        assert!(openable("https://meet.google.com.evil.com/x").is_none());
        assert!(openable("https://user:pw@meet.google.com/x").is_none());
        assert!(openable("https://meet.google.com:8443/x").is_none());
        assert!(openable("https://1.2.3.4/x").is_none());
        assert!(openable("https://zoom.us/j/1,2").is_none(), "no characters a shell might read");
        let rebuilt = openable("https://meet.google.com/a b\"c").unwrap_or_default();
        assert!(!rebuilt.contains([' ', '"']), "{rebuilt}");
    }

    #[test]
    fn a_call_where_nothing_was_said_leaves_no_card() {
        assert_eq!(summary(None, 1, 2, 0, 0.5), None);
        let s = summary(None, 1_000, 61_000, 3, 0.02).unwrap();
        assert_eq!((s.lines, s.started_ms, s.ended_ms), (3, 1_000, 61_000));
    }
}
