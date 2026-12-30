//! Platform-independent core of SoundWheel: data model, settings, localization,
//! emoji lookup, sound packs and wheel geometry.

pub mod clips;
pub mod emoji;
pub mod geometry;
pub mod i18n;
pub mod importer;
pub mod logger;
pub mod model;
pub mod pack;
pub mod shared;
pub mod store;
pub mod text;
pub mod version;
pub mod wheel;

use std::hash::{BuildHasher, Hasher, RandomState};
use std::path::Path;

/// Audio file extensions the app accepts (lowercase, without the dot).
pub const AUDIO_EXTENSIONS: [&str; 7] = ["wav", "mp3", "ogg", "flac", "aac", "m4a", "wma"];

/// True when the file extension is one the app can play.
pub fn is_audio_file(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| AUDIO_EXTENSIONS.iter().any(|x| x.eq_ignore_ascii_case(e)))
}

/// 64 random bits (std seeds every `RandomState` differently).
fn random_u64() -> u64 {
    let mut hasher = RandomState::new().build_hasher();
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
    hasher.write_u128(now.map_or(0, |d| d.as_nanos()));
    hasher.finish()
}

/// A unique id (32 hex digits).
pub fn new_id() -> String {
    format!("{:016x}{:016x}", random_u64(), random_u64())
}

/// A random index below `len` (`len` must be greater than zero).
pub fn random_index(len: usize) -> usize {
    (random_u64() % len as u64) as usize
}

/// An empty folder for one test.
#[cfg(test)]
pub(crate) fn test_dir(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("soundwheel-test-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("test folder");
    dir
}

#[cfg(test)]
mod tests {
    use crate::model::*;

    #[test]
    fn ids_are_unique() {
        let ids: std::collections::HashSet<_> = (0..1000).map(|_| super::new_id()).collect();
        assert_eq!(ids.len(), 1000);
        assert!(ids.iter().all(|i| i.len() == 32));
    }

    #[test]
    fn cleans_file_names() {
        assert_eq!(
            clean_file_name(r"C:\x\vine_boom-sound.mp3"),
            "Vine Boom Sound"
        );
        assert_eq!(clean_file_name("FBI open UP.wav"), "FBI Open UP");
        assert_eq!(clean_file_name("___.wav"), "___");
    }

    #[test]
    fn a_binding_belongs_to_one_action() {
        let key = HotkeyBinding::new(CTRL, 0x31);
        let mut s = AppSettings {
            stop_hotkey: Some(key),
            ..Default::default()
        };
        let sound = Sound {
            hotkey: Some(key),
            ..Default::default()
        };
        s.boards.push(Board {
            sounds: vec![sound],
            ..Default::default()
        });
        s.release_binding(key);
        assert_eq!(s.stop_hotkey, None);
        assert_eq!(s.boards[0].sounds[0].hotkey, None);
        assert!(s.wheel_hotkey.is_some());
    }

    #[test]
    fn variants_are_deduplicated() {
        let mut s = Sound {
            path: "A.wav".into(),
            variants: Some(vec![
                "a.wav".into(),
                " b.wav ".into(),
                "B.WAV".into(),
                "".into(),
            ]),
            speed: f32::NAN,
            ..Default::default()
        };
        s.normalize();
        assert_eq!(s.variants, Some(vec!["b.wav".to_owned()]));
        assert_eq!((s.speed, s.name.as_str()), (1.0, "A"));
    }
}
