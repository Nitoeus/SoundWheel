use eframe::egui::{RichText, Ui};
use soundwheel_core::i18n::t;
use soundwheel_core::model::AppSettings;

use crate::engine::CaptureTarget;
use crate::ui::App;
use crate::ui::hotkey_button::{FIELD_WIDTH, hotkey_field};
use crate::ui::theme::palette;
use crate::ui::widgets::{card, row, separator, slider_row, toggle_row};

impl App {
    pub(super) fn wheel_section(&mut self, ui: &mut Ui, s: &AppSettings) {
        card(ui, t("cap_global_hotkeys"), |ui| {
            let hotkeys = [
                (
                    CaptureTarget::Wheel,
                    t("wheel_open_title"),
                    t("wheel_open_hint"),
                    s.wheel_hotkey,
                ),
                (
                    CaptureTarget::Stop,
                    t("stop_all_title"),
                    t("stop_all_hint"),
                    s.stop_hotkey,
                ),
                (
                    CaptureTarget::Random,
                    t("random_play_title"),
                    t("random_play_hint"),
                    s.random_hotkey,
                ),
            ];
            for (index, (target, title, hint, binding)) in hotkeys.into_iter().enumerate() {
                if index > 0 {
                    separator(ui);
                }
                row(ui, title, hint, 220.0, |ui| {
                    let current = binding.map(|b| b.to_string());
                    hotkey_field(
                        ui,
                        &self.engine,
                        &target,
                        current.as_deref(),
                        FIELD_WIDTH,
                        true,
                    );
                });
            }
        });
        card(ui, t("cap_wheel_look"), |ui| {
            let size = s.wheel_size.round() as i32;
            let text = |v: i32| format!("{v} px");
            if let Some(v) = slider_row(ui, t("wheel_size"), size, 240..=640, 10, text) {
                self.engine.edit(|s| s.wheel_size = f64::from(v));
            }
            separator(ui);
            if toggle_row(
                ui,
                t("wheel_at_center_title"),
                t("wheel_at_center_hint"),
                s.wheel_at_center,
            ) {
                self.engine.edit(|s| s.wheel_at_center = !s.wheel_at_center);
            }
            separator(ui);
            if toggle_row(
                ui,
                t("wheel_block_title"),
                t("wheel_block_hint"),
                s.wheel_block_input,
            ) {
                self.engine
                    .edit(|s| s.wheel_block_input = !s.wheel_block_input);
            }
            separator(ui);
            ui.add_space(6.0);
            ui.label(
                RichText::new(t("wheel_paging_hint"))
                    .size(12.5)
                    .color(palette().subtle),
            );
            ui.add_space(6.0);
        });
    }
}
