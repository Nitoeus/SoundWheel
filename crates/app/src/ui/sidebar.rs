//! Lists, shortcuts and the way to the settings.

use std::any::Any;
use std::sync::Arc;

use eframe::egui::{
    Align, Align2, CentralPanel, CursorIcon, DragAndDrop, Frame, Image, Layout, Margin, Panel,
    Popup, Rect, Response, RichText, Role, ScrollArea, Sense, Stroke, StrokeKind, Ui, Vec2,
    WidgetInfo, pos2, vec2,
};
use soundwheel_core::i18n::{t, tf};
use soundwheel_core::model::{Board, HotkeyBinding};

use super::dialogs::{Dialog, EmojiTarget, RenameTarget};
use super::settings::Section;
use super::theme::{CORNER, bold, font, icon_font, icons, palette};
use super::widgets::{
    CONTROL_HEIGHT, caption, icon_button, icon_button_at, key_label, line, menu_danger, menu_item,
    navigation_color, separator,
};
use super::{App, Page, View};
use crate::engine::UpdateState;

const ROW_HEIGHT: f32 = 42.0;

/// A list being dragged to another place.
struct BoardDrag(String);

/// A sound being dragged; also used by the sound list.
pub(super) struct SoundDrag(pub String);

/// What was dropped here, if it is a `T`. egui alone would discard other payloads.
fn dropped<T: Any + Send + Sync>(response: &Response) -> Option<Arc<T>> {
    if !DragAndDrop::has_payload_of_type::<T>(&response.ctx) {
        return None;
    }
    response.dnd_release_payload::<T>()
}

impl App {
    pub(super) fn sidebar(&mut self, ui: &mut Ui, view: &View) {
        ui.horizontal(|ui| {
            ui.add(Image::new(&self.logo).fit_to_exact_size(vec2(34.0, 34.0)));
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                ui.label(RichText::new("SoundWheel").font(bold(16.0)));
                ui.weak(t("app_subtitle"));
            });
        });
        ui.add_space(12.0);
        ui.horizontal(|ui| {
            caption(ui, t("lists_caption"));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                if icon_button(ui, icons::ADD, t("new_list"), false).clicked() {
                    let id = self.engine.add_board();
                    self.close_page();
                    self.dialog = Some(Dialog::rename(RenameTarget::Board(id), t("new_list")));
                }
                if icon_button(ui, icons::IMPORT, t("import_pack_tip"), false).clicked() {
                    self.engine.choose_import();
                }
            });
        });
        Panel::bottom("sidebar footer")
            .resizable(false)
            .show_separator_line(false)
            .frame(Frame::new().inner_margin(Margin {
                top: 8,
                ..Margin::ZERO
            }))
            .show(ui, |ui| self.sidebar_footer(ui, view));
        CentralPanel::no_frame().show(ui, |ui| {
            ScrollArea::vertical()
                .auto_shrink(false)
                .show(ui, |ui| self.board_list(ui, view));
        });
    }
    fn board_list(&mut self, ui: &mut Ui, view: &View) {
        ui.spacing_mut().item_spacing.y = 2.0;
        let selected = view.settings.selected_board().map(|b| b.id.clone());
        for (index, board) in view.settings.boards.iter().enumerate() {
            let active = self.page == Page::Library && selected.as_deref() == Some(&board.id);
            let (response, more) = board_row(ui, board, active);
            Popup::menu(&more).show(|ui| self.board_menu(ui, view, board, index));
            if response.clicked() {
                self.engine.select_board(&board.id);
                self.close_page();
                self.selected_sound = None;
            }
            if response.double_clicked() {
                self.dialog = Some(Dialog::rename(
                    RenameTarget::Board(board.id.clone()),
                    &board.name,
                ));
            }
            response.dnd_set_drag_payload(BoardDrag(board.id.clone()));
            self.board_drop(ui, &response, board, index);
            response.context_menu(|ui| self.board_menu(ui, view, board, index));
        }
    }

    /// Lists can be reordered, and sounds dropped onto them.
    fn board_drop(&self, ui: &Ui, response: &Response, board: &Board, index: usize) {
        let p = palette();
        if response.dnd_hover_payload::<SoundDrag>().is_some() {
            let border = Stroke::new(1.5, p.accent);
            ui.painter()
                .rect_stroke(response.rect, CORNER, border, StrokeKind::Inside);
        }
        if let Some(sound) = dropped::<SoundDrag>(response) {
            self.engine.move_sound(&sound.0, &board.id, usize::MAX);
        }
        let below = ui
            .input(|i| i.pointer.hover_pos())
            .is_some_and(|m| m.y > response.rect.center().y);
        if response.dnd_hover_payload::<BoardDrag>().is_some() {
            let y = if below {
                response.rect.bottom() + 1.0
            } else {
                response.rect.top() - 1.0
            };
            ui.painter()
                .hline(response.rect.x_range(), y, Stroke::new(2.0, p.accent));
        }
        if let Some(dragged) = dropped::<BoardDrag>(response) {
            self.engine
                .move_board(&dragged.0, index + usize::from(below));
        }
    }

    fn board_menu(&mut self, ui: &mut Ui, view: &View, board: &Board, index: usize) {
        let id = board.id.clone();
        let count = view.settings.boards.len();
        if menu_item(ui, icons::EDIT, t("rename")) {
            self.dialog = Some(Dialog::rename(RenameTarget::Board(id.clone()), &board.name));
        }
        if menu_item(ui, icons::EMOJI, t("pick_emoji")) {
            self.dialog = Some(Dialog::emoji(EmojiTarget::Board(id.clone())));
        }
        let check = if board.show_on_wheel {
            icons::CHECK
        } else {
            ""
        };
        if menu_item(ui, check, t("show_on_wheel")) {
            self.engine.edit(|s| {
                if let Some(b) = s.board_mut(&id) {
                    b.show_on_wheel = !b.show_on_wheel;
                }
            });
        }
        ui.separator();
        if menu_item(ui, icons::EMOJI, t("auto_fill_emojis")) {
            self.engine.fill_emojis(&id);
        }
        if menu_item(ui, icons::WAVE, t("normalize_board")) {
            self.engine.normalize_sounds(board.sounds.clone());
        }
        if menu_item(ui, icons::LINK, t("relink_folder")) {
            self.engine.find_missing_in_folder(id.clone());
        }
        if menu_item(ui, icons::REMOVE, t("remove_missing")) {
            self.engine.remove_missing(id.clone());
        }
        ui.separator();
        if menu_item(ui, icons::EXPORT, t("export_pack")) {
            self.engine.choose_export(id.clone());
        }
        if menu_item(ui, icons::IMPORT, t("import_pack")) {
            self.engine.choose_import();
        }
        ui.separator();
        ui.add_enabled_ui(index > 0, |ui| {
            if menu_item(ui, icons::UP, t("move_up")) {
                self.engine.move_board(&id, index - 1);
            }
        });
        ui.add_enabled_ui(index + 1 < count, |ui| {
            if menu_item(ui, icons::DOWN, t("move_down")) {
                self.engine.move_board(&id, index + 2);
            }
        });
        ui.separator();
        ui.add_enabled_ui(count > 1, |ui| {
            if menu_danger(ui, icons::REMOVE, t("delete_list")) {
                self.engine.delete_board(&id);
            }
        });
    }

    /// The global hotkeys, as a reminder and as a way to change them.
    fn hotkey_overview(&mut self, ui: &mut Ui, view: &View) {
        let s = &view.settings;
        let mut hotkeys = vec![
            (t("wheel"), s.wheel_hotkey, Section::Wheel),
            (t("stop"), s.stop_hotkey, Section::Wheel),
        ];
        if s.clip_enabled {
            hotkeys.push((t("clip"), s.clip_hotkey, Section::Clips));
        }
        ui.scope(|ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            for (name, binding, section) in hotkeys {
                if shortcut(ui, name, binding).clicked() {
                    self.open_settings(section);
                }
            }
        });
        ui.add_space(4.0);
        separator(ui);
        ui.add_space(4.0);
    }

    fn sidebar_footer(&mut self, ui: &mut Ui, view: &View) {
        // In small windows the lists need the space.
        if ui.ctx().content_rect().height() >= 560.0 {
            self.hotkey_overview(ui, view);
        }
        if let UpdateState::Available(release) = self.engine.update_state() {
            let text = tf("update_banner", &[("version", &release.version)]);
            if footer_button(ui, icons::DOWNLOAD, &text, false, true).clicked() {
                self.open_settings(Section::App);
            }
        }
        let active = self.page == Page::Settings;
        if footer_button(ui, icons::SETTINGS, t("settings"), active, false).clicked() {
            if active {
                self.close_page();
            } else {
                self.open_settings(self.settings_page.section);
            }
        }
    }
}

/// Returns the row and the button of its menu.
fn board_row(ui: &mut Ui, board: &Board, active: bool) -> (Response, Response) {
    let p = palette();
    let size = vec2(ui.available_width(), ROW_HEIGHT);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click_and_drag());
    response
        .widget_info(|| WidgetInfo::selected(Role::Button, ui.is_enabled(), active, &board.name));
    let painter = ui.painter();
    painter.rect_filled(rect, CORNER, navigation_color(ui, &response, active));
    let y = rect.center().y;
    let icon = board.icon.as_deref().unwrap_or("🎵");
    painter.text(
        pos2(rect.left() + 23.0, y),
        Align2::CENTER_CENTER,
        icon,
        font(16.0),
        p.text,
    );

    let name_font = if active { bold(14.0) } else { font(14.0) };
    let color = if board.show_on_wheel {
        p.text
    } else {
        p.secondary
    };
    let left = rect.left() + 42.0;
    let galley = line(
        ui,
        &board.name,
        name_font,
        color,
        rect.right() - left - 38.0,
    );
    painter.galley(pos2(left, y - galley.size().y / 2.0), galley, color);
    let button = Rect::from_center_size(
        pos2(rect.right() - 18.0, y),
        Vec2::splat(CONTROL_HEIGHT - 4.0),
    );
    // The number of sounds makes room for the menu once the mouse or the keyboard is here.
    let id = response.id.with("menu");
    let in_use = ui.rect_contains_pointer(rect)
        || response.has_focus()
        || ui.memory(|m| m.has_focus(id))
        || Popup::is_id_open(ui.ctx(), id.with("popup"));
    let more = if in_use {
        icon_button_at(ui, button, id, icons::MORE, t("options"))
    } else {
        let count = board.sounds.len().to_string();
        let right = pos2(rect.right() - 12.0, y);
        painter.text(right, Align2::RIGHT_CENTER, count, font(12.0), p.subtle);
        ui.interact(button, id, Sense::click())
    };
    (response.on_hover_cursor(CursorIcon::PointingHand), more)
}

fn footer_button(ui: &mut Ui, icon: &str, text: &str, active: bool, accent: bool) -> Response {
    let p = palette();
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 38.0), Sense::click());
    response.widget_info(|| WidgetInfo::labeled(Role::Button, ui.is_enabled(), text));
    let fill = navigation_color(ui, &response, active || accent);
    let color = if accent { p.accent } else { p.text };
    ui.painter().rect_filled(rect, CORNER, fill);
    let icon_center = pos2(rect.left() + 23.0, rect.center().y);
    ui.painter().text(
        icon_center,
        Align2::CENTER_CENTER,
        icon,
        icon_font(16.0),
        color,
    );
    let galley = line(ui, text, font(14.0), color, rect.width() - 50.0);
    let position = pos2(rect.left() + 42.0, rect.center().y - galley.size().y / 2.0);
    ui.painter().galley(position, galley, color);
    response.on_hover_cursor(CursorIcon::PointingHand)
}

fn shortcut(ui: &mut Ui, name: &str, binding: Option<HotkeyBinding>) -> Response {
    let p = palette();
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 28.0), Sense::click());
    let key = binding.map_or("\u{2013}".to_owned(), |b| b.to_string());
    let label = format!("{name} {key}");
    response.widget_info(|| WidgetInfo::labeled(Role::Button, ui.is_enabled(), &label));
    let painter = ui.painter();
    painter.rect_filled(rect, CORNER, navigation_color(ui, &response, false));
    let left = pos2(rect.left() + 10.0, rect.center().y);
    painter.text(left, Align2::LEFT_CENTER, name, font(13.0), p.secondary);
    key_label(painter, pos2(rect.right() - 8.0, rect.center().y), &key);
    response
        .on_hover_cursor(CursorIcon::PointingHand)
        .on_hover_text(t("shortcut_hint"))
}
