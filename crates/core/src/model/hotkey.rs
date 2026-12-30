use std::fmt;
use std::sync::OnceLock;

use serde::{Deserialize, Serialize};

use crate::i18n::t;

pub const ALT: u32 = 1;
pub const CTRL: u32 = 2;
pub const SHIFT: u32 = 4;
pub const WIN: u32 = 8;

/// A key combination: modifier bits plus a Win32 virtual-key code.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct HotkeyBinding {
    pub modifiers: u32,
    pub virtual_key: i32,
}

impl HotkeyBinding {
    pub const fn new(modifiers: u32, virtual_key: i32) -> Self {
        Self {
            modifiers,
            virtual_key,
        }
    }

    pub fn is_valid(&self) -> bool {
        (1..256).contains(&self.virtual_key)
    }
}

impl fmt::Display for HotkeyBinding {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (bit, name) in [(CTRL, "Ctrl"), (ALT, "Alt"), (SHIFT, "Shift"), (WIN, "Win")] {
            if self.modifiers & bit != 0 {
                write!(f, "{name} + ")?;
            }
        }
        f.write_str(&key_name(self.virtual_key))
    }
}

/// Finds what is printed on a key in the keyboard layout in use.
type LayoutNames = fn(i32) -> Option<String>;

static LAYOUT_NAMES: OnceLock<LayoutNames> = OnceLock::new();

/// Lets the platform name the keys that differ between keyboard layouts (Ğ, Ü, Ş …).
pub fn set_layout_names(names: LayoutNames) {
    let _ = LAYOUT_NAMES.set(names);
}

/// Display name of a virtual-key code.
pub fn key_name(vk: i32) -> String {
    let differs_between_layouts = matches!(vk, 0xBA..=0xC0 | 0xDB..=0xE2);
    if differs_between_layouts && let Some(name) = LAYOUT_NAMES.get().and_then(|names| names(vk)) {
        return name;
    }
    let name = match vk {
        0x04 => t("key_mouse_middle"),
        0x05 => t("key_mouse_4"),
        0x06 => t("key_mouse_5"),
        0x08 => "Backspace",
        0x09 => "Tab",
        0x0D => "Enter",
        0x10 => "Shift",
        0x11 => "Ctrl",
        0x12 => "Alt",
        0x13 => "Pause",
        0x14 => "Caps Lock",
        0x1B => "Esc",
        0x20 => "Space",
        0x21 => "Page Up",
        0x22 => "Page Down",
        0x23 => "End",
        0x24 => "Home",
        0x25 => "←",
        0x26 => "↑",
        0x27 => "→",
        0x28 => "↓",
        0x2C => "Print Screen",
        0x2D => "Insert",
        0x2E => "Delete",
        0x5B => "Win",
        0x5C => "Right Win",
        0x5D => "Menu",
        0x6A => "Num *",
        0x6B => "Num +",
        0x6D => "Num -",
        0x6E => "Num .",
        0x6F => "Num /",
        0x90 => "Num Lock",
        0x91 => "Scroll Lock",
        0xA0 => "Left Shift",
        0xA1 => "Right Shift",
        0xA2 => "Left Ctrl",
        0xA3 => "Right Ctrl",
        0xA4 => "Left Alt",
        0xA5 => "Right Alt",
        0xAD => t("key_volume_mute"),
        0xAE => t("key_volume_down"),
        0xAF => t("key_volume_up"),
        0xB0 => t("key_media_next"),
        0xB1 => t("key_media_previous"),
        0xB2 => t("key_media_stop"),
        0xB3 => t("key_media_play"),
        0xBA => ";",
        0xBB => "=",
        0xBC => ",",
        0xBD => "-",
        0xBE => ".",
        0xBF => "/",
        0xC0 => "`",
        0xDB => "[",
        0xDC | 0xE2 => "\\",
        0xDD => "]",
        0xDE => "'",
        0x30..=0x39 | 0x41..=0x5A => return char::from(vk as u8).to_string(),
        0x60..=0x69 => return format!("Num {}", vk - 0x60),
        0x70..=0x87 => return format!("F{}", vk - 0x6F),
        _ => return format!("VK {vk}"),
    };
    name.to_owned()
}
