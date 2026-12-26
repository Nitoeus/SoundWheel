//! Start of a row: the play button and the emoji of the sound.

use eframe::egui::{Align2, CursorIcon, Rect, Role, Sense, Ui, Vec2, WidgetInfo, pos2};
use soundwheel_core::i18n::t;
use soundwheel_core::model::Sound;

use super::EDGE;
use crate::ui::App;
use crate::ui::theme::{font, icon_font, icons, palette};
use crate::ui::widgets::hover_color;

const BUTTON_SIZE: f32 = 34.0;
const EMOJI_CENTER: f32 = EDGE + BUTTON_SIZE + 24.0;
/// Where the name starts, from the left edge of the row.
pub const NAME_LEFT: f32 = EMOJI_CENTER + 22.0;

impl App {
    pub(super) fn play_button(&self, ui: &Ui, row: Rect, sound: &Sound, playing: bool) {
        let p = palette();
        let center = pos2(row.left() + EDGE + BUTTON_SIZE / 2.0, row.center().y);
        let rect = Rect::from_center_size(center, Vec2::splat(BUTTON_SIZE));
        let id = ui.scope_id().with(("play", &sound.id));
        let response = ui.interact(rect, id, Sense::click());
        let (icon, label) = if playing {
            (icons::STOP, t("stop"))
        } else {
            (icons::PLAY, t("play"))
        };
        response.widget_info(|| WidgetInfo::labeled(Role::Button, ui.is_enabled(), label));
        let (fill, color) = if playing || response.hovered() || response.has_focus() {
            (p.accent, p.on_accent)
        } else {
            (p.accent.gamma_multiply(0.16), p.accent)
        };
        let fill = hover_color(ui, &response, fill, p.accent);
        let painter = ui.painter();
        painter.circle_filled(center, BUTTON_SIZE / 2.0, fill);
        painter.text(center, Align2::CENTER_CENTER, icon, icon_font(14.0), color);
        painter.text(
            pos2(row.left() + EMOJI_CENTER, row.center().y),
            Align2::CENTER_CENTER,
            sound.icon.as_deref().unwrap_or("\u{1F3B5}"),
            font(20.0),
            p.text,
        );
        let response = response
            .on_hover_cursor(CursorIcon::PointingHand)
            .on_hover_text(label);
        if response.clicked() {
            self.engine.toggle_sound(&sound.id);
        }
    }
}
