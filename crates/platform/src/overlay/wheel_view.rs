//! Draws the wheel. All sizes are logical units; the origin is the wheel's center.

use std::f32::consts::{PI, TAU};

use soundwheel_core::geometry::{point_on_circle, slice_angle};
use soundwheel_core::wheel::WheelPage;
use windows::core::Result;

use super::canvas::{Canvas, Fill, Point, TextStyle, Weight};
use super::palette::Palette;

const CENTER: Point = (0.0, 0.0);
const HUB_RATIO: f32 = 0.35;
/// Space between two slices.
const GAP: f32 = 5.0;
const CORNER: f32 = 11.0;
/// The selected slice grows outwards by this much.
const LIFT: f32 = 6.0;
const RIM: f32 = 9.0;

/// Everything visible on the wheel at one moment.
pub struct WheelFrame<'a> {
    pub page: &'a WheelPage,
    pub page_index: usize,
    pub page_count: usize,
    /// Wheel diameter.
    pub size: f32,
    pub selected: Option<usize>,
    /// Highlight strength of each slice, 0..=1.
    pub highlight: &'a [f32],
    /// Progress of the sound in each slice, if it plays.
    pub progress: &'a [Option<f32>],
    pub pointer: Point,
    pub cancel_text: &'a str,
    pub palette: Palette,
}

pub fn draw(c: &Canvas, f: &WheelFrame) -> Result<()> {
    let outer = f.size / 2.0 - RIM;
    let hub = outer * HUB_RATIO;
    let p = &f.palette;

    let shadow_radius = f.size / 2.0 + 22.0;
    let shadow = Fill::Radial {
        center: CENTER,
        radius: shadow_radius,
        from: (0.80, p.shadow),
        to: (1.0, p.shadow.times(0.0)),
    };
    c.circle(CENTER, shadow_radius, shadow)?;
    c.circle(CENTER, outer + 5.0, p.disc)?;

    let count = f.page.slices.len();
    // The selected slice last, so its border lies above its neighbors.
    let order = (0..count)
        .filter(|i| Some(*i) != f.selected)
        .chain(f.selected);
    for i in order.filter(|i| *i < count) {
        draw_slice(c, f, i, hub, outer)?;
    }
    draw_hub(c, f, hub)
}

fn draw_slice(c: &Canvas, f: &WheelFrame, i: usize, hub: f32, outer: f32) -> Result<()> {
    let p = &f.palette;
    let count = f.page.slices.len();
    let angle = slice_angle(count);
    let middle = angle * i as f32;
    let strength = f.highlight.get(i).copied().unwrap_or(0.0);
    let inner = hub + 9.0;
    let outer = outer - LIFT + LIFT * strength;
    let bounds = SliceBounds {
        inner,
        outer,
        from: middle - angle / 2.0,
        to: middle + angle / 2.0,
    };

    let Some(slice) = &f.page.slices[i] else {
        let fill = p.empty_slice.mix(p.slice_inner, strength);
        return slice_shape(c, &bounds, fill.into(), None);
    };
    let fill = Fill::Radial {
        center: CENTER,
        radius: outer,
        from: (inner / outer, p.slice_inner.mix(p.accent_dark, strength)),
        to: (1.0, p.slice_outer.mix(p.accent, strength)),
    };
    // Only the selected slice has an outline.
    let border = (strength > 0.0).then(|| (p.selected_border.times(strength), 1.35));
    slice_shape(c, &bounds, fill, border)?;

    draw_slice_content(
        c,
        f,
        i,
        slice.icon.as_deref(),
        &slice.name,
        &bounds,
        strength,
    )?;
    if let Some(progress) = f.progress.get(i).copied().flatten() {
        let radius = outer + 4.0;
        let margin = 0.05;
        let sweep = angle - margin * 2.0;
        c.arc(CENTER, radius, bounds.from + margin, sweep, 3.5, p.track)?;
        c.arc(
            CENTER,
            radius,
            bounds.from + margin,
            sweep * progress.clamp(0.02, 1.0),
            3.5,
            p.accent,
        )?;
    }
    Ok(())
}

fn draw_slice_content(
    c: &Canvas,
    f: &WheelFrame,
    i: usize,
    icon: Option<&str>,
    name: &str,
    bounds: &SliceBounds,
    strength: f32,
) -> Result<()> {
    let p = &f.palette;
    let count = f.page.slices.len();
    let angle = slice_angle(count);
    let radius = (bounds.inner + bounds.outer) / 2.0 + 3.0;
    let center = point_on_circle(CENTER, radius, angle * i as f32);
    let zoom = f.size / 520.0;
    // Room for the text: the chord of the slice, limited by its depth.
    let chord = 2.0 * radius * (angle.min(PI * 0.6) / 2.0).sin();
    let width = (chord - 16.0).clamp(30.0, (bounds.outer - bounds.inner) * 1.15);
    let density = if count >= 10 {
        0.86
    } else if count >= 8 {
        0.93
    } else {
        1.0
    };
    let label = TextStyle {
        size: (12.6 * density * zoom).clamp(9.0, 15.0),
        weight: Weight::SemiBold,
        color: p.text.mix(p.on_accent, strength),
        max_width: width,
        max_lines: 2,
    };
    let icon_size = (27.0 * density * zoom * (1.0 + 0.10 * strength)).clamp(15.0, 38.0);
    let label_height = c.measure(name, &label)?.1.min(label.size * 2.8);
    let total = icon_size * 1.3 + label_height;
    let top = center.1 - total / 2.0;
    c.icon(
        icon.unwrap_or("🎵"),
        (center.0, top + icon_size * 0.62),
        icon_size,
        p.text,
    )?;
    c.text(
        name,
        (center.0, top + icon_size * 1.3 + label_height / 2.0),
        &label,
    )
}

fn draw_hub(c: &Canvas, f: &WheelFrame, hub: f32) -> Result<()> {
    let p = &f.palette;
    let fill = Fill::Radial {
        center: CENTER,
        radius: hub,
        from: (0.0, p.hub_inner),
        to: (1.0, p.hub_outer),
    };
    c.circle(CENTER, hub, fill)?;

    if f.selected.is_some() || f.pointer != CENTER {
        let angle = f.pointer.0.atan2(-f.pointer.1);
        let reach = (f.pointer.0.hypot(f.pointer.1) / 60.0).min(1.0);
        let sweep = slice_angle(f.page.slices.len()).min(TAU / 6.0) * 0.8;
        c.arc(
            CENTER,
            hub,
            angle - sweep / 2.0,
            sweep,
            3.5,
            p.accent.times(0.25 + 0.75 * reach),
        )?;
    }

    let zoom = hub / 90.0;
    let slice = f
        .selected
        .and_then(|i| f.page.slices.get(i))
        .and_then(Option::as_ref);
    let title = TextStyle {
        size: (15.5 * zoom).clamp(10.0, 19.0),
        weight: Weight::SemiBold,
        color: p.text,
        max_width: hub * 1.5,
        max_lines: 2,
    };
    let small = TextStyle {
        size: (11.5 * zoom).clamp(9.0, 13.5),
        weight: Weight::Regular,
        color: p.dim_text,
        max_lines: 1,
        ..title
    };
    let icon = |emoji: &Option<String>, y: f32| {
        c.icon(
            emoji.as_deref().unwrap_or("🎵"),
            (0.0, y * zoom),
            34.0 * zoom,
            p.text,
        )
    };
    if let Some(slice) = slice {
        icon(&slice.icon, -22.0)?;
        c.text(&slice.name, (0.0, 20.0 * zoom), &title)?;
    } else {
        icon(&f.page.icon, -26.0)?;
        c.text(
            &f.page.title,
            (0.0, 10.0 * zoom),
            &TextStyle {
                max_lines: 1,
                ..title
            },
        )?;
        c.text(f.cancel_text, (0.0, 31.0 * zoom), &small)?;
    }
    draw_dots(c, f, 56.0 * zoom)
}

/// One dot per page below the hub text; the current one is a pill.
fn draw_dots(c: &Canvas, f: &WheelFrame, y: f32) -> Result<()> {
    if f.page_count < 2 {
        return Ok(());
    }
    const DOT: f32 = 4.5;
    const PILL: f32 = 14.0;
    const SPACE: f32 = 4.0;
    // Too many dots do not fit: show a window around the current page.
    let shown = f.page_count.min(9);
    let first = f
        .page_index
        .saturating_sub(shown / 2)
        .min(f.page_count - shown);
    let width = PILL + (shown - 1) as f32 * (DOT + SPACE);
    let mut x = -width / 2.0;
    for page in first..first + shown {
        let current = page == f.page_index;
        let w = if current { PILL } else { DOT };
        let color = if current {
            f.palette.accent
        } else {
            f.palette.faint_text
        };
        c.panel((x, y, w, DOT), DOT / 2.0, color)?;
        x += w + SPACE;
    }
    Ok(())
}

struct SliceBounds {
    inner: f32,
    outer: f32,
    from: f32,
    to: f32,
}

/// A ring segment with rounded corners and parallel gaps to its neighbors.
fn slice_shape(
    c: &Canvas,
    b: &SliceBounds,
    fill: Fill,
    border: Option<(super::canvas::Color, f32)>,
) -> Result<()> {
    let at = |radius, angle| point_on_circle(CENTER, radius, angle);
    let pad = |radius: f32| GAP / 2.0 / radius;
    let (o0, o1) = (b.from + pad(b.outer), b.to - pad(b.outer));
    let (i0, i1) = (b.from + pad(b.inner), b.to - pad(b.inner));
    let depth = b.outer - b.inner;
    let outer_corner = CORNER.min(depth * 0.36).min((o1 - o0) * b.outer * 0.32);
    let inner_corner = (CORNER * 0.72)
        .min(depth * 0.36)
        .min((i1 - i0) * b.inner * 0.32);
    let (da, di) = (outer_corner / b.outer, inner_corner / b.inner);

    // Corner points and points on the straight sides next to them.
    let (start_out, end_out) = (at(b.outer, o0), at(b.outer, o1));
    let (start_in, end_in) = (at(b.inner, i0), at(b.inner, i1));
    let along = |a: Point, b: Point, distance: f32| {
        let length = (b.0 - a.0).hypot(b.1 - a.1).max(1e-3);
        (
            a.0 + (b.0 - a.0) / length * distance,
            a.1 + (b.1 - a.1) / length * distance,
        )
    };
    c.shape(at(b.outer, o0 + da), fill, border, |p| {
        p.arc(at(b.outer, o1 - da), b.outer, o1 - o0 - 2.0 * da > PI, true);
        p.curve(end_out, along(end_out, end_in, outer_corner));
        p.line(along(end_in, end_out, inner_corner));
        p.curve(end_in, at(b.inner, i1 - di));
        p.arc(
            at(b.inner, i0 + di),
            b.inner,
            i1 - i0 - 2.0 * di > PI,
            false,
        );
        p.curve(start_in, along(start_in, start_out, inner_corner));
        p.line(along(start_out, start_in, outer_corner));
        p.curve(start_out, at(b.outer, o0 + da));
    })
}
