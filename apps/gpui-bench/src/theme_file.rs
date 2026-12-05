//! `--theme-file=<file.json>`: design tokens loaded from a file and reloaded when it changes.
//! The watcher is `notify` (FSEvents on macOS); GPUI 0.2.2 has no file watching of its own.

use std::path::{Path, PathBuf};

use gpui::{App, BorrowAppContext as _, Global};
use notify::{RecursiveMode, Watcher as _};

use crate::actions::{UiState, apply_menus};
use crate::theme::{self, Theme};

/// Keeps the watcher alive for the life of the app.
struct ThemeWatcher(#[allow(dead_code)] notify::RecommendedWatcher);

impl Global for ThemeWatcher {}

/// Reads and parses a theme file.
pub fn load_file(path: &Path) -> Result<Theme, String> {
    let json = std::fs::read_to_string(path).map_err(|error| error.to_string())?;
    theme::parse(&json)
}

/// Makes `theme` the active theme and redraws every window.
pub fn apply(cx: &mut App, theme: Theme) {
    cx.update_global::<UiState, _>(|state, _| state.file_theme = Some(theme));
    apply_menus(cx);
    cx.refresh_windows();
}

/// Watches `path` (through its directory, so editors that replace the file are seen) and
/// applies the file on every change. A file that does not parse is skipped and the previous
/// tokens stay; a half-written file is retried by the next event. `applied` receives a message
/// after each reload (the `theme-switch` scenario waits on it).
pub fn watch(
    cx: &mut App,
    path: PathBuf,
    applied: Option<async_channel::Sender<()>>,
) -> notify::Result<()> {
    let (sender, receiver) = async_channel::unbounded();
    let name = path.file_name().map(ToOwned::to_owned);
    let directory = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or(Path::new("."))
        .to_path_buf();
    let mut watcher = notify::recommended_watcher(move |event: notify::Result<notify::Event>| {
        if let Ok(event) = event
            && event
                .paths
                .iter()
                .any(|changed| changed.file_name() == name.as_deref())
        {
            sender.try_send(()).ok();
        }
    })?;
    watcher.watch(&directory, RecursiveMode::NonRecursive)?;
    cx.set_global(ThemeWatcher(watcher));
    cx.spawn(async move |cx| {
        while receiver.recv().await.is_ok() {
            match load_file(&path) {
                Ok(theme) => {
                    if cx.update(|cx| apply(cx, theme)).is_err() {
                        break;
                    }
                    if let Some(applied) = &applied {
                        applied.try_send(()).ok();
                    }
                }
                Err(error) => log::warn!("theme file {}: {error}", path.display()),
            }
        }
    })
    .detach();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn load_file_reads_tokens_and_reports_errors() {
        let dir = std::env::temp_dir().join(format!("gpui-bench-theme-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("dir");
        let file = dir.join("t.json");
        std::fs::write(&file, theme::HIGH_CONTRAST_JSON).expect("write");
        assert!(load_file(&file).expect("valid").is_dark_theme());
        std::fs::write(&file, "{ not json").expect("write");
        assert!(load_file(&file).is_err());
        assert!(load_file(&dir.join("missing.json")).is_err());
    }
}
