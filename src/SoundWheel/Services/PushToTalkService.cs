using System.ComponentModel;
using System.Diagnostics;
using System.Runtime.InteropServices;
using System.Windows.Threading;
using SoundWheel.Models;
using SoundWheel.Services.Audio;
using static SoundWheel.Interop.NativeMethods;

namespace SoundWheel.Services;

/// <summary>
/// Holds the push-to-talk key of Discord / the game while a sound plays into the
/// microphone, and releases it shortly after the last sound ended.
/// <para>
/// Keys are sent with <c>SendInput</c> using hardware scan codes, so DirectInput and
/// Raw Input games see them too. If the user already holds the key down, nothing is
/// sent (and it is not released under their finger). UI thread only.
/// </para>
/// </summary>
public sealed class PushToTalkService : IDisposable
{
    private readonly AudioPlayer _player;
    private readonly Dispatcher _dispatcher;
    private readonly DispatcherTimer _releaseTimer;
    private bool _enabled;
    private int _key;
    private int _releaseDelayMs = 300;
    private IReadOnlyList<PttProfile> _profiles = Array.Empty<PttProfile>();
    private int _heldKey; // the key we pressed, 0 when none
    private bool _disposed;

    /// <summary>Returns the foreground window's process name (without .exe). Overridable for unit tests.</summary>
    internal Func<string?> ForegroundProcessProvider { get; set; } = GetForegroundProcessName;

    public PushToTalkService(AudioPlayer player, Dispatcher dispatcher)
    {
        _player = player;
        _dispatcher = dispatcher;
        _releaseTimer = new DispatcherTimer(DispatcherPriority.Normal, dispatcher);
        _releaseTimer.Tick += (_, _) =>
        {
            _releaseTimer.Stop();
            Release();
        };
        _player.MicPlaybackStarted += OnMicStarted;
        _player.MicPlaybackStopped += OnMicStopped;
    }

    /// <summary>True while SoundWheel holds the key down.</summary>
    public bool IsHolding => _heldKey != 0;

    public void Configure(bool enabled, int key, int releaseDelayMs, IReadOnlyList<PttProfile>? profiles = null)
    {
        if (_disposed)
            return;
        if (key is < 0 or >= 256)
            key = 0;
        releaseDelayMs = Math.Clamp(releaseDelayMs, 0, 3000);

        var normalizedProfiles = profiles is null
            ? Array.Empty<PttProfile>()
            : profiles
                .Where(p => p is not null && !string.IsNullOrWhiteSpace(p.ProcessName) && p.Key is > 0 and < 256)
                .Select(p => new PttProfile { ProcessName = PttProfile.NormalizeProcessName(p.ProcessName), Key = p.Key })
                .ToArray();

        var keyChanged = key != _key;
        _profiles = normalizedProfiles;
        _enabled = enabled && (key > 0 || _profiles.Count > 0);
        _key = key;
        _releaseDelayMs = releaseDelayMs;

        if (!_enabled || keyChanged)
            Release();
        if (_enabled && _player.IsPlayingOnMic)
            HandleMicStarted();
    }

    /// <summary>Resolves the PTT key for the currently focused process (falls back to the default key).</summary>
    internal int ResolveKeyForCurrentWindow()
    {
        if (_profiles.Count > 0)
        {
            var proc = PttProfile.NormalizeProcessName(ForegroundProcessProvider?.Invoke());
            if (proc.Length > 0)
            {
                foreach (var p in _profiles)
                {
                    if (string.Equals(p.ProcessName, proc, StringComparison.OrdinalIgnoreCase))
                        return p.Key;
                }
            }
        }
        return _key;
    }

    internal static string? GetForegroundProcessName()
    {
        try
        {
            var hwnd = GetForegroundWindow();
            if (hwnd == IntPtr.Zero)
                return null;
            GetWindowThreadProcessId(hwnd, out var pid);
            if (pid == 0)
                return null;
            using var process = Process.GetProcessById((int)pid);
            return process.ProcessName;
        }
        catch
        {
            return null;
        }
    }

    public void Dispose()
    {
        if (_disposed)
            return;
        _disposed = true;
        _player.MicPlaybackStarted -= OnMicStarted;
        _player.MicPlaybackStopped -= OnMicStopped;
        _releaseTimer.Stop();
        Release();
    }

    private void OnMicStarted(object? sender, EventArgs e) =>
        _dispatcher.BeginInvoke(HandleMicStarted);

    private void OnMicStopped(object? sender, EventArgs e) =>
        _dispatcher.BeginInvoke(HandleMicStopped);

    private void HandleMicStarted()
    {
        _releaseTimer.Stop();
        if (_disposed || !_enabled || _heldKey != 0)
            return;

        var key = ResolveKeyForCurrentWindow();
        if (key <= 0)
            return;
        if ((GetAsyncKeyState(key) & 0x8000) != 0)
            return; // the user is already talking

        if (Send(key, down: true))
            _heldKey = key;
    }

    private void HandleMicStopped()
    {
        if (_disposed || _heldKey == 0)
            return;
        if (_player.IsPlayingOnMic)
            return; // another sound started in the meantime
        if (_releaseDelayMs <= 0)
        {
            Release();
            return;
        }
        _releaseTimer.Interval = TimeSpan.FromMilliseconds(_releaseDelayMs);
        _releaseTimer.Start();
    }

    private void Release()
    {
        if (_heldKey == 0)
            return;
        var key = _heldKey;
        _heldKey = 0;
        Send(key, down: false);
    }

    /// <summary>Builds one key or mouse button transition. Visible for tests of the input layout.</summary>
    internal static INPUT CreateInput(int vk, bool down)
    {
        switch (vk)
        {
            case VK_MBUTTON:
                return Mouse(down ? MOUSEEVENTF_MIDDLEDOWN : MOUSEEVENTF_MIDDLEUP, 0);
            case VK_XBUTTON1:
                return Mouse(down ? MOUSEEVENTF_XDOWN : MOUSEEVENTF_XUP, XBUTTON1);
            case VK_XBUTTON2:
                return Mouse(down ? MOUSEEVENTF_XDOWN : MOUSEEVENTF_XUP, XBUTTON2);
        }

        var scan = (ushort)MapVirtualKey((uint)vk, MAPVK_VK_TO_VSC);
        var flags = scan != 0 ? KEYEVENTF_SCANCODE : 0u;
        if (IsExtendedKey(vk))
            flags |= KEYEVENTF_EXTENDEDKEY;
        if (!down)
            flags |= KEYEVENTF_KEYUP;
        return new INPUT
        {
            type = INPUT_KEYBOARD,
            U = new InputUnion { ki = new KEYBDINPUT { wVk = (ushort)vk, wScan = scan, dwFlags = flags } },
        };

        static INPUT Mouse(uint flags, uint data) => new()
        {
            type = INPUT_MOUSE,
            U = new InputUnion { mi = new MOUSEINPUT { dwFlags = flags, mouseData = data } },
        };
    }

    private static bool Send(int vk, bool down)
    {
        var inputs = new[] { CreateInput(vk, down) };
        if (SendInput(1, inputs, Marshal.SizeOf<INPUT>()) == 1)
            return true;
        Log.Warn($"Push-to-talk: SendInput failed for key 0x{vk:X2}", new Win32Exception(Marshal.GetLastWin32Error()));
        return false;
    }

    private static bool IsExtendedKey(int vk) => vk is 0x21 or 0x22 or 0x23 or 0x24 // PgUp PgDn End Home
        or 0x25 or 0x26 or 0x27 or 0x28 // arrows
        or 0x2D or 0x2E // Insert Delete
        or 0xA3 or 0xA5 // right Ctrl / right Alt
        or 0x6F or 0x90; // Num / and NumLock
}
