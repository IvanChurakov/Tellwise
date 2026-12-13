//! Energy-based voice activity segmentation for local (non-streaming) recognisers.
//!
//! 16 kHz PCM16 is split into 20 ms frames. A frame is speech when its level is well above an
//! adaptive noise floor. An utterance starts after 60 ms of speech (with 200 ms of pre-roll so
//! first syllables are kept), ends after 600 ms of silence, and is force-split at 15 s so long
//! monologues still produce text.

use std::collections::VecDeque;

pub const FRAME: usize = 320; // 20 ms at 16 kHz
const START_FRAMES: usize = 3; // 60 ms of speech to start
const END_SILENCE_FRAMES: usize = 30; // 600 ms of silence to end
const PRE_ROLL_FRAMES: usize = 10; // 200 ms kept before the start
pub const MAX_UTTERANCE_SAMPLES: usize = 16_000 * 15;
const MARGIN_DB: f32 = 12.0;
/// Absolute floor for speech. Loopback follows the system volume, so a call at a low volume
/// can arrive around -60 dBFS; real background noise is handled by the relative margin.
const ABS_MIN_DB: f32 = -72.0;

#[derive(Debug, Clone, PartialEq)]
pub enum VadEvent {
    Started,
    /// A finished utterance. `forced` = cut at the length limit while speech continues.
    Ended { audio: Vec<i16>, forced: bool },
}

/// Noise floor = quietest frame of the last 5 s ("minimum statistics"): it follows a fan
/// turning on, yet speech cannot raise it because speech always has quiet gaps between words.
const NOISE_WINDOW_FRAMES: usize = 250;
const CALIBRATION_FRAMES: usize = 25;

pub struct Segmenter {
    pending: Vec<i16>,
    recent_db: VecDeque<f32>,
    pre_roll: VecDeque<Vec<i16>>,
    speech_run: usize,
    silence_run: usize,
    utterance: Option<Vec<i16>>,
}

impl Default for Segmenter {
    fn default() -> Self {
        Self::new()
    }
}

impl Segmenter {
    pub fn new() -> Self {
        Self {
            pending: Vec::with_capacity(FRAME * 2),
            recent_db: VecDeque::with_capacity(NOISE_WINDOW_FRAMES),
            pre_roll: VecDeque::with_capacity(PRE_ROLL_FRAMES),
            speech_run: 0,
            silence_run: 0,
            utterance: None,
        }
    }

    pub fn push(&mut self, samples: &[i16]) -> Vec<VadEvent> {
        self.pending.extend_from_slice(samples);
        let mut events = Vec::new();
        let full = self.pending.len() / FRAME * FRAME;
        let frames: Vec<Vec<i16>> = self.pending[..full].chunks(FRAME).map(<[i16]>::to_vec).collect();
        self.pending.drain(..full);
        for frame in frames {
            self.process_frame(frame, &mut events);
        }
        events
    }

    /// Audio of the utterance in progress, if any.
    pub fn current(&self) -> Option<&[i16]> {
        self.utterance.as_deref()
    }

    /// Ends the utterance in progress (used when the stream stops).
    pub fn flush(&mut self) -> Option<Vec<i16>> {
        self.speech_run = 0;
        self.silence_run = 0;
        self.utterance.take()
    }

    fn process_frame(&mut self, frame: Vec<i16>, events: &mut Vec<VadEvent>) {
        let db = frame_db(&frame);
        if self.recent_db.len() == NOISE_WINDOW_FRAMES {
            self.recent_db.pop_front();
        }
        self.recent_db.push_back(db);
        let noise_db = self.recent_db.iter().copied().fold(f32::INFINITY, f32::min).max(-90.0);
        // The first half second only calibrates the noise floor.
        let calibrated = self.recent_db.len() >= CALIBRATION_FRAMES;
        let speech = calibrated && db > (noise_db + MARGIN_DB).max(ABS_MIN_DB);

        let Some(utterance) = self.utterance.as_mut() else {
            if speech {
                self.speech_run += 1;
            } else {
                self.speech_run = 0;
            }
            if self.pre_roll.len() == PRE_ROLL_FRAMES {
                self.pre_roll.pop_front();
            }
            self.pre_roll.push_back(frame);
            if self.speech_run >= START_FRAMES {
                self.utterance = Some(self.pre_roll.drain(..).flatten().collect());
                self.silence_run = 0;
                self.speech_run = 0;
                events.push(VadEvent::Started);
            }
            return;
        };

        utterance.extend_from_slice(&frame);
        if speech {
            self.silence_run = 0;
        } else {
            self.silence_run += 1;
        }

        if self.silence_run >= END_SILENCE_FRAMES {
            let audio = self.utterance.take().unwrap_or_default();
            self.silence_run = 0;
            events.push(VadEvent::Ended { audio, forced: false });
        } else if utterance.len() >= MAX_UTTERANCE_SAMPLES {
            let rest = utterance.split_off(MAX_UTTERANCE_SAMPLES);
            let audio = std::mem::replace(utterance, rest);
            events.push(VadEvent::Ended { audio, forced: true });
        }
    }
}

fn frame_db(frame: &[i16]) -> f32 {
    let sum_sq: f64 = frame.iter().map(|&s| f64::from(s) * f64::from(s)).sum();
    let rms = (sum_sq / frame.len().max(1) as f64).sqrt() / 32768.0;
    if rms <= 1e-9 { -100.0 } else { 20.0 * rms.log10() as f32 }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(ms: usize, amp: f32) -> Vec<i16> {
        (0..ms * 16)
            .map(|i| ((i as f32 * 0.07).sin() * amp * 32767.0) as i16)
            .collect()
    }

    fn silence(ms: usize) -> Vec<i16> {
        vec![0; ms * 16]
    }

    /// Deterministic low-level noise (~ -50 dBFS).
    fn noise(ms: usize) -> Vec<i16> {
        let mut x: u32 = 12345;
        (0..ms * 16)
            .map(|_| {
                x = x.wrapping_mul(1_103_515_245).wrapping_add(12_345);
                ((x >> 16) as i16 % 200) - 100
            })
            .collect()
    }

    fn run(s: &mut Segmenter, parts: &[Vec<i16>]) -> Vec<VadEvent> {
        // Feed in 100 ms chunks like the capture pipeline does.
        let all: Vec<i16> = parts.concat();
        all.chunks(1600).flat_map(|c| s.push(c)).collect()
    }

    #[test]
    fn silence_produces_nothing() {
        let mut s = Segmenter::new();
        assert!(run(&mut s, &[silence(3000)]).is_empty());
        assert!(s.current().is_none());
    }

    #[test]
    fn steady_low_noise_is_not_speech() {
        let mut s = Segmenter::new();
        assert!(run(&mut s, &[noise(5000)]).is_empty());
    }

    #[test]
    fn burst_then_silence_is_one_utterance() {
        let mut s = Segmenter::new();
        let events = run(&mut s, &[silence(500), tone(1000, 0.3), silence(1000)]);
        assert_eq!(events.len(), 2, "{events:?}");
        assert_eq!(events[0], VadEvent::Started);
        match &events[1] {
            VadEvent::Ended { audio, forced } => {
                assert!(!forced);
                let ms = audio.len() / 16;
                // 1000 ms speech + up to 200 ms pre-roll + 600 ms hangover.
                assert!((1500..=1900).contains(&ms), "{ms} ms");
            }
            other => panic!("{other:?}"),
        }
        assert!(s.current().is_none());
    }

    #[test]
    fn current_exposes_utterance_in_progress() {
        let mut s = Segmenter::new();
        run(&mut s, &[silence(600), tone(800, 0.3)]);
        let ms = s.current().expect("speaking").len() / 16;
        assert!(ms >= 800, "{ms}");
    }

    #[test]
    fn click_shorter_than_start_threshold_is_ignored() {
        let mut s = Segmenter::new();
        assert!(run(&mut s, &[silence(500), tone(40, 0.5), silence(1000)]).is_empty());
    }

    #[test]
    fn short_pause_does_not_split() {
        let mut s = Segmenter::new();
        let events =
            run(&mut s, &[tone(700, 0.3), silence(300), tone(700, 0.3), silence(1000)]);
        assert_eq!(events.iter().filter(|e| matches!(e, VadEvent::Ended { .. })).count(), 1);
    }

    /// Speech-like signal: 250 ms "syllables" separated by 50 ms gaps.
    fn syllables(ms: usize) -> Vec<i16> {
        (0..ms / 300).flat_map(|_| [tone(250, 0.3), silence(50)].concat()).collect()
    }

    #[test]
    fn steady_tone_becomes_background() {
        // A constant hum is not speech forever: once it is the quietest thing in the window it
        // turns into the noise floor and the utterance ends.
        let mut s = Segmenter::new();
        let events = run(&mut s, &[silence(1_000), tone(8_000, 0.3)]);
        assert!(matches!(events.last(), Some(VadEvent::Ended { forced: false, .. })), "{events:?}");
    }

    #[test]
    fn long_speech_is_force_split() {
        let mut s = Segmenter::new();
        let events = run(&mut s, &[silence(600), syllables(16_200)]);
        let ended: Vec<_> = events
            .iter()
            .filter_map(|e| match e {
                VadEvent::Ended { audio, forced } => Some((audio.len(), *forced)),
                _ => None,
            })
            .collect();
        assert_eq!(ended.len(), 1, "{events:?}");
        assert!(ended[0].1);
        assert_eq!(ended[0].0, MAX_UTTERANCE_SAMPLES);
        assert!(s.current().is_some(), "speech continues after the split");
    }

    #[test]
    fn quiet_loopback_speech_is_detected() {
        // Loopback follows the system volume; at a low volume speech arrives around -60 dBFS
        // over digital silence and must still count as speech.
        let mut s = Segmenter::new();
        let events = run(&mut s, &[silence(600), tone(1000, 0.0014), silence(1000)]);
        assert_eq!(events.first(), Some(&VadEvent::Started), "{events:?}");
        assert!(matches!(events.last(), Some(VadEvent::Ended { forced: false, .. })));
    }

    #[test]
    fn speech_over_noise_is_detected() {
        let mut s = Segmenter::new();
        let mut speech = tone(1000, 0.2);
        for (a, b) in speech.iter_mut().zip(noise(1000)) {
            *a = a.saturating_add(b);
        }
        let events = run(&mut s, &[noise(2000), speech, noise(1500)]);
        assert_eq!(events.first(), Some(&VadEvent::Started));
        assert!(matches!(events.last(), Some(VadEvent::Ended { forced: false, .. })));
    }

    #[test]
    fn flush_returns_partial_utterance() {
        let mut s = Segmenter::new();
        run(&mut s, &[silence(600), tone(500, 0.3)]);
        let audio = s.flush().expect("utterance");
        assert!(audio.len() >= 500 * 16);
        assert!(s.current().is_none());
        assert!(s.flush().is_none());
    }
}
