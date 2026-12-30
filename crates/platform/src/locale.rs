//! Language and color preferences of Windows.

use std::time::{Duration, Instant};

use parking_lot::Mutex;
use windows::Win32::Globalization::GetUserDefaultUILanguage;
use winreg::RegKey;
use winreg::enums::HKEY_CURRENT_USER;

const PRIMARY_LANGUAGE: u16 = 0x3FF;
const TURKISH: u16 = 0x1F;

pub fn system_is_turkish() -> bool {
    let language = unsafe { GetUserDefaultUILanguage() };
    language & PRIMARY_LANGUAGE == TURKISH
}

/// Whether apps should be light. Windows is asked again after a moment, not on every call.
pub fn system_is_light() -> bool {
    const LIFETIME: Duration = Duration::from_millis(500);
    static LAST: Mutex<Option<(Instant, bool)>> = Mutex::new(None);
    let mut last = LAST.lock();
    match *last {
        Some((at, light)) if at.elapsed() < LIFETIME => light,
        _ => last.insert((Instant::now(), read_is_light())).1,
    }
}

fn read_is_light() -> bool {
    RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize")
        .and_then(|key| key.get_value::<u32, _>("AppsUseLightTheme"))
        .is_ok_and(|value| value != 0)
}
