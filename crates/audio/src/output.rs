//! Headphone output: a thread that opens the device while sounds play.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::*};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use parking_lot::Mutex;
use windows::core::Result;

use crate::com::{ComGuard, ProAudioThread};
use crate::mixer::Mixer;
use crate::wasapi::{Flow, RenderStream, default_id, open_device};

const LATENCY_MS: i64 = 40;
/// The device is closed after this much silence.
const IDLE_CLOSE: Duration = Duration::from_secs(20);
const DEFAULT_CHECK: Duration = Duration::from_secs(1);
const STALLED: Duration = Duration::from_secs(2);
const MAX_RETRIES: u32 = 3;

struct Shared {
    mixer: Arc<Mixer>,
    device: Mutex<Option<String>>,
    /// Grows when another device was chosen.
    device_change: AtomicU32,
    quit: AtomicBool,
    failed: AtomicBool,
}

pub struct Output {
    shared: Arc<Shared>,
    thread: Option<JoinHandle<()>>,
}

impl Output {
    pub fn new(mixer: Arc<Mixer>, device: Option<String>) -> Self {
        let shared = Arc::new(Shared {
            mixer,
            device: Mutex::new(device),
            device_change: AtomicU32::new(0),
            quit: AtomicBool::new(false),
            failed: AtomicBool::new(false),
        });
        let for_thread = shared.clone();
        let thread = thread::Builder::new()
            .name("audio output".into())
            .spawn(move || run(&for_thread));
        if let Err(e) = &thread {
            log::error!("Audio output thread could not start: {e}");
        }
        Self {
            shared,
            thread: thread.ok(),
        }
    }

    pub fn set_device(&self, device: Option<String>) {
        let mut current = self.shared.device.lock();
        if *current != device {
            *current = device;
            self.shared.device_change.fetch_add(1, Release);
        }
    }

    /// True until [`take_failure`](Self::take_failure) was called.
    pub fn has_failed(&self) -> bool {
        self.shared.failed.load(Acquire)
    }

    /// True once after the device could not be opened.
    pub fn take_failure(&self) -> bool {
        self.shared.failed.swap(false, AcqRel)
    }
}

impl Drop for Output {
    fn drop(&mut self) {
        self.shared.quit.store(true, Release);
        self.shared.mixer.notify();
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

fn run(shared: &Shared) {
    let _com = ComGuard::new();
    let _priority = ProAudioThread::new();
    let mut retries = 0;
    while !shared.quit.load(Acquire) {
        if shared.mixer.is_empty() {
            // The timeout only guards against a wake-up lost between the two checks.
            shared.mixer.wait(Some(Duration::from_secs(1)));
            continue;
        }
        let opened = Instant::now();
        let Err(e) = play(shared) else {
            retries = 0;
            continue;
        };
        log::warn!("Audio output stopped: {e}");
        if opened.elapsed() > DEFAULT_CHECK {
            retries = 0;
        }
        retries += 1;
        if retries > MAX_RETRIES {
            retries = 0;
            // First the failure: whoever sees that nothing plays anymore must also find it.
            shared.failed.store(true, Release);
            shared.mixer.clear();
        }
        thread::sleep(Duration::from_millis(150));
    }
    shared.mixer.clear();
}

/// Plays until the device should be closed (idle, changed or quitting) or fails.
fn play(shared: &Shared) -> Result<()> {
    let change = shared.device_change.load(Acquire);
    let wanted = shared.device.lock().clone();
    let device = open_device(wanted.as_deref(), Flow::Output)?;
    let stream = RenderStream::open(&device, LATENCY_MS)?;
    let mut volume = shared.mixer.volume();
    stream.fill(|out| shared.mixer.render(out, &mut volume))?;
    stream.start()?;

    let mut last_sound = Instant::now();
    let mut last_buffer = Instant::now();
    let mut last_check = Instant::now();
    loop {
        if shared.quit.load(Acquire) || shared.device_change.load(Acquire) != change {
            return Ok(());
        }
        if stream.wait(200) {
            last_buffer = Instant::now();
        } else if last_buffer.elapsed() > STALLED {
            return Err(windows::Win32::Media::Audio::AUDCLNT_E_DEVICE_INVALIDATED.into());
        }
        stream.fill(|out| shared.mixer.render(out, &mut volume))?;

        if !shared.mixer.is_empty() {
            last_sound = Instant::now();
        } else if last_sound.elapsed() > IDLE_CLOSE {
            return Ok(());
        }
        if device.is_default && last_check.elapsed() > DEFAULT_CHECK {
            last_check = Instant::now();
            if default_id(Flow::Output).is_some_and(|id| id != device.id) {
                return Ok(());
            }
        }
    }
}
