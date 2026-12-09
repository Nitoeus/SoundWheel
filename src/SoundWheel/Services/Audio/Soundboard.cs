using SoundWheel.Models;
using SoundWheel.Services.Mic;

namespace SoundWheel.Services.Audio;

/// <summary>Plays library sounds: from memory when loaded, otherwise decoded off the UI thread first.</summary>
public sealed class Soundboard : IDisposable
{
    /// <summary>SoundWheel Studio's single-instance mutex: while it runs, it owns the microphone module.</summary>
    private const string StudioMutexName = @"Local\SoundWheel.SingleInstance.7C3B1E52";

    private readonly SettingsStore _settings;
    private readonly object _randomLock = new();
    private readonly object _holdLock = new();
    private readonly Dictionary<string, string> _lastVariantPath = new();
    private readonly HashSet<string> _heldSoundIds = new();
    private string? _lastRandomSoundId;
    private volatile bool _micInstalled;

    public Soundboard(SettingsStore settings, MicFeed? mic = null)
    {
        _settings = settings;
        Mic = mic;
        Player = new AudioPlayer(mic);
        Player.Volume = settings.Current.Volume / 100f;
        Player.DeviceId = settings.Current.OutputDeviceId;
        if (mic is not null)
        {
            mic.Volume = settings.Current.MicVolume / 100f;
            mic.MuteMicWhilePlaying = settings.Current.MuteMicWhilePlaying;
            mic.IsBlocked = IsStudioRunning;
            RefreshMicModule();
            ApplyVoiceCleanup();
        }
    }

    /// <summary>Sends the noise suppression / voice gate settings to the microphone feed.</summary>
    public void ApplyVoiceCleanup()
    {
        var s = _settings.Current;
        if (Mic is not null)
        {
            Mic.MuteMicWhilePlaying = s.MuteMicWhilePlaying;
            Mic.SetVoiceCleanup(s.NoiseSuppression, s.NoiseStrength / 100f, s.VoiceGate ? s.GateThreshold / 100f : 0f);
        }
    }

    public SoundCache Cache { get; } = new();
    public AudioPlayer Player { get; }
    public MicFeed? Mic { get; }

    /// <summary>The microphone module is installed (read at start and after install/uninstall).</summary>
    public bool MicModuleInstalled => _micInstalled;

    /// <summary>Raised (on any thread) when a sound could not be played (missing or unreadable file).</summary>
    public event Action<Sound>? PlayFailed;

    /// <summary>Raised once per play when sounds should go to the microphone but SoundWheel Studio owns it.</summary>
    public event Action? StudioOwnsMic;

    public void RefreshMicModule() => _micInstalled = Mic is not null && MicFeed.IsModuleInstalled();

    public static bool IsStudioRunning()
    {
        if (Mutex.TryOpenExisting(StudioMutexName, out var mutex))
        {
            mutex.Dispose();
            return true;
        }
        return false;
    }

    public void Play(Sound sound)
    {
        var path = PickPlaybackPath(sound);
        var isPrimary = string.Equals(path, sound.Path, StringComparison.OrdinalIgnoreCase);
        if (Cache.TryGetLoaded(path, out var loaded))
        {
            Start(sound, loaded, applyTrim: isPrimary);
            return;
        }
        Task.Run(() => Start(sound, Cache.Get(path), applyTrim: isPrimary));
    }

    /// <summary>Starts a hold-to-play sound; if released while still decoding, playback is cancelled.</summary>
    public void PlayHeld(Sound sound)
    {
        lock (_holdLock)
            _heldSoundIds.Add(sound.Id);

        var path = PickPlaybackPath(sound);
        var isPrimary = string.Equals(path, sound.Path, StringComparison.OrdinalIgnoreCase);
        if (Cache.TryGetLoaded(path, out var loaded))
        {
            Start(sound, loaded, applyTrim: isPrimary, requireHeld: true);
            return;
        }
        Task.Run(() => Start(sound, Cache.Get(path), applyTrim: isPrimary, requireHeld: true));
    }

    /// <summary>Ends a hold-to-play sound (cancels pending decode or softly stops playing audio).</summary>
    public void StopHeld(Sound sound)
    {
        lock (_holdLock)
            _heldSoundIds.Remove(sound.Id);
        Player.Stop(sound.Id, soft: true);
    }

    /// <summary>Picks a random sound from <paramref name="board"/> (avoiding an immediate repeat when possible) and plays it.</summary>
    public Sound? PlayRandom(Board board)
    {
        if (board.Sounds.Count == 0)
            return null;
        Sound chosen;
        lock (_randomLock)
        {
            if (board.Sounds.Count == 1)
            {
                chosen = board.Sounds[0];
            }
            else
            {
                var candidates = board.Sounds.Where(s => s.Id != _lastRandomSoundId).ToList();
                if (candidates.Count == 0)
                    candidates = board.Sounds;
                chosen = candidates[Random.Shared.Next(candidates.Count)];
            }
            _lastRandomSoundId = chosen.Id;
        }
        Play(chosen);
        return chosen;
    }

    /// <summary>Picks the file path to play for <paramref name="sound"/> (randomizing across variants when present).</summary>
    internal string PickPlaybackPath(Sound sound)
    {
        if (!sound.HasVariants)
            return sound.Path;

        var pool = new List<string>(1 + sound.Variants!.Count);
        if (!string.IsNullOrWhiteSpace(sound.Path))
            pool.Add(sound.Path);
        foreach (var v in sound.Variants)
        {
            if (!string.IsNullOrWhiteSpace(v))
                pool.Add(v);
        }
        if (pool.Count <= 1)
            return sound.Path;

        lock (_randomLock)
        {
            _lastVariantPath.TryGetValue(sound.Id, out var last);
            var candidates = pool.Where(p => !string.Equals(p, last, StringComparison.OrdinalIgnoreCase)).ToList();
            if (candidates.Count == 0)
                candidates = pool;
            var picked = candidates[Random.Shared.Next(candidates.Count)];
            _lastVariantPath[sound.Id] = picked;
            return picked;
        }
    }

    /// <summary>Stops the sound (150 ms fade-out) if it is playing; otherwise plays it.</summary>
    public void Toggle(Sound sound)
    {
        if (Player.IsPlaying(sound.Id))
            Player.Stop(sound.Id, soft: true);
        else
            Play(sound);
    }

    /// <summary>Plays a part of a sound on the headphones only (the trim editor).</summary>
    public PlayingSound? Preview(Sound sound, CachedSound cached, int startMs, int endMs) =>
        Player.Play("preview:" + sound.Id, sound.Name, cached, sound.Volume / 100f, overlap: false,
            toMic: false, trimStartMs: startMs, trimEndMs: endMs, speed: sound.Speed);

    public void StopAll() => Player.StopAll(soft: true);

    /// <summary>Progress of the sounds playing now, by sound id (the latest one wins).</summary>
    public IReadOnlyDictionary<string, double> Progress()
    {
        var result = new Dictionary<string, double>();
        foreach (var p in Player.Playing)
            result[p.SoundId] = p.Progress;
        return result;
    }

    /// <summary>Loads hotkeys and the active wheel into memory, and probes the length of the rest.</summary>
    public void Preload()
    {
        var selectedId = _settings.Current.SelectedBoardId;
        var activeBoard = _settings.Current.Boards.FirstOrDefault(b => b.Id == selectedId)
                          ?? _settings.Current.Boards.FirstOrDefault();
        foreach (var board in _settings.Current.Boards)
        {
            var isActive = ReferenceEquals(board, activeBoard);
            for (var i = 0; i < board.Sounds.Count; i++)
            {
                var s = board.Sounds[i];
                Cache.Enqueue(s.Path, decode: s.Hotkey is not null || (isActive && i < AppSettings.MaxWheelSlices));
            }
        }
    }

    /// <summary>Pre-decodes the wheel slices of <paramref name="board"/> when switching lists.</summary>
    public void PreloadBoard(Board board)
    {
        for (var i = 0; i < board.Sounds.Count && i < AppSettings.MaxWheelSlices; i++)
        {
            var s = board.Sounds[i];
            if (!Cache.TryGetLoaded(s.Path, out _))
                Cache.Enqueue(s.Path, decode: true);
        }
    }

    private void Start(Sound sound, CachedSound? cached, bool applyTrim = true, bool requireHeld = false)
    {
        if (requireHeld)
        {
            lock (_holdLock)
            {
                if (!_heldSoundIds.Contains(sound.Id))
                    return;
            }
        }
        if (cached is null)
        {
            PlayFailed?.Invoke(sound);
            return;
        }
        var toMic = _settings.Current.SendToMic && _micInstalled;
        if (toMic && IsStudioRunning())
        {
            toMic = false;
            StudioOwnsMic?.Invoke();
        }
        Player.Play(sound.Id, sound.Name, cached, sound.Volume / 100f, _settings.Current.Overlap,
            toMic, applyTrim ? sound.TrimStartMs : 0, applyTrim ? sound.TrimEndMs : 0, sound.Loop, sound.Speed);
    }

    public void Dispose()
    {
        Player.Dispose();
        Mic?.Dispose();
    }
}
