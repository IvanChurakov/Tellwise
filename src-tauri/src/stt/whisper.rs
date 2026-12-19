//! Local Whisper (whisper.cpp) provider with pseudo-streaming.
//!
//! Whisper transcribes whole clips, so the voice-activity segmenter cuts speech into utterances.
//! While someone speaks, the utterance so far is re-decoded about once a second (interim text,
//! with a shortened encoder window for speed); when they pause, the whole utterance is decoded
//! once more as the final result. The events match the streaming providers, so the transcript
//! and answer triggers do not care which provider runs.

use std::sync::{Arc, Mutex};

use tokio::sync::{mpsc, oneshot};
use whisper_rs::{FullParams, SamplingStrategy, WhisperContext, WhisperState};

use super::{
    SessionFuture, SttEvent, SttLanguage, SttProvider,
    cleanup::clean_transcript,
    vad::{Segmenter, VadEvent},
};

const RATE: usize = 16_000;
/// Re-decode the utterance in progress after this much new audio.
const INTERIM_STEP: usize = RATE;
/// No interim text before this much speech (too little context to be useful).
const INTERIM_MIN: usize = RATE * 4 / 5;
/// whisper.cpp rejects clips shorter than 1 s; pad with silence up to this.
const MIN_CLIP: usize = RATE + RATE / 10;
/// Segments Whisper itself rates as probably silence are dropped.
const NO_SPEECH_MAX: f32 = 0.6;
const THREADS: i32 = 4;

/// One decoder state shared by both channels. A state holds ~850 MB of buffers, and a
/// decode takes ~0.3 s on the GPU, so taking turns costs far less than a second state.
pub struct SharedWhisper {
    // Keeps the model alive for as long as the state that points into it.
    _ctx: Arc<WhisperContext>,
    state: Mutex<WhisperState>,
}

impl SharedWhisper {
    /// Blocking (allocates GPU buffers).
    pub fn new(ctx: Arc<WhisperContext>) -> Result<Arc<Self>, String> {
        let state = ctx.create_state().map_err(|e| crate::i18n::tf("whisper.err_start", &[("e", &e)]))?;
        Ok(Arc::new(Self { _ctx: ctx, state: Mutex::new(state) }))
    }
}

pub struct WhisperProvider {
    shared: Arc<SharedWhisper>,
    vad_model: Option<String>,
}

impl WhisperProvider {
    /// `vad_model`: Silero model path; without it non-speech audio reaches the decoder.
    pub fn new(shared: Arc<SharedWhisper>, vad_model: Option<String>) -> Self {
        if vad_model.is_none() {
            log::warn!("Silero VAD model missing: Whisper may invent text on music or noise");
        }
        Self { shared, vad_model }
    }
}

/// Per-session decoding options.
struct Decoder {
    language: SttLanguage,
    vad_model: Option<String>,
}

impl SttProvider for WhisperProvider {
    fn name(&self) -> &'static str {
        "Whisper"
    }

    fn session(
        &self,
        language: SttLanguage,
        mut audio: mpsc::Receiver<Vec<i16>>,
        events: mpsc::UnboundedSender<SttEvent>,
    ) -> SessionFuture {
        let shared = self.shared.clone();
        let decoder = Decoder { language, vad_model: self.vad_model.clone() };
        Box::pin(async move {
            let (pcm_tx, pcm_rx) = std::sync::mpsc::channel::<Vec<i16>>();
            let (done_tx, done_rx) = oneshot::channel::<()>();
            let spawned = std::thread::Builder::new().name("whisper-stt".into()).spawn(move || {
                run(&shared, &decoder, pcm_rx, &events);
                let _ = done_tx.send(());
            });
            if let Err(e) = spawned {
                log::error!("cannot start Whisper thread: {e}");
                return;
            }
            // WASAPI loopback delivers nothing while nothing plays, so the segmenter would
            // never see the pause that ends a phrase. Missing audio is filled with silence.
            loop {
                match tokio::time::timeout(GAP_FILL_AFTER, audio.recv()).await {
                    Ok(Some(chunk)) => {
                        if pcm_tx.send(chunk).is_err() {
                            break;
                        }
                    }
                    Ok(None) => break,
                    Err(_) => {
                        if pcm_tx.send(vec![0; gap_samples()]).is_err() {
                            break;
                        }
                    }
                }
            }
            drop(pcm_tx);
            let _ = done_rx.await;
        })
    }
}

/// No audio for this long means the source paused (capture delivers every ~100 ms).
const GAP_FILL_AFTER: std::time::Duration = std::time::Duration::from_millis(400);

fn gap_samples() -> usize {
    RATE * GAP_FILL_AFTER.as_millis() as usize / 1000
}

#[derive(Clone, Copy, PartialEq)]
enum Pass {
    Interim,
    Final,
}

fn run(
    shared: &SharedWhisper,
    decoder: &Decoder,
    audio: std::sync::mpsc::Receiver<Vec<i16>>,
    events: &mpsc::UnboundedSender<SttEvent>,
) {
    let emit = |e: SttEvent| {
        let _ = events.send(e);
    };
    let lock = || shared.state.lock().unwrap_or_else(|p| p.into_inner());
    emit(SttEvent::Connected);

    let mut segmenter = Segmenter::new();
    let mut interim_at = 0usize;
    // Utterance language in auto mode, detected on the first interim pass.
    let mut utterance_lang: Option<&'static str> = None;
    // Block for the next chunk, then take everything already queued: if decoding is slower
    // than real time, interim updates simply become less frequent.
    while let Ok(first) = audio.recv() {
        let mut vad_events = segmenter.push(&first);
        while let Ok(more) = audio.try_recv() {
            vad_events.extend(segmenter.push(&more));
        }
        for event in vad_events {
            match event {
                VadEvent::Started => {
                    log::debug!("whisper: speech started");
                    interim_at = 0;
                    utterance_lang = None;
                    emit(SttEvent::SpeechStarted);
                }
                VadEvent::Ended { audio, forced } => {
                    interim_at = 0;
                    utterance_lang = None;
                    // Finals wait for the shared state; they must not be lost.
                    let text =
                        decode_or_warn(&mut lock(), &audio, decoder, Pass::Final, None, &emit);
                    log::debug!(
                        "whisper: utterance {} ms -> {} chars",
                        audio.len() / 16,
                        text.chars().count()
                    );
                    emit(SttEvent::Transcript { text, is_final: true, speech_final: !forced });
                }
            }
        }
        if let Some(current) = segmenter.current()
            && current.len() >= INTERIM_MIN
            && current.len() >= interim_at + INTERIM_STEP
        {
            // Interim text is optional: if the other channel is decoding, try again with the
            // next chunk instead of waiting.
            let Ok(mut state) = shared.state.try_lock() else { continue };
            interim_at = current.len();
            let current = current.to_vec();
            if decoder.language == SttLanguage::Auto && utterance_lang.is_none() {
                utterance_lang = detect_language(&mut state, &to_f32_padded(&current)).ok();
            }
            let text =
                decode_or_warn(&mut state, &current, decoder, Pass::Interim, utterance_lang, &emit);
            drop(state);
            if !text.is_empty() {
                emit(SttEvent::Transcript { text, is_final: false, speech_final: false });
            }
        }
    }
    if let Some(rest) = segmenter.flush() {
        let text = decode_or_warn(&mut lock(), &rest, decoder, Pass::Final, None, &emit);
        emit(SttEvent::Transcript { text, is_final: true, speech_final: true });
    }
}

fn decode_or_warn(
    state: &mut WhisperState,
    pcm: &[i16],
    decoder: &Decoder,
    pass: Pass,
    known_lang: Option<&'static str>,
    emit: &impl Fn(SttEvent),
) -> String {
    match transcribe(state, pcm, decoder, pass, known_lang) {
        Ok(text) => text,
        Err(e) => {
            log::warn!("Whisper decode failed: {e}");
            if pass == Pass::Final {
                emit(SttEvent::Warning(format!("Whisper: {e}")));
            }
            String::new()
        }
    }
}

fn transcribe(
    state: &mut WhisperState,
    pcm: &[i16],
    decoder: &Decoder,
    pass: Pass,
    known_lang: Option<&'static str>,
) -> Result<String, whisper_rs::WhisperError> {
    let samples = to_f32_padded(pcm);
    let lang = match decoder.language {
        // Auto means one of the languages chosen for it: Whisper's free detection drifts to
        // Russian or Chinese on short or noisy clips, so only these are compared.
        SttLanguage::Auto => match known_lang {
            Some(l) => l,
            None => detect_language(state, &samples)?,
        },
        known => known.code().unwrap_or("en"),
    };
    decode(state, &samples, lang, decoder.vad_model.as_deref(), pass)
}

fn detect_language(
    state: &mut WhisperState,
    samples: &[f32],
) -> Result<&'static str, whisper_rs::WhisperError> {
    state.pcm_to_mel(samples, THREADS as usize)?;
    let (_, probs) = state.lang_detect(0, THREADS as usize)?;
    let p = |code: &str| {
        whisper_rs::get_lang_id(code)
            .and_then(|id| probs.get(usize::try_from(id).ok()?).copied())
            .unwrap_or(0.0)
    };
    // Whisper counts the two written forms of Norwegian apart; speech is the same.
    let chances: Vec<(&'static str, f32)> = super::auto()
        .into_iter()
        .filter_map(|l| l.code())
        .map(|c| (c, if c == "no" { p("no") + p("nn") } else { p(c) }))
        .collect();
    Ok(pick_language(&chances))
}

fn decode(
    state: &mut WhisperState,
    samples: &[f32],
    language: &str,
    vad_model: Option<&str>,
    pass: Pass,
) -> Result<String, whisper_rs::WhisperError> {
    let mut params = FullParams::new(SamplingStrategy::Greedy { best_of: 1 });
    params.set_language(Some(language));
    params.set_n_threads(THREADS);
    params.set_no_context(true);
    params.set_no_timestamps(true);
    params.set_suppress_blank(true);
    params.set_suppress_nst(true);
    params.set_print_special(false);
    params.set_print_progress(false);
    params.set_print_realtime(false);
    params.set_print_timestamps(false);
    params.set_temperature(0.0);
    if let Some(path) = vad_model {
        // Silero drops music, noise and other non-speech before the decoder ever sees it.
        params.set_vad_model_path(Some(path));
        params.enable_vad(true);
    }
    if pass == Pass::Interim {
        // Interim text only needs to be close: no temperature fallback, shorter encoder window.
        params.set_temperature_inc(0.0);
        params.set_audio_ctx(audio_ctx_for(samples.len()));
    }
    state.full(params, samples)?;
    let mut text = String::new();
    for segment in state.as_iter() {
        if segment.no_speech_probability() > NO_SPEECH_MAX {
            continue;
        }
        text.push_str(&segment.to_str_lossy()?);
    }
    Ok(clean_transcript(&text))
}

/// The likeliest; ties go to the earlier one.
fn pick_language(chances: &[(&'static str, f32)]) -> &'static str {
    let mut best = chances.first().copied().unwrap_or(("en", 0.0));
    for &c in chances.iter().skip(1) {
        if c.1 > best.1 {
            best = c;
        }
    }
    best.0
}

/// PCM16 → f32, padded with silence to the minimum clip length whisper.cpp accepts.
fn to_f32_padded(pcm: &[i16]) -> Vec<f32> {
    let mut out: Vec<f32> = pcm.iter().map(|&s| f32::from(s) / 32768.0).collect();
    if out.len() < MIN_CLIP {
        out.resize(MIN_CLIP, 0.0);
    }
    out
}

/// Encoder positions for a clip: 50 per second plus headroom, capped at the full 30 s window.
fn audio_ctx_for(samples: usize) -> i32 {
    let secs = samples as f32 / RATE as f32;
    ((secs * 50.0).ceil() as i32 + 128).clamp(384, 1500)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn short_clips_are_padded() {
        let out = to_f32_padded(&[16384; 100]);
        assert_eq!(out.len(), MIN_CLIP);
        assert_eq!(out[0], 0.5);
        assert_eq!(out[100], 0.0);
        assert_eq!(to_f32_padded(&vec![0; RATE * 3]).len(), RATE * 3);
    }

    #[test]
    fn audio_ctx_scales_and_clamps() {
        assert_eq!(audio_ctx_for(RATE), 384);
        assert_eq!(audio_ctx_for(RATE * 10), 628);
        assert_eq!(audio_ctx_for(RATE * 40), 1500);
    }

    #[test]
    fn auto_picks_the_likeliest_of_the_apps_languages() {
        let three = |uk, en, no| pick_language(&[("uk", uk), ("en", en), ("no", no)]);
        assert_eq!(three(0.6, 0.1, 0.2), "uk");
        assert_eq!(three(0.05, 0.3, 0.1), "en");
        assert_eq!(three(0.05, 0.3, 0.5), "no");
        assert_eq!(three(0.0, 0.0, 0.0), "uk");
        assert_eq!(three(0.0, 0.4, 0.4), "en");
        assert_eq!(pick_language(&[("en", 0.2), ("it", 0.7)]), "it");
        assert_eq!(pick_language(&[]), "en");
    }

    #[test]
    fn whisper_knows_every_language_code_used_here() {
        for code in ["uk", "en", "no", "nn", "it"] {
            assert!(whisper_rs::get_lang_id(code).is_some(), "{code}");
        }
    }

    #[test]
    fn gap_fill_is_longer_than_the_end_of_phrase_pause_needs_per_step() {
        assert_eq!(gap_samples(), 6_400);
    }
}

#[cfg(test)]
mod live_tests {
    //! Needs the downloaded models.
    //! `IH_TEST_WAV=<16 kHz mono PCM16 wav> IH_TEST_EXPECT=<word> cargo test --lib live_whisper -- --ignored --nocapture --test-threads=1`
    use super::*;
    use crate::stt::whisper_model;

    fn read_wav_16k_mono(path: &str) -> Vec<i16> {
        let bytes = std::fs::read(path).unwrap();
        let data = bytes.windows(4).position(|w| w == b"data").expect("no data chunk") + 8;
        bytes[data..].as_chunks::<2>().0.iter().map(|b| i16::from_le_bytes(*b)).collect()
    }

    fn decoder(language: SttLanguage) -> Decoder {
        let vad = whisper_model::vad_model_path().expect("Silero VAD model not downloaded");
        Decoder { language, vad_model: Some(vad.to_string_lossy().into_owned()) }
    }

    fn env_lang() -> SttLanguage {
        match std::env::var("IH_TEST_LANG").as_deref() {
            Ok("uk") => SttLanguage::Uk,
            Ok("en") => SttLanguage::En,
            Ok("no") => SttLanguage::No,
            Ok("it") => SttLanguage::It,
            _ => SttLanguage::Auto,
        }
    }

    /// 6 s of chords with a beat: tonal, loud, rhythmic, no speech.
    fn music() -> Vec<i16> {
        let notes = [261.6f32, 329.6, 392.0, 440.0, 349.2, 293.7];
        (0..RATE * 6)
            .map(|i| {
                let t = i as f32 / RATE as f32;
                let n = notes[(t * 2.5) as usize % notes.len()];
                let beat = if (t * 4.0).fract() < 0.1 { 0.4 } else { 0.0 };
                let v = (t * n * std::f32::consts::TAU).sin() * 0.25
                    + (t * n * 1.5 * std::f32::consts::TAU).sin() * 0.15
                    + beat * (t * 80.0 * std::f32::consts::TAU).sin();
                (v.clamp(-1.0, 1.0) * 32767.0) as i16
            })
            .collect()
    }

    #[test]
    #[ignore = "needs the downloaded model and a test WAV"]
    fn live_whisper_transcribes_wav() {
        let wav = std::env::var("IH_TEST_WAV").expect("IH_TEST_WAV");
        let expect = std::env::var("IH_TEST_EXPECT").unwrap_or_default().to_lowercase();
        let decoder = decoder(env_lang());
        println!("{}", whisper_rs::print_system_info());
        let t = std::time::Instant::now();
        let ctx = whisper_model::load(whisper_model::DEFAULT_MODEL).unwrap();
        println!("load + warm-up: {:?}", t.elapsed());
        let pcm = read_wav_16k_mono(&wav);
        let mut state = ctx.create_state().unwrap();
        for pass in [Pass::Interim, Pass::Final] {
            let t = std::time::Instant::now();
            let text = transcribe(&mut state, &pcm, &decoder, pass, None).unwrap();
            println!(
                "{} ({:.1} s audio) in {:?}: {text}",
                if pass == Pass::Final { "final" } else { "interim" },
                pcm.len() as f32 / RATE as f32,
                t.elapsed()
            );
            assert!(text.to_lowercase().contains(&expect), "{text}");
        }
    }

    #[test]
    #[ignore = "needs the downloaded models"]
    fn live_whisper_ignores_music() {
        let ctx = whisper_model::load(whisper_model::DEFAULT_MODEL).unwrap();
        let mut state = ctx.create_state().unwrap();
        for lang in [SttLanguage::Auto, SttLanguage::Uk] {
            let text = transcribe(&mut state, &music(), &decoder(lang), Pass::Final, None).unwrap();
            println!("music ({lang:?}) -> {text:?}");
            assert!(text.is_empty(), "invented text on music: {text}");
        }
    }

    #[tokio::test(flavor = "multi_thread")]
    #[ignore = "needs the downloaded model and a test WAV"]
    async fn live_session_closes_phrase_when_audio_stops() {
        // Loopback stops delivering audio when playback ends; the phrase must still close.
        let wav = std::env::var("IH_TEST_WAV").expect("IH_TEST_WAV");
        let ctx = tokio::task::spawn_blocking(|| whisper_model::load(whisper_model::DEFAULT_MODEL))
            .await
            .unwrap()
            .unwrap();
        let vad = whisper_model::vad_model_path().map(|p| p.to_string_lossy().into_owned());
        let provider = WhisperProvider::new(SharedWhisper::new(ctx).unwrap(), vad);
        let (atx, arx) = mpsc::channel(1000);
        let (etx, mut erx) = mpsc::unbounded_channel();
        let session = tokio::spawn(provider.session(env_lang(), arx, etx));
        let mut pcm = vec![0; RATE]; // calibration
        pcm.extend(read_wav_16k_mono(&wav));
        for c in pcm.chunks(1600) {
            atx.send(c.to_vec()).await.unwrap();
        }
        // Keep the sender open but send nothing, like an idle loopback device.
        let started = std::time::Instant::now();
        let mut finals = Vec::new();
        while started.elapsed() < std::time::Duration::from_secs(10) {
            match tokio::time::timeout(std::time::Duration::from_millis(200), erx.recv()).await {
                Ok(Some(SttEvent::Transcript { text, is_final: true, .. })) => {
                    println!("final after {:?}: {text}", started.elapsed());
                    finals.push(text);
                }
                Ok(Some(e)) => println!("{e:?}"),
                Ok(None) => break,
                Err(_) if !finals.is_empty() => break,
                Err(_) => {}
            }
        }
        assert!(!finals.is_empty(), "phrase never closed after audio stopped");
        drop(atx);
        session.await.unwrap();
    }
}
