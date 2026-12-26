//! Finds windows of this app and changes how Windows draws them.

use windows::Win32::Foundation::{HWND, LPARAM};
use windows::Win32::Graphics::Dwm::{DWMWINDOWATTRIBUTE, DwmSetWindowAttribute};
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::WindowsAndMessaging::{EnumThreadWindows, GetWindowTextW};
use windows::core::{BOOL, Result};

struct Search<'a> {
    title: &'a str,
    found: Option<HWND>,
}

/// The window with this title that belongs to the calling thread.
pub(crate) fn find(title: &str) -> Option<HWND> {
    let mut search = Search { title, found: None };
    let pointer = LPARAM(&raw mut search as isize);
    let _ = unsafe { EnumThreadWindows(GetCurrentThreadId(), Some(compare), pointer) };
    search.found
}

unsafe extern "system" fn compare(window: HWND, pointer: LPARAM) -> BOOL {
    let search = unsafe { &mut *(pointer.0 as *mut Search) };
    let mut buffer = [0u16; 128];
    let length = unsafe { GetWindowTextW(window, &mut buffer) }.max(0) as usize;
    if String::from_utf16_lossy(&buffer[..length]) == search.title {
        search.found = Some(window);
    }
    BOOL::from(search.found.is_none())
}

/// `T` must be the type Windows expects for `attribute`.
pub(crate) fn set_attribute<T>(
    window: HWND,
    attribute: DWMWINDOWATTRIBUTE,
    value: T,
) -> Result<()> {
    unsafe {
        DwmSetWindowAttribute(
            window,
            attribute,
            (&raw const value).cast(),
            size_of::<T>() as u32,
        )
    }
}
