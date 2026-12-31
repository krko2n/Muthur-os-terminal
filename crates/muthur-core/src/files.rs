//! File explorer backend, limited to the home, app and offline-pack folders.

use crate::env::env_flag;
use crate::offline_pack::offline_pack_dir;
use serde::Serialize;
use std::path::{Path, PathBuf};

fn allowed_filesystem_roots() -> Vec<PathBuf> {
    let mut roots = Vec::new();

    if let Ok(home) = std::env::var("HOME").or_else(|_| std::env::var("USERPROFILE")) {
        roots.push(PathBuf::from(home));
    }

    // A login manager starts the app in "/", which would allow everything.
    if let Some(current) = crate::appimage::launch_dir() {
        if current != Path::new("/") {
            roots.push(current);
        }
    }

    roots.push(offline_pack_dir());
    roots.push(PathBuf::from("/usr/share/muthur"));

    roots
        .into_iter()
        .filter_map(|root| root.canonicalize().ok())
        .collect()
}

fn validate_user_filesystem_path(raw_path: &str, require_dir: bool) -> Result<PathBuf, String> {
    let path = PathBuf::from(raw_path);
    let canonical = path
        .canonicalize()
        .map_err(|e| format!("Cannot access '{}': {}", raw_path, e))?;

    if require_dir && !canonical.is_dir() {
        return Err(format!("Not a directory: {}", canonical.to_string_lossy()));
    }

    if !env_flag("MUTHUR_ALLOW_FULL_FS") {
        let allowed = allowed_filesystem_roots();
        if !allowed.iter().any(|root| canonical.starts_with(root)) {
            return Err(format!(
                "File manager access is limited to your home, app and offline-pack folders. Start MUTHUR with MUTHUR_ALLOW_FULL_FS=1 to browse {}",
                canonical.to_string_lossy()
            ));
        }
    }

    Ok(canonical)
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct FileEntry {
    pub name: String,
    pub path: String,
    pub is_dir: bool,
    pub size: u64,
    pub modified: Option<u64>,
}

/// The order of the file manager: folders first, then by name without
/// regard to case.
pub fn sort_entries(entries: &mut [FileEntry]) {
    entries.sort_by(|a, b| {
        b.is_dir
            .cmp(&a.is_dir)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
            .then_with(|| a.name.cmp(&b.name))
    });
}

fn read_entries(path: &Path, show_hidden: bool) -> std::io::Result<Vec<FileEntry>> {
    Ok(std::fs::read_dir(path)?
        .flatten()
        .filter(|entry| show_hidden || !entry.file_name().to_string_lossy().starts_with('.'))
        .map(|entry| {
            // Follow symlinks so a linked folder opens as a folder. A dangling
            // link or a file that just vanished still gets a line of its own.
            let metadata = std::fs::metadata(entry.path()).or_else(|_| entry.metadata());
            FileEntry {
                name: entry.file_name().to_string_lossy().into_owned(),
                path: entry.path().to_string_lossy().into_owned(),
                is_dir: metadata.as_ref().is_ok_and(|m| m.is_dir()),
                size: metadata.as_ref().map(|m| m.len()).unwrap_or(0),
                modified: metadata
                    .ok()
                    .and_then(|m| m.modified().ok())
                    .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
                    .map(|age| age.as_secs()),
            }
        })
        .collect())
}

pub async fn list_directory(
    path: String,
    show_hidden: Option<bool>,
) -> Result<Vec<FileEntry>, String> {
    let path = validate_user_filesystem_path(&path, true)?;
    let show_hidden = show_hidden.unwrap_or(false) || env_flag("MUTHUR_SHOW_HIDDEN_FILES");
    read_entries(&path, show_hidden).map_err(|e| match e.kind() {
        std::io::ErrorKind::PermissionDenied => {
            format!("You do not have permission to open {}", path.display())
        }
        _ => e.to_string(),
    })
}

/// Who is at the console: for the greeting and the file manager's home folder.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionInfo {
    pub user: String,
    pub home: String,
    /// Set when MUTHUR was started from a certain folder in a terminal.
    pub launch_folder: Option<String>,
}

pub fn get_session_info() -> SessionInfo {
    let env = |name: &str| std::env::var(name).ok().filter(|value| !value.is_empty());
    let home = env("HOME").unwrap_or_else(|| "/".to_string());
    let user = env("USER").or_else(|| env("LOGNAME")).or_else(|| {
        Path::new(&home)
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
    });
    SessionInfo {
        user: user.unwrap_or_else(|| "operator".to_string()),
        launch_folder: launch_folder(crate::pty::starting_dir(), &home),
        home,
    }
}

/// App menus and login sessions start programs in the home folder, so only
/// another folder says something about what the user wants.
fn launch_folder(started_in: Option<PathBuf>, home: &str) -> Option<String> {
    started_in
        .filter(|dir| dir != Path::new(home))
        .and_then(|dir| dir.to_str().map(str::to_string))
}

pub async fn detect_editor() -> String {
    if let Ok(editor) = std::env::var("EDITOR") {
        if !editor.is_empty() {
            return editor;
        }
    }
    let candidates = ["micro", "nano", "vim", "vi"];
    for cmd in candidates {
        if crate::appimage::system_command("which")
            .arg(cmd)
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false)
        {
            return cmd.to_string();
        }
    }
    "nano".to_string()
}

#[cfg(test)]
mod tests {
    use super::{launch_folder, read_entries, validate_user_filesystem_path};

    #[test]
    fn only_a_deliberate_start_folder_is_reported() {
        let from = |dir: &str| launch_folder(Some(dir.into()), "/home/user");
        assert_eq!(
            from("/home/user/project").as_deref(),
            Some("/home/user/project")
        );
        assert_eq!(from("/home/user"), None, "app menus start programs at home");
        assert_eq!(from("/home/user/"), None);
        assert_eq!(launch_folder(None, "/home/user"), None);
    }

    // The file explorer must stay inside home / app / offline-pack folders
    // unless MUTHUR_ALLOW_FULL_FS is set. Tests run with HOME and the crate
    // directory as the allowed roots; /etc is outside both.
    #[test]
    fn filesystem_access_outside_allowed_roots_is_rejected() {
        // With HOME=/ (some build chroots) every path is legitimately allowed.
        if std::env::var("MUTHUR_ALLOW_FULL_FS").is_ok()
            || std::env::var("HOME").as_deref() == Ok("/")
        {
            return;
        }
        let err = validate_user_filesystem_path("/etc", true).unwrap_err();
        assert!(err.contains("limited to your home"), "{err}");
    }

    #[test]
    fn traversal_is_resolved_before_the_root_check() {
        if std::env::var("MUTHUR_ALLOW_FULL_FS").is_ok() {
            return;
        }
        let sneaky = format!("{}/../../../../../../etc", env!("CARGO_MANIFEST_DIR"));
        assert!(validate_user_filesystem_path(&sneaky, true).is_err());
    }

    #[test]
    fn allowed_directory_is_returned_canonicalized() {
        let dir = env!("CARGO_MANIFEST_DIR");
        let with_dots = format!("{dir}/src/..");
        let resolved =
            validate_user_filesystem_path(&with_dots, true).expect("crate dir is allowed");
        assert_eq!(resolved, std::path::Path::new(dir).canonicalize().unwrap());
    }

    #[test]
    fn files_are_rejected_where_a_directory_is_required() {
        let file = format!("{}/Cargo.toml", env!("CARGO_MANIFEST_DIR"));
        assert!(validate_user_filesystem_path(&file, true)
            .unwrap_err()
            .starts_with("Not a directory"));
        assert!(validate_user_filesystem_path(&file, false).is_ok());
    }

    #[test]
    fn missing_paths_report_cannot_access() {
        let err = validate_user_filesystem_path("/definitely/not/here/muthur", true).unwrap_err();
        assert!(err.starts_with("Cannot access"), "{err}");
    }

    #[cfg(unix)]
    #[test]
    fn linked_folders_are_folders_and_broken_links_do_not_hide_the_rest() {
        let dir = std::env::temp_dir().join(format!("muthur-files-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("real")).unwrap();
        std::fs::write(dir.join(".secret"), "x").unwrap();
        std::os::unix::fs::symlink(dir.join("real"), dir.join("linked")).unwrap();
        std::os::unix::fs::symlink(dir.join("missing"), dir.join("dangling")).unwrap();

        let mut visible: Vec<(String, bool)> = read_entries(&dir, false)
            .unwrap()
            .into_iter()
            .map(|entry| (entry.name, entry.is_dir))
            .collect();
        visible.sort();
        let all = read_entries(&dir, true).unwrap().len();
        std::fs::remove_dir_all(&dir).unwrap();

        assert_eq!(
            visible,
            [("dangling", false), ("linked", true), ("real", true)]
                .map(|(name, is_dir)| (name.to_string(), is_dir))
        );
        assert_eq!(all, 4, "hidden files are listed on request");
    }
}
