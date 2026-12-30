//! Remembers which sounds wait for their file, so that they can still be stopped.

use std::collections::HashMap;

/// Play requests whose file is being read.
#[derive(Default)]
pub struct Loading {
    /// Number of the newest play request.
    newest: u64,
    /// Sound id → its request that waits. A newer one of the same sound replaces it.
    waiting: HashMap<String, u64>,
}

impl Loading {
    /// Counts a play request that starts at once.
    pub fn skip(&mut self, sound_id: &str) {
        self.newest += 1;
        self.waiting.remove(sound_id);
    }

    /// Notes that a sound waits for its file and returns the number of the request.
    pub fn begin(&mut self, sound_id: &str) -> u64 {
        self.newest += 1;
        self.waiting.insert(sound_id.to_owned(), self.newest);
        self.newest
    }

    /// The file was read; true when the sound should still play. Without `overlap` only the
    /// newest request may.
    pub fn finish(&mut self, sound_id: &str, request: u64, overlap: bool) -> bool {
        if self.waiting.get(sound_id) != Some(&request) {
            return false;
        }
        self.waiting.remove(sound_id);
        overlap || self.newest == request
    }

    /// Returns true when the sound was waiting.
    pub fn cancel(&mut self, sound_id: &str) -> bool {
        self.waiting.remove(sound_id).is_some()
    }

    pub fn cancel_all(&mut self) {
        self.waiting.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_stopped_sound_does_not_start_later() {
        let mut loading = Loading::default();
        let request = loading.begin("a");
        assert!(loading.cancel("a"));
        assert!(!loading.finish("a", request, true));
        assert!(!loading.cancel("a"));

        let request = loading.begin("a");
        loading.cancel_all();
        assert!(!loading.finish("a", request, true));
    }

    #[test]
    fn a_sound_started_twice_plays_once() {
        let mut loading = Loading::default();
        let (first, second) = (loading.begin("a"), loading.begin("a"));
        assert!(!loading.finish("a", first, true));
        assert!(loading.finish("a", second, true));
    }

    #[test]
    fn only_overlapping_sounds_survive_a_newer_one() {
        for overlap in [false, true] {
            let mut loading = Loading::default();
            let old = loading.begin("a");
            loading.skip("b");
            assert_eq!(loading.finish("a", old, overlap), overlap);
        }
    }
}
