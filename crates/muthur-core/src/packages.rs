//! Content packs: a folder with a manifest.json (docs/PACKAGE_FORMAT.md).

use crate::paths::{absolute, sorted_entries};
use crate::permissions::check_permissions;
use serde_json::Value;
use std::io;
use std::path::{Path, PathBuf};

pub const PACKAGE_TYPES: [&str; 6] = ["theme", "keyboard", "sound", "widget", "command", "data"];

#[derive(Debug, Clone, PartialEq)]
pub struct PackageManifest {
    pub id: String,
    pub name: String,
    pub version: String,
    pub kind: String,
    pub description: Option<String>,
    pub author: Option<String>,
    pub license: Option<String>,
    pub entrypoint: Option<String>,
    pub dependencies: Vec<String>,
}

#[derive(Debug, Default)]
pub struct LoadedPackage {
    pub dir: PathBuf,
    /// Only a manifest without errors.
    pub manifest: Option<PackageManifest>,
    pub permissions: Vec<String>,
    pub errors: Vec<String>,
    pub warnings: Vec<String>,
    pub file_count: usize,
}

impl LoadedPackage {
    pub fn ok(&self) -> bool {
        self.errors.is_empty()
    }
}

fn valid_id(id: &str) -> bool {
    (2..=64).contains(&id.len())
        && id.starts_with(|c: char| c.is_ascii_lowercase())
        && id
            .bytes()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-')
}

pub fn validate_manifest(raw: &Value) -> Result<PackageManifest, Vec<String>> {
    let Some(fields) = raw.as_object() else {
        return Err(vec!["Manifest must be a JSON object.".to_string()]);
    };
    let mut errors = Vec::new();

    let mut required = |name: &str, check: &dyn Fn(&str) -> Option<String>| {
        let value = fields.get(name).and_then(Value::as_str).unwrap_or("");
        if value.is_empty() {
            errors.push(format!(
                "Required field '{name}' must be a non-empty string."
            ));
        } else {
            errors.extend(check(value));
        }
        value.to_string()
    };
    let id = required("id", &|id| {
        (!valid_id(id)).then(|| {
            format!("Invalid id '{id}': must be lowercase, start with a letter, use only [a-z0-9-], 2-64 chars.")
        })
    });
    let name = required("name", &|_| None);
    let version = required("version", &|_| None);
    let kind = required("type", &|kind| {
        (!PACKAGE_TYPES.contains(&kind)).then(|| {
            format!(
                "Unknown package type '{kind}'. Allowed: {}.",
                PACKAGE_TYPES.join(", ")
            )
        })
    });

    let mut optional = |name: &str| match fields.get(name) {
        None => None,
        Some(Value::String(value)) => Some(value.clone()),
        Some(_) => {
            errors.push(format!(
                "Optional field '{name}' must be a string if present."
            ));
            None
        }
    };
    let description = optional("description");
    let author = optional("author");
    let license = optional("license");
    let entrypoint = optional("entrypoint");

    let mut dependencies = Vec::new();
    match fields.get("dependencies") {
        None => {}
        Some(Value::Array(list)) => {
            dependencies = list
                .iter()
                .filter_map(|entry| entry.as_str().map(str::to_string))
                .collect();
            if dependencies.len() != list.len() {
                errors.push("All entries in 'dependencies' must be strings.".to_string());
            }
        }
        Some(_) => {
            errors.push("Optional field 'dependencies' must be an array if present.".to_string())
        }
    }

    if !errors.is_empty() {
        return Err(errors);
    }
    Ok(PackageManifest {
        id,
        name,
        version,
        kind,
        description,
        author,
        license,
        entrypoint,
        dependencies,
    })
}

fn count_files(dir: &Path) -> io::Result<usize> {
    let mut count = 0;
    for (path, is_dir) in sorted_entries(dir)? {
        count += if is_dir { count_files(&path)? } else { 1 };
    }
    Ok(count)
}

/// Reads and checks a package folder: manifest, id and folder name, entrypoint,
/// permissions. Fails only when the folder itself cannot be read.
pub fn load_package_dir(dir: &Path) -> io::Result<LoadedPackage> {
    let mut package = LoadedPackage {
        dir: dir.to_path_buf(),
        ..LoadedPackage::default()
    };
    let shown = dir.display();
    if !dir.is_dir() {
        package.errors.push(format!("Not a folder: {shown}"));
        return Ok(package);
    }
    package.file_count = count_files(dir)?;

    let manifest = dir.join("manifest.json");
    if !manifest.exists() {
        package
            .errors
            .push(format!("Missing manifest.json in {shown}"));
        return Ok(package);
    }
    let raw = std::fs::read(&manifest)
        .map_err(|e| e.to_string())
        .and_then(|bytes| {
            serde_json::from_str::<Value>(&String::from_utf8_lossy(&bytes))
                .map_err(|e| e.to_string())
        });
    let raw = match raw {
        Ok(raw) => raw,
        Err(reason) => {
            package
                .errors
                .push(format!("manifest.json is not valid JSON: {reason}"));
            return Ok(package);
        }
    };

    match validate_manifest(&raw) {
        Err(errors) => package.errors = errors,
        Ok(manifest) => {
            let folder = absolute(dir)
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_default();
            if manifest.id != folder {
                package.warnings.push(format!(
                    "Folder name '{folder}' differs from package id '{}'.",
                    manifest.id
                ));
            }
            if let Some(entry) = manifest.entrypoint.as_deref().filter(|e| !e.is_empty()) {
                // Under the folder also when it starts with a slash.
                if !dir.join(entry.trim_start_matches('/')).exists() {
                    package
                        .errors
                        .push(format!("Entrypoint not found: {entry}"));
                }
            }
            package.manifest = Some(manifest);
        }
    }

    if let Some(requested) = raw.get("permissions") {
        match check_permissions(requested) {
            None => package
                .errors
                .push("Field 'permissions' must be an array of permission names.".to_string()),
            Some((known, unknown)) => {
                package.permissions = known;
                if !unknown.is_empty() {
                    package
                        .errors
                        .push(format!("Unknown permissions: {}", unknown.join(", ")));
                }
            }
        }
    }
    Ok(package)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn package_ids_are_plain_names() {
        for good in ["ab", "muthur-manual", "a1", &"a".repeat(64)] {
            assert!(valid_id(good), "{good}");
        }
        for bad in [
            "",
            "a",
            "1a",
            "-a",
            "Ab",
            "a_b",
            "a/b",
            "../x",
            "ab\n",
            &"a".repeat(65),
        ] {
            assert!(!valid_id(bad), "{bad:?}");
        }
    }

    #[test]
    fn shipped_packs_are_valid() {
        let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        for dir in [
            "packs/survival-pack",
            "packs/muthur-manual",
            "games/example-terminal-game",
        ] {
            let package = load_package_dir(&repo.join(dir)).unwrap();
            assert!(package.ok(), "{dir}: {:?}", package.errors);
            assert!(package.warnings.is_empty(), "{dir}: {:?}", package.warnings);
            assert!(package.file_count > 1);
        }
    }
}
