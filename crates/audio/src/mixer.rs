//! Sums the playing voices of one output.

use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

use parking_lot::{Condvar, Mutex};

use crate::voice::Voice;

/// Above this level peaks are rounded instead of clipped.
const KNEE: f32 = 0.85;

pub struct Mixer {
    voices: Mutex<Vec<Voice>>,
    wake: Condvar,
    /// `f32` bits.
    volume: AtomicU32,
}

impl Mixer {
    pub fn new() -> Self {
        Self {
            voices: Mutex::new(Vec::new()),
            wake: Condvar::new(),
            volume: AtomicU32::new(1.0f32.to_bits()),
        }
    }

    pub fn add(&self, voice: Voice) {
        self.voices.lock().push(voice);
        self.notify();
    }

    /// Wakes the thread that waits in [`wait`](Self::wait).
    pub fn notify(&self) {
        self.wake.notify_all();
    }

    pub fn is_empty(&self) -> bool {
        self.voices.lock().is_empty()
    }

    /// Ends all voices.
    pub fn clear(&self) {
        self.voices.lock().clear();
    }

    /// Sleeps while nothing plays, until notified or the timeout passed.
    pub fn wait(&self, timeout: Option<Duration>) {
        let mut voices = self.voices.lock();
        if !voices.is_empty() {
            return;
        }
        match timeout {
            Some(t) => drop(self.wake.wait_for(&mut voices, t)),
            None => self.wake.wait(&mut voices),
        }
    }

    pub fn volume(&self) -> f32 {
        f32::from_bits(self.volume.load(Ordering::Relaxed))
    }

    pub fn set_volume(&self, volume: f32) {
        self.volume
            .store(volume.clamp(0.0, 1.0).to_bits(), Ordering::Relaxed);
    }

    /// Fills `out`, gliding from the volume of the previous block to the current one.
    pub fn render(&self, out: &mut [f32], last_volume: &mut f32) {
        out.fill(0.0);
        self.voices.lock().retain_mut(|v| v.mix_into(out));
        let target = self.volume();
        let step = (target - *last_volume) / (out.len() / 2).max(1) as f32;
        for frame in out.as_chunks_mut::<2>().0 {
            *last_volume += step;
            frame
                .iter_mut()
                .for_each(|s| *s = soft_clip(*s * *last_volume));
        }
        *last_volume = target;
    }
}

fn soft_clip(x: f32) -> f32 {
    let over = x.abs() - KNEE;
    if over <= 0.0 {
        x
    } else {
        x.signum() * (KNEE + (1.0 - KNEE) * (over / (1.0 - KNEE)).tanh())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::SoundData;
    use crate::voice::{PlayOptions, Playback};
    use std::sync::Arc;

    #[test]
    fn mixes_and_never_clips() {
        let mixer = Mixer::new();
        let data = Arc::new(SoundData::new(vec![26_000; 2000]));
        let options = PlayOptions {
            gain: 1.0,
            trim_start_ms: 0,
            trim_end_ms: 0,
            looped: false,
            speed: 1.0,
        };
        for _ in 0..3 {
            let (_, voices) = Playback::new(String::new(), String::new(), &data, &options, false);
            voices.into_iter().for_each(|v| mixer.add(v));
        }
        let mut out = vec![0.0; 1000];
        let mut volume = 1.0;
        mixer.render(&mut out, &mut volume);
        assert!(out.iter().all(|s| (0.95..=1.0).contains(s)));
        mixer.set_volume(0.0);
        mixer.render(&mut out, &mut volume);
        assert!(out[0] > 0.9 && out[999] < 0.001, "the volume glides");
        mixer.render(&mut out, &mut volume);
        assert!(mixer.is_empty());
    }

    #[test]
    fn soft_clip_is_transparent_below_the_knee() {
        assert_eq!(soft_clip(-0.8), -0.8);
        assert!(soft_clip(-5.0) >= -1.0 && soft_clip(1.0) > 0.85);
    }
}
