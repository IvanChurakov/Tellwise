//! Updates, only when the user asks: one request to the releases repository on GitHub, and an
//! installer whose signature must match the key built into the app (tauri.conf.json, pubkey).

use std::{sync::Mutex, time::Duration};

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, Url};
use tauri_plugin_updater::{Update, UpdaterExt};

use crate::i18n;

/// "owner/name" of the public repository whose GitHub releases hold the installers and latest.json.
pub const RELEASES: &str = "IvanChurakov/tellwise";
pub const EVT_PROGRESS: &str = "update://progress";
const TIMEOUT: Duration = Duration::from_secs(15);

/// Where `latest.json` lives; `None` while the repository is not set.
pub fn endpoint(repo: &str) -> Option<Url> {
    let (owner, name) = repo.split_once('/')?;
    let ok = |s: &str| !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'));
    if owner == "OWNER" || !ok(owner) || !ok(name) {
        return None;
    }
    Url::parse(&format!("https://github.com/{owner}/{name}/releases/latest/download/latest.json")).ok()
}

#[derive(Debug, Clone, Serialize)]
pub struct Available {
    pub version: String,
    pub current: String,
    /// Unix ms of the release, if it says.
    pub date_ms: Option<i64>,
    pub notes: String,
}

#[derive(Default)]
pub struct Pending(Mutex<Option<Update>>);

#[derive(Debug, Clone, Serialize)]
struct Progress {
    downloaded: u64,
    total: Option<u64>,
}

/// Asks the releases repository whether there is a newer version.
#[tauri::command]
pub async fn check_update(app: AppHandle) -> Result<Option<Available>, String> {
    let url = endpoint(RELEASES).ok_or_else(|| i18n::t("update.no_repo"))?;
    let failed = |e: tauri_plugin_updater::Error| i18n::tf("update.err_check", &[("e", &e.to_string())]);
    let updater = app.updater_builder().endpoints(vec![url]).map_err(failed)?.timeout(TIMEOUT).build().map_err(failed)?;
    let found = updater.check().await.map_err(failed)?;
    let available = found.as_ref().map(|u| Available {
        version: u.version.clone(),
        current: u.current_version.clone(),
        date_ms: u.date.map(|d| d.unix_timestamp() * 1000),
        notes: u.body.clone().unwrap_or_default().trim().to_owned(),
    });
    *app.state::<Pending>().0.lock().unwrap_or_else(|p| p.into_inner()) = found;
    Ok(available)
}

/// Downloads the update, checks its signature and runs the installer; Windows closes the app
/// for it and the installer starts it again.
#[tauri::command]
pub async fn install_update(app: AppHandle) -> Result<(), String> {
    if crate::session::is_listening(&app) {
        return Err(i18n::t("update.err_listening"));
    }
    let update = app.state::<Pending>().0.lock().unwrap_or_else(|p| p.into_inner()).take().ok_or_else(|| i18n::t("update.err_gone"))?;
    let mut downloaded = 0u64;
    let progress = app.clone();
    update
        .download_and_install(
            |chunk, total| {
                downloaded += chunk as u64;
                let _ = progress.emit(EVT_PROGRESS, Progress { downloaded, total });
            },
            || {},
        )
        .await
        .map_err(|e| i18n::tf("update.err_install", &[("e", &e.to_string())]))?;
    app.restart();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_endpoint_is_the_latest_release_of_a_real_repository() {
        assert_eq!(endpoint("OWNER/tellwise-releases"), None, "not set yet");
        assert_eq!(
            endpoint(RELEASES).unwrap().as_str(),
            "https://github.com/IvanChurakov/tellwise/releases/latest/download/latest.json"
        );
        assert_eq!(
            endpoint("ivan/tellwise-releases").unwrap().as_str(),
            "https://github.com/ivan/tellwise-releases/releases/latest/download/latest.json"
        );
        assert_eq!(endpoint("no-slash"), None);
        assert_eq!(endpoint("a/b?x=1"), None, "only plain names go into the address");
        assert_eq!(endpoint("/name"), None);
    }
}
