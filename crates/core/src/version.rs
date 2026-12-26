//! Version comparison for the update check.

pub const CURRENT: &str = env!("CARGO_PKG_VERSION");

fn parse(raw: &str) -> [u32; 4] {
    let core = raw.trim().trim_start_matches(['v', 'V']);
    let core = core.split(['-', '+']).next().unwrap_or("");
    let mut out = [0; 4];
    for (slot, part) in out.iter_mut().zip(core.split('.')) {
        *slot = part.parse().unwrap_or(0);
    }
    out
}

/// True when `latest` is a newer version than `current`.
pub fn is_newer(current: &str, latest: &str) -> bool {
    parse(latest) > parse(current)
}

#[cfg(test)]
mod tests {
    use super::is_newer;

    #[test]
    fn compares_numerically() {
        assert!(is_newer("1.9.0", "v1.10.0"));
        assert!(is_newer("2.0.0", "2.0.1"));
        assert!(!is_newer("2.0.0", "v2.0.0"));
        assert!(!is_newer("2.0.0", "v1.0.0"));
        assert!(!is_newer("2.0.0", "v2.0.0-beta.1"));
        assert!(!is_newer("2.0.0", "garbage"));
    }
}
