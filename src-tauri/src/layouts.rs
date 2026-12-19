//! Which hotkeys type a character on the keyboard layouts installed in Windows.
//!
//! On many layouts Ctrl+Alt is the same as AltGr, which types characters (€, @, [, ß, ą, ґ…).
//! A global hotkey on such a combination takes the character away from every app. Only the
//! layouts the user has are read; none is ever loaded.

use std::str::FromStr;

use serde::Serialize;
use tauri_plugin_global_shortcut::{Code, Modifiers, Shortcut};

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Clash {
    /// The layout's language as Windows names it.
    pub layout: String,
    pub typed: String,
}

/// Combinations offered instead of one that types a character, best first. Across 18 common
/// layouts (December 2026) none of them types anything.
pub const SAFE: &[&str] = &[
    "Ctrl+Alt+Shift+B", "Ctrl+Alt+Shift+F", "Ctrl+Alt+Shift+G", "Ctrl+Alt+Shift+K", "Ctrl+Alt+Shift+M",
    "Ctrl+Alt+Shift+R", "Ctrl+Alt+Shift+V", "Ctrl+Alt+Shift+2", "Ctrl+Alt+Shift+3", "Ctrl+Alt+Shift+5",
    "Ctrl+Alt+Shift+6", "Ctrl+Alt+Shift+7", "Ctrl+Alt+Shift+8", "Ctrl+Alt+Shift+9", "Ctrl+Alt+Shift+0",
    "Ctrl+Alt+F9", "Ctrl+Alt+Shift+F9",
];

/// Only Ctrl+Alt without Win is AltGr.
fn altgr(s: &Shortcut) -> bool {
    s.mods.contains(Modifiers::CONTROL) && s.mods.contains(Modifiers::ALT) && !s.mods.contains(Modifiers::SUPER)
}

/// The Windows key code, for keys that can type something.
fn vk(code: Code) -> Option<u16> {
    use Code::*;
    let letter = |c: Code| -> Option<u16> {
        let name = format!("{c:?}");
        let b = name.strip_prefix("Key")?.as_bytes();
        (b.len() == 1).then(|| u16::from(b[0]))
    };
    let digit = |c: Code| -> Option<u16> {
        let name = format!("{c:?}");
        let b = name.strip_prefix("Digit")?.as_bytes();
        (b.len() == 1).then(|| u16::from(b[0]))
    };
    letter(code).or_else(|| digit(code)).or(match code {
        Equal => Some(0xBB),
        Minus => Some(0xBD),
        BracketLeft => Some(0xDB),
        BracketRight => Some(0xDD),
        Comma => Some(0xBC),
        Period => Some(0xBE),
        Semicolon => Some(0xBA),
        Quote => Some(0xDE),
        Slash => Some(0xBF),
        Backslash => Some(0xDC),
        Backquote => Some(0xC0),
        IntlBackslash => Some(0xE2),
        Space => Some(0x20),
        _ => None,
    })
}

/// What `accel` types on one of the installed layouts, if anything.
pub fn clash(accel: &str) -> Option<Clash> {
    let s = Shortcut::from_str(accel.trim()).ok()?;
    if !altgr(&s) {
        return None;
    }
    let vk = vk(s.key)?;
    os::installed().into_iter().find_map(|layout| {
        let typed = os::typed(layout, vk, s.mods.contains(Modifiers::SHIFT))?;
        Some(Clash { layout: os::name(layout), typed })
    })
}

/// The first safe combination that nothing else uses and that types nothing here.
pub fn instead(used: &[&str]) -> Option<&'static str> {
    pick(used, |a| clash(a).is_none())
}

fn pick(used: &[&str], free_here: impl Fn(&str) -> bool) -> Option<&'static str> {
    let same = |a: &str, b: &str| match (Shortcut::from_str(a), Shortcut::from_str(b)) {
        (Ok(x), Ok(y)) => x.id() == y.id(),
        _ => false,
    };
    SAFE.iter().copied().find(|c| !used.iter().any(|u| same(c, u)) && free_here(c))
}

#[cfg(windows)]
mod os {
    use windows::{
        Win32::{
            Globalization::{GetLocaleInfoEx, LCIDToLocaleName, LOCALE_SLOCALIZEDDISPLAYNAME},
            UI::{
                Input::KeyboardAndMouse::{GetKeyboardLayoutList, HKL, MAPVK_VK_TO_VSC, MapVirtualKeyExW, ToUnicodeEx},
            },
        },
        core::PCWSTR,
    };

    pub fn installed() -> Vec<HKL> {
        unsafe {
            let n = GetKeyboardLayoutList(None);
            let mut list = vec![HKL::default(); usize::try_from(n).unwrap_or(0)];
            let got = GetKeyboardLayoutList(Some(&mut list));
            list.truncate(usize::try_from(got).unwrap_or(0));
            list
        }
    }

    pub fn typed(layout: HKL, vk: u16, shift: bool) -> Option<String> {
        let mut state = [0u8; 256];
        for key in [0x11, 0x12, 0xA2, 0xA5] {
            state[key] = 0x80; // Ctrl, Alt, left Ctrl, right Alt: AltGr.
        }
        if shift {
            state[0x10] = 0x80;
            state[0xA0] = 0x80;
        }
        let mut buf = [0u16; 8];
        unsafe {
            let scan = MapVirtualKeyExW(u32::from(vk), MAPVK_VK_TO_VSC, Some(layout));
            // 4: leave the keyboard state alone (Windows 10 1607 and later).
            let n = ToUnicodeEx(u32::from(vk), scan, &state, &mut buf, 4, Some(layout));
            match n {
                n if n > 0 => {
                    let text = String::from_utf16_lossy(&buf[..usize::try_from(n).unwrap_or(0)]);
                    (!text.trim().is_empty() && text.chars().all(|c| !c.is_control())).then_some(text)
                }
                // A dead key: it waits for the next one and then types an accented letter.
                n if n < 0 => Some(String::from_utf16_lossy(&buf[..1])),
                _ => None,
            }
        }
    }

    pub fn name(layout: HKL) -> String {
        let lang = (layout.0 as usize & 0xFFFF) as u32;
        let mut locale = [0u16; 85];
        let mut name = [0u16; 128];
        unsafe {
            let n = LCIDToLocaleName(lang, Some(&mut locale), 0);
            if n == 0 {
                return format!("{lang:04X}");
            }
            let m = GetLocaleInfoEx(PCWSTR(locale.as_ptr()), LOCALE_SLOCALIZEDDISPLAYNAME, Some(&mut name));
            if m == 0 {
                return String::from_utf16_lossy(&locale[..usize::try_from(n - 1).unwrap_or(0)]);
            }
            String::from_utf16_lossy(&name[..usize::try_from(m - 1).unwrap_or(0)])
        }
    }
}

#[cfg(not(windows))]
mod os {
    pub struct HKL;
    pub fn installed() -> Vec<HKL> {
        Vec::new()
    }
    pub fn typed(_: HKL, _: u16, _: bool) -> Option<String> {
        None
    }
    pub fn name(_: HKL) -> String {
        String::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_map_to_windows_codes() {
        assert_eq!([vk(Code::KeyS), vk(Code::Digit9), vk(Code::Equal), vk(Code::Space)], [Some(0x53), Some(0x39), Some(0xBB), Some(0x20)]);
        assert_eq!([vk(Code::Enter), vk(Code::PageUp), vk(Code::F9)], [None, None, None], "they never type a character");
    }

    #[test]
    fn only_ctrl_alt_is_altgr() {
        let s = |a: &str| Shortcut::from_str(a).unwrap();
        assert!(altgr(&s("Ctrl+Alt+S")) && altgr(&s("Ctrl+Alt+Shift+S")));
        assert!(!altgr(&s("Ctrl+Shift+S")) && !altgr(&s("Alt+Super+S")) && !altgr(&s("Ctrl+Alt+Super+S")));
        assert!(clash("Ctrl+Shift+S").is_none() && clash("Ctrl+Alt+Enter").is_none() && clash("nonsense").is_none());
    }

    #[test]
    fn every_offer_parses_and_the_first_free_one_is_given() {
        for a in SAFE {
            assert!(Shortcut::from_str(a).is_ok(), "{a}");
        }
        assert_eq!(pick(&[], |_| true), Some("Ctrl+Alt+Shift+B"));
        assert_eq!(pick(&["Ctrl+Shift+Alt+B"], |_| true), Some("Ctrl+Alt+Shift+F"), "taken in any order of the keys");
        assert_eq!(pick(&[], |a| a.ends_with('G')), Some("Ctrl+Alt+Shift+G"));
        assert_eq!(pick(&[], |_| false), None);
    }

    /// On this machine; prints what each installed layout types for the old defaults.
    #[test]
    #[ignore]
    fn show_installed() {
        for a in ["Ctrl+Alt+S", "Ctrl+Alt+M", "Ctrl+Alt+=", "Ctrl+Alt+H", "Ctrl+Alt+Shift+F"] {
            println!("{a}: {:?}", clash(a));
        }
    }
}
