//! Reads GitHub's description of a release and its list of checksums.

use std::io;

use serde_json::Value;

const CHECKSUMS: &str = "SHA256SUMS.txt";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Asset {
    pub name: String,
    pub url: String,
    pub size: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Release {
    /// Without the `v` of the tag, e.g. `1.1.0`.
    pub version: String,
    pub page: String,
    pub assets: Vec<Asset>,
}

impl Release {
    pub(super) fn installer(&self) -> Option<&Asset> {
        self.asset(&format!("SoundWheel-{}-Setup.exe", self.version))
    }

    pub(super) fn checksums(&self) -> Option<&Asset> {
        self.asset(CHECKSUMS)
    }

    fn asset(&self, name: &str) -> Option<&Asset> {
        self.assets.iter().find(|a| a.name == name)
    }
}

pub(super) fn parse(json: &[u8]) -> io::Result<Release> {
    let root: Value = serde_json::from_slice(json)?;
    let text = |v: &Value, key: &str| v[key].as_str().unwrap_or_default().to_owned();
    let tag = text(&root, "tag_name");
    let version = tag.strip_prefix('v').unwrap_or(&tag).to_owned();
    if version.is_empty() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "release without version",
        ));
    }
    let assets = root["assets"].as_array().map(Vec::as_slice);
    let assets = assets
        .unwrap_or_default()
        .iter()
        .filter_map(|a| {
            Some(Asset {
                name: text(a, "name"),
                url: text(a, "browser_download_url"),
                size: usize::try_from(a["size"].as_u64()?).ok()?,
            })
        })
        .collect();
    Ok(Release {
        version,
        page: text(&root, "html_url"),
        assets,
    })
}

/// The SHA-256 of `file` in a list with lines like `<64 hex digits>  <file>`.
pub(super) fn checksum_of(list: &str, file: &str) -> Option<[u8; 32]> {
    list.lines()
        .filter_map(|line| line.trim().split_once("  "))
        .find_map(|(sum, name)| (name == file).then_some(sum))
        .and_then(parse_hex)
}

fn parse_hex(hex: &str) -> Option<[u8; 32]> {
    if hex.len() != 64 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let mut out = [0; 32];
    for (byte, i) in out.iter_mut().zip((0..64).step_by(2)) {
        *byte = u8::from_str_radix(&hex[i..i + 2], 16).ok()?;
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_a_release_and_picks_the_files() {
        let json = r#"{"tag_name":"v1.1.0","html_url":"https://github.com/x","assets":[
            {"name":"SHA256SUMS.txt","browser_download_url":"u0","size":9},
            {"name":"SoundWheel-1.0.0-Setup.exe","browser_download_url":"old","size":5},
            {"name":"SoundWheel-1.1.0-Setup.exe","browser_download_url":"u1","size":5},
            {"name":"SoundWheel-1.1.0-Portable.zip","browser_download_url":"u2","size":7}]}"#;
        let release = parse(json.as_bytes()).unwrap();
        assert_eq!(
            (release.version.as_str(), release.assets.len()),
            ("1.1.0", 4)
        );
        assert_eq!(release.installer().unwrap().url, "u1");
        assert_eq!(release.checksums().unwrap().url, "u0");
    }

    #[test]
    fn rejects_bad_answers() {
        assert!(parse(b"{}").is_err());
        assert!(parse(b"<html>").is_err());
        let empty = parse(br#"{"tag_name":"v3"}"#).unwrap();
        assert!(empty.installer().is_none() && empty.checksums().is_none());
    }

    #[test]
    fn finds_the_checksum_of_the_exact_file() {
        let good = "ab".repeat(32);
        let not_hex = "é".repeat(32);
        let list = format!("{good}  a.exe\r\n{not_hex}  b.exe\r\nshort  c.exe\r\n");
        assert_eq!(checksum_of(&list, "a.exe"), Some([0xAB; 32]));
        assert_eq!(checksum_of(&list, "b.exe"), None);
        assert_eq!(checksum_of(&list, "c.exe"), None);
        assert_eq!(checksum_of(&list, "a"), None);
    }
}
