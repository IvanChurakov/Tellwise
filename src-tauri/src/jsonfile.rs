//! Small JSON files in the app data directory: tolerant loading and atomic saving.

use std::{
    fs, io,
    path::{Path, PathBuf},
    sync::Mutex,
};

use serde::{Serialize, de::DeserializeOwned};

#[derive(Debug, thiserror::Error)]
pub enum JsonFileError {
    #[error("I/O error: {0}")]
    Io(#[from] io::Error),
    #[error("serialization error: {0}")]
    Json(#[from] serde_json::Error),
}

/// Loads a JSON file; never fails. Missing file → `None`. Unreadable or corrupt file → `None`,
/// and a corrupt file is kept as `<name>.bak` so the user's data is not silently lost.
pub fn load<T: DeserializeOwned>(path: &Path, what: &str) -> Option<T> {
    let bytes = match fs::read(path) {
        Ok(b) => b,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return None,
        Err(e) => {
            log::error!("cannot read {what} {}: {e}; using defaults", path.display());
            return None;
        }
    };
    match serde_json::from_slice::<T>(&bytes) {
        Ok(v) => Some(v),
        Err(e) => {
            let bak = sibling_with_suffix(path, ".bak");
            log::warn!("{what} file is corrupt ({e}); using defaults, original kept at {}", bak.display());
            if let Err(e) = fs::write(&bak, &bytes) {
                log::error!("cannot back up corrupt {what}: {e}");
            }
            None
        }
    }
}

/// Writes JSON atomically (temp file + rename).
pub fn save<T: Serialize>(path: &Path, value: &T) -> Result<(), JsonFileError> {
    // Saves come from several threads (geometry debounce, hotkeys, commands); they share temp
    // file names and Windows refuses to rename over a file another rename is touching.
    static SAVE_LOCK: Mutex<()> = Mutex::new(());
    let _guard = SAVE_LOCK.lock().unwrap_or_else(|p| p.into_inner());
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let tmp = sibling_with_suffix(path, ".tmp");
    fs::write(&tmp, serde_json::to_vec_pretty(value)?)?;
    if let Err(e) = fs::rename(&tmp, path) {
        let _ = fs::remove_file(&tmp);
        return Err(e.into());
    }
    Ok(())
}

pub fn sibling_with_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(suffix);
    path.with_file_name(name)
}
