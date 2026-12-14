using System.IO;
using System.Runtime.InteropServices;
using System.Windows;
using System.Windows.Media;
using System.Windows.Media.Imaging;
using Microsoft.Win32;

namespace SoundWheel.Services;

/// <summary>
/// Gives the app its own Windows identity (AppUserModelID) with a name and the logo, so
/// notifications and the taskbar always show the current green logo. Without it Windows
/// keys them on the exe path and keeps showing whatever icon it cached first.
/// <para>
/// Writes only per-user data: <c>HKCU\Software\Classes\AppUserModelId\SoundWheel.Lite</c>
/// (DisplayName, IconUri) and <c>icon.png</c> in the app's data folder.
/// </para>
/// </summary>
public static class AppIdentity
{
    public const string AppId = "SoundWheel.Lite";
    private const string KeyPath = @"Software\Classes\AppUserModelId\" + AppId;

    /// <summary>Call once at start, before any window or tray icon exists.</summary>
    public static void Apply(string dataDirectory)
    {
        try
        {
            var icon = WriteIcon(dataDirectory);
            using (var key = Registry.CurrentUser.CreateSubKey(KeyPath))
            {
                key.SetValue("DisplayName", "SoundWheel");
                if (icon is not null)
                    key.SetValue("IconUri", icon);
                key.SetValue("IconBackgroundColor", "FF16A34A");
            }
        }
        catch (Exception ex)
        {
            Log.Warn("App identity could not be registered", ex);
        }

        var hr = SetCurrentProcessExplicitAppUserModelID(AppId);
        if (hr != 0)
            Log.Warn($"SetCurrentProcessExplicitAppUserModelID failed (0x{hr:X8})");
    }

    /// <summary>Renders the logo to icon.png (rewritten only when it changed). Null on failure.</summary>
    private static string? WriteIcon(string dataDirectory)
    {
        if (Application.Current?.TryFindResource("LogoImage") is not DrawingImage logo)
            return null;
        const int size = 256;
        var visual = new DrawingVisual();
        using (var dc = visual.RenderOpen())
        {
            dc.PushTransform(new ScaleTransform(size / logo.Width, size / logo.Height));
            dc.DrawDrawing(logo.Drawing);
            dc.Pop();
        }
        var bitmap = new RenderTargetBitmap(size, size, 96, 96, PixelFormats.Pbgra32);
        bitmap.Render(visual);
        var encoder = new PngBitmapEncoder();
        encoder.Frames.Add(BitmapFrame.Create(bitmap));
        using var memory = new MemoryStream();
        encoder.Save(memory);
        var bytes = memory.ToArray();

        Directory.CreateDirectory(dataDirectory);
        var path = Path.Combine(dataDirectory, "icon.png");
        if (!File.Exists(path) || !File.ReadAllBytes(path).AsSpan().SequenceEqual(bytes))
            File.WriteAllBytes(path, bytes);
        return path;
    }

    [DllImport("shell32.dll", CharSet = CharSet.Unicode)]
    private static extern int SetCurrentProcessExplicitAppUserModelID(string appId);
}
