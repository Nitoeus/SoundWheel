//! Controls used all over the window.

use std::ops::RangeInclusive;

use eframe::egui::text::{LayoutJob, TextWrapping};
use eframe::egui::{
    self, Align, Align2, Color32, CornerRadius, CursorIcon, FontId, Frame, Key, Layout, Margin,
    Rect, Response, Role, Sense, Stroke, StrokeKind, Ui, UiBuilder, Vec2, WidgetInfo, pos2, vec2,
};

use soundwheel_core::i18n::tf;

use super::theme::{CARD_CORNER, CORNER, HOVER_TIME, bold, font, icon_font, palette};

pub const CONTROL_HEIGHT: f32 = 32.0;
const MENU_WIDTH: f32 = 250.0;
pub const PERCENT_WIDTH: f32 = 36.0;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Primary,
    Normal,
    /// Without background until hovered.
    Quiet,
    Danger,
}

/// Background and text color of a button.
fn button_colors(kind: Kind, response: &Response) -> (Color32, Color32) {
    let p = palette();
    let pressed = response.is_pointer_button_down_on();
    let hovered = response.hovered() || response.has_focus();
    let pick = |normal, hover, down| match (pressed, hovered) {
        (true, _) => down,
        (_, true) => hover,
        _ => normal,
    };
    match kind {
        Kind::Primary => {
            let fill = pick(
                p.accent,
                p.accent.gamma_multiply(0.88),
                p.accent.gamma_multiply(0.75),
            );
            (fill, p.on_accent)
        }
        Kind::Normal => (pick(p.surface2, p.pressed, p.track), p.text),
        Kind::Quiet => (pick(Color32::TRANSPARENT, p.hover, p.pressed), p.secondary),
        Kind::Danger => {
            let tint = |a| p.danger.gamma_multiply(a);
            (pick(tint(0.16), tint(0.26), tint(0.36)), p.danger)
        }
    }
}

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

/// Button with an optional icon in front of the text.
pub fn button(ui: &mut Ui, kind: Kind, icon: Option<&str>, text: &str) -> Response {
    let text_font = bold(13.5);
    let galley = ui
        .painter()
        .layout_no_wrap(text.to_owned(), text_font, Color32::PLACEHOLDER);
    let icon_width = if icon.is_some() { 22.0 } else { 0.0 };
    let size = vec2(galley.size().x + icon_width + 26.0, CONTROL_HEIGHT);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    response.widget_info(|| WidgetInfo::labeled(Role::Button, ui.is_enabled(), text));
    let (fill, color) = button_colors(kind, &response);
    let painter = ui.painter();
    painter.rect_filled(rect, CORNER, fill);
    let left = rect.left() + 13.0;
    if let Some(icon) = icon {
        let center = pos2(left + 7.0, rect.center().y);
        painter.text(center, Align2::CENTER_CENTER, icon, icon_font(14.0), color);
    }
    let position = pos2(left + icon_width, rect.center().y - galley.size().y / 2.0);
    painter.galley(position, galley, color);
    response.on_hover_cursor(CursorIcon::PointingHand)
}

/// Square button that shows only an icon; `tip` explains it.
pub fn icon_button(ui: &mut Ui, icon: &str, tip: &str, active: bool) -> Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(CONTROL_HEIGHT), Sense::click());
    paint_icon_button(ui, rect, &response, icon, tip, active);
    response
        .on_hover_cursor(CursorIcon::PointingHand)
        .on_hover_text(tip)
}

/// [`icon_button`] at a fixed place, on top of what is already there.
pub fn icon_button_at(ui: &Ui, rect: Rect, id: egui::Id, icon: &str, tip: &str) -> Response {
    let response = ui.interact(rect, id, Sense::click());
    paint_icon_button(ui, rect, &response, icon, tip, false);
    response
        .on_hover_cursor(CursorIcon::PointingHand)
        .on_hover_text(tip)
}

fn paint_icon_button(
    ui: &Ui,
    rect: Rect,
    response: &Response,
    icon: &str,
    tip: &str,
    active: bool,
) {
    let p = palette();
    response.widget_info(|| WidgetInfo::labeled(Role::Button, ui.is_enabled(), tip));
    let (mut fill, mut color) = button_colors(Kind::Quiet, response);
    if active {
        fill = p
            .accent
            .gamma_multiply(if response.hovered() { 0.26 } else { 0.18 });
        color = p.accent;
    }
    ui.painter().rect_filled(rect, CORNER, fill);
    ui.painter().text(
        rect.center(),
        Align2::CENTER_CENTER,
        icon,
        icon_font(16.0),
        color,
    );
}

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
    painter.circle_filled(knob, 5.0 + 1.5 * grown, p.accent);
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

/// Text on one line that ends with "…" when it does not fit.
pub fn line(
    ui: &Ui,
    text: &str,
    font: FontId,
    color: Color32,
    width: f32,
) -> std::sync::Arc<egui::Galley> {
    let mut job = LayoutJob::simple_singleline(text.to_owned(), font, color);
    job.wrap = TextWrapping::truncate_at_width(width.max(0.0));
    ui.painter().layout_job(job)
}

/// Small caption above a group.
pub fn caption(ui: &mut Ui, text: &str) {
    ui.label(
        egui::RichText::new(text)
            .font(bold(12.0))
            .color(palette().subtle),
    );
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

/// Entry of a context menu.
pub fn menu_item(ui: &mut Ui, icon: &str, text: &str) -> bool {
    menu_entry(ui, icon, text, palette().text)
}

/// Entry of a context menu that removes something.
pub fn menu_danger(ui: &mut Ui, icon: &str, text: &str) -> bool {
    menu_entry(ui, icon, text, palette().danger)
}

fn menu_entry(ui: &mut Ui, icon: &str, text: &str, color: Color32) -> bool {
    let p = palette();
    let galley = ui
        .painter()
        .layout_no_wrap(text.to_owned(), font(13.5), color);
    let width = (galley.size().x + 46.0).max(MENU_WIDTH);
    let (rect, response) = ui.allocate_exact_size(vec2(width, 30.0), Sense::click());
    response.widget_info(|| WidgetInfo::labeled(Role::Button, ui.is_enabled(), text));
    let color = if ui.is_enabled() { color } else { p.subtle };
    if response.hovered() || response.has_focus() {
        ui.painter().rect_filled(rect, CORNER, p.pressed);
    }
    let icon_center = pos2(rect.left() + 17.0, rect.center().y);
    ui.painter().text(
        icon_center,
        Align2::CENTER_CENTER,
        icon,
        icon_font(14.0),
        color,
    );
    let position = pos2(rect.left() + 34.0, rect.center().y - galley.size().y / 2.0);
    ui.painter().galley(position, galley, color);
    if response.clicked() {
        ui.close();
    }
    response.clicked()
}

/// Rounded label.
pub fn badge(painter: &egui::Painter, left_center: egui::Pos2, text: &str, color: Color32) -> f32 {
    let galley = painter.layout_no_wrap(text.to_owned(), bold(11.0), color);
    let size = galley.size() + vec2(12.0, 4.0);
    let rect = Rect::from_min_size(pos2(left_center.x, left_center.y - size.y / 2.0), size);
    painter.rect_filled(rect, 5, color.gamma_multiply(0.14));
    painter.galley(rect.min + vec2(6.0, 2.0), galley, color);
    size.x
}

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
