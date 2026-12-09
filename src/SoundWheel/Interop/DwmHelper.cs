using System.Runtime.InteropServices;
using System.Windows;
using System.Windows.Interop;
using static SoundWheel.Interop.NativeMethods;

namespace SoundWheel.Interop;

/// <summary>
/// Windows 11 window chrome: dark title bar in the app's own colour, rounded corners.
/// Every call is best effort; older Windows versions simply ignore unknown attributes.
/// </summary>
internal static class DwmHelper
{
    /// <summary>Title bar (light or dark) whose colour matches the window background.</summary>
    public static void ApplyTitleBar(Window window, bool dark, System.Windows.Media.Color caption, System.Windows.Media.Color border)
    {
        void Apply()
        {
            var hwnd = new WindowInteropHelper(window).Handle;
            if (hwnd == IntPtr.Zero)
                return;
            Set(hwnd, DWMWA_USE_IMMERSIVE_DARK_MODE, dark ? 1 : 0);
            Set(hwnd, DWMWA_CAPTION_COLOR, ToColorRef(caption));
            Set(hwnd, DWMWA_BORDER_COLOR, ToColorRef(border));
        }

        if (new WindowInteropHelper(window).Handle != IntPtr.Zero)
            Apply();
        else
            window.SourceInitialized += (_, _) => Apply();
    }

    /// <summary>Rounded corners and a border colour for a popup (e.g. the tray menu).</summary>
    public static void RoundPopup(IntPtr hwnd, System.Drawing.Color border)
    {
        if (hwnd == IntPtr.Zero)
            return;
        Set(hwnd, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND);
        Set(hwnd, DWMWA_BORDER_COLOR, border.R | (border.G << 8) | (border.B << 16));
    }

    private static int ToColorRef(System.Windows.Media.Color c) => c.R | (c.G << 8) | (c.B << 16);

    private static void Set(IntPtr hwnd, int attribute, int value)
    {
        try
        {
            DwmSetWindowAttribute(hwnd, attribute, ref value, Marshal.SizeOf<int>());
        }
        catch (DllNotFoundException)
        {
        }
        catch (EntryPointNotFoundException)
        {
        }
    }
}
