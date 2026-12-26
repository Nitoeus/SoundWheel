//! Click-through, always-on-top windows with per-pixel transparency that never take focus.

use windows::Win32::Foundation::{COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, POINT, SIZE, WPARAM};
use windows::Win32::Graphics::Gdi::{AC_SRC_ALPHA, AC_SRC_OVER, BLENDFUNCTION};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{PCWSTR, Result, w};

use super::canvas::Canvas;

const CLASS: PCWSTR = w!("SoundWheel.Overlay");

pub(super) fn register_class(proc: WNDPROC) -> Result<HINSTANCE> {
    unsafe {
        let instance: HINSTANCE = GetModuleHandleW(None)?.into();
        let class = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: proc,
            hInstance: instance,
            lpszClassName: CLASS,
            ..Default::default()
        };
        if RegisterClassExW(&class) == 0 {
            return Err(windows::core::Error::from_thread());
        }
        Ok(instance)
    }
}

pub(super) unsafe extern "system" fn default_proc(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if message == WM_MOUSEACTIVATE {
        return LRESULT(MA_NOACTIVATE as isize);
    }
    unsafe { DefWindowProcW(window, message, wparam, lparam) }
}

pub(super) struct OverlayWindow {
    pub handle: HWND,
    visible: bool,
}

impl OverlayWindow {
    pub fn new(instance: HINSTANCE, title: PCWSTR) -> Result<Self> {
        let style =
            WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_TOPMOST;
        let handle = unsafe {
            CreateWindowExW(
                style,
                CLASS,
                title,
                WS_POPUP,
                0,
                0,
                1,
                1,
                None,
                None,
                Some(instance),
                None,
            )?
        };
        Ok(Self {
            handle,
            visible: false,
        })
    }

    /// Shows the canvas' picture with its top left corner at `position`.
    pub fn present(&mut self, canvas: &Canvas, position: (i32, i32), opacity: f32) -> Result<()> {
        let Some((dc, (width, height))) = canvas.bitmap() else {
            return Ok(());
        };
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: (opacity.clamp(0.0, 1.0) * 255.0).round() as u8,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };
        let position = POINT {
            x: position.0,
            y: position.1,
        };
        let size = SIZE {
            cx: width,
            cy: height,
        };
        unsafe {
            UpdateLayeredWindow(
                self.handle,
                None,
                Some(&position),
                Some(&size),
                Some(dc),
                Some(&POINT::default()),
                COLORREF(0),
                Some(&blend),
                ULW_ALPHA,
            )?;
            if !self.visible {
                self.visible = true;
                let _ = ShowWindow(self.handle, SW_SHOWNOACTIVATE);
                // Again on top of windows that became topmost later.
                let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE;
                SetWindowPos(self.handle, Some(HWND_TOPMOST), 0, 0, 0, 0, flags)?;
            }
        }
        Ok(())
    }

    pub fn hide(&mut self) {
        if self.visible {
            self.visible = false;
            let _ = unsafe { ShowWindow(self.handle, SW_HIDE) };
        }
    }
}

impl Drop for OverlayWindow {
    fn drop(&mut self) {
        let _ = unsafe { DestroyWindow(self.handle) };
    }
}
