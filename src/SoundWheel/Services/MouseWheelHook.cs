using System.ComponentModel;
using System.Runtime.InteropServices;
using System.Windows.Threading;
using static SoundWheel.Interop.NativeMethods;

namespace SoundWheel.Services;

/// <summary>
/// Reports mouse-wheel notches while the wheel overlay is open and keeps them away
/// from the foreground application (so a game does not switch weapons when the user
/// flips pages). A right click while the wheel is open cancels it; the click is
/// swallowed as well. Installed only between <see cref="Start"/> and <see cref="Stop"/>.
/// <para>
/// Note: games that read the wheel through Raw Input still see the movement;
/// a low-level hook can only block the classic <c>WM_MOUSEWHEEL</c> messages.
/// </para>
/// </summary>
public sealed class MouseWheelHook : IDisposable
{
    [Flags]
    private enum SwallowedButtons
    {
        None = 0,
        Left = 1,
        Right = 2,
        Middle = 4,
        X1 = 8,
        X2 = 16,
    }

    private readonly Dispatcher _dispatcher;
    private readonly LowLevelMouseProc _proc; // kept alive for the native hook
    private IntPtr _hook;
    private int _accumulated;
    private SwallowedButtons _swallowedButtons;
    private bool _stopRequested;
    private volatile bool _blockAllButtons;
    private int _session;

    public MouseWheelHook(Dispatcher dispatcher)
    {
        _dispatcher = dispatcher;
        _proc = HookCallback;
    }

    /// <summary>
    /// Whole notches scrolled: positive = away from the user ("up"), negative = towards ("down").
    /// Raised on the UI thread. High-resolution wheels are accumulated to full notches.
    /// </summary>
    public event Action<int>? Scrolled;

    /// <summary>Raised on the dispatcher thread when the right button is pressed (cancel).</summary>
    public event Action? RightClicked;

    /// <summary>
    /// Raised on the dispatcher thread when <see cref="BlockAllButtons"/> swallows a mouse move,
    /// reporting the delta relative to <see cref="FrozenOrigin"/> (fallback when Raw Input is absent).
    /// </summary>
    public event Action<int, int>? BlockedMouseMoved;

    /// <summary>
    /// When true, mouse movement, left/middle/X mouse buttons and horizontal wheel events are
    /// also swallowed while active (in addition to scroll wheel and right click).
    /// </summary>
    public bool BlockAllButtons
    {
        get => _blockAllButtons;
        set => _blockAllButtons = value;
    }

    /// <summary>Cursor position (physical pixels) captured when blocking began.</summary>
    internal POINT FrozenOrigin { get; set; }

    public bool IsActive => _hook != IntPtr.Zero;

    public void Start()
    {
        _session++;
        _stopRequested = false;
        if (_hook != IntPtr.Zero)
            return;
        _accumulated = 0;
        _swallowedButtons = SwallowedButtons.None;
        _hook = SetWindowsHookExMouse(WH_MOUSE_LL, _proc, GetModuleHandle(null), 0);
        if (_hook == IntPtr.Zero)
            Log.Warn("Mouse hook could not be installed; page switching is unavailable", new Win32Exception(Marshal.GetLastWin32Error()));
    }

    public void Stop()
    {
        if (_hook == IntPtr.Zero)
            return;
        if (_swallowedButtons != SwallowedButtons.None)
        {
            // Wait for any swallowed button to be released so the game does not get a lone "up".
            _stopRequested = true;
            return;
        }
        _stopRequested = false;
        if (!UnhookWindowsHookEx(_hook))
            Log.Warn("Removing the mouse hook failed", new Win32Exception(Marshal.GetLastWin32Error()));
        _hook = IntPtr.Zero;
    }

    public void Dispose()
    {
        _swallowedButtons = SwallowedButtons.None;
        Stop();
    }

    private IntPtr HookCallback(int nCode, IntPtr wParam, IntPtr lParam)
    {
        try
        {
            if (nCode >= 0 && HandleMouseMessage((int)wParam, Marshal.PtrToStructure<MSLLHOOKSTRUCT>(lParam)))
                return (IntPtr)1;
        }
        catch (Exception ex)
        {
            Log.Error("Mouse hook callback failed", ex);
        }

        return CallNextHookEx(_hook, nCode, wParam, lParam);
    }

    /// <returns>True if the mouse event must be swallowed.</returns>
    internal bool HandleMouseMessage(int message, MSLLHOOKSTRUCT data)
    {
        var injected = (data.flags & LLMHF_INJECTED) != 0;

        if (message == WM_MOUSEMOVE && !injected && !_stopRequested && _blockAllButtons)
        {
            var dx = data.pt.X - FrozenOrigin.X;
            var dy = data.pt.Y - FrozenOrigin.Y;
            if (dx != 0 || dy != 0)
            {
                var handler = BlockedMouseMoved;
                if (handler is not null)
                    _dispatcher.BeginInvoke(() => handler(dx, dy));
            }
            return true; // keep the cursor frozen and prevent mouse movement from reaching the game
        }

        if (message == WM_MOUSEWHEEL && !injected && !_stopRequested)
        {
            _accumulated += (short)(data.mouseData >> 16);
            var notches = _accumulated / WHEEL_DELTA;
            if (notches != 0)
            {
                _accumulated -= notches * WHEEL_DELTA;
                var handler = Scrolled;
                if (handler is not null)
                    _dispatcher.BeginInvoke(() => handler(notches));
            }
            return true; // swallow while the wheel is open
        }

        if (message == WM_MOUSEHWHEEL && !injected && !_stopRequested && _blockAllButtons)
            return true;

        if (message == WM_RBUTTONDOWN && !injected && !_stopRequested)
        {
            // Right click cancels the wheel. The game sees neither the press nor
            // the release (the hook stays installed until the release arrives).
            _swallowedButtons |= SwallowedButtons.Right;
            var handler = RightClicked;
            if (handler is not null)
                _dispatcher.BeginInvoke(handler);
            return true;
        }

        if (!injected && !_stopRequested && _blockAllButtons)
        {
            var downButton = message switch
            {
                WM_LBUTTONDOWN => SwallowedButtons.Left,
                WM_MBUTTONDOWN => SwallowedButtons.Middle,
                WM_XBUTTONDOWN => (data.mouseData >> 16) switch
                {
                    1 => SwallowedButtons.X1,
                    2 => SwallowedButtons.X2,
                    _ => SwallowedButtons.None,
                },
                _ => SwallowedButtons.None,
            };
            if (downButton != SwallowedButtons.None)
            {
                _swallowedButtons |= downButton;
                return true;
            }
        }

        var upButton = message switch
        {
            WM_LBUTTONUP => SwallowedButtons.Left,
            WM_RBUTTONUP => SwallowedButtons.Right,
            WM_MBUTTONUP => SwallowedButtons.Middle,
            WM_XBUTTONUP => (data.mouseData >> 16) switch
            {
                1 => SwallowedButtons.X1,
                2 => SwallowedButtons.X2,
                _ => SwallowedButtons.None,
            },
            _ => SwallowedButtons.None,
        };

        if (upButton != SwallowedButtons.None && (_swallowedButtons & upButton) != 0)
        {
            _swallowedButtons &= ~upButton;
            if (_swallowedButtons == SwallowedButtons.None && _stopRequested)
            {
                var session = _session;
                _dispatcher.BeginInvoke(() =>
                {
                    if (_session == session && _stopRequested)
                        Stop();
                });
            }
            return true;
        }

        return false;
    }
}
