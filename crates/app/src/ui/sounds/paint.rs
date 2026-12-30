//! How a row looks.

use eframe::egui::{Color32, Rect, Response, Ui, pos2, vec2};
use soundwheel_audio::{Length, NowPlaying};
use soundwheel_core::i18n::{t, tf};
use soundwheel_core::model::Sound;

use super::play::NAME_LEFT;
use super::played_length;
use crate::ui::theme::{CORNER, bold, font, palette};
use crate::ui::widgets::{format_duration, hover_color, line};

/// Distance of the name and of the line below it from the middle of the row.
const NAME_OFFSET: f32 = -9.0;
const DETAILS_OFFSET: f32 = 10.0;

pub fn paint_background(ui: &Ui, row: &Response, selected: bool, playing: Option<&NowPlaying>) {
    let p = palette();
    let rect = row.rect;
    let tint = |a| p.accent.gamma_multiply(a);
    let (normal, hover) = match (playing.is_some(), selected) {
        (true, _) => (tint(0.13), tint(0.18)),
        (_, true) => (p.surface, p.surface),
        _ => (p.surface.gamma_multiply(0.0), p.surface),
    };
    let painter = ui.painter();
    painter.rect_filled(rect, CORNER + 3, hover_color(ui, row, normal, hover));
    if selected {
        let mark = Rect::from_center_size(
            pos2(rect.left() + 1.5, rect.center().y),
            vec2(3.0, rect.height() * 0.45),
        );
        painter.rect_filled(mark, 2, p.accent);
    }
    if let Some(playing) = playing {
        let track = rect.shrink2(vec2(12.0, 0.0));
        let width = track.width() * playing.progress.clamp(0.0, 1.0);
        let bar = Rect::from_min_size(pos2(track.left(), rect.bottom() - 3.0), vec2(width, 2.0));
        painter.rect_filled(bar, 1, p.accent);
    }
}

/// The name, and below it what else there is to know.
pub fn paint_name(ui: &Ui, row: Rect, right: f32, sound: &Sound, details: (String, Color32)) {
    let p = palette();
    let left = row.left() + NAME_LEFT;
    let paint = |offset: f32, text: &str, text_font, color| {
        let galley = line(ui, text, text_font, color, right - left);
        let top = row.center().y + offset - galley.size().y / 2.0;
        ui.painter().galley(pos2(left, top), galley, color);
    };
    paint(NAME_OFFSET, &sound.name, bold(14.5), p.text);
    let (text, color) = details;
    paint(DETAILS_OFFSET, &text, font(12.0), color);
}

/// Length and special behavior of a sound, or why it cannot be played.
pub fn details(
    sound: &Sound,
    length: Option<Length>,
    problem: Option<&str>,
    playing: Option<&NowPlaying>,
) -> (String, Color32) {
    let p = palette();
    if let Some(problem) = problem {
        return (problem.to_owned(), p.warning);
    }
    let mut parts = Vec::new();
    match (playing, length) {
        (Some(playing), _) => {
            let elapsed = (playing.progress * playing.duration_ms as f32) as u32;
            parts.push(format!(
                "{} / {}",
                format_duration(elapsed),
                format_duration(playing.duration_ms)
            ));
        }
        (None, Some(Length::Ms(ms))) => parts.push(format_duration(played_length(sound, ms))),
        (None, _) => parts.push("…".to_owned()),
    }
    let mut add = |on: bool, text: &str| {
        if on {
            parts.push(text.to_owned());
        }
    };
    add(sound.looped, t("badge_loop"));
    add(sound.hold_to_play, t("hold_badge"));
    add(sound.is_trimmed(), t("badge_trimmed"));
    let variants = sound.variants.as_ref().map_or(0, Vec::len);
    add(
        variants > 0,
        &tf("badge_variants", &[("count", &(variants + 1))]),
    );
    let color = match playing {
        Some(_) if p.light => p.secondary, // the accent color is too pale for small text
        Some(_) => p.accent,
        None => p.subtle,
    };
    (parts.join("  ·  "), color)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn details_tell_the_length_or_the_problem() {
        let sound = Sound {
            looped: true,
            ..Default::default()
        };
        let text = |length, problem| details(&sound, length, problem, None).0;
        let shown = text(Some(Length::Ms(1800)), None);
        assert!(shown.starts_with("1.8 s  ·  "), "{shown}");
        assert!(text(None, None).starts_with('…'));
        assert_eq!(text(Some(Length::Missing), Some("gone")), "gone");
    }
}
