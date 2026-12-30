//! Audio engine: decoding, playback, clip recording and the microphone link.

mod analysis;
mod cache;
mod clip;
mod com;
mod decode;
mod loading;
mod mixer;
mod output;
mod player;
mod resample;
mod soundboard;
mod voice;
mod wasapi;

pub mod mic;

pub use analysis::{suggest_volume, waveform};
pub use cache::{Length, SoundCache};
pub use clip::{ClipConfig, ClipRecorder};
pub use com::ComGuard;
pub use decode::DecodeError;
pub use player::{NowPlaying, Player};
pub use soundboard::{SoundEvent, Soundboard, preview_id};
pub use wasapi::{DeviceInfo, Flow, default_id, devices};

/// Everything is mixed at 48 kHz stereo.
pub const RATE: u32 = 48_000;
/// Longer files are refused.
pub const MAX_SECONDS: u32 = 600;

/// A decoded sound: interleaved 48 kHz stereo.
pub struct SoundData {
    samples: Vec<i16>,
}

impl SoundData {
    fn new(mut samples: Vec<i16>) -> Self {
        samples.truncate(samples.len() & !1);
        samples.shrink_to_fit();
        Self { samples }
    }

    pub fn frames(&self) -> usize {
        self.samples.len() / 2
    }

    pub fn duration_ms(&self) -> u32 {
        (self.frames() as u64 * 1000 / u64::from(RATE)) as u32
    }

    fn bytes(&self) -> usize {
        self.samples.len() * 2
    }
}
