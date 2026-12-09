using System.IO;
using System.Threading;
using System.Windows;
using System.Windows.Threading;
using SoundWheel.Interop;
using SoundWheel.Services;
using SoundWheel.Services.Audio;
using SoundWheel.Services.Mic;
using SoundWheel.ViewModels;
using SoundWheel.Views;
using Forms = System.Windows.Forms;

namespace SoundWheel;

/// <summary>
/// Entry point: one instance only, then the services (settings, player, keyboard hook,
/// wheel), the main window and the tray icon. Nothing runs in the background while idle:
/// the keyboard hook waits for keys, the audio stream closes when silent.
/// </summary>
public partial class App : Application
{
    // Different from SoundWheel Studio, so both can be installed side by side.
    private const string InstanceMutexName = @"Local\SoundWheelLite.SingleInstance.4F1A9C3E";
    private const string ShowEventName = @"Local\SoundWheelLite.Show.4F1A9C3E";

    private Mutex? _instanceMutex;
    private EventWaitHandle? _showSignal;
    private RegisteredWaitHandle? _showWait;
    private SettingsStore? _store;
    private HotkeyService? _hotkeys;
    private Soundboard? _soundboard;
    private PushToTalkService? _ptt;
    private ClipRecorderService? _clipRecorder;
    private MicPreviewService? _micPreview;
    private OsdWindow? _osd;
    private WheelController? _wheel;
    private MainViewModel? _vm;
    private MainWindow? _window;
    private Forms.NotifyIcon? _tray;
    private bool _trayHintShown;
    private bool _cleanedUp;

    protected override void OnStartup(StartupEventArgs e)
    {
        base.OnStartup(e);

        // Elevated helper (UAC) started by "Kur" / "Kaldır": change the microphone module and exit.
        if (ApoElevation.IsElevatedCommand(e.Args))
        {
            Log.Initialize(Path.Combine(SettingsStore.DefaultDirectory, "logs"));
            Log.Info($"Elevated command: {string.Join(' ', e.Args)}");
            _cleanedUp = true;
            var code = ApoElevation.Execute(e.Args);
            Log.Shutdown();
            Shutdown(code);
            return;
        }

        _instanceMutex = new Mutex(initiallyOwned: true, InstanceMutexName, out var createdNew);
        if (!createdNew)
        {
            // Already running: bring its window up and quit.
            try
            {
                using var signal = EventWaitHandle.OpenExisting(ShowEventName);
                signal.Set();
            }
            catch (Exception)
            {
                // the other instance is starting or closing
            }
            _instanceMutex.Dispose();
            _instanceMutex = null;
            _cleanedUp = true;
            Shutdown();
            return;
        }

        _store = new SettingsStore();
        Log.Initialize(Path.Combine(_store.Directory, "logs"));
        Log.Info($"SoundWheel {typeof(App).Assembly.GetName().Version} starting");
        DispatcherUnhandledException += OnDispatcherUnhandledException;
        AppDomain.CurrentDomain.UnhandledException += (_, args) => Log.Error("Unhandled exception", args.ExceptionObject as Exception);
        TaskScheduler.UnobservedTaskException += (_, args) =>
        {
            Log.Error("Unobserved task exception", args.Exception);
            args.SetObserved();
        };

        _store.Load();
        // Older versions kept only the original path (e.g. Downloads): move those sounds into our own folder.
        if (SoundImporter.ImportAll(_store.Current, _store.Directory) > 0)
            _store.SaveNow();
        ThemeManager.Apply(_store.Current.Theme); // "system" on a fresh install: matches Windows
        ThemeManager.WatchWindows();
        LocalizationManager.Apply(_store.Current.Language); // "system": Turkish on TR Windows, English otherwise
        AppIdentity.Apply(_store.Directory); // own name + logo for notifications and the taskbar
        if (StartupService.IsEnabled)
            StartupService.RefreshPath();

        _hotkeys = new HotkeyService(Dispatcher);
        if (!_hotkeys.Start())
            Log.Warn("Hotkeys are not available");
        _soundboard = new Soundboard(_store, new MicFeed());
        _ptt = new PushToTalkService(_soundboard.Player, Dispatcher);
        _ptt.Configure(_store.Current.PttEnabled, _store.Current.PttKey, _store.Current.PttReleaseDelayMs, _store.Current.PttProfiles);
        _clipRecorder = new ClipRecorderService();
        _micPreview = new MicPreviewService();
        _osd = new OsdWindow();
        _osd.EnsureCreated();

        _vm = new MainViewModel(_store, _soundboard, _hotkeys, _ptt, _clipRecorder, _micPreview,
            (msg, ico) => _osd.ShowToast(msg, ico, _store.Current.AccentColor));
        var vm = _vm;
        _wheel = new WheelController(_hotkeys, _store, new WheelWindow())
        {
            PlayingProgress = _soundboard.Progress,
        };
        _wheel.SoundChosen += sound =>
        {
            var wasPlaying = _soundboard.Player.IsPlaying(sound.Id);
            _soundboard.Toggle(sound);
            if (!wasPlaying)
                vm.NotifySoundPlayed(sound);
        };
        _wheel.BoardChanged += vm.SelectBoard;
        vm.CapturingChanged += capturing =>
        {
            _wheel.IsEnabled = !capturing;
            if (capturing)
                _wheel.Cancel();
        };

        _window = new MainWindow(vm);
        _window.HiddenToTray += OnHiddenToTray;
        _window.Closed += (_, _) => Shutdown();
        CreateTray();

        vm.ExitRequested += ExitApp;
        vm.UpdateAvailableDetected += version =>
        {
            if (_window is { IsVisible: false } && _tray is not null)
            {
                _tray.ShowBalloonTip(
                    5000,
                    LocalizationManager.T("SoundWheel güncellemesi mevcut", "SoundWheel update available"),
                    LocalizationManager.T(
                        $"Yeni sürüm {version} yayınlandı. Güncellemek için SoundWheel'i aç.",
                        $"New version {version} is available. Open SoundWheel to update."),
                    Forms.ToolTipIcon.Info);
            }
        };

        _showSignal = new EventWaitHandle(false, EventResetMode.AutoReset, ShowEventName);
        _showWait = ThreadPool.RegisterWaitForSingleObject(_showSignal,
            (_, _) => Dispatcher.BeginInvoke(ShowWindow), null, Timeout.Infinite, executeOnlyOnce: false);

        if (!e.Args.Contains(StartupService.AutostartArgument))
            _window.Show();

        _ = vm.CheckForUpdatesOnStartupAsync();
    }

    private void ShowWindow() => _window?.ShowFromTray();

    private void OnHiddenToTray()
    {
        if (_trayHintShown || _tray is null)
            return;
        _trayHintShown = true;
        _tray.ShowBalloonTip(3000, "SoundWheel arka planda", "Kısayollar ve çark çalışmaya devam ediyor. Tepsideki simgeden açabilirsin.", Forms.ToolTipIcon.None);
    }

    private void CreateTray()
    {
        var menu = new Forms.ContextMenuStrip { ShowImageMargin = false };
        menu.Items.Add("SoundWheel'i aç", null, (_, _) => ShowWindow());
        menu.Items.Add("Tümünü durdur", null, (_, _) => _soundboard?.StopAll());
        menu.Items.Add(new Forms.ToolStripSeparator());
        menu.Items.Add("Çıkış", null, (_, _) => ExitApp());
        menu.Renderer = new TrayMenuRenderer();
        menu.Opened += (_, _) => DwmHelper.RoundPopup(menu.Handle, ThemeManager.IsLight
            ? System.Drawing.Color.FromArgb(0xCB, 0xCB, 0xD6)
            : System.Drawing.Color.FromArgb(0x34, 0x34, 0x3F));

        _tray = new Forms.NotifyIcon
        {
            Text = "SoundWheel",
            Icon = LoadIcon(),
            ContextMenuStrip = menu,
            Visible = true,
        };
        _tray.MouseClick += (_, args) =>
        {
            if (args.Button == Forms.MouseButtons.Left)
                ShowWindow();
        };
    }

    private static System.Drawing.Icon LoadIcon()
    {
        try
        {
            var info = GetResourceStream(new Uri("pack://application:,,,/Assets/SoundWheel.ico"));
            if (info is not null)
            {
                using var stream = info.Stream;
                return new System.Drawing.Icon(stream, Forms.SystemInformation.SmallIconSize);
            }
        }
        catch (Exception ex)
        {
            Log.Warn("Tray icon could not be loaded", ex);
        }
        return System.Drawing.SystemIcons.Application;
    }

    private void ExitApp()
    {
        if (_window is not null)
            _window.AllowClose = true;
        Shutdown();
    }

    private void OnDispatcherUnhandledException(object sender, DispatcherUnhandledExceptionEventArgs e)
    {
        Log.Error("Unhandled UI exception", e.Exception);
        e.Handled = true; // keep running: a soundboard must not vanish mid-game
    }

    protected override void OnExit(ExitEventArgs e)
    {
        Cleanup();
        base.OnExit(e);
    }

    private void Cleanup()
    {
        if (_cleanedUp)
            return;
        _cleanedUp = true;
        try
        {
            _store?.SaveNow();
            _showWait?.Unregister(null);
            _showSignal?.Dispose();
            if (_tray is not null)
            {
                _tray.Visible = false;
                _tray.Dispose();
            }
            _wheel?.Dispose();
            _vm?.Dispose();
            _micPreview?.Dispose();
            _osd?.Dispose();
            _clipRecorder?.Dispose();
            _ptt?.Dispose();
            _hotkeys?.Dispose();
            _soundboard?.Dispose();
        }
        catch (Exception ex)
        {
            Log.Error("Cleanup failed", ex);
        }
        finally
        {
            Log.Info("SoundWheel stopped");
            Log.Shutdown();
            if (_instanceMutex is not null)
            {
                try { _instanceMutex.ReleaseMutex(); } catch (ApplicationException) { }
                _instanceMutex.Dispose();
            }
        }
    }

    /// <summary>Dark tray menu that matches the window.</summary>
    private sealed class TrayMenuRenderer : Forms.ToolStripProfessionalRenderer
    {
        private static System.Drawing.Color Back => ThemeManager.IsLight ? System.Drawing.Color.FromArgb(0xFF, 0xFF, 0xFF) : System.Drawing.Color.FromArgb(0x20, 0x20, 0x2B);
        private static System.Drawing.Color Hover => ThemeManager.IsLight ? System.Drawing.Color.FromArgb(0xEC, 0xEC, 0xF2) : System.Drawing.Color.FromArgb(0x2C, 0x2C, 0x3A);
        private static System.Drawing.Color Text => ThemeManager.IsLight ? System.Drawing.Color.FromArgb(0x16, 0x16, 0x1D) : System.Drawing.Color.FromArgb(0xED, 0xED, 0xF3);
        private static System.Drawing.Color Line => ThemeManager.IsLight ? System.Drawing.Color.FromArgb(0xE1, 0xE1, 0xE9) : System.Drawing.Color.FromArgb(0x34, 0x34, 0x3F);

        protected override void OnRenderToolStripBackground(Forms.ToolStripRenderEventArgs e) => e.Graphics.Clear(Back);

        protected override void OnRenderToolStripBorder(Forms.ToolStripRenderEventArgs e)
        {
        }

        protected override void OnRenderMenuItemBackground(Forms.ToolStripItemRenderEventArgs e)
        {
            using var brush = new System.Drawing.SolidBrush(e.Item.Selected ? Hover : Back);
            e.Graphics.FillRectangle(brush, new System.Drawing.Rectangle(2, 0, e.Item.Width - 4, e.Item.Height));
        }

        protected override void OnRenderItemText(Forms.ToolStripItemTextRenderEventArgs e)
        {
            e.TextColor = Text;
            base.OnRenderItemText(e);
        }

        protected override void OnRenderSeparator(Forms.ToolStripSeparatorRenderEventArgs e)
        {
            using var pen = new System.Drawing.Pen(Line);
            var y = e.Item.Height / 2;
            e.Graphics.DrawLine(pen, 8, y, e.Item.Width - 8, y);
        }
    }
}
