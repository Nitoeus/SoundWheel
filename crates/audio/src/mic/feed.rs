//! Sends sounds into the microphone through the microphone module.
//!
//! The thread sleeps while nothing plays. Only with voice cleanup switched on it wakes
//! twice a second, to keep the module's "app is alive" heartbeat fresh.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, Ordering::*};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{ERROR_FILE_NOT_FOUND, HANDLE};
use windows::Win32::System::SystemInformation::GetTickCount64;
use windows::Win32::System::Threading::{OpenMutexW, SYNCHRONIZATION_SYNCHRONIZE};
use windows::core::w;

use super::protocol::*;
use crate::RATE;
use crate::com::{Handle, ProAudioThread};
use crate::mixer::Mixer;
use crate::voice::Voice;

const BLOCK_FRAMES: u64 = 480; // 10 ms
const LEAD_FRAMES: u64 = 2400; // write 50 ms ahead
/// After a stall (sleep, debugger) the missed time is skipped instead of sent in a burst.
const MAX_CATCH_UP: u64 = RATE as u64;
const IDLE_AFTER: Duration = Duration::from_secs(1);
const RECONNECT: Duration = Duration::from_secs(1);
const CLEANUP_TICK: Duration = Duration::from_millis(500);
const MODULE_TIMEOUT_MS: i64 = 1000;

/// What the microphone side is doing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum MicState {
    /// Nothing is being sent.
    Idle,
    /// Sending, but no app records the microphone, so no module is there to mix.
    NoListener,
    /// The module mixes the sounds into the microphone right now.
    Active,
    /// The loaded module speaks another protocol version.
    Incompatible,
}

/// Noise suppression settings, applied by the module to the voice only.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct VoiceCleanup {
    pub enabled: bool,
    /// 0..=1
    pub strength: f32,
    /// 0..1, 0 = no gate.
    pub gate: f32,
}

struct Shared {
    name: String,
    mixer: Mixer,
    state: AtomicU8,
    mute_mic: AtomicBool,
    cleanup: AtomicBool,
    strength: AtomicU32,
    gate: AtomicU32,
    quit: AtomicBool,
}

pub struct MicFeed {
    shared: Arc<Shared>,
    thread: Option<JoinHandle<()>>,
}

impl MicFeed {
    pub fn new() -> Self {
        Self::with_mapping(MAPPING_NAME)
    }

    /// `name` differs from [`MAPPING_NAME`] only in tests.
    pub fn with_mapping(name: &str) -> Self {
        let shared = Arc::new(Shared {
            name: name.to_owned(),
            mixer: Mixer::new(),
            state: AtomicU8::new(MicState::Idle as u8),
            mute_mic: AtomicBool::new(false),
            cleanup: AtomicBool::new(false),
            strength: AtomicU32::new(0),
            gate: AtomicU32::new(0),
            quit: AtomicBool::new(false),
        });
        let for_thread = shared.clone();
        let thread = thread::Builder::new()
            .name("microphone writer".into())
            .spawn(move || Writer::new(&for_thread).run());
        if let Err(e) = &thread {
            log::error!("Microphone thread could not start: {e}");
        }
        Self {
            shared,
            thread: thread.ok(),
        }
    }

    pub fn add(&self, voice: Voice) {
        self.shared.mixer.add(voice);
    }

    pub fn set_volume(&self, volume: f32) {
        self.shared.mixer.set_volume(volume);
    }

    /// Mutes the user's own voice while a sound plays.
    pub fn set_mute_mic(&self, mute: bool) {
        self.shared.mute_mic.store(mute, Relaxed);
    }

    pub fn set_cleanup(&self, cleanup: VoiceCleanup) {
        self.shared
            .strength
            .store(cleanup.strength.clamp(0.0, 1.0).to_bits(), Relaxed);
        self.shared
            .gate
            .store(cleanup.gate.clamp(0.0, 0.99).to_bits(), Relaxed);
        self.shared.cleanup.store(cleanup.enabled, Release);
        self.shared.mixer.notify();
    }

    pub fn state(&self) -> MicState {
        match self.shared.state.load(Acquire) {
            1 => MicState::NoListener,
            2 => MicState::Active,
            3 => MicState::Incompatible,
            _ => MicState::Idle,
        }
    }

    /// Level of the user's voice (0..=1), or `None` while no app records the microphone.
    pub fn mic_level(&self) -> Option<f32> {
        let mapping = Mapping::open(&self.shared.name).ok()?;
        if mapping.read::<u32>(OFF_MAGIC) != MAGIC || !module_is_alive(&mapping) {
            return None;
        }
        let peak = mapping.read::<f32>(OFF_MIC_PEAK);
        Some(if peak.is_finite() {
            peak.clamp(0.0, 1.0)
        } else {
            0.0
        })
    }
}

impl Default for MicFeed {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for MicFeed {
    fn drop(&mut self) {
        self.shared.quit.store(true, Release);
        self.shared.mixer.notify();
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// True while SoundWheel Studio runs; it then owns the microphone module.
pub fn is_studio_running() -> bool {
    let name = w!(r"Local\SoundWheel.SingleInstance.7C3B1E52");
    let mutex: Result<HANDLE, _> = unsafe { OpenMutexW(SYNCHRONIZATION_SYNCHRONIZE, false, name) };
    mutex.map(Handle).is_ok()
}

fn tick() -> i64 {
    unsafe { GetTickCount64() as i64 }
}

fn module_is_alive(mapping: &Mapping) -> bool {
    let beat = mapping.read::<i64>(OFF_MODULE_HEARTBEAT);
    beat > 0 && tick() - beat < MODULE_TIMEOUT_MS
}

/// The writer thread.
struct Writer<'a> {
    shared: &'a Shared,
    mapping: Option<Mapping>,
    write_frame: i64,
    last_attempt: Option<Instant>,
    volume: f32,
}

impl<'a> Writer<'a> {
    fn new(shared: &'a Shared) -> Self {
        let volume = shared.mixer.volume();
        Self {
            shared,
            mapping: None,
            write_frame: 0,
            last_attempt: None,
            volume,
        }
    }

    fn quitting(&self) -> bool {
        self.shared.quit.load(Acquire)
    }

    fn cleaning(&self) -> bool {
        self.shared.cleanup.load(Acquire)
    }

    fn set_state(&self, state: MicState) {
        self.shared.state.store(state as u8, Release);
    }

    fn run(&mut self) {
        let _priority = ProAudioThread::new();
        while !self.quitting() {
            if !self.shared.mixer.is_empty() {
                self.stream();
            } else if self.cleaning() {
                self.keep_cleaning();
            } else {
                self.disconnect(true);
                self.set_state(MicState::Idle);
                // The timeout only guards against a wake-up lost between the checks.
                self.shared.mixer.wait(Some(Duration::from_secs(1)));
            }
        }
        self.shared.mixer.clear();
        self.disconnect(true);
    }

    /// Writes in real time until a second after the last sound ended.
    fn stream(&mut self) {
        let clock = Instant::now();
        let mut produced = 0;
        let mut last_sound = Instant::now();
        let mut block = [0.0f32; BLOCK_FRAMES as usize * CHANNELS];
        self.last_attempt = None;
        self.volume = self.shared.mixer.volume();
        while !self.quitting() {
            self.connect();
            let elapsed = clock.elapsed().as_micros() as u64 * u64::from(RATE) / 1_000_000;
            let target = elapsed + LEAD_FRAMES;
            if target.saturating_sub(produced) > MAX_CATCH_UP {
                produced = elapsed;
            }
            while produced < target {
                self.shared.mixer.render(&mut block, &mut self.volume);
                if let Some(mapping) = &self.mapping {
                    self.write_frame = mapping.write_samples(self.write_frame, &block);
                }
                produced += BLOCK_FRAMES;
            }
            let playing = !self.shared.mixer.is_empty();
            self.update_header(playing);
            if playing {
                last_sound = Instant::now();
            } else if last_sound.elapsed() > IDLE_AFTER {
                return;
            }
            thread::sleep(Duration::from_millis(5));
        }
    }

    fn update_header(&self, playing: bool) {
        let Some(mapping) = &self.mapping else {
            if self.shared.state.load(Acquire) != MicState::Incompatible as u8 {
                self.set_state(MicState::NoListener);
            }
            return;
        };
        mapping.write(OFF_GAIN, 1.0f32);
        let mute = playing && self.shared.mute_mic.load(Relaxed);
        self.write_flags(mapping, FLAG_ENABLED | if mute { FLAG_MUTE_MIC } else { 0 });
        let alive = module_is_alive(mapping);
        self.set_state(if alive {
            MicState::Active
        } else {
            MicState::NoListener
        });
    }

    fn write_flags(&self, mapping: &Mapping, mut flags: u32) {
        if self.cleaning() {
            flags |= FLAG_NOISE_SUPPRESSION;
            mapping.write(OFF_NOISE_STRENGTH, self.shared.strength.load(Relaxed));
            mapping.write(OFF_GATE_THRESHOLD, self.shared.gate.load(Relaxed));
        }
        mapping.write(OFF_FLAGS, flags);
        mapping.write(OFF_APP_HEARTBEAT, tick());
    }

    /// No sounds, but voice cleanup is on: keep the module informed.
    fn keep_cleaning(&mut self) {
        self.last_attempt = None;
        self.set_state(MicState::Idle);
        while !self.quitting() && self.cleaning() && self.shared.mixer.is_empty() {
            if is_studio_running() {
                self.disconnect(false); // the other app writes the header now
            } else {
                self.connect();
                if let Some(mapping) = &self.mapping {
                    self.write_flags(mapping, 0);
                }
            }
            self.shared.mixer.wait(Some(CLEANUP_TICK));
        }
    }

    fn connect(&mut self) {
        let waiting = self.last_attempt.is_some_and(|t| t.elapsed() < RECONNECT);
        if self.mapping.is_some() || waiting {
            return;
        }
        self.last_attempt = Some(Instant::now());
        match Mapping::open(&self.shared.name) {
            Ok(mapping) if mapping.is_compatible() => {
                self.write_frame = mapping.read(OFF_WRITE_FRAME);
                self.mapping = Some(mapping);
            }
            Ok(_) => self.set_state(MicState::Incompatible),
            Err(e) if e.code() == ERROR_FILE_NOT_FOUND.to_hresult() => {} // no module loaded
            Err(e) => log::warn!("The microphone module could not be opened: {e}"),
        }
    }

    fn disconnect(&mut self, clear_flags: bool) {
        if let Some(mapping) = self.mapping.take()
            && clear_flags
        {
            mapping.write(OFF_FLAGS, 0u32); // the module stops mixing immediately
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::SoundData;
    use crate::voice::{PlayOptions, Playback};
    use windows::Win32::Foundation::INVALID_HANDLE_VALUE;
    use windows::Win32::System::Memory::{CreateFileMappingW, PAGE_READWRITE};
    use windows::core::HSTRING;

    /// Plays the part of the module: creates the shared memory.
    fn module(name: &str, version: u32) -> Mapping {
        let size = MAPPING_BYTES as u32;
        let handle = unsafe {
            let name = HSTRING::from(name);
            CreateFileMappingW(INVALID_HANDLE_VALUE, None, PAGE_READWRITE, 0, size, &name)
        };
        let mapping = Mapping::map(Handle(handle.unwrap())).unwrap();
        for (offset, value) in [
            (OFF_MAGIC, MAGIC),
            (OFF_VERSION, version),
            (OFF_SAMPLE_RATE, RATE),
            (OFF_CHANNELS, CHANNELS as u32),
            (OFF_CAPACITY, CAPACITY_FRAMES as u32),
        ] {
            mapping.write(offset, value);
        }
        mapping
    }

    fn unique(name: &str) -> String {
        format!(r"Local\SoundWheelTest.{}.{name}", std::process::id())
    }

    fn voice(frames: usize) -> Voice {
        let data = Arc::new(SoundData::new(vec![16_384; frames * 2]));
        let options = PlayOptions {
            gain: 1.0,
            trim_start_ms: 0,
            trim_end_ms: 0,
            looped: false,
            speed: 1.0,
        };
        Playback::new(String::new(), String::new(), &data, &options, false)
            .1
            .remove(0)
    }

    fn eventually(what: &str, check: impl Fn() -> bool) {
        let start = Instant::now();
        while !check() {
            assert!(
                start.elapsed() < Duration::from_secs(5),
                "timed out: {what}"
            );
            thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    fn sends_samples_and_goes_idle() {
        let name = unique("send");
        let module = module(&name, VERSION);
        // Start close to the end of the ring, so the data wraps around.
        module.write(OFF_WRITE_FRAME, CAPACITY_FRAMES as i64 - 100);
        let feed = MicFeed::with_mapping(&name);
        feed.set_mute_mic(true);
        feed.add(voice(9600)); // 200 ms
        eventually("enabled", || {
            module.read::<u32>(OFF_FLAGS) == FLAG_ENABLED | FLAG_MUTE_MIC
        });
        module.write(OFF_MODULE_HEARTBEAT, tick());
        eventually("active", || feed.state() == MicState::Active);
        eventually("idle", || feed.state() == MicState::Idle);
        assert_eq!(module.read::<u32>(OFF_FLAGS), 0);

        let written = module.read::<i64>(OFF_WRITE_FRAME) - (CAPACITY_FRAMES as i64 - 100);
        assert!(
            written > 9600 + 40_000,
            "a second of silence follows: {written}"
        );
        let left = |frame: usize| {
            let slot = (CAPACITY_FRAMES - 100 + frame) % CAPACITY_FRAMES;
            module.read::<f32>(HEADER_BYTES + slot * 8)
        };
        assert!((0..9600).all(|i| (left(i) - 0.5).abs() < 1e-3));
        assert!((9600..20_000).all(|i| left(i) == 0.0));
    }

    #[test]
    fn cleanup_keeps_the_heartbeat_without_sounds() {
        let name = unique("cleanup");
        let module = module(&name, VERSION);
        let feed = MicFeed::with_mapping(&name);
        feed.set_cleanup(VoiceCleanup {
            enabled: true,
            strength: 0.75,
            gate: 0.4,
        });
        if is_studio_running() {
            return; // Studio owns the module on this computer right now
        }
        eventually("cleanup flag", || {
            module.read::<u32>(OFF_FLAGS) == FLAG_NOISE_SUPPRESSION
        });
        assert_eq!(module.read::<f32>(OFF_NOISE_STRENGTH), 0.75);
        assert_eq!(module.read::<f32>(OFF_GATE_THRESHOLD), 0.4);
        assert!(module.read::<i64>(OFF_APP_HEARTBEAT) > 0);
        feed.set_cleanup(VoiceCleanup::default());
        eventually("switched off", || module.read::<u32>(OFF_FLAGS) == 0);
    }

    #[test]
    fn other_versions_are_not_touched() {
        let name = unique("version");
        let module = module(&name, VERSION + 1);
        let feed = MicFeed::with_mapping(&name);
        feed.add(voice(24_000));
        eventually("incompatible", || feed.state() == MicState::Incompatible);
        assert_eq!(module.read::<i64>(OFF_APP_HEARTBEAT), 0);
    }

    #[test]
    fn without_a_module_there_is_no_listener() {
        let feed = MicFeed::with_mapping(&unique("none"));
        feed.add(voice(24_000));
        eventually("no listener", || feed.state() == MicState::NoListener);
        assert_eq!(feed.mic_level(), None);
    }
}
