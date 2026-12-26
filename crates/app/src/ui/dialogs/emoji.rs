//! Emoji picker with search.

use eframe::egui::{
    Align2, CursorIcon, Margin, Response, Role, ScrollArea, Sense, TextEdit, Ui, WidgetInfo, vec2,
};
use soundwheel_core::emoji;
use soundwheel_core::i18n::t;

use super::title;
use crate::engine::Engine;
use crate::ui::theme::{CORNER, font, icons, palette};
use crate::ui::widgets::{Kind, button, caption, focus_ring};

const CELL: f32 = 40.0;
const COLUMNS: usize = 11;

pub enum EmojiTarget {
    Board(String),
    Sound(String),
}

pub struct EmojiDialog {
    target: EmojiTarget,
    search: String,
    first_frame: bool,
}

impl EmojiDialog {
    pub fn new(target: EmojiTarget) -> Self {
        Self {
            target,
            search: String::new(),
            first_frame: true,
        }
    }

    fn save(&self, engine: &Engine, icon: Option<String>) {
        engine.edit(|s| match &self.target {
            EmojiTarget::Board(id) => s
                .board_mut(id)
                .into_iter()
                .for_each(|b| b.icon = icon.clone()),
            EmojiTarget::Sound(id) => s
                .sound_mut(id)
                .into_iter()
                .for_each(|x| x.icon = icon.clone()),
        });
    }

    pub fn show(&mut self, ui: &mut Ui, engine: &Engine) -> bool {
        let mut done = title(ui, t("pick_emoji"));
        let search = TextEdit::singleline(&mut self.search)
            .hint_text(t("emoji_search_placeholder"))
            .margin(Margin::symmetric(10, 8))
            .desired_width(f32::INFINITY);
        let response = ui.add(search);
        focus_ring(ui, &response);
        if std::mem::take(&mut self.first_frame) {
            response.request_focus();
        }
        ui.add_space(6.0);
        let mut chosen = None;
        ScrollArea::vertical()
            .id_salt(self.search.is_empty())
            .max_height(330.0)
            .auto_shrink(false)
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
                if self.search.trim().is_empty() {
                    for group in emoji::groups() {
                        section(ui, group.name, &group.emojis, &mut chosen);
                    }
                } else {
                    for group in emoji::search(&self.search) {
                        section(ui, group.name, &group.emojis, &mut chosen);
                    }
                }
            });
        ui.add_space(8.0);
        if button(ui, Kind::Normal, Some(icons::REMOVE), t("remove")).clicked() {
            self.save(engine, None);
            done = true;
        }
        if let Some(emoji) = chosen {
            self.save(engine, Some(emoji));
            done = true;
        }
        done
    }
}

/// Emojis under a heading; only visible rows are drawn.
fn section<S: AsRef<str>>(ui: &mut Ui, name: &str, emojis: &[S], chosen: &mut Option<String>) {
    ui.add_space(8.0);
    caption(ui, name);
    ui.add_space(4.0);
    let columns = ((ui.available_width() / CELL) as usize).clamp(1, COLUMNS);
    for row in emojis.chunks(columns) {
        let size = vec2(CELL * columns as f32, CELL);
        if !ui.is_rect_visible(eframe::egui::Rect::from_min_size(ui.cursor().min, size)) {
            ui.allocate_space(size);
            continue;
        }
        ui.horizontal(|ui| {
            for emoji in row {
                if cell(ui, emoji.as_ref()).clicked() {
                    *chosen = Some(emoji.as_ref().to_owned());
                }
            }
        });
    }
}

fn cell(ui: &mut Ui, emoji: &str) -> Response {
    let (rect, response) = ui.allocate_exact_size(vec2(CELL, CELL), Sense::click());
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, emoji));
    if response.hovered() || response.has_focus() {
        ui.painter()
            .rect_filled(rect.shrink(1.0), CORNER, palette().pressed);
    }
    ui.painter().text(
        rect.center(),
        Align2::CENTER_CENTER,
        emoji,
        font(20.0),
        palette().text,
    );
    response.on_hover_cursor(CursorIcon::PointingHand)
}
