using System.ComponentModel;
using System.Runtime.InteropServices;
using System.Windows.Interop;
using static SoundWheel.Interop.NativeMethods;

namespace SoundWheel.Services;

/// <summary>
/// Reports relative mouse movement through Raw Input while the wheel is open.
/// <para>
/// Games often lock the cursor to the screen centre, so the cursor position alone
/// cannot tell which direction the player moved. Raw Input with
/// <c>RIDEV_INPUTSINK</c> delivers movement deltas to our (never focused) window
/// even while another application is in the foreground.
/// </para>
/// </summary>
public sealed class MouseDeltaService : IDisposable
{
    private const ushort HidUsagePageGeneric = 0x01;
    private const ushort HidUsageMouse = 0x02;

    private readonly IntPtr _hwnd;
    private readonly HwndSource _source;
    private readonly IntPtr _buffer;
    private readonly uint _bufferSize = 256;
    private bool _registered;
    private bool _disposed;

    /// <param name="hwnd">Window that receives <c>WM_INPUT</c> (the wheel overlay).</param>
    public MouseDeltaService(IntPtr hwnd)
    {
        _hwnd = hwnd;
        _source = HwndSource.FromHwnd(hwnd) ?? throw new ArgumentException("Not a WPF window handle.", nameof(hwnd));
        _source.AddHook(WndProc);
        _buffer = Marshal.AllocHGlobal((int)_bufferSize);
    }

    /// <summary>Relative movement in mouse counts (x right, y down). Raised on the UI thread.</summary>
    public event Action<int, int>? Moved;

    /// <summary>Starts receiving mouse deltas. Returns false if Raw Input is unavailable.</summary>
    public bool Start()
    {
        if (_registered || _disposed)
            return _registered;

        var device = new[]
        {
            new RAWINPUTDEVICE { usUsagePage = HidUsagePageGeneric, usUsage = HidUsageMouse, dwFlags = RIDEV_INPUTSINK, hwndTarget = _hwnd },
        };
        _registered = RegisterRawInputDevices(device, 1, (uint)Marshal.SizeOf<RAWINPUTDEVICE>());
        if (!_registered)
            Log.Warn("RegisterRawInputDevices failed; falling back to cursor position", new Win32Exception(Marshal.GetLastWin32Error()));
        return _registered;
    }

    /// <summary>Stops receiving mouse deltas.</summary>
    public void Stop()
    {
        if (!_registered)
            return;

        var device = new[]
        {
            new RAWINPUTDEVICE { usUsagePage = HidUsagePageGeneric, usUsage = HidUsageMouse, dwFlags = RIDEV_REMOVE, hwndTarget = IntPtr.Zero },
        };
        if (!RegisterRawInputDevices(device, 1, (uint)Marshal.SizeOf<RAWINPUTDEVICE>()))
            Log.Warn("Raw input unregistration failed", new Win32Exception(Marshal.GetLastWin32Error()));
        _registered = false;
    }

    public void Dispose()
    {
        if (_disposed)
            return;
        Stop();
        _disposed = true;
        _source.RemoveHook(WndProc);
        Marshal.FreeHGlobal(_buffer);
    }

    private IntPtr WndProc(IntPtr hwnd, int msg, IntPtr wParam, IntPtr lParam, ref bool handled)
    {
        if (msg != WM_INPUT || !_registered)
            return IntPtr.Zero;

        try
        {
            var size = _bufferSize;
            var headerSize = (uint)Marshal.SizeOf<RAWINPUTHEADER>();
            var read = GetRawInputData(lParam, RID_INPUT, _buffer, ref size, headerSize);
            if (read == uint.MaxValue || read < headerSize)
                return IntPtr.Zero;

            var input = Marshal.PtrToStructure<RAWINPUTMOUSE>(_buffer);
            if (input.header.dwType == RIM_TYPEMOUSE
                && (input.mouse.usFlags & MOUSE_MOVE_ABSOLUTE) == 0
                && (input.mouse.lLastX != 0 || input.mouse.lLastY != 0))
            {
                Moved?.Invoke(input.mouse.lLastX, input.mouse.lLastY);
            }
        }
        catch (Exception ex)
        {
            Log.Error("WM_INPUT handling failed", ex);
        }

        // Not handled: DefWindowProc must still run for WM_INPUT.
        return IntPtr.Zero;
    }
}
