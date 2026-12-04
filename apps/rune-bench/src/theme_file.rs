//! `--theme-file=<file.json>`: design tokens read from a file and read again when it changes.
//! Rune has no file watcher, so this is `notify` (FSEvents on macOS) posting the parsed tokens to
//! the UI thread with `AppHandle::update`.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use notify::{RecursiveMode, Watcher as _};
use rune::AppHandle;

use crate::app::State;
use crate::theme::{self, Tokens};

/// Keeps the watcher alive for the life of the app (a second `watch` replaces the first).
static WATCHER: Mutex<Option<notify::RecommendedWatcher>> = Mutex::new(None);

/// Reads and parses a theme file.
pub fn load(path: &Path) -> Result<Tokens, String> {
    let json = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
    theme::parse(&json)
}

/// Watches `path` (through its directory, so an editor that replaces the file is seen) and
/// applies the file on every change. A file that does not parse is skipped and the previous
/// tokens stay; a half-written file is retried by the next event.
pub fn watch(path: PathBuf, handle: AppHandle<State>) -> notify::Result<()> {
    let name = path.file_name().map(ToOwned::to_owned);
    let directory = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."))
        .to_path_buf();
    let file = path.clone();
    let mut watcher = notify::recommended_watcher(move |event: notify::Result<notify::Event>| {
        let Ok(event) = event else { return };
        if !event
            .paths
            .iter()
            .any(|changed| changed.file_name() == name.as_deref())
        {
            return;
        }
        match load(&file) {
            Ok(tokens) => {
                let tokens = Arc::new(tokens);
                handle.update(move |s, tx| {
                    tx.instant();
                    s.apply_file_theme(tokens, tx);
                });
            }
            // A removed or replaced file is not an error; the next event reads the new one.
            Err(_) if !file.exists() => {}
            Err(e) => eprintln!("rune-bench: theme file {}: {e}", file.display()),
        }
    })?;
    watcher.watch(&directory, RecursiveMode::NonRecursive)?;
    *WATCHER.lock().unwrap_or_else(|e| e.into_inner()) = Some(watcher);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn load_reads_tokens_and_reports_errors() {
        let dir = std::env::temp_dir().join(format!("rune-bench-theme-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("dir");
        let file = dir.join("t.json");
        std::fs::write(&file, theme::HIGH_CONTRAST).expect("write");
        assert!(load(&file).expect("valid").dark);
        std::fs::write(&file, "{ not json").expect("write");
        assert!(load(&file).is_err());
        assert!(load(&dir.join("missing.json")).is_err());
    }
}
