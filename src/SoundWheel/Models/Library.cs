namespace SoundWheel.Models;

/// <summary>One sound of the library.</summary>
public sealed class Sound
{
    public string Id { get; set; } = Guid.NewGuid().ToString("N");
    public string Name { get; set; } = string.Empty;
    public string? Icon { get; set; }

    /// <summary>Full path of the audio file.</summary>
    public string Path { get; set; } = string.Empty;

    /// <summary>Percent, 0..<see cref="MaxVolume"/>.</summary>
    public int Volume { get; set; } = 100;

    public const int MaxVolume = 100;

    /// <summary>Playback starts this far into the file (ms).</summary>
    public int TrimStartMs { get; set; }

    /// <summary>Playback stops here (ms from the file start); 0 = at the end of the file.</summary>
    public int TrimEndMs { get; set; }

    [System.Text.Json.Serialization.JsonIgnore]
    public bool IsTrimmed => TrimStartMs > 0 || TrimEndMs > 0;

    /// <summary>Plays this sound directly (no wheel needed).</summary>
    public HotkeyBinding? Hotkey { get; set; }

    /// <summary>True: repeats continuously until stopped (for ambience / music loops).</summary>
    public bool Loop { get; set; }

    /// <summary>Playback speed / pitch multiplier (0.5..2.0, default 1.0).</summary>
    public float Speed { get; set; } = 1.0f;

    [System.Text.Json.Serialization.JsonIgnore]
    public bool IsSpeedChanged => Math.Abs(Speed - 1.0f) >= 0.01f;

    /// <summary>True: hotkey plays while held down and stops as soon as the key is released.</summary>
    public bool HoldToPlay { get; set; }

    /// <summary>Optional extra audio paths; when set, each play picks one at random (including <see cref="Path"/>).</summary>
    public List<string>? Variants { get; set; }

    [System.Text.Json.Serialization.JsonIgnore]
    public bool HasVariants => Variants is { Count: > 0 };

    public void Normalize()
    {
        if (string.IsNullOrWhiteSpace(Id))
            Id = Guid.NewGuid().ToString("N");
        Name = (Name ?? string.Empty).Trim();
        if (Name.Length == 0)
            Name = System.IO.Path.GetFileNameWithoutExtension(Path ?? string.Empty);
        Icon = string.IsNullOrWhiteSpace(Icon) ? null : Icon.Trim();
        Path ??= string.Empty;
        Volume = Math.Clamp(Volume, 0, MaxVolume);
        Speed = float.IsFinite(Speed) ? Math.Clamp((float)Math.Round(Speed, 2), 0.5f, 2.0f) : 1.0f;
        TrimStartMs = Math.Max(0, TrimStartMs);
        TrimEndMs = Math.Max(0, TrimEndMs);
        if (TrimEndMs > 0 && TrimEndMs <= TrimStartMs)
            TrimEndMs = 0;
        if (Hotkey is { IsValid: false })
            Hotkey = null;
        if (Variants is not null)
        {
            var seen = new HashSet<string>(StringComparer.OrdinalIgnoreCase);
            if (!string.IsNullOrWhiteSpace(Path))
                seen.Add(Path);
            var clean = new List<string>();
            foreach (var v in Variants)
            {
                if (string.IsNullOrWhiteSpace(v))
                    continue;
                var trimmed = v.Trim();
                if (seen.Add(trimmed))
                    clean.Add(trimmed);
            }
            Variants = clean.Count > 0 ? clean : null;
        }
    }

    /// <summary>Turns a raw audio filename into a readable title (replaces _ / - and capitalizes lowercase words).</summary>
    public static string CleanFileName(string path)
    {
        var raw = System.IO.Path.GetFileNameWithoutExtension(path ?? string.Empty).Trim();
        if (raw.Length == 0)
            return string.Empty;

        var parts = raw.Split(new[] { '_', '-', ' ' }, StringSplitOptions.RemoveEmptyEntries);
        if (parts.Length == 0)
            return raw;

        var textInfo = System.Globalization.CultureInfo.CurrentCulture.TextInfo;
        for (var i = 0; i < parts.Length; i++)
        {
            var part = parts[i];
            if (!part.Any(char.IsUpper) && char.IsLetter(part[0]))
                parts[i] = textInfo.ToUpper(part[0]) + part[1..];
        }
        return string.Join(' ', parts);
    }
}

/// <summary>A list of sounds ("Klasik", "Memeler", …). Its first sounds also form a wheel page.</summary>
public sealed class Board
{
    public string Id { get; set; } = Guid.NewGuid().ToString("N");
    public string Name { get; set; } = "Yeni liste";
    public string? Icon { get; set; }
    /// <summary>Whether the list is offered on the wheel (scrolling switches between the shown lists).</summary>
    public bool ShowOnWheel { get; set; } = true;
    public List<Sound> Sounds { get; set; } = new();

    /// <summary>The lists the wheel scrolls through: the ones marked to show, or all of them when none is.</summary>
    public static List<Board> WheelBoards(IReadOnlyList<Board> boards)
    {
        var shown = boards.Where(b => b.ShowOnWheel).ToList();
        return shown.Count > 0 ? shown : boards.ToList();
    }

    public void Normalize()
    {
        if (string.IsNullOrWhiteSpace(Id))
            Id = Guid.NewGuid().ToString("N");
        Name = string.IsNullOrWhiteSpace(Name) ? "Liste" : Name.Trim();
        Icon = string.IsNullOrWhiteSpace(Icon) ? null : Icon.Trim();
        Sounds ??= new List<Sound>();
        Sounds.RemoveAll(s => s is null);
        foreach (var s in Sounds)
            s.Normalize();
    }
}

/// <summary>Per-game / per-app push-to-talk key override (matched by foreground process name).</summary>
public sealed class PttProfile
{
    public string ProcessName { get; set; } = string.Empty;
    public int Key { get; set; }

    [System.Text.Json.Serialization.JsonIgnore]
    public string KeyName => Key > 0 ? HotkeyBinding.KeyName(Key) : "Yok";

    public void Normalize()
    {
        ProcessName = NormalizeProcessName(ProcessName);
        if (Key is < 0 or >= 256)
            Key = 0;
    }

    public static string NormalizeProcessName(string? name)
    {
        var s = (name ?? string.Empty).Trim();
        if (s.EndsWith(".exe", StringComparison.OrdinalIgnoreCase))
            s = s[..^4];
        return s;
    }
}

/// <summary>Everything the app stores (%APPDATA%\SoundWheel Lite\settings.json).</summary>
public sealed class AppSettings
{
    public const int MaxWheelSlices = 12;

    public List<Board> Boards { get; set; } = new();
    public string? SelectedBoardId { get; set; }

    /// <summary>Output device id (null = Windows default).</summary>
    public string? OutputDeviceId { get; set; }

    /// <summary>Master volume 0..100.</summary>
    public int Volume { get; set; } = 50;

    /// <summary>True: sounds play over each other. False: a new sound stops the others.</summary>
    public bool Overlap { get; set; }

    public HotkeyBinding? WheelHotkey { get; set; } = new(HotkeyModifiers.Alt, 0x51);   // Alt + Q
    public HotkeyBinding? StopHotkey { get; set; } = new(HotkeyModifiers.Alt, 0x57);    // Alt + W

    /// <summary>Optional global hotkey that plays a random sound from the active list.</summary>
    public HotkeyBinding? RandomHotkey { get; set; }

    /// <summary>Wheel diameter in device independent pixels.</summary>
    public double WheelSize { get; set; } = 520;

    /// <summary>The wheel opens in the middle of the screen (of the monitor the cursor is on) instead of at the cursor.</summary>
    public bool WheelAtCenter { get; set; } = true;

    /// <summary>Blocks mouse clicks and keyboard keys from reaching the game while the wheel is open.</summary>
    public bool WheelBlockInput { get; set; }

    /// <summary>"system" (follow Windows; the default, so a fresh install matches Windows), "light" or "dark".</summary>
    public string Theme { get; set; } = "system";

    /// <summary>"system" (auto from Windows UI language), "tr" or "en".</summary>
    public string Language { get; set; } = "system";

    /// <summary>The close button hides to the tray (the hotkeys keep working).</summary>
    public bool CloseToTray { get; set; } = true;

    /// <summary>Cleans underscores, hyphens and casing from filenames when adding new sounds.</summary>
    public bool AutoFormatNames { get; set; } = true;

    /// <summary>Gives new sounds an emoji picked from the words in their file name.</summary>
    public bool AutoEmoji { get; set; } = true;

    /// <summary>Automatically checks GitHub Releases once shortly after startup.</summary>
    public bool AutoCheckUpdates { get; set; } = true;

    public string AccentColor { get; set; } = "#22C55E";

    /// <summary>Sounds also go into the microphone (through the microphone module).</summary>
    public bool SendToMic { get; set; } = true;

    /// <summary>Level of the sounds in the microphone, percent 0..100.</summary>
    public int MicVolume { get; set; } = 50;

    /// <summary>True: mutes the user's own microphone voice while a soundboard clip is playing into the mic.</summary>
    public bool MuteMicWhilePlaying { get; set; }

    /// <summary>
    /// The microphone module cleans the voice (RNNoise) before the sounds are mixed in, so apps
    /// like Discord can run without their own noise suppression (which would filter the sounds).
    /// </summary>
    public bool NoiseSuppression { get; set; }

    /// <summary>Noise suppression strength, percent 0..100 (blend of original and cleaned voice).</summary>
    public int NoiseStrength { get; set; } = 100;

    /// <summary>Voice gate: the microphone is pulled down (-45 dB) while you are not talking.</summary>
    public bool VoiceGate { get; set; } = true;

    /// <summary>Voice probability (percent 5..95) below which the gate closes. Higher cuts more.</summary>
    public int GateThreshold { get; set; } = 50;

    /// <summary>True: holds the configured push-to-talk key while sounds play into the microphone.</summary>
    public bool PttEnabled { get; set; }

    /// <summary>Win32 virtual-key code of the push-to-talk key (0 = none; supports keyboard and mouse 0x04..0x06).</summary>
    public int PttKey { get; set; }

    /// <summary>How long the push-to-talk key stays held after the last sound ends (ms).</summary>
    public int PttReleaseDelayMs { get; set; } = 300;

    /// <summary>Optional per-process push-to-talk key overrides (e.g. VALORANT-Win64-Shipping → V).</summary>
    public List<PttProfile> PttProfiles { get; set; } = new();

    /// <summary>True: keeps the last N seconds of desktop/game/Discord audio in memory for instant clips.</summary>
    public bool ClipEnabled { get; set; }

    /// <summary>How many seconds of output audio the clip ring buffer retains (5..30).</summary>
    public int ClipSeconds { get; set; } = 10;

    /// <summary>True: strips leading and trailing silence automatically when saving an instant clip.</summary>
    public bool ClipAutoTrimSilence { get; set; } = true;

    /// <summary>Global hotkey that saves the buffered clip into the clips board.</summary>
    public HotkeyBinding? ClipHotkey { get; set; } = new(HotkeyModifiers.Alt, 0x43); // Alt + C

    /// <summary>Id of the auto-created board where saved clips are placed.</summary>
    public string? ClipBoardId { get; set; }

    /// <summary>True: shows a brief click-through on-screen toast.</summary>
    public bool OsdEnabled { get; set; } = true;

    /// <summary>True: shows the OSD toast when a sound is played or stopped.</summary>
    public bool OsdOnPlay { get; set; } = true;

    /// <summary>True: shows the OSD toast when an instant clip is saved.</summary>
    public bool OsdOnClip { get; set; } = true;

    public void Normalize()
    {
        Boards ??= new List<Board>();
        Boards.RemoveAll(b => b is null);
        if (Boards.Count == 0)
            Boards.Add(new Board { Name = "Seslerim", Icon = "🎵" });
        foreach (var b in Boards)
            b.Normalize();
        if (Boards.All(b => b.Id != SelectedBoardId))
            SelectedBoardId = Boards[0].Id;
        Volume = Math.Clamp(Volume, 0, 100);
        MicVolume = Math.Clamp(MicVolume, 0, 100);
        if (PttKey is < 0 or >= 256)
            PttKey = 0;
        PttReleaseDelayMs = Math.Clamp(PttReleaseDelayMs, 0, 3000);
        NoiseStrength = Math.Clamp(NoiseStrength, 0, 100);
        GateThreshold = Math.Clamp(GateThreshold, 5, 95);
        Theme = Services.ThemeManager.Normalize(Theme);
        Language = Services.LocalizationManager.Normalize(Language);
        WheelSize = double.IsFinite(WheelSize) ? Math.Clamp(WheelSize, 240, 640) : 520;
        if (WheelHotkey is { IsValid: false })
            WheelHotkey = null;
        if (StopHotkey is { IsValid: false })
            StopHotkey = null;
        if (RandomHotkey is { IsValid: false })
            RandomHotkey = null;
        if (ClipHotkey is { IsValid: false })
            ClipHotkey = null;
        PttProfiles ??= new List<PttProfile>();
        PttProfiles.RemoveAll(p => p is null);
        foreach (var p in PttProfiles)
            p.Normalize();
        PttProfiles.RemoveAll(p => string.IsNullOrWhiteSpace(p.ProcessName) || p.Key <= 0);
        ClipSeconds = Math.Clamp(ClipSeconds, 5, 30);
        if (string.IsNullOrWhiteSpace(ClipBoardId))
            ClipBoardId = null;
        // Green is the app's colour; the old purple default becomes green too.
        if (string.IsNullOrWhiteSpace(AccentColor) || string.Equals(AccentColor, "#7C5CFF", StringComparison.OrdinalIgnoreCase))
            AccentColor = "#22C55E";
    }
}
