//! Sound packs (`.swpack`): a ZIP with `board.json` and the sound files.
//! The format is the one of the C# version, so packs work in both.

use std::collections::{HashMap, HashSet};
use std::fs::{self, File};
use std::io::{self, BufWriter, Read, Write};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

use crate::is_audio_file;
use crate::model::{Board, MAX_VOLUME, Sound};

pub const PACK_EXTENSION: &str = "swpack";
const MANIFEST: &str = "board.json";
const SOUNDS_PREFIX: &str = "sounds/";
// Limits against ZIP bombs.
const MAX_SOUND_BYTES: u64 = 512 * 1024 * 1024;
const MAX_PACK_BYTES: u64 = 2 * 1024 * 1024 * 1024;
const MAX_MANIFEST_BYTES: u64 = 16 * 1024 * 1024;
const MAX_SOUNDS: usize = 5000;

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
struct Manifest {
    version: u32,
    name: String,
    icon: Option<String>,
    show_on_wheel: bool,
    sounds: Vec<Entry>,
}

impl Default for Manifest {
    fn default() -> Self {
        Self {
            version: 1,
            name: String::new(),
            icon: None,
            show_on_wheel: true,
            sounds: Vec::new(),
        }
    }
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
struct Entry {
    name: String,
    icon: Option<String>,
    entry: String,
    volume: i32,
    trim_start_ms: i32,
    trim_end_ms: i32,
    #[serde(rename = "Loop")]
    looped: bool,
    speed: f32,
    hold_to_play: bool,
    variant_entries: Option<Vec<String>>,
}

impl Default for Entry {
    fn default() -> Self {
        Self {
            name: String::new(),
            icon: None,
            entry: String::new(),
            volume: MAX_VOLUME,
            trim_start_ms: 0,
            trim_end_ms: 0,
            looped: false,
            speed: 1.0,
            hold_to_play: false,
            variant_entries: None,
        }
    }
}

pub struct ExportResult {
    pub exported: usize,
    /// Sounds left out because their file is gone.
    pub missing: usize,
}

pub fn is_pack_file(path: &Path) -> bool {
    path.extension()
        .is_some_and(|e| e.eq_ignore_ascii_case(PACK_EXTENSION))
}

/// Writes the list and its files into `target` (through a temporary file).
pub fn export(board: &Board, target: &Path) -> io::Result<ExportResult> {
    let tmp = target.with_extension("swpack.tmp");
    let result = write_pack(board, &tmp).and_then(|r| fs::rename(&tmp, target).map(|()| r));
    if result.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    result
}

fn write_pack(board: &Board, path: &Path) -> io::Result<ExportResult> {
    let mut files = PackWriter {
        zip: ZipWriter::new(BufWriter::new(File::create(path)?)),
        entries: HashMap::new(),
        used: HashSet::new(),
    };
    let mut manifest = Manifest {
        name: board.name.clone(),
        icon: board.icon.clone(),
        show_on_wheel: board.show_on_wheel,
        ..Default::default()
    };
    let mut missing = 0;
    for sound in &board.sounds {
        let Some(entry) = files.add(&sound.path)? else {
            missing += 1;
            continue;
        };
        let mut variants = Vec::new();
        for v in sound.variants.iter().flatten() {
            variants.extend(files.add(v)?);
        }
        manifest.sounds.push(Entry {
            name: sound.name.clone(),
            icon: sound.icon.clone(),
            entry,
            volume: sound.volume,
            trim_start_ms: sound.trim_start_ms,
            trim_end_ms: sound.trim_end_ms,
            looped: sound.looped,
            speed: sound.speed,
            hold_to_play: sound.hold_to_play,
            variant_entries: (!variants.is_empty()).then_some(variants),
        });
    }
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    files.zip.start_file(MANIFEST, options)?;
    files
        .zip
        .write_all(&serde_json::to_vec_pretty(&manifest)?)?;
    files.zip.finish()?.flush()?;
    Ok(ExportResult {
        exported: manifest.sounds.len(),
        missing,
    })
}

struct PackWriter {
    zip: ZipWriter<BufWriter<File>>,
    entries: HashMap<String, String>,
    used: HashSet<String>,
}

impl PackWriter {
    /// Adds a file once and returns its entry name; `None` when the file is missing.
    fn add(&mut self, source: &str) -> io::Result<Option<String>> {
        let path = Path::new(source);
        if !path.is_file() {
            return Ok(None);
        }
        let key = source.to_lowercase();
        if let Some(entry) = self.entries.get(&key) {
            return Ok(Some(entry.clone()));
        }
        let name = sanitize(&path.file_name().unwrap_or_default().to_string_lossy());
        let entry = unique_name(&name, |n| self.used.insert(n.to_lowercase()));
        let entry = format!("{SOUNDS_PREFIX}{entry}");
        let options = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
        self.zip.start_file(entry.as_str(), options)?;
        io::copy(&mut File::open(path)?, &mut self.zip)?;
        self.entries.insert(key, entry.clone());
        Ok(Some(entry))
    }
}

/// `name`, `name_2`, `name_3`… until `accept` returns true.
fn unique_name(name: &str, mut accept: impl FnMut(&str) -> bool) -> String {
    let path = Path::new(name);
    let stem = path.file_stem().unwrap_or_default().to_string_lossy();
    let ext = path
        .extension()
        .map(|e| format!(".{}", e.to_string_lossy()))
        .unwrap_or_default();
    let mut candidate = name.to_owned();
    let mut n = 2;
    while !accept(&candidate) {
        candidate = format!("{stem}_{n}{ext}");
        n += 1;
    }
    candidate
}

fn sanitize(name: &str) -> String {
    let is_bad = |c: char| c.is_control() || r#"<>:"/\|?*"#.contains(c);
    let clean = name.replace(is_bad, "_");
    let clean = clean.trim().trim_end_matches('.');
    if clean.is_empty() {
        "sound.wav".to_owned()
    } else {
        clean.to_owned()
    }
}

/// Unpacks a pack below `packs_root` and returns it as a new list.
pub fn import(pack: &Path, packs_root: &Path) -> io::Result<Board> {
    import_limited(pack, packs_root, MAX_PACK_BYTES)
}

fn import_limited(pack: &Path, packs_root: &Path, max_bytes: u64) -> io::Result<Board> {
    let mut archive = ZipArchive::new(File::open(pack)?)?;
    let mut text = String::new();
    archive
        .by_name(MANIFEST)?
        .take(MAX_MANIFEST_BYTES)
        .read_to_string(&mut text)?;
    let manifest: Manifest = serde_json::from_str(text.trim_start_matches('\u{feff}'))?;

    let files = |s: &Entry| 1 + s.variant_entries.as_ref().map_or(0, Vec::len);
    if manifest.sounds.iter().map(files).sum::<usize>() > MAX_SOUNDS {
        return Err(io::Error::other("the pack has too many sounds"));
    }

    let mut board = Board {
        name: manifest.name,
        icon: manifest.icon,
        show_on_wheel: manifest.show_on_wheel,
        ..Default::default()
    };
    if board.name.trim().is_empty() {
        board.name = pack
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
    }
    let target = packs_root.join(&board.id);
    fs::create_dir_all(&target)?;
    let mut unpacker = Unpacker {
        archive,
        target: target.clone(),
        done: HashMap::new(),
        remaining: max_bytes,
    };
    match unpacker.sounds(manifest.sounds) {
        Ok(sounds) => board.sounds = sounds,
        Err(e) => {
            let _ = fs::remove_dir_all(&target); // the folder created above
            return Err(e);
        }
    }
    board.normalize();
    Ok(board)
}

struct Unpacker {
    archive: ZipArchive<File>,
    target: PathBuf,
    done: HashMap<String, String>,
    /// How many bytes the pack may still unpack to.
    remaining: u64,
}

impl Unpacker {
    fn sounds(&mut self, entries: Vec<Entry>) -> io::Result<Vec<Sound>> {
        let mut sounds = Vec::new();
        for item in entries {
            let Some(path) = self.extract(&item.entry)? else {
                continue;
            };
            let mut variants = Vec::new();
            for v in item.variant_entries.iter().flatten() {
                variants.extend(self.extract(v)?);
            }
            sounds.push(Sound {
                name: item.name,
                icon: item.icon,
                path,
                volume: item.volume,
                trim_start_ms: item.trim_start_ms,
                trim_end_ms: item.trim_end_ms,
                looped: item.looped,
                speed: if item.speed > 0.0 { item.speed } else { 1.0 },
                hold_to_play: item.hold_to_play,
                variants: Some(variants),
                ..Default::default()
            });
        }
        Ok(sounds)
    }

    /// Only the file name of an entry is used, so a pack can never write outside its folder.
    fn extract(&mut self, entry: &str) -> io::Result<Option<String>> {
        let entry = entry.replace('\\', "/");
        if let Some(path) = self.done.get(&entry) {
            return Ok(Some(path.clone()));
        }
        let name = sanitize(entry.rsplit('/').next().unwrap_or_default());
        if !is_audio_file(Path::new(&name)) {
            return Ok(None);
        }
        let Ok(file) = self.archive.by_name(&entry) else {
            return Ok(None);
        };
        let limit = MAX_SOUND_BYTES.min(self.remaining);
        let name = unique_name(&name, |n| !self.target.join(n).exists());
        let path = self.target.join(name);
        // Counts what is really there; the size in the archive may be wrong.
        let written = io::copy(&mut file.take(limit + 1), &mut File::create(&path)?)?;
        if written > limit {
            return Err(io::Error::other(format!("{} is too large", path.display())));
        }
        self.remaining -= written;
        let path = path.to_string_lossy().into_owned();
        self.done.insert(entry, path.clone());
        Ok(Some(path))
    }
}

/// Audio files below `folder`, sorted by path.
pub fn audio_files_in(folder: &Path) -> Vec<PathBuf> {
    let mut files = Vec::new();
    let mut pending = vec![folder.to_owned()];
    while let Some(dir) = pending.pop() {
        let Ok(entries) = fs::read_dir(&dir) else {
            log::warn!("Folder could not be read: {}", dir.display());
            continue;
        };
        for entry in entries.flatten() {
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            if kind.is_dir() {
                pending.push(entry.path());
            } else if is_audio_file(&entry.path()) {
                files.push(entry.path());
            }
        }
    }
    files.sort_by_key(|p| p.to_string_lossy().to_lowercase());
    files
}

fn lower_file_name(path: &Path) -> Option<String> {
    path.file_name().map(|n| n.to_string_lossy().to_lowercase())
}

/// Finds missing sounds of the list by file name below `folder`: `(sound id, new path)`.
pub fn find_missing(board: &Board, folder: &Path) -> Vec<(String, PathBuf)> {
    let missing: Vec<_> = board
        .sounds
        .iter()
        .filter(|s| !Path::new(&s.path).is_file())
        .collect();
    if missing.is_empty() {
        return Vec::new();
    }
    let mut index = HashMap::new();
    for file in audio_files_in(folder) {
        if let Some(name) = lower_file_name(&file) {
            index.entry(name).or_insert(file);
        }
    }
    let find = |s: &Sound| index.get(&lower_file_name(Path::new(&s.path))?).cloned();
    missing
        .into_iter()
        .filter_map(|s| Some((s.id.clone(), find(s)?)))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_dir;

    fn sound(path: &Path) -> Sound {
        let path = path.to_string_lossy().into_owned();
        Sound {
            name: "Ses".into(),
            path,
            ..Default::default()
        }
    }

    #[test]
    fn export_import_round_trip() {
        let dir = test_dir("pack");
        fs::create_dir_all(dir.join("x")).unwrap();
        fs::write(dir.join("a.wav"), b"first").unwrap();
        fs::write(dir.join("x/a.wav"), b"second").unwrap();
        let mut one = sound(&dir.join("a.wav"));
        one.variants = Some(vec![dir.join("x/a.wav").to_string_lossy().into_owned()]);
        one.speed = 1.5;
        one.looped = true;
        let board = Board {
            name: "Öğle".into(),
            icon: Some("🎬".into()),
            show_on_wheel: false,
            sounds: vec![one, sound(&dir.join("gone.wav"))],
            ..Default::default()
        };
        let pack = dir.join("p.swpack");
        let result = export(&board, &pack).unwrap();
        assert_eq!((result.exported, result.missing), (1, 1));

        let imported = import(&pack, &dir.join("Packs")).unwrap();
        assert_eq!(
            (imported.name.as_str(), imported.show_on_wheel),
            ("Öğle", false)
        );
        let s = &imported.sounds[0];
        assert_eq!((s.speed, s.looped), (1.5, true));
        assert_eq!(fs::read(&s.path).unwrap(), b"first");
        assert_eq!(
            fs::read(&s.variants.as_ref().unwrap()[0]).unwrap(),
            b"second"
        );
    }

    #[test]
    fn hostile_entry_names_stay_inside_the_pack_folder() {
        let dir = test_dir("pack-evil");
        let pack = dir.join("evil.swpack");
        let mut zip = ZipWriter::new(File::create(&pack).unwrap());
        let options = SimpleFileOptions::default();
        for name in ["sounds/../../../evil.wav", "sounds/run.exe"] {
            zip.start_file(name, options).unwrap();
            zip.write_all(b"x").unwrap();
        }
        zip.start_file(MANIFEST, options).unwrap();
        let manifest = r#"{"Name":"E","Sounds":[
            {"Entry":"sounds/../../../evil.wav"},{"Entry":"sounds/run.exe"}]}"#;
        zip.write_all(manifest.as_bytes()).unwrap();
        zip.finish().unwrap();
        let board = import(&pack, &dir.join("Packs")).unwrap();
        assert!(board.sounds.len() <= 1);
        for s in &board.sounds {
            assert!(Path::new(&s.path).starts_with(dir.join("Packs").join(&board.id)));
        }
        assert!(!dir.join("evil.wav").exists());
    }

    #[test]
    fn packs_that_unpack_to_too_much_are_refused() {
        let dir = test_dir("pack-bomb");
        let pack = dir.join("bomb.swpack");
        let mut zip = ZipWriter::new(File::create(&pack).unwrap());
        let options = SimpleFileOptions::default();
        for name in ["sounds/a.wav", "sounds/b.wav"] {
            zip.start_file(name, options).unwrap();
            zip.write_all(&[0; 600]).unwrap();
        }
        zip.start_file(MANIFEST, options).unwrap();
        zip.write_all(br#"{"Sounds":[{"Entry":"sounds/a.wav"},{"Entry":"sounds/b.wav"}]}"#)
            .unwrap();
        zip.finish().unwrap();
        let packs = dir.join("Packs");
        assert!(import_limited(&pack, &packs, 1000).is_err());
        assert_eq!(fs::read_dir(&packs).unwrap().count(), 0, "nothing stays");
        let sounds = import_limited(&pack, &packs, 1200).unwrap().sounds;
        assert_eq!(sounds.len(), 2);
    }

    #[test]
    fn packs_with_too_many_sounds_are_refused() {
        let dir = test_dir("pack-many");
        let pack = dir.join("many.swpack");
        let mut zip = ZipWriter::new(File::create(&pack).unwrap());
        zip.start_file(MANIFEST, SimpleFileOptions::default())
            .unwrap();
        let sounds = vec!["{}"; MAX_SOUNDS + 1].join(",");
        zip.write_all(format!(r#"{{"Sounds":[{sounds}]}}"#).as_bytes())
            .unwrap();
        zip.finish().unwrap();
        assert!(import(&pack, &dir.join("Packs")).is_err());
    }

    #[test]
    fn broken_packs_are_errors() {
        let dir = test_dir("pack-broken");
        fs::write(dir.join("x.swpack"), b"not a zip").unwrap();
        assert!(import(&dir.join("x.swpack"), &dir).is_err());
    }

    #[test]
    fn relinks_missing_files_by_name() {
        let dir = test_dir("relink");
        fs::create_dir_all(dir.join("deep/er")).unwrap();
        fs::write(dir.join("deep/er/Lost.WAV"), b"x").unwrap();
        let sounds = vec![sound(Path::new(r"C:\gone\lost.wav"))];
        let found = find_missing(
            &Board {
                sounds,
                ..Default::default()
            },
            &dir,
        );
        assert_eq!(found.len(), 1);
        assert!(found[0].1.ends_with("Lost.WAV"));
    }
}
