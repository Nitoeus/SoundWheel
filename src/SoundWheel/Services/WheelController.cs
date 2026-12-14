using System.Windows;
using System.Windows.Media;
using SoundWheel.Controls;
using SoundWheel.Interop;
using SoundWheel.Models;
using SoundWheel.ViewModels;
using SoundWheel.Views;

namespace SoundWheel.Services;

/// <summary>
/// Hold the wheel hotkey → the wheel opens under the cursor with the first sounds of the
/// current list; move the mouse towards a sound; release → it plays. Mouse wheel switches
/// lists, right click cancels. Mouse input is only watched while the wheel is open.
/// </summary>
public sealed class WheelController : IDisposable
{
    public const string HotkeyId = "wheel";

    private readonly HotkeyService _hotkeys;
    private readonly SettingsStore _settings;
    private readonly WheelWindow _window;
    private readonly MouseDeltaService _mouse;
    private readonly MouseWheelHook _wheelHook;
    private readonly WheelViewModel _viewModel = new();

    private List<WheelPage> _pages = new();
    private int _page;
    private Board? _pendingBoardChange;
    private Vector _pointer;
    private bool _pointerDirty;
    private bool _rawSeen;
    private NativeMethods.POINT _origin;
    private double _originScale = 1;
    private double _maxPointerLength;
    private long _lastProgressTick;

    public WheelController(HotkeyService hotkeys, SettingsStore settings, WheelWindow window)
    {
        _hotkeys = hotkeys;
        _settings = settings;
        _window = window;
        _window.DataContext = _viewModel;
        _window.EnsureCreated();

        _mouse = new MouseDeltaService(_window.Handle);
        _mouse.Moved += OnRawMouseMoved;
        _wheelHook = new MouseWheelHook(_window.Dispatcher);
        _wheelHook.Scrolled += OnScrolled;
        _wheelHook.RightClicked += Cancel;
        _wheelHook.BlockedMouseMoved += OnBlockedMouseMoved;

        _hotkeys.Pressed += OnPressed;
        _hotkeys.Released += OnReleased;
    }

    /// <summary>Raised on the UI thread when a sound was chosen.</summary>
    public event Action<Sound>? SoundChosen;

    /// <summary>Raised when the wheel switched to another list (so the window can follow).</summary>
    public event Action<Board>? BoardChanged;

    /// <summary>Sounds playing now (sound id → 0..1), shown on the slices while open.</summary>
    public Func<IReadOnlyDictionary<string, double>>? PlayingProgress { get; set; }

    public bool IsEnabled { get; set; } = true;

    public bool IsOpen => _window.IsOpen;

    private void OnPressed(object? sender, HotkeyEventArgs e)
    {
        if (e.Id != HotkeyId || !IsEnabled || _window.IsOpen)
            return;
        var settings = _settings.Current;
        _viewModel.Load(settings);
        _pages = WheelViewModel.BuildPages(settings.Boards);
        _page = Math.Max(0, _pages.FindIndex(p => p.Board.Id == settings.SelectedBoardId));
        _pendingBoardChange = null;
        ShowPage();

        // The cursor is the reference for the fallback pointer; the wheel itself opens
        // there or in the middle of that monitor.
        _origin = ScreenHelper.GetCursorPosition();
        var (bounds, scale) = ScreenHelper.GetMonitorAt(_origin);
        _originScale = scale;
        var center = settings.WheelAtCenter
            ? new NativeMethods.POINT { X = (bounds.Left + bounds.Right) / 2, Y = (bounds.Top + bounds.Bottom) / 2 }
            : _origin;
        _pointer = default;
        _pointerDirty = false;
        _rawSeen = false;
        _maxPointerLength = settings.WheelSize * 0.35;

        var blockInput = settings.WheelBlockInput;
        _hotkeys.BlockOtherKeys = blockInput;
        _wheelHook.FrozenOrigin = _origin;
        _wheelHook.BlockAllButtons = blockInput;
        _mouse.Start();
        _wheelHook.Start();
        CompositionTarget.Rendering += OnRendering;
        // Never take foreground focus: fullscreen games treat that as Alt+Tab and minimize.
        // The low-level hooks above already swallow keys/buttons before Raw Input/DirectInput sees them.
        _window.ShowAt(center, settings.WheelSize, captureFocus: false);
    }

    private void OnReleased(object? sender, HotkeyEventArgs e)
    {
        if (e.Id != HotkeyId || !_window.IsOpen)
            return;
        var sound = _viewModel.SelectedSound;
        Close();
        if (sound is not null)
            SoundChosen?.Invoke(sound);
    }

    private void ShowPage()
    {
        if (_pages.Count == 0)
            return;
        _page = Math.Clamp(_page, 0, _pages.Count - 1);
        var current = _pages[_page];
        _viewModel.ShowBoard(current.Board, _page, _pages.Count, current.SubPage, current.SubPageCount);
        RefreshProgress(force: true);
    }

    private void OnScrolled(int notches)
    {
        if (!_window.IsOpen || _pages.Count < 2 || notches == 0)
            return;
        var prevBoardId = _pages[Math.Clamp(_page, 0, _pages.Count - 1)].Board.Id;
        var step = notches < 0 ? 1 : -1;
        _page = ((_page + step * Math.Abs(notches)) % _pages.Count + _pages.Count) % _pages.Count;
        ShowPage();
        UpdateSelection();
        _window.AnimatePageChange(step);
        if (_pages[_page].Board.Id != prevBoardId)
            _pendingBoardChange = _pages[_page].Board;
    }

    public void Cancel()
    {
        if (_window.IsOpen)
            Close();
    }

    private void Close()
    {
        CompositionTarget.Rendering -= OnRendering;
        _hotkeys.BlockOtherKeys = false;
        _wheelHook.BlockAllButtons = false;
        _mouse.Stop();
        _wheelHook.Stop();
        _window.HideAnimated();

        var board = _pendingBoardChange;
        _pendingBoardChange = null;
        if (board is not null)
            BoardChanged?.Invoke(board);
    }

    private void OnRawMouseMoved(int dx, int dy)
    {
        if (!_window.IsOpen)
            return;
        _rawSeen = true;
        _pointer = WheelGeometry.ClampLength(_pointer + new Vector(dx, dy), _maxPointerLength);
        _pointerDirty = true;
    }

    private void OnBlockedMouseMoved(int dx, int dy)
    {
        if (!_window.IsOpen || _rawSeen)
            return;
        _pointer = WheelGeometry.ClampLength(_pointer + new Vector(dx, dy) / _originScale, _maxPointerLength);
        _pointerDirty = true;
    }

    private void OnRendering(object? sender, EventArgs e)
    {
        RefreshProgress(force: false);
        if (_rawSeen)
        {
            if (_pointerDirty)
            {
                _pointerDirty = false;
                UpdateSelection();
            }
            return;
        }
        // No raw input (remote desktop, pen): use the cursor offset instead.
        var now = ScreenHelper.GetCursorPosition();
        var delta = new Vector(now.X - _origin.X, now.Y - _origin.Y) / _originScale;
        var clamped = WheelGeometry.ClampLength(delta, _maxPointerLength);
        if (clamped != _pointer)
        {
            _pointer = clamped;
            UpdateSelection();
        }
    }

    private void RefreshProgress(bool force)
    {
        if (PlayingProgress is null)
            return;
        var now = Environment.TickCount64;
        if (!force && now - _lastProgressTick < 50)
            return;
        _lastProgressTick = now;
        _viewModel.UpdateProgress(PlayingProgress());
    }

    private void UpdateSelection()
    {
        if ((_viewModel.PointerOffset - _pointer).LengthSquared >= 0.04)
            _viewModel.PointerOffset = _pointer;
        var next = WheelGeometry.HitTest(_pointer.X, _pointer.Y,
            _viewModel.Items.Count, _viewModel.DeadZoneRadius) ?? -1;
        if (_viewModel.SelectedIndex != next)
            _viewModel.SelectedIndex = next;
    }

    public void Dispose()
    {
        CompositionTarget.Rendering -= OnRendering;
        _hotkeys.BlockOtherKeys = false;
        _hotkeys.Pressed -= OnPressed;
        _hotkeys.Released -= OnReleased;
        _mouse.Dispose();
        _wheelHook.Dispose();
        _window.Close();
    }
}
