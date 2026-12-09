using System.IO;
using System.Text.Json;
using System.Text.Json.Serialization;
using System.Windows.Threading;
using SoundWheel.Models;

namespace SoundWheel.Services;

/// <summary>
/// Loads and saves <see cref="AppSettings"/>. Every change is written shortly after it
/// happens (debounced, atomic: temp file + replace, previous file kept as .bak), so there is
/// no Save button and nothing is lost when the app is closed.
/// </summary>
public sealed class SettingsStore
{
    public static readonly string DefaultDirectory = Path.Combine(
        Environment.GetFolderPath(Environment.SpecialFolder.ApplicationData), "SoundWheel Lite");

    internal static readonly JsonSerializerOptions Json = new()
    {
        WriteIndented = true,
        PropertyNameCaseInsensitive = true,
        ReadCommentHandling = JsonCommentHandling.Skip,
        AllowTrailingCommas = true,
        DefaultIgnoreCondition = JsonIgnoreCondition.WhenWritingNull,
    };

    private readonly string _path;
    private DispatcherTimer? _saveTimer;

    public SettingsStore(string? directory = null)
    {
        Directory = directory ?? DefaultDirectory;
        _path = Path.Combine(Directory, "settings.json");
    }

    public string Directory { get; }

    public AppSettings Current { get; private set; } = new();

    public AppSettings Load()
    {
        try
        {
            if (File.Exists(_path))
                Current = JsonSerializer.Deserialize<AppSettings>(File.ReadAllText(_path), Json) ?? new AppSettings();
        }
        catch (Exception ex) when (ex is JsonException or IOException or UnauthorizedAccessException)
        {
            Log.Error("Settings could not be read; starting with defaults", ex);
            TryBackupBroken();
            Current = new AppSettings();
        }
        Current.Normalize();
        return Current;
    }

    /// <summary>Writes the settings a moment later (several changes in a row are written once).</summary>
    public void SaveSoon()
    {
        if (Dispatcher.FromThread(Thread.CurrentThread) is null)
        {
            SaveNow();
            return;
        }
        _saveTimer ??= new DispatcherTimer(TimeSpan.FromMilliseconds(400), DispatcherPriority.Background,
            (_, _) => { _saveTimer!.Stop(); SaveNow(); }, Dispatcher.CurrentDispatcher);
        _saveTimer.Stop();
        _saveTimer.Start();
    }

    /// <summary>Writes the settings now (also used when the app exits).</summary>
    public void SaveNow()
    {
        _saveTimer?.Stop();
        try
        {
            System.IO.Directory.CreateDirectory(Directory);
            Current.Normalize();
            var tmp = _path + ".tmp";
            File.WriteAllText(tmp, JsonSerializer.Serialize(Current, Json));
            if (File.Exists(_path))
                File.Replace(tmp, _path, _path + ".bak", ignoreMetadataErrors: true);
            else
                File.Move(tmp, _path);
        }
        catch (Exception ex) when (ex is IOException or UnauthorizedAccessException)
        {
            Log.Error("Settings could not be saved", ex);
        }
    }

    private void TryBackupBroken()
    {
        try
        {
            File.Copy(_path, Path.Combine(Directory, $"settings.broken-{DateTime.Now:yyyyMMdd-HHmmss}.json"), overwrite: true);
        }
        catch (Exception ex) when (ex is IOException or UnauthorizedAccessException)
        {
            Log.Warn("Could not keep the broken settings file", ex);
        }
    }
}
