//! Echo without headphones: the microphone hears the other person from the speakers, and the same
//! words appear twice. Loudness over time tells echo from speech: an echo rises and falls with
//! the call audio a moment later, the user's own voice does not. Whole utterances are judged, so
//! nothing is ever cut out of the middle of what the user says.

use crate::stt::Speaker;

use super::TARGET_RATE;

/// 20 ms.
const FRAME: usize = TARGET_RATE as usize / 50;
const FRAME_MS: u64 = 20;
/// 30 s of history per channel; utterances are cut at 15 s.
const SLOTS: usize = 1_500;
const MAX_WINDOW: usize = 1_000;
/// Shorter windows match by chance too easily.
const MIN_WINDOW: usize = 75;
/// How far the microphone may run behind the call audio (or ahead of it, when buffers differ).
const LAGS: std::ops::RangeInclusive<i64> = -15..=50;
/// Quieter than this below the loudest moment is silence.
const RANGE_DB: f32 = 35.0;
/// Real echoes measured 0.82–0.97 (see `live_echo`). Unrelated speech reaches 0.85 in 1 of 100
/// stretches of 1.5 s, but hardly 0.6 in 4.5 s, so short stretches must match better.
const LONG: (f32, f32) = (4.0, 0.65);
const SHORT: (f32, f32) = (1.5, 0.85);
/// Share of the loud microphone frames that may have no call audio behind them.
const MAX_OWN_SPEECH: f32 = 0.25;
const SILENT_DB: f32 = -100.0;
/// Call audio quieter than this cannot come back through the air.
const AUDIBLE_DB: f32 = -60.0;

/// Loudness of one channel, one value per 20 ms slot of a shared clock.
struct Track {
    db: Vec<(u64, f32)>,
    next: u64,
}

impl Track {
    fn new() -> Self {
        Self { db: vec![(u64::MAX, SILENT_DB); SLOTS], next: 0 }
    }

    /// `end_ms`: when the last sample was captured.
    fn push(&mut self, samples: &[i16], end_ms: u64) {
        let frames = (samples.len() / FRAME) as u64;
        let first = (end_ms / FRAME_MS + 1).saturating_sub(frames);
        // Chunks arrive with a little jitter; only a real gap moves the clock.
        if self.next.abs_diff(first) > 10 {
            self.next = first;
        }
        for frame in samples.as_chunks::<FRAME>().0 {
            let slot = self.next;
            self.db[slot as usize % SLOTS] = (slot, loudness(frame));
            self.next += 1;
        }
    }

    fn at(&self, slot: i64) -> f32 {
        let Ok(slot) = u64::try_from(slot) else { return SILENT_DB };
        let (stored, db) = self.db[slot as usize % SLOTS];
        if stored == slot { db } else { SILENT_DB }
    }

    /// Loudness of `len` slots from `from`, smoothed over three.
    fn window(&self, from: i64, len: usize) -> Vec<f32> {
        (0..len as i64).map(|n| (-1..=1).map(|d| self.at(from + n + d)).sum::<f32>() / 3.0).collect()
    }
}

fn loudness(frame: &[i16]) -> f32 {
    let power: f64 = frame.iter().map(|&s| f64::from(s) * f64::from(s)).sum::<f64>() / frame.len() as f64;
    let rms = power.sqrt() / 32768.0;
    if rms <= 1e-5 { SILENT_DB } else { 20.0 * rms.log10() as f32 }
}

/// Pearson correlation; 0 when either side is constant.
fn correlation(a: &[f32], b: &[f32]) -> f32 {
    let n = a.len() as f32;
    let (ma, mb) = (a.iter().sum::<f32>() / n, b.iter().sum::<f32>() / n);
    let (mut ab, mut aa, mut bb) = (0.0, 0.0, 0.0);
    for (x, y) in a.iter().zip(b) {
        let (dx, dy) = (x - ma, y - mb);
        ab += dx * dy;
        aa += dx * dx;
        bb += dy * dy;
    }
    if aa < 1.0 || bb < 1.0 { 0.0 } else { ab / (aa * bb).sqrt() }
}

fn required(seconds: f32) -> f32 {
    let part = ((seconds - SHORT.0) / (LONG.0 - SHORT.0)).clamp(0.0, 1.0);
    SHORT.1 + (LONG.1 - SHORT.1) * part
}

/// How well the microphone follows the call audio.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Match {
    pub correlation: f32,
    /// The least correlation that counts for a stretch this long.
    pub required: f32,
    pub lag_ms: i64,
    /// Share of the loud microphone frames with no call audio behind them.
    pub own_speech: f32,
}

impl Match {
    pub fn is_echo(&self) -> bool {
        self.correlation >= self.required && self.own_speech <= MAX_OWN_SPEECH
    }
}

pub struct EchoGuard {
    me: Track,
    them: Track,
}

impl Default for EchoGuard {
    fn default() -> Self {
        Self { me: Track::new(), them: Track::new() }
    }
}

impl EchoGuard {
    pub fn push(&mut self, speaker: Speaker, samples: &[i16], end_ms: u64) {
        match speaker {
            Speaker::Me => self.me.push(samples, end_ms),
            Speaker::Them => self.them.push(samples, end_ms),
        }
    }

    /// Compares the microphone between two moments with the call audio. `None` if the call was
    /// silent or the stretch is empty.
    pub fn compare(&self, from_ms: u64, to_ms: u64) -> Option<Match> {
        let to = (to_ms / FRAME_MS).min(self.me.next) as i64;
        let len = (to - (from_ms / FRAME_MS) as i64).clamp(MIN_WINDOW as i64, MAX_WINDOW as i64) as usize;
        let from = to - len as i64;
        let clip = |v: Vec<f32>| {
            let floor = v.iter().copied().fold(SILENT_DB, f32::max) - RANGE_DB;
            (v.iter().map(|x| x.max(floor)).collect::<Vec<_>>(), floor)
        };
        let (me, me_floor) = clip(self.me.window(from, len));
        if me_floor + RANGE_DB <= SILENT_DB {
            return None;
        }
        let best = LAGS
            .map(|lag| {
                let (them, them_floor) = clip(self.them.window(from - lag, len));
                (lag, correlation(&me, &them), them, them_floor)
            })
            .max_by(|a, b| a.1.total_cmp(&b.1))?;
        let (lag, correlation, them, them_floor) = best;
        if them_floor + RANGE_DB < AUDIBLE_DB {
            return None;
        }
        let loud: Vec<bool> =
            me.iter().zip(&them).filter(|(m, _)| **m > me_floor + RANGE_DB / 2.0).map(|(_, t)| *t > them_floor + 5.0).collect();
        let own = loud.iter().filter(|covered| !**covered).count();
        let required = required((len as u64 * FRAME_MS) as f32 / 1000.0);
        Some(Match { correlation, required, lag_ms: lag * FRAME_MS as i64, own_speech: own as f32 / loud.len().max(1) as f32 })
    }

    pub fn is_echo(&self, from_ms: u64, to_ms: u64) -> bool {
        self.compare(from_ms, to_ms).is_some_and(|m| m.is_echo())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const T: u64 = 1_700_000_000_000;
    const CHUNK: usize = super::super::CHUNK_SAMPLES;

    /// Syllables and pauses of pseudo-random length and loudness.
    fn speech(seed: u32, ms: usize) -> Vec<i16> {
        let mut x = seed;
        let mut rnd = move |max: u32| {
            x = x.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (x >> 16) % max
        };
        let mut out = Vec::new();
        while out.len() < ms * 16 {
            let amp = [0.02, 0.1, 0.2, 0.4][rnd(4) as usize] * 32767.0;
            let len = (80 + rnd(180) as usize) * 16;
            out.extend((0..len).map(|i| ((i as f32 * 0.2).sin() * amp) as i16));
            let pause = [0, 40, 60, 350][rnd(4) as usize] * 16;
            out.extend(std::iter::repeat_n(0, pause));
        }
        out.truncate(ms * 16);
        out
    }

    fn delayed(voice: &[i16], ms: usize, gain: f32) -> Vec<i16> {
        let mut out = vec![0; ms * 16];
        out.extend(voice.iter().map(|s| (f32::from(*s) * gain) as i16));
        out.truncate(voice.len());
        out
    }

    fn mix(a: &[i16], b: &[i16]) -> Vec<i16> {
        a.iter().zip(b).map(|(x, y)| x.saturating_add(*y)).collect()
    }

    /// Room noise, so that the microphone is never digitally silent.
    fn noisy(voice: &[i16]) -> Vec<i16> {
        voice.iter().enumerate().map(|(i, s)| s.saturating_add(((i * 7919) % 61) as i16 - 30)).collect()
    }

    fn guard(me: &[i16], them: &[i16]) -> EchoGuard {
        let mut g = EchoGuard::default();
        for (n, c) in me.as_chunks::<CHUNK>().0.iter().enumerate() {
            g.push(Speaker::Me, c, T + (n as u64 + 1) * 100 + [0, 7, 3][n % 3]);
        }
        for (n, c) in them.as_chunks::<CHUNK>().0.iter().enumerate() {
            g.push(Speaker::Them, c, T + (n as u64 + 1) * 100 + [5, 0, 9][n % 3]);
        }
        g
    }

    #[test]
    fn a_quieter_delayed_copy_is_an_echo() {
        let them = speech(1, 6_000);
        for (delay, gain) in [(0, 0.5), (60, 0.1), (240, 0.05), (700, 0.3)] {
            let g = guard(&noisy(&delayed(&them, delay, gain)), &them);
            let m = g.compare(T, T + 6_000).unwrap();
            assert!(m.is_echo(), "{delay} ms: {m:?}");
            assert!((m.lag_ms - delay as i64).abs() <= 60, "{delay} ms: {m:?}");
        }
    }

    #[test]
    fn own_speech_is_never_an_echo() {
        let quiet = vec![0; 6_000 * 16];
        for seed in 2..40 {
            let (me, them) = (speech(seed, 6_000), speech(seed + 100, 6_000));
            for ms in [2_000, 3_000, 6_000] {
                assert!(!guard(&noisy(&me), &them).is_echo(T + 6_000 - ms, T + 6_000), "both talk for {ms} ms, seed {seed}");
            }
            assert!(!guard(&noisy(&me), &quiet).is_echo(T, T + 6_000), "they are silent, seed {seed}");
        }
    }

    #[test]
    fn speaking_over_the_echo_is_kept() {
        for seed in 2..20 {
            let them = speech(seed, 6_000);
            let me = mix(&speech(seed + 200, 6_000), &delayed(&them, 80, 0.1));
            assert!(!guard(&noisy(&me), &them).is_echo(T, T + 6_000), "seed {seed}");
        }
    }

    #[test]
    fn an_answer_right_after_the_question_is_kept() {
        // The question's echo is at the start of the window, then the user answers.
        let mut them = speech(5, 2_000);
        them.resize(8_000 * 16, 0);
        let mut me = vec![0; 2_200 * 16];
        me.extend(speech(9, 5_800));
        let me = mix(&me, &delayed(&them, 80, 0.1));
        assert!(!guard(&noisy(&me), &them).is_echo(T + 1_500, T + 8_000));
    }

    #[test]
    fn nothing_heard_is_no_echo() {
        let g = EchoGuard::default();
        assert!(!g.is_echo(T, T + 5_000));
        assert!(!g.is_echo(0, 0));
    }
}

#[cfg(test)]
mod live_tests {
    //! Prints how the microphone follows the speakers:
    //! `IH_MIC=<id> IH_OUT=<id> cargo test --lib live_echo -- --ignored --nocapture`,
    //! with speech playing on that output meanwhile.
    use super::*;
    use crate::audio::capture::{Source, start};

    #[test]
    #[ignore = "needs speakers, a microphone and something playing"]
    fn live_echo() {
        let (me_tx, mut me_rx) = tokio::sync::mpsc::channel(400);
        let (them_tx, mut them_rx) = tokio::sync::mpsc::channel(400);
        let began = crate::transcript::now_ms();
        let me = start(Source::Microphone(std::env::var("IH_MIC").ok()), me_tx, |e| panic!("{e}")).unwrap();
        let them = start(Source::Loopback(std::env::var("IH_OUT").ok()), them_tx, |e| panic!("{e}")).unwrap();
        std::thread::sleep(std::time::Duration::from_secs(14));
        drop((me, them));
        let mut g = EchoGuard::default();
        while let Ok(c) = me_rx.try_recv() {
            g.push(Speaker::Me, &c.samples, c.at_ms);
        }
        while let Ok(c) = them_rx.try_recv() {
            g.push(Speaker::Them, &c.samples, c.at_ms);
        }
        for from in (0..12_000).step_by(1_000) {
            for len in [1_500, 3_000, 6_000] {
                if from + len <= 14_000 {
                    println!("{from:>6} +{len}: {:?}", g.compare(began + from, began + from + len));
                }
            }
        }
    }
}
