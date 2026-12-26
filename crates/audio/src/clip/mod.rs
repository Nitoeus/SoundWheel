//! Instant clips: records what the output device plays and saves the last seconds on demand.

mod ring;
mod wav;

use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use parking_lot::{Condvar, Mutex};
use soundwheel_core::clips::unique_path;
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::core::Result;

use crate::com::ComGuard;
use crate::wasapi::{CaptureStream, Flow, default_id, open_device};
use ring::Ring;

const BUFFER_MS: i64 = 200;
const POLL: Duration = Duration::from_millis(20);
const RETRY: Duration = Duration::from_millis(1500);
const DEFAULT_CHECK: Duration = Duration::from_secs(1);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ClipConfig {
    pub enabled: bool,
    pub seconds: u32,
    /// Output device to record; `None` = default.
    pub device: Option<String>,
}

struct State {
    config: ClipConfig,
    /// Grows with every change, so the thread notices it.
    revision: u32,
    ring: Option<Ring>,
    quit: bool,
}

struct Shared {
    state: Mutex<State>,
    wake: Condvar,
}

/// While disabled there is no capture and no buffer.
pub struct ClipRecorder {
    shared: Arc<Shared>,
    thread: Option<JoinHandle<()>>,
}

impl ClipRecorder {
    pub fn new(config: ClipConfig) -> Self {
        let state = State {
            config,
            revision: 0,
            ring: None,
            quit: false,
        };
        let shared = Arc::new(Shared {
            state: Mutex::new(state),
            wake: Condvar::new(),
        });
        let for_thread = shared.clone();
        let thread = thread::Builder::new()
            .name("clip recorder".into())
            .spawn(move || run(&for_thread));
        if let Err(e) = &thread {
            log::error!("Clip recorder thread could not start: {e}");
        }
        Self {
            shared,
            thread: thread.ok(),
        }
    }

    pub fn configure(&self, config: ClipConfig) {
        let mut state = self.shared.state.lock();
        if state.config != config {
            state.config = config;
            state.revision += 1;
            self.shared.wake.notify_all();
        }
    }

    /// Saves the buffered audio into `folder`; `None` when there was nothing to hear.
    pub fn save(&self, folder: &Path, trim: bool) -> io::Result<Option<PathBuf>> {
        let samples = match &self.shared.state.lock().ring {
            Some(ring) => ring.snapshot(Instant::now()),
            None => return Ok(None),
        };
        if samples.iter().all(|s| *s == 0) {
            return Ok(None);
        }
        let samples = if trim {
            wav::trim_silence(&samples)
        } else {
            &samples
        };
        std::fs::create_dir_all(folder)?;
        let path = unique_path(folder, &local_stamp());
        wav::write(&path, samples)?;
        Ok(Some(path))
    }
}

impl Drop for ClipRecorder {
    fn drop(&mut self) {
        self.shared.state.lock().quit = true;
        self.shared.wake.notify_all();
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

fn local_stamp() -> String {
    let t = unsafe { GetLocalTime() };
    format!(
        "{:04}-{:02}-{:02}_{:02}-{:02}-{:02}",
        t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond
    )
}

fn run(shared: &Shared) {
    let _com = ComGuard::new();
    loop {
        let (config, revision) = {
            let mut state = shared.state.lock();
            if !state.config.enabled {
                state.ring = None;
            }
            while !state.config.enabled && !state.quit {
                shared.wake.wait(&mut state);
            }
            if state.quit {
                return;
            }
            state.ring = Some(Ring::new(state.config.seconds));
            (state.config.clone(), state.revision)
        };
        if let Err(e) = record(shared, &config, revision) {
            log::warn!("Clip recorder stopped: {e}");
            let mut state = shared.state.lock();
            if state.revision == revision && !state.quit {
                shared.wake.wait_for(&mut state, RETRY);
            }
        }
    }
}

/// Records until the configuration or the default device changes.
fn record(shared: &Shared, config: &ClipConfig, revision: u32) -> Result<()> {
    let device = open_device(config.device.as_deref(), Flow::Output)?;
    let stream = CaptureStream::open(&device, true, BUFFER_MS)?;
    log::info!("Clip recorder started ({} s)", config.seconds);
    let mut last_check = Instant::now();
    loop {
        {
            let mut state = shared.state.lock();
            if state.revision != revision || state.quit {
                return Ok(());
            }
            if let Some(ring) = &mut state.ring {
                stream.read(|block| ring.push(block, Instant::now()))?;
            }
        }
        if device.is_default && last_check.elapsed() > DEFAULT_CHECK {
            last_check = Instant::now();
            if default_id(Flow::Output).is_some_and(|id| id != device.id) {
                return Ok(());
            }
        }
        thread::sleep(POLL);
    }
}
