//! Field that shows a hotkey, assigns a new one and removes it.

use eframe::egui::{
    Align2, Color32, CursorIcon, Rect, Role, Sense, Stroke, StrokeKind, Ui, WidgetInfo, pos2, vec2,
};
use soundwheel_core::i18n::t;

use super::theme::{CORNER, bold, icon_font, icons, palette, text_size};
use super::widgets::line;
use crate::engine::{CaptureTarget, Engine};

const HEIGHT: f32 = 28.0;
const PADDING: f32 = 10.0;
/// Width of the field in the settings.
pub const FIELD_WIDTH: f32 = 200.0;

/// `current` is the text of the assigned combination, if any. With `stretch` the field is
/// always `width` wide, otherwise only as wide as its text.
pub fn hotkey_field(
    ui: &mut Ui,
    engine: &Engine,
    target: &CaptureTarget,
    current: Option<&str>,
    width: f32,
    stretch: bool,
) {
    let p = palette();
    let capturing = engine.is_capturing(target);
    let text = match current {
        _ if capturing => t("press_key"),
        Some(current) => current,
        None => t("hotkey_add"),
    };
    // The part on the right cancels the assignment or removes the hotkey.
    let side = if capturing {
        Some((t("cancel"), t("cancel"), bold(12.0)))
    } else {
        current.map(|_| (icons::CLOSE, t("clear_hotkey"), icon_font(9.5)))
    };
    let side = side.map(|(label, tip, font)| {
        let galley = ui
            .painter()
            .layout_no_wrap(label.to_owned(), font, Color32::PLACEHOLDER);
        (galley, tip)
    });
    let side_width = side
        .as_ref()
        .map_or(0.0, |(galley, _)| (galley.size().x + 16.0).max(HEIGHT));
    let room = width - side_width - 2.0 * PADDING;
    // Long combinations lose their spaces before they lose letters.
    let compact = if text_size(ui, text, bold(12.0)).x > room {
        text.replace(" + ", "+")
    } else {
        text.to_owned()
    };
    let galley = line(ui, &compact, bold(12.0), Color32::PLACEHOLDER, room);
    let shortened = compact != text;
    let width = if stretch {
        width
    } else {
        galley.size().x + side_width + 2.0 * PADDING
    };
    let (rect, area) = ui.allocate_exact_size(vec2(width, HEIGHT), Sense::hover());
    let split = rect.right() - side_width;
    let main_rect = Rect::from_min_max(rect.min, pos2(split, rect.bottom()));
    let main = ui.interact(main_rect, area.id.with("key"), Sense::click());
    main.widget_info(|| WidgetInfo::labeled(Role::Button, ui.is_enabled(), text));

    let active = main.hovered() || main.has_focus();
    let (fill, color) = if capturing {
        (p.accent.gamma_multiply(0.15), p.accent)
    } else if active {
        (p.pressed, p.text)
    } else if current.is_some() {
        (p.surface2, p.text)
    } else {
        (p.surface2.gamma_multiply(0.5), p.secondary)
    };
    ui.painter().rect_filled(rect, CORNER - 2, fill);
    // Only while it waits for a key.
    let waiting = Stroke::new(1.0, p.accent);
    if capturing {
        ui.painter()
            .rect_stroke(rect, CORNER - 2, waiting, StrokeKind::Inside);
    }
    let position = Align2::CENTER_CENTER.anchor_size(main_rect.center(), galley.size());
    ui.painter().galley(position.min, galley, color);

    if let Some((galley, tip)) = side {
        let side_rect = Rect::from_min_max(pos2(split, rect.top()), rect.max);
        let response = ui.interact(side_rect, area.id.with("side"), Sense::click());
        response.widget_info(|| WidgetInfo::labeled(Role::Button, ui.is_enabled(), tip));
        if capturing {
            ui.painter()
                .vline(split, rect.shrink(1.0).y_range(), waiting);
        }
        let color = match (response.hovered() || response.has_focus(), capturing) {
            (true, false) => p.danger,
            (false, false) => p.secondary,
            (_, true) => p.text,
        };
        let position = Align2::CENTER_CENTER.anchor_size(side_rect.center(), galley.size());
        ui.painter().galley(position.min, galley, color);
        let clicked = response
            .on_hover_cursor(CursorIcon::PointingHand)
            .on_hover_text(tip)
            .clicked();
        match (clicked, capturing) {
            (true, true) => engine.cancel_capture(),
            (true, false) => engine.clear_hotkey(target),
            _ => {}
        }
    }

    let pressed_elsewhere = ui.input(|i| {
        i.pointer.primary_pressed() && i.pointer.interact_pos().is_some_and(|m| !rect.contains(m))
    });
    if capturing && (main.clicked() || pressed_elsewhere) {
        engine.cancel_capture();
    } else if main.clicked() {
        engine.begin_capture(target.clone());
    }
    let main = main.on_hover_cursor(CursorIcon::PointingHand);
    match (capturing, shortened) {
        (true, _) => {}
        (_, true) => drop(main.on_hover_text(format!("{text}\n{}", t("hotkey_tip")))),
        _ => drop(main.on_hover_text(t("hotkey_tip"))),
    }
}
