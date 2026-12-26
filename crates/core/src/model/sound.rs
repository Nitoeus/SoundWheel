use std::path::Path;

use serde::{Deserialize, Serialize};

use super::HotkeyBinding;

pub const MAX_VOLUME: i32 = 100;

/// One sound of the library.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct Sound {
    pub id: String,
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
    /// Full path of the audio file.
    pub path: String,
    /// Percent, 0..=100.
    pub volume: i32,
    pub trim_start_ms: i32,
    /// Playback stops here (ms from the file start); 0 = end of the file.
    pub trim_end_ms: i32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hotkey: Option<HotkeyBinding>,
    #[serde(rename = "Loop")]
    pub looped: bool,
    /// Speed / pitch multiplier, 0.5..=2.0.
    pub speed: f32,
    /// The hotkey plays only while it is held down.
    pub hold_to_play: bool,
    /// Extra files; each play picks one of them (or `path`) at random.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub variants: Option<Vec<String>>,
}

impl Default for Sound {
    fn default() -> Self {
        Self {
            id: crate::new_id(),
            name: String::new(),
            icon: None,
            path: String::new(),
            volume: MAX_VOLUME,
            trim_start_ms: 0,
            trim_end_ms: 0,
            hotkey: None,
            looped: false,
            speed: 1.0,
            hold_to_play: false,
            variants: None,
        }
    }
}

impl Sound {
    pub fn is_trimmed(&self) -> bool {
        self.trim_start_ms > 0 || self.trim_end_ms > 0
    }

    pub fn is_speed_changed(&self) -> bool {
        (self.speed - 1.0).abs() >= 0.01
    }

    pub fn has_variants(&self) -> bool {
        self.variants.as_ref().is_some_and(|v| !v.is_empty())
    }

    /// Brings every field into its valid range.
    pub fn normalize(&mut self) {
        if self.id.trim().is_empty() {
            self.id = crate::new_id();
        }
        self.name = self.name.trim().to_owned();
        if self.name.is_empty() {
            self.name = file_stem(&self.path);
        }
        self.icon = clean_optional(self.icon.take());
        self.volume = self.volume.clamp(0, MAX_VOLUME);
        self.speed = if self.speed.is_finite() {
            ((self.speed * 100.0).round() / 100.0).clamp(0.5, 2.0)
        } else {
            1.0
        };
        self.trim_start_ms = self.trim_start_ms.max(0);
        self.trim_end_ms = self.trim_end_ms.max(0);
        if self.trim_end_ms > 0 && self.trim_end_ms <= self.trim_start_ms {
            self.trim_end_ms = 0;
        }
        self.hotkey = self.hotkey.filter(HotkeyBinding::is_valid);
        self.normalize_variants();
    }

    fn normalize_variants(&mut self) {
        let Some(variants) = self.variants.take() else {
            return;
        };
        let mut seen = vec![self.path.to_lowercase()];
        let mut clean = Vec::new();
        for v in variants {
            let v = v.trim();
            let key = v.to_lowercase();
            if v.is_empty() || seen.contains(&key) {
                continue;
            }
            seen.push(key);
            clean.push(v.to_owned());
        }
        self.variants = (!clean.is_empty()).then_some(clean);
    }
}

pub(super) fn clean_optional(value: Option<String>) -> Option<String> {
    value.map(|v| v.trim().to_owned()).filter(|v| !v.is_empty())
}

fn file_stem(path: &str) -> String {
    Path::new(path)
        .file_stem()
        .map(|s| s.to_string_lossy().trim().to_owned())
        .unwrap_or_default()
}

/// Turns a raw file name into a readable title (`my_cool-sound.mp3` → `My Cool Sound`).
pub fn clean_file_name(path: &str) -> String {
    let raw = file_stem(path);
    let words: Vec<String> = raw
        .split(['_', '-', ' '])
        .filter(|w| !w.is_empty())
        .map(|w| {
            let mut chars = w.chars();
            match chars.next() {
                Some(first) if first.is_alphabetic() && !w.chars().any(char::is_uppercase) => {
                    crate::i18n::upper(first) + chars.as_str()
                }
                _ => w.to_owned(),
            }
        })
        .collect();
    if words.is_empty() {
        raw
    } else {
        words.join(" ")
    }
}
