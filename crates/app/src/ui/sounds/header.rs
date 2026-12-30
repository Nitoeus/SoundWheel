//! Above the list: its name, the search and the buttons that add sounds.

use eframe::egui::{
    Align, Align2, CursorIcon, Key, Layout, Margin, Rect, RichText, Role, Sense, TextEdit, Ui,
    Vec2, WidgetInfo, pos2, vec2,
};
use soundwheel_core::i18n::{t, tf};
use soundwheel_core::model::Board;

use crate::ui::App;
use crate::ui::theme::{bold, font, icon_font, icons, palette};
use crate::ui::widgets::{CONTROL_HEIGHT, Kind, button, focus_ring, icon_button, line};

/// Below this width the header uses smaller buttons.
const NARROW: f32 = 520.0;
/// Space the name of the list keeps next to the search.
const TITLE_WIDTH: f32 = 130.0;

impl App {
    pub(super) fn library_header(&mut self, ui: &mut Ui, board: &Board, found: usize) {
        ui.horizontal(|ui| {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let narrow = ui.available_width() < NARROW;
                if button(ui, Kind::Primary, Some(icons::ADD), t("add_sound")).clicked() {
                    self.engine.choose_files(board.id.clone());
                }
                let folder = if narrow {
                    icon_button(ui, icons::FOLDER, t("add_folder"), false)
                } else {
                    button(ui, Kind::Normal, Some(icons::FOLDER), t("folder"))
                };
                if folder.clicked() {
                    self.engine.choose_folder(board.id.clone());
                }
                let width = (ui.available_width() - TITLE_WIDTH).clamp(90.0, 230.0);
                self.search_field(ui, width);
                ui.with_layout(Layout::top_down(Align::Min), |ui| {
                    ui.spacing_mut().item_spacing.y = 1.0;
                    let p = palette();
                    let width = ui.available_width();
                    let title = line(ui, &board.name, bold(23.0), p.text, width);
                    let total = board.sounds.len();
                    let count = if self.search.trim().is_empty() {
                        tf("sound_count", &[("count", &total)])
                    } else {
                        tf("search_count", &[("found", &found), ("count", &total)])
                    };
                    ui.label(title);
                    ui.label(RichText::new(count).size(12.5).color(p.subtle));
                });
            });
        });
    }

    fn search_field(&mut self, ui: &mut Ui, width: f32) {
        const MARGIN: Margin = Margin {
            left: 32,
            right: 30,
            top: 7,
            bottom: 7,
        };
        let edit = TextEdit::singleline(&mut self.search)
            .hint_text(t("search_placeholder"))
            .margin(MARGIN)
            .desired_width(width - MARGIN.sum().x);
        let response = ui.add(edit);
        if std::mem::take(&mut self.focus_search) {
            response.request_focus();
        }
        focus_ring(ui, &response);
        let rect = response.rect;
        ui.painter().text(
            pos2(rect.left() + 17.0, rect.center().y),
            Align2::CENTER_CENTER,
            icons::SEARCH,
            icon_font(13.0),
            palette().subtle,
        );
        let active = response.has_focus() || response.lost_focus();
        if active && ui.input(|i| i.key_pressed(Key::Escape)) {
            self.search.clear();
        }
        if !self.search.is_empty() {
            let center = pos2(rect.right() - 16.0, rect.center().y);
            let area = Rect::from_center_size(center, Vec2::splat(CONTROL_HEIGHT - 8.0));
            let id = response.id.with("clear");
            let clear = ui.interact(area, id, Sense::click());
            clear.widget_info(|| WidgetInfo::labeled(Role::Button, true, t("clear_search")));
            let p = palette();
            let active = clear.hovered() || clear.has_focus();
            let color = if active { p.text } else { p.secondary };
            ui.painter().text(
                center,
                Align2::CENTER_CENTER,
                icons::CLOSE,
                icon_font(10.0),
                color,
            );
            let clear = clear
                .on_hover_cursor(CursorIcon::PointingHand)
                .on_hover_text(t("clear_search"));
            if clear.clicked() {
                self.search.clear();
                response.request_focus();
            }
        }
    }

    pub(super) fn empty_list(&self, ui: &mut Ui, board: &Board) {
        ui.vertical_centered(|ui| {
            ui.add_space((ui.available_height() * 0.5 - 140.0).max(10.0));
            let (rect, _) = ui.allocate_exact_size(vec2(96.0, 96.0), Sense::hover());
            ui.painter()
                .circle_filled(rect.center(), 48.0, palette().accent.gamma_multiply(0.12));
            ui.painter().text(
                rect.center(),
                Align2::CENTER_CENTER,
                "🎧",
                font(40.0),
                palette().text,
            );
            ui.add_space(10.0);
            ui.label(RichText::new(t("empty_list_title")).font(bold(18.0)));
            ui.label(RichText::new(t("empty_list_hint")).color(palette().subtle));
            ui.add_space(12.0);
            if button(ui, Kind::Primary, Some(icons::ADD), t("add_sound")).clicked() {
                self.engine.choose_files(board.id.clone());
            }
            if button(ui, Kind::Normal, Some(icons::FOLDER), t("add_folder")).clicked() {
                self.engine.choose_folder(board.id.clone());
            }
        });
    }
}
