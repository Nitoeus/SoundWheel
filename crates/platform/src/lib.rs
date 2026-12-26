//! Everything SoundWheel needs from Windows: hotkeys, the wheel window, tray, microphone
//! module setup, updates.

pub mod hidden_start;
pub mod input;
pub mod instance;
pub mod locale;
pub mod mic_module;
pub mod overlay;
mod own_window;
pub mod process;
pub mod raw_input;
pub mod screen;
pub mod shell;
pub mod startup;
pub mod tray;
pub mod update;
pub mod window_frame;
