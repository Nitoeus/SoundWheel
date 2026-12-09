using System.Diagnostics;
using System.IO;
using System.IO.Compression;
using System.Net.Http;
using System.Reflection;
using System.Text.Json;

namespace SoundWheel.Services;

public enum UpdateStatus
{
    UpToDate,
    UpdateAvailable,
    Error,
}

public sealed record UpdateAsset(
    string Name,
    string DownloadUrl,
    long Size,
    bool IsInstaller);

public sealed record UpdateCheckResult(
    UpdateStatus Status,
    string CurrentVersion,
    string? LatestVersion,
    string? ReleaseUrl,
    string Message,
    string? ReleaseNotes = null,
    UpdateAsset? RecommendedAsset = null);

/// <summary>
/// Checks GitHub Releases for newer SoundWheel versions and downloads/applies
/// either the Inno Setup installer (for installed builds) or the Portable zip
/// (for portable builds).
/// </summary>
public static class UpdateCheckService
{
    public const string DefaultRepository = "Nitoeus/SoundWheel";

    private static readonly HttpClient ApiHttp = CreateClient(TimeSpan.FromSeconds(10));
    private static readonly HttpClient DownloadHttp = CreateClient(TimeSpan.FromMinutes(5));

    private static HttpClient CreateClient(TimeSpan timeout)
    {
        var client = new HttpClient { Timeout = timeout };
        client.DefaultRequestHeaders.UserAgent.ParseAdd("SoundWheel");
        client.DefaultRequestHeaders.Accept.ParseAdd("application/vnd.github+json");
        return client;
    }

    public static string CurrentVersion
    {
        get
        {
            var asm = Assembly.GetEntryAssembly() ?? typeof(UpdateCheckService).Assembly;
            var info = asm.GetCustomAttribute<AssemblyInformationalVersionAttribute>()?.InformationalVersion;
            if (!string.IsNullOrWhiteSpace(info))
                return info.Split('+')[0];
            return asm.GetName().Version?.ToString(3) ?? "1.0.0";
        }
    }

    /// <summary>
    /// True when running from an Inno Setup installation (detected by the presence of unins000.exe
    /// next to the executable); false when running as a Portable build.
    /// </summary>
    public static bool IsInstalledBuild(string? appDirectory = null)
    {
        var dir = appDirectory ?? AppContext.BaseDirectory;
        if (string.IsNullOrWhiteSpace(dir))
            return false;
        return File.Exists(Path.Combine(dir, "unins000.exe"));
    }

    public static async Task<UpdateCheckResult> CheckAsync(string repository = DefaultRepository, CancellationToken ct = default)
    {
        var current = CurrentVersion;
        try
        {
            var url = $"https://api.github.com/repos/{repository}/releases/latest";
            using var response = await ApiHttp.GetAsync(url, ct).ConfigureAwait(false);
            if (!response.IsSuccessStatusCode)
            {
                var errMsg = response.StatusCode == System.Net.HttpStatusCode.NotFound
                    ? LocalizationManager.T("Henüz yayınlanmış bir sürüm bulunamadı.", "No published release found yet.")
                    : LocalizationManager.T(
                        $"Güncelleme kontrolü başarısız (HTTP {(int)response.StatusCode}).",
                        $"Update check failed (HTTP {(int)response.StatusCode}).");
                return new UpdateCheckResult(UpdateStatus.Error, current, null, null, errMsg);
            }

            using var stream = await response.Content.ReadAsStreamAsync(ct).ConfigureAwait(false);
            using var doc = await JsonDocument.ParseAsync(stream, cancellationToken: ct).ConfigureAwait(false);
            var root = doc.RootElement;
            var tag = root.TryGetProperty("tag_name", out var tagEl) ? tagEl.GetString() : null;
            var htmlUrl = root.TryGetProperty("html_url", out var urlEl) ? urlEl.GetString() : null;
            var body = root.TryGetProperty("body", out var bodyEl) ? bodyEl.GetString() : null;

            if (string.IsNullOrWhiteSpace(tag))
            {
                return new UpdateCheckResult(
                    UpdateStatus.Error,
                    current,
                    null,
                    null,
                    LocalizationManager.T("Sürüm bilgisi okunamadı.", "Could not read release version."));
            }

            var assets = ParseAssets(root);
            var recommended = SelectBestAsset(assets, IsInstalledBuild());

            var cmp = CompareVersions(current, tag);
            if (cmp < 0)
            {
                return new UpdateCheckResult(
                    UpdateStatus.UpdateAvailable,
                    current,
                    tag,
                    htmlUrl,
                    LocalizationManager.T(
                        $"Yeni sürüm mevcut: {tag} (mevcut: v{current})",
                        $"New version available: {tag} (current: v{current})"),
                    body,
                    recommended);
            }

            return new UpdateCheckResult(
                UpdateStatus.UpToDate,
                current,
                tag,
                htmlUrl,
                LocalizationManager.T(
                    $"Güncel sürümü kullanıyorsun (v{current}).",
                    $"You are using the latest version (v{current})."),
                body,
                recommended);
        }
        catch (Exception ex) when (ex is HttpRequestException or TaskCanceledException or JsonException)
        {
            Log.Warn("Update check failed", ex);
            return new UpdateCheckResult(
                UpdateStatus.Error,
                current,
                null,
                null,
                LocalizationManager.T("Güncelleme sunucusuna ulaşılamadı.", "Could not reach the update server."));
        }
    }

    internal static List<UpdateAsset> ParseAssets(JsonElement releaseRoot)
    {
        var list = new List<UpdateAsset>();
        if (!releaseRoot.TryGetProperty("assets", out var assetsEl) || assetsEl.ValueKind != JsonValueKind.Array)
            return list;

        foreach (var item in assetsEl.EnumerateArray())
        {
            var name = item.TryGetProperty("name", out var n) ? n.GetString() : null;
            var url = item.TryGetProperty("browser_download_url", out var u) ? u.GetString() : null;
            var size = item.TryGetProperty("size", out var s) && s.TryGetInt64(out var bytes) ? bytes : 0L;
            if (string.IsNullOrWhiteSpace(name) || string.IsNullOrWhiteSpace(url))
                continue;

            var ext = Path.GetExtension(name);
            var isExe = ext.Equals(".exe", StringComparison.OrdinalIgnoreCase);
            var isZip = ext.Equals(".zip", StringComparison.OrdinalIgnoreCase);
            if (!isExe && !isZip)
                continue;

            list.Add(new UpdateAsset(name, url, size, IsInstaller: isExe));
        }

        return list;
    }

    /// <summary>
    /// Picks the best release asset for the current installation type (Setup vs Portable).
    /// </summary>
    public static UpdateAsset? SelectBestAsset(IReadOnlyList<UpdateAsset> assets, bool isInstalled)
    {
        if (assets is null || assets.Count == 0)
            return null;

        if (isInstalled)
        {
            return assets.FirstOrDefault(a => a.IsInstaller && a.Name.Contains("setup", StringComparison.OrdinalIgnoreCase))
                ?? assets.FirstOrDefault(a => a.IsInstaller && a.Name.Contains("installer", StringComparison.OrdinalIgnoreCase))
                ?? assets.FirstOrDefault(a => a.IsInstaller)
                ?? assets.FirstOrDefault();
        }

        return assets.FirstOrDefault(a => !a.IsInstaller && a.Name.Contains("portable", StringComparison.OrdinalIgnoreCase))
            ?? assets.FirstOrDefault(a => !a.IsInstaller)
            ?? assets.FirstOrDefault();
    }

    /// <summary>
    /// Downloads the given release asset and launches the installer or portable self-updater.
    /// Returns true if the updater was started and the app should now exit.
    /// </summary>
    public static async Task<bool> DownloadAndApplyUpdateAsync(
        UpdateAsset asset,
        IProgress<double>? progress = null,
        CancellationToken ct = default)
    {
        var stagingRoot = Path.Combine(Path.GetTempPath(), "SoundWheel-Update");
        Directory.CreateDirectory(stagingRoot);

        var safeName = Path.GetFileName(asset.Name);
        if (string.IsNullOrWhiteSpace(safeName))
            safeName = asset.IsInstaller ? "SoundWheel-Setup.exe" : "SoundWheel-Portable.zip";

        var targetFile = Path.Combine(stagingRoot, safeName);

        using (var response = await DownloadHttp.GetAsync(asset.DownloadUrl, HttpCompletionOption.ResponseHeadersRead, ct).ConfigureAwait(false))
        {
            response.EnsureSuccessStatusCode();
            var totalBytes = response.Content.Headers.ContentLength ?? asset.Size;

            await using var src = await response.Content.ReadAsStreamAsync(ct).ConfigureAwait(false);
            await using var dst = new FileStream(targetFile, FileMode.Create, FileAccess.Write, FileShare.None, 81920, useAsync: true);

            var buffer = new byte[81920];
            long received = 0;
            int read;
            while ((read = await src.ReadAsync(buffer, ct).ConfigureAwait(false)) > 0)
            {
                await dst.WriteAsync(buffer.AsMemory(0, read), ct).ConfigureAwait(false);
                received += read;
                if (totalBytes > 0)
                    progress?.Report(Math.Clamp((double)received / totalBytes, 0.0, 1.0));
            }
        }

        progress?.Report(1.0);

        if (asset.IsInstaller)
        {
            Process.Start(new ProcessStartInfo
            {
                FileName = targetFile,
                Arguments = "/SILENT /SP- /CLOSEAPPLICATIONS /RESTARTAPPLICATIONS",
                UseShellExecute = true,
            });
            return true;
        }

        return LaunchPortableUpdater(stagingRoot, targetFile);
    }

    private static bool LaunchPortableUpdater(string stagingRoot, string zipPath)
    {
        var extractDir = Path.Combine(stagingRoot, "extracted");
        if (Directory.Exists(extractDir))
            Directory.Delete(extractDir, recursive: true);

        ZipFile.ExtractToDirectory(zipPath, extractDir, overwriteFiles: true);

        var exeInZip = Directory.GetFiles(extractDir, "SoundWheel.exe", SearchOption.AllDirectories).FirstOrDefault();
        if (exeInZip is null)
            throw new InvalidOperationException("Downloaded archive does not contain SoundWheel.exe.");

        var sourceDir = Path.GetDirectoryName(exeInZip)!;
        var currentDir = AppContext.BaseDirectory.TrimEnd(Path.DirectorySeparatorChar, Path.AltDirectorySeparatorChar);
        var currentExe = Environment.ProcessPath ?? Path.Combine(currentDir, "SoundWheel.exe");
        var pid = Environment.ProcessId;

        var scriptPath = Path.Combine(stagingRoot, "apply-update.ps1");
        var script = $$"""
            $ErrorActionPreference = 'SilentlyContinue'
            $targetPid = {{pid}}
            for ($i = 0; $i -lt 60; $i++) {
                if (-not (Get-Process -Id $targetPid -ErrorAction SilentlyContinue)) { break }
                Start-Sleep -Milliseconds 500
            }
            $src = '{{EscapePsSingleQuoted(sourceDir)}}'
            $dst = '{{EscapePsSingleQuoted(currentDir)}}'
            for ($attempt = 0; $attempt -lt 10; $attempt++) {
                try {
                    Copy-Item -Path (Join-Path $src '*') -Destination $dst -Recurse -Force -ErrorAction Stop
                    break
                } catch {
                    Start-Sleep -Milliseconds 500
                }
            }
            $exe = '{{EscapePsSingleQuoted(currentExe)}}'
            if (Test-Path $exe) {
                Start-Process -FilePath $exe
            }
            Start-Sleep -Seconds 1
            Remove-Item -Path '{{EscapePsSingleQuoted(stagingRoot)}}' -Recurse -Force -ErrorAction SilentlyContinue
            """;

        File.WriteAllText(scriptPath, script, System.Text.Encoding.UTF8);

        Process.Start(new ProcessStartInfo
        {
            FileName = "powershell.exe",
            Arguments = $"-NoProfile -ExecutionPolicy Bypass -WindowStyle Hidden -File \"{scriptPath}\"",
            UseShellExecute = false,
            CreateNoWindow = true,
        });

        return true;
    }

    private static string EscapePsSingleQuoted(string value) => value.Replace("'", "''");

    /// <summary>Compares two semantic/dotted version strings (ignoring leading 'v' and prerelease suffixes).</summary>
    public static int CompareVersions(string current, string latest)
    {
        var a = ParseVersion(current);
        var b = ParseVersion(latest);
        return a.CompareTo(b);
    }

    private static Version ParseVersion(string raw)
    {
        var s = (raw ?? string.Empty).Trim();
        if (s.StartsWith('v') || s.StartsWith('V'))
            s = s[1..];
        var dash = s.IndexOf('-');
        if (dash >= 0)
            s = s[..dash];
        var plus = s.IndexOf('+');
        if (plus >= 0)
            s = s[..plus];
        if (Version.TryParse(s, out var v))
            return new Version(Math.Max(0, v.Major), Math.Max(0, v.Minor), Math.Max(0, v.Build), Math.Max(0, v.Revision));
        return new Version(0, 0, 0, 0);
    }
}
