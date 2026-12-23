//! State of the optional offline pack (AI model, wiki, maps, docs).

use std::path::{Path, PathBuf};

const OFFLINE_PACK_VERSION: &str = "2026.06.20.1";

pub fn offline_pack_dir() -> PathBuf {
    if let Ok(path) = std::env::var("MUTHUR_OFFLINE_DIR") {
        return PathBuf::from(path);
    }

    if let Ok(path) = std::env::var("XDG_DATA_HOME") {
        return PathBuf::from(path).join("muthur").join("offline");
    }

    std::env::var("HOME")
        .or_else(|_| std::env::var("USERPROFILE"))
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("."))
        .join(".local")
        .join("share")
        .join("muthur")
        .join("offline")
}

fn path_size(path: &Path) -> u64 {
    let Ok(metadata) = std::fs::metadata(path) else {
        return 0;
    };

    if metadata.is_file() {
        return metadata.len();
    }

    let Ok(entries) = std::fs::read_dir(path) else {
        return 0;
    };

    entries
        .flatten()
        .map(|entry| path_size(&entry.path()))
        .sum()
}

fn modified_epoch(path: &Path) -> Option<u64> {
    std::fs::metadata(path)
        .ok()
        .and_then(|metadata| metadata.modified().ok())
        .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|duration| duration.as_secs())
}

fn read_json_file(path: &Path) -> serde_json::Value {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_else(|| serde_json::json!({}))
}

fn sqlite3_query(path: &Path, query: &str) -> Option<String> {
    let output = crate::appimage::system_command("sqlite3")
        .arg("-readonly")
        .arg(path)
        .arg(query)
        .output()
        .ok()?;

    if output.status.success() {
        Some(String::from_utf8_lossy(&output.stdout).trim().to_string())
    } else {
        None
    }
}

fn read_mbtiles_metadata(path: &Path) -> serde_json::Value {
    let mut metadata = serde_json::Map::new();

    if let Some(raw) = sqlite3_query(path, "select name || '=' || value from metadata;") {
        for line in raw.lines() {
            if let Some((name, value)) = line.split_once('=') {
                metadata.insert(name.to_string(), serde_json::json!(value));
            }
        }
    }

    let tile_count = sqlite3_query(path, "select count(1) from tiles;")
        .and_then(|value| value.parse::<u64>().ok());
    let zoom_range = sqlite3_query(
        path,
        "select min(zoom_level) || ':' || max(zoom_level) from tiles;",
    )
    .unwrap_or_default();

    serde_json::json!({
        "metadata": metadata,
        "tileCount": tile_count,
        "zoomRange": zoom_range,
        "metadataReadable": !metadata.is_empty() || tile_count.is_some()
    })
}

fn collect_mbtiles(path: &Path, results: &mut Vec<serde_json::Value>) {
    let Ok(entries) = std::fs::read_dir(path) else {
        return;
    };

    for entry in entries.flatten() {
        let entry_path = entry.path();
        if entry_path.is_dir() {
            collect_mbtiles(&entry_path, results);
            continue;
        }

        let is_mbtiles = entry_path
            .extension()
            .and_then(|extension| extension.to_str())
            .map(|extension| extension.eq_ignore_ascii_case("mbtiles"))
            .unwrap_or(false);

        if !is_mbtiles {
            continue;
        }

        let metadata = read_mbtiles_metadata(&entry_path);
        results.push(serde_json::json!({
            "name": entry_path.file_name().and_then(|name| name.to_str()).unwrap_or("map.mbtiles"),
            "path": entry_path.to_string_lossy(),
            "sizeBytes": std::fs::metadata(&entry_path).map(|metadata| metadata.len()).unwrap_or(0),
            "modified": modified_epoch(&entry_path),
            "metadata": metadata
        }));
    }
}

fn has_file_extension(path: &Path, extensions: &[&str], depth: usize) -> bool {
    if depth > 5 {
        return false;
    }

    let Ok(entries) = std::fs::read_dir(path) else {
        return false;
    };

    for entry in entries.flatten() {
        let entry_path = entry.path();
        if entry_path.is_dir() && has_file_extension(&entry_path, extensions, depth + 1) {
            return true;
        }

        if entry_path
            .extension()
            .and_then(|extension| extension.to_str())
            .map(|extension| {
                extensions
                    .iter()
                    .any(|allowed| extension.eq_ignore_ascii_case(allowed))
            })
            .unwrap_or(false)
        {
            return true;
        }
    }

    false
}

/// `summary` skips the pack size and the map databases: the keyboard panel asks
/// every minute, and a full scan reads gigabytes once maps are installed.
#[tauri::command]
pub async fn get_offline_pack_status(summary: Option<bool>) -> Result<serde_json::Value, String> {
    let summary = summary.unwrap_or(false);
    let pack_dir = offline_pack_dir();
    let manifest_path = pack_dir.join("manifest.json");
    let manifest = read_json_file(&manifest_path);
    let exists = pack_dir.exists();
    let version = manifest
        .get("version")
        .and_then(|value| value.as_str())
        .unwrap_or("");
    let status = if !manifest_path.exists() {
        "missing"
    } else if version == OFFLINE_PACK_VERSION {
        "current"
    } else {
        "stale"
    };

    let mut maps = Vec::new();
    let maps_dir = pack_dir.join("maps");
    if !summary && maps_dir.exists() {
        collect_mbtiles(&maps_dir, &mut maps);
    }
    let flag = |name: &str| {
        manifest
            .get(name)
            .and_then(|value| value.as_bool())
            .unwrap_or(false)
    };

    Ok(serde_json::json!({
        "exists": exists,
        "path": pack_dir.to_string_lossy(),
        "manifestPath": manifest_path.to_string_lossy(),
        "status": status,
        "currentVersion": OFFLINE_PACK_VERSION,
        "version": version,
        "updatedAt": manifest.get("updatedAt").cloned().unwrap_or(serde_json::Value::Null),
        "sizeBytes": if exists && !summary { path_size(&pack_dir) } else { 0 },
        "modules": {
            "ai": flag("ai"),
            // What is on disk decides: files can be copied in or deleted by hand.
            "wiki": has_file_extension(&pack_dir.join("wiki"), &["zim"], 0),
            "maps": has_file_extension(&maps_dir, &["mbtiles"], 0),
            "docs": flag("docs")
        },
        "aiModel": manifest.get("aiModel").and_then(|value| value.as_str()).unwrap_or("llama3.2"),
        "wikiPack": manifest.get("wikiPack").and_then(|value| value.as_str()).unwrap_or("wikipedia_en_simple_all"),
        "mapRegion": manifest.get("mapRegion").and_then(|value| value.as_str()).unwrap_or("world-low"),
        "maps": maps
    }))
}

/// Turns a map position into the lookup for one tile, or `None` outside the map.
/// MBTiles counts rows from the south, web maps from the north.
fn tile_query(zoom: u32, x: u32, y: u32) -> Option<String> {
    let size = 1u32.checked_shl(zoom).filter(|_| zoom <= 22)?;
    if x >= size || y >= size {
        return None;
    }
    let row = size - 1 - y;
    Some(format!(
        "select hex(tile_data) from tiles where zoom_level={zoom} and tile_column={x} and tile_row={row} limit 1;"
    ))
}

fn decode_hex(hex: &str) -> Option<Vec<u8>> {
    if !hex.len().is_multiple_of(2) {
        return None;
    }
    (0..hex.len())
        .step_by(2)
        .map(|i| {
            hex.get(i..i + 2)
                .and_then(|pair| u8::from_str_radix(pair, 16).ok())
        })
        .collect()
}

/// One image tile of an installed map as raw bytes; empty when the map has no
/// tile there.
#[tauri::command]
pub async fn read_map_tile(
    path: String,
    zoom: u32,
    x: u32,
    y: u32,
) -> Result<tauri::ipc::Response, String> {
    let maps_dir = offline_pack_dir()
        .join("maps")
        .canonicalize()
        .map_err(|_| "No maps are installed".to_string())?;
    let file = PathBuf::from(&path)
        .canonicalize()
        .map_err(|e| e.to_string())?;
    if !file.starts_with(&maps_dir) {
        return Err("Only maps from the offline pack can be opened".to_string());
    }
    let bytes = tile_query(zoom, x, y)
        .and_then(|query| sqlite3_query(&file, &query))
        .and_then(|hex| decode_hex(&hex))
        .unwrap_or_default();
    if bytes.starts_with(&[0x1f, 0x8b]) {
        return Err("This is a vector map. Install a raster (PNG or JPEG) MBTiles file.".into());
    }
    Ok(tauri::ipc::Response::new(bytes))
}

#[cfg(test)]
mod tests {
    use super::{decode_hex, tile_query};

    #[test]
    fn tile_rows_are_flipped_and_kept_inside_the_map() {
        let query = tile_query(3, 4, 2).unwrap();
        assert!(
            query.contains("zoom_level=3 and tile_column=4 and tile_row=5"),
            "{query}"
        );
        assert_eq!(tile_query(3, 8, 0), None);
        assert_eq!(tile_query(3, 0, 8), None);
        assert_eq!(tile_query(40, 0, 0), None);
    }

    #[test]
    fn tile_bytes_survive_the_hex_round_trip() {
        assert_eq!(decode_hex("89504E47"), Some(vec![0x89, b'P', b'N', b'G']));
        assert_eq!(decode_hex(""), Some(vec![]));
        assert_eq!(decode_hex("ABC"), None);
        assert_eq!(decode_hex("zz"), None);
    }
}
