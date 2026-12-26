//! Connects the library with the player: loading, variants, random and hold-to-play.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::*};
use std::thread;

use parking_lot::Mutex;
use soundwheel_core::model::{AppSettings, Board, MAX_WHEEL_SLICES, Sound};
use soundwheel_core::random_index;
use soundwheel_core::shared::SharedSettings;

use crate::SoundData;
use crate::cache::SoundCache;
use crate::mic::{MicFeed, VoiceCleanup, is_studio_running};
use crate::player::Player;
use crate::voice::PlayOptions;

const PREVIEW_PREFIX: &str = "preview:";

/// Things the app should tell the user about, or redraw for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SoundEvent {
    PlayFailed {
        name: String,
    },
    /// SoundWheel Studio runs and owns the microphone, so the sound plays on headphones only.
    StudioOwnsMic,
    /// A sound started, maybe after it had to be loaded.
    Started,
    /// The length of a file became known.
    LengthKnown,
}

type OnEvent = Arc<dyn Fn(SoundEvent) + Send + Sync>;

#[derive(Default)]
struct Memory {
    last_random: Option<String>,
    /// Sound id → file played last.
    last_variant: HashMap<String, String>,
    /// Sounds whose hold-to-play key is down.
    held: HashSet<String>,
}

pub struct Soundboard {
    settings: Arc<SharedSettings>,
    pub cache: SoundCache,
    pub player: Player,
    on_event: OnEvent,
    memory: Mutex<Memory>,
    mic_module: AtomicBool,
    /// Number of the newest play request.
    requests: AtomicU64,
    /// Requests up to this number were cancelled by "stop all".
    cancelled: AtomicU64,
}

impl Soundboard {
    pub fn new(
        settings: Arc<SharedSettings>,
        mic: MicFeed,
        on_event: impl Fn(SoundEvent) + Send + Sync + 'static,
    ) -> Arc<Self> {
        let on_event: OnEvent = Arc::new(on_event);
        let on_length = on_event.clone();
        let board = Self {
            cache: SoundCache::new(move || on_length(SoundEvent::LengthKnown)),
            player: Player::new(settings.get().output_device_id.clone(), mic),
            settings,
            on_event,
            memory: Mutex::default(),
            mic_module: AtomicBool::new(false),
            requests: AtomicU64::new(0),
            cancelled: AtomicU64::new(0),
        };
        board.apply_settings();
        Arc::new(board)
    }

    /// Takes over volumes, devices and voice cleanup after the settings changed.
    pub fn apply_settings(&self) {
        let s = self.settings.get();
        self.player.set_volume(s.volume as f32 / 100.0);
        self.player.set_device(s.output_device_id.clone());
        self.player.mic.set_volume(s.mic_volume as f32 / 100.0);
        self.player.mic.set_mute_mic(s.mute_mic_while_playing);
        self.player.mic.set_cleanup(VoiceCleanup {
            enabled: s.noise_suppression && self.mic_module_installed(),
            strength: s.noise_strength as f32 / 100.0,
            gate: if s.voice_gate {
                s.gate_threshold as f32 / 100.0
            } else {
                0.0
            },
        });
    }

    pub fn mic_module_installed(&self) -> bool {
        self.mic_module.load(Relaxed)
    }

    pub fn set_mic_module_installed(&self, installed: bool) {
        self.mic_module.store(installed, Relaxed);
        self.apply_settings();
    }

    pub fn play(self: &Arc<Self>, sound: &Sound) {
        self.start(sound, false);
    }

    /// Plays while the sound's key is held; [`stop_held`](Self::stop_held) ends it.
    pub fn play_held(self: &Arc<Self>, sound: &Sound) {
        self.memory.lock().held.insert(sound.id.clone());
        self.start(sound, true);
    }

    pub fn stop_held(&self, sound_id: &str) {
        self.memory.lock().held.remove(sound_id);
        self.player.stop(sound_id);
    }

    pub fn toggle(self: &Arc<Self>, sound: &Sound) {
        if self.player.is_playing(&sound.id) {
            self.player.stop(&sound.id);
        } else {
            self.play(sound);
        }
    }

    pub fn stop_all(&self) {
        self.cancelled.store(self.requests.load(Acquire), Release);
        self.player.stop_all();
    }

    /// Plays a random sound of the list, never the same one twice in a row.
    pub fn play_random(self: &Arc<Self>, board: &Board) -> Option<Sound> {
        let ids: Vec<&str> = board.sounds.iter().map(|s| s.id.as_str()).collect();
        let index = {
            let mut memory = self.memory.lock();
            let index = pick_other(&ids, memory.last_random.as_deref())?;
            memory.last_random = Some(ids[index].to_owned());
            index
        };
        let sound = board.sounds[index].clone();
        self.play(&sound);
        Some(sound)
    }

    /// The file to play now: a random variant, not the one played last.
    fn pick_file(&self, sound: &Sound) -> String {
        if !sound.has_variants() {
            return sound.path.clone();
        }
        let files: Vec<&str> = std::iter::once(&sound.path)
            .chain(sound.variants.iter().flatten())
            .map(String::as_str)
            .collect();
        let mut memory = self.memory.lock();
        let last = memory.last_variant.get(&sound.id).map(String::as_str);
        let picked = pick_other(&files, last).map_or(sound.path.clone(), |i| files[i].to_owned());
        memory.last_variant.insert(sound.id.clone(), picked.clone());
        picked
    }

    fn start(self: &Arc<Self>, sound: &Sound, held: bool) {
        let request = self.requests.fetch_add(1, AcqRel) + 1;
        let file = self.pick_file(sound);
        if let Some(data) = self.cache.loaded(&file) {
            self.start_loaded(sound, &file, &data);
            return;
        }
        let (board, sound) = (self.clone(), sound.clone());
        let load = move || match board.cache.get(&file) {
            Ok(data) if board.is_still_wanted(&sound.id, request, held) => {
                board.start_loaded(&sound, &file, &data);
            }
            Ok(_) => {}
            Err(_) => (board.on_event)(SoundEvent::PlayFailed { name: sound.name }),
        };
        if let Err(e) = thread::Builder::new()
            .name("sound start".into())
            .spawn(load)
        {
            log::error!("A sound could not be loaded: {e}");
        }
    }

    /// While a file was loading the user may have stopped it or started something newer.
    fn is_still_wanted(&self, sound_id: &str, request: u64, held: bool) -> bool {
        let replaced = !self.settings.get().overlap && self.requests.load(Acquire) != request;
        let released = held && !self.memory.lock().held.contains(sound_id);
        !replaced && !released && self.cancelled.load(Acquire) < request
    }

    fn start_loaded(&self, sound: &Sound, file: &str, data: &Arc<SoundData>) {
        let s = self.settings.get();
        let mut to_mic = s.send_to_mic && self.mic_module_installed();
        if to_mic && is_studio_running() {
            to_mic = false;
            (self.on_event)(SoundEvent::StudioOwnsMic);
        }
        // The cut points belong to the main file, not to its variants.
        let trimmed = file == sound.path;
        let options = PlayOptions {
            gain: sound.volume as f32 / 100.0,
            trim_start_ms: if trimmed { sound.trim_start_ms } else { 0 },
            trim_end_ms: if trimmed { sound.trim_end_ms } else { 0 },
            looped: sound.looped,
            speed: sound.speed,
        };
        self.player
            .play(&sound.id, &sound.name, data, &options, s.overlap, to_mic);
        (self.on_event)(SoundEvent::Started);
    }

    /// Plays a part of the sound on the headphones only (trim dialog).
    pub fn preview(&self, sound: &Sound, data: &Arc<SoundData>, start_ms: i32, end_ms: i32) {
        let options = PlayOptions {
            gain: sound.volume as f32 / 100.0,
            trim_start_ms: start_ms,
            trim_end_ms: end_ms,
            looped: false,
            speed: sound.speed,
        };
        self.player.play(
            &preview_id(&sound.id),
            &sound.name,
            data,
            &options,
            false,
            false,
        );
    }

    /// Reads all lengths, and loads the sounds that must start instantly.
    pub fn preload(&self, settings: &AppSettings) {
        let selected = settings.selected_board().map(|b| b.id.as_str());
        for board in &settings.boards {
            for (i, sound) in board.sounds.iter().enumerate() {
                let on_wheel = Some(board.id.as_str()) == selected && i < MAX_WHEEL_SLICES;
                self.cache
                    .enqueue(&sound.path, sound.hotkey.is_some() || on_wheel);
            }
        }
    }

    /// Loads the first wheel page of a list.
    pub fn preload_board(&self, board: &Board) {
        for sound in board.sounds.iter().take(MAX_WHEEL_SLICES) {
            if self.cache.loaded(&sound.path).is_none() {
                self.cache.enqueue(&sound.path, true);
            }
        }
    }
}

/// Player id of a sound's preview.
pub fn preview_id(sound_id: &str) -> String {
    format!("{PREVIEW_PREFIX}{sound_id}")
}

/// A random index whose item differs from `last` (unless there is no other).
fn pick_other(items: &[&str], last: Option<&str>) -> Option<usize> {
    let mut candidates: Vec<usize> = (0..items.len())
        .filter(|i| Some(items[*i]) != last)
        .collect();
    if candidates.is_empty() {
        candidates = (0..items.len()).collect();
    }
    (!candidates.is_empty()).then(|| candidates[random_index(candidates.len())])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn random_never_repeats() {
        let items = ["a", "b", "c"];
        let mut last = None;
        for _ in 0..200 {
            let i = pick_other(&items, last).unwrap();
            assert_ne!(Some(items[i]), last);
            last = Some(items[i]);
        }
        assert_eq!(pick_other(&["a"], Some("a")), Some(0));
        assert_eq!(pick_other(&[], None), None);
    }
}
