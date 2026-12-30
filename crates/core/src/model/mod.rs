//! Data model stored in `settings.json`.

mod board;
mod hotkey;
mod settings;
mod sound;

pub use board::Board;
pub use hotkey::{ALT, CTRL, HotkeyBinding, SHIFT, WIN, key_name, set_layout_names};
pub use settings::{AppSettings, DEFAULT_ACCENT, Language, MAX_WHEEL_SLICES, PttProfile, Theme};
pub use sound::{MAX_VOLUME, Sound, clean_file_name};
