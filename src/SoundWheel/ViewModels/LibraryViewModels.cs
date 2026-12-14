using System.Collections.ObjectModel;
using CommunityToolkit.Mvvm.ComponentModel;
using SoundWheel.Models;

namespace SoundWheel.ViewModels;

/// <summary>Something with an emoji the picker can set (a sound or a list).</summary>
public interface IHasIcon
{
    string? Icon { get; set; }
}

/// <summary>One row of the sound list.</summary>
public sealed partial class SoundItemViewModel : ObservableObject, IHasIcon
{
    private readonly Action _changed;

    public SoundItemViewModel(Sound model, Action changed)
    {
        Model = model;
        _changed = changed;
    }

    public Sound Model { get; }

    public string Id => Model.Id;

    public string Path => Model.Path;

    public void SetPath(string newPath)
    {
        if (string.Equals(Model.Path, newPath, StringComparison.OrdinalIgnoreCase))
            return;
        Model.Path = newPath;
        OnPropertyChanged(nameof(Path));
        IsMissing = false;
        _changed();
    }

    public bool HasVariants => Model.HasVariants;

    public int VariantCount => Model.Variants?.Count ?? 0;

    public string VariantBadgeText => HasVariants ? $"+{VariantCount}" : string.Empty;

    public void SetVariants(List<string>? variants)
    {
        Model.Variants = variants;
        Model.Normalize();
        OnPropertyChanged(nameof(HasVariants));
        OnPropertyChanged(nameof(VariantCount));
        OnPropertyChanged(nameof(VariantBadgeText));
        _changed();
    }

    public string Name
    {
        get => Model.Name;
        set
        {
            var name = (value ?? string.Empty).Trim();
            if (name.Length == 0)
                name = System.IO.Path.GetFileNameWithoutExtension(Model.Path);
            if (name == Model.Name)
                return;
            Model.Name = name;
            OnPropertyChanged();
            _changed();
        }
    }

    public string? Icon
    {
        get => Model.Icon;
        set
        {
            var icon = string.IsNullOrWhiteSpace(value) ? null : value.Trim();
            if (icon == Model.Icon)
                return;
            Model.Icon = icon;
            OnPropertyChanged();
            OnPropertyChanged(nameof(HasIcon));
            _changed();
        }
    }

    public bool HasIcon => Model.Icon is not null;

    /// <summary>Percent 0..100.</summary>
    public int Volume
    {
        get => Model.Volume;
        set
        {
            value = Math.Clamp(value, 0, Sound.MaxVolume);
            if (value == Model.Volume)
                return;
            Model.Volume = value;
            OnPropertyChanged();
            OnPropertyChanged(nameof(VolumeText));
            _changed();
        }
    }

    public string VolumeText => $"{Model.Volume}%";

    public bool IsTrimmed => Model.IsTrimmed;

    /// <summary>Length of the whole file (null until known or when unreadable).</summary>
    public TimeSpan? FileDuration { get; private set; }

    /// <summary>Sets the part that plays (ms; end 0 = to the end of the file).</summary>
    public void SetTrim(int startMs, int endMs)
    {
        Model.TrimStartMs = Math.Max(0, startMs);
        Model.TrimEndMs = endMs > Model.TrimStartMs ? endMs : 0;
        OnPropertyChanged(nameof(IsTrimmed));
        UpdateDurationText();
        _changed();
    }

    public HotkeyBinding? Hotkey
    {
        get => Model.Hotkey;
        set
        {
            if (Equals(value, Model.Hotkey))
                return;
            Model.Hotkey = value;
            OnPropertyChanged();
            OnPropertyChanged(nameof(HotkeyText));
            OnPropertyChanged(nameof(HasHotkey));
        }
    }

    public bool HasHotkey => Model.Hotkey is not null;

    public string HotkeyText => IsCapturing
        ? Services.LocalizationManager.T("Tuşa bas…", "Press key…")
        : Model.Hotkey?.ToString() ?? Services.LocalizationManager.T("Kısayol ata", "Set key");

    public void RefreshLocalizedTexts() => OnPropertyChanged(nameof(HotkeyText));

    public bool Loop
    {
        get => Model.Loop;
        set
        {
            if (value == Model.Loop)
                return;
            Model.Loop = value;
            OnPropertyChanged();
            _changed();
        }
    }

    public float Speed
    {
        get => Model.Speed;
        set
        {
            value = float.IsFinite(value) ? Math.Clamp((float)Math.Round(value, 2), 0.5f, 2.0f) : 1.0f;
            if (Math.Abs(value - Model.Speed) < 0.005f)
                return;
            Model.Speed = value;
            OnPropertyChanged();
            OnPropertyChanged(nameof(IsSpeedChanged));
            OnPropertyChanged(nameof(SpeedText));
            _changed();
        }
    }

    public bool IsSpeedChanged => Model.IsSpeedChanged;

    public string SpeedText => $"{Model.Speed:0.##}x";

    public bool HoldToPlay
    {
        get => Model.HoldToPlay;
        set
        {
            if (value == Model.HoldToPlay)
                return;
            Model.HoldToPlay = value;
            OnPropertyChanged();
            _changed();
        }
    }

    /// <summary>1-based position in the list.</summary>
    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(OnWheel))]
    private int _number;

    /// <summary>The first 12 sounds of a list are on the wheel.</summary>
    public bool OnWheel => Number <= AppSettings.MaxWheelSlices;

    [ObservableProperty]
    private string _durationText = "";

    /// <summary>The file is missing or could not be read.</summary>
    [ObservableProperty]
    private bool _isMissing;

    [ObservableProperty]
    private bool _isPlaying;

    [ObservableProperty]
    private double _progress;

    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(HotkeyText))]
    private bool _isCapturing;

    [ObservableProperty]
    private bool _isEditing;

    public void SetDuration(TimeSpan? duration)
    {
        FileDuration = duration;
        IsMissing = duration is null;
        UpdateDurationText();
    }

    /// <summary>The length that plays: the trimmed part when the sound is cut.</summary>
    private void UpdateDurationText()
    {
        if (FileDuration is not { } file)
        {
            DurationText = IsMissing ? "—" : "";
            return;
        }
        var end = Model.TrimEndMs > 0 ? Math.Min(Model.TrimEndMs, file.TotalMilliseconds) : file.TotalMilliseconds;
        var length = TimeSpan.FromMilliseconds(Math.Max(0, end - Math.Min(Model.TrimStartMs, end)));
        DurationText = FormatTime(length);
    }

    internal static string FormatTime(TimeSpan t) =>
        t.TotalHours >= 1 ? t.ToString(@"h\:mm\:ss") : t.TotalSeconds < 10 ? $"{t.TotalSeconds:0.0} sn" : t.ToString(@"m\:ss");
}

/// <summary>A list of sounds in the sidebar.</summary>
public sealed partial class BoardViewModel : ObservableObject, IHasIcon
{
    private readonly Action _changed;
    private bool _suppressSync;

    public BoardViewModel(Board model, Action changed, Func<Sound, SoundItemViewModel> createItem)
    {
        Model = model;
        _changed = changed;
        Sounds = new ObservableCollection<SoundItemViewModel>(model.Sounds.Select(createItem));
        Sounds.CollectionChanged += (_, _) =>
        {
            if (!_suppressSync)
                SyncModel();
        };
        Renumber();
    }

    public void InsertRange(int index, IReadOnlyList<SoundItemViewModel> items)
    {
        if (items.Count == 0)
            return;
        _suppressSync = true;
        try
        {
            foreach (var item in items)
                Sounds.Insert(index++, item);
        }
        finally
        {
            _suppressSync = false;
        }
        SyncModel();
    }

    public Board Model { get; }

    public ObservableCollection<SoundItemViewModel> Sounds { get; }

    public string Name
    {
        get => Model.Name;
        set
        {
            var name = string.IsNullOrWhiteSpace(value) ? "Liste" : value.Trim();
            if (name == Model.Name)
                return;
            Model.Name = name;
            OnPropertyChanged();
            _changed();
        }
    }

    public string? Icon
    {
        get => Model.Icon;
        set
        {
            var icon = string.IsNullOrWhiteSpace(value) ? null : value.Trim();
            if (icon == Model.Icon)
                return;
            Model.Icon = icon;
            OnPropertyChanged();
            OnPropertyChanged(nameof(HasIcon));
            _changed();
        }
    }

    public bool HasIcon => Model.Icon is not null;

    public bool ShowOnWheel
    {
        get => Model.ShowOnWheel;
        set
        {
            if (value == Model.ShowOnWheel)
                return;
            Model.ShowOnWheel = value;
            OnPropertyChanged();
            OnPropertyChanged(nameof(WheelText));
            _changed();
        }
    }

    public string WheelText => Model.ShowOnWheel ? "ilk 12 ses çarkta" : "çarkta gösterilmiyor";

    public int Count => Sounds.Count;

    public string CountText => Sounds.Count == 0 ? "Boş" : $"{Sounds.Count} ses";

    [ObservableProperty]
    private bool _isEditing;

    /// <summary>Keeps the stored list in the order shown and renumbers the rows.</summary>
    private void SyncModel()
    {
        Model.Sounds = Sounds.Select(s => s.Model).ToList();
        Renumber();
        OnPropertyChanged(nameof(Count));
        OnPropertyChanged(nameof(CountText));
        _changed();
    }

    private void Renumber()
    {
        for (var i = 0; i < Sounds.Count; i++)
            Sounds[i].Number = i + 1;
    }
}

/// <summary>An output device in the settings.</summary>
public sealed record DeviceOption(string? Id, string Name)
{
    public override string ToString() => Name;
}
