//! Cuts the start and the end of a sound without changing its file.

use std::sync::Arc;
use std::sync::mpsc::{Receiver, TryRecvError};

use eframe::egui::{
    Align, Align2, CursorIcon, Key, Layout, Pos2, Rect, Response, RichText, Sense, Stroke, Ui,
    pos2, vec2,
};
use soundwheel_audio::{SoundData, preview_id, waveform};
use soundwheel_core::i18n::t;
use soundwheel_core::model::Sound;

use super::title;
use crate::engine::{Engine, load_in_background};
use crate::ui::View;
use crate::ui::theme::{CARD_CORNER, bold, font, icons, palette};
use crate::ui::widgets::{Kind, button};

const WAVE_HEIGHT: f32 = 150.0;
const BUCKETS: usize = 200;
/// The remaining part never gets shorter than this share of the sound.
const MIN_GAP: f32 = 0.005;

struct Loaded {
    data: Arc<SoundData>,
    peaks: Vec<f32>,
}

enum State {
    Loading(Receiver<Option<Loaded>>),
    Ready(Loaded),
    Failed,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Handle {
    Start,
    End,
}

/// The kept part, as shares of the whole sound.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Range {
    start: f32,
    end: f32,
}

impl Range {
    const FULL: Self = Self {
        start: 0.0,
        end: 1.0,
    };

    fn from_ms(start_ms: i32, end_ms: i32, total_ms: u32) -> Self {
        let share = |ms: i32| (ms as f32 / total_ms.max(1) as f32).clamp(0.0, 1.0);
        let end = if end_ms > 0 { share(end_ms) } else { 1.0 };
        let start = share(start_ms);
        if start + MIN_GAP > end {
            Self::FULL
        } else {
            Self { start, end }
        }
    }

    /// 0 as the end means "until the end of the file".
    fn to_ms(self, total_ms: u32) -> (i32, i32) {
        let ms = |share: f32| (share * total_ms as f32).round() as i32;
        (
            ms(self.start),
            if self.end >= 1.0 { 0 } else { ms(self.end) },
        )
    }

    fn nearest(self, position: f32) -> Handle {
        let distance = (position - self.start).abs() - (position - self.end).abs();
        let left_of_both = distance == 0.0 && position <= self.start;
        if distance < 0.0 || left_of_both {
            Handle::Start
        } else {
            Handle::End
        }
    }

    fn move_to(&mut self, handle: Handle, position: f32) {
        match handle {
            Handle::Start => self.start = position.clamp(0.0, self.end - MIN_GAP),
            Handle::End => self.end = position.clamp(self.start + MIN_GAP, 1.0),
        }
    }
}

pub struct TrimDialog {
    sound: Sound,
    preview: String,
    state: State,
    range: Range,
    dragged: Option<Handle>,
}

impl TrimDialog {
    pub fn new(engine: &Arc<Engine>, sound: &Sound) -> Self {
        let path = sound.path.clone();
        let receiver = load_in_background(engine, move |engine| {
            let data = engine.board.cache.get(&path).ok()?;
            Some(Loaded {
                peaks: waveform(&data, BUCKETS),
                data,
            })
        });
        Self {
            sound: sound.clone(),
            preview: preview_id(&sound.id),
            state: State::Loading(receiver),
            range: Range::FULL,
            dragged: None,
        }
    }

    pub fn stop_preview(&self, engine: &Engine) {
        engine.board.player.stop(&self.preview);
    }

    fn poll(&mut self) {
        let State::Loading(receiver) = &self.state else {
            return;
        };
        self.state = match receiver.try_recv() {
            Ok(Some(loaded)) => {
                let s = &self.sound;
                let total = loaded.data.duration_ms();
                self.range = Range::from_ms(s.trim_start_ms, s.trim_end_ms, total);
                State::Ready(loaded)
            }
            Err(TryRecvError::Empty) => return,
            Ok(None) | Err(TryRecvError::Disconnected) => State::Failed,
        };
    }

    pub fn show(&mut self, ui: &mut Ui, engine: &Arc<Engine>, view: &View) -> bool {
        self.poll();
        let mut done = title(ui, &format!("{} · {}", t("trim_title"), self.sound.name));
        let State::Ready(loaded) = &self.state else {
            let text = if matches!(self.state, State::Failed) {
                t("trim_failed")
            } else {
                t("loading")
            };
            let (rect, _) =
                ui.allocate_exact_size(vec2(ui.available_width(), WAVE_HEIGHT), Sense::hover());
            ui.painter().text(
                rect.center(),
                Align2::CENTER_CENTER,
                text,
                font(14.0),
                palette().subtle,
            );
            return done;
        };
        let total = loaded.data.duration_ms();
        let progress = view.playing(&self.preview).map(|p| p.progress);
        let size = vec2(ui.available_width(), WAVE_HEIGHT);
        let (rect, response) = ui.allocate_exact_size(size, Sense::click_and_drag());
        drag(&mut self.range, &mut self.dragged, rect, &response);
        paint_wave(ui, rect, &loaded.peaks, self.range, progress);
        if self.dragged.is_some() || response.hovered() {
            ui.ctx().set_cursor_icon(CursorIcon::ResizeHorizontal);
        }
        ui.add_space(6.0);
        times(ui, self.range, total);
        ui.add_space(14.0);

        let (start, end) = self.range.to_ms(total);
        let playing = progress.is_some();
        let toggle = ui.input(|i| i.key_pressed(Key::Space));
        ui.horizontal(|ui| {
            let (icon, text) = if playing {
                (icons::STOP, t("stop"))
            } else {
                (icons::PLAY, t("play"))
            };
            if button(ui, Kind::Normal, Some(icon), text).clicked() || toggle {
                if playing {
                    engine.board.player.stop(&self.preview);
                } else {
                    engine.board.preview(&self.sound, &loaded.data, start, end);
                }
            }
            if button(ui, Kind::Quiet, Some(icons::REFRESH), t("reset")).clicked() {
                self.range = Range::FULL;
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if button(ui, Kind::Primary, None, t("save")).clicked() {
                    engine.edit(|s| {
                        if let Some(sound) = s.sound_mut(&self.sound.id) {
                            (sound.trim_start_ms, sound.trim_end_ms) = (start, end);
                        }
                    });
                    done = true;
                }
                done |= button(ui, Kind::Normal, None, t("cancel")).clicked();
            });
        });
        done
    }
}

/// Pressing the mouse grabs the nearest edge.
fn drag(range: &mut Range, dragged: &mut Option<Handle>, rect: Rect, response: &Response) {
    let held = response.is_pointer_button_down_on() || response.dragged();
    let Some(pointer) = response.interact_pointer_pos().filter(|_| held) else {
        *dragged = None;
        return;
    };
    let position = ((pointer.x - rect.left()) / rect.width()).clamp(0.0, 1.0);
    let handle = *dragged.get_or_insert_with(|| range.nearest(position));
    range.move_to(handle, position);
}

fn paint_wave(ui: &Ui, rect: Rect, peaks: &[f32], range: Range, progress: Option<f32>) {
    let p = palette();
    let painter = ui.painter();
    painter.rect_filled(rect, CARD_CORNER, p.window);
    let x = |share: f32| rect.left() + rect.width() * share;
    let kept = Rect::from_min_max(
        pos2(x(range.start), rect.top()),
        pos2(x(range.end), rect.bottom()),
    );
    painter.rect_filled(kept, 4, p.accent.gamma_multiply(0.10));

    let step = rect.width() / peaks.len().max(1) as f32;
    let loudest = peaks.iter().copied().fold(0.05, f32::max);
    for (i, peak) in peaks.iter().enumerate() {
        let center = pos2(rect.left() + (i as f32 + 0.5) * step, rect.center().y);
        let share = (i as f32 + 0.5) / peaks.len() as f32;
        let height = (peak / loudest * (rect.height() - 24.0)).max(2.0);
        let inside = (range.start..=range.end).contains(&share);
        let color = if inside { p.accent } else { p.track };
        let bar = Rect::from_center_size(center, vec2((step * 0.66).max(1.0), height));
        painter.rect_filled(bar, 1, color);
    }
    for share in [range.start, range.end] {
        let edge = x(share).clamp(rect.left() + 1.5, rect.right() - 1.5);
        painter.vline(edge, rect.y_range(), Stroke::new(2.5, p.text));
        painter.circle_filled(Pos2::new(edge, rect.center().y), 7.0, p.text);
    }
    if let Some(progress) = progress {
        let share = range.start + (range.end - range.start) * progress;
        painter.vline(x(share), rect.y_range(), Stroke::new(1.5, p.warning));
    }
}

fn times(ui: &mut Ui, range: Range, total_ms: u32) {
    let p = palette();
    let seconds = |share: f32| format!("{:.2} s", share * total_ms as f32 / 1000.0);
    let columns = [
        (t("trim_start"), seconds(range.start)),
        (t("trim_end"), seconds(range.end)),
        (t("trim_length"), seconds(range.end - range.start)),
    ];
    ui.push_id("times", |ui| {
        ui.horizontal(|ui| {
            for (label, value) in columns {
                ui.label(RichText::new(label).size(12.5).color(p.subtle));
                ui.label(RichText::new(value).font(bold(13.0)));
                ui.add_space(14.0);
            }
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn milliseconds_round_trip() {
        assert_eq!(Range::from_ms(0, 0, 4000), Range::FULL);
        assert_eq!(Range::FULL.to_ms(4000), (0, 0));
        assert_eq!(Range::from_ms(1000, 3000, 4000).to_ms(4000), (1000, 3000));
        assert_eq!(
            Range::from_ms(5000, 0, 4000),
            Range::FULL,
            "start behind the end"
        );
        assert_eq!(Range::from_ms(0, 0, 0), Range::FULL);
    }

    #[test]
    fn handles_do_not_cross() {
        let mut range = Range {
            start: 0.2,
            end: 0.6,
        };
        assert!(range.nearest(0.3) == Handle::Start && range.nearest(0.5) == Handle::End);
        range.move_to(Handle::Start, 0.9);
        assert!(range.start < range.end);
        range.move_to(Handle::End, 0.0);
        assert!(range.start < range.end);
    }
}
