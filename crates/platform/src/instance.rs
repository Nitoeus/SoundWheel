//! Only one copy of the app runs; starting it again shows the running one, and the setup
//! program can ask it to close.

use std::thread;
use std::time::Duration;

use windows::Win32::Foundation::{
    CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HANDLE, WAIT_ABANDONED, WAIT_EVENT,
    WAIT_OBJECT_0,
};
use windows::Win32::System::Threading::{
    CreateEventW, CreateMutexW, INFINITE, OpenMutexW, SYNCHRONIZATION_SYNCHRONIZE, SetEvent,
    WaitForMultipleObjects, WaitForSingleObject,
};
use windows::core::{HSTRING, Result};

pub struct SingleInstance {
    mutex: HANDLE,
    show: HANDLE,
    quit: HANDLE,
}

fn event(name: &str, purpose: &str) -> Result<HANDLE> {
    let name = HSTRING::from(format!(r"Local\{name}.{purpose}"));
    unsafe { CreateEventW(None, false, false, &name) }
}

fn mutex_name(name: &str) -> HSTRING {
    HSTRING::from(format!(r"Local\{name}.Instance"))
}

fn is_ours(waited: WAIT_EVENT) -> bool {
    waited == WAIT_OBJECT_0 || waited == WAIT_ABANDONED
}

/// Asks a running copy to close and waits for it. Returns false when it still runs.
pub fn close_running(name: &str, wait: Duration) -> Result<bool> {
    unsafe {
        let mutex = OpenMutexW(SYNCHRONIZATION_SYNCHRONIZE, false, &mutex_name(name));
        let Ok(mutex) = mutex else {
            return Ok(true); // nothing runs
        };
        let quit = event(name, "Quit")?;
        SetEvent(quit)?;
        let closed = is_ours(WaitForSingleObject(mutex, wait.as_millis() as u32));
        CloseHandle(quit)?;
        CloseHandle(mutex)?;
        Ok(closed)
    }
}

impl SingleInstance {
    /// Returns `None` when another copy runs; that one is asked to show its window.
    pub fn acquire(name: &str) -> Result<Option<Self>> {
        unsafe {
            let (show, quit) = (event(name, "Show")?, event(name, "Quit")?);
            let mutex = CreateMutexW(None, true, &mutex_name(name))?;
            let exists = GetLastError() == ERROR_ALREADY_EXISTS;
            let this = Self { mutex, show, quit };
            if !exists || is_ours(WaitForSingleObject(mutex, 0)) {
                return Ok(Some(this));
            }
            SetEvent(show)?;
            Ok(None)
        }
    }

    /// Calls `on_show` whenever another copy was started, and `on_quit` when the setup
    /// program needs the app closed.
    pub fn listen(&self, on_show: impl Fn() + Send + 'static, on_quit: impl Fn() + Send + 'static) {
        let events = [self.show.0 as usize, self.quit.0 as usize];
        let listen = move || {
            let events = events.map(|e| HANDLE(e as *mut _));
            loop {
                match unsafe { WaitForMultipleObjects(&events, false, INFINITE) } {
                    WAIT_OBJECT_0 => on_show(),
                    WAIT_EVENT(1) => on_quit(),
                    _ => return,
                }
            }
        };
        if let Err(e) = thread::Builder::new().name("instance".into()).spawn(listen) {
            log::warn!("Second starts will not show the window: {e}");
        }
    }
}

impl Drop for SingleInstance {
    fn drop(&mut self) {
        // The events stay open: a listener may still wait for them.
        let _ = unsafe { CloseHandle(self.mutex) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc::channel;

    #[test]
    fn the_second_copy_shows_the_first() {
        let name = format!("SoundWheelTest.{}", std::process::id());
        assert!(close_running(&name, Duration::ZERO).unwrap());
        let first = SingleInstance::acquire(&name).unwrap().unwrap();
        let (tx, rx) = channel();
        let for_quit = tx.clone();
        first.listen(
            move || tx.send("show").unwrap(),
            move || for_quit.send("quit").unwrap(),
        );
        // Mutexes belong to a thread, so the "second copy" needs its own.
        let other = name.clone();
        let second = thread::spawn(move || {
            let started = SingleInstance::acquire(&other).unwrap().is_some();
            let closed = close_running(&other, Duration::from_millis(20)).unwrap();
            (started, closed)
        });
        assert_eq!(second.join().unwrap(), (false, false));
        let mut heard = [(); 2].map(|()| rx.recv_timeout(Duration::from_secs(2)).unwrap());
        heard.sort_unstable();
        assert_eq!(heard, ["quit", "show"]);
    }
}
