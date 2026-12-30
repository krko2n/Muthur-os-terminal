//! The offline archive: notes in the .jsonl files of the installed packs.

use crate::paths::sorted_entries;
use crate::text::{compare_titles, is_space, trim};
use serde_json::Value;
use std::io;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq)]
pub struct WikiEntry {
    pub title: String,
    pub category: String,
    pub source: String,
    pub text: String,
    pub pack: String,
}

#[derive(Debug)]
pub struct WikiHit<'a> {
    pub entry: &'a WikiEntry,
    pub score: usize,
    pub snippet: String,
}

fn jsonl_files(dir: &Path, files: &mut Vec<PathBuf>) -> io::Result<()> {
    for (path, is_dir) in sorted_entries(dir)? {
        if is_dir {
            jsonl_files(&path, files)?;
        } else if path.to_string_lossy().ends_with(".jsonl") {
            files.push(path);
        }
    }
    Ok(())
}

/// Every note of the given pack folders.
pub fn load_entries(pack_dirs: &[PathBuf]) -> io::Result<Vec<WikiEntry>> {
    let mut entries = Vec::new();
    for dir in pack_dirs {
        let pack = dir
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();
        let mut files = Vec::new();
        jsonl_files(dir, &mut files)?;
        for file in files {
            let bytes = std::fs::read(&file)
                .map_err(|e| io::Error::new(e.kind(), format!("{}: {e}", file.display())))?;
            // A broken line never hides the rest of the archive.
            entries.extend(
                String::from_utf8_lossy(&bytes)
                    .lines()
                    .filter_map(|line| parse_entry(trim(line), &pack)),
            );
        }
    }
    Ok(entries)
}

fn parse_entry(line: &str, pack: &str) -> Option<WikiEntry> {
    let row: Value = serde_json::from_str(line).ok()?;
    let field = |name: &str| row.get(name).and_then(Value::as_str).map(str::to_string);
    Some(WikiEntry {
        title: field("title")?,
        text: field("text")?,
        category: field("category").unwrap_or_else(|| "general".to_string()),
        source: field("source").unwrap_or_else(|| pack.to_string()),
        pack: pack.to_string(),
    })
}

/// About 60 characters on both sides of the first place `term` is found.
fn snippet_around(text: &str, term: &str) -> String {
    const RADIUS: usize = 60;
    let units: Vec<u16> = text.encode_utf16().collect();
    let cut = |start: usize, end: usize| {
        String::from_utf16_lossy(&units[start.min(units.len())..end.min(units.len())])
    };
    let lower = text.to_lowercase();
    let Some(at) = lower.find(term) else {
        if units.len() <= RADIUS * 2 {
            return text.to_string();
        }
        let start = cut(0, RADIUS * 2);
        return format!("{}...", start.trim_end_matches(is_space));
    };
    let at = lower[..at].encode_utf16().count();
    let start = at.saturating_sub(RADIUS);
    let end = at + term.encode_utf16().count() + RADIUS;
    format!(
        "{}{}{}",
        if start > 0 { "..." } else { "" },
        trim(&cut(start, end)),
        if end < units.len() { "..." } else { "" }
    )
}

/// Every word of the query must appear somewhere in the entry, in any case. A
/// match in the title counts most, then the category, then the text.
pub fn search<'a>(entries: &'a [WikiEntry], query: &str, limit: usize) -> Vec<WikiHit<'a>> {
    let query = query.to_lowercase();
    let words: Vec<&str> = query.split(is_space).filter(|w| !w.is_empty()).collect();
    let Some(first) = words.first() else {
        return Vec::new();
    };

    let mut hits = Vec::new();
    for entry in entries {
        let fields = [
            (entry.title.to_lowercase(), 10),
            (entry.category.to_lowercase(), 4),
            (entry.text.to_lowercase(), 1),
        ];
        let score_of = |word: &str| -> usize {
            let found = fields.iter().filter(|(field, _)| field.contains(word));
            found.map(|(_, weight)| weight).sum()
        };
        let scores: Vec<usize> = words.iter().map(|word| score_of(word)).collect();
        if !scores.contains(&0) {
            hits.push(WikiHit {
                entry,
                score: scores.iter().sum(),
                snippet: snippet_around(&entry.text, first),
            });
        }
    }
    hits.sort_by(|a, b| {
        b.score
            .cmp(&a.score)
            .then_with(|| compare_titles(&a.entry.title, &b.entry.title))
    });
    hits.truncate(limit);
    hits
}

/// The entry with exactly this title, or else the best match.
pub fn find<'a>(entries: &'a [WikiEntry], title: &str) -> Option<&'a WikiEntry> {
    let wanted = trim(title).to_lowercase();
    entries
        .iter()
        .find(|entry| entry.title.to_lowercase() == wanted)
        .or_else(|| search(entries, title, 1).first().map(|hit| hit.entry))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(title: &str, category: &str, text: &str) -> WikiEntry {
        let row = serde_json::json!({ "title": title, "category": category, "text": text });
        parse_entry(&row.to_string(), "test").unwrap()
    }

    fn archive() -> Vec<WikiEntry> {
        vec![
            entry("Water purification", "water", "Boil water for one minute."),
            entry(
                "Radio basics",
                "radio",
                "Listen first. Water damages radios.",
            ),
            entry("Shelter", "shelter", "Stay dry."),
        ]
    }

    #[test]
    fn titles_rank_above_text_and_every_word_must_match() {
        let archive = archive();
        let titles = |query: &str| -> Vec<String> {
            let hits = search(&archive, query, 10);
            hits.iter().map(|hit| hit.entry.title.clone()).collect()
        };
        assert_eq!(titles("WATER"), ["Water purification", "Radio basics"]);
        assert_eq!(titles("water radio"), ["Radio basics"]);
        assert!(titles("nothing-here").is_empty());
        assert!(titles("   ").is_empty());
    }

    #[test]
    fn open_prefers_the_exact_title() {
        let archive = archive();
        assert_eq!(find(&archive, " shelter ").unwrap().title, "Shelter");
        assert_eq!(find(&archive, "purif").unwrap().title, "Water purification");
        assert_eq!(find(&archive, "xyz"), None);
    }

    #[test]
    fn broken_notes_are_skipped() {
        for line in [
            "",
            "not json",
            "null",
            "[]",
            r#"{"title":"x"}"#,
            r#"{"title":1,"text":"x"}"#,
        ] {
            assert_eq!(parse_entry(line, "p"), None, "{line}");
        }
        assert_eq!(
            parse_entry(r#"{"title":"x","text":"y"}"#, "p")
                .unwrap()
                .source,
            "p"
        );
    }

    // İ becomes longer in lower case, and cutting may hit half an emoji.
    #[test]
    fn unusual_letters_do_not_break_snippets() {
        for text in [
            "İ".repeat(80) + "end",
            "🚀".repeat(80) + "end",
            "x 🚀".repeat(40),
        ] {
            snippet_around(&text, "end");
            snippet_around(&text, "missing");
        }
    }
}
