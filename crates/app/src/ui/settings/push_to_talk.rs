use eframe::egui::{Key, Margin, RichText, TextEdit, Ui};
use soundwheel_core::i18n::{t, tf};
use soundwheel_core::model::{AppSettings, PttProfile, key_name};

use crate::engine::CaptureTarget;
use crate::ui::App;
use crate::ui::hotkey_button::{FIELD_WIDTH, hotkey_field};
use crate::ui::theme::{icons, palette};
use crate::ui::widgets::{
    Kind, button, card, focus_ring, icon_button, row, separator, slider_row, toggle_row,
};

impl App {
    pub(super) fn push_to_talk_section(&mut self, ui: &mut Ui, s: &AppSettings) {
        card(ui, t("cap_basic"), |ui| {
            if toggle_row(
                ui,
                t("ptt_enable_title"),
                t("ptt_enable_hint"),
                s.ptt_enabled,
            ) {
                self.engine.edit(|s| s.ptt_enabled = !s.ptt_enabled);
            }
            separator(ui);
            row(
                ui,
                t("ptt_default_key"),
                t("ptt_default_key_hint"),
                220.0,
                |ui| {
                    let current = (s.ptt_key != 0).then(|| key_name(s.ptt_key));
                    hotkey_field(
                        ui,
                        &self.engine,
                        &CaptureTarget::PushToTalk,
                        current.as_deref(),
                        FIELD_WIDTH,
                        true,
                    );
                },
            );
            separator(ui);
            let delay = s.ptt_release_delay_ms;
            let text = |v: i32| format!("{v} ms");
            if let Some(v) = slider_row(ui, t("ptt_release_delay"), delay, 0..=3000, 50, text) {
                self.engine.edit(|s| s.ptt_release_delay_ms = v);
            }
        });
        card(ui, t("cap_ptt_profiles"), |ui| self.profiles(ui, s));
    }

    fn profiles(&mut self, ui: &mut Ui, s: &AppSettings) {
        ui.add_space(6.0);
        ui.label(
            RichText::new(t("ptt_profiles_hint"))
                .size(12.5)
                .color(palette().subtle),
        );
        ui.add_space(4.0);
        for profile in &s.ptt_profiles {
            separator(ui);
            row(ui, &profile.process_name, "", 250.0, |ui| {
                if icon_button(ui, icons::REMOVE, t("remove"), false).clicked() {
                    self.engine.edit(|s| {
                        s.ptt_profiles
                            .retain(|p| p.process_name != profile.process_name);
                    });
                }
                let target = CaptureTarget::Profile(profile.process_name.clone());
                let current = (profile.key != 0).then(|| profile.key_name());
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
        separator(ui);
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            let edit = TextEdit::singleline(&mut self.settings_page.new_profile)
                .hint_text(t("profile_placeholder"))
                .margin(Margin::symmetric(10, 7))
                .char_limit(100)
                .desired_width((ui.available_width() - 130.0).max(80.0));
            let response = ui.add(edit);
            focus_ring(ui, &response);
            let entered = response.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
            if button(ui, Kind::Normal, Some(icons::ADD), t("add")).clicked() || entered {
                self.add_profile(s);
            }
        });
        ui.add_space(8.0);
    }

    /// Adds the typed program and waits for its key.
    fn add_profile(&mut self, s: &AppSettings) {
        let name = PttProfile::normalize_process_name(&self.settings_page.new_profile);
        if name.is_empty() {
            return;
        }
        if s.ptt_profiles
            .iter()
            .any(|p| p.process_name.eq_ignore_ascii_case(&name))
        {
            self.engine
                .notices
                .info(tf("notice_profile_exists", &[("name", &name)]));
            return;
        }
        self.settings_page.new_profile.clear();
        let profile = PttProfile {
            process_name: name.clone(),
            key: s.ptt_key,
        };
        self.engine.edit(|s| s.ptt_profiles.push(profile));
        self.engine.begin_capture(CaptureTarget::Profile(name));
    }
}
