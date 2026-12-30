//! Speed of a sound, changed in a popup.

use eframe::egui::{
    Align, Align2, CursorIcon, Layout, Popup, PopupCloseBehavior, RichText, Role, Sense, Ui,
    WidgetInfo, vec2,
};
use soundwheel_core::i18n::t;
use soundwheel_core::model::Sound;

use crate::ui::App;
use crate::ui::theme::{CORNER, bold, icons, palette};
use crate::ui::widgets::{Kind, button, slider};

impl App {
    pub(super) fn speed_button(&self, ui: &mut Ui, sound: &Sound) {
        let p = palette();
        let (rect, response) = ui.allocate_exact_size(vec2(46.0, 26.0), Sense::click());
        let text = format!("{}x", sound.speed);
        response.widget_info(|| {
            WidgetInfo::labeled(
                Role::Button,
                ui.is_enabled(),
                format!("{} {text}", t("speed_title")),
            )
        });
        let color = if sound.is_speed_changed() {
            p.accent
        } else {
            p.secondary
        };
        if response.hovered() || response.has_focus() {
            ui.painter().rect_filled(rect, CORNER - 2, p.pressed);
        }
        ui.painter().text(
            rect.center(),
            Align2::CENTER_CENTER,
            text,
            bold(12.5),
            color,
        );
        let response = response
            .on_hover_cursor(CursorIcon::PointingHand)
            .on_hover_text(t("speed_title"));
        Popup::from_toggle_button_response(&response)
            .close_behavior(PopupCloseBehavior::CloseOnClickOutside)
            .width(230.0)
            .show(|ui| {
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.label(RichText::new(t("speed_title")).font(bold(13.5)));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(RichText::new(format!("{:.2}x", sound.speed)).color(p.accent));
                    });
                });
                self.speed_slider(ui, sound, 230.0);
                if button(ui, Kind::Normal, Some(icons::REFRESH), t("reset_speed")).clicked() {
                    self.edit_sound(&sound.id, |s| s.speed = 1.0);
                    ui.close();
                }
            });
    }

    pub(super) fn speed_slider(&self, ui: &mut Ui, sound: &Sound, width: f32) {
        let percent = (sound.speed * 100.0).round() as i32;
        if let Some(v) = slider(ui, percent, 50..=200, 5, width, t("speed_title")) {
            self.edit_sound(&sound.id, |s| s.speed = v as f32 / 100.0);
        }
    }
}
