using System.IO;
using System.IO.Compression;
using System.Text.Json;
using SoundWheel.Models;
using SoundWheel.Services.Audio;

namespace SoundWheel.Services;

/// <summary>
/// Exports and imports self-contained SoundWheel board packs (<c>.swpack</c>, standard ZIP
/// containing <c>board.json</c> and audio files under <c>sounds/</c>), and relinks missing
/// sound files from a chosen folder.
/// </summary>
public static class BoardPackService
{
    public const string PackExtension = ".swpack";
    private const string ManifestEntryName = "board.json";
    private const string SoundsFolderPrefix = "sounds/";

    private static readonly JsonSerializerOptions JsonOptions = new()
    {
        WriteIndented = true,
        PropertyNameCaseInsensitive = true,
    };

    private sealed class PackManifest
    {
        public int Version { get; set; } = 1;
        public string Name { get; set; } = "Liste";
        public string? Icon { get; set; }
        public bool ShowOnWheel { get; set; } = true;
        public List<PackSoundEntry> Sounds { get; set; } = new();
    }

    private sealed class PackSoundEntry
    {
        public string Name { get; set; } = string.Empty;
        public string? Icon { get; set; }
        public string Entry { get; set; } = string.Empty;
        public int Volume { get; set; } = Sound.MaxVolume;
        public int TrimStartMs { get; set; }
        public int TrimEndMs { get; set; }
        public bool Loop { get; set; }
        public float Speed { get; set; } = 1.0f;
        public bool HoldToPlay { get; set; }
        public List<string>? VariantEntries { get; set; }
    }

    public readonly record struct ExportResult(int ExportedCount, int SkippedMissingCount);

    public static bool IsPackFile(string path) =>
        string.Equals(Path.GetExtension(path), PackExtension, StringComparison.OrdinalIgnoreCase);

    /// <summary>Exports <paramref name="board"/> and its existing audio files to <paramref name="packPath"/>.</summary>
    public static ExportResult ExportBoard(Board board, string packPath)
    {
        ArgumentNullException.ThrowIfNull(board);
        ArgumentException.ThrowIfNullOrWhiteSpace(packPath);

        var dir = Path.GetDirectoryName(packPath);
        if (!string.IsNullOrEmpty(dir))
            Directory.CreateDirectory(dir);

        var tempPath = packPath + ".tmp";
        var manifest = new PackManifest
        {
            Name = board.Name,
            Icon = board.Icon,
            ShowOnWheel = board.ShowOnWheel,
        };

        var exported = 0;
        var skipped = 0;
        var fileMap = new Dictionary<string, string>(StringComparer.OrdinalIgnoreCase);
        var usedEntries = new HashSet<string>(StringComparer.OrdinalIgnoreCase);

        try
        {
            using (var archive = ZipFile.Open(tempPath, ZipArchiveMode.Create))
            {
                string? AddFile(string sourcePath)
                {
                    if (string.IsNullOrWhiteSpace(sourcePath) || !File.Exists(sourcePath))
                        return null;
                    if (fileMap.TryGetValue(sourcePath, out var existing))
                        return existing;

                    var fileName = SanitizeFileName(Path.GetFileName(sourcePath));
                    var entryName = SoundsFolderPrefix + fileName;
                    var stem = Path.GetFileNameWithoutExtension(fileName);
                    var ext = Path.GetExtension(fileName);
                    for (var i = 2; !usedEntries.Add(entryName); i++)
                        entryName = $"{SoundsFolderPrefix}{stem}_{i}{ext}";

                    archive.CreateEntryFromFile(sourcePath, entryName, CompressionLevel.NoCompression);
                    fileMap[sourcePath] = entryName;
                    return entryName;
                }

                foreach (var sound in board.Sounds)
                {
                    var mainEntry = AddFile(sound.Path);
                    if (mainEntry is null)
                    {
                        skipped++;
                        continue;
                    }

                    List<string>? variantEntries = null;
                    if (sound.Variants is { Count: > 0 })
                    {
                        foreach (var v in sound.Variants)
                        {
                            var ve = AddFile(v);
                            if (ve is not null)
                                (variantEntries ??= new List<string>()).Add(ve);
                        }
                    }

                    manifest.Sounds.Add(new PackSoundEntry
                    {
                        Name = sound.Name,
                        Icon = sound.Icon,
                        Entry = mainEntry,
                        Volume = sound.Volume,
                        TrimStartMs = sound.TrimStartMs,
                        TrimEndMs = sound.TrimEndMs,
                        Loop = sound.Loop,
                        Speed = sound.Speed,
                        HoldToPlay = sound.HoldToPlay,
                        VariantEntries = variantEntries,
                    });
                    exported++;
                }

                var manifestEntry = archive.CreateEntry(ManifestEntryName, CompressionLevel.Optimal);
                using var stream = manifestEntry.Open();
                JsonSerializer.Serialize(stream, manifest, JsonOptions);
            }

            File.Move(tempPath, packPath, overwrite: true);
            return new ExportResult(exported, skipped);
        }
        catch
        {
            try { if (File.Exists(tempPath)) File.Delete(tempPath); } catch { }
            throw;
        }
    }

    /// <summary>Imports a <c>.swpack</c> file, extracting its audio files under <paramref name="packsRootDirectory"/>.</summary>
    public static Board ImportBoard(string packPath, string packsRootDirectory)
    {
        ArgumentException.ThrowIfNullOrWhiteSpace(packPath);
        ArgumentException.ThrowIfNullOrWhiteSpace(packsRootDirectory);

        using var archive = ZipFile.OpenRead(packPath);
        var manifestEntry = archive.GetEntry(ManifestEntryName)
            ?? throw new InvalidDataException("Geçersiz paket: board.json bulunamadı.");

        PackManifest manifest;
        using (var stream = manifestEntry.Open())
        {
            manifest = JsonSerializer.Deserialize<PackManifest>(stream, JsonOptions)
                ?? throw new InvalidDataException("Geçersiz paket: board.json okunamadı.");
        }

        var board = new Board
        {
            Id = Guid.NewGuid().ToString("N"),
            Name = string.IsNullOrWhiteSpace(manifest.Name) ? Path.GetFileNameWithoutExtension(packPath) : manifest.Name.Trim(),
            Icon = manifest.Icon,
            ShowOnWheel = manifest.ShowOnWheel,
        };

        var targetDir = Path.GetFullPath(Path.Combine(packsRootDirectory, board.Id));
        Directory.CreateDirectory(targetDir);
        var targetPrefix = targetDir.EndsWith(Path.DirectorySeparatorChar)
            ? targetDir
            : targetDir + Path.DirectorySeparatorChar;

        var extractedMap = new Dictionary<string, string>(StringComparer.OrdinalIgnoreCase);

        string? ExtractEntry(string? entryName)
        {
            if (string.IsNullOrWhiteSpace(entryName))
                return null;
            var normalized = entryName.Replace('\\', '/');
            if (extractedMap.TryGetValue(normalized, out var already))
                return already;

            var entry = archive.GetEntry(normalized);
            if (entry is null)
                return null;

            var safeName = SanitizeFileName(Path.GetFileName(normalized));
            if (!SoundCache.IsSupported(safeName))
                return null;

            var dest = Path.GetFullPath(Path.Combine(targetDir, safeName));
            if (!dest.StartsWith(targetPrefix, StringComparison.OrdinalIgnoreCase))
                throw new InvalidDataException("Güvenlik: paket içinde geçersiz dosya yolu.");

            var stem = Path.GetFileNameWithoutExtension(safeName);
            var ext = Path.GetExtension(safeName);
            for (var i = 2; File.Exists(dest); i++)
                dest = Path.GetFullPath(Path.Combine(targetDir, $"{stem}_{i}{ext}"));

            entry.ExtractToFile(dest, overwrite: false);
            extractedMap[normalized] = dest;
            return dest;
        }

        foreach (var item in manifest.Sounds)
        {
            var path = ExtractEntry(item.Entry);
            if (path is null)
                continue;

            List<string>? variants = null;
            if (item.VariantEntries is { Count: > 0 })
            {
                foreach (var ve in item.VariantEntries)
                {
                    var vp = ExtractEntry(ve);
                    if (vp is not null)
                        (variants ??= new List<string>()).Add(vp);
                }
            }

            board.Sounds.Add(new Sound
            {
                Name = item.Name,
                Icon = item.Icon,
                Path = path,
                Volume = item.Volume,
                TrimStartMs = item.TrimStartMs,
                TrimEndMs = item.TrimEndMs,
                Loop = item.Loop,
                Speed = item.Speed > 0 ? item.Speed : 1.0f,
                HoldToPlay = item.HoldToPlay,
                Variants = variants,
            });
        }

        board.Normalize();
        return board;
    }

    /// <summary>
    /// Searches <paramref name="folderPath"/> (recursively) for files matching the filenames of
    /// missing sounds in <paramref name="board"/> and updates their paths.
    /// </summary>
    public static List<Sound> RelinkMissingInFolder(Board board, string folderPath)
    {
        var relinked = new List<Sound>();
        if (!Directory.Exists(folderPath))
            return relinked;

        var missing = board.Sounds.Where(s => string.IsNullOrWhiteSpace(s.Path) || !File.Exists(s.Path)).ToList();
        if (missing.Count == 0)
            return relinked;

        var index = new Dictionary<string, string>(StringComparer.OrdinalIgnoreCase);
        try
        {
            foreach (var file in Directory.EnumerateFiles(folderPath, "*.*", SearchOption.AllDirectories))
            {
                if (!SoundCache.IsSupported(file))
                    continue;
                var name = Path.GetFileName(file);
                index.TryAdd(name, file);
            }
        }
        catch (Exception ex)
        {
            Log.Warn($"Could not scan folder '{folderPath}' for relinking", ex);
        }

        foreach (var sound in missing)
        {
            var fileName = Path.GetFileName(sound.Path);
            if (string.IsNullOrWhiteSpace(fileName))
                continue;
            if (index.TryGetValue(fileName, out var found))
            {
                sound.Path = found;
                relinked.Add(sound);
            }
        }
        return relinked;
    }

    private static string SanitizeFileName(string name)
    {
        var invalid = Path.GetInvalidFileNameChars();
        var cleaned = new string(name.Select(c => invalid.Contains(c) ? '_' : c).ToArray()).Trim();
        return cleaned.Length == 0 ? "sound.wav" : cleaned;
    }
}
