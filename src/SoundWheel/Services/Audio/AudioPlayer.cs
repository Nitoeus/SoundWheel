using NAudio.CoreAudioApi;
using NAudio.Wave;
using NAudio.Wave.SampleProviders;
using SoundWheel.Services.Mic;

namespace SoundWheel.Services.Audio;

/// <summary>
/// Plays sounds on the headphones (one shared-mode WASAPI stream with a small buffer) and,
/// when asked, into the microphone (<see cref="MicFeed"/>). The headphone stream opens with
/// the first sound and closes after a while of silence; the microphone writer sleeps when
/// nothing plays. So the app costs nothing while idle.
/// </summary>
public sealed class AudioPlayer : IDisposable
{
    private const int LatencyMs = 40;
    private static readonly TimeSpan IdleStop = TimeSpan.FromSeconds(20);

    private readonly object _lock = new();
    private readonly List<PlayingSound> _playing = new();
    private readonly HashSet<PlayingSound> _micPlaying = new();
    private readonly MixingSampleProvider _mixer = new(SoundCache.MixFormat) { ReadFully = true };
    private readonly VolumeSampleProvider _master;
    private readonly ISampleProvider _headphoneChain;
    private readonly System.Threading.Timer _idleTimer;
    private WasapiOut? _output;
    private MMDevice? _outputDevice;
    private string? _deviceId;
    private bool _disposed;

    public AudioPlayer(MicFeed? mic = null)
    {
        Mic = mic;
        _master = new VolumeSampleProvider(_mixer);
        _headphoneChain = new SoftClipSampleProvider(_master);
        _idleTimer = new System.Threading.Timer(_ => CloseOutput(onlyIfIdle: true), null, Timeout.Infinite, Timeout.Infinite);
    }

    /// <summary>The microphone side (null in tests).</summary>
    public MicFeed? Mic { get; }

    /// <summary>Raised (on any thread) when a sound starts or ends.</summary>
    public event EventHandler? PlayingChanged;

    /// <summary>Raised (on any thread) when the first microphone-routed sound starts playing.</summary>
    public event EventHandler? MicPlaybackStarted;

    /// <summary>Raised (on any thread) when the last microphone-routed sound ends.</summary>
    public event EventHandler? MicPlaybackStopped;

    /// <summary>True while at least one sound is playing into the microphone.</summary>
    public bool IsPlayingOnMic
    {
        get { lock (_lock) return _micPlaying.Count > 0; }
    }

    public bool IsPlaying(string soundId)
    {
        lock (_lock)
            return _playing.Any(p => p.SoundId == soundId && !p.IsStopping);
    }

    /// <summary>Headphone volume 0..1.</summary>
    public float Volume
    {
        get => _master.Volume;
        set => _master.Volume = Math.Clamp(value, 0f, 1f);
    }

    /// <summary>Output device id; null = Windows default. Takes effect with the next sound.</summary>
    public string? DeviceId
    {
        get => _deviceId;
        set
        {
            if (_deviceId == value)
                return;
            _deviceId = value;
            CloseOutput();
        }
    }

    public IReadOnlyList<PlayingSound> Playing
    {
        get { lock (_lock) return _playing.ToArray(); }
    }

    /// <summary>
    /// Starts a sound on the headphones and, with <paramref name="toMic"/>, in the microphone.
    /// <paramref name="overlap"/> false stops the others first. Null when no output could play it.
    /// </summary>
    public PlayingSound? Play(string soundId, string name, CachedSound sound, float gain, bool overlap,
        bool toMic = false, int trimStartMs = 0, int trimEndMs = 0, bool loop = false, float speed = 1f)
    {
        if (_disposed)
            return null;
        if (!overlap)
            StopAll(soft: false);
        var playing = new PlayingSound(soundId, name, sound, gain, trimStartMs, trimEndMs, loop, speed);
        playing.Finished += OnFinished;

        var micStarted = false;
        lock (_lock)
        {
            var headphones = EnsureOutput();
            var mic = toMic && Mic is not null;
            if (!headphones && !mic)
                return null;
            // Every voice exists before any output reads one (so "finished" counts them all).
            var headVoice = headphones ? playing.CreateVoice(_mixer) : null;
            var micVoice = mic ? playing.CreateVoice(Mic!) : null;
            _playing.Add(playing);
            if (micVoice is not null)
            {
                var wasEmpty = _micPlaying.Count == 0;
                _micPlaying.Add(playing);
                micStarted = wasEmpty;
            }
            _idleTimer.Change(Timeout.Infinite, Timeout.Infinite);
            if (headVoice is not null)
                _mixer.AddMixerInput(headVoice);
            if (micVoice is not null)
                Mic!.Add(micVoice);
        }
        if (micStarted)
            MicPlaybackStarted?.Invoke(this, EventArgs.Empty);
        PlayingChanged?.Invoke(this, EventArgs.Empty);
        return playing;
    }

    /// <summary>Stops the sounds of <paramref name="soundId"/>; false when it was not playing.</summary>
    public bool Stop(string soundId, bool soft = true)
    {
        PlayingSound[] matching;
        lock (_lock)
            matching = _playing.Where(p => p.SoundId == soundId).ToArray();
        foreach (var p in matching)
            p.Stop(soft);
        return matching.Length > 0;
    }

    public void StopAll(bool soft = true)
    {
        PlayingSound[] all;
        lock (_lock)
            all = _playing.ToArray();
        foreach (var p in all)
            p.Stop(soft);
    }

    public void Dispose()
    {
        if (_disposed)
            return;
        _disposed = true;
        _idleTimer.Dispose();
        bool micStopped;
        lock (_lock)
        {
            micStopped = _micPlaying.Count > 0;
            _micPlaying.Clear();
        }
        CloseOutput();
        if (micStopped)
            MicPlaybackStopped?.Invoke(this, EventArgs.Empty);
    }

    /// <summary>
    /// Runs on an audio thread inside a mixer's lock, so the bookkeeping moves to the thread
    /// pool (taking <see cref="_lock"/> here could deadlock with <see cref="Play"/>).
    /// </summary>
    private void OnFinished(PlayingSound sound) => ThreadPool.QueueUserWorkItem(_ => HandleFinished(sound));

    private void HandleFinished(PlayingSound sound)
    {
        var micStopped = false;
        lock (_lock)
        {
            if (!_playing.Remove(sound))
                return;
            if (_micPlaying.Remove(sound) && _micPlaying.Count == 0)
                micStopped = true;
            if (_playing.Count == 0 && !_disposed)
                _idleTimer.Change(IdleStop, Timeout.InfiniteTimeSpan);
        }
        if (micStopped)
            MicPlaybackStopped?.Invoke(this, EventArgs.Empty);
        PlayingChanged?.Invoke(this, EventArgs.Empty);
    }

    /// <summary>Opens the headphone device if needed. Called under the lock.</summary>
    private bool EnsureOutput()
    {
        if (_output is not null)
            return true;
        MMDevice? device = null;
        WasapiOut? output = null;
        try
        {
            using var enumerator = new MMDeviceEnumerator();
            device = _deviceId is null
                ? enumerator.GetDefaultAudioEndpoint(DataFlow.Render, Role.Multimedia)
                : enumerator.GetDevice(_deviceId);
            output = new WasapiOut(device, AudioClientShareMode.Shared, true, LatencyMs);
            output.Init(_headphoneChain);
            output.PlaybackStopped += (_, e) =>
            {
                if (e.Exception is null)
                    return;
                // Device unplugged or changed: drop it; the next sound opens the device again.
                Log.Warn("Audio output stopped", e.Exception);
                ThreadPool.QueueUserWorkItem(_ => CloseOutput(output));
            };
            output.Play();
            _outputDevice = device;
            _output = output;
            return true;
        }
        catch (Exception ex)
        {
            try { output?.Dispose(); } catch { /* best effort */ }
            try { device?.Dispose(); } catch { /* best effort */ }
            Log.Error("Audio output could not be opened", ex);
            return false;
        }
    }

    /// <summary>
    /// Closes the headphone stream (only <paramref name="only"/> when given) and ends the
    /// headphone voices on it. Stopping waits for the audio thread, so never under the lock.
    /// </summary>
    private void CloseOutput(WasapiOut? only = null, bool onlyIfIdle = false)
    {
        WasapiOut? output;
        MMDevice? device;
        PlayingSound[] affected;
        lock (_lock)
        {
            output = _output;
            if (output is null || (only is not null && !ReferenceEquals(output, only)) || (onlyIfIdle && _playing.Count > 0))
                return;
            device = _outputDevice;
            _output = null;
            _outputDevice = null;
            _mixer.RemoveAllMixerInputs();
            affected = _playing.ToArray();
        }
        try
        {
            output.Stop();
            output.Dispose();
        }
        catch (Exception ex)
        {
            Log.Warn("Closing the audio output failed", ex);
        }
        try
        {
            device?.Dispose();
        }
        catch (Exception ex)
        {
            Log.Warn("Disposing the audio output device failed", ex);
        }
        foreach (var p in affected)
            p.Abandon(_mixer);
    }
}
