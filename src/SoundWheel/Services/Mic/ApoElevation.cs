using System.ComponentModel;
using System.Diagnostics;
using System.IO;

namespace SoundWheel.Services.Mic;

/// <summary>
/// Runs module installation steps in an elevated copy of SoundWheel.exe
/// (UAC prompt) and handles those command lines when started that way.
/// <code>
/// SoundWheel.exe --apo-install {endpoint-guid} --result file.txt
/// SoundWheel.exe --apo-uninstall {endpoint-guid}|all --result file.txt
/// </code>
/// </summary>
public static class ApoElevation
{
    public const string InstallArg = "--apo-install";
    public const string UninstallArg = "--apo-uninstall";
    private const string ResultArg = "--result";

    /// <summary>Result of an elevated operation.</summary>
    public sealed record Result(bool Success, string Message);

    // ---- Caller side (normal app) ----------------------------------------------------

    public static Task<Result> InstallAsync(string endpointGuid) => RunElevatedAsync(InstallArg, endpointGuid);

    public static Task<Result> UninstallAsync(string? endpointGuid) => RunElevatedAsync(UninstallArg, endpointGuid ?? "all");

    private static Task<Result> RunElevatedAsync(string command, string argument) => Task.Run(() =>
    {
        var resultFile = Path.Combine(Path.GetTempPath(), $"soundwheel-apo-{Guid.NewGuid():N}.txt");
        try
        {
            var exe = Environment.ProcessPath ?? throw new InvalidOperationException("Process path unknown.");
            var args = $"{command} \"{argument}\" {ResultArg} \"{resultFile}\"";
            if (Path.GetFileNameWithoutExtension(exe).Equals("dotnet", StringComparison.OrdinalIgnoreCase))
            {
                var entry = Environment.GetCommandLineArgs().FirstOrDefault();
                if (!string.IsNullOrEmpty(entry) && entry.EndsWith(".dll", StringComparison.OrdinalIgnoreCase))
                    args = $"\"{entry}\" {args}";
            }
            var info = new ProcessStartInfo(exe)
            {
                UseShellExecute = true,
                Verb = "runas",
                Arguments = args,
                WindowStyle = ProcessWindowStyle.Hidden,
            };

            using var process = Process.Start(info) ?? throw new InvalidOperationException("Process could not be started.");
            if (!process.WaitForExit(TimeSpan.FromSeconds(90)))
                return new Result(false, "İşlem zaman aşımına uğradı.");

            var message = File.Exists(resultFile) ? File.ReadAllText(resultFile) : string.Empty;
            return new Result(process.ExitCode == 0, string.IsNullOrWhiteSpace(message)
                ? (process.ExitCode == 0 ? "Tamamlandı." : string.Format("Başarısız (kod {0}).", process.ExitCode))
                : message);
        }
        catch (Win32Exception ex) when (ex.NativeErrorCode == 1223)
        {
            return new Result(false, "Yönetici izni verilmedi; hiçbir şey değiştirilmedi.");
        }
        catch (Exception ex)
        {
            Log.Error($"Elevated '{command}' failed", ex);
            return new Result(false, ex.Message);
        }
        finally
        {
            try { File.Delete(resultFile); } catch { /* ignored */ }
        }
    });

    // ---- Elevated side ---------------------------------------------------------------

    /// <summary>True if <paramref name="args"/> is one of the elevated commands.</summary>
    public static bool IsElevatedCommand(string[] args) =>
        args.Length > 0 && args[0] is InstallArg or UninstallArg;

    /// <summary>Executes an elevated command and returns the process exit code.</summary>
    public static int Execute(string[] args)
    {
        string? resultFile = null;
        for (var i = 0; i < args.Length - 1; i++)
        {
            if (args[i] == ResultArg)
                resultFile = args[i + 1];
        }

        string message;
        int code;
        try
        {
            var command = args[0];
            var argument = args.Length > 1 ? args[1] : string.Empty;
            switch (command)
            {
                case InstallArg:
                    ApoRegistration.Install(ApoRegistration.BundledDllPath, argument);
                    message = "Mikrofon modülü kuruldu. Mikrofonu kullanan uygulamaları (Discord, oyun) yeniden başlatman gerekebilir.";
                    break;
                case UninstallArg:
                    ApoRegistration.Uninstall(argument == "all" ? null : argument);
                    message = "Mikrofon modülü kaldırıldı.";
                    break;
                default:
                    throw new ArgumentException($"Unknown command {command}");
            }
            code = 0;
        }
        catch (Exception ex)
        {
            Log.Error("Elevated module command failed", ex);
            message = ex is UnauthorizedAccessException
                ? "Kayıt defterine yazma izni yok: " + ex.Message
                : ex.Message;
            code = 1;
        }

        if (resultFile is not null)
        {
            try { File.WriteAllText(resultFile, message); }
            catch (Exception ex) { Log.Warn("Could not write result file", ex); }
        }
        return code;
    }
}
