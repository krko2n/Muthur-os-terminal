//! Text handling that gives the same result as the interface's TypeScript, so
//! both show the same thing for the same input.

use std::cmp::Ordering;
use std::path::{Component, Path, PathBuf};

/// Whitespace as `\s` and `trim()` see it in the interface, as a regex class.
pub const SPACE: &str =
    r"[\t-\r \x{A0}\x{1680}\x{2000}-\x{200A}\x{2028}\x{2029}\x{202F}\x{205F}\x{3000}\x{FEFF}]";

pub fn is_space(c: char) -> bool {
    c == '\u{FEFF}' || (c != '\u{85}' && c.is_whitespace())
}

pub fn trim(text: &str) -> &str {
    text.trim_matches(is_space)
}

/// Pads to `width` columns. Longer text is left as it is.
pub fn pad_end(text: &str, width: usize) -> String {
    let missing = width.saturating_sub(text.encode_utf16().count());
    format!("{text}{}", " ".repeat(missing))
}

/// `base/child` without `.`, `..` and doubled slashes. Links are not followed.
pub fn join(base: &Path, child: impl AsRef<Path>) -> PathBuf {
    normalize(&base.join(child))
}

pub fn normalize(path: &Path) -> PathBuf {
    let mut clean = PathBuf::new();
    for part in path.components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir => match clean.components().next_back() {
                Some(Component::Normal(_)) => {
                    clean.pop();
                }
                Some(Component::RootDir) => {}
                _ => clean.push(".."),
            },
            other => clean.push(other),
        }
    }
    if clean.as_os_str().is_empty() {
        clean.push(".");
    }
    clean
}

/// Order for titles in a list: punctuation, digits, then letters regardless of
/// case, with the small letter first when nothing else differs.
pub fn compare_titles(a: &str, b: &str) -> Ordering {
    const PUNCTUATION: &str = " _-,;:!?.'\"()[]{}@*/\\&#%`^+<=>|~$";
    let rank = |c: char| match PUNCTUATION.find(c) {
        Some(place) => (0, place as u32),
        None => (1, c as u32),
    };
    let key = |text: &str| -> Vec<_> { text.to_lowercase().chars().map(rank).collect() };
    let small_first = |text: &str| -> Vec<bool> { text.chars().map(char::is_uppercase).collect() };
    key(a)
        .cmp(&key(b))
        .then_with(|| small_first(a).cmp(&small_first(b)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_are_joined_without_detours() {
        for (base, child, expected) in [
            (
                "/usr/bin/../share/muthur/packs",
                "a",
                "/usr/share/muthur/packs/a",
            ),
            ("packs/", "a", "packs/a"),
            ("./packs//", "./a", "packs/a"),
            ("../packs", "a", "../packs/a"),
            ("/..", "a", "/a"),
            (".", ".", "."),
        ] {
            assert_eq!(join(Path::new(base), child), Path::new(expected), "{base}");
        }
    }

    #[test]
    fn titles_are_sorted_like_in_a_book() {
        let mut titles = [
            "b", "Zebra", "apple", "10 tips", "Apple", "(note)", "a b", "ab",
        ];
        titles.sort_by(|a, b| compare_titles(a, b));
        assert_eq!(
            titles,
            ["(note)", "10 tips", "a b", "ab", "apple", "Apple", "b", "Zebra"]
        );
    }
}
