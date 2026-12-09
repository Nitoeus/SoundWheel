using System.IO;
using System.IO.MemoryMappedFiles;
using System.Windows.Threading;
using SoundWheel.Models;
using SoundWheel.Services;
using SoundWheel.Services.Audio;
using SoundWheel.Services.Mic;
using SoundWheel.ViewModels;

namespace SoundWheel.Tests;

public sealed class FeatureTests
{
    [Fact]
    public void SoundNormalizer_ScalesLoudClipsDownAndKeepsQuietAtMax()
    {
        // Full-scale sine (~ -3 dBFS RMS) should be scaled well below 100%
        var loudSamples = new short[48000 * 2]; // 1s stereo
        for (var i = 0; i < 48000; i++)
        {
            var s = (short)(Math.Sin(2 * Math.PI * 440 * i / 48000.0) * 30000);
            loudSamples[i * 2] = s;
            loudSamples[i * 2 + 1] = s;
        }
        var loudVol = SoundNormalizer.SuggestVolume(new CachedSound(loudSamples));
        Assert.InRange(loudVol, 15, 40);

        // Very quiet sine (~ -30 dBFS) should clamp at MaxVolume (100%)
        var quietSamples = new short[48000 * 2];
        for (var i = 0; i < 48000; i++)
        {
            var s = (short)(Math.Sin(2 * Math.PI * 440 * i / 48000.0) * 1000);
            quietSamples[i * 2] = s;
            quietSamples[i * 2 + 1] = s;
        }
        var quietVol = SoundNormalizer.SuggestVolume(new CachedSound(quietSamples));
        Assert.Equal(Sound.MaxVolume, quietVol);

        // Pure silence returns MaxVolume safely
        var silentVol = SoundNormalizer.SuggestVolume(new CachedSound(new short[48000 * 2]));
        Assert.Equal(Sound.MaxVolume, silentVol);
    }

    [Fact]
    public void SoundVariants_NormalizeAndAvoidImmediateRepeat()
    {
        var sound = new Sound
        {
            Path = @"C:\a.wav",
            Variants = new List<string> { @"C:\a.wav", " ", @"C:\b.wav", @"C:\B.WAV", @"C:\c.wav" },
        };
        sound.Normalize();
        Assert.True(sound.HasVariants);
        Assert.Equal(2, sound.Variants!.Count);

        var dir = CoreTests.TempDir();
        using var board = new Soundboard(new SettingsStore(dir));
        var prev = board.PickPlaybackPath(sound);
        for (var i = 0; i < 20; i++)
        {
            var next = board.PickPlaybackPath(sound);
            Assert.NotEqual(prev, next, StringComparer.OrdinalIgnoreCase);
            prev = next;
        }
    }

    [Fact]
    public void ClipRecorder_TrimSilenceStripsOuterSilenceAndPreservesMargin()
    {
        const int rate = 48000;
        const int ch = 2;
        // 3 seconds total: 1s silence + 1s loud tone + 1s silence
        var samples = new short[rate * ch * 3];
        for (var f = rate; f < rate * 2; f++)
        {
            var v = (short)(Math.Sin(2 * Math.PI * 440 * f / rate) * 16000);
            samples[f * ch] = v;
            samples[f * ch + 1] = v;
        }

        var trimmed = ClipRecorderService.TrimSilence(samples, rate, ch, thresholdDb: -42f, padMs: 100);
        // Should be roughly 1.2s (1s tone + 0.1s pad on each side)
        var trimmedSeconds = trimmed.Length / (double)(rate * ch);
        Assert.InRange(trimmedSeconds, 1.15, 1.25);

        // All-silent clip is returned unchanged
        var allSilent = new short[rate * ch];
        var untouched = ClipRecorderService.TrimSilence(allSilent, rate, ch);
        Assert.Equal(allSilent.Length, untouched.Length);
    }

    [Fact]
    public void ClipRecorder_StorageInfoAndCleanupUnused()
    {
        var dir = CoreTests.TempDir();
        var keep = CoreTests.WriteTone(dir, "keep.wav", 48000, 2, 0.2);
        var unused = CoreTests.WriteTone(dir, "unused.wav", 48000, 2, 0.2);

        var (count, bytes) = ClipRecorderService.GetStorageInfo(dir);
        Assert.Equal(2, count);
        Assert.True(bytes > 0);

        var referenced = new HashSet<string>(StringComparer.OrdinalIgnoreCase) { keep };
        var (deleted, freed) = ClipRecorderService.CleanupUnusedClips(dir, referenced);
        Assert.Equal(1, deleted);
        Assert.True(freed > 0);
        Assert.True(File.Exists(keep));
        Assert.False(File.Exists(unused));
    }

    [Fact]
    public void WheelViewModel_PaginatesBoardsWithMoreThan12Sounds()
    {
        var board = new Board { Name = "Memeler", Icon = "😂" };
        for (var i = 1; i <= 25; i++)
            board.Sounds.Add(new Sound { Name = $"Ses {i}", Path = $@"C:\s{i}.wav" });

        var pages = WheelViewModel.BuildPages(new[] { board });
        Assert.Equal(3, pages.Count);
        Assert.Equal((0, 3), (pages[0].SubPage, pages[0].SubPageCount));
        Assert.Equal((1, 3), (pages[1].SubPage, pages[1].SubPageCount));
        Assert.Equal((2, 3), (pages[2].SubPage, pages[2].SubPageCount));

        var vm = new WheelViewModel();
        vm.ShowBoard(pages[1].Board, 1, pages.Count, pages[1].SubPage, pages[1].SubPageCount);
        Assert.Equal("Memeler (2/3)", vm.PageText);
        Assert.Equal("Ses 13", vm.Sounds[0]!.Name);
        Assert.Equal("Ses 24", vm.Sounds[11]!.Name);

        vm.ShowBoard(pages[2].Board, 2, pages.Count, pages[2].SubPage, pages[2].SubPageCount);
        Assert.Equal("Memeler (3/3)", vm.PageText);
        Assert.Equal("Ses 25", vm.Sounds[0]!.Name);
        Assert.Null(vm.Sounds[1]); // padded to min 4 slices
    }

    [Fact]
    public void PushToTalk_ResolvesPerProcessProfileAndFallsBackToDefault()
    {
        using var player = new AudioPlayer();
        using var ptt = new PushToTalkService(player, Dispatcher.CurrentDispatcher);
        var profiles = new[]
        {
            new PttProfile { ProcessName = "VALORANT-Win64-Shipping.exe", Key = 0x56 }, // V
            new PttProfile { ProcessName = "cs2", Key = 0x4B },                         // K
        };
        ptt.Configure(enabled: true, key: 0x05, releaseDelayMs: 200, profiles: profiles);

        ptt.ForegroundProcessProvider = () => "cs2";
        Assert.Equal(0x4B, ptt.ResolveKeyForCurrentWindow());

        ptt.ForegroundProcessProvider = () => "valorant-win64-shipping";
        Assert.Equal(0x56, ptt.ResolveKeyForCurrentWindow());

        ptt.ForegroundProcessProvider = () => "Discord";
        Assert.Equal(0x05, ptt.ResolveKeyForCurrentWindow());
    }

    [Fact]
    public void BoardPackService_ExportImportRoundTripAndRelinkFolder()
    {
        var srcDir = CoreTests.TempDir();
        var wav1 = CoreTests.WriteTone(srcDir, "horn.wav", 48000, 2, 0.25);
        var wav2 = CoreTests.WriteTone(srcDir, "horn_alt.wav", 48000, 2, 0.25);

        var board = new Board { Name = "Oyun Sesleri", Icon = "🎮", ShowOnWheel = true };
        board.Sounds.Add(new Sound
        {
            Name = "Korna",
            Icon = "📯",
            Path = wav1,
            Volume = 75,
            TrimStartMs = 10,
            TrimEndMs = 200,
            Loop = true,
            Variants = new List<string> { wav2 },
        });
        board.Sounds.Add(new Sound { Name = "Eksik", Path = Path.Combine(srcDir, "does_not_exist.wav") });

        var packPath = Path.Combine(CoreTests.TempDir(), "oyun.swpack");
        var export = BoardPackService.ExportBoard(board, packPath);
        Assert.Equal(1, export.ExportedCount);
        Assert.Equal(1, export.SkippedMissingCount);
        Assert.True(File.Exists(packPath));

        var extractRoot = CoreTests.TempDir();
        var imported = BoardPackService.ImportBoard(packPath, extractRoot);
        Assert.Equal("Oyun Sesleri", imported.Name);
        Assert.Equal("🎮", imported.Icon);
        Assert.Single(imported.Sounds);
        Assert.Equal("Korna", imported.Sounds[0].Name);
        Assert.Equal(75, imported.Sounds[0].Volume);
        Assert.Equal(10, imported.Sounds[0].TrimStartMs);
        Assert.Equal(200, imported.Sounds[0].TrimEndMs);
        Assert.True(imported.Sounds[0].Loop);
        Assert.True(File.Exists(imported.Sounds[0].Path));
        Assert.True(imported.Sounds[0].HasVariants);
        Assert.True(File.Exists(imported.Sounds[0].Variants![0]));

        // Relink missing sounds in a moved folder
        var movedDir = CoreTests.TempDir();
        var movedSub = Path.Combine(movedDir, "sub");
        Directory.CreateDirectory(movedSub);
        var movedFile = CoreTests.WriteTone(movedSub, "missing_clip.wav", 48000, 2, 0.1);

        var brokenBoard = new Board();
        brokenBoard.Sounds.Add(new Sound { Name = "Klip", Path = @"C:\OldDrive\missing_clip.wav" });
        var relinked = BoardPackService.RelinkMissingInFolder(brokenBoard, movedDir);
        Assert.Single(relinked);
        Assert.Equal(movedFile, brokenBoard.Sounds[0].Path);
    }

    [Fact]
    public void UpdateCheckService_ComparesSemanticVersions()
    {
        Assert.True(UpdateCheckService.CompareVersions("1.0.0", "v1.1.0") < 0);
        Assert.True(UpdateCheckService.CompareVersions("1.2.0", "v1.2.0") == 0);
        Assert.True(UpdateCheckService.CompareVersions("2.0.0", "v1.9.9") > 0);
        Assert.True(UpdateCheckService.CompareVersions("1.2.0", "v1.2.1-beta") < 0);
    }

    [Fact]
    public void UpdateCheckService_SelectsMatchingAssetForSetupAndPortable()
    {
        var assets = new[]
        {
            new UpdateAsset("SoundWheel-Portable-1.1.0.zip", "https://example.com/portable.zip", 100, IsInstaller: false),
            new UpdateAsset("SoundWheel-Setup-1.1.0.exe", "https://example.com/setup.exe", 200, IsInstaller: true),
        };

        var forInstalled = UpdateCheckService.SelectBestAsset(assets, isInstalled: true);
        var forPortable = UpdateCheckService.SelectBestAsset(assets, isInstalled: false);

        Assert.Equal("SoundWheel-Setup-1.1.0.exe", forInstalled?.Name);
        Assert.Equal("SoundWheel-Portable-1.1.0.zip", forPortable?.Name);
    }

    [Fact]
    public void UpdateCheckService_DetectsInstalledVsPortableDirectory()
    {
        var tempDir = Path.Combine(Path.GetTempPath(), "sw-test-" + Guid.NewGuid().ToString("N"));
        Directory.CreateDirectory(tempDir);
        try
        {
            Assert.False(UpdateCheckService.IsInstalledBuild(tempDir));
            File.WriteAllText(Path.Combine(tempDir, "unins000.exe"), string.Empty);
            Assert.True(UpdateCheckService.IsInstalledBuild(tempDir));
        }
        finally
        {
            Directory.Delete(tempDir, recursive: true);
        }
    }

    [Fact]
    public void MicFeed_ReadMicPeakReadsFreshApoPeakAndIgnoresStale()
    {
        var mapName = @"Local\SoundWheelTestPeak_" + Guid.NewGuid().ToString("N");
        using var mmf = MemoryMappedFile.CreateNew(mapName, MixProtocol.MappingBytes);
        using var view = mmf.CreateViewAccessor(0, MixProtocol.MappingBytes);
        view.Write(MixProtocol.OffMagic, MixProtocol.Magic);
        view.Write(MixProtocol.OffVersion, MixProtocol.Version);
        view.Write(MixProtocol.OffSampleRate, (uint)MixProtocol.SampleRate);
        view.Write(MixProtocol.OffChannels, (uint)MixProtocol.Channels);
        view.Write(MixProtocol.OffCapacityFrames, (uint)MixProtocol.CapacityFrames);
        view.Write(MixProtocol.OffApoHeartbeat, Environment.TickCount64);
        view.Write(MixProtocol.OffApoMicPeak, 0.65f);

        using var feed = new MicFeed(mapName);
        Assert.Equal(0.65f, feed.ReadMicPeak(), precision: 2);

        // Stale heartbeat -> 0
        view.Write(MixProtocol.OffApoHeartbeat, Environment.TickCount64 - 5000);
        Assert.Equal(0f, feed.ReadMicPeak());
    }

    [Fact]
    public void PlayingSound_SpeedChangesDurationAndResamplesCleanly()
    {
        // 1 second of stereo 48 kHz tone (48000 stereo frames = 96000 samples)
        var samples = new short[48000 * 2];
        for (var f = 0; f < 48000; f++)
        {
            var s = (short)(Math.Sin(2 * Math.PI * 440 * f / 48000.0) * 16000);
            samples[f * 2] = s;
            samples[f * 2 + 1] = s;
        }
        var cached = new CachedSound(samples);

        var fast = new PlayingSound("s1", "Fast", cached, 1f, speed: 2.0f);
        Assert.InRange(fast.Duration.TotalSeconds, 0.49, 0.51);
        var voice = fast.CreateVoice(new object());
        var buf = new float[4096];
        var totalSamples = 0;
        int read;
        while ((read = voice.Read(buf, 0, buf.Length)) > 0)
            totalSamples += read;
        // 2x speed reads ~half the output samples (48000 samples = 24000 stereo frames)
        Assert.InRange(totalSamples, 47900, 48100);
        Assert.True(fast.IsFinished);

        var slow = new PlayingSound("s2", "Slow", cached, 1f, speed: 0.5f);
        Assert.InRange(slow.Duration.TotalSeconds, 1.99, 2.01);
    }

    [Fact]
    public void HoldToPlay_StopHeldCancelsUnloadedSoundAndStopsPlayingSound()
    {
        var dir = CoreTests.TempDir();
        var wav = CoreTests.WriteTone(dir, "hold.wav", 48000, 2, 1.0);
        var store = new SettingsStore(dir);
        store.Load();
        var sound = new Sound { Name = "Korna", Path = wav, HoldToPlay = true };
        using var board = new Soundboard(store);

        // Pre-cache so PlayHeld starts synchronously
        var cached = board.Cache.Get(wav);
        Assert.NotNull(cached);

        board.PlayHeld(sound);

        // Headless CI VMs (e.g. GitHub windows-latest) have no active audio output devices.
        var hasAudioOutput = false;
        try
        {
            using var enumerator = new NAudio.CoreAudioApi.MMDeviceEnumerator();
            hasAudioOutput = enumerator.EnumerateAudioEndPoints(
                NAudio.CoreAudioApi.DataFlow.Render,
                NAudio.CoreAudioApi.DeviceState.Active).Count > 0;
        }
        catch { /* ignore on headless hosts */ }

        if (hasAudioOutput)
            Assert.True(board.Player.IsPlaying(sound.Id));

        board.StopHeld(sound);
        Assert.False(board.Player.IsPlaying(sound.Id));
    }

    [Fact]
    public void LocalizationManager_ResolvesSystemTurkishAndEnglish()
    {
        var tr = new System.Globalization.CultureInfo("tr-TR");
        var en = new System.Globalization.CultureInfo("en-US");
        var de = new System.Globalization.CultureInfo("de-DE");

        Assert.Equal("system", LocalizationManager.Normalize(null));
        Assert.Equal("tr", LocalizationManager.Normalize("TR"));
        Assert.Equal("en", LocalizationManager.Normalize("en"));

        Assert.False(LocalizationManager.ResolveIsEnglish(LocalizationManager.System, tr));
        Assert.True(LocalizationManager.ResolveIsEnglish(LocalizationManager.System, en));
        Assert.True(LocalizationManager.ResolveIsEnglish(LocalizationManager.System, de));
        Assert.False(LocalizationManager.ResolveIsEnglish(LocalizationManager.Turkish, en));
        Assert.True(LocalizationManager.ResolveIsEnglish(LocalizationManager.English, tr));
    }

    [Fact]
    public void HotkeyService_PreHeldKeyAutoRepeatDoesNotSwallowKeyUp()
    {
        using var hotkeys = new HotkeyService(Dispatcher.CurrentDispatcher);
        var w = new Interop.NativeMethods.KBDLLHOOKSTRUCT { vkCode = 0x57, time = 100 }; // W

        // W pressed BEFORE wheel opens -> passes through to game
        Assert.False(hotkeys.HandleKey(Interop.NativeMethods.WM_KEYDOWN, w));

        // Wheel opens with BlockOtherKeys = true
        hotkeys.BlockOtherKeys = true;

        // Auto-repeat WM_KEYDOWN(W) while wheel is open -> swallowed, but must NOT mark W as swallowed
        w.time = 150;
        Assert.True(hotkeys.HandleKey(Interop.NativeMethods.WM_KEYDOWN, w));

        // Releasing W MUST pass through so W never gets stuck in the game
        w.time = 200;
        Assert.False(hotkeys.HandleKey(Interop.NativeMethods.WM_KEYUP, w));

        // A NEW key (E = 0x45) pressed AFTER wheel opens -> both down and up are swallowed
        var e = new Interop.NativeMethods.KBDLLHOOKSTRUCT { vkCode = 0x45, time = 220 };
        Assert.True(hotkeys.HandleKey(Interop.NativeMethods.WM_KEYDOWN, e));
        Assert.True(hotkeys.HandleKey(Interop.NativeMethods.WM_KEYUP, e));
    }

    [Fact]
    public void MouseWheelHook_BlocksMouseMoveOnlyWhenBlockAllButtonsIsEnabled()
    {
        using var hook = new MouseWheelHook(Dispatcher.CurrentDispatcher);
        var move = new Interop.NativeMethods.MSLLHOOKSTRUCT { pt = new Interop.NativeMethods.POINT { X = 120, Y = 80 } };

        hook.BlockAllButtons = false;
        Assert.False(hook.HandleMouseMessage(Interop.NativeMethods.WM_MOUSEMOVE, move));

        hook.BlockAllButtons = true;
        Assert.True(hook.HandleMouseMessage(Interop.NativeMethods.WM_MOUSEMOVE, move));
    }

    [Fact]
    public void EmojiCatalog_SearchMatchesTurkishEnglishCategoryAndPastedEmoji()
    {
        var cat = EmojiCatalog.Search("kedi");
        Assert.NotEmpty(cat);
        Assert.Contains("🐱", cat[0].Emojis);

        var fire = EmojiCatalog.Search("fire");
        Assert.NotEmpty(fire);
        Assert.Contains("🔥", fire[0].Emojis);

        var animals = EmojiCatalog.Search("hayvan");
        Assert.Contains(animals, g => g.Name.Contains("Hayvan", StringComparison.OrdinalIgnoreCase));

        var pasted = EmojiCatalog.Search("🦊");
        Assert.NotEmpty(pasted);
        Assert.Equal("🦊", pasted[0].Emojis[0]);
    }
}
