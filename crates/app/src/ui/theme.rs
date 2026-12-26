//! Colors, fonts and icons of the window.

use std::cell::Cell;
use std::sync::Arc;

use eframe::egui::epaint::text::{
    FontPriority, GlyphBitmap, GlyphRasterizer, GlyphRasterizerRequest, RasterizedGlyph,
    has_emoji_presentation,
};
use eframe::egui::{
    self, Color32, ColorImage, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Shadow,
    Stroke, TextStyle, Theme, Vec2, vec2,
};
use soundwheel_platform::overlay::EmojiRasterizer;

pub const CORNER: u8 = 9;
pub const CARD_CORNER: u8 = 14;
/// Seconds a hover color needs to appear.
pub const HOVER_TIME: f32 = 0.12;

/// Code points of the Windows icon font.
pub mod icons {
    pub const ADD: &str = "\u{E710}";
    pub const BACK: &str = "\u{E72B}";
    pub const BELL: &str = "\u{EA8F}";
    pub const CHECK: &str = "\u{E73E}";
    pub const CLOSE: &str = "\u{E8BB}";
    pub const CUT: &str = "\u{E8C6}";
    pub const DOWN: &str = "\u{E70D}";
    pub const DOWNLOAD: &str = "\u{E896}";
    pub const EDIT: &str = "\u{E70F}";
    pub const EMOJI: &str = "\u{E76E}";
    pub const EXPORT: &str = "\u{EDE1}";
    pub const FOLDER: &str = "\u{E8B7}";
    pub const IMPORT: &str = "\u{E8B5}";
    pub const INFO: &str = "\u{E946}";
    pub const KEYBOARD: &str = "\u{E765}";
    pub const LAYERS: &str = "\u{E81E}";
    pub const LINK: &str = "\u{E71B}";
    pub const MICROPHONE: &str = "\u{E720}";
    pub const MORE: &str = "\u{E712}";
    pub const PLAY: &str = "\u{E768}";
    pub const RECORD: &str = "\u{E7C8}";
    pub const REFRESH: &str = "\u{E72C}";
    pub const REMOVE: &str = "\u{E74D}";
    pub const SEARCH: &str = "\u{E721}";
    pub const SETTINGS: &str = "\u{E713}";
    pub const SHUFFLE: &str = "\u{E8B1}";
    pub const STOP: &str = "\u{E71A}";
    pub const UP: &str = "\u{E70E}";
    pub const VOLUME: &str = "\u{E767}";
    pub const WAVE: &str = "\u{E9E9}";
}

#[derive(Clone, Copy, PartialEq)]
pub struct Palette {
    pub light: bool,
    pub window: Color32,
    pub sidebar: Color32,
    pub surface: Color32,
    /// Controls on a surface.
    pub surface2: Color32,
    /// Menus, dialogs and tips, which lie above everything else.
    pub raised: Color32,
    pub hover: Color32,
    pub pressed: Color32,
    /// Thin line between two rows; never around something.
    pub divider: Color32,
    /// Empty part of sliders, switches and progress bars.
    pub track: Color32,
    pub text: Color32,
    pub secondary: Color32,
    pub subtle: Color32,
    pub danger: Color32,
    pub warning: Color32,
    pub accent: Color32,
    /// Text on the accent color.
    pub on_accent: Color32,
}

const fn hex(value: u32) -> Color32 {
    Color32::from_rgb((value >> 16) as u8, (value >> 8) as u8, value as u8)
}

impl Palette {
    pub fn new(light: bool, [r, g, b]: [u8; 3]) -> Self {
        let accent = Color32::from_rgb(r, g, b);
        let brightness = 0.299 * f32::from(r) + 0.587 * f32::from(g) + 0.114 * f32::from(b);
        let on_accent = if brightness > 150.0 {
            hex(0x0B120E)
        } else {
            Color32::WHITE
        };
        let dark = Self {
            light,
            window: hex(0x0E0F14),
            sidebar: hex(0x0B0C10),
            surface: hex(0x181A23),
            surface2: hex(0x272A37),
            raised: hex(0x1E202B),
            hover: hex(0x20222D),
            pressed: hex(0x303341),
            divider: hex(0x262834),
            track: hex(0x3D3F4E),
            text: hex(0xEDEDF3),
            secondary: hex(0xA6A7B8),
            subtle: hex(0x82849A),
            danger: hex(0xF2555A),
            warning: hex(0xF5B841),
            accent,
            on_accent,
        };
        if !light {
            return dark;
        }
        Self {
            window: hex(0xF0F1F6),
            sidebar: hex(0xE6E8EF),
            surface: hex(0xFFFFFF),
            surface2: hex(0xE2E5ED),
            raised: hex(0xFFFFFF),
            hover: hex(0xE9EBF2),
            pressed: hex(0xD6DAE4),
            divider: hex(0xDFE1E9),
            track: hex(0xC6C8D3),
            text: hex(0x16161D),
            secondary: hex(0x4E4E60),
            subtle: hex(0x6A6B7E),
            danger: hex(0xDC2626),
            warning: hex(0xB45309),
            ..dark
        }
    }

    /// Shadow below cards. On dark backgrounds the lighter surface is enough.
    pub fn card_shadow(&self) -> Shadow {
        if !self.light {
            return Shadow::NONE;
        }
        Shadow {
            offset: [0, 2],
            blur: 10,
            spread: 0,
            color: Color32::from_black_alpha(16),
        }
    }
}

thread_local! {
    static CURRENT: Cell<Option<Palette>> = const { Cell::new(None) };
}

/// The colors in use.
pub fn palette() -> Palette {
    CURRENT
        .get()
        .unwrap_or_else(|| Palette::new(false, [0x22, 0xC5, 0x5E]))
}

fn icon_family() -> FontFamily {
    FontFamily::Name("icons".into())
}

pub fn icon_font(size: f32) -> FontId {
    FontId::new(size, icon_family())
}

pub fn font(size: f32) -> FontId {
    FontId::proportional(size)
}

pub fn bold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("bold".into()))
}

/// Uses Windows' own fonts, so the app looks at home and stays small.
pub fn install_fonts(ctx: &egui::Context) {
    let folder = std::env::var_os("SystemRoot")
        .map_or_else(|| r"C:\Windows".into(), std::path::PathBuf::from)
        .join("Fonts");
    let mut fonts = FontDefinitions::empty();
    let mut load = |name: &str, files: &[&str]| {
        let data = files
            .iter()
            .find_map(|f| std::fs::read(folder.join(f)).ok());
        match data {
            Some(data) => {
                fonts
                    .font_data
                    .insert(name.to_owned(), Arc::new(FontData::from_owned(data)));
            }
            None => log::warn!("Font {name} is missing"),
        }
        fonts.font_data.contains_key(name)
    };
    let text = load("text", &["segoeui.ttf", "arial.ttf"]);
    let bold = load("bold", &["seguisb.ttf", "segoeuib.ttf", "arialbd.ttf"]);
    let icons = load("icons", &["SegoeIcons.ttf", "segmdl2.ttf"]);
    let names = |list: &[(&str, bool)]| {
        list.iter()
            .filter(|(_, found)| *found)
            .map(|(n, _)| (*n).to_owned())
            .collect::<Vec<_>>()
    };
    let families = &mut fonts.families;
    families.insert(FontFamily::Proportional, names(&[("text", text)]));
    families.insert(FontFamily::Monospace, names(&[("text", text)]));
    families.insert(
        FontFamily::Name("bold".into()),
        names(&[("bold", bold), ("text", text)]),
    );
    families.insert(icon_family(), names(&[("icons", icons), ("text", text)]));
    ctx.set_fonts(fonts);
    let emojis = GlyphRasterizer::new("soundwheel::emoji", rasterize_emoji);
    ctx.add_glyph_rasterizer(emojis.with_priority(FontPriority::Highest));
}

/// Draws emojis inside any text with Windows' color font.
fn rasterize_emoji(request: &GlyphRasterizerRequest) -> Option<RasterizedGlyph> {
    thread_local! {
        static RASTERIZER: std::cell::RefCell<Option<EmojiRasterizer>> =
            std::cell::RefCell::new(EmojiRasterizer::new().ok());
    }
    if !has_emoji_presentation(request.cluster) {
        return None;
    }
    let size = (request.font_size_px * 1.35).ceil().max(1.0);
    let pixels = size as usize;
    let rgba =
        RASTERIZER.with_borrow_mut(|r| r.as_mut()?.render(request.cluster, pixels as u32).ok())?;
    let image = ColorImage::from_rgba_unmultiplied([pixels, pixels], &rgba);
    // The middle of the picture lies at half the height of capital letters.
    let offset_px = vec2(0.0, (-0.36 * request.font_size_px - size / 2.0).round());
    let bitmap = GlyphBitmap {
        image,
        offset_px,
        is_color: true,
    };
    Some(RasterizedGlyph {
        bitmap,
        advance_px: size,
    })
}

/// Applies the colors if they changed; returns true when they did.
pub fn apply(ctx: &egui::Context, light: bool, accent: [u8; 3]) -> bool {
    let palette = Palette::new(light, accent);
    if CURRENT.get() == Some(palette) {
        return false;
    }
    CURRENT.set(Some(palette));
    ctx.set_theme(if light { Theme::Light } else { Theme::Dark });
    ctx.all_styles_mut(|style| set_style(style, &palette));
    true
}

fn set_style(style: &mut egui::Style, p: &Palette) {
    style.text_styles = [
        (TextStyle::Small, font(12.0)),
        (TextStyle::Body, font(14.0)),
        (TextStyle::Button, font(14.0)),
        (TextStyle::Heading, bold(22.0)),
        (TextStyle::Monospace, font(13.0)),
    ]
    .into();
    style.interaction.selectable_labels = false;
    style.interaction.tooltip_delay = 0.5;
    style.spacing.item_spacing = vec2(8.0, 6.0);
    style.spacing.button_padding = vec2(10.0, 6.0);
    style.spacing.interact_size = vec2(40.0, 30.0);
    style.spacing.menu_margin = egui::Margin::same(6);
    style.spacing.combo_height = 320.0;
    style.spacing.scroll.floating = true;

    let v = &mut style.visuals;
    v.dark_mode = !p.light;
    v.override_text_color = None;
    v.weak_text_color = Some(p.subtle);
    v.panel_fill = p.window;
    v.window_fill = p.raised;
    v.window_stroke = Stroke::NONE;
    v.window_corner_radius = CornerRadius::same(CARD_CORNER);
    v.menu_corner_radius = CornerRadius::same(CORNER);
    let shadow = Color32::from_black_alpha(if p.light { 40 } else { 110 });
    v.popup_shadow = Shadow {
        offset: [0, 6],
        blur: 18,
        spread: 0,
        color: shadow,
    };
    v.window_shadow = Shadow {
        offset: [0, 12],
        blur: 36,
        spread: 0,
        color: shadow,
    };
    v.extreme_bg_color = p.surface2;
    v.text_edit_bg_color = Some(p.surface2);
    v.faint_bg_color = p.surface2;
    v.hyperlink_color = p.accent;
    v.warn_fg_color = p.warning;
    v.error_fg_color = p.danger;
    v.selection.bg_fill = p.accent.gamma_multiply(0.35);
    // Color of selected text. Without width, because egui also outlines focused text fields
    // with it; `widgets::focus_ring` does that in the accent color.
    v.selection.stroke = Stroke::new(0.0, p.text);

    let corner = CornerRadius::same(CORNER);
    let w = &mut v.widgets;
    for (state, fill) in [
        (&mut w.noninteractive, p.surface),
        (&mut w.inactive, p.surface2),
        (&mut w.hovered, p.pressed),
        (&mut w.active, p.pressed),
        (&mut w.open, p.pressed),
    ] {
        state.bg_fill = fill;
        state.weak_bg_fill = fill;
        state.bg_stroke = Stroke::NONE;
        state.fg_stroke = Stroke::new(1.0, p.text);
        state.corner_radius = corner;
        state.expansion = 0.0;
    }
    // Lines between the groups of a menu.
    w.noninteractive.bg_stroke = Stroke::new(1.0, p.pressed);
}

/// Size of a text on one line.
pub fn text_size(ui: &egui::Ui, text: &str, font: FontId) -> Vec2 {
    ui.painter()
        .layout_no_wrap(text.to_owned(), font, Color32::WHITE)
        .size()
}
