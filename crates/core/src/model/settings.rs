use serde::{Deserialize, Serialize};

use super::{ALT, Board, HotkeyBinding, Sound, key_name};

pub const MAX_WHEEL_SLICES: usize = 12;
pub const DEFAULT_ACCENT: &str = "#22C55E";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Theme {
    Light,
    Dark,
    #[default]
    #[serde(other)]
    System,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Language {
    Tr,
    En,
    #[default]
    #[serde(other)]
    System,
}

/// Per-app push-to-talk key (matched by the foreground process name).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct PttProfile {
    pub process_name: String,
    /// Virtual-key code, 0 = the default key.
    pub key: i32,
}

impl PttProfile {
    pub fn key_name(&self) -> String {
        key_name(self.key)
    }

    /// Trims the name and removes a trailing `.exe`.
    pub fn normalize_process_name(name: &str) -> String {
        let name = name.trim();
        match name
            .len()
            .checked_sub(4)
            .and_then(|cut| name.split_at_checked(cut))
        {
            Some((stem, ext)) if ext.eq_ignore_ascii_case(".exe") => stem.to_owned(),
            _ => name.to_owned(),
        }
    }
}

/// Everything the app stores. Field names match the file of the C# version.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct AppSettings {
    pub boards: Vec<Board>,
    pub selected_board_id: Option<String>,
    /// Output device id; `None` = Windows default.
    pub output_device_id: Option<String>,
    pub volume: i32,
    /// Sounds play over each other instead of replacing the previous one.
    pub overlap: bool,
    pub wheel_hotkey: Option<HotkeyBinding>,
    pub stop_hotkey: Option<HotkeyBinding>,
    pub random_hotkey: Option<HotkeyBinding>,
    pub wheel_size: f64,
    pub wheel_at_center: bool,
    pub wheel_block_input: bool,
    pub theme: Theme,
    pub language: Language,
    pub close_to_tray: bool,
    pub auto_format_names: bool,
    pub auto_emoji: bool,
    pub auto_check_updates: bool,
    pub accent_color: String,
    pub send_to_mic: bool,
    pub mic_volume: i32,
    pub mute_mic_while_playing: bool,
    pub noise_suppression: bool,
    pub noise_strength: i32,
    pub voice_gate: bool,
    pub gate_threshold: i32,
    pub ptt_enabled: bool,
    /// Virtual-key code, 0 = none.
    pub ptt_key: i32,
    pub ptt_release_delay_ms: i32,
    pub ptt_profiles: Vec<PttProfile>,
    pub clip_enabled: bool,
    pub clip_seconds: i32,
    pub clip_auto_trim_silence: bool,
    pub clip_hotkey: Option<HotkeyBinding>,
    pub clip_board_id: Option<String>,
    pub osd_enabled: bool,
    pub osd_on_play: bool,
    pub osd_on_clip: bool,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            boards: Vec::new(),
            selected_board_id: None,
            output_device_id: None,
            volume: 50,
            overlap: false,
            wheel_hotkey: Some(HotkeyBinding::new(ALT, 0x51)),
            stop_hotkey: Some(HotkeyBinding::new(ALT, 0x57)),
            random_hotkey: None,
            wheel_size: 520.0,
            wheel_at_center: true,
            wheel_block_input: false,
            theme: Theme::System,
            language: Language::System,
            close_to_tray: true,
            auto_format_names: true,
            auto_emoji: true,
            auto_check_updates: true,
            accent_color: DEFAULT_ACCENT.to_owned(),
            send_to_mic: true,
            mic_volume: 50,
            mute_mic_while_playing: false,
            noise_suppression: false,
            noise_strength: 100,
            voice_gate: true,
            gate_threshold: 50,
            ptt_enabled: false,
            ptt_key: 0,
            ptt_release_delay_ms: 300,
            ptt_profiles: Vec::new(),
            clip_enabled: false,
            clip_seconds: 10,
            clip_auto_trim_silence: true,
            clip_hotkey: Some(HotkeyBinding::new(ALT, 0x43)),
            clip_board_id: None,
            osd_enabled: true,
            osd_on_play: true,
            osd_on_clip: true,
        }
    }
}

impl AppSettings {
    pub fn normalize(&mut self) {
        if self.boards.is_empty() {
            self.boards
                .push(Board::named(crate::i18n::t("default_list"), "🎵"));
        }
        self.boards.iter_mut().for_each(Board::normalize);
        if self.selected_index().is_none() {
            self.selected_board_id = Some(self.boards[0].id.clone());
        }
        self.volume = self.volume.clamp(0, 100);
        self.mic_volume = self.mic_volume.clamp(0, 100);
        self.noise_strength = self.noise_strength.clamp(0, 100);
        self.gate_threshold = self.gate_threshold.clamp(5, 95);
        self.ptt_release_delay_ms = self.ptt_release_delay_ms.clamp(0, 3000);
        self.clip_seconds = self.clip_seconds.clamp(5, 30);
        self.wheel_size = if self.wheel_size.is_finite() {
            self.wheel_size.clamp(240.0, 640.0)
        } else {
            520.0
        };
        if !(0..256).contains(&self.ptt_key) {
            self.ptt_key = 0;
        }
        for slot in self.global_hotkeys_mut() {
            *slot = slot.filter(HotkeyBinding::is_valid);
        }
        for p in &mut self.ptt_profiles {
            p.process_name = PttProfile::normalize_process_name(&p.process_name);
        }
        self.ptt_profiles
            .retain(|p| !p.process_name.is_empty() && (0..256).contains(&p.key));
        if parse_color(&self.accent_color).is_none() {
            self.accent_color = DEFAULT_ACCENT.to_owned();
        }
    }

    fn global_hotkeys_mut(&mut self) -> [&mut Option<HotkeyBinding>; 4] {
        [
            &mut self.wheel_hotkey,
            &mut self.stop_hotkey,
            &mut self.random_hotkey,
            &mut self.clip_hotkey,
        ]
    }

    fn selected_index(&self) -> Option<usize> {
        let id = self.selected_board_id.as_ref()?;
        self.boards.iter().position(|b| &b.id == id)
    }

    /// The selected list, or the first one.
    pub fn selected_board(&self) -> Option<&Board> {
        self.boards.get(self.selected_index().unwrap_or(0))
    }

    pub fn board(&self, id: &str) -> Option<&Board> {
        self.boards.iter().find(|b| b.id == id)
    }

    pub fn board_mut(&mut self, id: &str) -> Option<&mut Board> {
        self.boards.iter_mut().find(|b| b.id == id)
    }

    pub fn sounds(&self) -> impl Iterator<Item = &Sound> {
        self.boards.iter().flat_map(|b| &b.sounds)
    }

    pub fn sound(&self, id: &str) -> Option<&Sound> {
        self.sounds().find(|s| s.id == id)
    }

    pub fn sound_mut(&mut self, id: &str) -> Option<&mut Sound> {
        self.boards
            .iter_mut()
            .flat_map(|b| &mut b.sounds)
            .find(|s| s.id == id)
    }

    /// Removes `binding` wherever it is used, so one combination never triggers two actions.
    pub fn release_binding(&mut self, binding: HotkeyBinding) {
        for slot in self.global_hotkeys_mut() {
            if *slot == Some(binding) {
                *slot = None;
            }
        }
        for sound in self.boards.iter_mut().flat_map(|b| &mut b.sounds) {
            if sound.hotkey == Some(binding) {
                sound.hotkey = None;
            }
        }
    }

    /// True when a global action or a sound uses `binding`.
    pub fn is_bound(&self, binding: HotkeyBinding) -> bool {
        [
            self.wheel_hotkey,
            self.stop_hotkey,
            self.random_hotkey,
            self.clip_hotkey,
        ]
        .into_iter()
        .chain(self.sounds().map(|s| s.hotkey))
        .any(|slot| slot == Some(binding))
    }

    /// Accent color as RGB.
    pub fn accent_rgb(&self) -> [u8; 3] {
        parse_color(&self.accent_color).unwrap_or([0x22, 0xC5, 0x5E])
    }
}

fn parse_color(text: &str) -> Option<[u8; 3]> {
    let hex = text.strip_prefix('#').filter(|h| h.len() == 6)?;
    let value = u32::from_str_radix(hex, 16).ok()?;
    Some([(value >> 16) as u8, (value >> 8) as u8, value as u8])
}
