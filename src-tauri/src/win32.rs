//! Thin Win32 glue for overlay behaviour that Tauri does not expose.

use windows::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, WPARAM},
    UI::{
        Shell::{DefSubclassProc, SetWindowSubclass},
        WindowsAndMessaging::{
            GWL_EXSTYLE, GetForegroundWindow, GetWindowLongPtrW, SetForegroundWindow, HWND_TOPMOST, IsWindowVisible, STYLESTRUCT,
            SWP_ASYNCWINDOWPOS, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
            SWP_NOZORDER, SetWindowLongPtrW, SetWindowPos, WM_STYLECHANGING, WS_EX_APPWINDOW,
            WS_EX_TOOLWINDOW,
        },
    },
};

const SUBCLASS_ID: usize = 0x1E1F;

fn tool_window_ex_style(style: u32) -> u32 {
    (style | WS_EX_TOOLWINDOW.0) & !WS_EX_APPWINDOW.0
}

/// Makes the window a tool window (hidden from Alt+Tab and the taskbar) and keeps it that way.
///
/// Tao rewrites `GWL_EXSTYLE` from its own flags whenever window state changes (visibility,
/// click-through, always-on-top), which would drop `WS_EX_TOOLWINDOW`. A window subclass
/// intercepts `WM_STYLECHANGING` and re-applies the bit on every extended-style change.
/// Must be called on the thread that owns the window, before it is first shown.
pub fn install_tool_window_guard(hwnd: HWND) -> windows::core::Result<()> {
    unsafe {
        if !SetWindowSubclass(hwnd, Some(subclass_proc), SUBCLASS_ID, 0).as_bool() {
            return Err(windows::core::Error::from_thread());
        }
        let current = GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32;
        SetWindowLongPtrW(hwnd, GWL_EXSTYLE, tool_window_ex_style(current) as isize);
        SetWindowPos(
            hwnd,
            None,
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
        )?;
    }
    Ok(())
}

unsafe extern "system" fn subclass_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _id: usize,
    _data: usize,
) -> LRESULT {
    if msg == WM_STYLECHANGING && wparam.0 as i32 == GWL_EXSTYLE.0 && lparam.0 != 0 {
        // SAFETY: for WM_STYLECHANGING, lParam points to a writable STYLESTRUCT.
        let style = unsafe { &mut *(lparam.0 as *mut STYLESTRUCT) };
        style.styleNew = tool_window_ex_style(style.styleNew);
    }
    unsafe { DefSubclassProc(hwnd, msg, wparam, lparam) }
}

/// Raw handle of the current foreground window (0 if none).
pub fn foreground_window() -> isize {
    unsafe { GetForegroundWindow().0 as isize }
}

/// Gives focus back to `hwnd_raw`. Allowed because our process is foreground at this point
/// (it just handled the hotkey / showed its window).
pub fn set_foreground(hwnd_raw: isize) {
    if hwnd_raw != 0 {
        unsafe {
            let _ = SetForegroundWindow(HWND(hwnd_raw as *mut core::ffi::c_void));
        }
    }
}

/// Re-applies `HWND_TOPMOST` without activating; some full-screen apps push themselves above
/// other topmost windows. Safe to call from any thread (asynchronous window-pos).
pub fn reassert_topmost(hwnd_raw: isize) {
    let hwnd = HWND(hwnd_raw as *mut core::ffi::c_void);
    unsafe {
        if IsWindowVisible(hwnd).as_bool() {
            let _ = SetWindowPos(
                hwnd,
                Some(HWND_TOPMOST),
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tool_window_style_sets_tool_and_clears_app() {
        let s = tool_window_ex_style(WS_EX_APPWINDOW.0 | 0x8);
        assert_eq!(s & WS_EX_TOOLWINDOW.0, WS_EX_TOOLWINDOW.0);
        assert_eq!(s & WS_EX_APPWINDOW.0, 0);
        assert_eq!(s & 0x8, 0x8);
    }
}
