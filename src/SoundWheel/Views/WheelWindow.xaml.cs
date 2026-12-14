using System.Windows;
using System.Windows.Interop;
using System.Windows.Media.Animation;
using SoundWheel.Interop;
using static SoundWheel.Interop.NativeMethods;

namespace SoundWheel.Views;

/// <summary>
/// Transparent, borderless, always-on-top, click-through overlay that hosts the
/// wheel. It never takes focus (WS_EX_NOACTIVATE) and does not appear in Alt+Tab
/// (WS_EX_TOOLWINDOW), so the game in the foreground keeps keyboard focus.
/// </summary>
public partial class WheelWindow : Window
{
    /// <summary>Extra space around the wheel for the ambient halo and pop-out slice.</summary>
    public const double ShadowMargin = 24;

    private static readonly Duration OpenDuration = TimeSpan.FromMilliseconds(105);
    private static readonly Duration CloseDuration = TimeSpan.FromMilliseconds(80);
    private static readonly Duration PageDuration = TimeSpan.FromMilliseconds(140);
    private static readonly IEasingFunction EaseOut = Freeze(new CubicEase { EasingMode = EasingMode.EaseOut });
    private static readonly IEasingFunction EaseIn = Freeze(new CubicEase { EasingMode = EasingMode.EaseIn });

    private static T Freeze<T>(T value) where T : Freezable
    {
        value.Freeze();
        return value;
    }

    private int _animationToken;
    private bool _captureFocus;
    private IntPtr _previousForeground;

    public WheelWindow()
    {
        InitializeComponent();
        SourceInitialized += OnSourceInitialized;
    }

    /// <summary>Native window handle (created on construction).</summary>
    public IntPtr Handle { get; private set; }

    /// <summary>True between <see cref="ShowAt"/> and <see cref="HideAnimated"/>.</summary>
    public bool IsOpen { get; private set; }

    /// <summary>Creates the native window without showing it.</summary>
    public void EnsureCreated() => Handle = new WindowInteropHelper(this).EnsureHandle();

    /// <summary>
    /// Shows the overlay centred on <paramref name="cursor"/> (physical pixels),
    /// clamped so it stays on the monitor, and plays the open animation.
    /// </summary>
    /// <param name="wheelSize">Wheel diameter in DIP.</param>
    /// <param name="captureFocus">
    /// When true, temporarily takes foreground focus so games using Raw Input or DirectInput
    /// do not receive clicks/keys while the wheel is open, and restores focus on close.
    /// </param>
    internal void ShowAt(POINT cursor, double wheelSize, bool captureFocus = false)
    {
        var sizeDip = wheelSize + 2 * ShadowMargin;
        if (Width != sizeDip) Width = sizeDip;
        if (Height != sizeDip) Height = sizeDip;

        var (bounds, scale) = ScreenHelper.GetMonitorAt(cursor);
        var sizePx = (int)Math.Round(sizeDip * scale);
        var x = Math.Clamp(cursor.X - sizePx / 2, bounds.Left, Math.Max(bounds.Left, bounds.Right - sizePx));
        var y = Math.Clamp(cursor.Y - sizePx / 2, bounds.Top, Math.Max(bounds.Top, bounds.Bottom - sizePx));

        if (captureFocus)
        {
            var fg = GetForegroundWindow();
            if (fg != Handle)
                _previousForeground = fg;
            _captureFocus = true;
            SetNoActivate(false);
        }
        else
        {
            _captureFocus = false;
            _previousForeground = IntPtr.Zero;
            SetNoActivate(true);
        }

        if (!IsVisible)
            Show(); // ShowActivated=False -> SW_SHOWNOACTIVATE

        // Position in physical pixels. Called twice: the first move may cross into a
        // monitor with another DPI, after which WPF resizes the window.
        var flags = captureFocus ? SWP_SHOWWINDOW : (SWP_NOACTIVATE | SWP_SHOWWINDOW);
        SetWindowPos(Handle, HWND_TOPMOST, x, y, sizePx, sizePx, flags);
        SetWindowPos(Handle, HWND_TOPMOST, x, y, sizePx, sizePx, flags);

        if (captureFocus)
            TakeForegroundFocus();

        IsOpen = true;
        Animate(toOpacity: 1, toScale: 1, OpenDuration, hideWhenDone: false);
    }

    /// <summary>Continuous, flicker-free dial turn when switching wheel pages (interruptible on rapid scroll).</summary>
    public void AnimatePageChange(int direction)
    {
        var sign = Math.Sign(direction);
        if (sign == 0)
            sign = 1;

        var fromAngle = Math.Clamp(MenuRotation.Angle - 14 * sign, -28, 28);
        MenuRotation.BeginAnimation(System.Windows.Media.RotateTransform.AngleProperty,
            new DoubleAnimation(fromAngle, 0, PageDuration) { EasingFunction = EaseOut });
    }

    /// <summary>Plays the close animation and hides the window afterwards.</summary>
    public void HideAnimated()
    {
        if (!IsOpen)
            return;
        IsOpen = false;
        RestoreFocus();
        Animate(toOpacity: 0, toScale: 0.92, CloseDuration, hideWhenDone: true);
    }

    protected override void OnClosed(EventArgs e)
    {
        RestoreFocus();
        base.OnClosed(e);
    }

    private void SetNoActivate(bool noActivate)
    {
        if (Handle == IntPtr.Zero)
            return;
        var style = (long)GetWindowLongPtr(Handle, GWL_EXSTYLE);
        var updated = noActivate ? (style | WS_EX_NOACTIVATE) : (style & ~WS_EX_NOACTIVATE);
        if (updated != style)
            SetWindowLongPtr(Handle, GWL_EXSTYLE, (IntPtr)updated);
    }

    private void TakeForegroundFocus()
    {
        if (Handle == IntPtr.Zero || SetForegroundWindow(Handle))
            return;

        var fg = GetForegroundWindow();
        if (fg == IntPtr.Zero || fg == Handle)
            return;
        var fgThread = GetWindowThreadProcessId(fg, out _);
        var myThread = GetCurrentThreadId();
        if (fgThread == 0 || fgThread == myThread)
            return;

        var attached = AttachThreadInput(myThread, fgThread, true);
        try
        {
            SetForegroundWindow(Handle);
        }
        finally
        {
            if (attached)
                AttachThreadInput(myThread, fgThread, false);
        }
    }

    private void RestoreFocus()
    {
        if (!_captureFocus)
            return;
        _captureFocus = false;
        SetNoActivate(true);

        var prev = _previousForeground;
        _previousForeground = IntPtr.Zero;
        if (prev != IntPtr.Zero && prev != Handle && IsWindow(prev))
            SetForegroundWindow(prev);
    }

    private void Animate(double toOpacity, double toScale, Duration duration, bool hideWhenDone)
    {
        var token = ++_animationToken;
        var ease = hideWhenDone ? EaseIn : EaseOut;

        if (!hideWhenDone)
        {
            // Always start the open animation from the "closed" state.
            Root.BeginAnimation(OpacityProperty, null);
            RootScale.BeginAnimation(System.Windows.Media.ScaleTransform.ScaleXProperty, null);
            RootScale.BeginAnimation(System.Windows.Media.ScaleTransform.ScaleYProperty, null);
            MenuRotation.BeginAnimation(System.Windows.Media.RotateTransform.AngleProperty, null);
            MenuScale.BeginAnimation(System.Windows.Media.ScaleTransform.ScaleXProperty, null);
            MenuScale.BeginAnimation(System.Windows.Media.ScaleTransform.ScaleYProperty, null);
            MenuRotation.Angle = 0;
            MenuScale.ScaleX = MenuScale.ScaleY = 1;
            Root.Opacity = 0;
            RootScale.ScaleX = RootScale.ScaleY = 0.88;
        }

        var opacity = new DoubleAnimation(toOpacity, duration) { EasingFunction = ease };
        var scale = new DoubleAnimation(toScale, duration) { EasingFunction = ease };

        if (hideWhenDone)
        {
            opacity.Completed += (_, _) =>
            {
                // Ignore if the wheel was reopened while closing.
                if (token == _animationToken && !IsOpen)
                    Hide();
            };
        }

        Root.BeginAnimation(OpacityProperty, opacity);
        RootScale.BeginAnimation(System.Windows.Media.ScaleTransform.ScaleXProperty, scale);
        RootScale.BeginAnimation(System.Windows.Media.ScaleTransform.ScaleYProperty, scale);
    }

    private void OnSourceInitialized(object? sender, EventArgs e)
    {
        Handle = new WindowInteropHelper(this).Handle;

        var style = (long)GetWindowLongPtr(Handle, GWL_EXSTYLE);
        style |= WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_TRANSPARENT | WS_EX_LAYERED | WS_EX_TOPMOST;
        SetWindowLongPtr(Handle, GWL_EXSTYLE, (IntPtr)style);

        HwndSource.FromHwnd(Handle)?.AddHook(WndProc);
    }

    private IntPtr WndProc(IntPtr hwnd, int msg, IntPtr wParam, IntPtr lParam, ref bool handled)
    {
        if (msg == WM_MOUSEACTIVATE && !_captureFocus)
        {
            handled = true;
            return (IntPtr)MA_NOACTIVATE;
        }
        return IntPtr.Zero;
    }
}
