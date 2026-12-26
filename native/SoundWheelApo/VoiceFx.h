// Voice effects of the microphone module (0.8): pitch shifter, robot, echo, room
// reverb, automatic gain control, plus stereo width for the headphone module.
//
// Prepare() allocates (LockForProcess, not real-time). Process()/Reset()/Set() never
// allocate, lock or block. All blocks work in place on interleaved float audio.
#pragma once

#include <cmath>
#include <cstdint>
#include <cstring>
#include <algorithm>
#include <vector>

namespace soundwheel {

constexpr uint32_t kVoiceMaxChannels = 8;

// Delay-line pitch shifter: two read taps sweep through a short window, cross-faded with
// a raised cosine. Good for speech, ~20 ms average added delay, no FFT.
class PitchShifter
{
public:
    void Prepare(uint32_t rate, uint32_t channels)
    {
        m_rate = rate > 0 ? rate : 48000;
        m_channels = channels > kVoiceMaxChannels ? kVoiceMaxChannels : (channels == 0 ? 1 : channels);
        m_window = static_cast<double>(m_rate) * 0.040; // 40 ms
        m_size = static_cast<int>(m_window * 2) + 8;
        m_buffer.assign(static_cast<size_t>(m_size) * m_channels, 0.0f);
        Reset();
    }

    void Reset()
    {
        std::fill(m_buffer.begin(), m_buffer.end(), 0.0f);
        m_write = 0;
        m_phase = 0.0;
    }

    void SetSemitones(float semitones)
    {
        if (!(semitones == semitones)) semitones = 0.0f;
        if (semitones > 12.0f) semitones = 12.0f;
        if (semitones < -12.0f) semitones = -12.0f;
        m_ratio = std::pow(2.0, semitones / 12.0);
    }

    void Process(float* buffer, uint32_t frames, uint32_t channels)
    {
        if (m_buffer.empty())
            return;
        const uint32_t ch = channels < m_channels ? channels : m_channels;
        const double step = (1.0 - m_ratio) / m_window; // phase advance per sample
        for (uint32_t i = 0; i < frames; ++i)
        {
            float* frame = buffer + static_cast<size_t>(i) * channels;
            m_phase += step;
            m_phase -= std::floor(m_phase);
            const double p2 = m_phase + 0.5 - std::floor(m_phase + 0.5);
            const double d1 = m_phase * m_window + 1.0;
            const double d2 = p2 * m_window + 1.0;
            const float g1 = static_cast<float>(0.5 - 0.5 * std::cos(2.0 * 3.14159265358979 * m_phase));
            const float g2 = 1.0f - g1;
            for (uint32_t c = 0; c < ch; ++c)
            {
                float* line = &m_buffer[static_cast<size_t>(c) * m_size];
                line[m_write] = frame[c];
                frame[c] = Tap(line, d1) * g1 + Tap(line, d2) * g2;
            }
            m_write = (m_write + 1) % m_size;
        }
    }

private:
    float Tap(const float* line, double delay) const
    {
        double pos = static_cast<double>(m_write) - delay;
        while (pos < 0) pos += m_size;
        if (pos >= m_size) pos = 0; // a tiny negative value rounds up to the size
        const int i0 = static_cast<int>(pos);
        const int i1 = (i0 + 1) % m_size;
        const float frac = static_cast<float>(pos - i0);
        return line[i0] + (line[i1] - line[i0]) * frac;
    }

    uint32_t m_rate = 48000;
    uint32_t m_channels = 1;
    double m_window = 1920;
    int m_size = 0;
    std::vector<float> m_buffer;
    int m_write = 0;
    double m_phase = 0.0;
    double m_ratio = 1.0;
};

// "Robot": ring modulation plus a short metallic comb.
class Robot
{
public:
    void Prepare(uint32_t rate, uint32_t channels)
    {
        m_rate = rate > 0 ? rate : 48000;
        m_channels = channels > kVoiceMaxChannels ? kVoiceMaxChannels : (channels == 0 ? 1 : channels);
        m_delay = static_cast<int>(m_rate * 0.006);
        if (m_delay < 2) m_delay = 2;
        m_comb.assign(static_cast<size_t>(m_delay) * m_channels, 0.0f);
        Reset();
    }

    void Reset()
    {
        std::fill(m_comb.begin(), m_comb.end(), 0.0f);
        m_pos = 0;
        m_osc = 0.0;
    }

    void Process(float* buffer, uint32_t frames, uint32_t channels)
    {
        if (m_comb.empty())
            return;
        const uint32_t ch = channels < m_channels ? channels : m_channels;
        const double inc = 2.0 * 3.14159265358979 * 55.0 / m_rate;
        for (uint32_t i = 0; i < frames; ++i)
        {
            float* frame = buffer + static_cast<size_t>(i) * channels;
            const float carrier = static_cast<float>(std::sin(m_osc));
            m_osc += inc;
            if (m_osc > 2.0 * 3.14159265358979) m_osc -= 2.0 * 3.14159265358979;
            for (uint32_t c = 0; c < ch; ++c)
            {
                float& z = m_comb[static_cast<size_t>(c) * m_delay + m_pos];
                const float x = frame[c] * carrier * 1.6f;
                const float y = x + z * 0.55f;
                z = y;
                frame[c] = y * 0.7f;
            }
            m_pos = (m_pos + 1) % m_delay;
        }
    }

private:
    uint32_t m_rate = 48000;
    uint32_t m_channels = 1;
    int m_delay = 288;
    int m_pos = 0;
    double m_osc = 0.0;
    std::vector<float> m_comb;
};

// Feedback echo (~280 ms).
class Echo
{
public:
    void Prepare(uint32_t rate, uint32_t channels)
    {
        m_rate = rate > 0 ? rate : 48000;
        m_channels = channels > kVoiceMaxChannels ? kVoiceMaxChannels : (channels == 0 ? 1 : channels);
        m_delay = static_cast<int>(m_rate * 0.28);
        m_line.assign(static_cast<size_t>(m_delay) * m_channels, 0.0f);
        Reset();
    }

    void Reset()
    {
        std::fill(m_line.begin(), m_line.end(), 0.0f);
        m_pos = 0;
    }

    void Process(float* buffer, uint32_t frames, uint32_t channels)
    {
        if (m_line.empty())
            return;
        const uint32_t ch = channels < m_channels ? channels : m_channels;
        for (uint32_t i = 0; i < frames; ++i)
        {
            float* frame = buffer + static_cast<size_t>(i) * channels;
            for (uint32_t c = 0; c < ch; ++c)
            {
                float& z = m_line[static_cast<size_t>(c) * m_delay + m_pos];
                const float delayed = z;
                z = frame[c] + delayed * 0.38f;
                frame[c] = frame[c] + delayed * 0.45f;
            }
            m_pos = (m_pos + 1) % m_delay;
        }
    }

private:
    uint32_t m_rate = 48000;
    uint32_t m_channels = 1;
    int m_delay = 13440;
    int m_pos = 0;
    std::vector<float> m_line;
};

// Small room / hall reverb (Schroeder-Moorer: 4 damped combs + 2 allpasses) on the
// mono sum, added to every channel. amount 0..1 = wet level and room size.
class Reverb
{
public:
    void Prepare(uint32_t rate)
    {
        const double scale = (rate > 0 ? rate : 48000) / 44100.0;
        static const int combs[kCombs] = { 1116, 1188, 1277, 1356 };
        static const int allpasses[kAllpasses] = { 556, 441 };
        for (int i = 0; i < kCombs; ++i)
            m_comb[i].assign(static_cast<size_t>(combs[i] * scale) + 1, 0.0f);
        for (int i = 0; i < kAllpasses; ++i)
            m_allpass[i].assign(static_cast<size_t>(allpasses[i] * scale) + 1, 0.0f);
        Reset();
    }

    void Reset()
    {
        for (int i = 0; i < kCombs; ++i)
        {
            std::fill(m_comb[i].begin(), m_comb[i].end(), 0.0f);
            m_combPos[i] = 0;
            m_damp[i] = 0.0f;
        }
        for (int i = 0; i < kAllpasses; ++i)
        {
            std::fill(m_allpass[i].begin(), m_allpass[i].end(), 0.0f);
            m_allpassPos[i] = 0;
        }
    }

    void Process(float* buffer, uint32_t frames, uint32_t channels, float amount)
    {
        if (m_comb[0].empty() || channels == 0)
            return;
        if (!(amount >= 0.0f)) amount = 0.0f;
        if (amount > 1.0f) amount = 1.0f;
        const float feedback = 0.70f + 0.26f * amount; // room size
        const float wet = 0.15f + 0.45f * amount;
        const float damping = 0.35f;
        for (uint32_t i = 0; i < frames; ++i)
        {
            float* frame = buffer + static_cast<size_t>(i) * channels;
            float in = 0.0f;
            for (uint32_t c = 0; c < channels; ++c)
                in += frame[c];
            in = in / static_cast<float>(channels) * 0.25f;

            float out = 0.0f;
            for (int k = 0; k < kCombs; ++k)
            {
                auto& line = m_comb[k];
                float& z = line[static_cast<size_t>(m_combPos[k])];
                const float y = z;
                m_damp[k] = y * (1.0f - damping) + m_damp[k] * damping;
                z = in + m_damp[k] * feedback;
                m_combPos[k] = (m_combPos[k] + 1) % static_cast<int>(line.size());
                out += y;
            }
            for (int k = 0; k < kAllpasses; ++k)
            {
                auto& line = m_allpass[k];
                float& z = line[static_cast<size_t>(m_allpassPos[k])];
                const float buffered = z;
                const float y = -out + buffered;
                z = out + buffered * 0.5f;
                m_allpassPos[k] = (m_allpassPos[k] + 1) % static_cast<int>(line.size());
                out = y;
            }
            for (uint32_t c = 0; c < channels; ++c)
                frame[c] = frame[c] * (1.0f - wet * 0.5f) + out * wet;
        }
    }

private:
    static constexpr int kCombs = 4;
    static constexpr int kAllpasses = 2;
    std::vector<float> m_comb[kCombs];
    std::vector<float> m_allpass[kAllpasses];
    int m_combPos[kCombs] = {};
    int m_allpassPos[kAllpasses] = {};
    float m_damp[kCombs] = {};
};

// Automatic gain control: slowly brings speech to `targetDb` (about -20 dBFS). Rises at
// most +18 dB, never boosts silence/background (holds below -55 dBFS).
class AutoGain
{
public:
    void Prepare(uint32_t rate)
    {
        const float r = static_cast<float>(rate > 0 ? rate : 48000);
        m_envCoef = 1.0f - std::exp(-1.0f / (0.300f * r));
        m_upCoef = 1.0f - std::exp(-1.0f / (2.000f * r));   // slow rise
        m_downCoef = 1.0f - std::exp(-1.0f / (0.150f * r)); // faster fall
        Reset();
    }

    void Reset()
    {
        m_env = 0.0f;
        m_gainDb = 0.0f;
    }

    void Process(float* buffer, uint32_t frames, uint32_t channels, float targetDb)
    {
        if (channels == 0) return;
        if (!(targetDb == targetDb)) targetDb = -20.0f;
        if (targetDb > -6.0f) targetDb = -6.0f;
        if (targetDb < -40.0f) targetDb = -40.0f;
        for (uint32_t i = 0; i < frames; ++i)
        {
            float* frame = buffer + static_cast<size_t>(i) * channels;
            float sq = 0.0f;
            for (uint32_t c = 0; c < channels; ++c)
            {
                const float s = frame[c];
                if (s == s && std::isfinite(s))
                    sq += s * s;
            }
            m_env += (sq / static_cast<float>(channels) - m_env) * m_envCoef;
            const float levelDb = 10.0f * std::log10(m_env + 1e-12f);
            if (levelDb > -55.0f)
            {
                float wanted = targetDb - levelDb;
                if (wanted > 18.0f) wanted = 18.0f;
                if (wanted < -12.0f) wanted = -12.0f;
                m_gainDb += (wanted - m_gainDb) * (wanted > m_gainDb ? m_upCoef : m_downCoef);
            }
            const float g = std::exp(m_gainDb * 0.11512925f);
            for (uint32_t c = 0; c < channels; ++c)
                frame[c] *= g;
        }
    }

    float GainDb() const { return m_gainDb; }

private:
    float m_envCoef = 0.0001f;
    float m_upCoef = 0.00001f;
    float m_downCoef = 0.0001f;
    float m_env = 0.0f;
    float m_gainDb = 0.0f;
};

// Plain gain in dB (microphone boost).
inline void ApplyGainDb(float* buffer, uint32_t frames, uint32_t channels, float db)
{
    if (!(db == db) || db == 0.0f)
        return;
    if (db > 24.0f) db = 24.0f;
    if (db < -24.0f) db = -24.0f;
    const float g = std::pow(10.0f, db / 20.0f);
    const size_t n = static_cast<size_t>(frames) * channels;
    for (size_t i = 0; i < n; ++i)
        buffer[i] *= g;
}

// Gain in dB that moves to a new value with a short linear ramp across the block,
// so switching the microphone boost on/off or moving its slider never clicks.
class GainRamp
{
public:
    void Reset(float db = 0.0f) { m_gain = ToGain(db); }

    // True while the gain is not exactly 1 (something was changed).
    bool Process(float* buffer, uint32_t frames, uint32_t channels, float db)
    {
        const float target = ToGain(db);
        if (frames == 0 || channels == 0)
            return m_gain != 1.0f;
        if (target == m_gain)
        {
            if (m_gain == 1.0f)
                return false;
            const size_t n = static_cast<size_t>(frames) * channels;
            for (size_t i = 0; i < n; ++i)
                buffer[i] *= m_gain;
            return true;
        }
        const float step = (target - m_gain) / static_cast<float>(frames);
        float g = m_gain;
        for (uint32_t i = 0; i < frames; ++i)
        {
            g += step;
            float* frame = buffer + static_cast<size_t>(i) * channels;
            for (uint32_t c = 0; c < channels; ++c)
                frame[c] *= g;
        }
        m_gain = target;
        return true;
    }

    float Gain() const { return m_gain; }

private:
    static float ToGain(float db)
    {
        if (!(db == db)) db = 0.0f;
        if (db > 24.0f) db = 24.0f;
        if (db < -24.0f) db = -24.0f;
        return db == 0.0f ? 1.0f : std::pow(10.0f, db / 20.0f);
    }

    float m_gain = 1.0f;
};

// Stereo width via mid/side: 0 = mono, 1 = unchanged, 2 = twice as wide.
inline void ApplyStereoWidth(float* buffer, uint32_t frames, uint32_t channels, float width)
{
    if (channels < 2 || !(width == width))
        return;
    if (width < 0.0f) width = 0.0f;
    if (width > 2.0f) width = 2.0f;
    const float norm = width > 1.0f ? 1.0f / (0.5f + 0.5f * width) : 1.0f;
    for (uint32_t i = 0; i < frames; ++i)
    {
        float* frame = buffer + static_cast<size_t>(i) * channels;
        const float mid = (frame[0] + frame[1]) * 0.5f;
        const float side = (frame[0] - frame[1]) * 0.5f * width;
        frame[0] = (mid + side) * norm;
        frame[1] = (mid - side) * norm;
    }
}

} // namespace soundwheel
