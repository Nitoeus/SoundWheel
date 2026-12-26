//! Language and color preferences of Windows.

use windows::Win32::Globalization::GetUserDefaultUILanguage;
use winreg::RegKey;
use winreg::enums::HKEY_CURRENT_USER;

const PRIMARY_LANGUAGE: u16 = 0x3FF;
const TURKISH: u16 = 0x1F;

pub fn system_is_turkish() -> bool {
    let language = unsafe { GetUserDefaultUILanguage() };
    language & PRIMARY_LANGUAGE == TURKISH
}

/// Whether apps should be light.
pub fn system_is_light() -> bool {
    RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize")
        .and_then(|key| key.get_value::<u32, _>("AppsUseLightTheme"))
        .is_ok_and(|value| value != 0)
}
