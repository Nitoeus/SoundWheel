//! Entries of context menus.

use eframe::egui::{Align2, Color32, Role, Sense, Ui, WidgetInfo, pos2, vec2};

use crate::ui::theme::{CORNER, font, icon_font, palette};

pub const MENU_WIDTH: f32 = 250.0;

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
