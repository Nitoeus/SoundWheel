//! Downloads the setup program of a release, checks it and runs it.

use std::process::Command;
use std::{env, fs, io};

use windows::Win32::Security::Cryptography::{BCRYPT_SHA256_ALG_HANDLE, BCryptHash};

use super::http;
use super::release::{Release, checksum_of};
use crate::shell::app_directory;

/// Created by the setup program.
const UNINSTALLER: &str = "unins000.exe";
const MAX_CHECKSUMS: usize = 64 << 10;
const MAX_INSTALLER: usize = 200 << 20;

/// Only the setup program can replace the app. A portable copy is replaced by the user.
pub fn is_installed_build() -> bool {
    app_directory().join(UNINSTALLER).exists()
}

/// Starts the setup program of the release, which closes this app and opens the new one.
/// `NotFound` means the release lacks a file for that.
pub fn install(release: &Release, on_progress: impl Fn(f32)) -> io::Result<()> {
    let installer = release.installer().ok_or(io::ErrorKind::NotFound)?;
    let checksums = release.checksums().ok_or(io::ErrorKind::NotFound)?;
    if installer.size > MAX_INSTALLER {
        return Err(invalid("the setup program is too large"));
    }
    let list = http::get(&checksums.url, MAX_CHECKSUMS, |_| {})?;
    let expected = checksum_of(&String::from_utf8_lossy(&list), &installer.name)
        .ok_or_else(|| invalid("the setup program has no checksum"))?;
    let size = installer.size.max(1) as f32;
    let data = http::get(&installer.url, installer.size, |n| {
        on_progress(n as f32 / size)
    })?;
    if sha256(&data)? != expected {
        return Err(invalid("the checksum does not match"));
    }
    run_setup(&installer.name, &data)
}

fn invalid(reason: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, reason)
}

fn sha256(data: &[u8]) -> io::Result<[u8; 32]> {
    let mut hash = [0; 32];
    unsafe { BCryptHash(BCRYPT_SHA256_ALG_HANDLE, None, data, &mut hash) }.ok()?;
    Ok(hash)
}

fn folder() -> std::path::PathBuf {
    env::temp_dir().join("SoundWheel-Update")
}

fn run_setup(name: &str, data: &[u8]) -> io::Result<()> {
    fs::create_dir_all(folder())?;
    let setup = folder().join(name);
    fs::write(&setup, data)?;
    Command::new(setup)
        .args(["/SILENT", "/SUPPRESSMSGBOXES", "/NORESTART"])
        .spawn()
        .map(drop)
}

/// Removes the setup program of an earlier update.
pub fn clean_up() {
    // Usually not there, and Windows cleans this place up as well.
    let _ = fs::remove_dir_all(folder());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_hash() {
        let hash = sha256(b"abc").unwrap();
        assert_eq!(hash[..4], [0xBA, 0x78, 0x16, 0xBF]);
    }

    #[test]
    fn a_release_without_checksums_is_not_installed() {
        let release = super::super::release::parse(
            br#"{"tag_name":"v1.1.0","assets":[
                {"name":"SoundWheel-1.1.0-Setup.exe","browser_download_url":"u","size":5}]}"#,
        )
        .unwrap();
        let error = install(&release, |_| {}).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::NotFound);
    }
}
