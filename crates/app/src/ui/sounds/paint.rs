//! How a row looks.

use eframe::egui::{Color32, Pos2, Rect, Response, Ui, pos2, vec2};
use soundwheel_core::i18n::{t, tf};
use soundwheel_core::model::Sound;

use super::play::NAME_LEFT;
use crate::ui::theme::{CORNER, bold, palette};
use crate::ui::widgets::{badge, hover_color, line};

pub fn paint_background(ui: &Ui, row: &Response, selected: bool, progress: Option<f32>) {
    let p = palette();
    let rect = row.rect;
    let tint = |a| p.accent.gamma_multiply(a);
    let (normal, hover) = match (progress.is_some(), selected) {
        (true, _) => (tint(0.13), tint(0.18)),
        // Darker than the hotkey field, which has no outline and must stay visible.
        (_, true) => (p.hover, p.hover),
        _ => (p.hover.gamma_multiply(0.0), p.hover),
    };
    let painter = ui.painter();
    painter.rect_filled(rect, CORNER + 2, hover_color(ui, row, normal, hover));
    if let Some(progress) = progress {
        let track = rect.shrink2(vec2(10.0, 0.0));
        let width = track.width() * progress.clamp(0.0, 1.0);
        let bar = Rect::from_min_size(pos2(track.left(), rect.bottom() - 3.0), vec2(width, 2.0));
        painter.rect_filled(bar, 1, p.accent);
    }
}

pub fn paint_name(ui: &Ui, row: Rect, right: f32, sound: &Sound, problem: Option<&str>) {
    let p = palette();
    let left = row.left() + NAME_LEFT;
    let badges = badges(sound, problem);
    let color = if problem.is_some() { p.warning } else { p.text };
    let galley = line(ui, &sound.name, bold(14.0), color, right - left);
    let y = if badges.is_empty() {
        row.center().y
    } else {
        row.center().y - 9.0
    };
    ui.painter()
        .galley(pos2(left, y - galley.size().y / 2.0), galley, color);
    let clip = Rect::from_min_max(Pos2::new(left, row.top()), pos2(right, row.bottom()));
    let mut x = left;
    let painter = ui.painter_at(clip);
    for (text, color) in badges {
        x += badge(&painter, pos2(x, row.center().y + 11.0), &text, color) + 5.0;
    }
}

fn badges(sound: &Sound, problem: Option<&str>) -> Vec<(String, Color32)> {
    let p = palette();
    if let Some(problem) = problem {
        return vec![(problem.to_owned(), p.warning)];
    }
    let mut badges = Vec::new();
    let mut add = |on: bool, text: String| {
        if on {
            badges.push((text, p.secondary));
        }
    };
    add(sound.looped, t("badge_loop").to_owned());
    add(sound.hold_to_play, t("hold_badge").to_owned());
    add(sound.is_trimmed(), t("badge_trimmed").to_owned());
    let variants = sound.variants.as_ref().map_or(0, Vec::len);
    add(
        variants > 0,
        tf("badge_variants", &[("count", &(variants + 1))]),
    );
    badges
}
