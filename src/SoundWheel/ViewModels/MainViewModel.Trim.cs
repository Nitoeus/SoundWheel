using CommunityToolkit.Mvvm.ComponentModel;
using CommunityToolkit.Mvvm.Input;
using SoundWheel.Services.Audio;

namespace SoundWheel.ViewModels;

/// <summary>The cut ("Kes") dialog.</summary>
public sealed partial class MainViewModel
{
    private PlayingSound? _preview;
    private int _previewStartMs;

    /// <summary>The open cut dialog, or null.</summary>
    [ObservableProperty]
    private TrimViewModel? _trim;

    [RelayCommand]
    private void OpenTrim(SoundItemViewModel? item)
    {
        if (item is null)
            return;
        CloseTrim();
        var trim = new TrimViewModel(item);
        Trim = trim;
        var hasLoaded = _board.Cache.TryGetLoaded(item.Path, out var loaded);
        if (hasLoaded && loaded is null)
        {
            trim.Load(null);
            ShowNotice($"“{item.Name}” okunamadı");
            return;
        }
        Task.Run(() =>
        {
            var sound = hasLoaded ? loaded : _board.Cache.Get(item.Path);
            var peaks = sound is null ? null : Controls.TrimEditor.ComputePeaks(sound.Samples, 600);
            return (sound, peaks);
        }).ContinueWith(t => _dispatcher.BeginInvoke(() =>
        {
            if (Trim != trim || t.IsFaulted)
                return;
            var (sound, peaks) = t.Result;
            trim.Load(sound, peaks);
            if (sound is null)
                ShowNotice($"“{item.Name}” okunamadı");
        }), TaskScheduler.Default);
    }

    /// <summary>Plays the part between the handles (headphones only); again: stop.</summary>
    [RelayCommand]
    private void TrimPreview()
    {
        if (Trim is not { Sound: { } sound } trim)
            return;
        if (_preview is { IsFinished: false })
        {
            StopPreview();
            return;
        }
        _previewStartMs = trim.StartMs;
        _preview = _board.Preview(trim.Item.Model, sound, trim.StartMs, trim.EndMs);
        trim.IsPreviewing = _preview is not null;
    }

    [RelayCommand]
    private void TrimReset() => Trim?.Reset();

    [RelayCommand]
    private void TrimApply()
    {
        if (Trim is not { IsReady: true } trim)
            return;
        trim.Item.SetTrim(trim.StartMs, trim.EndMs);
        ShowNotice(trim.IsCut ? $"“{trim.Item.Name}” kesildi · {trim.LengthText}" : $"“{trim.Item.Name}” tam uzunlukta çalacak");
        CloseTrim();
    }

    [RelayCommand]
    private void CloseTrim()
    {
        StopPreview();
        Trim = null;
    }

    private void StopPreview()
    {
        _preview?.Stop();
        _preview = null;
        if (Trim is { } trim)
        {
            trim.IsPreviewing = false;
            trim.Playhead = -1;
        }
    }

    /// <summary>Moves the playhead of the preview (called with the playing bar refresh).</summary>
    private void RefreshPreview()
    {
        if (Trim is not { } trim || _preview is null)
            return;
        if (_preview.IsFinished)
        {
            _preview = null;
            trim.IsPreviewing = false;
            trim.Playhead = -1;
            return;
        }
        var total = trim.FileDuration.TotalMilliseconds;
        if (total <= 0)
            return;
        trim.Playhead = (_previewStartMs + _preview.Progress * _preview.Duration.TotalMilliseconds) / total;
    }
}
