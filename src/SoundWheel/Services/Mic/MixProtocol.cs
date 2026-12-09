namespace SoundWheel.Services.Mic;

/// <summary>
/// C# mirror of <c>native/SoundWheelApo/MixShared.h</c>. Both sides must agree on
/// every constant and offset here; bump <see cref="Version"/> on any change.
/// </summary>
internal static class MixProtocol
{
    public const string MappingName = @"Global\SoundWheelMicMix_v1";

    public const uint Magic = 0x584D5753; // 'SWMX'
    public const uint Version = 1;
    public const int SampleRate = 48000;
    public const int Channels = 2;
    public const int CapacityFrames = 65536;
    public const int HeaderBytes = 256;
    public const int DataBytes = CapacityFrames * Channels * sizeof(float);
    public const int MappingBytes = HeaderBytes + DataBytes;

    public const uint FlagEnabled = 1u << 0;
    public const uint FlagMuteMic = 1u << 1;
    public const uint FlagNoiseSuppression = 1u << 2;

    // 0.7: effects. Same protocol version - older modules ignore these fields.
    public const uint FlagMicEq = 1u << 3;
    public const uint FlagMicCompressor = 1u << 4;
    public const uint FlagOutEq = 1u << 5;
    public const uint FlagOutCrossfeed = 1u << 6;
    public const uint FlagVoiceFx = 1u << 7;
    public const uint FlagAgc = 1u << 8;
    public const uint FlagOutWidth = 1u << 9;
    public const uint VoiceRobot = 1u << 0;
    public const uint VoiceEcho = 1u << 1;
    public const int FxBands = 10;

    // Header field offsets.
    public const int OffMagic = 0;
    public const int OffVersion = 4;
    public const int OffSampleRate = 8;
    public const int OffChannels = 12;
    public const int OffCapacityFrames = 16;
    public const int OffFlags = 20;
    public const int OffGain = 24;
    public const int OffWriteFrame = 32;
    public const int OffAppHeartbeat = 40;
    public const int OffApoHeartbeat = 48;
    public const int OffApoSampleRate = 56;
    public const int OffApoChannels = 60;
    public const int OffApoInstances = 64;
    public const int OffApoLastResult = 68;   // 1 ok, 2 disabled, 3 app stale, 4 underrun
    public const int OffApoMixedFrames = 72;
    public const int OffApoLastLag = 80;
    public const int OffNoiseStrength = 84;   // app: 0..1
    public const int OffApoVoiceProb = 88;    // module: RNNoise voice probability
    public const int OffGateThreshold = 92;   // app: voice gate threshold 0..1 (0 = off)
    public const int OffFxSeq = 96;           // app: incremented after the effect fields changed

    /// <summary>Top bit of fxSeq: "seqlock mode" (odd = the app is writing). See MixShared.h.</summary>
    public const uint FxSeqLockBit = 0x80000000;

    /// <summary>
    /// The odd "writing" value that follows <paramref name="current"/>. The value after it
    /// (+1) is even and always differs from <paramref name="current"/>, so modules reload.
    /// </summary>
    public static uint NextFxSeqWriting(uint current)
    {
        var even = (current | FxSeqLockBit) & ~1u;
        if (even >= 0xFFFFFFF0u)
            even = FxSeqLockBit; // wrap inside the seqlock range
        return even + 1;
    }
    public const int OffMicEqPreamp = 100;    // app: dB
    public const int OffMicEqGains = 104;     // app: 10 x float dB
    public const int OffOutEqPreamp = 144;
    public const int OffOutEqGains = 148;
    public const int OffMicCompAmount = 188;  // app: 0..1
    public const int OffOutCrossfeed = 192;   // app: 0..1
    public const int OffApoMicPeak = 196;     // module: voice level (linear peak)
    public const int OffApoOutPeak = 200;     // headphone module: output level
    public const int OffApoOutInstances = 204;
    public const int OffApoOutHeartbeat = 208;
    public const int OffApoOutSampleRate = 216;
    public const int OffApoOutChannels = 220;
    public const int OffVoicePitch = 224;     // app: semitones
    public const int OffVoiceFlags = 228;     // app: VoiceRobot | VoiceEcho
    public const int OffReverbAmount = 232;   // app: 0..1
    public const int OffMicBoostDb = 236;     // app: 0..20
    public const int OffAgcTargetDb = 240;    // app: dBFS
    public const int OffOutWidth = 244;       // app: 0..2
    public const int OffApoAgcGainDb = 248;   // module
}
