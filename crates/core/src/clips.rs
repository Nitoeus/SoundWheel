//! Storage of instant clips.

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

pub const CLIPS_FOLDER: &str = "Clips";

fn clip_files(dir: &Path) -> Vec<(PathBuf, u64)> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    entries
        .flatten()
        .filter(|e| {
            e.path()
                .extension()
                .is_some_and(|x| x.eq_ignore_ascii_case("wav"))
        })
        .filter_map(|e| Some((e.path(), e.metadata().ok()?.len())))
        .collect()
}

/// Number of saved clips and their total size.
pub fn storage_info(dir: &Path) -> (usize, u64) {
    let files = clip_files(dir);
    (files.len(), files.iter().map(|f| f.1).sum())
}

/// Clips that no list uses, with their sizes.
pub fn unused<'a>(dir: &Path, used: impl Iterator<Item = &'a str>) -> Vec<(PathBuf, u64)> {
    let used: HashSet<String> = used.map(str::to_lowercase).collect();
    let mut files = clip_files(dir);
    files.retain(|(path, _)| !used.contains(&path.to_string_lossy().to_lowercase()));
    files
}

/// Deletes the given clips. Returns how many were deleted and the freed bytes.
pub fn delete(files: Vec<(PathBuf, u64)>) -> (usize, u64) {
    files
        .into_iter()
        .filter(|(path, _)| fs::remove_file(path).is_ok())
        .fold((0, 0), |(count, bytes), (_, size)| {
            (count + 1, bytes + size)
        })
}

/// A free file name for a new clip; `stamp` is the local time (`2026-12-22_20-15-00`).
pub fn unique_path(dir: &Path, stamp: &str) -> PathBuf {
    let mut path = dir.join(format!("Klip_{stamp}.wav"));
    let mut n = 2;
    while path.exists() {
        path = dir.join(format!("Klip_{stamp}_{n}.wav"));
        n += 1;
    }
    path
}

pub fn format_bytes(bytes: u64) -> String {
    match bytes {
        0..1024 => format!("{bytes} B"),
        1024..1_048_576 => format!("{:.0} KB", bytes as f64 / 1024.0),
        _ => format!("{:.1} MB", bytes as f64 / 1_048_576.0),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cleanup_keeps_used_clips() {
        let dir = crate::test_dir("clips");
        let kept = unique_path(&dir, "x");
        fs::write(&kept, b"12").unwrap();
        let orphan = unique_path(&dir, "x");
        assert_ne!(kept, orphan);
        fs::write(&orphan, b"345").unwrap();
        fs::write(dir.join("notes.txt"), b"keep").unwrap();
        assert_eq!(storage_info(&dir), (2, 5));
        let used = kept.to_string_lossy().to_uppercase();
        assert_eq!(delete(unused(&dir, [used.as_str()].into_iter())), (1, 3));
        assert!(kept.exists() && dir.join("notes.txt").exists());
    }
}
