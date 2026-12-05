//! `<data>/settings.json`: the one setting the app keeps, `{"keep_running": bool}` (Keep Running
//! When Closed). Other keys in the file are kept when it is written. A missing file means off; a
//! broken one means off and a warning in the log.

use std::path::{Path, PathBuf};

use serde_json::{Map, Value};

/// `settings.json` in the data folder (none in unit tests, which never touch the real folder).
pub fn path() -> Option<PathBuf> {
    crate::FOLDERS.get().map(|p| p.data.join("settings.json"))
}

fn read_object(file: &Path) -> Result<Map<String, Value>, String> {
    let text = match std::fs::read_to_string(file) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Map::new()),
        Err(e) => return Err(e.to_string()),
    };
    match serde_json::from_str(&text) {
        Ok(Value::Object(map)) => Ok(map),
        Ok(_) => Err("not a JSON object".into()),
        Err(e) => Err(e.to_string()),
    }
}

/// The saved Keep Running When Closed setting.
pub fn read_keep_running(file: &Path) -> bool {
    match read_object(file) {
        Ok(map) => map.get("keep_running").and_then(Value::as_bool) == Some(true),
        Err(e) => {
            log::warn!("settings {}: {e}; keep running is off", file.display());
            false
        }
    }
}

/// Saves the setting, keeping the other keys. A broken file is replaced.
pub fn write_keep_running(file: &Path, on: bool) -> Result<(), String> {
    let mut map = read_object(file).unwrap_or_default();
    map.insert("keep_running".into(), Value::Bool(on));
    let text = serde_json::to_string_pretty(&map).map_err(|e| e.to_string())?;
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    std::fs::write(file, text + "\n").map_err(|e| e.to_string())
}
