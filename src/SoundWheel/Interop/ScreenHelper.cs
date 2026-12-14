using static SoundWheel.Interop.NativeMethods;

namespace SoundWheel.Interop;

/// <summary>Cursor, monitor and DPI helpers working in physical screen pixels.</summary>
internal static class ScreenHelper
{
    /// <summary>Current cursor position in physical pixels.</summary>
    public static POINT GetCursorPosition()
    {
        GetCursorPos(out var p);
        return p;
    }

    /// <summary>Bounds (physical pixels) and scale factor (1.0 = 96 DPI) of the monitor containing <paramref name="point"/>.</summary>
    public static (RECT Bounds, double Scale) GetMonitorAt(POINT point) => GetAreaAt(point, workArea: false);

    /// <summary>Work area (excluding taskbar, in physical pixels) and scale factor of the monitor containing <paramref name="point"/>.</summary>
    public static (RECT Bounds, double Scale) GetWorkAreaAt(POINT point) => GetAreaAt(point, workArea: true);

    private static (RECT Bounds, double Scale) GetAreaAt(POINT point, bool workArea)
    {
        var monitor = MonitorFromPoint(point, MONITOR_DEFAULTTONEAREST);
        var info = new MONITORINFO { cbSize = System.Runtime.InteropServices.Marshal.SizeOf<MONITORINFO>() };
        if (!GetMonitorInfo(monitor, ref info))
        {
            info.rcMonitor = new RECT { Left = 0, Top = 0, Right = 1920, Bottom = 1080 };
            info.rcWork = info.rcMonitor;
        }

        double scale = 1.0;
        try
        {
            if (GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, out var dpiX, out _) == 0 && dpiX > 0)
                scale = dpiX / 96.0;
        }
        catch (DllNotFoundException)
        {
            // shcore.dll is missing only on very old Windows versions; assume 100 %.
        }

        return (workArea ? info.rcWork : info.rcMonitor, scale);
    }
}
