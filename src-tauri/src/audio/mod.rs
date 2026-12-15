//! Audio capture and conditioning: device capture (cpal/WASAPI), downmix + resample to
//! 16 kHz mono PCM16, fixed-size chunking and level metering.

pub mod capture;
pub mod chunker;
pub mod echo;
pub mod level;
pub mod resample;

/// Sample rate sent to the STT provider.
pub const TARGET_RATE: u32 = 16_000;
/// 100 ms at 16 kHz.
pub const CHUNK_SAMPLES: usize = 1_600;

/// One chunk of conditioned audio plus its meter level (0–1).
#[derive(Debug, Clone)]
pub struct AudioChunk {
    pub samples: Vec<i16>,
    pub level: f32,
    /// Unix ms when the last sample was captured.
    pub at_ms: u64,
}
