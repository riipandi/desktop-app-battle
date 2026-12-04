//! cpui-bench: the desktop-app-battle test app, built with CPUI.

mod about;
mod alerts;
mod app;
mod charts;
mod charts_ui;
mod cli;
mod cmd;
mod crash;
mod data;
mod db;
mod editor;
mod editor_ui;
mod files;
mod files_ui;
mod fonts;
mod grid;
mod hotkey;
mod http;
mod images;
mod import;
mod layout_ui;
mod markdown;
mod menu;
mod metrics;
mod platform;
mod router;
mod scenario;
mod term_input;
mod terminal;
mod terminal_ui;
mod theme;
mod tray;
mod tray_anim;
mod update;
mod webview;
mod webview_ui;
mod work;

#[cfg(test)]
mod tests;

use std::io::Write;

pub fn flush_stdout() {
    let _ = std::io::stdout().flush();
}

fn main() {
    metrics::mark_main_entry();
    let config = match cli::parse(std::env::args().skip(1)) {
        Ok(config) => config,
        Err(error) => {
            eprintln!("cpui-bench: {error}");
            std::process::exit(2);
        }
    };
    println!("PID={}", std::process::id());
    flush_stdout();
    #[cfg(feature = "hot-reload")]
    dioxus_devtools::connect_subsecond();
    let keymap = match load_keymap(&config) {
        Ok(keymap) => keymap,
        Err(error) => {
            eprintln!("cpui-bench: {error}");
            std::process::exit(2);
        }
    };
    crash::install_hook();
    let options = app::main_options(&config, &keymap);
    if let Err(error) = cpui::run(options, app::Bench::new(config, keymap)) {
        eprintln!("cpui-bench: {error}");
        std::process::exit(1);
    }
}

/// Default bindings, with `--keymap=<file.json>` applied on top.
fn load_keymap(config: &cli::Config) -> Result<cpui::Keymap, String> {
    let Some(path) = &config.keymap else {
        return Ok(cmd::default_keymap());
    };
    let json = std::fs::read_to_string(path)
        .map_err(|error| format!("cannot read keymap {}: {error}", path.display()))?;
    let (keymap, problems) = cmd::keymap_from_json(&json)?;
    for problem in problems {
        eprintln!("cpui-bench: keymap: {problem}");
    }
    Ok(keymap)
}
