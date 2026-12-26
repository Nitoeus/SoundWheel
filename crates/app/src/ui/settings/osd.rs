use eframe::egui::Ui;
use soundwheel_core::i18n::t;
use soundwheel_core::model::AppSettings;

use crate::ui::App;
use crate::ui::theme::icons;
use crate::ui::widgets::{Kind, button, card, row, separator, toggle_row};

impl App {
    pub(super) fn osd_section(&mut self, ui: &mut Ui, s: &AppSettings) {
        card(ui, t("cap_osd"), |ui| {
            if toggle_row(
                ui,
                t("osd_enable_title"),
                t("osd_enable_hint"),
                s.osd_enabled,
            ) {
                self.engine.edit(|s| s.osd_enabled = !s.osd_enabled);
            }
            separator(ui);
            ui.add_enabled_ui(s.osd_enabled, |ui| {
                if toggle_row(
                    ui,
                    t("osd_on_play_title"),
                    t("osd_on_play_hint"),
                    s.osd_on_play,
                ) {
                    self.engine.edit(|s| s.osd_on_play = !s.osd_on_play);
                }
                separator(ui);
                if toggle_row(
                    ui,
                    t("osd_on_clip_title"),
                    t("osd_on_clip_hint"),
                    s.osd_on_clip,
                ) {
                    self.engine.edit(|s| s.osd_on_clip = !s.osd_on_clip);
                }
            });
            separator(ui);
            row(ui, t("preview"), t("osd_preview_hint"), 130.0, |ui| {
                if button(ui, Kind::Normal, Some(icons::PLAY), t("preview")).clicked() {
                    self.engine.show_osd(Some("🔔"), t("osd_preview_text"));
                }
            });
        });
    }
}
