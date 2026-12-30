//! Global hotkeys, mouse input for the wheel and push-to-talk.

mod hooks;
mod keys;
mod layout;
mod mouse;
mod ptt;
mod send;

use soundwheel_core::model::HotkeyBinding;

pub use hooks::Hooks;
pub use layout::layout_key_name;
pub use ptt::PushToTalk;

/// What a hotkey does.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum HotkeyId {
    Wheel,
    Stop,
    Random,
    Clip,
    /// Plays the sound with this id.
    Sound(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum InputEvent {
    Hotkey {
        id: HotkeyId,
        pressed: bool,
    },
    /// Result of a capture; `None` = cancelled with Esc.
    Captured(Option<HotkeyBinding>),
    /// Mouse wheel notches while the wheel is open; positive = away from the user.
    Scrolled(i32),
    /// Right click while the wheel is open.
    RightClicked,
    /// Mouse movement kept from other programs, relative to the frozen cursor.
    BlockedMove {
        dx: i32,
        dy: i32,
    },
}
