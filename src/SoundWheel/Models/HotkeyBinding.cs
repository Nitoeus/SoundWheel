using System.Text.Json.Serialization;
using System.Text;
using System.Windows.Input;

namespace SoundWheel.Models;

/// <summary>Modifier keys of a global hotkey.</summary>
[Flags]
public enum HotkeyModifiers
{
    None = 0,
    Alt = 1,
    Ctrl = 2,
    Shift = 4,
    Win = 8,
}

/// <summary>
/// A global hotkey: zero or more modifiers plus one trigger key, stored as a Win32
/// virtual-key code so it maps 1:1 to what the low-level keyboard hook reports.
/// </summary>
public sealed record HotkeyBinding(HotkeyModifiers Modifiers, int VirtualKey)
{
    /// <summary>True when a trigger key is set.</summary>
    [JsonIgnore]
    public bool IsValid => VirtualKey > 0 && VirtualKey < 256;

    public static HotkeyBinding Default(HotkeyModifiers modifiers, Key key) =>
        new(modifiers, KeyInterop.VirtualKeyFromKey(key));

    /// <summary>Human readable text such as "Alt + Q".</summary>
    public override string ToString()
    {
        if (!IsValid)
            return "—";

        var sb = new StringBuilder();
        if (Modifiers.HasFlag(HotkeyModifiers.Ctrl)) sb.Append("Ctrl + ");
        if (Modifiers.HasFlag(HotkeyModifiers.Alt)) sb.Append("Alt + ");
        if (Modifiers.HasFlag(HotkeyModifiers.Shift)) sb.Append("Shift + ");
        if (Modifiers.HasFlag(HotkeyModifiers.Win)) sb.Append("Win + ");
        sb.Append(KeyName(VirtualKey));
        return sb.ToString();
    }

    internal static string KeyName(int vk)
    {
        var key = KeyInterop.KeyFromVirtualKey(vk);
        return key switch
        {
            >= Key.D0 and <= Key.D9 => ((char)('0' + (key - Key.D0))).ToString(),
            >= Key.NumPad0 and <= Key.NumPad9 => "Num " + (key - Key.NumPad0),
            _ when vk == 0x04 => "Fare orta tuş",
            _ when vk == 0x05 => "Fare 4 (geri)",
            _ when vk == 0x06 => "Fare 5 (ileri)",
            Key.Oem3 => "`",
            Key.OemMinus => "-",
            Key.OemPlus => "=",
            Key.OemComma => ",",
            Key.OemPeriod => ".",
            Key.None => $"VK {vk}",
            _ => key.ToString(),
        };
    }
}
