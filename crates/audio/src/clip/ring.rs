//! Keeps the last seconds of audio, on a wall-clock time line.

use std::time::{Duration, Instant};

use crate::RATE;

/// Loopback delivers nothing while no app plays; longer gaps are filled with silence.
const GAP: f64 = 0.15;

pub struct Ring {
    samples: Vec<i16>,
    write: usize,
    /// Samples written so far, at most the capacity.
    filled: usize,
    last_write: Option<Instant>,
}

impl Ring {
    pub fn new(seconds: u32) -> Self {
        let capacity = (seconds.clamp(1, 60) * RATE * 2) as usize;
        Self {
            samples: vec![0; capacity],
            write: 0,
            filled: 0,
            last_write: None,
        }
    }

    pub fn push(&mut self, block: &[f32], now: Instant) {
        if let Some(last) = self.last_write {
            let block_seconds = block.len() as f64 / f64::from(RATE * 2);
            let gap = now.duration_since(last).as_secs_f64() - block_seconds;
            if gap >= GAP {
                self.silence(gap);
            }
        }
        self.last_write = Some(now);
        for s in block {
            self.put((s.clamp(-1.0, 1.0) * f32::from(i16::MAX)).round() as i16);
        }
    }

    fn put(&mut self, sample: i16) {
        self.samples[self.write] = sample;
        self.write = (self.write + 1) % self.samples.len();
        self.filled = (self.filled + 1).min(self.samples.len());
    }

    fn silence(&mut self, seconds: f64) {
        let count = ((seconds * f64::from(RATE)) as usize * 2).min(self.samples.len());
        (0..count).for_each(|_| self.put(0));
    }

    /// The buffered audio, oldest first; empty when nothing was heard in the whole window.
    pub fn snapshot(&self, now: Instant) -> Vec<i16> {
        let Some(last) = self.last_write else {
            return Vec::new();
        };
        let window = Duration::from_secs((self.samples.len() / (RATE as usize * 2)) as u64);
        let quiet = now.duration_since(last);
        if quiet >= window {
            return Vec::new();
        }
        let start = (self.write + self.samples.len() - self.filled) % self.samples.len();
        let mut out: Vec<i16> = self
            .samples
            .iter()
            .cycle()
            .skip(start)
            .take(self.filled)
            .copied()
            .collect();
        if quiet.as_secs_f64() >= GAP {
            out.resize(
                out.len() + (quiet.as_secs_f64() * f64::from(RATE)) as usize * 2,
                0,
            );
            let extra = out.len().saturating_sub(self.samples.len());
            out.drain(..extra);
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SECOND: usize = RATE as usize * 2;

    #[test]
    fn keeps_only_the_last_seconds() {
        let mut ring = Ring::new(1);
        let start = Instant::now();
        ring.push(&vec![0.5; SECOND], start);
        ring.push(&vec![1.0; SECOND / 4], start + Duration::from_millis(250));
        let out = ring.snapshot(start + Duration::from_millis(250));
        assert_eq!(out.len(), SECOND);
        assert_eq!((out[0], out[SECOND - 1]), (16_384, 32_767));
        assert_eq!(out.iter().filter(|s| **s == 32_767).count(), SECOND / 4);
    }

    #[test]
    fn gaps_become_silence() {
        let mut ring = Ring::new(5);
        let start = Instant::now();
        ring.push(&vec![1.0; SECOND / 10], start);
        ring.push(&vec![1.0; SECOND / 10], start + Duration::from_millis(1100));
        let out = ring.snapshot(start + Duration::from_millis(2100));
        assert_eq!(out.len(), SECOND / 10 * 2 + SECOND * 2);
        assert_eq!(out[SECOND / 2], 0);
        assert_eq!(*out.last().unwrap(), 0);
    }

    #[test]
    fn long_silence_means_no_clip() {
        let mut ring = Ring::new(1);
        let start = Instant::now();
        assert!(ring.snapshot(start).is_empty());
        ring.push(&[1.0; 100], start);
        assert!(ring.snapshot(start + Duration::from_secs(2)).is_empty());
    }
}
