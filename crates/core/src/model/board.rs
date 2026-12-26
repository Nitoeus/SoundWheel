use serde::{Deserialize, Serialize};

use super::{Sound, sound::clean_optional};

/// A list of sounds. Its sounds also form one or more wheel pages.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct Board {
    pub id: String,
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
    pub show_on_wheel: bool,
    pub sounds: Vec<Sound>,
}

impl Default for Board {
    fn default() -> Self {
        Self {
            id: crate::new_id(),
            name: String::new(),
            icon: None,
            show_on_wheel: true,
            sounds: Vec::new(),
        }
    }
}

impl Board {
    pub fn named(name: impl Into<String>, icon: &str) -> Self {
        Self {
            name: name.into(),
            icon: Some(icon.to_owned()),
            ..Self::default()
        }
    }

    pub fn normalize(&mut self) {
        if self.id.trim().is_empty() {
            self.id = crate::new_id();
        }
        self.name = self.name.trim().to_owned();
        if self.name.is_empty() {
            self.name = crate::i18n::t("new_list").to_owned();
        }
        self.icon = clean_optional(self.icon.take());
        self.sounds.iter_mut().for_each(Sound::normalize);
    }

    /// True when a sound with this file is already in the list.
    pub fn contains_path(&self, path: &str) -> bool {
        self.sounds
            .iter()
            .any(|s| s.path.to_lowercase() == path.to_lowercase())
    }
}
