using System.Buffers.Binary;
using System.IO;
using System.Text;
using System.Windows;
using System.Windows.Media;

namespace SoundWheel.Controls;

/// <summary>
/// Draws emoji in colour. WPF itself only renders the monochrome outlines of
/// "Segoe UI Emoji"; this class reads the font's colour layers (OpenType COLR v0 +
/// CPAL tables) and paints every layer glyph with its palette colour.
/// <para>
/// Supported: single-code-point emoji (optionally followed by U+FE0F). Sequences that
/// need text shaping (skin tones, ZWJ families, flags) return null and the caller
/// falls back to normal text.
/// </para>
/// </summary>
public static class ColorEmoji
{
    private const string FontFamilyName = "Segoe UI Emoji";
    private const double EmSize = 64;

    private static readonly object Lock = new();
    private static readonly Dictionary<string, ImageSource?> Cache = new();
    private static ColorFont? _font;
    private static bool _loadFailed;

    /// <summary>Colour image of <paramref name="text"/>, or null if it cannot be drawn in colour.</summary>
    public static ImageSource? TryCreate(string? text)
    {
        if (string.IsNullOrWhiteSpace(text))
            return null;
        text = text.Trim();

        lock (Lock)
        {
            if (Cache.TryGetValue(text, out var cached))
                return cached;
            var image = Build(text);
            Cache[text] = image;
            return image;
        }
    }

    private static ImageSource? Build(string text)
    {
        // Exactly one code point, an optional emoji presentation selector is allowed.
        var runes = text.EnumerateRunes().Where(r => r.Value != 0xFE0F).ToList();
        if (runes.Count != 1)
            return null;

        var font = LoadFont();
        if (font is null || !font.Typeface.CharacterToGlyphMap.TryGetValue(runes[0].Value, out var glyph))
            return null;

        var layers = font.GetLayers(glyph);
        if (layers.Count == 0)
            return null;

        var gt = font.Typeface;
        var baseline = gt.Baseline * EmSize;
        var advance = gt.AdvanceWidths.TryGetValue(glyph, out var a) ? a * EmSize : EmSize;
        var height = gt.Height * EmSize;

        var group = new DrawingGroup();
        // Transparent box so every emoji has the same layout bounds (no jumping between items).
        group.Children.Add(new GeometryDrawing(Brushes.Transparent, null, new RectangleGeometry(new Rect(0, 0, advance, height))));
        foreach (var (layerGlyph, color) in layers)
        {
            var geometry = gt.GetGlyphOutline(layerGlyph, EmSize, EmSize);
            if (geometry.IsEmpty())
                continue;
            geometry.Transform = new TranslateTransform(0, baseline);
            var brush = new SolidColorBrush(color);
            brush.Freeze();
            group.Children.Add(new GeometryDrawing(brush, null, geometry));
        }
        group.Freeze();

        // Pre-rasterize once into a crisp frozen 48x48 bitmap so scrolling/rendering hundreds of
        // emojis in the picker or sound list draws simple GPU textures instead of re-tessellating
        // thousands of vector glyph paths on every frame.
        const int px = 48;
        var bounds = group.Bounds;
        if (bounds.Width <= 0 || bounds.Height <= 0)
        {
            var fallback = new DrawingImage(group);
            fallback.Freeze();
            return fallback;
        }

        var scale = Math.Min(px / bounds.Width, px / bounds.Height);
        var drawW = bounds.Width * scale;
        var drawH = bounds.Height * scale;
        var dx = (px - drawW) * 0.5 - bounds.X * scale;
        var dy = (px - drawH) * 0.5 - bounds.Y * scale;

        var dv = new DrawingVisual();
        using (var dc = dv.RenderOpen())
        {
            dc.PushTransform(new MatrixTransform(scale, 0, 0, scale, dx, dy));
            dc.DrawDrawing(group);
            dc.Pop();
        }
        var rtb = new System.Windows.Media.Imaging.RenderTargetBitmap(px, px, 96, 96, PixelFormats.Pbgra32);
        rtb.Render(dv);
        rtb.Freeze();
        return rtb;
    }

    private static ColorFont? LoadFont()
    {
        if (_font is not null || _loadFailed)
            return _font;
        try
        {
            if (new Typeface(FontFamilyName).TryGetGlyphTypeface(out var gt))
                _font = ColorFont.Load(gt);
        }
        catch (Exception ex)
        {
            Services.Log.Warn("Colour emoji font could not be read; using monochrome emoji", ex);
        }
        _loadFailed = _font is null;
        return _font;
    }

    /// <summary>The COLR/CPAL data of one font.</summary>
    private sealed class ColorFont
    {
        private readonly byte[] _colr;
        private readonly Color[] _palette;
        private readonly int _baseCount;
        private readonly int _baseOffset;
        private readonly int _layerOffset;
        private readonly int _layerCount;

        private ColorFont(GlyphTypeface typeface, byte[] colr, Color[] palette)
        {
            Typeface = typeface;
            _colr = colr;
            _palette = palette;
            _baseCount = U16(colr, 2);
            _baseOffset = (int)U32(colr, 4);
            _layerOffset = (int)U32(colr, 8);
            _layerCount = U16(colr, 12);
        }

        public GlyphTypeface Typeface { get; }

        public static ColorFont? Load(GlyphTypeface typeface)
        {
            byte[] data;
            using (var stream = typeface.GetFontStream())
            using (var memory = new MemoryStream())
            {
                stream.CopyTo(memory);
                data = memory.ToArray();
            }

            var tableDirectory = 0;
            if (Tag(data, 0) == "ttcf")
                tableDirectory = (int)U32(data, 12); // first face of a collection

            var colr = FindTable(data, tableDirectory, "COLR");
            var cpal = FindTable(data, tableDirectory, "CPAL");
            if (colr is null || cpal is null)
                return null;

            // CPAL: first palette only.
            var entries = U16(cpal, 2);
            var recordsOffset = (int)U32(cpal, 8);
            var firstIndex = U16(cpal, 12);
            var palette = new Color[entries];
            for (var i = 0; i < entries; i++)
            {
                var o = recordsOffset + (firstIndex + i) * 4; // BGRA
                palette[i] = Color.FromArgb(cpal[o + 3], cpal[o + 2], cpal[o + 1], cpal[o]);
            }
            return new ColorFont(typeface, colr, palette);
        }

        /// <summary>Layer glyphs and colours of <paramref name="glyph"/> (binary search in the base glyph records).</summary>
        public List<(ushort Glyph, Color Color)> GetLayers(ushort glyph)
        {
            var result = new List<(ushort, Color)>();
            int lo = 0, hi = _baseCount - 1;
            while (lo <= hi)
            {
                var mid = (lo + hi) / 2;
                var o = _baseOffset + mid * 6;
                var id = U16(_colr, o);
                if (id < glyph)
                {
                    lo = mid + 1;
                }
                else if (id > glyph)
                {
                    hi = mid - 1;
                }
                else
                {
                    var first = U16(_colr, o + 2);
                    var count = U16(_colr, o + 4);
                    for (var i = first; i < first + count && i < _layerCount; i++)
                    {
                        var l = _layerOffset + i * 4;
                        var layerGlyph = U16(_colr, l);
                        var paletteIndex = U16(_colr, l + 2);
                        var color = paletteIndex < _palette.Length ? _palette[paletteIndex] : Colors.White;
                        result.Add(((ushort)layerGlyph, color));
                    }
                    break;
                }
            }
            return result;
        }

        private static byte[]? FindTable(byte[] data, int directory, string tag)
        {
            var count = U16(data, directory + 4);
            for (var i = 0; i < count; i++)
            {
                var record = directory + 12 + i * 16;
                if (Tag(data, record) != tag)
                    continue;
                var offset = (int)U32(data, record + 8);
                var length = (int)U32(data, record + 12);
                if (offset < 0 || length <= 0 || offset + length > data.Length)
                    return null;
                return data.AsSpan(offset, length).ToArray();
            }
            return null;
        }

        private static string Tag(byte[] d, int o) => Encoding.ASCII.GetString(d, o, 4);

        private static int U16(byte[] d, int o) => BinaryPrimitives.ReadUInt16BigEndian(d.AsSpan(o, 2));

        private static uint U32(byte[] d, int o) => BinaryPrimitives.ReadUInt32BigEndian(d.AsSpan(o, 4));
    }
}
