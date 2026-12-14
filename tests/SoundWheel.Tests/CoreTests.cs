using System.IO;
using NAudio.Wave;
using SoundWheel.Models;
using SoundWheel.Services;
using SoundWheel.Services.Audio;
using SoundWheel.ViewModels;

namespace SoundWheel.Tests;

public sealed class CoreTests
{
    internal static string TempDir()
    {
        var dir = Path.Combine(Path.GetTempPath(), "SoundWheelLiteTests", Guid.NewGuid().ToString("N"));
        Directory.CreateDirectory(dir);
        return dir;
    }

    internal static string WriteTone(string dir, string name, int rate, int channels, double seconds)
    {
        var path = Path.Combine(dir, name);
        using var w = new WaveFileWriter(path, new WaveFormat(rate, 16, channels));
        for (var i = 0; i < rate * seconds; i++)
        {
            var v = (float)(Math.Sin(2 * Math.PI * 440 * i / rate) * 0.5);
            for (var c = 0; c < channels; c++)
                w.WriteSample(v);
        }
        return path;
    }

    [Fact]
    public void Settings_RoundTripAndRepair()
    {
        var dir = TempDir();
        var store = new SettingsStore(dir);
        var s = store.Load();
        Assert.Single(s.Boards); // a default list is created
        s.Boards[0].Sounds.Add(new Sound { Path = @"C:\x\Airhorn.mp3", Volume = 450, TrimStartMs = 500, TrimEndMs = 300, Icon = " 📯 ", Hotkey = new HotkeyBinding(HotkeyModifiers.Ctrl, 0x31), Loop = true });
        s.Volume = 55;
        s.WheelAtCenter = true;
        s.WheelBlockInput = true;
        s.WheelSize = 9999;
        s.PttEnabled = true;
        s.PttKey = 0x05;
        s.PttReleaseDelayMs = 9999;
        s.ClipEnabled = true;
        s.ClipSeconds = 99;
        s.ClipHotkey = new HotkeyBinding(HotkeyModifiers.Ctrl, 0x4B);
        store.SaveNow();

        var again = new SettingsStore(dir).Load();
        var sound = again.Boards[0].Sounds.Single();
        Assert.Equal("Airhorn", sound.Name);  // name from the file
        Assert.Equal(100, sound.Volume);       // never above 100 %
        Assert.Equal(500, sound.TrimStartMs);
        Assert.Equal(0, sound.TrimEndMs);      // an end before the start means "to the end"
        Assert.True(sound.Loop);
        Assert.True(again.SendToMic);
        Assert.Equal("#22C55E", again.AccentColor);
        Assert.Equal("📯", sound.Icon);
        Assert.Equal(new HotkeyBinding(HotkeyModifiers.Ctrl, 0x31), sound.Hotkey);
        Assert.Equal(55, again.Volume);
        Assert.True(again.WheelAtCenter);
        var fresh = new AppSettings();
        Assert.True(fresh.WheelAtCenter); // default: centered on monitor
        Assert.Equal(520, fresh.WheelSize);
        Assert.Equal(50, fresh.Volume);
        Assert.Equal(50, fresh.MicVolume);
        Assert.True(fresh.OsdEnabled);
        Assert.True(fresh.OsdOnPlay);
        Assert.True(fresh.OsdOnClip);
        Assert.True(again.WheelBlockInput);
        Assert.False(fresh.WheelBlockInput); // default: off
        Assert.Equal(640, again.WheelSize);
        Assert.True(again.PttEnabled);
        Assert.Equal(0x05, again.PttKey);
        Assert.Equal(3000, again.PttReleaseDelayMs);
        Assert.True(again.ClipEnabled);
        Assert.Equal(30, again.ClipSeconds);
        Assert.Equal(new HotkeyBinding(HotkeyModifiers.Ctrl, 0x4B), again.ClipHotkey);
        Assert.False(new AppSettings().ClipEnabled);
        Assert.Equal(10, new AppSettings().ClipSeconds);
        Assert.Equal(0, new AppSettings().PttKey); // default: unassigned until the user sets one
        again.PttKey = -5;
        again.Normalize();
        Assert.Equal(0, again.PttKey);
        Assert.Equal(again.Boards[0].Id, again.SelectedBoardId);

        // A broken file is kept aside and the app starts with defaults.
        File.WriteAllText(Path.Combine(dir, "settings.json"), "{ not json");
        var broken = new SettingsStore(dir).Load();
        Assert.Single(broken.Boards);
        Assert.NotEmpty(Directory.GetFiles(dir, "settings.broken-*.json"));
    }

    [Theory]
    [InlineData(48000, 2)]
    [InlineData(44100, 1)]
    [InlineData(22050, 2)]
    public void Decode_ConvertsToMixFormat(int rate, int channels)
    {
        var path = WriteTone(TempDir(), "tone.wav", rate, channels, 1.0);
        var sound = SoundCache.Decode(path);
        Assert.NotNull(sound);
        Assert.InRange(sound!.Duration.TotalSeconds, 0.97, 1.03);
        Assert.Equal(0, sound.Samples.Length % 2); // stereo frames
        Assert.InRange(sound.Samples.Max(), 14000, 17000); // 0.5 * 32767, no clipping or level loss
    }

    [Fact]
    public void Decode_MissingOrBrokenFile_IsNull()
    {
        var dir = TempDir();
        Assert.Null(SoundCache.Decode(Path.Combine(dir, "nope.wav")));
        var bad = Path.Combine(dir, "bad.mp3");
        File.WriteAllBytes(bad, new byte[] { 1, 2, 3, 4, 5 });
        Assert.Null(SoundCache.Decode(bad));
        Assert.Null(SoundCache.Probe(bad));
    }

    [Fact]
    public void Cache_ReportsDurationsInTheBackground()
    {
        var dir = TempDir();
        var a = WriteTone(dir, "a.wav", 48000, 2, 0.5);
        var b = WriteTone(dir, "b.wav", 44100, 1, 2.0);
        var cache = new SoundCache();
        var known = new System.Collections.Concurrent.ConcurrentDictionary<string, TimeSpan?>();
        using var done = new CountdownEvent(2);
        cache.DurationKnown += (p, d) =>
        {
            if (known.TryAdd(p, d))
                done.Signal();
        };
        cache.Enqueue(a, decode: true);
        cache.Enqueue(b, decode: false);
        Assert.True(done.Wait(TimeSpan.FromSeconds(10)));
        Assert.InRange(known[a]!.Value.TotalSeconds, 0.45, 0.55);
        Assert.InRange(known[b]!.Value.TotalSeconds, 1.95, 2.05);
        Assert.True(cache.TryGetLoaded(a, out var loaded) && loaded is not null);
        Assert.False(cache.TryGetLoaded(b, out _)); // only probed
    }

    private static CachedSound Constant(short value, double seconds) =>
        new(Enumerable.Repeat(value, (int)(48000 * 2 * seconds)).ToArray());

    [Fact]
    public void PlayingSound_AppliesGain_FadesOnStop_AndFinishesOnce()
    {
        var playing = new PlayingSound("id", "Test", Constant(16384, 1), 0.5f); // 1 s at 0.5
        var finished = 0;
        playing.Finished += _ => finished++;
        var voice = playing.CreateVoice("headphones");

        var buffer = new float[960];
        Assert.Equal(960, voice.Read(buffer, 0, buffer.Length));
        Assert.InRange(buffer[0], 0.249f, 0.251f);
        Assert.InRange(playing.Progress, 0.009, 0.011);

        playing.Stop();
        var total = 0;
        int read;
        var last = 1f;
        while ((read = voice.Read(buffer, 0, buffer.Length)) > 0)
        {
            total += read;
            Assert.True(buffer[read - 1] <= last + 1e-6); // fades down
            last = buffer[read - 1];
        }
        Assert.InRange(total, 1, 48 * 2 * 10);  // stops within ~6 ms
        Assert.Equal(1, finished);
        Assert.True(playing.IsFinished);
    }

    [Fact]
    public void PlayingSound_TwoOutputs_FinishOnlyWhenBothEnd()
    {
        var playing = new PlayingSound("id", "Test", Constant(8192, 0.1), 1f);
        var finished = 0;
        playing.Finished += _ => finished++;
        var head = playing.CreateVoice("headphones");
        var mic = playing.CreateVoice("mic");
        var buffer = new float[48000];

        Assert.Equal(9600, head.Read(buffer, 0, buffer.Length)); // 0.1 s stereo, then ends
        Assert.Equal(0, finished);                                 // the microphone still plays
        Assert.Equal(9600, mic.Read(buffer, 0, buffer.Length));
        Assert.Equal(1, finished);

        // an output that goes away (device unplugged) counts as ended
        var other = new PlayingSound("id2", "Other", Constant(8192, 0.1), 1f);
        other.Finished += _ => finished++;
        var h2 = other.CreateVoice("headphones");
        other.CreateVoice("mic").Read(buffer, 0, buffer.Length);
        other.Abandon("headphones");
        Assert.Equal(2, finished);
        Assert.Equal(0, h2.Read(buffer, 0, buffer.Length));
    }

    [Fact]
    public void PlayingSound_TrimsAndBoosts()
    {
        // 1 s sound; play 250..500 ms; asking for 200 % still plays at 100 %
        var playing = new PlayingSound("id", "Test", Constant(8192, 1), 2f, startMs: 250, endMs: 500);
        Assert.Equal(250, playing.Duration.TotalMilliseconds, 3);
        var voice = playing.CreateVoice("headphones");
        var buffer = new float[48000 * 2];
        var read = voice.Read(buffer, 0, buffer.Length);
        Assert.Equal(48000 / 4 * 2, read);
        Assert.Equal(0f, buffer[0]);                          // fades in at the cut
        Assert.InRange(buffer[read / 2], 0.249f, 0.251f);     // 0.25, not boosted
        Assert.InRange(Math.Abs(buffer[read - 1]), 0f, 0.01f); // fades out at the cut

        Assert.Equal((0, 96000), PlayingSound.Range(96000, 0, 0));
        Assert.Equal((0, 96000), PlayingSound.Range(96000, 5000, 6000)); // nothing left: play it all
        Assert.Equal((48000, 96000), PlayingSound.Range(96000, 500, 0));
    }

    [Fact]
    public void SoftClip_KeepsQuietSoundsAndRoundsPeaks()
    {
        var clip = new SoftClipSampleProvider(new FixedProvider(new[] { 0.5f, -0.5f, 1.6f, -3f, 0.9f }));
        var buffer = new float[5];
        clip.Read(buffer, 0, 5);
        Assert.Equal(0.5f, buffer[0]);
        Assert.Equal(-0.5f, buffer[1]);
        Assert.InRange(buffer[2], 0.95f, 1f);
        Assert.InRange(buffer[3], -1f, -0.95f);
        Assert.InRange(buffer[4], 0.85f, 0.9f);
    }

    private sealed class FixedProvider(float[] values) : NAudio.Wave.ISampleProvider
    {
        public NAudio.Wave.WaveFormat WaveFormat => SoundCache.MixFormat;

        public int Read(float[] buffer, int offset, int count)
        {
            var n = Math.Min(count, values.Length);
            Array.Copy(values, 0, buffer, offset, n);
            return n;
        }
    }

    [Fact]
    public void WheelViewModel_ShowsFirstSoundsOfTheList()
    {
        var board = new Board { Name = "Memes", Icon = "😂" };
        for (var i = 0; i < 15; i++)
            board.Sounds.Add(new Sound { Name = $"S{i}", Path = $"C:\\s{i}.wav" });
        var vm = new WheelViewModel();
        vm.ShowBoard(board, 1, 3);
        Assert.Equal(AppSettings.MaxWheelSlices, vm.Items.Count);
        Assert.Equal("Memes", vm.PageText);
        Assert.Equal("😂", vm.PageIcon);

        var small = new Board { Name = "Az" };
        small.Sounds.Add(new Sound { Name = "Tek", Path = "C:\\t.wav" });
        vm.ShowBoard(small, 0, 1);
        Assert.Equal(4, vm.Items.Count); // at least 4 slices, the rest empty
        Assert.Null(vm.PageText);        // one list: no title in the hub
        Assert.True(vm.Items[1].IsEmpty);

        vm.SelectedIndex = 0;
        Assert.Equal("Tek", vm.SelectedSound!.Name);
        vm.SelectedIndex = 2;
        Assert.Null(vm.SelectedSound);

        vm.UpdateProgress(new Dictionary<string, double> { [small.Sounds[0].Id] = 0.5 });
        Assert.Equal(0.5, vm.Progress[0]);
    }

    [Fact]
    public void BoardViewModel_KeepsModelOrderAndNumbers()
    {
        var board = new Board();
        board.Sounds.Add(new Sound { Name = "A", Path = "a.wav" });
        board.Sounds.Add(new Sound { Name = "B", Path = "b.wav" });
        var changes = 0;
        var vm = new BoardViewModel(board, () => changes++, s => new SoundItemViewModel(s, () => changes++));
        Assert.Equal(new[] { 1, 2 }, vm.Sounds.Select(s => s.Number));

        vm.Sounds.Move(1, 0);
        Assert.Equal(new[] { "B", "A" }, board.Sounds.Select(s => s.Name));
        Assert.Equal(new[] { 1, 2 }, vm.Sounds.Select(s => s.Number));
        Assert.True(changes > 0);

        vm.Sounds[0].Name = "   ";
        Assert.Equal("b", vm.Sounds[0].Name); // empty name falls back to the file name
        vm.Sounds[0].Volume = 260;
        Assert.Equal(100, board.Sounds[0].Volume);
        vm.Sounds[0].Volume = 63;
        Assert.Equal(63, board.Sounds[0].Volume);
    }

    [Fact]
    public void PlayingSound_SoftStopFades150Ms_AndLoopRepeatsUntilStopped()
    {
        // 50 ms clip on loop: keeps producing past 50 ms, then fades out smoothly over 150 ms on soft stop.
        var playing = new PlayingSound("id", "Loop", Constant(16384, 0.05), 1f, loop: true);
        var finished = 0;
        playing.Finished += _ => finished++;
        var voice = playing.CreateVoice("headphones");

        var buffer = new float[48000 * 2 / 5]; // 200 ms (> 4 loop cycles)
        Assert.Equal(buffer.Length, voice.Read(buffer, 0, buffer.Length));
        Assert.Equal(0, finished);
        Assert.InRange(buffer[^1], 0.49f, 0.51f);

        playing.Stop(soft: true);
        var chunk = new float[960];
        var total = 0;
        int read;
        var last = 1f;
        while ((read = voice.Read(chunk, 0, chunk.Length)) > 0)
        {
            total += read;
            Assert.True(chunk[read - 1] <= last + 1e-6);
            last = chunk[read - 1];
        }
        Assert.Equal(48 * 2 * 150, total);
        Assert.Equal(1, finished);
        Assert.True(playing.IsFinished);
    }

    [Fact]
    public void PushToTalk_CreatesExpectedKeyboardAndMouseInputs()
    {
        var keyDown = PushToTalkService.CreateInput(0x56, down: true); // V
        Assert.Equal(Interop.NativeMethods.INPUT_KEYBOARD, keyDown.type);
        Assert.Equal((ushort)0x56, keyDown.U.ki.wVk);
        Assert.Equal(0u, keyDown.U.ki.dwFlags & Interop.NativeMethods.KEYEVENTF_KEYUP);

        var keyUp = PushToTalkService.CreateInput(0x56, down: false);
        Assert.NotEqual(0u, keyUp.U.ki.dwFlags & Interop.NativeMethods.KEYEVENTF_KEYUP);

        var x1Down = PushToTalkService.CreateInput(Interop.NativeMethods.VK_XBUTTON1, down: true);
        Assert.Equal(Interop.NativeMethods.INPUT_MOUSE, x1Down.type);
        Assert.Equal(Interop.NativeMethods.MOUSEEVENTF_XDOWN, x1Down.U.mi.dwFlags);
        Assert.Equal(Interop.NativeMethods.XBUTTON1, x1Down.U.mi.mouseData);

        var x1Up = PushToTalkService.CreateInput(Interop.NativeMethods.VK_XBUTTON1, down: false);
        Assert.Equal(Interop.NativeMethods.MOUSEEVENTF_XUP, x1Up.U.mi.dwFlags);

        using var player = new AudioPlayer();
        using var ptt = new PushToTalkService(player, System.Windows.Threading.Dispatcher.CurrentDispatcher);
        ptt.Configure(enabled: true, key: 0, releaseDelayMs: 300);
        Assert.False(ptt.IsHolding);
    }

    [Theory]
    [InlineData(@"C:\sounds\sad_violin-effect.mp3", "Sad Violin Effect")]
    [InlineData(@"C:\sounds\extra.wav", "Extra")]
    [InlineData(@"C:\sounds\GTA_san_andreas.mp3", "GTA San Andreas")]
    [InlineData(@"C:\sounds\iPhone__ring--2.wav", "iPhone Ring 2")]
    [InlineData(@"C:\sounds\___---.wav", "___---")]
    public void Sound_CleanFileName_FormatsReadableTitles(string path, string expected)
    {
        Assert.Equal(expected, Sound.CleanFileName(path));
    }

    [Fact]
    public void Cache_EvictsLeastRecentlyUsedAboveBudget_AndKeepsDurations()
    {
        var dir = TempDir();
        // 0.25 s stereo 48 kHz 16-bit = 48,000 bytes each
        var a = WriteTone(dir, "a.wav", 48000, 2, 0.25);
        var b = WriteTone(dir, "b.wav", 48000, 2, 0.25);
        var c = WriteTone(dir, "c.wav", 48000, 2, 0.25);

        // Budget fits 2 clips (~100 KB), so loading a 3rd evicts the least recently used.
        var cache = new SoundCache(maxCachedBytes: 100_000);
        Assert.NotNull(cache.Get(a));
        Assert.NotNull(cache.Get(b));
        Assert.True(cache.TryGetLoaded(a, out _)); // touch 'a' so 'b' becomes LRU
        Assert.NotNull(cache.Get(c));

        Assert.Equal(2, cache.CachedCount);
        Assert.True(cache.TryGetLoaded(a, out _));
        Assert.False(cache.TryGetLoaded(b, out _));
        Assert.True(cache.TryGetLoaded(c, out _));
        Assert.True(cache.TryGetDuration(b, out var dur) && dur is not null);
    }

    [Fact]
    public void BoardViewModel_InsertRange_SyncsOnceAndRenumbers()
    {
        var board = new Board();
        var changes = 0;
        var vm = new BoardViewModel(board, () => changes++, s => new SoundItemViewModel(s, () => changes++));
        var items = new[]
        {
            new SoundItemViewModel(new Sound { Name = "S1", Path = "1.wav" }, () => changes++),
            new SoundItemViewModel(new Sound { Name = "S2", Path = "2.wav" }, () => changes++),
            new SoundItemViewModel(new Sound { Name = "S3", Path = "3.wav" }, () => changes++),
        };

        vm.InsertRange(0, items);
        Assert.Equal(1, changes); // synced in a single batch
        Assert.Equal(new[] { 1, 2, 3 }, vm.Sounds.Select(s => s.Number));
        Assert.Equal(new[] { "S1", "S2", "S3" }, board.Sounds.Select(s => s.Name));
    }

    [Fact]
    public void PlayingSound_Seek_JumpsVoicesForwardAndBackward()
    {
        var playing = new PlayingSound("id", "Test", Constant(16384, 2.0), 1f);
        var head = playing.CreateVoice("headphones");
        var mic = playing.CreateVoice("mic");
        var buffer = new float[960];

        Assert.Equal(960, head.Read(buffer, 0, buffer.Length));
        Assert.Equal(960, mic.Read(buffer, 0, buffer.Length));

        // Seek forward to 50 %
        playing.Seek(0.5);
        Assert.InRange(playing.Progress, 0.49, 0.51);
        Assert.Equal(960, head.Read(buffer, 0, buffer.Length));
        Assert.Equal(960, mic.Read(buffer, 0, buffer.Length));
        Assert.Equal(0f, buffer[0]); // 4 ms click-free seek fade-in starts at 0
        Assert.InRange(buffer[959], 0.49f, 0.51f);

        // Seek backward to 25 %
        playing.Seek(0.25);
        Assert.InRange(playing.Progress, 0.24, 0.26);
        Assert.Equal(960, head.Read(buffer, 0, buffer.Length));
        Assert.InRange(head.Progress, 0.25, 0.27);
    }

    [Fact]
    public void HotkeyService_BlocksOtherKeysWithoutStuckReleases()
    {
        using var service = new HotkeyService(System.Windows.Threading.Dispatcher.CurrentDispatcher);
        static SoundWheel.Interop.NativeMethods.KBDLLHOOKSTRUCT Key(uint vk, uint flags = 0) =>
            new() { vkCode = vk, flags = flags };

        // Blocking off: regular keys pass through.
        Assert.False(service.HandleKey(SoundWheel.Interop.NativeMethods.WM_KEYDOWN, Key(0x57))); // W
        Assert.False(service.HandleKey(SoundWheel.Interop.NativeMethods.WM_KEYUP, Key(0x57)));

        // Blocking on: new key-downs are swallowed.
        service.BlockOtherKeys = true;
        Assert.True(service.HandleKey(SoundWheel.Interop.NativeMethods.WM_KEYDOWN, Key(0x45))); // E

        // A key that was already held before blocking started still releases normally (no stuck key).
        Assert.False(service.HandleKey(SoundWheel.Interop.NativeMethods.WM_KEYUP, Key(0x57)));

        // Injected keys are never swallowed.
        Assert.False(service.HandleKey(SoundWheel.Interop.NativeMethods.WM_KEYDOWN, Key(0x46, SoundWheel.Interop.NativeMethods.LLKHF_INJECTED)));

        // Blocking ends: the matching key-up of a swallowed key is still swallowed once.
        service.BlockOtherKeys = false;
        Assert.True(service.HandleKey(SoundWheel.Interop.NativeMethods.WM_KEYUP, Key(0x45)));
        Assert.False(service.HandleKey(SoundWheel.Interop.NativeMethods.WM_KEYUP, Key(0x45)));
    }

    [Fact]
    public void MouseWheelHook_BlocksAllButtonsWhenEnabled()
    {
        using var hook = new MouseWheelHook(System.Windows.Threading.Dispatcher.CurrentDispatcher);
        static SoundWheel.Interop.NativeMethods.MSLLHOOKSTRUCT Mouse(uint mouseData = 0, uint flags = 0) =>
            new() { mouseData = mouseData, flags = flags };

        // Default mode: left/middle/X/hwheel pass through; right click is swallowed.
        Assert.False(hook.HandleMouseMessage(SoundWheel.Interop.NativeMethods.WM_LBUTTONDOWN, Mouse()));
        Assert.False(hook.HandleMouseMessage(SoundWheel.Interop.NativeMethods.WM_MBUTTONDOWN, Mouse()));
        Assert.False(hook.HandleMouseMessage(SoundWheel.Interop.NativeMethods.WM_XBUTTONDOWN, Mouse(1u << 16)));
        Assert.False(hook.HandleMouseMessage(SoundWheel.Interop.NativeMethods.WM_MOUSEHWHEEL, Mouse()));
        Assert.True(hook.HandleMouseMessage(SoundWheel.Interop.NativeMethods.WM_RBUTTONDOWN, Mouse()));
        Assert.True(hook.HandleMouseMessage(SoundWheel.Interop.NativeMethods.WM_RBUTTONUP, Mouse()));

        // BlockAllButtons enabled: all mouse buttons & horizontal wheel are swallowed.
        hook.BlockAllButtons = true;
        Assert.True(hook.HandleMouseMessage(SoundWheel.Interop.NativeMethods.WM_LBUTTONDOWN, Mouse()));
        Assert.True(hook.HandleMouseMessage(SoundWheel.Interop.NativeMethods.WM_MBUTTONDOWN, Mouse()));
        Assert.True(hook.HandleMouseMessage(SoundWheel.Interop.NativeMethods.WM_XBUTTONDOWN, Mouse(2u << 16)));
        Assert.True(hook.HandleMouseMessage(SoundWheel.Interop.NativeMethods.WM_MOUSEHWHEEL, Mouse()));

        // A button that was not swallowed on down still releases normally (X1 was never swallowed).
        Assert.False(hook.HandleMouseMessage(SoundWheel.Interop.NativeMethods.WM_XBUTTONUP, Mouse(1u << 16)));

        // Even after BlockAllButtons turns off, matching ups for swallowed buttons are swallowed once.
        hook.BlockAllButtons = false;
        Assert.True(hook.HandleMouseMessage(SoundWheel.Interop.NativeMethods.WM_LBUTTONUP, Mouse()));
        Assert.False(hook.HandleMouseMessage(SoundWheel.Interop.NativeMethods.WM_LBUTTONUP, Mouse()));
        Assert.True(hook.HandleMouseMessage(SoundWheel.Interop.NativeMethods.WM_MBUTTONUP, Mouse()));
        Assert.True(hook.HandleMouseMessage(SoundWheel.Interop.NativeMethods.WM_XBUTTONUP, Mouse(2u << 16)));
    }

    [Fact]
    public void PcmRingBuffer_WrapsAround_FillsSilenceGaps_AndWritesValidWav()
    {
        const long Tps = 1000; // 1 tick = 1 ms for deterministic test timing
        var format = WaveFormat.CreateIeeeFloatWaveFormat(8000, 1);
        var ring = new PcmRingBuffer(8000, 1, seconds: 2, ticksPerSecond: Tps);
        Assert.Equal(16000, ring.CapacitySamples);

        static byte[] FloatBlock(float value, int samples)
        {
            var bytes = new byte[samples * 4];
            for (var i = 0; i < samples; i++)
                Buffer.BlockCopy(BitConverter.GetBytes(value), 0, bytes, i * 4, 4);
            return bytes;
        }

        // Write 1.5s of +0.5, then 1.0s of -0.25 -> wraps past 2.0s capacity
        ring.WriteBytes(FloatBlock(0.5f, 12000), 12000 * 4, format, nowTicks: 1500);
        ring.WriteBytes(FloatBlock(-0.25f, 8000), 8000 * 4, format, nowTicks: 2500);

        var snap = ring.Snapshot(nowTicks: 2550);
        Assert.Equal(16000, snap.Length);
        Assert.InRange(snap[0], 16000, 16500);       // oldest remaining 1.0s of +0.5
        Assert.InRange(snap[^1], -8300, -8000);      // newest 1.0s of -0.25

        // Writing a WAV file from snapshot decodes cleanly through SoundCache
        var dir = TempDir();
        var wav = ClipRecorderService.UniqueClipPath(dir, new DateTime(2026, 12, 1, 22, 50, 0));
        ClipRecorderService.WriteWav16(wav, snap, 8000, 1);
        var decoded = SoundCache.Decode(wav);
        Assert.NotNull(decoded);
        Assert.InRange(decoded!.Duration.TotalSeconds, 1.95, 2.05);

        // If silent for the entire 2s window, snapshot returns empty.
        Assert.Empty(ring.Snapshot(nowTicks: 5000));
    }

    [Fact]
    public void AddClipToBoard_CreatesClipsBoardOnce_AndReusesAfterRename()
    {
        var dir = TempDir();
        var store = new SettingsStore(dir);
        store.Load();
        using var hotkeys = new HotkeyService(System.Windows.Threading.Dispatcher.CurrentDispatcher);
        using var board = new Soundboard(store);
        using var vm = new MainViewModel(store, board, hotkeys);

        var clip1 = WriteTone(dir, "clip1.wav", 48000, 2, 0.2);
        var clip2 = WriteTone(dir, "clip2.wav", 48000, 2, 0.2);

        var clipsBoard = vm.AddClipToBoard(clip1);
        Assert.Equal("Klipler", clipsBoard.Name);
        Assert.Equal(2, vm.Boards.Count);
        Assert.Single(clipsBoard.Sounds);
        Assert.Equal(clipsBoard.Model.Id, store.Current.ClipBoardId);

        // Even if the user renames the clips board, subsequent clips still go there (at index 0).
        clipsBoard.Name = "Komik Anlar";
        var sameBoard = vm.AddClipToBoard(clip2);
        Assert.Same(clipsBoard, sameBoard);
        Assert.Equal(2, clipsBoard.Sounds.Count);
        Assert.Equal(clip2, clipsBoard.Sounds[0].Path);
        Assert.Equal(clip1, clipsBoard.Sounds[1].Path);
    }
    [Fact]
    public void SoundImporter_CopiesIntoDataFolder_AndSurvivesOriginalDeletion()
    {
        var data = TempDir();
        var downloads = TempDir();
        var original = WriteTone(downloads, "horn.wav", 44100, 1, 0.2);

        var stored = SoundImporter.Import(original, data);
        Assert.Equal(Path.Combine(data, SoundImporter.FolderName, "horn.wav"), stored);
        Assert.Equal(File.ReadAllBytes(original), File.ReadAllBytes(stored));

        // same file again: reuse the copy
        Assert.Equal(stored, SoundImporter.Import(original, data));

        // different file with the same name: new copy, no overwrite
        File.Delete(original);
        var other = WriteTone(downloads, "horn.wav", 44100, 1, 0.5);
        var stored2 = SoundImporter.Import(other, data);
        Assert.Equal(Path.Combine(data, SoundImporter.FolderName, "horn (2).wav"), stored2);
        Assert.True(File.Exists(stored));

        // files already in the data folder stay where they are
        Assert.Equal(stored, SoundImporter.Import(stored, data));
    }
    [Fact]
    public void SoundImporter_ImportAll_MovesOldSoundsIntoDataFolder()
    {
        var data = TempDir();
        var downloads = TempDir();
        var original = WriteTone(downloads, "old.wav", 44100, 1, 0.2);
        var missing = Path.Combine(downloads, "gone.wav");
        var settings = new AppSettings();
        settings.Boards.Add(new Board { Sounds = { new Sound { Path = original }, new Sound { Path = missing } } });
        settings.Boards.Add(new Board { Sounds = { new Sound { Path = original } } });
        settings.Normalize();

        Assert.Equal(2, SoundImporter.ImportAll(settings, data));
        var expected = Path.Combine(data, SoundImporter.FolderName, "old.wav");
        var paths = settings.Boards.SelectMany(b => b.Sounds).Select(s => s.Path).ToList();
        Assert.Equal(2, paths.Count(p => p == expected));
        Assert.Contains(missing, paths);
        Assert.Single(Directory.GetFiles(Path.Combine(data, SoundImporter.FolderName)));

        File.Delete(original);
        Assert.True(File.Exists(expected));
        Assert.Equal(0, SoundImporter.ImportAll(settings, data)); // second start: nothing to do

        // a path that was written back to the deleted original is pointed at the copy again
        settings.Boards[0].Sounds[0].Path = original;
        Assert.Equal(1, SoundImporter.ImportAll(settings, data));
        Assert.Equal(expected, settings.Boards[0].Sounds[0].Path);
        Assert.Equal(missing, settings.Boards[0].Sounds[1].Path);
    }
    [Fact]
    public void WheelBoards_OnlyShownLists_AndOldSettingsShowAll()
    {
        var a = new Board { Name = "A" };
        var b = new Board { Name = "B", ShowOnWheel = false };
        var c = new Board { Name = "C" };
        Assert.Equal(new[] { "A", "C" }, Board.WheelBoards(new[] { a, b, c }).Select(x => x.Name));

        // nothing marked: the wheel still has something to show
        a.ShowOnWheel = c.ShowOnWheel = false;
        Assert.Equal(3, Board.WheelBoards(new[] { a, b, c }).Count);

        // settings written before this option: every list shows on the wheel
        var dir = TempDir();
        File.WriteAllText(Path.Combine(dir, "settings.json"), "{\"Boards\":[{\"Name\":\"Eski\"}]}");
        var loaded = new SettingsStore(dir).Load();
        Assert.True(loaded.Boards.Single(x => x.Name == "Eski").ShowOnWheel);

        // and the choice is saved
        loaded.Boards[0].ShowOnWheel = false;
        var store = new SettingsStore(dir);
        store.Load().Boards[0].ShowOnWheel = false;
        store.SaveNow();
        Assert.False(new SettingsStore(dir).Load().Boards[0].ShowOnWheel);
    }
    [Theory]
    [InlineData("among-us-role-reveal-sound.mp3", "📮")]
    [InlineData("defuse-spike-valorant.mp3", "🎯")]
    [InlineData("discord-nofications.mp3", "💬")]
    [InlineData("fbi-open-up-sfx.mp3", "🚨")]
    [InlineData("duck-toy-sound.mp3", "🦆")]
    [InlineData("emotional-damage-meme.mp3", "💥")]
    [InlineData("bad-to-the-bone-meme.mp3", "😎")]
    [InlineData("x-files-theme-song-copy_dLYAyUk.mp3", "👽")]
    [InlineData("galaxy-meme.mp3", "🌌")]
    [InlineData("nuagghhhh-scream_H3TDo14.mp3", "😱")]
    [InlineData("Kedi Miyavlıyor", "🐱")]
    [InlineData("KAHKAHA_atan_adam", "🤣")]
    [InlineData("PolisSireni.wav", "🚨")]
    [InlineData(@"C:\Users\x\Downloads\airhorn.wav", "📯")]
    [InlineData("vıne boom", "🗿")]
    public void EmojiGuesser_PicksFromName(string name, string expected) =>
        Assert.Equal(expected, EmojiGuesser.Guess(name));

    [Theory]
    [InlineData("savurdu.mp3")]
    [InlineData("Klip 12:30:01")]
    [InlineData("")]
    [InlineData(null)]
    public void EmojiGuesser_NoMatch_ReturnsNull(string? name) =>
        Assert.Null(EmojiGuesser.Guess(name));

    [Fact]
    public void AutoEmoji_OnAddAndFill()
    {
        var dir = TempDir();
        var store = new SettingsStore(dir);
        store.Load();
        using var hotkeys = new HotkeyService(System.Windows.Threading.Dispatcher.CurrentDispatcher);
        using var soundboard = new Soundboard(store);
        using var vm = new MainViewModel(store, soundboard, hotkeys);
        var cat = WriteTone(dir, "cat-meow.wav", 44100, 1, 0.1);
        var plain = WriteTone(dir, "xyzzy.wav", 44100, 1, 0.1);
        Assert.Equal(2, vm.AddFiles(new[] { cat, plain }));
        Assert.Equal("🐱", vm.SelectedBoard.Sounds[0].Icon);
        Assert.Null(vm.SelectedBoard.Sounds[1].Icon);

        vm.AutoEmoji = false;
        var duck = WriteTone(dir, "duck.wav", 44100, 1, 0.1);
        vm.AddFiles(new[] { duck });
        Assert.Null(vm.SelectedBoard.Sounds[2].Icon);

        vm.SelectedBoard.Sounds[0].Icon = "🎉"; // own choice stays
        vm.AutoFillEmojisCommand.Execute(vm.SelectedBoard);
        Assert.Equal("🎉", vm.SelectedBoard.Sounds[0].Icon);
        Assert.Null(vm.SelectedBoard.Sounds[1].Icon);
        Assert.Equal("🦆", vm.SelectedBoard.Sounds[2].Icon);
    }
}
