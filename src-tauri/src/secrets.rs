//! API keys in Windows Credential Manager (generic credentials, current user).
//! Keys never cross into the webview: the UI only learns whether a key is set.

use serde::{Deserialize, Serialize};
use windows::{
    Win32::{
        Foundation::ERROR_NOT_FOUND,
        Security::Credentials::{
            CRED_FLAGS, CRED_PERSIST_LOCAL_MACHINE, CRED_TYPE_GENERIC, CREDENTIALW, CredDeleteW,
            CredFree, CredReadW, CredWriteW,
        },
    },
    core::{HSTRING, PWSTR},
};

const TARGET_PREFIX: &str = "Tellwise/";
/// Where keys were kept before the app was renamed to Tellwise.
const LEGACY_PREFIX: &str = "InterviewHelper/";
/// Credential Manager limit for generic credential blobs.
const MAX_SECRET_BYTES: usize = 5 * 512;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SecretName {
    Anthropic,
    Deepgram,
    /// Gemini: answers and speech recognition.
    Google,
}

impl SecretName {
    const ALL: [SecretName; 3] = [SecretName::Anthropic, SecretName::Deepgram, SecretName::Google];

    fn key(self) -> &'static str {
        match self {
            SecretName::Anthropic => "anthropic_api_key",
            SecretName::Deepgram => "deepgram_api_key",
            SecretName::Google => "google_api_key",
        }
    }

    fn target(self) -> String {
        format!("{TARGET_PREFIX}{}", self.key())
    }

    fn legacy_target(self) -> String {
        format!("{LEGACY_PREFIX}{}", self.key())
    }
}

/// Moves keys saved under the app's old name to the new one, once. The old entry is removed only
/// after the new one is written; a key already saved under the new name is never replaced.
pub fn migrate_legacy() {
    for name in SecretName::ALL {
        match move_target(&name.legacy_target(), &name.target()) {
            Ok(true) => log::info!("{} moved to the new name", name.key()),
            Ok(false) => {}
            Err(e) => log::warn!("could not move {}: {e}", name.key()),
        }
    }
}

fn move_target(old: &str, new: &str) -> Result<bool, SecretError> {
    let Some(value) = get_raw(old)? else { return Ok(false) };
    if get_raw(new)?.is_none() {
        set_raw(new, &value)?;
    }
    delete_raw(old)?;
    Ok(true)
}

#[derive(Debug)]
pub enum SecretError {
    Empty,
    TooLong,
    Os(windows::core::Error),
    NotUtf8,
}

impl From<windows::core::Error> for SecretError {
    fn from(e: windows::core::Error) -> Self {
        Self::Os(e)
    }
}

impl std::fmt::Display for SecretError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Empty => f.write_str(&crate::i18n::t("secrets.err_empty")),
            Self::TooLong => f.write_str(&crate::i18n::t("secrets.err_too_long")),
            Self::Os(e) => write!(f, "Credential Manager: {e}"),
            Self::NotUtf8 => f.write_str(&crate::i18n::t("secrets.err_corrupt")),
        }
    }
}

impl std::error::Error for SecretError {}

pub fn get(name: SecretName) -> Result<Option<String>, SecretError> {
    get_raw(&name.target())
}

pub fn set(name: SecretName, value: &str) -> Result<(), SecretError> {
    set_raw(&name.target(), value)
}

pub fn delete(name: SecretName) -> Result<(), SecretError> {
    delete_raw(&name.target())
}

/// Credential Manager loses writes and deletions that run at the same time (4 of 600 with four
/// threads), so every access in this process takes its turn.
fn turn() -> std::sync::MutexGuard<'static, ()> {
    static TURN: std::sync::Mutex<()> = std::sync::Mutex::new(());
    TURN.lock().unwrap_or_else(|p| p.into_inner())
}

fn is_not_found(e: &windows::core::Error) -> bool {
    e.code() == ERROR_NOT_FOUND.to_hresult()
}

fn get_raw(target: &str) -> Result<Option<String>, SecretError> {
    let _turn = turn();
    let target = HSTRING::from(target);
    let mut cred: *mut CREDENTIALW = std::ptr::null_mut();
    // SAFETY: `cred` receives a buffer allocated by CredReadW that we release with CredFree.
    match unsafe { CredReadW(&target, CRED_TYPE_GENERIC, None, &mut cred) } {
        Ok(()) => {}
        Err(e) if is_not_found(&e) => return Ok(None),
        Err(e) => return Err(e.into()),
    }
    let bytes = unsafe {
        let c = &*cred;
        std::slice::from_raw_parts(c.CredentialBlob, c.CredentialBlobSize as usize).to_vec()
    };
    unsafe { CredFree(cred.cast()) };
    String::from_utf8(bytes).map(Some).map_err(|_| SecretError::NotUtf8)
}

fn set_raw(target: &str, value: &str) -> Result<(), SecretError> {
    let value = value.trim();
    if value.is_empty() {
        return Err(SecretError::Empty);
    }
    if value.len() > MAX_SECRET_BYTES {
        return Err(SecretError::TooLong);
    }
    let mut target_w: Vec<u16> = target.encode_utf16().chain(std::iter::once(0)).collect();
    let mut blob = value.as_bytes().to_vec();
    let cred = CREDENTIALW {
        Flags: CRED_FLAGS(0),
        Type: CRED_TYPE_GENERIC,
        TargetName: PWSTR(target_w.as_mut_ptr()),
        CredentialBlobSize: blob.len() as u32,
        CredentialBlob: blob.as_mut_ptr(),
        Persist: CRED_PERSIST_LOCAL_MACHINE,
        ..Default::default()
    };
    let _turn = turn();
    // SAFETY: all pointers in `cred` stay alive for the duration of the call.
    unsafe { CredWriteW(&cred, 0) }?;
    Ok(())
}

/// Deleting a missing credential is not an error.
fn delete_raw(target: &str) -> Result<(), SecretError> {
    let _turn = turn();
    let target = HSTRING::from(target);
    match unsafe { CredDeleteW(&target, CRED_TYPE_GENERIC, None) } {
        Ok(()) => Ok(()),
        Err(e) if is_not_found(&e) => Ok(()),
        Err(e) => Err(e.into()),
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct KeyStatus {
    pub anthropic: bool,
    pub deepgram: bool,
    pub google: bool,
}

#[tauri::command]
pub fn api_key_status() -> Result<KeyStatus, String> {
    let has = |n| get(n).map(|v| v.is_some()).map_err(|e| e.to_string());
    Ok(KeyStatus { anthropic: has(SecretName::Anthropic)?, deepgram: has(SecretName::Deepgram)?, google: has(SecretName::Google)? })
}

#[tauri::command]
pub fn set_api_key(app: tauri::AppHandle, name: SecretName, value: String) -> Result<(), String> {
    set(name, &value).map_err(|e| e.to_string())?;
    crate::order::key_changed(&app, name);
    if matches!(name, SecretName::Anthropic | SecretName::Google) {
        crate::answer::key_added(&app);
    }
    Ok(())
}

#[tauri::command]
pub fn delete_api_key(app: tauri::AppHandle, name: SecretName) -> Result<(), String> {
    delete(name).map_err(|e| e.to_string())?;
    crate::order::key_changed(&app, name);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Unique test credential that is deleted even if the test panics.
    struct TestTarget(String);

    impl std::ops::Deref for TestTarget {
        type Target = str;
        fn deref(&self) -> &str {
            &self.0
        }
    }

    impl Drop for TestTarget {
        fn drop(&mut self) {
            let _ = delete_raw(&self.0);
        }
    }

    fn test_target(tag: &str) -> TestTarget {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        TestTarget(format!("{TARGET_PREFIX}test-{tag}-{}-{nanos}", std::process::id()))
    }

    #[test]
    fn roundtrip_in_credential_manager() {
        let t = test_target("roundtrip");
        assert_eq!(get_raw(&t).unwrap(), None);
        set_raw(&t, "sk-test-ключ-1").unwrap();
        assert_eq!(get_raw(&t).unwrap().as_deref(), Some("sk-test-ключ-1"));
        set_raw(&t, "second").unwrap();
        assert_eq!(get_raw(&t).unwrap().as_deref(), Some("second"));
        delete_raw(&t).unwrap();
        assert_eq!(get_raw(&t).unwrap(), None);
        delete_raw(&t).unwrap(); // idempotent
    }

    #[test]
    fn legacy_key_moves_to_the_new_name() {
        let (old, new) = (test_target("legacy-old"), test_target("legacy-new"));
        set_raw(&old, "sk-old").unwrap();
        assert!(move_target(&old, &new).unwrap());
        assert_eq!(get_raw(&new).unwrap().as_deref(), Some("sk-old"));
        assert_eq!(get_raw(&old).unwrap(), None);
        assert!(!move_target(&old, &new).unwrap(), "nothing left to move");
    }

    #[test]
    fn legacy_key_never_replaces_a_newer_one() {
        let (old, new) = (test_target("legacy-old2"), test_target("legacy-new2"));
        set_raw(&old, "sk-old").unwrap();
        set_raw(&new, "sk-new").unwrap();
        assert!(move_target(&old, &new).unwrap());
        assert_eq!(get_raw(&new).unwrap().as_deref(), Some("sk-new"));
        assert_eq!(get_raw(&old).unwrap(), None);
    }

    #[test]
    fn set_trims_whitespace() {
        let t = test_target("trim");
        set_raw(&t, "  abc \n").unwrap();
        assert_eq!(get_raw(&t).unwrap().as_deref(), Some("abc"));
        delete_raw(&t).unwrap();
    }

    #[test]
    fn set_rejects_empty_value() {
        let t = test_target("empty");
        assert!(matches!(set_raw(&t, "   "), Err(SecretError::Empty)));
        assert_eq!(get_raw(&t).unwrap(), None);
    }

    #[test]
    fn nothing_is_lost_when_threads_write_at_once() {
        std::thread::scope(|scope| {
            for n in 0..4 {
                scope.spawn(move || {
                    for i in 0..25 {
                        let t = test_target(&format!("parallel-{n}-{i}"));
                        set_raw(&t, "x").unwrap();
                        assert_eq!(get_raw(&t).unwrap().as_deref(), Some("x"));
                        delete_raw(&t).unwrap();
                        assert_eq!(get_raw(&t).unwrap(), None);
                    }
                });
            }
        });
    }
}
