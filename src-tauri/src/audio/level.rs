//! Meter level for the UI: RMS in dBFS mapped linearly from −60 dB (0.0) to 0 dB (1.0).

const FLOOR_DB: f32 = -60.0;

pub fn level(samples: &[i16]) -> f32 {
    if samples.is_empty() {
        return 0.0;
    }
    let sum_sq: f64 = samples.iter().map(|&s| f64::from(s) * f64::from(s)).sum();
    let rms = (sum_sq / samples.len() as f64).sqrt() / 32768.0;
    if rms <= 0.0 {
        return 0.0;
    }
    let db = 20.0 * rms.log10() as f32;
    ((db - FLOOR_DB) / -FLOOR_DB).clamp(0.0, 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn silence_level_zero() {
        assert_eq!(level(&[0; 1600]), 0.0);
        assert_eq!(level(&[]), 0.0);
    }

    #[test]
    fn full_scale_level_one() {
        assert!((level(&[32767; 1600]) - 1.0).abs() < 0.01);
    }

    #[test]
    fn minus_30db_is_half() {
        let amp = (32768.0 * 10f32.powf(-30.0 / 20.0)) as i16;
        assert!((level(&vec![amp; 1600]) - 0.5).abs() < 0.01);
    }

    #[test]
    fn below_floor_is_zero() {
        assert_eq!(level(&[1; 1600]), 0.0);
    }
}
