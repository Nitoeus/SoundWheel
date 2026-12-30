//! Middle of the player bar: the sound that plays and how far it is.

use eframe::egui::{Align2, Color32, CursorIcon, FontId, Pos2, Rect, Sense, Ui, pos2, vec2};
use soundwheel_audio::NowPlaying;
use soundwheel_core::i18n::t;

use super::theme::{bold, font, icon_font, icons, palette};
use super::widgets::{format_duration, line};
use super::{App, View};
/// Widths from which the sound that plays shows its emoji, its times and where it is heard.
const EMOJI_FROM: f32 = 170.0;
const TIME_FROM: f32 = 200.0;
const STATE_FROM: f32 = 300.0;
const TIME_WIDTH: f32 = 46.0;

impl App {
    pub(super) fn now_playing(&self, ui: &Ui, area: Rect, view: &View) {
        let Some(current) = view.playing.iter().rev().find(|x| !x.stopping) else {
            idle(ui, area);
            return;
        };
        let p = palette();
        let mut left = area.left();
        if area.width() >= EMOJI_FROM {
            let sound = view.settings.sound(&current.sound_id);
            let emoji = sound.and_then(|s| s.icon.as_deref()).unwrap_or("🎵");
            let center = pos2(left + 16.0, area.center().y);
            ui.painter()
                .text(center, Align2::CENTER_CENTER, emoji, font(26.0), p.text);
            left += 46.0;
        }
        let area = Rect::from_min_max(pos2(left, area.top()), area.max);
        let (top, bottom) = (area.center().y - 11.0, area.center().y + 13.0);

        let others = view.playing.iter().filter(|x| !x.stopping).count() - 1;
        let name = if others > 0 {
            format!("{}  +{others}", current.name)
        } else {
            current.name.clone()
        };
        let state = if current.on_mic {
            t("playing_both")
        } else {
            t("playing_headphones")
        };
        let mut name_width = area.width();
        if area.width() >= STATE_FROM {
            let state = ui.painter().text(
                pos2(area.right(), top),
                Align2::RIGHT_CENTER,
                state,
                font(12.0),
                p.accent,
            );
            name_width = state.left() - area.left() - 12.0;
        } else if current.on_mic {
            let center = pos2(area.right() - 8.0, top);
            let icon = icons::MICROPHONE;
            ui.painter().text(
                center,
                Align2::CENTER_CENTER,
                icon,
                icon_font(14.0),
                p.accent,
            );
            name_width -= 24.0;
        }
        text_line(
            ui,
            pos2(area.left(), top),
            &name,
            bold(14.5),
            p.text,
            name_width,
        );

        let mut track =
            Rect::from_center_size(pos2(area.center().x, bottom), vec2(area.width(), 16.0));
        if area.width() >= TIME_FROM {
            let elapsed = (current.progress * current.duration_ms as f32) as u32;
            for (x, align, ms) in [
                (area.left(), Align2::LEFT_CENTER, elapsed),
                (area.right(), Align2::RIGHT_CENTER, current.duration_ms),
            ] {
                let text = format_duration(ms);
                ui.painter()
                    .text(pos2(x, bottom), align, text, font(12.0), p.secondary);
            }
            track = track.shrink2(vec2(TIME_WIDTH, 0.0));
        }
        self.seek_bar(ui, track, current);
    }

    fn seek_bar(&self, ui: &Ui, area: Rect, current: &NowPlaying) {
        let p = palette();
        let response = ui.interact(area, ui.scope_id().with("seek"), Sense::click_and_drag());
        let mut progress = current.progress.clamp(0.0, 1.0);
        if let Some(pointer) = response.interact_pointer_pos() {
            progress = ((pointer.x - area.left()) / area.width()).clamp(0.0, 1.0);
            // Seek while dragging only when the mouse moved, or the sound would stutter.
            if response.drag_delta().x != 0.0 || response.clicked() {
                self.engine.board.player.seek(&current.sound_id, progress);
            }
        }
        let active = response.hovered() || response.dragged();
        let height = if active { 6.0 } else { 4.0 };
        let bar = |width: f32| {
            Rect::from_min_size(
                pos2(area.left(), area.center().y - height / 2.0),
                vec2(width, height),
            )
        };
        ui.painter().rect_filled(bar(area.width()), 3, p.track);
        ui.painter()
            .rect_filled(bar(area.width() * progress), 3, p.accent);
        if active {
            let knob = pos2(area.left() + area.width() * progress, area.center().y);
            ui.painter().circle_filled(knob, 6.0, p.accent);
        }
        response.on_hover_cursor(CursorIcon::PointingHand);
    }
}

/// What to do while nothing plays.
fn idle(ui: &Ui, area: Rect) {
    let p = palette();
    let at = |offset: f32| pos2(area.left(), area.center().y + offset);
    let width = area.width();
    text_line(
        ui,
        at(-10.0),
        t("nothing_playing"),
        bold(14.0),
        p.secondary,
        width,
    );
    text_line(ui, at(10.0), t("idle_hint"), font(12.0), p.subtle, width);
}

/// One line of text whose left end is in the middle at `left`.
fn text_line(ui: &Ui, left: Pos2, text: &str, text_font: FontId, color: Color32, width: f32) {
    let galley = line(ui, text, text_font, color, width);
    let position = pos2(left.x, left.y - galley.size().y / 2.0);
    ui.painter().galley(position, galley, color);
}
