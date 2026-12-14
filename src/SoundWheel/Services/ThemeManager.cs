using System.Windows;
using Microsoft.Win32;

namespace SoundWheel.Services;

/// <summary>
/// Light or dark look. "system" (the default) follows the Windows setting
/// "Choose your app mode" and switches live when it changes; "light" and "dark" fix it.
/// Switching replaces the palette dictionary (Themes/Dark.xaml or Light.xaml); the UI
/// looks its colours up dynamically, the wheel and the tray menu read <see cref="IsLight"/>.
/// </summary>
public static class ThemeManager
{
    public const string System = "system";
    public const string Light = "light";
    public const string Dark = "dark";

    private static bool _watching;

    /// <summary>The light palette is in use.</summary>
    public static bool IsLight { get; private set; }

    /// <summary>"system", "light" or "dark".</summary>
    public static string Mode { get; private set; } = System;

    /// <summary>Raised on the UI thread after the palette changed.</summary>
    public static event Action? Changed;

    public static string Normalize(string? mode) => mode?.Trim().ToLowerInvariant() switch
    {
        Light => Light,
        Dark => Dark,
        _ => System,
    };

    /// <summary>Windows' app mode: true when apps should be light.</summary>
    public static bool WindowsUsesLight()
    {
        try
        {
            using var key = Registry.CurrentUser.OpenSubKey(@"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize");
            return key?.GetValue("AppsUseLightTheme") is int value && value != 0;
        }
        catch (Exception)
        {
            return false;
        }
    }

    public static bool Resolve(string mode) => mode == Light || (mode == System && WindowsUsesLight());

    /// <summary>Puts the palette of <paramref name="mode"/> in place (no-op when it already is).</summary>
    public static void Apply(string? mode)
    {
        Mode = Normalize(mode);
        var light = Resolve(Mode);
        var app = Application.Current;
        if (app is null)
            return;

        var dictionaries = app.Resources.MergedDictionaries;
        var index = -1;
        for (var i = 0; i < dictionaries.Count; i++)
        {
            var source = dictionaries[i].Source?.OriginalString ?? string.Empty;
            if (source.EndsWith("Dark.xaml", StringComparison.OrdinalIgnoreCase) || source.EndsWith("Light.xaml", StringComparison.OrdinalIgnoreCase))
            {
                index = i;
                break;
            }
        }
        var current = index >= 0 && dictionaries[index].Source!.OriginalString.EndsWith("Light.xaml", StringComparison.OrdinalIgnoreCase);
        if (index >= 0 && current == light)
        {
            IsLight = light;
            return;
        }

        var palette = new ResourceDictionary
        {
            Source = new Uri($"pack://application:,,,/SoundWheel;component/Themes/{(light ? "Light" : "Dark")}.xaml"),
        };
        if (index >= 0)
            dictionaries[index] = palette;
        else
            dictionaries.Insert(0, palette);
        IsLight = light;
        Changed?.Invoke();
    }

    /// <summary>Follows changes of the Windows app mode while <see cref="Mode"/> is "system".</summary>
    public static void WatchWindows()
    {
        if (_watching)
            return;
        _watching = true;
        SystemEvents.UserPreferenceChanged += (_, e) =>
        {
            if (Mode != System || e.Category != UserPreferenceCategory.General)
                return;
            Application.Current?.Dispatcher.BeginInvoke(() => Apply(System));
        };
    }
}
