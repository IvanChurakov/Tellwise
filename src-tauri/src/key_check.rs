//! "Check" next to each API key: one tiny authenticated request to the key's own service
//! (Anthropic and Google list their models, Deepgram its projects), and the console pages where
//! keys are made. Nothing else is ever opened or contacted.

use serde::Serialize;

use crate::{
    i18n,
    secrets::{self, SecretName},
};

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "status", content = "message", rename_all = "snake_case")]
pub enum KeyCheck {
    Ok,
    /// The service refused the key.
    Invalid,
    Missing,
    /// Network or service trouble; the key may still be fine.
    Error(String),
}

/// What an HTTP status from the check request means for the key.
pub fn classify(name: SecretName, status: u16) -> KeyCheck {
    match status {
        200..=299 => KeyCheck::Ok,
        // Google calls a wrong key a bad request; this one has nothing else that could be bad.
        400 if name == SecretName::Google => KeyCheck::Invalid,
        401 | 403 => KeyCheck::Invalid,
        429 => KeyCheck::Error(i18n::t("keys.err_rate_limited")),
        s => KeyCheck::Error(i18n::tf("keys.err_status", &[("status", &s.to_string())])),
    }
}

fn request(name: SecretName, key: &str) -> reqwest::RequestBuilder {
    let http = reqwest::Client::builder().timeout(std::time::Duration::from_secs(10)).build().unwrap_or_default();
    match name {
        SecretName::Anthropic => http
            .get("https://api.anthropic.com/v1/models?limit=1")
            .header("x-api-key", key)
            .header("anthropic-version", crate::llm::claude::API_VERSION),
        SecretName::Google => http.get(format!("{}?pageSize=1", crate::llm::gemini::API_URL)).header("x-goog-api-key", key),
        SecretName::Deepgram => http.get("https://api.deepgram.com/v1/projects").header("Authorization", format!("Token {key}")),
    }
}

#[tauri::command]
pub async fn check_api_key(app: tauri::AppHandle, name: SecretName) -> KeyCheck {
    let key = match secrets::get(name) {
        Ok(Some(k)) => k,
        Ok(None) => return KeyCheck::Missing,
        Err(e) => return KeyCheck::Error(e.to_string()),
    };
    match request(name, &key).send().await {
        Ok(resp) => {
            let result = classify(name, resp.status().as_u16());
            if matches!(result, KeyCheck::Ok | KeyCheck::Invalid) {
                crate::order::key_checked(&app, name, result == KeyCheck::Ok);
            }
            result
        }
        Err(e) => KeyCheck::Error(i18n::tf("keys.err_network", &[("e", &e.to_string())])),
    }
}

/// Where each key is created.
pub fn console_url(name: SecretName) -> &'static str {
    match name {
        SecretName::Anthropic => "https://console.anthropic.com/settings/keys",
        SecretName::Deepgram => "https://console.deepgram.com/",
        SecretName::Google => "https://aistudio.google.com/apikey",
    }
}

/// Opens the key's console page in the default browser (only these URLs).
#[tauri::command]
pub fn open_key_console(name: SecretName) -> Result<(), String> {
    std::process::Command::new("explorer").arg(console_url(name)).spawn().map(|_| ()).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn statuses_map_to_results() {
        let classify_ = |s| classify(SecretName::Anthropic, s);
        assert_eq!(classify_(200), KeyCheck::Ok);
        assert_eq!(classify_(401), KeyCheck::Invalid);
        assert_eq!(classify_(403), KeyCheck::Invalid);
        assert!(matches!(classify_(400), KeyCheck::Error(_)));
        assert_eq!(classify(SecretName::Google, 400), KeyCheck::Invalid);
        assert!(matches!(classify_(429), KeyCheck::Error(_)));
        assert!(matches!(classify_(529), KeyCheck::Error(m) if m.contains("529")));
    }

    #[test]
    fn console_urls_are_https_on_the_providers_own_domains() {
        assert!(console_url(SecretName::Anthropic).starts_with("https://console.anthropic.com/"));
        assert!(console_url(SecretName::Deepgram).starts_with("https://console.deepgram.com/"));
        assert!(console_url(SecretName::Google).starts_with("https://aistudio.google.com/"));
    }

    #[test]
    fn serializes_as_tagged_status() {
        assert_eq!(serde_json::to_value(KeyCheck::Ok).unwrap(), serde_json::json!({ "status": "ok" }));
        assert_eq!(
            serde_json::to_value(KeyCheck::Error("x".into())).unwrap(),
            serde_json::json!({ "status": "error", "message": "x" })
        );
    }
}
