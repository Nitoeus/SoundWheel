// Unit tests for MixReader: simulates the app (writer) and an APO stream (reader)
// in one process, without installing anything.
#include "MixReader.h"
#include "NoiseSuppressor.h"
#include "Resampler.h"
#include "Dsp.h"
#include "VoiceFx.h"

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <memory>
#include <random>
#include <vector>

using namespace soundwheel;

static int g_failures = 0;

#define CHECK(cond)                                                              \
    do {                                                                         \
        if (!(cond)) {                                                           \
            std::printf("FAIL %s:%d  %s\n", __FILE__, __LINE__, #cond);          \
            ++g_failures;                                                        \
        }                                                                        \
    } while (0)

struct Shared
{
    std::vector<unsigned char> memory = std::vector<unsigned char>(kMappingBytes);
    MixHeader* header() { return reinterpret_cast<MixHeader*>(memory.data()); }
    float* data() { return reinterpret_cast<float*>(memory.data() + kHeaderBytes); }

    Shared()
    {
        auto* h = header();
        h->magic = kMagic;
        h->version = kVersion;
        h->sampleRate = kSampleRate;
        h->channels = kChannels;
        h->capacityFrames = kCapacityFrames;
        h->gain = 1.0f;
        h->flags = kFlagEnabled;
    }

    // Writes `frames` frames of a constant value (left = v, right = -v).
    void Write(int64_t frames, float v, uint64_t nowMs)
    {
        auto* h = header();
        for (int64_t i = 0; i < frames; ++i)
        {
            const auto idx = static_cast<uint64_t>(h->writeFrame + i) & (kCapacityFrames - 1);
            data()[idx * 2] = v;
            data()[idx * 2 + 1] = -v;
        }
        h->writeFrame += frames;
        h->appHeartbeat = static_cast<int64_t>(nowMs);
    }
};

static void MixesIntoStereoMicAndClamps()
{
    Shared s;
    s.Write(4800, 0.5f, 1000);
    MixReader r;
    r.Attach(s.header(), s.data());

    std::vector<float> buf(480 * 2, 0.75f); // existing voice
    CHECK(r.Process(buf.data(), 480, 2, 48000, 1000));
    CHECK(std::fabs(buf[0] - 1.0f) < 1e-6f);   // 0.75 + 0.5 clamped
    CHECK(std::fabs(buf[1] - 0.25f) < 1e-6f);  // 0.75 - 0.5
    CHECK(s.header()->apoHeartbeat == 1000);
    CHECK(s.header()->apoSampleRate == 48000);
}

static void MonoMicGetsAverage()
{
    Shared s;
    s.Write(4800, 0.4f, 1000);
    MixReader r;
    r.Attach(s.header(), s.data());

    std::vector<float> buf(480, 0.1f);
    CHECK(r.Process(buf.data(), 480, 1, 48000, 1000));
    // (0.4 + -0.4) / 2 = 0 -> unchanged voice
    CHECK(std::fabs(buf[10] - 0.1f) < 1e-6f);
}

static void DisabledOrStaleAppDoesNothing()
{
    Shared s;
    s.Write(4800, 0.5f, 1000);
    MixReader r;
    r.Attach(s.header(), s.data());
    std::vector<float> buf(480 * 2, 0.0f);

    s.header()->flags = 0;
    CHECK(!r.Process(buf.data(), 480, 2, 48000, 1000));
    CHECK(buf[0] == 0.0f);

    s.header()->flags = kFlagEnabled;
    CHECK(!r.Process(buf.data(), 480, 2, 48000, 1000 + kAppTimeoutMs + 1)); // app gone
    CHECK(buf[0] == 0.0f);
}

static void MuteMicReplacesVoice()
{
    Shared s;
    s.Write(4800, 0.2f, 1000);
    s.header()->flags = kFlagEnabled | kFlagMuteMic;
    MixReader r;
    r.Attach(s.header(), s.data());

    std::vector<float> buf(480 * 2, 0.9f);
    CHECK(r.Process(buf.data(), 480, 2, 48000, 1000));
    CHECK(std::fabs(buf[0] - 0.2f) < 1e-6f);
}

static void StreamingStaysContinuousAndBounded()
{
    // Writer produces 10 ms blocks, reader consumes 10 ms blocks, 5 s long:
    // the reader must never underrun after the first block and lag must stay bounded.
    Shared s;
    MixReader r;
    r.Attach(s.header(), s.data());
    uint64_t now = 5000;
    s.Write(2400, 0.3f, now); // 50 ms lead, like the app

    int underruns = 0;
    std::vector<float> buf(480 * 2);
    for (int block = 0; block < 500; ++block)
    {
        s.Write(480, 0.3f, now);
        std::fill(buf.begin(), buf.end(), 0.0f);
        r.Process(buf.data(), 480, 2, 48000, now);
        if (std::fabs(buf[479 * 2] - 0.3f) > 1e-4f)
            ++underruns;
        now += 10;
    }
    CHECK(underruns == 0);
    const double lag = static_cast<double>(s.header()->writeFrame) - r.ReadPosition();
    CHECK(lag > 0 && lag < 48000 * 0.2);
}

static void ResamplesTo44100()
{
    Shared s;
    s.Write(9600, 0.6f, 1000);
    MixReader r;
    r.Attach(s.header(), s.data());
    std::vector<float> buf(441 * 2, 0.0f);
    CHECK(r.Process(buf.data(), 441, 2, 44100, 1000));
    CHECK(std::fabs(buf[440 * 2] - 0.6f) < 1e-4f);
}

static void RecoversAfterWriterJump()
{
    Shared s;
    s.Write(4800, 0.1f, 1000);
    MixReader r;
    r.Attach(s.header(), s.data());
    std::vector<float> buf(480 * 2, 0.0f);
    r.Process(buf.data(), 480, 2, 48000, 1000);

    // App restarted / paused: writer jumped far ahead.
    s.Write(40000, 0.7f, 2000);
    std::fill(buf.begin(), buf.end(), 0.0f);
    CHECK(r.Process(buf.data(), 480, 2, 48000, 2000));
    CHECK(std::fabs(buf[0] - 0.7f) < 1e-4f);
}

static void ToneKeepsItsFrequencyAt16k()
{
    // Exactly the situation of a 16 kHz mono microphone: writer at 48 kHz stereo in
    // 480-frame blocks, 50 ms ahead; reader pulls 160 frames per 10 ms.
    Shared s;
    MixReader r;
    r.Attach(s.header(), s.data());
    int64_t toneFrame = 0;
    auto writeTone = [&](int64_t frames, uint64_t now) {
        auto* h = s.header();
        for (int64_t i = 0; i < frames; ++i, ++toneFrame)
        {
            const auto idx = static_cast<uint64_t>(h->writeFrame + i) & (kCapacityFrames - 1);
            const float v = 0.3f * static_cast<float>(std::sin(2 * 3.14159265358979 * 1000.0 * toneFrame / 48000.0));
            s.data()[idx * 2] = v;
            s.data()[idx * 2 + 1] = v;
        }
        h->writeFrame += frames;
        h->appHeartbeat = static_cast<int64_t>(now);
    };

    uint64_t now = 10000;
    writeTone(2400, now);
    std::vector<float> out;
    std::vector<float> block(160);
    for (int i = 0; i < 300; ++i) // 3 s
    {
        writeTone(480, now);
        std::fill(block.begin(), block.end(), 0.0f);
        r.Process(block.data(), 160, 1, 16000, now);
        out.insert(out.end(), block.begin(), block.end());
        now += 10;
    }

    // Count zero crossings over the last 2 s: a 1 kHz tone has 2000 per second.
    int crossings = 0;
    for (size_t i = out.size() - 32000; i + 1 < out.size(); ++i)
        if ((out[i] < 0) != (out[i + 1] < 0))
            ++crossings;
    std::printf("16k tone: %d zero crossings in 2 s (expected ~4000)\n", crossings);
    CHECK(crossings > 3800 && crossings < 4200);
}


// ---- Noise suppression -------------------------------------------------------------

static double Rms(const std::vector<float>& x, size_t from)
{
    double sum = 0;
    for (size_t i = from; i < x.size(); ++i)
        sum += static_cast<double>(x[i]) * x[i];
    return std::sqrt(sum / static_cast<double>(x.size() - from));
}

// Correlation of x with a sine of `freq` (amplitude estimate, phase independent).
static double ToneAmplitude(const std::vector<float>& x, size_t from, double freq, double rate)
{
    double s = 0, c = 0;
    for (size_t i = from; i < x.size(); ++i)
    {
        s += x[i] * std::sin(2 * 3.14159265358979 * freq * static_cast<double>(i) / rate);
        c += x[i] * std::cos(2 * 3.14159265358979 * freq * static_cast<double>(i) / rate);
    }
    const double n = static_cast<double>(x.size() - from);
    return 2 * std::sqrt(s * s + c * c) / n;
}

static void ResamplerRoundTripKeepsTone()
{
    for (uint32_t rate : { 16000u, 44100u, 48000u, 8000u })
    {
        Resampler up, down;
        CHECK(up.Prepare(rate, 48000));
        CHECK(down.Prepare(48000, rate));
        std::vector<float> in(rate), mid(48000 + 64), out(rate + 64);
        for (size_t i = 0; i < in.size(); ++i)
            in[i] = 0.5f * static_cast<float>(std::sin(2 * 3.14159265358979 * 440.0 * static_cast<double>(i) / rate));
        const int m = up.Push(in.data(), static_cast<int>(in.size()), mid.data(), static_cast<int>(mid.size()));
        const int o = down.Push(mid.data(), m, out.data(), static_cast<int>(out.size()));
        CHECK(std::abs(m - 48000) <= 2);
        CHECK(std::abs(o - static_cast<int>(rate)) <= 2);
        out.resize(static_cast<size_t>(o));
        const double amp = ToneAmplitude(out, out.size() / 4, 440.0, rate);
        CHECK(amp > 0.47 && amp < 0.53);
    }
}

static void SuppressorRemovesNoiseAndKeepsLength()
{
    NoiseSuppressor ns;
    CHECK(ns.Prepare(16000));
    std::mt19937 rng(7);
    std::normal_distribution<float> noise(0.0f, 0.05f);

    std::vector<float> in, out;
    std::vector<float> block(160);
    for (int b = 0; b < 300; ++b) // 3 s in 10 ms blocks, like the audio engine
    {
        for (auto& v : block)
            v = noise(rng);
        in.insert(in.end(), block.begin(), block.end());
        ns.Process(block.data(), 160, 1, 1.0f);
        out.insert(out.end(), block.begin(), block.end());
    }
    CHECK(out.size() == in.size());
    CHECK(ns.Underruns() == 0);
    const double before = Rms(in, in.size() / 2);
    const double after = Rms(out, out.size() / 2);
    std::printf("  noise: %.4f -> %.4f rms (%.1f dB)\n", before, after, 20 * std::log10(after / before));
    CHECK(after < before * 0.25); // at least 12 dB quieter

    // Strength 0: the voice passes (only delayed).
    ns.Reset();
    out.clear();
    for (int b = 0; b < 100; ++b)
    {
        for (auto& v : block)
            v = noise(rng);
        ns.Process(block.data(), 160, 1, 0.0f);
        out.insert(out.end(), block.begin(), block.end());
    }
    CHECK(Rms(out, out.size() / 2) > 0.035);
}

static void SuppressorHandlesStereoOddBlocksAndNaN()
{
    NoiseSuppressor ns;
    CHECK(ns.Prepare(48000));
    std::vector<float> buffer(2 * 441);
    for (int b = 0; b < 200; ++b)
    {
        for (size_t i = 0; i < buffer.size(); ++i)
            buffer[i] = (b == 50 && i == 3) ? std::nanf("") : 0.01f * static_cast<float>(i % 7);
        ns.Process(buffer.data(), 441, 2, 1.0f);
        for (size_t i = 0; i < buffer.size(); i += 2)
        {
            CHECK(buffer[i] == buffer[i]);       // no NaN
            CHECK(buffer[i] == buffer[i + 1]);   // both channels carry the voice
        }
    }
    CHECK(ns.Underruns() == 0);
}

static void NanGainIsIgnored()
{
    Shared shared;
    shared.header()->gain = std::nanf("");
    MixReader reader;
    reader.Attach(shared.header(), shared.data());
    shared.Write(48000, 0.25f, 1000);
    std::vector<float> mic(480 * 2, 0.0f);
    reader.Process(mic.data(), 480, 2, 48000, 1000);
    for (float v : mic)
        CHECK(v == v);
}

static void GateRemovesKeyboardClicksBetweenWords()
{
    // Keyboard-like clicks: short decaying noise bursts every 150 ms over quiet hiss.
    auto run = [](float gate) {
        NoiseSuppressor ns;
        ns.Prepare(16000);
        std::mt19937 rng(3);
        std::normal_distribution<float> n(0.0f, 1.0f);
        std::vector<float> out;
        std::vector<float> block(160);
        long t = 0;
        for (int b = 0; b < 400; ++b)
        {
            for (auto& v : block)
            {
                const long phase = t % 2400; // 150 ms
                const float click = phase < 80 ? 0.4f * std::exp(-phase / 15.0f) : 0.0f;
                v = 0.003f * n(rng) + click * n(rng);
                ++t;
            }
            ns.Process(block.data(), 160, 1, 1.0f, gate);
            out.insert(out.end(), block.begin(), block.end());
        }
        return Rms(out, out.size() / 2);
    };
    const double without = run(0.0f);
    const double with = run(0.6f);
    std::printf("  clicks: %.5f rms without gate, %.5f with gate (%.1f dB)\n", without, with, 20 * std::log10(with / without));
    CHECK(with < without * 0.1); // >= 20 dB less
}

// ---- Effects (Dsp.h) ------------------------------------------------------------------

static double ToneGainDb(GraphicEq& eq, uint32_t rate, double freq)
{
    const uint32_t n = rate; // 1 s
    std::vector<float> buf(static_cast<size_t>(n) * 2);
    for (uint32_t i = 0; i < n; ++i)
        buf[i * 2] = buf[i * 2 + 1] = 0.25f * static_cast<float>(std::sin(2 * 3.14159265358979 * freq * i / rate));
    const std::vector<float> original = buf;
    eq.Reset();
    eq.Process(buf.data(), n, 2);
    double in = 0, out = 0;
    for (uint32_t i = n / 2; i < n; ++i)
    {
        in += static_cast<double>(original[i * 2]) * original[i * 2];
        out += static_cast<double>(buf[i * 2]) * buf[i * 2];
    }
    return 10 * std::log10(out / in);
}

static void EqualizerBoostsAndCutsBands()
{
    GraphicEq eq;
    eq.Prepare(48000, 2);
    float gains[kEqBands] = {};
    gains[5] = 6.0f;   // 1 kHz
    gains[1] = -6.0f;  // 62 Hz
    eq.Set(gains, 0.0f);
    CHECK(std::fabs(ToneGainDb(eq, 48000, 1000) - 6.0) < 0.5);
    CHECK(std::fabs(ToneGainDb(eq, 48000, 62) + 6.0) < 0.5);
    CHECK(std::fabs(ToneGainDb(eq, 48000, 8000)) < 0.5); // untouched band

    float flat[kEqBands] = {};
    eq.Set(flat, -6.0f); // preamp only
    CHECK(std::fabs(ToneGainDb(eq, 48000, 440) + 6.0) < 0.2);
}

static void EqualizerSkipsBandsAboveNyquistAndRejectsNaN()
{
    GraphicEq eq;
    eq.Prepare(16000, 1);
    float gains[kEqBands] = {};
    gains[8] = 12.0f; // 8 kHz on a 16 kHz mic: must be ignored
    gains[9] = 12.0f;
    gains[3] = std::nanf("");
    eq.Set(gains, 0.0f);
    CHECK(eq.ActiveBands() == 0);

    std::vector<float> buf(1600, 0.5f);
    eq.Process(buf.data(), 1600, 1);
    bool finite = true;
    for (float v : buf) finite = finite && v == v;
    CHECK(finite);
}

static void LimiterKeepsPeaksBelowCeiling()
{
    Limiter lim;
    lim.Prepare(48000);
    std::vector<float> buf(48000 * 2);
    for (size_t i = 0; i < 48000; ++i)
        buf[i * 2] = buf[i * 2 + 1] = 2.0f * static_cast<float>(std::sin(2 * 3.14159265 * 100 * i / 48000.0));
    buf[1000] = std::nanf("");
    lim.Process(buf.data(), 48000, 2);
    float peak = 0;
    bool finite = true;
    for (float v : buf) { peak = (std::max)(peak, std::fabs(v)); finite = finite && v == v; }
    CHECK(peak <= 0.945f);
    CHECK(finite);
}

static void CompressorEvensOutLevels()
{
    auto levelAfter = [](float amplitude) {
        Compressor comp;
        comp.Prepare(48000);
        comp.Set(0.6f);
        std::vector<float> buf(48000);
        for (size_t i = 0; i < buf.size(); ++i)
            buf[i] = amplitude * static_cast<float>(std::sin(2 * 3.14159265 * 300 * i / 48000.0));
        comp.Process(buf.data(), 48000, 1);
        float peak = 0;
        for (size_t i = 24000; i < buf.size(); ++i) peak = (std::max)(peak, std::fabs(buf[i]));
        return 20 * std::log10(peak);
    };
    const float loud = levelAfter(0.9f);   // -0.9 dBFS in
    const float quiet = levelAfter(0.05f); // -26 dBFS in
    CHECK(loud - quiet < 25.0f * 0.6f);   // 25 dB apart before, much less after
    CHECK(quiet > -26.0f);                // make-up gain raised the quiet voice
}

static void CrossfeedMixesChannels()
{
    Crossfeed cf;
    cf.Prepare(48000);
    std::vector<float> buf(4800 * 2, 0.0f);
    for (size_t i = 0; i < 4800; ++i)
        buf[i * 2] = 0.5f * static_cast<float>(std::sin(2 * 3.14159265 * 200 * i / 48000.0)); // left only
    cf.Process(buf.data(), 4800, 2, 1.0f);
    float right = 0;
    for (size_t i = 2400; i < 4800; ++i) right = (std::max)(right, std::fabs(buf[i * 2 + 1]));
    CHECK(right > 0.05f && right < 0.3f);
}

static void FadeSwitchHasNoJump()
{
    FadeSwitch sw;
    sw.Prepare(48000);
    std::vector<float> dry(480, 1.0f);
    std::vector<float> wet(480, 0.0f);
    bool start = false;
    CHECK(sw.Begin(true, start));
    CHECK(start);
    sw.Blend(dry.data(), wet.data(), 480, 1);
    CHECK(wet[0] > 0.95f);          // starts at the dry signal
    CHECK(wet[479] < wet[0]);       // moving towards the processed one
    for (int b = 0; b < 3; ++b) { std::vector<float> w(480, 0.0f); sw.Begin(true, start); sw.Blend(dry.data(), w.data(), 480, 1); }
    CHECK(sw.IsFullyOn());
    CHECK(sw.Begin(false, start)); // still fading out
}

// ---- Voice effects (VoiceFx.h) --------------------------------------------------------

static int ZeroCrossings(const std::vector<float>& v, size_t from)
{
    int n = 0;
    for (size_t i = from + 1; i < v.size(); ++i)
        if ((v[i - 1] < 0) != (v[i] < 0)) ++n;
    return n;
}

static void PitchShifterChangesPitch()
{
    const uint32_t rate = 48000;
    std::vector<float> up(rate), down(rate), same(rate);
    for (uint32_t i = 0; i < rate; ++i)
        up[i] = down[i] = same[i] = 0.3f * static_cast<float>(std::sin(2 * 3.14159265 * 200 * i / rate));
    const int original = ZeroCrossings(same, rate / 2);

    PitchShifter p;
    p.Prepare(rate, 1);
    p.SetSemitones(12.0f);
    p.Process(up.data(), rate, 1);
    p.Prepare(rate, 1);
    p.SetSemitones(-12.0f);
    p.Process(down.data(), rate, 1);

    const double upRatio = ZeroCrossings(up, rate / 2) / static_cast<double>(original);
    const double downRatio = ZeroCrossings(down, rate / 2) / static_cast<double>(original);
    std::printf("  pitch: +12 st x%.2f, -12 st x%.2f\n", upRatio, downRatio);
    CHECK(upRatio > 1.8 && upRatio < 2.2);
    CHECK(downRatio > 0.42 && downRatio < 0.58);
}

static void VoiceEffectsStayFiniteAndBounded()
{
    const uint32_t rate = 16000;
    std::vector<float> buf(rate * 2);
    std::mt19937 rng(3);
    std::uniform_real_distribution<float> noise(-0.5f, 0.5f);
    for (auto& v : buf) v = noise(rng);


    Robot robot; robot.Prepare(rate, 1); robot.Process(buf.data(), rate * 2, 1);
    Echo echo; echo.Prepare(rate, 1); echo.Process(buf.data(), rate * 2, 1);
    Reverb reverb; reverb.Prepare(rate); reverb.Process(buf.data(), rate * 2, 1, 1.0f);
    float peak = 0;
    bool finite = true;
    for (float v : buf) { peak = (std::max)(peak, std::fabs(v)); finite = finite && v == v; }
    CHECK(finite);
    CHECK(peak < 4.0f);
}

static void AutoGainRaisesQuietSpeechButNotSilence()
{
    const uint32_t rate = 48000;
    AutoGain agc;
    agc.Prepare(rate);
    std::vector<float> quiet(rate * 6);
    for (size_t i = 0; i < quiet.size(); ++i)
        quiet[i] = 0.01f * static_cast<float>(std::sin(2 * 3.14159265 * 300 * i / rate)); // about -43 dBFS
    agc.Process(quiet.data(), static_cast<uint32_t>(quiet.size()), 1, -20.0f);
    CHECK(agc.GainDb() > 10.0f);

    AutoGain silent;
    silent.Prepare(rate);
    std::vector<float> hiss(rate * 6, 0.0005f); // -66 dBFS background
    silent.Process(hiss.data(), static_cast<uint32_t>(hiss.size()), 1, -20.0f);
    CHECK(std::fabs(silent.GainDb()) < 0.5f);
}

static void StereoWidthMakesMonoAndWide()
{
    float frame[4] = { 1.0f, 0.0f, 0.5f, -0.5f };
    ApplyStereoWidth(frame, 2, 2, 0.0f);
    CHECK(std::fabs(frame[0] - frame[1]) < 1e-6f);
    CHECK(std::fabs(frame[2] - frame[3]) < 1e-6f);
}

static void EqualizerGlidesToNewGains()
{
    GraphicEq eq;
    eq.Prepare(48000, 1);
    float flat[kEqBands] = {};
    eq.Set(flat, 0.0f);
    float boost[kEqBands] = {};
    boost[5] = 12.0f;
    eq.SetTarget(boost, 0.0f);
    CHECK(eq.IsGliding());
    std::vector<float> block(480, 0.0f);
    int blocks = 0;
    while (eq.IsGliding() && blocks < 100)
    {
        eq.Process(block.data(), 480, 1);
        ++blocks;
    }
    // 12 dB at 0.75 dB per block: 16 blocks, not one jump.
    CHECK(blocks == 16);
    CHECK(std::fabs(ToneGainDb(eq, 48000, 1000) - 12.0) < 0.5);
}

static void GainRampHasNoJump()
{
    GainRamp ramp;
    std::vector<float> buf(480, 1.0f);
    CHECK(!ramp.Process(buf.data(), 480, 1, 0.0f));
    CHECK(buf[0] == 1.0f);
    ramp.Process(buf.data(), 480, 1, 12.0f);
    float maxStep = 0.0f;
    for (size_t i = 1; i < buf.size(); ++i)
        maxStep = (std::max)(maxStep, std::fabs(buf[i] - buf[i - 1]));
    CHECK(maxStep < 0.02f);                       // smooth ramp, no click
    CHECK(std::fabs(buf.back() - 3.98f) < 0.02f); // reaches +12 dB at the end of the block
    std::fill(buf.begin(), buf.end(), 1.0f);
    CHECK(ramp.Process(buf.data(), 480, 1, 12.0f));
    CHECK(std::fabs(buf[0] - 3.98f) < 0.02f);
    std::fill(buf.begin(), buf.end(), 1.0f);
    ramp.Process(buf.data(), 480, 1, 0.0f); // off again: ramps down
    CHECK(buf[0] > 3.9f && std::fabs(buf.back() - 1.0f) < 0.001f);
    CHECK(ramp.Gain() == 1.0f);
}

static void FxSeqLockOnlyForNewWriters()
{
    CHECK(!FxSeqWriting(0));
    CHECK(!FxSeqWriting(1));   // old app: plain counter, odd values are normal
    CHECK(!FxSeqWriting(7));
    CHECK(FxSeqWriting(kFxSeqLockBit | 1u));
    CHECK(!FxSeqWriting(kFxSeqLockBit | 2u));
}

int main()
{
    ToneKeepsItsFrequencyAt16k();
    MixesIntoStereoMicAndClamps();
    MonoMicGetsAverage();
    DisabledOrStaleAppDoesNothing();
    MuteMicReplacesVoice();
    StreamingStaysContinuousAndBounded();
    ResamplesTo44100();
    RecoversAfterWriterJump();
    NanGainIsIgnored();
    ResamplerRoundTripKeepsTone();
    SuppressorRemovesNoiseAndKeepsLength();
    SuppressorHandlesStereoOddBlocksAndNaN();
    GateRemovesKeyboardClicksBetweenWords();
    EqualizerBoostsAndCutsBands();
    EqualizerSkipsBandsAboveNyquistAndRejectsNaN();
    LimiterKeepsPeaksBelowCeiling();
    CompressorEvensOutLevels();
    CrossfeedMixesChannels();
    FadeSwitchHasNoJump();
    PitchShifterChangesPitch();
    VoiceEffectsStayFiniteAndBounded();
    AutoGainRaisesQuietSpeechButNotSilence();
    StereoWidthMakesMonoAndWide();
    EqualizerGlidesToNewGains();
    GainRampHasNoJump();
    FxSeqLockOnlyForNewWriters();

    if (g_failures == 0)
        std::printf("MixReaderTest: all tests passed\n");
    return g_failures == 0 ? 0 : 1;
}
