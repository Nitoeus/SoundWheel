//! "Listen to myself": plays the microphone on the headphones.

use std::collections::VecDeque;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::{self, JoinHandle};

use windows::core::Result;

use crate::RATE;
use crate::com::{ComGuard, ProAudioThread};
use crate::wasapi::{CaptureStream, Flow, RenderStream, open_device};

const LATENCY_MS: i64 = 40;
/// Older audio is dropped, so the delay never grows.
const MAX_QUEUED: usize = RATE as usize * 2 * 160 / 1000;

/// Runs until dropped.
pub struct MicPreview {
    quit: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl MicPreview {
    pub fn start(microphone: Option<String>, output: Option<String>) -> Self {
        let quit = Arc::new(AtomicBool::new(false));
        let stop = quit.clone();
        let thread = thread::Builder::new()
            .name("microphone preview".into())
            .spawn(move || {
                if let Err(e) = run(microphone.as_deref(), output.as_deref(), &stop) {
                    log::warn!("Microphone preview stopped: {e}");
                }
            });
        Self {
            quit,
            thread: thread.ok(),
        }
    }

    /// False once the preview ended by itself (no microphone, device unplugged).
    pub fn is_running(&self) -> bool {
        self.thread.as_ref().is_some_and(|t| !t.is_finished())
    }
}

impl Drop for MicPreview {
    fn drop(&mut self) {
        self.quit.store(true, Ordering::Release);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

fn run(microphone: Option<&str>, output: Option<&str>, quit: &AtomicBool) -> Result<()> {
    let _com = ComGuard::new();
    let _priority = ProAudioThread::new();
    let capture = CaptureStream::open(&open_device(microphone, Flow::Input)?, false, LATENCY_MS)?;
    let render = RenderStream::open(&open_device(output, Flow::Output)?, LATENCY_MS)?;
    let mut queue: VecDeque<f32> = VecDeque::with_capacity(MAX_QUEUED * 2);
    render.fill(|out| out.fill(0.0))?;
    render.start()?;
    while !quit.load(Ordering::Acquire) {
        render.wait(200);
        capture.read(|block| queue.extend(block))?;
        let extra = queue.len().saturating_sub(MAX_QUEUED);
        queue.drain(..extra);
        render.fill(|out| {
            // Whole frames only, so left and right never swap.
            for frame in out.as_chunks_mut::<2>().0 {
                frame[0] = queue.pop_front().unwrap_or(0.0);
                frame[1] = queue.pop_front().unwrap_or(0.0);
            }
        })?;
    }
    Ok(())
}
