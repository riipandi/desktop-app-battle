//! The app's saved settings: `<data>/settings.json`, a JSON object. Only `keep_running` is used;
//! other keys in the file are kept when it is written.

use std::path::{Path, PathBuf};

use serde_json::{Map, Value};

const KEY: &str = "keep_running";

pub fn path(data_dir: &Path) -> PathBuf {
    data_dir.join("settings.json")
}

/// The saved "Keep Running When Closed" value. A missing, unreadable or broken file means off;
/// a broken one is logged.
pub fn load_keep_running(data_dir: &Path) -> bool {
    let file = path(data_dir);
    let Ok(text) = std::fs::read_to_string(&file) else {
        return false;
    };
    match serde_json::from_str::<Value>(&text) {
        Ok(Value::Object(map)) => map.get(KEY).and_then(Value::as_bool).unwrap_or(false),
        Ok(_) | Err(_) => {
            log::warn!(
                "{} is not a JSON object: keep running is off",
                file.display()
            );
            false
        }
    }
}

/// Writes `keep_running`, keeping the other keys of a readable file (a broken file is replaced).
pub fn save_keep_running(data_dir: &Path, on: bool) -> std::io::Result<()> {
    let file = path(data_dir);
    let mut map = match std::fs::read_to_string(&file).map(|t| serde_json::from_str::<Value>(&t)) {
        Ok(Ok(Value::Object(map))) => map,
        _ => Map::new(),
    };
    map.insert(KEY.into(), Value::Bool(on));
    let json = serde_json::to_string_pretty(&Value::Object(map))?;
    std::fs::create_dir_all(data_dir)?;
    let temp = file.with_extension("json.tmp");
    std::fs::write(&temp, json + "\n")?;
    std::fs::rename(temp, file)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("cpui-settings-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn missing_or_broken_files_mean_off() {
        let dir = temp("broken");
        assert!(!load_keep_running(&dir));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(path(&dir), "{ not json").unwrap();
        assert!(!load_keep_running(&dir));
        std::fs::write(path(&dir), "[true]").unwrap();
        assert!(!load_keep_running(&dir));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn writes_and_reads_back_and_keeps_other_keys() {
        let dir = temp("rw");
        save_keep_running(&dir, true).unwrap();
        assert!(load_keep_running(&dir));
        std::fs::write(path(&dir), r#"{"other": 7, "keep_running": true}"#).unwrap();
        save_keep_running(&dir, false).unwrap();
        assert!(!load_keep_running(&dir));
        let text = std::fs::read_to_string(path(&dir)).unwrap();
        let value: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(value["other"], 7);
        assert_eq!(value["keep_running"], false);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
