//! ~/.config/muthur/config.toml as `muthur config` shows and checks it.

use crate::text::{join, trim, SPACE};
use crate::{env, text};
use regex::Regex;
use std::fmt;
use std::path::{Path, PathBuf};

const DEFAULT_MODEL: &str = "llama3.2";
const DEFAULT_BASE_URL: &str = "http://localhost:11434";
/// Every section and key that means something.
const KNOWN_KEYS: [(&str, &[&str]); 1] = [("ai", &["model", "base_url"])];

#[derive(Debug, Clone, PartialEq)]
pub struct Config {
    pub ai_model: String,
    pub ai_base_url: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct LoadedConfig {
    pub path: PathBuf,
    pub exists: bool,
    pub config: Config,
    /// Where the values come from: defaults, file, names of variables.
    pub sources: Vec<&'static str>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum TomlValue {
    Text(String),
    Number(f64),
    Flag(bool),
}

impl fmt::Display for TomlValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            TomlValue::Text(value) => write!(f, "{}", serde_json::json!(value)),
            TomlValue::Number(value) => write!(f, "{}", value + 0.0),
            TomlValue::Flag(value) => write!(f, "{value}"),
        }
    }
}

type Section = (String, Vec<(String, TomlValue)>);

pub fn config_path() -> PathBuf {
    if let Some(path) = env::non_empty("MUTHUR_CONFIG") {
        return PathBuf::from(path);
    }
    let base = env::non_empty("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| env::home_dir().join(".config"));
    join(&base, "muthur/config.toml")
}

/// Reads the part of TOML that the config uses: `[section]`, comments and
/// `key = "text" | number | true | false`. The first section holds the keys
/// above any header. Errors name the line.
pub fn parse_config(source: &str) -> Result<Vec<Section>, String> {
    let regex = |pattern: &str| {
        Regex::new(&pattern.replace(r"\s", SPACE)).expect("the pattern is part of the program")
    };
    let comment = regex(r"\s+#.*$");
    let header = regex(r"^\[([A-Za-z0-9_.-]+)\]$");
    let pair = regex(r"^([A-Za-z0-9_-]+)\s*=\s*(.+)$");
    let quoted = regex(r#"^(?:"((?:[^"\\]|\\.)*)"|'([^']*)')$"#);
    let escape = regex(r#"\\(["\\])"#);
    let number = regex(r"^-?[0-9]+(\.[0-9]+)?$");

    let mut sections: Vec<Section> = vec![(String::new(), Vec::new())];
    let mut current = 0;
    for (index, line) in source.split('\n').enumerate() {
        let line = comment.replace(line.strip_suffix('\r').unwrap_or(line), "");
        let line = trim(&line);
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some(found) = header.captures(line) {
            let known = sections.iter().position(|(name, _)| *name == found[1]);
            current = known.unwrap_or(sections.len());
            if known.is_none() {
                sections.push((found[1].to_string(), Vec::new()));
            }
            continue;
        }

        let number_of_line = index + 1;
        let found = pair.captures(line).ok_or_else(|| {
            format!("line {number_of_line}: expected 'key = value' or '[section]'")
        })?;
        let (key, raw) = (&found[1], &found[2]);
        let value = if let Some(text) = quoted.captures(raw) {
            let text = text.get(1).or(text.get(2)).map_or("", |text| text.as_str());
            TomlValue::Text(escape.replace_all(text, "$1").into_owned())
        } else if let Ok(flag) = raw.parse() {
            TomlValue::Flag(flag)
        } else if number.is_match(raw) {
            TomlValue::Number(raw.parse().unwrap_or_default())
        } else {
            return Err(format!(
                "line {number_of_line}: unsupported value for '{key}'"
            ));
        };
        let keys = &mut sections[current].1;
        match keys.iter_mut().find(|(name, _)| name == key) {
            Some((_, old)) => *old = value,
            None => keys.push((key.to_string(), value)),
        }
    }
    Ok(sections)
}

fn read_sections(path: &Path) -> Result<Vec<Section>, String> {
    let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
    parse_config(&String::from_utf8_lossy(&bytes))
}

fn ai_value<'a>(sections: &'a [Section], key: &str) -> Option<&'a TomlValue> {
    let (_, keys) = sections.iter().find(|(name, _)| name == "ai")?;
    keys.iter()
        .find(|(name, _)| name == key)
        .map(|(_, value)| value)
}

/// The configuration in use: defaults, then the file, then the environment.
pub fn read_config(path: &Path) -> Result<LoadedConfig, String> {
    let exists = path.exists();
    let mut sources = vec!["defaults"];
    let sections = if exists {
        sources.push("file");
        read_sections(path)
            .map_err(|error| format!("Malformed config at {}: {error}", path.display()))?
    } else {
        Vec::new()
    };

    let mut resolve = |key: &str, variable: &'static str, default: &str| {
        if let Some(value) = env::non_empty(variable) {
            sources.push(variable);
            return value;
        }
        match ai_value(&sections, key) {
            Some(TomlValue::Text(value)) if !trim(value).is_empty() => value.clone(),
            _ => default.to_string(),
        }
    };
    let config = Config {
        ai_model: resolve("model", "MUTHUR_AI_MODEL", DEFAULT_MODEL),
        ai_base_url: resolve("base_url", "MUTHUR_AI_BASE_URL", DEFAULT_BASE_URL),
    };
    Ok(LoadedConfig {
        path: path.to_path_buf(),
        exists,
        config,
        sources,
    })
}

pub fn render_config(result: &Result<LoadedConfig, String>) -> String {
    match result {
        Err(error) => format!("Muthur config error\n\n{error}"),
        Ok(loaded) => [
            "Muthur config".to_string(),
            String::new(),
            format!("Path: {}", loaded.path.display()),
            format!(
                "Status: {}",
                if loaded.exists {
                    "loaded"
                } else {
                    "missing, using defaults"
                }
            ),
            format!("Sources: {}", loaded.sources.join(", ")),
            String::new(),
            "AI:".to_string(),
            format!("  model: {}", loaded.config.ai_model),
            format!("  baseUrl: {}", loaded.config.ai_base_url),
        ]
        .join("\n"),
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ConfigValidation {
    pub path: PathBuf,
    pub exists: bool,
    pub errors: Vec<String>,
    pub warnings: Vec<String>,
}

/// Checks the file for syntax errors, unknown keys and bad values. A missing
/// file is valid.
pub fn validate_config(path: &Path) -> ConfigValidation {
    let mut result = ConfigValidation {
        path: path.to_path_buf(),
        exists: path.exists(),
        errors: Vec::new(),
        warnings: Vec::new(),
    };
    if !result.exists {
        return result;
    }
    let sections = match read_sections(path) {
        Ok(sections) => sections,
        Err(error) => {
            result.errors.push(error);
            return result;
        }
    };

    for (section, keys) in &sections {
        let names: Vec<&str> = keys.iter().map(|(key, _)| key.as_str()).collect();
        if section.is_empty() {
            if !names.is_empty() {
                result.warnings.push(format!(
                    "Keys outside a [section] are ignored: {}",
                    names.join(", ")
                ));
            }
            continue;
        }
        let Some((_, known)) = KNOWN_KEYS.iter().find(|(name, _)| name == section) else {
            result
                .warnings
                .push(format!("Unknown section [{section}] is ignored"));
            continue;
        };
        for key in names.iter().filter(|key| !known.contains(key)) {
            result.warnings.push(format!(
                "Unknown key '{section}.{key}' is ignored (known: {})",
                known.join(", ")
            ));
        }
    }

    match ai_value(&sections, "model") {
        Some(TomlValue::Text(model)) if !trim(model).is_empty() => {}
        None => {}
        Some(_) => result
            .errors
            .push("ai.model must be a non-empty string".to_string()),
    }
    match ai_value(&sections, "base_url") {
        Some(TomlValue::Text(url)) if is_http_url(url) => {}
        None => {}
        Some(other) => result
            .errors
            .push(format!("ai.base_url must be an http(s) URL, got {other}")),
    }
    result
}

fn is_http_url(url: &str) -> bool {
    url.strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"))
        .is_some_and(|rest| rest.starts_with(|c: char| c != '/' && !text::is_space(c)))
}

pub fn render_validation(result: &ConfigValidation) -> String {
    let path = result.path.display();
    if !result.exists {
        return format!("Config OK: {path} not found, defaults apply.");
    }
    let verdict = if result.errors.is_empty() {
        "OK"
    } else {
        "INVALID"
    };
    let mut lines = vec![format!("Config {verdict}: {path}")];
    lines.extend(result.errors.iter().map(|e| format!("  error: {e}")));
    lines.extend(result.warnings.iter().map(|w| format!("  warning: {w}")));
    lines.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_comments_and_sections_are_read() {
        let source = "top = 1\r\n# note\n[ai] # local\nmodel = \"a \\\"b\\\" \\\\c\" # why\n\
                      base_url='http://x'\non = true\nsize = -1.50\n[other]\n[ai]\nmodel = \"last\"\n";
        let sections = parse_config(source).unwrap();
        let names: Vec<&str> = sections.iter().map(|(name, _)| name.as_str()).collect();
        assert_eq!(names, ["", "ai", "other"]);
        assert_eq!(
            ai_value(&sections, "model"),
            Some(&TomlValue::Text("last".into()))
        );
        assert_eq!(ai_value(&sections, "size").unwrap().to_string(), "-1.5");
        assert_eq!(
            parse_config("a = \"x \\\"y\\\" \\\\z\"").unwrap()[0].1[0].1,
            TomlValue::Text("x \"y\" \\z".into())
        );
    }

    #[test]
    fn errors_name_the_line() {
        assert_eq!(
            parse_config("[ai]\nthis is wrong"),
            Err("line 2: expected 'key = value' or '[section]'".to_string())
        );
        assert_eq!(
            parse_config("\n\nlist = [1, 2]"),
            Err("line 3: unsupported value for 'list'".to_string())
        );
    }

    #[test]
    fn only_web_addresses_are_accepted_for_the_ai() {
        for good in ["http://localhost:11434", "https://x"] {
            assert!(is_http_url(good), "{good}");
        }
        for bad in [
            "localhost:11434",
            "http://",
            "http:///x",
            "http:// x",
            "file:///etc",
        ] {
            assert!(!is_http_url(bad), "{bad}");
        }
    }
}
