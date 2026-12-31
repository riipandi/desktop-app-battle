//! cpui-bench: the desktop-app-battle test app, built with CPUI.

mod about;
mod alerts;
mod app;
mod app_log;
mod charts;
mod charts_ui;
mod cli;
mod cmd;
mod crash;
mod data;
mod db;
mod dock;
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
mod instance;
mod keychain;
mod launch_events;
mod layout_ui;
mod links;
mod login;
mod markdown;
mod menu;
mod metrics;
mod motion;
mod platform;
mod router;
mod scatter_view;
mod scenario;
mod scrollbar;
mod settings;
mod swipe;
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
mod workload;

#[cfg(test)]
mod tests;

use std::io::Write;

pub fn flush_stdout() {
    let _ = std::io::stdout().flush();
}

fn main() {
    metrics::mark_main_entry();
    let mut config = match cli::parse(std::env::args().skip(1)) {
        Ok(config) => config,
        Err(error) => {
            eprintln!("cpui-bench: {error}");
            std::process::exit(2);
        }
    };
    println!("PID={}", std::process::id());
    flush_stdout();
    // The update flow has no window: it replaces this bundle, reports, and relaunches.
    if config.scenario == Some(cli::Scenario::UpdateInstall) {
        let Some(url) = &config.update_url else {
            eprintln!("cpui-bench: --scenario=update-install needs --update-url=<url>");
            std::process::exit(2);
        };
        let pubkey = config.update_pubkey.as_deref().unwrap_or_default();
        std::process::exit(update::run_install_scenario(url, pubkey));
    }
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
    let paths = start_logging();
    // Without --db the app opens the database `make install-data` put in its data folder.
    // Scenarios keep their own rules (they run on placeholder rows without a database).
    config.keep_running |= settings::load_keep_running(&paths.data);
    config.data_dir = Some(paths.data.clone());
    let default_db = paths.data.join("battle.db");
    if config.db.is_none() && config.scenario.is_none() && default_db.is_file() {
        config.db = Some(default_db);
    }
    if config.single_instance() && !claim_instance(&config) {
        return;
    }
    let options = app::main_options(&config, &keymap);
    if let Err(error) = cpui::run(options, app::Bench::new(config, keymap)) {
        eprintln!("cpui-bench: {error}");
        std::process::exit(1);
    }
}

/// Resolves the data and log folders and starts the file logger (cpui has no folder API or
/// logger, so there is no `builtin`). A failure is reported once and the app runs without a file.
fn start_logging() -> app_log::AppPaths {
    let paths = app_log::resolve("dev.battle.cpui", None);
    editor::set_data_dir(paths.data.clone());
    match app_log::init(&paths, "cpui-bench", "cpui_bench") {
        Ok(_) => log::info!(
            "start: cpui-bench {} on {}, pid {}, args {:?}, data {}, logs {}",
            about::version(),
            about::framework_label(),
            std::process::id(),
            std::env::args().skip(1).collect::<Vec<_>>(),
            paths.data.display(),
            paths.logs.display()
        ),
        Err(error) => eprintln!("cpui-bench: file log unavailable: {error}"),
    }
    paths
}

/// Single instance: becomes the running instance (true), or tells the one that runs to come
/// forward, with the link given on the command line, and returns false.
fn claim_instance(config: &cli::Config) -> bool {
    let line = match &config.open_url {
        Some(url) if instance::parse_link(url).is_some() => format!("open {url}"),
        _ => "focus".to_string(),
    };
    match instance::claim(&instance::socket_path(), std::slice::from_ref(&line)) {
        Ok(instance::Claim::Second) => {
            // The system may have started this copy for a link or a file: pass it on.
            let opened: Vec<String> = launch_events::take()
                .into_iter()
                .map(|item| match item.path {
                    Some(path) => format!("file {path}"),
                    None => format!("open {}", item.url),
                })
                .collect();
            if !opened.is_empty()
                && let Err(error) = instance::claim(&instance::socket_path(), &opened)
            {
                log::warn!("cannot pass on {opened:?}: {error}");
            }
            println!("INSTANCE=running: asked it to come forward");
            flush_stdout();
            false
        }
        Ok(instance::Claim::First(listener)) => {
            // Registered before the event loop starts so a link that launched the app is kept.
            links::install();
            instance::serve(listener);
            if line.starts_with("open ") {
                instance::push(line);
            }
            true
        }
        Err(error) => {
            eprintln!("cpui-bench: single instance unavailable: {error}");
            true
        }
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
