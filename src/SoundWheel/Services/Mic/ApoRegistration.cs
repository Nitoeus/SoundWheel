using System.IO;
using System.Runtime.InteropServices;
using System.ServiceProcess;
using Microsoft.Win32;

namespace SoundWheel.Services.Mic;

/// <summary>
/// Installs / removes the microphone module (SoundWheelApo.dll) and reports where it
/// is attached.
/// <para>
/// Install = copy the DLL to Program Files (audiodg.exe runs as LocalService and
/// cannot read user folders), register it as a COM class and as an Audio Processing
/// Object, then append its CLSID to the capture endpoint's composite stream-effect
/// list (<c>FxProperties</c>). Existing effects stay in the list. The Windows audio
/// service is restarted so new recording streams load the module.
/// </para>
/// <para>Reading is allowed for everyone; Install/Uninstall need administrator rights.</para>
/// </summary>
public static class ApoRegistration
{
    /// <summary>Must match CLSID_SoundWheelApo in SoundWheelApo.cpp.</summary>
    public static readonly Guid Clsid = new("B5C9E2A4-6F1D-4C8B-9A3E-7D2F5E8C1A60");

    /// <summary>Headphone (render endpoint) module; must match CLSID_SoundWheelOutputApo in SoundWheelApo.cpp.</summary>
    public static readonly Guid OutputClsid = new("B5C9E2A4-6F1D-4C8B-9A3E-7D2F5E8C1A61");

    public const string DllName = "SoundWheelApo.dll";
    public const string FriendlyName = "SoundWheel Mic Mixer";
    public const string OutputFriendlyName = "SoundWheel Headphone Effects";

    /// <summary>IID_IAudioProcessingObject.</summary>
    private const string IAudioProcessingObjectIid = "{FD7F2B29-24D0-4B5C-B177-592C39F9CA10}";

    /// <summary>PKEY_CompositeFX_StreamEffectClsid (REG_MULTI_SZ list of SFX APOs).</summary>
    private const string CompositeStreamEffect = "{d04e05a6-594b-4fb6-a80d-01af5eed7d1d},13";

    /// <summary>PKEY_CompositeFX_EndpointEffectClsid (REG_MULTI_SZ list of EFX APOs) - where the module lives.</summary>
    private const string CompositeEndpointEffect = "{d04e05a6-594b-4fb6-a80d-01af5eed7d1d},15";

    /// <summary>PKEY_FX_EndpointEffectClsid (legacy single EFX APO).</summary>
    private const string LegacyEndpointEffect = "{d04e05a6-594b-4fb6-a80d-01af5eed7d1d},7";

    /// <summary>PKEY_EFX_ProcessingModes_Supported_For_Streaming.</summary>
    private const string EfxProcessingModes = "{d3993a3f-99c2-4402-b5ec-a92a0367664b},7";

    /// <summary>PKEY_FX_StreamEffectClsid (legacy single SFX APO).</summary>
    private const string LegacyStreamEffect = "{d04e05a6-594b-4fb6-a80d-01af5eed7d1d},5";

    /// <summary>
    /// PKEY_SFX_ProcessingModes_Supported_For_Streaming: signal processing modes in which
    /// the stream effects (and so the module) run. Microphones usually list only
    /// "default"; apps such as Discord open the microphone in "communications" mode, where
    /// the module would otherwise not be loaded at all.
    /// </summary>
    private const string SfxProcessingModes = "{d3993a3f-99c2-4402-b5ec-a92a0367664b},5";

    /// <summary>AUDIO_SIGNALPROCESSINGMODE_DEFAULT / _COMMUNICATIONS / _SPEECH.</summary>
    private const string ModeDefault = "{C18E2F7E-933D-4965-B7D1-1EEF228D2AF3}";
    private const string ModeCommunications = "{98951333-B9CD-48B1-A0A3-FF40682D73F7}";
    private const string ModeSpeech = "{FC1CFC9B-B9D6-4CFA-B5E0-4BB2166878B2}";
    private const string ModeRaw = "{9E90EA20-B493-4FD1-A1A8-7E1361A956CF}";

    /// <summary>Modes the module must run in (voice apps use communications/speech, Discord's new subsystem raw).</summary>
    internal static readonly string[] RequiredModes = { ModeDefault, ModeCommunications, ModeSpeech, ModeRaw };

    /// <summary>AUDIO_SIGNALPROCESSINGMODE_MEDIA / _MOVIE (render only).</summary>
    private const string ModeMedia = "{4780004E-7133-41D8-8C74-660DADD2C0EE}";
    private const string ModeMovie = "{B26FEB0D-EC94-477C-9494-D1AB8E753F6E}";

    /// <summary>Playback modes the headphone module runs in (music, films, games, voice chat).</summary>
    internal static readonly string[] RequiredOutputModes = { ModeDefault, ModeMedia, ModeMovie, ModeCommunications, ModeSpeech, ModeRaw };

    /// <summary>PKEY_AudioEndpoint_Disable_SysFx: 1 = "disable all enhancements" for the endpoint.</summary>
    private const string DisableSysFx = "{1da5d803-d492-4edd-8c23-e0c0ffee7f0e},5";

    private const string CaptureEndpoints = @"SOFTWARE\Microsoft\Windows\CurrentVersion\MMDevices\Audio\Capture";
    private const string RenderEndpoints = @"SOFTWARE\Microsoft\Windows\CurrentVersion\MMDevices\Audio\Render";
    private const string StateKey = @"SOFTWARE\SoundWheel\MicModule\Endpoints";
    private const string OutputStateKey = @"SOFTWARE\SoundWheel\HeadphoneModule\Endpoints";

    private static string ClsidText => Clsid.ToString("B").ToUpperInvariant();
    private static string OutputClsidText => OutputClsid.ToString("B").ToUpperInvariant();

    /// <summary>Where and how one of the two modules is attached.</summary>
    private sealed record FxTarget(string Endpoints, string State, string ClsidText, string[] Modes, bool Capture);

    private static readonly FxTarget MicTarget = new(CaptureEndpoints, StateKey, Clsid.ToString("B").ToUpperInvariant(), RequiredModes, true);
    private static readonly FxTarget OutputTarget = new(RenderEndpoints, OutputStateKey, OutputClsid.ToString("B").ToUpperInvariant(), RequiredOutputModes, false);

    /// <summary><c>C:\Program Files\SoundWheel</c></summary>
    public static string InstallDirectory { get; } =
        Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.ProgramFiles), "SoundWheel");

    public static string InstalledDllPath => Path.Combine(InstallDirectory, DllName);

    /// <summary><c>%ProgramData%\SoundWheel\apo.log</c>: diagnostics written by the module itself.</summary>
    public static string ModuleLogPath { get; } = Path.Combine(
        Environment.GetFolderPath(Environment.SpecialFolder.CommonApplicationData), "SoundWheel", "apo.log");

    /// <summary>The DLL shipped next to SoundWheel.exe.</summary>
    public static string BundledDllPath => Path.Combine(AppContext.BaseDirectory, DllName);

    // ---- Queries (no admin needed) ---------------------------------------------------

    /// <summary>
    /// Endpoint GUIDs (the part after the last dot of an MMDevice ID) of all capture
    /// devices the module is attached to.
    /// </summary>
    public static IReadOnlyList<string> AttachedEndpoints() => Attached(MicTarget);

    /// <summary>Endpoint GUIDs of the output devices the headphone module is attached to.</summary>
    public static IReadOnlyList<string> AttachedOutputEndpoints() => Attached(OutputTarget);

    private static IReadOnlyList<string> Attached(FxTarget target)
    {
        var result = new List<string>();
        try
        {
            using var root = OpenLocalMachine().OpenSubKey(target.Endpoints);
            if (root is null)
                return result;
            bool Ours(string x) => IsClsid(x, target.ClsidText);
            foreach (var name in root.GetSubKeyNames())
            {
                using var fx = root.OpenSubKey(name + @"\FxProperties");
                if ((fx?.GetValue(CompositeEndpointEffect) is string[] efx && efx.Any(Ours))
                    || (fx?.GetValue(CompositeStreamEffect) is string[] sfx && sfx.Any(Ours)))
                    result.Add(name);
            }
        }
        catch (Exception ex)
        {
            Log.Warn("Could not read effect registrations", ex);
        }
        return result;
    }

    /// <summary>
    /// Removes a pending "delete at reboot" of the installed DLL path that older versions
    /// could leave behind (it would delete a freshly installed module at the next reboot).
    /// </summary>
    private static void CancelPendingDeleteOfInstalledDll()
    {
        const string sessionManager = @"SYSTEM\CurrentControlSet\Control\Session Manager";
        try
        {
            using var key = OpenLocalMachine().OpenSubKey(sessionManager, writable: true);
            if (key?.GetValue("PendingFileRenameOperations") is not string[] ops)
                return;

            // Pairs of (source, destination); an empty destination means "delete".
            var target = @"\??\" + InstalledDllPath;
            var kept = new List<string>();
            var removed = false;
            for (var i = 0; i + 1 < ops.Length; i += 2)
            {
                if (string.Equals(ops[i], target, StringComparison.OrdinalIgnoreCase) && string.IsNullOrEmpty(ops[i + 1]))
                {
                    removed = true;
                    continue;
                }
                kept.Add(ops[i]);
                kept.Add(ops[i + 1]);
            }
            if (!removed)
                return;
            if (kept.Count == 0)
                key.DeleteValue("PendingFileRenameOperations", throwOnMissingValue: false);
            else
                key.SetValue("PendingFileRenameOperations", kept.ToArray(), RegistryValueKind.MultiString);
            Log.Info("Cancelled a pending reboot delete of the module DLL");
        }
        catch (Exception ex)
        {
            Log.Warn("Could not check pending file operations", ex);
        }
    }

    /// <summary>
    /// True when the installed module is older than the one shipped next to this exe
    /// (an older SoundWheel version installed it); reinstalling brings the newer one.
    /// A newer or equal installed module is left alone, so switching between versions does
    /// not ask for a repair (UAC + audio service restart) on every start.
    /// </summary>
    public static bool IsDllOutdated()
    {
        try
        {
            if (!File.Exists(InstalledDllPath) || !File.Exists(BundledDllPath))
                return false;
            return IsOlderModule(ModuleVersion(InstalledDllPath), ModuleVersion(BundledDllPath),
                () => !FilesEqual(BundledDllPath, InstalledDllPath));
        }
        catch
        {
            return false;
        }
    }

    /// <summary>File version of a module DLL; null for modules built without one (0.8.0 and older).</summary>
    public static Version? ModuleVersion(string path)
    {
        var info = System.Diagnostics.FileVersionInfo.GetVersionInfo(path);
        var version = new Version(info.FileMajorPart, info.FileMinorPart, info.FileBuildPart, info.FilePrivatePart);
        return version == new Version(0, 0, 0, 0) ? null : version;
    }

    /// <summary>Decision behind <see cref="IsDllOutdated"/> (public for tests).</summary>
    public static bool IsOlderModule(Version? installed, Version? bundled, Func<bool> filesDiffer)
    {
        if (bundled is null)
            return filesDiffer(); // development build without a version: compare the bytes
        if (installed is null)
            return true;          // installed by a version that did not stamp its module
        return installed < bundled;
    }

    /// <summary>True when the module is attached somewhere but its DLL is missing (e.g. deleted at a reboot).</summary>
    public static bool IsDllMissing() => !File.Exists(InstalledDllPath);

    /// <summary>True if the APO is registered and its DLL is in place.</summary>
    public static bool IsRegistered()
    {
        using var apo = OpenLocalMachine().OpenSubKey($@"SOFTWARE\Classes\AudioEngine\AudioProcessingObjects\{ClsidText}");
        return apo is not null && File.Exists(InstalledDllPath);
    }

    /// <summary>"{0.0.1.00000000}.{guid}" → "{guid}".</summary>
    public static string EndpointGuid(string mmDeviceId)
    {
        var i = mmDeviceId.LastIndexOf('{');
        return i >= 0 ? mmDeviceId[i..] : mmDeviceId;
    }

    // ---- Changes (administrator) -----------------------------------------------------

    /// <summary>Copies, registers and attaches the module to <paramref name="endpointGuid"/>.</summary>
    public static void Install(string sourceDll, string endpointGuid)
    {
        if (!File.Exists(sourceDll))
            throw new FileNotFoundException(string.Format("{0} bulunamadı. Önce native/build.ps1 ile derleyin.", DllName), sourceDll);

        CancelPendingDeleteOfInstalledDll();
        CopyDll(sourceDll);
        EnsureModuleLogDirectory();
        RegisterCom();
        Attach(MicTarget, endpointGuid);
        RestartAudioService();
        Log.Info($"Mic module installed on {endpointGuid}");
    }

    /// <summary>Copies, registers and attaches the headphone module to the output device <paramref name="endpointGuid"/>.</summary>
    public static void InstallOutput(string sourceDll, string endpointGuid)
    {
        if (!File.Exists(sourceDll))
            throw new FileNotFoundException(string.Format("{0} bulunamadı. Önce native/build.ps1 ile derleyin.", DllName), sourceDll);

        CancelPendingDeleteOfInstalledDll();
        CopyDll(sourceDll);
        EnsureModuleLogDirectory();
        RegisterCom();
        Attach(OutputTarget, endpointGuid);
        RestartAudioService();
        Log.Info($"Headphone module installed on {endpointGuid}");
    }

    /// <summary>Detaches the headphone module from one output device (or all when null).</summary>
    public static void UninstallOutput(string? endpointGuid)
    {
        var targets = endpointGuid is null ? AttachedOutputEndpoints() : new[] { endpointGuid };
        foreach (var ep in targets)
            Detach(OutputTarget, ep);
        RemoveFilesWhenUnused();
        RestartAudioService();
        Log.Info($"Headphone module removed from {endpointGuid ?? "all endpoints"}");
    }

    /// <summary>Unregisters and deletes the DLL once neither module is attached anywhere.</summary>
    private static void RemoveFilesWhenUnused()
    {
        if (AttachedEndpoints().Count == 0 && AttachedOutputEndpoints().Count == 0)
        {
            UnregisterCom();
            DeleteDll();
        }
    }

    /// <summary>
    /// Detaches the module from <paramref name="endpointGuid"/> (or from every endpoint
    /// when null) and, when nothing uses it anymore, unregisters and deletes it.
    /// </summary>
    public static void Uninstall(string? endpointGuid)
    {
        var targets = endpointGuid is null ? AttachedEndpoints() : new[] { endpointGuid };
        foreach (var ep in targets)
            Detach(MicTarget, ep);

        RemoveFilesWhenUnused();
        RestartAudioService();
        Log.Info($"Mic module removed from {endpointGuid ?? "all endpoints"}");
    }

    private static void CopyDll(string source)
    {
        Directory.CreateDirectory(InstallDirectory);
        var target = InstalledDllPath;
        if (File.Exists(target) && FilesEqual(source, target))
            return;

        try
        {
            File.Copy(source, target, overwrite: true);
        }
        catch (IOException)
        {
            // The old DLL is loaded by audiodg.exe: move it away (allowed while loaded)
            // and delete it at the next reboot.
            var old = target + ".old-" + DateTime.Now.Ticks;
            File.Move(target, old);
            MoveFileEx(old, null, MOVEFILE_DELAY_UNTIL_REBOOT);
            File.Copy(source, target, overwrite: true);
        }
    }

    /// <summary>
    /// The module runs inside audiodg.exe as LocalService, which may not write to
    /// ProgramData by default: grant it modify rights on our own folder only.
    /// </summary>
    private static void EnsureModuleLogDirectory()
    {
        try
        {
            var dir = new DirectoryInfo(Path.GetDirectoryName(ModuleLogPath)!);
            dir.Create();
            var security = dir.GetAccessControl();
            var localService = new System.Security.Principal.SecurityIdentifier(System.Security.Principal.WellKnownSidType.LocalServiceSid, null);
            security.AddAccessRule(new System.Security.AccessControl.FileSystemAccessRule(localService,
                System.Security.AccessControl.FileSystemRights.Modify,
                System.Security.AccessControl.InheritanceFlags.ContainerInherit | System.Security.AccessControl.InheritanceFlags.ObjectInherit,
                System.Security.AccessControl.PropagationFlags.None,
                System.Security.AccessControl.AccessControlType.Allow));
            dir.SetAccessControl(security);
        }
        catch (Exception ex)
        {
            Log.Warn("Could not prepare the module log folder", ex); // diagnostics only
        }
    }

    private static void DeleteDll()
    {
        var target = InstalledDllPath;
        if (!File.Exists(target))
            return;
        try
        {
            File.Delete(target);
        }
        catch (Exception ex) when (ex is IOException or UnauthorizedAccessException)
        {
            // Still loaded by audiodg.exe. Never schedule the delete on the real name:
            // a later install would put a new DLL there and the reboot would delete it.
            // Rename first (allowed while loaded) and delete the renamed file at reboot.
            var old = target + ".old-" + DateTime.Now.Ticks;
            File.Move(target, old);
            MoveFileEx(old, null, MOVEFILE_DELAY_UNTIL_REBOOT);
        }
    }

    private static void RegisterCom()
    {
        RegisterClass(ClsidText, FriendlyName);
        RegisterClass(OutputClsidText, OutputFriendlyName);
    }

    private static void RegisterClass(string clsidText, string friendlyName)
    {
        var hklm = OpenLocalMachine();
        using (var clsid = hklm.CreateSubKey($@"SOFTWARE\Classes\CLSID\{clsidText}", writable: true))
        {
            clsid.SetValue(null, friendlyName);
            using var server = clsid.CreateSubKey("InprocServer32", writable: true);
            server.SetValue(null, InstalledDllPath);
            server.SetValue("ThreadingModel", "Both");
        }

        using var apo = hklm.CreateSubKey($@"SOFTWARE\Classes\AudioEngine\AudioProcessingObjects\{clsidText}", writable: true);
        apo.SetValue("FriendlyName", friendlyName);
        apo.SetValue("Copyright", "Copyright (c) 2026 SoundWheel contributors (MIT)");
        apo.SetValue("MajorVersion", 1, RegistryValueKind.DWord);
        apo.SetValue("MinorVersion", 0, RegistryValueKind.DWord);
        apo.SetValue("Flags", 0xE, RegistryValueKind.DWord); // must match GetRegistrationProperties
        apo.SetValue("MinInputConnections", 1, RegistryValueKind.DWord);
        apo.SetValue("MaxInputConnections", 1, RegistryValueKind.DWord);
        apo.SetValue("MinOutputConnections", 1, RegistryValueKind.DWord);
        apo.SetValue("MaxOutputConnections", 1, RegistryValueKind.DWord);
        apo.SetValue("MaxInstances", unchecked((int)0xFFFFFFFF), RegistryValueKind.DWord);
        apo.SetValue("NumAPOInterfaces", 1, RegistryValueKind.DWord);
        apo.SetValue("APOInterface0", IAudioProcessingObjectIid);
    }

    private static void UnregisterCom()
    {
        var hklm = OpenLocalMachine();
        foreach (var text in new[] { ClsidText, OutputClsidText })
        {
            hklm.DeleteSubKeyTree($@"SOFTWARE\Classes\CLSID\{text}", throwOnMissingSubKey: false);
            hklm.DeleteSubKeyTree($@"SOFTWARE\Classes\AudioEngine\AudioProcessingObjects\{text}", throwOnMissingSubKey: false);
        }
    }

    /// <summary>
    /// Attaches the module as an endpoint effect (EFX). An EFX runs once on the
    /// microphone signal before Windows splits it for the apps, so every app gets the
    /// sounds - also apps that open the microphone in "raw" mode (Discord's newer audio
    /// subsystem), which skips the per-app stream effects (SFX) entirely.
    /// Older versions attached the module as SFX; that registration is migrated here.
    /// </summary>
    private static void Attach(FxTarget target, string endpointGuid)
    {
        var hklm = OpenLocalMachine();
        using var fx = hklm.OpenSubKey($@"{target.Endpoints}\{endpointGuid}\FxProperties", RegistryKeyPermissionCheck.ReadWriteSubTree, FxRights)
            ?? throw new InvalidOperationException(target.Capture
                ? "Bu mikrofon ses efektlerini desteklemiyor (FxProperties anahtarı yok)."
                : "Bu çıkış cihazı ses efektlerini desteklemiyor (FxProperties anahtarı yok). Başka bir cihaz seç.");
        using var state = hklm.CreateSubKey($@"{target.State}\{endpointGuid}", writable: true);

        if (target.Capture)
            MigrateFromStreamEffect(fx, state, endpointGuid);

        // EFX list: existing endpoint effects stay, ours is appended.
        bool Ours(string x) => IsClsid(x, target.ClsidText);
        var existing = fx.GetValue(CompositeEndpointEffect) as string[];
        var list = existing?.ToList() ?? new List<string>();
        if (existing is null && fx.GetValue(LegacyEndpointEffect) is string legacy && !string.IsNullOrWhiteSpace(legacy))
            list.Add(legacy);
        if (!list.Any(Ours))
            list.Add(target.ClsidText);
        fx.SetValue(CompositeEndpointEffect, list.ToArray(), RegistryValueKind.MultiString);
        if (state.GetValue("CreatedEfxList") is null)
            state.SetValue("CreatedEfxList", existing is null ? 1 : 0, RegistryValueKind.DWord);

        // Modes in which the endpoint effects run; remembered once for uninstall.
        var modes = fx.GetValue(EfxProcessingModes) as string[];
        if (state.GetValue("PreviousEfxModes") is null && state.GetValue("HadNoEfxModes") is null)
        {
            if (modes is null)
                state.SetValue("HadNoEfxModes", 1, RegistryValueKind.DWord);
            else
                state.SetValue("PreviousEfxModes", modes, RegistryValueKind.MultiString);
        }
        var merged = MergeModes(modes, target.Modes);
        if (modes is null || !merged.SequenceEqual(modes, StringComparer.OrdinalIgnoreCase))
            fx.SetValue(EfxProcessingModes, merged, RegistryValueKind.MultiString);
        Log.Info($"Module attached as endpoint effect on {endpointGuid} (modes: {string.Join(", ", merged)})");

        // Effects only run when "audio enhancements" are on for the microphone. Windows also
        // turns them off by itself after an effect misbehaved. Remember the value from the
        // FIRST install (-1 = not set) so uninstalling restores the user's original state,
        // not one Windows wrote in between.
        var current = fx.GetValue(DisableSysFx) as int?;
        if (state.GetValue("PreviousDisableSysFx") is null)
            state.SetValue("PreviousDisableSysFx", current ?? -1, RegistryValueKind.DWord);
        if (current is { } disabled && disabled != 0)
        {
            fx.SetValue(DisableSysFx, 0, RegistryValueKind.DWord);
            Log.Info($"Audio enhancements were disabled on {endpointGuid}; enabled them for the module");
        }
    }

    /// <summary>
    /// True when Windows switched off "audio enhancements" on the endpoint (it does that by
    /// itself after an effect failed); the module does not run then.
    /// </summary>
    public static bool AreEnhancementsDisabled(string endpointGuid, bool capture)
    {
        try
        {
            using var fx = OpenLocalMachine().OpenSubKey($@"{(capture ? CaptureEndpoints : RenderEndpoints)}\{endpointGuid}\FxProperties");
            return fx?.GetValue(DisableSysFx) is int v && v != 0;
        }
        catch
        {
            return false;
        }
    }

    /// <summary>
    /// Undoes what versions up to 0.5 did: the module in the SFX list, extra SFX modes,
    /// raw capture switched off. Otherwise the module would run twice (SFX + EFX).
    /// </summary>
    private static void MigrateFromStreamEffect(RegistryKey fx, RegistryKey state, string endpointGuid)
    {
        if (fx.GetValue(CompositeStreamEffect) is string[] sfx && sfx.Any(IsOurs))
        {
            var remaining = sfx.Where(x => !IsOurs(x)).ToArray();
            var legacy = fx.GetValue(LegacyStreamEffect) as string;
            var onlyLegacyLeft = remaining.Length == 0
                || (remaining.Length == 1 && string.Equals(remaining[0], legacy, StringComparison.OrdinalIgnoreCase));
            if (state.GetValue("CreatedCompositeList") is int created && created == 1 && onlyLegacyLeft)
                fx.DeleteValue(CompositeStreamEffect, throwOnMissingValue: false);
            else
                fx.SetValue(CompositeStreamEffect, remaining, RegistryValueKind.MultiString);
            Log.Info($"Removed the old stream-effect registration on {endpointGuid}");
        }
        state.DeleteValue("CreatedCompositeList", throwOnMissingValue: false);

        if (state.GetValue("PreviousSfxModes") is string[] previousModes)
            fx.SetValue(SfxProcessingModes, previousModes, RegistryValueKind.MultiString);
        else if (state.GetValue("HadNoSfxModes") is int n && n == 1)
            fx.DeleteValue(SfxProcessingModes, throwOnMissingValue: false);
        state.DeleteValue("PreviousSfxModes", throwOnMissingValue: false);
        state.DeleteValue("HadNoSfxModes", throwOnMissingValue: false);

        if (state.GetValue("PreviousRawSupport") is byte[] raw)
        {
            try
            {
                using var props = OpenLocalMachine().OpenSubKey($@"{CaptureEndpoints}\{endpointGuid}\Properties",
                    RegistryKeyPermissionCheck.ReadWriteSubTree, FxRights);
                props?.SetValue(RawProcessingSupported, raw, RegistryValueKind.Binary);
                state.DeleteValue("PreviousRawSupport", throwOnMissingValue: false);
            }
            catch (Exception ex)
            {
                Log.Warn($"Could not restore the raw capture setting on {endpointGuid}", ex);
            }
        }
    }

    private static void Detach(FxTarget target, string endpointGuid)
    {
        var hklm = OpenLocalMachine();
        bool Ours(string x) => IsClsid(x, target.ClsidText);
        using (var fx = hklm.OpenSubKey($@"{target.Endpoints}\{endpointGuid}\FxProperties", RegistryKeyPermissionCheck.ReadWriteSubTree, FxRights))
        using (var state = hklm.CreateSubKey($@"{target.State}\{endpointGuid}", writable: true))
        {
            if (fx is not null)
            {
                if (target.Capture)
                    MigrateFromStreamEffect(fx, state, endpointGuid);

                if (fx.GetValue(CompositeEndpointEffect) is string[] list)
                {
                    var remaining = list.Where(x => !Ours(x)).ToArray();
                    var legacy = fx.GetValue(LegacyEndpointEffect) as string;
                    var onlyLegacyLeft = remaining.Length == 0
                        || (remaining.Length == 1 && string.Equals(remaining[0], legacy, StringComparison.OrdinalIgnoreCase));
                    if (state.GetValue("CreatedEfxList") is int created && created == 1 && onlyLegacyLeft)
                        fx.DeleteValue(CompositeEndpointEffect, throwOnMissingValue: false);
                    else
                        fx.SetValue(CompositeEndpointEffect, remaining, RegistryValueKind.MultiString);
                }

                if (state.GetValue("PreviousEfxModes") is string[] previousModes)
                    fx.SetValue(EfxProcessingModes, previousModes, RegistryValueKind.MultiString);
                else if (state.GetValue("HadNoEfxModes") is int n && n == 1)
                    fx.DeleteValue(EfxProcessingModes, throwOnMissingValue: false);

                if (state.GetValue("PreviousDisableSysFx") is int previous)
                {
                    if (previous == -1)
                        fx.DeleteValue(DisableSysFx, throwOnMissingValue: false);
                    else
                        fx.SetValue(DisableSysFx, previous, RegistryValueKind.DWord);
                }
            }
        }

        hklm.DeleteSubKeyTree($@"{target.State}\{endpointGuid}", throwOnMissingSubKey: false);
    }

    /// <summary>PKEY_Devices_AudioDevice_RawProcessingSupported (changed by 0.5 installs, restored on migration).</summary>
    private const string RawProcessingSupported = "{8943b373-388c-4395-b557-bc6dbaffafdb},2";

    private static void RestartAudioService()
    {
        try
        {
            using var service = new ServiceController("Audiosrv");
            if (service.Status != ServiceControllerStatus.Stopped)
            {
                service.Stop();
                service.WaitForStatus(ServiceControllerStatus.Stopped, TimeSpan.FromSeconds(20));
            }
            service.Start();
            service.WaitForStatus(ServiceControllerStatus.Running, TimeSpan.FromSeconds(20));
        }
        catch (Exception ex)
        {
            throw new InvalidOperationException("Windows ses hizmeti yeniden başlatılamadı. Bilgisayarı yeniden başlatmak da yeterli olur.", ex);
        }
    }

    /// <summary>The existing mode list plus the modes the module needs (order kept, no duplicates).</summary>
    internal static string[] MergeModes(string[]? existing) => MergeModes(existing, RequiredModes);

    internal static string[] MergeModes(string[]? existing, string[] required)
    {
        var result = new List<string>(existing ?? Array.Empty<string>());
        foreach (var mode in required)
        {
            if (!result.Any(m => string.Equals(m?.Trim(), mode, StringComparison.OrdinalIgnoreCase)))
                result.Add(mode);
        }
        return result.ToArray();
    }

    /// <summary>
    /// True when the module is attached the old way (as stream effect, installed by 0.5 or
    /// older), so apps using raw capture such as Discord do not get the sounds.
    /// </summary>
    public static bool NeedsModeUpdate(string endpointGuid)
    {
        try
        {
            using var fx = OpenLocalMachine().OpenSubKey($@"{CaptureEndpoints}\{endpointGuid}\FxProperties");
            return fx?.GetValue(CompositeEndpointEffect) is not string[] efx || !efx.Any(IsOurs);
        }
        catch
        {
            return false;
        }
    }

    private static bool IsOurs(string value) => IsClsid(value, ClsidText);

    private static bool IsClsid(string value, string clsidText) =>
        string.Equals(value?.Trim(), clsidText, StringComparison.OrdinalIgnoreCase);

    private static bool FilesEqual(string a, string b)
    {
        var fa = new FileInfo(a);
        var fb = new FileInfo(b);
        return fa.Length == fb.Length && File.ReadAllBytes(a).AsSpan().SequenceEqual(File.ReadAllBytes(b));
    }

    /// <summary>Administrators may only read and set values on FxProperties (not create subkeys).</summary>
    private const System.Security.AccessControl.RegistryRights FxRights =
        System.Security.AccessControl.RegistryRights.ReadKey | System.Security.AccessControl.RegistryRights.SetValue;

    private static RegistryKey OpenLocalMachine() => RegistryKey.OpenBaseKey(RegistryHive.LocalMachine, RegistryView.Registry64);

    private const int MOVEFILE_DELAY_UNTIL_REBOOT = 0x4;

    [DllImport("kernel32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
    private static extern bool MoveFileEx(string existingFileName, string? newFileName, int flags);
}
