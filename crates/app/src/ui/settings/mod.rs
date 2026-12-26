//! Settings: one file per section.

mod app;
mod clips;
mod microphone;
mod osd;
mod push_to_talk;
mod sound;
mod wheel;

use std::time::Instant;

use eframe::egui::{
    Align, Align2, CursorIcon, Layout, Response, RichText, Role, ScrollArea, Sense, Ui, WidgetInfo,
    pos2, vec2,
};
use soundwheel_audio::mic::MicPreview;
use soundwheel_core::i18n::t;
use soundwheel_platform::shell;

use super::theme::{CORNER, bold, font, icon_font, icons, palette};
use super::widgets::{Kind, button, icon_button, line, navigation_color};
use super::{App, View};

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub enum Section {
    #[default]
    Sound,
    Microphone,
    Clips,
    PushToTalk,
    Wheel,
    Osd,
    App,
}

impl Section {
    const ALL: [Self; 7] = [
        Self::Sound,
        Self::Microphone,
        Self::Clips,
        Self::PushToTalk,
        Self::Wheel,
        Self::Osd,
        Self::App,
    ];

    fn icon(self) -> &'static str {
        match self {
            Self::Sound => icons::VOLUME,
            Self::Microphone => icons::MICROPHONE,
            Self::Clips => icons::RECORD,
            Self::PushToTalk => icons::KEYBOARD,
            Self::Wheel => icons::LAYERS,
            Self::Osd => icons::BELL,
            Self::App => icons::SETTINGS,
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::Sound => t("nav_sound"),
            Self::Microphone => t("nav_mic"),
            Self::Clips => t("nav_clips"),
            Self::PushToTalk => t("nav_ptt"),
            Self::Wheel => t("nav_wheel"),
            Self::Osd => t("nav_osd"),
            Self::App => t("nav_app"),
        }
    }

    fn heading(self) -> (&'static str, &'static str) {
        match self {
            Self::Sound => (t("nav_sound"), t("hdr_sound_sub")),
            Self::Microphone => (t("nav_mic"), t("hdr_mic_sub")),
            Self::Clips => (t("nav_clips"), t("hdr_clips_sub")),
            Self::PushToTalk => (t("hdr_ptt_title"), t("hdr_ptt_sub")),
            Self::Wheel => (t("nav_wheel"), t("hdr_wheel_sub")),
            Self::Osd => (t("hdr_osd_title"), t("hdr_osd_sub")),
            Self::App => (t("nav_app"), t("hdr_app_sub")),
        }
    }
}

/// Wider rows would tear texts and controls apart.
const MAX_WIDTH: f32 = 760.0;

/// State of the settings page that is not a setting itself.
#[derive(Default)]
pub struct SettingsPage {
    pub section: Section,
    /// The user listens to their own microphone.
    listening: Option<MicPreview>,
    /// Program name being typed for a push-to-talk profile.
    new_profile: String,
    /// Number and size of the clips, and when they were counted.
    storage: Option<(Instant, usize, u64)>,
    /// Asking the registry on every frame would be wasteful.
    autostart: Option<bool>,
}

impl SettingsPage {
    pub fn stop_preview(&mut self) {
        self.listening = None;
        self.autostart = None;
    }
}

impl App {
    pub(super) fn settings(&mut self, ui: &mut Ui, view: &View) {
        ui.horizontal(|ui| {
            if icon_button(ui, icons::BACK, t("back"), false).clicked() {
                self.close_page();
            }
            ui.label(RichText::new(t("settings")).font(bold(21.0)));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if button(ui, Kind::Quiet, Some(icons::FOLDER), t("open_data_folder")).clicked() {
                    shell::open_own_folder(self.engine.data_dir());
                }
            });
        });
        ui.add_space(8.0);
        // Narrow windows show the sections as a row of icons.
        let wide = ui.available_width() >= 620.0;
        if wide {
            ui.horizontal_top(|ui| {
                ui.vertical(|ui| {
                    ui.set_width(176.0);
                    ui.spacing_mut().item_spacing.y = 2.0;
                    self.navigation(ui, true);
                });
                ui.add_space(12.0);
                ui.vertical(|ui| self.section(ui, view));
            });
        } else {
            ui.horizontal(|ui| self.navigation(ui, false));
            self.section(ui, view);
        }
    }

    fn navigation(&mut self, ui: &mut Ui, wide: bool) {
        for section in Section::ALL {
            let active = self.settings_page.section == section;
            let response = if wide {
                nav_button(ui, section, active)
            } else {
                icon_button(ui, section.icon(), section.name(), active)
            };
            if response.clicked() {
                self.settings_page.section = section;
                self.settings_page.stop_preview();
                self.engine.cancel_capture();
            }
        }
    }

    fn section(&mut self, ui: &mut Ui, view: &View) {
        let section = self.settings_page.section;
        ScrollArea::vertical()
            .id_salt(section as u8)
            .auto_shrink(false)
            .show(ui, |ui| {
                let (title, subtitle) = section.heading();
                ui.set_width((ui.available_width() - 12.0).min(MAX_WIDTH)); // room for the scroll bar
                ui.spacing_mut().item_spacing.y = 4.0;
                ui.label(RichText::new(title).font(bold(17.0)));
                ui.label(RichText::new(subtitle).size(13.0).color(palette().subtle));
                let s = &view.settings;
                match section {
                    Section::Sound => self.sound_section(ui, s),
                    Section::Microphone => self.microphone_section(ui, s),
                    Section::Clips => self.clips_section(ui, s),
                    Section::PushToTalk => self.push_to_talk_section(ui, s),
                    Section::Wheel => self.wheel_section(ui, s),
                    Section::Osd => self.osd_section(ui, s),
                    Section::App => self.app_section(ui, s),
                }
                ui.add_space(18.0);
            });
    }
}

fn nav_button(ui: &mut Ui, section: Section, active: bool) -> Response {
    let p = palette();
    let (rect, response) = ui.allocate_exact_size(vec2(176.0, 36.0), Sense::click());
    response.widget_info(|| WidgetInfo::selected(Role::Button, true, active, section.name()));
    let color = if active { p.accent } else { p.secondary };
    ui.painter()
        .rect_filled(rect, CORNER, navigation_color(ui, &response, active));
    let icon = pos2(rect.left() + 19.0, rect.center().y);
    ui.painter().text(
        icon,
        Align2::CENTER_CENTER,
        section.icon(),
        icon_font(15.0),
        color,
    );
    let (text_font, color) = if active {
        (bold(13.5), p.text)
    } else {
        (font(13.5), p.secondary)
    };
    let name = line(ui, section.name(), text_font, color, rect.width() - 42.0);
    ui.painter().galley(
        pos2(rect.left() + 36.0, rect.center().y - name.size().y / 2.0),
        name,
        color,
    );
    response.on_hover_cursor(CursorIcon::PointingHand)
}
