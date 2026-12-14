using SoundWheel.Models;

namespace SoundWheel.Services.Audio;

/// <summary>
/// Computes a balanced per-sound volume (15..100%) so clips recorded at wildly different
/// loudness levels play at a consistent volume without clipping or exceeding 100%.
/// </summary>
public static class SoundNormalizer
{
    /// <summary>Target active RMS level (-16 dBFS: loud and clear without clipping).</summary>
    public const double TargetRmsDb = -16.0;

    /// <summary>Frames quieter than -50 dBFS are ignored as silence.</summary>
    private const double SilenceThresholdLinear = 0.00316227766; // 10^(-50/20)

    /// <summary>
    /// Measures the active RMS of <paramref name="sound"/> (within its trimmed range)
    /// and returns a recommended <see cref="Sound.Volume"/> percent in 15..100.
    /// Returns <see cref="Sound.MaxVolume"/> if the audio is effectively silent.
    /// </summary>
    public static int SuggestVolume(CachedSound sound, int trimStartMs = 0, int trimEndMs = 0, double targetRmsDb = TargetRmsDb)
    {
        var samples = sound.Samples;
        if (samples.Length < 2)
            return Sound.MaxVolume;

        var (start, end) = PlayingSound.Range(samples.Length, trimStartMs, trimEndMs);
        var activeRmsDb = MeasureActiveRmsDb(samples, start, end);
        if (double.IsNaN(activeRmsDb) || double.IsNegativeInfinity(activeRmsDb))
            return Sound.MaxVolume;

        var deltaDb = targetRmsDb - activeRmsDb;
        var gain = Math.Pow(10.0, deltaDb / 20.0);
        var percent = (int)Math.Round(gain * 100.0);
        return Math.Clamp(percent, 15, Sound.MaxVolume);
    }

    /// <summary>Active RMS level in dBFS over the interleaved 16-bit stereo range [start, end).</summary>
    internal static double MeasureActiveRmsDb(short[] samples, int start, int end)
    {
        // Measure in 20 ms stereo windows (960 frames = 1920 samples at 48 kHz stereo)
        const int windowSamples = 1920;
        double activeSumSq = 0;
        long activeCount = 0;
        double allSumSq = 0;
        long allCount = 0;

        for (var i = start; i < end; i += windowSamples)
        {
            var limit = Math.Min(i + windowSamples, end);
            double winSq = 0;
            var count = limit - i;
            for (var j = i; j < limit; j++)
            {
                var norm = samples[j] / 32768.0;
                winSq += norm * norm;
            }
            allSumSq += winSq;
            allCount += count;

            var winRms = Math.Sqrt(winSq / count);
            if (winRms >= SilenceThresholdLinear)
            {
                activeSumSq += winSq;
                activeCount += count;
            }
        }

        var rms = activeCount > 0
            ? Math.Sqrt(activeSumSq / activeCount)
            : (allCount > 0 ? Math.Sqrt(allSumSq / allCount) : 0.0);

        return rms <= 1e-9 ? double.NegativeInfinity : 20.0 * Math.Log10(rms);
    }
}
