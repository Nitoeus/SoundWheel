//! Shapes and texts the controls are drawn with.

use std::sync::Arc;

use eframe::egui::text::{LayoutJob, TextWrapping};
use eframe::egui::{self, Align2, Color32, FontId, Rect, Response, Stroke, StrokeKind, Ui, vec2};

use crate::ui::theme::{CORNER, HOVER_TIME, bold, palette};

/// Color of an area that lights up softly while the mouse is on it.
pub fn hover_color(ui: &Ui, response: &Response, normal: Color32, hover: Color32) -> Color32 {
    let on = response.hovered() || response.has_focus();
    let t = ui
        .ctx()
        .animate_bool_with_time(response.id.with("hover"), on, HOVER_TIME);
    normal.lerp_to_gamma(hover, t)
}

/// Background of an entry in a navigation list.
pub fn navigation_color(ui: &Ui, response: &Response, active: bool) -> Color32 {
    let p = palette();
    if active {
        return hover_color(
            ui,
            response,
            p.accent.gamma_multiply(0.15),
            p.accent.gamma_multiply(0.22),
        );
    }
    let hover = if p.light { p.pressed } else { p.hover };
    hover_color(ui, response, Color32::TRANSPARENT, hover)
}

/// Draws the shape of a key: a small plate that stands on a darker one.
fn paint_key(painter: &egui::Painter, rect: Rect) {
    const KEY_CORNER: u8 = 6;
    const DEPTH: f32 = 2.0;
    let p = palette();
    let (top, side) = if p.light {
        (p.surface, p.track)
    } else {
        (p.pressed, p.surface)
    };
    painter.rect_filled(rect.translate(vec2(0.0, DEPTH)), KEY_CORNER, side);
    painter.rect_filled(rect, KEY_CORNER, top);
}

/// Panel behind a group of things; stands out by its color and, in light colors, a shadow.
pub fn paint_card(painter: &egui::Painter, rect: Rect, corner: u8) {
    let p = palette();
    painter.add(p.card_shadow().as_shape(rect, corner));
    painter.rect_filled(rect, corner, p.surface);
}

/// Shows which text field has the keyboard.
pub fn focus_ring(ui: &Ui, field: &Response) {
    if !field.has_focus() {
        return;
    }
    let stroke = Stroke::new(1.5, palette().accent);
    ui.painter()
        .rect_stroke(field.rect, CORNER, stroke, StrokeKind::Inside);
}

/// Text on a key that ends at `right_center`.
pub fn key_label(painter: &egui::Painter, right_center: egui::Pos2, text: &str) {
    let p = palette();
    let galley = painter.layout_no_wrap(text.to_owned(), bold(11.5), p.text);
    let size = galley.size() + vec2(14.0, 6.0);
    let rect = Align2::RIGHT_CENTER.anchor_size(right_center, size);
    paint_key(painter, rect);
    let position = rect.center() - galley.size() / 2.0;
    painter.galley(position, galley, p.text);
}

/// Text on one line that ends with "…" when it does not fit.
pub fn line(ui: &Ui, text: &str, font: FontId, color: Color32, width: f32) -> Arc<egui::Galley> {
    let mut job = LayoutJob::simple_singleline(text.to_owned(), font, color);
    job.wrap = TextWrapping::truncate_at_width(width.max(0.0));
    ui.painter().layout_job(job)
}
