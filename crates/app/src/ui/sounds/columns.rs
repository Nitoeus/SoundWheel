//! Where the parts of a row go.

use eframe::egui::Rect;

use super::EDGE;

pub const HOTKEY_WIDTH: f32 = 168.0;
pub const VOLUME_WIDTH: f32 = 210.0;
pub const MENU_WIDTH: f32 = 32.0;
/// Space between two columns.
const GAP: f32 = 14.0;

/// Which columns fit, and where they start.
pub struct Columns {
    pub hotkey: Option<f32>,
    /// Volume and speed. Without it, both are in the menu of the sound.
    pub volume: Option<f32>,
    pub menu: f32,
    pub name_right: f32,
}

impl Columns {
    pub fn new(row: Rect) -> Self {
        let menu = row.right() - EDGE / 2.0 - MENU_WIDTH;
        let mut right = menu - GAP / 2.0;
        let mut column = |width: f32, needed: f32| {
            (row.width() >= needed).then(|| {
                right -= width + GAP;
                right + GAP
            })
        };
        let volume = column(VOLUME_WIDTH, 620.0);
        let hotkey = column(HOTKEY_WIDTH, 400.0);
        Self {
            hotkey,
            volume,
            menu,
            name_right: right,
        }
    }
}
