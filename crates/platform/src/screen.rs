//! Cursor, monitors and display scaling.

use windows::Win32::Foundation::{POINT, RECT};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromPoint,
};
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::WindowsAndMessaging::GetCursorPos;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Area {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl From<RECT> for Area {
    fn from(r: RECT) -> Self {
        Self {
            left: r.left,
            top: r.top,
            right: r.right,
            bottom: r.bottom,
        }
    }
}

impl Area {
    pub fn center(&self) -> (i32, i32) {
        ((self.left + self.right) / 2, (self.top + self.bottom) / 2)
    }

    /// Top left corner of a `size` square around `center` that stays inside.
    pub fn place_square(&self, center: (i32, i32), size: i32) -> (i32, i32) {
        let place = |c: i32, low: i32, high: i32| (c - size / 2).min(high - size).max(low);
        (
            place(center.0, self.left, self.right),
            place(center.1, self.top, self.bottom),
        )
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Monitor {
    pub bounds: Area,
    /// Without the taskbar.
    pub work: Area,
    /// 1.0 = 100 %.
    pub scale: f32,
}

pub fn cursor() -> (i32, i32) {
    let mut p = POINT::default();
    let _ = unsafe { GetCursorPos(&mut p) };
    (p.x, p.y)
}

pub fn monitor_at((x, y): (i32, i32)) -> Monitor {
    let mut info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    unsafe {
        let monitor = MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST);
        if !GetMonitorInfoW(monitor, &mut info).as_bool() {
            info.rcMonitor = RECT {
                left: 0,
                top: 0,
                right: 1920,
                bottom: 1080,
            };
            info.rcWork = info.rcMonitor;
        }
        let (mut dpi, mut unused) = (96, 96);
        let _ = GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi, &mut unused);
        Monitor {
            bounds: info.rcMonitor.into(),
            work: info.rcWork.into(),
            scale: dpi.max(96) as f32 / 96.0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn squares_stay_on_the_monitor() {
        let area = Area {
            left: -1920,
            top: 0,
            right: 0,
            bottom: 1080,
        };
        assert_eq!(area.center(), (-960, 540));
        assert_eq!(area.place_square((-960, 540), 500), (-1210, 290));
        assert_eq!(area.place_square((-5, 5), 500), (-500, 0));
        assert_eq!(area.place_square((-5, 5), 5000), (-1920, 0));
    }
}
