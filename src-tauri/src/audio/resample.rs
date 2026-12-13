//! Streaming downmix + resampler to 16 kHz mono i16.
//!
//! Speech-grade quality is enough for STT: a box filter of length ⌊in/out⌋ as anti-aliasing,
//! then linear interpolation at exact rational positions (k · in / out), so there is no drift
//! over hours and the output does not depend on how the input is split into callbacks.

use std::collections::VecDeque;

use super::TARGET_RATE;

pub struct Resampler {
    channels: usize,
    in_rate: u64,
    out_rate: u64,
    box_len: usize,
    window: VecDeque<f32>,
    /// Index of the next filtered input sample.
    in_index: u64,
    /// Index of the next output sample.
    out_index: u64,
    last: f32,
}

impl Resampler {
    pub fn new(in_rate: u32, channels: u16) -> Self {
        let in_rate = u64::from(in_rate.max(1));
        let out_rate = u64::from(TARGET_RATE);
        let box_len = usize::try_from((in_rate / out_rate).max(1)).unwrap_or(1);
        Self {
            channels: usize::from(channels.max(1)),
            in_rate,
            out_rate,
            box_len,
            window: VecDeque::from(vec![0.0; box_len]),
            in_index: 0,
            out_index: 0,
            last: 0.0,
        }
    }

    /// Consumes interleaved f32 frames and appends resampled mono PCM16 to `out`.
    /// A trailing partial frame is ignored.
    pub fn process(&mut self, interleaved: &[f32], out: &mut Vec<i16>) {
        for frame in interleaved.chunks_exact(self.channels) {
            let mono = downmix(frame);
            let filtered = self.filter(mono);
            let i = self.in_index;
            // Emit every output sample whose position k·in/out lies in (i−1, i].
            while self.out_index * self.in_rate <= i * self.out_rate {
                let pos_num = self.out_index * self.in_rate; // position · out_rate
                let frac = if i == 0 {
                    1.0
                } else {
                    (pos_num - (i - 1) * self.out_rate) as f32 / self.out_rate as f32
                };
                let y = self.last + (filtered - self.last) * frac;
                out.push(to_i16(y));
                self.out_index += 1;
            }
            self.last = filtered;
            self.in_index += 1;
        }
    }

    fn filter(&mut self, x: f32) -> f32 {
        if self.box_len == 1 {
            return x;
        }
        self.window.pop_front();
        self.window.push_back(x);
        // Summing the short window each time avoids running-sum float drift over hours.
        self.window.iter().sum::<f32>() / self.box_len as f32
    }
}

/// Mono mix for speech. Surround layouts (WASAPI order FL, FR, FC, …) use the front pair plus
/// the centre (dialogue); rear, side and LFE channels are ignored. Averaging every channel
/// would make a call that only plays on the front pair 12 dB quieter on a 7.1 device.
fn downmix(frame: &[f32]) -> f32 {
    match frame {
        [m] => *m,
        [l, r] => (l + r) / 2.0,
        [l, r, c, ..] => (l + r) / 2.0 + c * 0.7,
        [] => 0.0,
    }
}

fn to_i16(x: f32) -> i16 {
    (x.clamp(-1.0, 1.0) * 32767.0).round() as i16
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(rate: u32, ch: u16, input: &[f32]) -> Vec<i16> {
        let mut r = Resampler::new(rate, ch);
        let mut out = Vec::new();
        r.process(input, &mut out);
        out
    }

    #[test]
    fn passthrough_16k_mono() {
        let input: Vec<f32> = (0..100).map(|i| (i as f32 / 100.0) - 0.5).collect();
        let out = run(16_000, 1, &input);
        let expected: Vec<i16> = input.iter().map(|x| (x * 32767.0).round() as i16).collect();
        assert_eq!(out, expected);
    }

    #[test]
    fn downsample_48k_count() {
        assert_eq!(run(48_000, 1, &vec![0.0; 4_800]).len(), 1_600);
    }

    #[test]
    fn downsample_44k1_count() {
        let n = run(44_100, 1, &vec![0.0; 44_100]).len();
        assert!((15_999..=16_001).contains(&n), "{n}");
    }

    #[test]
    fn chunking_invariant() {
        let input: Vec<f32> = (0..9_600).map(|i| ((i as f32) * 0.013).sin() * 0.7).collect();
        let whole = run(48_000, 2, &input);
        let mut r = Resampler::new(48_000, 2);
        let mut pieces = Vec::new();
        for chunk in input.chunks(14) {
            r.process(chunk, &mut pieces);
        }
        assert_eq!(whole, pieces);
    }

    #[test]
    fn stereo_downmix() {
        // L = 0.5, R = -0.5 → silence; L = R = 0.5 → 0.5.
        let cancel: Vec<f32> = (0..200).flat_map(|_| [0.5, -0.5]).collect();
        assert!(run(16_000, 2, &cancel).iter().all(|&s| s == 0));
        let same: Vec<f32> = (0..200).flat_map(|_| [0.5, 0.5]).collect();
        assert!(run(16_000, 2, &same).iter().all(|&s| s == 16_384));
    }

    #[test]
    fn surround_front_pair_keeps_full_level() {
        // 7.1 (FL FR FC LFE BL BR SL SR) with a voice call on the front pair only, as virtual
        // surround devices deliver it; averaging all 8 channels would make it 12 dB quieter.
        let frame = [0.5, 0.5, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0];
        let input: Vec<f32> = (0..200).flat_map(|_| frame).collect();
        assert!(run(16_000, 8, &input).iter().all(|&s| s == 16_384));
    }

    #[test]
    fn surround_centre_dialogue_is_kept() {
        let frame = [0.0, 0.0, 0.5, 0.0, 0.0, 0.0];
        let input: Vec<f32> = (0..200).flat_map(|_| frame).collect();
        let out = run(16_000, 6, &input);
        assert!(out.iter().all(|&s| (s - 11_469).abs() <= 1), "{:?}", &out[..3]); // 0.5 · 0.7
    }

    #[test]
    fn dc_level_preserved() {
        let out = run(48_000, 1, &vec![0.5; 4_800]);
        assert!(out[10..].iter().all(|&s| (s - 16_384).abs() <= 1), "{:?}", &out[..12]);
    }

    #[test]
    fn sine_1khz_amplitude_preserved() {
        let input: Vec<f32> = (0..48_000)
            .map(|i| (2.0 * std::f32::consts::PI * 1_000.0 * i as f32 / 48_000.0).sin() * 0.8)
            .collect();
        let out = run(48_000, 1, &input);
        let peak = u32::from(out[100..].iter().map(|s| s.unsigned_abs()).max().unwrap());
        let expected = (0.8 * 32767.0) as u32;
        assert!(peak > expected * 95 / 100 && peak <= expected + 50, "peak {peak}");
    }

    #[test]
    fn clips_instead_of_wrapping() {
        let out = run(16_000, 1, &[2.0, -2.0]);
        assert_eq!(out, vec![32767, -32767]);
    }

    #[test]
    fn target_rate_is_16k() {
        assert_eq!(TARGET_RATE, 16_000);
    }
}
