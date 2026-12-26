//! Start with Windows.

use std::io;

use winreg::RegKey;
use winreg::enums::{HKEY_CURRENT_USER, KEY_READ, KEY_WRITE};

/// Passed when Windows starts the app: it stays in the tray.
pub const AUTOSTART_ARGUMENT: &str = "--autostart";
const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
/// Where Task Manager stores what the user switched off.
const APPROVED: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";
const VALUE: &str = "SoundWheel";

fn command() -> io::Result<String> {
    Ok(format!(
        "\"{}\" {AUTOSTART_ARGUMENT}",
        std::env::current_exe()?.display()
    ))
}

fn open(path: &str, access: u32) -> io::Result<RegKey> {
    RegKey::predef(HKEY_CURRENT_USER).open_subkey_with_flags(path, access)
}

pub fn is_enabled() -> bool {
    let registered = open(RUN, KEY_READ)
        .and_then(|k| k.get_value::<String, _>(VALUE))
        .is_ok();
    let disabled = open(APPROVED, KEY_READ)
        .and_then(|k| k.get_raw_value(VALUE))
        .is_ok_and(|v| v.bytes.first().is_some_and(|flags| flags & 1 != 0));
    registered && !disabled
}

pub fn set_enabled(enabled: bool) -> io::Result<()> {
    let run = open(RUN, KEY_WRITE)?;
    if !enabled {
        return ignore_missing(run.delete_value(VALUE));
    }
    run.set_value(VALUE, &command()?)?;
    match open(APPROVED, KEY_WRITE) {
        Ok(approved) => ignore_missing(approved.delete_value(VALUE)),
        Err(e) => ignore_missing(Err(e)),
    }
}

/// Corrects the path after the exe was moved.
pub fn refresh_path() {
    let update = || -> io::Result<()> {
        let run = open(RUN, KEY_READ | KEY_WRITE)?;
        let (current, wanted) = (run.get_value::<String, _>(VALUE)?, command()?);
        if current.eq_ignore_ascii_case(&wanted) {
            Ok(())
        } else {
            run.set_value(VALUE, &wanted)
        }
    };
    if let Err(e) = ignore_missing(update()) {
        log::warn!("Autostart path could not be updated: {e}");
    }
}

fn ignore_missing(result: io::Result<()>) -> io::Result<()> {
    match result {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        other => other,
    }
}
