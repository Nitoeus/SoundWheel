//! The settings shared between threads.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, PoisonError, RwLock};

use crate::model::AppSettings;

/// Readers get a cheap snapshot; writers change a copy that replaces it.
pub struct SharedSettings {
    current: RwLock<Arc<AppSettings>>,
    version: AtomicU64,
}

impl SharedSettings {
    pub fn new(settings: AppSettings) -> Self {
        Self {
            current: RwLock::new(Arc::new(settings)),
            version: AtomicU64::new(0),
        }
    }

    pub fn get(&self) -> Arc<AppSettings> {
        self.current
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    pub fn edit<R>(&self, change: impl FnOnce(&mut AppSettings) -> R) -> R {
        let mut current = self.current.write().unwrap_or_else(PoisonError::into_inner);
        let result = change(Arc::make_mut(&mut current));
        self.version.fetch_add(1, Ordering::Release);
        result
    }

    /// Grows with every [`edit`](Self::edit); used to notice unsaved changes.
    pub fn version(&self) -> u64 {
        self.version.load(Ordering::Acquire)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snapshots_do_not_change() {
        let shared = SharedSettings::new(AppSettings::default());
        let before = shared.get();
        shared.edit(|s| s.volume = 7);
        assert_eq!(
            (before.volume, shared.get().volume, shared.version()),
            (50, 7, 1)
        );
    }
}
