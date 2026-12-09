using System.Collections.Concurrent;
using System.IO;
using NAudio.Vorbis;
using NAudio.Wave;
using NAudio.Wave.SampleProviders;

namespace SoundWheel.Services.Audio;

/// <summary>
/// A sound decoded into memory in the mixer's layout (48 kHz, stereo), stored as 16-bit
/// samples: playback starts instantly and a 5 second clip takes under 1 MB.
/// </summary>
public sealed class CachedSound
{
    public CachedSound(short[] samples)
    {
        Samples = samples;
        Duration = TimeSpan.FromSeconds(samples.Length / 2.0 / SoundCache.MixFormat.SampleRate);
    }

    public short[] Samples { get; }
    public TimeSpan Duration { get; }
    public long ByteCount => (long)Samples.Length * sizeof(short);
}

/// <summary>
/// Decodes sound files once and keeps them in memory (bounded by an LRU byte budget), so a
/// hotkey never waits for the disk or a decoder. One low-priority background thread decodes
/// the sounds that can be played without looking (hotkeys, active wheel) and reads the length
/// of the others; the rest is decoded on first play. Supported: wav, mp3, ogg, flac, aac/m4a, wma.
/// </summary>
public sealed class SoundCache
{
    public static readonly WaveFormat MixFormat = WaveFormat.CreateIeeeFloatWaveFormat(48000, 2);

    /// <summary>Longer files are refused (a soundboard is not a music player; keeps memory small).</summary>
    public static readonly TimeSpan MaxDuration = TimeSpan.FromMinutes(10);

    /// <summary>Default PCM cache budget (256 MB); least-recently-used sounds are evicted above this.</summary>
    public const long DefaultMaxCachedBytes = 256L * 1024 * 1024;

    public static readonly string[] Extensions = { ".wav", ".mp3", ".ogg", ".flac", ".aac", ".m4a", ".wma" };

    private readonly long _maxCachedBytes;
    private readonly ConcurrentDictionary<string, CacheEntry> _cache = new(StringComparer.OrdinalIgnoreCase);
    private readonly ConcurrentDictionary<string, TimeSpan?> _durations = new(StringComparer.OrdinalIgnoreCase);
    private readonly BlockingCollection<(string Path, bool Decode)> _queue = new();
    private readonly object _evictLock = new();
    private Thread? _worker;
    private long _useClock;

    public SoundCache(long maxCachedBytes = DefaultMaxCachedBytes)
    {
        _maxCachedBytes = maxCachedBytes;
    }

    /// <summary>Raised (on any thread) when the length of a file is known; null = missing or unreadable.</summary>
    public event Action<string, TimeSpan?>? DurationKnown;

    public int CachedCount => _cache.Count(kv => kv.Value.Sound.IsValueCreated && kv.Value.Sound.Value is not null);

    public static bool IsSupported(string path) =>
        Extensions.Contains(Path.GetExtension(path), StringComparer.OrdinalIgnoreCase);

    /// <summary>The length if it was read already (null when not yet known or unreadable).</summary>
    public bool TryGetDuration(string path, out TimeSpan? duration) => _durations.TryGetValue(path, out duration);

    /// <summary>The sound if it is in memory already (never blocks).</summary>
    public bool TryGetLoaded(string path, out CachedSound? sound)
    {
        if (_cache.TryGetValue(path, out var entry) && entry.Sound.IsValueCreated)
        {
            entry.Touch(Interlocked.Increment(ref _useClock));
            sound = entry.Sound.Value;
            return true;
        }
        sound = null;
        return false;
    }

    /// <summary>The decoded sound (decodes now if needed), or null when the file is missing or unreadable.</summary>
    public CachedSound? Get(string path)
    {
        var tick = Interlocked.Increment(ref _useClock);
        var entry = _cache.GetOrAdd(path, p => new CacheEntry(
            new Lazy<CachedSound?>(() => Decode(p), LazyThreadSafetyMode.ExecutionAndPublication), tick));
        entry.Touch(tick);
        var sound = entry.Sound.Value;
        if (sound is null)
            _cache.TryRemove(new KeyValuePair<string, CacheEntry>(path, entry));
        else
            EvictIfNeeded(keep: entry);
        Report(path, sound?.Duration);
        return sound;
    }

    private void EvictIfNeeded(CacheEntry keep)
    {
        if (_maxCachedBytes <= 0)
            return;
        lock (_evictLock)
        {
            long total = 0;
            var candidates = new List<(string Key, CacheEntry Entry, long Bytes, long LastUsed)>();
            foreach (var kv in _cache)
            {
                if (!kv.Value.Sound.IsValueCreated || kv.Value.Sound.Value is not { } s)
                    continue;
                var bytes = s.ByteCount;
                total += bytes;
                if (!ReferenceEquals(kv.Value, keep))
                    candidates.Add((kv.Key, kv.Value, bytes, kv.Value.LastUsed));
            }
            if (total <= _maxCachedBytes)
                return;
            candidates.Sort((a, b) => a.LastUsed.CompareTo(b.LastUsed));
            foreach (var (key, entry, bytes, _) in candidates)
            {
                if (total <= _maxCachedBytes)
                    break;
                if (_cache.TryRemove(new KeyValuePair<string, CacheEntry>(key, entry)))
                    total -= bytes;
            }
        }
    }

    private sealed class CacheEntry(Lazy<CachedSound?> sound, long tick)
    {
        public Lazy<CachedSound?> Sound { get; } = sound;
        private long _lastUsed = tick;
        public long LastUsed => Volatile.Read(ref _lastUsed);
        public void Touch(long tick) => Volatile.Write(ref _lastUsed, tick);
    }

    /// <summary>Queues a file for the background thread: decode it, or only read its length.</summary>
    public void Enqueue(string path, bool decode)
    {
        if (string.IsNullOrWhiteSpace(path) || _queue.IsAddingCompleted)
            return;
        if (_worker is null)
        {
            lock (_queue)
            {
                if (_worker is null)
                {
                    _worker = new Thread(Work) { IsBackground = true, Priority = ThreadPriority.Lowest, Name = "SoundWheel loader" };
                    _worker.Start();
                }
            }
        }
        _queue.Add((path, decode));
    }

    /// <summary>Drops a file from memory (removed from the library or changed on disk).</summary>
    public void Forget(string path)
    {
        _cache.TryRemove(path, out _);
        _durations.TryRemove(path, out _);
    }

    private void Work()
    {
        foreach (var (path, decode) in _queue.GetConsumingEnumerable())
        {
            if (decode)
            {
                Get(path);
            }
            else if (!_durations.ContainsKey(path))
            {
                Report(path, Probe(path));
            }
        }
    }

    private void Report(string path, TimeSpan? duration)
    {
        if (_durations.TryGetValue(path, out var known) && known == duration)
            return;
        _durations[path] = duration;
        DurationKnown?.Invoke(path, duration);
    }

    internal static TimeSpan? Probe(string path)
    {
        try
        {
            if (!File.Exists(path))
                return null;
            using var reader = Open(path);
            return reader.TotalTime;
        }
        catch (Exception ex)
        {
            Log.Warn($"Sound could not be read: {path}", ex);
            return null;
        }
    }

    internal static CachedSound? Decode(string path)
    {
        try
        {
            if (!File.Exists(path))
            {
                Log.Warn($"Sound file not found: {path}");
                return null;
            }
            using var reader = Open(path);
            if (reader.TotalTime > MaxDuration)
            {
                Log.Warn($"Sound longer than {MaxDuration.TotalMinutes} min, not loaded: {path}");
                return null;
            }
            ISampleProvider provider = reader.ToSampleProvider();
            provider = provider.WaveFormat.Channels switch
            {
                1 => new MonoToStereoSampleProvider(provider),
                2 => provider,
                _ => new MultiplexingSampleProvider(new[] { provider }, 2),
            };
            if (provider.WaveFormat.SampleRate != MixFormat.SampleRate)
                provider = new WdlResamplingSampleProvider(provider, MixFormat.SampleRate);

            var maxSamples = (int)(MaxDuration.TotalSeconds * MixFormat.SampleRate * MixFormat.Channels);
            var estimate = (int)Math.Min(maxSamples, reader.TotalTime.TotalSeconds * MixFormat.SampleRate * MixFormat.Channels + 4096);
            var samples = new List<short>(Math.Max(4096, estimate));
            var buffer = new float[48000];
            int read;
            while ((read = provider.Read(buffer, 0, buffer.Length)) > 0)
            {
                var take = Math.Min(read, maxSamples - samples.Count);
                for (var i = 0; i < take; i++)
                    samples.Add((short)(Math.Clamp(buffer[i], -1f, 1f) * short.MaxValue));
                if (samples.Count >= maxSamples)
                {
                    Log.Warn($"Sound truncated at {MaxDuration.TotalMinutes} min limit: {path}");
                    break;
                }
            }
            return new CachedSound(samples.ToArray());
        }
        catch (Exception ex)
        {
            Log.Warn($"Sound could not be read: {path}", ex);
            return null;
        }
    }

    private static WaveStream Open(string path) =>
        Path.GetExtension(path).Equals(".ogg", StringComparison.OrdinalIgnoreCase)
            ? new VorbisWaveReader(path)
            : new AudioFileReader(path);
}
