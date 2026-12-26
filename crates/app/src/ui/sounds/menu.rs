//! Context menu of a sound.

use std::path::Path;

use eframe::egui::Ui;
use soundwheel_core::i18n::t;
use soundwheel_core::model::Sound;
use soundwheel_platform::shell;

use crate::engine::CaptureTarget;
use crate::ui::App;
use crate::ui::dialogs::{Dialog, EmojiTarget, RenameTarget};
use crate::ui::theme::icons;
use crate::ui::widgets::{menu_danger, menu_item};

impl App {
    pub(super) fn sound_menu(&mut self, ui: &mut Ui, sound: &Sound) {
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

    pub(super) fn rename_sound(&mut self, sound: &Sound) {
        let target = RenameTarget::Sound(sound.id.clone());
        self.dialog = Some(Dialog::rename(target, &sound.name));
    }
}
