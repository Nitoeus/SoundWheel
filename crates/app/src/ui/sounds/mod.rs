//! The sounds of the selected list.

mod columns;
mod keys;
mod menu;
mod paint;
mod play;
mod speed;

use eframe::egui::{
    self, Align, Align2, Key, Layout, Popup, Rect, Response, RichText, Role, ScrollArea, Sense,
    Stroke, TextEdit, Ui, UiBuilder, WidgetInfo, pos2, vec2,
};
use soundwheel_audio::Length;
use soundwheel_core::i18n::{t, tf};
use soundwheel_core::model::{Board, Sound};

use super::hotkey_button::hotkey_field;
use super::sidebar::SoundDrag;
use super::theme::{CARD_CORNER, bold, font, icon_font, icons, palette};
use super::widgets::{
    Kind, button, focus_ring, format_duration, icon_button, line, paint_card, percent, slider,
};
use super::{App, View};
use crate::engine::CaptureTarget;
use columns::{Columns, HOTKEY_WIDTH, MENU_WIDTH, VOLUME_WIDTH, paint_header};
use paint::{paint_background, paint_name};

const ROW_HEIGHT: f32 = 52.0;
const ROW_GAP: f32 = 2.0;
const HEADER_HEIGHT: f32 = 16.0;
/// Space between the rows and the edge of the panel behind them.
const PANEL_PADDING: f32 = 6.0;
/// Space right of the rows for the scroll bar.
const SCROLL_BAR: f32 = 14.0;
const EDGE: f32 = 12.0;
/// Below this width the header uses smaller buttons.
const NARROW: f32 = 520.0;

impl App {
    pub(super) fn sounds(&mut self, ui: &mut Ui, view: &View) {
        let Some(board) = view.settings.selected_board() else {
            return;
        };
        let shown = matching(board, &self.search);
        self.library_header(ui, board, shown.len());
        ui.add_space(12.0);
        if board.sounds.is_empty() {
            self.empty_list(ui, board);
            return;
        }
        if shown.is_empty() {
            ui.centered_and_justified(|ui| ui.weak(t("no_search_results")));
            return;
        }
        let width = ui.available_width();
        let (header, _) = ui.allocate_exact_size(vec2(width, HEADER_HEIGHT), Sense::hover());
        paint_header(ui, header.shrink2(vec2(PANEL_PADDING, 0.0)));
        let mut area = list_panel(ui, shown.len());
        area.max.x += SCROLL_BAR + PANEL_PADDING;
        let mut ui = ui.new_child(UiBuilder::new().max_rect(area));
        ui.spacing_mut().item_spacing.y = ROW_GAP;
        let scroll_to = self.scroll_to.take();
        ScrollArea::vertical()
            .id_salt(&board.id)
            .auto_shrink(false)
            .show_rows(&mut ui, ROW_HEIGHT, shown.len(), |ui, rows| {
                ui.set_width(ui.available_width() - SCROLL_BAR - PANEL_PADDING);
                if let Some(row) = scroll_to {
                    let offset = (row as f32 - rows.start as f32) * (ROW_HEIGHT + ROW_GAP);
                    let top = ui.cursor().min + vec2(0.0, offset);
                    ui.scroll_to_rect(Rect::from_min_size(top, vec2(1.0, ROW_HEIGHT)), None);
                }
                for &(index, sound) in &shown[rows] {
                    self.sound_row(ui, view, board, index, sound);
                }
            });
    }

    fn library_header(&mut self, ui: &mut Ui, board: &Board, found: usize) {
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
                let width = (ui.available_width() - 130.0).clamp(90.0, 210.0);
                self.search_field(ui, width);
                ui.with_layout(Layout::top_down(Align::Min), |ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    let p = palette();
                    let width = ui.available_width();
                    let title = line(ui, &board.name, bold(21.0), p.text, width);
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
        let edit = TextEdit::singleline(&mut self.search)
            .hint_text(t("search_placeholder"))
            .margin(egui::Margin {
                left: 30,
                right: 8,
                top: 7,
                bottom: 7,
            })
            .desired_width(width - 38.0);
        let response = ui.add(edit);
        if std::mem::take(&mut self.focus_search) {
            response.request_focus();
        }
        focus_ring(ui, &response);
        let center = pos2(response.rect.left() + 16.0, response.rect.center().y);
        ui.painter().text(
            center,
            Align2::CENTER_CENTER,
            icons::SEARCH,
            icon_font(13.0),
            palette().subtle,
        );
        let active = response.has_focus() || response.lost_focus();
        if active && ui.input(|i| i.key_pressed(Key::Escape)) {
            self.search.clear();
        }
    }

    fn empty_list(&self, ui: &mut Ui, board: &Board) {
        ui.vertical_centered(|ui| {
            ui.add_space((ui.available_height() * 0.5 - 130.0).max(10.0));
            ui.label(RichText::new("🎧").size(46.0));
            ui.add_space(6.0);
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

    fn sound_row(&mut self, ui: &mut Ui, view: &View, board: &Board, index: usize, sound: &Sound) {
        let size = vec2(ui.available_width(), ROW_HEIGHT);
        let (rect, response) = ui.allocate_exact_size(size, Sense::click_and_drag());
        response.widget_info(|| WidgetInfo::labeled(Role::Button, ui.is_enabled(), &sound.name));
        let progress = view.progress(&sound.id);
        let selected = self.selected_sound.as_deref() == Some(&sound.id);
        paint_background(ui, &response, selected, progress);

        let columns = Columns::new(rect);
        self.play_button(ui, rect, sound, progress.is_some());
        paint_name(
            ui,
            rect,
            columns.name_right,
            sound,
            self.engine.problem(sound),
        );
        if let Some(x) = columns.duration {
            let (text, color) = match self.engine.board.cache.length(&sound.path) {
                Some(Length::Ms(ms)) => (
                    format_duration(played_length(sound, ms)),
                    palette().secondary,
                ),
                Some(Length::Missing | Length::Unreadable) => ("–".to_owned(), palette().subtle),
                None => ("…".to_owned(), palette().subtle),
            };
            ui.painter().text(
                pos2(x, rect.center().y),
                Align2::LEFT_CENTER,
                text,
                font(13.0),
                color,
            );
        }
        self.sound_controls(ui, rect, &columns, sound);
        let area =
            Rect::from_min_size(pos2(columns.menu, rect.top()), vec2(MENU_WIDTH, ROW_HEIGHT));
        let builder = UiBuilder::new()
            .id_salt((&sound.id, "menu"))
            .max_rect(area)
            .layout(Layout::left_to_right(Align::Center));
        let more = icon_button(&mut ui.new_child(builder), icons::MORE, t("options"), false);
        Popup::menu(&more).show(|ui| self.sound_menu(ui, sound));

        if response.clicked() {
            self.selected_sound = Some(sound.id.clone());
            // Keys go to the sound, not to the control used before.
            ui.memory_mut(|m| {
                if let Some(id) = m.focused() {
                    m.surrender_focus(id);
                }
            });
        }
        if response.double_clicked() {
            self.engine.toggle_sound(&sound.id);
        }
        response.dnd_set_drag_payload(SoundDrag(sound.id.clone()));
        self.sound_drop(ui, &response, board, index);
        response.context_menu(|ui| self.sound_menu(ui, sound));
    }

    /// Dropping a sound on a row moves it there. Not while searching: the order is partial.
    fn sound_drop(&self, ui: &Ui, response: &Response, board: &Board, index: usize) {
        if !self.search.is_empty() {
            return;
        }
        let rect = response.rect;
        let below = ui
            .input(|i| i.pointer.hover_pos())
            .is_some_and(|m| m.y > rect.center().y);
        if response.dnd_hover_payload::<SoundDrag>().is_some() {
            let y = if below {
                rect.bottom() + 2.0
            } else {
                rect.top() - 2.0
            };
            ui.painter()
                .hline(rect.x_range(), y, Stroke::new(2.0, palette().accent));
        }
        if let Some(dragged) = response.dnd_release_payload::<SoundDrag>() {
            self.engine
                .move_sound(&dragged.0, &board.id, index + usize::from(below));
        }
    }

    fn sound_controls(&self, ui: &mut Ui, row: Rect, columns: &Columns, sound: &Sound) {
        let cell = |x: f32, width: f32| {
            let area = Rect::from_min_size(pos2(x, row.top()), vec2(width, row.height()));
            UiBuilder::new()
                .id_salt((&sound.id, x as i32))
                .max_rect(area)
                .layout(Layout::left_to_right(Align::Center))
        };
        if let Some(x) = columns.hotkey {
            let target = CaptureTarget::Sound(sound.id.clone());
            let text = sound.hotkey.map(|h| h.to_string());
            let mut ui = ui.new_child(cell(x, HOTKEY_WIDTH));
            hotkey_field(
                &mut ui,
                &self.engine,
                &target,
                text.as_deref(),
                HOTKEY_WIDTH,
                false,
            );
        }
        if let Some(x) = columns.volume {
            let mut ui = ui.new_child(cell(x, VOLUME_WIDTH));
            ui.spacing_mut().item_spacing.x = 6.0;
            let changed = slider(&mut ui, sound.volume, 0..=100, 1, 112.0, t("volume"));
            if let Some(volume) = changed {
                self.edit_sound(&sound.id, |s| s.volume = volume);
            }
            percent(&mut ui, changed.unwrap_or(sound.volume));
            self.speed_button(&mut ui, sound);
        }
    }

    fn edit_sound(&self, id: &str, change: impl FnOnce(&mut Sound)) {
        self.engine.edit(|s| s.sound_mut(id).map(change));
    }
}

/// Sounds whose name contains the search text, with their position in the list.
fn matching<'a>(board: &'a Board, search: &str) -> Vec<(usize, &'a Sound)> {
    let search = search.trim().to_lowercase();
    let matches = |s: &Sound| search.is_empty() || s.name.to_lowercase().contains(&search);
    board
        .sounds
        .iter()
        .enumerate()
        .filter(|(_, s)| matches(s))
        .collect()
}

/// Length of the part that plays, at the chosen speed.
fn played_length(sound: &Sound, total_ms: u32) -> u32 {
    let end = if sound.trim_end_ms > 0 {
        total_ms.min(sound.trim_end_ms as u32)
    } else {
        total_ms
    };
    (end.saturating_sub(sound.trim_start_ms as u32) as f32 / sound.speed) as u32
}

/// Draws the panel behind `rows` rows and returns the area for them.
fn list_panel(ui: &Ui, rows: usize) -> Rect {
    let mut panel = ui.available_rect_before_wrap();
    let height = rows as f32 * (ROW_HEIGHT + ROW_GAP) - ROW_GAP + 2.0 * PANEL_PADDING;
    panel.set_height(panel.height().min(height));
    paint_card(ui.painter(), panel, CARD_CORNER);
    panel.shrink(PANEL_PADDING)
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn length_follows_trim_and_speed() {
        let sound = Sound {
            trim_start_ms: 1000,
            trim_end_ms: 3000,
            speed: 2.0,
            ..Default::default()
        };
        assert_eq!(played_length(&sound, 10_000), 1000);
        assert_eq!(
            played_length(&sound, 2000),
            500,
            "the file is shorter than the cut"
        );
        assert_eq!(played_length(&Sound::default(), 1234), 1234);
    }

    #[test]
    fn search_ignores_case_and_keeps_positions() {
        let sound = |name: &str| Sound {
            name: name.into(),
            ..Default::default()
        };
        let board = Board {
            sounds: vec![sound("Air Horn"), sound("Bruh"), sound("Horn 2")],
            ..Default::default()
        };
        let found: Vec<_> = matching(&board, " HORN").iter().map(|(i, _)| *i).collect();
        assert_eq!(found, [0, 2]);
        assert_eq!(matching(&board, "").len(), 3);
    }

    #[test]
    fn narrow_windows_drop_columns() {
        let columns = |width| Columns::new(Rect::from_min_size(pos2(0.0, 0.0), vec2(width, 50.0)));
        assert!(columns(700.0).volume.is_some());
        let narrow = columns(440.0);
        assert!(narrow.volume.is_none() && narrow.hotkey.is_some());
        assert!(narrow.name_right > 150.0);
    }
}
