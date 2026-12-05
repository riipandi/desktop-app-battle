# App skeleton

How the existing bench apps are put together, so a new one has the same shape and the same
startup contract. The module names differ per app; the responsibilities do not. When in doubt,
read the same file in `apps/gpui-bench/src/` (the most conventional structure) and match it.

## Startup order

The order matters: scripts time from process start and read stdout line by line.

1. Record the earliest timestamp available (process age if the framework or OS gives it).
2. Parse the command line. On an error, print `<key>-bench: <message>` to stderr and exit 2.
3. Print `PID=<pid>` and flush stdout.
4. Install the crash hook (panic on a background thread must not kill the UI), then
   `app_log::init` with the folders from `app_log::resolve("dev.battle.<key>", builtin)`, so the
   log's panic hook chains to the crash hook.
5. Without `--db`, and only for an interactive run or a `--state` run, use `<data>/battle.db` if it
   exists. Scenarios and `--exit-after-first-frame` keep exactly the paths they were given.
6. Handle the window-less `--scenario=update-install` (download, verify, install, print the JSON
   line, relaunch) before starting the UI.
7. Load settings (`<data>/settings.json`: `keep_running`), the keymap (`--keymap`), and the theme.
8. Start the app: main window, tray, menus, global hotkey, single-instance and deep-link handlers.
9. On every window open, print `WINDOW_ID=<CGWindowID> NAME=<name>`.
10. On the first presented frame: with `--exit-after-first-frame`, print `FIRST_FRAME_MS=<n>` and
    exit; with `--state`, reach the state and print `STATE_READY`; with `--scenario`, start the
    scenario.

## Responsibilities and where the existing apps keep them

| Responsibility                                            | GPUI file                         | CPUI file                           | Rune file                   |
| --------------------------------------------------------- | --------------------------------- | ----------------------------------- | --------------------------- |
| Entry, startup order                                      | `main.rs`                         | `main.rs`                           | `main.rs`                   |
| CLI flags                                                 | `main.rs`                         | `cli.rs`                            | `main.rs`, `app.rs`         |
| Scenarios and the JSON line                               | `scenario.rs`, `bench.rs`         | `scenario.rs`, `metrics.rs`         | `bench*.rs`                 |
| App state, routing                                        | `ui.rs`, `router.rs`, `routes.rs` | `app.rs`, `router.rs`               | `app.rs`, `router.rs`       |
| Data grid                                                 | `grid.rs`                         | `grid.rs`                           | `ui.rs`                     |
| SQLite worker                                             | `db.rs`, `ops.rs`                 | `db.rs`, `work.rs`                  | `db.rs`                     |
| HTTP                                                      | `net.rs`                          | `http.rs`                           | `http.rs`                   |
| Update check and install                                  | `net.rs`, `ops.rs`                | `update.rs`                         | `update.rs`                 |
| Tray, tray animation                                      | `tray.rs`                         | `tray.rs`, `tray_anim.rs`           | `tray.rs`                   |
| Menus, shortcuts, keymap                                  | `actions.rs`                      | `menu.rs`, `cmd.rs`                 | `app.rs`, `keymap.rs`       |
| Platform code (objc2)                                     | `platform.rs`                     | `platform.rs`                       | `platform.rs`, `interop.rs` |
| Settings file                                             | `settings.rs`                     | `settings.rs`                       | `settings.rs`               |
| Logging and folders (shared copy)                         | `app_log.rs`                      | `app_log.rs`                        | `app_log.rs`                |
| Terminal key encoder (shared copy)                        | `term_input.rs`                   | `term_input.rs`                     | `term_input.rs`             |
| Crash hook                                                | `crash.rs`                        | `crash.rs`                          | `crash.rs`                  |
| Theme tokens, theme file reload                           | `theme.rs`, `theme_file.rs`       | `theme.rs`                          | `theme.rs`, `theme_file.rs` |
| Motion tokens, Reduce Motion                              | `motion.rs`                       | `motion.rs`                         | `motion.rs`                 |
| Editor, files, charts, terminal, web view, images, layout | one file each                     | one file each (`*_ui.rs` for views) | one file each               |
| Tests                                                     | `tests.rs`                        | `tests.rs`                          | `tests.rs`                  |

## Background work pattern

Every app runs SQLite, HTTP, file parsing, sorting, and the terminal PTY off the UI thread and
pushes results back. Use the framework's own mechanism if it has one (record which in the research
note), otherwise a thread plus a channel plus a wake call. Never block the UI thread on I/O; the
`*-responsiveness` scenarios measure exactly that.

## Measurement hooks

- "Visible" times stop at the first presented frame that shows the result. Use the framework's
  present callback if it has one; otherwise the next display refresh after the draw, and say in
  the JSON `notes` that it is a lower bound (as CPUI does, KI-140).
- Frame-time fields come from presented frames, not from draw calls.
- A measurement hook must be active only during its scenario: a hook that wakes the app every
  frame in every run broke Rune's idle numbers once (KI-133).

## Files outside the app that need the new key

See the wiring table in the skill (step 3). Run `grep -rn "rune cpui gpui\|gpui)" scripts Makefile`
to find them, because the list grows.
