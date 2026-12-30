//! Names of keys in the keyboard layout in use.

use windows::Win32::UI::Input::KeyboardAndMouse::{MAPVK_VK_TO_CHAR, MapVirtualKeyW};

/// Set for keys that only add an accent to the next letter.
const DEAD_KEY: u32 = 0x8000_0000;

/// What is printed on a key, such as "Ğ" on a Turkish keyboard.
pub fn layout_key_name(virtual_key: i32) -> Option<String> {
    let code = u32::try_from(virtual_key).ok()?;
    let value = unsafe { MapVirtualKeyW(code, MAPVK_VK_TO_CHAR) } & !DEAD_KEY;
    printed(char::from_u32(value)?)
}

fn printed(c: char) -> Option<String> {
    if c.is_control() || c.is_whitespace() {
        return None;
    }
    // Only Turkish layouts have a key of its own for the dotted i.
    if c == 'i' {
        return Some("İ".to_owned());
    }
    let upper: String = c.to_uppercase().collect();
    // "ß" would become "SS".
    Some(if upper.chars().count() == 1 {
        upper
    } else {
        c.to_string()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn letters_look_as_printed() {
        let name = |c| printed(c).unwrap_or_default();
        assert_eq!(
            [name('ğ'), name('i'), name('ß'), name('.')],
            ["Ğ", "İ", "ß", "."]
        );
        assert_eq!(printed('\0'), None);
    }

    #[test]
    fn keys_without_a_character_have_no_name() {
        assert_eq!(layout_key_name(0x70), None); // F1
        assert_eq!(layout_key_name(-1), None);
    }
}
