//! Sends keys and mouse buttons.

use windows::Win32::UI::Input::KeyboardAndMouse::*;

/// Not assigned to any key; sent to keep a lone Alt or Win from opening a menu.
const VK_MASK: u16 = 0xE8;
const XBUTTON1: u32 = 1;
const XBUTTON2: u32 = 2;

fn keyboard(vk: u16, scan: u16, flags: KEYBD_EVENT_FLAGS) -> INPUT {
    let ki = KEYBDINPUT {
        wVk: VIRTUAL_KEY(vk),
        wScan: scan,
        dwFlags: flags,
        ..Default::default()
    };
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 { ki },
    }
}

fn mouse(flags: MOUSE_EVENT_FLAGS, data: u32) -> INPUT {
    let mi = MOUSEINPUT {
        dwFlags: flags,
        mouseData: data,
        ..Default::default()
    };
    INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 { mi },
    }
}

fn send(inputs: &[INPUT]) -> bool {
    let sent = unsafe { SendInput(inputs, size_of::<INPUT>() as i32) };
    if sent as usize != inputs.len() {
        log::warn!("SendInput failed: {}", windows::core::Error::from_thread());
    }
    sent as usize == inputs.len()
}

pub(super) fn mask_key() {
    send(&[
        keyboard(VK_MASK, 0, KEYBD_EVENT_FLAGS(0)),
        keyboard(VK_MASK, 0, KEYEVENTF_KEYUP),
    ]);
}

/// Keys on the extended part of the keyboard need a flag next to their scan code.
fn is_extended(vk: i32) -> bool {
    matches!(
        vk,
        0x21..=0x28 | 0x2D | 0x2E | 0x5B | 0x5C | 0x6F | 0x90 | 0xA3 | 0xA5
    )
}

fn input_for(vk: i32, down: bool) -> INPUT {
    let pick = |on, off| if down { on } else { off };
    match vk {
        0x04 => mouse(pick(MOUSEEVENTF_MIDDLEDOWN, MOUSEEVENTF_MIDDLEUP), 0),
        0x05 => mouse(pick(MOUSEEVENTF_XDOWN, MOUSEEVENTF_XUP), XBUTTON1),
        0x06 => mouse(pick(MOUSEEVENTF_XDOWN, MOUSEEVENTF_XUP), XBUTTON2),
        _ => {
            let scan = unsafe { MapVirtualKeyW(vk as u32, MAPVK_VK_TO_VSC) } as u16;
            let mut flags = KEYBD_EVENT_FLAGS(0);
            if scan != 0 {
                flags |= KEYEVENTF_SCANCODE; // games read scan codes
            }
            if is_extended(vk) {
                flags |= KEYEVENTF_EXTENDEDKEY;
            }
            if !down {
                flags |= KEYEVENTF_KEYUP;
            }
            keyboard(vk as u16, scan, flags)
        }
    }
}

/// Presses or releases a key or mouse button (4 = middle, 5/6 = extra buttons).
pub(super) fn key(vk: i32, down: bool) -> bool {
    send(&[input_for(vk, down)])
}

pub(super) fn is_down(vk: i32) -> bool {
    unsafe { GetAsyncKeyState(vk) < 0 }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_key_and_mouse_input() {
        let v = input_for(0x56, true);
        let ki = unsafe { v.Anonymous.ki };
        assert_eq!(
            (v.r#type, ki.wScan, ki.dwFlags),
            (INPUT_KEYBOARD, 0x2F, KEYEVENTF_SCANCODE)
        );
        let right_ctrl = unsafe { input_for(0xA3, false).Anonymous.ki }.dwFlags;
        assert_eq!(
            right_ctrl,
            KEYEVENTF_SCANCODE | KEYEVENTF_EXTENDEDKEY | KEYEVENTF_KEYUP
        );
        let side = input_for(0x06, false);
        let mi = unsafe { side.Anonymous.mi };
        assert_eq!(
            (side.r#type, mi.dwFlags, mi.mouseData),
            (INPUT_MOUSE, MOUSEEVENTF_XUP, 2)
        );
    }
}
