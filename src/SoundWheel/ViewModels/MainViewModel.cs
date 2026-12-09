using System.Collections.ObjectModel;
using System.ComponentModel;
using System.IO;
using System.Windows;
using System.Windows.Data;
using System.Windows.Media;
using System.Windows.Threading;
using CommunityToolkit.Mvvm.ComponentModel;
using CommunityToolkit.Mvvm.Input;
using NAudio.CoreAudioApi;
using SoundWheel.Models;
using SoundWheel.Services;
using SoundWheel.Services.Audio;
using SoundWheel.Services.Mic;

namespace SoundWheel.ViewModels;

/// <summary>The main window: lists, sounds, playback bar and settings.</summary>
public sealed partial class MainViewModel : ObservableObject, IDisposable
{
    public const string StopHotkeyId = "stop";
    public const string RandomHotkeyId = "random";
    public const string ClipHotkeyId = "clip";
    public const string SoundHotkeyPrefix = "sound:";

    public static readonly IReadOnlyList<string> AccentColors = new[]
    {
        "#22C55E", "#14B8A6", "#3B82F6", "#7C5CFF", "#F59E0B", "#EF4444", "#EC4899",
    };

    public IReadOnlyList<AccentSwatch> AccentSwatches { get; } = AccentColors.Select(c => new AccentSwatch(c)).ToArray();

    private readonly SettingsStore _store;
    private readonly Soundboard _board;
    private readonly HotkeyService _hotkeys;
    private readonly PushToTalkService? _ptt;
    private readonly ClipRecorderService? _clipRecorder;
    private readonly MicPreviewService? _micPreview;
    private readonly Action<string, string?>? _showOsd;
    private readonly Dispatcher _dispatcher;
    private readonly DispatcherTimer _playTimer;
    private readonly DispatcherTimer _noticeTimer;
    private readonly Action<string, TimeSpan?> _onCacheDurationKnown;
    private readonly EventHandler _onPlayerPlayingChanged;
    private readonly Action<Sound> _onBoardPlayFailed;
    private readonly Dictionary<string, SoundItemViewModel> _items = new();
    private readonly Dictionary<string, double> _progressScratch = new();
    private readonly HashSet<string> _activeSoundIds = new();
    private readonly List<string> _endedScratch = new();
    private ICollectionView? _soundsView;
    private bool _windowActive = true;
    private bool _isSeeking;
    private int _devicesGen;
    private bool _disposed;

    public MainViewModel(SettingsStore store, Soundboard board, HotkeyService hotkeys,
        PushToTalkService? ptt = null, ClipRecorderService? clipRecorder = null,
        MicPreviewService? micPreview = null,
        Action<string, string?>? showOsd = null)
    {
        _store = store;
        _board = board;
        _hotkeys = hotkeys;
        _ptt = ptt;
        _clipRecorder = clipRecorder;
        _micPreview = micPreview;
        _showOsd = showOsd;
        _dispatcher = Dispatcher.CurrentDispatcher;

        foreach (var b in Settings.Boards)
            Boards.Add(CreateBoard(b));
        _selectedBoard = Boards.FirstOrDefault(b => b.Model.Id == Settings.SelectedBoardId) ?? Boards[0];
        UpdateSoundsView();

        _playTimer = new DispatcherTimer(TimeSpan.FromMilliseconds(50), DispatcherPriority.Render, (_, _) => RefreshPlaying(), _dispatcher);
        _playTimer.Stop();
        _noticeTimer = new DispatcherTimer(TimeSpan.FromSeconds(4.5), DispatcherPriority.Background, (_, _) => { _noticeTimer!.Stop(); ClearNotice(); }, _dispatcher);
        _noticeTimer.Stop();

        _onCacheDurationKnown = (path, duration) => _dispatcher.BeginInvoke(() => OnDurationKnown(path, duration));
        _onPlayerPlayingChanged = (_, _) => _dispatcher.BeginInvoke(OnPlayingChanged);
        _onBoardPlayFailed = sound => _dispatcher.BeginInvoke(() =>
        {
            if (_items.TryGetValue(sound.Id, out var item))
                item.SetDuration(null);
            ShowNotice(File.Exists(sound.Path) ? $"“{sound.Name}” okunamadı" : $"“{sound.Name}” dosyası bulunamadı");
        });

        _board.Cache.DurationKnown += _onCacheDurationKnown;
        _board.Player.PlayingChanged += _onPlayerPlayingChanged;
        _board.PlayFailed += _onBoardPlayFailed;
        _hotkeys.Pressed += OnHotkeyPressed;
        _hotkeys.Released += OnHotkeyReleased;
        if (_micPreview is not null)
            _micPreview.StateChanged += OnMicPreviewStateChanged;

        foreach (var item in _items.Values)
        {
            if (_board.Cache.TryGetDuration(item.Path, out var d))
                item.SetDuration(d);
        }
        ApplyAccent();
        ThemeManager.Changed += ApplyAccent; // the hover shade differs on light and dark
        LocalizationManager.Changed += OnLanguageChanged;
        ApplyHotkeys();
        ConfigureClipRecorder();
        InitMic();
        _board.Preload();
    }

    public void Dispose()
    {
        if (_disposed)
            return;
        _disposed = true;
        _playTimer.Stop();
        _noticeTimer.Stop();
        _micStatusTimer?.Stop();
        _board.Cache.DurationKnown -= _onCacheDurationKnown;
        _board.Player.PlayingChanged -= _onPlayerPlayingChanged;
        _board.PlayFailed -= _onBoardPlayFailed;
        _hotkeys.Pressed -= OnHotkeyPressed;
        _hotkeys.Released -= OnHotkeyReleased;
        if (_micPreview is not null)
            _micPreview.StateChanged -= OnMicPreviewStateChanged;
        ThemeManager.Changed -= ApplyAccent;
        LocalizationManager.Changed -= OnLanguageChanged;
        DisposeMic();
    }

    private AppSettings Settings => _store.Current;

    public ObservableCollection<BoardViewModel> Boards { get; } = new();

    [ObservableProperty]
    private BoardViewModel _selectedBoard;

    partial void OnSelectedBoardChanged(BoardViewModel value)
    {
        if (value is null)
            return;
        Settings.SelectedBoardId = value.Model.Id;
        SearchText = string.Empty;
        UpdateSoundsView();
        _board.PreloadBoard(value.Model);
        Save();
    }

    /// <summary>The sounds of the selected list, filtered by <see cref="SearchText"/>.</summary>
    public ICollectionView? SoundsView => _soundsView;

    [ObservableProperty]
    private string _searchText = string.Empty;

    partial void OnSearchTextChanged(string value)
    {
        _soundsView?.Refresh();
        OnPropertyChanged(nameof(IsSearching));
        OnPropertyChanged(nameof(NoResults));
    }

    public bool IsSearching => !string.IsNullOrWhiteSpace(SearchText);

    /// <summary>A search is typed and nothing matches it.</summary>
    public bool NoResults => IsSearching && _soundsView is { IsEmpty: true };

    [RelayCommand]
    private void ClearSearch() => SearchText = string.Empty;

    [RelayCommand]
    private void PlayFirstMatching()
    {
        if (_soundsView is null)
            return;
        foreach (var o in _soundsView)
        {
            if (o is SoundItemViewModel item)
            {
                TogglePlay(item);
                return;
            }
        }
    }

    public void SetSoundSpeed(SoundItemViewModel? item, float speed)
    {
        if (item is null)
            return;
        item.Speed = speed;
        ShowNotice($"“{item.Name}” hızı: {item.SpeedText}");
    }

    // ---- Playing bar -------------------------------------------------------------------

    [ObservableProperty] private bool _isPlaying;
    [ObservableProperty] private string _nowPlayingName = string.Empty;
    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(NowPlayingHasIcon))]
    private string? _nowPlayingIcon;

    public bool NowPlayingHasIcon => NowPlayingIcon is not null;
    [ObservableProperty] private double _nowPlayingProgress;
    [ObservableProperty] private string _nowPlayingTime = string.Empty;
    [ObservableProperty] private int _playingCount;

    /// <summary>Short message at the bottom (e.g. a file that could not be read).</summary>
    [ObservableProperty] private string? _notice;

    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(HasNoticeAction))]
    private string? _noticeActionText;

    private Action? _noticeAction;

    public bool HasNoticeAction => !string.IsNullOrEmpty(NoticeActionText) && _noticeAction is not null;

    [RelayCommand]
    private void RunNoticeAction()
    {
        var action = _noticeAction;
        ClearNotice();
        action?.Invoke();
    }

    private void ClearNotice()
    {
        Notice = null;
        _noticeAction = null;
        NoticeActionText = null;
    }

    /// <summary>Master volume 0..100.</summary>
    public int Volume
    {
        get => Settings.Volume;
        set
        {
            value = Math.Clamp(value, 0, 100);
            if (value == Settings.Volume)
                return;
            Settings.Volume = value;
            _board.Player.Volume = value / 100f;
            OnPropertyChanged();
            Save();
        }
    }

    public bool Overlap
    {
        get => Settings.Overlap;
        set
        {
            if (value == Settings.Overlap)
                return;
            Settings.Overlap = value;
            OnPropertyChanged();
            Save();
        }
    }

    // ---- Settings panel ----------------------------------------------------------------

    [ObservableProperty]
    private bool _isSettingsOpen;

    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(IsSettingsSound))]
    [NotifyPropertyChangedFor(nameof(IsSettingsMic))]
    [NotifyPropertyChangedFor(nameof(IsSettingsWheel))]
    [NotifyPropertyChangedFor(nameof(IsSettingsApp))]
    [NotifyPropertyChangedFor(nameof(IsSettingsClips))]
    [NotifyPropertyChangedFor(nameof(IsSettingsPtt))]
    [NotifyPropertyChangedFor(nameof(IsSettingsOsd))]
    private int _selectedSettingsTab;

    public bool IsSettingsSound
    {
        get => SelectedSettingsTab == 0;
        set { if (value) SelectedSettingsTab = 0; }
    }

    public bool IsSettingsMic
    {
        get => SelectedSettingsTab == 1;
        set { if (value) SelectedSettingsTab = 1; }
    }

    public bool IsSettingsWheel
    {
        get => SelectedSettingsTab == 2;
        set { if (value) SelectedSettingsTab = 2; }
    }

    public bool IsSettingsApp
    {
        get => SelectedSettingsTab == 3;
        set { if (value) SelectedSettingsTab = 3; }
    }

    public bool IsSettingsClips
    {
        get => SelectedSettingsTab == 4;
        set { if (value) SelectedSettingsTab = 4; }
    }

    public bool IsSettingsPtt
    {
        get => SelectedSettingsTab == 5;
        set { if (value) SelectedSettingsTab = 5; }
    }

    public bool IsSettingsOsd
    {
        get => SelectedSettingsTab == 6;
        set { if (value) SelectedSettingsTab = 6; }
    }

    public void OpenMicSettings()
    {
        SelectedSettingsTab = 1;
        IsSettingsOpen = true;
    }

    partial void OnIsSettingsOpenChanged(bool value)
    {
        if (value)
        {
            RefreshDevicesAsync();
            RefreshClipStorage();
        }
        else
        {
            CancelCapture();
        }
        OnSettingsOpenChangedMic(value);
    }

    public ObservableCollection<DeviceOption> Devices { get; } = new();

    [ObservableProperty]
    private DeviceOption? _selectedDevice;

    partial void OnSelectedDeviceChanged(DeviceOption? value)
    {
        if (value is null || value.Id == Settings.OutputDeviceId)
            return;
        Settings.OutputDeviceId = value.Id;
        _board.Player.DeviceId = value.Id;
        ConfigureClipRecorder();
        Save();
    }

    public bool ClipEnabled
    {
        get => Settings.ClipEnabled;
        set
        {
            if (value == Settings.ClipEnabled)
                return;
            Settings.ClipEnabled = value;
            OnPropertyChanged();
            ApplyHotkeys();
            ConfigureClipRecorder();
            Save();
        }
    }

    public int ClipSeconds
    {
        get => Settings.ClipSeconds;
        set
        {
            value = Math.Clamp(value, 5, 30);
            if (value == Settings.ClipSeconds)
                return;
            Settings.ClipSeconds = value;
            OnPropertyChanged();
            ConfigureClipRecorder();
            Save();
        }
    }

    public bool ClipAutoTrimSilence
    {
        get => Settings.ClipAutoTrimSilence;
        set
        {
            if (value == Settings.ClipAutoTrimSilence)
                return;
            Settings.ClipAutoTrimSilence = value;
            OnPropertyChanged();
            Save();
        }
    }

    [ObservableProperty] private string _clipStorageText = "Henüz kayıtlı klip yok";

    private string ClipsDirectory => Path.Combine(_store.Directory, "Clips");

    public void RefreshClipStorage()
    {
        var (count, bytes) = ClipRecorderService.GetStorageInfo(ClipsDirectory);
        ClipStorageText = count == 0
            ? "Henüz kayıtlı klip yok"
            : $"{count} klip · {FormatBytes(bytes)}";
    }

    [RelayCommand]
    private void OpenClipsFolder()
    {
        try
        {
            Directory.CreateDirectory(ClipsDirectory);
            System.Diagnostics.Process.Start(new System.Diagnostics.ProcessStartInfo(ClipsDirectory) { UseShellExecute = true });
        }
        catch (Exception ex)
        {
            Log.Warn("Could not open clips folder", ex);
            ShowNotice("Klip klasörü açılamadı");
        }
    }

    [RelayCommand]
    private void CleanupUnusedClips()
    {
        var referenced = new HashSet<string>(StringComparer.OrdinalIgnoreCase);
        foreach (var b in Boards)
        {
            foreach (var s in b.Sounds)
            {
                if (!string.IsNullOrWhiteSpace(s.Path))
                    referenced.Add(s.Path);
                if (s.Model.Variants is { Count: > 0 })
                {
                    foreach (var v in s.Model.Variants)
                        referenced.Add(v);
                }
            }
        }
        var (deleted, freed) = ClipRecorderService.CleanupUnusedClips(ClipsDirectory, referenced);
        RefreshClipStorage();
        ShowNotice(deleted == 0
            ? "Temizlenecek kullanılmayan klip yok"
            : $"{deleted} kullanılmayan klip silindi ({FormatBytes(freed)} açıldı)");
    }

    private static string FormatBytes(long bytes) => bytes switch
    {
        < 1024 => $"{bytes} B",
        < 1024 * 1024 => $"{bytes / 1024.0:0.0} KB",
        _ => $"{bytes / (1024.0 * 1024.0):0.1} MB",
    };

    // ---- In-game OSD -------------------------------------------------------------------

    public bool OsdEnabled
    {
        get => Settings.OsdEnabled;
        set
        {
            if (value == Settings.OsdEnabled)
                return;
            Settings.OsdEnabled = value;
            OnPropertyChanged();
            Save();
            if (value)
                _showOsd?.Invoke("Oyun içi bildirim açık", "🔔");
        }
    }

    public bool OsdOnPlay
    {
        get => Settings.OsdOnPlay;
        set
        {
            if (value == Settings.OsdOnPlay)
                return;
            Settings.OsdOnPlay = value;
            OnPropertyChanged();
            Save();
        }
    }

    public bool OsdOnClip
    {
        get => Settings.OsdOnClip;
        set
        {
            if (value == Settings.OsdOnClip)
                return;
            Settings.OsdOnClip = value;
            OnPropertyChanged();
            Save();
        }
    }

    [RelayCommand]
    private void PreviewOsd() => _showOsd?.Invoke("SoundWheel · Örnek bildirim", "🔊");

    public void NotifySoundPlayed(Sound sound)
    {
        if (Settings.OsdEnabled && Settings.OsdOnPlay)
            _showOsd?.Invoke(sound.Name, sound.Icon ?? "🔊");
    }

    private void NotifyOsdPlay(string text, string? icon = null)
    {
        if (Settings.OsdEnabled && Settings.OsdOnPlay)
            _showOsd?.Invoke(text, icon);
    }

    private void NotifyOsdClip(string text, string? icon = null)
    {
        if (Settings.OsdEnabled && Settings.OsdOnClip)
            _showOsd?.Invoke(text, icon);
    }

    // ---- Auto & on-demand update check --------------------------------------------------

    public event Action<string>? UpdateAvailableDetected;
    public event Action? ExitRequested;

    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(CanCheckUpdates))]
    private bool _isCheckingUpdates;

    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(CanCheckUpdates))]
    [NotifyPropertyChangedFor(nameof(CanInstallUpdate))]
    private bool _isDownloadingUpdate;

    [ObservableProperty]
    private double _updateDownloadProgress;

    public bool CanCheckUpdates => !IsCheckingUpdates && !IsDownloadingUpdate;
    public bool CanInstallUpdate => !IsDownloadingUpdate && (RecommendedUpdateAsset is not null || HasUpdateUrl);

    [ObservableProperty] private string? _updateStatusMessage;
    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(HasUpdateUrl))]
    [NotifyPropertyChangedFor(nameof(CanInstallUpdate))]
    private string? _updateReleaseUrl;

    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(IsUpdateBannerVisible))]
    [NotifyPropertyChangedFor(nameof(UpdateBannerText))]
    private string? _availableUpdateVersion;

    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(IsUpdateBannerVisible))]
    private bool _isUpdateBannerDismissed;

    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(CanInstallUpdate))]
    private UpdateAsset? _recommendedUpdateAsset;

    public bool HasUpdateUrl => !string.IsNullOrWhiteSpace(UpdateReleaseUrl);
    public bool IsUpdateAvailable => !string.IsNullOrWhiteSpace(AvailableUpdateVersion);
    public bool IsUpdateBannerVisible => IsUpdateAvailable && !IsUpdateBannerDismissed;

    public string UpdateBannerText => IsDownloadingUpdate
        ? LocalizationManager.T(
            $"Güncelleme indiriliyor… %{Math.Round(UpdateDownloadProgress * 100):0}",
            $"Downloading update… {Math.Round(UpdateDownloadProgress * 100):0}%")
        : LocalizationManager.T(
            $"Yeni sürüm mevcut: {AvailableUpdateVersion} (mevcut: v{UpdateCheckService.CurrentVersion})",
            $"New version available: {AvailableUpdateVersion} (current: v{UpdateCheckService.CurrentVersion})");

    partial void OnUpdateDownloadProgressChanged(double value) => OnPropertyChanged(nameof(UpdateBannerText));
    partial void OnIsDownloadingUpdateChanged(bool value) => OnPropertyChanged(nameof(UpdateBannerText));

    public async Task CheckForUpdatesOnStartupAsync()
    {
        if (!Settings.AutoCheckUpdates || IsCheckingUpdates || IsDownloadingUpdate)
            return;

        try
        {
            await Task.Delay(TimeSpan.FromSeconds(3));
            if (!Settings.AutoCheckUpdates || IsCheckingUpdates || IsDownloadingUpdate)
                return;

            var result = await UpdateCheckService.CheckAsync();
            if (result.Status == UpdateStatus.UpdateAvailable)
            {
                AvailableUpdateVersion = result.LatestVersion;
                UpdateReleaseUrl = result.ReleaseUrl;
                RecommendedUpdateAsset = result.RecommendedAsset;
                UpdateStatusMessage = result.Message;
                IsUpdateBannerDismissed = false;
                UpdateAvailableDetected?.Invoke(result.LatestVersion ?? string.Empty);
            }
        }
        catch (Exception ex)
        {
            Log.Warn("Startup update check failed", ex);
        }
    }

    [RelayCommand]
    private async Task CheckForUpdatesAsync()
    {
        if (IsCheckingUpdates || IsDownloadingUpdate)
            return;
        IsCheckingUpdates = true;
        UpdateStatusMessage = LocalizationManager.T("Kontrol ediliyor…", "Checking…");
        UpdateReleaseUrl = null;
        RecommendedUpdateAsset = null;
        try
        {
            var result = await UpdateCheckService.CheckAsync();
            UpdateStatusMessage = result.Message;
            if (result.Status == UpdateStatus.UpdateAvailable)
            {
                AvailableUpdateVersion = result.LatestVersion;
                UpdateReleaseUrl = result.ReleaseUrl;
                RecommendedUpdateAsset = result.RecommendedAsset;
                IsUpdateBannerDismissed = false;
            }
            else if (result.Status == UpdateStatus.UpToDate)
            {
                AvailableUpdateVersion = null;
            }
        }
        finally
        {
            IsCheckingUpdates = false;
        }
    }

    [RelayCommand]
    private async Task InstallUpdateAsync()
    {
        if (IsDownloadingUpdate)
            return;

        if (RecommendedUpdateAsset is null)
        {
            OpenUpdateUrl();
            return;
        }

        IsDownloadingUpdate = true;
        UpdateDownloadProgress = 0;
        UpdateStatusMessage = LocalizationManager.T("Güncelleme indiriliyor…", "Downloading update…");
        try
        {
            var progress = new Progress<double>(p => UpdateDownloadProgress = p);
            var shouldExit = await UpdateCheckService.DownloadAndApplyUpdateAsync(RecommendedUpdateAsset, progress);
            if (shouldExit)
            {
                UpdateStatusMessage = LocalizationManager.T("Güncelleme başlatılıyor…", "Starting update…");
                ExitRequested?.Invoke();
            }
        }
        catch (Exception ex)
        {
            Log.Warn("Update download/install failed", ex);
            UpdateStatusMessage = LocalizationManager.T(
                "Güncelleme indirilemedi. Sürüm sayfasından manuel indirebilirsin.",
                "Could not download update. You can download it manually from the release page.");
        }
        finally
        {
            IsDownloadingUpdate = false;
        }
    }

    [RelayCommand]
    private void DismissUpdateBanner() => IsUpdateBannerDismissed = true;

    [RelayCommand]
    private void OpenUpdateUrl()
    {
        if (string.IsNullOrWhiteSpace(UpdateReleaseUrl))
            return;
        try
        {
            System.Diagnostics.Process.Start(new System.Diagnostics.ProcessStartInfo(UpdateReleaseUrl) { UseShellExecute = true });
        }
        catch (Exception ex)
        {
            Log.Warn("Could not open release URL", ex);
        }
    }

    public double WheelSize
    {
        get => Settings.WheelSize;
        set
        {
            value = Math.Clamp(Math.Round(value / 10) * 10, 240, 640);
            if (value == Settings.WheelSize)
                return;
            Settings.WheelSize = value;
            OnPropertyChanged();
            Save();
        }
    }

    /// <summary>The wheel opens in the middle of the screen instead of at the cursor.</summary>
    public bool WheelAtCenter
    {
        get => Settings.WheelAtCenter;
        set
        {
            if (value == Settings.WheelAtCenter)
                return;
            Settings.WheelAtCenter = value;
            OnPropertyChanged();
            Save();
        }
    }

    /// <summary>Blocks mouse clicks and keyboard keys from reaching the game while the wheel is open.</summary>
    public bool WheelBlockInput
    {
        get => Settings.WheelBlockInput;
        set
        {
            if (value == Settings.WheelBlockInput)
                return;
            Settings.WheelBlockInput = value;
            OnPropertyChanged();
            Save();
        }
    }

    /// <summary>"system", "light" or "dark".</summary>
    public string ThemeMode
    {
        get => Settings.Theme;
        set
        {
            value = ThemeManager.Normalize(value);
            if (value == Settings.Theme)
                return;
            Settings.Theme = value;
            ThemeManager.Apply(value);
            OnPropertyChanged();
            OnPropertyChanged(nameof(IsThemeSystem));
            OnPropertyChanged(nameof(IsThemeLight));
            OnPropertyChanged(nameof(IsThemeDark));
            Save();
        }
    }

    public bool IsThemeSystem
    {
        get => ThemeMode == ThemeManager.System;
        set { if (value) ThemeMode = ThemeManager.System; }
    }

    public bool IsThemeLight
    {
        get => ThemeMode == ThemeManager.Light;
        set { if (value) ThemeMode = ThemeManager.Light; }
    }

    public bool IsThemeDark
    {
        get => ThemeMode == ThemeManager.Dark;
        set { if (value) ThemeMode = ThemeManager.Dark; }
    }

    /// <summary>"system", "tr" or "en".</summary>
    public string LanguageMode
    {
        get => Settings.Language;
        set
        {
            value = LocalizationManager.Normalize(value);
            if (value == Settings.Language)
                return;
            Settings.Language = value;
            LocalizationManager.Apply(value);
            OnPropertyChanged();
            OnPropertyChanged(nameof(IsLangSystem));
            OnPropertyChanged(nameof(IsLangTr));
            OnPropertyChanged(nameof(IsLangEn));
            Save();
        }
    }

    public bool IsLangSystem
    {
        get => LanguageMode == LocalizationManager.System;
        set { if (value) LanguageMode = LocalizationManager.System; }
    }

    public bool IsLangTr
    {
        get => LanguageMode == LocalizationManager.Turkish;
        set { if (value) LanguageMode = LocalizationManager.Turkish; }
    }

    public bool IsLangEn
    {
        get => LanguageMode == LocalizationManager.English;
        set { if (value) LanguageMode = LocalizationManager.English; }
    }

    private void OnLanguageChanged()
    {
        RaiseHotkeyTexts();
        RefreshMicStatus();
        RefreshClipStorage();
        OnPropertyChanged(nameof(MicPreviewButtonText));
        OnPropertyChanged(nameof(UpdateBannerText));
        foreach (var item in _items.Values)
            item.RefreshLocalizedTexts();
    }

    public bool StartWithWindows
    {
        get => StartupService.IsEnabled;
        set
        {
            try
            {
                StartupService.SetEnabled(value);
            }
            catch (Exception ex)
            {
                Log.Warn("Autostart could not be changed", ex);
                ShowNotice("Windows ile başlatma ayarlanamadı");
            }
            OnPropertyChanged();
        }
    }

    public bool CloseToTray
    {
        get => Settings.CloseToTray;
        set
        {
            if (value == Settings.CloseToTray)
                return;
            Settings.CloseToTray = value;
            OnPropertyChanged();
            Save();
        }
    }

    public bool AutoFormatNames
    {
        get => Settings.AutoFormatNames;
        set
        {
            if (value == Settings.AutoFormatNames)
                return;
            Settings.AutoFormatNames = value;
            OnPropertyChanged();
            Save();
        }
    }

    public bool AutoEmoji
    {
        get => Settings.AutoEmoji;
        set
        {
            if (value == Settings.AutoEmoji)
                return;
            Settings.AutoEmoji = value;
            OnPropertyChanged();
            Save();
        }
    }

    public bool AutoCheckUpdates
    {
        get => Settings.AutoCheckUpdates;
        set
        {
            if (value == Settings.AutoCheckUpdates)
                return;
            Settings.AutoCheckUpdates = value;
            OnPropertyChanged();
            Save();
        }
    }

    public string AccentColor
    {
        get => Settings.AccentColor;
        set
        {
            if (string.Equals(value, Settings.AccentColor, StringComparison.OrdinalIgnoreCase))
                return;
            Settings.AccentColor = value;
            OnPropertyChanged();
            ApplyAccent();
            Save();
        }
    }

    [RelayCommand]
    private void SetAccent(string? color)
    {
        if (!string.IsNullOrWhiteSpace(color))
            AccentColor = color;
    }

    /// <summary>Which hotkey is being recorded: "wheel", "stop" or a sound id.</summary>
    private string? _capturing;

    public string WheelHotkeyText => _capturing == WheelController.HotkeyId
        ? LocalizationManager.T("Tuşa bas…", "Press key…")
        : Settings.WheelHotkey?.ToString() ?? LocalizationManager.T("Yok", "None");

    public string StopHotkeyText => _capturing == StopHotkeyId
        ? LocalizationManager.T("Tuşa bas…", "Press key…")
        : Settings.StopHotkey?.ToString() ?? LocalizationManager.T("Yok", "None");

    public string RandomHotkeyText => _capturing == RandomHotkeyId
        ? LocalizationManager.T("Tuşa bas…", "Press key…")
        : Settings.RandomHotkey?.ToString() ?? LocalizationManager.T("Yok", "None");

    public string ClipHotkeyText => _capturing == ClipHotkeyId
        ? LocalizationManager.T("Tuşa bas…", "Press key…")
        : Settings.ClipHotkey?.ToString() ?? LocalizationManager.T("Yok", "None");

    /// <summary>Hint in the sidebar.</summary>
    public string WheelHint => Settings.WheelHotkey is { } k ? $"{k} basılı tut" : "Çark kısayolu yok";

    public string DataFolder => _store.Directory;

    public string VersionText => $"SoundWheel {typeof(MainViewModel).Assembly.GetName().Version?.ToString(3)}";

    // ---- Lists -------------------------------------------------------------------------

    [RelayCommand]
    private void AddBoard()
    {
        var board = new Board { Name = UniqueBoardName(), Icon = "📁" };
        Settings.Boards.Add(board);
        var vm = CreateBoard(board);
        Boards.Add(vm);
        SelectedBoard = vm;
        Save();
    }

    [RelayCommand]
    private void DeleteBoard(BoardViewModel? board)
    {
        board ??= SelectedBoard;
        if (board is null)
            return;
        if (board.Count > 0 && MessageBox.Show(
                $"“{board.Name}” listesi ve içindeki {board.Count} ses silinsin mi?\nSes dosyaları diskten silinmez.",
                "Listeyi sil", MessageBoxButton.YesNo, MessageBoxImage.Question, MessageBoxResult.No) != MessageBoxResult.Yes)
            return;

        var index = Boards.IndexOf(board);
        foreach (var s in board.Sounds)
            _items.Remove(s.Id);
        Boards.Remove(board);
        Settings.Boards.Remove(board.Model);
        if (Boards.Count == 0)
        {
            var fresh = new Board { Name = "Seslerim", Icon = "🎵" };
            Settings.Boards.Add(fresh);
            Boards.Add(CreateBoard(fresh));
        }
        SelectedBoard = Boards[Math.Clamp(index, 0, Boards.Count - 1)];
        ApplyHotkeys();
        Save();
    }

    /// <summary>Reorders lists in the sidebar (also updates the wheel page order).</summary>
    public void MoveBoard(BoardViewModel board, int index)
    {
        var from = Boards.IndexOf(board);
        if (from < 0)
            return;
        index = Math.Clamp(index > from ? index - 1 : index, 0, Boards.Count - 1);
        if (index == from)
            return;
        Boards.Move(from, index);
        Settings.Boards = Boards.Select(b => b.Model).ToList();
        Save();
    }

    [RelayCommand]
    private void MoveBoardUp(BoardViewModel? board)
    {
        if (board is null)
            return;
        var index = Boards.IndexOf(board);
        if (index > 0)
            MoveBoard(board, index - 1);
    }

    [RelayCommand]
    private void MoveBoardDown(BoardViewModel? board)
    {
        if (board is null)
            return;
        var index = Boards.IndexOf(board);
        if (index >= 0 && index < Boards.Count - 1)
            MoveBoard(board, index + 2);
    }

    /// <summary>Gives every sound of <paramref name="board"/> without an emoji one guessed from its name.</summary>
    [RelayCommand]
    private void AutoFillEmojis(BoardViewModel? board)
    {
        board ??= SelectedBoard;
        if (board is null)
            return;
        var filled = 0;
        var empty = 0;
        foreach (var item in board.Sounds.Where(s => !s.HasIcon))
        {
            var emoji = EmojiGuesser.Guess(item.Name) ?? EmojiGuesser.Guess(item.Path);
            if (emoji is null)
            {
                empty++;
                continue;
            }
            item.Icon = emoji;
            filled++;
        }
        if (filled == 0)
            ShowNotice(empty == 0 ? "Bu listedeki seslerin hepsinin emojisi var" : "Adlarından emoji bulunamadı");
        else
            ShowNotice(empty == 0 ? $"{filled} sese emoji eklendi" : $"{filled} sese emoji eklendi, {empty} ses için bulunamadı");
    }

    [RelayCommand]
    private void RemoveMissingSounds(BoardViewModel? board)
    {
        board ??= SelectedBoard;
        if (board is null)
            return;
        var missing = board.Sounds.Where(s => s.IsMissing).ToList();
        if (missing.Count == 0)
        {
            ShowNotice("Bu listede bulunamayan ses yok");
            return;
        }
        var hadHotkey = false;
        foreach (var item in missing)
        {
            _board.Player.Stop(item.Id);
            board.Sounds.Remove(item);
            _items.Remove(item.Id);
            if (!Boards.Any(b => b.Sounds.Any(s => string.Equals(s.Path, item.Path, StringComparison.OrdinalIgnoreCase))))
                _board.Cache.Forget(item.Path);
            hadHotkey |= item.HasHotkey;
        }
        if (hadHotkey)
            ApplyHotkeys();
        ShowNotice(missing.Count == 1 ? "1 bulunamayan ses kaldırıldı" : $"{missing.Count} bulunamayan ses kaldırıldı");
    }

    // ---- Sounds ------------------------------------------------------------------------

    /// <summary>Adds audio files (folders are searched, other files ignored) to <paramref name="target"/>.</summary>
    public int AddFiles(IEnumerable<string> paths, BoardViewModel? target = null, int insertAt = -1)
    {
        target ??= SelectedBoard;
        var files = new List<string>();
        var importedPacks = 0;
        foreach (var path in paths)
        {
            if (File.Exists(path) && BoardPackService.IsPackFile(path))
            {
                if (ImportBoardPack(path))
                    importedPacks++;
                continue;
            }
            if (Directory.Exists(path))
            {
                try
                {
                    files.AddRange(Directory.EnumerateFiles(path, "*", SearchOption.AllDirectories)
                        .Where(SoundCache.IsSupported).OrderBy(f => f, StringComparer.CurrentCultureIgnoreCase));
                }
                catch (Exception ex) when (ex is IOException or UnauthorizedAccessException)
                {
                    Log.Warn($"Folder could not be read: {path}", ex);
                }
            }
            else if (SoundCache.IsSupported(path))
            {
                files.Add(path);
            }
        }
        if (files.Count == 0 && importedPacks > 0)
            return importedPacks;

        var existing = target.Sounds.Select(s => s.Path).ToHashSet(StringComparer.OrdinalIgnoreCase);
        if (insertAt < 0 || insertAt > target.Sounds.Count)
            insertAt = target.Sounds.Count;
        var itemsToAdd = new List<SoundItemViewModel>();
        foreach (var file in files.Distinct(StringComparer.OrdinalIgnoreCase))
        {
            if (existing.Contains(Path.GetFullPath(file)))
                continue;
            // Keep our own copy so the sound survives the original being deleted (e.g. from Downloads).
            var stored = SoundImporter.Import(file, _store.Directory);
            if (!existing.Add(stored))
                continue;
            var sound = new Sound
            {
                Path = stored,
                Name = Settings.AutoFormatNames ? Sound.CleanFileName(file) : string.Empty,
                Icon = Settings.AutoEmoji ? EmojiGuesser.Guess(file) : null,
            };
            sound.Normalize();
            var item = CreateItem(sound);
            itemsToAdd.Add(item);
        }

        target.InsertRange(insertAt, itemsToAdd);
        for (var i = 0; i < itemsToAdd.Count; i++)
            _board.Cache.Enqueue(itemsToAdd[i].Path, decode: itemsToAdd[i].OnWheel);
        var added = itemsToAdd.Count;

        if (files.Count == 0)
            ShowNotice("Desteklenen ses dosyası yok (wav, mp3, ogg, flac, m4a, wma)");
        else if (added == 0)
            ShowNotice("Bu sesler listede zaten var");
        else
            ShowNotice(added == 1 ? "1 ses eklendi" : $"{added} ses eklendi");
        return added;
    }

    [RelayCommand]
    private void Play(SoundItemViewModel? item)
    {
        if (item is null)
            return;
        _board.Play(item.Model);
        NotifySoundPlayed(item.Model);
    }

    /// <summary>Row play button: stops the sound (150 ms fade-out) when playing, otherwise plays it.</summary>
    [RelayCommand]
    private void TogglePlay(SoundItemViewModel? item)
    {
        if (item is null)
            return;
        var wasPlaying = _board.Player.IsPlaying(item.Id);
        _board.Toggle(item.Model);
        if (!wasPlaying)
            NotifySoundPlayed(item.Model);
    }

    /// <summary>Starts playback for a hold-to-play sound (mouse hold or hotkey hold).</summary>
    public void StartHoldPlay(SoundItemViewModel? item)
    {
        if (item is null)
            return;
        _board.PlayHeld(item.Model);
        NotifySoundPlayed(item.Model);
    }

    /// <summary>Stops a hold-to-play sound on key/mouse release.</summary>
    public void StopHoldPlay(SoundItemViewModel? item)
    {
        if (item is not null)
            _board.StopHeld(item.Model);
    }

    [RelayCommand]
    private void ToggleLoop(SoundItemViewModel? item)
    {
        if (item is null)
            return;
        item.Loop = !item.Loop;
        ShowNotice(item.Loop ? $"“{item.Name}” döngüde çalacak" : $"“{item.Name}” döngüsü kapatıldı");
    }

    [RelayCommand]
    private void StopAll() => _board.StopAll();

    [RelayCommand]
    private void PlayRandom()
    {
        if (SelectedBoard is null || SelectedBoard.Sounds.Count == 0)
        {
            ShowNotice("Bu listede çalınacak ses yok");
            return;
        }
        var chosen = _board.PlayRandom(SelectedBoard.Model);
        if (chosen is not null)
        {
            ShowNotice($"🎲 {chosen.Name}");
            NotifyOsdPlay(chosen.Name, chosen.Icon ?? "🎲");
        }
    }

    [RelayCommand]
    private async Task NormalizeBoardAsync(BoardViewModel? board)
    {
        board ??= SelectedBoard;
        if (board is null || board.Sounds.Count == 0)
            return;
        var items = board.Sounds.ToArray();
        ShowNotice($"{items.Length} sesin seviyesi analiz ediliyor…");

        var results = await Task.Run(() =>
        {
            var list = new List<(SoundItemViewModel Item, int Volume)>(items.Length);
            foreach (var item in items)
            {
                var cached = _board.Cache.Get(item.Path);
                if (cached is null)
                    continue;
                var suggested = SoundNormalizer.SuggestVolume(cached, item.Model.TrimStartMs, item.Model.TrimEndMs);
                list.Add((item, suggested));
            }
            return list;
        });

        if (_disposed)
            return;
        foreach (var (item, vol) in results)
            item.Volume = vol;
        Save();
        ShowNotice(results.Count == 0
            ? "Eşitlenecek okunabilir ses bulunamadı"
            : $"{results.Count} sesin seviyesi eşitlendi");
    }

    [RelayCommand]
    private async Task NormalizeSoundAsync(SoundItemViewModel? item)
    {
        if (item is null)
            return;
        var cached = await Task.Run(() => _board.Cache.Get(item.Path));
        if (_disposed)
            return;
        if (cached is null)
        {
            ShowNotice($"“{item.Name}” okunamadı");
            return;
        }
        var suggested = SoundNormalizer.SuggestVolume(cached, item.Model.TrimStartMs, item.Model.TrimEndMs);
        item.Volume = suggested;
        Save();
        ShowNotice($"“{item.Name}” seviyesi %{suggested} olarak eşitlendi");
    }

    public void AddSoundVariants(SoundItemViewModel item, IEnumerable<string> paths)
    {
        var list = item.Model.Variants is { Count: > 0 } existing
            ? new List<string>(existing)
            : new List<string>();
        var added = 0;
        foreach (var file in paths.Where(SoundCache.IsSupported))
        {
            var stored = SoundImporter.Import(file, _store.Directory);
            if (string.Equals(stored, item.Path, StringComparison.OrdinalIgnoreCase)
                || list.Any(v => string.Equals(v, stored, StringComparison.OrdinalIgnoreCase)))
                continue;
            list.Add(stored);
            _board.Cache.Enqueue(stored, decode: false);
            added++;
        }
        if (added == 0)
        {
            ShowNotice("Yeni varyasyon eklenmedi");
            return;
        }
        item.SetVariants(list);
        ShowNotice($"“{item.Name}” için {added} rastgele varyasyon eklendi");
    }

    [RelayCommand]
    private void ClearSoundVariants(SoundItemViewModel? item)
    {
        if (item is null || !item.HasVariants)
            return;
        item.SetVariants(null);
        ShowNotice($"“{item.Name}” varyasyonları kaldırıldı");
    }

    public void RelinkSound(SoundItemViewModel item, string newPath)
    {
        if (!File.Exists(newPath))
            return;
        var stored = SoundImporter.Import(newPath, _store.Directory);
        item.SetPath(stored);
        _board.Cache.Enqueue(stored, decode: item.OnWheel);
        ShowNotice($"“{item.Name}” yeniden bağlandı");
    }

    public void RelinkMissingInFolder(BoardViewModel? board, string folderPath)
    {
        board ??= SelectedBoard;
        if (board is null)
            return;
        var relinked = BoardPackService.RelinkMissingInFolder(board.Model, folderPath);
        if (relinked.Count == 0)
        {
            ShowNotice("Seçilen klasörde eşleşen eksik dosya bulunamadı");
            return;
        }
        foreach (var s in relinked)
        {
            if (_items.TryGetValue(s.Id, out var vm))
            {
                vm.SetPath(s.Path);
                _board.Cache.Enqueue(s.Path, decode: vm.OnWheel);
            }
        }
        Save();
        ShowNotice(relinked.Count == 1 ? "1 eksik ses yeniden bağlandı" : $"{relinked.Count} eksik ses yeniden bağlandı");
    }

    public void ExportBoardPack(BoardViewModel board, string packPath)
    {
        try
        {
            var result = BoardPackService.ExportBoard(board.Model, packPath);
            ShowNotice(result.SkippedMissingCount > 0
                ? $"Paket dışa aktarıldı ({result.ExportedCount} ses · {result.SkippedMissingCount} eksik atlandı)"
                : $"Paket dışa aktarıldı ({result.ExportedCount} ses)");
        }
        catch (Exception ex)
        {
            Log.Error("Board pack export failed", ex);
            ShowNotice("Paket dışa aktarılamadı");
        }
    }

    public bool ImportBoardPack(string packPath)
    {
        try
        {
            var packsRoot = Path.Combine(_store.Directory, "Packs");
            var imported = BoardPackService.ImportBoard(packPath, packsRoot);
            Settings.Boards.Add(imported);
            var vm = CreateBoard(imported);
            Boards.Add(vm);
            SelectedBoard = vm;
            foreach (var item in vm.Sounds)
                _board.Cache.Enqueue(item.Path, decode: item.OnWheel);
            Save();
            ShowNotice($"“{imported.Name}” içe aktarıldı ({imported.Sounds.Count} ses)");
            return true;
        }
        catch (Exception ex)
        {
            Log.Error("Board pack import failed", ex);
            ShowNotice("Paket içe aktarılamadı");
            return false;
        }
    }

    [RelayCommand]
    private void RemoveSound(SoundItemViewModel? item)
    {
        if (item is null)
            return;
        var board = Boards.FirstOrDefault(b => b.Sounds.Contains(item));
        if (board is null)
            return;
        _board.Player.Stop(item.Id);
        board.Sounds.Remove(item);
        _items.Remove(item.Id);
        if (!Boards.Any(b => b.Sounds.Any(s => string.Equals(s.Path, item.Path, StringComparison.OrdinalIgnoreCase))))
            _board.Cache.Forget(item.Path);
        if (item.HasHotkey)
            ApplyHotkeys();
        ShowNotice($"“{item.Name}” kaldırıldı");
    }

    /// <summary>Drag and drop inside the list (or onto another list in the sidebar).</summary>
    public void MoveSound(SoundItemViewModel item, BoardViewModel target, int index)
    {
        var source = Boards.FirstOrDefault(b => b.Sounds.Contains(item));
        if (source is null)
            return;
        if (source == target)
        {
            var from = source.Sounds.IndexOf(item);
            index = Math.Clamp(index > from ? index - 1 : index, 0, source.Sounds.Count - 1);
            if (index != from)
                source.Sounds.Move(from, index);
            return;
        }
        if (target.Sounds.Any(s => string.Equals(s.Path, item.Path, StringComparison.OrdinalIgnoreCase)))
        {
            ShowNotice($"“{item.Name}” zaten “{target.Name}” listesinde");
            return;
        }
        source.Sounds.Remove(item);
        target.Sounds.Insert(Math.Clamp(index, 0, target.Sounds.Count), item);
        ShowNotice($"“{item.Name}” → {target.Name}");
    }

    [RelayCommand]
    private void ShowInFolder(SoundItemViewModel? item)
    {
        if (item is null)
            return;
        try
        {
            if (File.Exists(item.Path))
                System.Diagnostics.Process.Start("explorer.exe", $"/select,\"{item.Path}\"");
            else
                ShowNotice("Dosya bulunamadı");
        }
        catch (Exception ex)
        {
            Log.Warn("Explorer could not be opened", ex);
        }
    }

    [RelayCommand]
    private void OpenDataFolder()
    {
        try
        {
            Directory.CreateDirectory(_store.Directory);
            System.Diagnostics.Process.Start("explorer.exe", $"\"{_store.Directory}\"");
        }
        catch (Exception ex)
        {
            Log.Warn("Explorer could not be opened", ex);
        }
    }

    // ---- Hotkeys -----------------------------------------------------------------------

    [RelayCommand]
    private void CaptureSoundHotkey(SoundItemViewModel? item)
    {
        if (item is null)
            return;
        BeginCapture(item.Id, binding =>
        {
            if (binding is not null)
            {
                ReleaseBinding(binding);
                item.Hotkey = binding;
            }
        });
    }

    [RelayCommand]
    private void ClearSoundHotkey(SoundItemViewModel? item)
    {
        if (item is null || !item.HasHotkey)
            return;
        item.Hotkey = null;
        ApplyHotkeys();
        Save();
    }

    [RelayCommand]
    private void CaptureWheelHotkey() => BeginCapture(WheelController.HotkeyId, binding =>
    {
        if (binding is null)
            return;
        ReleaseBinding(binding);
        Settings.WheelHotkey = binding;
    });

    [RelayCommand]
    private void CaptureStopHotkey() => BeginCapture(StopHotkeyId, binding =>
    {
        if (binding is null)
            return;
        ReleaseBinding(binding);
        Settings.StopHotkey = binding;
    });

    [RelayCommand]
    private void ClearWheelHotkey()
    {
        Settings.WheelHotkey = null;
        ApplyHotkeys();
        Save();
    }

    [RelayCommand]
    private void ClearStopHotkey()
    {
        Settings.StopHotkey = null;
        ApplyHotkeys();
        Save();
    }

    [RelayCommand]
    private void CaptureRandomHotkey() => BeginCapture(RandomHotkeyId, binding =>
    {
        if (binding is null)
            return;
        ReleaseBinding(binding);
        Settings.RandomHotkey = binding;
    });

    [RelayCommand]
    private void ClearRandomHotkey()
    {
        Settings.RandomHotkey = null;
        ApplyHotkeys();
        Save();
    }

    [RelayCommand]
    private void CaptureClipHotkey() => BeginCapture(ClipHotkeyId, binding =>
    {
        if (binding is null)
            return;
        ReleaseBinding(binding);
        Settings.ClipHotkey = binding;
        ConfigureClipRecorder();
    });

    [RelayCommand]
    private void ClearClipHotkey()
    {
        Settings.ClipHotkey = null;
        ApplyHotkeys();
        ConfigureClipRecorder();
        Save();
    }

    /// <summary>True while a hotkey is being recorded (the wheel stays closed meanwhile).</summary>
    public bool IsCapturing => _capturing is not null;

    public event Action<bool>? CapturingChanged;

    private void BeginCapture(string target, Action<HotkeyBinding?> apply, bool singleKey = false)
    {
        CancelCapture();
        _capturing = target;
        SetCapturingFlag(target, true);
        RaiseHotkeyTexts();
        CapturingChanged?.Invoke(true);
        _hotkeys.BeginCapture(binding =>
        {
            if (_capturing != target)
                return;
            _capturing = null;
            SetCapturingFlag(target, false);
            if (binding is not null)
            {
                apply(binding);
                ApplyHotkeys();
                Save();
                if (target != PttKeyCaptureId)
                {
                    var pttConflict = Settings.PttKey > 0
                        && binding.Modifiers == HotkeyModifiers.None
                        && binding.VirtualKey == Settings.PttKey;
                    ShowNotice(pttConflict
                        ? $"Kısayol: {binding} (not: Bas-Konuş tuşuyla aynı)"
                        : $"Kısayol: {binding}");
                }
            }
            RaiseHotkeyTexts();
            CapturingChanged?.Invoke(false);
        }, singleKey);
    }

    public void CancelCapture()
    {
        if (_capturing is not null)
            _hotkeys.CancelCapture();
    }

    private void SetCapturingFlag(string target, bool value)
    {
        if (_items.TryGetValue(target, out var item))
            item.IsCapturing = value;
    }

    /// <summary>A key combination does one thing only: it is taken away from whatever had it.</summary>
    private void ReleaseBinding(HotkeyBinding binding)
    {
        if (Equals(Settings.WheelHotkey, binding))
            Settings.WheelHotkey = null;
        if (Equals(Settings.StopHotkey, binding))
            Settings.StopHotkey = null;
        if (Equals(Settings.RandomHotkey, binding))
            Settings.RandomHotkey = null;
        if (Equals(Settings.ClipHotkey, binding))
            Settings.ClipHotkey = null;
        foreach (var item in _items.Values.Where(i => Equals(i.Hotkey, binding)))
            item.Hotkey = null;
    }

    private void RaiseHotkeyTexts()
    {
        OnPropertyChanged(nameof(WheelHotkeyText));
        OnPropertyChanged(nameof(StopHotkeyText));
        OnPropertyChanged(nameof(RandomHotkeyText));
        OnPropertyChanged(nameof(ClipHotkeyText));
        OnPropertyChanged(nameof(WheelHint));
        OnPropertyChanged(nameof(PttKeyText));
        OnPropertyChanged(nameof(NewPttProfileKeyText));
        OnPropertyChanged(nameof(IsCapturing));
        OnPropertyChanged(nameof(IsCapturingPtt));
    }

    /// <summary>Registers the wheel, stop, random, clip and per-sound hotkeys with the keyboard hook.</summary>
    public void ApplyHotkeys()
    {
        _hotkeys.SetBinding(WheelController.HotkeyId, Settings.WheelHotkey);
        _hotkeys.SetBinding(StopHotkeyId, Settings.StopHotkey);
        _hotkeys.SetBinding(RandomHotkeyId, Settings.RandomHotkey);
        _hotkeys.SetBinding(ClipHotkeyId, Settings.ClipEnabled ? Settings.ClipHotkey : null);
        _hotkeys.RemoveBindings(id => id.StartsWith(SoundHotkeyPrefix, StringComparison.Ordinal));
        foreach (var item in _items.Values.Where(i => i.HasHotkey))
            _hotkeys.SetBinding(SoundHotkeyPrefix + item.Id, item.Hotkey);
        RaiseHotkeyTexts();
    }

    private void OnHotkeyPressed(object? sender, HotkeyEventArgs e)
    {
        if (e.Id == StopHotkeyId)
        {
            _board.StopAll();
            NotifyOsdPlay("Tüm sesler durduruldu", "⏹");
        }
        else if (e.Id == RandomHotkeyId)
        {
            PlayRandom();
        }
        else if (e.Id == ClipHotkeyId)
        {
            _ = SaveInstantClipAsync();
        }
        else if (e.Id.StartsWith(SoundHotkeyPrefix, StringComparison.Ordinal)
                 && _items.TryGetValue(e.Id[SoundHotkeyPrefix.Length..], out var item))
        {
            if (item.HoldToPlay)
            {
                StartHoldPlay(item);
            }
            else
            {
                var wasPlaying = _board.Player.IsPlaying(item.Id);
                _board.Toggle(item.Model);
                if (!wasPlaying)
                    NotifySoundPlayed(item.Model);
            }
        }
    }

    private void OnHotkeyReleased(object? sender, HotkeyEventArgs e)
    {
        if (e.Id.StartsWith(SoundHotkeyPrefix, StringComparison.Ordinal)
            && _items.TryGetValue(e.Id[SoundHotkeyPrefix.Length..], out var item)
            && item.HoldToPlay)
        {
            StopHoldPlay(item);
        }
    }

    private void ConfigureClipRecorder() =>
        _clipRecorder?.Configure(Settings.ClipEnabled && Settings.ClipHotkey is { IsValid: true }, Settings.ClipSeconds, Settings.OutputDeviceId);

    private async Task SaveInstantClipAsync()
    {
        if (_disposed || _clipRecorder is null || !Settings.ClipEnabled)
            return;

        var clipsDir = ClipsDirectory;
        var autoTrim = Settings.ClipAutoTrimSilence;
        string? path;
        try
        {
            path = await Task.Run(() => _clipRecorder.SaveClip(clipsDir, autoTrim));
        }
        catch (Exception ex)
        {
            Log.Error("Instant clip save failed", ex);
            ShowNotice("Klip kaydedilemedi");
            return;
        }

        if (_disposed)
            return;
        if (path is null)
        {
            ShowNotice($"Son {Settings.ClipSeconds} saniyede kaydedilecek ses yok");
            return;
        }

        var (board, clipItem) = AddClipToBoardWithItem(path);
        RefreshClipStorage();
        ShowNotice($"Son {Settings.ClipSeconds} sn kaydedildi → {board.Name}", "Kırp", () => OpenTrimCommand.Execute(clipItem));
        NotifyOsdClip($"Klip kaydedildi ({Settings.ClipSeconds} sn)", "🎬");
    }

    internal BoardViewModel AddClipToBoard(string path) => AddClipToBoardWithItem(path).Board;

    internal (BoardViewModel Board, SoundItemViewModel Item) AddClipToBoardWithItem(string path)
    {
        var clipBoard = Boards.FirstOrDefault(b => b.Model.Id == Settings.ClipBoardId)
            ?? Boards.FirstOrDefault(b => string.Equals(b.Name, "Klipler", StringComparison.OrdinalIgnoreCase));
        if (clipBoard is null)
        {
            var model = new Board { Name = "Klipler", Icon = "🎬" };
            Settings.Boards.Add(model);
            clipBoard = CreateBoard(model);
            Boards.Add(clipBoard);
        }
        Settings.ClipBoardId = clipBoard.Model.Id;

        var sound = new Sound
        {
            Name = $"Klip {DateTime.Now:HH:mm:ss}",
            Icon = "🎬",
            Path = path,
        };
        var item = CreateItem(sound);
        clipBoard.InsertRange(0, new[] { item });
        _board.Cache.Enqueue(path, decode: false);
        Save();
        return (clipBoard, item);
    }

    /// <summary>The wheel switched lists: the window follows.</summary>
    public void SelectBoard(Board board)
    {
        var vm = Boards.FirstOrDefault(b => b.Model == board);
        if (vm is not null && vm != SelectedBoard)
            SelectedBoard = vm;
    }

    // ---- Helpers -----------------------------------------------------------------------

    public void ShowNotice(string text, string? actionText = null, Action? action = null)
    {
        Notice = text;
        _noticeAction = action;
        NoticeActionText = actionText;
        _noticeTimer.Stop();
        _noticeTimer.Start();
    }

    private void Save() => _store.SaveSoon();

    private BoardViewModel CreateBoard(Board board) => new(board, Save, CreateItem);

    private SoundItemViewModel CreateItem(Sound sound)
    {
        var item = new SoundItemViewModel(sound, () => Save());
        _items[sound.Id] = item;
        if (_board.Cache.TryGetDuration(sound.Path, out var d))
            item.SetDuration(d);
        return item;
    }

    private string UniqueBoardName()
    {
        var names = Boards.Select(b => b.Name).ToHashSet(StringComparer.CurrentCultureIgnoreCase);
        var name = "Yeni liste";
        for (var i = 2; names.Contains(name); i++)
            name = $"Yeni liste {i}";
        return name;
    }

    private void UpdateSoundsView()
    {
        _soundsView = CollectionViewSource.GetDefaultView(SelectedBoard.Sounds);
        _soundsView.Filter = o => o is SoundItemViewModel s && Matches(s);
        _soundsView.Refresh();
        OnPropertyChanged(nameof(SoundsView));
        OnPropertyChanged(nameof(NoResults));
    }

    private bool Matches(SoundItemViewModel s)
    {
        var q = SearchText?.Trim();
        return string.IsNullOrEmpty(q)
               || s.Name.Contains(q, StringComparison.CurrentCultureIgnoreCase)
               || (s.HotkeyText.Contains(q, StringComparison.CurrentCultureIgnoreCase) && s.HasHotkey);
    }

    private void OnDurationKnown(string path, TimeSpan? duration)
    {
        foreach (var item in _items.Values.Where(i => string.Equals(i.Path, path, StringComparison.OrdinalIgnoreCase)))
            item.SetDuration(duration);
    }

    public void SetWindowActive(bool active)
    {
        if (_windowActive == active)
            return;
        _windowActive = active;
        if (!_windowActive)
        {
            _playTimer.Stop();
            return;
        }
        if (IsPlaying || _board.Player.Playing.Count > 0)
        {
            RefreshPlaying();
            if (IsPlaying)
                _playTimer.Start();
        }
    }

    private void OnPlayingChanged()
    {
        RefreshPlaying();
        if (IsPlaying && _windowActive)
            _playTimer.Start();
        else
            _playTimer.Stop();
    }

    /// <summary>Updates the seek preview while the user drags the bottom progress bar.</summary>
    public void PreviewSeek(double fraction)
    {
        var playing = _board.Player.Playing;
        if (playing.Count == 0)
        {
            _isSeeking = false;
            return;
        }
        _isSeeking = true;
        var latest = playing[^1];
        var f = Math.Clamp(fraction, 0, 1);
        NowPlayingProgress = f;
        NowPlayingTime = $"{ToClock(latest.Duration * f)} / {ToClock(latest.Duration)}";
    }

    /// <summary>Seeks the active sound to <paramref name="fraction"/> (0..1) when the user releases or clicks.</summary>
    public void CommitSeek(double fraction)
    {
        _isSeeking = false;
        var playing = _board.Player.Playing;
        if (playing.Count == 0)
        {
            RefreshPlaying();
            return;
        }
        var latest = playing[^1];
        var f = Math.Clamp(fraction, 0, 0.999);
        latest.Seek(f);
        NowPlayingProgress = f;
        NowPlayingTime = $"{ToClock(latest.Duration * f)} / {ToClock(latest.Duration)}";
        if (_items.TryGetValue(latest.SoundId, out var item))
            item.Progress = f;
    }

    public void CancelSeek()
    {
        if (!_isSeeking)
            return;
        _isSeeking = false;
        RefreshPlaying();
    }

    /// <summary>Updates the playing bar and the active row states (only while visible and something plays).</summary>
    private void RefreshPlaying()
    {
        RefreshPreview();
        var playing = _board.Player.Playing;
        var latest = playing.Count > 0 ? playing[^1] : null;
        IsPlaying = latest is not null;
        PlayingCount = playing.Count;
        if (latest is not null)
        {
            NowPlayingName = playing.Count > 1 ? $"{latest.Name}  +{playing.Count - 1}" : latest.Name;
            NowPlayingIcon = _items.TryGetValue(latest.SoundId, out var li) ? li.Icon : null;
            if (!_isSeeking)
            {
                NowPlayingProgress = latest.Progress;
                NowPlayingTime = $"{ToClock(latest.Duration * latest.Progress)} / {ToClock(latest.Duration)}";
            }
        }
        else
        {
            _isSeeking = false;
            NowPlayingProgress = 0;
        }

        _progressScratch.Clear();
        foreach (var p in playing)
            _progressScratch[p.SoundId] = p.Progress;

        _endedScratch.Clear();
        foreach (var id in _activeSoundIds)
        {
            if (!_progressScratch.ContainsKey(id))
                _endedScratch.Add(id);
        }
        foreach (var id in _endedScratch)
        {
            _activeSoundIds.Remove(id);
            if (_items.TryGetValue(id, out var stopped))
            {
                stopped.IsPlaying = false;
                stopped.Progress = 0;
            }
        }

        foreach (var (id, value) in _progressScratch)
        {
            _activeSoundIds.Add(id);
            if (_items.TryGetValue(id, out var item))
            {
                if (!item.IsPlaying)
                    item.IsPlaying = true;
                item.Progress = value;
            }
        }
    }

    private static string ToClock(TimeSpan t) => t.ToString(t.TotalHours >= 1 ? @"h\:mm\:ss" : @"m\:ss");

    private void ApplyAccent()
    {
        foreach (var swatch in AccentSwatches)
            swatch.IsSelected = string.Equals(swatch.Color, Settings.AccentColor, StringComparison.OrdinalIgnoreCase);

        if (Application.Current is null)
            return;
        Color color;
        try
        {
            color = (Color)ColorConverter.ConvertFromString(Settings.AccentColor);
        }
        catch (FormatException)
        {
            color = (Color)ColorConverter.ConvertFromString("#22C55E");
        }
        var res = Application.Current.Resources;
        res["AccentColor"] = color;
        res["AccentBrush"] = Frozen(new SolidColorBrush(color));
        res["AccentSoftBrush"] = Frozen(new SolidColorBrush(Color.FromArgb(0x33, color.R, color.G, color.B)));
        res["AccentFaintBrush"] = Frozen(new SolidColorBrush(Color.FromArgb(0x1A, color.R, color.G, color.B)));
        // Accent text and hovers: a lighter shade on dark, a darker one on light (readable on both).
        res["AccentHoverBrush"] = Frozen(new SolidColorBrush(ThemeManager.IsLight ? Darken(color, 0.22) : Lighten(color, 0.12)));
    }

    private static SolidColorBrush Frozen(SolidColorBrush b)
    {
        b.Freeze();
        return b;
    }

    private static Color Darken(Color c, double amount) => Color.FromRgb(
        (byte)(c.R * (1 - amount)), (byte)(c.G * (1 - amount)), (byte)(c.B * (1 - amount)));

    private static Color Lighten(Color c, double amount) => Color.FromRgb(
        (byte)(c.R + (255 - c.R) * amount), (byte)(c.G + (255 - c.G) * amount), (byte)(c.B + (255 - c.B) * amount));

    private void RefreshDevicesAsync()
    {
        var gen = ++_devicesGen;
        var savedId = Settings.OutputDeviceId;
        Task.Run(() =>
        {
            var list = new List<DeviceOption> { new(null, "Windows varsayılanı") };
            try
            {
                using var enumerator = new MMDeviceEnumerator();
                foreach (var d in enumerator.EnumerateAudioEndPoints(DataFlow.Render, DeviceState.Active))
                {
                    using (d)
                        list.Add(new DeviceOption(d.ID, d.FriendlyName));
                }
            }
            catch (Exception ex)
            {
                Log.Warn("Output devices could not be listed", ex);
            }
            var current = list.FirstOrDefault(d => d.Id == savedId);
            if (current is null)
            {
                current = new DeviceOption(savedId, "Bağlı olmayan cihaz");
                list.Add(current);
            }
            return (list, current);
        }).ContinueWith(t => _dispatcher.BeginInvoke(() =>
        {
            if (_disposed || gen != _devicesGen || t.IsFaulted)
                return;
            var (list, current) = t.Result;
            Devices.Clear();
            foreach (var d in list)
                Devices.Add(d);
#pragma warning disable MVVMTK0034 // set without saving: it is what is stored already
            _selectedDevice = current;
#pragma warning restore MVVMTK0034
            OnPropertyChanged(nameof(SelectedDevice));
        }), TaskScheduler.Default);
    }
}

public sealed partial class AccentSwatch(string color) : ObservableObject
{
    public string Color { get; } = color;

    [ObservableProperty]
    private bool _isSelected;
}
