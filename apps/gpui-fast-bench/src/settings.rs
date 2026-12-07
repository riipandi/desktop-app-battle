//! Settings kept between launches: `<data>/settings.json`, an object with one key we own,
//! `keep_running`. Other keys in the file are kept when it is written.

use std::path::{Path, PathBuf};

use serde_json::{Map, Value};

pub fn path(data: &Path) -> PathBuf {
    data.join("settings.json")
}

/// The saved value. A missing file means off; a broken one means off and a warning.
pub fn read_keep_running(path: &Path) -> bool {
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return false,
        Err(error) => {
            log::warn!("settings {}: {error}; keep running is off", path.display());
            return false;
        }
    };
    match serde_json::from_str::<Value>(&text) {
        Ok(Value::Object(map)) => map.get("keep_running").and_then(Value::as_bool) == Some(true),
        Ok(_) => {
            log::warn!(
                "settings {}: not a JSON object; keep running is off",
                path.display()
            );
            false
        }
        Err(error) => {
            log::warn!("settings {}: {error}; keep running is off", path.display());
            false
        }
    }
}

/// Saves the value and keeps every other key. A broken file is replaced.
pub fn write_keep_running(path: &Path, on: bool) -> std::io::Result<()> {
    let mut map = match std::fs::read_to_string(path)
        .ok()
        .and_then(|text| serde_json::from_str::<Value>(&text).ok())
    {
        Some(Value::Object(map)) => map,
        _ => Map::new(),
    };
    map.insert("keep_running".into(), Value::Bool(on));
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let text = serde_json::to_string_pretty(&Value::Object(map)).map_err(std::io::Error::other)?;
    std::fs::write(path, text + "\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("gpui-fast-bench-settings-{name}"));
        std::fs::remove_dir_all(&dir).ok();
        std::fs::create_dir_all(&dir).expect("temp dir");
        dir
    }

    #[test]
    fn missing_and_broken_files_mean_off() {
        let dir = temp("missing");
        let file = path(&dir);
        assert!(!read_keep_running(&file));
        std::fs::write(&file, "{ not json").expect("write");
        assert!(!read_keep_running(&file));
        std::fs::write(&file, "[true]").expect("write");
        assert!(!read_keep_running(&file));
    }

    #[test]
    fn write_then_read_keeps_other_keys() {
        let dir = temp("roundtrip");
        let file = path(&dir);
        std::fs::write(&file, r#"{"theme": "dark", "keep_running": false}"#).expect("write");
        write_keep_running(&file, true).expect("write");
        assert!(read_keep_running(&file));
        let saved: Value = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
        assert_eq!(saved["theme"], "dark");
        assert_eq!(saved["keep_running"], true);
        write_keep_running(&file, false).expect("write");
        assert!(!read_keep_running(&file));
    }
}
