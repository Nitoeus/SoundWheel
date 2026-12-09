using System.IO;
using SoundWheel.Models;

namespace SoundWheel.Services.Audio;

/// <summary>
/// Copies added sound files into the app's own data folder, so a sound keeps working
/// after the original (e.g. in Downloads) is moved or deleted.
/// </summary>
public static class SoundImporter
{
    public const string FolderName = "Sounds";

    /// <summary>
    /// Returns the path to use for <paramref name="source"/>: a copy inside <paramref name="dataDirectory"/>\Sounds.
    /// Files already inside the data folder (clips, earlier imports) are used as they are.
    /// The same file added again reuses its earlier copy. If copying fails, the original path is returned.
    /// </summary>
    public static string Import(string source, string dataDirectory)
    {
        var full = Path.GetFullPath(source);
        var dataRoot = Path.TrimEndingDirectorySeparator(Path.GetFullPath(dataDirectory)) + Path.DirectorySeparatorChar;
        if (full.StartsWith(dataRoot, StringComparison.OrdinalIgnoreCase))
            return full;

        try
        {
            var folder = Path.Combine(dataDirectory, FolderName);
            Directory.CreateDirectory(folder);
            var length = new FileInfo(full).Length;
            var stem = Path.GetFileNameWithoutExtension(full);
            var ext = Path.GetExtension(full);
            var target = Path.Combine(folder, stem + ext);
            for (var i = 2; File.Exists(target); i++)
            {
                if (new FileInfo(target).Length == length && SameContent(full, target))
                    return Path.GetFullPath(target);
                target = Path.Combine(folder, $"{stem} ({i}){ext}");
            }
            File.Copy(full, target);
            return Path.GetFullPath(target);
        }
        catch (Exception ex) when (ex is IOException or UnauthorizedAccessException or NotSupportedException)
        {
            Log.Warn($"Sound could not be copied into the data folder, keeping original path: {full}", ex);
            return full;
        }
    }

    /// <summary>
    /// Copies every existing sound that still lives outside the data folder into it and updates its path.
    /// A missing file is pointed at its earlier copy in the data folder when one exists; otherwise it is left alone.
    /// Returns how many sound paths changed.
    /// </summary>
    public static int ImportAll(AppSettings settings, string dataDirectory)
    {
        var done = new Dictionary<string, string>(StringComparer.OrdinalIgnoreCase);
        var changed = 0;
        foreach (var sound in settings.Boards.SelectMany(b => b.Sounds))
        {
            if (string.IsNullOrWhiteSpace(sound.Path))
                continue;
            string full;
            try { full = Path.GetFullPath(sound.Path); }
            catch (Exception ex) when (ex is ArgumentException or NotSupportedException or PathTooLongException) { continue; }
            if (!done.TryGetValue(full, out var stored))
            {
                if (File.Exists(full))
                    stored = Import(full, dataDirectory);
                else
                {
                    // Original is gone, but an earlier run may already have copied it: use that copy.
                    var copy = Path.GetFullPath(Path.Combine(dataDirectory, FolderName, Path.GetFileName(full)));
                    if (!File.Exists(copy))
                        continue;
                    stored = copy;
                }
                done[full] = stored;
            }
            if (!string.Equals(stored, sound.Path, StringComparison.OrdinalIgnoreCase))
            {
                sound.Path = stored;
                changed++;
            }
        }
        if (changed > 0)
            Log.Info($"Copied {changed} existing sound(s) into the data folder");
        return changed;
    }

    private static bool SameContent(string a, string b)
    {
        using var fa = File.OpenRead(a);
        using var fb = File.OpenRead(b);
        var ba = new byte[81920];
        var bb = new byte[81920];
        while (true)
        {
            var na = fa.ReadAtLeast(ba, ba.Length, throwOnEndOfStream: false);
            var nb = fb.ReadAtLeast(bb, bb.Length, throwOnEndOfStream: false);
            if (na != nb || !ba.AsSpan(0, na).SequenceEqual(bb.AsSpan(0, nb)))
                return false;
            if (na == 0)
                return true;
        }
    }
}
