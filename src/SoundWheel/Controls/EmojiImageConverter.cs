using System.Globalization;
using System.Windows.Data;

namespace SoundWheel.Controls;

/// <summary>Binding converter: emoji text → colour <see cref="System.Windows.Media.DrawingImage"/> (or null).</summary>
public sealed class EmojiImageConverter : IValueConverter
{
    public object? Convert(object? value, Type targetType, object? parameter, CultureInfo culture) =>
        ColorEmoji.TryCreate(value as string);

    public object ConvertBack(object? value, Type targetType, object? parameter, CultureInfo culture) =>
        throw new NotSupportedException();
}
