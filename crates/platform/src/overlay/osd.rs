//! The small notification in the bottom right corner.

use std::time::{Duration, Instant};

use windows::core::Result;
use windows_numerics::Matrix3x2;

use super::canvas::{Canvas, TextStyle, Weight};
use super::palette::Palette;
use super::wheel::{ease_out, ratio};
use super::window::OverlayWindow;
use crate::screen::{cursor, monitor_at};

const FADE_IN: Duration = Duration::from_millis(120);
const VISIBLE: Duration = Duration::from_millis(1800);
const FADE_OUT: Duration = Duration::from_millis(220);
const HEIGHT: f32 = 44.0;
/// Space around the panel, for the shadow and the distance to the screen edge.
const MARGIN: f32 = 14.0;
const ICON: f32 = 20.0;
const MAX_TEXT: f32 = 320.0;

#[derive(Clone, Debug)]
pub struct OsdRequest {
    pub icon: Option<String>,
    pub text: String,
    pub light: bool,
    pub accent: [u8; 3],
}

pub(super) struct Osd {
    window: OverlayWindow,
    canvas: Canvas,
    shown: Option<Instant>,
    position: (i32, i32),
}

impl Osd {
    pub fn new(window: OverlayWindow) -> Result<Self> {
        Ok(Self {
            window,
            canvas: Canvas::new()?,
            shown: None,
            position: (0, 0),
        })
    }

    pub fn show(&mut self, request: &OsdRequest) -> Result<()> {
        let palette = Palette::new(request.light, request.accent);
        let text = TextStyle {
            size: 14.0,
            weight: Weight::SemiBold,
            color: palette.text,
            max_width: MAX_TEXT,
            max_lines: 1,
        };
        let text_width = self.canvas.measure(&request.text, &text)?.0.ceil() + 1.0;
        let icon_width = if request.icon.is_some() {
            ICON + 12.0
        } else {
            0.0
        };
        let width = 16.0 + icon_width + text_width + 14.0 + 7.0 + 16.0;

        let monitor = monitor_at(cursor());
        let scale = monitor.scale;
        let px = |v: f32| (v * scale).round() as i32;
        let size = (px(width + 2.0 * MARGIN), px(HEIGHT + 2.0 * MARGIN));
        self.position = (monitor.work.right - size.0, monitor.work.bottom - size.1);
        self.canvas
            .draw(size, Matrix3x2::scale(scale, scale), |c| {
                for (grow, alpha) in [(5.0, 0.10), (3.0, 0.16), (1.0, 0.24)] {
                    let rect = (
                        MARGIN - grow,
                        MARGIN - grow + 2.0,
                        width + 2.0 * grow,
                        HEIGHT + 2.0 * grow,
                    );
                    c.panel(rect, 12.0 + grow, palette.shadow.times(alpha))?;
                }
                c.panel((MARGIN, MARGIN, width, HEIGHT), 12.0, palette.slice_inner)?;
                let middle = MARGIN + HEIGHT / 2.0;
                let mut x = MARGIN + 16.0;
                if let Some(icon) = &request.icon {
                    let style = TextStyle {
                        size: ICON,
                        weight: Weight::Regular,
                        max_width: ICON * 3.0,
                        ..text
                    };
                    c.text(icon, (x + ICON * 0.6, middle), &style)?;
                    x += icon_width;
                }
                let label = TextStyle {
                    max_width: text_width,
                    ..text
                };
                c.text(&request.text, (x + text_width / 2.0, middle), &label)?;
                c.circle((x + text_width + 14.0 + 3.5, middle), 3.5, palette.accent)
            })?;
        // A notification that replaces a visible one does not fade in again.
        let now = Instant::now();
        let visible = self.shown.is_some_and(|t| now.duration_since(t) < VISIBLE);
        self.shown = Some(if visible { now - FADE_IN } else { now });
        self.frame().map(|_| ())
    }

    /// Returns the time until the next frame is needed.
    pub fn frame(&mut self) -> Result<Option<Duration>> {
        let Some(shown) = self.shown else {
            return Ok(None);
        };
        let now = Instant::now();
        let age = now.duration_since(shown);
        if age >= VISIBLE + FADE_OUT {
            self.shown = None;
            self.window.hide();
            return Ok(None);
        }
        let opacity = if age < VISIBLE {
            ease_out(ratio(now, shown, FADE_IN))
        } else {
            1.0 - ratio(now, shown + VISIBLE, FADE_OUT).powi(3)
        };
        self.window.present(&self.canvas, self.position, opacity)?;
        let resting = age >= FADE_IN && age < VISIBLE;
        Ok(Some(if resting {
            VISIBLE - age
        } else {
            Duration::ZERO
        }))
    }
}
