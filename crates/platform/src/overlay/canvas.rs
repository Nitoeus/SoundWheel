//! Direct2D drawing into a bitmap with transparency.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;

use windows::Win32::Foundation::RECT;
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::DirectWrite::*;
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Gdi::*;
use windows::core::{HSTRING, Interface, Result, w};
use windows_numerics::{Matrix3x2, Vector2};

pub type Point = (f32, f32);

/// Straight (not premultiplied) color.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Color {
    pub rgb: [u8; 3],
    pub alpha: f32,
}

impl Color {
    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self {
            rgb: [r, g, b],
            alpha: 1.0,
        }
    }

    /// `alpha` in 0..=255.
    pub fn fade(self, alpha: u8) -> Self {
        Self {
            alpha: f32::from(alpha) / 255.0,
            ..self
        }
    }

    pub fn times(self, factor: f32) -> Self {
        Self {
            alpha: self.alpha * factor,
            ..self
        }
    }

    /// Moves towards `other`; alpha included.
    pub fn mix(self, other: Self, amount: f32) -> Self {
        let lerp = |a: f32, b: f32| a + (b - a) * amount;
        let channel = |i: usize| lerp(self.rgb[i].into(), other.rgb[i].into()).round() as u8;
        Self {
            rgb: [channel(0), channel(1), channel(2)],
            alpha: lerp(self.alpha, other.alpha),
        }
    }

    fn raw(self) -> D2D1_COLOR_F {
        let [r, g, b] = self.rgb.map(|c| f32::from(c) / 255.0);
        D2D1_COLOR_F {
            r,
            g,
            b,
            a: self.alpha,
        }
    }
}

/// How something is filled.
#[derive(Clone, Copy)]
pub enum Fill {
    Solid(Color),
    /// From the center to the edge of a circle; `(offset, color)`.
    Radial {
        center: Point,
        radius: f32,
        from: (f32, Color),
        to: (f32, Color),
    },
}

impl From<Color> for Fill {
    fn from(color: Color) -> Self {
        Self::Solid(color)
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Weight {
    Regular,
    SemiBold,
}

/// Text box centered on a point.
#[derive(Clone, Copy)]
pub struct TextStyle {
    pub size: f32,
    pub weight: Weight,
    pub color: Color,
    pub max_width: f32,
    pub max_lines: u32,
}

/// Memory bitmap that Windows can use for layered windows.
struct Surface {
    dc: HDC,
    bitmap: HBITMAP,
    previous: HGDIOBJ,
    pixels: *mut u8,
    size: (i32, i32),
}

impl Surface {
    fn new((width, height): (i32, i32)) -> Result<Self> {
        let header = BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width,
            biHeight: -height, // top-down
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        };
        let info = BITMAPINFO {
            bmiHeader: header,
            ..Default::default()
        };
        let mut pixels = std::ptr::null_mut();
        unsafe {
            let bitmap = CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut pixels, None, 0)?;
            let dc = CreateCompatibleDC(None);
            let previous = SelectObject(dc, bitmap.into());
            Ok(Self {
                dc,
                bitmap,
                previous,
                pixels: pixels.cast(),
                size: (width, height),
            })
        }
    }
}

impl Drop for Surface {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.previous);
            let _ = DeleteObject(self.bitmap.into());
            let _ = DeleteDC(self.dc);
        }
    }
}

/// Icon text, edge length in pixels, color.
type IconKey = (String, u32, [u8; 3]);
/// Icons are kept in sizes of this step and scaled down a little.
const ICON_STEP: f32 = 16.0;
const MAX_ICONS: usize = 400;

/// Draws in logical units; `scale` converts them to pixels.
pub struct Canvas {
    d2d: ID2D1Factory,
    text: IDWriteFactory,
    target: ID2D1RenderTarget,
    dc_target: ID2D1DCRenderTarget,
    round: ID2D1StrokeStyle,
    surface: Option<Surface>,
    /// Pixels per logical unit of the current picture.
    scale: Cell<f32>,
    icons: RefCell<HashMap<IconKey, ID2D1Bitmap>>,
}

impl Canvas {
    pub fn new() -> Result<Self> {
        unsafe {
            let d2d: ID2D1Factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let text: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
            // Drawn by the CPU: a game that keeps the GPU busy cannot slow the wheel down.
            let properties = D2D1_RENDER_TARGET_PROPERTIES {
                r#type: D2D1_RENDER_TARGET_TYPE_SOFTWARE,
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                },
                dpiX: 96.0,
                dpiY: 96.0,
                ..Default::default()
            };
            let dc_target = d2d.CreateDCRenderTarget(&properties)?;
            let round = d2d.CreateStrokeStyle(
                &D2D1_STROKE_STYLE_PROPERTIES {
                    startCap: D2D1_CAP_STYLE_ROUND,
                    endCap: D2D1_CAP_STYLE_ROUND,
                    ..Default::default()
                },
                None,
            )?;
            let target = dc_target.cast()?;
            let (scale, icons) = (Cell::new(1.0), RefCell::default());
            Ok(Self {
                d2d,
                text,
                target,
                dc_target,
                round,
                surface: None,
                scale,
                icons,
            })
        }
    }

    /// Draws a picture of `size` pixels. `transform` maps logical units to pixels.
    pub fn draw(
        &mut self,
        size: (i32, i32),
        transform: Matrix3x2,
        paint: impl FnOnce(&Self) -> Result<()>,
    ) -> Result<()> {
        self.scale.set(transform.m11.hypot(transform.m12));
        if self.surface.as_ref().is_none_or(|s| s.size != size) {
            self.surface = None;
            let surface = Surface::new(size)?;
            let area = RECT {
                left: 0,
                top: 0,
                right: size.0,
                bottom: size.1,
            };
            unsafe { self.dc_target.BindDC(surface.dc, &area)? };
            self.surface = Some(surface);
        }
        unsafe {
            self.target.BeginDraw();
            self.target
                .SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            self.target.Clear(Some(&D2D1_COLOR_F::default()));
            self.target.SetTransform(&transform);
            let painted = paint(self);
            self.target.EndDraw(None, None)?;
            painted
        }
    }

    /// Device context and pixel size of the last picture.
    pub fn bitmap(&self) -> Option<(HDC, (i32, i32))> {
        self.surface.as_ref().map(|s| (s.dc, s.size))
    }

    /// The last picture as straight RGBA.
    pub fn to_rgba(&self) -> Vec<u8> {
        let Some(s) = &self.surface else {
            return Vec::new();
        };
        let bytes = s.size.0 as usize * s.size.1 as usize * 4;
        unsafe {
            let _ = GdiFlush();
        }
        let pixels = unsafe { std::slice::from_raw_parts(s.pixels, bytes) };
        let straight = |c: u8, a: u8| {
            if a == 0 {
                0
            } else {
                (u32::from(c) * 255 / u32::from(a)).min(255) as u8
            }
        };
        pixels
            .as_chunks::<4>()
            .0
            .iter()
            .flat_map(|p| {
                [
                    straight(p[2], p[3]),
                    straight(p[1], p[3]),
                    straight(p[0], p[3]),
                    p[3],
                ]
            })
            .collect()
    }

    fn brush(&self, fill: Fill) -> Result<ID2D1Brush> {
        unsafe {
            match fill {
                Fill::Solid(color) => self
                    .target
                    .CreateSolidColorBrush(&color.raw(), None)?
                    .cast(),
                Fill::Radial {
                    center,
                    radius,
                    from,
                    to,
                } => {
                    let stop = |(position, color): (f32, Color)| D2D1_GRADIENT_STOP {
                        position,
                        color: color.raw(),
                    };
                    let stops = self.target.CreateGradientStopCollection(
                        &[stop(from), stop(to)],
                        D2D1_GAMMA_2_2,
                        D2D1_EXTEND_MODE_CLAMP,
                    )?;
                    let properties = D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES {
                        center: vector(center),
                        radiusX: radius,
                        radiusY: radius,
                        ..Default::default()
                    };
                    self.target
                        .CreateRadialGradientBrush(&properties, None, &stops)?
                        .cast()
                }
            }
        }
    }

    pub fn circle(&self, center: Point, radius: f32, fill: impl Into<Fill>) -> Result<()> {
        let brush = self.brush(fill.into())?;
        unsafe { self.target.FillEllipse(&ellipse(center, radius), &brush) };
        Ok(())
    }

    /// Rounded rectangle.
    pub fn panel(
        &self,
        (x, y, w, h): (f32, f32, f32, f32),
        corner: f32,
        fill: impl Into<Fill>,
    ) -> Result<()> {
        let rect = D2D_RECT_F {
            left: x,
            top: y,
            right: x + w,
            bottom: y + h,
        };
        let rounded = D2D1_ROUNDED_RECT {
            rect,
            radiusX: corner,
            radiusY: corner,
        };
        let brush = self.brush(fill.into())?;
        unsafe { self.target.FillRoundedRectangle(&rounded, &brush) };
        Ok(())
    }

    fn path(
        &self,
        start: Point,
        fill: bool,
        build: impl FnOnce(&PathBuilder),
    ) -> Result<ID2D1PathGeometry> {
        unsafe {
            let geometry = self.d2d.CreatePathGeometry()?;
            let sink = geometry.Open()?;
            let (begin, end) = if fill {
                (D2D1_FIGURE_BEGIN_FILLED, D2D1_FIGURE_END_CLOSED)
            } else {
                (D2D1_FIGURE_BEGIN_HOLLOW, D2D1_FIGURE_END_OPEN)
            };
            sink.BeginFigure(vector(start), begin);
            let builder = PathBuilder(sink);
            build(&builder);
            builder.0.EndFigure(end);
            builder.0.Close()?;
            Ok(geometry)
        }
    }

    pub fn shape(
        &self,
        start: Point,
        fill: impl Into<Fill>,
        border: Option<(Color, f32)>,
        build: impl FnOnce(&PathBuilder),
    ) -> Result<()> {
        let geometry = self.path(start, true, build)?;
        let brush = self.brush(fill.into())?;
        unsafe { self.target.FillGeometry(&geometry, &brush, None) };
        if let Some((color, width)) = border {
            let brush = self.brush(color.into())?;
            unsafe { self.target.DrawGeometry(&geometry, &brush, width, None) };
        }
        Ok(())
    }

    /// Part of a circle, clockwise from the top.
    pub fn arc(
        &self,
        center: Point,
        radius: f32,
        from: f32,
        sweep: f32,
        width: f32,
        color: Color,
    ) -> Result<()> {
        use soundwheel_core::geometry::point_on_circle;
        let sweep = sweep.min(std::f32::consts::TAU - 0.001);
        if sweep <= 0.001 {
            return Ok(());
        }
        let end = point_on_circle(center, radius, from + sweep);
        let geometry = self.path(point_on_circle(center, radius, from), false, |p| {
            p.arc(end, radius, sweep > std::f32::consts::PI, true);
        })?;
        let brush = self.brush(color.into())?;
        unsafe {
            self.target
                .DrawGeometry(&geometry, &brush, width, &self.round)
        };
        Ok(())
    }

    fn layout(
        &self,
        text: &str,
        style: &TextStyle,
        center: bool,
    ) -> Result<(IDWriteTextLayout, DWRITE_TEXT_METRICS)> {
        let weight = match style.weight {
            Weight::Regular => DWRITE_FONT_WEIGHT_NORMAL,
            Weight::SemiBold => DWRITE_FONT_WEIGHT_SEMI_BOLD,
        };
        let utf16: Vec<u16> = HSTRING::from(text).to_vec();
        unsafe {
            let format = self.text.CreateTextFormat(
                w!("Segoe UI"),
                None,
                weight,
                DWRITE_FONT_STYLE_NORMAL,
                DWRITE_FONT_STRETCH_NORMAL,
                style.size,
                w!(""),
            )?;
            if center {
                format.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER)?;
            }
            if style.max_lines == 1 {
                format.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
            }
            let trimming = DWRITE_TRIMMING {
                granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER,
                ..Default::default()
            };
            let sign = self.text.CreateEllipsisTrimmingSign(&format)?;
            format.SetTrimming(&trimming, &sign)?;
            let height = style.size * 1.4 * style.max_lines as f32;
            let layout = self
                .text
                .CreateTextLayout(&utf16, &format, style.max_width, height)?;
            let mut metrics = DWRITE_TEXT_METRICS::default();
            layout.GetMetrics(&mut metrics)?;
            Ok((layout, metrics))
        }
    }

    /// Width and height of the text.
    pub fn measure(&self, text: &str, style: &TextStyle) -> Result<(f32, f32)> {
        let (_, m) = self.layout(text, style, false)?;
        Ok((
            m.widthIncludingTrailingWhitespace.min(style.max_width),
            m.height,
        ))
    }

    /// Draws text with its middle at `center`; emojis are colored.
    pub fn text(&self, text: &str, center: Point, style: &TextStyle) -> Result<()> {
        let (layout, m) = self.layout(text, style, true)?;
        let height = m.height.min(m.layoutHeight);
        let origin = (center.0 - style.max_width / 2.0, center.1 - height / 2.0);
        self.draw_layout(&self.target, &layout, origin, style.color)
    }

    fn draw_layout(
        &self,
        target: &ID2D1RenderTarget,
        layout: &IDWriteTextLayout,
        origin: Point,
        color: Color,
    ) -> Result<()> {
        unsafe {
            let brush = target.CreateSolidColorBrush(&color.raw(), None)?;
            let options = D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT;
            target.DrawTextLayout(vector(origin), layout, &brush, options);
        }
        Ok(())
    }

    /// Draws an emoji. Color glyphs are slow to draw, so they are kept as bitmaps.
    pub fn icon(&self, emoji: &str, center: Point, size: f32, color: Color) -> Result<()> {
        let box_size = size * 1.5; // room for glyphs larger than the font size
        let pixels = ((box_size * self.scale.get() / ICON_STEP).ceil() * ICON_STEP).max(ICON_STEP);
        let key = (emoji.to_owned(), pixels as u32, color.rgb);
        let cached = self.icons.borrow().get(&key).cloned();
        let bitmap = match cached {
            Some(bitmap) => bitmap,
            None => {
                let bitmap = self.render_icon(emoji, pixels, color)?;
                let mut icons = self.icons.borrow_mut();
                if icons.len() >= MAX_ICONS {
                    icons.clear();
                }
                icons.entry(key).or_insert(bitmap).clone()
            }
        };
        let half = box_size / 2.0;
        let area = D2D_RECT_F {
            left: center.0 - half,
            top: center.1 - half,
            right: center.0 + half,
            bottom: center.1 + half,
        };
        let mode = D2D1_BITMAP_INTERPOLATION_MODE_LINEAR;
        unsafe {
            self.target
                .DrawBitmap(&bitmap, Some(&area), color.alpha, mode, None)
        };
        Ok(())
    }

    fn render_icon(&self, emoji: &str, pixels: f32, color: Color) -> Result<ID2D1Bitmap> {
        let style = TextStyle {
            size: pixels / 1.5,
            weight: Weight::Regular,
            color: Color {
                alpha: 1.0,
                ..color
            },
            max_width: pixels * 2.0,
            max_lines: 1,
        };
        let (layout, m) = self.layout(emoji, &style, true)?;
        let origin = ((pixels - style.max_width) / 2.0, (pixels - m.height) / 2.0);
        unsafe {
            let size = D2D_SIZE_F {
                width: pixels,
                height: pixels,
            };
            let target = self.target.CreateCompatibleRenderTarget(
                Some(&size),
                None,
                None,
                D2D1_COMPATIBLE_RENDER_TARGET_OPTIONS_NONE,
            )?;
            target.SetTransform(&Matrix3x2::identity());
            target.BeginDraw();
            target.Clear(Some(&D2D1_COLOR_F::default()));
            self.draw_layout(&target, &layout, origin, style.color)?;
            target.EndDraw(None, None)?;
            target.GetBitmap()
        }
    }
}

pub struct PathBuilder(ID2D1GeometrySink);

impl PathBuilder {
    pub fn line(&self, to: Point) {
        unsafe { self.0.AddLine(vector(to)) };
    }

    pub fn arc(&self, to: Point, radius: f32, large: bool, clockwise: bool) {
        let segment = D2D1_ARC_SEGMENT {
            point: vector(to),
            size: D2D_SIZE_F {
                width: radius,
                height: radius,
            },
            rotationAngle: 0.0,
            sweepDirection: if clockwise {
                D2D1_SWEEP_DIRECTION_CLOCKWISE
            } else {
                D2D1_SWEEP_DIRECTION_COUNTER_CLOCKWISE
            },
            arcSize: if large {
                D2D1_ARC_SIZE_LARGE
            } else {
                D2D1_ARC_SIZE_SMALL
            },
        };
        unsafe { self.0.AddArc(&segment) };
    }

    pub fn curve(&self, control: Point, to: Point) {
        let segment = D2D1_QUADRATIC_BEZIER_SEGMENT {
            point1: vector(control),
            point2: vector(to),
        };
        unsafe { self.0.AddQuadraticBezier(&segment) };
    }
}

fn vector((x, y): Point) -> Vector2 {
    Vector2 { x, y }
}

fn ellipse(center: Point, radius: f32) -> D2D1_ELLIPSE {
    D2D1_ELLIPSE {
        point: vector(center),
        radiusX: radius,
        radiusY: radius,
    }
}
