//! The bar at the bottom: what plays, and the switches used most.

use eframe::egui::{
    Align, Align2, CursorIcon, Layout, Rect, Response, Role, Sense, Ui, UiBuilder, Vec2,
    WidgetInfo, pos2, vec2,
};
use soundwheel_audio::NowPlaying;
use soundwheel_audio::mic::MicState;
use soundwheel_core::i18n::{t, tf};

use super::settings::Section;
use super::theme::{bold, font, icon_font, icons, palette};
use super::widgets::{
    CONTROL_HEIGHT, PERCENT_WIDTH, format_duration, hover_color, icon_button, line, paint_card,
    slider,
};
use super::{App, View};

/// Height of the bar with the space around it.
pub const HEIGHT: f32 = 98.0;
const CORNER: u8 = 18;
/// Width of everything on the right except the slider and the switches.
const VOLUME_WIDTH: f32 = 72.0;
/// Below this width the switches lose their captions.
const NARROW: f32 = 600.0;
const TILE: Vec2 = vec2(80.0, 54.0);
const SWITCH_GAP: f32 = 4.0;
const STOP_WIDTH: f32 = 54.0;

/// Button with its name and state below the icon.
struct Switch<'a> {
    icon: &'a str,
    caption: &'a str,
    state: &'a str,
    tip: &'a str,
    on: bool,
}

impl Switch<'_> {
    fn show(&self, ui: &mut Ui, captions: bool) -> Response {
        if !captions {
            let tip = format!("{} · {}\n{}", self.caption, self.state, self.tip);
            return icon_button(ui, self.icon, &tip, self.on);
        }
        let p = palette();
        let (rect, response) = ui.allocate_exact_size(TILE, Sense::click());
        let label = format!("{} · {}", self.caption, self.state);
        response.widget_info(|| WidgetInfo::labeled(Role::Button, ui.is_enabled(), &label));
        let tint = |a| p.accent.gamma_multiply(a);
        let (fill, color, state) = if self.on {
            let fill = hover_color(ui, &response, tint(0.15), tint(0.24));
            (fill, p.accent, p.accent)
        } else {
            let fill = hover_color(ui, &response, p.pressed.gamma_multiply(0.0), p.pressed);
            (fill, p.text, p.subtle)
        };
        let painter = ui.painter();
        painter.rect_filled(rect, super::theme::CORNER, fill);
        let row = |y: f32| pos2(rect.center().x, rect.top() + y);
        let center = Align2::CENTER_CENTER;
        painter.text(row(14.0), center, self.icon, icon_font(15.0), color);
        painter.text(row(31.0), center, self.caption, bold(11.0), color);
        painter.text(row(44.0), center, self.state, font(10.5), state);
        response
            .on_hover_cursor(CursorIcon::PointingHand)
            .on_hover_text(self.tip)
    }
}

impl App {
    pub(super) fn player_bar(&mut self, ui: &mut Ui, view: &View) {
        let card = ui.max_rect();
        paint_card(ui.painter(), card, CORNER);
        let area = card.shrink2(vec2(16.0, 0.0));
        let captions = area.width() >= NARROW;
        let (slider_width, switch) = if captions {
            (104.0, TILE.x)
        } else {
            (64.0, CONTROL_HEIGHT)
        };
        let controls_width = VOLUME_WIDTH + slider_width + 3.0 * (switch + SWITCH_GAP);
        let left = Rect::from_min_size(area.min, vec2(STOP_WIDTH, area.height()));
        let right = Rect::from_min_max(pos2(area.right() - controls_width, area.top()), area.max);
        let middle =
            Rect::from_min_max(left.right_top(), right.left_bottom()).shrink2(vec2(6.0, 0.0));

        self.stop_button(ui, left, !view.playing.is_empty());
        self.now_playing(ui, middle, view);
        let builder = UiBuilder::new()
            .max_rect(right)
            .layout(Layout::right_to_left(Align::Center));
        self.controls(&mut ui.new_child(builder), view, slider_width, captions);
    }

    fn stop_button(&self, ui: &Ui, area: Rect, playing: bool) {
        let p = palette();
        let center = pos2(area.left() + 21.0, area.center().y);
        let rect = Rect::from_center_size(center, vec2(42.0, 42.0));
        let response = ui.interact(rect, ui.scope_id().with("stop all"), Sense::click());
        response.widget_info(|| WidgetInfo::labeled(Role::Button, true, t("stop_all_title")));
        let (fill, color) = match (playing, response.hovered() || response.has_focus()) {
            (true, true) => (p.accent.gamma_multiply(0.85), p.on_accent),
            (true, false) => (p.accent, p.on_accent),
            (false, true) => (p.pressed, p.text),
            (false, false) => (p.surface2, p.subtle),
        };
        ui.painter().circle_filled(center, 21.0, fill);
        ui.painter().text(
            center,
            Align2::CENTER_CENTER,
            icons::STOP,
            icon_font(16.0),
            color,
        );
        let response = response
            .on_hover_cursor(CursorIcon::PointingHand)
            .on_hover_text(t("stop_all_title"));
        if response.clicked() {
            self.engine.board.stop_all();
        }
    }

    fn now_playing(&self, ui: &Ui, area: Rect, view: &View) {
        let p = palette();
        let Some(current) = view.playing.iter().rev().find(|x| !x.stopping) else {
            let text = |y: f32, text: &str, font, color| {
                let galley = line(ui, text, font, color, area.width());
                ui.painter()
                    .galley(pos2(area.left(), y - galley.size().y / 2.0), galley, color);
            };
            text(
                area.center().y - 10.0,
                t("nothing_playing"),
                bold(14.0),
                p.secondary,
            );
            text(area.center().y + 10.0, t("idle_hint"), font(12.0), p.subtle);
            return;
        };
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
        let time = format!(
            "{} / {}",
            format_duration((current.progress * current.duration_ms as f32) as u32),
            format_duration(current.duration_ms)
        );
        let top = area.top() + 19.0;
        let time = ui.painter().text(
            pos2(area.right(), top),
            Align2::RIGHT_CENTER,
            time,
            font(12.0),
            p.secondary,
        );
        let name = line(
            ui,
            &name,
            bold(14.0),
            p.text,
            time.left() - area.left() - 10.0,
        );
        ui.painter()
            .galley(pos2(area.left(), top - name.size().y / 2.0), name, p.text);
        let state = line(ui, state, font(12.0), p.accent, area.width());
        ui.painter()
            .galley(pos2(area.left(), area.top() + 28.0), state, p.accent);
        let track = Rect::from_min_size(
            pos2(area.left(), area.top() + 47.0),
            vec2(area.width(), 16.0),
        );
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

    /// Laid out from the right.
    fn controls(&mut self, ui: &mut Ui, view: &View, slider_width: f32, captions: bool) {
        let s = &view.settings;
        let p = palette();
        ui.spacing_mut().item_spacing.x = SWITCH_GAP;
        let text = ui.cursor();
        ui.add_space(PERCENT_WIDTH);
        let volume = slider(ui, s.volume, 0..=100, 1, slider_width, t("volume"));
        if let Some(volume) = volume {
            self.engine.edit(|s| s.volume = volume);
        }
        ui.painter().text(
            pos2(text.right(), ui.max_rect().center().y),
            Align2::RIGHT_CENTER,
            tf("percent", &[("value", &volume.unwrap_or(s.volume))]),
            font(12.0),
            p.secondary,
        );
        ui.label(
            eframe::egui::RichText::new(icons::VOLUME)
                .font(icon_font(15.0))
                .color(p.secondary),
        );
        ui.add_space(4.0);
        let installed = self.engine.board.mic_module_installed();
        let on_off = |on: bool| if on { t("on") } else { t("off") };
        let on = s.send_to_mic && installed;
        let microphone = Switch {
            icon: icons::MICROPHONE,
            caption: t("microphone_short"),
            state: if installed {
                on_off(on)
            } else {
                t("not_installed_short")
            },
            tip: &self.microphone_tip(s.send_to_mic),
            on,
        };
        if microphone.show(ui, captions).clicked() {
            if installed {
                self.engine.edit(|s| s.send_to_mic = !s.send_to_mic);
            } else {
                self.engine.notices.info(t("mic_state_not_installed"));
                self.open_settings(Section::Microphone);
            }
        }
        let overlap = Switch {
            icon: icons::LAYERS,
            caption: t("overlap"),
            state: on_off(s.overlap),
            tip: t("overlap_hint"),
            on: s.overlap,
        };
        if overlap.show(ui, captions).clicked() {
            self.engine.edit(|s| s.overlap = !s.overlap);
        }
        let random = Switch {
            icon: icons::SHUFFLE,
            caption: t("random_short"),
            state: t("play"),
            tip: t("random_play_title"),
            on: false,
        };
        if random.show(ui, captions).clicked() {
            self.engine.play_random(false);
        }
    }

    fn microphone_tip(&self, on: bool) -> String {
        format!("{} · {}", t("send_to_mic_title"), self.microphone_state(on))
    }

    /// What happens with the microphone, in words.
    pub(super) fn microphone_state(&self, on: bool) -> &'static str {
        if !self.engine.board.mic_module_installed() {
            return t("mic_state_not_installed");
        }
        if !on {
            return t("mic_state_off");
        }
        match self.engine.board.player.mic.state() {
            MicState::Idle => t("mic_state_idle"),
            MicState::NoListener => t("mic_state_no_listener"),
            MicState::Active => t("mic_state_active"),
            MicState::Incompatible => t("mic_state_incompatible"),
        }
    }
}
