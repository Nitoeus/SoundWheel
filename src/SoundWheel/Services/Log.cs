using System.Diagnostics;
using System.IO;
using System.Text;

namespace SoundWheel.Services;

/// <summary>
/// Minimal thread-safe file logger writing to
/// <c>%APPDATA%\SoundWheel\logs\soundwheel-yyyyMMdd.log</c>.
/// Logging never throws: if the log file cannot be written the message only goes
/// to the debugger output.
/// </summary>
public static class Log
{
    private const int KeepDays = 7;
    private static readonly object Sync = new();
    private static string? _directory;
    private static StreamWriter? _writer;
    private static DateOnly _writerDate;

    /// <summary>Prepares the log directory and deletes logs older than a week.</summary>
    public static void Initialize(string directory)
    {
        lock (Sync)
        {
            _directory = directory;
            try
            {
                Directory.CreateDirectory(directory);
                var cutoff = DateTime.Now.AddDays(-KeepDays);
                foreach (var file in Directory.EnumerateFiles(directory, "soundwheel-*.log"))
                {
                    if (File.GetLastWriteTime(file) < cutoff)
                        File.Delete(file);
                }
            }
            catch (Exception ex)
            {
                Debug.WriteLine($"Log init failed: {ex}");
            }
        }
    }

    public static void Info(string message) => Write("INFO ", message, null);

    public static void Warn(string message, Exception? ex = null) => Write("WARN ", message, ex);

    public static void Error(string message, Exception? ex = null) => Write("ERROR", message, ex);

    /// <summary>Flushes and closes the current log file.</summary>
    public static void Shutdown()
    {
        lock (Sync)
        {
            try { _writer?.Dispose(); } catch { /* ignored */ }
            _writer = null;
        }
    }

    private static void Write(string level, string message, Exception? ex)
    {
        var line = new StringBuilder()
            .Append(DateTime.Now.ToString("yyyy-MM-dd HH:mm:ss.fff"))
            .Append(" [").Append(level).Append("] ")
            .Append('[').Append(Environment.CurrentManagedThreadId).Append("] ")
            .Append(message);
        if (ex is not null)
            line.AppendLine().Append("    ").Append(ex.ToString().Replace("\n", "\n    "));

        var text = line.ToString();
        Debug.WriteLine(text);

        lock (Sync)
        {
            try
            {
                var writer = GetWriter();
                writer?.WriteLine(text);
            }
            catch (Exception writeError)
            {
                Debug.WriteLine($"Log write failed: {writeError.Message}");
                try { _writer?.Dispose(); } catch { /* ignored */ }
                _writer = null;
            }
        }
    }

    private static StreamWriter? GetWriter()
    {
        if (_directory is null)
            return null;

        var today = DateOnly.FromDateTime(DateTime.Now);
        if (_writer is not null && _writerDate == today)
            return _writer;

        _writer?.Dispose();
        Directory.CreateDirectory(_directory);
        var path = Path.Combine(_directory, $"soundwheel-{today:yyyyMMdd}.log");
        var stream = new FileStream(path, FileMode.Append, FileAccess.Write, FileShare.ReadWrite);
        _writer = new StreamWriter(stream, new UTF8Encoding(false)) { AutoFlush = true };
        _writerDate = today;
        return _writer;
    }
}
