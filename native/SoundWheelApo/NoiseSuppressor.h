// Voice noise suppression with RNNoise, applied to the microphone signal BEFORE the
// SoundWheel sounds are mixed in, so the sounds themselves are never filtered.
//
// RNNoise works on 10 ms frames of 48 kHz mono audio. The microphone is converted to
// 48 kHz, cleaned frame by frame and converted back. A small FIFO on the output side
// (primed with silence) absorbs the frame batching; the added delay is ~20-25 ms.
//
// Prepare()/Release() allocate (non real-time); Process()/Reset() never allocate.
#pragma once

#include <cstdint>
#include <cstring>
#include <vector>
#include <windows.h>

#include "Resampler.h"
#include "../third_party/rnnoise/include/rnnoise.h"

namespace soundwheel {

class NoiseSuppressor
{
public:
    static constexpr int kFrame = 480;          // RNNoise frame: 10 ms at 48 kHz
    static constexpr int kMaxBlock = 8192;      // largest engine block handled (device frames)

    // Voice gate: RNNoise removes steady noise well but lets short clicks (keyboard,
    // mouse) through. Between words the gate pulls the voice down to kGateFloor, using
    // RNNoise's own voice probability. It opens within ~5 ms and stays open kGateHold
    // after the last voice frame so word endings are not cut.
    static constexpr float kGateFloor = 0.0056f;  // -45 dB
    static constexpr int kGateHoldFrames = 25;    // 250 ms

    NoiseSuppressor() = default;
    NoiseSuppressor(const NoiseSuppressor&) = delete;
    NoiseSuppressor& operator=(const NoiseSuppressor&) = delete;
    ~NoiseSuppressor() { Release(); }

    bool Prepare(uint32_t rate)
    {
        Release();
        if (!m_up.Prepare(rate, 48000) || !m_down.Prepare(48000, rate))
            return false;

        // RNNoise lazily builds a global FFT table on its first frame and that is not
        // thread safe. Process one silent frame here, under a process-wide lock, so the
        // real-time thread never runs that initialisation.
        static SRWLOCK initLock = SRWLOCK_INIT;
        AcquireSRWLockExclusive(&initLock);
        m_state = rnnoise_create(nullptr);
        if (m_state != nullptr)
        {
            float silence[kFrame] = {};
            float out[kFrame];
            rnnoise_process_frame(m_state, out, silence);
        }
        ReleaseSRWLockExclusive(&initLock);
        if (m_state == nullptr)
            return false;

        m_rate = rate;
        const size_t upRatio = 48000 / rate + 1;
        m_up48.assign(kMaxBlock * upRatio + 64, 0.0f);
        m_in48.assign(kFrame * 4 + kMaxBlock * upRatio, 0.0f);
        m_downTmp.assign(kMaxBlock + 64, 0.0f);
        m_outFifo.assign(static_cast<size_t>(kMaxBlock) * 4 + rate / 10, 0.0f);
        m_mono.assign(kMaxBlock, 0.0f);
        Reset();
        return true;
    }

    void Release()
    {
        if (m_state != nullptr)
        {
            rnnoise_destroy(m_state);
            m_state = nullptr;
        }
    }

    bool IsReady() const { return m_state != nullptr; }

    // Clears the buffers (when suppression is switched on, to start without old audio).
    void Reset()
    {
        m_up.Reset();
        m_down.Reset();
        m_in48Count = 0;
        std::memset(m_dry, 0, sizeof(m_dry));
        m_prevVad = 0.0f;
        m_gateHold = 0;
        m_gateGain = 1.0f;
        // Prime the output with silence: enough to cover one RNNoise frame worth of
        // batching plus the resampler delays, so Process() can always return `frames`.
        const int prime = static_cast<int>(m_rate * 0.016) + 8;
        m_outRead = 0;
        m_outCount = 0;
        for (int i = 0; i < prime; ++i)
            FifoPush(0.0f);
        m_underruns = 0;
    }

    // Cleans `frames` frames of interleaved audio in place. All channels get the cleaned
    // mono voice. `strength` 0..1 blends original (0) and cleaned (1) voice.
    // `gateThreshold` 0..1: voice probability below which the gate closes (0 = no gate).
    void Process(float* buffer, uint32_t frames, uint32_t channels, float strength, float gateThreshold = 0.0f)
    {
        if (m_state == nullptr || frames == 0 || channels == 0 || frames > kMaxBlock)
            return;

        // 1. Mono mix of the microphone.
        for (uint32_t i = 0; i < frames; ++i)
        {
            float sum = 0;
            for (uint32_t c = 0; c < channels; ++c)
                sum += buffer[i * channels + c];
            m_mono[i] = sum / static_cast<float>(channels);
        }

        // 2. Up to 48 kHz, appended to the RNNoise input queue.
        const int up = m_up.Push(m_mono.data(), static_cast<int>(frames), m_up48.data(), static_cast<int>(m_up48.size()));
        if (m_in48Count + up > static_cast<int>(m_in48.size()))
            m_in48Count = 0; // cannot happen with sane block sizes; drop instead of overflowing
        std::memcpy(&m_in48[static_cast<size_t>(m_in48Count)], m_up48.data(), sizeof(float) * static_cast<size_t>(up));
        m_in48Count += up;

        // 3. Every complete 10 ms frame through RNNoise, then back to the device rate.
        int offset = 0;
        while (m_in48Count - offset >= kFrame)
        {
            float in[kFrame];
            float out[kFrame];
            for (int i = 0; i < kFrame; ++i)
                in[i] = m_in48[static_cast<size_t>(offset + i)] * 32768.0f;
            const float vad = rnnoise_process_frame(m_state, out, in);
            m_lastVad = vad;

            // The output frame is one frame late, so the probability of the current
            // input frame is a 10 ms look-ahead: the gate opens before a word starts.
            const float voice = vad > m_prevVad ? vad : m_prevVad;
            m_prevVad = vad;
            float target = 1.0f;
            if (gateThreshold > 0.0f)
            {
                if (voice >= gateThreshold)
                    m_gateHold = kGateHoldFrames;
                else if (m_gateHold > 0)
                    --m_gateHold;
                target = m_gateHold > 0 ? 1.0f : kGateFloor;
            }

            // RNNoise output is one frame late; blend with the equally delayed original.
            for (int i = 0; i < kFrame; ++i)
            {
                // Smooth gain: ~5 ms to open, ~60 ms to close (no clicks).
                const float coef = target > m_gateGain ? 0.0042f : 0.00035f;
                m_gateGain += (target - m_gateGain) * coef;
                const float cleaned = out[i] / 32768.0f * m_gateGain;
                out[i] = strength * cleaned + (1.0f - strength) * m_dry[i];
                m_dry[i] = in[i] / 32768.0f;
            }

            const int down = m_down.Push(out, kFrame, m_downTmp.data(), static_cast<int>(m_downTmp.size()));
            for (int i = 0; i < down; ++i)
                FifoPush(m_downTmp[static_cast<size_t>(i)]);
            offset += kFrame;
        }
        if (offset > 0)
        {
            std::memmove(m_in48.data(), &m_in48[static_cast<size_t>(offset)], sizeof(float) * static_cast<size_t>(m_in48Count - offset));
            m_in48Count -= offset;
        }

        // 4. Hand back exactly `frames` samples (silence on the rare underrun).
        for (uint32_t i = 0; i < frames; ++i)
        {
            float v = 0.0f;
            if (m_outCount > 0)
            {
                v = m_outFifo[static_cast<size_t>(m_outRead)];
                m_outRead = (m_outRead + 1) % static_cast<int>(m_outFifo.size());
                --m_outCount;
            }
            else
            {
                ++m_underruns;
            }
            if (!(v == v)) // NaN guard
                v = 0.0f;
            for (uint32_t c = 0; c < channels; ++c)
                buffer[i * channels + c] = v;
        }
    }

    float LastVoiceProbability() const { return m_lastVad; }
    float GateGain() const { return m_gateGain; }
    uint64_t Underruns() const { return m_underruns; }
    int Buffered() const { return m_outCount; }

private:
    void FifoPush(float v)
    {
        const int size = static_cast<int>(m_outFifo.size());
        if (size == 0)
            return;
        if (m_outCount == size)
        {
            // Full (drift / long stall): drop the oldest sample.
            m_outRead = (m_outRead + 1) % size;
            --m_outCount;
        }
        m_outFifo[static_cast<size_t>((m_outRead + m_outCount) % size)] = v;
        ++m_outCount;
    }

    DenoiseState* m_state = nullptr;
    uint32_t m_rate = 48000;
    Resampler m_up;
    Resampler m_down;
    std::vector<float> m_mono;
    std::vector<float> m_up48;
    std::vector<float> m_in48;
    int m_in48Count = 0;
    std::vector<float> m_downTmp;
    std::vector<float> m_outFifo;
    int m_outRead = 0;
    int m_outCount = 0;
    float m_dry[kFrame] = {};
    float m_lastVad = 0.0f;
    float m_prevVad = 0.0f;
    int m_gateHold = 0;
    float m_gateGain = 1.0f;
    uint64_t m_underruns = 0;
};

} // namespace soundwheel
