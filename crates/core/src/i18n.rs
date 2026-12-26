//! Interface texts. Every text lives in `locales/en.json` and `locales/tr.json`.

use std::collections::HashMap;
use std::fmt::Display;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};

static TURKISH: AtomicBool = AtomicBool::new(false);

type Table = HashMap<String, String>;

fn tables() -> &'static [Table; 2] {
    static TABLES: OnceLock<[Table; 2]> = OnceLock::new();
    TABLES.get_or_init(|| {
        [
            include_str!("../../../locales/en.json"),
            include_str!("../../../locales/tr.json"),
        ]
        .map(|json| serde_json::from_str(json).unwrap_or_default())
    })
}

/// Selects the interface language.
pub fn set_turkish(turkish: bool) {
    TURKISH.store(turkish, Ordering::Relaxed);
}

pub fn is_turkish() -> bool {
    TURKISH.load(Ordering::Relaxed)
}

/// The text for `key` in the current language; falls back to English, then to the key.
pub fn t(key: &'static str) -> &'static str {
    let [en, tr] = tables();
    let table = if is_turkish() { tr } else { en };
    table
        .get(key)
        .or_else(|| en.get(key))
        .map_or(key, String::as_str)
}

/// Like [`t`], replacing `{name}` placeholders.
pub fn tf(key: &'static str, args: &[(&str, &dyn Display)]) -> String {
    let mut text = t(key).to_owned();
    for (name, value) in args {
        text = text.replace(&format!("{{{name}}}"), &value.to_string());
    }
    text
}

/// Uppercases one character; `i` becomes `İ` in the Turkish interface.
pub fn upper(c: char) -> String {
    if c == 'i' && is_turkish() {
        "İ".to_owned()
    } else {
        c.to_uppercase().collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    fn placeholders(text: &str) -> Vec<&str> {
        let mut found: Vec<_> = text
            .split('{')
            .skip(1)
            .filter_map(|x| x.split_once('}').map(|p| p.0))
            .collect();
        found.sort_unstable();
        found
    }

    #[test]
    fn both_languages_have_the_same_keys_and_placeholders() {
        let [en, tr] = tables();
        assert!(en.len() > 150);
        for (key, text) in en {
            let other = tr
                .get(key)
                .unwrap_or_else(|| panic!("tr.json misses {key}"));
            assert_eq!(
                placeholders(text),
                placeholders(other),
                "placeholders differ: {key}"
            );
        }
        assert_eq!(en.len(), tr.len());
    }

    fn rust_sources(dir: &Path, out: &mut Vec<String>) {
        for entry in std::fs::read_dir(dir).unwrap().flatten() {
            let path = entry.path();
            if path.is_dir() {
                rust_sources(&path, out);
            } else if path.extension().is_some_and(|e| e == "rs") {
                out.push(std::fs::read_to_string(path).unwrap());
            }
        }
    }

    /// Every literal key passed to `t` / `tf` anywhere in the workspace must exist.
    #[test]
    fn every_used_key_exists() {
        let crates = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
        let mut sources = Vec::new();
        rust_sources(crates, &mut sources);
        let en = &tables()[0];
        let mut missing = Vec::new();
        for source in &sources {
            // Join lines, so a key on the line after "tf(" is found too.
            let source: String = source.split('\n').map(str::trim).collect();
            for marker in [concat!("t(", "\""), concat!("tf(", "\"")] {
                for (at, _) in source.match_indices(marker) {
                    let before = source[..at].chars().next_back().unwrap_or(' ');
                    if before.is_alphanumeric() || before == '_' || before == '.' {
                        continue;
                    }
                    let key = source[at + marker.len()..].split('"').next().unwrap_or("");
                    let is_key = key
                        .chars()
                        .all(|c| c.is_ascii_lowercase() || c == '_' || c.is_ascii_digit());
                    if is_key && !key.is_empty() && !en.contains_key(key) {
                        missing.push(key.to_owned());
                    }
                }
            }
        }
        missing.sort();
        missing.dedup();
        assert!(missing.is_empty(), "missing texts: {missing:?}");
    }
}
