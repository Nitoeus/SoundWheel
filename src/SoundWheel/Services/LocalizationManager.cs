using System.Globalization;
using System.Windows;

namespace SoundWheel.Services;

/// <summary>
/// Live Turkish / English UI language switcher. "system" (the default) follows the Windows
/// UI language (Turkish on Turkish Windows, English on all other locales). Switching swaps
/// <c>Themes/Strings.tr.xaml</c> and <c>Themes/Strings.en.xaml</c> in <c>Application.Current.Resources</c>
/// so all <c>{DynamicResource S_*}</c> bindings update immediately without restarting.
/// </summary>
public static class LocalizationManager
{
    public const string System = "system";
    public const string Turkish = "tr";
    public const string English = "en";

    /// <summary>True when English is currently active; false when Turkish is active.</summary>
    public static bool IsEnglish { get; private set; }

    /// <summary>"system", "tr" or "en".</summary>
    public static string Mode { get; private set; } = System;

    /// <summary>Raised on the UI thread after the active language changed.</summary>
    public static event Action? Changed;

    public static string Normalize(string? mode) => mode?.Trim().ToLowerInvariant() switch
    {
        Turkish => Turkish,
        English => English,
        _ => System,
    };

    /// <summary>True when the Windows UI culture is not Turkish (English fallback).</summary>
    public static bool SystemPrefersEnglish(CultureInfo? culture = null)
    {
        var c = culture ?? CultureInfo.CurrentUICulture;
        return !string.Equals(c.TwoLetterISOLanguageName, "tr", StringComparison.OrdinalIgnoreCase);
    }

    public static bool ResolveIsEnglish(string mode, CultureInfo? culture = null) =>
        mode == English || (mode == System && SystemPrefersEnglish(culture));

    /// <summary>Returns <paramref name="en"/> when English is active, otherwise <paramref name="tr"/>.</summary>
    public static string T(string tr, string en) => IsEnglish ? en : tr;

    public static void Apply(string? mode)
    {
        Mode = Normalize(mode);
        var english = ResolveIsEnglish(Mode);
        var prev = IsEnglish;
        IsEnglish = english;

        var app = Application.Current;
        if (app is null)
        {
            if (prev != english)
                Changed?.Invoke();
            return;
        }

        var dictionaries = app.Resources.MergedDictionaries;
        var index = -1;
        for (var i = 0; i < dictionaries.Count; i++)
        {
            var source = dictionaries[i].Source?.OriginalString ?? string.Empty;
            if (source.EndsWith("Strings.tr.xaml", StringComparison.OrdinalIgnoreCase)
                || source.EndsWith("Strings.en.xaml", StringComparison.OrdinalIgnoreCase))
            {
                index = i;
                break;
            }
        }

        var currentIsEn = index >= 0 && dictionaries[index].Source!.OriginalString.EndsWith("Strings.en.xaml", StringComparison.OrdinalIgnoreCase);
        if (index >= 0 && currentIsEn == english)
        {
            if (prev != english)
                Changed?.Invoke();
            return;
        }

        var dict = new ResourceDictionary
        {
            Source = new Uri($"pack://application:,,,/SoundWheel;component/Themes/Strings.{(english ? "en" : "tr")}.xaml"),
        };
        if (index >= 0)
            dictionaries[index] = dict;
        else
            dictionaries.Add(dict);

        Changed?.Invoke();
    }
}
