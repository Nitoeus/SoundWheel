//! The parts of the window that Windows draws: title bar and border.

use windows::Win32::Foundation::{COLORREF, HWND};
use windows::Win32::Graphics::Dwm::{
    DWMWA_BORDER_COLOR, DWMWA_CAPTION_COLOR, DWMWA_COLOR_NONE, DWMWA_TEXT_COLOR,
};
use windows::core::Result;

use crate::own_window::{find, set_attribute};

pub struct WindowFrame(isize);

impl WindowFrame {
    /// The frame of the window with this title that belongs to the calling thread.
    pub fn find(title: &str) -> Option<Self> {
        find(title).map(|window| Self(window.0 as isize))
    }

    /// Colors the title bar and removes the gray border. Windows 10 does not support this and
    /// keeps its own look.
    pub fn blend_in(&self, background: [u8; 3], text: [u8; 3]) {
        if let Err(e) = self.set_colors(background, text) {
            log::info!("Windows keeps its own window frame: {e}");
        }
    }

    fn set_colors(&self, background: [u8; 3], text: [u8; 3]) -> Result<()> {
        let window = HWND(self.0 as *mut _);
        set_attribute(window, DWMWA_BORDER_COLOR, COLORREF(DWMWA_COLOR_NONE))?;
        set_attribute(window, DWMWA_CAPTION_COLOR, color_ref(background))?;
        set_attribute(window, DWMWA_TEXT_COLOR, color_ref(text))
    }
}

/// Windows stores colors as `0x00BBGGRR`.
fn color_ref([r, g, b]: [u8; 3]) -> COLORREF {
    COLORREF(u32::from_le_bytes([r, g, b, 0]))
}

#[cfg(test)]
mod tests {
    use super::color_ref;

    #[test]
    fn colors_are_stored_in_windows_order() {
        assert_eq!(color_ref([0x12, 0x34, 0x56]).0, 0x0056_3412);
    }
}
