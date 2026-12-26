use std::time::{Duration, Instant};

use eframe::egui::Ui;
use soundwheel_core::clips::format_bytes;
use soundwheel_core::i18n::{t, tf};
use soundwheel_core::model::AppSettings;
use soundwheel_platform::shell;

use crate::engine::CaptureTarget;
use crate::ui::App;
use crate::ui::dialogs::Dialog;
use crate::ui::hotkey_button::{FIELD_WIDTH, hotkey_field};
use crate::ui::theme::icons;
use crate::ui::widgets::{Kind, button, card, row, separator, slider_row, toggle_row};

/// The clips folder is counted again after this time.
const RECOUNT: Duration = Duration::from_secs(2);

impl App {
    pub(super) fn clips_section(&mut self, ui: &mut Ui, s: &AppSettings) {
        card(ui, t("cap_recording"), |ui| {
            if toggle_row(
                ui,
                t("clip_enable_title"),
                t("clip_enable_hint"),
                s.clip_enabled,
            ) {
                self.engine.edit(|s| s.clip_enabled = !s.clip_enabled);
            }
            separator(ui);
            row(
                ui,
                t("clip_hotkey_title"),
                t("clip_hotkey_hint"),
                220.0,
                |ui| {
                    let current = s.clip_hotkey.map(|h| h.to_string());
                    hotkey_field(
                        ui,
                        &self.engine,
                        &CaptureTarget::Clip,
                        current.as_deref(),
                        FIELD_WIDTH,
                        true,
                    );
                },
            );
            separator(ui);
            let seconds = |v: i32| tf("seconds", &[("count", &v)]);
            if let Some(v) = slider_row(ui, t("clip_duration"), s.clip_seconds, 5..=30, 1, seconds)
            {
                self.engine.edit(|s| s.clip_seconds = v);
            }
            separator(ui);
            let on = s.clip_auto_trim_silence;
            if toggle_row(ui, t("clip_auto_trim_title"), t("clip_auto_trim_hint"), on) {
                self.engine.edit(|s| s.clip_auto_trim_silence = !on);
            }
        });
        card(ui, t("cap_storage"), |ui| self.storage_row(ui));
    }

    fn storage_row(&mut self, ui: &mut Ui) {
        let outdated = |(at, ..): &(Instant, usize, u64)| at.elapsed() > RECOUNT;
        if self.settings_page.storage.as_ref().is_none_or(outdated) {
            let (count, bytes) = self.engine.clip_storage();
            self.settings_page.storage = Some((Instant::now(), count, bytes));
        }
        let (_, count, bytes) = self.settings_page.storage.unwrap_or((Instant::now(), 0, 0));
        let info = tf(
            "storage_info",
            &[("count", &count), ("size", &format_bytes(bytes))],
        );
        row(ui, t("saved_clips"), &info, 370.0, |ui| {
            if button(ui, Kind::Normal, Some(icons::REMOVE), t("cleanup_unused")).clicked() {
                let unused = self.engine.unused_clips();
                if unused.is_empty() {
                    self.engine.notices.info(t("notice_no_unused_clips"));
                } else {
                    self.dialog = Some(Dialog::CleanClips(unused));
                }
            }
            if button(ui, Kind::Normal, Some(icons::FOLDER), t("open_folder")).clicked() {
                shell::open_own_folder(&self.engine.clips_folder());
            }
        });
    }
}
