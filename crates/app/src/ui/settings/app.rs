use eframe::egui::{Color32, CursorIcon, Role, Sense, Stroke, Ui, WidgetInfo, vec2};
use soundwheel_core::i18n::{t, tf};
use soundwheel_core::model::{AppSettings, Language, Theme};
use soundwheel_core::version;
use soundwheel_platform::{shell, startup, update};

use crate::engine::UpdateState;
use crate::ui::App;
use crate::ui::theme::{icons, palette};
use crate::ui::widgets::{Kind, button, card, row, separator, toggle_row};

const ACCENTS: [&str; 8] = [
    "#22C55E", "#3B82F6", "#8B5CF6", "#EC4899", "#EF4444", "#F97316", "#EAB308", "#14B8A6",
];

impl App {
    pub(super) fn app_section(&mut self, ui: &mut Ui, s: &AppSettings) {
        card(ui, t("cap_appearance"), |ui| {
            let languages = [
                (Language::System, t("system")),
                (Language::Tr, "Türkçe"),
                (Language::En, "English"),
            ];
            row(ui, t("language"), "", 300.0, |ui| {
                if let Some(language) = choice(ui, s.language, &languages) {
                    self.engine.edit(|s| s.language = language);
                }
            });
            separator(ui);
            let themes = [
                (Theme::System, t("system")),
                (Theme::Light, t("theme_light")),
                (Theme::Dark, t("theme_dark")),
            ];
            row(ui, t("theme"), "", 300.0, |ui| {
                if let Some(theme) = choice(ui, s.theme, &themes) {
                    self.engine.edit(|s| s.theme = theme);
                }
            });
            separator(ui);
            row(ui, t("accent_color"), "", 280.0, |ui| self.accents(ui, s));
        });
        self.general_card(ui, s);
        card(ui, t("cap_version"), |ui| {
            self.update_row(ui);
            separator(ui);
            let on = s.auto_check_updates;
            if toggle_row(
                ui,
                t("auto_check_updates_title"),
                t("auto_check_updates_hint"),
                on,
            ) {
                self.engine.edit(|s| s.auto_check_updates = !on);
            }
        });
    }

    fn accents(&self, ui: &mut Ui, s: &AppSettings) {
        for accent in ACCENTS.iter().rev() {
            let sample = AppSettings {
                accent_color: (*accent).to_owned(),
                ..Default::default()
            };
            let [r, g, b] = sample.accent_rgb();
            let color = Color32::from_rgb(r, g, b);
            let selected = s.accent_rgb() == [r, g, b];
            let (rect, response) = ui.allocate_exact_size(vec2(26.0, 26.0), Sense::click());
            response
                .widget_info(|| WidgetInfo::selected(Role::RadioButton, true, selected, *accent));
            let radius = if selected || response.hovered() {
                9.5
            } else {
                8.5
            };
            ui.painter().circle_filled(rect.center(), radius, color);
            if selected || response.has_focus() {
                ui.painter()
                    .circle_stroke(rect.center(), 12.0, Stroke::new(2.0, palette().text));
            }
            if response.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                self.engine.edit(|s| s.accent_color = sample.accent_color);
            }
        }
    }

    fn general_card(&mut self, ui: &mut Ui, s: &AppSettings) {
        card(ui, t("cap_general"), |ui| {
            let autostart = *self
                .settings_page
                .autostart
                .get_or_insert_with(startup::is_enabled);
            if toggle_row(
                ui,
                t("start_windows_title"),
                t("start_windows_hint"),
                autostart,
            ) {
                if let Err(e) = startup::set_enabled(!autostart) {
                    log::error!("Start with Windows could not be changed: {e}");
                    self.engine.notices.error(t("notice_autostart_failed"));
                }
                self.settings_page.autostart = None;
            }
            separator(ui);
            if toggle_row(
                ui,
                t("close_tray_title"),
                t("close_tray_hint"),
                s.close_to_tray,
            ) {
                self.engine.edit(|s| s.close_to_tray = !s.close_to_tray);
            }
            separator(ui);
            if toggle_row(
                ui,
                t("auto_format_title"),
                t("auto_format_hint"),
                s.auto_format_names,
            ) {
                self.engine
                    .edit(|s| s.auto_format_names = !s.auto_format_names);
            }
            separator(ui);
            if toggle_row(
                ui,
                t("auto_emoji_title"),
                t("auto_emoji_hint"),
                s.auto_emoji,
            ) {
                self.engine.edit(|s| s.auto_emoji = !s.auto_emoji);
            }
        });
    }

    fn update_row(&self, ui: &mut Ui) {
        let state = self.engine.update_state();
        let current = format!("SoundWheel {}", version::CURRENT);
        let text = match &state {
            UpdateState::Unknown => current,
            UpdateState::Checking => t("update_checking").to_owned(),
            UpdateState::UpToDate => format!("{current} · {}", t("update_none")),
            UpdateState::Available(r) => tf("update_available", &[("version", &r.version)]),
            UpdateState::Downloading(p) => {
                tf("update_downloading", &[("percent", &((p * 100.0) as i32))])
            }
            UpdateState::Failed => t("update_check_failed").to_owned(),
        };
        row(ui, t("updates"), &text, 330.0, |ui| match state {
            UpdateState::Available(release) => {
                let installs = update::is_installed_build();
                let action = if installs {
                    t("install_update")
                } else {
                    t("open_download_page")
                };
                if button(ui, Kind::Primary, Some(icons::DOWNLOAD), action).clicked() {
                    self.engine.install_update(release.clone());
                }
                if installs && button(ui, Kind::Normal, None, t("open_release")).clicked() {
                    shell::open_url(&release.page);
                }
            }
            UpdateState::Checking | UpdateState::Downloading(_) => {
                ui.spinner();
            }
            _ => {
                if button(ui, Kind::Normal, Some(icons::REFRESH), t("check_updates")).clicked() {
                    self.engine.check_for_updates(true);
                }
            }
        });
    }
}

/// Buttons of which one is active; returns the newly chosen value (right-to-left layout).
fn choice<T: Copy + PartialEq>(ui: &mut Ui, current: T, options: &[(T, &str)]) -> Option<T> {
    ui.spacing_mut().item_spacing.x = 4.0;
    let mut chosen = None;
    for (value, text) in options.iter().rev() {
        let kind = if *value == current {
            Kind::Primary
        } else {
            Kind::Normal
        };
        if button(ui, kind, None, text).clicked() && *value != current {
            chosen = Some(*value);
        }
    }
    chosen
}
