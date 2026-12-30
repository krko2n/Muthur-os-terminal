//! What a content pack may ask for.

use serde_json::Value;

/// Name and meaning, in the order they are shown.
pub const KNOWN_PERMISSIONS: [(&str, &str); 14] = [
    ("fs.read", "read files from disk"),
    ("fs.write", "write files to disk"),
    ("fs.delete", "delete files from disk"),
    ("process.spawn", "start child processes"),
    ("process.signal", "send signals to processes"),
    ("net.local", "connect to local network services"),
    ("net.outbound", "make outbound network requests"),
    ("env.read", "read environment variables"),
    ("env.write", "modify environment variables"),
    ("clipboard.read", "read from clipboard"),
    ("clipboard.write", "write to clipboard"),
    ("audio.play", "play audio"),
    ("notifications.show", "show system notifications"),
    ("system.info", "read system information"),
];

/// Splits a manifest's request into known and unknown names. `None` when it is
/// not a list.
pub fn check_permissions(requested: &Value) -> Option<(Vec<String>, Vec<String>)> {
    let names = requested.as_array()?.iter().map(|entry| match entry {
        Value::String(name) => name.clone(),
        other => other.to_string(),
    });
    Some(names.partition(|name| KNOWN_PERMISSIONS.iter().any(|(known, _)| known == name)))
}

pub fn render_known_permissions() -> String {
    let mut lines = vec!["Requested permissions:".to_string(), String::new()];
    lines.extend(
        KNOWN_PERMISSIONS
            .iter()
            .map(|(name, meaning)| format!("  - {name}  {meaning}")),
    );
    lines.join("\n")
}
