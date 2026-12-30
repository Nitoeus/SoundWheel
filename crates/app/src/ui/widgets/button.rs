//! Buttons with text or with an icon only.

use eframe::egui::{
    self, Align2, Color32, CursorIcon, Rect, Response, Role, Sense, Ui, Vec2, WidgetInfo, pos2,
    vec2,
};

use super::CONTROL_HEIGHT;
use crate::ui::theme::{CORNER, bold, icon_font, palette};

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
