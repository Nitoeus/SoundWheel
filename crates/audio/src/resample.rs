//! Streaming conversion of any channel count and sample rate to 48 kHz stereo 16-bit.

use std::f64::consts::PI;

use crate::RATE;

/// Filter half length in samples at the lower of the two rates.
const HALF_TAPS: f64 = 32.0;
/// Pass band relative to the lower Nyquist frequency.
const PASS_BAND: f64 = 0.95;

type Frame = [f32; 2];

/// Collects decoded blocks and converts them on the fly.
pub struct Converter {
    channels: usize,
    resampler: Option<Resampler>,
    pub samples: Vec<i16>,
}

impl Converter {
    pub fn new(channels: usize, rate: u32) -> Self {
        let resampler = (rate != RATE).then(|| Resampler::new(rate));
        Self {
            channels: channels.max(1),
            resampler,
            samples: Vec::new(),
        }
    }

    /// Adds interleaved samples.
    pub fn push(&mut self, interleaved: &[f32]) {
        let frames = interleaved.chunks_exact(self.channels).map(to_stereo);
        match &mut self.resampler {
            Some(resampler) => {
                resampler.input.extend(frames);
                resampler.drain(&mut self.samples);
            }
            None => self.samples.extend(frames.flatten().map(to_i16)),
        }
    }

    pub fn finish(mut self) -> Vec<i16> {
        if let Some(resampler) = &mut self.resampler {
            resampler.finish(&mut self.samples);
        }
        self.samples
    }
}

/// Mono is doubled; of more than two channels the front pair is used, plus the center.
fn to_stereo(frame: &[f32]) -> Frame {
    match frame {
        [m] => [*m, *m],
        [l, r] => [*l, *r],
        [l, r, c, ..] => [l + c * 0.7, r + c * 0.7],
        [] => [0.0, 0.0],
    }
}

fn to_i16(v: f32) -> i16 {
    (v.clamp(-1.0, 1.0) * f32::from(i16::MAX)).round() as i16
}

/// Polyphase windowed-sinc resampler for a fixed rational ratio.
struct Resampler {
    /// Output position advances by `step / phases` input frames.
    phases: usize,
    step: usize,
    half: usize,
    /// `phases` filters of `2 * half` taps each.
    table: Vec<f32>,
    /// Not yet consumed input, starting `half - 1` frames before `position`.
    input: Vec<Frame>,
    phase: usize,
}

impl Resampler {
    fn new(rate: u32) -> Self {
        let divisor = gcd(rate as usize, RATE as usize);
        let phases = RATE as usize / divisor;
        let step = rate as usize / divisor;
        let ratio = (f64::from(RATE) / f64::from(rate)).min(1.0);
        let half = (HALF_TAPS / ratio).ceil() as usize;
        let table = (0..phases)
            .flat_map(|p| filter(p as f64 / phases as f64, half, ratio * PASS_BAND))
            .collect();
        Self {
            phases,
            step,
            half,
            table,
            input: vec![[0.0; 2]; half - 1],
            phase: 0,
        }
    }

    fn drain(&mut self, out: &mut Vec<i16>) {
        let taps = self.half * 2;
        let mut start = 0;
        while start + taps <= self.input.len() {
            let filter = &self.table[self.phase * taps..(self.phase + 1) * taps];
            let mut sum = [0.0f32; 2];
            for (x, h) in self.input[start..start + taps].iter().zip(filter) {
                sum[0] += x[0] * h;
                sum[1] += x[1] * h;
            }
            out.extend(sum.map(to_i16));
            self.phase += self.step;
            start += self.phase / self.phases;
            self.phase %= self.phases;
        }
        self.input.drain(..start.min(self.input.len()));
    }

    fn finish(&mut self, out: &mut Vec<i16>) {
        self.input.extend(std::iter::repeat_n([0.0; 2], self.half));
        self.drain(out);
    }
}

/// One filter: a windowed sinc shifted by `offset` (0..1) input frames.
fn filter(offset: f64, half: usize, cutoff: f64) -> Vec<f32> {
    let taps: Vec<f64> = (0..half * 2)
        .map(|k| {
            let t = k as f64 - (half as f64 - 1.0) - offset;
            let x = PI * t / half as f64;
            let window = 0.42 + 0.5 * x.cos() + 0.08 * (2.0 * x).cos();
            let sinc = if t.abs() < 1e-9 {
                1.0
            } else {
                (PI * cutoff * t).sin() / (PI * cutoff * t)
            };
            sinc * window
        })
        .collect();
    let sum: f64 = taps.iter().sum();
    taps.into_iter().map(|t| (t / sum) as f32).collect()
}

fn gcd(a: usize, b: usize) -> usize {
    if b == 0 { a } else { gcd(b, a % b) }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sine(rate: u32, hz: f64, seconds: f64) -> Vec<f32> {
        let frames = (f64::from(rate) * seconds) as usize;
        (0..frames)
            .map(|i| (2.0 * PI * hz * i as f64 / f64::from(rate)).sin() as f32 * 0.5)
            .collect()
    }

    fn convert(rate: u32, hz: f64) -> Vec<i16> {
        let mut c = Converter::new(1, rate);
        sine(rate, hz, 1.0).chunks(777).for_each(|b| c.push(b));
        c.finish()
    }

    /// Largest difference to the ideal tone, away from the ends.
    fn worst_error(samples: &[i16], hz: f64) -> f64 {
        samples
            .as_chunks::<2>()
            .0
            .iter()
            .enumerate()
            .skip(500)
            .take(47_000)
            .map(|(i, f)| {
                let ideal = (2.0 * PI * hz * i as f64 / 48_000.0).sin() * 0.5;
                (f64::from(f[0]) / 32_767.0 - ideal).abs()
            })
            .fold(0.0, f64::max)
    }

    #[test]
    fn resampling_keeps_length_and_tone() {
        for rate in [
            8000, 11_025, 22_050, 32_000, 44_100, 48_000, 88_200, 96_000, 192_000,
        ] {
            let out = convert(rate, 1000.0);
            assert!(
                (out.len() as i64 / 2 - 48_000).abs() <= 8,
                "{rate}: {} frames",
                out.len() / 2
            );
            let error = worst_error(&out, 1000.0);
            assert!(error < 0.002, "{rate}: error {error}");
        }
    }

    #[test]
    fn frequencies_above_the_target_range_are_removed() {
        let peak = convert(96_000, 30_000.0)[1000..90_000]
            .iter()
            .map(|s| s.unsigned_abs())
            .max();
        assert!(peak.unwrap() < 40, "alias peak {peak:?}");
    }

    #[test]
    fn channels_are_mapped() {
        let mut c = Converter::new(1, 48_000);
        c.push(&[0.5]);
        assert_eq!(c.finish(), [16_384, 16_384]);
        let mut c = Converter::new(6, 48_000);
        c.push(&[
            0.5,
            -0.5,
            0.0,
            1.0,
            1.0,
            1.0,
            2.0,
            f32::NAN,
            0.0,
            0.0,
            0.0,
            0.0,
        ]);
        assert_eq!(c.finish(), [16_384, -16_384, 32_767, 0]);
    }
}
