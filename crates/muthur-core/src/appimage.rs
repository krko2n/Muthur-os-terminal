//! Running from an AppImage.
//!
//! An AppImage starts the app inside its own folder and points library, Python
//! and GTK paths into itself. The app needs that. The shells and tools it
//! starts must not see it: Python would not start at all, and other programs
//! would load the libraries of the distribution the AppImage was built on.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::Command;

/// Set by the AppImage without a path in them, so they are not recognised by
/// their value.
const ONLY_FOR_THE_APP: &[&str] = &[
    "APPDIR",
    "APPIMAGE",
    "ARGV0",
    "OWD",
    "GDK_BACKEND",
    "GTK_THEME",
    "GST_REGISTRY_REUSE_PLUGIN_SCANNER",
    "PYTHONDONTWRITEBYTECODE",
];

/// What to change in the environment to undo the AppImage: a new value, or
/// `None` to remove the variable. Empty when not running from an AppImage.
fn changes(vars: impl IntoIterator<Item = (String, String)>) -> Vec<(String, Option<String>)> {
    let vars: Vec<_> = vars.into_iter().collect();
    let Some(mount) = vars
        .iter()
        .find(|(name, value)| name == "APPDIR" && value.len() > 1)
        .map(|(_, value)| value.trim_end_matches('/').to_string())
    else {
        return Vec::new();
    };

    vars.into_iter()
        .filter_map(|(name, value)| {
            if ONLY_FOR_THE_APP.contains(&name.as_str()) {
                return Some((name, None));
            }
            let is_ours = |entry: &&str| entry.starts_with(&mount);
            if !value.split(':').any(|entry| is_ours(&entry)) {
                return None;
            }
            let rest: Vec<&str> = value
                .split(':')
                .filter(|entry| !entry.is_empty() && !is_ours(entry))
                .collect();
            Some((name, (!rest.is_empty()).then(|| rest.join(":"))))
        })
        .collect()
}

/// The changes for this process.
pub fn env_changes() -> Vec<(String, Option<String>)> {
    let to_text = |text: OsString| text.into_string().ok();
    changes(std::env::vars_os().filter_map(|(name, value)| Some((to_text(name)?, to_text(value)?))))
}

/// A system tool with the environment the user started MUTHUR with.
pub fn system_command(program: &str) -> Command {
    let mut command = Command::new(program);
    for (name, value) in env_changes() {
        match value {
            Some(value) => command.env(name, value),
            None => command.env_remove(name),
        };
    }
    command
}

/// The folder MUTHUR was started from.
pub fn launch_dir() -> Option<PathBuf> {
    started_in(
        std::env::current_dir().ok(),
        std::env::var_os("APPDIR").map(PathBuf::from),
        std::env::var_os("OWD").map(PathBuf::from),
    )
}

/// The AppImage changes to its own folder and leaves the real one in OWD.
fn started_in(
    current: Option<PathBuf>,
    mount: Option<PathBuf>,
    original: Option<PathBuf>,
) -> Option<PathBuf> {
    match mount {
        Some(mount) if mount != Path::new("") => original
            .or(current)
            .filter(|dir| dir.is_absolute() && !dir.starts_with(&mount)),
        _ => current,
    }
}

#[cfg(test)]
mod tests {
    use super::{changes, started_in};
    use std::path::PathBuf;

    const MOUNT: &str = "/tmp/.mount_muthurX";

    fn undo(vars: &[(&str, &str)]) -> Vec<(String, Option<String>)> {
        changes(
            vars.iter()
                .map(|(name, value)| (name.to_string(), value.to_string())),
        )
    }

    fn after<'a>(changes: &'a [(String, Option<String>)], name: &str) -> &'a Option<String> {
        &changes
            .iter()
            .find(|(n, _)| n == name)
            .unwrap_or_else(|| panic!("{name} was not changed"))
            .1
    }

    #[test]
    fn shells_get_the_users_environment_back() {
        let result = undo(&[
            ("APPDIR", MOUNT),
            (
                "LD_LIBRARY_PATH",
                &format!("{MOUNT}/usr/lib/:{MOUNT}/lib/:"),
            ),
            ("PYTHONHOME", &format!("{MOUNT}/usr/")),
            ("GTK_PATH", &format!("{MOUNT}//usr/lib/gtk-3.0")),
            (
                "PATH",
                &format!("{MOUNT}/usr/bin/:{MOUNT}/sbin/:/home/u/bin:/usr/bin"),
            ),
            ("XDG_DATA_DIRS", &format!("{MOUNT}/usr/share:/usr/share:")),
            ("GDK_BACKEND", "x11"),
            ("HOME", "/home/u"),
            ("EDITOR", "vim"),
        ]);
        for name in [
            "APPDIR",
            "LD_LIBRARY_PATH",
            "PYTHONHOME",
            "GTK_PATH",
            "GDK_BACKEND",
        ] {
            assert_eq!(after(&result, name), &None, "{name}");
        }
        assert_eq!(
            after(&result, "PATH").as_deref(),
            Some("/home/u/bin:/usr/bin")
        );
        assert_eq!(
            after(&result, "XDG_DATA_DIRS").as_deref(),
            Some("/usr/share")
        );
        assert_eq!(
            result.len(),
            7,
            "HOME and EDITOR are the user's: {result:?}"
        );
    }

    #[test]
    fn a_normal_install_changes_nothing() {
        let result = undo(&[
            ("LD_LIBRARY_PATH", "/opt/cuda/lib"),
            ("GDK_BACKEND", "wayland"),
            ("PATH", "/usr/bin"),
        ]);
        assert!(result.is_empty(), "{result:?}");
    }

    #[test]
    fn the_folder_of_the_appimage_is_not_where_the_user_was() {
        let dir = |path: &str| Some(PathBuf::from(path));
        let inside = || Some(PathBuf::from(MOUNT).join("usr"));
        assert_eq!(
            started_in(inside(), dir(MOUNT), dir("/home/u/work")),
            dir("/home/u/work")
        );
        assert_eq!(started_in(inside(), dir(MOUNT), None), None);
        assert_eq!(
            started_in(dir("/home/u/work"), None, None),
            dir("/home/u/work")
        );
    }
}
