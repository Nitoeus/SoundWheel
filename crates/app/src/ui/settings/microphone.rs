use std::time::Duration;

use eframe::egui::{Rect, RichText, Sense, Ui, vec2};
use soundwheel_audio::mic::{MicPreview, is_studio_running};
use soundwheel_core::i18n::{t, tf};
use soundwheel_core::model::AppSettings;
use soundwheel_platform::mic_module::Command;

use crate::engine::Microphone;
use crate::ui::App;
use crate::ui::theme::{icons, palette};
use crate::ui::widgets::{Kind, button, card, row, separator, slider_row, toggle_row};

const METER_PACE: Duration = Duration::from_millis(50);

impl App {
    pub(super) fn microphone_section(&mut self, ui: &mut Ui, s: &AppSettings) {
        ui.ctx().request_repaint_after(METER_PACE);
        self.transfer_card(ui, s);
        self.noise_card(ui, s);
        self.module_card(ui);
    }

    fn transfer_card(&mut self, ui: &mut Ui, s: &AppSettings) {
        card(ui, t("cap_transfer"), |ui| {
            if toggle_row(
                ui,
                t("send_to_mic_title"),
                t("send_to_mic_hint"),
                s.send_to_mic,
            ) {
                self.engine.edit(|s| s.send_to_mic = !s.send_to_mic);
            }
            separator(ui);
            let state = if is_studio_running() {
                t("mic_state_studio")
            } else {
                self.microphone_state(s.send_to_mic)
            };
            let level = self.engine.board.player.mic.mic_level();
            row(ui, t("mic_state_title"), state, 150.0, |ui| {
                meter(ui, level.unwrap_or(0.0))
            });
            separator(ui);
            let percent = |v: i32| tf("percent", &[("value", &v)]);
            if let Some(v) =
                slider_row(ui, t("mic_volume_title"), s.mic_volume, 0..=100, 1, percent)
            {
                self.engine.edit(|s| s.mic_volume = v);
            }
            separator(ui);
            if toggle_row(
                ui,
                t("mute_mic_title"),
                t("mute_mic_hint"),
                s.mute_mic_while_playing,
            ) {
                self.engine
                    .edit(|s| s.mute_mic_while_playing = !s.mute_mic_while_playing);
            }
            separator(ui);
            row(ui, t("listen_title"), t("listen_hint"), 130.0, |ui| {
                self.listen_button(ui, s)
            });
        });
    }

    fn listen_button(&mut self, ui: &mut Ui, s: &AppSettings) {
        let listening = &mut self.settings_page.listening;
        if listening.as_ref().is_some_and(|p| !p.is_running()) {
            *listening = None;
        }
        let (kind, icon, text) = if listening.is_some() {
            (Kind::Danger, icons::STOP, t("stop"))
        } else {
            (Kind::Normal, icons::PLAY, t("listen"))
        };
        if !button(ui, kind, Some(icon), text).clicked() {
            return;
        }
        *listening = match listening.take() {
            Some(_) => None,
            None => Some(MicPreview::start(None, s.output_device_id.clone())),
        };
    }

    fn noise_card(&self, ui: &mut Ui, s: &AppSettings) {
        card(ui, t("noise_title"), |ui| {
            if toggle_row(
                ui,
                t("noise_enable_title"),
                t("noise_enable_hint"),
                s.noise_suppression,
            ) {
                self.engine
                    .edit(|s| s.noise_suppression = !s.noise_suppression);
            }
            if !s.noise_suppression {
                return;
            }
            separator(ui);
            let percent = |v: i32| tf("percent", &[("value", &v)]);
            if let Some(v) = slider_row(
                ui,
                t("noise_strength"),
                s.noise_strength,
                0..=100,
                1,
                percent,
            ) {
                self.engine.edit(|s| s.noise_strength = v);
            }
            separator(ui);
            if toggle_row(
                ui,
                t("voice_gate_title"),
                t("voice_gate_hint"),
                s.voice_gate,
            ) {
                self.engine.edit(|s| s.voice_gate = !s.voice_gate);
            }
            if s.voice_gate {
                separator(ui);
                let new = slider_row(
                    ui,
                    t("gate_threshold"),
                    s.gate_threshold,
                    5..=95,
                    1,
                    percent,
                );
                if let Some(v) = new {
                    self.engine.edit(|s| s.gate_threshold = v);
                }
            }
        });
    }

    fn module_card(&self, ui: &mut Ui) {
        let p = palette();
        let list = self.engine.device_list();
        let default = list.preferred_microphone().map(|m| m.device.id.clone());
        card(ui, t("mic_module_title"), |ui| {
            ui.add_space(6.0);
            ui.label(
                RichText::new(t("mic_module_desc"))
                    .size(12.5)
                    .color(p.subtle),
            );
            ui.add_space(4.0);
            if list.microphones.is_empty() {
                ui.label(t("no_microphone"));
            }
            for microphone in &list.microphones {
                separator(ui);
                let is_default = default.as_ref() == Some(&microphone.device.id);
                self.module_row(ui, microphone, is_default);
            }
            separator(ui);
            ui.add_space(6.0);
            ui.label(RichText::new(t("discord_tip")).size(12.5).color(p.subtle));
            ui.add_space(6.0);
        });
    }

    fn module_row(&self, ui: &mut Ui, microphone: &Microphone, is_default: bool) {
        let module = microphone.module;
        let state = match (module.installed, module.needs_repair) {
            (_, true) => t("module_needs_repair"),
            (true, false) => t("module_is_installed"),
            (false, false) if is_default => t("module_default_mic"),
            (false, false) => t("module_not_installed"),
        };
        let busy = self.engine.is_module_busy();
        row(ui, &microphone.device.name, state, 160.0, |ui| {
            ui.add_enabled_ui(!busy, |ui| {
                let install = || Command::install_on(&microphone.device.id);
                let (kind, text) = match (module.installed, module.needs_repair) {
                    _ if busy => (Kind::Normal, t("wait")),
                    (_, true) => (Kind::Primary, t("repair")),
                    (true, false) => (Kind::Danger, t("uninstall")),
                    (false, false) if is_default => (Kind::Primary, t("install")),
                    (false, false) => (Kind::Normal, t("install")),
                };
                if !button(ui, kind, None, text).clicked() {
                    return;
                }
                let command = match install() {
                    Command::Install(guid) if module.installed && !module.needs_repair => {
                        Command::Uninstall(Some(guid))
                    }
                    command => command,
                };
                self.engine.run_module_command(command);
            });
        });
    }
}

/// Level of the microphone, 0..=1.
fn meter(ui: &mut Ui, level: f32) {
    let p = palette();
    let (rect, response) = ui.allocate_exact_size(vec2(140.0, 8.0), Sense::hover());
    let shown = ui
        .ctx()
        .animate_value_with_time(response.id, level.clamp(0.0, 1.0).sqrt(), 0.08);
    let fill = Rect::from_min_size(rect.min, vec2(rect.width() * shown, rect.height()));
    ui.painter().rect_filled(rect, 4, p.track);
    ui.painter()
        .rect_filled(fill, 4, if level > 0.95 { p.danger } else { p.accent });
}
