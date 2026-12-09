using System.ComponentModel;
using System.Runtime.InteropServices;
using System.Windows.Threading;
using SoundWheel.Interop;
using SoundWheel.Models;
using static SoundWheel.Interop.NativeMethods;

namespace SoundWheel.Services;

/// <summary>Arguments of <see cref="HotkeyService.Pressed"/> / <see cref="HotkeyService.Released"/>.</summary>
public sealed class HotkeyEventArgs(string id) : EventArgs
{
    /// <summary>The id the binding was registered with.</summary>
    public string Id { get; } = id;
}

/// <summary>
/// Global hotkeys with separate "pressed" and "released" notifications.
/// <para>
/// <c>RegisterHotKey</c> only reports presses, so a low-level keyboard hook
/// (<c>WH_KEYBOARD_LL</c>) is used instead.
/// </para>
/// <para>
/// Windows holds back <b>every</b> key press of every program (games included) until the
/// hook callback returns, so the hook runs on its own high-priority thread with its own
/// message loop, never on the UI thread: a busy settings window, layout or garbage
/// collection must not delay the game's input. The callback only does bookkeeping and
/// posts the real work to the dispatcher.
/// </para>
/// <para>Injected input (e.g. from <c>SendInput</c>) is ignored, so a future
/// push-to-talk automation cannot trigger SoundWheel's own hotkeys.</para>
/// </summary>
public sealed class HotkeyService : IDisposable
{
    /// <summary>A gap longer than this between two key-downs means we missed a key-up.</summary>
    private const uint MissedKeyUpThresholdMs = 1500;

    private const uint WM_QUIT = 0x0012;

    private readonly Dispatcher _dispatcher;
    private readonly LowLevelKeyboardProc _proc; // kept in a field so the GC cannot collect it

    /// <summary>Replaced as a whole (copy on write); the hook thread reads it without locks.</summary>
    private volatile Registration[] _registrations = Array.Empty<Registration>();
    private IntPtr _hook;
    private Thread? _hookThread;
    private uint _hookThreadId;
    private volatile Action<HotkeyBinding?>? _capture;
    private volatile bool _captureSingleKey;
    private volatile bool _suppressTriggerKey = true;
    private volatile bool _blockOtherKeys;
    private readonly bool[] _swallowedKeys = new bool[256];
    private readonly bool[] _passedDownKeys = new bool[256];
    private bool _disposed;

    public HotkeyService(Dispatcher dispatcher)
    {
        _dispatcher = dispatcher;
        _proc = HookCallback;
    }

    /// <summary>A registered hotkey went down (auto-repeat is filtered out).</summary>
    public event EventHandler<HotkeyEventArgs>? Pressed;

    /// <summary>The trigger key of a pressed hotkey was released.</summary>
    public event EventHandler<HotkeyEventArgs>? Released;

    /// <summary>When true the trigger key is swallowed so other apps do not see it.</summary>
    public bool SuppressTriggerKey
    {
        get => _suppressTriggerKey;
        set => _suppressTriggerKey = value;
    }

    /// <summary>
    /// When true, all non-hotkey key presses are swallowed while active (e.g. while the wheel is open)
    /// so games do not receive them. Matching key-ups of swallowed keys are also swallowed even after
    /// blocking ends, while keys that were already held before blocking started still release normally.
    /// </summary>
    public bool BlockOtherKeys
    {
        get => _blockOtherKeys;
        set => _blockOtherKeys = value;
    }

    /// <summary>True while a key press is being recorded for the settings window.</summary>
    public bool IsCapturing => _capture is not null;

    /// <summary>Installs the keyboard hook on its own thread. Returns false (and logs) on failure.</summary>
    public bool Start()
    {
        ObjectDisposedException.ThrowIf(_disposed, this);
        if (_hookThread is not null)
            return _hook != IntPtr.Zero;

        using var ready = new ManualResetEventSlim();
        _hookThread = new Thread(() => RunHookThread(ready))
        {
            Name = "SoundWheel keyboard hook",
            IsBackground = true,
            Priority = ThreadPriority.Highest,
        };
        _hookThread.Start();
        ready.Wait(TimeSpan.FromSeconds(5));
        return _hook != IntPtr.Zero;
    }

    /// <summary>Hook thread: installs the hook, then pumps messages until <see cref="Dispose"/> posts WM_QUIT.</summary>
    private void RunHookThread(ManualResetEventSlim ready)
    {
        _hookThreadId = GetCurrentThreadId();
        // Force the Win32 message queue to exist before signalling ready so PostThreadMessage(WM_QUIT) cannot race.
        PeekMessage(out _, IntPtr.Zero, 0, 0, PM_NOREMOVE);
        _hook = SetWindowsHookEx(WH_KEYBOARD_LL, _proc, GetModuleHandle(null), 0);
        if (_hook == IntPtr.Zero)
        {
            Log.Error("SetWindowsHookEx failed", new Win32Exception(Marshal.GetLastWin32Error()));
            ready.Set();
            return;
        }
        Log.Info("Keyboard hook installed (own thread)");
        ready.Set();

        while (GetMessage(out var msg, IntPtr.Zero, 0, 0) > 0)
        {
            TranslateMessage(ref msg);
            DispatchMessage(ref msg);
        }

        if (!UnhookWindowsHookEx(_hook))
            Log.Warn("UnhookWindowsHookEx failed", new Win32Exception(Marshal.GetLastWin32Error()));
        _hook = IntPtr.Zero;
        Log.Info("Keyboard hook removed");
    }

    /// <summary>Adds, replaces or (with an invalid/null binding) removes a hotkey.</summary>
    public void SetBinding(string id, HotkeyBinding? binding)
    {
        var list = _registrations.ToList();
        var existing = list.FirstOrDefault(r => r.Id == id);
        list.RemoveAll(r => r.Id == id);
        if (binding is { IsValid: true })
        {
            // Same binding again (settings saved): keep its "held" state.
            list.Add(existing is not null && existing.Binding.Equals(binding) ? existing : new Registration(id, binding));
        }

        // Bindings with more modifiers win when several share a trigger key
        // (e.g. "Ctrl+Q" must take precedence over "Q").
        list.Sort((a, b) => ModifierCount(b.Binding.Modifiers).CompareTo(ModifierCount(a.Binding.Modifiers)));
        _registrations = list.ToArray();
    }

    /// <summary>Removes every binding whose id matches <paramref name="predicate"/>.</summary>
    public void RemoveBindings(Func<string, bool> predicate) =>
        _registrations = _registrations.Where(r => !predicate(r.Id)).ToArray();

    /// <summary>
    /// Records the next key press (with its modifiers) instead of handling hotkeys.
    /// Escape cancels and reports <c>null</c>. The callback runs on the UI thread.
    /// </summary>
    public void BeginCapture(Action<HotkeyBinding?> onCaptured, bool singleKey = false)
    {
        CancelCapture();
        _captureSingleKey = singleKey;
        _capture = onCaptured;
    }

    /// <summary>Stops an active capture and reports <c>null</c> to it.</summary>
    public void CancelCapture()
    {
        _captureSingleKey = false;
        Interlocked.Exchange(ref _capture, null)?.Invoke(null);
    }

    public void Dispose()
    {
        if (_disposed)
            return;
        _disposed = true;
        Interlocked.Exchange(ref _capture, null);

        if (_hookThread is not null)
        {
            PostThreadMessage(_hookThreadId, WM_QUIT, IntPtr.Zero, IntPtr.Zero);
            _hookThread.Join(TimeSpan.FromSeconds(2));
            _hookThread = null;
        }
    }

    // --------------------------------------------------------------------------------

    private IntPtr HookCallback(int nCode, IntPtr wParam, IntPtr lParam)
    {
        try
        {
            if (nCode >= 0 && HandleKey((int)wParam, Marshal.PtrToStructure<KBDLLHOOKSTRUCT>(lParam)))
                return (IntPtr)1; // swallow
        }
        catch (Exception ex)
        {
            // Never let an exception escape into user32.
            Log.Error("Keyboard hook callback failed", ex);
        }

        return CallNextHookEx(_hook, nCode, wParam, lParam);
    }

    /// <returns>True if the key event must be swallowed.</returns>
    internal bool HandleKey(int message, KBDLLHOOKSTRUCT data)
    {
        if ((data.flags & LLKHF_INJECTED) != 0)
            return false;

        var vk = (int)data.vkCode;
        var isDown = message is WM_KEYDOWN or WM_SYSKEYDOWN;
        var isUp = message is WM_KEYUP or WM_SYSKEYUP;

        if (_capture is not null)
            return HandleCapture(vk, isDown);
        var suppress = _suppressTriggerKey;

        foreach (var reg in _registrations)
        {
            if (reg.Binding.VirtualKey != vk)
                continue;

            if (isDown)
            {
                if (reg.IsHeld)
                {
                    if (data.time - reg.LastDownTime < MissedKeyUpThresholdMs)
                    {
                        reg.LastDownTime = data.time;
                        return suppress; // auto-repeat
                    }

                    // The key-up was lost (secure desktop, hook timeout, ...): treat as a new press.
                    Raise(Released, reg.Id);
                    reg.IsHeld = false;
                }

                if (!ModifiersHeld(reg.Binding.Modifiers))
                    continue;

                reg.IsHeld = true;
                reg.LastDownTime = data.time;
                Raise(Pressed, reg.Id);

                // Alt/Win pressed and released "alone" (because we swallowed the trigger key)
                // would open the window menu or the Start menu. Sending an unassigned key
                // in between prevents that (same trick AutoHotkey uses).
                if (suppress && (reg.Binding.Modifiers & (HotkeyModifiers.Alt | HotkeyModifiers.Win)) != 0)
                    ThreadPool.QueueUserWorkItem(_ => SendMaskKey()); // not from inside the hook callback

                return suppress;
            }

            if (isUp && reg.IsHeld)
            {
                reg.IsHeld = false;
                Raise(Released, reg.Id);
                return suppress;
            }
        }

        var inRange = (uint)vk < (uint)_swallowedKeys.Length;
        if (isUp)
        {
            if (inRange && _swallowedKeys[vk])
            {
                _swallowedKeys[vk] = false;
                return true;
            }
            if (inRange)
                _passedDownKeys[vk] = false;
            return false;
        }

        if (isDown)
        {
            if (_blockOtherKeys)
            {
                // Auto-repeats of a key that was already held BEFORE blocking started (e.g. walking
                // with W or holding Alt) must NOT be added to _swallowedKeys, otherwise its key-up
                // would be swallowed and the key would stay stuck in the game.
                if (inRange && !_passedDownKeys[vk])
                    _swallowedKeys[vk] = true;
                return true;
            }
            if (inRange)
                _passedDownKeys[vk] = true;
        }

        return false;
    }

    private bool HandleCapture(int vk, bool isDown)
    {
        if (!isDown)
            return false;
        var single = _captureSingleKey;
        if (!single && IsModifierKey(vk))
            return false; // let modifiers through so they can be combined

        var capture = Interlocked.Exchange(ref _capture, null);
        if (capture is null)
            return false;
        _captureSingleKey = false;
        var result = vk == VK_ESCAPE
            ? null
            : new HotkeyBinding(single ? HotkeyModifiers.None : CurrentModifiers(), vk);
        _dispatcher.BeginInvoke(() => capture(result));
        return true;
    }

    private void Raise(EventHandler<HotkeyEventArgs>? handler, string id)
    {
        if (handler is null)
            return;
        var args = new HotkeyEventArgs(id);
        _dispatcher.BeginInvoke(() =>
        {
            try { handler(this, args); }
            catch (Exception ex) { Log.Error($"Hotkey handler for '{id}' failed", ex); }
        });
    }

    private static bool ModifiersHeld(HotkeyModifiers required) => (CurrentModifiers() & required) == required;

    private static HotkeyModifiers CurrentModifiers()
    {
        var mods = HotkeyModifiers.None;
        if (IsDown(VK_MENU)) mods |= HotkeyModifiers.Alt;
        if (IsDown(VK_CONTROL)) mods |= HotkeyModifiers.Ctrl;
        if (IsDown(VK_SHIFT)) mods |= HotkeyModifiers.Shift;
        if (IsDown(VK_LWIN) || IsDown(VK_RWIN)) mods |= HotkeyModifiers.Win;
        return mods;
    }

    private static bool IsDown(int vk) => (GetAsyncKeyState(vk) & 0x8000) != 0;

    internal static bool IsModifierKey(int vk) => vk is VK_SHIFT or VK_CONTROL or VK_MENU
        or VK_LSHIFT or VK_RSHIFT or VK_LCONTROL or VK_RCONTROL or VK_LMENU or VK_RMENU
        or VK_LWIN or VK_RWIN;

    private static int ModifierCount(HotkeyModifiers m) => System.Numerics.BitOperations.PopCount((uint)m);

    private static void SendMaskKey()
    {
        var inputs = new[]
        {
            new INPUT { type = INPUT_KEYBOARD, U = new InputUnion { ki = new KEYBDINPUT { wVk = VK_MASK_KEY } } },
            new INPUT { type = INPUT_KEYBOARD, U = new InputUnion { ki = new KEYBDINPUT { wVk = VK_MASK_KEY, dwFlags = KEYEVENTF_KEYUP } } },
        };
        if (SendInput((uint)inputs.Length, inputs, Marshal.SizeOf<INPUT>()) != inputs.Length)
            Log.Warn("SendInput (mask key) failed", new Win32Exception(Marshal.GetLastWin32Error()));
    }

    [StructLayout(LayoutKind.Sequential)]
    private struct MSG
    {
        public IntPtr hwnd;
        public uint message;
        public IntPtr wParam;
        public IntPtr lParam;
        public uint time;
        public int ptX;
        public int ptY;
    }

    private const uint PM_NOREMOVE = 0x0000;

    [DllImport("user32.dll")]
    private static extern bool PeekMessage(out MSG msg, IntPtr hWnd, uint min, uint max, uint removeMsg);

    [DllImport("user32.dll")]
    private static extern int GetMessage(out MSG msg, IntPtr hWnd, uint min, uint max);

    [DllImport("user32.dll")]
    private static extern bool TranslateMessage(ref MSG msg);

    [DllImport("user32.dll")]
    private static extern IntPtr DispatchMessage(ref MSG msg);

    [DllImport("user32.dll", SetLastError = true)]
    private static extern bool PostThreadMessage(uint threadId, uint msg, IntPtr wParam, IntPtr lParam);

    private sealed class Registration(string id, HotkeyBinding binding)
    {
        public string Id { get; } = id;
        public HotkeyBinding Binding { get; } = binding;
        public bool IsHeld { get; set; }
        public uint LastDownTime { get; set; }
    }
}
