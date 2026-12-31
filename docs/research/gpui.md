# GPUI (key: `gpui`)

Research date: 2026-12-04. Source: sparse clone of `zed-industries/zed` in `vendor/gpui`
(paths below are relative to `vendor/gpui/`, which holds `crates/gpui`, `crates/gpui_macos`, and
related crates, plus `script/`). Nothing was built or run: build behavior is marked "unverified"
where it was not read from source.

## Bump to crates.io 0.3.0 (2026-12-30)

The bench app pins `gpui = "=0.3.0"` and `gpui_platform = "=0.3.0"`. The entry point is
`gpui_platform::application()`. `open_window` returns a task, so tests open windows through
`open_window_then` and do not `block_on`.

Adopted from 0.3.0: native menu checkmarks and `disabled`, `App::set_activation_policy`,
AccessKit roles and `aria_label` on the main window (KI-053 is now a partial gap, like
GPUI Fast), `ScrollEvent` / `on_scroll`. Still missing: a context-menu widget (KI-013).
0.3.0 also has pinch, tooltip, system notifications and `start_external_drag`; those are
not adopted in this bump.

Each code comment that said "GPUI 0.2.2 has no ..." was then checked against the 0.3.0 source.
Paths are in `~/.cargo/registry/src/*/`. These claims no longer hold; apart from the test, the app
still uses its own code:

| API in 0.3.0                                                  | Evidence                                                  | The app today                                 |
| ------------------------------------------------------------- | --------------------------------------------------------- | --------------------------------------------- |
| Test platform answers the open panel                          | `gpui-0.3.0/src/app/test_context.rs:419`                  | adopted, the import dialog test runs (KI-082) |
| `App::show_system_notification` (needs an app bundle)         | `gpui_platform_macos-0.3.0/src/system_notifications.rs:1` | `notify-rust` (KI-088)                        |
| `Window::set_native_titlebar_visibility`                      | `gpui-0.3.0/src/window.rs:3750`                           | `objc2` hides the traffic lights              |
| `Window::start_window_move` works on macOS                    | `gpui_platform_macos-0.3.0/src/window.rs:2460`            | `objc2` starts the drag                       |
| `Window::refresh_interval`                                    | `gpui-0.3.0/src/window.rs:3522`                           | measured from frame callbacks (KI-028)        |
| `Window::dispatch_event`, `dispatch_keystroke` are public     | `gpui-0.3.0/src/window.rs:6605`, `:6563`                  | scenarios call the handlers (KI-108)          |
| Strokes are kept as curves, not a `u16`-indexed mesh          | `gpui-0.3.0/src/path_builder.rs:284`                      | series still drawn in pieces of 1,500 points  |
| `NativeView` composites an `NSView` beneath GPUI content      | `gpui-0.3.0/src/window/native_view.rs:77`                 | `wry` child view on top (KI-113)              |
| `App::reduce_motion` (a flag; does not read the system's)     | `gpui-0.3.0/src/app.rs:1518`                              | `NSWorkspace` through `objc2` (KI-092)        |
| `App::write_credentials` (Keychain, keyed by URL)             | `gpui-0.3.0/src/app.rs:2161`                              | `security-framework` (KI-116)                 |

Not there in 0.3.0 either: context menu, table, Markdown, editor, highlighter, router, web view,
scrollbar element, app folders, logger, crash reporter, file watching, file-type filter in the
panels, right-to-left layout, Dock badge, single instance, login item.

The sections below still describe the 0.2.2 pin unless a later section says otherwise.

## Summary

| Area            | Verdict                                                  | Short evidence                                                                                                                                                                    |
| --------------- | -------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Multi-window    | yes (partial for parent/child)                           | `cx.open_window` + `WindowKind::{Normal,PopUp,Floating}` in 0.2.2 (`Dialog` only on main). No `parent` field. Verified: 5 floating children, closed with the main window by hand. |
| System tray     | no (not built in)                                        | No tray/status-item code. `tray-icon 0.28` created inside the run closure works on macOS (icon visible in the menu bar, screenshot taken).                                        |
| Tray-only mode  | partial (objc2, no API in 0.2.2)                         | Activation policy flips at runtime (verified by readback); focus on "Show" in Accessory mode not working under scripting (KI-044).                                                |
| Dynamic tray    | yes (through `tray-icon`, built by hand)                 | 10 fps template animation, title text, tooltip, 2 s badge; 10 % CPU of one core over 60 s (`tray-anim`).                                                                          |
| About window    | built by hand; standard panel via objc2                  | `about.rs`; one instance, Esc and Cmd+W close, Opt+click gives the standard panel.                                                                                                |
| Packaging       | partial (no generic tool)                                | Only Zed's own scripts (`script/bundle-mac`, `bundle-linux`, `bundle-windows.ps1`). GPUI has no bundler or auto-update.                                                           |
| Background work | yes                                                      | `cx.background_spawn` / `cx.spawn` with `WeakEntity::update`. Optional `gpui_tokio` bridge.                                                                                       |
| Platforms       | macOS, Windows, Linux (X11+Wayland), also web/iOS crates | `crates/gpui_platform/Cargo.toml:41-71`                                                                                                                                           |
| Maturity        | pre-1.0, very active, API churn                          | README says "pre-1.0. There will often be breaking changes" (`crates/gpui/README.md:5`)                                                                                           |

Key finding for pinning: only crates.io `gpui 0.2.2` is usable as a normal dependency. The current
`main` has a different layout (`gpui_platform`, `gpui_macos`, ...) that is not published. See
"Version/commit".

## Version/commit

Decision (user): the bench app uses the crates.io release `gpui = "=0.2.2"` (published 2025-10-22,
the only recent release; no newer GPUI exists on crates.io). The earlier plan to pin zed `main`
(rev `e0c88ef2133859cfe0259df9db2b80570588cda4`) was dropped. Notes below that cite paths such as
`crates/gpui/src/...` were read from `vendor/gpui`, which is `main`, not 0.2.2; the bench app code
was written against the 0.2.2 source in `~/.cargo/registry/src/*/gpui-0.2.2`. Where main and 0.2.2
differ, the section says so.

- Dependency: `gpui = "=0.2.2"` (no `runtime_shaders`, see below); entry point
  `gpui::Application::new().run(|cx: &mut App| ...)` (`gpui-0.2.2/src/app.rs:132,174`).
- Switch to 0.2.2 cost: a stale `Cargo.lock` from the git attempt failed resolution
  (`failed to select a version for core-foundation`), fixed with `cargo generate-lockfile`. About 20
  call sites changed: `on_window_closed` has no window id, `track_scroll` takes the handle by value,
  `EntityInputHandler` lacks `set_selected_text_range`/`text_length_utf16`/
  `selection_bounds_for_range`, `Window::on_next_frame` does not wake the platform, and there is no
  `Window::refresh_interval`, no frame-rate limit options in `WindowOptions`, and no
  `gpui_platform`.
- Needs full Xcode with the Metal toolchain: `cargo build` failed in `gpui`'s `build.rs` with
  `error: cannot execute tool 'metal' due to missing Metal Toolchain`, with the hint
  `xcodebuild -downloadComponent MetalToolchain`. Fixed on 2026-12-04 (KI-003): the Metal toolchain
  is installed (`xcrun --find metal` works), so the app no longer uses `runtime_shaders` and shaders
  compile into the binary at build time. Earlier numbers in this note (about 1.2 s first launch,
  0.45-0.5 s later) were taken with `runtime_shaders`. After the change: `cargo build --release`
  from a warm cache took 1 min 2 s (the `gpui` build script now runs `metal`), the stripped binary
  grew from 12,142,096 to 12,208,288 bytes, and `FIRST_FRAME_MS` over 20 runs was median 250 ms (min
  229 ms) with the machine at load average 26 from other agents' builds. The preliminary run with
  `runtime_shaders` had a median of 219 ms on a quiet machine, so the two are not comparable;
  re-measure on a quiet machine before quoting a difference.
- `gpui` 0.2.2 depends on `gpui_http_client 0.2.2` (zed-reqwest); see "HTTP".
- Rust: toolchain is `stable` (`rustc 1.100.1` here); crate builds on edition 2024.

### What main (rev `e0c88ef`) adds over 0.2.2

From reading both trees (not run): `gpui_platform` crate and `gpui_platform::application()`;
`WindowKind::Dialog` (0.2.2 has `Normal`, `PopUp`, `Floating`);
`WindowOptions::inactive_frame_interval` / `low_power_frame_interval` / `thermal_frame_interval`;
`Window::refresh_interval` and display refresh queries; `on_next_frame` waking the platform;
`on_window_closed` passing the window id;
`EntityInputHandler::set_selected_text_range`/`text_length_utf16`; profiler feature
(`FrameTimingCollector`); `Window::notify_text_input_changed`; hot-reload hooks behind a cfg
(`gpui_hot_reload` in `app.rs`). Main is not published to crates.io; its dependencies are
`publish = false` workspace crates, so it can only be used as a git dependency.

## Multi-window

Verdict: **yes**, with a caveat: no explicit parent/child relation. Platform backends infer the
parent.

- API:
  `App::open_window(options: WindowOptions, build_root_view) -> anyhow::Result<WindowHandle<V>>`
  (`crates/gpui/src/app.rs:1773-1777`). It can be called from any `&mut App`, including inside event
  handlers (see `examples/window.rs`, buttons "Normal", "Popup", "Floating", "Dialog"). A window
  draws once before `open_window` returns (`crates/gpui/src/app.rs:1798-1803`).
- `WindowOptions` fields (`crates/gpui/src/platform.rs:2750-2835`): `window_bounds`
  (`Option<WindowBounds>`, `WindowBounds::Windowed(Bounds)`), `titlebar`, `focus`, `show`, `kind`,
  `is_movable`, `is_resizable`, `is_minimizable`, `display_id`, `window_background`, `app_id`,
  `window_min_size`, `window_decorations`, `icon` (X11 only), `tabbing_identifier`,
  `use_display_p3`, and frame-rate limits. There is **no `parent` field**.
- `WindowKind` (`crates/gpui/src/platform.rs:2988-3015`): `Normal`, `PopUp` (above all windows,
  alerts/popups), `AnchoredPopup(PopupOptions)` (parent-anchored menu-like popup, not supported on
  every platform), `Floating` ("appears on top of its parent window"), Wayland `LayerShell`, and
  `Dialog` ("on top of its parent window and blocks interaction with it until closed").
- How the parent is chosen, per platform (read from source):
  - macOS: `Dialog` becomes a native sheet attached to `NSApp.mainWindow` (or to its currently
    attached sheet, so repeated dialogs stack): `crates/gpui_macos/src/window.rs:1331-1345`. If
    there is no main window (for example the app is hidden), the window is created without a sheet
    parent (`if !main_window.is_null()`, line 1332). `Floating` is an `NSPanel` with
    `NSFloatingWindowLevel` (`window.rs:1081`, `1300-1303`): it floats above normal windows of the
    app, but it is not a child of a specific window, and nothing in this code closes it with the
    parent.
  - Windows: `Dialog` uses `GetActiveWindow()` as parent and disables it with
    `EnableWindow(parent, false)`, giving a modal window
    (`crates/gpui_windows/src/window.rs:468-477`).
  - Linux X11: `Dialog` registers as child of the parent and sets `_NET_WM_WINDOW_TYPE_DIALOG`
    (`crates/gpui_linux/src/linux/x11/window.rs:652-675`).
  - Linux Wayland: `Floating` and `Dialog` set the xdg toplevel parent; `Dialog` also uses
    `xdg_dialog` with `set_modal()` (`crates/gpui_linux/src/linux/wayland/window.rs:266-281`).
- Close with parent: not automatic. Build it manually: keep child `WindowHandle`s in the main view
  and call `handle.update(cx, |_, window, _| window.remove_window())` for each
  (`Window::remove_window`, `crates/gpui/src/window.rs:2973`) when the main window closes. Hooks:
  `App::on_window_closed(|cx, window_id| ...)` (`crates/gpui/src/app.rs:3120`),
  `Window::on_window_should_close` (`window.rs:7831`), `Entity::on_release`-style callbacks. The
  macOS `Dialog` sheet closes with its parent only in the sense that a sheet cannot outlive its
  window (not verified at runtime).
- Quit behavior: `QuitMode::Default` is `Explicit` on macOS and `LastWindowClosed` elsewhere
  (`crates/gpui/src/app.rs:529-539`); set it with `Application::with_quit_mode` (`app.rs:296`) or
  `App::set_quit_mode` (`app.rs:2346`). Needed for a tray app that keeps running with no window.
  That is `main`; gpui 0.2.2 has no `QuitMode` and its macOS platform has no
  `applicationShouldTerminateAfterLastWindowClosed` (searched `~/.cargo/registry` source), so the
  process stays alive after the last window closes and nothing extra is needed for a tray app. The
  bench app confirms it at runtime (below).
- Passing state between windows: entities are `Entity<T>` handles that can be cloned into another
  window's root view (`examples/move_entity_between_windows.rs`), or use `cx.set_global` /
  `Global` (`examples/set_menus.rs` uses a global). Subscriptions and `cx.emit` work across windows.
- Open/close of any window: `cx.windows()` (`app.rs:1715`), `cx.active_window()` (`app.rs:1732`).
- Hide/show a window: GPUI has no `Window::hide`/`show`. Available: `Window::minimize_window`
  (`window.rs:7596`), `Window::activate_window` (`window.rs:7586`), `WindowOptions::show = false` at
  creation, and `App::hide()` (macOS `NSApplication.hide`, `crates/gpui_macos/src/platform.rs:697`).
  `App::hide` is a no-op on Windows (`crates/gpui_windows/src/platform.rs:714`) and ignored on Linux
  (`crates/gpui_linux/src/linux/platform.rs:762-764`). Tray "Hide" therefore works only on macOS
  without extra code; otherwise use minimize (partial).
- Bench implication: for "open child up to 5 times from the main window", `Dialog` on macOS stacks
  sheets and blocks the main window (so the button cannot be pressed again). Use
  `WindowKind::Floating` for the 5 repeatable children (always above normal windows) and optionally
  one `Dialog` to demo modal. Record that "close with parent" is hand-coded.

## System tray

Verdict: **no, not built in** (gpui has no tray API). Use the external `tray-icon` crate.

- Evidence of absence: case-insensitive search for `tray`, `statusitem`, `NSStatusBar` in the cloned
  `crates/gpui`, `crates/gpui_macos`, `crates/gpui_linux`, `crates/gpui_windows`,
  `crates/gpui_platform` returned nothing relevant (the only hit for "tray" was an unrelated comment
  in `crates/gpui_windows/src/events.rs:1361`). The `Platform` trait offers app menu bar
  (`set_menus`, `crates/gpui/src/platform.rs:529`), Dock menu (`set_dock_menu`, `platform.rs:534`),
  and `set_activation_policy` (`platform.rs:417`), but no status item.
- `tray-icon` (Tauri project): crates.io `0.28.0` (2026-12-03), license `MIT OR Apache-2.0`,
  `rust_version 1.92` (<https://crates.io/api/v1/crates/tray-icon>); repo `tauri-apps/tray-icon`,
  Apache-2.0, pushed 2026-12-03 (`gh api repos/tauri-apps/tray-icon`). Its README states: "On macOS,
  an event loop must be running on the main thread so you also need to create the tray icon on the
  main thread"; on Windows and Linux AppIndicator "an event loop must be running on the thread";
  events come from `TrayIconEvent::receiver()` / `MenuEvent::receiver()` or `set_event_handler`
  (<https://raw.githubusercontent.com/tauri-apps/tray-icon/dev/README.md>). Linux default backend
  needs GTK3 + libappindicator (or libayatana), or the `ksni` backend.
- Compatibility with GPUI's event loop on macOS (reasoned from source, **not tested**):
  - GPUI runs the standard `[NSApp run]` (`crates/gpui_macos/src/platform.rs:566-568`), and the
    closure passed to `Application::run` is called from `applicationDidFinishLaunching`
    (`platform.rs:1360-1391`, `finish_launching.take()`) on the main thread. So creating the
    `TrayIcon` inside that closure satisfies tray-icon's requirement (main thread, event loop
    running).
  - Events: call `MenuEvent::set_event_handler(Some(move |e| tx.try_send(e)))` /
    `TrayIconEvent::set_event_handler(...)` with an `async_channel`/`futures` channel sender, then
    in GPUI
    `cx.spawn(async move |cx| { while let Ok(ev) = rx.recv().await { ... } })` with
    `cx.update(|cx| handle(ev, cx))` inside the loop
    and `.detach()` it. Waking works because futures spawned with `cx.spawn` run on the foreground
    executor, driven by the platform dispatcher (`crates/gpui/src/executor.rs:378`). Alternative:
    poll `MenuEvent::receiver()` from a timer task (wastes idle CPU, avoid).
  - The `TrayIcon` must be kept alive (store it in a `Global` or a struct held by the app; dropping
    it removes the icon) and only touched from the main thread (it is not `Send`).
  - Tray menu items: Show (activate app + `window.activate_window()`; on macOS also
    `cx.activate(true)`), Hide (`cx.hide()` on macOS, `minimize_window` elsewhere), Open child (call
    the same function as the button), Quit (`cx.quit()`, `crates/gpui/src/app.rs:1457`). Dynamic
    icon/menu: `TrayIcon::set_icon`, `set_menu`, `MenuItem::set_text` from tray-icon (API names from
    tray-icon docs, unverified here).
  - With `QuitMode::Explicit` (macOS default) the app survives closing the last window, which fits a
    tray app.
  - Menu-bar-only mode: on `main`, `App::set_activation_policy(ActivationPolicy::Accessory)` hides
    the Dock icon while windows still work (`crates/gpui/src/app.rs:2358`, `platform.rs:160-173`).
    It is not in 0.2.2 (the activation policy is set to Regular at launch,
    `gpui-0.2.2/src/platform/mac/platform.rs:1390`); the bench app calls `NSApplication` through
    `objc2`, see "Tray-only mode".
  - Windows and Linux: unverified. tray-icon on Windows needs a Win32 message loop on that thread;
    GPUI runs its own Win32 loop on the main thread (`crates/gpui_windows`), which is probably
    enough, but this was not checked. On Linux GTK/AppIndicator needs a GTK loop, which GPUI does
    not run (it uses calloop with X11/Wayland), so use tray-icon's `ksni` backend there
    (unverified).
- No known GPUI+tray-icon example in the cloned repo. A GitHub code search was attempted
  (`gh search code`) but returned nothing usable; treat third-party examples as unverified.

## Packaging & distribution

Verdict: **partial / no generic tooling**. GPUI is a library; there is no official bundler,
installer generator, or updater for GPUI apps. Only Zed's own release scripts exist and can be cited
or copied.

- macOS `.app` + `.dmg` (Zed): `script/bundle-mac`
  - Uses a forked `cargo-bundle` (`script/bundle-mac:79-80`,
    `cargo install cargo-bundle --git https://github.com/zed-industries/cargo-bundle.git --branch zed-deploy`),
    run as `cargo bundle --target ... --select-workspace-root` (`bundle-mac:127`). Metadata is in
    `[package.metadata.bundle*]` in `crates/zed/Cargo.toml` (`icon`, `identifier`, `name`,
    `category`, `osx_minimum_system_version`, `osx_info_plist_exts`, `osx_url_schemes`; read via
    `gh api repos/zed-industries/zed/contents/crates/zed/Cargo.toml`).
  - Signing and notarization:
    `codesign --deep --force --timestamp --options runtime --entitlements ... --sign "$IDENTITY"`
    (`bundle-mac:241-245`), `hdiutil create -volname Zed -srcfolder ... -format UDZO`
    (`bundle-mac:298`), `notarytool submit --wait` (`bundle-mac:313`), `stapler staple`
    (`bundle-mac:315`). Ad-hoc signing for local builds: `codesign --force --deep ... --sign -`
    (`bundle-mac:260`). A `.dmg` with an `/Applications` symlink is built by hand
    (`bundle-mac:284-298`).
  - Required secrets: `MACOS_CERTIFICATE`, `MACOS_CERTIFICATE_PASSWORD`, `APPLE_NOTARIZATION_KEY`,
    `APPLE_NOTARIZATION_KEY_ID`, `APPLE_NOTARIZATION_ISSUER_ID` (`bundle-mac:144`).
  - For the bench: `cargo-bundle` upstream (not the Zed fork) or a hand-written `Info.plist` script
    is enough to produce an `.app`; `hdiutil create` makes the `.dmg`. Whether upstream
    `cargo-bundle` works with a GPUI binary is unverified (nothing GPUI-specific should be needed).
- Linux: `script/bundle-linux` builds a tarball (`bundle-linux:252`, `tar -czvf`) with a `.desktop`
  file (`bundle-linux:239`); Flatpak under `script/flatpak/` (a `--flatpak` flag exists,
  `bundle-linux:14`); no `.deb`/AppImage scripts seen in `script/` (unverified for CI configs
  outside the sparse checkout).
- Windows: `script/bundle-windows.ps1` uses Inno Setup (`$innoDir`, line 99-143) producing an
  installer `.exe`, with Azure code signing env vars (`bundle-windows.ps1:82`). No `.msi` seen.
- Auto-update: not in GPUI. Zed implements it in its own `crates/auto_update` (listed in
  `Cargo.toml` workspace members), which is not part of the gpui crates (so unusable as a library
  without pulling Zed internals; unverified in detail).
- Icon/metadata: only through the bundler metadata above. Window icon for X11 via
  `WindowOptions::icon` (`crates/gpui/src/platform.rs:2827-2828`). Windows exe icon/manifest:
  `windows-manifest` feature (`crates/gpui/Cargo.toml:27`).

## Platform support

- macOS (Metal): `crates/gpui_macos` (+ `gpui_apple`), used when `target_os = "macos"`
  (`crates/gpui_platform/src/gpui_platform.rs:66`). Primary target. Minimum macOS used by Zed
  bundles: 12.0 (`osx_minimum_system_version = "12.0"` in `crates/zed/Cargo.toml` bundle metadata).
- Windows: `crates/gpui_windows` (Win32 + DirectWrite, DirectX), selected at
  `gpui_platform.rs:67-70`; README: "Windows - no features are required"
  (`crates/gpui/README.md:30-32`).
- Linux/FreeBSD: `crates/gpui_linux` with `wayland` and `x11` features
  (`crates/gpui_linux/Cargo.toml:16-33`), wgpu-based renderer (`crates/gpui_wgpu`,
  `gpui_platform/Cargo.toml:60`). README: enable at least one of `wayland`, `x11`
  (`crates/gpui/README.md:28-30`).
- Also present: iOS (`gpui_ios`) and web/wasm (`gpui_web`, `crates/gpui/examples/README.md:8-14`),
  which are out of scope for the bench.
- Only macOS arm64 can be tested locally; other platforms are documented by source only.

## Maturity

- License: `crates/gpui/Cargo.toml:6` `license = "Apache-2.0"` (same for `gpui_platform`,
  `gpui_macos`). The zed repo as a whole is mixed (GitHub reports `NOASSERTION`; files
  `LICENSE-APACHE`, `LICENSE-GPL` at the repo root). Only the GPUI crates matter for the bench;
  check `cargo tree` for GPL crates is not needed because the git dependency pulls only the gpui
  crates (not verified).
- Activity: repo `pushed_at` 2026-12-04; 100+ commits touching `crates/gpui` since 2026-09-04
  (`gh api "repos/zed-industries/zed/commits?path=crates/gpui&since=2026-09-04..."` returned 100,
  the page cap). Stars: 96k (GitHub API).
- Releases: GPUI crates.io 0.2.2 (2025-10-22) is the last. No stable version policy: pre-1.0,
  breaking changes expected (`crates/gpui/README.md:5`). The crate layout changed after 0.2.2
  (platform backends moved to `gpui_macos`/`gpui_linux`/`gpui_windows`,
  `gpui_platform::application()` replaced `Application::new()`).
- Docs: README, module docs (`_ownership_and_data_flow`, `_accessibility`),
  `crates/gpui/docs/contexts.md` and `key_dispatch.md`, 40+ examples in `crates/gpui/examples/`
  (list: `ls crates/gpui/examples`). No book; README says "the best way to learn is to read the Zed
  source code" (`crates/gpui/README.md`, last paragraph). Docs site `https://gpui.rs` (from
  `Cargo.toml:11`).
- Widgets: GPUI has primitives only (`div`, `uniform_list`, `list`, `img`, `svg`, `canvas`, ...). No
  button, text input, or table widget. A text input must be written against `EntityInputHandler`
  (`examples/input.rs`, 912 lines) or taken from third-party kits (for example `gpui-component`
  0.12.0 on crates.io, repo `longbridge/gpui-kit`; its compatibility with a git rev of `gpui` is
  unverified, its manifest mentions "gpui-pre-*" snapshots).
- Profiling support is built in: feature `profiler` (`crates/gpui/Cargo.toml:41`), see "first frame"
  and "frame times" below.

## Notes for the bench app

### Pin

See "Version/commit": `gpui = "=0.2.2"` (compiled shaders; `runtime_shaders` was dropped).
`Cargo.lock` is committed. All dependencies in `apps/gpui-bench/Cargo.toml` use exact `=x.y.z`
versions.

### Startup and app skeleton

```rust
use gpui::{App, Bounds, WindowBounds, WindowOptions, px, size, prelude::*};

fn main() {
    let t0 = std::time::Instant::now();            // process-start proxy; see below
    gpui_platform::application().run(move |cx: &mut App| {
        let bounds = Bounds::centered(None, size(px(1024.), px(768.)), cx);
        cx.open_window(
            WindowOptions { window_bounds: Some(WindowBounds::Windowed(bounds)), ..Default::default() },
            |window, cx| cx.new(|cx| MainView::new(window, cx)),
        ).unwrap();
        cx.activate(true);
    });
}
```

Names verified in `crates/gpui_platform/src/gpui_platform.rs:14` (`application()`),
`crates/gpui/src/app.rs:317` (`Application::run`), `crates/gpui/src/platform.rs:2750`
(`WindowOptions`), `examples/hello_world.rs:83-100`. Set
`Application::with_quit_mode(QuitMode::LastWindowClosed)` if the exit semantics should be the same
on all platforms; call `cx.quit()` for `--exit-after-first-frame` and scenario end.

### First frame detection (startup metric)

- Window API: `Window::on_next_frame(callback)` runs the closure "directly after the current frame
  is rendered" (doc, `crates/gpui/src/window.rs:3306-3313`). Source order matters: in the platform
  frame request handler the pending next-frame callbacks run **before** the draw/present of that
  request (`window.rs:2271-2287`, then `draw` + `present` at `2292-2316`). Also `open_window`
  already calls `window.draw` once before returning (`app.rs:1802`), and that frame is not
  necessarily on screen yet.
- Recommended robust measure (conservative, up to one extra refresh interval, 8-16 ms on a 120/60 Hz
  display): inside the `open_window` build closure do
  `window.on_next_frame(move |window, _| window.on_next_frame(move |_, cx| { print; cx.quit(); }))`,
  printing `FIRST_FRAME_MS=...` inside the inner callback
  The inner callback runs at the start of the following frame request, so the first frame has been
  presented. The one-callback variant gives a lower bound (the first present has been requested, not
  necessarily completed).
- Precise alternative: enable feature `profiler` on `gpui` (`crates/gpui/Cargo.toml:41`) and use
  `gpui::profiler::FrameTimingCollector::new().collect_unseen()`
  (`crates/gpui/src/profiler.rs:1635-1660`) returning `FrameEvent`s; `FrameTiming` has
  `draw_start/draw_end/signal_at` and `PresentTiming` has `present_start/present_end`
  (`profiler.rs:790-810`, `951-962`). Note enabling `profiler` adds overhead and deps
  (`hdrhistogram`), so use it only for the frame-time scenarios, not for cold start/memory runs, or
  document it.
- Process-launch time: `std::time::Instant` at the first line of `main` ignores dyld/runtime init
  before `main`. The bench harness (`hyperfine`) measures full process time anyway; the in-app
  `FIRST_FRAME_MS` is measured from `main`. Say which in the report.

### Virtual list (10,000 rows)

- `gpui::uniform_list(id, item_count, |range, window, cx| -> Vec<impl IntoElement>)`
  (`crates/gpui/src/elements/uniform_list.rs:22-26`). Renders only the visible range; rows must have
  the same height. In a view use `cx.processor(|this, range, window, cx| ...)` to get `&mut Self`
  (`examples/uniform_list.rs:19-39`). Give the container a definite height:
  `div().size_full().child(uniform_list(...).h_full())`.
- Programmatic scroll for the scroll scenario: `UniformListScrollHandle::new()` +
  `.track_scroll(&handle)` (`uniform_list.rs:679`) and
  `handle.scroll_to_item(ix, ScrollStrategy::Top)` (`uniform_list.rs:150`), called from a timer task
  and followed by `cx.notify()`. A true wheel event simulation is not provided; use `scroll_to_item`
  each frame (document this).
- There is also a variable-height `list` element (`crates/gpui/examples/list_example.rs`), not
  needed.
- Filtering: change `item_count` and the closure data when search results arrive.

### Background work and SQLite (record this pattern)

Pattern: **framework executor** (`BackgroundExecutor`, a platform thread pool) with results
delivered to the foreground via `cx.spawn` + `WeakEntity::update`. Optional alternative: std
thread + channel.

- `cx.background_spawn(future)` (trait `AppContext`, `crates/gpui/src/app/async_context.rs:131`)
  runs a `Send + 'static` future on a background thread; `cx.background_executor().spawn(...)` is
  the same (`crates/gpui/src/executor.rs:120`). It returns a `Task<R>`: dropping it cancels, so
  store it in the view or `.detach()` it.

- `cx.spawn(async move |this: WeakEntity<T>, cx: &mut AsyncApp| { ... })` on `Context<T>`
  (`crates/gpui/src/app/context.rs:225-235`) runs on the foreground (main) thread; use
  `this.update(cx, |this, cx| { ...; cx.notify(); })` (`WeakEntity::update`,
  `crates/gpui/src/app/entity_map.rs:886`) to mutate state. `spawn_in(window, ...)` / `update_in`
  also give `&mut Window` (`context.rs:649`).

- Concrete shape for "Load":

  ```rust
  fn load(&mut self, cx: &mut Context<Self>) {
      let path = self.db_path.clone();
      self._load = Some(cx.spawn(async move |this, cx| {
          let rows = cx.background_executor().spawn(async move {
              let conn = rusqlite::Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)?;
              /* query, return Vec<Row> (or chunks via a channel for "first rows visible") */
              anyhow::Ok(rows)
          }).await;
          this.update(cx, |this, cx| { this.rows = rows.unwrap_or_default(); cx.notify(); }).ok();
      }));
  }
  ```

  For "first rows visible" send the first chunk (for example 200 rows) through an `async_channel`
  and `recv().await` in the foreground task, updating the entity per chunk; the background query
  keeps running.

- A long blocking query occupies one thread of the background pool; this is fine for the bench (the
  generic `ThreadedDispatcher` sizes its pool with `available_parallelism`,
  `crates/gpui/src/platform/threaded_dispatcher.rs:130-131`; which dispatcher macOS uses, probably
  GCD in `gpui_apple`, was not checked: unverified), but do not run many blocking queries
  concurrently. If an exclusive thread is preferred (stable timing), use `std::thread::spawn` +
  `async_channel` and await the receiver in `cx.spawn`; record which one was used.
  `rusqlite::Connection` is `Send` but not `Sync`: open it inside the task.

- Writes: "Insert 10k" in one transaction with `conn.transaction()` inside `background_spawn`, then
  update on completion.

- Search: debounce is up to the app; for keystroke-to-update time, record `Instant::now()` in the
  input handler and compare in the `this.update` closure after results arrive. Cancel the previous
  query by dropping its `Task` (cooperative: the blocking rusqlite call cannot be interrupted unless
  `Connection::get_interrupt_handle` is used).

- Optional tokio: crate `gpui_tokio` (`crates/gpui_tokio/src/gpui_tokio.rs:11-25`,
  `Tokio::spawn(cx, fut)`) bridges a tokio runtime (2 worker threads) into GPUI tasks; not needed
  for rusqlite and it adds dependencies, so skip it.

- Text input: GPUI has no text-input widget. The search box needs a custom view implementing
  `EntityInputHandler` + `ElementInputHandler` (copy the pattern from `examples/input.rs`) or a
  small stub that handles `on_key_down` for ASCII. Record this as a gap/extra work in the report.

### Child windows

```rust
cx.open_window(
    WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds::centered(None, size(px(400.), px(300.)), cx))),
        kind: WindowKind::Floating,        // repeatable x5; WindowKind::Dialog = modal (macOS sheet)
        ..Default::default()
    },
    |_, cx| cx.new(|_| ChildView { shared: shared_state.clone() }),
)
```

- Keep `Vec<WindowHandle<ChildView>>` in the app state to implement "closes with parent"
  (`window.remove_window()` for each) and counting up to 5.
- Share state with an `Entity<SharedState>` cloned into each child, with
  `cx.observe(&shared, |_, _, cx| cx.notify())`.
- Multi-window scenario metrics: RSS after opening; time via `Instant` around `open_window` and the
  first-frame callback of the last child.

### Tray

- Create the tray inside the `Application::run` closure (main thread, after launch). Forward
  `MenuEvent` / `TrayIconEvent` through an `async_channel` into a `cx.spawn` task as described in
  "System tray". Hold the `TrayIcon` in a struct stored via `cx.set_global`. Needs a PNG/RGBA icon
  (`tray_icon::Icon::from_rgba`).
- If tray proves unreliable on a platform, keep the app working without it and write the gap here.
  Do not fake it.

### Known pitfalls

- crates.io 0.2.2 and git main are different APIs; examples online using `Application::new()` are
  stale.
- README of main references unpublished crates. `gpui_macos` on crates.io is unrelated.
- No built-in tray, text input, button, or window hide/show.
- macOS: `QuitMode::Default` = `Explicit`, so closing the main window does not quit; call
  `cx.quit()`.
- macOS `Dialog` windows attach to `mainWindow` as sheets; with none (app hidden or tray-triggered)
  it is a plain panel.
- Frame rate: windows throttle when inactive (about 30 fps) and in Low Power Mode
  (`WindowOptions::inactive_frame_interval`, `low_power_frame_interval`,
  `crates/gpui/src/platform.rs:2786-2802`), which can distort frame-time numbers. Keep the window
  focused, laptop on AC power, or set these options to `None` in the bench (and say so in the
  report). Rendering is demand-driven: an idle window draws no frames, which helps idle CPU; an
  `on_next_frame` callback is needed to force a frame.
- Unverified in this research: actual build success of the git dependency, build time, binary size,
  dependency count, runtime tray behavior, `Floating` window behavior when the main window is
  minimized or closed.

## Bench app implementation

Crate: `apps/gpui-bench` (binary `gpui-bench`, about 4,500 lines of Rust incl. 220 lines of tests).
Modules: `main.rs` (CLI, launch, tray/hotkey wiring), `ui.rs` (views, theme, layout), `ops.rs`
(background operations), `scenario.rs` (scenario drivers and screenshot states), `db.rs`, `net.rs`,
`bench.rs` (metrics), `actions.rs` (actions, keymap, menus), `text_input.rs`, `tray.rs`, `fonts.rs`,
`platform.rs` (objc2 code), `tests.rs`. Numbers below are single runs on the dev machine (macOS
arm64, 60 Hz display) to show that each path works. They are not benchmark results.

### CLI and output

- `--exit-after-first-frame` prints `FIRST_FRAME_MS=<float>`; every start prints `PID=<pid>`; every
  opened window prints `WINDOW_ID=<NSWindow.windowNumber> NAME=<main|child-N|fonts>`.
- `--scenario=<idle|scroll|multiwindow|db-load|db-search|db-write|http-load|http-concurrent|http-slow|update-check>`
  prints one JSON object on one line, in the schema of `docs/scenario-schema.md` (see below).
- Other flags: `--duration=<s>` (idle, scroll; default 10), `--db=<path>`, `--http-base=<url>`
  (default `http://127.0.0.1:8787`), `--http-client=ureq|native`, `--update-url=<url>`,
  `--update-pubkey=<base64>`, `--no-embedded-fonts`, `--native-titlebar`, `--keymap=<file.json>`,
  `--state=<main|main-native|children|fonts|menu-app|menu-file|tray|context>`, `--theme=light|dark`.
  `--state` prints `STATE_READY` and keeps running.

### Metric definitions (docs/scenario-schema.md, schema 1)

Every scenario prints the common fields of the schema (`key`, `scenario`, `schema: 1`,
`first_frame_ms`, `rss_bytes`, `cpu_percent`, `window_ms`, `frames`, `frame_ms_p50/p95/p99/max`,
`dropped_frames`, `refresh_hz`, `notes`) plus its own fields. Extra fields: `first_frame_origin`,
`refresh_measured_hz`, `duration_s` (idle, scroll), `all_rows_visible_ms` (db-load, http-load),
`total_rows` (db-write), `rows` (http-slow). Times are rounded to two decimals. The JSON is built
by `scenario::report_json` and checked with `scripts/check-schema.sh`.

- **first_frame_ms**: milliseconds from process creation to the first presented frame. Process start
  comes from `proc_pidinfo(PROC_PIDTBSDINFO).pbi_start_tvsec/usec` (macOS, microsecond resolution,
  set at fork), so it includes dyld and runtime init. `first_frame_origin` is `process_start`, or
  `main_entry` where the start time is unavailable. "First frame presented" is detected with two
  chained `Window::on_next_frame` callbacks created in the root view builder: the outer one runs at
  the start of the first frame request (before that frame is presented), the inner one at the start
  of the next request, by which time the first present has been issued. The timestamp is taken in
  the inner callback, so it can be up to one refresh interval (16.7 ms at 60 Hz) later than the
  actual present.
- **Presented frame**: GPUI 0.2.2 has no present or frame-presented callback. A frame is a draw
  request of the main window, taken from `on_next_frame` (start of each vsync request). In every
  scenario except `idle`, the view calls `cx.notify()` each frame during the window (mode `Redraw`),
  so every request draws and presents and the interval is the interval between presented frames; a
  blocked UI thread shows up as a long interval. `scroll` also scrolls the list; no other scenario
  does. `idle` uses mode `Passive`: nothing forces a redraw, and a frame is a call of
  `MainView::render`. Frames of child windows are not counted.
- **Dropped frame**: an interval longer than 2x the display refresh interval. `refresh_hz` is read
  from the system: `NSScreen.maximumFramesPerSecond` of the main window's screen (`objc2`,
  `platform::display_refresh_hz`). `refresh_measured_hz` is the median gap between 31 idle
  `on_next_frame` callbacks (GPUI's display link requests a frame at every vsync even when nothing
  is dirty), as a cross-check of what GPUI actually delivers. Both read 60 Hz here. In `idle`,
  `dropped_frames` is 0 and the notes say why (gaps between self-initiated draws are idleness).
- **Window**: `window_ms`, `cpu_percent` (`getrusage(RUSAGE_SELF)` user+system over wall time, all
  threads), and the frame fields cover the same window: from the scenario's trigger to its end.
  Short operations (db-load, db-write, http-load, http-concurrent, update-check) therefore have few
  frames (3 to 20), and their percentiles are coarse. `rss_bytes` is read with `ps -o rss= -p <pid>`
  when the window ends.
- **Settle**: the scenario starts 1 s after the first frame (5 s for `idle`). The refresh
  measurement runs inside that time.
- **`*_done_ms` and `*_visible_ms`**: `done` is an `Instant` taken on the background thread when the
  work ends (`QueryMessage::Done { done_at }`, `InsertReport::done_at`, `UpdateCheck::done_at`);
  `visible` is the instant of the inner `on_next_frame` callback after the view applied the result.
  Both start at the instant the scenario calls the operation (the synthetic click).
- **idle**: 5 s settle, then a passive window of `--duration` seconds. No other fields.
- **scroll**: for `--duration` seconds the list scrolls by wall-clock time at 2,000 rows/s with
  `UniformListScrollHandle::scroll_to_item(row, Top)` once per frame (no wheel events are
  simulated). `rows` is the list length (10,000).
- **multiwindow**: record RSS (`rss_before_bytes`), then open 5 children one at a time: each
  request starts after the previous child's first frame was presented. `open_ms_each[i]` is request
  to that child's first presented frame; `open_ms_total` is the first request to the last frame.
  The window ends at the last child's frame; after 1 more second RSS is read again
  (`rss_after_bytes`, also `rss_bytes`).
- **db-load**: Load (100,000 rows). `query_done_ms`: trigger to the end of the query thread;
  `rows_visible_ms`: trigger to the frame that presented the first 200 rows; `all_rows_visible_ms`:
  trigger to the frame after the last chunk was applied.
- **table-sort**: after the settle, "Load" brings 100,000 rows (outside the window, followed by half
  a second of settle), then the scenario calls the same code as a click on the `Price` header. The
  window runs from that click to the presented sorted list. `sort_done_ms`: trigger to the end of
  the sort on the background thread (it includes copying the keys out on the UI thread);
  `rows_visible_ms`: trigger to the presented frame with the sorted rows.
- **table-resize**: the `Name` column goes from its current width (280 px) to +200 px linearly over
  1 s, one step per frame while the main window redraws at every vsync; the frame fields cover that
  second.
- **db-search**: types `delta-05` one character at a time through the text input's input-method path
  (`replace_text_in_range`), each key sent after the previous result was presented, with no pause
  and no debounce; each keystroke starts a LIKE query (`%term%` on `name`) and cancels the previous
  one. Per keystroke: `key_to_visible_ms` (first rows presented) and `key_to_done_ms` (query thread
  done); the output has the p50 and max of the first and the p50 of the second, and `final_rows`.
- **db-write**: Insert 10k in one transaction on a background thread. `write_done_ms`: trigger to
  the commit (before the follow-up `count(*)`); `rows_visible_ms`: the frame that shows the result
  status (the list does not change), with a note in `notes`.
- **http-load / http-concurrent / http-slow**: fetch `items.json` (10,000 rows; `fetch_done_ms` is
  fetch plus JSON parse plus row formatting), 100 small requests on a fixed pool of 8 threads
  (`all_done_ms`), and `items.json?delay_ms=2000` with the frame fields covering the wait (the
  window ends when the result is presented, a few frames after `fetch_done_ms`). `client` is `ureq`
  or `native` (`--http-client`).
- **update-check**: `check_ms`: build the updater and fetch and parse the manifest
  (`Updater::check`, which verifies nothing, KI-032). `verify_ms`: download the artifact the
  manifest names (8 KiB fixture) and verify its minisign signature with `Update::download`; the
  public API gives no way to split the two. `signature_valid` is true when it verifies, false on a
  minisign/base64 error, and a network error fails the scenario. When the manifest is not newer
  (`current.json`), nothing is downloaded: `verify_ms` and `signature_valid` are null and `notes`
  says so. The tampered-manifest path (`signature_valid: false`) is wired but was not run.

Single-run results on the dev machine (60 Hz, load average about 26 from other builds, so
timings are noisy): idle 0.4 % CPU, 105 MB, 0 frames; scroll p50 16.67 ms, p99 19.0 ms, 1 dropped in
598 frames; multiwindow 296 ms for 5 children (80, 65, 48, 50, 51 ms); db-load query done 59 ms,
first rows visible 32 ms; db-search key-to-visible p50 31 ms; db-write done 11 ms, visible 33 ms;
http-load fetch done 7 ms, visible 26 ms; http-concurrent 22 ms; http-slow fetch done 2,034 ms with
p99 frame 20.9 ms; update-check check 118 ms, verify 109 ms. These show each path works. They are
not benchmark results.

### Background work pattern (answers the SQLite rule)

Framework executor plus channel. The blocking work (rusqlite, ureq) is a closure run with
`cx.background_spawn(...)` (GCD-backed thread pool on macOS). It streams chunks (first 200 rows,
then 5,000) into an `async_channel::unbounded()`. A foreground task started with
`cx.spawn_in(window, async move |this, cx| ...)` drains the channel and applies each chunk with
`WeakEntity::update_in`, then waits for the next presented frame with the `on_next_frame` pair. The
`Task` is stored in the view, so replacing it cancels the old one, and a `CancelGuard` (an
`AtomicBool` set on drop) stops the blocking side; dropping the view when its window closes cancels
whatever is running. No tokio. `rusqlite::Connection` is opened inside the closure.

### Other implementation notes

- List: `uniform_list` with 10,000 synthetic rows, row height fixed (24 px), selection state,
  context menu built by hand (`deferred(anchored())`).
- Text input: GPUI has no text input widget. `text_input.rs` (700 lines) is the 0.2.2
  `examples/input.rs` plus change events, undo/redo, theme colors and focus handling.
- Tray (`tray-icon 0.28`): created in the `Application::run` closure; events cross into GPUI with an
  `async_channel` awaited by a `cx.spawn` task. Menu: Show, Hide, Open child, Check for updates,
  Quit; the Open child label updates with the child count (dynamic menu update), clicks are counted.
  Hide uses `cx.hide()` on macOS (whole app) and minimize elsewhere. GPUI has no per-window hide.
  Icons: `assets/tray/macos/trayTemplate@2x.png` (36 px, scale factor 2, template image via
  `TrayIconBuilder::with_icon_templated`), swapped for `trayBusyTemplate@2x.png` while a DB write or
  HTTP fetch runs (`TrayIcon::set_icon_templated`); other platforms use
  `assets/tray/color/tray-32.png` (not tested; the Windows `.ico` is not used). PNGs are decoded
  with the `png` crate because `tray-icon` only takes RGBA or a file path. Verified in a screenshot
  of the menu bar: normal icon, and the busy badge during `http-slow`. Only the dark menu bar was
  checked; the light variant was not (changing the system appearance was out of scope). Menu clicks
  were not exercised.
- Global hotkey Ctrl+Opt+Cmd+; (was B) (`global-hotkey 0.11`): registers without error on this
  machine. The first choice, Ctrl+Opt+Space, failed with `HotKey already registered` because macOS
  reserves it for "Select next input source". The key press itself (show/hide) was not triggered by
  hand.
- Cold start: single runs of `--exit-after-first-frame`, 8 runs each, median-ish values: 515-527 ms
  with embedded fonts, 485-491 ms with `--no-embedded-fonts` (about 30 ms for registering 6 font
  files; noisy, and includes `runtime_shaders` compile). Release binary after strip: 12 MB (includes
  about 1.6 MB of font data). `cargo tree --prefix none -e normal | sort -u | wc -l`: 585 lines.
  Incremental release build after a one-line change: about 27 s (`lto = "thin"`).

## Fonts

Verdict: system fonts by family name work; embedded fonts work, including Allo's static CFF `.otf`.

- System fonts: `div().font_family("Helvetica Neue")` and `"Menlo"` render (Fonts window
  screenshot). `".SystemUIFont"` selects the system UI font and is used for `--no-embedded-fonts`.
- Embedding: `include_bytes!("../../../assets/fonts/...")` and
  `cx.text_system().add_fonts(Vec<Cow<'static, [u8]>>)` (`gpui-0.2.2/src/text_system.rs:104`),
  called before the first window opens. Family names after registration: `Allo`, `Obel Mono`.
- CFF `.otf` (Allo Regular/Medium/Bold) loads on macOS: no error, three distinct weights drawn.
  `AlloVariable.ttf` is therefore not embedded (it would add 2.4 MB). Windows and Linux were not
  tested; on Linux GPUI 0.2.2 uses cosmic-text, which was not checked for CFF.
- Weights: `font_weight(FontWeight::NORMAL | MEDIUM | BOLD)` picks the matching static face.
  Helvetica Neue Medium looked the same as Regular in the screenshot (the system family has no
  distinct Medium face in this selection; not investigated further).
- Fallback: CJK (`漢字`) and emoji in the sample line render through CoreText fallback without extra
  code, although Allo and Obel Mono have no such glyphs.
- Cost: six files, about 1.6 MB of the 12 MB binary. Cold start about 30 ms slower than
  `--no-embedded-fonts` (see "Other implementation notes"; single noisy runs).

## HTTP

- `gpui 0.2.2` has a non-optional dependency on `gpui_http_client 0.2.2` (zed-reqwest). It exposes
  the trait `HttpClient` plus `FakeHttpClient` and `BlockedHttpClient`, and `App::http_client()` /
  `Application::with_http_client` (`gpui-0.2.2/src/app.rs:165,1166`). No concrete network client is
  published: the default client is a private `NullHttpClient` whose `send` fails with
  `No HttpClient available` (`app.rs:2343`). Zed's concrete client lives in the unpublished
  `reqwest_client` crate. Evidence: `--http-client=native --scenario=http-load` exits with
  `HttpLoad failed: No HttpClient available`.
- So only the shared client path is measurable: `ureq 3.5.2` (default rustls) on a fixed pool of 8
  `std::thread::scope` threads inside one `cx.background_spawn` job. The `native` path stays in the
  app as a working call into `cx.http_client()` and fails the way shown above.
- UI integration: same channel pattern as SQLite. "Fetch" streams the parsed rows (first 200, then
  the rest); "Fetch 100" sends a progress message per completed request, shown as
  `Fetch 100: n/100`. Cancellation: replacing the operation or closing the window drops the
  `CancelGuard`, which stops the workers between requests (an in-flight blocking `ureq` call is not
  interrupted).
- Dependency difference (ureq vs gpui's own client): not measurable, because the native client has
  no implementation to link. `gpui_http_client` is in the dependency tree anyway.

## Application update

- Updater: `cargo-packager-updater 0.2.3` (default `rustls-tls`; it brings `reqwest 0.12` blocking).
  Use: `UpdaterBuilder::new(version, Config { endpoints, pubkey, windows }).build()?.check()` on a
  background thread (`ops::start_update_check`, `net::check_update`). It reads the static manifest
  format (`version`, `notes`, `pub_date`, `platforms."macos-aarch64".{url, signature, format}`).
- Fixtures: `scripts/update-fixtures.sh` (random minisign key, `latest.json`, `current.json`,
  `tampered.json`). The public key is passed with `--update-pubkey=<base64>`; the app embeds a
  separate default test key (`src/update-test.pub`).
- Results (`--scenario=update-check`): `latest.json` gives `update_available: true`, `current.json`
  (version 0.1.0) gives `false`, check time 170-280 ms including building the HTTP client.
- Limit: `Updater::check()` does not verify any signature. `tampered.json` (wrong signature) is
  reported as "update available". Verification happens inside `Update::download*`, which needs a
  real signed bundle (packaging stage). `build()` worked outside an `.app` bundle on macOS.
- Install and relaunch (phase 3): `net::install_update` runs `Update::download` (verify) then
  `Update::install` (on macOS it unpacks the `.app.tar.gz`, moves the running bundle to a temp
  folder, renames the new one into place). After an install the app spawns its own executable and
  quits; the UI action is "Install and Relaunch" in the toolbar, shown after
  "Version <v> is available." (`ops::start_install`). `--scenario=update-install` runs the same
  code with no window, from `main()` (`net::run_update_install`).
- `make update-e2e APP=gpui` (0.1.0 installed into a temp folder, signed 0.2.0 payload, local
  server), one run, raw file `results/tmp/update-e2e/gpui.json` (not committed): `download_ms`
  136.81, `install_ms` 137.67, relaunched instance `FIRST_FRAME_MS` 759.87, bundle version after
  0.2.0, signature valid, `codesign --verify --deep --strict` valid, total 1,523 ms for the
  positive case, tampered manifest rejected (`signature_valid` false, nothing installed, bundle
  stays 0.1.0).
- Binary size added by the updater: not measured (a build without it was not made).
- GPUI itself has no updater; Zed's is in `crates/auto_update`, tied to Zed's servers.

## Testing

Verdict: good support. The harness is behind the `test-support` feature (dev-dependency
`gpui = { version = "=0.2.2", features = ["test-support"] }`).

- Tools: `#[gpui::test]` with `TestAppContext`; `VisualTestContext::from_window(handle.into(), cx)`
  for window-level input: `simulate_click(point, modifiers)`, `simulate_input("text")`,
  `simulate_keystrokes("down down up")`, `simulate_event(ScrollWheelEvent)`; `run_until_parked()` to
  drive the foreground and background executors (including `background_spawn` work and channel
  wakes); `cx.windows()`, `handle.read_with`, `handle.update`. Also `debug_bounds(selector)` with
  `.debug_selector(...)`, but that records selectors only in debug builds
  (`gpui-0.2.2/src/elements/div.rs:904`), so under `cargo test --release` it returns nothing. The
  tests click at fixed coordinates computed from the layout constants in `ui::layout` instead.
- Headless: yes. The test platform has no window server; the tests ran from a plain shell and opened
  no visible window. Limit: test windows have no native window, so raw-window-handle based code
  panics (`not implemented: Test Windows are not backed by a real platform window`,
  `gpui-0.2.2/src/platform/test/window.rs:41`). `platform::hide_traffic_lights` is compiled out
  under `cfg(test)` for that reason.
- Not available in 0.2.2: snapshot/visual tests of rendered pixels, and an accessibility tree for
  external end-to-end tools (not checked on main).
- The app records the rendered range from inside `uniform_list` (`last_visible`) so a test can
  assert that row 9,999 was laid out after a scroll.
- Cases (8 tests, 222 lines in `src/tests.rs`, none ignored): filter returns matching rows; insert
  updates the count; click Open child opens a window (and stops at 5); closing main closes children;
  typing in the search box filters the list; scrolling to the end renders row 9,999; arrow keys move
  the list selection; a keymap override rebinds an action.
- Timing (`cargo test --release`): first test build 77 s, incremental 28 s, wall time with
  build about 29-50 s, test run 0.02-0.11 s.

## Window customization

Evidence is from `gpui-0.2.2/src` and from screenshots of the running app (macOS 27 arm64).

| Capability                           | macOS                                                                                                                                                                                                                                                                | Windows / Linux                                                                                          |
| ------------------------------------ | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------- |
| Hide native titlebar, draw into it   | built in: `TitlebarOptions { appears_transparent: true, .. }` (`platform/mac/window.rs:612,756`). Screenshot confirms.                                                                                                                                               | Windows: same option (not tested). Linux: client-side decorations via `window_decorations` (not tested). |
| Keep and reposition traffic lights   | built in: `traffic_light_position` (`window.rs:426`); set to (14, 13) for the 40 px bar                                                                                                                                                                              | none (no such buttons)                                                                                   |
| Drag region                          | not built in for a 40 px bar. Needs objc2: `[NSWindow performWindowDragWithEvent:[NSApp currentEvent]]` from the mouse-down handler (`platform.rs`). Not verified by hand (no pointer automation).                                                                   | `WindowControlArea::Drag` (Windows hit test), `Window::start_window_move()` (Wayland/X11)                |
| Double-click to zoom                 | built in: `Window::titlebar_double_click()` reads `AppleActionOnDoubleClick` (`mac/window.rs:1501`). Not verified by hand.                                                                                                                                           | n/a                                                                                                      |
| Frameless window with custom buttons | `titlebar: None` still gives a titled window with traffic lights. Hiding them needs objc2 (`standardWindowButton:` then `setHidden:`) through `raw-window-handle` (`platform.rs`). Custom buttons call `remove_window()` / `minimize_window()`. Screenshot confirms. | frameless is native there (not tested)                                                                   |
| Rounded corners                      | native on macOS; the view also draws a 12 px rounded border                                                                                                                                                                                                          | draw them in the view with a transparent window (not tested)                                             |
| Translucent/blur                     | built in: `window_background: WindowBackgroundAppearance::Blurred` plus a translucent root fill (`mac/window.rs:1257`). Screenshot confirms.                                                                                                                         | `Transparent`/`Blurred` exist; support varies (docs: "Not always supported")                             |
| Shadow                               | native                                                                                                                                                                                                                                                               | `window_shadow` example uses client shadow (not tested)                                                  |
| Min size, resizable, fullscreen      | `window_min_size`, `is_resizable`, `Window::toggle_fullscreen()`                                                                                                                                                                                                     | same API                                                                                                 |
| Always on top                        | `WindowKind::PopUp` / `Floating` (children use `Floating`)                                                                                                                                                                                                           | same API                                                                                                 |
| Light/dark following the system      | `Window::appearance()` and `observe_window_appearance` (`window.rs:1321,1711`); the app switches live                                                                                                                                                                | same API                                                                                                 |
| Forcing light/dark in the app        | not available: no API to set the window appearance. The app keeps its own override (View > Toggle Dark Mode) and its own theme struct.                                                                                                                               | same                                                                                                     |
| Custom cursors                       | `CursorStyle` enum only (pointer, I-beam, ...); no image cursors found in 0.2.2                                                                                                                                                                                      | same                                                                                                     |

Theme: `ui::Theme` (11 colors) chosen per render from `UiState::is_dark()`. No built-in theme
system. Open child windows share the 12 px rounding and a translucent fill; the main window is
opaque.

## Application menu

Verdict: partial. Menus are native and shortcuts come from the keymap; several system features and
state indicators are missing in 0.2.2. Evidence: `gpui-0.2.2/src/platform/app_menu.rs`,
`platform/mac/platform.rs`.

- Built in: `cx.set_menus(Vec<Menu>)`;
  `MenuItem::{action, os_action, submenu, separator, os_submenu(Services)}`.
  `OsAction::{Cut, Copy, Paste, SelectAll}` map to the responder selectors `cut:` `copy:` `paste:`
  `selectAll:`; GPUI turns them into the action dispatched to the focused element, so Edit works in
  the custom text input (handlers on `text_input::Cut/Copy/Paste/SelectAll`). `OsAction::Undo/Redo`
  are always routed through `handleGPUIMenuItem:` (comment in `platform.rs:347`: no NSTextView to
  enable them), so the app handles its own `Undo`/`Redo` actions.
- Shortcuts shown in menus: taken from the same keymap (`keymap.bindings_for_action`,
  `platform.rs:312`). With `--keymap` overrides the menu shows the new shortcut (the override is
  applied before `set_menus`).
- Window menu: a `Menu` named `"Window"` is registered as NSApp's windows menu (`platform.rs:271`),
  which gives the window list. "Bring All to Front" has no GPUI API; the app calls `arrangeInFront:`
  through objc2. "Help": no special type; the app registers the submenu titled `Help` with
  `setHelpMenu:` via objc2 (not verified by opening the menu).
- Not available: checkmark and radio items, enabled flags, relabeling in place, per-window menus,
  context menus, the `Help` and `Window` system menu types, About panel. Workarounds in the app: the
  dark-mode checkmark is a text prefix and the whole menu is rebuilt with `set_menus` when state
  changes; "Recent" is a rebuilt submenu whose items dispatch the action again; enablement follows
  `App::is_action_available`, so "Insert 10k rows" is disabled by not registering its handler while
  a write runs (only effective while the main window is focused); About calls
  `orderFrontStandardAboutPanel:` via objc2; the row context menu is a hand-built `deferred` +
  `anchored` element.
- App menu title: macOS shows the process name (`gpui-bench`), because the binary is not in a
  bundle; the menu itself is named "GPUI Bench" in code. A bundled app would show the bundle name.
- Services, Hide, Hide Others, Show All, Quit: `os_submenu(Services)`, `cx.hide()`,
  `cx.hide_other_apps()`, `cx.unhide_other_apps()`, `cx.quit()`.
- Not verified at runtime: opening the menus, the Services content, the Help search field, dictation
  and emoji items (no pointer automation here). On Windows and Linux `set_menus` only stores the
  menus (`platform/linux/platform.rs:474`, `platform/windows/platform.rs:516`) and `cx.get_menus()`
  returns them; nothing draws a menu bar, so an app has to draw its own from that data.

## Keyboard shortcuts

- Scopes: `cx.bind_keys` with an optional key context. Contexts used: none (app-wide), `RowList`
  (the list container, set with `.key_context()`), `TextInput`, `Child`. The deepest focused context
  wins, so Cmd+A/Cmd+Z/arrows go to the text input when the search box is focused, and
  Down/Up/Home/End go to the list when it is focused (test `ui_arrow_keys_move_the_list_selection`).
- Chords: `KeyBinding::new("cmd-k cmd-t", ToggleDarkMode, None)` works as a multi-keystroke binding.
  Not typed by hand; no automated test for the chord.
- Rebinding: `--keymap=<file.json>` with `{"open_child": "cmd-j"}`; the app clears and rebinds
  (`cx.clear_key_bindings`) and warns on unknown names. Test `keymap_override_rebinds_an_action`.
- List navigation: Up/Down/PageUp/PageDown/Home/End, Enter opens the row in a child, Cmd+C copies
  (`text_input::Copy` handled by the list), Escape closes a focused child, Tab/Shift+Tab call
  `window.focus_next()/focus_prev()` (GPUI has no default Tab binding; they must be bound), with
  `tab_index` on buttons and the list.
- Global hotkey while unfocused: not built in. Used `global-hotkey 0.11`; registration of
  Ctrl+Opt+Cmd+; (was B) succeeds here (Ctrl+Opt+Space is reserved by macOS). The key press was not
  triggered by hand.
- Layout independence (AZERTY/Dvorak): not tested. GPUI matches keystrokes by the produced key, not
  the physical key (unverified).

## Tray-only mode (hidden from Dock and Cmd+Tab)

Verdict: **partial: no API in 0.2.2, about 30 lines of `objc2` code**. Verified on macOS arm64 with
System Events (accessibility actions) and the app's own readback; not verified with a real click.

- GPUI 0.2.2 sets `NSApplicationActivationPolicyRegular` once at launch
  (`gpui-0.2.2/src/platform/mac/platform.rs:1390`) and exposes nothing to change it.
  `App::set_activation_policy` exists only on `main` (see "System tray"). The app calls
  `-[NSApplication setActivationPolicy:]` itself (`platform::set_hide_from_dock`; Regular = 0,
  Accessory = 1) and reads the policy back with `-[NSApplication activationPolicy]`. It prints
  `ACTIVATION_POLICY=<accessory|regular>` after every change so scripts can check what AppKit
  accepted.
- UI: "Hide from Dock" is a real checkbox in the tray menu (`tray-icon` `CheckMenuItem`) and a
  text-prefix checkmark in the View menu (`\u{2713} `, because 0.2.2 menu items have no checkmark,
  KI-013). Both flip the same state (`actions::set_hide_from_dock`) and stay in sync. The action is
  also bindable (`hide_from_dock` in `--keymap`, unbound by default). `--tray-only` applies the
  policy before the main window opens.
- What was verified (run on the dev machine, other apps competing for focus):
  - Regular to Accessory and back through the tray checkbox and through View > Hide from Dock:
    `ACTIVATION_POLICY` flips each time; System Events reports `background only` true in Accessory.
  - The main window (1) and a child window survive the switch; a `screencapture -l` of the main
    window after the switch renders normally (traffic lights grey because the app is inactive).
  - The tray icon stays and its menu still works (Show, Hide, Open child were clicked by script in
    Accessory mode; Open child created the window).
  - The checkbox mark (`AXMenuItemMarkChar`) is set after a switch from either menu, and at start
    with `--tray-only`.
- Menu bar while a window is open: an Accessory app has no menu bar, so with Hide from Dock on the
  app turns Regular when a window opens and Accessory when the last one closes
  (`actions::sync_activation_policy`, decision `wants_accessory(hide_from_dock, open_windows)`).
  GPUI 0.2.2 has no window-opened hook, so `platform::announce_window` (called by every window
  builder) triggers it; the close side uses the `on_window_closed` observer. The Dock icon and the
  Cmd+Tab entry come back with the menu bar (AppKit ties them together). Checked by unix id on the
  release binary with `--tray-only`: window open gave `background only` false and menu bar items
  Apple, gpui-bench, File, Edit, View, Window, Help; the close button gave `background only` true
  with the process alive; tray Show made it Regular again; toggling Hide from Dock with a window
  open changed nothing until the window closed. The earlier notes below about having no menu bar
  describe the previous behavior.
- Menu bar and focus in Accessory mode:
  - The process still has a menu bar in the accessibility tree and View > Hide from Dock can be
    clicked by script, but macOS shows the menu bar of the frontmost app, so an Accessory app has no
    visible menu bar of its own. Menu accelerators are GPUI key bindings, not `NSMenu` key
    equivalents, so they depend on the app receiving key events (not verified in Accessory mode:
    the app never became frontmost under scripting).
  - "Show" from the tray (`cx.activate(true)` plus `window.activate_window()`) brought the app to
    the front in Regular mode, but in Accessory mode the app did not become frontmost and the window
    stayed behind other apps' windows; `set frontmost of process ... to true` did not work either.
    A floating child opened from the tray in Accessory mode was not visible in a screenshot either.
    A real click or key press might behave differently; recorded as KI-044.
  - After switching back to Regular, `cx.activate(true)` did not make the app frontmost by itself
    in one test (the previous app stayed in front) until "Show" was used.
  - Closing the main window: in regular mode it quits the app; in tray-only mode (`--tray-only` or
    the checkbox) it closes every window and keeps the process and the tray icon. Cmd+Q and the app
    menu Quit do the same there; only "Quit Battle GPUI" in the tray menu exits. Tray Show and the
    hotkey recreate the main window (`ui::ensure_main`, new `WINDOW_ID`; the data grid starts empty
    again). The main handle lives in a `MainWindow` global because the handle changes on reopen, and
    one `on_window_closed` observer reads it. GPUI 0.2.2 needs no workaround: it does not quit when
    the last window closes. Run with the release binary: close button in `--tray-only` mode left the
    process and tray item alive (label "Show Battle GPUI"), tray Show opened `WINDOW_ID` again
    (label "Hide Battle GPUI"); the same after toggling Hide from Dock in the View menu; regular
    mode quit on close. Cmd+W, Cmd+Q, File > Close Window and the app-menu Quit were not driven
    (KI-144); a unit test covers `quit_app` in tray-only mode.
- Global hotkey key press: with Ctrl+Opt+Cmd+; (key code 41) sent by System Events while Finder was
  frontmost, the app went hidden, then visible again on the second press (`visible of process`
  false, then true). While another app held the chord, registration failed with
  `HotKey already registered` (logged).
- Global hotkey (Ctrl+Opt+Cmd+;): `global-hotkey` uses Carbon `RegisterEventHotKey`, which does not
  depend on the activation policy. On the dev machine the registration failed
  (`HotKey already registered`, held by another process), so the toggle was not observed (KI-044).
- Windows and Linux: not built. The criterion's Windows equivalent (tool window / skip taskbar) has
  no GPUI 0.2.2 option; unverified.

Tray menu structure: Show/Hide, Open Window, Check for Updates, separator, an `Options` submenu
(`tray_icon::menu::Submenu`: Hide from Dock and Keep Running When Closed, both `CheckMenuItem`),
separator, Quit. Read by unix id with System Events: the submenu has two items, the mark char of
Keep Running When Closed was set after toggling it from the submenu, and `settings.json` changed.

## Dynamic tray icon

Verdict: **yes, through `tray-icon`; built by hand on top of it (about 170 lines in `tray.rs`)**.

- API used: `TrayIcon::set_icon_templated` (image plus template flag, called on every frame so the
  flag is kept), `set_title` (macOS text next to the icon), `set_tooltip`, `MenuItem::set_text`,
  `CheckMenuItem::set_checked`. All main-thread only.
- Behavior (`tray::begin_work` / `end_work`): while a DB write (`Insert 10k`) or an HTTP fetch runs
  the tray plays the 8 frames of `assets/tray/macos/anim/trayAnim*Template@2x.png` at 10 fps, shows
  the progress as title text (`42%`, or an ellipsis when unknown) and in the tooltip
  (`GPUI Bench: working 42%`). When the work ends the busy badge stays 2 s (tooltip
  `GPUI Bench: done`), then the idle icon returns. A single foreground task ticks every 100 ms
  against a fixed deadline (no drift) and stops when idle. The file-load trigger does not exist yet
  (phase 2).
- Progress sources: Insert 10k reports every 100 rows through an `AtomicU8` that the ticker reads
  (the work thread never touches UI types); Fetch 100 reports completed requests; Fetch reports the
  percentage of body bytes read when the server sends `Content-Length` (`ureq` path only).
  These operations take 10 to 60 ms against the local fixture server, so in practice only the
  badge phase is visible; the animation is seen with `--scenario=tray-anim` or a slow fetch.
- Verified by script: during `--scenario=tray-anim` the title read 17 %, 36 %, 54 % at 2 s intervals
  and the tooltip matched; after File > Fetch from HTTP the tooltip read `GPUI Bench: done` for
  about 2 s and then `GPUI Bench`. Not verified: how the frames look on screen (template rendering
  on a light menu bar is KI-041) and flicker.
- Cost (`--scenario=tray-anim`, 60 s, one run, machine busy with other builds): 599 icon updates
  (9.98 per second), `cpu_percent` 10.0, RSS 106.5 MB at the start and +2.8 MB at the end (a 12 s
  run grew +4.3 MB, so it is start-up growth, not a steady leak; a longer run would confirm). Per
  update the app sets an icon, a title, and a tooltip. `cargo` shows no extra dependency (the PNG
  decoder was already there).
- On Windows and Linux the same code sets the color PNG frames and the tooltip (no title text);
  built with `cfg`, not run.

## About window

Verdict: **built by hand (no widget); the standard panel needs `objc2`**. Verified on macOS by
script and screenshot (light and dark).

- Custom window (`about.rs`, 214 lines): native titlebar, 460x580, not resizable
  (`is_resizable: false`), app icon (`assets/icon/icon-256.png` through `gpui::img` and
  `Image::from_bytes`), name, `Version 0.1.0 (build <git hash>, <profile>)`,
  `Built with GPUI 0.2.2`, links (Documentation, Source; `cx.open_url`), "Copy version info"
  (`cx.write_to_clipboard`, label changes to "Copied"), and a scrollable credits and licenses list
  (`overflow_y_scroll`) with the libraries, the licenses, and the full OFL 1.1 texts of Allo and
  Obel Mono (`include_str!` of the `OFL.txt` files). The build id comes from a small `build.rs` (git
  short hash, rustc version, profile). The framework version is a constant, checked against
  `Cargo.toml` by a unit test.
- Single instance: `Shared::about_window` holds the window id; a second request finds the window
  with `cx.windows()` and calls `activate_window()`. Verified by script: three menu clicks, one
  window. Esc closes it (the `CloseChild` action in the `Child` key context; verified with a real
  key press while the app was frontmost) and Cmd+W closes it (a `CloseWindow` listener on the view;
  verified the same way). Cmd+W through the global handler did not close it under scripting because
  `cx.active_window()` was `None` while the app was not active; the view-level listener avoids that.
- Menu: "About GPUI Bench" in the app menu on macOS, in Help elsewhere. Opt+click opens
  `orderFrontStandardAboutPanel:` (checked with `NSEvent.modifierFlags`; verified with the Option
  key held by script: an `AXDialog` panel appeared and no custom window). Unbundled, the standard
  panel shows the process name and no version; a bundle fixes that (packaging stage).
- `--state=about` opens the window for screenshots. The titlebar follows the system appearance, not
  the in-app theme override, so under `--theme=dark` on a light system the title bar stays light.
- Not verified: clicking the links and "Copy version info" (GPUI views are not in the accessibility
  tree and no real click was sent); the clipboard content is covered only by the unit test of
  `version_info()`.

## Data grid

Verdict: **no table widget in GPUI 0.2.2; built by hand from `uniform_list` and flex layout
(about 440 lines of app code)**. Verified by unit tests (headless) and by running the scenarios.

- Built in: `uniform_list` (virtualized rows with a scroll handle), flex layout, `overflow_hidden`,
  text truncation, mouse and focus events. Hand-built: the sticky header (a fixed row above the
  list), column widths and alignment, sort state and arrows, resize handles, selection, zebra
  rows, the empty state. No column reorder, no horizontal virtualization (five columns), no
  built-in selection model. The `gpui-component` crate has a `Table`, but it is a third-party
  crate and was not used; the criterion asks what the framework itself ships.
- Code: `grid.rs` 373 lines (columns, sort keys and permutation, header, rows, drag resize, a
  unit test), about 60 lines in
  `ops.rs` (`start_sort`), the grid wiring in `ui.rs`, and 3 UI tests (header click sorts both
  ways, selection survives a sort, dragging a border resizes).
- Sorting: the keys of the clicked column are copied out on the UI thread (one `Vec<i64>`,
  `Vec<f64>`, or `Vec<SharedString>`), `cx.background_spawn` sorts a `Vec<u32>` permutation, and
  the UI swaps one `Vec<u32>` (`MainView::order`); rows never move. A stale result (the rows
  changed while sorting) is dropped through a data version counter. Click once for ascending, again
  for descending; the selected row stays selected and the list scrolls to the top. New data
  (load, search, fetch) clears the sort.
- Measured (single runs, release, 100,000 rows from the seed database, machine busy):
  `table-sort` on `price`: `sort_done_ms` 12.4, `rows_visible_ms` 34.1 (two frames in the window);
  `table-resize` of `name` from 280 to 480 px over 1 s: 63 frames, p50 16.67 ms, p99 17.67 ms,
  0 dropped. These are not benchmark results.
- Resize: a 8 px grab area on the right edge of each header cell (`cursor_col_resize`), a mouse
  move handler on the window root, minimum width 40 px. The grab area stops propagation so the
  header cell does not count the press as a sort click. The last column is flexible.
- Keyboard: Up, Down, PageUp, PageDown, Home, End, Enter and Cmd+C work from the list's key
  context, as before; the grid has no header keyboard control (sorting is mouse only).
- Data comes only from the seed database (`items`); with no `--db` the grid is empty and shows
  the empty state. The first 10,000 rows load at start, "Load" brings up to 100,000. Scenarios that
  need rows (`scroll`, `table-sort`, `table-resize`, the `db-*` ones) now require `--db`.
  `scripts/bench-scenario.sh` only passes `--db` to `db-*`, so `scroll` and `table-*` through the
  script fail with "needs --db=<path>" until the script passes it (KI-055).

## Design spec (docs/design.md)

Verdict: **mostly followed; the gaps are framework limits (KNOWN_ISSUES KI-053, KI-054)**.
Light and dark screenshots of the empty, loading, loaded and error states were taken with
`screencapture -o -x -l <WINDOW_ID>` and compared with the spec (not committed).

- Tokens: `theme.rs` parses the embedded `assets/themes/light.json` and `dark.json` once and
  exposes colors, font sizes, spacing, and radii. The accent is `accent_fallback` for now (the
  system accent is phase 2). Selected rows use the translucent `selection` color.
- Main window: 40 px titlebar (product name, centered search, `GPUI 0.2.2` label), toolbar with
  three button groups (8 px inside, 16 px between, wraps below about 950 px), 28 px header and rows,
  28 px status bar with row count, source and time, and a progress bar only while work runs (a
  filled bar when the percentage is known, a sliding segment otherwise). Minimum window 800x560
  (`window_min_size`).
- Formats: `format.rs` (thousands separators, durations, `MMM d, yyyy, HH:mm`) with unit tests.
  Labels, empty state, loading and result text, the two error banners (`Try Again`, `Choose
  Database…` through `cx.prompt_for_paths`), update results, child windows (`Window 1 of 5`,
  open time, `Close`), Fonts, About (`Copy Version Info`), and the tray menu (one Show/Hide item
  whose label follows the state) use the spec's words. The child window shows only the spec's
  content (`Window <n> of 5`, `Opened in <n> ms`, `Close`). The earlier "Shared counter" line and
  `Add to Counter` button are gone from the UI; the test
  `ui_children_get_free_numbers_and_cascade_and_share_state` keeps the evidence that a value
  written through the shared `Entity<Shared>` is read by a child window. New children cascade 24 px
  right and down from the previous one (back to the centered position when the next would leave
  the display) and reuse the lowest free window number, so the title never reads "Window 6 of 5".
- Focus ring: buttons, the search field, and the grid show a 2 px accent ring on focus (the ring
  space is always reserved, so nothing shifts). Tab order is set with `tab_index`.
- Not possible in 0.2.2: VoiceOver labels (GPUI 0.2.2 has no accessibility tree; a search of
  the crate for `accesskit` and `accessibility` finds nothing), the `SemiBold` weight (Allo is
  embedded as Regular, Medium and Bold, so titles use the nearest weight), and a native
  window title bar that follows the in-app theme override.
- Bug found while checking states: menu items and key bindings dispatch their action from inside
  an update of the active window, and `main.update(cx, ...)` in the handler then returns an
  error, so File > Load from DB, Fetch from HTTP, Open child, About and the rest silently did
  nothing while the main window had focus (they worked from the tray and when the app was not
  active). Fixed with `cx.defer` (`actions::on_main`) and a regression test. This also means the
  earlier "not verified" menu clicks could not have worked with a focused window.
- A frameless child window cannot be captured with `screencapture -l` (it prints "could not create
  image from window", most likely because of the blurred floating panel); the `children` state needs
  a region capture.

## Screen and page routing

Verdict: **no router in GPUI 0.2.2; hand-built (`router.rs` 140 lines with tests, `routes.rs` about
430 lines for the sidebar, pages and navigation)**. Verified by unit and UI tests and by running the
`routes` scenario; a real trackpad swipe was not made (KI-058).

- Model: `Route` enum (Home, Data, Files, Editor, Settings, About, `Item(id)`) with `parse`/`path`,
  and `Router` (a history `Vec` plus an index; a new visit drops the forward entries). `MainView`
  owns the router; the root renders the 40 px titlebar, then a row of the 200 px sidebar and the
  page of the current route. `--route=<path>` sets the start route (an unknown path exits with
  status 2).
- Back and forward: `cmd-[` and `cmd-]` are key bindings (`nav_back`, `nav_forward`, rebindable with
  `--keymap`). The trackpad swipe was fixed later (KI-177: two fingers arrive as scrolling). First
  version: GPUI 0.2.2 maps `swipeWithEvent:` to a `MouseButton::Navigate(Back | Forward)` press
  (`platform/mac/events.rs:188`, the same event a mouse back button sends), and the root div handles
  it with `on_mouse_down`. A test sends that press. No menu item was added: AGENTS.md lists none.
- Per-route state: Home is the grid, the scroll handle and the search box, all owned by `MainView`,
  so they survive a visit elsewhere (test: scroll offset and the text `delta` are the same after
  Settings or About). Settings is a view entity built on entering and dropped on leaving (test
  counts builds; an unapplied text-size choice is gone on return). About is built on the first visit
  and kept (the same `AboutView` as the About window, with an `embedded` flag so Esc and Cmd+W do
  not close the main window). The item page is built from the loaded row, or from one query on the
  background pool when the row is not loaded (`db::item_by_id`). Double-clicking a grid row opens
  it; Enter still opens the child window. Cmd+F shows Home first, because the search box filters
  Home's list.
- Files and Editor are placeholders (empty states) until items 16 and 1 give them content; the
  Files button is disabled instead of faking a file dialog.
- Side effect: next to the sidebar the content is 824 px wide at the default size, so the toolbar
  wraps onto a second row (80 px instead of 44). Test coordinates in `ui::layout` follow it.
- `routes` scenario: Home is the start route. One pass visits Data, Files, Editor, Settings, About,
  `/item/1`, Home; 100 passes. Each navigation calls `MainView::navigate` (what a sidebar click
  calls) and is timed to the first presented frame (the two-callback `frame_presented`, so a value
  is 1 to 2 refresh intervals). Single run on the dev machine (60 Hz, busy machine): cold 22 to
  33 ms, warm p50 31.4 ms, p95 33.2 ms, RSS 110.6 MB to 115.9 MB over 700 navigations. These are
  not benchmark results.

## Collapsible sidebar

Verdict: **works; the animation, the tooltip and the Reduce Motion check are hand-built or need
`objc2` (KI-092)**. Verified by 4 tests (2 unit, 2 headless UI), light and dark screenshots of the
open and collapsed states, and the `sidebar-toggle` scenario (schema check passes). Dragging the
divider and the animation were not watched by eye.

- Behavior (`sidebar.rs`): a toggle button in the titlebar right of the traffic lights (a sidebar
  glyph drawn with two boxes; tooltip `Hide Sidebar` or `Show Sidebar`), View > `Hide Sidebar` /
  `Show Sidebar` as the first item (the label follows the state because the menu is rebuilt),
  Ctrl+Cmd+S (`ctrl-alt-s` outside macOS), and a 6 px divider on the sidebar's right edge. Dragging
  it resizes between 120 and 320 px; below 120 px it collapses. Collapsed width is 0 and the
  content fills the window. `--sidebar=collapsed` starts collapsed.
- State: `UiState::sidebar_collapsed` (also what the menu reads) and the width in `MainView`, so
  route changes and child windows do not touch it; the selected route is the router's, not the
  sidebar's. Test: `ui_sidebar_collapses_and_expands_and_keeps_its_state`. The toggle button is a
  tab stop, so Tab now visits 17 controls (the toggle comes first in order).
- Animation: 200 ms ease-out (cubic) on the outer box width, computed in `render` from the start
  time, with `Window::request_animation_frame` while it runs. The entries keep their full width
  inside the clipped box, so they do not reflow. With macOS Reduce Motion on
  (`NSWorkspace.accessibilityDisplayShouldReduceMotion`, read at each toggle) the width jumps. Not
  exercised with the setting on.
- `sidebar-toggle`: 10 toggles (collapse, expand, ...), each waits for the previous animation to
  end. Single run on a busy machine at 60 Hz (not a benchmark result): toggle to the first
  presented frame 26.5 ms (p50 and max), 239 frames over the run, frame p50 16.67 ms, p99 18.64 ms,
  0 dropped.
- Hand-built: the tooltip view (0.2.2 has `.tooltip(...)` that takes a view but no tooltip view),
  the glyph, the tween, and the divider drag.

## Theme support

Verdict: **no theme system in GPUI 0.2.2; a token struct, a choice enum and a file watcher were
built (`theme.rs`, `theme_file.rs`, about 260 lines with tests)**. Verified by unit and UI tests,
the `theme-switch` scenario and screenshots (light, dark, high contrast, a theme file edited while
the app ran); the system accent and "Increase contrast" were not changed by hand (KI-060).

- Tokens: `theme::parse` reads the shared `assets/themes/*.json` (colors, font sizes, spacing,
  radii) into one `Copy` struct; light, dark and high contrast are embedded. Every view reads
  `Theme::current(cx)` on each render, so nothing is cached per widget. GPUI's own elements have no
  theme: all styling is explicit, so "built-in widgets follow the theme" is trivially true here
  and there are no built-in widgets to restyle.
- View > Theme: System, Light, Dark, High Contrast as four actions (`theme_*`, bindable in
  `--keymap`). 0.2.2 menus have no radio items (KI-013), so the chosen entry has a check prefix
  and the menu is rebuilt on change. Toggle Dark Mode (Cmd+K Cmd+T) picks Light or Dark. All
  windows switch together: `set_theme` updates `UiState` and calls `cx.refresh_windows()`.
- System: "System" follows `observe_window_appearance`; with the system setting "Increase
  contrast" on, it uses the high contrast tokens. The accent color comes from
  `NSColor.controlAccentColor` converted to sRGB (about 25 lines of `objc2`) and replaces the
  accent of themes that say `"accent": "system"`; the high contrast file has a fixed accent.
  There is no notification: the values are re-read at launch, on appearance changes and on window
  activation.
- `--theme=system|light|dark|high-contrast` and `--theme-file=<file>`: the file is parsed at start
  (a bad file exits with status 2), watched through `notify` 9 (FSEvents; the directory is watched
  so atomic replace works) and applied on every change; a half-written or invalid file keeps the
  previous tokens and prints the error. Verified by editing the file while the app ran: the
  background changed in the next frame. A theme file wins over the menu choice until a Theme item
  is picked (then none of the four entries was checked while the file was active).
- `theme-switch` scenario: 5 children are opened, then 20 alternating switches, each timed from the
  change to the last of six windows presenting a frame; then a theme file is read and parsed
  (`file_load_ms`) and rewritten under the watcher (`file_visible_ms`). Single run (60 Hz, busy
  machine): switch p50 33.2 ms, max 44.9 ms; file load 0.06 ms; file change to six repainted windows
  35.7 ms. Not benchmark results.
- Not built: per-widget style overrides beyond what each view does by hand, themes reloaded from
  a user folder, typography tokens beyond the three sizes.

## Text input and editing

Verdict: **no multi-line text widget and no code editor in GPUI 0.2.2; a textarea and a code editor
were built on one hand-written core (`buffer.rs` 270 lines, `highlight.rs` 170, `editor.rs` about
900, plus `text_input.rs` for the single-line search box)**. Verified by 15 unit and headless UI
tests and the five editor scenarios; typing by hand and a real IME were not exercised, only the
input-method calls (a composition test sends them).

- Built in: the platform text-input bridge (`EntityInputHandler`, `ElementInputHandler`,
  `window.handle_input`), `uniform_list` for the 10,000 lines, `StyledText::with_highlights`,
  `TextSystem::shape_line` (caret and mouse positions use the shaped line, so a caret lands right
  after a CJK or emoji glyph too). Hand-built: the buffer (lines, edits, undo and redo with typing
  runs merged), caret and selection, word and line movement by grapheme, clipboard, mouse
  selection, scroll to caret, gutter and current-line highlight, the tab strip, error state.
- Highlighting: `syntect` 5 (pure-Rust `fancy-regex`, default syntax and theme dumps), Rust syntax,
  `base16-ocean.dark` and `InspiredGitHub` for dark and light. Parser state is saved every 8 lines
  and the colors of a line are cached, so only drawn lines and a few before them are parsed; an
  edit drops the cache from its line on. Loading the syntax dump is part of the first open.
- Input method: the "document" the platform sees is the caret's line (UTF-16 offsets are
  line-local), which keeps every `text_for_range` call O(line) on a 10,000-line buffer. Marked text
  is underlined. Test: a Japanese composition, then Arabic text, go through
  `replace_and_mark_text_in_range` and `replace_text_in_range`. Not tried with a real input
  method; right-to-left display order is whatever CoreText gives, and the caret movement is
  logical, not visual.
- Edit menu: the editor handles the same `Cut`, `Copy`, `Paste`, `SelectAll` actions as the search
  box (menu items dispatch by action type) and `Undo` and `Redo`.
- Limits: KI-066.
- Scenarios (single runs, 60 Hz, busy machine; not benchmark results): `editor-open` 40.7 ms done
  and 47.5 ms visible (file read, buffer, first 60 lines colored); `textarea-type` 300 keys at 30
  per second, key to frame p50 24.2 ms, p99 33.2 ms; `editor-type` p50 24.7 ms, p99 40.8 ms, select
  all and delete 27 ms to the frame, undo 427 ms (the caret returns to the end of the file, which
  parses all 10,000 lines before it); `editor-scroll` 2,000 lines per second for 4 s, p50 16.67 ms,
  p99 17.65 ms, 0 dropped. Key to frame includes the two-callback delay of `frame_presented` (1 to 2
  refresh intervals), so about 17 to 33 ms is the floor at 60 Hz.
- `input-latency`: clicks are real mouse events: `NSEvent` mouse down and up posted with
  `postEvent:atStart:` through `objc2` (`platform::post_click`), because `Window::dispatch_event`
  returns a type 0.2.2 does not export and cannot be called from an app. Clicks on grid rows: p50
  25.5 ms, p99 28.1 ms; keystrokes into the search box through the input-method path: p50 25.5 ms,
  p99 28.1 ms.

## Layout system

Verdict: **flexbox (Taffy) with a basic grid; no text direction, no incremental layout**. Verified
by a unit test of the tree builder, a headless test of the window action, screenshots (light and
dark), and the `layout-stress` and `resize` scenarios. The right-to-left toggle was not
screenshotted.

- Layout demo window (View > Layout Demo, `layout_demo.rs`): nested flex rows and columns, a
  4-track grid whose items span 1, 2 and 1 tracks (the closest thing to `1fr 2fr 1fr`: 0.2.2 has
  `grid_cols(n)` and `col_span`, no track templates), a wrapping paragraph in a box with `min_w` and
  `max_w`, an absolutely positioned overlay badge, and a Right to Left toggle. The toggle mirrors by
  hand: `flex_row_reverse` on rows, right-aligned text, the badge moves to the other corner
  (KI-068). Text itself is shaped bidirectionally by CoreText.
- `layout-stress`: the main window shows a tree of exactly 5,000 divs (cells of a column and a row
  with four leaves, in 4-column grids). GPUI rebuilds the tree and lays it out on every frame, so
  the numbers come from a wrapper `Element` that timestamps `request_layout` and `prepaint` of the
  tree (the layout computation runs between them) plus the time `render` takes to build it:
  `*_layout_ms` is build plus that span, `*_visible_ms` runs to the presented frame. Single run
  (busy machine, 60 Hz): first 72.2 ms (87.3 visible), after a window resize 46.7 ms (38.8 visible),
  after one leaf changed 33.7 ms (40.3 visible), 62 of 63 frames dropped while the tree was on
  screen. The three costs are close because nothing is reused between frames; the first includes
  cold caches. Not benchmark results.
- `resize`: `Window::resize` is called once per frame, 60 steps from 800x600 to 1600x1000 and 60
  back, with the main window redrawing at every vsync: 160 frames, p50 16.67 ms, p99 17.37 ms, 0
  dropped (single run). Blank or stretched frames were not counted (`artifacts` is `null`); that
  needs a screen recording.

## Crash handling

Verdict: **works with a panic hook; GPUI 0.2.2 has no crash handling of its own**. Verified by a
unit test (the hook reports a worker thread's panic), a headless UI test (the banner shows and the
window still handles a click) and the `panic-bg` scenario.

- `crash.rs` installs a `std::panic::set_hook` that still runs the previous hook (the message on
  stderr) and sends a report to the UI over an `async_channel` when the panicking thread is not
  `main`. A foreground task in `launch` receives it and `MainView::show_crash` shows the banner
  `A background task (<thread>) failed: <message>` with a Dismiss button. A panic on a worker
  thread never unwinds into the UI thread, so no `catch_unwind` is needed there.
- `panic-bg`: a thread named `battle-worker` panics; the UI presented 10 more frames afterwards
  (`ui_alive`), and the banner was on screen 25.6 ms after the thread was spawned (single run, two
  next-frame callbacks, so up to one refresh interval late).
- Limits: a panic inside a GPUI callback on the main thread still ends the app (the default hook;
  `panic = "abort"` is not set, but nothing catches it either). GPUI's background executor
  (`cx.background_spawn`) catches nothing: a panic there is reported by the same hook, and the
  task's result never arrives. No crash report file or minidump was written.

## Images

Verdict: **works with built-in pieces (decoder, `img`, `uniform_list`); nothing hand-built except
the grid math**. Verified by 3 unit tests (listing, PNG to BGRA, a decode failure), 2 headless UI
tests (a window over 40 generated PNGs decodes all of them and reaches the done state; an empty
folder shows the empty state), light and dark screenshots, and the `images` scenario through
`scripts/bench-scenario.sh` (schema check passes).

- Window: View > Images (`images.rs`, one instance, `--state=images`). Thumbnails are drawn at 96 px
  (the files are 256 px squares) in a `uniform_list` whose rows hold as many cells as the window
  width allows. States follow docs/design.md: decoding (`Decoding 1,000 images…` and a progress
  bar), done (`1,000 images · Decoded in 54 ms`), empty (`No images found` with the command that
  creates them), and decode failures counted in the status bar.
- Decode: `gpui::Image::from_bytes(ImageFormat::Png, bytes).to_image_data(cx.svg_renderer())`, the
  decoder the `img` element uses, called on `cx.background_executor()` by one worker per core minus
  one. Workers take the next file from an atomic counter and send each result over an
  `async_channel`; a foreground task (`cx.spawn_in`) drains it in batches and redraws, so the first
  rows appear while the rest still decode. `SvgRenderer` is not exported by 0.2.2, so a function
  that takes it cannot be written: `decode_file` takes a closure that captures it.
- Display: `img(Arc<RenderImage>)` with `ObjectFit::Cover` and rounded corners. Decoded images stay
  in memory as BGRA (256 KB each, 262 MB for 1,000) and the GPU atlas takes a texture tile for every
  image that is drawn. There is no scroll bar for `uniform_list` in 0.2.2.
- `images` scenario: the grid replaces the page in the main window (next to the sidebar).
  `decode_done_ms` is the trigger to the last worker's finish stamp; `first_visible_ms` is the
  trigger to the first presented frame that has thumbnails. After a 1 s pause the grid scrolls 20
  grid rows per second (`scroll_to_item` on the list handle: 0.2.2 gives no pixel offset on
  `UniformListScrollHandle`) for `--duration` seconds, and the frame fields cover that scroll.
  Single run on a busy machine at 60 Hz (not a benchmark result): 1,000 images decoded in 29 to 63
  ms, first thumbnails visible after 22 to 27 ms, RSS 104 MB before and 388 MB after, scroll p50
  16.67 ms, p99 17.65 ms, 0 dropped.
- Test limit: the headless test platform never runs `on_next_frame` callbacks, so anything that
  waits for a presented frame (the scenario's report) cannot finish in a test. The done state is set
  before that wait for this reason.

## Accessibility

Verdict: **no accessibility tree in 0.2.2; VoiceOver cannot read anything inside a window**. The
crate has no accessibility API (a search of `gpui-0.2.2/src` for `accesskit` and `accessibility`
finds only an unrelated doc comment, `app.rs:1805`). Git `main` (rev `e0c88ef`, the checkout in
`vendor/gpui`) has one: an AccessKit tree per window, `aria_label` and `accessibility_id` on
elements, `Element::a11y_role`, a macOS adapter (`accesskit_macos` in `gpui_macos`), a guide
(`_accessibility.rs`) and `examples/a11y`. That is not published, so using it means leaving the
`=0.2.2` pin (KI-053).

- Evidence from the running app (`osascript`, System Events reading the AX tree of the process, no
  keystrokes): the main window is an `AXWindow` / `AXStandardWindow` titled `Battle GPUI` with four
  elements: `AXButton` close, `AXButton` full screen, `AXButton` minimize (the native traffic
  lights) and one empty `AXGroup` (GPUI's content view). The toolbar, the search box, the grid and
  its rows do not exist for assistive technology. The seven menu bar items are real native menus
  and are readable.
- What works without a tree: window titles (set for every window), the native menu bar with its
  accelerators, native alerts and open/save panels (dialogs, below), full keyboard use with Tab,
  Shift+Tab, the list keys and a 2 px focus ring, and the increased-contrast setting (read through
  `objc2` for the High Contrast theme, KI-060).
- Test: `ui_tab_visits_every_control_once_and_shift_tab_goes_back` (headless): from the search box
  Tab visits 17 controls once each (toggle, search box, six toolbar buttons, two empty-state
  buttons, the list, six sidebar entries) and wraps; Shift+Tab retraces the order.
- What is possible on 0.2.2 and was not tried: add `accessibilityChildren` and the NSAccessibility
  protocol to the content view with `objc2` (`class_addMethod` on the view, `NSAccessibilityElement`
  per control, frames from the layout). The app would have to describe every control, its frame in
  screen coordinates and its press action by hand, and keep that in sync with the layout every
  frame; the estimate is a few hundred lines for the toolbar and the sidebar, and a virtual list
  needs rows reported as they scroll. A newer GPUI makes this a label per element instead.
- Reduce Motion: no API in 0.2.2; it can be read with `objc2` (`NSWorkspace`), see the animation
  item. VoiceOver itself was not run (it needs a person to turn it on and listen), nor Accessibility
  Inspector.

## IME and internationalization

Verdict:
**works through GPUI's text shaping and input-method bridge; a live input source was not tried**.
Verified by two headless tests (`ui_search_box_accepts_composition_arabic_and_emoji_sequences`,
`ui_editor_accepts_input_method_composition`) and screenshots of the Fonts window (light and dark).

- Mixed-script line: the Fonts window starts with one line (`fonts::MIXED_SCRIPTS`, the same string
  in every app): Latin, Japanese, Chinese, Arabic, Devanagari, Thai and an emoji ZWJ family.
  CoreText shapes all of it: the Han and kana come from the platform fallback (neither Allo nor Obel
  Mono has them), the Arabic is joined and runs right to left inside the line, the Devanagari
  conjunct and the Thai marks are shaped, and the family is one color glyph. No tofu boxes. The
  window is 500 px high so the sample and the twelve rows fit.
- Search box and editor: both implement `EntityInputHandler` (`replace_and_mark_text_in_range`,
  `replace_text_in_range`, `marked_text_range`, `bounds_for_range` for the candidate window). The
  tests drive them with a Japanese composition (marked text replaced, then committed) and an Arabic
  word, and check that one Backspace removes a whole ZWJ family (carets move by grapheme with
  `unicode-segmentation`). While a composition is marked the search box already filters the list
  with the marked text, because every change emits `Changed`.
- Not verified: composition with a real input source (Hiragana, Pinyin). The tests call the handler
  directly; the macOS side (`NSTextInputClient` in GPUI's view) was not exercised, and the caret
  and candidate window position (`bounds_for_range`) were not looked at. Caret movement is logical,
  not visual, inside the right-to-left run. Shaping time was not measured.

## Clipboard and drag and drop

Verdict: **text, images and file drops are built in; dragging a file out needs platform code
(KI-077)**. Verified by 5 headless tests and by a real drag on the running app.

- Copy a row: Cmd+C on the list writes the tab-separated row; the context menu's `Copy as JSON`
  writes `Row::json`. Both use `cx.write_to_clipboard(ClipboardItem::new_string(..))`. Test
  `ui_copy_puts_the_row_on_the_clipboard_as_text_and_as_json` reads them back.
- Paste an image: in the editor, Cmd+V inserts text when the clipboard has a string and otherwise
  looks for a `ClipboardEntry::Image`. The image is kept in the editor view and shown above the
  text in a strip (`Pasted image`, format and size, `Shown here, not saved`, a `Clear` button) with
  `img(Arc<Image>)`; nothing is written to disk. Test:
  `ui_editor_shows_a_pasted_image_and_still_pastes_text`. A real image from the system clipboard
  was not pasted by hand.
- Drop a `.json` file on the list: `on_drop::<ExternalPaths>` on the list, with `drag_over` for the
  accent frame while a file hovers. `MainView::import_file` reads and parses on the background
  executor (`db::rows_from_json`, which takes a JSON array of the objects Export writes, or one
  object) and appends the rows; the status bar says `2 rows imported from “rows.json” · The list
  now has 100,002 rows`, or `Could not import “x.txt”: it is not a JSON file.` File > Import uses
  the same function (see Dialogs). Tests call `import_file`, because `ExternalPaths` has a private
  constructor and a drop event cannot be built outside GPUI.
- Drag a row out as a file: GPUI 0.2.2 has `on_drag` for in-app drags only. The app presses on a
  row, and after 6 px of movement with the left button down it writes `<name>.json` to a temp
  folder and calls `beginDraggingSessionWithItems:event:source:` on the content view through
  `objc2` (`platform::drag_file`: an `NSURL` pasteboard writer, the Finder icon as the drag image,
  and a small `NSObject` subclass registered at run time as `NSDraggingSource`). Git `main` has
  `start_external_drag` for this.
- Checked on the running app with synthetic mouse events (a small Swift tool posting `CGEvent`
  press, drag and release): the file icon followed the pointer, and releasing over the list
  imported the dragged row's file (`1 rows imported from “charlie-000002.json”`), so both
  directions work end to end. Dropping on Finder or the Desktop was not tried.

## Dialogs

Verdict: **native panels and alerts work through the app context; options are thin (KI-082)**.
Verified by 2 headless tests, 1 ignored test, and the running app (a real click on Delete Row, and
File > Export through System Events).

- Confirm before Delete Row: `window.prompt(PromptLevel::Warning, ..)` shows a native sheet,
  `Delete “echo-000004”?`, with `The row is removed from the list. The database is not changed.`
  and two buttons, `Cancel` (the default, answers Escape) and `Delete` (`PromptButton::Cancel` and
  `Ok`). Only `Delete` removes the row, and only the row that was asked about. Test:
  `ui_delete_row_asks_for_confirmation` (`simulate_prompt_answer`). Seen on screen, Cancel kept the
  row.
- File > Export…: `cx.prompt_for_new_path(dir, Some("items.json"))` opens the native save panel in
  the Settings export folder (Documents by default); the loaded rows in display order are
  serialized and written on the background executor, and the status bar says `12 rows exported to
  “out.json” in 4 ms`. Test: `ui_export_writes_the_rows_to_the_chosen_file` (cancel writes
  nothing). The real panel opened from the menu and Cancel left no file.
- File > Import…: `cx.prompt_for_paths` (files, one) then the same `import_file` as the drop. The
  panel has no file-type filter in 0.2.2, so a non-JSON file is refused afterwards with a status
  message. Not exercised: the test platform's `prompt_for_paths` is `unimplemented!()`, so
  `ui_import_dialog_imports_the_chosen_file` is `#[ignore]`d with that reason; the real open panel
  was not opened.
- Settings > Export Folder: `Choose Folder…` opens the native picker (`prompt_for_paths` with
  `directories: true`) and the path is shown and used by Export. It is kept for the session only.
  Same test limit; not opened by hand.
- Gaps: no color or font picker API, no custom icon or checkbox in alerts, no message or title on
  the panels (only a button label).
- One bug found while writing the tests: clearing the field that holds a task from inside that task
  drops it, which cancels the rest of it (the export stopped before the write); the field is cleared
  at the end now.

## Notifications

Verdict: **no API in GPUI 0.2.2; `notify-rust` 4 delivers without an error, but no banner was seen
and the `Show` action is unverified (KI-088, KI-089)**. Verified by a headless test (a finished
insert calls the notifier once, with the row counts) and two unit tests (the message; which
responses mean "show the window"). The banner itself was not verified.

- Wiring: `notify.rs` holds a `Notifier` global. When "Insert 10,000 Rows" finishes, `ops.rs` calls
  `notify::inserted`; the real notifier starts a thread that shows `Battle GPUI`, `10,000 rows
  inserted in 1.2 s. The table now has 110,000 rows.` with a `Show` button and blocks in
  `NotificationHandle::wait_for_response`. A click on `Show` or the body sends a message to a
  foreground task that activates the app and the main window. Scenarios and `--state` runs do not
  install the notifier, so a benchmark does not post a notification per run.
- Backend: `notify-rust` uses `NSUserNotificationCenter` on macOS (deprecated, but present on
  27.2.1), which needs no permission prompt. An unbundled binary has no identity, and the first
  version of this code made macOS show a "Choose Application / Where is use_default?" panel; the
  app now sets the sender identity (Finder's id unbundled, `dev.battle.gpui` from a bundle).
- Not verified: the banner (none appeared in four captures after a real click on the button), the
  `Show` click, and the macOS permission flow. The crate's opt-in `preview-macos-un` backend
  (`UNUserNotificationCenter`, `request_auth`) needs a bundle: check it at the packaging stage.
  Windows and Linux are not wired (`notify-rust` supports them; nothing was built there).

## File processing

Item 16. The Files page (sidebar route; File > Open File…, Opt+Cmd+O; a file dropped on the window
opens there) shows a CSV file in a sortable table or a Markdown file as rich text. Code:
`filedata.rs` (decoding, CSV chunking on the `csv` crate, sort; no UI types), `markdown.rs` (block
model, parser, renderer), `files.rs` (the view, loading, watching), `highlight_code` in
`highlight.rs`.

| Part              | What gpui 0.2.2 gives                                                                                            | What was built                                                                                                                                                                                                                                                                                                                                                                      |
| ----------------- | ---------------------------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| CSV table         | `uniform_list` (virtualized rows), `overflow_x_scroll`                                                           | Header with sort arrows, column widths from the first 200 rows, numeric columns right-aligned, horizontal scroll (header scrolls with the body), stable sort on a permutation `Vec<u32>` computed on the background executor                                                                                                                                                        |
| CSV parser        | nothing                                                                                                          | `csv` 1.4.0 (the same crate and version as the cpui and rune apps, so `csv-load` measures the framework and not the parser; it was a hand-written parser first), flexible rows padded or cut to the header width, run on the background task. Rows are stored in chunks of 4,096: one `String` plus one end offset per field, so 1.2 million fields are not 1.2 million allocations |
| Markdown          | `StyledText` with `TextRun`s, `InteractiveText` (clickable ranges), `list` (variable-height virtual list), `img` | `pulldown-cmark` events folded into blocks: headings, paragraphs with bold, italic, strike, code and links, nested lists with task items, tables with alignment, quotes, rules, fenced code, images. About 450 lines with the renderer                                                                                                                                              |
| Code blocks       | nothing                                                                                                          | `syntect` (same pure-Rust regex build as the editor): one parse per block feeds two highlighters, so the dark and light colors are stored together and a theme switch needs no re-parse                                                                                                                                                                                             |
| Local images      | `img(PathBuf)`: the asset loader reads and decodes the file when the element is first drawn                      | Fixed 128 px square with `ObjectFit::Contain`, description below                                                                                                                                                                                                                                                                                                                    |
| Off the UI thread | `cx.background_executor().spawn`, `cx.spawn_in`                                                                  | The worker reads, decodes (BOM stripped, invalid bytes become U+FFFD and are counted), parses, and sends chunks or batches of 200 blocks through an `async_channel`; the UI task applies each batch and keeps the first-visible and last-visible frame times. Cancel sets a flag the worker checks per chunk                                                                        |
| Watch             | `notify` 9 (not gpui)                                                                                            | The watcher watches the folder (atomic replaces are seen), filters by file name, and sends `Instant::now()` into a channel; the UI task reloads. A reload keeps the old content on screen until the first batch of the new one arrives                                                                                                                                              |

How a presented frame is detected is the same as everywhere else (`frame_presented`, KI-028).

Gaps and limits:

- No Markdown or table widget (hand-built, counts as "Widget breadth" by hand: two).
- The open panel has no file-type filter (KI-082), so another type is refused after it is chosen.
- Allo is embedded without italics and gpui (0.2.2 and 0.3.0) does not synthesize them: `*emphasis*`
  renders upright (the run still has `FontStyle::Italic`, so it works with a font that has the
  style).
- syntect's default syntaxes have no TOML, TypeScript, or Dockerfile grammar: those blocks stay
  plain (the fixture's `toml` blocks).
- The file is read into memory before parsing (21 MB CSV, 1 MB Markdown): not streamed from disk.
  The parse itself streams to the view in chunks.
- Images decode when their block is first drawn, so `md-load` does not include image decoding.
- Selecting and copying text out of the Markdown view is not built: `StyledText` has no selection.
- Local verification (macOS arm64, release build, one run each, window uncovered): `csv-load`
  100,000 rows x 12 columns, 21.5 MB: parse 49 ms, first rows visible 43 ms, all visible 69 ms (with
  `csv` 1.4.0). `csv-sort` on `score`: 7 ms off the UI thread, 35 ms to the frame. `md-load` 1 MB,
  6,430 blocks, 173 images: parse and highlight 315 ms, first frame with blocks 147 ms. `md-scroll`
  at 2,000 px/s: p50 16.67 ms, p99 20 ms, 0 dropped. `file-watch`: write to event about 12 ms, to
  visible frame about 43 ms median. Raw single runs: `results/tmp/gpui-check/`.
- Not done: a real Finder drop on the window (KI-077: `ExternalPaths` cannot be built, the test
  calls the open function directly), and the Open File panel by hand (headless tests cannot open
  it).

## Scrollbars

Design spec: docs/design.md "Scrollbars". GPUI 0.2.2 ships no scrollbar element. It exposes the
numbers a bar needs: `ScrollHandle::offset`, `max_offset`, `bounds`, `set_offset` (also inside
`UniformListScrollHandle`, whose `base_handle` is public), and for `ListState`
`max_offset_for_scrollbar`, `scroll_px_offset_for_scrollbar`, `set_offset_from_scrollbar`,
`scrollbar_drag_started` and `scrollbar_drag_ended`. The widget that uses them lives in Zed's `ui`
crate, not in `gpui`.

Built in `scrollbar.rs` (about 300 lines with tests): a `ScrollSource` trait over those three
handle types and one `canvas` element per axis. It paints a rounded thumb (`text_muted` at 50%,
80% while dragged; 7 px, 11 px under the pointer; 24 px minimum length), handles thumb drag, track
click (one page, Option-click jumps to the spot), and fades the thumb out 0.9 s after the last
scroll. An idle bar asks for no frames (`request_animation_frame` only during the linger and the
fade). "Show scroll bars: Always" and a connected mouse are read from
`NSScroller.preferredScrollerStyle` through `objc2` (at most once a second; GPUI has no
notification for it), which switches to the legacy look with a visible track. `BATTLE_SCROLLBARS`
(`always` or `overlay`) overrides the system for screenshots and tests.

Where it is used: the CSV table (both axes) and the Markdown view, the terminal scrollback, the
data grid (vertical, and horizontal when the columns need more than the window: the header and
rows scroll together under a sticky header), the Images grid, the code editor and plain textarea,
and the About credits list. The sidebar and the layout demo have nothing that scrolls today
(six fixed sidebar entries; the demo is laid out to fit), so they have no bar; the sidebar's
`overflow_y_scroll` plus a bar is the same four lines when it grows.

Limits: the bar overlays the content (it does not reserve a gutter, so legacy mode covers 14 px of
the rightmost column); no inertia or rubber-band; the thumb does not follow a drag past the track
end the way AppKit's does; arrow-key and page-key scrolling belong to each view. Tests: thumb
geometry, drag mapping, fade, and a headless drag and track click on a scrolled box.

## Charts and dynamic visualization

Item 18. View > Charts opens a window (`charts.rs`) with a live line chart, a bar chart and a
scatter plot, all drawn with `canvas`, `PathBuilder`, and `paint_quad` from the seed tables
(`metrics`, `items`, `points`). The data grid has a sixth column, `Trend` (120 px), with a 32-point
sparkline (series `id % 4`, from `t = id % 19968`, a 1.5 px line scaled to the min and max of its
own 32 points, inset 4 px, colored accent, success, warning, danger by `id % 4`, the same order as
the live chart's series); the 80,000 `metrics` rows are read once on a
background task (about 0.3 MB of `f32`). The scenarios show one chart alone in the main window
(`chart-stream`: the live chart; `chart-interact`: the scatter plot), so the frames they measure
draw only that chart.

| Capability      | GPUI 0.2.2                                                     | Notes                                                                                                                      |
| --------------- | -------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------- |
| Drawing element | `canvas(prepaint, paint)`                                      | prepaint stores the bounds, paint draws                                                                                    |
| Polyline        | `PathBuilder::stroke(width)` + `move_to`/`line_to` + `build()` | one path holds at most 65,535 vertices (a `u16` index buffer), so a 10,000-point series is drawn as pieces of 1,500 points |
| Rectangles      | `paint_quad(fill(bounds, color).corner_radii(r))`              | bars, scatter points, grid lines                                                                                           |
| Many primitives | `paint_layer(bounds, ..)`                                      | see below                                                                                                                  |
| Hit testing     | none for canvas content                                        | hover finds the nearest point by scanning all 100,000 (under 1 ms)                                                         |
| Zoom and pan    | `on_scroll_wheel`, `on_mouse_move` with `pressed_button`       | no pinch event (KI-024); wheel zooms around the pointer, drag pans                                                         |
| Animation       | none for canvas                                                | the bars grow over 600 ms with an ease-out computed in paint and `request_animation_frame`                                 |
| Gradients       | `linear_gradient` (two stops)                                  | not used; fills are solid theme colors                                                                                     |
| Chart widget    | none                                                           | all four charts are hand-built (about 600 lines with tests)                                                                |

What the measurements showed (macOS arm64, release, 60 Hz display, single local runs, raw lines in
`results/tmp/gpui-check/`):

- **`paint_quad` costs a bounds-tree insert each.** The first scatter plot painted 100,000 quads
  one by one and a frame took 540 ms (about 5.4 us a quad, measured inside the paint closure): every
  primitive outside a layer is ordered against the ones before it. Wrapping the points in one
  `window.paint_layer(bounds, ..)` gives them a shared order and the same frame costs under 16 ms:
  `chart-interact` went from p50 604 ms to 16.67 ms (p99 21.6 ms, 0 dropped), hover to tooltip
  p50 26 ms. This is the largest single fix in the batch and it is not in the docs; it was found by
  timing the closure and reading `Scene::insert_primitive`.
- **The live chart runs at the display rate**: 4 series x 10,000 points, stroked and tessellated
  on the CPU every frame, 60 appended points per second per series, p50 16.67 ms, p99 18.6 ms,
  about 54% of one core.
- **Memory:** the first seconds of stroking raise RSS by about 1.5 GB and it stays flat after that
  (3 s, 6 s and 12 s runs all grew 1.55 GB), so it is a buffer pool or vertex storage, not a leak.
  Not traced to the Metal instance buffers or the tessellator.
- Not done: axis labels and ticks, a legend toggle, a gradient under the line, the sparkline as a
  cached element (it repaints with the row), and pointer events injected into the real window (the
  scenario calls the hover handler; tests cover zoom, pan and hover on the headless window).

## Embedded terminal

Item 19. View > Terminal (Ctrl+Backquote) opens a window with the user's login shell; the `term-*`
scenarios run fixed commands in the main window. Engine: `rio-vt` 0.6.0 (the version pinned in
`docs/research/terminal-engine.md`), keys, paste and mouse reports from the shared
`term_input.rs` (copied unchanged, `make check-shared` passes). Code: `term.rs` (engine wrapper, no
UI types, with tests against real PTYs), `terminal.rs` (view, drawing, input).

| Part                  | How it is done in GPUI 0.2.2                                                                                                                                                                                                                                                                                                                                                                                      |
| --------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Reader thread to UI   | `EventListener::send_event` runs on the reader thread and pushes to a bounded(1) `async_channel`; a foreground task calls `cx.notify()`. A flood is one pending wake-up. `damage_event_in_flight` is reset in `sync()` as the engine notes require                                                                                                                                                                |
| Drawing the grid      | A `canvas` paints the rows. The engine copies only dirty rows into the snapshot (`snapshot_visible`); only those rows are shaped again (`TextSystem::shape_line`, one line per run of narrow cells, each wide character alone so a fallback glyph cannot shift the columns) and the shaped lines are cached, so every frame paints cached lines. Backgrounds, selection and cursor are quads in one `paint_layer` |
| Font                  | Obel Mono 13 px, 17 px lines; the cell width is the advance of `m`, measured once from the font                                                                                                                                                                                                                                                                                                                   |
| Colors and attributes | True color, 256 colors, 16 ANSI colors (own palette for dark and light), bold (Obel Mono Bold), underline, strikeout, inverse, dim, hidden. No italic face, no blink, no underline styles beyond a line                                                                                                                                                                                                           |
| Cursor                | Block, drawn translucent; not blinking, hidden while scrolled back                                                                                                                                                                                                                                                                                                                                                |
| Selection and copy    | Mouse drag selects through the engine's `Selection` (Simple), Cmd+A selects everything, Cmd+C copies `selection_to_string()`, Cmd+V pastes with bracketed paste when the program asked                                                                                                                                                                                                                            |
| Scrollback            | 10,000 lines (engine setting); wheel scrolls; the scrollbar maps the history onto a `ScrollSource`                                                                                                                                                                                                                                                                                                                |
| Mouse reporting       | When a program asks (modes 1000/1002/1003, SGR or X10), press, release, motion and wheel go through `encode_mouse`; Shift gives the mouse back to selection                                                                                                                                                                                                                                                       |
| Keys                  | `on_key_down` maps keystrokes to the shared encoder; Tab and Shift+Tab have their own key context bindings because the app's global Tab binding is focus traversal; Cmd chords stay with the app                                                                                                                                                                                                                  |
| Resize and reflow     | The canvas computes columns and rows from its bounds in `prepaint`; when they change it calls `Crosswords::resize` (reflow under the lock) and sends the PTY size                                                                                                                                                                                                                                                 |

Gaps (recorded, not faked):

- No IME composition in the terminal (the view is not an `EntityInputHandler`): Japanese or Pinyin
  input does not reach the shell, only keys that produce text directly (dead keys included).
- No text italic, no blink, no kitty keyboard protocol or `modifyOtherKeys` (all apps skip these),
  no hyperlinks (OSC 8), no images (sixel, iTerm2, kitty graphics) although the engine can parse
  them.
- Emoji ZWJ sequences and combining marks live in the engine's per-cell extras and the view reads
  only the first scalar of a cell, so they draw as their first codepoint.
- Cursor does not blink; selection by word or line (double and triple click) is not wired.
- The `scrollback` limit is the engine's; the view cannot clear it (no Cmd+K).
- GPUI cannot inject key events into a window outside tests, so `term-echo` writes to the PTY
  through the same function the key handler ends in; the headless tests do press keys
  (`simulate_keystrokes`).

Measurements (macOS arm64, release, 60 Hz, one run each, `results/tmp/gpui-check/`):

- `term-flood` (10 MiB `cat` through the PTY): parsed in about 100 ms (reader thread), final screen
  presented at about 150 ms, frame p99 16.7 ms while it ran, 0 dropped. The engine is fast
  because the parse runs on its own thread and the view only copies the rows that changed.
- `term-echo`: keystroke to presented glyph p50 26.5 ms, p99 26.9 ms (two frames: the wake-up
  and the draw after it), CPU 4.5% over the run.
- `term-resize`: 10,000 lines of 150 characters in the scrollback, window grown by 320 x 180 px:
  `Crosswords::resize` returned in 8.4 ms, the new size was visible in 63 ms, one dropped frame;
  RSS with the scrollback full 130 MB.

The engine sketch in `terminal-engine.md` did not compile as written: `Machine::new` returns a
`Box<dyn Error>` that is not `Send + Sync`, so `std::io::Error::other(error)` fails
(`dyn StdError cannot be sent between threads safely`); `error.to_string()` fixes it. `Wide` also
has a `LeadingSpacer` variant the note does not list.

## Web view embedding

Item 13. View > Web View (Cmd+Shift+W) opens a window with a toolbar (Back, Forward, Reload, the
address, the WebGL renderer the page reported) over `https://browserleaks.com/webgl`.
**Embedded in the native layout**, not a separate window. GPUI 0.2.2 has no web view; the app uses
`wry` 0.58 (`webview.rs`). `WebViewBuilder::build_as_child(&window)` takes any `HasWindowHandle`,
and GPUI's `Window` is one, so the `WKWebView` becomes a child view of the window's content view.

| Part                  | How                                                                                                                                                                                                                                                          |
| --------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| Embedding             | The placeholder under the toolbar is a `canvas`; its `prepaint` creates the web view on the first frame (it needs the `Window` and the final bounds) and calls `set_bounds` whenever the bounds change, so resizing the window or the toolbar moves the page |
| Rust to JS            | After the page-load `Finished` callback, `evaluate_script_with_callback` appends a banner to the page ("Battle GPUI: hello from Rust"); the callback result is the acknowledgement                                                                           |
| JS to Rust            | An initialization script posts `{userAgent, renderer}` through `window.ipc.postMessage` after the page's `load`; the toolbar shows the WebGL renderer (`Apple GPU` here; WebGL 2 is available)                                                               |
| Navigation events     | `with_on_page_load_handler` (Started, Finished) updates the address and status; `with_navigation_handler` is available to veto navigations (not used)                                                                                                        |
| Back, Forward, Reload | `history.back()`, `history.forward()` through `evaluate_script`, `WebView::reload`                                                                                                                                                                           |
| Threading             | The handlers run on the main thread and only push to an `async_channel`; a foreground task applies them                                                                                                                                                      |

Local run (`webview` scenario, macOS arm64, internet available, one run): page `load` after
1.1 to 2.2 s, frames of the native UI p99 18.7 ms with one dropped frame (75 ms, the web view
being created) while it loaded, the app's RSS +20 MB and the WebKit helper processes about 137 MB
more; processes 2 to 5 (the app plus the WebKit services). WebKit helpers are launchd services,
not children of the app, so the count is every `com.apple.WebKit` process on the machine, not only
ours (documented in the scenario notes).

Limits and gaps:

- The child view sits above the GPUI content: menus or tooltips of the GPUI layer that overlap
  the page are hidden behind it, and GPUI's mouse events do not reach the area (the web view takes
  them). The toolbar and the page therefore do not overlap.
- Keyboard focus: clicks inside the page focus the web view; GPUI's key bindings (Cmd+W and the
  rest) reach the app only while the toolbar has focus. Not tested with Tab or the menu bar open.
- Cookies and storage: the default `WKWebsiteDataStore` is shared across wry web views in the
  app; no isolation is configured.
- The headless test platform has no native window handle, so the embedding test is `#[ignore]`d;
  the script constants and the bounds conversion are unit-tested.
- Not tried: a transparent or vibrant GPUI window behind the page, dragging the window by the
  toolbar (the toolbar is not a titlebar here), DevTools, downloads, `wry` on Windows or Linux.

## Single instance, deep links, Dock, autostart, Keychain

Items 9 to 11 (`integration.rs`, Settings in `routes.rs`, `main.rs`, `platform.rs`). Logic is plain
`std` and tested without a window; what needs a bundle or a person is listed last.

| Item            | What GPUI 0.2.2 gives                                                                 | What was built                                                                                                                                                                                                                                                                                                                                                                                                               |
| --------------- | ------------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Single instance | nothing                                                                               | A Unix socket in the temp folder (`battle-gpui-<uid>.sock`): a launch connects to it and sends one line (`focus` or its `battle-gpui://` argument) and exits with `ALREADY_RUNNING`; the first instance listens on a thread and a foreground task activates the window and opens the link. A stale socket left by a crash is replaced. Only normal launches take part (not scenarios, states, or `--exit-after-first-frame`) |
| Deep links      | `Application::on_open_urls` (macOS `application:openURLs:`) and `register_url_scheme` | `battle-gpui://row/<id>` opens that row's page, `battle-gpui://route/<path>` any route; the same handler serves the socket message and `on_open_urls`; a bad link says so in the status bar. Registering the scheme needs the bundle's `Info.plist` (packaging stage)                                                                                                                                                        |
| Dock badge      | nothing                                                                               | `NSApp.dockTile.badgeLabel` through `objc2`, set from the shared state whenever a child window opens or closes (the number of open child windows; zero clears it)                                                                                                                                                                                                                                                            |
| Dock menu       | `App::set_dock_menu(Vec<MenuItem>)`                                                   | "Open Window", the same action as File > Open child                                                                                                                                                                                                                                                                                                                                                                          |
| Launch at login | nothing                                                                               | A LaunchAgent plist in `~/Library/LaunchAgents/dev.battle.gpui.plist` (`RunAtLoad`) toggled from Settings; it works unbundled, unlike `SMAppService` (needs a bundle). macOS reads the folder at the next login, so the app does not call `launchctl`                                                                                                                                                                        |
| Keychain        | nothing                                                                               | `security-framework` generic password (service `dev.battle.gpui`): Settings saves a dummy token, reads it back (shows only that it matches) and removes it                                                                                                                                                                                                                                                                   |

Verified here: the two-instance flow with a real second process (`gpui-bench battle-gpui://row/7`
printed `ALREADY_RUNNING`, the first window showed the item 7 page), the deep-link parser and
handler, the socket and stale-socket logic, the LaunchAgent file, and the Keychain round trip (the
ignored test, run once by hand; it did not prompt). Not verified: the Dock badge and Dock menu on
screen (a script cannot read the Dock), a URL opened from Safari (the `open -a` path was used
instead, as agreed), and the login item at a real login.

From the bundle (phase 3, `scripts/package-macos.sh --out=results/tmp/phase3/gpui gpui`, always
`open -a <path>`, stdout through `open --stdout`; `main.rs` prints `OPENED=<url> ROUTE=<path>` for
each handled link or file):

| Case                               | Cold (app not running)                                    | Warm (running)                                                                                                  |
| ---------------------------------- | --------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------- |
| `battle-gpui://row/12`             | pass: `ROUTE=/item/12`                                    | pass: `ROUTE=/item/12`                                                                                          |
| `battle-gpui://route/files`        | pass: `ROUTE=/files`                                      | pass: `ROUTE=/files`                                                                                            |
| `open -a app data.csv`             | pass: Files page, CSV table (checked in a window capture) | pass: `ROUTE=/files`, `data-bom.csv` shown in the table                                                         |
| `open -a app doc.md`               | pass: Markdown rendered (window capture)                  | pass: `ROUTE=/files`                                                                                            |
| `open -n -a app` (second instance) | not applicable                                            | pass: the second process printed `ALREADY_RUNNING`, exited, the first stayed the only process and was frontmost |

GPUI 0.2.2 delivers a file opened with the app through the same `application:openURLs:` callback as
`file://<absolute path>` (percent-encoded), so `on_open_urls` is the only hook needed. Cold launches
start with the link or file already queued: Launch Services sends the Apple Event right after launch
and the callback fires before the first frame. The rows for `battle-gpui://row/<id>` need a
database: a bundle launched from Finder has no `--db`, so the row page shows "missing" unless the
app is started with `--args --db=<path>` (the cold run above did) or the row is already loaded.

The scheme is `battle-gpui://` (each app has its own, `battle-<key>`, registered by
`scripts/package-macos.sh`); plain `battle://` links are no longer handled (`SCHEME` in
`integration.rs`, tested). Re-check from the bundle after the change: the `Info.plist` lists
`battle-gpui`; the parser rejects `battle://row/1`; running `gpui-bench battle-gpui://row/12` and
then `battle-gpui://route/files` as a second launch was checked by the CLI path only (see KI-147
for `open -a`). The bundle's `Info.plist` lists `battle-gpui` (PlistBuddy).

## Animation

Item 12 and docs/design.md "Motion". `motion.rs` holds the easing (`cubic-bezier(0.2, 0, 0, 1)`
solved by bisection), the duration tokens (the theme files' `motion` group is now parsed into
`Theme::motion_fast_ms` and `motion_normal_ms`, with the spec's 120 and 200 ms when a theme file
has none) and color blending.

What GPUI 0.2.2 provides: `Animation::new(duration).with_easing(f)` and
`AnimationExt::with_animation(id, animation, |element, t| ..)` (the closure gets the eased
progress and returns the changed element; the animation belongs to the element's id and runs
again only when that element is created again, so a changed id restarts it and an unchanged one
does not; `repeat()` and `bounce` exist). Animations are interruptible only in the sense that
changing the id starts a new one from zero; there is no "continue from the current value".
Missing: transforms on elements (scale, rotate: `Transformation` exists only for SVGs), transitions
on state change (hover, focus, enabled), springs, a Reduce Motion setting (read through `objc2`
at the moment an animation starts; no change notification), and animation of layout size other than
by hand-computing it in `render` (the sidebar does).

Built:

| Spec row                                                                                     | Status                                                                                                                                                                                                 |
| -------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| Child window open                                                                            | Done: the content fades in and slides up 12 px over `normal_ms`; with Reduce Motion it fades over `fast_ms` and does not move. Scaling from 96% is not possible (no transform), so the slide stands in |
| Grid row selection                                                                           | Done: the selected row's highlight fades in over `fast_ms` and starts when a row becomes selected, so it follows the keyboard selection (the row that loses it drops it at once)                       |
| Sidebar collapse                                                                             | Done earlier (`sidebar.rs`, 200 ms, none with Reduce Motion)                                                                                                                                           |
| Button hover and press scale, enable fade, focus ring growth, toggles                        | Not built: hover and focus are instant `hover()` and `focus()` style refinements; a fade or a scale needs per-element state and a transform                                                            |
| Sort arrow rotation                                                                          | Not built (no rotation of text)                                                                                                                                                                        |
| Sidebar selection slide, tooltip delay, banner slide, progress easing, spinner, rows fade in | Not built                                                                                                                                                                                              |

Measured: `multiwindow` (five children opening one after another, each with the content animation)
over three runs: open total 289 to 298 ms, frame p99 24 to 31 ms (one frame a little over a refresh
interval while a window is created), 0 dropped frames by the schema's definition, CPU 43 to 46%.
There is no run without the animation to compare against, so this is the cost with it, not the cost
of it. Not verified: Reduce Motion switched on in System Settings while the app runs.

## Next steps

Batch C is built for gpui 0.2.2 (items 9 to 13, 16, 18, 19, scrollbars, and the part of the motion
spec GPUI can do). What is left needs a person, a bundle, or a newer GPUI:

- By hand: the Dock badge and Dock menu on screen, Reduce Motion switched on while the app runs
  (child windows and the sidebar), the "Show scroll bars" system setting switched while the app
  runs, the Open File panel, a real Finder drop on the window, IME input in the terminal (not
  built, KI-108), the terminal in a real shell session (`vim`, `less`, mouse reporting), and the
  web view with the keyboard and the menu bar.
- At the packaging stage: the `battle-gpui://` URL scheme (`Application::register_url_scheme` and
  the bundle's `Info.plist`), links from Finder and Safari, the login item at a real login, the
  notification permission flow.
- Motion rows not built (KI-118): button press scale, hover and focus fades, sort arrow rotation,
  sidebar selection slide, tooltip delay, banner slide, progress easing, spinner, rows fading in.
  The first three need element transforms or state-change transitions that 0.2.2 does not have.
- Findings worth a second look in the full benchmark: `chart-stream` raises RSS by 1.5 GB within a
  second of stroking 40,000 points a frame (KI-105), the `paint_layer` fix for 100,000 quads, and
  the terminal's one dropped frame at a resize.
- Duplicate number: KI-101 is used by this app's scrollbar entry (Framework gaps) and by a rune
  entry (Not yet verified); the main session should renumber one.

Earlier batches' open checks (VoiceOver and a real input source, the notification banner, the open
and folder panels, a real trackpad swipe) are in `KNOWN_ISSUES.md` "Not yet verified".

## Hot reload

Verdict: no working hot reload (see the result at the end of this section). GPUI 0.2.2 has no hot
reload of its own (searched `gpui-0.2.2` for `hot_reload`/`hotreload`: no hits; main has a
`gpui_hot_reload` cfg hook, not published). The tool that can work with a plain Rust binary is
Dioxus's `subsecond` (`dx serve --hotpatch`).

- Setup in the app: cargo feature `hotpatch` (optional deps `subsecond =0.7.10`,
  `dioxus-devtools =0.7.10`), `subsecond::call` around the main window render, a handler that calls
  `refresh_windows()` after a patch, and `dioxus_devtools::connect_subsecond()`. Release builds do
  not include any of it. `dx` itself: `cargo install dioxus-cli --locked` (0.7.10), about 10 minutes
  of compile on this machine.

## Keep Running When Closed

Built by hand; gpui 0.2.2 has what it needs. `Application::on_reopen` (`app.rs:198`, macOS
`applicationShouldHandleReopen:hasVisibleWindows:` at `platform/mac/platform.rs:94`) delivers the
Dock icon click, and the process does not quit when the last window closes. The setting is
`UiState.keep_running` (`--keep-running` or `<data>/settings.json`, see `settings.rs`), toggled from
the tray `CheckMenuItem` and from Settings, both through `actions::set_keep_running`.
`ui::close_effect(event, hide_from_dock, keep_running)` is the one decision for the closing table
(unit-tested). Checked on the release binary: with the setting on, the close button closed the
windows while the process and the Dock icon stayed; a Dock click reopened main (`reopen` log line,
new `WINDOW_ID`); app-menu Quit exited; with it off, close quit; the tray checkbox rewrote
`settings.json`. See KI-145 for what was not driven.

## App folders and logging

Verdict: **no, not built in** (gpui 0.2.2 ships no folder API and no logger). The bench app uses
`shared/app_log.rs` with `builtin = None`.

- Folder API: none. A case-insensitive search of `gpui-0.2.2/src` for `data_dir`, `app_support`,
  `application support`, `Library/Logs`, `config_dir`, and `log_dir` found nothing. The nearest call
  is `App::app_path()` (`gpui-0.2.2/src/app.rs:1095`), the path of the `.app` bundle (an error when
  not run from a bundle), which is not a data folder. Zed's `paths` crate is not part of gpui.
- Logger: none installed and no rotation. gpui logs through the `log` facade
  (`log::error!` in `app.rs`) and leaves the choice of logger to the app; searching for
  `set_logger` and `env_logger` found no hit.
- What the app does: `app_log::resolve("dev.battle.gpui", None)` gives
  `~/Library/Application Support/dev.battle.gpui` and `~/Library/Logs/dev.battle.gpui`
  (`APP_DATA_DIR` and `APP_LOG_DIR` override them); `app_log::init` writes
  `gpui-bench.log`, rotates at 5 MB, and chains the panic hook (`crash::install_hook` runs first).
- Wiring in the app: `src/main.rs` (init before anything logs), `editor::set_data_dir` (fixture
  lookup: `--fixtures`, then the data folder, then `results/tmp`), the installed `battle.db` as the
  default for interactive runs and `--state`, `AppFolders` global plus the Help > Show Log Folder
  action (`open <logs>`), and `log::info!` calls in `ops::finish`, `files::load`,
  `platform::announce_window`, deep links, tray-only switches, and the quit paths. Scenarios and
  `--exit-after-first-frame` keep the paths they are given.
- Verified with temp folders (`APP_DATA_DIR=<tmp>/data APP_LOG_DIR=<tmp>/logs`, no `--db`, after
  `make install-data APP=gpui`): the grid loaded 10,000 rows from `battle.db`; the log holds the
  startup line, `window opened: main`, and `DbLoad done in 149 ms (10000 rows)`; Help > Show Log
  Folder opened Finder on the log folder (`/private/tmp/.../logs/`, read back from Finder).

## DX notes

Friction log from building `apps/gpui-bench`. Times are rough, taken from the order of work; no
stopwatch was used.

| What I tried                                                                                                             | What went wrong                                                                                                                                                                                                                                                                                                                                                                                                                          | Fix and cost                                                                                                                                                                                                         |
| ------------------------------------------------------------------------------------------------------------------------ | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| GPUI 0.3.0 text (2026-12-30)                                                                                             | The app built, passed its tests, and drew no text at all: `gpui_platform` needs `features = ["font-kit"]`, which is off by default (KI-156). Found only by looking at a screenshot.                                                                                                                                                                                                                                                      | not timed                                                                                                                                                                                                            |
| Git dependency on zed `main` (planned in the research)                                                                   | Not built in the end: the decision changed to crates.io `=0.2.2` before the first successful build. Fetching the zed git repo alone took 2 min 56 s.                                                                                                                                                                                                                                                                                     | Switched. About 20 call sites changed (list under "Version/commit").                                                                                                                                                 |
| First build of 0.2.2 after the switch                                                                                    | `failed to select a version for core-foundation` (stale `Cargo.lock` from the git attempt)                                                                                                                                                                                                                                                                                                                                               | `cargo generate-lockfile`. 1 minute.                                                                                                                                                                                 |
| `cargo build --release` on a machine with Xcode but no Metal toolchain                                                   | `error: cannot execute tool 'metal' due to missing Metal Toolchain; use: xcodebuild -downloadComponent MetalToolchain` from `gpui`'s `build.rs`. The README lists Xcode as a requirement, not the separate component.                                                                                                                                                                                                                    | Feature `runtime_shaders`, which costs start-up time. Needed a decision about what to install.                                                                                                                       |
| Reading API from `vendor/gpui` (it is `main`) while depending on 0.2.2                                                   | Guessed wrong on `Window::refresh_interval`, `WindowOptions::inactive_frame_interval`, `on_window_closed(\|cx, window_id\|)`, `EntityInputHandler::set_selected_text_range`, `WindowKind::Dialog`, `gpui_platform::application()`. Each showed up as a compile error, not a runtime surprise.                                                                                                                                            | Re-read the 0.2.2 source for each. About 15 minutes in total. For an AI assistant this is the main hazard: GPUI has no docs site per version, and training data and `main` disagree with the published crate.        |
| Text input                                                                                                               | No widget. Copied `examples/input.rs` (main version first: 5 trait errors, then the 0.2.2 version) and added events, undo/redo, theming and focus.                                                                                                                                                                                                                                                                                       | 700 lines of code, about 1 hour including the rework.                                                                                                                                                                |
| `cx.background_spawn`, `cx.new`, `update_global`                                                                         | `no method named ... found`; the compiler suggested the right trait import (`AppContext`, `BorrowAppContext`).                                                                                                                                                                                                                                                                                                                           | 1 minute each, but non-obvious for a newcomer: methods live on traits that are not in the prelude.                                                                                                                   |
| `uniform_list(...).track_scroll(&handle)`                                                                                | `expected UniformListScrollHandle, found &UniformListScrollHandle`; the method shadows the `StatefulInteractiveElement` one.                                                                                                                                                                                                                                                                                                             | Pass by value (clone).                                                                                                                                                                                               |
| `tray-icon` event handler                                                                                                | `MenuEvent::set_event_handler` takes `Option<Arc<dyn Fn>>`, `TrayIconEvent`'s takes a closure. Not GPUI, but cost a build cycle.                                                                                                                                                                                                                                                                                                         | Wrapped in `Arc`.                                                                                                                                                                                                    |
| Tray plus global hotkey                                                                                                  | `global hotkey Ctrl+Opt+Space not registered: HotKey already registered` (reserved by macOS input-source switching).                                                                                                                                                                                                                                                                                                                     | Moved to Ctrl+Opt+Cmd+B, which registers.                                                                                                                                                                            |
| Frameless child window                                                                                                   | `titlebar: None` still shows the three native buttons; there is no option to hide them.                                                                                                                                                                                                                                                                                                                                                  | objc2 + `raw-window-handle` (about 30 lines in `platform.rs`).                                                                                                                                                       |
| Custom 40 px titlebar drag                                                                                               | No built-in drag for a transparent titlebar region on macOS (`start_window_move` is Wayland/X11 only).                                                                                                                                                                                                                                                                                                                                   | objc2 `performWindowDragWithEvent:`. Unverified by hand.                                                                                                                                                             |
| Menus                                                                                                                    | No checkmarks, enable flags or context menus.                                                                                                                                                                                                                                                                                                                                                                                            | Rebuilt menus on state change; hand-built context menu. About 150 lines of workaround code.                                                                                                                          |
| `on_next_frame` for "first frame"                                                                                        | On 0.2.2 it does not request a frame. It works anyway on macOS because the display link ticks at every vsync; this would need a re-check on Linux/Windows.                                                                                                                                                                                                                                                                               | Documented definition under "Bench app implementation".                                                                                                                                                              |
| Tests with `--release`                                                                                                   | `debug_selector`/`debug_bounds` are compiled out without `debug_assertions`. Raw window handle panics in test windows.                                                                                                                                                                                                                                                                                                                   | Fixed click coordinates from layout constants; `cfg(test)` guard. About 20 minutes.                                                                                                                                  |
| `subsecond::call` around `render`                                                                                        | `captured variable cannot escape FnMut closure body` (the `impl IntoElement` return borrows `self`).                                                                                                                                                                                                                                                                                                                                     | `.into_any_element()` inside the closure.                                                                                                                                                                            |
| `cargo-packager-updater`                                                                                                 | `Updater::check()` does not verify signatures, so a tampered manifest passes the check.                                                                                                                                                                                                                                                                                                                                                  | Recorded; verification only exists in the download path.                                                                                                                                                             |
| `Rgba::opacity`, `try_global_mut` (my guesses)                                                                           | `error[E0599]: no method named `opacity` found for struct `gpui::Rgba``; `App` has no `try_global_mut` (use `has_global` + `global_mut`).                                                                                                                                                                                                                                                                                                | Two invented APIs, about 2 minutes. Counts for AI-assistant fit.                                                                                                                                                     |
| Activation policy                                                                                                        | Not in 0.2.2; the research note said it existed because `main` has it.                                                                                                                                                                                                                                                                                                                                                                   | About 30 lines of `objc2`, 20 minutes including testing with System Events.                                                                                                                                          |
| Menu actions that need the main window                                                                                   | `main.update(cx, ...)` inside `cx.on_action` worked from the menu, but `cx.active_window()` is `None` while the app is not active, so File > Close Window did nothing under scripted clicks.                                                                                                                                                                                                                                             | Moved Cmd+W handling into the view (`on_action` on the focused element). About 15 minutes of guessing before reading `active_window`.                                                                                |
| Tray animation state                                                                                                     | No timer API besides `background_executor().timer`; a fixed-deadline loop avoids drift.                                                                                                                                                                                                                                                                                                                                                  | 100 lines, no surprises.                                                                                                                                                                                             |
| Scenario schema                                                                                                          | `Window::on_next_frame` is the only frame hook, so "presented frames" are draw requests; idle needed a passive mode (count `render` calls) so idle CPU is not inflated by forced redraws.                                                                                                                                                                                                                                                | Two recording modes plus a note in the JSON. About 1 hour.                                                                                                                                                           |
| `update-check`                                                                                                           | `Updater::check()` verifies nothing (KI-032); the signature check only runs inside `Update::download`.                                                                                                                                                                                                                                                                                                                                   | `verify_ms` is download plus verify.                                                                                                                                                                                 |
| Build time                                                                                                               | Dropping `runtime_shaders` made the `gpui` build script run `metal`: clean build of the app crate went from a few seconds (cached deps) to 1 min 2 s once.                                                                                                                                                                                                                                                                               | None needed.                                                                                                                                                                                                         |
| Routing                                                                                                                  | No router; nothing to copy from `examples/`. Looked for a swipe event and found `swipeWithEvent:` mapped to `MouseButton::Navigate` in `events.rs`, which made the gesture free.                                                                                                                                                                                                                                                         | Hand-built router and sidebar, about 570 lines with tests. About 1.5 hours including the toolbar wrap and the test coordinates it broke.                                                                             |
| Theme choice, accent, theme file                                                                                         | No theme API. `NSColor.controlAccentColor` through `msg_send!` needed `getRed:green:blue:alpha:` with `&mut f64`, which worked first time; `notify` 9 needed no changes from 8's API. A theme switch measured over six windows needed `window.window_handle()` and per-handle `update`, since nested updates of the active window error.                                                                                                 | About 2 hours including the scenario and the menu check prefixes.                                                                                                                                                    |
| Editor, syntax highlighting, input method                                                                                | No text widget to copy: `examples/input.rs` is single-line. `Window::dispatch_event` is `pub` but returns a private type, so `error: type `gpui::window::DispatchEventResult` is private` at the call (even with `let _ =`). Row clicks for `input-latency` needed an `NSEvent` posted through `objc2`.                                                                                                                                  | About 4 hours for the buffer, the view, the input handler, syntect, tests and the scenarios; the clicks 20 minutes. The first run of the editor drew correctly, which the compiler errors before it did not predict. |
| Layout demo, stress tree, resize                                                                                         | No way to time layout from the app: frame times hide it at 60 Hz. A wrapper `Element` between `request_layout` and `prepaint` works because layout is computed in between. `grid_cols` takes a count only.                                                                                                                                                                                                                               | About 1 hour including the scenarios.                                                                                                                                                                                |
| Images window and `images` scenario                                                                                      | `Image::to_image_data` needs an `SvgRenderer`, a type 0.2.2 does not export, so a helper with that parameter does not compile; `on_next_frame` callbacks never run in the test platform, so a test that waited for a presented frame hung at `Decoding`.                                                                                                                                                                                 | A closure captures the renderer; the done state no longer waits for a frame. About 1.5 hours including the screenshots.                                                                                              |
| Accessibility, IME, Fonts mixed-script line                                                                              | The AX tree was empty to every query (only the traffic lights and an empty group), so there was nothing to label; `simulate_keystrokes("tab")` did nothing in a test because `cx.active_window()` is `None` in the headless app, so the global Tab handler never ran.                                                                                                                                                                    | Recorded the gap; the test calls `focus_next` directly. About 1 hour.                                                                                                                                                |
| Clipboard, drag and drop                                                                                                 | Wrote `add_method` with a typed `fn` pointer for the drag source: `implementation of `MethodImplementation` is not general enough`; `fn(_, _, _, _) -> _` casts fixed it. `ExternalPaths` cannot be constructed, so no test can drop a file.                                                                                                                                                                                             | Real drag with a Swift `CGEvent` tool instead. About 2 hours.                                                                                                                                                        |
| Dialogs                                                                                                                  | A task stored in `dialog_task` cancelled itself when its own update set the field to `None`; the export never wrote its file and no error appeared. The test platform panics on `prompt_for_paths` (`not implemented`).                                                                                                                                                                                                                  | Cleared at the end of the task; the open panel test is ignored. About 1 hour.                                                                                                                                        |
| Notifications                                                                                                            | No GPUI API. `notify-rust` on an unbundled binary: `Choose Application: Where is use_default?` appeared as a system panel (found only by taking a screenshot after the first run); then no banner at all.                                                                                                                                                                                                                                | `set_application` with a fixed id; the banner stays unverified. About 1 hour.                                                                                                                                        |
| Collapsible sidebar                                                                                                      | No tooltip view, animation helper or Reduce Motion API; `.child(Option<AnyElement>)` does not compile (`Option<AnyElement>: IntoElement` is not satisfied; `.children` takes it); the new tab stop broke the Tab-order test count.                                                                                                                                                                                                       | Hand-built tooltip and tween; `objc2` for Reduce Motion. About 1.5 hours.                                                                                                                                            |
| File processing                                                                                                          | `list` has no way to scroll by pixels over items it has not measured (`scroll_by` seeks by measured height); my first `md-scroll` scrolled by block index, then by frame-time pixel deltas. `s.index()` slip of mine cost a duplicated function when scripting an edit. A `scroll_to` before the first paint of the state was ignored until the view was notified (the screenshot state showed the top).                                 | Per-frame `scroll_by` with the time since the last frame; `cx.notify()` after `scroll_to`. About 2.5 hours for the whole Files page.                                                                                 |
| Charts                                                                                                                   | Scatter of 100,000 `paint_quad` calls took 540 ms a frame; no hint in the docs why. A stroked 10,000-point series needs pieces under 65,535 vertices; `PathBuilder::build` errors otherwise. Test database built row by row without a transaction made the chart tests take 34 s.                                                                                                                                                        | Timed the paint closure, read `Scene::insert_primitive`, used `paint_layer`: 540 ms to under 16 ms. About 3 hours for the Charts window.                                                                             |
| Terminal                                                                                                                 | The sketch in `terminal-engine.md` failed to compile (`dyn StdError cannot be sent between threads safely` from `Machine::new`'s error); a non-exhaustive `match` on `Wide` (`LeadingSpacer` missing from the note). Key input: the global Tab binding swallows Tab before `on_key_down`.                                                                                                                                                | `error.to_string()`, a `LeadingSpacer` arm, a `Terminal` key context with Tab bindings. About 3 hours for the window, the engine wrapper and three scenarios.                                                        |
| Web view                                                                                                                 | `WebViewBuilder::build_as_child` needs the window at build time, and a `Window` is only available inside a view's callbacks: the web view is created in a `canvas` prepaint. The JS `load` message arrived before wry's `Finished` callback, so the first scenario run counted `js_to_rust_ok: false` while the toolbar already showed the renderer.                                                                                     | Created in prepaint; both loops of the scenario record both messages. About 1.5 hours including the 3-minute wry build.                                                                                              |
| Single instance, Dock, Keychain                                                                                          | `Application::on_open_urls` is on `Application`, not `App`, and must be called before `run`. `NSString` needs a C string and `objc2` has no safe wrapper here.                                                                                                                                                                                                                                                                           | Channel handed into `launch`; `stringWithUTF8String:`. About 1.5 hours.                                                                                                                                              |
| Animation                                                                                                                | `with_animation` is a trait method (`AnimationExt`) that must be imported (`no method named with_animation found for struct Stateful<E>`); a Div or Stateful element changes type when wrapped, so conditionally animated rows need two return paths. No transform API: the spec's scale and rotate rows cannot be done.                                                                                                                 | Imported the trait, returned `AnyElement` from both paths; slide replaces scale. About 1 hour.                                                                                                                       |
| Update install and relaunch (phase 3)                                                                                    | `Update::install` replaces the `.app` that holds `current_exe()`, but nothing relaunches: the app spawns its own executable (path read before the install) and quits. A relaunch from the UI also has to unlink the single-instance socket, or the new process connects to the dying one and exits with `ALREADY_RUNNING`.                                                                                                               | Worked on the first `make update-e2e` run. About 40 minutes with the UI action.                                                                                                                                      |
| Launch Services tests from a bundle (phase 3)                                                                            | `open -a <app> --stdout <file>` is the only way to read the app's stdout when LS launches it; a cold launch with a URL fails with `_LSOpenURLsWithCompletionHandler() failed ... error -600` when the previous instance is still exiting (wait for the PID to disappear). GPUI's `on_open_urls` also receives `file://` URLs for files opened with the app, which the first version of the handler ignored.                              | Added `file_from_url` (percent-decode, 15 lines) and a log line per handled link. About 30 minutes.                                                                                                                  |
| Screenshot review: `--state=children` printed `child never drew: receiving from an empty and closed channel` once (dark) | `open_child` returns the `async_channel::Receiver` of `frame_presented`, and the same channel feeds each child's `Opened in <n> ms` line. Two receivers of one channel compete for the single message, so the state code that awaited it starved the line (it stayed at `Opening…` in the screenshots), and a child that never presents drops the sender, which gives the closed-channel error. Not reproduced again in three dark runs. | The state no longer takes the message: it checks that three children opened and waits 1 s. About 20 minutes.                                                                                                         |
| Child background over another window                                                                                     | At 60% alpha the text of the window below showed through; at 94% and 98.5% a ghost of bold titles still showed. `Blurred` did not blur it (KI-142).                                                                                                                                                                                                                                                                                      | 99.5% alpha. About 30 minutes of screenshot retakes.                                                                                                                                                                 |
| Screenshot capture while other agents ran their own states                                                               | Region captures also record windows that other apps open on the same screen (a Fonts window and a second main window appeared in one `children` shot), and the lock only covers agents that take it.                                                                                                                                                                                                                                     | Waited for no other `--state` process before each region capture and looked at every PNG.                                                                                                                            |
| App data and log folders                                                                                                 | Looked for a folder or logger API in 0.2.2 (`data_dir`, `app_support`, `set_logger`): none, only `App::app_path()` for the bundle path. Also, `crash::install_hook` had to run before `app_log::init` so the shared panic hook chains to it.                                                                                                                                                                                             | Passed `None` as the builtin folders; 10 minutes to confirm in the source. The rest was `log` calls (about 20) and one menu action.                                                                                  |

Scores and proxies (to be finalized with the other apps):

- API ergonomics: entity/context model is consistent (`cx.spawn_in`, `update_in`, `observe`,
  `subscribe_in`) and layout code is compact (Tailwind-like). Cost: many things are hand-built (text
  input, menus state, context menu, drag). Lines of app code: about 4,500 including tests.
- Documentation: README plus examples; I needed the source for every non-trivial question (about 25
  lookups). No per-version API docs beyond docs.rs for 0.2.2.
- Learning curve: window plus list plus button was quick once the 0.2.2 examples were used
  (`hello_world`, `uniform_list`, `input`, `window`); async + window-bound updates took the longest.
- AI-assistant fit: poor on API recall (main and 0.2.2 differ; many names guessed wrong), good on
  fixing from compiler errors (suggestions were accurate).
- Architecture fit: foreground-only entities with explicit background tasks suit the channel
  pattern; the demand-driven draw model needed extra work for continuous measurements
  (`on_next_frame` chains).

Result (time-boxed attempt, failed):
`dx serve --hotpatch --bin gpui-bench --features hotpatch --platform macos --interactive false`
accepts a plain Rust binary and starts a "fat" build with its own link step, but that link fails.
First `Undefined symbols for architecture arm64: "_IOSurfaceCreate"` (and the other `_IOSurface*`
symbols from the `io_surface` crate that GPUI uses), then, after passing the frameworks explicitly
from a `build.rs`, `"_sqlite3_step"` and other `_sqlite3_*` symbols from the bundled SQLite static
library. So `dx` drops the native link inputs that build scripts and `#[link]` attributes declare.
Each further workaround would be an app-specific linker patch, so the attempt stopped there. `dx`
printed `Ignoring patch rebuild for BuildId(0) since there is no existing build`, so no patch was
ever applied.

- What kinds of change apply live: none observed. No label or color change was patched into a
  running app. Does state survive: not tested. Edit-to-screen time with hot reload: not measured.
- Setup cost: installing `dx` (about 10 minutes of compile), the `hotpatch` feature,
  `subsecond::call` around `render`, and the linker problem above.
- Baseline without hot reload: `scripts/bench-iterate.sh gpui` (debug incremental build plus launch
  to first frame). A debug build with `--features hotpatch` completed
  (`cargo build --features hotpatch`). The debug binary runs `--exit-after-first-frame`.
- Not tried: GPUI on `main` has a `gpui_hot_reload` cfg hook (`app.rs`, `hot_reload::init`), not
  available in 0.2.2.
