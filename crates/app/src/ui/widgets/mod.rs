//! Controls used all over the window.

mod button;
mod form;
mod menu;
mod paint;
mod slider;

pub use button::{Kind, button, icon_button, icon_button_at};
pub use form::{caption, card, row, separator, slider_row, toggle_row};
pub use menu::{MENU_WIDTH, menu_danger, menu_item};
pub use paint::{focus_ring, hover_color, key_label, line, navigation_color, paint_card};
pub use slider::{percent, slider, slim_slider, toggle};

pub const CONTROL_HEIGHT: f32 = 32.0;
pub const PERCENT_WIDTH: f32 = 36.0;

/// `m:ss`, or `s.s s` for short sounds.
pub fn format_duration(ms: u32) -> String {
    if ms < 10_000 {
        return format!("{:.1} s", ms as f32 / 1000.0);
    }
    let seconds = (ms + 500) / 1000;
    format!("{}:{:02}", seconds / 60, seconds % 60)
}

#[cfg(test)]
mod tests {
    use super::format_duration;

    #[test]
    fn durations() {
        assert_eq!(format_duration(1234), "1.2 s");
        assert_eq!(format_duration(10_000), "0:10");
        assert_eq!(format_duration(59_700), "1:00");
        assert_eq!(format_duration(125_000), "2:05");
    }
}
