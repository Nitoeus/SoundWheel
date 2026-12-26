//! Copies added sounds into the data folder, so they survive when the original
//! (for example in Downloads) is deleted.

use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Path, PathBuf, absolute};

use crate::model::AppSettings;

pub const SOUNDS_FOLDER: &str = "Sounds";

/// Copies `source` into the data folder and returns the stored path.
/// Falls back to the original path when copying fails.
pub fn import(source: &Path, data_dir: &Path) -> PathBuf {
    let full = absolute(source).unwrap_or_else(|_| source.to_owned());
    if is_inside(&full, data_dir) {
        return full;
    }
    copy_unique(&full, &data_dir.join(SOUNDS_FOLDER)).unwrap_or_else(|e| {
        log::warn!("Sound could not be copied, keeping {}: {e}", full.display());
        full
    })
}

fn is_inside(path: &Path, dir: &Path) -> bool {
    let dir = absolute(dir).unwrap_or_else(|_| dir.to_owned());
    let lower = |p: &Path| PathBuf::from(p.to_string_lossy().to_lowercase());
    lower(path).starts_with(lower(&dir))
}

fn copy_unique(source: &Path, folder: &Path) -> io::Result<PathBuf> {
    fs::create_dir_all(folder)?;
    let stem = source
        .file_stem()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned();
    let ext = source
        .extension()
        .map(|e| format!(".{}", e.to_string_lossy()))
        .unwrap_or_default();
    let mut target = folder.join(format!("{stem}{ext}"));
    let mut n = 2;
    while target.exists() {
        if same_content(source, &target)? {
            return Ok(target);
        }
        target = folder.join(format!("{stem} ({n}){ext}"));
        n += 1;
    }
    fs::copy(source, &target)?;
    Ok(target)
}

fn same_content(a: &Path, b: &Path) -> io::Result<bool> {
    if fs::metadata(a)?.len() != fs::metadata(b)?.len() {
        return Ok(false);
    }
    let (mut a, mut b) = (File::open(a)?, File::open(b)?);
    let (mut buf_a, mut buf_b) = (Vec::new(), Vec::new());
    loop {
        buf_a.clear();
        buf_b.clear();
        let read = a.by_ref().take(65536).read_to_end(&mut buf_a)?;
        b.by_ref().take(65536).read_to_end(&mut buf_b)?;
        if buf_a != buf_b {
            return Ok(false);
        }
        if read == 0 {
            return Ok(true);
        }
    }
}

/// Imports every sound file (variants too) that is still outside the data folder.
pub fn import_all(settings: &mut AppSettings, data_dir: &Path) -> usize {
    let mut done: HashMap<String, String> = HashMap::new();
    let mut changed = 0;
    for sound in settings.boards.iter_mut().flat_map(|b| &mut b.sounds) {
        for path in std::iter::once(&mut sound.path).chain(sound.variants.iter_mut().flatten()) {
            if !Path::new(path.as_str()).is_file() {
                continue;
            }
            let stored = done.entry(path.to_lowercase()).or_insert_with(|| {
                import(Path::new(path.as_str()), data_dir)
                    .to_string_lossy()
                    .into_owned()
            });
            if stored.to_lowercase() != path.to_lowercase() {
                path.clone_from(stored);
                changed += 1;
            }
        }
    }
    changed
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Board, Sound};
    use crate::test_dir;

    #[test]
    fn copies_once_and_keeps_different_files_apart() {
        let dir = test_dir("importer");
        let (outside, data) = (dir.join("in"), dir.join("data"));
        fs::create_dir_all(outside.join("sub")).unwrap();
        fs::write(outside.join("a.wav"), b"one").unwrap();
        fs::write(outside.join("sub/a.wav"), b"two").unwrap();
        let first = import(&outside.join("a.wav"), &data);
        assert_eq!(import(&outside.join("a.wav"), &data), first);
        assert_eq!(import(&first, &data), first);
        let second = import(&outside.join("sub/a.wav"), &data);
        assert!(second.ends_with("a (2).wav"));
    }

    #[test]
    fn imports_a_whole_library() {
        let dir = test_dir("importer-all");
        fs::write(dir.join("b.wav"), b"x").unwrap();
        let sound = |name| Sound {
            path: dir.join(name).to_string_lossy().into_owned(),
            ..Default::default()
        };
        let sounds = vec![sound("b.wav"), sound("missing.wav")];
        let boards = vec![Board {
            sounds,
            ..Default::default()
        }];
        let mut settings = AppSettings {
            boards,
            ..Default::default()
        };
        assert_eq!(import_all(&mut settings, &dir.join("data")), 1);
        assert_eq!(import_all(&mut settings, &dir.join("data")), 0);
    }
}
