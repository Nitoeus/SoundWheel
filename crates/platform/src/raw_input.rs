//! Raw input: mouse movement that also arrives while a game holds the cursor.

use windows::Win32::Foundation::{HWND, LPARAM};
use windows::Win32::UI::Input::*;

const USAGE_PAGE_GENERIC: u16 = 1;
const USAGE_MOUSE: u16 = 2;
const USAGE_KEYBOARD: u16 = 6;
const MOUSE_MOVE_ABSOLUTE: u16 = 1;

fn register(usage: u16, flags: RAWINPUTDEVICE_FLAGS, target: HWND) {
    let device = RAWINPUTDEVICE {
        usUsagePage: USAGE_PAGE_GENERIC,
        usUsage: usage,
        dwFlags: flags,
        hwndTarget: target,
    };
    if let Err(e) =
        unsafe { RegisterRawInputDevices(&[device], size_of::<RAWINPUTDEVICE>() as u32) }
    {
        log::warn!("Raw input could not be changed (usage {usage}): {e}");
    }
}

pub(super) fn start(window: HWND) {
    register(USAGE_MOUSE, RIDEV_INPUTSINK, window);
}

pub(super) fn stop() {
    register(USAGE_MOUSE, RIDEV_REMOVE, HWND::default());
}

/// Undoes the raw input registration of the window library. While a window of this process is in
/// front, Windows skips our own keyboard hook as long as the process receives raw keys, so
/// neither the hotkeys nor their assignment would work there.
/// Call after the event loop was created.
pub fn release_devices() {
    register(USAGE_KEYBOARD, RIDEV_REMOVE, HWND::default());
    register(USAGE_MOUSE, RIDEV_REMOVE, HWND::default());
}

/// Relative movement carried by a `WM_INPUT` message.
pub(super) fn movement(lparam: LPARAM) -> Option<(i32, i32)> {
    let mut input = RAWINPUT::default();
    let mut size = size_of::<RAWINPUT>() as u32;
    let read = unsafe {
        GetRawInputData(
            HRAWINPUT(lparam.0 as *mut _),
            RID_INPUT,
            Some((&raw mut input).cast()),
            &mut size,
            size_of::<RAWINPUTHEADER>() as u32,
        )
    };
    if read == u32::MAX || input.header.dwType != RIM_TYPEMOUSE.0 {
        return None;
    }
    let mouse = unsafe { input.data.mouse };
    let moved = mouse.lLastX != 0 || mouse.lLastY != 0;
    (mouse.usFlags.0 & MOUSE_MOVE_ABSOLUTE == 0 && moved).then_some((mouse.lLastX, mouse.lLastY))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn registered() -> Vec<u16> {
        let mut devices = [RAWINPUTDEVICE::default(); 8];
        let mut count = devices.len() as u32;
        let size = size_of::<RAWINPUTDEVICE>() as u32;
        let found =
            unsafe { GetRegisteredRawInputDevices(Some(devices.as_mut_ptr()), &mut count, size) };
        devices[..found as usize]
            .iter()
            .map(|d| d.usUsage)
            .collect()
    }

    #[test]
    fn releases_what_the_window_library_registered() {
        register(USAGE_KEYBOARD, RAWINPUTDEVICE_FLAGS(0), HWND::default());
        register(USAGE_MOUSE, RAWINPUTDEVICE_FLAGS(0), HWND::default());
        assert_eq!(registered().len(), 2);
        release_devices();
        assert!(registered().is_empty());
    }
}
