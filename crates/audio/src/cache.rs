//! Keeps decoded sounds in memory (least recently used ones are dropped first)
//! and loads them in the background.

use std::collections::{HashMap, VecDeque};
use std::path::Path;
use std::sync::Arc;
use std::thread;

use parking_lot::{Condvar, Mutex};

use crate::SoundData;
use crate::decode::{self, DecodeError};

const MAX_BYTES: usize = 256 * 1024 * 1024;

/// What is known about a file's length.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Length {
    Ms(u32),
    Missing,
    /// The file is damaged, too long or of an unknown kind.
    Unreadable,
}

impl From<&DecodeError> for Length {
    fn from(error: &DecodeError) -> Self {
        match error {
            DecodeError::NotFound => Self::Missing,
            DecodeError::TooLong | DecodeError::Unsupported(_) => Self::Unreadable,
        }
    }
}

struct Entry {
    data: Arc<SoundData>,
    last_used: u64,
}

#[derive(Default)]
struct State {
    sounds: HashMap<String, Entry>,
    lengths: HashMap<String, Length>,
    queue: VecDeque<(String, bool)>,
    clock: u64,
    closed: bool,
}

struct Shared {
    state: Mutex<State>,
    wake: Condvar,
    max_bytes: usize,
    on_length: Box<dyn Fn() + Send + Sync>,
}

pub struct SoundCache(Arc<Shared>);

fn key(path: &str) -> String {
    path.to_lowercase()
}

impl SoundCache {
    /// `on_length` runs whenever a length became known.
    pub fn new(on_length: impl Fn() + Send + Sync + 'static) -> Self {
        Self::with_limit(MAX_BYTES, on_length)
    }

    fn with_limit(max_bytes: usize, on_length: impl Fn() + Send + Sync + 'static) -> Self {
        let shared = Arc::new(Shared {
            state: Mutex::default(),
            wake: Condvar::new(),
            max_bytes,
            on_length: Box::new(on_length),
        });
        let loader = shared.clone();
        if let Err(e) = thread::Builder::new()
            .name("sound loader".into())
            .spawn(move || loader.run())
        {
            log::error!("Sound loader could not start: {e}");
        }
        Self(shared)
    }

    /// The sound when it is already in memory.
    pub fn loaded(&self, path: &str) -> Option<Arc<SoundData>> {
        self.0.loaded(path)
    }

    /// The sound, decoding it now if needed. Blocks; not for the UI thread.
    pub fn get(&self, path: &str) -> Result<Arc<SoundData>, DecodeError> {
        self.0.get(path)
    }

    pub fn length(&self, path: &str) -> Option<Length> {
        self.0.state.lock().lengths.get(&key(path)).copied()
    }

    /// Reads the length, or the whole sound, in the background.
    pub fn enqueue(&self, path: &str, whole: bool) {
        if path.is_empty() {
            return;
        }
        let mut state = self.0.state.lock();
        // Sounds that must start instantly go before those whose length is only shown.
        let position = if whole {
            state.queue.iter().position(|(_, whole)| !whole)
        } else {
            None
        };
        let position = position.unwrap_or(state.queue.len());
        state.queue.insert(position, (path.to_owned(), whole));
        drop(state);
        self.0.wake.notify_one();
    }

    /// Drops everything known about a file (it was replaced or found again).
    pub fn forget(&self, path: &str) {
        let mut state = self.0.state.lock();
        state.sounds.remove(&key(path));
        state.lengths.remove(&key(path));
    }
}

impl Drop for SoundCache {
    fn drop(&mut self) {
        self.0.state.lock().closed = true;
        self.0.wake.notify_all();
    }
}

impl Shared {
    fn loaded(&self, path: &str) -> Option<Arc<SoundData>> {
        let mut state = self.state.lock();
        state.clock += 1;
        let clock = state.clock;
        let entry = state.sounds.get_mut(&key(path))?;
        entry.last_used = clock;
        Some(entry.data.clone())
    }

    fn get(&self, path: &str) -> Result<Arc<SoundData>, DecodeError> {
        if let Some(data) = self.loaded(path) {
            return Ok(data);
        }
        let result = decode::decode(Path::new(path)).map(Arc::new);
        match &result {
            Ok(data) => self.store(path, data.clone()),
            Err(e) => log::warn!("Sound could not be read: {path}: {e}"),
        }
        let length = result
            .as_ref()
            .map_or_else(Length::from, |d| Length::Ms(d.duration_ms()));
        self.report(path, length);
        result
    }

    fn store(&self, path: &str, data: Arc<SoundData>) {
        let mut state = self.state.lock();
        state.clock += 1;
        let entry = Entry {
            data,
            last_used: state.clock,
        };
        state.sounds.insert(key(path), entry);
        let mut total: usize = state.sounds.values().map(|e| e.data.bytes()).sum();
        while total > self.max_bytes && state.sounds.len() > 1 {
            let oldest = state.sounds.iter().min_by_key(|(_, e)| e.last_used);
            let Some(oldest) = oldest.map(|(k, _)| k.clone()) else {
                break;
            };
            total -= state.sounds.remove(&oldest).map_or(0, |e| e.data.bytes());
        }
    }

    fn report(&self, path: &str, length: Length) {
        if self.state.lock().lengths.insert(key(path), length) != Some(length) {
            (self.on_length)();
        }
    }

    fn run(&self) {
        loop {
            let mut state = self.state.lock();
            while state.queue.is_empty() && !state.closed {
                self.wake.wait(&mut state);
            }
            if state.closed {
                return;
            }
            let Some((path, whole)) = state.queue.pop_front() else {
                continue;
            };
            // A file that could not be read may be back by now.
            let known = matches!(state.lengths.get(&key(&path)), Some(Length::Ms(_)));
            drop(state);
            if whole {
                let _ = self.get(&path); // logged and reported there
            } else if !known {
                let length = decode::probe(Path::new(&path));
                self.report(&path, length.map_or_else(|e| Length::from(&e), Length::Ms));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn evicts_the_least_recently_used_sound() {
        let cache = SoundCache::with_limit(10_000, || ());
        let sound = || Arc::new(SoundData::new(vec![0; 2000])); // 4000 bytes
        cache.0.store("a", sound());
        cache.0.store("b", sound());
        assert!(cache.loaded("A").is_some());
        cache.0.store("c", sound());
        assert!(cache.loaded("a").is_some() && cache.loaded("c").is_some());
        assert!(cache.loaded("b").is_none());
    }

    #[test]
    fn missing_files_are_reported() {
        let cache = SoundCache::new(|| ());
        assert!(matches!(
            cache.get(r"C:\none\x.wav"),
            Err(DecodeError::NotFound)
        ));
        assert_eq!(cache.length(r"c:\NONE\x.wav"), Some(Length::Missing));
        let path =
            std::env::temp_dir().join(format!("soundwheel-broken-{}.wav", std::process::id()));
        std::fs::write(&path, b"not a sound").unwrap();
        let broken = path.to_string_lossy();
        assert!(cache.get(&broken).is_err());
        assert_eq!(cache.length(&broken), Some(Length::Unreadable));
        let _ = std::fs::remove_file(&path);
        cache.forget(r"C:\none\x.wav");
        assert_eq!(cache.length(r"C:\none\x.wav"), None);
    }

    #[test]
    fn a_file_that_is_back_is_read_again() {
        let path = std::env::temp_dir().join(format!("soundwheel-back-{}.wav", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let name = path.to_string_lossy().into_owned();
        let (send, changes) = std::sync::mpsc::channel();
        let cache = SoundCache::new(move || send.send(()).unwrap_or_default());
        let next = || {
            changes
                .recv_timeout(std::time::Duration::from_secs(5))
                .unwrap()
        };
        cache.enqueue(&name, false);
        next();
        assert_eq!(cache.length(&name), Some(Length::Missing));
        std::fs::write(&path, b"not a sound").unwrap();
        cache.enqueue(&name, false);
        next();
        assert_eq!(cache.length(&name), Some(Length::Unreadable));
        let _ = std::fs::remove_file(&path);
    }
}
