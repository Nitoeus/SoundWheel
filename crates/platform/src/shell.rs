//! Explorer and the browser.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};

use windows::Win32::UI::Shell::{
    ILCreateFromPathW, ILFree, SHOpenFolderAndSelectItems, ShellExecuteW,
};
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
use windows::core::{HSTRING, w};

/// Values up to this one are errors of `ShellExecuteW`.
const SHELL_ERROR_LIMIT: isize = 32;

fn open(target: &OsStr) {
    let file = HSTRING::from(target);
    let result = unsafe { ShellExecuteW(None, w!("open"), &file, None, None, SW_SHOWNORMAL) };
    if result.0 as isize <= SHELL_ERROR_LIMIT {
        log::warn!("{} could not be opened", target.display());
    }
}

pub fn open_folder(folder: &Path) {
    if folder.is_dir() {
        open(folder.as_os_str());
    }
}

/// Opens a folder of the app, which may not exist before its first use.
pub fn open_own_folder(folder: &Path) {
    if let Err(e) = std::fs::create_dir_all(folder) {
        log::warn!("{} could not be created: {e}", folder.display());
    }
    open_folder(folder);
}

/// Opens a web page. Anything but https is refused.
pub fn open_url(url: &str) {
    if url.starts_with("https://") {
        open(OsStr::new(url));
    } else {
        log::warn!("Refused to open {url}");
    }
}

/// Opens the file's folder with the file selected. Needs COM on the calling thread.
pub fn reveal(file: &Path) {
    unsafe {
        let item = ILCreateFromPathW(&HSTRING::from(file.as_os_str()));
        if item.is_null() {
            file.parent().into_iter().for_each(open_folder);
            return;
        }
        if let Err(e) = SHOpenFolderAndSelectItems(item, None, 0) {
            log::warn!("Explorer could not be opened: {e}");
        }
        ILFree(Some(item));
    }
}

/// The folder of the running exe.
pub fn app_directory() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(Path::to_owned))
        .unwrap_or_default()
}
