using Microsoft.Win32;

namespace SoundWheel.Services;

/// <summary>
/// "Start with Windows": a value under the current user's Run key
/// (<c>HKCU\Software\Microsoft\Windows\CurrentVersion\Run</c>). No administrator
/// rights needed; the registry value itself is the setting, so turning it off in
/// Task Manager → Startup apps is reflected here too.
/// </summary>
public static class StartupService
{
    public const string AutostartArgument = "--autostart";

    private const string RunKey = @"Software\Microsoft\Windows\CurrentVersion\Run";
    private const string ApprovedKey = @"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";
    private const string ValueName = "SoundWheel Lite";

    /// <summary>The command line written to the Run key.</summary>
    public static string Command => $"\"{Environment.ProcessPath}\" {AutostartArgument}";

    /// <summary>True when SoundWheel starts with Windows (and was not disabled in Task Manager).</summary>
    public static bool IsEnabled
    {
        get
        {
            try
            {
                using var run = Registry.CurrentUser.OpenSubKey(RunKey);
                if (run?.GetValue(ValueName) is not string)
                    return false;

                // Task Manager keeps its own on/off flag: first byte 2 (or 6) = on, 3 = off.
                using var approved = Registry.CurrentUser.OpenSubKey(ApprovedKey);
                return approved?.GetValue(ValueName) is not byte[] { Length: > 0 } flags || (flags[0] & 1) == 0;
            }
            catch (Exception ex)
            {
                Log.Warn("Could not read the autostart setting", ex);
                return false;
            }
        }
    }

    public static void SetEnabled(bool enabled)
    {
        try
        {
            using var run = Registry.CurrentUser.CreateSubKey(RunKey, writable: true);
            if (enabled)
            {
                run.SetValue(ValueName, Command);
                // Clear a "disabled in Task Manager" flag, otherwise Windows keeps ignoring it.
                using var approved = Registry.CurrentUser.OpenSubKey(ApprovedKey, writable: true);
                approved?.DeleteValue(ValueName, throwOnMissingValue: false);
            }
            else
            {
                run.DeleteValue(ValueName, throwOnMissingValue: false);
            }
            Log.Info($"Start with Windows: {enabled}");
        }
        catch (Exception ex)
        {
            Log.Warn("Could not change the autostart setting", ex);
        }
    }

    /// <summary>Points an existing entry at the current exe (after the app was moved or updated).</summary>
    public static void RefreshPath()
    {
        try
        {
            using var run = Registry.CurrentUser.OpenSubKey(RunKey, writable: true);
            if (run?.GetValue(ValueName) is string current && !string.Equals(current, Command, StringComparison.OrdinalIgnoreCase))
            {
                run.SetValue(ValueName, Command);
                Log.Info("Updated the autostart path");
            }
        }
        catch (Exception ex)
        {
            Log.Warn("Could not update the autostart path", ex);
        }
    }
}
