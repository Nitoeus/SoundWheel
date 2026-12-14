using System.Diagnostics;
using System.IO.MemoryMappedFiles;
using SoundWheel.Services.Mic;

namespace SoundWheel.Tests;

/// <summary>Voice cleanup (noise suppression + gate) through a fake module buffer.</summary>
public sealed class MicFeedTests
{
    private static MemoryMappedFile FakeModule(string name, out MemoryMappedViewAccessor view)
    {
        var mapping = MemoryMappedFile.CreateNew(name, MixProtocol.MappingBytes);
        view = mapping.CreateViewAccessor(0, MixProtocol.MappingBytes);
        view.Write(MixProtocol.OffMagic, MixProtocol.Magic);
        view.Write(MixProtocol.OffVersion, MixProtocol.Version);
        view.Write(MixProtocol.OffSampleRate, (uint)MixProtocol.SampleRate);
        view.Write(MixProtocol.OffChannels, (uint)MixProtocol.Channels);
        view.Write(MixProtocol.OffCapacityFrames, (uint)MixProtocol.CapacityFrames);
        view.Write(MixProtocol.OffApoHeartbeat, Environment.TickCount64);
        return mapping;
    }

    private static bool WaitFor(Func<bool> condition, MemoryMappedViewAccessor view, int timeoutMs = 4000)
    {
        var sw = Stopwatch.StartNew();
        while (sw.ElapsedMilliseconds < timeoutMs)
        {
            view.Write(MixProtocol.OffApoHeartbeat, Environment.TickCount64); // the "module" is alive
            if (condition())
                return true;
            Thread.Sleep(20);
        }
        return false;
    }

    [Fact]
    public void Cleanup_runs_without_sounds_and_stops_when_switched_off()
    {
        var name = @"Local\SoundWheelTest_" + Guid.NewGuid().ToString("N");
        using var mapping = FakeModule(name, out var view);
        using (view)
        using (var feed = new MicFeed(name))
        {
            feed.SetVoiceCleanup(true, 0.8f, 0.5f);

            Assert.True(WaitFor(() => view.ReadUInt32(MixProtocol.OffFlags) == MixProtocol.FlagNoiseSuppression, view));
            Assert.Equal(0.8f, view.ReadSingle(MixProtocol.OffNoiseStrength));
            Assert.Equal(0.5f, view.ReadSingle(MixProtocol.OffGateThreshold));
            Assert.True(view.ReadInt64(MixProtocol.OffAppHeartbeat) > 0);
            Assert.True(WaitFor(() => feed.VoiceCleanupLive, view));

            // The heartbeat keeps going (the module drops effects after 3 s without it).
            var beat = view.ReadInt64(MixProtocol.OffAppHeartbeat);
            Assert.True(WaitFor(() => view.ReadInt64(MixProtocol.OffAppHeartbeat) > beat, view));

            // Gate off = threshold 0.
            feed.SetVoiceCleanup(true, 1f, 0f);
            Assert.True(WaitFor(() => view.ReadSingle(MixProtocol.OffGateThreshold) == 0f, view));

            feed.SetVoiceCleanup(false, 1f, 0f);
            Assert.True(WaitFor(() => view.ReadUInt32(MixProtocol.OffFlags) == 0u, view));
            Assert.False(feed.VoiceCleanupLive);
        }
    }

    [Fact]
    public void Cleanup_leaves_the_header_alone_while_another_app_owns_the_module()
    {
        var name = @"Local\SoundWheelTest_" + Guid.NewGuid().ToString("N");
        using var mapping = FakeModule(name, out var view);
        using (view)
        using (var feed = new MicFeed(name) { IsBlocked = () => true })
        {
            const uint studioFlags = MixProtocol.FlagEnabled | MixProtocol.FlagMicEq;
            view.Write(MixProtocol.OffFlags, studioFlags);
            feed.SetVoiceCleanup(true, 1f, 0.5f);

            Assert.False(WaitFor(() => view.ReadUInt32(MixProtocol.OffFlags) != studioFlags, view, timeoutMs: 1500));
            Assert.False(feed.VoiceCleanupLive);
        }
    }
}
