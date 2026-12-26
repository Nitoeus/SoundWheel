use std::sync::OnceLock;

/// `(emoji, keywords)`. A keyword with a space is a phrase; a single word of four or more
/// letters also matches longer words that start with it ("kediler", "laughing").
type Rule = (String, Vec<String>);

fn rules() -> &'static [Rule] {
    static RULES: OnceLock<Vec<Rule>> = OnceLock::new();
    RULES.get_or_init(|| {
        serde_json::from_str(include_str!("../../../../assets/emoji_rules.json"))
            .unwrap_or_default()
    })
}

/// An emoji that fits the words of a sound name or file name.
pub fn guess(name: &str) -> Option<&'static str> {
    let is_audio_ext = |e: &str| {
        crate::AUDIO_EXTENSIONS
            .iter()
            .any(|x| x.eq_ignore_ascii_case(e))
    };
    let stem = match name.rsplit_once('.') {
        Some((stem, ext)) if is_audio_ext(ext) => stem,
        _ => name,
    };
    let words = tokenize(stem.rsplit(['\\', '/']).next().unwrap_or(stem));
    if words.is_empty() {
        return None;
    }
    let joined = format!(" {} ", words.join(" "));
    let matches = |keyword: &String| {
        if keyword.contains(' ') {
            return joined.contains(&format!(" {keyword} "));
        }
        words
            .iter()
            .any(|w| w == keyword || (keyword.len() >= 4 && w.starts_with(keyword.as_str())))
    };
    rules()
        .iter()
        .find(|(_, keywords)| keywords.iter().any(matches))
        .map(|(e, _)| e.as_str())
}

/// Emojis whose keywords match the query; keywords starting with it come first.
pub(super) fn search(query: &str) -> Vec<&'static str> {
    let q = fold(query.trim());
    if q.is_empty() {
        return Vec::new();
    }
    let starts_with = |k: &String| k.starts_with(&q) || (k.len() >= 3 && q.starts_with(k.as_str()));
    let mut starts = Vec::new();
    let mut contains = Vec::new();
    for (emoji, keywords) in rules() {
        if keywords.iter().any(starts_with) {
            starts.push(emoji.as_str());
        } else if keywords.iter().any(|k| k.contains(&q)) {
            contains.push(emoji.as_str());
        }
    }
    starts.append(&mut contains);
    starts
}

/// Splits at separators, `camelCase` borders and between letters and digits.
fn tokenize(text: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut current = String::new();
    let mut prev = '\0';
    for c in text.chars() {
        let boundary = !c.is_alphanumeric()
            || (c.is_uppercase() && prev.is_lowercase())
            || (c.is_numeric() != prev.is_numeric() && prev.is_alphanumeric());
        if boundary && !current.is_empty() {
            words.push(fold(&std::mem::take(&mut current)));
        }
        if c.is_alphanumeric() {
            current.push(c);
        }
        prev = c;
    }
    if !current.is_empty() {
        words.push(fold(&current));
    }
    // "cs2" was split into "cs" and "2": keep the joined form as a word too.
    let is_number = |w: &String| w.chars().all(char::is_numeric);
    let joined: Vec<_> = words
        .windows(2)
        .filter(|w| is_number(&w[1]))
        .map(|w| w.concat())
        .collect();
    words.extend(joined);
    words
}

/// Lowercases and replaces Turkish letters with their ASCII look-alikes.
pub(super) fn fold(text: &str) -> String {
    let lower = text.replace(['I', 'İ'], "i").to_lowercase();
    lower
        .chars()
        .map(|c| match c {
            'ı' | 'î' => 'i',
            'ş' => 's',
            'ğ' => 'g',
            'ü' | 'û' => 'u',
            'ö' => 'o',
            'ç' => 'c',
            'â' => 'a',
            _ => c,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn guesses_from_file_names() {
        assert_eq!(guess("sad_violin.mp3"), Some("🎻"));
        assert_eq!(guess("VineBoom.wav"), Some("🗿"));
        assert_eq!(guess(r"C:\Sesler\kediler miyavlıyor.ogg"), Some("🐱"));
        assert_eq!(guess("ÇIĞLIK"), Some("😱"));
        assert_eq!(guess("cs2 round start"), Some("🔫"));
        assert_eq!(guess("dLYAyUk"), None);
        assert_eq!(guess(""), None);
    }

    #[test]
    fn short_keywords_match_whole_words_only() {
        assert_ne!(guess("nobody"), Some("🙅"));
    }

    #[test]
    fn search_finds_by_prefix() {
        assert!(search("kedi").contains(&"🐱"));
        assert!(search("FIRE").contains(&"🔥"));
        assert!(search(" ").is_empty());
    }
}
