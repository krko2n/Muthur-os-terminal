//! Where content packs and commands are.

use crate::ai::content_pack_roots;
use crate::{env, text};
use nix::unistd::{access, AccessFlags};
use std::collections::HashSet;
use std::io;
use std::path::{Path, PathBuf};

/// Existing folders that may hold content packs, each once, in priority order.
pub fn pack_roots() -> Vec<PathBuf> {
    let home = env::home_dir().to_string_lossy().into_owned();
    let mut seen = HashSet::new();
    content_pack_roots(|name| match name {
        "HOME" => Some(home.clone()),
        _ => env::non_empty(name),
    })
    .into_iter()
    .filter(|dir| dir.is_dir() && seen.insert(absolute(dir)))
    .collect()
}

/// Every pack folder (one with a manifest.json) under the given roots.
pub fn pack_dirs(roots: &[PathBuf]) -> io::Result<Vec<PathBuf>> {
    let mut packs = Vec::new();
    for root in roots {
        packs.extend(
            sorted_entries(root)?
                .into_iter()
                .filter(|(path, is_dir)| *is_dir && path.join("manifest.json").exists())
                .map(|(path, _)| path),
        );
    }
    Ok(packs)
}

/// What is in a folder, sorted by name, with whether each entry is a folder.
/// A link counts as a file, so a link to a parent folder cannot cause a loop.
pub fn sorted_entries(dir: &Path) -> io::Result<Vec<(PathBuf, bool)>> {
    let named = |e: io::Error| io::Error::new(e.kind(), format!("{}: {e}", dir.display()));
    let mut entries = std::fs::read_dir(dir)
        .map_err(named)?
        .map(|entry| {
            let entry = entry?;
            Ok((
                text::join(dir, entry.file_name()),
                entry.file_type()?.is_dir(),
            ))
        })
        .collect::<io::Result<Vec<_>>>()
        .map_err(named)?;
    entries.sort();
    Ok(entries)
}

pub fn absolute(path: &Path) -> PathBuf {
    let current = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("/"));
    text::join(&current, path)
}

pub fn is_executable(path: &Path) -> bool {
    access(path, AccessFlags::X_OK).is_ok()
}

/// First executable named `command` on the PATH. Nothing is started.
pub fn find_on_path(command: &str) -> Option<PathBuf> {
    find_in(&std::env::var("PATH").unwrap_or_default(), command)
}

fn find_in(path: &str, command: &str) -> Option<PathBuf> {
    path.split(':')
        .filter(|dir| !dir.is_empty())
        .map(|dir| text::join(Path::new(dir), command))
        .find(|file| file.is_file() && is_executable(file))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_executable_files_are_commands() {
        assert_eq!(find_in("::/bin/", "sh"), Some(PathBuf::from("/bin/sh")));
        assert_eq!(find_in("/etc", "passwd"), None, "not executable");
        assert_eq!(find_in("/", "bin"), None, "a folder");
        assert_eq!(find_in("", "sh"), None);
    }

    #[test]
    fn shipped_packs_are_found_in_order() {
        let packs = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../packs");
        let found = pack_dirs(&[packs]).unwrap();
        let names: Vec<_> = found.iter().filter_map(|dir| dir.file_name()).collect();
        assert_eq!(names, ["muthur-manual", "survival-pack"]);
        assert!(pack_dirs(&[PathBuf::from("/nonexistent")]).is_err());
    }
}
