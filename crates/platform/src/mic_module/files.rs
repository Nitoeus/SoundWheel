//! The module's DLL in Program Files (the audio service cannot read user folders).

use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};
use std::{fs, io};

use windows::Win32::Storage::FileSystem::{
    GetFileVersionInfoSizeW, GetFileVersionInfoW, MOVEFILE_DELAY_UNTIL_REBOOT, MoveFileExW,
    VS_FIXEDFILEINFO, VerQueryValueW,
};
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::UI::Shell::{
    FOLDERID_ProgramData, FOLDERID_ProgramFiles, FOLDERID_System, KF_FLAG_DEFAULT,
    SHGetKnownFolderPath,
};
use windows::core::{GUID, HSTRING, w};
use winreg::RegKey;
use winreg::enums::{HKEY_LOCAL_MACHINE, KEY_QUERY_VALUE, KEY_SET_VALUE};

use super::ModuleError;
use crate::shell::app_directory;

const DLL: &str = "SoundWheelApo.dll";
const FOLDER: &str = "SoundWheel";
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Asks Windows itself: environment variables can be changed by any program of the user,
/// but this code also runs with administrator rights.
fn known_folder(id: &GUID, fallback: &str) -> PathBuf {
    let found = unsafe {
        SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None).map(|path| {
            let text = path.to_string();
            CoTaskMemFree(Some(path.0.cast()));
            text
        })
    };
    match found {
        Ok(Ok(path)) => path.into(),
        _ => fallback.into(),
    }
}

pub(super) fn installed_path() -> PathBuf {
    known_folder(&FOLDERID_ProgramFiles, r"C:\Program Files")
        .join(FOLDER)
        .join(DLL)
}

/// The DLL shipped next to the app.
fn bundled_path() -> PathBuf {
    app_directory().join(DLL)
}

pub(super) fn is_missing_or_outdated() -> bool {
    let (installed, bundled) = (installed_path(), bundled_path());
    if !installed.exists() {
        return true;
    }
    bundled.exists()
        && is_older(file_version(&installed), file_version(&bundled), || {
            !same_content(&installed, &bundled)
        })
}

/// A newer installed module is left alone, so switching versions does not ask for a repair.
fn is_older(installed: Option<u64>, bundled: Option<u64>, differs: impl Fn() -> bool) -> bool {
    match (installed, bundled) {
        (_, None) => differs(),
        (None, Some(_)) => true,
        (Some(installed), Some(bundled)) => installed < bundled,
    }
}

fn file_version(path: &Path) -> Option<u64> {
    let name = HSTRING::from(path.as_os_str());
    unsafe {
        let size = GetFileVersionInfoSizeW(&name, None);
        if size == 0 {
            return None;
        }
        let mut data = vec![0u64; (size as usize).div_ceil(8)];
        GetFileVersionInfoW(&name, None, size, data.as_mut_ptr().cast()).ok()?;
        let (mut info, mut length) = (std::ptr::null_mut(), 0);
        if !VerQueryValueW(data.as_ptr().cast(), w!("\\"), &mut info, &mut length).as_bool()
            || (length as usize) < size_of::<VS_FIXEDFILEINFO>()
        {
            return None;
        }
        let info = info.cast::<VS_FIXEDFILEINFO>().read_unaligned();
        let version = u64::from(info.dwFileVersionMS) << 32 | u64::from(info.dwFileVersionLS);
        (version != 0).then_some(version)
    }
}

fn same_content(a: &Path, b: &Path) -> bool {
    matches!((fs::read(a), fs::read(b)), (Ok(a), Ok(b)) if a == b)
}

pub(super) fn install() -> Result<(), ModuleError> {
    let (source, target) = (bundled_path(), installed_path());
    if !source.exists() {
        return Err(ModuleError::DllMissing);
    }
    cancel_pending_delete(&target);
    if let Some(folder) = target.parent() {
        fs::create_dir_all(folder)?;
    }
    if !same_content(&source, &target) {
        if target.exists() && fs::remove_file(&target).is_err() {
            move_away(&target)?;
        }
        fs::copy(&source, &target)?;
    }
    prepare_log_folder();
    Ok(())
}

pub(super) fn remove() -> io::Result<()> {
    let target = installed_path();
    if !target.exists() || fs::remove_file(&target).is_ok() {
        return Ok(());
    }
    move_away(&target)
}

/// A loaded DLL cannot be deleted, but renamed. The new name is deleted at the next start of
/// Windows - never the real one, where a new DLL may be by then.
fn move_away(dll: &Path) -> io::Result<()> {
    let ticks = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis();
    let old = dll.with_file_name(format!("{DLL}.old-{ticks}"));
    fs::rename(dll, &old)?;
    let name = HSTRING::from(old.as_os_str());
    if let Err(e) = unsafe { MoveFileExW(&name, None, MOVEFILE_DELAY_UNTIL_REBOOT) } {
        log::warn!("The old module stays in Program Files: {e}");
    }
    Ok(())
}

/// Old versions of the app could leave a "delete at restart" for the module's real name.
fn cancel_pending_delete(dll: &Path) {
    const VALUE: &str = "PendingFileRenameOperations";
    let update = || -> io::Result<()> {
        let key = RegKey::predef(HKEY_LOCAL_MACHINE).open_subkey_with_flags(
            r"SYSTEM\CurrentControlSet\Control\Session Manager",
            KEY_QUERY_VALUE | KEY_SET_VALUE,
        )?;
        let mut value = key.get_raw_value(VALUE)?;
        let target = format!(r"\??\{}", dll.display());
        let Some(bytes) = without_delete_of(&value.bytes, &target) else {
            return Ok(());
        };
        value.bytes = bytes.into();
        key.set_raw_value(VALUE, &value)
    };
    match update() {
        Err(e) if e.kind() != io::ErrorKind::NotFound => {
            log::warn!("Pending file operations could not be checked: {e}");
        }
        _ => {}
    }
}

/// The value holds pairs of strings (source, destination); an empty destination means
/// "delete". Works on raw data, because the usual list readers stop at empty strings.
/// Returns `None` when nothing needs to change.
fn without_delete_of(data: &[u8], target: &str) -> Option<Vec<u8>> {
    let units: Vec<u16> = data
        .as_chunks::<2>()
        .0
        .iter()
        .map(|b| u16::from_le_bytes([b[0], b[1]]))
        .collect();
    let body = units.strip_suffix(&[0]).unwrap_or(&units);
    let mut parts: Vec<&[u16]> = body.split(|c| *c == 0).collect();
    if parts.last().is_some_and(|last| last.is_empty()) && parts.len() % 2 == 1 {
        parts.pop();
    }
    let is_target = |pair: &[&[u16]]| {
        pair.len() == 2
            && pair[1].is_empty()
            && String::from_utf16_lossy(pair[0]).eq_ignore_ascii_case(target)
    };
    if !parts.chunks(2).any(is_target) {
        return None;
    }
    let mut kept: Vec<u16> = Vec::new();
    for part in parts.chunks(2).filter(|pair| !is_target(pair)).flatten() {
        kept.extend_from_slice(part);
        kept.push(0);
    }
    kept.push(0);
    Some(kept.into_iter().flat_map(u16::to_le_bytes).collect())
}

/// The module writes a small log. It runs as LocalService, which gets access to our own
/// folder only.
fn prepare_log_folder() {
    let folder = known_folder(&FOLDERID_ProgramData, r"C:\ProgramData").join(FOLDER);
    let icacls = known_folder(&FOLDERID_System, r"C:\Windows\System32").join("icacls.exe");
    let result = fs::create_dir_all(&folder).and_then(|()| {
        // Every user may create folders there, also a link that leads somewhere else.
        if fs::symlink_metadata(&folder)?.file_type().is_symlink() {
            return Err(io::Error::other("the folder is a link"));
        }
        std::process::Command::new(icacls)
            .arg(&folder)
            .args(["/grant", "*S-1-5-19:(OI)(CI)M"])
            .creation_flags(CREATE_NO_WINDOW)
            .status()
    });
    if !matches!(&result, Ok(status) if status.success()) {
        log::warn!("The module's log folder could not be prepared: {result:?}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn multi(parts: &[&str]) -> Vec<u8> {
        let text: String = parts.iter().map(|p| format!("{p}\0")).collect::<String>() + "\0";
        text.encode_utf16().flat_map(u16::to_le_bytes).collect()
    }

    #[test]
    fn only_the_modules_own_delete_is_cancelled() {
        let dll = r"\??\C:\Program Files\SoundWheel\SoundWheelApo.dll";
        let before = multi(&[r"\??\C:\a", "", dll, "", r"\??\C:\b", r"!\??\C:\c"]);
        let after = multi(&[r"\??\C:\a", "", r"\??\C:\b", r"!\??\C:\c"]);
        assert_eq!(
            without_delete_of(&before, &dll.to_lowercase()),
            Some(after.clone())
        );
        assert_eq!(without_delete_of(&after, dll), None);
        // A rename to another name is not a delete.
        assert_eq!(without_delete_of(&multi(&[dll, r"\??\C:\x"]), dll), None);
        assert_eq!(without_delete_of(&multi(&[r"\??\C:\a", ""]), dll), None);
    }

    #[test]
    fn versions_decide_about_updates() {
        assert!(is_older(Some(1), Some(2), || false));
        assert!(!is_older(Some(3), Some(2), || true));
        assert!(is_older(None, Some(2), || false));
        assert!(is_older(None, None, || true));
        let system = known_folder(&FOLDERID_System, r"C:\Windows\System32").join("kernel32.dll");
        assert!(file_version(&system).unwrap() >> 48 >= 6);
        assert_eq!(file_version(Path::new("missing.dll")), None);
    }
}
