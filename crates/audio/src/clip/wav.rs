//! Silence trimming and WAV writing for clips.

use std::fs::File;
use std::io::{self, BufWriter, Write};
use std::path::Path;

use crate::RATE;

/// -42 dB
const SILENCE: u16 = 260;
/// In quiet recordings, silence is this many times quieter than the loudest moment.
const QUIET_RATIO: u16 = 50;
const PAD_FRAMES: usize = RATE as usize * 120 / 1000;

/// Cuts silence at both ends, keeping a short margin. A silent clip stays as it is.
pub fn trim_silence(samples: &[i16]) -> &[i16] {
    let peak = samples.iter().map(|s| s.unsigned_abs()).max().unwrap_or(0);
    let threshold = SILENCE.min(peak / QUIET_RATIO).max(1);
    let is_loud = |s: &i16| s.unsigned_abs() >= threshold;
    let (Some(first), Some(last)) = (
        samples.iter().position(is_loud),
        samples.iter().rposition(is_loud),
    ) else {
        return samples;
    };
    let start = (first / 2).saturating_sub(PAD_FRAMES) * 2;
    let end = ((last / 2 + 1 + PAD_FRAMES) * 2).min(samples.len());
    &samples[start..end]
}

/// Writes 48 kHz stereo 16-bit PCM.
pub fn write(path: &Path, samples: &[i16]) -> io::Result<()> {
    let bytes = u32::try_from(samples.len() * 2).map_err(io::Error::other)?;
    let mut out = BufWriter::new(File::create(path)?);
    out.write_all(b"RIFF")?;
    out.write_all(&(36 + bytes).to_le_bytes())?;
    out.write_all(b"WAVEfmt ")?;
    out.write_all(&16u32.to_le_bytes())?;
    out.write_all(&1u16.to_le_bytes())?; // PCM
    out.write_all(&2u16.to_le_bytes())?;
    out.write_all(&RATE.to_le_bytes())?;
    out.write_all(&(RATE * 4).to_le_bytes())?;
    out.write_all(&4u16.to_le_bytes())?;
    out.write_all(&16u16.to_le_bytes())?;
    out.write_all(b"data")?;
    out.write_all(&bytes.to_le_bytes())?;
    for sample in samples {
        out.write_all(&sample.to_le_bytes())?;
    }
    out.flush()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quiet_recordings_are_kept() {
        let second = RATE as usize * 2;
        let mut samples = vec![0i16; second * 3];
        samples[second..second * 2].fill(200);
        samples[second * 2 - 2_000..second * 2].fill(20);
        let kept = trim_silence(&samples).len();
        assert_eq!(kept, second + PAD_FRAMES * 4);
    }
    #[test]
    fn trims_both_ends_with_a_margin() {
        let mut samples = vec![0i16; 96_000];
        samples.extend([5000; 2000]);
        samples.extend([0; 96_000]);
        assert_eq!(trim_silence(&samples).len(), 2000 + PAD_FRAMES * 4);
        assert_eq!(trim_silence(&[0; 100]).len(), 100);
        assert_eq!(trim_silence(&[5000; 100]).len(), 100);
    }
}
