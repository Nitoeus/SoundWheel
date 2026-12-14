using System.Diagnostics;
using System.Globalization;
using System.Windows;
using System.Windows.Media;

namespace SoundWheel.Controls;

/// <summary>What the radial menu shows for one slice.</summary>
/// <param name="Name">Label (also shown in the centre when selected).</param>
/// <param name="Icon">Optional emoji / short text drawn above the label.</param>
/// <param name="IsEmpty">True when the slice has no sound assigned (drawn dimmed).</param>
public sealed record RadialMenuItem(string Name, string? Icon, bool IsEmpty);

/// <summary>
/// High-performance, retained-visual radial menu rendered with lightweight
/// <see cref="DrawingVisual"/> layers and zero per-frame layout passes or animation
/// object allocations. Supports 4–12 slices, live dark/light theming, rounded
/// floating segments, glowing selection feedback, compass pointer and live playback
/// progress arcs.
/// </summary>
public sealed class RadialMenu : FrameworkElement
{
    private const double HubRatio = 0.35;
    private const double HighlightOffset = 7.0;
    private const double RimGap = 4.5;
    private const double RimThickness = 3.5;
    private const double SliceHoverSpeed = 24.0;
    private const double PointerAngleSpeed = 36.0;
    private const double PointerOpacitySpeed = 26.0;

    private static readonly Typeface UiRegular = new(new FontFamily("Segoe UI Variable Text, Segoe UI"), FontStyles.Normal, FontWeights.Normal, FontStretches.Normal);
    private static readonly Typeface UiMedium = new(new FontFamily("Segoe UI Variable Text, Segoe UI"), FontStyles.Normal, FontWeights.Medium, FontStretches.Normal);
    private static readonly Typeface UiSemiBold = new(new FontFamily("Segoe UI Variable Text, Segoe UI"), FontStyles.Normal, FontWeights.SemiBold, FontStretches.Normal);
    private static readonly Typeface EmojiFace = new(new FontFamily("Segoe UI Emoji"), FontStyles.Normal, FontWeights.Normal, FontStretches.Normal);
    private static readonly Typeface IconFace = new(new FontFamily("Segoe Fluent Icons, Segoe MDL2 Assets"), FontStyles.Normal, FontWeights.Normal, FontStretches.Normal);

    // Theme-aware palette (Dark obsidian glass / Light frosted porcelain).
    private static bool Light => Services.ThemeManager.IsLight;

    public static readonly DependencyProperty ItemsProperty = DependencyProperty.Register(
        nameof(Items), typeof(IReadOnlyList<RadialMenuItem>), typeof(RadialMenu),
        new PropertyMetadata(Array.Empty<RadialMenuItem>(), (d, _) => ((RadialMenu)d).RequestRebuild()));

    public static readonly DependencyProperty SelectedIndexProperty = DependencyProperty.Register(
        nameof(SelectedIndex), typeof(int), typeof(RadialMenu),
        new PropertyMetadata(-1, (d, _) => ((RadialMenu)d).OnSelectedIndexChanged()));

    public static readonly DependencyProperty PointerOffsetProperty = DependencyProperty.Register(
        nameof(PointerOffset), typeof(Vector), typeof(RadialMenu),
        new PropertyMetadata(default(Vector), (d, _) => ((RadialMenu)d).OnPointerOffsetChanged()));

    public static readonly DependencyProperty AccentBrushProperty = DependencyProperty.Register(
        nameof(AccentBrush), typeof(Brush), typeof(RadialMenu),
        new PropertyMetadata(Brushes.MediumSeaGreen, (d, _) => ((RadialMenu)d).RequestRebuild()));

    public static readonly DependencyProperty DeadZoneRadiusProperty = DependencyProperty.Register(
        nameof(DeadZoneRadius), typeof(double), typeof(RadialMenu),
        new PropertyMetadata(28.0, (d, _) => ((RadialMenu)d).RequestRebuild()));

    public static readonly DependencyProperty CancelTextProperty = DependencyProperty.Register(
        nameof(CancelText), typeof(string), typeof(RadialMenu),
        new PropertyMetadata("İptal", (d, _) => ((RadialMenu)d).OnCancelTextChanged()));

    public static readonly DependencyProperty EmptyTextProperty = DependencyProperty.Register(
        nameof(EmptyText), typeof(string), typeof(RadialMenu),
        new PropertyMetadata("(boş)", (d, _) => ((RadialMenu)d).RequestRebuild()));

    public static readonly DependencyProperty PageIconProperty = DependencyProperty.Register(
        nameof(PageIcon), typeof(string), typeof(RadialMenu),
        new PropertyMetadata(null, (d, _) => ((RadialMenu)d).RequestPageUpdate()));

    public static readonly DependencyProperty PageTextProperty = DependencyProperty.Register(
        nameof(PageText), typeof(string), typeof(RadialMenu),
        new PropertyMetadata(null, (d, _) => ((RadialMenu)d).RequestPageUpdate()));

    public static readonly DependencyProperty PageIndexProperty = DependencyProperty.Register(
        nameof(PageIndex), typeof(int), typeof(RadialMenu),
        new PropertyMetadata(0, (d, _) => ((RadialMenu)d).RequestPageUpdate()));

    public static readonly DependencyProperty PageCountProperty = DependencyProperty.Register(
        nameof(PageCount), typeof(int), typeof(RadialMenu),
        new PropertyMetadata(1, (d, _) => ((RadialMenu)d).RequestPageUpdate()));

    /// <summary>Playing progress per slice (0..1, or 0 when not playing), same order as <see cref="Items"/>.</summary>
    public static readonly DependencyProperty ProgressProperty = DependencyProperty.Register(
        nameof(Progress), typeof(IReadOnlyList<double>), typeof(RadialMenu),
        new PropertyMetadata(null, (d, _) => ((RadialMenu)d).OnProgressChanged()));

    private readonly VisualCollection _visuals;
    private readonly DrawingVisual _backdropVisual = new();
    private readonly DrawingVisual _progressVisual = new();
    private readonly DrawingVisual _hubBaseVisual = new();
    private readonly DrawingVisual _hubPageVisual = new();
    private readonly DrawingVisual _pointerVisual = new();
    private readonly DrawingVisual _hubDynamicVisual = new();
    private readonly RotateTransform _pointerRotate = new();
    private readonly List<SliceLayer> _slices = new();

    private Palette _palette;
    private Color _accent = Colors.MediumSeaGreen;
    private Point _center;
    private double _outer;
    private double _inner;
    private double _hubRadius;
    private double _sliceGap = 5.0;
    private double _builtWidth;
    private double _builtHeight;
    private double _dpi = 1.0;
    private bool _builtLight;
    private bool _needsRebuild = true;
    private bool _needsPageUpdate;
    private bool _needsProgressUpdate;

    private FormattedText? _cancelFormatted;
    private Pen? _progressTrackPen;
    private Pen? _progressGlowPen;
    private Pen? _progressCorePen;
    private Brush? _hubAccentAura;

    private int _lastDrawnHubSelection = int.MinValue;
    private double _targetPointerAngle;
    private double _currentPointerAngle;
    private bool _hasPointerAngle;
    private double _targetPointerOpacity;
    private double _currentPointerOpacity;

    private bool _isAnimating;
    private long _lastTick;
    private Action? _themeHandler;

    public RadialMenu()
    {
        _visuals = new VisualCollection(this);
        IsHitTestVisible = false;
        SnapsToDevicePixels = true;
        UseLayoutRounding = false;
        _pointerVisual.Transform = _pointerRotate;

        // Weak subscription so the wheel reacts to live theme changes even while hidden,
        // without keeping transient instances alive in tests.
        var weak = new WeakReference<RadialMenu>(this);
        _themeHandler = () =>
        {
            if (!weak.TryGetTarget(out var menu) || menu.Dispatcher.HasShutdownStarted || !menu.Dispatcher.Thread.IsAlive)
            {
                Services.ThemeManager.Changed -= _themeHandler;
                return;
            }
            if (menu.CheckAccess())
                menu.RequestRebuild();
            else
                menu.Dispatcher.BeginInvoke(menu.RequestRebuild);
        };
        Services.ThemeManager.Changed += _themeHandler;

        Loaded += OnLoaded;
        Unloaded += OnUnloaded;
    }

    public IReadOnlyList<RadialMenuItem> Items
    {
        get => (IReadOnlyList<RadialMenuItem>)GetValue(ItemsProperty);
        set => SetValue(ItemsProperty, value);
    }

    /// <summary>Highlighted slice, or -1 for none (dead zone).</summary>
    public int SelectedIndex
    {
        get => (int)GetValue(SelectedIndexProperty);
        set => SetValue(SelectedIndexProperty, value);
    }

    /// <summary>Virtual pointer position relative to the centre (DIP); shown as a compass indicator on the hub.</summary>
    public Vector PointerOffset
    {
        get => (Vector)GetValue(PointerOffsetProperty);
        set => SetValue(PointerOffsetProperty, value);
    }

    public Brush AccentBrush
    {
        get => (Brush)GetValue(AccentBrushProperty);
        set => SetValue(AccentBrushProperty, value);
    }

    public double DeadZoneRadius
    {
        get => (double)GetValue(DeadZoneRadiusProperty);
        set => SetValue(DeadZoneRadiusProperty, value);
    }

    /// <summary>Centre text while nothing is selected.</summary>
    public string CancelText
    {
        get => (string)GetValue(CancelTextProperty);
        set => SetValue(CancelTextProperty, value);
    }

    /// <summary>Label of slices without a sound.</summary>
    public string EmptyText
    {
        get => (string)GetValue(EmptyTextProperty);
        set => SetValue(EmptyTextProperty, value);
    }

    /// <summary>Optional emoji shown before <see cref="PageText"/>.</summary>
    public string? PageIcon
    {
        get => (string?)GetValue(PageIconProperty);
        set => SetValue(PageIconProperty, value);
    }

    /// <summary>Page name shown under the centre text; hidden when null.</summary>
    public string? PageText
    {
        get => (string?)GetValue(PageTextProperty);
        set => SetValue(PageTextProperty, value);
    }

    /// <summary>Zero-based index of the current page (for the page dots).</summary>
    public int PageIndex
    {
        get => (int)GetValue(PageIndexProperty);
        set => SetValue(PageIndexProperty, value);
    }

    /// <summary>Number of pages; dots are shown when there is more than one.</summary>
    public int PageCount
    {
        get => (int)GetValue(PageCountProperty);
        set => SetValue(PageCountProperty, value);
    }

    public IReadOnlyList<double>? Progress
    {
        get => (IReadOnlyList<double>?)GetValue(ProgressProperty);
        set => SetValue(ProgressProperty, value);
    }

    protected override int VisualChildrenCount => _visuals.Count;

    protected override Visual GetVisualChild(int index) => _visuals[index];

    protected override Size MeasureOverride(Size availableSize)
    {
        var w = !double.IsNaN(Width) ? Width : availableSize.Width;
        var h = !double.IsNaN(Height) ? Height : availableSize.Height;
        if (!double.IsFinite(w)) w = 380;
        if (!double.IsFinite(h)) h = 380;

        if (w > 0 && h > 0 && (_needsRebuild || _builtLight != Light
            || Math.Abs(w - _builtWidth) > 0.1 || Math.Abs(h - _builtHeight) > 0.1))
        {
            Rebuild(w, h);
        }
        else
        {
            if (_needsPageUpdate)
                RedrawPageIndicator();
            if (_needsProgressUpdate)
                RedrawProgress(force: false);
        }

        return new Size(w, h);
    }

    private void OnLoaded(object sender, RoutedEventArgs e)
    {
        if (_builtLight != Light)
            RequestRebuild();
    }

    private void OnUnloaded(object sender, RoutedEventArgs e)
    {
        StopAnimationLoop();
    }

    private void RequestRebuild()
    {
        _needsRebuild = true;
        InvalidateMeasure();
    }

    private void RequestPageUpdate()
    {
        if (_needsRebuild)
        {
            _needsPageUpdate = true;
            return;
        }
        RedrawPageIndicator();
    }

    private void OnCancelTextChanged()
    {
        if (_needsRebuild)
            return;
        _cancelFormatted = CreateCancelFormattedText();
        _lastDrawnHubSelection = int.MinValue;
        RedrawHubDynamic();
    }

    private void OnProgressChanged()
    {
        if (_needsRebuild)
        {
            _needsProgressUpdate = true;
            InvalidateMeasure();
            return;
        }
        RedrawProgress(force: false);
    }

    private void OnSelectedIndexChanged()
    {
        if (_needsRebuild)
            return;

        if (!IsLoaded)
        {
            SnapSliceWeights();
        }
        else
        {
            StartAnimationLoop();
        }

        RedrawHubDynamic();
    }

    private void OnPointerOffsetChanged()
    {
        var v = PointerOffset;
        var length = v.Length;
        var dead = Math.Max(1.0, DeadZoneRadius);
        _targetPointerOpacity = Math.Clamp((length - dead * 0.35) / (dead * 0.75), 0.0, 1.0);

        if (length > 0.5)
        {
            var angle = Math.Atan2(v.X, -v.Y) * 180.0 / Math.PI;
            _targetPointerAngle = angle;
            if (!_hasPointerAngle || !IsLoaded)
            {
                _currentPointerAngle = angle;
                _hasPointerAngle = true;
            }
        }
        else if (!IsLoaded)
        {
            _hasPointerAngle = false;
        }

        if (_needsRebuild)
            return;

        if (!IsLoaded)
        {
            _currentPointerOpacity = _targetPointerOpacity;
            ApplyPointerTransform();
        }
        else
        {
            StartAnimationLoop();
        }
    }

    // --------------------------------------------------------------------------------
    // Full static rebuild (runs only when items, size, accent or theme change)
    // --------------------------------------------------------------------------------

    private void Rebuild(double width, double height)
    {
        StopAnimationLoop();
        _needsRebuild = false;
        _needsPageUpdate = false;
        _needsProgressUpdate = false;
        _builtWidth = width;
        _builtHeight = height;
        _builtLight = Light;
        _dpi = VisualTreeHelper.GetDpi(this).PixelsPerDip;
        if (_dpi <= 0) _dpi = 1.0;

        _visuals.Clear();
        _slices.Clear();
        _lastDrawnHubSelection = int.MinValue;

        var diameter = Math.Min(width, height);
        var items = Items ?? Array.Empty<RadialMenuItem>();
        if (diameter <= 0 || items.Count == 0)
            return;

        _accent = (AccentBrush as SolidColorBrush)?.Color ?? Colors.MediumSeaGreen;
        _palette = Palette.Create(_builtLight, _accent);
        _center = new Point(width * 0.5, height * 0.5);

        // Leave enough margin inside the control bounds so popped-out slice + luminous outer arc never clip.
        var outerPadding = HighlightOffset + RimGap + RimThickness + 5.0;
        _outer = Math.Max(40, diameter * 0.5 - outerPadding);
        _hubRadius = _outer * HubRatio;
        _inner = _hubRadius + Math.Clamp(diameter * 0.028, 8.0, 13.0);

        var n = items.Count;
        _sliceGap = n >= 10 ? 4.0 : n >= 8 ? 4.8 : 5.6;
        var cornerRadius = Math.Clamp(_outer * (n >= 10 ? 0.048 : 0.068), 5.0, 12.0);
        var sliceAngle = WheelGeometry.SliceAngle(n);
        var radialDepth = _outer - _inner;
        var labelRadius = (_inner + _outer) * 0.5 + Math.Clamp(radialDepth * 0.06, 4.0, 7.0);
        var maxChordWidth = 2.0 * labelRadius * Math.Sin(sliceAngle * 0.5) - _sliceGap * 1.4;
        var labelMaxWidth = Math.Clamp(Math.Min(maxChordWidth * 0.90, radialDepth * 1.45), 36.0, 150.0);
        var iconSize = Math.Clamp(Math.Min(radialDepth * 0.34, maxChordWidth * 0.42), 16.0, 38.0);
        var labelFontSize = Math.Clamp(n >= 10 ? 10.8 : n >= 8 ? 11.5 : 12.4, 10.0, 13.5);
        var centerIconSize = Math.Clamp(_hubRadius * 0.48, 20.0, 48.0);
        var centerFontSize = Math.Clamp(_hubRadius / 5.1, 11.0, 18.0);

        // Shared frozen brushes & pens for slices.
        var normalFill = CreateRadialSliceBrush(_center, _inner, _outer, _palette.SliceInner, _palette.SliceOuter);
        var selectedFill = CreateSelectedSliceBrush(_center, _inner, _outer, _accent, _builtLight);
        var normalStroke = Freeze(new Pen(_palette.SliceBorder, 1.0));
        var selectedStroke = Freeze(new Pen(_palette.SelectedBorder, 1.35));
        var emptyStroke = Freeze(new Pen(_palette.EmptyBorder, 1.0) { DashStyle = new DashStyle(new[] { 3.0, 3.0 }, 0) });

        var outerRimGlowPen = Freeze(new Pen(
            Freeze(new SolidColorBrush(Color.FromArgb(_builtLight ? (byte)0x42 : (byte)0x55, _accent.R, _accent.G, _accent.B))),
            RimThickness + 5.0)
        { StartLineCap = PenLineCap.Round, EndLineCap = PenLineCap.Round });

        var outerRimCorePen = Freeze(new Pen(
            Freeze(new SolidColorBrush(Tint(_accent, _builtLight ? 0.08 : 0.30))),
            RimThickness)
        { StartLineCap = PenLineCap.Round, EndLineCap = PenLineCap.Round });

        _progressTrackPen = Freeze(new Pen(
            Freeze(new SolidColorBrush(_builtLight ? Color.FromArgb(0x22, 0x00, 0x00, 0x00) : Color.FromArgb(0x36, 0x00, 0x00, 0x00))),
            3.5)
        { StartLineCap = PenLineCap.Round, EndLineCap = PenLineCap.Round });

        _progressGlowPen = Freeze(new Pen(
            Freeze(new SolidColorBrush(Color.FromArgb(0x50, _accent.R, _accent.G, _accent.B))),
            7.0)
        { StartLineCap = PenLineCap.Round, EndLineCap = PenLineCap.Round });

        _progressCorePen = Freeze(new Pen(
            Freeze(new SolidColorBrush(Tint(_accent, 0.35))),
            3.0)
        { StartLineCap = PenLineCap.Round, EndLineCap = PenLineCap.Round });

        _hubAccentAura = Freeze(new RadialGradientBrush
        {
            GradientOrigin = new Point(0.5, 0.5),
            Center = new Point(0.5, 0.5),
            RadiusX = 0.5,
            RadiusY = 0.5,
            GradientStops =
            {
                new GradientStop(Color.FromArgb(_builtLight ? (byte)0x22 : (byte)0x30, _accent.R, _accent.G, _accent.B), 0.0),
                new GradientStop(Color.FromArgb(0x00, _accent.R, _accent.G, _accent.B), 1.0),
            },
        });

        _cancelFormatted = CreateCancelFormattedText();

        // 1. Backdrop layer (drawn once).
        DrawBackdrop(n, sliceAngle);
        _visuals.Add(_backdropVisual);

        // 2. Build slice layers: all normal visuals first, then all selected visuals on top.
        var selectedIndex = SelectedIndex;
        for (var i = 0; i < n; i++)
        {
            var item = items[i];
            var mid = WheelGeometry.SliceCenterAngle(i, n);
            var from = mid - sliceAngle * 0.5;
            var to = mid + sliceAngle * 0.5;
            var dirX = Math.Sin(mid);
            var dirY = -Math.Cos(mid);
            var labelCenter = WheelGeometry.PointOnCircle(_center, labelRadius, mid);

            var sliceGeom = WheelGeometry.CreateRoundedSlice(_center, _inner, _outer, from, to, _sliceGap, cornerRadius);

            // Outer glowing accent rail aligned to the slice's outer arc.
            var rimPad = (_sliceGap * 0.5 + cornerRadius * 0.55) / (_outer + RimGap);
            var rimArc = WheelGeometry.CreateArc(_center, _outer + RimGap, from + rimPad, to - rimPad);

            // Pre-cache icon bitmap (zero allocation on hover!).
            var emojiBitmap = !string.IsNullOrWhiteSpace(item.Icon) ? ColorEmoji.TryCreate(item.Icon) : null;
            var displayName = item.IsEmpty && string.IsNullOrWhiteSpace(item.Name) ? EmptyText : item.Name;

            var normalText = CreateSliceText(displayName, labelMaxWidth, labelFontSize,
                item.IsEmpty ? UiRegular : UiMedium,
                item.IsEmpty ? _palette.FaintText : _palette.Text);

            var selectedText = CreateSliceText(displayName, labelMaxWidth, labelFontSize,
                item.IsEmpty ? UiMedium : UiSemiBold,
                item.IsEmpty ? _palette.DimText : _palette.SelectedText);

            var selectedTextShadow = item.IsEmpty
                ? null
                : CreateSliceText(displayName, labelMaxWidth, labelFontSize, UiSemiBold, _palette.SelectedTextShadow);

            var hubText = CreateHubText(item.IsEmpty ? EmptyText : item.Name, _hubRadius * 1.48, centerFontSize,
                item.IsEmpty ? _palette.DimText : _palette.Text);

            var move = new TranslateTransform();

            var normalVisual = new DrawingVisual { Transform = move };
            using (var dc = normalVisual.RenderOpen())
            {
                dc.DrawGeometry(item.IsEmpty ? _palette.EmptyFill : normalFill,
                    item.IsEmpty ? emptyStroke : normalStroke,
                    sliceGeom);

                DrawSliceContent(dc, item, emojiBitmap, normalText, null, labelCenter, iconSize,
                    isSelected: false, _palette.Text, _palette.FaintText);
            }

            var selectedVisual = new DrawingVisual { Transform = move, Opacity = 0 };
            using (var dc = selectedVisual.RenderOpen())
            {
                if (!item.IsEmpty)
                {
                    // Soft 2-pass luminous outer rail + vibrant glass slice fill.
                    dc.DrawGeometry(null, outerRimGlowPen, rimArc);
                    dc.DrawGeometry(null, outerRimCorePen, rimArc);
                    dc.DrawGeometry(selectedFill, selectedStroke, sliceGeom);
                }
                else
                {
                    dc.DrawGeometry(_palette.EmptySelectedFill, selectedStroke, sliceGeom);
                }

                // Slightly enlarged icon on selected state for crisp tactile pop.
                DrawSliceContent(dc, item, emojiBitmap, selectedText, selectedTextShadow, labelCenter, iconSize * 1.10,
                    isSelected: true, _palette.SelectedText, _palette.DimText);
            }

            _slices.Add(new SliceLayer(normalVisual, selectedVisual, move, dirX, dirY, from, to,
                item.IsEmpty, emojiBitmap, item.Icon, hubText, centerIconSize));
        }

        for (var i = 0; i < _slices.Count; i++)
            _visuals.Add(_slices[i].NormalVisual);
        for (var i = 0; i < _slices.Count; i++)
            _visuals.Add(_slices[i].SelectedVisual);

        // 3. Progress layer (above slices).
        _visuals.Add(_progressVisual);

        // 4. Center hub base + page indicator + compass pointer + dynamic preview.
        DrawHubBase();
        _visuals.Add(_hubBaseVisual);
        _visuals.Add(_hubPageVisual);

        DrawPointerVisual();
        _visuals.Add(_pointerVisual);
        _visuals.Add(_hubDynamicVisual);

        // Apply initial state immediately (no stale lag on first frame or RenderTargetBitmap snapshot).
        SnapSliceWeights();
        RedrawPageIndicator();
        RedrawHubDynamic();
        OnPointerOffsetChanged();
        ApplyPointerTransform();
        RedrawProgress(force: true);
    }

    private void DrawBackdrop(int sliceCount, double sliceAngle)
    {
        using var dc = _backdropVisual.RenderOpen();

        // Soft ambient grounding shadow (fast radial gradient, zero shader overhead).
        var haloRadius = _outer + HighlightOffset + RimGap + RimThickness + 4.0;
        var haloBrush = Freeze(new RadialGradientBrush
        {
            GradientOrigin = new Point(0.5, 0.5),
            Center = new Point(0.5, 0.5),
            RadiusX = 0.5,
            RadiusY = 0.5,
            GradientStops =
            {
                new GradientStop(Color.FromArgb(_builtLight ? (byte)0x26 : (byte)0xA8, 0x05, 0x06, 0x0A), 0.72),
                new GradientStop(Color.FromArgb(_builtLight ? (byte)0x14 : (byte)0x58, 0x05, 0x06, 0x0A), 0.88),
                new GradientStop(Color.FromArgb(0x00, 0x05, 0x06, 0x0A), 1.0),
            },
        });
        dc.DrawEllipse(haloBrush, null, _center, haloRadius, haloRadius);

        // Frosted base disc tucked neatly right behind the slices (doesn't clash with popped-out slice).
        var baseDiscRadius = _outer + 2.5;
        var discBrush = Freeze(new RadialGradientBrush
        {
            GradientOrigin = new Point(0.5, 0.5),
            Center = new Point(0.5, 0.5),
            RadiusX = 0.5,
            RadiusY = 0.5,
            GradientStops =
            {
                new GradientStop(_palette.DiscInner, 0.25),
                new GradientStop(_palette.DiscOuter, 1.0),
            },
        });
        var discStroke = Freeze(new Pen(_palette.DiscBorder, 1.0));
        dc.DrawEllipse(discBrush, discStroke, _center, baseDiscRadius, baseDiscRadius);

        // Subtle precision tick marks around the outer perimeter aligned with slice dividers.
        var tickPen = Freeze(new Pen(_palette.TickBrush, 1.0) { StartLineCap = PenLineCap.Round, EndLineCap = PenLineCap.Round });
        for (var i = 0; i < sliceCount; i++)
        {
            var dividerAngle = WheelGeometry.SliceCenterAngle(i, sliceCount) - sliceAngle * 0.5;
            var p1 = WheelGeometry.PointOnCircle(_center, _outer + 4.5, dividerAngle);
            var p2 = WheelGeometry.PointOnCircle(_center, _outer + 8.0, dividerAngle);
            dc.DrawLine(tickPen, p1, p2);
        }
    }

    private void DrawSliceContent(DrawingContext dc, RadialMenuItem item, ImageSource? emojiImage,
        FormattedText labelText, FormattedText? labelShadow, Point center, double iconSize,
        bool isSelected, Brush activeTextBrush, Brush mutedBrush)
    {
        var hasCustomIcon = !string.IsNullOrWhiteSpace(item.Icon);
        var showFallbackGlyph = !item.IsEmpty && !hasCustomIcon;
        var hasIcon = hasCustomIcon || showFallbackGlyph;

        var spacing = hasIcon ? 3.5 : 0.0;
        var iconBlockHeight = hasIcon ? iconSize : 0.0;
        var totalHeight = iconBlockHeight + spacing + labelText.Height;
        var topY = center.Y - totalHeight * 0.5;

        if (hasIcon)
        {
            var iconCenterY = topY + iconSize * 0.5;
            if (emojiImage is not null)
            {
                var rect = new Rect(center.X - iconSize * 0.5, topY, iconSize, iconSize);
                if (item.IsEmpty)
                {
                    dc.PushOpacity(0.42);
                    dc.DrawImage(emojiImage, rect);
                    dc.Pop();
                }
                else
                {
                    dc.DrawImage(emojiImage, rect);
                }
            }
            else if (hasCustomIcon)
            {
                var glyph = new FormattedText(item.Icon!, CultureInfo.CurrentUICulture, FlowDirection.LeftToRight,
                    EmojiFace, iconSize * 0.78, item.IsEmpty ? mutedBrush : activeTextBrush, _dpi);
                dc.DrawText(glyph, new Point(center.X - glyph.Width * 0.5, iconCenterY - glyph.Height * 0.5));
            }
            else
            {
                // Minimalist music note glyph for sounds without an emoji so cards stay visually balanced.
                var noteBrush = isSelected
                    ? Freeze(new SolidColorBrush(Color.FromArgb(0xE8, 0xFF, 0xFF, 0xFF)))
                    : mutedBrush;
                var note = new FormattedText("\uE8D6", CultureInfo.CurrentUICulture, FlowDirection.LeftToRight,
                    IconFace, iconSize * 0.62, noteBrush, _dpi);
                dc.DrawText(note, new Point(center.X - note.Width * 0.5, iconCenterY - note.Height * 0.5));
            }
        }

        // FormattedText with TextAlignment.Center uses origin.X as the left edge of MaxTextWidth.
        var textOrigin = new Point(center.X - labelText.MaxTextWidth * 0.5, topY + iconBlockHeight + spacing);
        if (labelShadow is not null)
            dc.DrawText(labelShadow, new Point(textOrigin.X, textOrigin.Y + 1.0));
        dc.DrawText(labelText, textOrigin);
    }

    private void DrawHubBase()
    {
        using var dc = _hubBaseVisual.RenderOpen();

        // Soft drop shadow around hub separating it from the slice ring.
        var hubShadow = Freeze(new RadialGradientBrush
        {
            Center = new Point(0.5, 0.5),
            GradientOrigin = new Point(0.5, 0.5),
            RadiusX = 0.5,
            RadiusY = 0.5,
            GradientStops =
            {
                new GradientStop(Color.FromArgb(_builtLight ? (byte)0x26 : (byte)0x88, 0x00, 0x00, 0x00), 0.75),
                new GradientStop(Color.FromArgb(0x00, 0x00, 0x00, 0x00), 1.0),
            },
        });
        dc.DrawEllipse(hubShadow, null, _center, _hubRadius + 10.0, _hubRadius + 10.0);

        // Frosted obsidian / porcelain core.
        var hubFill = Freeze(new RadialGradientBrush
        {
            Center = new Point(0.5, 0.38),
            GradientOrigin = new Point(0.5, 0.35),
            RadiusX = 0.65,
            RadiusY = 0.65,
            GradientStops =
            {
                new GradientStop(_palette.HubInner, 0.0),
                new GradientStop(_palette.HubOuter, 1.0),
            },
        });
        var hubRimPen = Freeze(new Pen(_palette.HubBorder, 1.5));
        dc.DrawEllipse(hubFill, hubRimPen, _center, _hubRadius, _hubRadius);

        // Subtle inner glass highlight ring.
        var innerRingPen = Freeze(new Pen(_palette.HubInnerHighlight, 1.0));
        dc.DrawEllipse(null, innerRingPen, _center, _hubRadius - 2.0, _hubRadius - 2.0);
    }

    private void DrawPointerVisual()
    {
        _pointerRotate.CenterX = _center.X;
        _pointerRotate.CenterY = _center.Y;

        using var dc = _pointerVisual.RenderOpen();

        // Precision compass arc along the hub rim centred on 12 o'clock (rotated via _pointerRotate).
        var halfSweep = 21.0 * Math.PI / 180.0;
        var arcRadius = _hubRadius + 0.5;
        var arcGeom = WheelGeometry.CreateArc(_center, arcRadius, -halfSweep, halfSweep);

        var glowPen = Freeze(new Pen(
            Freeze(new SolidColorBrush(Color.FromArgb(_builtLight ? (byte)0x48 : (byte)0x5C, _accent.R, _accent.G, _accent.B))),
            7.5)
        { StartLineCap = PenLineCap.Round, EndLineCap = PenLineCap.Round });

        var corePen = Freeze(new Pen(
            Freeze(new SolidColorBrush(Tint(_accent, _builtLight ? 0.06 : 0.32))),
            3.0)
        { StartLineCap = PenLineCap.Round, EndLineCap = PenLineCap.Round });

        dc.DrawGeometry(null, glowPen, arcGeom);
        dc.DrawGeometry(null, corePen, arcGeom);

        // Sleek outward-pointing micro-chevron at 12 o'clock on the hub rim.
        var tipY = _center.Y - _hubRadius - 7.0;
        var baseY = _center.Y - _hubRadius - 1.5;
        var halfW = 4.6;
        var pointerGeom = new StreamGeometry();
        using (var ctx = pointerGeom.Open())
        {
            ctx.BeginFigure(new Point(_center.X, tipY), isFilled: true, isClosed: true);
            ctx.LineTo(new Point(_center.X + halfW, baseY), true, false);
            ctx.LineTo(new Point(_center.X - halfW, baseY), true, false);
        }
        pointerGeom.Freeze();

        var tipBrush = Freeze(new SolidColorBrush(Tint(_accent, _builtLight ? 0.05 : 0.36)));
        dc.DrawGeometry(tipBrush, null, pointerGeom);
    }

    private void RedrawPageIndicator()
    {
        _needsPageUpdate = false;
        using var dc = _hubPageVisual.RenderOpen();

        if (_hubRadius <= 0)
            return;

        var pageText = PageText;
        var pageCount = PageCount;
        var hasText = !string.IsNullOrEmpty(pageText);
        var hasDots = pageCount > 1;
        if (!hasText && !hasDots)
            return;

        var baseY = _center.Y + _hubRadius * 0.56;
        var fontSize = Math.Clamp(_hubRadius / 7.8, 9.5, 11.8);

        if (hasText)
        {
            var iconBitmap = !string.IsNullOrWhiteSpace(PageIcon) ? ColorEmoji.TryCreate(PageIcon!) : null;
            var iconDim = iconBitmap is not null ? fontSize + 2.5 : 0.0;
            var gap = iconBitmap is not null ? 4.0 : 0.0;
            var maxTextW = Math.Max(20.0, _hubRadius * 1.18 - iconDim - gap);

            var ft = new FormattedText(pageText!, CultureInfo.CurrentUICulture, FlowDirection.LeftToRight,
                UiMedium, fontSize, _palette.DimText, _dpi)
            {
                MaxTextWidth = maxTextW,
                MaxLineCount = 1,
                Trimming = TextTrimming.CharacterEllipsis,
            };

            var totalW = iconDim + gap + ft.Width;
            var startX = _center.X - totalW * 0.5;
            var lineH = Math.Max(iconDim, ft.Height);

            if (iconBitmap is not null)
                dc.DrawImage(iconBitmap, new Rect(startX, baseY + (lineH - iconDim) * 0.5, iconDim, iconDim));

            dc.DrawText(ft, new Point(startX + iconDim + gap, baseY + (lineH - ft.Height) * 0.5));
            baseY += lineH + 4.5;
        }

        if (hasDots)
        {
            var shown = Math.Min(pageCount, 9);
            var current = pageCount <= 9
                ? Math.Clamp(PageIndex, 0, shown - 1)
                : (int)Math.Round(Math.Clamp(PageIndex, 0, pageCount - 1) * (shown - 1) / (double)(pageCount - 1));

            const double activeW = 14.0;
            const double idleW = 4.5;
            const double dotH = 4.5;
            const double dotGap = 4.0;
            var totalDotsW = (shown - 1) * idleW + activeW + (shown - 1) * dotGap;
            var x = _center.X - totalDotsW * 0.5;
            var activeBrush = Freeze(new SolidColorBrush(Tint(_accent, _builtLight ? 0.0 : 0.16)));

            for (var i = 0; i < shown; i++)
            {
                var w = i == current ? activeW : idleW;
                dc.DrawRoundedRectangle(i == current ? activeBrush : _palette.FaintText, null,
                    new Rect(x, baseY, w, dotH), dotH * 0.5, dotH * 0.5);
                x += w + dotGap;
            }
        }
    }

    private void RedrawHubDynamic()
    {
        var selected = SelectedIndex;
        if (selected == _lastDrawnHubSelection)
            return;
        _lastDrawnHubSelection = selected;

        using var dc = _hubDynamicVisual.RenderOpen();
        if (_hubRadius <= 0)
            return;

        var hasBottomMeta = !string.IsNullOrEmpty(PageText) || PageCount > 1;
        var verticalCenter = _center.Y - (hasBottomMeta ? _hubRadius * 0.14 : 0.0);

        if (selected >= 0 && selected < _slices.Count)
        {
            var slice = _slices[selected];

            // Soft luminous accent aura inside the hub when hovering a real sound.
            if (!slice.IsEmpty && _hubAccentAura is not null)
                dc.DrawEllipse(_hubAccentAura, null, _center, _hubRadius - 2.0, _hubRadius - 2.0);

            var hasIcon = !slice.IsEmpty && (slice.EmojiBitmap is not null || !string.IsNullOrWhiteSpace(slice.RawIcon));
            var iconDim = hasIcon ? slice.HubIconSize : 0.0;
            var gap = hasIcon ? 5.0 : 0.0;
            var totalH = iconDim + gap + slice.HubText.Height;
            var topY = verticalCenter - totalH * 0.5;

            if (hasIcon)
            {
                if (slice.EmojiBitmap is not null)
                {
                    dc.DrawImage(slice.EmojiBitmap,
                        new Rect(_center.X - iconDim * 0.5, topY, iconDim, iconDim));
                }
                else
                {
                    var glyph = new FormattedText(slice.RawIcon!, CultureInfo.CurrentUICulture, FlowDirection.LeftToRight,
                        EmojiFace, iconDim * 0.80, _palette.Text, _dpi);
                    dc.DrawText(glyph, new Point(_center.X - glyph.Width * 0.5, topY + (iconDim - glyph.Height) * 0.5));
                }
            }

            dc.DrawText(slice.HubText, new Point(_center.X - slice.HubText.MaxTextWidth * 0.5, topY + iconDim + gap));
        }
        else
        {
            // Dead zone state: subtle inner ring + clean minimalist cancel cross + CancelText centred inside.
            var deadR = Math.Clamp(DeadZoneRadius, 22.0, _hubRadius - 10.0);
            var deadCenter = new Point(_center.X, verticalCenter);
            var deadPen = Freeze(new Pen(_palette.DeadRingBrush, 1.0) { DashStyle = new DashStyle(new[] { 2.0, 3.0 }, 0) });
            dc.DrawEllipse(null, deadPen, deadCenter, deadR, deadR);

            var crossSize = Math.Clamp(_hubRadius * 0.095, 4.5, 7.5);
            var crossPen = Freeze(new Pen(_palette.DimText, 1.6) { StartLineCap = PenLineCap.Round, EndLineCap = PenLineCap.Round });
            var textH = _cancelFormatted?.Height ?? 0.0;
            const double gap = 4.0;
            var totalH = crossSize * 2.0 + gap + textH;
            var crossCenterY = verticalCenter - totalH * 0.5 + crossSize;

            dc.DrawLine(crossPen, new Point(_center.X - crossSize, crossCenterY - crossSize), new Point(_center.X + crossSize, crossCenterY + crossSize));
            dc.DrawLine(crossPen, new Point(_center.X + crossSize, crossCenterY - crossSize), new Point(_center.X - crossSize, crossCenterY + crossSize));

            if (_cancelFormatted is not null)
            {
                dc.DrawText(_cancelFormatted,
                    new Point(_center.X - _cancelFormatted.MaxTextWidth * 0.5, crossCenterY + crossSize + gap));
            }
        }
    }

    private void RedrawProgress(bool force)
    {
        _needsProgressUpdate = false;
        var values = Progress;

        var anyChanged = force;
        var anyVisible = false;
        for (var i = 0; i < _slices.Count; i++)
        {
            var slice = _slices[i];
            var p = values is not null && i < values.Count && !slice.IsEmpty ? values[i] : 0.0;
            if (p > 0)
            {
                p = Math.Clamp(p, 0.03, 1.0);
                anyVisible = true;
            }
            else
            {
                p = 0.0;
            }

            if (Math.Abs(p - slice.LastProgress) >= 0.004 || Math.Abs(slice.LastProgressWeight - slice.Weight) >= 0.002)
            {
                slice.LastProgress = p;
                slice.LastProgressWeight = slice.Weight;
                anyChanged = true;
            }
        }

        if (!anyChanged)
            return;

        using var dc = _progressVisual.RenderOpen();
        if (!anyVisible || _progressTrackPen is null || _progressGlowPen is null || _progressCorePen is null)
            return;

        var trackRadius = _inner + 5.0;
        var padAngle = (_sliceGap * 0.5 + 5.5) / trackRadius;

        for (var i = 0; i < _slices.Count; i++)
        {
            var slice = _slices[i];
            var p = slice.LastProgress;
            if (p <= 0)
                continue;

            var start = slice.From + padAngle;
            var end = slice.To - padAngle;
            if (end <= start + 0.01)
                continue;

            // Follow the slice's pop-out transform so the progress bar stays locked onto the card.
            var offsetCenter = new Point(_center.X + slice.Move.X, _center.Y + slice.Move.Y);
            var fullTrack = WheelGeometry.CreateArc(offsetCenter, trackRadius, start, end);
            var activeArc = WheelGeometry.CreateArc(offsetCenter, trackRadius, start, start + (end - start) * p);

            dc.DrawGeometry(null, _progressTrackPen, fullTrack);
            dc.DrawGeometry(null, _progressGlowPen, activeArc);
            dc.DrawGeometry(null, _progressCorePen, activeArc);
        }
    }

    // --------------------------------------------------------------------------------
    // Zero-allocation exponential damping animation loop (auto-sleeps when settled)
    // --------------------------------------------------------------------------------

    private void StartAnimationLoop()
    {
        if (_isAnimating)
            return;
        _isAnimating = true;
        _lastTick = Stopwatch.GetTimestamp();
        CompositionTarget.Rendering += OnAnimationFrame;
    }

    private void StopAnimationLoop()
    {
        if (!_isAnimating)
            return;
        _isAnimating = false;
        CompositionTarget.Rendering -= OnAnimationFrame;
    }

    private void OnAnimationFrame(object? sender, EventArgs e)
    {
        var now = Stopwatch.GetTimestamp();
        var dt = (now - _lastTick) / (double)Stopwatch.Frequency;
        _lastTick = now;
        if (dt <= 0)
            return;
        if (dt > 0.05)
            dt = 0.05;

        var stillMoving = false;
        var anyPlayingMoved = false;
        var selected = SelectedIndex;

        var sliceAlpha = 1.0 - Math.Exp(-SliceHoverSpeed * dt);
        for (var i = 0; i < _slices.Count; i++)
        {
            var s = _slices[i];
            var target = i == selected ? 1.0 : 0.0;
            var diff = target - s.Weight;
            if (Math.Abs(diff) < 0.002)
            {
                if (s.Weight != target)
                {
                    s.Weight = target;
                    ApplySliceVisualWeight(s);
                    if (s.LastProgress > 0)
                        anyPlayingMoved = true;
                }
                continue;
            }

            s.Weight += diff * sliceAlpha;
            ApplySliceVisualWeight(s);
            stillMoving = true;
            if (s.LastProgress > 0)
                anyPlayingMoved = true;
        }

        // Smooth compass pointer rotation (shortest angular path) & opacity.
        var opDiff = _targetPointerOpacity - _currentPointerOpacity;
        if (Math.Abs(opDiff) < 0.003)
        {
            _currentPointerOpacity = _targetPointerOpacity;
        }
        else
        {
            _currentPointerOpacity += opDiff * (1.0 - Math.Exp(-PointerOpacitySpeed * dt));
            stillMoving = true;
        }

        if (_hasPointerAngle)
        {
            var angleDiff = ShortestAngleDelta(_currentPointerAngle, _targetPointerAngle);
            if (Math.Abs(angleDiff) < 0.15)
            {
                _currentPointerAngle = _targetPointerAngle;
            }
            else
            {
                _currentPointerAngle += angleDiff * (1.0 - Math.Exp(-PointerAngleSpeed * dt));
                stillMoving = true;
            }
        }

        ApplyPointerTransform();

        if (anyPlayingMoved)
            RedrawProgress(force: false);

        if (!stillMoving)
            StopAnimationLoop();
    }

    private void SnapSliceWeights()
    {
        var selected = SelectedIndex;
        for (var i = 0; i < _slices.Count; i++)
        {
            var s = _slices[i];
            s.Weight = i == selected ? 1.0 : 0.0;
            ApplySliceVisualWeight(s);
        }
    }

    private static void ApplySliceVisualWeight(SliceLayer s)
    {
        var w = s.Weight;
        s.SelectedVisual.Opacity = w;
        // Keep base slightly dimmed underneath while fading so anti-aliased edges never flash.
        s.NormalVisual.Opacity = 1.0 - w * 0.85;
        var offset = HighlightOffset * w;
        s.Move.X = s.DirX * offset;
        s.Move.Y = s.DirY * offset;
    }

    private void ApplyPointerTransform()
    {
        _pointerVisual.Opacity = _currentPointerOpacity;
        _pointerRotate.Angle = _currentPointerAngle;
    }

    // --------------------------------------------------------------------------------
    // Helpers
    // --------------------------------------------------------------------------------

    private FormattedText CreateSliceText(string text, double maxWidth, double fontSize, Typeface typeface, Brush brush) =>
        new(text, CultureInfo.CurrentUICulture, FlowDirection.LeftToRight, typeface, fontSize, brush, _dpi)
        {
            MaxTextWidth = Math.Max(20, maxWidth),
            MaxLineCount = 2,
            TextAlignment = TextAlignment.Center,
            Trimming = TextTrimming.CharacterEllipsis,
        };

    private FormattedText CreateHubText(string text, double maxWidth, double fontSize, Brush brush) =>
        new(text, CultureInfo.CurrentUICulture, FlowDirection.LeftToRight, UiSemiBold, fontSize, brush, _dpi)
        {
            MaxTextWidth = Math.Max(24, maxWidth),
            MaxLineCount = 2,
            TextAlignment = TextAlignment.Center,
            Trimming = TextTrimming.CharacterEllipsis,
        };

    private FormattedText CreateCancelFormattedText() =>
        new(CancelText ?? "İptal", CultureInfo.CurrentUICulture, FlowDirection.LeftToRight,
            UiMedium, Math.Clamp(_hubRadius / 6.2, 10.5, 14.0), _palette.DimText, _dpi)
        {
            MaxTextWidth = Math.Max(30, _hubRadius * 1.4),
            MaxLineCount = 1,
            TextAlignment = TextAlignment.Center,
            Trimming = TextTrimming.CharacterEllipsis,
        };

    private static RadialGradientBrush CreateRadialSliceBrush(Point center, double inner, double outer, Color innerColor, Color outerColor) =>
        Freeze(new RadialGradientBrush
        {
            MappingMode = BrushMappingMode.Absolute,
            Center = center,
            GradientOrigin = center,
            RadiusX = outer,
            RadiusY = outer,
            GradientStops =
            {
                new GradientStop(innerColor, inner / outer),
                new GradientStop(outerColor, 1.0),
            },
        });

    private static RadialGradientBrush CreateSelectedSliceBrush(Point center, double inner, double outer, Color accent, bool light) =>
        Freeze(new RadialGradientBrush
        {
            MappingMode = BrushMappingMode.Absolute,
            Center = center,
            GradientOrigin = center,
            RadiusX = outer,
            RadiusY = outer,
            GradientStops =
            {
                new GradientStop(WithAlpha(Shade(accent, light ? 0.82 : 0.48), 0xEC), inner / outer),
                new GradientStop(WithAlpha(Shade(accent, light ? 0.94 : 0.82), 0xF5), (inner / outer + 1.0) * 0.55),
                new GradientStop(WithAlpha(Tint(accent, light ? 0.08 : 0.16), 0xFA), 1.0),
            },
        });

    private static double ShortestAngleDelta(double fromDeg, double toDeg)
    {
        var diff = (toDeg - fromDeg) % 360.0;
        if (diff > 180.0) diff -= 360.0;
        else if (diff < -180.0) diff += 360.0;
        return diff;
    }

    private static Color WithAlpha(Color c, byte a) => Color.FromArgb(a, c.R, c.G, c.B);

    private static Color Shade(Color c, double factor) =>
        Color.FromRgb((byte)Math.Clamp(c.R * factor, 0, 255),
                      (byte)Math.Clamp(c.G * factor, 0, 255),
                      (byte)Math.Clamp(c.B * factor, 0, 255));

    private static Color Tint(Color c, double amount) =>
        Color.FromRgb((byte)Math.Clamp(c.R + (255 - c.R) * amount, 0, 255),
                      (byte)Math.Clamp(c.G + (255 - c.G) * amount, 0, 255),
                      (byte)Math.Clamp(c.B + (255 - c.B) * amount, 0, 255));

    private static T Freeze<T>(T value) where T : Freezable
    {
        value.Freeze();
        return value;
    }

    private sealed class SliceLayer(
        DrawingVisual normalVisual,
        DrawingVisual selectedVisual,
        TranslateTransform move,
        double dirX,
        double dirY,
        double from,
        double to,
        bool isEmpty,
        ImageSource? emojiBitmap,
        string? rawIcon,
        FormattedText hubText,
        double hubIconSize)
    {
        public DrawingVisual NormalVisual { get; } = normalVisual;
        public DrawingVisual SelectedVisual { get; } = selectedVisual;
        public TranslateTransform Move { get; } = move;
        public double DirX { get; } = dirX;
        public double DirY { get; } = dirY;
        public double From { get; } = from;
        public double To { get; } = to;
        public bool IsEmpty { get; } = isEmpty;
        public ImageSource? EmojiBitmap { get; } = emojiBitmap;
        public string? RawIcon { get; } = rawIcon;
        public FormattedText HubText { get; } = hubText;
        public double HubIconSize { get; } = hubIconSize;
        public double Weight { get; set; }
        public double LastProgress { get; set; }
        public double LastProgressWeight { get; set; } = -1;
    }

    private readonly record struct Palette(
        Color DiscInner,
        Color DiscOuter,
        Brush DiscBorder,
        Color SliceInner,
        Color SliceOuter,
        Brush SliceBorder,
        Brush SelectedBorder,
        Brush EmptyFill,
        Brush EmptySelectedFill,
        Brush EmptyBorder,
        Color HubInner,
        Color HubOuter,
        Brush HubBorder,
        Brush HubInnerHighlight,
        Brush DeadRingBrush,
        Brush TickBrush,
        Brush Text,
        Brush DimText,
        Brush FaintText,
        Brush SelectedText,
        Brush SelectedTextShadow)
    {
        public static Palette Create(bool light, Color accent)
        {
            var ink = light ? Color.FromRgb(0x16, 0x19, 0x22) : Color.FromRgb(0xF3, 0xF5, 0xFA);
            return new Palette(
                DiscInner: light ? Color.FromArgb(0xDC, 0xF2, 0xF4, 0xF9) : Color.FromArgb(0xD8, 0x10, 0x12, 0x1A),
                DiscOuter: light ? Color.FromArgb(0xDC, 0xE2, 0xE6, 0xF0) : Color.FromArgb(0xD8, 0x09, 0x0B, 0x10),
                DiscBorder: Freeze(new SolidColorBrush(light ? Color.FromArgb(0x28, 0x00, 0x00, 0x00) : Color.FromArgb(0x22, 0xFF, 0xFF, 0xFF))),
                SliceInner: light ? Color.FromArgb(0xFA, 0xFF, 0xFF, 0xFF) : Color.FromArgb(0xF2, 0x1C, 0x20, 0x2B),
                SliceOuter: light ? Color.FromArgb(0xF2, 0xED, 0xF0, 0xF6) : Color.FromArgb(0xF4, 0x25, 0x2A, 0x38),
                SliceBorder: Freeze(new SolidColorBrush(light ? Color.FromArgb(0x1E, 0x00, 0x00, 0x00) : Color.FromArgb(0x20, 0xFF, 0xFF, 0xFF))),
                SelectedBorder: Freeze(new SolidColorBrush(light ? Color.FromArgb(0x88, 0xFF, 0xFF, 0xFF) : Color.FromArgb(0x90, Tint(accent, 0.55).R, Tint(accent, 0.55).G, Tint(accent, 0.55).B))),
                EmptyFill: Freeze(new SolidColorBrush(light ? Color.FromArgb(0x88, 0xE6, 0xEA, 0xF2) : Color.FromArgb(0x78, 0x14, 0x17, 0x20))),
                EmptySelectedFill: Freeze(new SolidColorBrush(light ? Color.FromArgb(0xB0, 0xDC, 0xE1, 0xEC) : Color.FromArgb(0xA0, 0x1E, 0x22, 0x2E))),
                EmptyBorder: Freeze(new SolidColorBrush(light ? Color.FromArgb(0x32, 0x00, 0x00, 0x00) : Color.FromArgb(0x2A, 0xFF, 0xFF, 0xFF))),
                HubInner: light ? Color.FromArgb(0xFC, 0xFF, 0xFF, 0xFF) : Color.FromArgb(0xFC, 0x1C, 0x20, 0x2B),
                HubOuter: light ? Color.FromArgb(0xFC, 0xEA, 0xEE, 0xF6) : Color.FromArgb(0xFC, 0x11, 0x14, 0x1C),
                HubBorder: Freeze(new SolidColorBrush(Color.FromArgb(light ? (byte)0x55 : (byte)0x62, accent.R, accent.G, accent.B))),
                HubInnerHighlight: Freeze(new SolidColorBrush(light ? Color.FromArgb(0x90, 0xFF, 0xFF, 0xFF) : Color.FromArgb(0x18, 0xFF, 0xFF, 0xFF))),
                DeadRingBrush: Freeze(new SolidColorBrush(Color.FromArgb(0x40, ink.R, ink.G, ink.B))),
                TickBrush: Freeze(new SolidColorBrush(light ? Color.FromArgb(0x30, 0x00, 0x00, 0x00) : Color.FromArgb(0x28, 0xFF, 0xFF, 0xFF))),
                Text: Freeze(new SolidColorBrush(ink)),
                DimText: Freeze(new SolidColorBrush(Color.FromArgb(0x96, ink.R, ink.G, ink.B))),
                FaintText: Freeze(new SolidColorBrush(Color.FromArgb(0x52, ink.R, ink.G, ink.B))),
                SelectedText: Brushes.White,
                SelectedTextShadow: Freeze(new SolidColorBrush(Color.FromArgb(0x58, 0x00, 0x00, 0x00))));
        }
    }
}
