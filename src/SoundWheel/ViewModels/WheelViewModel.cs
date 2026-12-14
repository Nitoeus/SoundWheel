using System.Windows;
using System.Windows.Media;
using CommunityToolkit.Mvvm.ComponentModel;
using SoundWheel.Controls;
using SoundWheel.Models;

namespace SoundWheel.ViewModels;

/// <summary>One wheel page: up to 12 sounds of a board.</summary>
public readonly record struct WheelPage(Board Board, int SubPage, int SubPageCount);

/// <summary>State displayed by the wheel overlay.</summary>
public sealed partial class WheelViewModel : ObservableObject
{
    [ObservableProperty] private IReadOnlyList<RadialMenuItem> _items = Array.Empty<RadialMenuItem>();
    [ObservableProperty] private int _selectedIndex = -1;
    [ObservableProperty] private Vector _pointerOffset;
    [ObservableProperty] private double _wheelSize = 520;
    [ObservableProperty] private double _wheelOpacity = 0.94;
    [ObservableProperty] private double _deadZoneRadius = 28;
    [ObservableProperty] private Brush _accentBrush = Brushes.MediumSeaGreen;
    [ObservableProperty] private string? _pageText;
    [ObservableProperty] private string? _pageIcon;
    [ObservableProperty] private int _pageIndex;
    [ObservableProperty] private int _pageCount = 1;
    [ObservableProperty] private IReadOnlyList<double> _progress = Array.Empty<double>();
    [ObservableProperty] private string _cancelText = "İptal";

    /// <summary>The sounds behind <see cref="Items"/> (null = empty slice).</summary>
    public IReadOnlyList<Sound?> Sounds { get; private set; } = Array.Empty<Sound?>();
    private string? _loadedAccentColor;

    public Sound? SelectedSound => SelectedIndex >= 0 && SelectedIndex < Sounds.Count ? Sounds[SelectedIndex] : null;

    public void Load(AppSettings settings)
    {
        WheelSize = settings.WheelSize;
        CancelText = Services.LocalizationManager.T("İptal", "Cancel");
        if (!string.Equals(_loadedAccentColor, settings.AccentColor, StringComparison.OrdinalIgnoreCase))
        {
            _loadedAccentColor = settings.AccentColor;
            AccentBrush = ParseBrush(settings.AccentColor);
        }
        SelectedIndex = -1;
        PointerOffset = default;
    }

    /// <summary>Builds all wheel pages across visible boards, splitting boards with more than 12 sounds into sub-pages.</summary>
    public static List<WheelPage> BuildPages(IReadOnlyList<Board> boards)
    {
        var visible = Board.WheelBoards(boards);
        var pages = new List<WheelPage>(visible.Count);
        foreach (var b in visible)
        {
            var subCount = Math.Max(1, (b.Sounds.Count + AppSettings.MaxWheelSlices - 1) / AppSettings.MaxWheelSlices);
            for (var p = 0; p < subCount; p++)
                pages.Add(new WheelPage(b, p, subCount));
        }
        return pages;
    }

    /// <summary>Shows one page (up to 12 sounds) of <paramref name="board"/> (at least 4 slices).</summary>
    public void ShowBoard(Board board, int index, int count, int subPage = 0, int subPageCount = 1)
    {
        var sounds = board.Sounds.Skip(subPage * AppSettings.MaxWheelSlices).Take(AppSettings.MaxWheelSlices).Cast<Sound?>().ToList();
        while (sounds.Count < 4)
            sounds.Add(null);
        Sounds = sounds;
        var next = sounds.Select(s => s is null
            ? new RadialMenuItem(string.Empty, null, true)
            : new RadialMenuItem(s.Name, s.Icon, false)).ToArray();
        if (!Items.SequenceEqual(next))
            Items = next;
        if (Progress.Count > 0)
            Progress = Array.Empty<double>();
        PageIndex = index;
        PageCount = count;
        PageIcon = board.Icon;
        PageText = subPageCount > 1
            ? $"{board.Name} ({subPage + 1}/{subPageCount})"
            : (count > 1 ? board.Name : null);
    }

    /// <summary>Takes the progress of the sounds playing now (sound id → 0..1).</summary>
    public void UpdateProgress(IReadOnlyDictionary<string, double> playing)
    {
        if (playing.Count == 0)
        {
            if (Progress.Count > 0)
                Progress = Array.Empty<double>();
            return;
        }

        var values = new double[Sounds.Count];
        var any = false;
        for (var i = 0; i < Sounds.Count; i++)
        {
            if (Sounds[i] is { } s && playing.TryGetValue(s.Id, out var p))
            {
                values[i] = Math.Max(p, 0.01);
                any = true;
            }
        }
        if (any)
            Progress = values;
        else if (Progress.Count > 0)
            Progress = Array.Empty<double>();
    }

    internal static Brush ParseBrush(string? color)
    {
        try
        {
            if (!string.IsNullOrWhiteSpace(color) && ColorConverter.ConvertFromString(color) is Color c)
            {
                var brush = new SolidColorBrush(c);
                brush.Freeze();
                return brush;
            }
        }
        catch (FormatException)
        {
        }
        return Brushes.MediumSeaGreen;
    }
}
