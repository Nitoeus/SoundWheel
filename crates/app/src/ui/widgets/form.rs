//! Blocks and rows of the settings.

use std::ops::RangeInclusive;

use eframe::egui::{
    Align, Align2, Frame, Layout, Margin, Rect, RichText, Sense, Ui, UiBuilder, pos2, vec2,
};

use super::{CONTROL_HEIGHT, slider, toggle};
use crate::ui::theme::{CARD_CORNER, bold, font, palette};

/// Small caption above a group.
pub fn caption(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text).font(bold(12.0)).color(palette().subtle));
}

/// Block of settings on its own background, with a caption above.
pub fn card(ui: &mut Ui, title: &str, contents: impl FnOnce(&mut Ui)) {
    let p = palette();
    ui.add_space(14.0);
    caption(ui, title);
    ui.add_space(2.0);
    Frame::new()
        .fill(p.surface)
        .shadow(p.card_shadow())
        .corner_radius(CARD_CORNER)
        .inner_margin(Margin::symmetric(16, 8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            contents(ui);
        });
}

/// Title and explanation on the left, controls on the right (laid out from the right edge).
pub fn row(
    ui: &mut Ui,
    title: &str,
    hint: &str,
    control_width: f32,
    controls: impl FnOnce(&mut Ui),
) {
    let p = palette();
    let width = ui.available_width();
    let text_width = (width - control_width - 16.0).max(80.0);
    let layout = |text: &str, font, color| {
        ui.painter()
            .layout(text.to_owned(), font, color, text_width)
    };
    let title = layout(title, font(14.0), p.text);
    let hint = (!hint.is_empty()).then(|| layout(hint, font(12.0), p.subtle));
    let text_height = title.size().y + hint.as_ref().map_or(0.0, |h| h.size().y + 2.0);
    let height = text_height.max(CONTROL_HEIGHT) + 14.0;
    let (rect, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());

    let mut position = pos2(rect.left(), rect.center().y - text_height / 2.0);
    let title_height = title.size().y;
    ui.painter().galley(position, title, p.text);
    if let Some(hint) = hint {
        position.y += title_height + 2.0;
        ui.painter().galley(position, hint, p.subtle);
    }
    let right = Rect::from_min_max(pos2(rect.right() - control_width, rect.top()), rect.max);
    let builder = UiBuilder::new()
        .max_rect(right)
        .layout(Layout::right_to_left(Align::Center));
    controls(&mut ui.new_child(builder));
}

/// Row with a switch; returns true when it was clicked.
pub fn toggle_row(ui: &mut Ui, title: &str, hint: &str, on: bool) -> bool {
    let mut clicked = false;
    row(ui, title, hint, 60.0, |ui| {
        clicked = toggle(ui, on, title).clicked()
    });
    clicked
}

/// Row with a slider and its value; returns the new value when it changed.
pub fn slider_row(
    ui: &mut Ui,
    title: &str,
    value: i32,
    range: RangeInclusive<i32>,
    step: i32,
    format: impl Fn(i32) -> String,
) -> Option<i32> {
    let mut changed = None;
    row(ui, title, "", 290.0, |ui| {
        let (rect, _) = ui.allocate_exact_size(vec2(62.0, 24.0), Sense::hover());
        changed = slider(ui, value, range, step, 210.0, title);
        let text = format(changed.unwrap_or(value));
        let p = palette();
        ui.painter().text(
            rect.right_center(),
            Align2::RIGHT_CENTER,
            text,
            bold(13.0),
            p.secondary,
        );
    });
    changed
}

/// Thin line between two rows of a card.
pub fn separator(ui: &mut Ui) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), Sense::hover());
    ui.painter().rect_filled(rect, 0, palette().divider);
}
