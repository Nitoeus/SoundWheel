using System.Collections.ObjectModel;
using System.Windows;
using System.Windows.Threading;
using CommunityToolkit.Mvvm.ComponentModel;
using CommunityToolkit.Mvvm.Input;
using NAudio.CoreAudioApi;
using SoundWheel.Models;
using SoundWheel.Services;
using SoundWheel.Services.Audio;
using SoundWheel.Services.Mic;

namespace SoundWheel.ViewModels;

/// <summary>How the microphone line in the UI looks.</summary>
public enum MicStatusKind
{
    Off,
    Info,
    Ok,
    Warning,
}

/// <summary>Sending sounds into the microphone (the microphone module).</summary>
public sealed partial class MainViewModel
{
    private DispatcherTimer? _micStatusTimer;
    private int _micsGen;

    /// <summary>Sounds also go into the microphone.</summary>
    public bool SendToMic
    {
        get => Settings.SendToMic;
        set
        {
            if (value == Settings.SendToMic)
                return;
            Settings.SendToMic = value;
            OnPropertyChanged();
            RefreshMicStatus();
            Save();
            ShowNotice(!value ? "Sesler yalnızca kulaklıkta"
                : MicInstalled ? "Sesler mikrofona da gidiyor"
                : "Mikrofon modülü kurulu değil: Ayarlar → Mikrofon'dan kur");
        }
    }

    /// <summary>Level of the sounds in the microphone, percent 0..100.</summary>
    public int MicVolume
    {
        get => Settings.MicVolume;
        set
        {
            value = Math.Clamp(value, 0, 100);
            if (value == Settings.MicVolume)
                return;
            Settings.MicVolume = value;
            if (_board.Mic is not null)
                _board.Mic.Volume = value / 100f;
            OnPropertyChanged();
            OnPropertyChanged(nameof(MicVolumeText));
            Save();
        }
    }

    public string MicVolumeText => $"{Settings.MicVolume}%";

    /// <summary>True: mutes the user's own voice while a soundboard clip is playing into the microphone.</summary>
    public bool MuteMicWhilePlaying
    {
        get => Settings.MuteMicWhilePlaying;
        set
        {
            if (value == Settings.MuteMicWhilePlaying)
                return;
            Settings.MuteMicWhilePlaying = value;
            _board.ApplyVoiceCleanup();
            OnPropertyChanged();
            Save();
            ShowNotice(value
                ? "Ses çalarken mikrofonun geçici olarak susturulacak"
                : "Ses çalarken mikrofonun açık kalacak");
        }
    }

    /// <summary>Live microphone input peak (0..1) while Settings → Microphone is open.</summary>
    [ObservableProperty] private double _micInputLevel;

    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(MicPreviewButtonText))]
    private bool _isMicPreviewing;

    public string MicPreviewButtonText => IsMicPreviewing
        ? LocalizationManager.T("Testi durdur", "Stop test")
        : LocalizationManager.T("Mikrofonu test et", "Test mic");

    [RelayCommand]
    private void ToggleMicPreview()
    {
        if (_micPreview is null)
            return;
        if (_micPreview.IsRunning)
        {
            _micPreview.Stop();
            IsMicPreviewing = false;
            return;
        }
        var ok = _micPreview.Start(SelectedMicrophone?.Id, Settings.OutputDeviceId);
        IsMicPreviewing = ok;
        if (!ok)
            ShowNotice("Mikrofon testi başlatılamadı");
    }

    private void OnMicPreviewStateChanged(bool running) =>
        _dispatcher.BeginInvoke(() => IsMicPreviewing = running);

    private DispatcherTimer? _micMeterTimer;
    private bool _micModuleLoaded;

    // ---- Voice cleanup (noise suppression + voice gate, done by the module) -------------

    /// <summary>The module cleans the voice; the sounds are mixed in after it, unfiltered.</summary>
    public bool NoiseSuppression
    {
        get => Settings.NoiseSuppression;
        set
        {
            if (value == Settings.NoiseSuppression)
                return;
            Settings.NoiseSuppression = value;
            OnPropertyChanged();
            _board.ApplyVoiceCleanup();
            RefreshMicStatus();
            Save();
            ShowNotice(!value ? "Gürültü engelleme kapatıldı"
                : MicInstalled ? "Gürültü engelleme açık · Discord'un kendi gürültü engellemesini kapat"
                : "Gürültü engelleme için önce mikrofon modülünü kur");
        }
    }

    /// <summary>Noise suppression strength, percent 0..100.</summary>
    public int NoiseStrength
    {
        get => Settings.NoiseStrength;
        set
        {
            value = Math.Clamp(value, 0, 100);
            if (value == Settings.NoiseStrength)
                return;
            Settings.NoiseStrength = value;
            _board.ApplyVoiceCleanup();
            OnPropertyChanged();
            OnPropertyChanged(nameof(NoiseStrengthText));
            Save();
        }
    }

    public string NoiseStrengthText => $"{Settings.NoiseStrength}%";

    /// <summary>The microphone is pulled down while you are not talking.</summary>
    public bool VoiceGate
    {
        get => Settings.VoiceGate;
        set
        {
            if (value == Settings.VoiceGate)
                return;
            Settings.VoiceGate = value;
            _board.ApplyVoiceCleanup();
            OnPropertyChanged();
            Save();
        }
    }

    /// <summary>Gate threshold, percent 5..95 (higher: closes more readily).</summary>
    public int GateThreshold
    {
        get => Settings.GateThreshold;
        set
        {
            value = Math.Clamp(value, 5, 95);
            if (value == Settings.GateThreshold)
                return;
            Settings.GateThreshold = value;
            _board.ApplyVoiceCleanup();
            OnPropertyChanged();
            OnPropertyChanged(nameof(GateThresholdText));
            Save();
        }
    }

    public string GateThresholdText => $"{Settings.GateThreshold}%";

    [ObservableProperty] private string _noiseStatusText = string.Empty;
    [ObservableProperty] private MicStatusKind _noiseStatusKind;

    // ---- Push-to-talk (Auto-PTT) -------------------------------------------------------

    private const string PttKeyCaptureId = "ptt";

    public bool PttEnabled
    {
        get => Settings.PttEnabled;
        set
        {
            if (value == Settings.PttEnabled)
                return;
            Settings.PttEnabled = value;
            OnPropertyChanged();
            ApplyPtt();
            Save();
            ShowNotice(value
                ? (Settings.PttKey > 0
                    ? $"Otomatik Bas-Konuş açık ({HotkeyBinding.KeyName(Settings.PttKey)})"
                    : "Otomatik Bas-Konuş açık · kullanmak için tuş ata")
                : "Otomatik Bas-Konuş kapatıldı");
        }
    }

    public int PttReleaseDelayMs
    {
        get => Settings.PttReleaseDelayMs;
        set
        {
            value = Math.Clamp(value, 0, 3000);
            if (value == Settings.PttReleaseDelayMs)
                return;
            Settings.PttReleaseDelayMs = value;
            OnPropertyChanged();
            OnPropertyChanged(nameof(PttReleaseDelayText));
            ApplyPtt();
            Save();
        }
    }

    public string PttReleaseDelayText => $"{Settings.PttReleaseDelayMs} ms";

    public bool IsCapturingPtt => _capturing == PttKeyCaptureId;

    public string PttKeyText => IsCapturingPtt
        ? LocalizationManager.T("Tuşa bas…", "Press key…")
        : Settings.PttKey > 0 ? HotkeyBinding.KeyName(Settings.PttKey) : LocalizationManager.T("Yok", "None");

    private void ApplyPtt() => _ptt?.Configure(Settings.PttEnabled, Settings.PttKey, Settings.PttReleaseDelayMs, Settings.PttProfiles);

    /// <summary>Per-game / per-app push-to-talk key overrides.</summary>
    public ObservableCollection<PttProfile> PttProfiles { get; } = new();

    [ObservableProperty] private string _newPttProcessName = string.Empty;

    private int _newPttProfileKey;
    private const string PttProfileKeyCaptureId = "ptt-profile";

    public bool IsCapturingPttProfileKey => _capturing == PttProfileKeyCaptureId;

    public string NewPttProfileKeyText => IsCapturingPttProfileKey
        ? "Tuşa bas…"
        : _newPttProfileKey > 0 ? HotkeyBinding.KeyName(_newPttProfileKey) : "Tuş seç";

    [RelayCommand]
    private void CapturePttProfileKey() => BeginCapture(PttProfileKeyCaptureId, binding =>
    {
        if (binding is null)
            return;
        _newPttProfileKey = binding.VirtualKey;
        OnPropertyChanged(nameof(NewPttProfileKeyText));
    }, singleKey: true);

    [RelayCommand]
    private void AddPttProfile()
    {
        var proc = PttProfile.NormalizeProcessName(NewPttProcessName);
        if (proc.Length == 0 || _newPttProfileKey <= 0)
        {
            ShowNotice("Uygulama adı (ör. cs2, VALORANT) ve tuş gir");
            return;
        }

        var existing = Settings.PttProfiles.FirstOrDefault(p =>
            string.Equals(p.ProcessName, proc, StringComparison.OrdinalIgnoreCase));
        if (existing is not null)
        {
            Settings.PttProfiles.Remove(existing);
            PttProfiles.Remove(existing);
        }

        var profile = new PttProfile { ProcessName = proc, Key = _newPttProfileKey };
        Settings.PttProfiles.Add(profile);
        PttProfiles.Add(profile);
        NewPttProcessName = string.Empty;
        _newPttProfileKey = 0;
        OnPropertyChanged(nameof(NewPttProfileKeyText));
        ApplyPtt();
        Save();
        ShowNotice($"Bas-Konuş profili eklendi: {profile.ProcessName} → {HotkeyBinding.KeyName(profile.Key)}");
    }

    [RelayCommand]
    private void RemovePttProfile(PttProfile? profile)
    {
        if (profile is null)
            return;
        Settings.PttProfiles.Remove(profile);
        PttProfiles.Remove(profile);
        ApplyPtt();
        Save();
        ShowNotice($"Profil kaldırıldı: {profile.ProcessName}");
    }

    [RelayCommand]
    private void CapturePttKey() => BeginCapture(PttKeyCaptureId, binding =>
    {
        if (binding is null)
            return;
        Settings.PttKey = binding.VirtualKey;
        ApplyPtt();
        ShowNotice(HasHotkeyConflict(Settings.PttKey)
            ? $"Bas-Konuş tuşu: {HotkeyBinding.KeyName(Settings.PttKey)} (not: başka bir kısayolla aynı)"
            : $"Bas-Konuş tuşu: {HotkeyBinding.KeyName(Settings.PttKey)}");
    }, singleKey: true);

    [RelayCommand]
    private void ClearPttKey()
    {
        if (Settings.PttKey == 0)
            return;
        Settings.PttKey = 0;
        ApplyPtt();
        OnPropertyChanged(nameof(PttKeyText));
        Save();
        ShowNotice("Bas-Konuş tuşu kaldırıldı");
    }

    /// <summary>Completes PTT key capture when the user clicks a mouse side/middle button.</summary>
    public void CompletePttMouseCapture(int virtualKey)
    {
        if (IsCapturingPttProfileKey)
        {
            CancelCapture();
            _newPttProfileKey = virtualKey;
            OnPropertyChanged(nameof(NewPttProfileKeyText));
            return;
        }
        if (!IsCapturingPtt)
            return;
        CancelCapture();
        Settings.PttKey = virtualKey;
        ApplyPtt();
        OnPropertyChanged(nameof(PttKeyText));
        Save();
        ShowNotice(HasHotkeyConflict(virtualKey)
            ? $"Bas-Konuş tuşu: {HotkeyBinding.KeyName(virtualKey)} (not: başka bir kısayolla aynı)"
            : $"Bas-Konuş tuşu: {HotkeyBinding.KeyName(virtualKey)}");
    }

    private bool HasHotkeyConflict(int virtualKey)
    {
        if (virtualKey <= 0)
            return false;
        static bool Matches(HotkeyBinding? b, int vk) =>
            b is not null && b.Modifiers == HotkeyModifiers.None && b.VirtualKey == vk;
        return Matches(Settings.WheelHotkey, virtualKey)
               || Matches(Settings.StopHotkey, virtualKey)
               || _items.Values.Any(i => Matches(i.Hotkey, virtualKey));
    }

    [ObservableProperty] private bool _micInstalled;
    [ObservableProperty] private string _micStatusText = string.Empty;
    [ObservableProperty] private string _micStatusDetail = string.Empty;
    [ObservableProperty] private MicStatusKind _micStatusKind;
    [ObservableProperty] private bool _isMicBusy;

    /// <summary>The bottom bar chip is lit: sending is on and possible.</summary>
    [ObservableProperty] private bool _micLive;

    /// <summary>Microphones the module can be installed on.</summary>
    public ObservableCollection<DeviceOption> Microphones { get; } = new();

    [ObservableProperty]
    private DeviceOption? _selectedMicrophone;

    private Action<MicState>? _onMicStateChanged;
    private Action? _onStudioOwnsMic;

    private void InitMic()
    {
        _onMicStateChanged = _ => _dispatcher.BeginInvoke(RefreshMicStatus);
        _onStudioOwnsMic = () => _dispatcher.BeginInvoke(() =>
        {
            ShowNotice("SoundWheel Studio açık: mikrofona o gönderiyor, bu ses yalnızca kulaklıkta çaldı");
            RefreshMicStatus();
        });
        if (_board.Mic is not null)
            _board.Mic.StateChanged += _onMicStateChanged;
        _board.StudioOwnsMic += _onStudioOwnsMic;
        foreach (var p in Settings.PttProfiles)
            PttProfiles.Add(p);
        RefreshMicStatus();
    }

    private void DisposeMic()
    {
        _micMeterTimer?.Stop();
        _micPreview?.Stop();
        if (_board.Mic is not null && _onMicStateChanged is not null)
            _board.Mic.StateChanged -= _onMicStateChanged;
        if (_onStudioOwnsMic is not null)
            _board.StudioOwnsMic -= _onStudioOwnsMic;
    }

    /// <summary>While the settings are open the status follows the module (once a second) and the peak meter ticks.</summary>
    private void OnSettingsOpenChangedMic(bool open)
    {
        if (open)
        {
            RefreshMicStatus();
            RefreshMicrophonesAsync();
            _micStatusTimer ??= new DispatcherTimer(TimeSpan.FromSeconds(1), DispatcherPriority.Background, (_, _) => RefreshMicStatus(), _dispatcher);
            _micStatusTimer.Start();
            _micMeterTimer ??= new DispatcherTimer(TimeSpan.FromMilliseconds(100), DispatcherPriority.Background, (_, _) => RefreshMicPeak(), _dispatcher);
            _micMeterTimer.Start();
        }
        else
        {
            _micStatusTimer?.Stop();
            _micMeterTimer?.Stop();
            _micPreview?.Stop();
            IsMicPreviewing = false;
            MicInputLevel = 0;
        }
    }

    private void RefreshMicPeak()
    {
        if (!IsSettingsOpen || !IsSettingsMic || _board.Mic is null || !MicInstalled || !_micModuleLoaded)
        {
            if (MicInputLevel != 0)
                MicInputLevel = 0;
            return;
        }
        var raw = _board.Mic.ReadMicPeak();
        // Slight perceptual boost (sqrt) so normal speech clearly moves the bar.
        MicInputLevel = raw <= 0.001f ? 0 : Math.Clamp(Math.Sqrt(raw), 0, 1);
    }

    public void RefreshMicStatus()
    {
        var mic = _board.Mic;
        MicInstalled = _board.MicModuleInstalled;
        _micModuleLoaded = mic is not null && MicInstalled && mic.IsModuleLoaded();
        string text, detail;
        MicStatusKind kind;
        if (mic is null)
        {
            (text, detail, kind) = ("Mikrofon kullanılamıyor", "", MicStatusKind.Off);
        }
        else if (!MicInstalled)
        {
            (text, detail, kind) = ("Mikrofon modülü kurulu değil",
                "Seslerin karşıya gitmesi için bir kez kurulması gerekir.", MicStatusKind.Warning);
        }
        else if (!SendToMic)
        {
            (text, detail, kind) = ("Kapalı", "Sesler yalnızca kulaklıkta çalar.", MicStatusKind.Off);
        }
        else if (Soundboard.IsStudioRunning())
        {
            (text, detail, kind) = ("SoundWheel Studio açık",
                "Mikrofona şu an Studio gönderiyor. Studio'yu kapatınca buradan gider.", MicStatusKind.Warning);
        }
        else if (mic.State == MicState.Active)
        {
            (text, detail, kind) = ("Sesler karşıya gidiyor", "Mikrofonunla birlikte duyuluyor.", MicStatusKind.Ok);
        }
        else if (mic.State == MicState.Incompatible)
        {
            (text, detail, kind) = ("Modül sürümü uyumsuz", "Modülü yeniden kur.", MicStatusKind.Warning);
        }
        else if (mic.IsModuleLoaded())
        {
            (text, detail, kind) = ("Hazır", "Mikrofon şu an bir uygulamada açık; çaldığın sesler karşıya gider.", MicStatusKind.Ok);
        }
        else
        {
            (text, detail, kind) = ("Hazır",
                "Discord ya da oyun mikrofonu açınca sesler karşıya gider. Uygulamada normal mikrofonun seçili kalsın.", MicStatusKind.Info);
        }
        MicStatusText = text;
        MicStatusDetail = detail;
        MicStatusKind = kind;

        (NoiseStatusText, NoiseStatusKind) =
            mic is null ? ("Kullanılamıyor", MicStatusKind.Off)
            : !NoiseSuppression ? ("Kapalı", MicStatusKind.Off)
            : !MicInstalled ? ("Önce aşağıdan mikrofon modülünü kur", MicStatusKind.Warning)
            : Soundboard.IsStudioRunning() ? ("SoundWheel Studio açıkken bunu Studio yönetir", MicStatusKind.Warning)
            : mic.VoiceCleanupLive ? ("Çalışıyor: sesin temizleniyor", MicStatusKind.Ok)
            : ("Hazır: Discord ya da oyun mikrofonu açınca çalışır", MicStatusKind.Info);
        MicLive = mic is not null && MicInstalled && SendToMic;
    }

    private void RefreshMicrophonesAsync()
    {
        var gen = ++_micsGen;
        Task.Run(() =>
        {
            _board.RefreshMicModule();
            var attached = new HashSet<string>(StringComparer.OrdinalIgnoreCase);
            try
            {
                foreach (var g in ApoRegistration.AttachedEndpoints())
                    attached.Add(g);
            }
            catch (Exception ex)
            {
                Log.Warn("Module endpoints could not be read", ex);
            }

            var list = new List<DeviceOption>();
            string? defaultId = null;
            try
            {
                using var enumerator = new MMDeviceEnumerator();
                try
                {
                    using var d = enumerator.GetDefaultAudioEndpoint(DataFlow.Capture, Role.Communications);
                    defaultId = d.ID;
                }
                catch (Exception)
                {
                    // no microphone
                }
                foreach (var d in enumerator.EnumerateAudioEndPoints(DataFlow.Capture, DeviceState.Active))
                {
                    using (d)
                    {
                        var on = attached.Contains(ApoRegistration.EndpointGuid(d.ID));
                        list.Add(new DeviceOption(d.ID, on ? $"{d.FriendlyName}  ✓" : d.FriendlyName));
                    }
                }
            }
            catch (Exception ex)
            {
                Log.Warn("Microphones could not be listed", ex);
            }
            var selected = list.FirstOrDefault(m => attached.Contains(ApoRegistration.EndpointGuid(m.Id!)))
                           ?? list.FirstOrDefault(m => m.Id == defaultId)
                           ?? list.FirstOrDefault();
            return (list, selected);
        }).ContinueWith(t => _dispatcher.BeginInvoke(() =>
        {
            if (_disposed || gen != _micsGen || t.IsFaulted)
                return;
            var (list, selected) = t.Result;
            Microphones.Clear();
            foreach (var m in list)
                Microphones.Add(m);
            SelectedMicrophone = selected;
            RefreshMicStatus();
        }), TaskScheduler.Default);
    }

    [RelayCommand]
    private async Task InstallMic()
    {
        if (SelectedMicrophone?.Id is not { } id || IsMicBusy)
            return;
        if (MessageBox.Show(
                "Mikrofon modülü seçtiğin mikrofona kurulacak.\n\n" +
                "• Windows yönetici izni (UAC) isteyecek.\n" +
                "• Windows ses hizmeti yeniden başlatılır; sesler bir an kesilir.\n" +
                "• Mikrofonu kullanan uygulamaları (Discord, oyun) yeniden açman gerekebilir.\n\n" +
                "Devam edilsin mi?",
                "Mikrofon modülünü kur", MessageBoxButton.YesNo, MessageBoxImage.Question, MessageBoxResult.No) != MessageBoxResult.Yes)
            return;
        await RunMicCommand(() => ApoElevation.InstallAsync(ApoRegistration.EndpointGuid(id)));
    }

    [RelayCommand]
    private async Task UninstallMic()
    {
        if (IsMicBusy)
            return;
        if (MessageBox.Show(
                "Mikrofon modülü bütün mikrofonlardan kaldırılacak.\n\n" +
                "• Windows yönetici izni (UAC) isteyecek, ses hizmeti yeniden başlatılır.\n" +
                "• SoundWheel Studio da aynı modülü kullanır; onun mikrofon özellikleri de kapanır.\n\n" +
                "Devam edilsin mi?",
                "Mikrofon modülünü kaldır", MessageBoxButton.YesNo, MessageBoxImage.Warning, MessageBoxResult.No) != MessageBoxResult.Yes)
            return;
        await RunMicCommand(() => ApoElevation.UninstallAsync(null));
    }

    private async Task RunMicCommand(Func<Task<ApoElevation.Result>> command)
    {
        IsMicBusy = true;
        try
        {
            var result = await command();
            ShowNotice(result.Message);
            if (!result.Success)
                Log.Warn($"Module command failed: {result.Message}");
        }
        finally
        {
            IsMicBusy = false;
            RefreshMicrophonesAsync();
        }
    }
}
