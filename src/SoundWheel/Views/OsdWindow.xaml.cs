using System.Windows;
using System.Windows.Interop;
using System.Windows.Media.Animation;
using System.Windows.Threading;
using SoundWheel.Interop;
using SoundWheel.ViewModels;
using static SoundWheel.Interop.NativeMethods;

namespace SoundWheel.Views;

/// <summary>
/// Brief click-through on-screen toast shown in the bottom-right corner of the active monitor.
/// Never steals focus (WS_EX_NOACTIVATE) and passes all mouse clicks straight through
/// (WS_EX_TRANSPARENT), using physical pixel SetWindowPos just like <see cref="WheelWindow"/>.
/// </summary>
public partial class OsdWindow : Window
{
    private const int WS_EX_TRANSPARENT = 0x00000020;

    private readonly DispatcherTimer _hideTimer;
    private int _token;
    private bool _disposed;

    public OsdWindow()
    {
        InitializeComponent();
        SourceInitialized += OnSourceInitialized;
        _hideTimer = new DispatcherTimer(TimeSpan.FromMilliseconds(1800), DispatcherPriority.Normal, (_, _) => FadeOut(), Dispatcher);
        _hideTimer.Stop();
    }

    public IntPtr Handle { get; private set; }

    public void EnsureCreated() => Handle = new WindowInteropHelper(this).EnsureHandle();

    private void OnSourceInitialized(object? sender, EventArgs e)
    {
        Handle = new WindowInteropHelper(this).Handle;
        var ex = GetWindowLongPtr(Handle, GWL_EXSTYLE).ToInt64();
        ex |= WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT;
        SetWindowLongPtr(Handle, GWL_EXSTYLE, new IntPtr(ex));
    }

    public void ShowToast(string text, string? icon = null, string? accentColor = null)
    {
        if (_disposed || string.IsNullOrWhiteSpace(text))
            return;
        if (!Dispatcher.CheckAccess())
        {
            Dispatcher.BeginInvoke(() => ShowToast(text, icon, accentColor));
            return;
        }

        _token++;
        _hideTimer.Stop();

        MessageText.Text = text;
        if (!string.IsNullOrWhiteSpace(icon))
        {
            IconText.Text = icon;
            IconText.Visibility = Visibility.Visible;
        }
        else
        {
            IconText.Visibility = Visibility.Collapsed;
        }
        if (!string.IsNullOrWhiteSpace(accentColor))
            AccentDot.Fill = WheelViewModel.ParseBrush(accentColor);

        EnsureCreated();

        // Measure desired size in DIP before showing so SetWindowPos places it accurately even on first toast.
        RootBorder.Measure(new Size(420, 120));
        var desired = RootBorder.DesiredSize;
        var wDip = Math.Max(140, Math.Ceiling(desired.Width));
        var hDip = Math.Max(56, Math.Ceiling(desired.Height));
        Width = wDip;
        Height = hDip;

        var cursor = ScreenHelper.GetCursorPosition();
        var (bounds, scale) = ScreenHelper.GetWorkAreaAt(cursor);
        var wPx = (int)Math.Round(wDip * scale);
        var hPx = (int)Math.Round(hDip * scale);
        var marginX = (int)Math.Round(2 * scale);
        var marginY = (int)Math.Round(2 * scale);
        var x = Math.Max(bounds.Left, bounds.Right - wPx - marginX);
        var y = Math.Max(bounds.Top, bounds.Bottom - hPx - marginY);

        Left = x / scale;
        Top = y / scale;

        if (!IsVisible)
            Show(); // ShowActivated=False -> SW_SHOWNOACTIVATE

        // SetWindowPos twice for multi-DPI safety (same approach as WheelWindow).
        const uint flags = SWP_NOACTIVATE | SWP_SHOWWINDOW;
        SetWindowPos(Handle, HWND_TOPMOST, x, y, wPx, hPx, flags);
        SetWindowPos(Handle, HWND_TOPMOST, x, y, wPx, hPx, flags);

        RootBorder.BeginAnimation(OpacityProperty, new DoubleAnimation(1.0, TimeSpan.FromMilliseconds(120))
        {
            EasingFunction = new CubicEase { EasingMode = EasingMode.EaseOut },
        });
        _hideTimer.Start();
    }

    private void FadeOut()
    {
        _hideTimer.Stop();
        if (_disposed || !IsVisible)
            return;
        var token = _token;
        var anim = new DoubleAnimation(0.0, TimeSpan.FromMilliseconds(220))
        {
            EasingFunction = new CubicEase { EasingMode = EasingMode.EaseIn },
        };
        anim.Completed += (_, _) =>
        {
            if (_token == token && !_disposed)
                Hide();
        };
        RootBorder.BeginAnimation(OpacityProperty, anim);
    }

    public void Dispose()
    {
        if (_disposed)
            return;
        _disposed = true;
        _hideTimer.Stop();
        Close();
    }
}
