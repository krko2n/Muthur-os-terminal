//! File explorer backend, limited to the home, app and offline-pack folders.

use crate::offline_pack::offline_pack_dir;
use crate::render_profile::env_flag;
use std::path::PathBuf;

fn allowed_filesystem_roots() -> Vec<PathBuf> {
    let mut roots = Vec::new();

    if let Ok(home) = std::env::var("HOME").or_else(|_| std::env::var("USERPROFILE")) {
        roots.push(PathBuf::from(home));
    }

    if let Ok(current) = std::env::current_dir() {
        roots.push(current);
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
                "Filesystem access is limited to your home, app, and offline-pack folders. Set MUTHUR_ALLOW_FULL_FS=1 to browse: {}",
                canonical.to_string_lossy()
            ));
        }
    }

    Ok(canonical)
}

fn is_hidden_file_name(name: &std::ffi::OsStr) -> bool {
    name.to_string_lossy().starts_with('.')
}

#[tauri::command]
pub async fn list_directory(path: String) -> Result<Vec<serde_json::Value>, String> {
    use std::fs;
    let path = validate_user_filesystem_path(&path, true)?;
    let entries = fs::read_dir(&path).map_err(|e| e.to_string())?;
    let show_hidden = env_flag("MUTHUR_SHOW_HIDDEN_FILES");

    let mut results = Vec::new();
    for entry in entries.flatten() {
        if !show_hidden && is_hidden_file_name(&entry.file_name()) {
            continue;
        }

        let metadata = entry.metadata().map_err(|e| e.to_string())?;
        results.push(serde_json::json!({
            "name": entry.file_name().to_string_lossy(),
            "path": entry.path().to_string_lossy(),
            "is_dir": metadata.is_dir(),
            "size": metadata.len(),
            "modified": metadata.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok().map(|d| d.as_secs()))
        }));
    }
    Ok(results)
}

#[tauri::command]
pub async fn get_current_dir() -> Result<String, String> {
    std::env::current_dir()
        .map_err(|e| e.to_string())?
        .to_str()
        .ok_or_else(|| "Invalid UTF-8 in path".to_string())
        .map(|s| s.to_string())
}

#[tauri::command]
pub async fn detect_editor() -> String {
    if let Ok(editor) = std::env::var("EDITOR") {
        if !editor.is_empty() {
            return editor;
        }
    }
    let candidates = ["micro", "nano", "vim", "vi"];
    for cmd in candidates {
        if std::process::Command::new("which")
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

#[tauri::command]
pub async fn open_file_external(path: String) -> Result<(), String> {
    let path = validate_user_filesystem_path(&path, false)?;
    let path = path.to_string_lossy().to_string();
    let editor = detect_editor().await;
    let terminals = [
        "konsole",
        "gnome-terminal",
        "xfce4-terminal",
        "alacritty",
        "xterm",
    ];
    let mut terminal_cmd = "xterm";

    for t in terminals {
        if std::process::Command::new("which")
            .arg(t)
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false)
        {
            terminal_cmd = t;
            break;
        }
    }

    let result = match terminal_cmd {
        "konsole" => std::process::Command::new("konsole")
            .arg("-e")
            .arg(&editor)
            .arg(&path)
            .spawn(),
        "gnome-terminal" => std::process::Command::new("gnome-terminal")
            .arg("--")
            .arg(&editor)
            .arg(&path)
            .spawn(),
        "alacritty" => std::process::Command::new("alacritty")
            .arg("-e")
            .arg(&editor)
            .arg(&path)
            .spawn(),
        _ => std::process::Command::new(terminal_cmd)
            .arg("-e")
            .arg(&editor)
            .arg(&path)
            .spawn(),
    };

    result.map(|_| ()).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::validate_user_filesystem_path;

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
}
