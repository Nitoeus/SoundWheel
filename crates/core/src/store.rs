//! Loads and saves `settings.json`.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::model::AppSettings;

const FILE_NAME: &str = "settings.json";
/// The version before the last one saved.
const BACKUP_NAME: &str = "settings.json.bak";

pub struct SettingsStore {
    directory: PathBuf,
}

impl SettingsStore {
    pub fn new(directory: PathBuf) -> Self {
        Self { directory }
    }

    pub fn directory(&self) -> &Path {
        &self.directory
    }

    fn path(&self) -> PathBuf {
        self.directory.join(FILE_NAME)
    }

    pub fn exists(&self) -> bool {
        self.path().exists()
    }

    /// Reads the settings. A broken file is kept as a copy; the backup or defaults are used.
    pub fn load(&self) -> AppSettings {
        let mut settings = match self.read(FILE_NAME) {
            Ok(settings) => settings,
            Err(e) if e.kind() == io::ErrorKind::NotFound => AppSettings::default(),
            Err(e) => {
                log::error!("Settings could not be read; using the backup: {e}");
                self.keep_broken_copy();
                self.read(BACKUP_NAME).unwrap_or_else(|e| {
                    log::error!("No usable backup, starting with defaults: {e}");
                    AppSettings::default()
                })
            }
        };
        settings.normalize();
        settings
    }

    fn read(&self, name: &str) -> io::Result<AppSettings> {
        let text = fs::read_to_string(self.directory.join(name))?;
        serde_json::from_str(text.trim_start_matches('\u{feff}')).map_err(io::Error::other)
    }

    /// Writes to a temporary file first, so a crash never leaves a half-written file.
    pub fn save(&self, settings: &AppSettings) -> io::Result<()> {
        fs::create_dir_all(&self.directory)?;
        let path = self.path();
        let tmp = self.directory.join("settings.json.tmp");
        fs::write(&tmp, serde_json::to_string_pretty(settings)?)?;
        if path.exists() {
            fs::copy(&path, self.directory.join(BACKUP_NAME))?;
        }
        fs::rename(tmp, path)
    }

    fn keep_broken_copy(&self) {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        let target = self.directory.join(format!("settings.broken-{stamp}.json"));
        if let Err(e) = fs::copy(self.path(), target) {
            log::warn!("Could not keep the broken settings file: {e}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{ALT, Board, HotkeyBinding, Sound, Theme};
    use crate::test_dir;

    #[test]
    fn round_trips() {
        let store = SettingsStore::new(test_dir("store-roundtrip"));
        let sound = Sound {
            name: "Şaka".into(),
            path: "a.wav".into(),
            hotkey: Some(HotkeyBinding::new(ALT, 0x31)),
            speed: 1.25,
            looped: true,
            ..Default::default()
        };
        let mut settings = AppSettings {
            theme: Theme::Dark,
            ..Default::default()
        };
        settings.boards.push(Board {
            sounds: vec![sound],
            ..Default::default()
        });
        settings.normalize();
        store.save(&settings).unwrap();
        store.save(&settings).unwrap();
        assert_eq!(store.load(), settings);
        assert!(store.directory().join("settings.json.bak").exists());
    }

    #[test]
    fn reads_files_of_the_csharp_version() {
        let json = r##"{
          "Boards": [{"Id":"b1","Name":"Klasik","Icon":"🎵","ShowOnWheel":true,"Sounds":[
            {"Id":"s1","Name":"Boom","Path":"C:\\x\\boom.mp3","Volume":80,
             "TrimStartMs":100,"TrimEndMs":50,"Hotkey":{"Modifiers":3,"VirtualKey":49},
             "Loop":true,"Speed":1.5,"HoldToPlay":true}]}],
          "SelectedBoardId":"b1","Volume":250,"Overlap":true,
          "WheelHotkey":{"Modifiers":1,"VirtualKey":81},"WheelSize":9999,
          "Theme":"dark","Language":"tr","AccentColor":"nope",
          "PttProfiles":[{"ProcessName":" cs2.EXE ","Key":86}],"SomethingNew":1 }"##;
        let dir = test_dir("store-csharp");
        fs::write(dir.join(FILE_NAME), json).unwrap();
        let s = SettingsStore::new(dir).load();
        let sound = s.sound("s1").unwrap();
        assert_eq!(sound.hotkey.unwrap().to_string(), "Ctrl + Alt + 1");
        assert!(sound.looped && sound.hold_to_play);
        assert_eq!(sound.trim_end_ms, 0, "an end before the start is dropped");
        assert_eq!((s.volume, s.wheel_size), (100, 640.0));
        assert_eq!(s.accent_color, crate::model::DEFAULT_ACCENT);
        assert_eq!(s.ptt_profiles[0].process_name, "cs2");
    }

    #[test]
    fn a_broken_file_is_replaced_by_the_backup() {
        let store = SettingsStore::new(test_dir("store-backup"));
        let mut settings = AppSettings::default();
        settings.normalize();
        settings.volume = 33;
        store.save(&settings).unwrap();
        store.save(&settings).unwrap();
        fs::write(store.path(), "").unwrap();
        assert_eq!(store.load().volume, 33);
    }

    #[test]
    fn broken_file_is_kept_and_defaults_are_used() {
        let dir = test_dir("store-broken");
        fs::write(dir.join(FILE_NAME), "{ not json").unwrap();
        let settings = SettingsStore::new(dir.clone()).load();
        assert_eq!(settings.boards.len(), 1);
        let is_copy = |f: fs::DirEntry| f.file_name().to_string_lossy().contains("broken");
        assert!(fs::read_dir(dir).unwrap().flatten().any(is_copy));
    }
}
