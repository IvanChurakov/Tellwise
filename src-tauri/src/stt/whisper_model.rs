//! Local Whisper models: registry, on-disk status, checked download and a shared loaded context.

use std::{
    fs,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};

use futures_util::StreamExt;
use serde::Serialize;
use sha2::{Digest, Sha256};
use tokio::io::AsyncWriteExt;
use whisper_rs::{WhisperContext, WhisperContextParameters};

pub struct ModelSpec {
    pub id: &'static str,
    pub label: &'static str,
    pub file: &'static str,
    pub size: u64,
    pub sha256: &'static str,
}

const BASE_URL: &str = "https://huggingface.co/ggerganov/whisper.cpp/resolve/main";
const VAD_BASE_URL: &str = "https://huggingface.co/ggml-org/whisper-vad/resolve/main";
pub const DEFAULT_MODEL: &str = "large-v3-turbo-q5_0";

/// Silero voice-activity model: whisper.cpp uses it to drop music, noise and other non-speech
/// before decoding, which is what stops Whisper from inventing text on non-speech audio.
pub const VAD_MODEL: ModelSpec = ModelSpec {
    id: "silero-v5.1.2",
    label: "Silero VAD",
    file: "ggml-silero-v5.1.2.bin",
    size: 885_098,
    sha256: "29940d98d42b91fbd05ce489f3ecf7c72f0a42f027e4875919a28fb4c04ea2cf",
};

pub const MODELS: &[ModelSpec] = &[
    ModelSpec {
        id: "large-v3-turbo-q5_0",
        label: "Large v3 Turbo (стиснута, рекомендовано)",
        file: "ggml-large-v3-turbo-q5_0.bin",
        size: 574_041_195,
        sha256: "394221709cd5ad1f40c46e6031ca61bce88931e6e088c188294c6d5a55ffa7e2",
    },
    ModelSpec {
        id: "large-v3-turbo",
        label: "Large v3 Turbo (повна, найточніша)",
        file: "ggml-large-v3-turbo.bin",
        size: 1_624_555_275,
        sha256: "1fc70f774d38eb169993ac391eea357ef47c88757ef72ee5943879b7e8e2bc69",
    },
    ModelSpec {
        id: "small",
        label: "Small (швидка, слабша українська)",
        file: "ggml-small.bin",
        size: 487_601_967,
        sha256: "1be3a9b2063867b937e64e2ec7483364a79917e157fa98c5d94b5c1fffea987b",
    },
];

pub fn spec(id: &str) -> Option<&'static ModelSpec> {
    MODELS.iter().find(|m| m.id == id)
}

pub fn models_dir() -> PathBuf {
    crate::settings::app_data_dir().join("models")
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct ModelInfo {
    pub id: String,
    pub label: String,
    pub size_bytes: u64,
    pub downloaded: bool,
}

pub fn list() -> Vec<ModelInfo> {
    list_in(&models_dir())
}

/// A model counts as downloaded only together with the VAD model it needs.
fn list_in(dir: &Path) -> Vec<ModelInfo> {
    let vad_ready = is_present(dir, &VAD_MODEL);
    MODELS
        .iter()
        .map(|m| ModelInfo {
            id: m.id.into(),
            label: m.label.into(),
            size_bytes: m.size + if vad_ready { 0 } else { VAD_MODEL.size },
            downloaded: vad_ready && is_present(dir, m),
        })
        .collect()
}

fn is_present(dir: &Path, spec: &ModelSpec) -> bool {
    fs::metadata(dir.join(spec.file)).is_ok_and(|md| md.len() == spec.size)
}

/// Path of the Silero VAD model, if downloaded.
pub fn vad_model_path() -> Option<PathBuf> {
    vad_model_path_in(&models_dir())
}

fn vad_model_path_in(dir: &Path) -> Option<PathBuf> {
    is_present(dir, &VAD_MODEL).then(|| dir.join(VAD_MODEL.file))
}

#[cfg(test)]
pub fn sha256_file(path: &Path) -> std::io::Result<String> {
    use std::io::Read;
    let mut file = fs::File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 1 << 20];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hex(&hasher.finalize()))
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// Downloads what a model needs (only ever on an explicit user action): the Silero VAD model
/// if missing, then the Whisper model if missing. Progress reports the Whisper model.
pub async fn download(spec: &ModelSpec, on_progress: impl FnMut(u64, u64)) -> Result<(), String> {
    let dir = models_dir();
    tokio::fs::create_dir_all(&dir).await.map_err(|e| format!("Не вдалося створити теку моделей: {e}"))?;
    if !is_present(&dir, &VAD_MODEL) {
        download_file(&dir, &VAD_MODEL, VAD_BASE_URL, |_, _| {}).await?;
    }
    if !is_present(&dir, spec) {
        download_file(&dir, spec, BASE_URL, on_progress).await?;
    }
    Ok(())
}

/// Streams one file to `<name>.part`, verifying size and SHA-256 before it becomes visible
/// under its final name.
async fn download_file(
    dir: &Path,
    spec: &ModelSpec,
    base_url: &str,
    mut on_progress: impl FnMut(u64, u64),
) -> Result<(), String> {
    let part = dir.join(format!("{}.part", spec.file));
    let url = format!("{base_url}/{}", spec.file);

    let response = reqwest::get(&url)
        .await
        .and_then(reqwest::Response::error_for_status)
        .map_err(|e| format!("Не вдалося завантажити модель: {e}"))?;
    let total = response.content_length().unwrap_or(spec.size);
    let mut file = tokio::fs::File::create(&part).await.map_err(|e| e.to_string())?;
    let mut hasher = Sha256::new();
    let mut received = 0u64;
    let mut stream = response.bytes_stream();
    let mut last_report = 0u64;
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.map_err(|e| format!("Обрив завантаження: {e}"))?;
        hasher.update(&chunk);
        file.write_all(&chunk).await.map_err(|e| e.to_string())?;
        received += chunk.len() as u64;
        if received - last_report >= 4 << 20 || received == total {
            on_progress(received, total);
            last_report = received;
        }
    }
    file.flush().await.map_err(|e| e.to_string())?;
    drop(file);

    let digest = hex(&hasher.finalize());
    if received != spec.size || digest != spec.sha256 {
        let _ = tokio::fs::remove_file(&part).await;
        return Err(format!(
            "Файл моделі пошкоджений (розмір {received}, SHA-256 {digest}); спробуйте ще раз"
        ));
    }
    tokio::fs::rename(&part, dir.join(spec.file)).await.map_err(|e| e.to_string())?;
    on_progress(received, total);
    Ok(())
}

/// Loaded model shared by both channels and kept across pause/resume.
static LOADED: Mutex<Option<(String, Arc<WhisperContext>)>> = Mutex::new(None);

/// Loads (or reuses) the model. Blocking: call from a blocking thread.
pub fn load(id: &str) -> Result<Arc<WhisperContext>, String> {
    let spec = spec(id).ok_or_else(|| format!("Невідома модель Whisper: {id}"))?;
    let mut loaded = LOADED.lock().unwrap_or_else(|p| p.into_inner());
    if let Some((loaded_id, ctx)) = loaded.as_ref()
        && loaded_id == id
    {
        return Ok(ctx.clone());
    }
    let path = models_dir().join(spec.file);
    if !fs::metadata(&path).is_ok_and(|m| m.len() == spec.size) {
        return Err("Модель Whisper не завантажена. Відкрийте ⚙ → Аудіо → «Завантажити».".into());
    }
    whisper_rs::install_logging_hooks();
    // Free the previous model before loading another one (VRAM).
    *loaded = None;
    let started = std::time::Instant::now();
    let ctx = WhisperContext::new_with_params(&path, WhisperContextParameters::default())
        .map_err(|e| format!("Не вдалося завантажити модель Whisper: {e}"))?;
    log::info!("Whisper model {id} loaded in {:?}", started.elapsed());
    warm_up(&ctx);
    let ctx = Arc::new(ctx);
    *loaded = Some((id.to_owned(), ctx.clone()));
    Ok(ctx)
}

/// Drops the cached model. Memory is freed once running sessions release their references.
pub fn unload() {
    let previous = LOADED.lock().unwrap_or_else(|p| p.into_inner()).take();
    if let Some((id, ctx)) = previous {
        log::info!("Whisper model {id} unloaded (other holders: {})", Arc::strong_count(&ctx) - 1);
    }
}

/// The first decode on a fresh GPU backend compiles its compute pipelines (≈10 s with Vulkan).
/// Doing it here moves that wait into "connecting" instead of delaying the first phrase.
fn warm_up(ctx: &WhisperContext) {
    let started = std::time::Instant::now();
    let result = ctx.create_state().and_then(|mut state| {
        let mut params = whisper_rs::FullParams::new(whisper_rs::SamplingStrategy::Greedy { best_of: 1 });
        params.set_print_progress(false);
        params.set_print_realtime(false);
        params.set_print_special(false);
        params.set_print_timestamps(false);
        params.set_language(Some("en"));
        state.full(params, &vec![0.0f32; 16_000 * 2])
    });
    match result {
        Ok(()) => log::info!("Whisper warm-up took {:?}", started.elapsed()),
        Err(e) => log::warn!("Whisper warm-up failed (first phrase will be slower): {e}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_model_is_registered() {
        assert!(spec(DEFAULT_MODEL).is_some());
        assert!(spec("nope").is_none());
    }

    #[test]
    fn sha256_known_vector() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("x");
        fs::write(&p, "abc").unwrap();
        assert_eq!(
            sha256_file(&p).unwrap(),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    const TINY: ModelSpec =
        ModelSpec { id: "t", label: "t", file: "tiny.bin", size: 4, sha256: "" };

    #[test]
    fn present_requires_exact_size() {
        let dir = tempfile::tempdir().unwrap();
        assert!(!is_present(dir.path(), &TINY));
        fs::write(dir.path().join("tiny.bin"), b"abc").unwrap();
        assert!(!is_present(dir.path(), &TINY));
        fs::write(dir.path().join("tiny.bin"), b"abcd").unwrap();
        assert!(is_present(dir.path(), &TINY));
    }

    #[test]
    fn vad_path_only_when_vad_model_present() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(vad_model_path_in(dir.path()), None);
        let f = fs::File::create(dir.path().join(VAD_MODEL.file)).unwrap();
        f.set_len(VAD_MODEL.size).unwrap();
        assert_eq!(vad_model_path_in(dir.path()), Some(dir.path().join(VAD_MODEL.file)));
    }

    #[test]
    fn missing_vad_adds_its_size_to_the_download() {
        let dir = tempfile::tempdir().unwrap();
        let small = list_in(dir.path()).into_iter().find(|m| m.id == "small").unwrap();
        assert_eq!(small.size_bytes, 487_601_967 + VAD_MODEL.size);
        assert!(!small.downloaded);
    }

    #[test]
    fn list_reports_downloaded_only_when_size_matches() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("ggml-small.bin"), b"truncated").unwrap();
        let list = list_in(dir.path());
        assert_eq!(list.len(), MODELS.len());
        assert!(list.iter().all(|m| !m.downloaded));
    }
}
