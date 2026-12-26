//! Color emojis as pictures, for the main window (egui itself draws them in one color).

use windows::core::Result;
use windows_numerics::Matrix3x2;

use super::canvas::{Canvas, Color, TextStyle, Weight};

/// Draws emojis with Windows' own color font.
pub struct EmojiRasterizer(Canvas);

impl EmojiRasterizer {
    pub fn new() -> Result<Self> {
        Canvas::new().map(Self)
    }

    /// `size` × `size` straight RGBA pixels.
    pub fn render(&mut self, emoji: &str, size: u32) -> Result<Vec<u8>> {
        let s = size as f32;
        let style = TextStyle {
            size: s * 0.74,
            weight: Weight::Regular,
            color: Color::rgb(0x88, 0x88, 0x98), // only for symbols without color
            max_width: s * 2.0,
            max_lines: 1,
        };
        let pixels = (size as i32, size as i32);
        self.0.draw(pixels, Matrix3x2::identity(), |c| {
            c.text(emoji, (s / 2.0, s / 2.0), &style)
        })?;
        Ok(self.0.to_rgba())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn emojis_are_colored_and_centered() {
        let mut rasterizer = EmojiRasterizer::new().unwrap();
        for emoji in ["🍎", "❤️", "🎵"] {
            let pixels = rasterizer.render(emoji, 64).unwrap();
            assert_eq!(pixels.len(), 64 * 64 * 4);
            let drawn: Vec<usize> = (0..64 * 64).filter(|i| pixels[i * 4 + 3] > 128).collect();
            assert!(drawn.len() > 300, "{emoji}: {} pixels", drawn.len());
            let center = drawn.iter().map(|i| i % 64).sum::<usize>() / drawn.len();
            assert!((26..=38).contains(&center), "{emoji}: center {center}");
        }
        let apple = rasterizer.render("🍎", 64).unwrap();
        let red = apple
            .chunks(4)
            .filter(|p| p[3] > 200 && p[0] > 180 && p[1] < 110)
            .count();
        assert!(red > 200, "{red} red pixels");
    }
}
