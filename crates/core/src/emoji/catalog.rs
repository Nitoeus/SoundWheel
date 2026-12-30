use std::sync::OnceLock;

use super::guesser;
use crate::i18n::t;
use crate::text::fold;

#[derive(Clone, Debug)]
pub struct EmojiGroup {
    pub name: &'static str,
    pub emojis: Vec<&'static str>,
}

/// Translated name and search tags of a group id from `emoji_catalog.json`.
fn describe(id: &str) -> (&'static str, &'static [&'static str]) {
    match id {
        "frequent" => (
            t("emoji_frequent"),
            &["sik", "populer", "frequent", "popular"],
        ),
        "faces" => (
            t("emoji_faces"),
            &["yuz", "surat", "ifade", "face", "smile"],
        ),
        "people" => (
            t("emoji_people"),
            &["el", "insan", "hand", "people", "person"],
        ),
        "animals" => (t("emoji_animals"), &["hayvan", "doga", "animal", "nature"]),
        "food" => (
            t("emoji_food"),
            &["yiyecek", "yemek", "icecek", "food", "drink"],
        ),
        "activity" => (
            t("emoji_activity"),
            &["aktivite", "oyun", "spor", "game", "sport"],
        ),
        "music" => (
            t("emoji_music"),
            &["muzik", "ses", "music", "sound", "audio"],
        ),
        "objects" => (
            t("emoji_objects"),
            &["esya", "alet", "object", "tool", "item"],
        ),
        "travel" => (
            t("emoji_travel"),
            &["ulasim", "arac", "yer", "transport", "travel", "place"],
        ),
        _ => (
            t("emoji_symbols"),
            &[
                "sembol", "isaret", "kalp", "renk", "symbol", "sign", "color",
            ],
        ),
    }
}

/// `(group id, space separated emojis)`
type RawGroup = (String, String);

fn data() -> &'static [RawGroup] {
    static DATA: OnceLock<Vec<RawGroup>> = OnceLock::new();
    DATA.get_or_init(|| {
        serde_json::from_str(include_str!("../../../../assets/emoji_catalog.json"))
            .unwrap_or_default()
    })
}

fn group((id, emojis): &'static RawGroup) -> EmojiGroup {
    EmojiGroup {
        name: describe(id).0,
        emojis: emojis.split_whitespace().collect(),
    }
}

/// All groups of the picker.
pub fn groups() -> Vec<EmojiGroup> {
    data().iter().map(group).collect()
}

/// Direct keyword hits first, then whole groups whose name or tags match.
pub fn search(query: &str) -> Vec<EmojiGroup> {
    let q = fold(query.trim());
    if q.is_empty() {
        return groups();
    }
    let mut results = Vec::new();
    let direct = guesser::search(&q);
    if !direct.is_empty() {
        results.push(EmojiGroup {
            name: t("emoji_results"),
            emojis: direct,
        });
    }
    if q.chars().count() >= 2 {
        let matches = |g: &&'static RawGroup| {
            let (name, tags) = describe(&g.0);
            fold(name).contains(&q) || tags.iter().any(|x| x.contains(&q))
        };
        results.extend(data().iter().filter(matches).map(group));
    }
    results
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog_is_complete_and_searchable() {
        let all = groups();
        assert_eq!(all.len(), 10);
        assert!(all.iter().all(|g| g.emojis.len() >= 20));
        assert!(search("hayvan").iter().any(|g| g.emojis.contains(&"🦊")));
        assert!(search("qwxqwx").is_empty());
    }
}
