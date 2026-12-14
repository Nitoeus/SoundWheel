using System.ComponentModel;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Controls.Primitives;
using System.Windows.Documents;
using System.Windows.Input;
using System.Windows.Media;
using System.Windows.Media.Animation;
using Microsoft.Win32;
using SoundWheel.Controls;
using SoundWheel.Interop;
using SoundWheel.Services;
using SoundWheel.Services.Audio;
using SoundWheel.ViewModels;

namespace SoundWheel.Views;

public partial class MainWindow : Window
{
    private const string SoundDragFormat = "SoundWheel.Sound";
    private const string BoardDragFormat = "SoundWheel.Board";

    private readonly MainViewModel _vm;
    private Point _dragStart;
    private SoundItemViewModel? _dragItem;
    private Point _boardDragStart;
    private BoardViewModel? _dragBoard;
    private DropIndicatorAdorner? _soundDropIndicator;
    private DropIndicatorAdorner? _boardDropIndicator;
    private bool _isSeeking;
    private SoundItemViewModel? _holdingPlayItem;
    private System.Windows.Threading.DispatcherTimer? _emojiSearchTimer;

    public MainWindow(MainViewModel vm)
    {
        InitializeComponent();
        _vm = vm;
        DataContext = vm;
        ApplyTitleBar();
        Services.ThemeManager.Changed += ApplyTitleBar;
        Closed += (_, _) => Services.ThemeManager.Changed -= ApplyTitleBar;
        IsVisibleChanged += (_, _) => UpdateWindowActivity();
        StateChanged += (_, _) => UpdateWindowActivity();
        vm.PropertyChanged += OnViewModelPropertyChanged;
    }

    private void UpdateWindowActivity() => _vm.SetWindowActive(IsVisible && WindowState != WindowState.Minimized);

    private void ApplyTitleBar()
    {
        var light = Services.ThemeManager.IsLight;
        DwmHelper.ApplyTitleBar(this, !light, (Color)FindResource("WindowColor"),
            light ? Color.FromRgb(0xE1, 0xE1, 0xE9) : Color.FromRgb(0x26, 0x26, 0x32));
    }

    /// <summary>Set when the app really exits, so closing is not turned into hiding.</summary>
    public bool AllowClose { get; set; }

    /// <summary>The close button was pressed and the window went to the tray.</summary>
    public event Action? HiddenToTray;

    public void ShowFromTray()
    {
        if (!IsVisible)
            Show();
        if (WindowState == WindowState.Minimized)
            WindowState = WindowState.Normal;
        Activate();
    }

    protected override void OnClosing(CancelEventArgs e)
    {
        if (!AllowClose && _vm.CloseToTray)
        {
            e.Cancel = true;
            _vm.IsSettingsOpen = false;
            Hide();
            HiddenToTray?.Invoke();
            return;
        }
        base.OnClosing(e);
    }

    private void OnViewModelPropertyChanged(object? sender, PropertyChangedEventArgs e)
    {
        if (e.PropertyName == nameof(MainViewModel.IsSettingsOpen) && _vm.IsSettingsOpen)
        {
            SettingsSlide.BeginAnimation(TranslateTransform.YProperty,
                new DoubleAnimation(18, 0, TimeSpan.FromMilliseconds(180)) { EasingFunction = new CubicEase { EasingMode = EasingMode.EaseOut } });
            SettingsPanel.BeginAnimation(OpacityProperty, new DoubleAnimation(0, 1, TimeSpan.FromMilliseconds(160)));
        }
    }

    // ---- Keyboard ----------------------------------------------------------------------

    private void Window_PreviewKeyDown(object sender, KeyEventArgs e)
    {
        if (_vm.IsCapturing)
            return; // the key goes to the hotkey being recorded
        if (_vm.Trim is { } trim)
        {
            HandleTrimKey(trim, e);
            return;
        }
        if (e.Key == Key.K && Keyboard.Modifiers == ModifierKeys.Control && SoundList.SelectedItem is SoundItemViewModel selected)
        {
            _vm.OpenTrimCommand.Execute(selected);
            e.Handled = true;
            return;
        }
        if (e.Key == Key.F && Keyboard.Modifiers == ModifierKeys.Control)
        {
            SearchBox.Focus();
            SearchBox.SelectAll();
            e.Handled = true;
        }
        else if (e.Key == Key.Escape)
        {
            if (_vm.IsSettingsOpen)
                _vm.IsSettingsOpen = false;
            else if (_vm.IsSearching)
                _vm.SearchText = string.Empty;
            else
                return;
            e.Handled = true;
        }
    }

    private void Window_PreviewMouseDown(object sender, MouseButtonEventArgs e)
    {
        if (!_vm.IsCapturing)
            return;
        if (_vm.IsCapturingPtt || _vm.IsCapturingPttProfileKey)
        {
            var vk = e.ChangedButton switch
            {
                MouseButton.Middle => NativeMethods.VK_MBUTTON,
                MouseButton.XButton1 => NativeMethods.VK_XBUTTON1,
                MouseButton.XButton2 => NativeMethods.VK_XBUTTON2,
                _ => 0,
            };
            if (vk != 0)
            {
                _vm.CompletePttMouseCapture(vk);
                e.Handled = true;
                return;
            }
        }
        _vm.CancelCapture();
        if (e.ChangedButton == MouseButton.Left)
            e.Handled = true;
    }

    /// <summary>Keys of the cut dialog: Space listen, arrows nudge, Enter save, Esc close.</summary>
    private void HandleTrimKey(TrimViewModel trim, KeyEventArgs e)
    {
        var step = Keyboard.Modifiers.HasFlag(ModifierKeys.Control) ? 100 : 10;
        var end = Keyboard.Modifiers.HasFlag(ModifierKeys.Shift);
        switch (e.Key)
        {
            case Key.Escape:
                _vm.CloseTrimCommand.Execute(null);
                break;
            case Key.Enter:
                _vm.TrimApplyCommand.Execute(null);
                break;
            case Key.Space:
                _vm.TrimPreviewCommand.Execute(null);
                break;
            case Key.Left:
                trim.Nudge(end, -step);
                break;
            case Key.Right:
                trim.Nudge(end, step);
                break;
            default:
                return;
        }
        e.Handled = true;
    }

    private void TrimScrim_MouseDown(object sender, MouseButtonEventArgs e) => _vm.CloseTrimCommand.Execute(null);

    private void Trim_Click(object sender, RoutedEventArgs e) => _vm.OpenTrimCommand.Execute(ItemOf(sender));

    private void SoundList_KeyDown(object sender, KeyEventArgs e)
    {
        if (SoundList.SelectedItem is not SoundItemViewModel item || e.OriginalSource is TextBox)
            return;
        switch (e.Key)
        {
            case Key.Enter:
            case Key.Space:
                _vm.TogglePlayCommand.Execute(item);
                break;
            case Key.Delete:
                _vm.RemoveSoundCommand.Execute(item);
                break;
            case Key.F2:
                item.IsEditing = true;
                break;
            default:
                return;
        }
        e.Handled = true;
    }

    private void TitleBox_KeyDown(object sender, KeyEventArgs e)
    {
        if (e.Key is Key.Enter or Key.Escape && sender is TextBox box)
        {
            var binding = box.GetBindingExpression(TextBox.TextProperty);
            if (e.Key == Key.Enter)
                binding?.UpdateSource();
            else
                binding?.UpdateTarget();
            SoundList.Focus();
            e.Handled = true;
        }
    }

    // ---- Adding sounds -----------------------------------------------------------------

    private void AddFiles_Click(object sender, RoutedEventArgs e)
    {
        var patterns = string.Join(";", SoundCache.Extensions.Select(x => "*" + x));
        var dialog = new OpenFileDialog
        {
            Title = "Ses ekle",
            Multiselect = true,
            Filter = $"Ses dosyaları ({patterns.Replace(";", ", ")})|{patterns}|Tüm dosyalar|*.*",
        };
        if (dialog.ShowDialog(this) == true)
            _vm.AddFiles(dialog.FileNames);
    }

    private void AddFolder_Click(object sender, RoutedEventArgs e)
    {
        var dialog = new OpenFolderDialog { Title = "Klasördeki bütün sesleri ekle", Multiselect = true };
        if (dialog.ShowDialog(this) == true)
            _vm.AddFiles(dialog.FolderNames);
    }

    private void Window_DragOver(object sender, DragEventArgs e)
    {
        if (e.Data.GetDataPresent(DataFormats.FileDrop))
        {
            e.Effects = DragDropEffects.Copy;
            DropOverlay.Visibility = Visibility.Visible;
        }
        else if (!e.Data.GetDataPresent(SoundDragFormat) && !e.Data.GetDataPresent(BoardDragFormat))
        {
            e.Effects = DragDropEffects.None;
        }
        e.Handled = true;
    }

    private void Window_DragLeave(object sender, DragEventArgs e)
    {
        // DragLeave also fires when moving between child elements: hide only when really outside.
        var p = e.GetPosition(this);
        if (p.X <= 0 || p.Y <= 0 || p.X >= ActualWidth || p.Y >= ActualHeight)
        {
            DropOverlay.Visibility = Visibility.Collapsed;
            ClearDropIndicators();
        }
    }

    private void Window_Drop(object sender, DragEventArgs e)
    {
        DropOverlay.Visibility = Visibility.Collapsed;
        ClearDropIndicators();
        if (e.Data.GetData(DataFormats.FileDrop) is string[] files)
        {
            Activate();
            _vm.AddFiles(files);
            e.Handled = true;
        }
    }

    // ---- Rows: play, reorder -----------------------------------------------------------

    private void Row_DoubleClick(object sender, MouseButtonEventArgs e)
    {
        if (e.ChangedButton != MouseButton.Left || IsInsideControl(e.OriginalSource as DependencyObject))
            return;
        if (sender is ListBoxItem { DataContext: SoundItemViewModel item })
        {
            _vm.PlayCommand.Execute(item);
            e.Handled = true;
        }
    }

    private void SoundList_PreviewMouseLeftButtonDown(object sender, MouseButtonEventArgs e)
    {
        _dragItem = null;
        if (IsInsideControl(e.OriginalSource as DependencyObject))
            return;
        if (FindAncestor<ListBoxItem>(e.OriginalSource as DependencyObject) is { DataContext: SoundItemViewModel item })
        {
            _dragItem = item;
            _dragStart = e.GetPosition(SoundList);
        }
    }

    private void SoundList_PreviewMouseMove(object sender, MouseEventArgs e)
    {
        if (_dragItem is null || e.LeftButton != MouseButtonState.Pressed)
        {
            _dragItem = null;
            return;
        }
        var delta = e.GetPosition(SoundList) - _dragStart;
        if (Math.Abs(delta.X) < SystemParameters.MinimumHorizontalDragDistance * 2
            && Math.Abs(delta.Y) < SystemParameters.MinimumVerticalDragDistance * 2)
            return;
        var item = _dragItem;
        _dragItem = null;
        try
        {
            DragDrop.DoDragDrop(SoundList, new DataObject(SoundDragFormat, item), DragDropEffects.Move);
        }
        finally
        {
            ClearDropIndicators();
        }
    }

    private void SoundList_DragOver(object sender, DragEventArgs e)
    {
        if (e.Data.GetDataPresent(SoundDragFormat))
        {
            e.Effects = _vm.IsSearching ? DragDropEffects.None : DragDropEffects.Move;
            if (_vm.IsSearching)
                _soundDropIndicator?.Hide();
            else
                UpdateSoundDropLine(e);
            AutoScroll(e);
            e.Handled = true;
        }
    }

    private void SoundList_DragLeave(object sender, DragEventArgs e)
    {
        var p = e.GetPosition(SoundList);
        if (p.X <= 0 || p.Y <= 0 || p.X >= SoundList.ActualWidth || p.Y >= SoundList.ActualHeight)
            _soundDropIndicator?.Hide();
    }

    private void SoundList_Drop(object sender, DragEventArgs e)
    {
        ClearDropIndicators();
        if (e.Data.GetData(SoundDragFormat) is SoundItemViewModel item)
        {
            if (!_vm.IsSearching)
                _vm.MoveSound(item, _vm.SelectedBoard, DropIndex(e));
            e.Handled = true;
        }
        else if (e.Data.GetData(DataFormats.FileDrop) is string[] files)
        {
            DropOverlay.Visibility = Visibility.Collapsed;
            Activate();
            _vm.AddFiles(files, insertAt: _vm.IsSearching ? -1 : DropIndex(e));
            e.Handled = true;
        }
    }

    /// <summary>Index in the list where something dropped at the pointer goes (before or after the row under it).</summary>
    private int DropIndex(DragEventArgs e)
    {
        if (FindAncestor<ListBoxItem>(e.OriginalSource as DependencyObject) is { DataContext: SoundItemViewModel target } row)
        {
            var index = _vm.SelectedBoard.Sounds.IndexOf(target);
            return e.GetPosition(row).Y > row.ActualHeight / 2 ? index + 1 : index;
        }
        return _vm.SelectedBoard.Sounds.Count;
    }

    private void AutoScroll(DragEventArgs e)
    {
        if (FindChild<ScrollViewer>(SoundList) is not { } scroll)
            return;
        var y = e.GetPosition(SoundList).Y;
        if (y < 40)
            scroll.ScrollToVerticalOffset(scroll.VerticalOffset - 12);
        else if (y > SoundList.ActualHeight - 40)
            scroll.ScrollToVerticalOffset(scroll.VerticalOffset + 12);
    }

    private void BoardList_PreviewMouseLeftButtonDown(object sender, MouseButtonEventArgs e)
    {
        _dragBoard = null;
        if (IsInsideControl(e.OriginalSource as DependencyObject))
            return;
        if (FindAncestor<ListBoxItem>(e.OriginalSource as DependencyObject) is { DataContext: BoardViewModel { IsEditing: false } board })
        {
            _dragBoard = board;
            _boardDragStart = e.GetPosition(BoardList);
        }
    }

    private void BoardList_PreviewMouseMove(object sender, MouseEventArgs e)
    {
        if (_dragBoard is null || e.LeftButton != MouseButtonState.Pressed)
        {
            _dragBoard = null;
            return;
        }
        var delta = e.GetPosition(BoardList) - _boardDragStart;
        if (Math.Abs(delta.X) < SystemParameters.MinimumHorizontalDragDistance * 2
            && Math.Abs(delta.Y) < SystemParameters.MinimumVerticalDragDistance * 2)
            return;
        var board = _dragBoard;
        _dragBoard = null;
        try
        {
            DragDrop.DoDragDrop(BoardList, new DataObject(BoardDragFormat, board), DragDropEffects.Move);
        }
        finally
        {
            ClearDropIndicators();
        }
    }

    private void BoardList_DragOver(object sender, DragEventArgs e)
    {
        if (e.Data.GetDataPresent(BoardDragFormat))
        {
            e.Effects = DragDropEffects.Move;
            UpdateBoardDropLine(e);
            e.Handled = true;
        }
    }

    private void BoardList_DragLeave(object sender, DragEventArgs e)
    {
        var p = e.GetPosition(BoardList);
        if (p.X <= 0 || p.Y <= 0 || p.X >= BoardList.ActualWidth || p.Y >= BoardList.ActualHeight)
            _boardDropIndicator?.Hide();
    }

    private void BoardList_Drop(object sender, DragEventArgs e)
    {
        ClearDropIndicators();
        if (e.Data.GetData(BoardDragFormat) is BoardViewModel dragged)
        {
            _vm.MoveBoard(dragged, _vm.Boards.Count);
            e.Handled = true;
        }
    }

    private void BoardList_KeyDown(object sender, KeyEventArgs e)
    {
        if (e.Key == Key.F2 && e.OriginalSource is not TextBox && BoardList.SelectedItem is BoardViewModel board)
        {
            board.IsEditing = true;
            e.Handled = true;
        }
    }

    private void Board_DragOver(object sender, DragEventArgs e)
    {
        if (sender is not ListBoxItem { DataContext: BoardViewModel board } row)
            return;
        if (e.Data.GetDataPresent(BoardDragFormat))
        {
            e.Effects = DragDropEffects.Move;
            UpdateBoardDropLine(e, row);
            e.Handled = true;
        }
        else if (e.Data.GetDataPresent(SoundDragFormat) || e.Data.GetDataPresent(DataFormats.FileDrop))
        {
            var canDrop = !e.Data.GetDataPresent(SoundDragFormat) || board != _vm.SelectedBoard;
            e.Effects = !canDrop
                ? DragDropEffects.None
                : e.Data.GetDataPresent(SoundDragFormat) ? DragDropEffects.Move : DragDropEffects.Copy;
            if (canDrop)
            {
                var pos = row.TranslatePoint(new Point(0, 0), BoardList);
                EnsureIndicator(BoardList, ref _boardDropIndicator)?.ShowTarget(new Rect(pos.X, pos.Y, row.ActualWidth, row.ActualHeight));
            }
            else
            {
                _boardDropIndicator?.Hide();
            }
            e.Handled = true;
        }
    }

    private void Board_Drop(object sender, DragEventArgs e)
    {
        ClearDropIndicators();
        if (sender is not ListBoxItem { DataContext: BoardViewModel board } row)
            return;
        DropOverlay.Visibility = Visibility.Collapsed;
        if (e.Data.GetData(BoardDragFormat) is BoardViewModel dragged)
        {
            var index = _vm.Boards.IndexOf(board);
            var insertAt = e.GetPosition(row).Y > row.ActualHeight / 2 ? index + 1 : index;
            _vm.MoveBoard(dragged, insertAt);
        }
        else if (e.Data.GetData(SoundDragFormat) is SoundItemViewModel item)
            _vm.MoveSound(item, board, board.Count);
        else if (e.Data.GetData(DataFormats.FileDrop) is string[] files)
            _vm.AddFiles(files, board);
        e.Handled = true;
    }

    private void UpdateSoundDropLine(DragEventArgs e)
    {
        var indicator = EnsureIndicator(SoundList, ref _soundDropIndicator);
        if (indicator is null)
            return;

        double y;
        if (FindAncestor<ListBoxItem>(e.OriginalSource as DependencyObject) is { } row)
        {
            var after = e.GetPosition(row).Y > row.ActualHeight / 2;
            y = row.TranslatePoint(new Point(0, after ? row.ActualHeight : 0), SoundList).Y;
        }
        else if (SoundList.Items.Count > 0 && SoundList.ItemContainerGenerator.ContainerFromIndex(SoundList.Items.Count - 1) is FrameworkElement last)
        {
            y = last.TranslatePoint(new Point(0, last.ActualHeight), SoundList).Y;
        }
        else
        {
            y = 8;
        }
        indicator.ShowLine(Math.Clamp(y, 2, Math.Max(2, SoundList.ActualHeight - 2)), inset: 18);
    }

    private void UpdateBoardDropLine(DragEventArgs e, ListBoxItem? targetRow = null)
    {
        var indicator = EnsureIndicator(BoardList, ref _boardDropIndicator);
        if (indicator is null)
            return;

        double y;
        var row = targetRow ?? FindAncestor<ListBoxItem>(e.OriginalSource as DependencyObject);
        if (row is not null)
        {
            var after = e.GetPosition(row).Y > row.ActualHeight / 2;
            y = row.TranslatePoint(new Point(0, after ? row.ActualHeight : 0), BoardList).Y;
        }
        else if (BoardList.Items.Count > 0 && BoardList.ItemContainerGenerator.ContainerFromIndex(BoardList.Items.Count - 1) is FrameworkElement last)
        {
            y = last.TranslatePoint(new Point(0, last.ActualHeight), BoardList).Y;
        }
        else
        {
            y = 4;
        }
        indicator.ShowLine(Math.Clamp(y, 2, Math.Max(2, BoardList.ActualHeight - 2)), inset: 12);
    }

    private void ClearDropIndicators()
    {
        _soundDropIndicator?.Hide();
        _boardDropIndicator?.Hide();
    }

    private static DropIndicatorAdorner? EnsureIndicator(FrameworkElement host, ref DropIndicatorAdorner? field)
    {
        if (field is not null)
            return field;
        if (AdornerLayer.GetAdornerLayer(host) is not { } layer)
            return null;
        field = new DropIndicatorAdorner(host);
        layer.Add(field);
        return field;
    }

    // ---- Row menu ----------------------------------------------------------------------

    private void RowMore_Click(object sender, RoutedEventArgs e)
    {
        if (sender is Button { ContextMenu: { } menu } button)
        {
            menu.PlacementTarget = button;
            menu.Placement = PlacementMode.Bottom;
            menu.DataContext = button.DataContext;
            menu.IsOpen = true;
        }
    }

    private static SoundItemViewModel? ItemOf(object sender) => (sender as FrameworkElement)?.DataContext as SoundItemViewModel;

    private void Rename_Click(object sender, RoutedEventArgs e)
    {
        if (ItemOf(sender) is { } item)
            item.IsEditing = true;
    }

    private void ShowInFolder_Click(object sender, RoutedEventArgs e) => _vm.ShowInFolderCommand.Execute(ItemOf(sender));

    private void ClearHotkey_Click(object sender, RoutedEventArgs e) => _vm.ClearSoundHotkeyCommand.Execute(ItemOf(sender));

    private void Remove_Click(object sender, RoutedEventArgs e) => _vm.RemoveSoundCommand.Execute(ItemOf(sender));

    private void RowHotkey_RightClick(object sender, MouseButtonEventArgs e)
    {
        _vm.CancelCapture();
        _vm.ClearSoundHotkeyCommand.Execute(ItemOf(sender));
        e.Handled = true;
    }

    private void NameEditor_IsVisibleChanged(object sender, DependencyPropertyChangedEventArgs e)
    {
        if (sender is TextBox { IsVisible: true } box)
        {
            box.GetBindingExpression(TextBox.TextProperty)?.UpdateTarget();
            Dispatcher.BeginInvoke(() =>
            {
                box.Focus();
                box.SelectAll();
            });
        }
    }

    private void NameEditor_KeyDown(object sender, KeyEventArgs e)
    {
        if (sender is not TextBox box || ItemOf(box) is not { } item)
            return;
        if (e.Key == Key.Enter)
        {
            box.GetBindingExpression(TextBox.TextProperty)?.UpdateSource();
            item.IsEditing = false;
            SoundList.Focus();
            e.Handled = true;
        }
        else if (e.Key == Key.Escape)
        {
            item.IsEditing = false;
            SoundList.Focus();
            e.Handled = true;
        }
    }

    private void NameEditor_LostFocus(object sender, KeyboardFocusChangedEventArgs e)
    {
        if (sender is TextBox box && ItemOf(box) is { IsEditing: true } item)
        {
            box.GetBindingExpression(TextBox.TextProperty)?.UpdateSource();
            item.IsEditing = false;
        }
    }

    // ---- Emoji picker ------------------------------------------------------------------

    private Popup EmojiPicker => (Popup)FindResource("EmojiPicker");

    internal void OpenEmojiPicker(FrameworkElement target, IHasIcon owner)
    {
        var popup = EmojiPicker;
        popup.IsOpen = false;
        popup.DataContext = owner;
        _emojiSearchTimer?.Stop();
        if (FindDescendant<TextBox>(popup.Child) is { } searchBox)
            searchBox.Text = string.Empty;
        ApplyEmojiSearch(string.Empty);
        PlaceInsideWindow(popup, target);
        popup.IsOpen = true;
        // Keyboard focus inside the picker, so Esc closes it and typing goes into the box.
        Dispatcher.BeginInvoke(() =>
        {
            if (popup.IsOpen && FindDescendant<TextBox>(popup.Child) is { } box)
                box.Focus();
        }, System.Windows.Threading.DispatcherPriority.Input);
    }

    private static T? FindDescendantByName<T>(DependencyObject? node, string name) where T : FrameworkElement
    {
        if (node is null)
            return null;
        for (var i = 0; i < VisualTreeHelper.GetChildrenCount(node); i++)
        {
            var child = VisualTreeHelper.GetChild(node, i);
            if (child is T match && match.Name == name)
                return match;
            if (FindDescendantByName<T>(child, name) is { } found)
                return found;
        }
        return null;
    }

    private static T? FindDescendant<T>(DependencyObject? node) where T : DependencyObject
    {
        if (node is null)
            return null;
        for (var i = 0; i < VisualTreeHelper.GetChildrenCount(node); i++)
        {
            var child = VisualTreeHelper.GetChild(node, i);
            if (child is T match)
                return match;
            if (FindDescendant<T>(child) is { } deeper)
                return deeper;
        }
        return null;
    }

    /// <summary>
    /// Places the picker next to <paramref name="target"/>: below it, or above it when there is more room there.
    /// When neither side has a comfortable height (small window), it opens beside the target, or centred.
    /// The picker always stays inside the window; its width follows the window and the emoji list scrolls.
    /// </summary>
    private void PlaceInsideWindow(Popup popup, FrameworkElement target)
    {
        const double Gap = 6, Edge = 10, PreferredWidth = 560, ComfortHeight = 360;
        if (Content is not FrameworkElement root || popup.Child is not FrameworkElement card)
            return;
        var rootW = root.ActualWidth;
        var rootH = root.ActualHeight;
        var margin = card.Margin;

        card.Width = Math.Min(PreferredWidth, rootW - 2 * Edge);
        card.MaxHeight = double.PositiveInfinity;
        card.InvalidateMeasure();
        var fullH = Math.Max(MeasureHeight(card), ComfortHeight);

        var bounds = target.TransformToVisual(root).TransformBounds(new Rect(target.RenderSize));
        var spaceBelow = rootH - Edge - (bounds.Bottom + Gap);
        var spaceAbove = bounds.Top - Gap - Edge;
        var wanted = Math.Min(fullH, ComfortHeight);

        double x, y, h;
        var x0 = bounds.Left;
        if (spaceBelow >= wanted || spaceAbove >= wanted)
        {
            var below = spaceBelow >= wanted && (spaceBelow >= fullH || spaceBelow >= spaceAbove);
            h = Math.Min(fullH, below ? spaceBelow : spaceAbove);
            y = below ? bounds.Bottom + Gap : bounds.Top - Gap - h;
        }
        else
        {
            // Small window: beside the target (right, then left) so it stays visible; else centred.
            h = Math.Min(fullH, rootH - 2 * Edge);
            y = Math.Clamp(bounds.Top, Edge, rootH - Edge - h);
            if (rootW - Edge - (bounds.Right + Gap) >= card.Width)
                x0 = bounds.Right + Gap;
            else if (bounds.Left - Gap - Edge >= card.Width)
                x0 = bounds.Left - Gap - card.Width;
            else
            {
                x0 = (rootW - card.Width) / 2;
                y = (rootH - h) / 2;
            }
        }
        card.MaxHeight = h;

        x = Math.Clamp(x0, Edge, Math.Max(Edge, rootW - Edge - card.Width));
        popup.PlacementTarget = root;
        popup.HorizontalOffset = x - margin.Left;
        popup.VerticalOffset = y - margin.Top;
    }

    private static double MeasureHeight(FrameworkElement card)
    {
        card.Measure(new Size(double.PositiveInfinity, double.PositiveInfinity));
        return card.DesiredSize.Height - card.Margin.Top - card.Margin.Bottom;
    }

    private void SoundEmoji_Click(object sender, RoutedEventArgs e)
    {
        if (sender is FrameworkElement { DataContext: IHasIcon owner } element)
            OpenEmojiPicker(element, owner);
    }

    private void HeaderEmoji_Click(object sender, RoutedEventArgs e)
    {
        if (sender is FrameworkElement element)
            OpenEmojiPicker(element, _vm.SelectedBoard);
    }

    private void BoardEmoji_Click(object sender, RoutedEventArgs e)
    {
        if ((sender as FrameworkElement)?.DataContext is BoardViewModel board
            && BoardList.ItemContainerGenerator.ContainerFromItem(board) is FrameworkElement row)
            OpenEmojiPicker(row, board);
    }

    private void Emoji_Click(object sender, RoutedEventArgs e)
    {
        if (sender is Button { CommandParameter: string emoji })
            SetPickedIcon(emoji);
    }

    private void EmojiClear_Click(object sender, RoutedEventArgs e) => SetPickedIcon(null);

    private void EmojiSearchBox_TextChanged(object sender, TextChangedEventArgs e)
    {
        if (sender is not TextBox box)
            return;
        var text = box.Text;
        if (string.IsNullOrWhiteSpace(text))
        {
            _emojiSearchTimer?.Stop();
            ApplyEmojiSearch(string.Empty);
            return;
        }
        _emojiSearchTimer ??= new System.Windows.Threading.DispatcherTimer(
            TimeSpan.FromMilliseconds(90),
            System.Windows.Threading.DispatcherPriority.Background,
            (_, _) =>
            {
                _emojiSearchTimer!.Stop();
                if (FindDescendant<TextBox>(EmojiPicker.Child) is { } b)
                    ApplyEmojiSearch(b.Text);
            },
            Dispatcher);
        _emojiSearchTimer.Stop();
        _emojiSearchTimer.Start();
    }

    private void ApplyEmojiSearch(string query)
    {
        var allList = FindDescendantByName<ItemsControl>(EmojiPicker.Child, "EmojiGroupsList");
        var resultsList = FindDescendantByName<ItemsControl>(EmojiPicker.Child, "EmojiSearchResultsList");
        if (allList is null || resultsList is null)
            return;

        if (string.IsNullOrWhiteSpace(query))
        {
            resultsList.Visibility = Visibility.Collapsed;
            resultsList.ItemsSource = null;
            if (allList.ItemsSource is null)
                allList.ItemsSource = EmojiCatalog.Groups;
            allList.Visibility = Visibility.Visible;
            allList.InvalidateMeasure();
        }
        else
        {
            allList.Visibility = Visibility.Collapsed;
            resultsList.ItemsSource = EmojiCatalog.Search(query);
            resultsList.Visibility = Visibility.Visible;
        }
        if (FindDescendant<ScrollViewer>(EmojiPicker.Child) is { } sv)
            sv.ScrollToTop();
    }

    private void EmojiPicker_KeyDown(object sender, KeyEventArgs e)
    {
        if (e.Key == Key.Escape)
        {
            EmojiPicker.IsOpen = false;
            e.Handled = true;
            return;
        }
        if (e.Key == Key.Enter)
        {
            if (FindDescendant<TextBox>(EmojiPicker.Child) is { } box && !string.IsNullOrWhiteSpace(box.Text))
            {
                var groups = EmojiCatalog.Search(box.Text);
                if (groups.Count > 0 && groups[0].Emojis.Count > 0)
                    SetPickedIcon(groups[0].Emojis[0]);
                else
                    EmojiPicker.IsOpen = false;
            }
            else
            {
                EmojiPicker.IsOpen = false;
            }
            e.Handled = true;
        }
    }

    private void SetPickedIcon(string? icon)
    {
        var popup = EmojiPicker;
        if (popup.DataContext is IHasIcon owner)
            owner.Icon = icon;
        popup.IsOpen = false;
    }

    // ---- Lists and settings ------------------------------------------------------------

    /// <summary>Keeps the selected list visible in the sidebar (a new list is added at the bottom).</summary>
    private void BoardList_SelectionChanged(object sender, SelectionChangedEventArgs e)
    {
        if (BoardList.SelectedItem is not { } board)
            return;
        Dispatcher.BeginInvoke(() =>
        {
            BoardList.UpdateLayout();
            if (BoardList.ItemContainerGenerator.ContainerFromItem(board) is FrameworkElement row)
                row.BringIntoView(new Rect(0, 0, row.ActualWidth, row.ActualHeight + 8));
        }, System.Windows.Threading.DispatcherPriority.Loaded);
    }

    private void Board_DoubleClick(object sender, MouseButtonEventArgs e)
    {
        if (e.ChangedButton == MouseButton.Left && sender is ListBoxItem { DataContext: BoardViewModel board }
            && !IsInsideControl(e.OriginalSource as DependencyObject))
        {
            board.IsEditing = true;
            e.Handled = true;
        }
    }

    private void RenameBoard_Click(object sender, RoutedEventArgs e)
    {
        if ((sender as FrameworkElement)?.DataContext is BoardViewModel board)
            board.IsEditing = true;
    }

    private void BoardNameEditor_KeyDown(object sender, KeyEventArgs e)
    {
        if (sender is not TextBox box || box.DataContext is not BoardViewModel board)
            return;
        if (e.Key == Key.Enter)
        {
            box.GetBindingExpression(TextBox.TextProperty)?.UpdateSource();
            board.IsEditing = false;
            BoardList.Focus();
            e.Handled = true;
        }
        else if (e.Key == Key.Escape)
        {
            board.IsEditing = false;
            BoardList.Focus();
            e.Handled = true;
        }
    }

    private void BoardNameEditor_LostFocus(object sender, KeyboardFocusChangedEventArgs e)
    {
        if (sender is TextBox box && box.DataContext is BoardViewModel { IsEditing: true } board)
        {
            box.GetBindingExpression(TextBox.TextProperty)?.UpdateSource();
            board.IsEditing = false;
        }
    }

    private void MoveBoardUp_Click(object sender, RoutedEventArgs e)
    {
        if ((sender as FrameworkElement)?.DataContext is BoardViewModel board)
            _vm.MoveBoardUpCommand.Execute(board);
    }

    private void MoveBoardDown_Click(object sender, RoutedEventArgs e)
    {
        if ((sender as FrameworkElement)?.DataContext is BoardViewModel board)
            _vm.MoveBoardDownCommand.Execute(board);
    }

    private void AutoFillEmojis_Click(object sender, RoutedEventArgs e)
    {
        if ((sender as FrameworkElement)?.DataContext is BoardViewModel board)
            _vm.AutoFillEmojisCommand.Execute(board);
    }

    private void NormalizeBoard_Click(object sender, RoutedEventArgs e)
    {
        if ((sender as FrameworkElement)?.DataContext is BoardViewModel board)
            _vm.NormalizeBoardCommand.Execute(board);
    }

    private void NormalizeSound_Click(object sender, RoutedEventArgs e)
    {
        if ((sender as FrameworkElement)?.DataContext is SoundItemViewModel item)
            _vm.NormalizeSoundCommand.Execute(item);
    }

    private void AddVariants_Click(object sender, RoutedEventArgs e)
    {
        if ((sender as FrameworkElement)?.DataContext is not SoundItemViewModel item)
            return;
        var patterns = string.Join(";", SoundCache.Extensions.Select(x => "*" + x));
        var dialog = new OpenFileDialog
        {
            Title = $"“{item.Name}” için rastgele varyasyon ekle",
            Multiselect = true,
            Filter = $"Ses dosyaları ({patterns.Replace(";", ", ")})|{patterns}|Tüm dosyalar|*.*",
        };
        if (dialog.ShowDialog(this) == true)
            _vm.AddSoundVariants(item, dialog.FileNames);
    }

    private void ClearVariants_Click(object sender, RoutedEventArgs e)
    {
        if ((sender as FrameworkElement)?.DataContext is SoundItemViewModel item)
            _vm.ClearSoundVariantsCommand.Execute(item);
    }

    private void SetSpeed_Click(object sender, RoutedEventArgs e)
    {
        if (sender is MenuItem { DataContext: SoundItemViewModel item, Tag: string raw }
            && float.TryParse(raw, System.Globalization.NumberStyles.Float, System.Globalization.CultureInfo.InvariantCulture, out var speed))
        {
            _vm.SetSoundSpeed(item, speed);
        }
    }

    private void HoldToPlay_Click(object sender, RoutedEventArgs e)
    {
        if (ItemOf(sender) is { } item)
        {
            _vm.ShowNotice(item.HoldToPlay
                ? $"“{item.Name}” basılı tutunca çalacak (kısayol ve çal düğmesi)"
                : $"“{item.Name}” normal çalma modunda");
        }
    }

    private void SpeedChip_Click(object sender, RoutedEventArgs e)
    {
        if (sender is not Button { DataContext: SoundItemViewModel item } btn)
            return;
        if (Resources["SpeedPicker"] is not Popup popup)
            return;
        popup.PlacementTarget = btn;
        popup.DataContext = item;
        popup.IsOpen = true;
    }

    private void SpeedChip_RightClick(object sender, MouseButtonEventArgs e)
    {
        if (ItemOf(sender) is { } item)
        {
            _vm.SetSoundSpeed(item, 1.0f);
            e.Handled = true;
        }
    }

    private void SpeedReset_Click(object sender, RoutedEventArgs e)
    {
        if (Resources["SpeedPicker"] is Popup { DataContext: SoundItemViewModel item } popup)
        {
            _vm.SetSoundSpeed(item, 1.0f);
            popup.IsOpen = false;
        }
    }

    private void SpeedPreset_Click(object sender, RoutedEventArgs e)
    {
        if (sender is Button { Tag: string raw }
            && Resources["SpeedPicker"] is Popup { DataContext: SoundItemViewModel item } popup
            && float.TryParse(raw, System.Globalization.NumberStyles.Float, System.Globalization.CultureInfo.InvariantCulture, out var speed))
        {
            _vm.SetSoundSpeed(item, speed);
            popup.IsOpen = false;
        }
    }

    private void PlayButton_PreviewMouseDown(object sender, MouseButtonEventArgs e)
    {
        if (sender is Button { DataContext: SoundItemViewModel { HoldToPlay: true } item } btn)
        {
            _holdingPlayItem = item;
            btn.CaptureMouse();
            _vm.StartHoldPlay(item);
            e.Handled = true;
        }
    }

    private void PlayButton_PreviewMouseUp(object sender, MouseButtonEventArgs e)
    {
        if (_holdingPlayItem is { } item)
        {
            _holdingPlayItem = null;
            if (sender is Button btn && btn.IsMouseCaptured)
                btn.ReleaseMouseCapture();
            _vm.StopHoldPlay(item);
            e.Handled = true;
        }
    }

    private void PlayButton_LostMouseCapture(object sender, MouseEventArgs e)
    {
        if (_holdingPlayItem is { } item)
        {
            _holdingPlayItem = null;
            _vm.StopHoldPlay(item);
        }
    }

    private void SearchBox_KeyDown(object sender, KeyEventArgs e)
    {
        if (e.Key == Key.Enter)
        {
            _vm.PlayFirstMatchingCommand.Execute(null);
            e.Handled = true;
        }
    }

    private void RelinkSound_Click(object sender, RoutedEventArgs e)
    {
        if ((sender as FrameworkElement)?.DataContext is not SoundItemViewModel item)
            return;
        var patterns = string.Join(";", SoundCache.Extensions.Select(x => "*" + x));
        var dialog = new OpenFileDialog
        {
            Title = $"“{item.Name}” dosyasını yeniden bul",
            Multiselect = false,
            Filter = $"Ses dosyaları ({patterns.Replace(";", ", ")})|{patterns}|Tüm dosyalar|*.*",
        };
        if (dialog.ShowDialog(this) == true)
            _vm.RelinkSound(item, dialog.FileName);
    }

    private void RelinkFolder_Click(object sender, RoutedEventArgs e)
    {
        var board = (sender as FrameworkElement)?.DataContext as BoardViewModel ?? _vm.SelectedBoard;
        var dialog = new OpenFolderDialog { Title = "Eksik seslerin bulunduğu klasörü seç" };
        if (dialog.ShowDialog(this) == true)
            _vm.RelinkMissingInFolder(board, dialog.FolderName);
    }

    private void ExportBoard_Click(object sender, RoutedEventArgs e)
    {
        var board = (sender as FrameworkElement)?.DataContext as BoardViewModel ?? _vm.SelectedBoard;
        if (board is null)
            return;
        var safeName = string.Concat(board.Name.Select(c => System.IO.Path.GetInvalidFileNameChars().Contains(c) ? '_' : c)).Trim();
        var dialog = new SaveFileDialog
        {
            Title = "Listeyi paket olarak dışa aktar",
            FileName = string.IsNullOrEmpty(safeName) ? "liste.swpack" : safeName + BoardPackService.PackExtension,
            DefaultExt = BoardPackService.PackExtension,
            Filter = "SoundWheel Paketi (*.swpack)|*.swpack|ZIP Arşivi (*.zip)|*.zip",
        };
        if (dialog.ShowDialog(this) == true)
            _vm.ExportBoardPack(board, dialog.FileName);
    }

    private void ImportBoard_Click(object sender, RoutedEventArgs e)
    {
        var dialog = new OpenFileDialog
        {
            Title = "SoundWheel paketi içe aktar",
            Multiselect = true,
            Filter = "SoundWheel Paketi (*.swpack)|*.swpack|Tüm dosyalar|*.*",
        };
        if (dialog.ShowDialog(this) == true)
        {
            foreach (var file in dialog.FileNames)
                _vm.ImportBoardPack(file);
        }
    }

    private void RemoveMissing_Click(object sender, RoutedEventArgs e)
    {
        if ((sender as FrameworkElement)?.DataContext is BoardViewModel board)
            _vm.RemoveMissingSoundsCommand.Execute(board);
    }

    private void DeleteBoard_Click(object sender, RoutedEventArgs e)
    {
        if ((sender as FrameworkElement)?.DataContext is BoardViewModel board)
            _vm.DeleteBoardCommand.Execute(board);
    }

    private void MicToggle_Click(object sender, RoutedEventArgs e)
    {
        if (!_vm.MicInstalled)
        {
            _vm.ShowNotice("Mikrofon modülü kurulu değil: Ayarlar → Mikrofon'dan kur");
            _vm.OpenMicSettings();
        }
        else
        {
            _vm.SendToMic = !_vm.SendToMic;
        }
        (sender as ToggleButton)?.GetBindingExpression(ToggleButton.IsCheckedProperty)?.UpdateTarget();
    }

    private void SeekBar_MouseDown(object sender, MouseButtonEventArgs e)
    {
        if (!_vm.IsPlaying)
            return;
        _isSeeking = true;
        SeekBar.CaptureMouse();
        _vm.PreviewSeek(SeekFraction(e));
        e.Handled = true;
    }

    private void SeekBar_MouseMove(object sender, MouseEventArgs e)
    {
        if (_isSeeking)
            _vm.PreviewSeek(SeekFraction(e));
    }

    private void SeekBar_MouseUp(object sender, MouseEventArgs e)
    {
        if (!_isSeeking)
            return;
        _isSeeking = false;
        SeekBar.ReleaseMouseCapture();
        _vm.CommitSeek(SeekFraction(e));
        e.Handled = true;
    }

    private void SeekBar_LostMouseCapture(object sender, MouseEventArgs e)
    {
        if (!_isSeeking)
            return;
        _isSeeking = false;
        _vm.CancelSeek();
    }

    private double SeekFraction(MouseEventArgs e)
    {
        const double thumbHalf = 7;
        var span = SeekBar.ActualWidth - thumbHalf * 2;
        if (span <= 0)
            return 0;
        return Math.Clamp((e.GetPosition(SeekBar).X - thumbHalf) / span, 0, 1);
    }

    private void OpenSettings_Click(object sender, RoutedEventArgs e) => _vm.IsSettingsOpen = true;

    private void CloseSettings_Click(object sender, RoutedEventArgs e) => _vm.IsSettingsOpen = false;

    private void Scrim_MouseDown(object sender, MouseButtonEventArgs e) => _vm.IsSettingsOpen = false;

    private void WheelHotkey_RightClick(object sender, MouseButtonEventArgs e)
    {
        _vm.CancelCapture();
        _vm.ClearWheelHotkeyCommand.Execute(null);
        e.Handled = true;
    }

    private void StopHotkey_RightClick(object sender, MouseButtonEventArgs e)
    {
        _vm.CancelCapture();
        _vm.ClearStopHotkeyCommand.Execute(null);
        e.Handled = true;
    }

    private void RandomHotkey_RightClick(object sender, MouseButtonEventArgs e)
    {
        _vm.CancelCapture();
        _vm.ClearRandomHotkeyCommand.Execute(null);
        e.Handled = true;
    }

    private void ClipHotkey_RightClick(object sender, MouseButtonEventArgs e)
    {
        _vm.CancelCapture();
        _vm.ClearClipHotkeyCommand.Execute(null);
        e.Handled = true;
    }

    private void PttKey_RightClick(object sender, MouseButtonEventArgs e)
    {
        _vm.CancelCapture();
        _vm.ClearPttKeyCommand.Execute(null);
        e.Handled = true;
    }

    // ---- Helpers -----------------------------------------------------------------------

    /// <summary>True when the element is (inside) a button, slider or text box of a row.</summary>
    private static bool IsInsideControl(DependencyObject? element)
    {
        for (var e = element; e is not null and not ListBoxItem; e = ParentOf(e))
        {
            if (e is ButtonBase or Slider or TextBox or Thumb)
                return true;
        }
        return false;
    }

    private static T? FindAncestor<T>(DependencyObject? element) where T : DependencyObject
    {
        for (var e = element; e is not null; e = ParentOf(e))
        {
            if (e is T match)
                return match;
        }
        return null;
    }

    private static DependencyObject? ParentOf(DependencyObject e) =>
        e is Visual or System.Windows.Media.Media3D.Visual3D ? VisualTreeHelper.GetParent(e) : LogicalTreeHelper.GetParent(e);

    private static T? FindChild<T>(DependencyObject parent) where T : DependencyObject
    {
        for (var i = 0; i < VisualTreeHelper.GetChildrenCount(parent); i++)
        {
            var child = VisualTreeHelper.GetChild(parent, i);
            if (child is T match)
                return match;
            if (FindChild<T>(child) is { } deeper)
                return deeper;
        }
        return null;
    }
}
