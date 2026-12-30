//! A playing sound: the handle the app keeps ([`Playback`]) and the per-output
//! sample source ([`Voice`]).

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU8, AtomicUsize, Ordering::*};

use crate::{RATE, SoundData};

/// Cuts and immediate stops never click.
const EDGE_FADE: usize = RATE as usize * 6 / 1000;
/// Seeking inside a sound never clicks.
const SEEK_FADE: usize = RATE as usize * 4 / 1000;
/// Gentle fade-out when the user stops a sound.
const SOFT_STOP_FADE: usize = RATE as usize * 150 / 1000;

const RUNNING: u8 = 0;
const STOP_NOW: u8 = 1;
const STOP_SOFT: u8 = 2;

/// How a sound is played.
#[derive(Clone, Debug)]
pub struct PlayOptions {
    pub gain: f32,
    pub trim_start_ms: i32,
    pub trim_end_ms: i32,
    pub looped: bool,
    pub speed: f32,
}

/// Frame range of a trimmed sound. An empty range falls back to the whole sound.
pub fn trim_range(frames: usize, start_ms: i32, end_ms: i32) -> (usize, usize) {
    let to_frames = |ms: i32| ms.max(0) as usize * RATE as usize / 1000;
    let start = to_frames(start_ms).min(frames);
    let end = if end_ms > 0 {
        to_frames(end_ms).clamp(start, frames)
    } else {
        frames
    };
    if end > start {
        (start, end)
    } else {
        (0, frames)
    }
}

/// State shared between a voice on the audio thread and its [`Playback`].
struct Control {
    /// Current frame.
    position: AtomicUsize,
    /// Requested frame, -1 = none.
    seek: AtomicI64,
    stop: AtomicU8,
    finished: AtomicBool,
}

/// Handle of a playing sound.
pub struct Playback {
    pub sound_id: String,
    pub name: String,
    pub looped: bool,
    pub duration_ms: u32,
    pub on_mic: bool,
    start: usize,
    end: usize,
    /// One per output (headphones, microphone).
    controls: Vec<Arc<Control>>,
}

impl Playback {
    /// Creates the handle and one voice for each of the `outputs`.
    pub fn new(
        sound_id: String,
        name: String,
        data: &Arc<SoundData>,
        options: &PlayOptions,
        on_mic: bool,
    ) -> (Self, Vec<Voice>) {
        let frames = data.frames();
        let (start, end) = trim_range(frames, options.trim_start_ms, options.trim_end_ms);
        let speed = if options.speed.is_finite() {
            options.speed.clamp(0.5, 2.0)
        } else {
            1.0
        };
        let outputs = if on_mic { 2 } else { 1 };
        let voices: Vec<_> = (0..outputs)
            .map(|_| Voice {
                control: Arc::new(Control {
                    position: AtomicUsize::new(start),
                    seek: AtomicI64::new(-1),
                    stop: AtomicU8::new(RUNNING),
                    finished: AtomicBool::new(false),
                }),
                data: data.clone(),
                start,
                end,
                position: start as f64,
                speed: f64::from(speed),
                gain: options.gain.clamp(0.0, 1.0) / 32768.0,
                looped: options.looped,
                seek_fade: 0,
                stop_fade: None,
            })
            .collect();
        let seconds = (end - start) as f32 / RATE as f32 / speed;
        let playback = Self {
            sound_id,
            name,
            looped: options.looped,
            duration_ms: (seconds * 1000.0) as u32,
            on_mic,
            start,
            end,
            controls: voices.iter().map(|v| v.control.clone()).collect(),
        };
        (playback, voices)
    }

    /// 0..=1 within the trimmed range.
    pub fn progress(&self) -> f32 {
        let Some(control) = self.controls.iter().find(|c| !c.finished.load(Acquire)) else {
            return 1.0;
        };
        let seek = control.seek.load(Relaxed);
        let position = if seek >= 0 {
            seek as usize
        } else {
            control.position.load(Relaxed)
        };
        let span = (self.end - self.start).max(1);
        (position.saturating_sub(self.start) as f32 / span as f32).min(1.0)
    }

    pub fn seek(&self, fraction: f32) {
        let span = (self.end - self.start) as f64;
        let target = self.start + (span * f64::from(fraction.clamp(0.0, 0.999))) as usize;
        self.controls
            .iter()
            .for_each(|c| c.seek.store(target as i64, Relaxed));
    }

    pub fn stop(&self, soft: bool) {
        let how = if soft { STOP_SOFT } else { STOP_NOW };
        for control in &self.controls {
            let _ = control
                .stop
                .compare_exchange(RUNNING, how, Relaxed, Relaxed);
        }
    }

    pub fn is_stopping(&self) -> bool {
        self.controls
            .iter()
            .any(|c| c.stop.load(Relaxed) != RUNNING)
    }

    pub fn is_finished(&self) -> bool {
        self.controls.iter().all(|c| c.finished.load(Acquire))
    }
}

/// Produces the samples of one playing sound for one output.
pub struct Voice {
    control: Arc<Control>,
    data: Arc<SoundData>,
    start: usize,
    end: usize,
    position: f64,
    speed: f64,
    gain: f32,
    looped: bool,
    /// Frames left of the fade-in after a seek.
    seek_fade: usize,
    /// `(frames left, total)` once stopping.
    stop_fade: Option<(usize, usize)>,
}

impl Voice {
    /// Adds the next samples to `out`; false once the sound is over.
    pub fn mix_into(&mut self, out: &mut [f32]) -> bool {
        self.read_requests();
        for frame in out.as_chunks_mut::<2>().0 {
            if self.position >= self.end as f64 {
                if !self.looped || self.end == self.start {
                    return false;
                }
                // Very short sounds can be passed more than once in a single step.
                let (start, span) = (self.start as f64, (self.end - self.start) as f64);
                self.position = start + (self.position - start) % span;
            }
            let Some(fade) = self.next_fade() else {
                return false;
            };
            let [left, right] = self.sample();
            frame[0] += left * fade;
            frame[1] += right * fade;
            self.position += self.speed;
        }
        self.control
            .position
            .store((self.position as usize).min(self.end), Relaxed);
        true
    }

    fn read_requests(&mut self) {
        let seek = self.control.seek.swap(-1, Relaxed);
        if seek >= 0 {
            self.position = (seek as usize).clamp(self.start, self.end) as f64;
            self.seek_fade = SEEK_FADE;
        }
        if self.stop_fade.is_none() {
            self.stop_fade = match self.control.stop.load(Relaxed) {
                STOP_SOFT => Some((SOFT_STOP_FADE, SOFT_STOP_FADE)),
                STOP_NOW => Some((EDGE_FADE, EDGE_FADE)),
                _ => None,
            };
        }
    }

    /// Linear interpolation between two frames, with the sound's gain applied.
    fn sample(&self) -> [f32; 2] {
        let samples = &self.data.samples;
        let i = self.position as usize;
        let next = (i + 1).min(self.end - 1);
        let fraction = (self.position - i as f64) as f32;
        [0, 1].map(|channel| {
            let a = f32::from(samples[i * 2 + channel]);
            let b = f32::from(samples[next * 2 + channel]);
            (a + (b - a) * fraction) * self.gain
        })
    }

    /// Product of all fades at the current frame; `None` when the stop fade is over.
    fn next_fade(&mut self) -> Option<f32> {
        let mut fade = 1.0;
        let position = self.position as usize;
        if self.start > 0 && position - self.start < EDGE_FADE {
            fade *= (position - self.start) as f32 / EDGE_FADE as f32;
        }
        if self.end < self.data.frames() && self.end - position < EDGE_FADE {
            fade *= (self.end - position) as f32 / EDGE_FADE as f32;
        }
        if self.seek_fade > 0 {
            fade *= (SEEK_FADE - self.seek_fade) as f32 / SEEK_FADE as f32;
            self.seek_fade -= 1;
        }
        if let Some((left, total)) = &mut self.stop_fade {
            if *left == 0 {
                return None;
            }
            fade *= *left as f32 / *total as f32;
            *left -= 1;
        }
        Some(fade)
    }
}

impl Drop for Voice {
    fn drop(&mut self) {
        self.control.finished.store(true, Release);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn play(frames: usize, change: impl FnOnce(&mut PlayOptions)) -> (Playback, Voice) {
        let data = Arc::new(SoundData::new(vec![16_384; frames * 2]));
        let mut options = PlayOptions {
            gain: 1.0,
            trim_start_ms: 0,
            trim_end_ms: 0,
            looped: false,
            speed: 1.0,
        };
        change(&mut options);
        let (playback, mut voices) = Playback::new("id".into(), "n".into(), &data, &options, false);
        (playback, voices.remove(0))
    }

    /// Renders until the end; returns the left channel.
    fn render(mut voice: Voice, limit: usize) -> Vec<f32> {
        let mut all = Vec::new();
        while all.len() < limit {
            let mut block = vec![0.0; 960];
            let alive = voice.mix_into(&mut block);
            all.extend(block.iter().step_by(2));
            if !alive {
                break;
            }
        }
        all
    }

    fn played(samples: &[f32]) -> usize {
        samples.iter().rposition(|s| *s != 0.0).map_or(0, |i| i + 1)
    }

    #[test]
    fn plays_everything_unchanged() {
        let (playback, voice) = play(4800, |_| ());
        assert_eq!(playback.duration_ms, 100);
        let out = render(voice, usize::MAX);
        assert_eq!(played(&out), 4800);
        assert!(out[..4800].iter().all(|s| *s == 0.5));
        assert!(playback.is_finished());
        assert_eq!(playback.progress(), 1.0);
    }

    #[test]
    fn trimming_fades_the_cuts() {
        let (_, voice) = play(48_000, |o| (o.trim_start_ms, o.trim_end_ms) = (100, 300));
        let out = render(voice, usize::MAX);
        assert!((9500..=9600).contains(&played(&out)));
        assert_eq!(out[0], 0.0);
        assert_eq!(out[4000], 0.5);
        assert!(out[9598] < 0.01);
    }

    #[test]
    fn speed_changes_the_length() {
        for (speed, frames) in [(2.0, 2400), (0.5, 9600), (1.25, 3840)] {
            let (_, voice) = play(4800, |o| o.speed = speed);
            assert!(
                played(&render(voice, usize::MAX)).abs_diff(frames) <= 1,
                "{speed}"
            );
        }
    }

    #[test]
    fn loops_until_stopped() {
        let (playback, mut voice) = play(1000, |o| o.looped = true);
        let mut block = vec![0.0; 20_000];
        assert!(voice.mix_into(&mut block));
        assert!(block.iter().all(|s| *s == 0.5));
        playback.stop(true);
        assert!(playback.is_stopping() && !playback.is_finished());
        let out = render(voice, usize::MAX);
        assert_eq!(played(&out), SOFT_STOP_FADE);
        assert!(out.windows(2).take(SOFT_STOP_FADE).all(|w| w[1] <= w[0]));
        assert!(playback.is_finished());
    }

    #[test]
    fn a_single_frame_loops_at_any_speed() {
        let (_, mut voice) = play(1, |o| (o.looped, o.speed) = (true, 2.0));
        let mut block = vec![0.0; 100];
        assert!(voice.mix_into(&mut block));
        assert!(block.iter().all(|s| *s == 0.5));
    }

    #[test]
    fn seeking_jumps_and_fades_in() {
        let (playback, mut voice) = play(48_000, |_| ());
        playback.seek(0.5);
        assert!((playback.progress() - 0.5).abs() < 0.001);
        let mut block = vec![0.0; 960];
        voice.mix_into(&mut block);
        assert_eq!((block[0], block[900]), (0.0, 0.5));
        assert!((playback.progress() - 0.51).abs() < 0.001);
    }

    #[test]
    fn empty_ranges_play_everything() {
        assert_eq!(trim_range(1000, 500, 0), (0, 1000));
        assert_eq!(trim_range(96_000, 500, 1000), (24_000, 48_000));
        assert_eq!(trim_range(96_000, 500, 400), (0, 96_000));
    }
}
