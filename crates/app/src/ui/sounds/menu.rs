//! Context menu of a sound.

use std::path::Path;

use eframe::egui::{Align2, Rect, ScrollArea, Sense, Ui, UiBuilder, vec2};
use soundwheel_core::i18n::{t, tf};
use soundwheel_core::model::Sound;
use soundwheel_platform::shell;

use crate::engine::CaptureTarget;
use crate::ui::App;
use crate::ui::dialogs::{Dialog, EmojiTarget, RenameTarget};
use crate::ui::theme::{font, icons, palette};
use crate::ui::widgets::{MENU_WIDTH, menu_danger, menu_item, slider};

impl App {
    pub(super) fn sound_menu(&mut self, ui: &mut Ui, sound: &Sound, with_volume: bool) {
        // Low windows are not as high as the menu.
        let height = ui.ctx().content_rect().height() - 24.0;
        ScrollArea::vertical()
            .max_height(height)
            .show(ui, |ui| self.sound_entries(ui, sound, with_volume));
    }

    fn sound_entries(&mut self, ui: &mut Ui, sound: &Sound, with_volume: bool) {
        if with_volume {
            self.volume_and_speed(ui, sound);
            ui.separator();
        }
        let id = sound.id.as_str();
        if menu_item(ui, icons::EDIT, t("rename")) {
            self.rename_sound(sound);
        }
        if menu_item(ui, icons::EMOJI, t("pick_emoji")) {
            self.dialog = Some(Dialog::emoji(EmojiTarget::Sound(id.to_owned())));
        }
        if menu_item(ui, icons::CUT, t("trim")) {
            self.open_trim(id);
        }
        ui.separator();
        let check = |on: bool| if on { icons::CHECK } else { "" };
        if menu_item(ui, check(sound.looped), t("loop_play")) {
            self.edit_sound(id, |s| s.looped = !s.looped);
        }
        if menu_item(ui, check(sound.hold_to_play), t("hold_to_play")) {
            self.edit_sound(id, |s| s.hold_to_play = !s.hold_to_play);
        }
        if menu_item(ui, icons::WAVE, t("normalize_sound")) {
            self.engine.normalize_sounds(vec![sound.clone()]);
        }
        if menu_item(ui, icons::SHUFFLE, t("add_variants")) {
            self.engine.choose_variants(id.to_owned());
        }
        if sound.has_variants() && menu_item(ui, icons::CLOSE, t("clear_variants")) {
            self.edit_sound(id, |s| s.variants = None);
        }
        ui.separator();
        if sound.hotkey.is_some() && menu_item(ui, icons::KEYBOARD, t("clear_hotkey")) {
            self.engine
                .clear_hotkey(&CaptureTarget::Sound(id.to_owned()));
        }
        if menu_item(ui, icons::LINK, t("relink_sound")) {
            self.engine.choose_new_file(id.to_owned());
        }
        if menu_item(ui, icons::FOLDER, t("show_in_folder")) {
            shell::reveal(Path::new(&sound.path));
        }
        ui.separator();
        if menu_danger(ui, icons::REMOVE, t("remove_from_list")) {
            self.engine.remove_sound(id);
        }
    }

    /// For windows that are too narrow to show both in the row.
    fn volume_and_speed(&self, ui: &mut Ui, sound: &Sound) {
        const SLIDER: f32 = 124.0;
        let row = |ui: &mut Ui, name: &str, value: String, slider: &mut dyn FnMut(&mut Ui)| {
            let size = vec2(MENU_WIDTH, 30.0);
            let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
            let (left, right) = (rect.left_center(), rect.right_center());
            let p = palette();
            let (start, end) = (left + vec2(10.0, 0.0), right - vec2(10.0, 0.0));
            ui.painter()
                .text(start, Align2::LEFT_CENTER, name, font(13.5), p.text);
            ui.painter()
                .text(end, Align2::RIGHT_CENTER, value, font(12.0), p.secondary);
            let middle = right - vec2(48.0 + SLIDER / 2.0, 0.0);
            let area = Rect::from_center_size(middle, vec2(SLIDER, 24.0));
            slider(&mut ui.new_child(UiBuilder::new().id_salt(name).max_rect(area)));
        };
        let volume = tf("percent", &[("value", &sound.volume)]);
        row(ui, t("volume"), volume, &mut |ui| {
            if let Some(v) = slider(ui, sound.volume, 0..=100, 1, SLIDER, t("volume")) {
                self.edit_sound(&sound.id, |s| s.volume = v);
            }
        });
        let speed = format!("{}x", sound.speed);
        row(ui, t("speed_title"), speed, &mut |ui| {
            self.speed_slider(ui, sound, SLIDER);
        });
    }
    pub(super) fn rename_sound(&mut self, sound: &Sound) {
        let target = RenameTarget::Sound(sound.id.clone());
        self.dialog = Some(Dialog::rename(target, &sound.name));
    }
}
