//! Plays sounds on the headphones and, when wanted, into the microphone.

use std::sync::Arc;

use parking_lot::Mutex;

use crate::SoundData;
use crate::mic::MicFeed;
use crate::mixer::Mixer;
use crate::output::Output;
use crate::voice::{PlayOptions, Playback};

/// A playing sound as shown in the interface.
#[derive(Clone, Debug, PartialEq)]
pub struct NowPlaying {
    pub sound_id: String,
    pub name: String,
    /// 0..=1
    pub progress: f32,
    pub duration_ms: u32,
    pub looped: bool,
    pub on_mic: bool,
    pub stopping: bool,
}

pub struct Player {
    playing: Mutex<Vec<Playback>>,
    mixer: Arc<Mixer>,
    output: Output,
    pub mic: MicFeed,
}

impl Player {
    pub fn new(device: Option<String>, mic: MicFeed) -> Self {
        let mixer = Arc::new(Mixer::new());
        let output = Output::new(mixer.clone(), device);
        Self {
            playing: Mutex::default(),
            mixer,
            output,
            mic,
        }
    }

    pub fn set_volume(&self, volume: f32) {
        self.mixer.set_volume(volume);
    }

    pub fn set_device(&self, device: Option<String>) {
        self.output.set_device(device);
    }

    /// True while a failure waits for [`take_failure`](Self::take_failure).
    pub fn has_failed(&self) -> bool {
        self.output.has_failed()
    }

    /// True once after the output device could not be opened.
    pub fn take_failure(&self) -> bool {
        self.output.take_failure()
    }

    /// Starts a sound. Without `overlap` everything else stops.
    pub fn play(
        &self,
        id: &str,
        name: &str,
        data: &Arc<SoundData>,
        options: &PlayOptions,
        overlap: bool,
        to_mic: bool,
    ) {
        let (playback, voices) = Playback::new(id.into(), name.into(), data, options, to_mic);
        let mut playing = self.playing.lock();
        playing.retain(|p| !p.is_finished());
        if !overlap {
            playing.iter().for_each(|p| p.stop(false));
        }
        playing.push(playback);
        let mut voices = voices.into_iter();
        voices.next().into_iter().for_each(|v| self.mixer.add(v));
        voices.next().into_iter().for_each(|v| self.mic.add(v));
    }

    fn for_each(&self, id: &str, action: impl Fn(&Playback)) {
        self.playing
            .lock()
            .iter()
            .filter(|p| p.sound_id == id)
            .for_each(action);
    }

    pub fn stop(&self, id: &str) {
        self.for_each(id, |p| p.stop(true));
    }

    pub fn stop_all(&self) {
        self.playing.lock().iter().for_each(|p| p.stop(true));
    }

    pub fn seek(&self, id: &str, fraction: f32) {
        self.for_each(id, |p| p.seek(fraction));
    }

    pub fn is_playing(&self, id: &str) -> bool {
        let playing = self.playing.lock();
        playing
            .iter()
            .any(|p| p.sound_id == id && !p.is_stopping() && !p.is_finished())
    }

    /// Everything that plays right now, oldest first.
    pub fn now_playing(&self) -> Vec<NowPlaying> {
        let mut playing = self.playing.lock();
        playing.retain(|p| !p.is_finished());
        let view = |p: &Playback| NowPlaying {
            sound_id: p.sound_id.clone(),
            name: p.name.clone(),
            progress: p.progress(),
            duration_ms: p.duration_ms,
            looped: p.looped,
            on_mic: p.on_mic,
            stopping: p.is_stopping(),
        };
        playing.iter().map(view).collect()
    }
}
