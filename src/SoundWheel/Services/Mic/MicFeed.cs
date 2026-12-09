using System.Diagnostics;
using System.IO;
using System.IO.MemoryMappedFiles;
using System.Runtime.InteropServices;
using NAudio.Wave;
using NAudio.Wave.SampleProviders;
using SoundWheel.Services.Audio;

namespace SoundWheel.Services.Mic;

/// <summary>What the microphone side is doing.</summary>
public enum MicState
{
    /// <summary>Not sending (nothing playing, or no module loaded).</summary>
    Idle,

    /// <summary>Sending, but no module mixes it right now (no app records the microphone).</summary>
    NoListener,

    /// <summary>The module mixes the sounds into the microphone right now.</summary>
    Active,

    /// <summary>The module in memory speaks another protocol version.</summary>
    Incompatible,
}

/// <summary>
/// Sends sounds into the microphone through the microphone module (an audio effect inside
/// Windows' audio engine that mixes a shared ring buffer into the recorded voice).
/// <para>
/// Costs nothing while idle: the writer thread only runs while sounds are playing (plus a
/// second of silence), then clears the "enabled" flag, closes the buffer and sleeps until
/// the next sound. The exception is voice cleanup (noise suppression + voice gate, done by
/// the module on the voice before the sounds are mixed in): while it is switched on, the
/// thread wakes twice a second to keep the module's "app alive" heartbeat fresh. While running it uses the real-time audio scheduling class (MMCSS) and
/// writes ~50 ms ahead in 10 ms blocks; the module keeps a 40 ms cushion.
/// </para>
/// </summary>
public sealed class MicFeed : IDisposable
{
    private const int BlockFrames = 480;            // 10 ms
    private const int LeadFrames = 2400;            // write 50 ms ahead
    private const int MaxCatchUpFrames = 48000;     // after a stall, skip instead of bursting
    private const int IdleAfterMs = 1000;
    private const int ReconnectMs = 1000;
    private const int ModuleActiveTimeoutMs = 1000;
    private const int CleanupTickMs = 500;          // module drops effects after 3 s without a heartbeat

    private readonly string _mappingName;
    private readonly MixingSampleProvider _mixer;
    private readonly VolumeSampleProvider _volume;
    private readonly ISampleProvider _output;
    private readonly float[] _block = new float[BlockFrames * MixProtocol.Channels];
    private readonly AutoResetEvent _wake = new(false);
    private readonly object _threadLock = new();
    private Thread? _thread;
    private volatile bool _running = true;
    private MemoryMappedFile? _mapping;
    private MemoryMappedViewAccessor? _view;
    private long _writeFrame;
    private long _lastConnectAttempt = long.MinValue / 2;
    private volatile MicState _state = MicState.Idle;
    private volatile bool _cleanup;
    private volatile float _noiseStrength = 1f;
    private volatile float _gateThreshold;
    private volatile bool _cleanupLive;
    private volatile bool _muteMicWhilePlaying;

    public MicFeed(string mappingName = MixProtocol.MappingName)
    {
        _mappingName = mappingName;
        _mixer = new MixingSampleProvider(SoundCache.MixFormat) { ReadFully = true };
        _volume = new VolumeSampleProvider(_mixer);
        _output = new SoftClipSampleProvider(_volume);
    }

    /// <summary>0..1 (100 %).</summary>
    public float Volume
    {
        get => _volume.Volume;
        set => _volume.Volume = Math.Clamp(value, 0f, 1f);
    }

    /// <summary>True: mutes the user's own microphone voice while a soundboard clip is playing.</summary>
    public bool MuteMicWhilePlaying
    {
        get => _muteMicWhilePlaying;
        set => _muteMicWhilePlaying = value;
    }

    public MicState State => _state;

    /// <summary>
    /// Returns true while another app (SoundWheel Studio) owns the module; voice cleanup then
    /// leaves the shared header alone.
    /// </summary>
    public Func<bool>? IsBlocked { get; set; }

    /// <summary>Voice cleanup is on and a module is applying it right now.</summary>
    public bool VoiceCleanupLive => _cleanup && _cleanupLive;

    /// <summary>
    /// Noise suppression (RNNoise) on the voice, and the voice gate that pulls the microphone
    /// down between words. Applied by the module before the sounds are mixed in, so the sounds
    /// are never filtered. <paramref name="gateThreshold"/> 0 turns the gate off.
    /// </summary>
    public void SetVoiceCleanup(bool enabled, float strength, float gateThreshold)
    {
        _noiseStrength = Math.Clamp(strength, 0f, 1f);
        _gateThreshold = Math.Clamp(gateThreshold, 0f, 0.99f);
        _cleanup = enabled;
        if (!_running)
            return;
        if (enabled)
            EnsureThread();
        if (_thread is not null)
            _wake.Set(); // apply now (or let a cleanup loop end)
    }

    /// <summary>Raised on the writer thread when <see cref="State"/> changes.</summary>
    public event Action<MicState>? StateChanged;

    /// <summary>Starts sending <paramref name="voice"/> (wakes the writer if it sleeps).</summary>
    public void Add(ISampleProvider voice)
    {
        if (!_running)
            return;
        _mixer.AddMixerInput(voice);
        EnsureThread();
        _wake.Set();
    }

    // ---- Module state queries (cheap; no admin needed) -----------------------------------

    /// <summary>True when the module is registered and attached to at least one microphone.</summary>
    public static bool IsModuleInstalled()
    {
        try
        {
            return ApoRegistration.IsRegistered() && ApoRegistration.AttachedEndpoints().Count > 0;
        }
        catch (Exception ex)
        {
            Log.Warn("Module state could not be read", ex);
            return false;
        }
    }

    /// <summary>True when a module is loaded right now (some app has the microphone open).</summary>
    public bool IsModuleLoaded()
    {
        if (_view is not null)
            return true;
        try
        {
            using var mapping = MemoryMappedFile.OpenExisting(_mappingName, MemoryMappedFileRights.Read);
            return true;
        }
        catch (Exception)
        {
            return false;
        }
    }

    /// <summary>
    /// Reads the live microphone voice peak (0..1) reported by the APO module, or 0 when no
    /// module is loaded. Call only while the Microphone settings view is visible (zero idle cost).
    /// </summary>
    public float ReadMicPeak()
    {
        try
        {
            var view = _view;
            if (view is not null)
                return ClampPeak(view.ReadSingle(MixProtocol.OffApoMicPeak));

            using var mapping = MemoryMappedFile.OpenExisting(_mappingName, MemoryMappedFileRights.Read);
            using var snap = mapping.CreateViewAccessor(0, MixProtocol.HeaderBytes, MemoryMappedFileAccess.Read);
            if (snap.ReadUInt32(MixProtocol.OffMagic) != MixProtocol.Magic)
                return 0f;
            var beat = snap.ReadInt64(MixProtocol.OffApoHeartbeat);
            if (beat <= 0 || Environment.TickCount64 - beat >= ModuleActiveTimeoutMs)
                return 0f;
            return ClampPeak(snap.ReadSingle(MixProtocol.OffApoMicPeak));
        }
        catch
        {
            return 0f;
        }

        static float ClampPeak(float v) => float.IsFinite(v) ? Math.Clamp(v, 0f, 1f) : 0f;
    }

    public void Dispose()
    {
        if (!_running)
            return;
        _running = false;
        _wake.Set();
        if (_thread is not null && !_thread.Join(TimeSpan.FromSeconds(2)))
            Log.Warn("Microphone writer thread did not exit in time");
        else
            Disconnect();
        _mixer.RemoveAllMixerInputs();
        _wake.Dispose();
    }

    // ---- Writer thread -------------------------------------------------------------------

    private void EnsureThread()
    {
        if (_thread is not null)
            return;
        lock (_threadLock)
        {
            if (_thread is not null)
                return;
            _thread = new Thread(Run)
            {
                Name = "SoundWheel microphone writer",
                IsBackground = true,
                Priority = ThreadPriority.AboveNormal,
            };
            _thread.Start();
        }
    }

    private void Run()
    {
        uint taskIndex = 0;
        var mmcss = AvSetMmThreadCharacteristics("Pro Audio", ref taskIndex);
        if (mmcss == IntPtr.Zero)
            Log.Info("MMCSS not available for the microphone writer");
        try
        {
            while (_running)
            {
                if (_mixer.MixerInputs.Any())
                {
                    Stream();
                }
                else if (_cleanup)
                {
                    KeepCleaning();
                }
                else
                {
                    Disconnect();
                    _cleanupLive = false;
                    SetState(MicState.Idle);
                    _wake.WaitOne();
                }
            }
            Disconnect();
        }
        finally
        {
            if (mmcss != IntPtr.Zero)
                AvRevertMmThreadCharacteristics(mmcss);
        }
    }

    /// <summary>Writes in real time until a second after the last sound ended.</summary>
    private void Stream()
    {
        var clock = Stopwatch.StartNew();
        long produced = 0;
        var lastSound = Environment.TickCount64;
        _lastConnectAttempt = long.MinValue / 2; // try to connect right away

        while (_running)
        {
            try
            {
                var now = Environment.TickCount64;
                if (_view is null && now - _lastConnectAttempt >= ReconnectMs)
                    TryConnect(now);

                var target = (long)(clock.Elapsed.TotalSeconds * MixProtocol.SampleRate) + LeadFrames;
                if (target - produced > MaxCatchUpFrames)
                    produced = target - LeadFrames; // the thread was stalled (sleep, debugger...)
                while (produced < target)
                {
                    var read = _output.Read(_block, 0, _block.Length); // ReadFully: always a full block
                    if (_view is not null)
                        WriteBlock(read / MixProtocol.Channels);
                    produced += BlockFrames;
                }

                if (_view is not null)
                    UpdateHeader(now);
                else if (_state != MicState.Incompatible)
                    SetState(MicState.NoListener);

                if (_mixer.MixerInputs.Any())
                    lastSound = now;
                else if (now - lastSound > IdleAfterMs)
                    break;
            }
            catch (Exception ex)
            {
                Log.Warn("Microphone writer failed; reconnecting", ex);
                Disconnect();
            }
            Thread.Sleep(5);
        }
        // The caller (Run) disconnects, or keeps the connection for voice cleanup.
    }

    /// <summary>
    /// No sounds, but voice cleanup is on: keep the module's effect flags and heartbeat fresh.
    /// Returns when a sound starts, cleanup is switched off or the feed is disposed.
    /// </summary>
    private void KeepCleaning()
    {
        _lastConnectAttempt = long.MinValue / 2;
        if (_state != MicState.Incompatible)
            SetState(MicState.Idle);
        while (_running && _cleanup && !_mixer.MixerInputs.Any())
        {
            try
            {
                var now = Environment.TickCount64;
                if (IsBlocked?.Invoke() == true)
                {
                    Disconnect(clearFlags: false); // the other app writes the header now
                    _cleanupLive = false;
                }
                else
                {
                    if (_view is null && now - _lastConnectAttempt >= ReconnectMs)
                        TryConnect(now);
                    if (_view is { } view)
                    {
                        WriteFlags(view, 0u, now);
                        var moduleBeat = view.ReadInt64(MixProtocol.OffApoHeartbeat);
                        _cleanupLive = moduleBeat > 0 && now - moduleBeat < ModuleActiveTimeoutMs;
                    }
                    else
                    {
                        _cleanupLive = false;
                    }
                }
            }
            catch (Exception ex)
            {
                Log.Warn("Voice cleanup heartbeat failed; reconnecting", ex);
                Disconnect();
            }
            _wake.WaitOne(CleanupTickMs);
        }
    }

    /// <summary>Writes the flags (plus the cleanup bits and parameters) and the app heartbeat.</summary>
    private void WriteFlags(MemoryMappedViewAccessor view, uint flags, long now)
    {
        if (_cleanup)
        {
            flags |= MixProtocol.FlagNoiseSuppression;
            view.Write(MixProtocol.OffNoiseStrength, _noiseStrength);
            view.Write(MixProtocol.OffGateThreshold, _gateThreshold);
        }
        view.Write(MixProtocol.OffFlags, flags);
        view.Write(MixProtocol.OffAppHeartbeat, now);
    }

    private void TryConnect(long now)
    {
        _lastConnectAttempt = now;
        try
        {
            var mapping = MemoryMappedFile.OpenExisting(_mappingName, MemoryMappedFileRights.ReadWrite);
            var view = mapping.CreateViewAccessor(0, MixProtocol.MappingBytes, MemoryMappedFileAccess.ReadWrite);
            if (view.ReadUInt32(MixProtocol.OffMagic) != MixProtocol.Magic
                || view.ReadUInt32(MixProtocol.OffVersion) != MixProtocol.Version
                || view.ReadUInt32(MixProtocol.OffSampleRate) != MixProtocol.SampleRate
                || view.ReadUInt32(MixProtocol.OffChannels) != MixProtocol.Channels
                || view.ReadUInt32(MixProtocol.OffCapacityFrames) != MixProtocol.CapacityFrames)
            {
                view.Dispose();
                mapping.Dispose();
                SetState(MicState.Incompatible);
                return;
            }
            _mapping = mapping;
            _view = view;
            _writeFrame = view.ReadInt64(MixProtocol.OffWriteFrame);
        }
        catch (FileNotFoundException)
        {
            // no module loaded right now
        }
        catch (Exception ex) when (ex is UnauthorizedAccessException or IOException)
        {
            Log.Warn("Could not open the microphone module buffer", ex);
        }
    }

    private void WriteBlock(int frames)
    {
        var view = _view!;
        var start = (int)(_writeFrame & (MixProtocol.CapacityFrames - 1));
        var first = Math.Min(frames, MixProtocol.CapacityFrames - start);
        view.WriteArray(MixProtocol.HeaderBytes + (long)start * MixProtocol.Channels * sizeof(float),
            _block, 0, first * MixProtocol.Channels);
        if (first < frames)
            view.WriteArray(MixProtocol.HeaderBytes, _block, first * MixProtocol.Channels, (frames - first) * MixProtocol.Channels);

        _writeFrame += frames;
        Thread.MemoryBarrier(); // samples must be visible before the new write position
        view.Write(MixProtocol.OffWriteFrame, _writeFrame);
    }

    private void UpdateHeader(long now)
    {
        var view = _view!;
        // "Enabled" (plus voice cleanup when switched on, and optional mic mute while sounds play).
        view.Write(MixProtocol.OffGain, 1.0f);
        var flags = MixProtocol.FlagEnabled;
        if (_muteMicWhilePlaying && _mixer.MixerInputs.Any())
            flags |= MixProtocol.FlagMuteMic;
        WriteFlags(view, flags, now);

        var moduleBeat = view.ReadInt64(MixProtocol.OffApoHeartbeat);
        var active = moduleBeat > 0 && now - moduleBeat < ModuleActiveTimeoutMs;
        _cleanupLive = active;
        SetState(active ? MicState.Active : MicState.NoListener);
    }

    private void Disconnect(bool clearFlags = true)
    {
        try
        {
            if (clearFlags)
                _view?.Write(MixProtocol.OffFlags, 0u); // the module stops mixing (and cleaning) immediately
        }
        catch
        {
            // best effort
        }
        _view?.Dispose();
        _mapping?.Dispose();
        _view = null;
        _mapping = null;
    }

    private void SetState(MicState state)
    {
        if (_state == state)
            return;
        _state = state;
        StateChanged?.Invoke(state);
    }

    [DllImport("avrt.dll", CharSet = CharSet.Unicode)]
    private static extern IntPtr AvSetMmThreadCharacteristics(string taskName, ref uint taskIndex);

    [DllImport("avrt.dll")]
    private static extern bool AvRevertMmThreadCharacteristics(IntPtr handle);
}
