// Real-time safe reader of the SoundWheel ring buffer. One instance per APO
// instance (= per recording stream). No allocations, no locks, no system calls
// except the caller-provided clock.
#pragma once

#include "MixShared.h"
#include <atomic>
#include <cmath>
#include <cstring>
#include <intrin.h>

namespace soundwheel {

class MixReader
{
public:
    // Latency between the app writing a sample and the microphone carrying it.
    static constexpr double kTargetLatencySeconds = 0.040;
    // Beyond this distance from the target the reader jumps instead of drifting.
    static constexpr double kResyncSeconds = 0.250;
    // Max. speed-up/slow-down used to follow clock drift (0.2 %).
    static constexpr double kMaxDriftCorrection = 0.002;

    void Attach(MixHeader* header, const float* data)
    {
        m_header = header;
        m_data = data;
        m_synced = false;
    }

    void Detach()
    {
        m_header = nullptr;
        m_data = nullptr;
        m_synced = false;
    }

    bool IsAttached() const { return m_header != nullptr; }

    // Mixes the app's audio into `buffer` (interleaved float, `channels` per frame,
    // `rate` frames per second). Returns true if anything was written.
    // `nowMs` is GetTickCount64() (passed in so tests can fake time).
    bool Process(float* buffer, uint32_t frames, uint32_t channels, uint32_t rate, uint64_t nowMs)
    {
        MixHeader* h = m_header;
        if (h == nullptr || frames == 0 || channels == 0 || rate == 0)
            return false;

        h->apoHeartbeat = static_cast<int64_t>(nowMs);
        h->apoSampleRate = rate;
        h->apoChannels = channels;

        const uint32_t flags = h->flags;
        const int64_t appBeat = h->appHeartbeat;
        if ((flags & kFlagEnabled) == 0 || appBeat <= 0 ||
            nowMs - static_cast<uint64_t>(appBeat) > kAppTimeoutMs)
        {
            h->apoLastResult = (flags & kFlagEnabled) == 0 ? kMixDisabled : kMixAppStale;
            m_synced = false;
            return false;
        }

        // Acquire: samples before writeFrame are complete.
        const int64_t written = ReadAcquire64(&h->writeFrame);

        const double baseStep = static_cast<double>(kSampleRate) / rate;
        const double target = kTargetLatencySeconds * kSampleRate + frames * baseStep;
        double lag = static_cast<double>(written) - m_readPos;

        if (!m_synced || lag < 0 || lag > kResyncSeconds * kSampleRate + target ||
            lag > kCapacityFrames * 0.75)
        {
            m_readPos = static_cast<double>(written) - target;
            if (m_readPos < 0)
                m_readPos = 0;
            m_synced = true;
            lag = static_cast<double>(written) - m_readPos;
        }

        // Follow clock drift between the app (system timer) and the microphone. The
        // writer and the audio engine both work in bursts, so ignore errors inside a
        // +/-10 ms band instead of constantly bending the pitch.
        double error = lag - target;
        const double deadband = 0.010 * kSampleRate;
        error = error > deadband ? error - deadband : (error < -deadband ? error + deadband : 0.0);
        double correction = error / target * 0.01;
        if (correction > kMaxDriftCorrection) correction = kMaxDriftCorrection;
        if (correction < -kMaxDriftCorrection) correction = -kMaxDriftCorrection;
        const double step = baseStep * (1.0 + correction);

        float gain = h->gain;
        if (!(gain >= 0.0f) || gain > 4.0f) // also rejects NaN from a broken writer
            gain = 1.0f;
        const bool muteMic = (flags & kFlagMuteMic) != 0;
        if (muteMic)
            std::memset(buffer, 0, static_cast<size_t>(frames) * channels * sizeof(float));

        bool wrote = false;
        uint32_t i = 0;
        for (; i < frames; ++i)
        {
            const double pos = m_readPos + i * step;
            const int64_t i0 = static_cast<int64_t>(pos);
            if (i0 + 1 >= written)
                break; // underrun: the app has not produced these samples yet
            const float frac = static_cast<float>(pos - static_cast<double>(i0));

            const float* a = m_data + (static_cast<uint64_t>(i0) & (kCapacityFrames - 1)) * kChannels;
            const float* b = m_data + (static_cast<uint64_t>(i0 + 1) & (kCapacityFrames - 1)) * kChannels;
            const float left = (a[0] + (b[0] - a[0]) * frac) * gain;
            const float right = (a[1] + (b[1] - a[1]) * frac) * gain;

            float* out = buffer + static_cast<size_t>(i) * channels;
            if (channels == 1)
            {
                out[0] = Clamp(out[0] + (left + right) * 0.5f);
            }
            else
            {
                out[0] = Clamp(out[0] + left);
                out[1] = Clamp(out[1] + right);
                // Extra channels (rare for microphones) get the mono mix.
                for (uint32_t c = 2; c < channels; ++c)
                    out[c] = Clamp(out[c] + (left + right) * 0.5f);
            }
            wrote = true;
        }

        m_readPos += (i == frames) ? frames * step : i * step;
        h->apoLastResult = i == frames ? kMixOk : kMixUnderrun;
#if defined(_M_X64) || defined(_M_ARM64)
        _InterlockedExchangeAdd64(reinterpret_cast<volatile long long*>(&h->apoMixedFrames), static_cast<long long>(i));
#else
        h->apoMixedFrames = h->apoMixedFrames + i;
#endif
        h->apoLastLag = static_cast<float>(lag);
        return wrote || muteMic;
    }

    double ReadPosition() const { return m_readPos; }

private:
    // NaN (v != v) becomes silence: one bad sample must never poison the microphone stream.
    static float Clamp(float v) { return v > 1.0f ? 1.0f : (v < -1.0f ? -1.0f : (v == v ? v : 0.0f)); }

    static int64_t ReadAcquire64(volatile int64_t* p)
    {
        // Aligned 64-bit loads are atomic on x64/ARM64; the acquire fence orders the
        // following sample reads after it on both x64 and ARM64.
        const int64_t v = *p;
        std::atomic_thread_fence(std::memory_order_acquire);
        return v;
    }

    MixHeader* m_header = nullptr;
    const float* m_data = nullptr;
    double m_readPos = 0;
    bool m_synced = false;
};

} // namespace soundwheel
