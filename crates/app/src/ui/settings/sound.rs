use eframe::egui::{ComboBox, Ui};
use soundwheel_core::i18n::{t, tf};
use soundwheel_core::model::AppSettings;

use crate::ui::App;
use crate::ui::widgets::{card, row, separator, slider_row, toggle_row};

impl App {
    pub(super) fn sound_section(&mut self, ui: &mut Ui, s: &AppSettings) {
        card(ui, t("cap_output_play"), |ui| {
            row(
                ui,
                t("output_device"),
                t("output_device_hint"),
                270.0,
                |ui| self.output_box(ui, s),
            );
            separator(ui);
            if let Some(v) = slider_row(ui, t("volume"), s.volume, 0..=100, 1, |v| {
                tf("percent", &[("value", &v)])
            }) {
                self.engine.edit(|s| s.volume = v);
            }
            separator(ui);
            if toggle_row(ui, t("overlap_title"), t("overlap_hint"), s.overlap) {
                self.engine.edit(|s| s.overlap = !s.overlap);
            }
        });
    }

    fn output_box(&self, ui: &mut Ui, s: &AppSettings) {
        let list = self.engine.device_list();
        let devices = &list.outputs;
        let current = s.output_device_id.as_deref();
        let name = match current {
            None => t("default_device"),
            Some(id) => devices
                .iter()
                .find(|d| d.id == id)
                .map_or(t("device_gone"), |d| d.name.as_str()),
        };
        ComboBox::from_id_salt("output")
            .width(260.0)
            .truncate()
            .selected_text(name)
            .show_ui(ui, |ui| {
                let mut choice = s.output_device_id.clone();
                ui.selectable_value(&mut choice, None, t("default_device"));
                for device in devices {
                    ui.selectable_value(&mut choice, Some(device.id.clone()), &device.name);
                }
                if choice != s.output_device_id {
                    self.engine.edit(|s| s.output_device_id = choice);
                }
            });
    }
}
