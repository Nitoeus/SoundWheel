//! Keeps the window invisible when the app starts in the tray. The window library always
//! shows the first frame, so Windows is told not to draw the window until it is wanted.

use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Dwm::DWMWA_CLOAK;
use windows::core::{BOOL, Result};

use crate::own_window::{find, set_attribute};

/// A cloaked window; [`reveal`](Self::reveal) makes it drawable again.
pub struct HiddenStart(isize);

impl HiddenStart {
    /// Cloaks the window with this title that belongs to the calling thread.
    pub fn cloak(title: &str) -> Option<Self> {
        let window = find(title)?;
        set_cloak(window, true)
            .inspect_err(|e| log::warn!("The window may flash at the start: {e}"))
            .ok()?;
        Some(Self(window.0 as isize))
    }

    pub fn reveal(self) {
        if let Err(e) = set_cloak(HWND(self.0 as *mut _), false) {
            log::error!("The window could not be revealed: {e}");
        }
    }
}

fn set_cloak(window: HWND, on: bool) -> Result<()> {
    set_attribute(window, DWMWA_CLOAK, BOOL::from(on))
}
