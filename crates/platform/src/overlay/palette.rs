//! Colors of the wheel and the notification.

use super::canvas::Color;

const WHITE: Color = Color::rgb(0xFF, 0xFF, 0xFF);
const BLACK: Color = Color::rgb(0, 0, 0);

#[derive(Clone, Copy)]
pub struct Palette {
    pub shadow: Color,
    pub disc: Color,
    pub slice_inner: Color,
    pub slice_outer: Color,
    pub empty_slice: Color,
    pub selected_border: Color,
    pub hub_inner: Color,
    pub hub_outer: Color,
    pub text: Color,
    pub dim_text: Color,
    pub faint_text: Color,
    /// Text on a slice filled with the accent color.
    pub on_accent: Color,
    pub accent: Color,
    pub accent_dark: Color,
    pub track: Color,
}

impl Palette {
    pub fn new(light: bool, accent: [u8; 3]) -> Self {
        let accent = Color::rgb(accent[0], accent[1], accent[2]);
        let ink = if light {
            Color::rgb(0x16, 0x19, 0x22)
        } else {
            Color::rgb(0xF3, 0xF5, 0xFA)
        };
        let accent_dark = accent.mix(BLACK, 0.22);
        let bright = |c: Color| {
            let [r, g, b] = c.rgb.map(f32::from);
            0.299 * r + 0.587 * g + 0.114 * b
        };
        // White text unless the accent is really light (yellow, white).
        let on_accent = if bright(accent) > 185.0 {
            Color::rgb(0x12, 0x14, 0x1A)
        } else {
            WHITE
        };
        let shared = Self {
            shadow: Color::rgb(0x05, 0x06, 0x0A).fade(0xA0),
            disc: Color::rgb(0x0C, 0x0E, 0x15).fade(0xD8),
            slice_inner: Color::rgb(0x20, 0x24, 0x31).fade(0xF2),
            slice_outer: Color::rgb(0x2A, 0x30, 0x40).fade(0xF4),
            empty_slice: Color::rgb(0x18, 0x1C, 0x27).fade(0xB0),
            selected_border: accent.mix(WHITE, 0.55).fade(0x90),
            hub_inner: Color::rgb(0x1C, 0x20, 0x2B).fade(0xFC),
            hub_outer: Color::rgb(0x1A, 0x1E, 0x29).fade(0xFC),
            text: ink,
            dim_text: ink.fade(0x96),
            faint_text: ink.fade(0x52),
            on_accent,
            accent,
            accent_dark,
            track: BLACK.fade(0x40),
        };
        if !light {
            return shared;
        }
        Self {
            shadow: Color::rgb(0x05, 0x06, 0x0A).fade(0x30),
            disc: Color::rgb(0xD5, 0xDA, 0xE6).fade(0xE4),
            slice_inner: WHITE.fade(0xFA),
            slice_outer: Color::rgb(0xF6, 0xF8, 0xFB).fade(0xF6),
            empty_slice: Color::rgb(0xE6, 0xEA, 0xF2).fade(0x88),
            selected_border: WHITE.fade(0x88),
            hub_inner: WHITE.fade(0xFC),
            hub_outer: Color::rgb(0xF6, 0xF8, 0xFB).fade(0xFC),
            track: BLACK.fade(0x22),
            ..shared
        }
    }
}
