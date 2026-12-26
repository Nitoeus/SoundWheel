//! New name for a list or a sound.

use eframe::egui::text::{CCursor, CCursorRange};
use eframe::egui::{Align, Key, Layout, Margin, TextEdit, Ui};
use soundwheel_core::i18n::t;

use super::title;
use crate::engine::Engine;
use crate::ui::widgets::{Kind, button, focus_ring};

const MAX_LENGTH: usize = 80;

pub enum RenameTarget {
    Board(String),
    Sound(String),
}

pub struct RenameDialog {
    target: RenameTarget,
    text: String,
    first_frame: bool,
}

impl RenameDialog {
    pub fn new(target: RenameTarget, name: &str) -> Self {
        Self {
            target,
            text: name.to_owned(),
            first_frame: true,
        }
    }

    fn save(&self, engine: &Engine) {
        let name = self.text.trim().to_owned();
        engine.edit(|s| match &self.target {
            RenameTarget::Board(id) => s
                .board_mut(id)
                .into_iter()
                .for_each(|b| b.name = name.clone()),
            RenameTarget::Sound(id) => s
                .sound_mut(id)
                .into_iter()
                .for_each(|x| x.name = name.clone()),
        });
    }

    pub fn show(&mut self, ui: &mut Ui, engine: &Engine) -> bool {
        let mut done = title(ui, t("rename"));
        let mut output = TextEdit::singleline(&mut self.text)
            .char_limit(MAX_LENGTH)
            .margin(Margin::symmetric(10, 8))
            .desired_width(f32::INFINITY)
            .show(ui);
        focus_ring(ui, &output.response);
        if std::mem::take(&mut self.first_frame) {
            output.response.request_focus();
            let all = CCursorRange::two(CCursor::new(0), CCursor::new(self.text.chars().count()));
            output.state.cursor.set_char_range(Some(all));
            output.state.store(ui.ctx(), output.response.id);
        }
        ui.add_space(14.0);
        let valid = !self.text.trim().is_empty();
        let mut save = valid && ui.input(|i| i.key_pressed(Key::Enter));
        ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
            ui.add_enabled_ui(valid, |ui| {
                save |= button(ui, Kind::Primary, None, t("save")).clicked()
            });
            done |= button(ui, Kind::Normal, None, t("cancel")).clicked();
        });
        if save {
            self.save(engine);
        }
        done || save
    }
}
