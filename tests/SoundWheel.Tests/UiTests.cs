using System.IO;
using System.Windows;
using System.Windows.Media;
using System.Windows.Media.Imaging;
using System.Windows.Threading;
using SoundWheel.Controls;
using SoundWheel.Models;
using SoundWheel.Services;
using SoundWheel.Services.Audio;
using SoundWheel.ViewModels;
using SoundWheel.Views;

namespace SoundWheel.Tests;

/// <summary>
/// Builds the real main window off-screen with sample data and checks the view model
/// behaviour behind it. Set <c>SOUNDWHEEL_PREVIEW_DIR</c> to save PNG previews.
/// </summary>
public sealed class UiTests
{
    [Fact]
    public void MainWindow_RendersAndBehaves() => RunSta(() =>
    {
        EnsureApp();
        var dir = CoreTests.TempDir();
        var store = new SettingsStore(dir);
        var settings = store.Load();
        var board = settings.Boards[0];
        board.Name = "Klasikler";
        board.Icon = "🔥";
        var names = new[] { ("Airhorn", "📯", 1.2), ("Ba dum tss", "🥁", 2.4), ("Bruh", "😐", 0.8), ("Sad violin", "🎻", 6.5),
                            ("Applause", "👏", 4.0), ("Wow", "😱", 1.6), ("Emotional damage", "💥", 3.1), ("Run", null, 2.0) };
        foreach (var (name, icon, seconds) in names)
            board.Sounds.Add(new Sound { Name = name, Icon = icon, Path = CoreTests.WriteTone(dir, name + ".wav", 44100, 1, seconds) });
        board.Sounds[0].Hotkey = new HotkeyBinding(HotkeyModifiers.Ctrl, 0x31);
        board.Sounds[2].Hotkey = new HotkeyBinding(HotkeyModifiers.Alt, 0x42);
        board.Sounds.Add(new Sound { Name = "Silinen ses", Path = Path.Combine(dir, "gone.mp3") });
        settings.Boards.Add(new Board { Name = "Memeler", Icon = "😂", Sounds = { new Sound { Name = "x", Path = "x.wav" } } });
        settings.Boards.Add(new Board { Name = "Valorant", Icon = "🎯" });
        settings.Normalize();

        using var hotkeys = new HotkeyService(Dispatcher.CurrentDispatcher);
        using var soundboard = new Soundboard(store);
        var vm = new MainViewModel(store, soundboard, hotkeys);
        var window = new MainWindow(vm)
        {
            WindowStartupLocation = WindowStartupLocation.Manual,
            Left = -20000,
            Top = -20000,
            Width = 1180,
            Height = 720,
            ShowActivated = false,
            ShowInTaskbar = false,
            AllowClose = true,
        };
        window.Show();
        try
        {
            // durations arrive from the loader thread
            var until = DateTime.UtcNow.AddSeconds(10);
            while (vm.SelectedBoard.Sounds.Any(s => s.DurationText == "") && DateTime.UtcNow < until)
                DoEvents(50);
            Assert.All(vm.SelectedBoard.Sounds.Take(8), s => Assert.False(s.IsMissing));
            Assert.True(vm.SelectedBoard.Sounds[8].IsMissing);

            // a fake "playing" state for the preview
            var item = vm.SelectedBoard.Sounds[3];
            item.IsPlaying = true;
            item.Progress = 0.42;
            SetPlaying(vm, item);
            DoEvents(100);
            Save(Snapshot(window), "main.png");

            // emoji picker: big, and always opened inside the window (rows low in the list open it above)
            var picker = (System.Windows.Controls.Primitives.Popup)window.FindResource("EmojiPicker");
            var root = (FrameworkElement)window.Content;
            foreach (var index in new[] { 0, 7 })
            {
                var row = (FrameworkElement)window.SoundList.ItemContainerGenerator.ContainerFromIndex(index);
                window.OpenEmojiPicker(row, vm.SelectedBoard.Sounds[index]);
                DoEvents(300);
                var card = (FrameworkElement)picker.Child;
                Assert.True(card.ActualWidth >= 500);
                var left = picker.HorizontalOffset + card.Margin.Left;
                var top = picker.VerticalOffset + card.Margin.Top;
                Assert.InRange(left, 0, root.ActualWidth - card.ActualWidth);
                Assert.InRange(top, 0, root.ActualHeight - card.ActualHeight);
                var rowBounds = row.TransformToVisual(root).TransformBounds(new Rect(row.RenderSize));
                if (index == 0)
                    Assert.True(top >= rowBounds.Bottom); // below the row
                else
                    Assert.True(top + card.ActualHeight <= rowBounds.Top); // no room below: above the row
                if (index == 0)
                {
                    Save(Snapshot(card, window.Background), "emoji-picker.png");
                    var emojiBox = FindVisual<System.Windows.Controls.TextBox>(card);
                    Assert.NotNull(emojiBox);
                    emojiBox!.Text = "kedi";
                    DoEvents(180);
                    var allEmojis = FindVisualByName<System.Windows.Controls.ItemsControl>(card, "EmojiGroupsList");
                    var searchEmojis = FindVisualByName<System.Windows.Controls.ItemsControl>(card, "EmojiSearchResultsList");
                    Assert.NotNull(allEmojis);
                    Assert.NotNull(searchEmojis);
                    Assert.Equal(Visibility.Collapsed, allEmojis!.Visibility);
                    Assert.Equal(Visibility.Visible, searchEmojis!.Visibility);
                    Assert.NotEmpty(searchEmojis.Items.Cast<EmojiGroup>());
                }
                picker.IsOpen = false;
            }

            vm.IsSettingsOpen = true;
            DoEvents(300);
            Save(Snapshot(window), "settings.png");
            vm.IsSettingsOpen = false;

            // cut dialog with a boosted, trimmed sound
            var cut = vm.SelectedBoard.Sounds[3];
            cut.Volume = 160;
            vm.OpenTrimCommand.Execute(cut);
            var wait = DateTime.UtcNow.AddSeconds(10);
            while (vm.Trim is { IsLoading: true } && DateTime.UtcNow < wait)
                DoEvents(30);
            Assert.True(vm.Trim!.IsReady);
            vm.Trim.Start = 0.12;
            vm.Trim.End = 0.74;
            vm.Trim.Playhead = 0.4;
            DoEvents(100);
            Save(Snapshot(window), "trim.png");
            vm.TrimApplyCommand.Execute(null);
            Assert.True(cut.IsTrimmed);
            Assert.Null(vm.Trim);
            DoEvents(100);
            Save(Snapshot(window), "main-trimmed.png");

            vm.SelectedBoard = vm.Boards[2];
            DoEvents(100);
            Save(Snapshot(window), "empty.png");

            // the same screens in the light theme, switched live
            ThemeManager.Apply(ThemeManager.Light);
            Assert.True(ThemeManager.IsLight);
            vm.SelectedBoard = vm.Boards[0];
            DoEvents(100);
            Save(Snapshot(window), "main-light.png");
            vm.IsSettingsOpen = true;
            DoEvents(300);
            Save(Snapshot(window), "settings-light.png");
            vm.IsSettingsOpen = false;
            vm.OpenTrimCommand.Execute(vm.SelectedBoard.Sounds[1]);
            var wait2 = DateTime.UtcNow.AddSeconds(10);
            while (vm.Trim is { IsLoading: true } && DateTime.UtcNow < wait2)
                DoEvents(30);
            vm.Trim!.Start = 0.1;
            vm.Trim.End = 0.8;
            DoEvents(100);
            Save(Snapshot(window), "trim-light.png");
            vm.CloseTrimCommand.Execute(null);
            ThemeManager.Apply(ThemeManager.Dark);
            Assert.False(ThemeManager.IsLight);

            // behaviour: search, add, move, remove, hotkey conflicts
            vm.SelectedBoard = vm.Boards[0];
            vm.SearchText = "ba";
            Assert.Single(vm.SoundsView!.Cast<SoundItemViewModel>());
            vm.SearchText = "zzz";
            Assert.True(vm.NoResults);
            vm.SearchText = "";

            var extra = CoreTests.WriteTone(dir, "extra.wav", 48000, 2, 0.3);
            Assert.Equal(1, vm.AddFiles(new[] { extra, extra, Path.Combine(dir, "notes.txt") }));
            Assert.Equal(0, vm.AddFiles(new[] { extra })); // already in the list
            Assert.Equal("Extra", vm.SelectedBoard.Sounds[^1].Name);

            vm.AutoFormatNames = false;
            var rawClip = CoreTests.WriteTone(dir, "raw_clip-name.wav", 48000, 2, 0.3);
            Assert.Equal(1, vm.AddFiles(new[] { rawClip }));
            Assert.Equal("raw_clip-name", vm.SelectedBoard.Sounds[^1].Name);
            vm.RemoveSoundCommand.Execute(vm.SelectedBoard.Sounds[^1]);
            vm.AutoFormatNames = true;

            var first = vm.SelectedBoard.Sounds[0];
            vm.MoveSound(first, vm.SelectedBoard, 3);
            Assert.Equal(2, vm.SelectedBoard.Sounds.IndexOf(first));
            vm.MoveSound(first, vm.Boards[2], 0);
            Assert.Equal("Airhorn", vm.Boards[2].Sounds[0].Name);
            Assert.Equal("Airhorn", settings.Boards[2].Sounds[0].Name);

            vm.RemoveSoundCommand.Execute(vm.Boards[2].Sounds[0]);
            Assert.Empty(vm.Boards[2].Sounds);

            vm.AddBoardCommand.Execute(null);
            Assert.Equal(4, vm.Boards.Count);
            Assert.Equal("Yeni liste", vm.SelectedBoard.Name);
            vm.DeleteBoardCommand.Execute(vm.SelectedBoard); // empty: no question asked
            Assert.Equal(3, vm.Boards.Count);

            // reorder lists in sidebar and verify settings order updates
            vm.MoveBoardDownCommand.Execute(vm.Boards[0]);
            Assert.Equal(new[] { "Memeler", "Klasikler", "Valorant" }, vm.Boards.Select(b => b.Name));
            Assert.Equal(new[] { "Memeler", "Klasikler", "Valorant" }, settings.Boards.Select(b => b.Name));
            vm.MoveBoardUpCommand.Execute(vm.Boards[1]);
            Assert.Equal(new[] { "Klasikler", "Memeler", "Valorant" }, vm.Boards.Select(b => b.Name));
            vm.MoveBoard(vm.Boards[2], 0);
            Assert.Equal(new[] { "Valorant", "Klasikler", "Memeler" }, vm.Boards.Select(b => b.Name));

            // remove missing files from a list
            var countBeforeMissingClean = vm.Boards[1].Count;
            vm.RemoveMissingSoundsCommand.Execute(vm.Boards[1]);
            Assert.Equal(countBeforeMissingClean - 1, vm.Boards[1].Count);
            Assert.DoesNotContain(vm.Boards[1].Sounds, s => s.IsMissing);

            // PTT key starts unassigned ("Yok") and clears back to "Yok"
            Assert.Equal("Yok", vm.PttKeyText);
            settings.PttKey = 0x56;
            vm.ClearPttKeyCommand.Execute(null);
            Assert.Equal(0, settings.PttKey);
            Assert.Equal("Yok", vm.PttKeyText);

            // OpenMicSettings opens directly on the Microphone tab
            vm.OpenMicSettings();
            Assert.True(vm.IsSettingsOpen);
            Assert.True(vm.IsSettingsMic);
            vm.IsSettingsOpen = false;

            store.SaveNow();
            var reloaded = new SettingsStore(dir).Load();
            Assert.Equal(3, reloaded.Boards.Count);
            Assert.Equal(new[] { "Valorant", "Klasikler", "Memeler" }, reloaded.Boards.Select(b => b.Name));
            Assert.Equal(settings.Boards[1].Sounds.Select(s => s.Id), reloaded.Boards[1].Sounds.Select(s => s.Id));
        }
        finally
        {
            window.Close();
        }
    });

    [Fact]
    public void BoardList_ScrollsWhenManyLists() => RunSta(() =>
    {
        EnsureApp();
        var dir = CoreTests.TempDir();
        var store = new SettingsStore(dir);
        var settings = store.Load();
        for (var i = 0; i < 20; i++)
            settings.Boards.Add(new Board { Name = $"Liste {i}" });
        settings.Normalize();
        using var hotkeys = new HotkeyService(Dispatcher.CurrentDispatcher);
        using var soundboard = new Soundboard(store);
        var vm = new MainViewModel(store, soundboard, hotkeys);
        var window = new MainWindow(vm)
        {
            WindowStartupLocation = WindowStartupLocation.Manual, Left = -20000, Top = -20000,
            Width = 1120, Height = 700, ShowActivated = false, ShowInTaskbar = false, AllowClose = true,
        };
        window.Show();
        try
        {
            DoEvents(200);
            var viewer = FindChild<System.Windows.Controls.ScrollViewer>(window.BoardList)!;
            Assert.NotNull(viewer);
            Assert.True(viewer.ScrollableHeight > 0, $"extent {viewer.ExtentHeight} viewport {viewer.ViewportHeight}");
            Assert.Equal(Visibility.Visible, viewer.ComputedVerticalScrollBarVisibility);

            // the mouse wheel over a list row scrolls the sidebar
            var row = (UIElement)window.BoardList.ItemContainerGenerator.ContainerFromIndex(2);
            row.RaiseEvent(new System.Windows.Input.MouseWheelEventArgs(System.Windows.Input.Mouse.PrimaryDevice, 0, -120)
                { RoutedEvent = UIElement.PreviewMouseWheelEvent });
            row.RaiseEvent(new System.Windows.Input.MouseWheelEventArgs(System.Windows.Input.Mouse.PrimaryDevice, 0, -120)
                { RoutedEvent = UIElement.MouseWheelEvent });
            DoEvents(100);
            Assert.True(viewer.VerticalOffset > 0, "wheel did not scroll");
            viewer.ScrollToTop();
            DoEvents(50);

            // the newest list is scrolled into view
            vm.AddBoardCommand.Execute(null);
            DoEvents(200);
            Assert.True(viewer.VerticalOffset > 0, "new list not scrolled into view");
            var last = (FrameworkElement)window.BoardList.ItemContainerGenerator.ContainerFromItem(vm.Boards[^1]);
            var lastBounds = last.TransformToVisual(viewer).TransformBounds(new Rect(last.RenderSize));
            Assert.True(lastBounds.Bottom <= viewer.ViewportHeight + 1, "new list outside the visible area");
            Save(Snapshot(window), "many-lists.png");
        }
        finally
        {
            window.Close();
        }
    });

    private static T? FindChild<T>(DependencyObject node) where T : DependencyObject
    {
        for (var i = 0; i < System.Windows.Media.VisualTreeHelper.GetChildrenCount(node); i++)
        {
            var child = System.Windows.Media.VisualTreeHelper.GetChild(node, i);
            if (child is T match)
                return match;
            if (FindChild<T>(child) is { } deeper)
                return deeper;
        }
        return null;
    }

    [Fact]
    public void Palettes_HaveTheSameKeys() => RunSta(() =>
    {
        ResourceDictionary Load(string name) => (ResourceDictionary)System.Windows.Application.LoadComponent(
            new Uri($"/SoundWheel;component/Themes/{name}.xaml", UriKind.Relative));
        var dark = Load("Dark").Keys.Cast<string>().OrderBy(k => k).ToArray();
        var light = Load("Light").Keys.Cast<string>().OrderBy(k => k).ToArray();
        Assert.NotEmpty(dark);
        Assert.Equal(dark, light);
        Assert.Equal(ThemeManager.System, ThemeManager.Normalize(null));
        Assert.Equal(ThemeManager.Light, ThemeManager.Normalize(" Light "));
        Assert.Equal("system", new AppSettings().Theme); // a fresh install follows Windows
    });

    [Fact]
    public void EmojiCatalog_DrawsInColour() => RunSta(() =>
    {
        Assert.All(EmojiCatalog.Groups.SelectMany(g => g.Emojis), e => Assert.NotNull(ColorEmoji.TryCreate(e)));
        Assert.All(EmojiGuesser.AllEmojis, e => Assert.NotNull(ColorEmoji.TryCreate(e)));
    });

    [Fact]
    public void Wheel_Renders() => RunSta(() =>
    {
        var board = new Board { Name = "Klasikler", Icon = "🔥" };
        foreach (var (n, i) in new[] { ("Airhorn", "📯"), ("Ba dum tss", "🥁"), ("Bruh", "😐"), ("Sad violin", "🎻"), ("Applause", "👏"), ("Wow", "😱") })
            board.Sounds.Add(new Sound { Name = n, Icon = i, Path = n + ".wav" });
        var vm = new WheelViewModel();
        vm.Load(new AppSettings());
        vm.ShowBoard(board, 0, 3);
        vm.SelectedIndex = 1;
        vm.UpdateProgress(new Dictionary<string, double> { [board.Sounds[1].Id] = 0.6 });
        var menu = new RadialMenu
        {
            Width = 380,
            Height = 380,
            Items = vm.Items,
            SelectedIndex = vm.SelectedIndex,
            AccentBrush = vm.AccentBrush,
            PageText = vm.PageText,
            PageIcon = vm.PageIcon,
            PageIndex = vm.PageIndex,
            PageCount = vm.PageCount,
            Progress = vm.Progress,
            CancelText = vm.CancelText,
        };
        var p = WheelGeometry.PointOnCircle(new Point(0, 0), 60, WheelGeometry.SliceCenterAngle(1, vm.Items.Count));
        menu.PointerOffset = new Vector(p.X, p.Y);
        menu.Measure(new Size(380, 380));
        menu.Arrange(new Rect(0, 0, 380, 380));
        menu.UpdateLayout();
        var bmp = new RenderTargetBitmap(380, 380, 96, 96, PixelFormats.Pbgra32);
        bmp.Render(menu);
        Save(bmp, "wheel.png");

        // Dead-zone state
        menu.SelectedIndex = -1;
        menu.PointerOffset = default;
        menu.UpdateLayout();
        var bmpDead = new RenderTargetBitmap(380, 380, 96, 96, PixelFormats.Pbgra32);
        bmpDead.Render(menu);
        Save(bmpDead, "wheel-deadzone.png");

        // Light theme
        EnsureApp();
        ThemeManager.Apply(ThemeManager.Light);
        try
        {
            menu.SelectedIndex = 1;
            menu.PointerOffset = new Vector(p.X, p.Y);
            menu.Measure(new Size(380, 380));
            menu.Arrange(new Rect(0, 0, 380, 380));
            menu.UpdateLayout();
            var bmpLight = new RenderTargetBitmap(380, 380, 96, 96, PixelFormats.Pbgra32);
            bmpLight.Render(menu);
            Save(bmpLight, "wheel-light.png");
        }
        finally
        {
            ThemeManager.Apply(ThemeManager.Dark);
        }

        // 12-slice wheel
        var fullBoard = new Board { Name = "Hepsi", Icon = "⚡" };
        var twelve = new[]
        {
            ("Airhorn", "📯"), ("Ba dum tss", "🥁"), ("Bruh", "😐"), ("Sad violin", "🎻"),
            ("Applause", "👏"), ("Wow", "😱"), ("Boom", "💥"), ("Run", null),
            ("GG", "🏆"), ("Laugh", "😂"), ("Alert", "🚨"), ("Bell", "🔔"),
        };
        foreach (var (n, i) in twelve)
            fullBoard.Sounds.Add(new Sound { Name = n, Icon = i, Path = n + ".wav" });
        vm.ShowBoard(fullBoard, 1, 3);
        vm.SelectedIndex = 3;
        vm.UpdateProgress(new Dictionary<string, double> { [fullBoard.Sounds[3].Id] = 0.72 });
        var menu12 = new RadialMenu
        {
            Width = 440,
            Height = 440,
            Items = vm.Items,
            SelectedIndex = vm.SelectedIndex,
            AccentBrush = vm.AccentBrush,
            PageText = vm.PageText,
            PageIcon = vm.PageIcon,
            PageIndex = vm.PageIndex,
            PageCount = vm.PageCount,
            Progress = vm.Progress,
            CancelText = vm.CancelText,
        };
        var p12 = WheelGeometry.PointOnCircle(new Point(0, 0), 75, WheelGeometry.SliceCenterAngle(3, vm.Items.Count));
        menu12.PointerOffset = new Vector(p12.X, p12.Y);
        menu12.Measure(new Size(440, 440));
        menu12.Arrange(new Rect(0, 0, 440, 440));
        menu12.UpdateLayout();
        var bmp12 = new RenderTargetBitmap(440, 440, 96, 96, PixelFormats.Pbgra32);
        bmp12.Render(menu12);
        Save(bmp12, "wheel-12.png");
    });

    private static T? FindVisual<T>(DependencyObject? node) where T : DependencyObject
    {
        if (node is null)
            return null;
        for (var i = 0; i < VisualTreeHelper.GetChildrenCount(node); i++)
        {
            var child = VisualTreeHelper.GetChild(node, i);
            if (child is T match)
                return match;
            if (FindVisual<T>(child) is { } found)
                return found;
        }
        return null;
    }

    private static T? FindVisualByName<T>(DependencyObject? node, string name) where T : FrameworkElement
    {
        if (node is null)
            return null;
        for (var i = 0; i < VisualTreeHelper.GetChildrenCount(node); i++)
        {
            var child = VisualTreeHelper.GetChild(node, i);
            if (child is T match && match.Name == name)
                return match;
            if (FindVisualByName<T>(child, name) is { } found)
                return found;
        }
        return null;
    }

    private static void SetPlaying(MainViewModel vm, SoundItemViewModel item)
    {
        vm.IsPlaying = true;
        vm.NowPlayingName = item.Name;
        vm.NowPlayingIcon = item.Icon;
        vm.NowPlayingProgress = item.Progress;
        vm.NowPlayingTime = "0:02 / 0:06";
    }

    private static void EnsureApp()
    {
        if (Application.Current is not null)
            return;
        var app = new Application { ShutdownMode = ShutdownMode.OnExplicitShutdown };
        app.Resources.MergedDictionaries.Add(new ResourceDictionary
        {
            Source = new Uri("pack://application:,,,/SoundWheel;component/Themes/Dark.xaml"),
        });
        app.Resources.MergedDictionaries.Add(new ResourceDictionary
        {
            Source = new Uri("pack://application:,,,/SoundWheel;component/Themes/Theme.xaml"),
        });
        app.Resources.MergedDictionaries.Add(new ResourceDictionary
        {
            Source = new Uri("pack://application:,,,/SoundWheel;component/Assets/Logo.xaml"),
        });
    }

    private static void RunSta(Action action)
    {
        Exception? error = null;
        var thread = new Thread(() =>
        {
            try { action(); }
            catch (Exception ex) { error = ex; }
        });
        thread.SetApartmentState(ApartmentState.STA);
        thread.Start();
        thread.Join();
        if (error is not null)
            throw new Xunit.Sdk.XunitException(error.ToString());
    }

    private static void DoEvents(int ms)
    {
        var frame = new DispatcherFrame();
        var timer = new DispatcherTimer(TimeSpan.FromMilliseconds(ms), DispatcherPriority.Background, (s, _) =>
        {
            ((DispatcherTimer)s!).Stop();
            frame.Continue = false;
        }, Dispatcher.CurrentDispatcher);
        timer.Start();
        Dispatcher.PushFrame(frame);
    }

    private static BitmapSource Snapshot(Window window)
    {
        var content = (FrameworkElement)window.Content;
        var w = (int)Math.Ceiling(content.ActualWidth);
        var h = (int)Math.Ceiling(content.ActualHeight);
        var bmp = new RenderTargetBitmap(w, h, 96, 96, PixelFormats.Pbgra32);
        var visual = new DrawingVisual();
        using (var dc = visual.RenderOpen())
        {
            dc.DrawRectangle(window.Background, null, new Rect(0, 0, w, h));
            dc.DrawRectangle(new VisualBrush(content), null, new Rect(0, 0, w, h));
        }
        bmp.Render(visual);
        return bmp;
    }

    private static BitmapSource Snapshot(FrameworkElement content, Brush background)
    {
        var w = (int)Math.Ceiling(content.ActualWidth);
        var h = (int)Math.Ceiling(content.ActualHeight);
        var bmp = new RenderTargetBitmap(w, h, 96, 96, PixelFormats.Pbgra32);
        var visual = new DrawingVisual();
        using (var dc = visual.RenderOpen())
        {
            dc.DrawRectangle(background, null, new Rect(0, 0, w, h));
            dc.DrawRectangle(new VisualBrush(content), null, new Rect(0, 0, w, h));
        }
        bmp.Render(visual);
        return bmp;
    }

    private static void Save(BitmapSource bmp, string file)
    {
        var dir = Environment.GetEnvironmentVariable("SOUNDWHEEL_PREVIEW_DIR");
        if (string.IsNullOrEmpty(dir))
            return;
        Directory.CreateDirectory(dir);
        var encoder = new PngBitmapEncoder();
        encoder.Frames.Add(BitmapFrame.Create(bmp));
        using var stream = File.Create(Path.Combine(dir, file));
        encoder.Save(stream);
    }
}
