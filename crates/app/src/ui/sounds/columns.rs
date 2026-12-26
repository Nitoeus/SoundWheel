//! Where the parts of a row go, and the captions above them.

use eframe::egui::{Align2, Rect, Ui, pos2};
use soundwheel_core::i18n::t;

use super::EDGE;
use crate::ui::theme::{bold, palette};

pub const DURATION_WIDTH: f32 = 56.0;
pub const HOTKEY_WIDTH: f32 = 168.0;
pub const VOLUME_WIDTH: f32 = 206.0;
pub const MENU_WIDTH: f32 = 32.0;
/// Space between two columns.
const GAP: f32 = 14.0;
/// Where the slider and the speed start inside the volume column.
const SLIDER_INSET: f32 = 8.0;
const SPEED_CENTER: f32 = 183.0;

/// Which columns fit, and where they start.
pub struct Columns {
    pub duration: Option<f32>,
    pub hotkey: Option<f32>,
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
        let volume = column(VOLUME_WIDTH, 660.0);
        let hotkey = column(HOTKEY_WIDTH, 400.0);
        let duration = column(DURATION_WIDTH, 500.0);
        Self {
            duration,
            hotkey,
            volume,
            menu,
            name_right: right,
        }
    }
}

/// Captions above the list; `row` has the width of a row.
pub fn paint_header(ui: &Ui, row: Rect) {
    let columns = Columns::new(row);
    let paint = |x: f32, align: Align2, text: &str| {
        let position = pos2(x, row.center().y);
        ui.painter()
            .text(position, align, text, bold(12.0), palette().subtle);
    };
    paint(row.left() + EDGE, Align2::LEFT_CENTER, t("col_sound"));
    if let Some(x) = columns.duration {
        paint(x, Align2::LEFT_CENTER, t("col_duration"));
    }
    if let Some(x) = columns.hotkey {
        paint(x, Align2::LEFT_CENTER, t("col_hotkey"));
    }
    if let Some(x) = columns.volume {
        paint(x + SLIDER_INSET, Align2::LEFT_CENTER, t("volume"));
        paint(x + SPEED_CENTER, Align2::CENTER_CENTER, t("col_speed"));
    }
}
