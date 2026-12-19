//! Interface language. One flat JSON catalog per language in `src/locales/` (shared with the
//! frontend); keys are dotted names, `{name}` marks a parameter. To add a language, add its JSON
//! file and one line to `SOURCES` — tests check it has every key with the same parameters.

use std::{
    collections::HashMap,
    fmt::Display,
    sync::{LazyLock, RwLock},
};

/// Code and catalog of every bundled language; the first is the fallback.
const SOURCES: &[(&str, &str)] = &[
    ("uk", include_str!("../../src/locales/uk.json")),
    ("en", include_str!("../../src/locales/en.json")),
    ("no", include_str!("../../src/locales/no.json")),
    ("it", include_str!("../../src/locales/it.json")),
];

/// Used when the Windows language has no catalog.
pub const DEFAULT_FOREIGN: &str = "en";

type Catalog = HashMap<String, String>;

static CATALOGS: LazyLock<Vec<(&'static str, Catalog)>> = LazyLock::new(|| {
    SOURCES
        .iter()
        .map(|(code, json)| (*code, serde_json::from_str(json).expect("locale catalog is valid JSON")))
        .collect()
});

static CURRENT: RwLock<&'static str> = RwLock::new(SOURCES[0].0);

fn catalog(code: &str) -> Option<&'static Catalog> {
    CATALOGS.iter().find(|(c, _)| *c == code).map(|(_, cat)| cat)
}

/// `(code, native name)` of every bundled language.
pub fn languages() -> Vec<(&'static str, String)> {
    CATALOGS.iter().map(|(code, _)| (*code, t_in(code, "language.native"))).collect()
}

/// The bundled code matching `code` (e.g. "en"), if any. Windows names both written forms of
/// Norwegian on their own ("nb", "nn"); the catalog is one.
pub fn supported(code: &str) -> Option<&'static str> {
    let code = if ["nb", "nn"].iter().any(|c| c.eq_ignore_ascii_case(code)) { "no" } else { code };
    SOURCES.iter().map(|(c, _)| *c).find(|c| c.eq_ignore_ascii_case(code))
}

pub fn current() -> &'static str {
    *CURRENT.read().unwrap_or_else(|p| p.into_inner())
}

pub fn set_current(code: &'static str) {
    *CURRENT.write().unwrap_or_else(|p| p.into_inner()) = code;
}

/// Language for a saved choice (`None` = follow Windows) and the Windows locale name ("uk-UA").
pub fn resolve(choice: Option<&str>, system_locale: &str) -> &'static str {
    if let Some(code) = choice.and_then(supported) {
        return code;
    }
    if choice.is_some_and(|c| c != "system") {
        return SOURCES[0].0; // a saved language that is no longer bundled
    }
    let primary = system_locale.split(['-', '_']).next().unwrap_or_default();
    supported(primary).unwrap_or(DEFAULT_FOREIGN)
}

/// Replaces `{name}` with the matching argument; unknown names are left as they are.
pub fn format_template(template: &str, args: &[(&str, &dyn Display)]) -> String {
    let mut out = String::with_capacity(template.len());
    let mut rest = template;
    while let Some(start) = rest.find('{') {
        out.push_str(&rest[..start]);
        let after = &rest[start + 1..];
        let Some(end) = after.find('}') else {
            out.push_str(&rest[start..]);
            return out;
        };
        let name = &after[..end];
        match args.iter().find(|(n, _)| *n == name) {
            Some((_, value)) => out.push_str(&value.to_string()),
            None => out.push_str(&rest[start..start + end + 2]),
        }
        rest = &after[end + 1..];
    }
    out.push_str(rest);
    out
}

/// Text for `key` in `lang`, falling back to the first language, then to the key itself.
pub fn t_in(lang: &str, key: &str) -> String {
    catalog(lang)
        .and_then(|c| c.get(key))
        .or_else(|| CATALOGS[0].1.get(key))
        .cloned()
        .unwrap_or_else(|| key.to_string())
}

pub fn t(key: &str) -> String {
    t_in(current(), key)
}

pub fn tf(key: &str, args: &[(&str, &dyn Display)]) -> String {
    format_template(&t(key), args)
}

#[cfg(test)]
pub fn tf_in(lang: &str, key: &str, args: &[(&str, &dyn Display)]) -> String {
    format_template(&t_in(lang, key), args)
}

/// Windows display (UI) language as a locale name, e.g. "uk-UA" (empty if unavailable).
#[cfg(windows)]
pub fn system_locale() -> String {
    use windows::Win32::Globalization::{GetUserDefaultUILanguage, LCIDToLocaleName};
    // SAFETY: plain value query.
    let langid = unsafe { GetUserDefaultUILanguage() };
    let mut buf = [0u16; 85];
    // SAFETY: the buffer is LOCALE_NAME_MAX_LENGTH (85) wide characters long.
    let len = unsafe { LCIDToLocaleName(u32::from(langid), Some(&mut buf), 0) };
    if len <= 1 {
        return String::new();
    }
    String::from_utf16_lossy(&buf[..len as usize - 1])
}

#[cfg(not(windows))]
pub fn system_locale() -> String {
    std::env::var("LANG").unwrap_or_default()
}

#[cfg(test)]
fn placeholders(s: &str) -> std::collections::BTreeSet<String> {
    let mut out = std::collections::BTreeSet::new();
    let mut rest = s;
    while let Some(start) = rest.find('{') {
        let after = &rest[start + 1..];
        match after.find('}') {
            Some(end) => {
                out.insert(after[..end].to_string());
                rest = &after[end + 1..];
            }
            None => break,
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_catalog_has_the_fallback_keys_and_parameters() {
        let (base_code, base) = &CATALOGS[0];
        for (code, cat) in CATALOGS.iter().skip(1) {
            let missing: Vec<_> = base.keys().filter(|k| !cat.contains_key(*k)).collect();
            let extra: Vec<_> = cat.keys().filter(|k| !base.contains_key(*k)).collect();
            assert!(missing.is_empty(), "{code} lacks {missing:?}");
            assert!(extra.is_empty(), "{code} has keys {extra:?} unknown to {base_code}");
            for (k, v) in base {
                assert_eq!(placeholders(v), placeholders(&cat[k]), "{code}: parameters differ in {k}");
            }
        }
    }

    #[test]
    fn every_catalog_names_itself() {
        let langs = languages();
        assert_eq!(langs.iter().map(|(c, _)| *c).collect::<Vec<_>>(), ["uk", "en", "no", "it"]);
        assert_eq!((langs[1].1.as_str(), langs[2].1.as_str()), ("English", "Norsk (bokmål)"));
    }

    #[test]
    fn lookup_falls_back_to_first_language_then_key() {
        assert_eq!(t_in("en", "tray.quit"), "Quit");
        assert_eq!(t_in("uk", "tray.quit"), "Вийти");
        assert_eq!(t_in("xx", "tray.quit"), "Вийти");
        assert_eq!(t_in("en", "no.such.key"), "no.such.key");
    }

    #[test]
    fn templates_fill_named_parameters() {
        assert_eq!(format_template("{a} and {b}", &[("a", &1), ("b", &"two")]), "1 and two");
        assert_eq!(format_template("{a} {missing}", &[("a", &"x")]), "x {missing}");
        assert_eq!(tf_in("en", "units.mb", &[("n", &574)]), "574 MB");
    }

    #[test]
    fn resolve_follows_choice_then_windows_then_english() {
        assert_eq!(resolve(Some("en"), "uk-UA"), "en");
        assert_eq!(resolve(Some("uk"), "en-US"), "uk");
        assert_eq!(resolve(None, "uk-UA"), "uk");
        assert_eq!(resolve(None, "en-GB"), "en");
        assert_eq!(resolve(None, "de-DE"), "en");
        assert_eq!(resolve(None, "nb-NO"), "no");
        assert_eq!(resolve(None, "nn-NO"), "no");
        assert_eq!(resolve(Some("no"), "uk-UA"), "no");
        assert_eq!(resolve(None, "it-IT"), "it");
        assert_eq!(languages()[3].1, "Italiano");
        assert_eq!(resolve(Some("zz"), "uk-UA"), "uk");
        assert_eq!(supported("EN"), Some("en"));
    }
}
