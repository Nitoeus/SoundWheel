using System.Diagnostics;
using System.IO;
using System.Runtime.InteropServices;
using NAudio.CoreAudioApi;
using NAudio.Wave;

namespace SoundWheel.Services.Audio;

/// <summary>
/// Continuously keeps the last N seconds of desktop / game / Discord output audio in a
/// small in-memory 16-bit PCM ring buffer using WASAPI loopback, and writes it to a WAV
/// file on demand when the user presses the clip hotkey.
/// <para>
/// When disabled, no audio capture handle or buffer is held (0 CPU, 0 RAM).
/// </para>
/// </summary>
public sealed class ClipRecorderService : IDisposable
{
    private readonly object _gate = new();
    private WasapiLoopbackCapture? _capture;
    private MMDevice? _captureDevice;
    private PcmRingBuffer? _ring;
    private CancellationTokenSource? _retryCts;

    private bool _enabled;
    private int _seconds = 10;
    private string? _deviceId;
    private bool _disposed;

    public bool IsRunning
    {
        get { lock (_gate) return _capture is not null; }
    }

    public void Configure(bool enabled, int seconds, string? outputDeviceId)
    {
        seconds = Math.Clamp(seconds, 5, 30);
        lock (_gate)
        {
            if (_disposed)
                return;

            var same = _enabled == enabled
                && _seconds == seconds
                && string.Equals(_deviceId, outputDeviceId, StringComparison.OrdinalIgnoreCase);
            if (same && (!enabled || _capture is not null))
                return;

            _enabled = enabled;
            _seconds = seconds;
            _deviceId = outputDeviceId;

            StopCaptureLocked();
            if (_enabled)
                StartCaptureLocked();
        }
    }

    /// <summary>
    /// Writes the currently buffered audio (up to the configured duration) to a 16-bit PCM WAV
    /// file in <paramref name="clipsDirectory"/> and returns the file path, or <c>null</c> if
    /// no audio was captured in the window.
    /// </summary>
    public string? SaveClip(string clipsDirectory, bool autoTrimSilence = false)
    {
        short[] samples;
        int sampleRate;
        int channels;

        lock (_gate)
        {
            if (_ring is null)
                return null;
            samples = _ring.Snapshot(Stopwatch.GetTimestamp());
            sampleRate = _ring.SampleRate;
            channels = _ring.Channels;
        }

        if (samples.Length == 0)
            return null;

        if (autoTrimSilence)
            samples = TrimSilence(samples, sampleRate, channels);

        Directory.CreateDirectory(clipsDirectory);
        var path = UniqueClipPath(clipsDirectory, DateTime.Now);
        WriteWav16(path, samples, sampleRate, channels);
        return path;
    }

    /// <summary>
    /// Strips leading and trailing silence below <paramref name="thresholdDb"/> while keeping
    /// <paramref name="padMs"/> of margin on each side. Returns <paramref name="samples"/>
    /// unchanged if the entire clip is below the threshold.
    /// </summary>
    public static short[] TrimSilence(short[] samples, int sampleRate, int channels, float thresholdDb = -42f, int padMs = 120)
    {
        if (samples.Length == 0 || sampleRate <= 0 || channels <= 0)
            return samples;

        var frameCount = samples.Length / channels;
        if (frameCount <= 0)
            return samples;

        var threshold = (int)Math.Round(Math.Pow(10.0, thresholdDb / 20.0) * short.MaxValue);
        var firstActive = -1;
        var lastActive = -1;

        for (var f = 0; f < frameCount; f++)
        {
            var offset = f * channels;
            for (var c = 0; c < channels; c++)
            {
                var v = samples[offset + c];
                var abs = v == short.MinValue ? short.MaxValue : Math.Abs(v);
                if (abs >= threshold)
                {
                    if (firstActive < 0)
                        firstActive = f;
                    lastActive = f;
                    break;
                }
            }
        }

        if (firstActive < 0)
            return samples; // all quiet: keep full clip

        var padFrames = Math.Max(0, (int)((long)sampleRate * padMs / 1000));
        var startFrame = Math.Max(0, firstActive - padFrames);
        var endFrame = Math.Min(frameCount, lastActive + 1 + padFrames);
        if (startFrame == 0 && endFrame == frameCount)
            return samples;

        var startSample = startFrame * channels;
        var lengthSamples = (endFrame - startFrame) * channels;
        var trimmed = new short[lengthSamples];
        Array.Copy(samples, startSample, trimmed, 0, lengthSamples);
        return trimmed;
    }

    /// <summary>Returns the count and total size in bytes of WAV clip files in <paramref name="clipsDirectory"/>.</summary>
    public static (int FileCount, long TotalBytes) GetStorageInfo(string clipsDirectory)
    {
        if (!Directory.Exists(clipsDirectory))
            return (0, 0);
        var count = 0;
        long bytes = 0;
        try
        {
            foreach (var file in Directory.EnumerateFiles(clipsDirectory, "*.wav"))
            {
                try
                {
                    bytes += new FileInfo(file).Length;
                    count++;
                }
                catch
                {
                }
            }
        }
        catch
        {
        }
        return (count, bytes);
    }

    /// <summary>Deletes WAV files in <paramref name="clipsDirectory"/> that are not referenced by any sound in the library.</summary>
    public static (int DeletedCount, long FreedBytes) CleanupUnusedClips(string clipsDirectory, ISet<string> referencedPaths)
    {
        if (!Directory.Exists(clipsDirectory))
            return (0, 0);
        var deleted = 0;
        long freed = 0;
        try
        {
            foreach (var file in Directory.EnumerateFiles(clipsDirectory, "*.wav"))
            {
                if (referencedPaths.Contains(file))
                    continue;
                try
                {
                    var len = new FileInfo(file).Length;
                    File.Delete(file);
                    deleted++;
                    freed += len;
                }
                catch
                {
                }
            }
        }
        catch
        {
        }
        return (deleted, freed);
    }

    public void Dispose()
    {
        lock (_gate)
        {
            if (_disposed)
                return;
            _disposed = true;
            _enabled = false;
            StopCaptureLocked();
        }
    }

    private void StartCaptureLocked()
    {
        try
        {
            var device = ResolveRenderDevice(_deviceId);
            var capture = device is not null
                ? new WasapiLoopbackCapture(device)
                : new WasapiLoopbackCapture();

            var format = capture.WaveFormat;
            var ring = new PcmRingBuffer(format.SampleRate, format.Channels, _seconds);

            capture.DataAvailable += (_, e) =>
            {
                if (e.BytesRecorded <= 0)
                    return;
                lock (_gate)
                {
                    if (_ring == ring)
                        ring.WriteBytes(e.Buffer, e.BytesRecorded, format, Stopwatch.GetTimestamp());
                }
            };
            capture.RecordingStopped += (_, e) => OnCaptureStopped(capture, e.Exception);

            _captureDevice = device;
            _capture = capture;
            _ring = ring;
            capture.StartRecording();
            Log.Info($"Clip recorder started ({format.SampleRate} Hz, {format.Channels} ch, {_seconds} s)");
        }
        catch (Exception ex)
        {
            Log.Warn("Clip recorder could not start", ex);
            StopCaptureLocked();
            ScheduleRetryLocked();
        }
    }

    private void OnCaptureStopped(WasapiLoopbackCapture stopped, Exception? error)
    {
        if (error is not null)
            Log.Warn("Clip recorder stopped unexpectedly", error);

        lock (_gate)
        {
            if (_capture != stopped)
            {
                try { stopped.Dispose(); } catch { }
                return;
            }
            StopCaptureLocked();
            if (_enabled && !_disposed)
                ScheduleRetryLocked();
        }
    }

    private void ScheduleRetryLocked()
    {
        _retryCts?.Cancel();
        _retryCts?.Dispose();
        var cts = new CancellationTokenSource();
        _retryCts = cts;
        _ = Task.Delay(1500, cts.Token).ContinueWith(t =>
        {
            if (t.IsCanceled)
                return;
            lock (_gate)
            {
                if (_disposed || !_enabled || _capture is not null || cts.IsCancellationRequested)
                    return;
                StartCaptureLocked();
            }
        }, TaskScheduler.Default);
    }

    private void StopCaptureLocked()
    {
        _retryCts?.Cancel();
        _retryCts?.Dispose();
        _retryCts = null;

        var capture = _capture;
        var device = _captureDevice;
        _capture = null;
        _captureDevice = null;
        _ring = null;
        if (capture is not null)
        {
            try { capture.StopRecording(); } catch { }
            try { capture.Dispose(); } catch { }
        }
        if (device is not null)
        {
            try { device.Dispose(); } catch { }
        }
    }

    private static MMDevice? ResolveRenderDevice(string? deviceId)
    {
        if (string.IsNullOrWhiteSpace(deviceId))
            return null;
        try
        {
            using var enumerator = new MMDeviceEnumerator();
            var device = enumerator.GetDevice(deviceId);
            if (device.State == DeviceState.Active && device.DataFlow == DataFlow.Render)
                return device;
            device.Dispose();
        }
        catch (Exception ex)
        {
            Log.Warn($"Clip recorder could not open output device '{deviceId}', falling back to default", ex);
        }
        return null;
    }

    internal static string UniqueClipPath(string directory, DateTime timestamp)
    {
        var stem = $"Klip_{timestamp:yyyy-MM-dd_HH-mm-ss}";
        var path = Path.Combine(directory, stem + ".wav");
        for (var i = 2; File.Exists(path); i++)
            path = Path.Combine(directory, $"{stem}_{i}.wav");
        return path;
    }

    internal static void WriteWav16(string path, short[] samples, int sampleRate, int channels)
    {
        using var writer = new WaveFileWriter(path, new WaveFormat(sampleRate, 16, channels));
        writer.WriteSamples(samples, 0, samples.Length);
    }
}

/// <summary>
/// Fixed-capacity 16-bit PCM ring buffer that automatically fills WASAPI loopback silence gaps
/// so the buffered audio always represents the true last N seconds of wall-clock time.
/// </summary>
internal sealed class PcmRingBuffer
{
    private const double SilenceGapThresholdSeconds = 0.15;

    private readonly short[] _buffer;
    private readonly long _ticksPerSecond;
    private int _writePos;
    private long _totalWritten;
    private long _lastWriteTicks;

    public PcmRingBuffer(int sampleRate, int channels, int seconds, long? ticksPerSecond = null)
    {
        SampleRate = Math.Max(8000, sampleRate);
        Channels = Math.Clamp(channels, 1, 8);
        Seconds = Math.Clamp(seconds, 1, 60);
        _ticksPerSecond = ticksPerSecond ?? Stopwatch.Frequency;
        _buffer = new short[SampleRate * Channels * Seconds];
    }

    public int SampleRate { get; }
    public int Channels { get; }
    public int Seconds { get; }
    public int CapacitySamples => _buffer.Length;

    public void WriteBytes(byte[] data, int bytesRecorded, WaveFormat format, long nowTicks)
    {
        if (bytesRecorded <= 0)
            return;

        var incomingSamples = format.Encoding switch
        {
            WaveFormatEncoding.IeeeFloat when format.BitsPerSample == 32 => bytesRecorded / 4,
            WaveFormatEncoding.Pcm when format.BitsPerSample == 16 => bytesRecorded / 2,
            _ => 0,
        };
        if (incomingSamples <= 0)
            return;

        // WASAPI loopback pauses DataAvailable during silence; insert matching zero-samples.
        if (_totalWritten > 0 && nowTicks > _lastWriteTicks)
        {
            var elapsedSec = (nowTicks - _lastWriteTicks) / (double)_ticksPerSecond;
            var incomingSec = incomingSamples / (double)(SampleRate * Channels);
            var gapSec = elapsedSec - incomingSec;
            if (gapSec >= SilenceGapThresholdSeconds)
                WriteSilence((long)(gapSec * SampleRate) * Channels);
        }

        if (format.Encoding == WaveFormatEncoding.IeeeFloat)
        {
            var floats = MemoryMarshal.Cast<byte, float>(data.AsSpan(0, bytesRecorded & ~3));
            var buf = _buffer;
            var cap = buf.Length;
            var pos = _writePos;
            for (var i = 0; i < floats.Length; i++)
            {
                var clamped = Math.Clamp(floats[i], -1f, 1f);
                buf[pos] = (short)MathF.Round(clamped * short.MaxValue);
                if (++pos == cap)
                    pos = 0;
            }
            _writePos = pos;
            _totalWritten += floats.Length;
        }
        else
        {
            var shorts = MemoryMarshal.Cast<byte, short>(data.AsSpan(0, bytesRecorded & ~1));
            var buf = _buffer;
            var cap = buf.Length;
            var remaining = shorts.Length;
            var srcOffset = 0;
            while (remaining > 0)
            {
                var chunk = Math.Min(remaining, cap - _writePos);
                shorts.Slice(srcOffset, chunk).CopyTo(buf.AsSpan(_writePos, chunk));
                _writePos += chunk;
                if (_writePos == cap)
                    _writePos = 0;
                srcOffset += chunk;
                remaining -= chunk;
            }
            _totalWritten += shorts.Length;
        }

        _lastWriteTicks = nowTicks;
    }

    public short[] Snapshot(long nowTicks)
    {
        if (_totalWritten == 0)
            return Array.Empty<short>();

        // Account for trailing silence since the last WASAPI packet.
        if (nowTicks > _lastWriteTicks)
        {
            var trailingSec = (nowTicks - _lastWriteTicks) / (double)_ticksPerSecond;
            if (trailingSec >= Seconds)
                return Array.Empty<short>(); // completely silent for the entire window
            if (trailingSec >= SilenceGapThresholdSeconds)
            {
                WriteSilence((long)(trailingSec * SampleRate) * Channels);
                _lastWriteTicks = nowTicks;
            }
        }

        var count = (int)Math.Min(_totalWritten, _buffer.Length);
        var result = new short[count];
        if (count < _buffer.Length)
        {
            Array.Copy(_buffer, 0, result, 0, count);
        }
        else
        {
            var tail = _buffer.Length - _writePos;
            Array.Copy(_buffer, _writePos, result, 0, tail);
            Array.Copy(_buffer, 0, result, tail, _writePos);
        }
        return result;
    }

    private void WriteSilence(long sampleCount)
    {
        if (sampleCount <= 0)
            return;
        if (sampleCount >= _buffer.Length)
        {
            Array.Clear(_buffer);
            _writePos = 0;
            _totalWritten += sampleCount;
            return;
        }

        var remaining = (int)sampleCount;
        var first = Math.Min(remaining, _buffer.Length - _writePos);
        Array.Clear(_buffer, _writePos, first);
        _writePos = (_writePos + first) % _buffer.Length;
        var second = remaining - first;
        if (second > 0)
        {
            Array.Clear(_buffer, 0, second);
            _writePos = second;
        }
        _totalWritten += remaining;
    }

    private void WriteSample(short value)
    {
        _buffer[_writePos] = value;
        if (++_writePos == _buffer.Length)
            _writePos = 0;
        _totalWritten++;
    }
}
