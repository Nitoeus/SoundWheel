//! The icon in the notification area, with its menu, on its own thread.

use std::cell::RefCell;
use std::sync::mpsc::sync_channel;
use std::thread;

use windows::Win32::Foundation::{E_FAIL, HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{Error, HSTRING, PCWSTR, Result, w};

const CLASS: PCWSTR = w!("SoundWheel.Tray");
const CALLBACK: u32 = WM_APP + 10;
const REMOVE: u32 = WM_APP + 11;
const ICON_ID: u32 = 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrayEvent {
    Open,
    /// The menu item with this id.
    Menu(u32),
}

pub enum MenuItem {
    /// `id` must not be 0.
    Entry {
        id: u32,
        text: String,
        checked: bool,
    },
    Separator,
}

struct State {
    icon: HICON,
    tip: String,
    taskbar_created: u32,
    menu: Box<dyn Fn() -> Vec<MenuItem>>,
    on_event: Box<dyn Fn(TrayEvent)>,
}

thread_local! {
    static STATE: RefCell<Option<State>> = const { RefCell::new(None) };
}

/// Handle to the tray icon.
pub struct Tray(isize);

impl Tray {
    /// `ico` is the content of an .ico file. `menu` is asked every time the menu opens.
    /// Both callbacks run on the tray thread.
    pub fn start(
        ico: &'static [u8],
        tip: &str,
        menu: impl Fn() -> Vec<MenuItem> + Send + 'static,
        on_event: impl Fn(TrayEvent) + Send + 'static,
    ) -> Result<Self> {
        let tip = tip.to_owned();
        let (ready, started) = sync_channel(1);
        let run = move || {
            let created = create_window().and_then(|window| {
                let icon = load_icon(ico, unsafe { GetSystemMetrics(SM_CXSMICON) })?;
                let taskbar_created = unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) };
                let (menu, on_event) = (Box::new(menu), Box::new(on_event));
                STATE.set(Some(State {
                    icon,
                    tip,
                    taskbar_created,
                    menu,
                    on_event,
                }));
                show_icon(window);
                Ok(window)
            });
            let running = created.is_ok();
            let _ = ready.send(created.map(|window| window.0 as isize));
            let mut msg = MSG::default();
            while running && unsafe { GetMessageW(&mut msg, None, 0, 0) }.as_bool() {
                unsafe { DispatchMessageW(&msg) };
            }
        };
        thread::Builder::new()
            .name("tray".into())
            .spawn(run)
            .map_err(|e| Error::new(E_FAIL, e.to_string()))?;
        started
            .recv()
            .unwrap_or_else(|_| Err(E_FAIL.into()))
            .map(Self)
    }

    /// Removes the icon; without this it would stay visible after the app ended.
    pub fn remove(&self) {
        let window = HWND(self.0 as *mut _);
        unsafe { SendMessageW(window, REMOVE, None, None) };
    }
}

fn create_window() -> Result<HWND> {
    unsafe {
        let instance = GetModuleHandleW(None)?.into();
        let class = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(window_proc),
            hInstance: instance,
            lpszClassName: CLASS,
            ..Default::default()
        };
        if RegisterClassExW(&class) == 0 {
            return Err(Error::from_thread());
        }
        // Not message-only: those never get "TaskbarCreated".
        CreateWindowExW(
            WS_EX_TOOLWINDOW,
            CLASS,
            w!("SoundWheel Tray"),
            WS_POPUP,
            0,
            0,
            0,
            0,
            None,
            None,
            Some(instance),
            None,
        )
    }
}

fn icon_data(window: HWND) -> NOTIFYICONDATAW {
    NOTIFYICONDATAW {
        cbSize: size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: window,
        uID: ICON_ID,
        ..Default::default()
    }
}

fn show_icon(window: HWND) {
    STATE.with_borrow(|state| {
        let Some(state) = state else { return };
        let mut data = icon_data(window);
        data.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP;
        data.uCallbackMessage = CALLBACK;
        data.hIcon = state.icon;
        let tip_length = data.szTip.len() - 1;
        for (slot, c) in data.szTip[..tip_length]
            .iter_mut()
            .zip(state.tip.encode_utf16())
        {
            *slot = c;
        }
        if !unsafe { Shell_NotifyIconW(NIM_ADD, &data) }.as_bool() {
            // Early at sign-in there is no taskbar yet; "TaskbarCreated" follows.
            log::info!("The tray icon could not be added yet");
        }
    });
}

fn show_menu(window: HWND) -> Result<Option<u32>> {
    let items = STATE.with_borrow(|s| s.as_ref().map(|s| (s.menu)()).unwrap_or_default());
    unsafe {
        let menu = CreatePopupMenu()?;
        for item in items {
            match item {
                MenuItem::Entry { id, text, checked } => {
                    let flags = if checked {
                        MF_STRING | MF_CHECKED
                    } else {
                        MF_STRING
                    };
                    AppendMenuW(menu, flags, id as usize, &HSTRING::from(text))?;
                }
                MenuItem::Separator => AppendMenuW(menu, MF_SEPARATOR, 0, None)?,
            }
        }
        let mut cursor = POINT::default();
        GetCursorPos(&mut cursor)?;
        // Otherwise the menu would stay open after a click elsewhere.
        let _ = SetForegroundWindow(window);
        let flags = TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON | TPM_BOTTOMALIGN;
        let chosen = TrackPopupMenu(menu, flags, cursor.x, cursor.y, None, window, None);
        DestroyMenu(menu)?;
        Ok(u32::try_from(chosen.0).ok().filter(|id| *id != 0))
    }
}

fn emit(event: TrayEvent) {
    STATE.with_borrow(|s| {
        if let Some(state) = s {
            (state.on_event)(event);
        }
    });
}

unsafe extern "system" fn window_proc(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match message {
        CALLBACK => match lparam.0 as u32 {
            WM_LBUTTONUP => emit(TrayEvent::Open),
            WM_RBUTTONUP => match show_menu(window) {
                Ok(chosen) => chosen.into_iter().for_each(|id| emit(TrayEvent::Menu(id))),
                Err(e) => log::warn!("Tray menu failed: {e}"),
            },
            _ => {}
        },
        REMOVE => {
            let _ = unsafe { Shell_NotifyIconW(NIM_DELETE, &icon_data(window)) };
        }
        _ => {
            let created = STATE.with_borrow(|s| s.as_ref().map(|s| s.taskbar_created));
            if created == Some(message) {
                show_icon(window); // Explorer was restarted
            }
            return unsafe { DefWindowProcW(window, message, wparam, lparam) };
        }
    }
    LRESULT(0)
}

/// Picks the image of an .ico file that fits `size` best.
fn best_image(ico: &[u8], size: i32) -> Option<&[u8]> {
    let word = |at: usize| Some(u16::from_le_bytes(ico.get(at..at + 2)?.try_into().ok()?));
    let long = |at: usize| Some(u32::from_le_bytes(ico.get(at..at + 4)?.try_into().ok()?) as usize);
    let entries = (0..word(4)? as usize).map(|i| 6 + i * 16);
    let width = |at: &usize| match ico.get(*at) {
        Some(0) | None => 256,
        Some(w) => i32::from(*w),
    };
    // The smallest one that is large enough, else the largest.
    let best = entries.min_by_key(|at| {
        let w = width(at);
        if w >= size { w - size } else { 1000 + size - w }
    })?;
    let (length, offset) = (long(best + 8)?, long(best + 12)?);
    ico.get(offset..offset.checked_add(length)?)
}

fn load_icon(ico: &[u8], size: i32) -> Result<HICON> {
    const ICON_VERSION: u32 = 0x30000;
    let image = best_image(ico, size).ok_or_else(|| Error::new(E_FAIL, "bad icon file"))?;
    unsafe { CreateIconFromResourceEx(image, true, ICON_VERSION, size, size, LR_DEFAULTCOLOR) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_app_icon_loads() {
        let ico = include_bytes!("../../../assets/SoundWheel.ico");
        for size in [16, 20, 32, 48] {
            let icon = load_icon(ico, size).unwrap();
            unsafe { DestroyIcon(icon).unwrap() };
        }
        assert!(best_image(&ico[..20], 16).is_none());
        assert!(best_image(&[], 16).is_none());
    }
}
