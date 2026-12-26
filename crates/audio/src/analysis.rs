//! Loudness and waveform measurements.

use soundwheel_core::model::MAX_VOLUME;

use crate::SoundData;
use crate::voice::trim_range;

const TARGET_DB: f64 = -16.0;
/// Quieter windows count as pauses (-50 dB).
const PAUSE_LEVEL: f64 = 0.003_162_277_66;
/// 20 ms of 48 kHz stereo.
const WINDOW: usize = 1920;
const MIN_VOLUME: i32 = 15;

/// The volume (percent) that brings the sound to the common loudness.
pub fn suggest_volume(sound: &SoundData, trim_start_ms: i32, trim_end_ms: i32) -> i32 {
    let (start, end) = trim_range(sound.frames(), trim_start_ms, trim_end_ms);
    let level = active_rms(&sound.samples[start * 2..end * 2]);
    if level <= 1e-9 {
        return MAX_VOLUME;
    }
    let gain = 10f64.powf(TARGET_DB / 20.0) / level;
    ((gain * 100.0).round() as i32).clamp(MIN_VOLUME, MAX_VOLUME)
}

/// RMS level without the pauses.
fn active_rms(samples: &[i16]) -> f64 {
    let energy = |w: &[i16]| {
        w.iter()
            .map(|s| (f64::from(*s) / 32768.0).powi(2))
            .sum::<f64>()
    };
    let (mut sum, mut count) = (0.0, 0);
    for window in samples.chunks(WINDOW) {
        let e = energy(window);
        if (e / window.len() as f64).sqrt() >= PAUSE_LEVEL {
            sum += e;
            count += window.len();
        }
    }
    if count == 0 {
        (sum, count) = (energy(samples), samples.len().max(1));
    }
    (sum / count as f64).sqrt()
}

/// Peak level (0..=1) of each of `buckets` equal parts.
pub fn waveform(sound: &SoundData, buckets: usize) -> Vec<f32> {
    let frames = sound.frames();
    (0..buckets)
        .map(|i| {
            let from = frames * i / buckets;
            let to = (frames * (i + 1) / buckets).max(from + 1).min(frames);
            let part = sound.samples.get(from * 2..to * 2).unwrap_or_default();
            part.iter()
                .map(|s| s.unsigned_abs())
                .max()
                .map_or(0.0, |p| f32::from(p) / 32768.0)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loud_sounds_get_quieter_and_pauses_are_ignored() {
        let loud = SoundData::new(vec![16_384; 96_000]);
        assert_eq!(suggest_volume(&loud, 0, 0), 32); // -6 dB → -16 dB
        let mut with_pause = vec![16_384; 96_000];
        with_pause.extend([0; 96_000]);
        assert_eq!(suggest_volume(&SoundData::new(with_pause), 0, 0), 32);
        assert_eq!(suggest_volume(&SoundData::new(vec![0; 9600]), 0, 0), 100);
        assert_eq!(
            suggest_volume(&SoundData::new(vec![i16::MAX; 9600]), 0, 0),
            16
        );
    }

    #[test]
    fn waveform_has_the_requested_size() {
        let mut samples = vec![0; 2000];
        samples[1999] = i16::MIN;
        let wave = waveform(&SoundData::new(samples), 10);
        assert_eq!((wave.len(), wave[0], wave[9]), (10, 0.0, 1.0));
        assert_eq!(waveform(&SoundData::new(vec![1, 1]), 5).len(), 5);
    }
}
