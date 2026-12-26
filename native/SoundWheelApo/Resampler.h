// Streaming rational sample-rate converter (polyphase windowed-sinc FIR).
// Used to bring the microphone to 48 kHz for RNNoise and back.
//
// Prepare() allocates (call outside the real-time thread); Push()/Reset() do not.
#pragma once

#include <algorithm>
#include <cmath>
#include <cstdint>
#include <vector>

namespace soundwheel {

class Resampler
{
public:
    static constexpr int kTapsPerPhase = 32;

    // Returns false for rates it cannot handle (0 or an absurd ratio).
    bool Prepare(uint32_t inRate, uint32_t outRate)
    {
        if (inRate == 0 || outRate == 0)
            return false;
        const uint32_t g = Gcd(inRate, outRate);
        m_up = static_cast<int>(outRate / g);   // L
        m_down = static_cast<int>(inRate / g);  // M
        // Large ratios would need a longer history than kHistory.
        if (m_up > 640 || m_down > 640 || m_down > 8 * m_up)
            return false;

        // Prototype low-pass at the intermediate rate (inRate * L): cutoff below the
        // lower of the two Nyquist frequencies, Blackman window.
        const int length = m_up * kTapsPerPhase;
        const double cutoff = 0.92 * (std::min)(1.0, static_cast<double>(m_up) / m_down); // relative to input Nyquist
        const double center = (length - 1) / 2.0;
        std::vector<double> proto(length);
        for (int n = 0; n < length; ++n)
        {
            const double t = (n - center) / m_up; // in input samples
            const double x = cutoff * t;
            const double sinc = std::abs(x) < 1e-12 ? 1.0 : std::sin(kPi * x) / (kPi * x);
            const double w = 0.42 - 0.5 * std::cos(2 * kPi * (n + 0.5) / length) + 0.08 * std::cos(4 * kPi * (n + 0.5) / length);
            proto[n] = sinc * w;
        }

        // Split into phases; each phase is normalised to unity DC gain.
        m_coeffs.assign(static_cast<size_t>(length), 0.0f);
        for (int p = 0; p < m_up; ++p)
        {
            double sum = 0;
            for (int k = 0; k < kTapsPerPhase; ++k)
                sum += proto[p + k * m_up];
            for (int k = 0; k < kTapsPerPhase; ++k)
                m_coeffs[static_cast<size_t>(p) * kTapsPerPhase + k] = static_cast<float>(proto[p + k * m_up] / (sum != 0 ? sum : 1));
        }

        m_history.assign(kHistory, 0.0f);
        Reset();
        return true;
    }

    void Reset()
    {
        for (auto& v : m_history)
            v = 0.0f;
        m_written = 0;
        m_nextIn = 0;
        m_phase = 0;
    }

    // Feeds `count` input samples; writes the produced samples to `out` (at most
    // `capacity`) and returns how many were produced.
    int Push(const float* in, int count, float* out, int capacity)
    {
        int produced = 0;
        for (int n = 0; n < count; ++n)
        {
            m_history[static_cast<size_t>(m_written % kHistory)] = in[n];
            ++m_written;

            // Every output whose newest input sample has now arrived.
            while (m_nextIn < m_written)
            {
                const float* h = &m_coeffs[static_cast<size_t>(m_phase) * kTapsPerPhase];
                double acc = 0;
                for (int k = 0; k < kTapsPerPhase; ++k)
                {
                    const int64_t idx = m_nextIn - k;
                    if (idx < 0)
                        break;
                    acc += h[k] * m_history[static_cast<size_t>(idx % kHistory)];
                }
                if (produced < capacity)
                    out[produced++] = static_cast<float>(acc);

                m_phase += m_down;
                m_nextIn += m_phase / m_up;
                m_phase %= m_up;
            }
        }
        return produced;
    }

    // Group delay in output samples (for tests / latency reporting).
    double DelayOut() const { return (kTapsPerPhase - 1) / 2.0 * m_up / m_down; }

private:
    static constexpr double kPi = 3.14159265358979323846;
    static constexpr int64_t kHistory = 256; // >= taps + the largest input step

    static uint32_t Gcd(uint32_t a, uint32_t b)
    {
        while (b != 0)
        {
            const uint32_t t = a % b;
            a = b;
            b = t;
        }
        return a;
    }

    int m_up = 1;
    int m_down = 1;
    int m_phase = 0;
    int64_t m_written = 0;
    int64_t m_nextIn = 0;
    std::vector<float> m_coeffs;
    std::vector<float> m_history;
};

} // namespace soundwheel
