//! Device enumeration and capture threads (cpal/WASAPI).
//!
//! «Я» = input stream on a capture device (microphone). «Співрозмовник» = input stream on a
//! render device, which cpal opens in WASAPI loopback mode (what the speakers play).
//! Each capture owns a dedicated thread holding the cpal stream; dropping the handle stops it.

use std::{
    sync::mpsc as std_mpsc,
    thread::JoinHandle,
};

use cpal::{
    Data, SampleFormat, StreamConfig,
    traits::{DeviceTrait, HostTrait, StreamTrait},
};
use serde::Serialize;
use tokio::sync::mpsc;

use super::{AudioChunk, CHUNK_SAMPLES, chunker::Chunker, level::level, resample::Resampler};

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct AudioDeviceInfo {
    pub id: String,
    pub name: String,
    pub is_default: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct AudioDevices {
    pub inputs: Vec<AudioDeviceInfo>,
    pub outputs: Vec<AudioDeviceInfo>,
}

#[derive(Debug)]
pub enum AudioError {
    NoDevice(String),
    Backend(String),
    UnsupportedFormat(SampleFormat),
}

impl std::fmt::Display for AudioError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        use crate::i18n::tf;
        let text = match self {
            Self::NoDevice(d) => tf("audio.err_device_not_found", &[("device", d)]),
            Self::Backend(e) => tf("audio.err_audio", &[("e", e)]),
            Self::UnsupportedFormat(fmt) => tf("audio.err_format", &[("format", &format!("{fmt:?}"))]),
        };
        f.write_str(&text)
    }
}

impl std::error::Error for AudioError {}

impl From<cpal::Error> for AudioError {
    fn from(e: cpal::Error) -> Self {
        AudioError::Backend(e.to_string())
    }
}

/// Which device to capture; `None` = the system default.
#[derive(Debug, Clone)]
pub enum Source {
    Microphone(Option<String>),
    Loopback(Option<String>),
}

pub fn list_devices() -> Result<AudioDevices, AudioError> {
    let host = cpal::default_host();
    let default_in = host.default_input_device().and_then(|d| d.id().ok()).map(|i| i.to_string());
    let default_out =
        host.default_output_device().and_then(|d| d.id().ok()).map(|i| i.to_string());
    let describe = |d: cpal::Device, default: &Option<String>| -> Option<AudioDeviceInfo> {
        let id = d.id().ok()?.to_string();
        let name = d.description().ok()?.name().to_owned();
        Some(AudioDeviceInfo { is_default: default.as_deref() == Some(id.as_str()), id, name })
    };
    Ok(AudioDevices {
        inputs: host.input_devices()?.filter_map(|d| describe(d, &default_in)).collect(),
        outputs: host.output_devices()?.filter_map(|d| describe(d, &default_out)).collect(),
    })
}

/// The device a channel should use now: the chosen one, or the default while it is missing.
pub fn resolve<'a>(devices: &'a [AudioDeviceInfo], wanted: Option<&str>) -> Option<&'a AudioDeviceInfo> {
    devices
        .iter()
        .find(|d| Some(d.id.as_str()) == wanted)
        .or_else(|| devices.iter().find(|d| d.is_default))
        .or_else(|| devices.first())
}

fn find_device(host: &cpal::Host, source: &Source) -> Result<cpal::Device, AudioError> {
    let (wanted, is_input) = match source {
        Source::Microphone(id) => (id, true),
        Source::Loopback(id) => (id, false),
    };
    let fallback = || {
        if is_input { host.default_input_device() } else { host.default_output_device() }
            .ok_or_else(|| {
                AudioError::NoDevice(crate::i18n::t(if is_input { "audio.kind_mic" } else { "audio.kind_output" }))
            })
    };
    let Some(wanted) = wanted else { return fallback() };
    let mut devices = if is_input { host.input_devices()? } else { host.output_devices()? };
    match devices.find(|d| d.id().is_ok_and(|id| id.to_string() == *wanted)) {
        Some(d) => Ok(d),
        None => {
            log::warn!("saved audio device {wanted} not found; using the default");
            fallback()
        }
    }
}

pub struct CaptureHandle {
    stop: Option<std_mpsc::Sender<()>>,
    thread: Option<JoinHandle<()>>,
}

impl Drop for CaptureHandle {
    fn drop(&mut self) {
        drop(self.stop.take()); // Wakes the capture thread.
        if let Some(t) = self.thread.take()
            && t.join().is_err()
        {
            log::error!("audio capture thread panicked");
        }
    }
}

/// Starts capturing. Chunks of 100 ms 16 kHz mono PCM16 go to `tx` (dropped if the consumer
/// lags). `on_error` is called from the audio thread for stream errors (e.g. device removed).
pub fn start(
    source: Source,
    tx: mpsc::Sender<AudioChunk>,
    on_error: impl Fn(String) + Send + 'static,
) -> Result<CaptureHandle, AudioError> {
    let (ready_tx, ready_rx) = std_mpsc::sync_channel::<Result<(), AudioError>>(1);
    let (stop_tx, stop_rx) = std_mpsc::channel::<()>();
    let thread = std::thread::Builder::new()
        .name(format!("audio-{source:?}").chars().take(30).collect())
        .spawn(move || {
            let stream = match open_stream(&source, tx, on_error) {
                Ok(s) => s,
                Err(e) => {
                    let _ = ready_tx.send(Err(e));
                    return;
                }
            };
            let _ = ready_tx.send(Ok(()));
            // Blocks until the handle is dropped (sender disconnects).
            let _ = stop_rx.recv();
            drop(stream);
        })
        .map_err(|e| AudioError::Backend(e.to_string()))?;
    match ready_rx.recv() {
        Ok(Ok(())) => Ok(CaptureHandle { stop: Some(stop_tx), thread: Some(thread) }),
        Ok(Err(e)) => {
            let _ = thread.join();
            Err(e)
        }
        Err(_) => {
            let _ = thread.join();
            Err(AudioError::Backend("audio thread exited during start".into()))
        }
    }
}

/// Plays a short, quiet tone (fades in and out) on an output device, so the setup wizard can
/// show that the call-audio channel hears what the speakers play. Returns at once.
pub fn play_test_tone(output: Option<String>, millis: u64) -> Result<(), AudioError> {
    let host = cpal::default_host();
    let device = find_device(&host, &Source::Loopback(output))?;
    let config = device.default_output_config().map_err(|e| AudioError::Backend(e.to_string()))?;
    if config.sample_format() != SampleFormat::F32 {
        return Err(AudioError::UnsupportedFormat(config.sample_format()));
    }
    let sc: StreamConfig = config.config();
    let (rate, channels) = (sc.sample_rate as f32, usize::from(sc.channels));
    let total = (rate * millis as f32 / 1000.0) as u64;
    let fade = (rate * 0.05) as u64;
    let (mut phase, mut n) = (0f32, 0u64);
    let stream = device
        .build_output_stream(
            sc,
            move |buf: &mut [f32], _: &cpal::OutputCallbackInfo| {
                for frame in buf.chunks_mut(channels) {
                    let envelope = (n.min(total.saturating_sub(n)) as f32 / fade as f32).min(1.0);
                    frame.fill((phase * std::f32::consts::TAU).sin() * 0.15 * envelope);
                    phase = (phase + 660.0 / rate) % 1.0;
                    n += 1;
                }
            },
            |e| log::warn!("test tone: {e}"),
            None,
        )
        .map_err(|e| AudioError::Backend(e.to_string()))?;
    std::thread::spawn(move || {
        if stream.play().is_ok() {
            std::thread::sleep(std::time::Duration::from_millis(millis + 100));
        }
        drop(stream);
    });
    Ok(())
}

fn open_stream(
    source: &Source,
    tx: mpsc::Sender<AudioChunk>,
    on_error: impl Fn(String) + Send + 'static,
) -> Result<cpal::Stream, AudioError> {
    let host = cpal::default_host();
    let device = find_device(&host, source)?;
    let supported = match source {
        Source::Microphone(_) => device.default_input_config()?,
        // Loopback captures in the render device's mix format.
        Source::Loopback(_) => device.default_output_config()?,
    };
    let format = supported.sample_format();
    if !matches!(format, SampleFormat::F32 | SampleFormat::I16 | SampleFormat::I32) {
        return Err(AudioError::UnsupportedFormat(format));
    }
    let config: StreamConfig = supported.config();
    log::info!(
        "capturing {source:?}: {} Hz, {} ch, {format:?}",
        config.sample_rate,
        config.channels
    );

    let mut resampler = Resampler::new(config.sample_rate, config.channels);
    let mut chunker = Chunker::new(CHUNK_SAMPLES);
    let mut scratch_f32: Vec<f32> = Vec::new();
    let mut scratch_i16: Vec<i16> = Vec::new();
    let mut dropped = 0u64;

    let data_callback = move |data: &Data, _: &cpal::InputCallbackInfo| {
        if !to_f32(data, &mut scratch_f32) {
            return;
        }
        scratch_i16.clear();
        resampler.process(&scratch_f32, &mut scratch_i16);
        for samples in chunker.push(&scratch_i16) {
            let chunk = AudioChunk { level: level(&samples), samples, at_ms: crate::transcript::now_ms() };
            if tx.try_send(chunk).is_err() {
                dropped += 1;
                if dropped.is_power_of_two() {
                    log::warn!("audio consumer lagging; dropped {dropped} chunks");
                }
            }
        }
    };
    let error_callback = move |e: cpal::Error| {
        if is_benign(e.kind()) {
            log::debug!("audio stream notice: {e}");
        } else {
            on_error(e.to_string());
        }
    };

    let stream =
        device.build_input_stream_raw(config, format, data_callback, error_callback, None)?;
    stream.play()?;
    Ok(stream)
}

#[cfg(test)]
mod tests {
    use super::*;
    use cpal::ErrorKind;

    #[test]
    fn a_missing_device_falls_back_to_the_default_until_it_returns() {
        let d = |id: &str, is_default| AudioDeviceInfo { id: id.into(), name: id.into(), is_default };
        let mut list = vec![d("speakers", true), d("headset", false)];
        let pick = |list: &[AudioDeviceInfo], wanted| resolve(list, wanted).map(|d| d.id.clone());
        assert_eq!(pick(&list, Some("headset")).as_deref(), Some("headset"));
        assert_eq!(pick(&list, None).as_deref(), Some("speakers"));
        let headset = list.pop().unwrap();
        assert_eq!(pick(&list, Some("headset")).as_deref(), Some("speakers"));
        list.push(headset);
        assert_eq!(pick(&list, Some("headset")).as_deref(), Some("headset"));
        assert_eq!(pick(&[], Some("headset")), None);
    }

    #[test]
    fn benign_errors_are_not_reported() {
        assert!(is_benign(ErrorKind::Xrun));
        assert!(is_benign(ErrorKind::DeviceChanged));
        assert!(is_benign(ErrorKind::RealtimeDenied));
        assert!(!is_benign(ErrorKind::DeviceNotAvailable));
        assert!(!is_benign(ErrorKind::StreamInvalidated));
        assert!(!is_benign(ErrorKind::BackendError));
    }
}

#[cfg(test)]
mod live_tests {
    //! Hardware smoke tests: `cargo test --lib live_ -- --ignored --nocapture`.
    use std::time::Duration;

    use super::*;

    fn collect(rx: &mut mpsc::Receiver<AudioChunk>) -> Vec<AudioChunk> {
        let mut out = Vec::new();
        while let Ok(c) = rx.try_recv() {
            out.push(c);
        }
        out
    }

    #[test]
    #[ignore = "needs audio hardware"]
    fn live_lists_devices() {
        let d = list_devices().unwrap();
        println!("inputs: {:#?}\noutputs: {:#?}", d.inputs, d.outputs);
        assert!(!d.outputs.is_empty());
    }

    #[test]
    #[ignore = "needs a microphone"]
    fn live_microphone_produces_chunks() {
        let (tx, mut rx) = mpsc::channel(100);
        let handle = start(Source::Microphone(None), tx, |e| panic!("stream error: {e}")).unwrap();
        std::thread::sleep(Duration::from_millis(1500));
        drop(handle);
        let chunks = collect(&mut rx);
        println!("mic chunks: {}, max level {:.2}", chunks.len(),
            chunks.iter().map(|c| c.level).fold(0.0, f32::max));
        assert!(chunks.len() >= 10, "got {}", chunks.len());
        assert!(chunks.iter().all(|c| c.samples.len() == crate::audio::CHUNK_SAMPLES));
    }

    /// Mean level of 100 ms loopback chunks over `ms` (0 if nothing was delivered).
    fn loopback_mean_level(ms: u64) -> (usize, f32) {
        let (tx, mut rx) = mpsc::channel(100);
        let handle = start(Source::Loopback(None), tx, |e| panic!("stream error: {e}")).unwrap();
        std::thread::sleep(Duration::from_millis(ms));
        drop(handle);
        let chunks = collect(&mut rx);
        let mean = chunks.iter().map(|c| c.level).sum::<f32>() / chunks.len().max(1) as f32;
        (chunks.len(), mean)
    }

    /// Loopback level depends on the system/device volume, so the tone is compared with what
    /// the same device delivers without it rather than with an absolute threshold.
    #[test]
    #[ignore = "plays a quiet 440 Hz tone"]
    fn live_loopback_hears_playback() {
        let (_, baseline) = loopback_mean_level(1000);
        let host = cpal::default_host();
        let out = host.default_output_device().unwrap();
        let cfg = out.default_output_config().unwrap();
        assert_eq!(cfg.sample_format(), SampleFormat::F32, "test tone assumes f32 mix format");
        let sc: StreamConfig = cfg.config();
        let (rate, ch) = (sc.sample_rate as f32, usize::from(sc.channels));
        let mut phase = 0f32;
        let tone = out
            .build_output_stream(
                sc,
                move |buf: &mut [f32], _: &cpal::OutputCallbackInfo| {
                    for frame in buf.chunks_mut(ch) {
                        let v = (phase * std::f32::consts::TAU).sin() * 0.1;
                        frame.fill(v);
                        phase = (phase + 440.0 / rate) % 1.0;
                    }
                },
                |e| panic!("tone error: {e}"),
                None,
            )
            .unwrap();
        tone.play().unwrap();
        let (count, with_tone) = loopback_mean_level(1500);
        drop(tone);
        println!("loopback chunks: {count}, mean level {with_tone:.2} (without tone {baseline:.2})");
        assert!(count >= 10, "got {count}");
        assert!(
            with_tone > baseline + 0.05,
            "loopback did not hear the tone ({with_tone:.2} vs {baseline:.2} without it)"
        );
    }
}

/// Stream notices that do not stop capture: glitches (xrun), automatic rerouting to a new
/// default device, and missing realtime priority.
fn is_benign(kind: cpal::ErrorKind) -> bool {
    matches!(
        kind,
        cpal::ErrorKind::Xrun | cpal::ErrorKind::DeviceChanged | cpal::ErrorKind::RealtimeDenied
    )
}

/// Converts any supported raw buffer to f32 in [-1, 1]. Returns false for unknown formats.
fn to_f32(data: &Data, out: &mut Vec<f32>) -> bool {
    out.clear();
    match data.sample_format() {
        SampleFormat::F32 => match data.as_slice::<f32>() {
            Some(s) => out.extend_from_slice(s),
            None => return false,
        },
        SampleFormat::I16 => match data.as_slice::<i16>() {
            Some(s) => out.extend(s.iter().map(|&v| f32::from(v) / 32768.0)),
            None => return false,
        },
        SampleFormat::I32 => match data.as_slice::<i32>() {
            Some(s) => out.extend(s.iter().map(|&v| v as f32 / 2_147_483_648.0)),
            None => return false,
        },
        _ => return false,
    }
    true
}
