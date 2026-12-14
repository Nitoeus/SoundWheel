// Shared-memory protocol between SoundWheel.exe (writer) and the microphone APO
// (reader, runs inside audiodg.exe). Mirrored in C#: Services/Audio/MicMix/MixProtocol.cs
//
// The same mapping also carries the effect settings (equalizers, compressor, crossfeed)
// for the microphone module and for the headphone module (render endpoint effect).
//
// Layout of the mapping "Global\SoundWheelMicMix_v1":
//   [0, 256)                 MixHeader
//   [256, 256 + data bytes)  float ring buffer, interleaved stereo, 48 kHz,
//                            kCapacityFrames frames
//
// The app writes samples and then publishes `writeFrame` (monotonic frame count).
// Every APO instance (one per recording stream) keeps its own read position a few
// tens of milliseconds behind `writeFrame`, so any number of apps can record the
// mixed microphone at the same time.
#pragma once

#include <cstdint>
#include <cstddef>

namespace soundwheel {

constexpr wchar_t kMappingName[] = L"Global\\SoundWheelMicMix_v1";

constexpr uint32_t kMagic = 0x584D5753;       // 'SWMX'
constexpr uint32_t kVersion = 1;
constexpr uint32_t kSampleRate = 48000;
constexpr uint32_t kChannels = 2;
constexpr uint32_t kCapacityFrames = 65536;   // ~1.36 s, power of two
constexpr uint32_t kHeaderBytes = 256;
constexpr uint32_t kDataBytes = kCapacityFrames * kChannels * sizeof(float);
constexpr uint32_t kMappingBytes = kHeaderBytes + kDataBytes;

// flags
constexpr uint32_t kFlagEnabled = 1u << 0;    // app wants its sounds mixed in
constexpr uint32_t kFlagMuteMic = 1u << 1;    // replace (not mix) the voice while set
constexpr uint32_t kFlagNoiseSuppression = 1u << 2; // clean the voice with RNNoise before mixing
// Added in 0.7 (same protocol version: older apps leave these zero = off).
constexpr uint32_t kFlagMicEq = 1u << 3;          // 10-band equalizer on the voice
constexpr uint32_t kFlagMicCompressor = 1u << 4;  // voice compressor + limiter
constexpr uint32_t kFlagOutEq = 1u << 5;          // headphone module: equalizer
constexpr uint32_t kFlagOutCrossfeed = 1u << 6;   // headphone module: crossfeed
// Added in 0.8.
constexpr uint32_t kFlagVoiceFx = 1u << 7;        // voice changer (pitch / robot / echo / reverb)
constexpr uint32_t kFlagAgc = 1u << 8;            // automatic gain control on the voice
constexpr uint32_t kFlagOutWidth = 1u << 9;       // headphone module: stereo width

// voiceFlags
constexpr uint32_t kVoiceRobot = 1u << 0;
constexpr uint32_t kVoiceEcho = 1u << 1;

constexpr int kFxBands = 10;
// Effects of the headphone module are switched off when the app has not written for this long.
constexpr uint64_t kFxAppTimeoutMs = 3000;

// fxSeq as a real seqlock (0.8.1+ apps): values with the top bit set use "odd while the
// app is writing, even when done". Older apps only ever increment from 0, so they never
// reach the top bit and keep the old "changed = reload" behaviour.
constexpr uint32_t kFxSeqLockBit = 0x80000000u;
inline bool FxSeqWriting(uint32_t seq) { return (seq & kFxSeqLockBit) != 0 && (seq & 1u) != 0; }

// The app is considered gone when it has not written for this long.
constexpr uint64_t kAppTimeoutMs = 500;

#pragma pack(push, 8)
struct MixHeader
{
    uint32_t magic;            // 0
    uint32_t version;          // 4
    uint32_t sampleRate;       // 8
    uint32_t channels;         // 12
    uint32_t capacityFrames;   // 16
    volatile uint32_t flags;   // 20  written by the app
    volatile float gain;       // 24  written by the app
    uint32_t reserved0;        // 28
    volatile int64_t writeFrame;    // 32  written by the app (release)
    volatile int64_t appHeartbeat;  // 40  GetTickCount64 of the app's last write
    volatile int64_t apoHeartbeat;  // 48  GetTickCount64 of the last APOProcess
    volatile uint32_t apoSampleRate;// 56  info for the app's UI
    volatile uint32_t apoChannels;  // 60
    volatile int32_t apoInstances;  // 64  currently locked APO instances
    volatile uint32_t apoLastResult;// 68  diagnostics: see MixResult
    volatile int64_t apoMixedFrames;// 72  diagnostics: total frames mixed in
    volatile float apoLastLag;      // 80  diagnostics: writer - reader distance (frames @48k)
    volatile float noiseStrength;   // 84  written by the app: 0..1, used with kFlagNoiseSuppression
    volatile float apoVoiceProb;    // 88  diagnostics: RNNoise voice probability of the last frame
    volatile float gateThreshold;   // 92  written by the app: voice gate threshold 0..1 (0 = off)
    // ---- 0.7: effects (all written by the app, then fxSeq is incremented) ----
    volatile uint32_t fxSeq;        // 96  changes whenever any effect parameter below changed (see FxSeqWriting)
    volatile float micEqPreamp;     // 100 dB
    volatile float micEqGain[kFxBands]; // 104 dB per band (31 Hz .. 16 kHz)
    volatile float outEqPreamp;     // 144 dB
    volatile float outEqGain[kFxBands]; // 148 dB per band
    volatile float micCompAmount;   // 188 0..1
    volatile float outCrossfeed;    // 192 0..1
    volatile float apoMicPeak;      // 196 module: voice level after the effects (linear peak)
    volatile float apoOutPeak;      // 200 headphone module: output level (linear peak)
    volatile int32_t apoOutInstances;   // 204 headphone module: locked instances
    volatile int64_t apoOutHeartbeat;   // 208 headphone module: GetTickCount64 of the last APOProcess
    volatile uint32_t apoOutSampleRate; // 216
    volatile uint32_t apoOutChannels;   // 220
    // ---- 0.8 (written by the app, published with fxSeq like the 0.7 fields) ----
    volatile float voicePitch;      // 224 semitones -12..12 (with kFlagVoiceFx)
    volatile uint32_t voiceFlags;   // 228 kVoiceRobot | kVoiceEcho
    volatile float reverbAmount;    // 232 0..1 (0 = no room)
    volatile float micBoostDb;      // 236 0..20 dB, applied while the app runs
    volatile float agcTargetDb;     // 240 -40..-6 dBFS (with kFlagAgc)
    volatile float outWidth;        // 244 0..2 (with kFlagOutWidth)
    volatile float apoAgcGainDb;    // 248 module: current AGC gain (diagnostics)
    uint32_t reserved[1];           // pad to 256 bytes
};
#pragma pack(pop)

static_assert(sizeof(MixHeader) == kHeaderBytes, "MixHeader must be 256 bytes");
static_assert(offsetof(MixHeader, writeFrame) == 32, "layout mismatch");
static_assert(offsetof(MixHeader, appHeartbeat) == 40, "layout mismatch");
static_assert(offsetof(MixHeader, apoHeartbeat) == 48, "layout mismatch");
static_assert(offsetof(MixHeader, apoInstances) == 64, "layout mismatch");
static_assert(offsetof(MixHeader, apoLastResult) == 68, "layout mismatch");
static_assert(offsetof(MixHeader, apoMixedFrames) == 72, "layout mismatch");
static_assert(offsetof(MixHeader, apoLastLag) == 80, "layout mismatch");
static_assert(offsetof(MixHeader, noiseStrength) == 84, "layout mismatch");
static_assert(offsetof(MixHeader, apoVoiceProb) == 88, "layout mismatch");
static_assert(offsetof(MixHeader, gateThreshold) == 92, "layout mismatch");
static_assert(offsetof(MixHeader, fxSeq) == 96, "layout mismatch");
static_assert(offsetof(MixHeader, micEqGain) == 104, "layout mismatch");
static_assert(offsetof(MixHeader, outEqPreamp) == 144, "layout mismatch");
static_assert(offsetof(MixHeader, outEqGain) == 148, "layout mismatch");
static_assert(offsetof(MixHeader, micCompAmount) == 188, "layout mismatch");
static_assert(offsetof(MixHeader, outCrossfeed) == 192, "layout mismatch");
static_assert(offsetof(MixHeader, apoMicPeak) == 196, "layout mismatch");
static_assert(offsetof(MixHeader, apoOutPeak) == 200, "layout mismatch");
static_assert(offsetof(MixHeader, apoOutInstances) == 204, "layout mismatch");
static_assert(offsetof(MixHeader, apoOutHeartbeat) == 208, "layout mismatch");
static_assert(offsetof(MixHeader, apoOutChannels) == 220, "layout mismatch");
static_assert(offsetof(MixHeader, voicePitch) == 224, "layout mismatch");
static_assert(offsetof(MixHeader, voiceFlags) == 228, "layout mismatch");
static_assert(offsetof(MixHeader, reverbAmount) == 232, "layout mismatch");
static_assert(offsetof(MixHeader, micBoostDb) == 236, "layout mismatch");
static_assert(offsetof(MixHeader, agcTargetDb) == 240, "layout mismatch");
static_assert(offsetof(MixHeader, outWidth) == 244, "layout mismatch");
static_assert(offsetof(MixHeader, apoAgcGainDb) == 248, "layout mismatch");

// Values of MixHeader::apoLastResult.
enum MixResult : uint32_t
{
    kMixOk = 1,
    kMixDisabled = 2,
    kMixAppStale = 3,
    kMixUnderrun = 4,
};
static_assert((kCapacityFrames & (kCapacityFrames - 1)) == 0, "capacity must be a power of two");

} // namespace soundwheel
