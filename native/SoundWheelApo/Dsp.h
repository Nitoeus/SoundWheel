// Small real-time DSP blocks used by the module: 10-band graphic equalizer, voice
// compressor, peak limiter, headphone crossfeed and a peak meter.
//
// Prepare()/SetXxx() may run on the real-time thread too: they never allocate, lock
// or block. Process() works in place on interleaved float audio.
#pragma once

#include <cmath>
#include <cstdint>
#include <cstring>

namespace soundwheel {

constexpr int kEqBands = 10;
constexpr float kEqFrequencies[kEqBands] = { 31.0f, 62.0f, 125.0f, 250.0f, 500.0f, 1000.0f, 2000.0f, 4000.0f, 8000.0f, 16000.0f };
constexpr float kEqQ = 1.41f;            // one octave per band
constexpr float kEqMaxGainDb = 15.0f;
constexpr uint32_t kDspMaxChannels = 8;

inline float SanitizeDb(float v, float limit)
{
    if (!(v == v)) return 0.0f; // NaN
    if (v > limit) return limit;
    if (v < -limit) return -limit;
    return v;
}

inline float DbToGain(float db) { return std::pow(10.0f, db / 20.0f); }

// RBJ "Audio EQ cookbook" peaking filter, transposed direct form II, double precision
// (low bands at 48 kHz need it).
struct Biquad
{
    double b0 = 1, b1 = 0, b2 = 0, a1 = 0, a2 = 0;

    void SetPeaking(double rate, double freq, double q, double gainDb)
    {
        const double a = std::pow(10.0, gainDb / 40.0);
        const double w0 = 2.0 * 3.14159265358979323846 * freq / rate;
        const double alpha = std::sin(w0) / (2.0 * q);
        const double c = std::cos(w0);
        const double a0 = 1.0 + alpha / a;
        b0 = (1.0 + alpha * a) / a0;
        b1 = (-2.0 * c) / a0;
        b2 = (1.0 - alpha * a) / a0;
        a1 = (-2.0 * c) / a0;
        a2 = (1.0 - alpha / a) / a0;
    }
};

class GraphicEq
{
public:
    void Prepare(uint32_t rate, uint32_t channels)
    {
        m_rate = rate > 0 ? rate : 48000;
        m_channels = channels > kDspMaxChannels ? kDspMaxChannels : channels;
        Reset();
    }

    void Reset() { std::memset(m_state, 0, sizeof(m_state)); }

    // gainsDb: kEqBands values. Bands too close to Nyquist (8k/16k on a 16 kHz mic) are skipped.
    // Applies the gains at once (first load, tests).
    void Set(const float* gainsDb, float preampDb)
    {
        for (int b = 0; b < kEqBands; ++b)
            m_cur[b] = m_target[b] = SanitizeDb(gainsDb[b], kEqMaxGainDb);
        m_curPreamp = m_targetPreamp = SanitizeDb(preampDb, kEqMaxGainDb);
        Rebuild();
    }

    // New gains while audio runs: Process() glides towards them (kEqGlideDb per block),
    // so dragging a slider does not "zipper".
    void SetTarget(const float* gainsDb, float preampDb)
    {
        for (int b = 0; b < kEqBands; ++b)
            m_target[b] = SanitizeDb(gainsDb[b], kEqMaxGainDb);
        m_targetPreamp = SanitizeDb(preampDb, kEqMaxGainDb);
    }

    bool IsGliding() const
    {
        if (m_curPreamp != m_targetPreamp)
            return true;
        for (int b = 0; b < kEqBands; ++b)
            if (m_cur[b] != m_target[b])
                return true;
        return false;
    }

    static constexpr float kEqGlideDb = 0.75f;

    void Process(float* buffer, uint32_t frames, uint32_t channels)
    {
        if (IsGliding())
            Glide();
        const uint32_t ch = channels < m_channels ? channels : m_channels;
        for (uint32_t i = 0; i < frames; ++i)
        {
            float* frame = buffer + static_cast<size_t>(i) * channels;
            for (uint32_t c = 0; c < ch; ++c)
            {
                double x = frame[c] * m_preamp;
                for (int f = 0; f < m_active; ++f)
                {
                    const Biquad& q = m_filters[f];
                    double* s = m_state[c][m_bandOf[f]];
                    const double y = q.b0 * x + s[0];
                    s[0] = q.b1 * x - q.a1 * y + s[1];
                    s[1] = q.b2 * x - q.a2 * y;
                    x = y;
                }
                frame[c] = static_cast<float>(x);
            }
        }
    }

    int ActiveBands() const { return m_active; }

private:
    static float Step(float cur, float target)
    {
        const float d = target - cur;
        if (d > kEqGlideDb) return cur + kEqGlideDb;
        if (d < -kEqGlideDb) return cur - kEqGlideDb;
        return target;
    }

    void Glide()
    {
        for (int b = 0; b < kEqBands; ++b)
            m_cur[b] = Step(m_cur[b], m_target[b]);
        m_curPreamp = Step(m_curPreamp, m_targetPreamp);
        Rebuild();
    }

    void Rebuild()
    {
        m_active = 0;
        for (int b = 0; b < kEqBands; ++b)
        {
            const float g = m_cur[b];
            if (std::fabs(g) < 0.05f || kEqFrequencies[b] >= 0.45f * static_cast<float>(m_rate))
                continue;
            m_filters[m_active].SetPeaking(m_rate, kEqFrequencies[b], kEqQ, g);
            m_bandOf[m_active] = b;
            ++m_active;
        }
        m_preamp = DbToGain(m_curPreamp);
    }

    float m_cur[kEqBands] = {};
    float m_target[kEqBands] = {};
    float m_curPreamp = 0.0f;
    float m_targetPreamp = 0.0f;
    uint32_t m_rate = 48000;
    uint32_t m_channels = 2;
    float m_preamp = 1.0f;
    int m_active = 0;
    Biquad m_filters[kEqBands];
    int m_bandOf[kEqBands] = {};
    double m_state[kDspMaxChannels][kEqBands][2] = {};
};

// Voice compressor ("Ses dengeleyici"): evens out loud and quiet speech.
// amount 0..1 sets threshold, ratio and make-up gain together.
class Compressor
{
public:
    void Prepare(uint32_t rate)
    {
        const float r = static_cast<float>(rate > 0 ? rate : 48000);
        m_attack = 1.0f - std::exp(-1.0f / (0.003f * r));
        m_release = 1.0f - std::exp(-1.0f / (0.150f * r));
        Reset();
    }

    void Reset() { m_env = 0.0f; }

    void Set(float amount)
    {
        if (!(amount >= 0.0f)) amount = 0.0f;
        if (amount > 1.0f) amount = 1.0f;
        m_thresholdDb = -16.0f - 16.0f * amount;   // -16 .. -32 dBFS
        m_ratio = 2.0f + 4.0f * amount;            // 2:1 .. 6:1
        m_makeupDb = -m_thresholdDb * (1.0f - 1.0f / m_ratio) * 0.45f;
    }

    void Process(float* buffer, uint32_t frames, uint32_t channels)
    {
        for (uint32_t i = 0; i < frames; ++i)
        {
            float* frame = buffer + static_cast<size_t>(i) * channels;
            float peak = 0.0f;
            for (uint32_t c = 0; c < channels; ++c)
            {
                const float a = std::fabs(frame[c]);
                if (a > peak) peak = a;
            }
            m_env += (peak - m_env) * (peak > m_env ? m_attack : m_release);
            const float envDb = 20.0f * std::log10(m_env + 1e-9f);
            const float over = envDb - m_thresholdDb;
            const float reduction = over > 0.0f ? over * (1.0f - 1.0f / m_ratio) : 0.0f;
            const float gain = DbToGainFast(m_makeupDb - reduction);
            for (uint32_t c = 0; c < channels; ++c)
                frame[c] *= gain;
            m_lastReductionDb = reduction;
        }
    }

    float LastReductionDb() const { return m_lastReductionDb; }

private:
    static float DbToGainFast(float db) { return std::exp(db * 0.11512925f); } // ln(10)/20

    float m_attack = 0.01f;
    float m_release = 0.0001f;
    float m_env = 0.0f;
    float m_thresholdDb = -24.0f;
    float m_ratio = 3.0f;
    float m_makeupDb = 0.0f;
    float m_lastReductionDb = 0.0f;
};

// Peak limiter: never lets a sample pass above `ceiling`. Instant attack (no look-ahead,
// so no added latency), smooth ~80 ms release. Linked across channels.
class Limiter
{
public:
    void Prepare(uint32_t rate)
    {
        const float r = static_cast<float>(rate > 0 ? rate : 48000);
        m_release = 1.0f - std::exp(-1.0f / (0.080f * r));
        Reset();
    }

    void Reset() { m_gain = 1.0f; }

    void Process(float* buffer, uint32_t frames, uint32_t channels, float ceiling = 0.944f) // -0.5 dBFS
    {
        for (uint32_t i = 0; i < frames; ++i)
        {
            float* frame = buffer + static_cast<size_t>(i) * channels;
            float peak = 0.0f;
            for (uint32_t c = 0; c < channels; ++c)
            {
                float v = frame[c];
                if (!(v == v)) { v = 0.0f; frame[c] = 0.0f; }
                const float a = std::fabs(v);
                if (a > peak) peak = a;
            }
            const float needed = peak > ceiling ? ceiling / peak : 1.0f;
            if (needed < m_gain)
                m_gain = needed;
            else
                m_gain += (1.0f - m_gain) * m_release;
            if (m_gain < 1.0f)
            {
                for (uint32_t c = 0; c < channels; ++c)
                    frame[c] *= m_gain;
            }
        }
    }

private:
    float m_release = 0.0003f;
    float m_gain = 1.0f;
};

// Headphone crossfeed: feeds a low-passed, slightly delayed part of each channel into
// the other, like speakers in a room. Makes hard-panned mixes less tiring.
class Crossfeed
{
public:
    static constexpr int kMaxDelay = 32;

    void Prepare(uint32_t rate)
    {
        const float r = static_cast<float>(rate > 0 ? rate : 48000);
        m_lp = 1.0f - std::exp(-2.0f * 3.14159265f * 700.0f / r);
        m_delay = static_cast<int>(0.0003f * r); // 0.3 ms interaural delay
        if (m_delay < 1) m_delay = 1;
        if (m_delay >= kMaxDelay) m_delay = kMaxDelay - 1;
        Reset();
    }

    void Reset()
    {
        m_lpL = m_lpR = 0.0f;
        std::memset(m_dl, 0, sizeof(m_dl));
        std::memset(m_dr, 0, sizeof(m_dr));
        m_pos = 0;
    }

    void Process(float* buffer, uint32_t frames, uint32_t channels, float amount)
    {
        if (channels < 2)
            return;
        if (!(amount >= 0.0f)) amount = 0.0f;
        if (amount > 1.0f) amount = 1.0f;
        const float feed = 0.45f * amount;
        const float norm = 1.0f / (1.0f + feed);
        for (uint32_t i = 0; i < frames; ++i)
        {
            float* frame = buffer + static_cast<size_t>(i) * channels;
            const float l = frame[0];
            const float r = frame[1];
            m_lpL += (l - m_lpL) * m_lp;
            m_lpR += (r - m_lpR) * m_lp;
            const int read = (m_pos - m_delay + kMaxDelay) % kMaxDelay;
            const float fromL = m_dl[read];
            const float fromR = m_dr[read];
            m_dl[m_pos] = m_lpL;
            m_dr[m_pos] = m_lpR;
            m_pos = (m_pos + 1) % kMaxDelay;
            frame[0] = (l + feed * fromR) * norm;
            frame[1] = (r + feed * fromL) * norm;
        }
    }

private:
    float m_lp = 0.1f;
    float m_lpL = 0.0f, m_lpR = 0.0f;
    float m_dl[kMaxDelay] = {};
    float m_dr[kMaxDelay] = {};
    int m_delay = 14;
    int m_pos = 0;
};

// Decaying peak level for the app's meters (~20 dB/s fall).
class PeakMeter
{
public:
    void Prepare(uint32_t rate) { m_rate = rate > 0 ? rate : 48000; m_peak = 0.0f; }

    float Update(const float* buffer, uint32_t frames, uint32_t channels)
    {
        float block = 0.0f;
        const size_t n = static_cast<size_t>(frames) * channels;
        for (size_t i = 0; i < n; ++i)
        {
            const float a = std::fabs(buffer[i]);
            if (a > block) block = a;
        }
        const float decay = std::pow(10.0f, -1.0f * static_cast<float>(frames) / static_cast<float>(m_rate)); // -20 dB/s
        m_peak *= decay;
        if (block > m_peak || !(m_peak == m_peak))
            m_peak = block;
        return m_peak > 4.0f ? 4.0f : m_peak;
    }

private:
    uint32_t m_rate = 48000;
    float m_peak = 0.0f;
};

// Click-free on/off: ramps between the dry and the processed signal over ~15 ms.
class FadeSwitch
{
public:
    void Prepare(uint32_t rate)
    {
        const float r = static_cast<float>(rate > 0 ? rate : 48000);
        m_step = 1.0f / (0.015f * r);
        m_mix = 0.0f;
    }

    // True when the effect must be computed for this block. `justStarted` tells the
    // caller to reset the effect's state first.
    bool Begin(bool target, bool& justStarted)
    {
        justStarted = target && m_mix <= 0.0f;
        m_target = target ? 1.0f : 0.0f;
        return target || m_mix > 0.0f;
    }

    bool IsFullyOn() const { return m_target >= 1.0f && m_mix >= 1.0f; }

    // out = dry + (wet - dry) * mix, with mix ramping towards the target.
    void Blend(const float* dry, float* wet, uint32_t frames, uint32_t channels)
    {
        for (uint32_t i = 0; i < frames; ++i)
        {
            if (m_mix < m_target) { m_mix += m_step; if (m_mix > m_target) m_mix = m_target; }
            else if (m_mix > m_target) { m_mix -= m_step; if (m_mix < m_target) m_mix = m_target; }
            const size_t o = static_cast<size_t>(i) * channels;
            for (uint32_t c = 0; c < channels; ++c)
                wet[o + c] = dry[o + c] + (wet[o + c] - dry[o + c]) * m_mix;
        }
    }

private:
    float m_step = 0.001f;
    float m_mix = 0.0f;
    float m_target = 0.0f;
};

} // namespace soundwheel
