using System.IO.MemoryMappedFiles;
using SoundWheel.Services.Audio;
using SoundWheel.Services.Mic;
using SoundWheel.ViewModels;

namespace SoundWheel.Tests;

/// <summary>
/// The microphone writer against a fake module: a shared buffer with the same layout the
/// real module creates (no audio driver involved, nothing installed).
/// </summary>
public sealed class MicTests
{
    private static (MemoryMappedFile Mapping, MemoryMappedViewAccessor View, string Name) FakeModule()
    {
        var name = $"Local\\SoundWheelLiteTest_{Guid.NewGuid():N}";
        var mapping = MemoryMappedFile.CreateNew(name, MixProtocol.MappingBytes);
        var view = mapping.CreateViewAccessor();
        view.Write(MixProtocol.OffMagic, MixProtocol.Magic);
        view.Write(MixProtocol.OffVersion, MixProtocol.Version);
        view.Write(MixProtocol.OffSampleRate, (uint)MixProtocol.SampleRate);
        view.Write(MixProtocol.OffChannels, (uint)MixProtocol.Channels);
        view.Write(MixProtocol.OffCapacityFrames, (uint)MixProtocol.CapacityFrames);
        return (mapping, view, name);
    }

    private static bool WaitFor(Func<bool> condition, int ms = 3000)
    {
        var until = Environment.TickCount64 + ms;
        while (Environment.TickCount64 < until)
        {
            if (condition())
                return true;
            Thread.Sleep(10);
        }
        return condition();
    }

    [Fact]
    public void Feed_WritesSoundsIntoTheRing_ThenGoesIdle()
    {
        var (mapping, view, name) = FakeModule();
        using (mapping)
        using (view)
        using (var feed = new MicFeed(name) { Volume = 0.5f })
        {
            // The module reports itself alive, as the real one does while a mic stream runs.
            using var beat = new Timer(_ => view.Write(MixProtocol.OffApoHeartbeat, Environment.TickCount64), null, 0, 20);

            var playing = new PlayingSound("id", "Test", new CachedSound(Enumerable.Repeat((short)8192, 48000 * 2 / 5).ToArray()), 1f);
            var finished = false;
            playing.Finished += _ => finished = true;
            feed.Add(playing.CreateVoice(feed));

            Assert.True(WaitFor(() => feed.State == MicState.Active));
            Assert.Equal(MixProtocol.FlagEnabled, view.ReadUInt32(MixProtocol.OffFlags));
            Assert.True(view.ReadInt64(MixProtocol.OffAppHeartbeat) > 0);

            Assert.True(WaitFor(() => finished));            // the 200 ms sound plays out in real time
            Assert.True(view.ReadInt64(MixProtocol.OffWriteFrame) >= 9600);
            var max = 0f;
            for (var i = 0; i < 9600 * 2; i++)
                max = Math.Max(max, view.ReadSingle(MixProtocol.HeaderBytes + i * sizeof(float)));
            Assert.InRange(max, 0.12f, 0.13f);                // 0.25 x 50 %

            // a second after the last sound the writer stops and disables mixing
            Assert.True(WaitFor(() => feed.State == MicState.Idle, 4000));
            Assert.Equal(0u, view.ReadUInt32(MixProtocol.OffFlags));
            var frame = view.ReadInt64(MixProtocol.OffWriteFrame);
            Thread.Sleep(200);
            Assert.Equal(frame, view.ReadInt64(MixProtocol.OffWriteFrame)); // nothing runs while idle

            // and wakes up again for the next sound
            var again = new PlayingSound("id", "Test", new CachedSound(new short[9600]), 1f);
            feed.Add(again.CreateVoice(feed));
            Assert.True(WaitFor(() => view.ReadInt64(MixProtocol.OffWriteFrame) > frame));
        }
    }

    [Fact]
    public void Feed_WithoutModule_StillPlaysOutTheSound()
    {
        using var feed = new MicFeed($"Local\\SoundWheelLiteTest_{Guid.NewGuid():N}");
        var playing = new PlayingSound("id", "Test", new CachedSound(new short[9600]), 1f);
        var finished = false;
        playing.Finished += _ => finished = true;
        feed.Add(playing.CreateVoice(feed));
        Assert.True(WaitFor(() => feed.State == MicState.NoListener));
        Assert.True(WaitFor(() => finished));
        Assert.False(feed.IsModuleLoaded());
    }

    [Fact]
    public void Feed_RejectsAnotherProtocolVersion()
    {
        var (mapping, view, name) = FakeModule();
        using (mapping)
        using (view)
        {
            view.Write(MixProtocol.OffVersion, MixProtocol.Version + 1);
            using var feed = new MicFeed(name);
            feed.Add(new PlayingSound("id", "T", new CachedSound(new short[9600]), 1f).CreateVoice(feed));
            Assert.True(WaitFor(() => feed.State == MicState.Incompatible));
            Assert.Equal(0, view.ReadInt64(MixProtocol.OffWriteFrame));
        }
    }

    [Fact]
    public void TrimViewModel_MapsHandlesToMilliseconds()
    {
        var sound = new Models.Sound { Name = "A", Path = "a.wav", TrimStartMs = 250 };
        var item = new SoundItemViewModel(sound, () => { });
        var trim = new TrimViewModel(item);
        trim.Load(new CachedSound(new short[48000 * 2])); // 1 s
        Assert.Equal(0.25, trim.Start, 3);
        Assert.Equal(1, trim.End);
        Assert.Equal(0, trim.EndMs);       // at the end of the file = "to the end"
        Assert.False(trim.IsChanged);
        Assert.NotNull(trim.Peaks);

        trim.End = 0.75;
        Assert.Equal(750, trim.EndMs);
        Assert.True(trim.IsChanged);
        trim.Nudge(end: false, -1000);      // cannot go before the file start
        Assert.Equal(0, trim.StartMs);
        trim.Nudge(end: true, 10);
        Assert.Equal(760, trim.EndMs);

        item.SetDuration(TimeSpan.FromSeconds(1));
        item.SetTrim(trim.StartMs, trim.EndMs);
        Assert.Equal(SoundItemViewModel.FormatTime(TimeSpan.FromMilliseconds(760)), item.DurationText);
        Assert.True(item.IsTrimmed);
        trim.Reset();
        item.SetTrim(trim.StartMs, trim.EndMs);
        Assert.False(item.IsTrimmed);
    }
}
