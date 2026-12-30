//! Slider and switch.

use std::ops::RangeInclusive;

use eframe::egui::{
    self, Align2, Color32, CornerRadius, CursorIcon, Key, Rect, Response, Role, Sense, Stroke,
    StrokeKind, Ui, WidgetInfo, pos2, vec2,
};
use soundwheel_core::i18n::tf;

use super::PERCENT_WIDTH;
use crate::ui::theme::{HOVER_TIME, font, palette};

/// On/off switch. The caller changes the value when it was clicked.
pub fn toggle(ui: &mut Ui, on: bool, label: &str) -> Response {
    let p = palette();
    let (rect, response) = ui.allocate_exact_size(vec2(42.0, 24.0), Sense::click());
    response.widget_info(|| WidgetInfo::selected(Role::CheckBox, ui.is_enabled(), on, label));
    let t = ui.animate_bool_responsive(response.id, on);
    let fill = p.track.lerp_to_gamma(p.accent, t);
    let radius = rect.height() / 2.0;
    ui.painter().rect_filled(rect, CornerRadius::same(12), fill);
    if response.has_focus() {
        let ring = rect.expand(2.0);
        ui.painter().rect_stroke(
            ring,
            CornerRadius::same(14),
            Stroke::new(1.5, p.accent),
            StrokeKind::Outside,
        );
    }
    let x = egui::lerp(rect.left() + radius..=rect.right() - radius, t);
    ui.painter()
        .circle_filled(pos2(x, rect.center().y), radius - 3.5, Color32::WHITE);
    response.on_hover_cursor(CursorIcon::PointingHand)
}

/// Slider for whole numbers; returns the new value when it changed.
pub fn slider(
    ui: &mut Ui,
    value: i32,
    range: RangeInclusive<i32>,
    step: i32,
    width: f32,
    label: &str,
) -> Option<i32> {
    slider_with_knob(ui, value, range, step, width, label, 5.0)
}

/// [`slider`] without a knob until it is used, for places with many of them.
pub fn slim_slider(
    ui: &mut Ui,
    value: i32,
    range: RangeInclusive<i32>,
    step: i32,
    width: f32,
    label: &str,
) -> Option<i32> {
    slider_with_knob(ui, value, range, step, width, label, 0.0)
}

/// `knob_radius` is its size while the slider is not used.
fn slider_with_knob(
    ui: &mut Ui,
    value: i32,
    range: RangeInclusive<i32>,
    step: i32,
    width: f32,
    label: &str,
    knob_radius: f32,
) -> Option<i32> {
    let p = palette();
    let (low, high) = (*range.start(), *range.end());
    let (rect, mut response) = ui.allocate_exact_size(vec2(width, 24.0), Sense::click_and_drag());
    let track = rect.shrink2(vec2(8.0, 0.0));
    let snap = |v: f32| ((v / step as f32).round() as i32 * step).clamp(low, high);
    let mut new = value;
    if let Some(pointer) = response
        .interact_pointer_pos()
        .filter(|_| response.is_pointer_button_down_on() || response.dragged())
    {
        let t = ((pointer.x - track.left()) / track.width()).clamp(0.0, 1.0);
        new = snap(low as f32 + t * (high - low) as f32);
        response.request_focus();
    }
    if response.has_focus() {
        // Arrow keys change the value instead of moving the focus.
        ui.memory_mut(|m| {
            m.set_focus_lock_filter(
                response.id,
                egui::EventFilter {
                    horizontal_arrows: true,
                    ..Default::default()
                },
            );
        });
        let presses = ui.input(|i| {
            i.num_presses(Key::ArrowRight) as i32 - i.num_presses(Key::ArrowLeft) as i32
        });
        new = (new + presses * step).clamp(low, high);
    }
    if new != value {
        response.mark_changed();
    }
    response.widget_info(|| WidgetInfo::slider(ui.is_enabled(), f64::from(new), label));

    let t = (new - low) as f32 / (high - low).max(1) as f32;
    let x = egui::lerp(track.x_range(), t);
    let line = |from: f32, to: f32| {
        Rect::from_min_max(
            pos2(from, rect.center().y - 2.0),
            pos2(to, rect.center().y + 2.0),
        )
    };
    let painter = ui.painter();
    painter.rect_filled(line(track.left(), track.right()), 2, p.track);
    painter.rect_filled(line(track.left(), x), 2, p.accent);
    let active = response.hovered() || response.dragged() || response.has_focus();
    let grown = ui
        .ctx()
        .animate_bool_with_time(response.id.with("knob"), active, HOVER_TIME);
    let knob = pos2(x, rect.center().y);
    painter.circle_filled(
        knob,
        5.0 + 5.0 * grown,
        p.accent.gamma_multiply(0.25 * grown),
    );
    painter.circle_filled(knob, egui::lerp(knob_radius..=6.5, grown), p.accent);
    response.on_hover_cursor(CursorIcon::PointingHand);
    (new != value).then_some(new)
}

/// Percentage next to a slider, in a fixed width so that nothing moves.
pub fn percent(ui: &mut Ui, value: i32) {
    let (rect, _) = ui.allocate_exact_size(vec2(PERCENT_WIDTH, 24.0), Sense::hover());
    ui.painter().text(
        rect.right_center(),
        Align2::RIGHT_CENTER,
        tf("percent", &[("value", &value)]),
        font(12.0),
        palette().secondary,
    );
}
