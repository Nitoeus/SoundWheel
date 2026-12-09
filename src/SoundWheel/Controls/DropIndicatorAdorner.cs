using System.Windows;
using System.Windows.Documents;
using System.Windows.Media;

namespace SoundWheel.Controls;

/// <summary>
/// Draws either a horizontal insertion line between rows (reordering sounds/lists)
/// or a target highlight rectangle around a row (dropping sounds/files onto a list).
/// </summary>
public sealed class DropIndicatorAdorner : Adorner
{
    private double? _lineY;
    private double _lineInset;
    private Rect? _targetRect;

    public DropIndicatorAdorner(UIElement adornedElement) : base(adornedElement)
    {
        IsHitTestVisible = false;
    }

    public void ShowLine(double y, double inset)
    {
        if (_lineY == y && _lineInset == inset && _targetRect is null)
            return;
        _lineY = y;
        _lineInset = inset;
        _targetRect = null;
        Visibility = Visibility.Visible;
        InvalidateVisual();
    }

    public void ShowTarget(Rect rect)
    {
        if (_targetRect == rect && _lineY is null)
            return;
        _lineY = null;
        _targetRect = rect;
        Visibility = Visibility.Visible;
        InvalidateVisual();
    }

    public void Hide()
    {
        if (_lineY is null && _targetRect is null)
            return;
        _lineY = null;
        _targetRect = null;
        Visibility = Visibility.Collapsed;
        InvalidateVisual();
    }

    protected override void OnRender(DrawingContext dc)
    {
        var accent = (AdornedElement as FrameworkElement)?.TryFindResource("AccentBrush") as Brush ?? Brushes.MediumSeaGreen;

        if (_lineY is { } y)
        {
            var left = _lineInset;
            var right = Math.Max(left + 8, AdornedElement.RenderSize.Width - _lineInset);
            var pen = new Pen(accent, 2);
            dc.DrawLine(pen, new Point(left, y), new Point(right, y));
            dc.DrawEllipse(accent, null, new Point(left, y), 3.5, 3.5);
            dc.DrawEllipse(accent, null, new Point(right, y), 3.5, 3.5);
        }
        else if (_targetRect is { } rect)
        {
            var soft = (AdornedElement as FrameworkElement)?.TryFindResource("AccentFaintBrush") as Brush;
            var pen = new Pen(accent, 1.5);
            dc.DrawRoundedRectangle(soft, pen, rect, 8, 8);
        }
    }
}
