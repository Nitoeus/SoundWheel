//! Comparing texts the way people read them.

/// Lowercases and replaces Turkish letters with their ASCII look-alikes, so that "istanbul"
/// finds "İstanbul".
pub fn fold(text: &str) -> String {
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
    use super::fold;

    #[test]
    fn turkish_letters_match_in_any_case() {
        assert_eq!(fold("İSTANBUL"), fold("istanbul"));
        assert_eq!(fold("IŞIK"), fold("ışık"));
        assert_eq!(fold("Gök Gürültüsü"), "gok gurultusu");
    }
}
