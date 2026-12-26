//! Small RAII helpers for COM, kernel handles and thread priority.

use windows::Win32::Foundation::{CloseHandle, HANDLE, WAIT_OBJECT_0};
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx, CoUninitialize};
use windows::Win32::System::Threading::{
    AvRevertMmThreadCharacteristics, AvSetMmThreadCharacteristicsW, CreateEventW,
    WaitForSingleObject,
};
use windows::core::{Result, w};

/// Initializes COM on this thread for as long as it lives.
pub struct ComGuard(bool);

impl ComGuard {
    pub fn new() -> Self {
        // Fails when the thread already uses another mode; COM works there as well.
        Self(unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok())
    }
}

impl Default for ComGuard {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for ComGuard {
    fn drop(&mut self) {
        if self.0 {
            unsafe { CoUninitialize() };
        }
    }
}

/// A kernel handle that is closed when dropped.
pub struct Handle(pub HANDLE);

impl Drop for Handle {
    fn drop(&mut self) {
        let _ = unsafe { CloseHandle(self.0) };
    }
}

/// An auto-reset event.
pub struct Event(Handle);

impl Event {
    pub fn new() -> Result<Self> {
        Ok(Self(Handle(unsafe {
            CreateEventW(None, false, false, None)?
        })))
    }

    pub fn raw(&self) -> HANDLE {
        self.0.0
    }

    /// True when signaled, false on timeout.
    pub fn wait(&self, ms: u32) -> bool {
        unsafe { WaitForSingleObject(self.raw(), ms) == WAIT_OBJECT_0 }
    }
}

/// Real-time audio scheduling for the current thread.
pub struct ProAudioThread(Option<HANDLE>);

impl ProAudioThread {
    pub fn new() -> Self {
        let mut index = 0;
        Self(unsafe { AvSetMmThreadCharacteristicsW(w!("Pro Audio"), &mut index) }.ok())
    }
}

impl Drop for ProAudioThread {
    fn drop(&mut self) {
        if let Some(handle) = self.0 {
            let _ = unsafe { AvRevertMmThreadCharacteristics(handle) };
        }
    }
}
