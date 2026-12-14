using System.Windows;
using System.Windows.Input;
using System.Windows.Media;

namespace SoundWheel.Controls;

/// <summary>
/// Waveform with two handles that mark the part of a sound that plays. Drag a handle, or
/// click anywhere to move the nearer handle there. Values are fractions of the file (0..1).
/// Drawn in one pass from a small peak array, so it costs nothing to redraw.
/// </summary>
public sealed class TrimEditor : FrameworkElement
{
    private const double HandleGrab = 14;
    private const double MinGap = 0.005;

    public static readonly DependencyProperty PeaksProperty = DependencyProperty.Register(
        nameof(Peaks), typeof(float[]), typeof(TrimEditor), new FrameworkPropertyMetadata(null, FrameworkPropertyMetadataOptions.AffectsRender));

    public static readonly DependencyProperty StartProperty = DependencyProperty.Register(
        nameof(Start), typeof(double), typeof(TrimEditor),
        new FrameworkPropertyMetadata(0.0, FrameworkPropertyMetadataOptions.AffectsRender | FrameworkPropertyMetadataOptions.BindsTwoWayByDefault));

    public static readonly DependencyProperty EndProperty = DependencyProperty.Register(
        nameof(End), typeof(double), typeof(TrimEditor),
        new FrameworkPropertyMetadata(1.0, FrameworkPropertyMetadataOptions.AffectsRender | FrameworkPropertyMetadataOptions.BindsTwoWayByDefault));

    public static readonly DependencyProperty PlayheadProperty = DependencyProperty.Register(
        nameof(Playhead), typeof(double), typeof(TrimEditor), new FrameworkPropertyMetadata(-1.0, FrameworkPropertyMetadataOptions.AffectsRender));

    public static readonly DependencyProperty AccentBrushProperty = DependencyProperty.Register(
        nameof(AccentBrush), typeof(Brush), typeof(TrimEditor), new FrameworkPropertyMetadata(Brushes.MediumSeaGreen, FrameworkPropertyMetadataOptions.AffectsRender));

    private sealed record Palette(Brush Background, Brush OutsideBars, Brush Shade, Brush Handle, Pen Center);

    private static readonly Palette DarkPalette = new(
        Frozen(new SolidColorBrush(Color.FromRgb(0x16, 0x16, 0x1E))),
        Frozen(new SolidColorBrush(Color.FromRgb(0x3A, 0x3A, 0x48))),
        Frozen(new SolidColorBrush(Color.FromArgb(0x66, 0x06, 0x06, 0x09))),
        Frozen(new SolidColorBrush(Color.FromRgb(0xED, 0xED, 0xF3))),
        Frozen(new Pen(Frozen(new SolidColorBrush(Color.FromRgb(0x2A, 0x2A, 0x36))), 1)));

    private static readonly Palette LightPalette = new(
        Frozen(new SolidColorBrush(Color.FromRgb(0xF0, 0xF0, 0xF5))),
        Frozen(new SolidColorBrush(Color.FromRgb(0xC9, 0xC9, 0xD4))),
        Frozen(new SolidColorBrush(Color.FromArgb(0x59, 0xFF, 0xFF, 0xFF))),
        Frozen(new SolidColorBrush(Color.FromRgb(0x16, 0x16, 0x1D))),
        Frozen(new Pen(Frozen(new SolidColorBrush(Color.FromRgb(0xDE, 0xDE, 0xE7))), 1)));

    private static Palette Colors => Services.ThemeManager.IsLight ? LightPalette : DarkPalette;

    private enum Grip { None, Start, End }

    private Grip _dragging;

    public TrimEditor()
    {
        Focusable = false;
        Cursor = Cursors.Hand;
        ClipToBounds = true;
    }

    /// <summary>Peak level per column, 0..1.</summary>
    public float[]? Peaks
    {
        get => (float[]?)GetValue(PeaksProperty);
        set => SetValue(PeaksProperty, value);
    }

    public double Start
    {
        get => (double)GetValue(StartProperty);
        set => SetValue(StartProperty, value);
    }

    public double End
    {
        get => (double)GetValue(EndProperty);
        set => SetValue(EndProperty, value);
    }

    /// <summary>Playing position 0..1, or negative when not playing.</summary>
    public double Playhead
    {
        get => (double)GetValue(PlayheadProperty);
        set => SetValue(PlayheadProperty, value);
    }

    public Brush AccentBrush
    {
        get => (Brush)GetValue(AccentBrushProperty);
        set => SetValue(AccentBrushProperty, value);
    }

    protected override void OnRender(DrawingContext dc)
    {
        var w = ActualWidth;
        var h = ActualHeight;
        if (w <= 0 || h <= 0)
            return;
        var colors = Colors;
        dc.DrawRoundedRectangle(colors.Background, null, new Rect(0, 0, w, h), 10, 10);
        var mid = h / 2;
        dc.DrawLine(colors.Center, new Point(0, mid), new Point(w, mid));

        var startX = Start * w;
        var endX = End * w;
        var peaks = Peaks;
        if (peaks is { Length: > 0 })
        {
            const double step = 3;
            const double bar = 2;
            var maxHeight = h / 2 - 10;
            for (double x = 1; x < w - 1; x += step)
            {
                var i = (int)(x / w * peaks.Length);
                var p = peaks[Math.Clamp(i, 0, peaks.Length - 1)];
                var bh = Math.Max(1, p * maxHeight);
                var inside = x + bar >= startX && x <= endX;
                dc.DrawRoundedRectangle(inside ? AccentBrush : colors.OutsideBars, null, new Rect(x, mid - bh, bar, bh * 2), 1, 1);
            }
        }

        // the parts that are cut away
        if (startX > 0)
            dc.DrawRectangle(colors.Shade, null, new Rect(0, 0, startX, h));
        if (endX < w)
            dc.DrawRectangle(colors.Shade, null, new Rect(endX, 0, w - endX, h));

        DrawHandle(dc, startX, h, colors.Handle);
        DrawHandle(dc, endX, h, colors.Handle);

        if (Playhead >= 0)
        {
            var px = Math.Clamp(Playhead, 0, 1) * w;
            dc.DrawRectangle(colors.Handle, null, new Rect(px - 0.75, 0, 1.5, h));
        }
    }

    private static void DrawHandle(DrawingContext dc, double x, double h, Brush brush)
    {
        x = Math.Clamp(x, 1, double.MaxValue);
        dc.DrawRectangle(brush, null, new Rect(x - 1, 0, 2, h));
        dc.DrawRoundedRectangle(brush, null, new Rect(x - 5, h / 2 - 14, 10, 28), 4, 4);
    }

    protected override void OnMouseLeftButtonDown(MouseButtonEventArgs e)
    {
        base.OnMouseLeftButtonDown(e);
        var x = e.GetPosition(this).X;
        var startX = Start * ActualWidth;
        var endX = End * ActualWidth;
        // The nearer handle; when both sit together, the side of the click decides.
        var ds = Math.Abs(x - startX);
        var de = Math.Abs(x - endX);
        _dragging = ds < de || (ds == de && x < startX) ? Grip.Start : Grip.End;
        CaptureMouse();
        MoveTo(x);
        e.Handled = true;
    }

    protected override void OnMouseMove(MouseEventArgs e)
    {
        base.OnMouseMove(e);
        var x = e.GetPosition(this).X;
        if (_dragging != Grip.None)
        {
            MoveTo(x);
            return;
        }
        var near = Math.Min(Math.Abs(x - Start * ActualWidth), Math.Abs(x - End * ActualWidth)) <= HandleGrab;
        Cursor = near ? Cursors.SizeWE : Cursors.Hand;
    }

    protected override void OnMouseLeftButtonUp(MouseButtonEventArgs e)
    {
        base.OnMouseLeftButtonUp(e);
        _dragging = Grip.None;
        ReleaseMouseCapture();
    }

    protected override void OnLostMouseCapture(MouseEventArgs e)
    {
        base.OnLostMouseCapture(e);
        _dragging = Grip.None;
    }

    private void MoveTo(double x)
    {
        if (ActualWidth <= 0)
            return;
        var f = Math.Clamp(x / ActualWidth, 0, 1);
        if (_dragging == Grip.Start)
            Start = Math.Min(f, End - MinGap);
        else if (_dragging == Grip.End)
            End = Math.Max(f, Start + MinGap);
    }

    /// <summary>Peak level of <paramref name="columns"/> equal parts of an interleaved stereo sound.</summary>
    public static float[] ComputePeaks(short[] samples, int columns)
    {
        var peaks = new float[columns];
        if (samples.Length == 0 || columns <= 0)
            return peaks;
        var per = Math.Max(2, samples.Length / columns);
        for (var c = 0; c < columns; c++)
        {
            var from = (int)((long)samples.Length * c / columns);
            var to = Math.Min(samples.Length, from + per);
            var peak = 0;
            // Every 4th sample is plenty for a picture and keeps long files fast.
            for (var i = from; i < to; i += 4)
            {
                var v = Math.Abs((int)samples[i]);
                if (v > peak)
                    peak = v;
            }
            peaks[c] = peak / 32768f;
        }
        // Quiet files still fill the height a bit (but are not blown up to full scale).
        var loudest = peaks.Max();
        if (loudest > 0 && loudest < 0.5f)
        {
            var scale = Math.Min(2f, 0.5f / loudest);
            for (var i = 0; i < peaks.Length; i++)
                peaks[i] *= scale;
        }
        return peaks;
    }

    private static T Frozen<T>(T freezable) where T : Freezable
    {
        freezable.Freeze();
        return freezable;
    }
}
