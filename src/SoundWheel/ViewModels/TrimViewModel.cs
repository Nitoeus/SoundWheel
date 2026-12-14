using CommunityToolkit.Mvvm.ComponentModel;
using SoundWheel.Services.Audio;

namespace SoundWheel.ViewModels;

/// <summary>The "cut" dialog of one sound: waveform, start and end handles, preview.</summary>
public sealed partial class TrimViewModel : ObservableObject
{
    public TrimViewModel(SoundItemViewModel item)
    {
        Item = item;
    }

    public SoundItemViewModel Item { get; }

    public string Title => Item.Name;

    /// <summary>Decoded sound (null while loading or when it could not be read).</summary>
    public CachedSound? Sound { get; private set; }

    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(IsReady))]
    private bool _isLoading = true;

    [ObservableProperty]
    private float[]? _peaks;

    /// <summary>0..1 of the file.</summary>
    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(StartText), nameof(LengthText), nameof(IsChanged), nameof(IsCut))]
    private double _start;

    /// <summary>0..1 of the file.</summary>
    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(EndText), nameof(LengthText), nameof(IsChanged), nameof(IsCut))]
    private double _end = 1;

    /// <summary>Preview position 0..1 of the file, negative when not previewing.</summary>
    [ObservableProperty]
    private double _playhead = -1;

    [ObservableProperty]
    private bool _isPreviewing;

    public bool IsReady => !IsLoading && Sound is not null;

    public TimeSpan FileDuration => Sound?.Duration ?? TimeSpan.Zero;

    public int StartMs => (int)Math.Round(Start * FileDuration.TotalMilliseconds);

    /// <summary>0 when the end handle is at the end of the file.</summary>
    public int EndMs => End >= 0.9995 ? 0 : (int)Math.Round(End * FileDuration.TotalMilliseconds);

    public string StartText => Clock(Start * FileDuration.TotalMilliseconds);

    public string EndText => Clock(End * FileDuration.TotalMilliseconds);

    public string LengthText => Clock((End - Start) * FileDuration.TotalMilliseconds);

    public string FileLengthText => Clock(FileDuration.TotalMilliseconds);

    /// <summary>Anything is cut away.</summary>
    public bool IsCut => Start > 0.0005 || End < 0.9995;

    /// <summary>Differs from what is saved.</summary>
    public bool IsChanged => Sound is not null && (Math.Abs(StartMs - Item.Model.TrimStartMs) > 1 || Math.Abs(EndMs - Item.Model.TrimEndMs) > 1);

    /// <summary>Takes the decoded sound (and optional precomputed peaks) and puts the handles where the saved cut is.</summary>
    public void Load(CachedSound? sound, float[]? precomputedPeaks = null)
    {
        Sound = sound;
        if (sound is not null)
        {
            Peaks = precomputedPeaks ?? Controls.TrimEditor.ComputePeaks(sound.Samples, 600);
            var total = sound.Duration.TotalMilliseconds;
            if (total > 0)
            {
                Start = Math.Clamp(Item.Model.TrimStartMs / total, 0, 1);
                End = Item.Model.TrimEndMs > 0 ? Math.Clamp(Item.Model.TrimEndMs / total, Start, 1) : 1;
            }
        }
        IsLoading = false;
        OnPropertyChanged(nameof(IsReady));
        OnPropertyChanged(nameof(FileLengthText));
        OnPropertyChanged(nameof(StartText));
        OnPropertyChanged(nameof(EndText));
        OnPropertyChanged(nameof(LengthText));
        OnPropertyChanged(nameof(IsChanged));
    }

    public void Reset()
    {
        Start = 0;
        End = 1;
    }

    /// <summary>Moves a handle by <paramref name="ms"/> (keyboard nudging).</summary>
    public void Nudge(bool end, double ms)
    {
        var total = FileDuration.TotalMilliseconds;
        if (total <= 0)
            return;
        var delta = ms / total;
        if (end)
            End = Math.Clamp(End + delta, Start + 0.005, 1);
        else
            Start = Math.Clamp(Start + delta, 0, End - 0.005);
    }

    private static string Clock(double ms)
    {
        var t = TimeSpan.FromMilliseconds(Math.Max(0, ms));
        return t.TotalMinutes >= 1 ? $"{(int)t.TotalMinutes}:{t.Seconds:00}.{t.Milliseconds / 10:00}" : $"{t.Seconds}.{t.Milliseconds / 10:00} sn";
    }
}
