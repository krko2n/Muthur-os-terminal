//! Checks whether this machine has everything MUTHUR needs.

use crate::config::{config_path, read_config};
use crate::metrics::format_bytes;
use crate::paths::{find_on_path, is_executable, pack_dirs, pack_roots};
use crate::{env, text};
use nix::sys::statvfs::statvfs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Outcome {
    Ok,
    Warn,
    Fail,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Check {
    pub name: &'static str,
    pub outcome: Outcome,
    pub detail: String,
}

const LOW_DISK_BYTES: u64 = 2 << 30;
const EDITORS: [&str; 4] = ["nano", "micro", "vim", "vi"];

/// Everything the doctor reads from the machine, so tests can make one up.
pub struct Machine {
    pub shell: Option<String>,
    pub editor: Option<String>,
    pub home: PathBuf,
    pub free_bytes: Option<u64>,
    /// The config file and whether it exists, or what is wrong with it.
    pub config: Result<(PathBuf, bool), String>,
    pub packs: Result<usize, String>,
    pub which: fn(&str) -> Option<PathBuf>,
    pub is_executable: fn(&Path) -> bool,
}

impl Machine {
    pub fn detect() -> Self {
        let home = env::home_dir();
        Machine {
            shell: env::non_empty("SHELL"),
            editor: env::non_empty("EDITOR"),
            free_bytes: statvfs(&home)
                .ok()
                .map(|disk| disk.blocks_available() * disk.fragment_size()),
            home,
            config: read_config(&config_path()).map(|config| (config.path, config.exists)),
            packs: pack_dirs(&pack_roots())
                .map(|packs| packs.len())
                .map_err(|e| e.to_string()),
            which: find_on_path,
            is_executable,
        }
    }

    pub fn check(&self) -> Vec<Check> {
        let which = |name: &str| (self.which)(name).map(|path| path.display().to_string());
        let optional = |name, found: Option<String>, missing: &str| match found {
            Some(detail) => (name, Outcome::Ok, detail),
            None => (name, Outcome::Warn, missing.to_string()),
        };

        let shell = self.shell.clone();
        let shell = shell.or_else(|| which("bash")).or_else(|| which("sh"));
        let shell = match shell {
            Some(path) if (self.is_executable)(Path::new(&path)) => (Outcome::Ok, path),
            Some(path) => (Outcome::Fail, format!("{path} is not executable")),
            None => (
                Outcome::Fail,
                "no SHELL set and no bash/sh on PATH".to_string(),
            ),
        };
        let config = match &self.config {
            Err(error) => (Outcome::Fail, error.clone()),
            Ok((path, true)) => (Outcome::Ok, path.display().to_string()),
            Ok((path, false)) => (
                Outcome::Ok,
                format!("{} not found, using defaults", path.display()),
            ),
        };
        let editor = self.editor.clone().or_else(|| {
            let found = EDITORS.iter().find(|name| which(name).is_some());
            found.map(|name| name.to_string())
        });
        let home = self.home.display();
        let disk = match self.free_bytes {
            None => (Outcome::Warn, format!("cannot read free space for {home}")),
            Some(free) => (
                if free < LOW_DISK_BYTES {
                    Outcome::Warn
                } else {
                    Outcome::Ok
                },
                format!("{} free in {home}", format_bytes(free)),
            ),
        };
        let packs = match &self.packs {
            Ok(0) => (
                Outcome::Warn,
                "no content packs installed (wiki search is empty)".to_string(),
            ),
            Ok(count) => (Outcome::Ok, format!("{count} content pack(s) installed")),
            Err(error) => (Outcome::Warn, format!("cannot read {error}")),
        };

        [
            ("shell", shell.0, shell.1),
            ("config", config.0, config.1),
            optional(
                "editor",
                editor,
                &format!("none of {} found; files open read-only", EDITORS.join(", ")),
            ),
            ("disk", disk.0, disk.1),
            ("packs", packs.0, packs.1),
            optional(
                "gui",
                which("muthur-os-terminal").or_else(|| which("muthur-bin")),
                "desktop app not installed (optional; terminal-only mode still works)",
            ),
            optional(
                "ai",
                which("ollama").map(|path| format!("{path} (not contacted; AI stays optional)")),
                "ollama not installed (optional)",
            ),
        ]
        .map(|(name, outcome, detail)| Check {
            name,
            outcome,
            detail,
        })
        .to_vec()
    }
}

/// Text mode is ready when nothing failed; what is optional only warns.
pub fn terminal_only_ready(checks: &[Check]) -> bool {
    checks.iter().all(|check| check.outcome != Outcome::Fail)
}

pub fn render_doctor(checks: &[Check]) -> String {
    let count = |outcome| checks.iter().filter(|c| c.outcome == outcome).count();
    let width = checks.iter().map(|c| c.name.len()).max().unwrap_or(0);
    let mut lines = vec!["Muthur doctor".to_string(), String::new()];
    lines.extend(checks.iter().map(|check| {
        let label = match check.outcome {
            Outcome::Ok => "[ OK ]",
            Outcome::Warn => "[WARN]",
            Outcome::Fail => "[FAIL]",
        };
        format!(
            "{label} {}  {}",
            text::pad_end(check.name, width),
            check.detail
        )
    }));
    lines.push(String::new());
    lines.push(format!(
        "Terminal-only ready: {} ({} failed, {} warnings)",
        if terminal_only_ready(checks) {
            "yes"
        } else {
            "no"
        },
        count(Outcome::Fail),
        count(Outcome::Warn)
    ));
    lines.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn healthy() -> Machine {
        Machine {
            shell: Some("/bin/bash".into()),
            editor: Some("nano".into()),
            home: "/home/test".into(),
            free_bytes: Some(50 << 30),
            config: Ok(("/home/test/.config/muthur/config.toml".into(), false)),
            packs: Ok(2),
            which: |_| None,
            is_executable: |_| true,
        }
    }

    fn outcome(checks: &[Check], name: &str) -> Outcome {
        checks.iter().find(|c| c.name == name).unwrap().outcome
    }

    #[test]
    fn a_machine_without_desktop_and_ai_is_ready() {
        let checks = healthy().check();
        assert!(terminal_only_ready(&checks));
        assert_eq!(outcome(&checks, "gui"), Outcome::Warn);
        assert_eq!(outcome(&checks, "ai"), Outcome::Warn);
    }

    #[test]
    fn a_broken_shell_or_config_is_not() {
        for broken in [
            Machine {
                is_executable: |_| false,
                ..healthy()
            },
            Machine {
                shell: None,
                ..healthy()
            },
            Machine {
                config: Err("Malformed config at x: line 2".into()),
                ..healthy()
            },
        ] {
            let checks = broken.check();
            assert!(!terminal_only_ready(&checks));
            assert!(render_doctor(&checks).contains("Terminal-only ready: no (1 failed"));
        }
    }

    #[test]
    fn low_disk_and_missing_editor_or_packs_only_warn() {
        let checks = Machine {
            editor: None,
            free_bytes: Some(100 << 20),
            packs: Ok(0),
            ..healthy()
        }
        .check();
        for name in ["editor", "disk", "packs"] {
            assert_eq!(outcome(&checks, name), Outcome::Warn, "{name}");
        }
        assert!(terminal_only_ready(&checks));
    }
}
