using System.Windows;
using System.Windows.Media;

namespace SoundWheel.Controls;

/// <summary>
/// Pure geometry of the wheel. Angles are in radians, measured clockwise from
/// "12 o'clock" (straight up) in screen coordinates (y grows downwards).
/// Slice <c>i</c> is centred on <c>i * 2π / n</c>, so slice 0 is always at the top.
/// </summary>
public static class WheelGeometry
{
    /// <summary>Angular width of one slice.</summary>
    public static double SliceAngle(int sliceCount) => 2 * Math.PI / sliceCount;

    /// <summary>Angle of the centre of slice <paramref name="index"/>.</summary>
    public static double SliceCenterAngle(int index, int sliceCount) => index * SliceAngle(sliceCount);

    /// <summary>
    /// Index of the slice in direction (<paramref name="dx"/>, <paramref name="dy"/>)
    /// from the centre, or <c>null</c> inside the dead zone.
    /// </summary>
    public static int? HitTest(double dx, double dy, int sliceCount, double deadZoneRadius)
    {
        if (sliceCount <= 0 || !double.IsFinite(dx) || !double.IsFinite(dy))
            return null;
        if (dx * dx + dy * dy < deadZoneRadius * deadZoneRadius)
            return null;

        var angle = NormalizeAngle(Math.Atan2(dx, -dy));
        var slice = SliceAngle(sliceCount);
        var index = (int)Math.Floor((angle + slice / 2) / slice);
        return index % sliceCount;
    }

    /// <summary>Point at <paramref name="radius"/> from <paramref name="center"/> in direction <paramref name="angle"/>.</summary>
    public static Point PointOnCircle(Point center, double radius, double angle) =>
        new(center.X + radius * Math.Sin(angle), center.Y - radius * Math.Cos(angle));

    /// <summary>Scales <paramref name="v"/> down so its length is at most <paramref name="maxLength"/>.</summary>
    public static Vector ClampLength(Vector v, double maxLength)
    {
        var length = v.Length;
        return length > maxLength && length > 0 ? v * (maxLength / length) : v;
    }

    /// <summary>
    /// Ring segment ("donut slice") between <paramref name="innerRadius"/> and
    /// <paramref name="outerRadius"/>. <paramref name="gap"/> is the visual gap in
    /// pixels between neighbouring slices; it is converted to an angle per radius so
    /// the gap edges stay parallel.
    /// </summary>
    public static PathGeometry CreateSlice(Point center, double innerRadius, double outerRadius,
        double startAngle, double endAngle, double gap = 0)
    {
        var outerPad = outerRadius > 0 ? gap / 2 / outerRadius : 0;
        var innerPad = innerRadius > 0 ? gap / 2 / innerRadius : 0;

        var outerStart = PointOnCircle(center, outerRadius, startAngle + outerPad);
        var outerEnd = PointOnCircle(center, outerRadius, endAngle - outerPad);
        var innerEnd = PointOnCircle(center, innerRadius, endAngle - innerPad);
        var innerStart = PointOnCircle(center, innerRadius, startAngle + innerPad);

        var outerLarge = endAngle - startAngle - 2 * outerPad > Math.PI;
        var innerLarge = endAngle - startAngle - 2 * innerPad > Math.PI;

        var figure = new PathFigure { StartPoint = outerStart, IsClosed = true, IsFilled = true };
        figure.Segments.Add(new ArcSegment(outerEnd, new Size(outerRadius, outerRadius), 0, outerLarge, SweepDirection.Clockwise, true));
        figure.Segments.Add(new LineSegment(innerEnd, true));
        if (innerRadius > 0)
            figure.Segments.Add(new ArcSegment(innerStart, new Size(innerRadius, innerRadius), 0, innerLarge, SweepDirection.Counterclockwise, true));

        var geometry = new PathGeometry();
        geometry.Figures.Add(figure);
        geometry.Freeze();
        return geometry;
    }

    /// <summary>
    /// Lightweight frozen <see cref="StreamGeometry"/> for an annular slice with smooth
    /// tangent-continuous rounded corners at all four vertices and parallel gap edges.
    /// </summary>
    public static StreamGeometry CreateRoundedSlice(Point center, double innerRadius, double outerRadius,
        double startAngle, double endAngle, double gap = 0, double cornerRadius = 10)
    {
        var geometry = new StreamGeometry();
        if (outerRadius <= innerRadius || endAngle <= startAngle)
        {
            geometry.Freeze();
            return geometry;
        }

        var outerPad = outerRadius > 0 ? gap / 2 / outerRadius : 0;
        var innerPad = innerRadius > 0 ? gap / 2 / innerRadius : 0;

        var a0 = startAngle + outerPad;
        var a1 = endAngle - outerPad;
        var b0 = startAngle + innerPad;
        var b1 = endAngle - innerPad;

        if (a1 <= a0 + 0.002)
        {
            var mid = (startAngle + endAngle) * 0.5;
            a0 = mid - 0.001;
            a1 = mid + 0.001;
        }
        if (b1 <= b0 + 0.002)
        {
            var mid = (startAngle + endAngle) * 0.5;
            b0 = mid - 0.001;
            b1 = mid + 0.001;
        }

        var pOs = PointOnCircle(center, outerRadius, a0);
        var pOe = PointOnCircle(center, outerRadius, a1);
        var pIe = PointOnCircle(center, innerRadius, b1);
        var pIs = PointOnCircle(center, innerRadius, b0);

        var radialDepth = outerRadius - innerRadius;
        var outerArcLen = (a1 - a0) * outerRadius;
        var innerArcLen = (b1 - b0) * innerRadius;

        var cO = Math.Clamp(cornerRadius, 0, Math.Min(radialDepth * 0.36, outerArcLen * 0.32));
        var cI = Math.Clamp(cornerRadius * 0.72, 0, Math.Min(radialDepth * 0.36, innerArcLen * 0.32));

        var dO = outerRadius > 0 ? cO / outerRadius : 0;
        var dI = innerRadius > 0 ? cI / innerRadius : 0;

        var vStart = pOs - pIs;
        var lenStart = vStart.Length;
        var uStart = lenStart > 1e-6 ? vStart / lenStart : new Vector(0, -1);

        var vEnd = pOe - pIe;
        var lenEnd = vEnd.Length;
        var uEnd = lenEnd > 1e-6 ? vEnd / lenEnd : new Vector(0, -1);

        var tOsArc = PointOnCircle(center, outerRadius, a0 + dO);
        var tOeArc = PointOnCircle(center, outerRadius, a1 - dO);
        var tOeLine = pOe - uEnd * cO;
        var tIeLine = pIe + uEnd * cI;
        var tIeArc = PointOnCircle(center, innerRadius, b1 - dI);
        var tIsArc = PointOnCircle(center, innerRadius, b0 + dI);
        var tIsLine = pIs + uStart * cI;
        var tOsLine = pOs - uStart * cO;

        var outerLarge = (a1 - dO) - (a0 + dO) > Math.PI;
        var innerLarge = (b1 - dI) - (b0 + dI) > Math.PI;

        using (var ctx = geometry.Open())
        {
            ctx.BeginFigure(tOsArc, isFilled: true, isClosed: true);
            ctx.ArcTo(tOeArc, new Size(outerRadius, outerRadius), 0, outerLarge, SweepDirection.Clockwise, true, true);
            if (cO > 0.25)
                ctx.QuadraticBezierTo(pOe, tOeLine, true, true);
            ctx.LineTo(tIeLine, true, true);
            if (cI > 0.25)
                ctx.QuadraticBezierTo(pIe, tIeArc, true, true);
            if (innerRadius > 0)
                ctx.ArcTo(tIsArc, new Size(innerRadius, innerRadius), 0, innerLarge, SweepDirection.Counterclockwise, true, true);
            if (cI > 0.25)
                ctx.QuadraticBezierTo(pIs, tIsLine, true, true);
            ctx.LineTo(tOsLine, true, true);
            if (cO > 0.25)
                ctx.QuadraticBezierTo(pOs, tOsArc, true, true);
        }

        geometry.Freeze();
        return geometry;
    }

    /// <summary>
    /// Lightweight frozen open circular arc from <paramref name="startAngle"/> to <paramref name="endAngle"/>
    /// (clockwise, in radians from 12 o'clock).
    /// </summary>
    public static StreamGeometry CreateArc(Point center, double radius, double startAngle, double endAngle)
    {
        var geometry = new StreamGeometry();
        var sweep = endAngle - startAngle;
        if (radius <= 0 || sweep <= 0.001)
        {
            geometry.Freeze();
            return geometry;
        }

        var clampedSweep = Math.Min(sweep, 2 * Math.PI - 0.001);
        var start = PointOnCircle(center, radius, startAngle);
        var end = PointOnCircle(center, radius, startAngle + clampedSweep);
        var isLarge = clampedSweep > Math.PI;

        using (var ctx = geometry.Open())
        {
            ctx.BeginFigure(start, isFilled: false, isClosed: false);
            ctx.ArcTo(end, new Size(radius, radius), 0, isLarge, SweepDirection.Clockwise, true, true);
        }

        geometry.Freeze();
        return geometry;
    }

    private static double NormalizeAngle(double angle)
    {
        var full = 2 * Math.PI;
        angle %= full;
        return angle < 0 ? angle + full : angle;
    }
}
