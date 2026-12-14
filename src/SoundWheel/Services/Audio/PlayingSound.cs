using NAudio.Wave;

namespace SoundWheel.Services.Audio;

/// <summary>
/// A sound that is playing now. It has one <see cref="Voice"/> per output (headphones,
/// microphone); each output pulls its voice at its own pace from the same samples.
/// </summary>
public sealed class PlayingSound
{
    private readonly List<Voice> _voices = new(2);
    private readonly short[] _samples;
    private readonly int _start;
    private readonly int _end;
    private readonly float _gain;
    private readonly bool _loop;
    private readonly float _speed;
    private int _remaining;
    private int _stopping;
    private int _finished;

    /// <param name="startMs">Trim start.</param>
    /// <param name="endMs">Trim end, 0 = end of the sound.</param>
    /// <param name="gain">Linear, 0..<see cref="MaxGain"/>.</param>
    /// <param name="loop">Repeat seamlessly until stopped.</param>
    /// <param name="speed">Playback speed / pitch multiplier (0.5..2.0).</param>
    internal PlayingSound(string soundId, string name, CachedSound sound, float gain, int startMs = 0, int endMs = 0, bool loop = false, float speed = 1f)
    {
        SoundId = soundId;
        Name = name;
        _samples = sound.Samples;
        _gain = Math.Clamp(gain, 0f, MaxGain);
        _loop = loop;
        _speed = float.IsFinite(speed) ? Math.Clamp(speed, 0.5f, 2.0f) : 1f;
        (_start, _end) = Range(sound.Samples.Length, startMs, endMs);
        Duration = TimeSpan.FromSeconds((_end - _start) / 2.0 / SoundCache.MixFormat.SampleRate / _speed);
    }

    /// <summary>Never louder than the file (100 %).</summary>
    public const float MaxGain = 1f;

    public string SoundId { get; }
    public string Name { get; }
    public bool IsLooping => _loop;

    /// <summary>Length after trimming.</summary>
    public TimeSpan Duration { get; }

    /// <summary>0..1, from the first output (headphones).</summary>
    public double Progress
    {
        get
        {
            Voice? first;
            lock (_voices)
                first = _voices.Count > 0 ? _voices[0] : null;
            return first?.Progress ?? 1;
        }
    }

    public bool IsStopping => Volatile.Read(ref _stopping) == 1;

    public bool IsFinished => Volatile.Read(ref _finished) == 1;

    /// <summary>Raised once, on an audio thread, when every voice has ended or was stopped.</summary>
    public event Action<PlayingSound>? Finished;

    /// <summary>Sample range [start, end) of the trimmed region in interleaved stereo samples.</summary>
    internal static (int Start, int End) Range(int length, int startMs, int endMs)
    {
        static int ToSamples(int ms) => (int)Math.Min(int.MaxValue, (long)ms * SoundCache.MixFormat.SampleRate / 1000 * 2);
        var start = Math.Clamp(ToSamples(Math.Max(0, startMs)), 0, length);
        var end = endMs > 0 ? Math.Clamp(ToSamples(endMs), start, length) : length;
        if (end - start < 2)
            (start, end) = (0, length); // nothing left: play it all rather than nothing
        return (start & ~1, end & ~1);
    }

    /// <summary>A new reader for one output; add every voice before the first one is read.</summary>
    internal Voice CreateVoice(object sink)
    {
        var voice = new Voice(this, sink, _samples, _start, _end, _gain, _loop, _speed);
        lock (_voices)
            _voices.Add(voice);
        Interlocked.Increment(ref _remaining);
        return voice;
    }

    /// <summary>Jumps all output voices to <paramref name="fraction"/> (0..1) of the trimmed clip.</summary>
    public void Seek(double fraction)
    {
        if (IsStopping || IsFinished || _end <= _start)
            return;
        var f = Math.Clamp(fraction, 0.0, 0.999);
        var span = _end - _start;
        var target = _start + (int)Math.Round(span * f);
        target = Math.Clamp(target & ~1, _start, Math.Max(_start, _end - 2));
        foreach (var v in Snapshot())
            v.Seek(target);
    }

    /// <summary>Stops with a fade-out on every output (150 ms when <paramref name="soft"/> is true, 6 ms otherwise).</summary>
    public void Stop(bool soft = false)
    {
        Volatile.Write(ref _stopping, 1);
        foreach (var v in Snapshot())
            v.Stop(soft);
    }

    /// <summary>The output of <paramref name="sink"/> went away: its voice counts as ended.</summary>
    internal void Abandon(object sink)
    {
        foreach (var v in Snapshot().Where(v => ReferenceEquals(v.Sink, sink)))
            v.Finish();
    }

    private Voice[] Snapshot()
    {
        lock (_voices)
            return _voices.ToArray();
    }

    internal void VoiceFinished()
    {
        if (Interlocked.Decrement(ref _remaining) == 0 && Interlocked.Exchange(ref _finished, 1) == 0)
            Finished?.Invoke(this);
    }

    /// <summary>Reads the trimmed samples with gain, short fades at cut edges and on stop.</summary>
    internal sealed class Voice : ISampleProvider
    {
        private const int EdgeFadeSamples = 48 * 2 * 6;        // 6 ms: cuts and immediate stops never click
        private const int SeekFadeSamples = 48 * 2 * 4;        // 4 ms: seeking mid-sound never clicks
        private const int SoftStopFadeSamples = 48 * 2 * 150;  // 150 ms: gentle fade-out on Alt+W / toggle stop

        private readonly PlayingSound _owner;
        private readonly short[] _samples;
        private readonly int _start;
        private readonly int _end;
        private readonly float _gain;
        private readonly bool _loop;
        private readonly float _speed;
        private readonly bool _fadeIn;
        private readonly bool _fadeOutAtEnd;
        private int _position;
        private double _framePos;
        private int _seekTarget = -1;
        private int _seekFadeLeft;
        private int _stopping;
        private int _stopFadeTotal = EdgeFadeSamples;
        private int _stopFadeLeft = -1;
        private int _finished;

        public Voice(PlayingSound owner, object sink, short[] samples, int start, int end, float gain, bool loop = false, float speed = 1f)
        {
            _owner = owner;
            Sink = sink;
            _samples = samples;
            _start = start;
            _end = end;
            _gain = gain / 32768f;
            _loop = loop;
            _speed = float.IsFinite(speed) ? Math.Clamp(speed, 0.5f, 2.0f) : 1f;
            _position = start;
            _framePos = start / 2.0;
            _fadeIn = start > 0;
            _fadeOutAtEnd = end < samples.Length;
        }

        public object Sink { get; }

        public WaveFormat WaveFormat => SoundCache.MixFormat;

        public double Progress
        {
            get
            {
                if (_end <= _start)
                    return 1;
                var pending = Volatile.Read(ref _seekTarget);
                var pos = pending >= 0 ? pending : Volatile.Read(ref _position);
                return Math.Clamp((double)(pos - _start) / (_end - _start), 0, 1);
            }
        }

        public void Seek(int samplePosition)
        {
            if (Volatile.Read(ref _finished) == 1 || Volatile.Read(ref _stopping) == 1)
                return;
            Volatile.Write(ref _seekTarget, samplePosition);
        }

        public void Stop(bool soft = false)
        {
            if (Interlocked.Exchange(ref _stopping, 1) == 0)
            {
                var total = soft ? SoftStopFadeSamples : EdgeFadeSamples;
                Volatile.Write(ref _stopFadeTotal, total);
                Volatile.Write(ref _stopFadeLeft, total);
            }
        }

        public void Finish()
        {
            if (Interlocked.Exchange(ref _finished, 1) == 0)
                _owner.VoiceFinished();
        }

        public int Read(float[] buffer, int offset, int count)
        {
            if (Volatile.Read(ref _finished) == 1)
                return 0;
            if (_end <= _start)
            {
                Finish();
                return 0;
            }

            if (Math.Abs(_speed - 1f) >= 0.005f)
                return ReadResampled(buffer, offset, count);

            var written = 0;
            var samples = _samples;
            var gain = _gain;
            var pos = _position;

            while (written < count)
            {
                var seek = Interlocked.Exchange(ref _seekTarget, -1);
                if (seek >= 0)
                {
                    pos = Math.Clamp(seek, _start, _end);
                    _seekFadeLeft = SeekFadeSamples;
                    Volatile.Write(ref _position, pos);
                }

                if (pos >= _end)
                {
                    if (_loop)
                    {
                        pos = _start;
                    }
                    else
                    {
                        Finish();
                        break;
                    }
                }

                var stopLeft = Volatile.Read(ref _stopFadeLeft);
                if (stopLeft == 0)
                {
                    Finish();
                    break;
                }

                var available = Math.Min(count - written, _end - pos);
                if (stopLeft > 0)
                    available = Math.Min(available, stopLeft);
                if (_seekFadeLeft > 0)
                    available = Math.Min(available, _seekFadeLeft);

                var plain = stopLeft < 0
                            && _seekFadeLeft == 0
                            && (!_fadeIn || pos >= _start + EdgeFadeSamples)
                            && (!_fadeOutAtEnd || pos + available <= _end - EdgeFadeSamples);
                if (plain)
                {
                    // Common case: no fade in this block.
                    for (var i = 0; i < available; i++)
                        buffer[offset + written + i] = samples[pos + i] * gain;
                }
                else
                {
                    var stopTotal = Volatile.Read(ref _stopFadeTotal);
                    for (var i = 0; i < available; i++)
                    {
                        var p = pos + i;
                        var g = gain;
                        if (_fadeIn && p - _start < EdgeFadeSamples)
                            g *= (float)(p - _start) / EdgeFadeSamples;
                        if (_fadeOutAtEnd && _end - p < EdgeFadeSamples)
                            g *= (float)(_end - p) / EdgeFadeSamples;
                        if (_seekFadeLeft > 0)
                            g *= (float)(SeekFadeSamples - _seekFadeLeft + i) / SeekFadeSamples;
                        if (stopLeft > 0)
                            g *= (float)(stopLeft - i) / stopTotal;
                        buffer[offset + written + i] = samples[p] * g;
                    }
                    if (_seekFadeLeft > 0)
                        _seekFadeLeft = Math.Max(0, _seekFadeLeft - available);
                    if (stopLeft > 0)
                    {
                        stopLeft -= available;
                        Volatile.Write(ref _stopFadeLeft, stopLeft);
                    }
                }

                pos += available;
                written += available;
                Volatile.Write(ref _position, pos);

                if (stopLeft == 0)
                {
                    Finish();
                    break;
                }
                if (pos >= _end && !_loop)
                {
                    Finish();
                    break;
                }
            }

            return written;
        }

        private int ReadResampled(float[] buffer, int offset, int count)
        {
            var startFrame = _start / 2;
            var endFrame = _end / 2;
            var maxFrame = Math.Max(startFrame, endFrame - 1);
            var samples = _samples;
            var gain = _gain;
            var written = 0;

            while (written + 1 < count)
            {
                var seek = Interlocked.Exchange(ref _seekTarget, -1);
                if (seek >= 0)
                {
                    var clamped = Math.Clamp(seek, _start, _end);
                    _framePos = clamped / 2.0;
                    _seekFadeLeft = SeekFadeSamples;
                    Volatile.Write(ref _position, clamped);
                }

                if (_framePos >= endFrame)
                {
                    if (_loop)
                    {
                        _framePos = startFrame;
                    }
                    else
                    {
                        Finish();
                        break;
                    }
                }

                var stopLeft = Volatile.Read(ref _stopFadeLeft);
                if (stopLeft == 0)
                {
                    Finish();
                    break;
                }

                var f0 = (int)_framePos;
                var f1 = Math.Min(f0 + 1, maxFrame);
                var frac = (float)(_framePos - f0);
                var i0 = f0 * 2;
                var i1 = f1 * 2;

                var left = samples[i0] + (samples[i1] - samples[i0]) * frac;
                var right = samples[i0 + 1] + (samples[i1 + 1] - samples[i0 + 1]) * frac;

                var g = gain;
                if (_fadeIn && i0 - _start < EdgeFadeSamples)
                    g *= (float)(i0 - _start) / EdgeFadeSamples;
                if (_fadeOutAtEnd && _end - i0 < EdgeFadeSamples)
                    g *= (float)(_end - i0) / EdgeFadeSamples;
                if (_seekFadeLeft > 0)
                {
                    g *= (float)(SeekFadeSamples - _seekFadeLeft) / SeekFadeSamples;
                    _seekFadeLeft = Math.Max(0, _seekFadeLeft - 2);
                }
                if (stopLeft > 0)
                {
                    var stopTotal = Volatile.Read(ref _stopFadeTotal);
                    g *= (float)stopLeft / stopTotal;
                    stopLeft = Math.Max(0, stopLeft - 2);
                    Volatile.Write(ref _stopFadeLeft, stopLeft);
                }

                buffer[offset + written] = left * g;
                buffer[offset + written + 1] = right * g;
                written += 2;

                _framePos += _speed;
                Volatile.Write(ref _position, Math.Clamp((int)_framePos * 2, _start, _end));

                if (stopLeft == 0)
                {
                    Finish();
                    break;
                }
            }

            return written;
        }
    }
}

/// <summary>
/// Keeps loud mixes (boosted sounds, several at once) from clipping harshly: below 0.85
/// nothing changes, above it the peaks are rounded off smoothly towards 1.
/// </summary>
internal sealed class SoftClipSampleProvider : ISampleProvider
{
    private const float Knee = 0.85f;
    private const float Room = 1f - Knee;
    private readonly ISampleProvider _source;

    public SoftClipSampleProvider(ISampleProvider source) => _source = source;

    public WaveFormat WaveFormat => _source.WaveFormat;

    public int Read(float[] buffer, int offset, int count)
    {
        var read = _source.Read(buffer, offset, count);
        for (var i = offset; i < offset + read; i++)
        {
            var x = buffer[i];
            if (x > Knee)
                buffer[i] = Knee + Room * MathF.Tanh((x - Knee) / Room);
            else if (x < -Knee)
                buffer[i] = -Knee - Room * MathF.Tanh((-x - Knee) / Room);
        }
        return read;
    }
}
