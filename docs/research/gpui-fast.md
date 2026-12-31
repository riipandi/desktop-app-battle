# GPUI Fast (`gpui-fast`)

## Bump to crates.io 0.1.25 (2026-12-30)

The bench app pins `gpui-fast = "=0.1.25"` and `gpui-fast-platform = "=0.1.25"` with
`font-kit`. `ScrollDelta::Pages` is handled in the charts and the terminal. `FontFeatures`
is built with `FontFeatures::new`. The sections below still describe 0.1.21 and 0.1.22
unless a later section says otherwise.

GPUI Fast is a standalone fork of Zed's GPUI, made by Longbridge (the company behind GPUI Kit,
`gpui-component`). It takes `crates/gpui` and the Zed crates it needs, keeps upstream's public API,
and adds incremental rendering: "Retained Mode" (views, layout nodes, and text measurements reused
between frames), scroll layers (cached GPU tiles and list rows while scrolling), and opt-in "window
composition" (a native view such as a `WKWebView` between GPUI's content and its overlays). It
renders with Metal on macOS, Direct3D 11 on Windows, and wgpu on Linux, like current Zed. It is a
variant of the `gpui` framework in this repository (crates.io `gpui 0.2.2`,
`docs/research/gpui.md`), not a different UI model: the same `div()`/`Render`/`Context` code
applies.

**Gate: yes, it can open a native macOS window with a scrolling list and a button.** The tag's
`crates/gpui/examples/uniform_list.rs` is a window with a `uniform_list` of 50 clickable rows;
`examples/data_table.rs` has a 10,000-item `uniform_list` with a scrollbar;
`examples/window.rs` opens windows from buttons (`Normal`, `PopUp`, `Floating`, `Dialog`, lines
110-161); `examples/hello_world.rs` is the minimal window. GPUI has no button widget: the examples
build buttons from `div().on_click(...)`, as `apps/gpui-bench` does. Nothing was built or run here
(AGENTS.md rule for `vendor/`), so "yes" is from source and examples, not from a launch. The macOS
backend is `crates/gpui_macos` + `crates/gpui_apple` (Metal), selected at
`crates/gpui_platform/src/gpui_platform.rs:65`. One build pitfall changes the gate: on macOS,
`gpui_platform` must be built with its `font-kit` feature, or no text is drawn (see "Notes for the
bench app", "Pitfalls").

Research date: 2026-12-07. Source: shallow clone of tag `v0.1.21` in `vendor/gpui-fast`; the bench
app builds 0.1.22 (see "Bump to 0.1.22").

## Summary

- **Same framework, newer base.** `UPSTREAM` records zed commit
  `344bcda06a42124147911e689684d48a8853ef6b` (2026-12-06, `gh api`), about 14 months after the
  Zed code that became `gpui 0.2.2` (2025-10-22). Most "0.2.2 lacked" items come from that upstream
  drift, not from Longbridge's work: the directories `UPSTREAM` lists are copies of Zed's, and
  window composition is the exception (`fast/composition.rs:3`, "Ported from
  zed-industries/zed#62379"). The crates.io snapshot `gpui-pre 0.3.16`
  ("gpui-pre snapshot of zed@344bcda", crates.io API) is plain upstream at the same commit, so the
  two effects (drift and retention) could be separated later (open question 1).
- **Items 0.2.2 lacked that exist here** (details in the tables below): accessibility tree through
  AccessKit (KI-053), menu `checked`/`disabled` (KI-013), `set_activation_policy` and `QuitMode`,
  system notifications with actions (KI-088), external file drag (KI-077), pinch events (KI-024),
  `refresh_interval` and frame-rate limit options, `set_window_appearance`,
  `set_native_titlebar_visibility`, a `hot-reload` feature (KI-016), a changed blur implementation
  (KI-142), and window composition for native views (KI-113).
- **Still missing, same as 0.2.2:** no tray API (source search below), no file-dialog filters
  (KI-082), no text input, button, table, or scrollbar widget, no bundler or updater, no global
  hotkey, no single-instance API, no Dock badge, no folder or log API.
- **Retained Mode is a contract.** Anything a view's `render` reads outside entities, globals, list
  and scroll state, and the window's pointer and modifiers needs `cx.notify()`
  (`docs/retained-mode.md:178-194`, README "Using it"). Our measurement hooks keep working
  (`on_next_frame` still runs before the draw and now wakes the platform), but what a frame costs
  changes by design, so the report must say which runs had retention on.
- **Performance claims are the project's own.** README claims 73-88% less main-thread CPU per frame
  than upstream GPUI on a Linux showcase at up to 144 fps (README.md:9-30), and "a window of 60
  panel views that stays still costs 0.19 ms a frame instead of 3.31 ms with retention turned off"
  (README.md:36). Not reproduced here.
- **Port from `apps/gpui-bench` looks small to moderate:** a handful of known renames (list under
  "Notes for the bench app"), one new crate (`gpui_platform`), and an unknown number of compile
  errors from 14 months of upstream drift. Not compiled, so the size is an estimate.
- **Build result (2026-12-07):** the bench app is ported. `gpui-fast-apple 0.1.21` did not compile
  with `font-kit` (KI-150, patched in the app until 0.1.22 fixed it the same day). 156 tests pass
  (2 ignored, one fewer than gpui), all 36 scenarios print a line that passes
  `scripts/check-schema.sh`, and the first frame is 200 to 280 ms. The API breaks were mostly
  renames and one structural change: `App::open_window` is asynchronous. See "Bench app
  implementation".
- **Packaging is unchanged:** no bundler, DMG, signing, or updater in the repo. `cargo-packager`
  plus our own DMG step, as for `gpui`.
- **Maturity: young and fast-moving.** Repo created 2026-09-24, 753 stars, 21 crates.io versions in
  62 days, a single crates.io owner, issues disabled, README says "The project remains
  experimental". CI on `main` was red on macOS and Windows tests on 2026-12-07. License
  Apache-2.0.
- **Pin: 0.1.22.** The research was done on `gpui-fast 0.1.21` (08:42 UTC) and
  `gpui-fast-platform 0.1.21` (09:28 UTC; a 404 for about 45 minutes while the release workflow
  ran). 0.1.22 of all crates was published later on 2026-12-07 and is what the app builds.

### Level per feature, against gpui 0.2.2

Levels as defined in `docs/gotchas.md`: built in, crate, own code, no. The 0.2.2 column comes from
`docs/gotchas.md` and `docs/research/gpui.md`. "Unverified" means read from source only, not run.

| Feature (criteria C)             | gpui 0.2.2                          | gpui-fast 0.1.21                                                       | Difference                                                                                  |
| -------------------------------- | ----------------------------------- | ---------------------------------------------------------------------- | ------------------------------------------------------------------------------------------- |
| Multi-window                     | built in; no `Dialog`, no parent    | built in; `Dialog` (macOS sheet), `AnchoredPopup`; still no parent     | `Dialog` and `AnchoredPopup` added; close-with-parent still hand-coded                      |
| System tray                      | crate (`tray-icon`)                 | crate (`tray-icon`)                                                    | none: no tray code in the repo                                                              |
| Dynamic tray icon                | crate, own code on top              | crate, own code on top                                                 | none                                                                                        |
| Hidden from Dock (tray-only)     | own code (`objc2`)                  | built in (`App::set_activation_policy`, `Application::with_windowing`) | new API; our `objc2` block can go; behavior in Accessory mode unverified                    |
| Packaging and distribution       | crate tool (`cargo-packager`)       | same                                                                   | none: no bundler script in the repo                                                         |
| Background work and data         | built in                            | built in                                                               | same API; executor moved to a `scheduler` crate                                             |
| Fonts                            | built in (`add_fonts`)              | built in; macOS needs `font-kit` feature                               | new pitfall: no text without the feature                                                    |
| HTTP fetch                       | no concrete client (NullHttpClient) | no concrete client in the published crates                             | none for us: shared `ureq`                                                                  |
| Application update               | crate (`cargo-packager-updater`)    | same                                                                   | none                                                                                        |
| Application menu                 | built in; no checkmarks, no enabled | built in; `checked` and `disabled` on items and submenus               | KI-013 mostly gone; Help/Window menu types, per-window menus still absent (unverified)      |
| Context menu                     | own code                            | own code, or `WindowKind::AnchoredPopup` (native popup)                | native popup option added; unverified on our layout                                         |
| Keyboard shortcuts               | built in; hotkey is a crate         | built in; hotkey is a crate                                            | none found                                                                                  |
| Hot reload                       | no (KI-016)                         | built in feature `hot-reload` (`dx` + `subsecond`), unverified         | cfg-gated debug-only hook; may still hit the IOSurface link failure of KI-016               |
| Window customization             | built in + `objc2` for drag, hide   | built in: drag, traffic-light hide, forced appearance                  | `start_window_move`, `set_native_titlebar_visibility`, `set_window_appearance` now built in |
| Testing                          | built in (`test-support`)           | built in; path prompts and notifications simulated                     | `prompt_for_paths` works in the test platform; `TestApp`, `capture_screenshot` added        |
| Scrollbars                       | own code                            | own code                                                               | none: no scrollbar element                                                                  |
| Table / data grid                | own code                            | own code (`examples/data_table.rs` is an example)                      | none                                                                                        |
| Text input and editing           | own code (`examples/input.rs`)      | own code (`examples/input.rs`, 917 lines)                              | trait gained defaulted methods                                                              |
| Layout system                    | built in (Taffy flex)               | built in (Taffy 0.16: flex, grid, block); layout nodes retained        | same model; layout reused between frames                                                    |
| Accessibility                    | no (KI-053)                         | built in (AccessKit, macOS adapter)                                    | new: roles and labels per element; completeness unverified                                  |
| IME and internationalization     | built in (CoreText)                 | built in                                                               | none found                                                                                  |
| Clipboard and drag and drop      | built in; drag-out is own code      | built in, including `start_external_drag`                              | KI-077 drag-out now built in (macOS)                                                        |
| Native dialogs                   | alert built in; panels, no filters  | alert built in; panels, still no filters                               | KI-082 unchanged for the real panel; test platform now answers prompts                      |
| About window                     | own code (+ `objc2` panel)          | own code (+ `objc2` panel)                                             | none found                                                                                  |
| Notifications                    | crate (`notify-rust`)               | built in (`show_system_notification`, actions, responses)              | new; needs a bundle on macOS                                                                |
| Single instance, deep links      | own code; `on_open_urls` built in   | own code; `on_open_urls`, `on_reopen` built in                         | none                                                                                        |
| Autostart, Dock, taskbar         | own code; Dock menu built in        | own code; `set_dock_menu`, `add_recent_document` built in              | none; no Dock badge API found                                                               |
| Secure storage                   | `write_credentials` in platform     | built in (`App::write_credentials`, Keychain in `gpui_apple`)          | none (our app uses `security-framework`)                                                    |
| App folders and logging          | own code                            | own code                                                               | none                                                                                        |
| Animation and micro-interactions | built in (`with_animation`)         | built in; springs, `reduce_motion` flag                                | `SpringConfig`, `App::set_reduce_motion` added; the OS setting is not read automatically    |
| Widget breadth                   | primitives only                     | primitives only                                                        | none; GPUI Kit (`gpui-component`) is the ecosystem widget set                               |
| Theme support                    | own code                            | own code                                                               | `set_window_appearance` forces light/dark chrome                                            |
| Screen and page routing          | own code                            | own code                                                               | none                                                                                        |
| Web view embedding               | crate (`wry`), above GPUI (KI-113)  | native-view composition built in; web view itself is app or crate code | overlays can draw above the web view; wry integration unverified                            |
| File processing                  | own code                            | own code                                                               | none                                                                                        |
| App customization, installer     | `cargo-packager` + own DMG step     | same                                                                   | none                                                                                        |
| Charts and visualization         | own code on `paint_path`            | own code on `paint_path`; paths cached between frames                  | KI-105 may improve through `fast/path_cache.rs`; not measured                               |
| Embedded terminal                | own code (`rio-vt`)                 | own code (`rio-vt`)                                                    | none                                                                                        |

## Version/commit

- Pin: crates.io `gpui-fast = "=0.1.22"` (bumped from `=0.1.21`, which was published 2026-12-07
  08:42 UTC, <https://crates.io/api/v1/crates/gpui-fast>). The source read for this note is tag
  `v0.1.21`, commit `fbf8344356da5ddcaf944e0a024c6f8658b861f0` (`git -C vendor/gpui-fast
  rev-parse HEAD`, commit date 2026-12-07 13:40 +08:00, "release: Publish gpui_d3d11 as
  gpui-fast-d3d11 (#237)"). `vendor/gpui-fast` was not updated to 0.1.22.

- Dependency form (README.md:56-66, `docs/releasing.md:80-84`):

  ```toml
  gpui = { package = "gpui-fast", version = "=0.1.22" }
  gpui_platform = { package = "gpui-fast-platform", version = "=0.1.22", features = ["font-kit"] }
  ```

  `features = ["font-kit"]` is not in the README snippet and is needed on macOS (see "Pitfalls").
  The published library names are `gpui` and `gpui_platform` (`script/prepare-release.ts:98`,
  `manifest.lib.name = name`; docs.rs path `gpui-fast/latest/gpui/`), so `use gpui::...` is
  unchanged.

- The manifests in `vendor/gpui-fast/crates/*/Cargo.toml` are not what is published: they say
  `version = "0.2.2"` for `gpui`, `0.1.0` for `gpui_platform`, and `publish = false`. The release
  version comes from the git tag (`docs/releasing.md:13-17`), and `script/prepare-release.ts`
  generates the publishable manifests. Do not read versions from `vendor/`.

- Eleven crates are published: the ten of `docs/releasing.md:3-6` (`gpui-fast`, `-macros`, `-apple`,
  `-wgpu`, `-d3d11`, `-macos`, `-linux`, `-windows`, `-web`, `-platform`) plus `gpui-fast-scheduler`
  (`release.toml` crate list; a dependency of `gpui-fast 0.1.21` on crates.io). Unmodified support
  crates are the `gpui-pre-*` snapshots pinned exactly at `=0.3.16`
  (`https://crates.io/api/v1/crates/gpui-fast/0.1.21/dependencies`).

- Sibling requirements are carets (`^0.1.21`), so a lockfile can mix patch versions
  (`docs/releasing.md:71-79`). We pin both top-level crates with `=`, and the lockfile fixes the
  rest.

- Upstream base: `UPSTREAM` (`zed_commit = 344bcda0...`); the code is path-for-path upstream plus
  `fast/` modules and small hooks (`docs/upstream-sync.md`, `CONTRIBUTING.md`).

- No patch block is needed for the published crates. The workspace in `vendor/` pins `wgpu` and
  `font-kit` to git revisions (`Cargo.toml` `[workspace.dependencies]`), but the release manifests
  replace them with registry versions (`docs/releasing.md:58-65`, `release.toml` `wgpu_version`).
  Their side effect on Linux: "Published crates lack that fix until a wgpu release ships it"
  (`docs/releasing.md:65`).

- Toolchain: their `rust-toolchain.toml` pins `1.100.0` with `rust-analyzer`, `rust-src`, and the
  `wasm32-unknown-unknown` target; ours is `stable` (`rust-toolchain.toml`) and `rustc` here is
  `1.100.1`. The v0.1.20 release notes say "Toolchain: Rust 1.100.0, following Zed"
  (`gh api repos/longbridge/gpui-fast/releases/tags/v0.1.20`). Published crates declare no
  `rust-version` (crates.io API) and edition 2024. Risk: when Zed (and so gpui-fast) moves to a
  compiler newer than stable, the pin stops building on `stable`; none today.

## Multi-window

Level: built in, same as 0.2.2 plus two window kinds. No parent/child field.

- API: `App::open_window(options, |window, cx| ...)` (`crates/gpui/src/app.rs:1774`).
  `WindowOptions` (`crates/gpui/src/platform.rs:2799-2890`) has `window_bounds`, `titlebar`,
  `focus`, `show`, `kind`, `is_movable`, `app_owns_titlebar_drag`, the three frame intervals,
  `is_resizable`, `is_minimizable`, `display_id`, `window_background`, `app_id`,
  `window_min_size`, `window_decorations`, `icon`, `tabbing_identifier`, `use_display_p3`. No
  `parent`.
- `WindowKind` (`platform.rs:3037-3064`): `Normal`, `PopUp`, `AnchoredPopup(PopupOptions)`,
  `Floating`, Wayland `LayerShell`, `Dialog`. 0.2.2 had `Normal`, `PopUp`, `Floating` only.
- macOS: `Floating` and `Dialog` are an `NSPanel` (`gpui_macos/src/window.rs:1087`); `Floating` sets
  `NSFloatingWindowLevel` (`window.rs:1309-1312`); `Dialog` begins a sheet on the main window, or on
  its attached sheet when one exists, and creates a plain panel when there is no main window
  (`window.rs:1338-1350`). Same behavior the `gpui` note describes for `main`.
- Close with parent: still hand-coded (`Window::remove_window`, `window.rs:3009`;
  `App::on_window_closed(|cx, window_id|)`, `app.rs:3145`). The callback now gets the window id.
- Passing state: `Entity<T>` clones across windows
  (`examples/move_entity_between_windows.rs`), globals, subscriptions; unchanged.
- Quit: `QuitMode::{Default, LastWindowClosed, Explicit}` (`app.rs:533-541`,
  `Application::with_quit_mode` at `app.rs:296`, `App::set_quit_mode` at `app.rs:2364`). `Default`
  is `Explicit` on macOS. 0.2.2 never quit on last window close, so the bench app needed nothing;
  here `Explicit` gives the same behavior on macOS. Set it explicitly if the Dock-less and
  windowed paths must match.
- Hide/show a single window: no `Window::hide`; `minimize_window` (`window.rs:7692`),
  `activate_window` (`window.rs:7682`), and `App::hide()` remain, as in 0.2.2.
- Bench implication: use `Floating` for the five repeatable children as before; `Dialog` stacks
  sheets and blocks the main window.

## System tray

Level: crate (`tray-icon`), same as 0.2.2. Not built in.

- Evidence of absence: a case-insensitive search of every `.rs` file under `vendor/gpui-fast/crates`
  for `tray`, `NSStatusBar`, and `statusitem` returned no match. The `Platform` trait
  (`platform.rs:394-680`) has menus (`set_menus`, `set_dock_menu`) and activation policy but no
  status item.
- Compatibility with `tray-icon` on macOS is the same as for `gpui`: `Application::run` runs its
  closure from `applicationDidFinishLaunching` on the main thread
  (`gpui_macos/src/platform.rs:82-86, 529-536`), so a `TrayIcon` created there satisfies tray-icon's
  main-thread rule. Events cross into GPUI through a channel and a `cx.spawn` task. Not tested here.
- New and relevant for a tray app: `QuitMode::Explicit` (macOS default),
  `App::set_activation_policy(ActivationPolicy::Accessory)` and `Application::with_windowing(
  WindowingRequest::Headless)` (see "Hidden from Dock"), and `App::on_reopen` for Dock clicks
  (`app.rs:376`).
- Custom tray popup panel: `WindowKind::PopUp` and the new `AnchoredPopup` exist
  (`platform.rs:3037-3051`); `docs/research/custom-tray.md` applies unchanged.
- Windows and Linux: unverified, as in the `gpui` note.

## Packaging & distribution

Level: crate tool plus own DMG step (as for `gpui`). Nothing in the repo packages an app.

- The repo's `script/` has only `check-upstream`, `import-upstream`, `prepare-release.ts`,
  `publish-release.ts`, `release-common.ts`, `release.test.ts`, and `upstream-allowlist`: release
  scripts for the crates themselves. The `gpui` note cites Zed's `script/bundle-mac`; gpui-fast has
  no equivalent.
- No updater, installer, signing, or icon tooling. The published crates `include` only `src`,
  `resources`, `build.rs`, and manifest files (`script/prepare-release.ts:93`), so examples and
  `gpui_perf` are not in the crate: they exist only in the git tag.
- Windows: `windows-manifest` feature embeds a manifest (`crates/gpui/Cargo.toml` features;
  `fast/windows_manifest.rs`).
- Metal shaders: `gpui_apple/build.rs` compiles `shaders.metal` with `xcrun metal` unless the
  `runtime_shaders` feature is on (`gpui_apple/build.rs:13-28,131-210`; the feature is exposed as
  `gpui_platform/runtime_shaders`). Same Xcode Metal toolchain requirement as `gpui` (KI-003); it
  is installed on this machine.

## Platform support

- macOS: `gpui_macos` + `gpui_apple`, Metal. Frames are paced by a `CADisplayLink` on macOS 14 and
  later, and by a shared `CVDisplayLink` registry on earlier systems
  (`gpui_macos/src/display_link.rs:1-5`).
- Windows: `gpui_windows` with the Direct3D 11 renderer (`gpui_d3d11`; `gpui_platform/Cargo.toml`
  target section; the published platform crate enables `d3d11` on `gpui-fast-windows`, crates.io
  dependency list).
- Linux and FreeBSD: `gpui_linux` with wayland and x11 features, wgpu renderer.
- Also: web (`gpui_web`), iOS (`gpui_ios`, taken from `gpui-pre-ios =0.3.16` in the published
  platform crate). Out of scope.
- Scroll layers are compiled for Metal, D3D11, and wgpu only (`docs/scroll-layers.md:16-20`);
  window composition is claimed for macOS, Windows, and Linux (README.md:38-54).
- Only macOS arm64 can be run here; other platforms are by source and README.

## Maturity

- License: Apache-2.0 (`LICENSE`; README "This is a modified fork"; crates.io `license` field on
  every version; `gh api repos/longbridge/gpui-fast` `license.spdx_id`).
- Project: repo created 2026-09-24, pushed 2026-12-07, 753 stars, 119 forks, 3 open issues,
  `has_issues: false` (`gh api`). `CONTRIBUTING.md:3-7`: "Issues are not open for now. Pull
  requests are welcome for fixes and improvements to Retained Mode ... Anything else belongs in
  GPUI upstream."
- Update 2026-12-30 (`results/2026-12-30/gpui-fast-health.json`): 849 stars, pushed the day before,
  25 crates.io versions and 23 GitHub releases since October. In the last 6 months 12 people have at
  least 10 commits and the top one has 17.4% of 747; merged Zed commits count too, so this
  overstates how many people maintain the fork.
- Audit 2026-12-30 (`results/2026-12-30/gpui-fast-audit.json`, the app at gpui-fast 0.1.25): 490
  crates, no vulnerabilities, 3 unmaintained crates (`bincode` 1.3.3, `paste`, `ttf-parser`), no
  license violations, 66,665 unsafe items in reachable code (`cargo geiger`; not run for the other
  apps yet).
- Releases: crates.io `gpui-fast` has 21 versions, 0.1.0 (2026-10-06) to 0.1.21 (2026-12-07), no
  0.1.18; GitHub has 20 releases (v0.1.0 to v0.1.20) and the v0.1.21 tag. Cadence: about weekly
  since mid-October, daily during the first week. `0.1.x` is the only series; the policy says
  breaking changes must use a new compatibility series (`docs/releasing.md:73-75`).
  `gpui-fast` has 433,902 downloads (crates.io API, includes CI and mirrors).
- Activity: 515 commits since 2026-09-24 and at least 100 in the last 30 days (`gh api commits`,
  100 is the page cap). Of the 100 most recent, 55 are by `huacnlee`; Zed authors appear because
  upstream commits are merged with their authorship. `gh api contributors` lists 132 logins for
  the same reason. The crates.io owner of `gpui-fast`, `-platform`, and `gpui-pre` is a single
  user (`huacnlee`).
- CI: the latest CI run on `main` (2026-12-07 09:05 UTC, `ed4a936`) passed lint and Linux tests and
  failed the macOS and Windows test jobs (`gh run list`, `gh run view`; causes not read). The run
  for the tagged commit `fbf8344` was cancelled. Many runs that day were cancelled by newer pushes.
- Docs: README (perf tables, Retained Mode, window composition, usage), `docs/` (`retained-mode.md`,
  `architecture.md`, `scroll-layers.md`, `upstream-sync.md`, `releasing.md`,
  `story-scroll-cpu.md`), `compat/README.md`, and upstream's guides (`_accessibility.rs`,
  `_ownership_and_data_flow.rs`). docs.rs builds exist for 0.1.20
  (`https://docs.rs/gpui-fast/0.1.20/gpui/`); the 0.1.21 build was not checked. About 40 examples
  in `crates/gpui/examples` plus `gpui_perf/examples` (git only). No book and no per-version
  migration guide.
- Backing: Longbridge (`gh api orgs/longbridge`: "Longbridge Developers", 106 public repos).
  Production users: unverified beyond GPUI Kit's own use.
- Perf claims (attributed, not reproduced): README.md:9-30 table, measured by the authors on Linux,
  release builds, "the mean of two runs", "Results depend on the workload". macOS numbers were not
  in the README. `docs/story-scroll-cpu.md` has a second comparison on 60 Hz (README.md:32).

## Notes for the bench app

### Pin and Cargo

See "Version/commit". Our `Cargo.toml` would hold `gpui` and `gpui_platform` aliases as above,
the supporting crates at the versions the other apps resolve, and the shared release profile. The
dev-dependency is `gpui = { package = "gpui-fast", version = "=0.1.22", features =
["test-support"] }`. The default `gpui-fast` features are `font-kit`, `wayland`, `x11`,
`windows-manifest` (`crates/gpui/Cargo.toml:21`); on macOS `wayland` and `x11` are empty. The
optional features of interest: `profiler`, `hot-reload`, `inspector`, `test-support`.

### Startup and app skeleton

```rust
use gpui::{App, Bounds, WindowBounds, WindowOptions, px, size, prelude::*};

fn main() {
    gpui_platform::application().run(|cx: &mut App| {
        let bounds = Bounds::centered(None, size(px(1024.), px(768.)), cx);
        cx.open_window(
            WindowOptions { window_bounds: Some(WindowBounds::Windowed(bounds)), ..Default::default() },
            |window, cx| cx.new(|cx| MainView::new(window, cx)),
        ).unwrap();
        cx.activate(true);
    });
}
```

Names read at `crates/gpui_platform/src/gpui_platform.rs:16-18` (`application()`),
`crates/gpui/src/app.rs` (`Application::run`), and `crates/gpui/examples/hello_world.rs:83-101`.
`Application::new()` is gone (`Application::with_platform` at `app.rs:247`;
`gpui_platform::headless()` also exists). Callbacks that `Application` takes before `run`
(`on_open_urls`, `on_reopen`, `app.rs:366,376`) still live on `Application`.

### First frame, present time, and the Retained Mode contract

What the hooks do now (all in `crates/gpui/src/window.rs`):

- `Window::on_next_frame` (`window.rs:3335-3341`) queues a callback and, unlike 0.2.2, wakes the
  platform frame source (`invalidator.wake_platform()`). The callbacks run at the start of the
  frame request, before the draw and the present (`window.rs:2298-2310`, then draw and present at
  `2315-2352`). So the two-chained-callback "frame presented" trick in `apps/gpui-bench/src/ui.rs`
  (`frame_presented`) keeps the same meaning and the same up-to-one-refresh-interval lag.
- A frame is drawn only when the window is dirty or forced (`should_draw`, `window.rs:2315`).
  `on_next_frame` alone creates demand but does not dirty the window: a request with only callbacks
  runs them and draws nothing. The bench's "Redraw" mode already relied on `cx.notify()` per frame,
  so the pattern holds: `frame_tick` must keep calling `cx.notify()` on the main view.
  `Window::request_animation_frame` (`window.rs:3355`) does that for the current view.
- `Window::refresh_interval(cx)` (`window.rs:3489`) returns the display's refresh interval, and
  `observe_window_display` (`window.rs:3497`) reports display changes. It replaces the
  `measure_refresh` idle-callback estimate and the `NSScreen` read in `platform.rs`.
- Present time: there is still no on-glass callback. The `profiler` feature adds
  `FrameTimingCollector::collect_unseen()` returning `FrameEvent::{Draw, Present}`
  (`crates/gpui/src/profiler.rs:792-810,951-985,1637-1670`). `PresentTiming` is "work spent
  submitting a window frame to the platform" (`profiler.rs:950`): `present_start` and `present_end`
  are CPU time around `fast::composition::present` (`window.rs:4361-4378`). The renderer calls
  `presentDrawable` right away (`gpui_apple/src/metal_renderer.rs:517`; `display_link.rs:48`: "the
  renderer acquires drawables from `CAMetalLayer` and presents them immediately instead of queuing
  them for a `targetPresentationTimestamp`"). A search for `addPresentedHandler` and
  `presentedTime` under `gpui_apple` and `gpui_macos` found nothing. So "presented" stays a
  draw-request-level definition, as in KI-140's class of limits; `scenario-schema.md` notes must say
  so. `profiler` adds a dependency and per-frame bookkeeping, so use it only for the frame-time
  scenarios.
- Idle: idle display-link ticks "neither consume a frame slot nor wake a demand-driven frame
  source" (comment at `window.rs:2247-2248`). The `idle` scenario stays passive and quiet.
- Frame-rate limits: `WindowOptions::{inactive,low_power,thermal}_frame_interval`
  (`platform.rs:2835-2851`) throttle windows as in `main`; set them to `None` in the bench or keep
  the window focused and on AC power (KI-140-style distortion otherwise). A throttled request is
  deferred, not dropped (`window.rs:2249-2296`).

The Retained Mode contract (`docs/retained-mode.md`, README "Using it"):

- A view is not rendered, laid out, prepainted, or painted while nothing it read has changed
  (`retained-mode.md:18-60`). It tracks entities and globals read during the frame, list and scroll
  state, and pointer position, modifiers, and caps lock.
- "Anything else it reads, an `Rc<RefCell<..>>` shared outside entities, the time, it has to be
  notified of (`cx.notify()`), as a cached view already has to be in upstream GPUI. Otherwise it
  keeps showing what it showed when it was last built" (`retained-mode.md:178-186`).
- Interior mutability: changing what an entity holds through `entity.read(cx).cell.borrow_mut()`
  must use `update` for readers to see it (`retained-mode.md:108-114`).
- A change made on every frame defeats retention: notifying an entity or writing a global during
  prepaint or paint, or every frame, rebuilds every view that read it next frame
  (`retained-mode.md:187-194`). "Notify or write only when the value changes."
- Kill switch: `GPUI_VIEW_RETENTION=0` draws every view from scratch every frame as upstream does
  (`retained-mode.md:196-201`); `GPUI_SCROLL_LAYERS=0` turns scroll layers off
  (`docs/scroll-layers.md:82`); `GPUI_A11Y_ACTIVE=1` (with `test-support`) forces the accessibility
  tree on (`retained-mode.md:79-81`). Source search confirms the three variable names in
  `crates/gpui/src`.

What that means for `apps/gpui-bench` (read, not run):

- The app keeps its state in entities and globals (83 `cx.global`/`set_global`/`update_global`
  sites), which are tracked. Places to audit: 8 `Rc<RefCell<..>>` uses, 24 `AtomicBool` uses, and
  109 `Instant::now()` uses, wherever a nested view's `render` reads them. Most `static`
  `OnceLock`s are immutable caches (themes, fixtures paths) and safe. The cheap check is to run the
  screenshot states and scenarios once with `GPUI_VIEW_RETENTION=0` and once without and compare
  the frames.
- `scroll` scrolls with `UniformListScrollHandle::scroll_to_item` once per frame. Scroll layers
  start "once it has scrolled on two frames in a row" (`fast/layers/policy.rs:1-12`), and a
  scrollbar drag sets offsets that "are taken for a scroll" (`docs/scroll-layers.md:69-72`).
  Whether programmatic `scroll_to_item` engages the layer is unverified and decides how much of
  the claimed scroll gain our scenario can show.
- `layout-stress`, `resize`, `theme-switch`, and every scenario where nothing changes between
  frames are the ones retention changes most. The comparison to the other frameworks measures the
  product as shipped (retention on); numbers with `GPUI_VIEW_RETENTION=0` are the closest to
  `gpui 0.2.2` behavior, but they still run 14 months newer upstream code. Decision for the
  report: record both, label the default run (open question 2).
- Measurement code must not favor one framework (AGENTS.md). Counting frames by `MainView::render`
  calls (the `idle` mode) only sees the root view now: a notified nested view re-renders without
  the root. Keep counting `on_next_frame` callbacks for the active modes.

### Port from `apps/gpui-bench` (gpui 0.2.2)

`apps/gpui-bench/src` is 23,693 lines. Known breaks, checked against the 0.2.2 source in
`~/.cargo/registry` and the tag:

| 0.2.2 call                                          | gpui-fast                                                                                                               | Sites in bench                |
| --------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------- | ----------------------------- |
| `gpui::Application::new()`                          | `gpui_platform::application()` (new crate)                                                                              | 1                             |
| `App::on_window_closed(\|cx\| ..)`                  | `\|cx, window_id\|` (`app.rs:3145`)                                                                                     | 1                             |
| `.track_scroll(handle)` on `uniform_list`           | takes `&UniformListScrollHandle` (`uniform_list.rs:721`)                                                                | 9                             |
| `Task::detach_and_log_err(cx)` inherent method      | trait `TaskExt` (`executor.rs:55-61`, in `gpui::prelude`)                                                               | imports only                  |
| `EntityInputHandler` without optional methods       | adds defaulted `set_selected_text_range`, `text_length_utf16`, `selection_bounds_for_range` (`input.rs:90-124`)         | none required                 |
| `objc2` activation policy and `NSApplication` calls | optional: `App::set_activation_policy` (`app.rs:2376`)                                                                  | 12 (optional)                 |
| menu text-prefix checkmarks and rebuilds            | optional: `MenuItem::checked`, `.disabled` (`app_menu.rs:173-218`)                                                      | about 150 lines of workaround |
| hide traffic lights with `objc2`                    | optional: `Window::set_native_titlebar_visibility` (`window.rs:3717`)                                                   | in `platform.rs`              |
| window drag with `performWindowDragWithEvent`       | optional: `Window::start_window_move` is built in on macOS (`gpui_macos/src/fast/composition.rs:676-690`)               | in `platform.rs`              |
| `measure_refresh` idle-callback estimate            | optional: `Window::refresh_interval` (`window.rs:3489`)                                                                 | 1 helper                      |
| drag-out with `beginDraggingSessionWithItems:`      | optional: `on_drag` with an external payload, `start_external_drag` (`div.rs:680-690`, `gpui_macos/src/window.rs:2503`) | `platform::drag_file`         |
| notifications through `notify-rust`                 | optional: `cx.show_system_notification` (`app.rs:2235`)                                                                 | `notify.rs`                   |
| feature `hotpatch` with own `subsecond::call`       | feature `hot-reload` wraps renders itself (`view.rs:94-110`)                                                            | `hotpatch` feature            |

Three of those optional rows change the "level" of an item in the ledger and the research notes
(hide from Dock, notifications, drag-out). The parity rule applies: the same behavior as the other
apps. Whether to keep our existing `objc2` code for parity or use the built-in API is a decision
for the executor and the reviewer; using built-ins is the honest "developer experience" of this
variant, but then the gpui and gpui-fast apps stop sharing code. Suggested: use the built-ins where
the gpui note recorded a gap (KI-013, KI-024, KI-053, KI-077, KI-088) and keep the rest as is.

Unknown until a compile: 14 months of upstream drift in `Element`, `Style`, `Window`, and text APIs
(for example `Rgba::opacity` and `try_global_mut` were already guessed wrong once; see the `gpui`
DX table). The reverse direction, `main` to 0.2.2, cost about 20 call sites
(`docs/research/gpui.md`, "Version/commit"), and the six APIs the `gpui` note guessed wrong from
`main` are all present here: `Window::refresh_interval`, `WindowOptions::inactive_frame_interval`,
`on_window_closed` with a window id, `EntityInputHandler::set_selected_text_range`,
`WindowKind::Dialog`, `gpui_platform::application()`. Rough estimate: 30 to 60 compile errors,
fixable in one working session by an executor agent; plus the optional replacements above. Larger
risk is behavioral (retention staleness), not compile errors.

### Pitfalls

- **macOS draws no text without `gpui_platform` feature `font-kit`.** `MacPlatform::new` uses
  `AppleTextSystem` only under `cfg(feature = "font-kit")`; otherwise it logs "gpui_macos was
  compiled without the `font-kit` feature, so no text will be rendered" and installs
  `NoopTextSystem` (`gpui_macos/src/platform.rs:222-233`). `gpui-fast-platform`'s `default` is only
  `multithreaded` (crates.io features), and the README snippet omits `font-kit`. Add it.
- `Dialog` windows are sheets on `mainWindow`; with none, a plain panel (`window.rs:1338-1350`).
- Accessory mode: the doc says "the app counts as headless while `Accessory`" for
  `graphical_environment` and `request_windowing` (`app.rs:2368-2378`, `1482-1520`). The macOS
  platform lets windows open in Accessory (`ActivationPolicy` doc: "retaining the ability to open
  windows", `platform.rs:166-172`), but `request_windowing` fails while any window is open
  (`app.rs:1495-1501`), so a runtime Regular/Accessory flip with windows open must use
  `set_activation_policy`, then `activate`. Unverified at runtime.
- Notifications touch `UNUserNotificationCenter`, which aborts outside a bundle; the module only
  touches it on the first post or callback registration
  (`gpui_macos/src/system_notifications.rs:1-6`). Run from a `.app` and call
  `set_app_identity` early (`platform.rs:571-579`).
- Reduce Motion: `App::reduce_motion`/`set_reduce_motion` exist (`app.rs:1540-1552`), animation
  helpers honor them (`elements/animation.rs:326,433`), but nothing in `gpui_macos` reads the OS
  setting (only tests call `set_reduce_motion`): the app still has to read
  `NSWorkspace.accessibilityDisplayShouldReduceMotion` itself.
- The README's perf and "no application changes" story (`docs/architecture.md`, constraint 2)
  holds for the API, not for timing: bench numbers are not comparable with the `gpui` app's unless
  retention and scroll layers are accounted for.

### Dependency weight

`Cargo.lock` of the vendored workspace has 1,090 packages (all members and targets: Linux, web,
Windows, wasm, `gpui_perf`), which is not an app's tree. Better figures from crates.io: normal
non-optional dependencies, `gpui-fast 0.1.21` has 56 (`gpui 0.2.2` has 63), `gpui-fast-macos` 32,
`gpui-fast-apple` 26, `gpui-fast-platform` 8 (dependency lists via the crates.io API). New relative
to 0.2.2: `accesskit` 0.24 and `accesskit_macos` 0.26, `taffy` 0.16.1 (`gpui 0.2.2` pins `=0.9.0`),
`resvg`/`usvg` 0.49, `objc2-*` frameworks (including `objc2-user-notifications`). The real count
(`cargo tree --prefix none -e normal | sort -u | wc -l`, 585 for the `gpui` app) needs a build:
unverified.

## Bench app implementation

Built in `apps/gpui-fast-bench` (2026-12-07): a copy of `apps/gpui-bench` with the identity changed
and the API changes below applied, same modules, same tests. 23,700 lines of Rust as in
`gpui-bench`; the port touched 27 files, 663 lines added and 489 removed
(`git diff --no-index --shortstat apps/gpui-bench/src apps/gpui-fast-bench/src`). The release binary
is 22.5 MB (gpui-bench: 20.0 MB). Structure and background-work pattern are those of
`docs/research/gpui.md` ("Bench app implementation"): framework executor (`cx.background_spawn`)
plus `async_channel` into a `cx.spawn_in` task.

Identity: crate and binary `gpui-fast-bench`, display name `Battle GPUI Fast`, bundle id
`dev.battle.gpui-fast`, scheme `battle-gpui-fast://`, About shows "GPUI Fast" and `0.1.22`. The
dependencies are the two aliases of "Version/commit" with `font-kit`; every supporting crate
resolves to the version the other apps use (`python3 -I scripts/parity-check.py`).

### Blocker found while building (fixed in 0.1.22): `gpui-fast-apple 0.1.21` does not compile with `font-kit`

`cargo check` stopped before our code: `gpui-fast-apple-0.1.21/src/text_system.rs:309` passes
`&mut self.font_selections` (an `FxHashMap`) to `fast::font_fallbacks::forget_cascades`, which takes
`&mut std::collections::HashMap<..>` (`E0308`, "expected `&mut HashMap<Font, FontId>`, found
`&mut HashMap<Font, FontId, _>`"). The code path exists only with the `font-kit` feature, which
macOS needs to draw text (see "Pitfalls"). It is the same on `longbridge/gpui-fast` main
(`600271aa`, 2026-12-07 09:34 UTC), and no newer release exists. The upstream Zed merge of the same
day (`4ca97e6f`, "Merge zed 344bcda into gpui-fast") changed the map type in `text_system.rs` while
the Longbridge-only `fast/font_fallbacks.rs` kept the std one. The macOS CI failure noted under
"Maturity" may be this.

Workaround while the pin was 0.1.21 (KI-150): a copy of the published source with `forget_cascades`
made generic over the hasher (one signature change), used through `[patch.crates-io]`. Fixed
upstream in 0.1.22, see below; the patch folder is gone.

### Bump to 0.1.22 (2026-12-07)

`gpui-fast`, `-platform`, `-macos`, `-macros`, `-apple`, and `-scheduler` 0.1.22 were published the
same day. The published sources of 0.1.21 and 0.1.22 differ in two files
(`diff -r` of `~/.cargo/registry/src/*/gpui-fast-*-0.1.2{1,2}`):

- `gpui-fast-apple/src/fast/font_fallbacks.rs`: `forget_cascades` takes `&mut FxHashMap<..>` (with
  `use gpui_util::collections::FxHashMap`) instead of the std `HashMap`. This is the KI-150 break.
- `gpui-fast/src/fast/bounds_tree.rs`: about 570 added and 126 removed lines in the replayed
  bounds grid (a `Rect` helper, `RESYNC_LOOKAHEAD`, resynchronising a replay after bounds are
  inserted or removed). Read only at the top of the diff; not checked against the Retained Mode
  audit again.

`platform`, `macos`, `macros`, and `scheduler` differ only in `Cargo.toml` and README. Result: the
app builds with `=0.1.22` on both crates, no `[patch.crates-io]`, no code change besides the
version text. `Cargo.lock` moved 11 packages (the 10 gpui-fast crates and the new
`gpui-fast-apple` entry from the registry) and nothing else. 156 tests pass, clippy is clean, and
all 36 scenarios pass the schema check (one run each, `--duration=5` for `tray-anim` and
`chart-stream`; one pass for the schema, not a measurement).

### API changes applied (0.2.2 to gpui-fast 0.1.21, unchanged in 0.1.22)

Compiler errors were 122 at the first full pass (some in clusters of one cause). The list is
complete for what this app uses.

| Change                                                                                                               | Sites | Effect                                                                                                                         |
| -------------------------------------------------------------------------------------------------------------------- | ----- | ------------------------------------------------------------------------------------------------------------------------------ |
| `App::open_window` returns `Task<Result<WindowHandle>>`; no sync variant (`open_window_sync` is `pub(crate)`)        | 10    | `ui::open_window_then`; `open_main_window` and `ensure_main` take a continuation; `launch` split into `launch`/`finish_launch` |
| `AsyncApp::update`, `read_global`, and `Entity::update/read_with` on async contexts return the value, not a `Result` | 40    | removed `?` and `.is_err()` loops (an app released early now panics instead of returning an error)                             |
| `Window::focus`, `focus_next`, `focus_prev` take `&mut App`                                                          | 9     | closures pass `cx`; `window.focus(entity.read(cx).focus_handle_ref(), cx)` needs a clone first (borrow)                        |
| `ShapedLine::paint(origin, line_height, align, align_width, window, cx)`                                             | 2     | `TextAlign::Left, None`                                                                                                        |
| `KeyBinding::new` takes `&'static str`                                                                               | 1     | `KeyBinding::load` with a parsed context predicate (user keymap text is dynamic)                                               |
| `Menu` has a `disabled` field; `MenuItem::checked/disabled`                                                          | 8     | `disabled: false`; checkmarks are native now (see below)                                                                       |
| `track_scroll` takes `&UniformListScrollHandle`                                                                      | 5     | `&self.scroll`                                                                                                                 |
| `ScrollWheelEvent` renamed `ScrollEvent` (deprecated alias) with a `source` field; `on_scroll_wheel` is `on_scroll`  | 6     | renamed; tests set `source: ScrollSource::Pointer`                                                                             |
| `ScrollHandle::max_offset` and `ListState::max_offset_for_scrollbar` return `Point`, not `Size`                      | 3     | converted at the `ScrollSource` impls in `scrollbar.rs`                                                                        |
| `StyleRefinement::text` is a `TextStyleRefinement`, not an `Option`                                                  | 1     | `.text.font_features = ..`                                                                                                     |
| `impl IntoElement for X` conflicts with the new blanket `impl<T: Element> IntoElement for T` (`E0119`)               | 2     | impls deleted                                                                                                                  |
| `window.draw(cx).clear()` is `.clear(cx)`                                                                            | 4     | tests only                                                                                                                     |
| `App::on_window_closed` callback gets the window id                                                                  | 1     | `|cx, _closed|`; the live-window comparison is unchanged                                                                       |
| `Application::new()`                                                                                                 | 1     | `gpui_platform::application()`                                                                                                 |

Test changes: `cx.update(|cx| cx.open_window(..))` becomes `tests::open_window_in` (request, then
`run_until_parked`, then read the result), the open-panel test runs on the test platform's
`prompt_for_paths` (it was `#[ignore]`d on 0.2.2), and the terminal test prints 400 lines instead of
200 because the test display is larger now (history 139 with 200 lines, below the test's 150).

### Built-ins used and not used

| Item                              | Decision                                                                                                                                                                       |
| --------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| Menu checkmarks (KI-013 for gpui) | used: View > Theme (four radio-like checks), Toggle Dark Mode, Hide from Dock are `.checked(..)` items; the "check prefix" text and the rebuild-for-label code are gone        |
| Activation policy                 | used: `App::set_activation_policy` replaces the `objc2` setter; the readback (`ACTIVATION_POLICY=` line) still asks AppKit, because no getter exists                           |
| Window drag                       | used: `Window::start_window_move` (macOS runs `performWindowDragWithEvent` and clears the pointer capture) replaces our `objc2` call                                           |
| Accessibility tree (KI-053)       | used: `role` and `aria_label` on buttons, sidebar entries, rows, the search box, and the settings switches; a test reads `debug_a11y_tree_json` with a simulated screen reader |
| Hot reload                        | feature `hotpatch` is now `gpui/hot-reload` (own `subsecond` code removed); see "Hot reload" for the trial                                                                     |
| Refresh interval                  | not swapped: `Window::refresh_interval` exists, but `measure_refresh` is kept so the number is produced the same way as in the other GPUI app                                  |
| Notifications                     | not swapped: `show_system_notification` needs a bundle (`UNUserNotificationCenter` aborts outside one), so `notify-rust` stays for bare-binary runs                            |
| Drag out (KI-077)                 | not swapped: the external-drag API needs an `on_drag` payload resolver, not a drop-in for `platform::drag_file`; `objc2` code stays                                            |
| Traffic-light hiding              | not swapped: `set_native_titlebar_visibility` hides the whole titlebar and was not verified to leave the frame; `objc2` code stays                                             |

### Retained Mode audit

State read outside entities and globals, found by search (`Rc<RefCell<..>>` 8 sites, `Rc<Cell<..>>`
4, atomics for cancel and progress flags, `Instant::now()` in views):

- `charts.rs` (`live`, `bars`, `view`, `plot`), `terminal.rs` (`grid`), `scrollbar.rs`,
  `webview.rs`: every mutation is followed by `cx.notify()` on the owning view (`tick`, `zoom_at`,
  `pan`, `load`, the PTY reader task), and `plot.set(bounds)` runs in paint and is read only by
  event handlers.
- Sidebar animation reads `Instant::now()` in `MainView::render` and calls
  `window.request_animation_frame()` while it animates, which invalidates the view being rendered.
- Atomics are progress and cancel flags that tasks copy into entities before notifying.
- The measurement hooks (`frame_presented`, `measure_refresh`, `frame_tick`) work as before:
  `on_next_frame` callbacks run, and `frame_tick` calls `cx.notify()` on the main view each frame in
  the `redraw` and `scroll` modes. The `idle` mode counts `MainView::render` calls, so it sees only
  the root view; a nested view that re-rendered alone would not be counted (none did: `frames` is 0
  in the smoke run).
- No stale UI was found by the 156 tests (they click, type, and read element positions with
  retention on) or by the 38-scenario smoke run. Not done: a frame-by-frame comparison against
  `GPUI_VIEW_RETENTION=0` (screenshots are a later phase); the variables were not set anywhere.

## Dynamic tray icon

Same as `gpui`: `tray-icon` (`set_icon_templated`, `set_title`, `set_tooltip`, menu item text) is
independent of GPUI. The cost measured for `gpui` (10 % of one core at 10 fps) came from the app's
own animation loop and `tray-icon`, not from the framework; expect no change. One difference in the
loop: with Retained Mode a tray tick that only updates `tray-icon` draws nothing in GPUI.

## Hidden from Dock and app switcher (tray-only mode)

Level: built in on macOS (new). `ActivationPolicy::{Regular, Accessory}`
(`platform.rs:165-172`), `App::set_activation_policy` (`app.rs:2376`, "Use this for an accessory
app that shows windows, such as a menu bar utility"; "After switching to Regular, activate the app
yourself"), `Application::with_windowing(WindowingRequest::Headless)` to start without a Dock icon
(`app.rs:301-309`), and `platform.rs` applies `Accessory` before the run loop and `Regular` in
`did_finish_launching` (`gpui_macos/src/platform.rs:536-555`). On Windows and Linux the setting is
ignored (`platform.rs:160-164`); skip-taskbar and tool-window hints are not exposed (unverified).
0.2.2 had no API, so `platform::set_hide_from_dock` (`objc2`) could be replaced. What stays the
same: macOS shows no menu bar for an Accessory app, and KI-044 (scripted Show does not raise the
window) is macOS behavior that this API does not fix. `LSUIElement` in `Info.plist` is the other
route, independent of the framework.

## Background work and data

Level: built in, same API. `cx.background_spawn`, `cx.spawn`, `cx.spawn_in`, `WeakEntity::update`
(`crates/gpui/src/app/async_context.rs`, `app/context.rs:649`), `BackgroundExecutor::spawn`
(`executor.rs:120`). The executor moved onto a `scheduler` crate (`gpui-fast-scheduler`, new
dependency; `crates/scheduler`); the macOS dispatcher is `AppleDispatcher`
(`gpui_apple/src/dispatcher.rs`). Pattern for SQLite: thread pool task plus channel, as in the
`gpui` note. Retention note: a task that updates an entity without notifying it does not redraw
readers (`retained-mode.md:26-60`); call `cx.notify()` after `this.update(...)` as the bench does.

## Fonts

Level: built in. `cx.text_system().add_fonts(Vec<Cow<'static, [u8]>>)` (`text_system.rs:304`);
system fonts by family name. The macOS text system is CoreText through `gpui_apple`
(`font-kit` feature, see "Pitfalls"). CFF `.otf` and variable fonts: not checked (Allo's static
CFF files loaded in 0.2.2; the same CoreText path is used, unverified). Startup cost and binary
size: unmeasured.

## HTTP fetch

Level: no concrete client, same as 0.2.2. `App::http_client()` and `Application::with_http_client`
exist (`app.rs:287,2353`); the published crates depend on the `gpui-pre-http-client =0.3.16` trait
crate, and `reqwest_client` is not among the published crates (`docs/releasing.md:3-6`,
`release.toml`). The shared `ureq` path applies, with the 8-thread pool.

## Application update

Level: crate (`cargo-packager-updater`), unchanged. `App::restart(...)` exists on the `Platform`
trait (`platform.rs:414`; `gpui_macos/src/fast/restart.rs`: relaunch through `/bin/bash -c` with the
old pid) and could replace our spawn-and-quit relaunch; not needed for parity.

## Application menu

Level: built in, with state (changed; used in the bench app: View > Theme, Toggle Dark Mode and
Hide from Dock are native checkmark items, and a unit test reads the `checked` flags; the menu
itself was not opened on screen yet). `Menu { disabled }`, `MenuItem::Action { checked, disabled }`
and the `.checked(bool)`, `.disabled(bool)` builders (`platform/app_menu.rs:4-33,98-102,173-218`).
The macOS backend sets `NSControlStateValueOn` and `setEnabled` (`gpui_macos/src/platform.rs:431-
434,453`). `examples/set_menus.rs:107-113` shows checkmarks. `os_submenu(Services)`, `OsAction`,
the Window menu, `cx.hide()`/`hide_other_apps`/`quit` as before. Menu validation moved to a
hang-proof entry point (`gpui_macos/src/fast/menu.rs:1-17`, "macOS 26+ validates menu items on its
own", which hung the main thread upstream): relevant on macOS 27 here. Still absent: relabel in
place (rebuild with `set_menus`, `app.rs:3177`), per-window menus, a Help-menu type, context-menu
widget. The test platform exposes menus through `get_menus` (unverified). KI-013 shrinks to the
context menu and relabeling.

## Keyboard shortcuts

Level: built in, same as `gpui`: key contexts, chords, `cx.bind_keys`, `clear_key_bindings`,
focus traversal (`tab_stop.rs`, `fast/tab_stop.rs`), `keyboard_layout` and `keyboard_mapper` on the
platform (`platform.rs:675-677`). Global hotkey: no, use `global-hotkey`. Menu accelerators come
from the keymap (`set_menus(menus, keymap)`, `platform.rs:529`). `NativeView` adds
`reserve_action` so a web view does not swallow chosen shortcuts (`window/native_view.rs:156`).

## Hot reload

Level: built in as a cargo feature, verified in the bench app (0.2.2: no, KI-016).

- Feature `hot-reload` (`crates/gpui/Cargo.toml` features: `dep:subsecond`, `dioxus-cli-config`,
  `dioxus-devtools-types`, `async-tungstenite`, `smol`). The `gpui_hot_reload` cfg is set by
  `build.rs` only when the feature is on, `debug_assertions` are on, and the target is macOS,
  Linux, Windows, or iOS (`crates/gpui/build.rs:27-33`): release builds never contain it.
- `hot_reload::init` connects to the `dx` development server and applies `subsecond` patches, then
  calls `refresh_windows` (`crates/gpui/src/hot_reload.rs:15-58`). It warns "Launch the app with
  `dx serve --hot-patch`" when no server is found (`hot_reload.rs:24-27`). Every view render goes
  through a patchable boundary (`view.rs:94-110,313-330`), so the app needs no `subsecond::call`.
  `pub extern crate subsecond` is exported (`gpui.rs:7-19`).
- What it should handle: render code and everything render calls; state survives because only code
  is patched. Setup: `dx` 0.7.x (`dioxus-cli-config =0.7.10` is pinned in `Cargo.toml`), the
  feature, and `dx serve --hot-patch`.
- Risk: KI-016's failure was at link time with `dx` dropping native link inputs
  (`_IOSurfaceCreate`, then `_sqlite3_*`). `io-surface` is still in the vendored `Cargo.lock` and
  `gpui_apple/src/metal_renderer.rs` still uses IOSurface, so the same failure may recur.
  Unverified when this section was written; result below.
- Result (2026-12-07, release of `dx` 0.7.11, macOS 27):
  `dx serve --hot-patch --bin gpui-fast-bench --features hotpatch --platform macos --interactive false`
  (the app's `hotpatch` feature is `gpui/hot-reload`) built the "fat" binary in 82 s, linked without
  the IOSurface or sqlite errors of KI-016, and launched the app. An edit of `src/ui.rs` (a
  `log::info!` in the status bar render) was patched into the running process ("Hot-patching:
  src/ui.rs took 6831ms", then 5057 ms for a second edit); the new log line appeared at once, the
  process id stayed the same, and the windows were refreshed by the crate. What was not checked: a
  visible label or color change on screen, and state kept across a patch in the UI (the process kept
  running, so entity state was kept by construction). Edit-to-screen is 5 to 7 s after the first
  build, against a debug incremental build plus launch for the apps without hot reload
  (`scripts/bench-iterate.sh`).

## Window customization

Level: built in; macOS items that needed `objc2` in 0.2.2 are mostly built in now.

| Capability                                 | Evidence                                                                                                                                                                                                                       |
| ------------------------------------------ | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| Hide native titlebar                       | `TitlebarOptions { appears_transparent, traffic_light_position }` (`platform.rs:3023-3033`)                                                                                                                                    |
| Move traffic lights at runtime             | `Window::set_traffic_light_position` (`window.rs:3711`)                                                                                                                                                                        |
| Hide the native titlebar and buttons later | `Window::set_native_titlebar_visibility` (`window.rs:3717`; macOS `window.rs:1757-1761`), unverified at runtime                                                                                                                |
| Drag region                                | `Window::start_window_move` on macOS runs `performWindowDragWithEvent` (`gpui_macos/src/fast/composition.rs:676-690`); `WindowOptions::app_owns_titlebar_drag` (`platform.rs:2833`) keeps AppKit from delaying titlebar clicks |
| Double-click to zoom                       | `Window::titlebar_double_click` (`window.rs:7989`), `zoom_window` (`window.rs:3650`)                                                                                                                                           |
| Frameless windows                          | `window_decorations`, `titlebar: None` still gives buttons unless hidden as above                                                                                                                                              |
| Transparency and blur                      | `WindowBackgroundAppearance::{Opaque, Transparent, Blurred, MicaBackdrop, MicaAltBackdrop}` (`platform.rs:3097-3117`)                                                                                                          |
| Min size, resizable, fullscreen            | `window_min_size`, `is_resizable`, `toggle_fullscreen` (`window.rs:7697`)                                                                                                                                                      |
| Always on top                              | `WindowKind::PopUp`, `Floating`                                                                                                                                                                                                |
| Follow system light/dark                   | `Window::appearance`, `observe_window_appearance` (`window.rs:3580,2947`)                                                                                                                                                      |
| Force light/dark chrome                    | `App::set_window_appearance(Option<WindowAppearance>)` (`app.rs:2073-2079`; sets `NSApplication.appearance`)                                                                                                                   |
| Custom cursors                             | `CursorStyle` enum plus `hide_cursor_until_mouse_moves` (`platform.rs:620-627`); image cursors not found                                                                                                                       |
| Edited-dot, window title                   | `set_window_edited` (`window.rs:3733`), `set_window_title`                                                                                                                                                                     |

Blur (KI-142): 0.2.2 used `NSVisualEffectView` with material `Selection`
(`gpui-0.2.2/src/platform/mac/window.rs:2500-2508`). gpui-fast uses `UnderWindowBackground`, sets
blending mode `BehindWindow`, and strips the layer tint and saturation filter; the comment says the
old material "has no `CABackdropLayer` on macOS 27, so nothing behind the window was blurred"
(`gpui_macos/src/window.rs:4304-4320`, `4324-4370`). That matches KI-142's symptom (a sharp ghost
instead of blur) on this machine's macOS 27.2.1. Whether it is fixed in practice needs a
screenshot; unverified.

## Testing

Level: built in (`test-support` feature), improved.

- Same harness as 0.2.2 (`TestAppContext`, `VisualTestContext`, `run_until_parked`,
  `simulate_keystrokes`, `simulate_click`), plus `TestApp` with automatic effect flushing
  (`app/test_app.rs:1-26`) and simulated display, scale, refresh-interval, and visibility changes
  (`app/test_context.rs:485-550`).
- The test platform queues `prompt_for_paths` and `prompt_for_new_path`, and the context answers
  them (`platform/test/platform.rs:639-646`, `app/test_context.rs:411-434`), so KI-082's
  `#[ignore]`d open-panel test can run. `simulate_system_notification_response` covers notifications
  (`test_context.rs:479`).
- Pixel tests: `VisualTestContext::capture_screenshot` renders a window to an `RgbaImage` through
  `Window::render_to_image` (`app/visual_test_context.rs:380-386`, `window.rs:3521`); real Metal
  rendering, so it needs a GPU session (unverified in headless CI).
- The project's own tests: an oracle that renders retained and from-scratch windows through random
  histories and requires equal frames (`fast/tests/oracle.rs`, `docs/retained-mode.md:203-225`), and
  `cargo run -p gpui_perf --release -- --headless --verify`.
- Accessibility tree for end-to-end tools: AccessKit, see Accessibility. Not run.
- Limits that stay: test windows have no native handle, so raw-window-handle code (the wry web
  view) panics in tests; `debug_selector` is debug-only. Test build time with a bigger tree:
  unmeasured.

## Scrollbars

Level: own code, as in 0.2.2. No scrollbar element in `crates/gpui/src/elements` (listing above; a
search for `struct Scrollbar` finds none). `Platform::should_auto_hide_scrollbars`
(`platform.rs:629`) exists. New: scroll-layer-aware scrollbar support, `ListState::
set_offset_from_scrollbar` is treated as a wheel scroll (`docs/scroll-layers.md:69-72`). The
`scrollbar.rs` of the bench app (reads `NSScroller` through `objc2`) can stay.

## Table / data grid

Level: own code. `examples/data_table.rs` (494 lines: 10,000 `uniform_list` rows, drag-resizable
columns, a scrollbar built from `canvas`) is an example, not a widget. GPUI Kit's table is the
ecosystem option, not used. Retention helps tables that update a few cells: text whose size does
not change is re-measured without dirtying the row (`docs/retained-mode.md:166-176`).

## Text input and editing

Level: own code. `examples/input.rs` is 917 lines (0.2.2 version was about 700 after trimming).
`EntityInputHandler` (`input.rs:28-130`) gained defaulted `set_selected_text_range`,
`text_length_utf16`, `selection_bounds_for_range`, `accepts_text_input`,
`text_input_configuration`, `text_input_editable_range`. The window asks the focused input handler
every frame; those calls update the input's entity but "do not count as changing it unless it
notifies while it is asked" (`retained-mode.md:116-119`). No code-editor component; syntax
highlighting stays `syntect`.

## Layout system

Level: built in. Taffy 0.16.1 with flex, grid, and block (`crates/gpui/Cargo.toml` `taffy`
features), `container_query.rs` element (new relative to 0.2.2: unverified what it does), scroll
containers, `uniform_list` and `list`. New: layout nodes are kept between frames and a text node's
measurement is reused (`docs/retained-mode.md:147-176`; `fast/layout.rs`). RTL layout mirroring: no
setting found; `fast/bidi_wrap.rs` handles bidi text wrapping (unverified depth). Layout debugging:
`inspector` feature (`crates/gpui/Cargo.toml`), debug overlay (`debug_overlay.rs`). `layout-stress`
timing: the bench's wrapper-element trick between `request_layout` and `prepaint` still works if
layout is not retained away; with retention, layout of unchanged nodes is skipped, which the
scenario will show as a low number: label it.

## Accessibility

Level: built in (changed from "no"). In the bench app the main window's controls have roles and
labels (KI-151); the tree was checked in a test (`debug_a11y_tree_json` with
`simulate_accessibility_activation`), not with VoiceOver. Original reading follows. AccessKit is a
dependency (`accesskit 0.24`, re-exported: `pub extern crate accesskit`, `gpui.rs:5`); guide
`crates/gpui/src/_accessibility.rs`; architecture in `crates/gpui/src/window/a11y.rs:1-60`; example
`examples/a11y.rs` (spin button, switch, list, labelled button). Elements get a role and label with
`div().id(..).role(Role::Button).aria_label("...")` (`elements/div.rs:1356,1378`); nodes need a
`GlobalElementId` (an `id`) and a role to be reported. The macOS adapter is `accesskit_macos`
`SubclassingAdapter` (`gpui_macos/src/window.rs:2642-2660`) and the tree is built only while
assistive technology is attached; "on macOS, many ordinary apps attach: window managers, clipboard
and password managers, input methods" (`retained-mode.md:64-66`), in which case every frame builds
and sends the whole tree, so an accessibility-on run costs more CPU than the one the perf README
shows. Impact on us: KI-053's VoiceOver labels from `docs/design.md` become possible; frames in a
benchmark with VoiceOver or Accessibility Inspector attached are not comparable. Reduce Motion and
increased contrast: flags only, the OS values must be read by the app. Not verified with System
Events or VoiceOver.

## IME and internationalization

Level: built in, unchanged in kind: CoreText shaping, `EntityInputHandler` with marked text.
`gpui_macos/src/fast/marked_text.rs` is new (what it fixes: unverified). `fast/number_shaping.rs`,
`fast/bidi_wrap.rs`, `fast/line_break.rs` exist (unverified). Re-run the headless composition
tests; a live input source was not tried for `gpui` either.

## Clipboard and drag and drop

Level: built in. Text and images through `ClipboardItem` (unchanged); files in with
`on_drop::<ExternalPaths>` (`interactive.rs:715-722`, `FileDropEvent` at `758`); files out with an
external drag payload: `ExternalDragPayload::Files(FileDragPaths)`
(`interactive.rs:724-741`), a `external_payload_source` on the drag (`app.rs:3850-3862`), the
`on_drag` listener's external payload resolver (`elements/div.rs:680-690`), and
`start_external_drag` on macOS (`gpui_macos/src/window.rs:2499-2510`). This replaces KI-077's
`objc2` code if it works; unverified at runtime. Also `read_from_clipboard_async`
(`platform.rs:641`).

## Native dialogs

Level: alert built in; file panels without filters (KI-082 unchanged); no color or font picker.
`PathPromptOptions { files, directories, multiple, prompt }` (`platform.rs:3133-3142`) has no
filters, title, or message; `prompt_for_paths` sets only the three flags and the prompt label
(`gpui_macos/src/platform.rs:850-905`); `prompt_for_new_path` takes a directory and suggested name
(`platform.rs:489-493`). `Window::prompt(PromptLevel, ..)` for alerts (`window/prompts.rs`). The
one change is for tests (see Testing).

## About window

Level: own code. Nothing about About panels in the platform; `orderFrontStandardAboutPanel` stays
`objc2`. `Platform::set_app_identity(identifier, name)` (`platform.rs:571`) sets the process name.

## Notifications

Level: built in (changed from crate). `SystemNotification { tag, title, body, actions }`,
`SystemNotificationAction`, `SystemNotificationResponse` (`platform.rs:719-755`),
`App::show_system_notification` (`app.rs:2235`), `dismiss_system_notification`,
`on_system_notification_response` (`platform.rs:581-606`). The macOS implementation uses
`UNUserNotificationCenter` with a worker thread so waits never block the UI
(`gpui_macos/src/system_notifications.rs:1-10`), `example/system_notifications.rs` shows posting,
replacing by tag, dismissing, and handling a response. Needs a bundle and the permission flow
(KI-089 class: unverified).

## Single instance and deep links

Level: deep links built in; single instance own code. `Application::on_open_urls`
(`app.rs:366`, `gpui_macos/src/platform.rs:846`), `Application::on_reopen` (`app.rs:376`),
`register_url_scheme` (`platform.rs:483`), `open_url`. File-open events arrive as `file://` URLs
as in 0.2.2. No single-instance API found; our Unix-socket code applies. The `restart` helper
always opens a new instance (`fast/restart.rs:33` test name `relaunch_always_opens_a_new_instance`).

## Autostart, Dock, and taskbar

Level: own code for login item and Dock badge; built in for Dock menu. `set_dock_menu`
(`app.rs:3188`), `add_recent_document` (`platform.rs:536`), `update_jump_list` (`platform.rs:537`).
No badge or progress API found (searched `badge`, case-insensitive, in `platform.rs`, `app.rs`,
`gpui_macos/src/platform.rs`).

## Secure storage

Level: built in on macOS. `write_credentials`, `read_credentials`, `delete_credentials`
(`platform.rs:655-673`, `app.rs:2167`), Keychain in `gpui_apple/src/keychain.rs`. 0.2.2 has the
same trait methods; our apps all use `security-framework` for equal behavior.

## Animation and micro-interactions

Level: built in. `AnimationExt::with_animation` (`elements/animation.rs`), new `SpringConfig`,
`SpringState`, `step`, `settle_time` (`spring.rs:13-160`), chained animations, and
`App::reduce_motion` honored by the helpers. No transform API found for scale and rotate in
this pass (unverified; 0.2.2 had none). Frame demand: an animation that needs frames must call
`request_animation_frame` or use the animation element, or retention shows a still frame.

## Widget breadth

Level: primitives only (`div`, `uniform_list`, `list`, `img`, `svg`, `canvas`, `anchored`,
`deferred`, `surface`, `text`; `crates/gpui/src/elements`). No button, input, table, tree, tabs,
select. GPUI Kit (`gpui-component 0.12.0`, 2026-11-30) supplies those and lists `gpui-fast
^0.1.20` as a dependency alongside `gpui-pre =0.3.15` (crates.io API); the `compat/` crates let a
GPUI Kit app run on gpui-fast through `[patch.crates-io]` (`compat/README.md`). We do not use it:
the comparison measures the framework's own primitives.

## Theme support

Level: own code. No theme API in the crate (`colors.rs` has default color constants only). Light and
dark: `Window::appearance`, `observe_window_appearance`; forced chrome appearance with
`App::set_window_appearance`. System accent and increased contrast: through `objc2` as before.

## Screen and page routing

Level: own code. No router. A two-finger swipe arrives as scrolling (KI-177); only a three-finger
swipe arrives as `MouseButton::Navigate`, as in 0.2.2 (`gpui_macos/src/events.rs`).

## Web view embedding

Level: native-view composition built in (new); the web view itself is app code or a crate.

- 0.2.2 (KI-113): `wry` `build_as_child` attaches the `WKWebView` over everything GPUI draws.
- Here (opt-in, macOS/Windows/Linux per README.md:38-54): `Window::enable_window_composition()`
  (`fast/composition.rs:1261`) returns a controller; `create_native_surface()` makes a surface whose
  platform handle on macOS is an `NSView` to parent native content to; GPUI's popovers, menus, and
  dialogs draw above it ("GPUI overlays ... render above the native content", README.md:38-46;
  design in `fast/composition.rs:1-40`; example `gpui_perf/examples/native_webview.rs:1392`,
  creating a `WKWebView` directly with `objc` and adding it to the surface view at `515-570`).
- Second route: `NativeView::new(view: NonNull<c_void>, window, cx)` is an `unsafe` constructor
  that composites any live, unparented `NSView` beneath GPUI content as an element, with input
  routing rules and `reserve_action` for shortcuts (`window/native_view.rs:110-160`; examples
  `examples/native_view.rs`, `native_view_appkit_field.rs`).
- What it does not give: a web view API. Both examples create the `WKWebView` with `msg_send!`. Our
  `wry 0.58` code needs a parent handle: `WebViewBuilder::build_as_child` takes a `HasWindowHandle`,
  so wrapping the composition surface's `NSView` in an AppKit window handle could work; whether wry
  accepts it, and the JS messaging, navigation events, and `window.ipc` plumbing, are unverified.
  `NativeView` needs an unparented view, which `build_as_child` does not produce. The Linux
  example uses a fork, `lb-wry 0.53.3` (`gpui_perf/Cargo.toml`), so Longbridge patches wry for this.
- Keyboard: a `WKWebView` takes keys first, and Command or Control combinations as key equivalents;
  GPUI sees the leftovers (`native_view.rs:40-60`).
- Cookies and storage isolation, WebGL, the `webview` scenario: unchanged from the `gpui` note
  (WebKit is the same). Headless tests cannot create native views (`NativeView::new` fails off
  macOS; test windows have no handle).

## File processing

Level: own code. `pulldown-cmark`, `csv`, `notify`, `syntect` as in the other apps. Large lists
benefit from scroll layers; `list`'s variable-height measuring is the same API.

## App customization and installer

Level: as `gpui`: `cargo-packager` metadata and our DMG step; runtime Dock icon change is
`objc2`. Nothing in the repo handles icons, plists, or installers.

## Charts and dynamic visualization

Level: own code on `canvas` and `PathBuilder`/`paint_path` (`window.rs:5613`), `paint_layer`
(`window.rs:5351`). New: tessellated paths and their tile bins are kept between frames "keyed by
the builder's events and style" (`fast/path_cache.rs:1-20`, 2,048 shapes or 8 MiB per generation),
which targets "a sparkline in every row of a table, a chart". The `chart-stream` scenario rebuilds
paths every frame with changing data, so the cache will not hit for the live series; the sparklines
in grid rows and the static scatter may. KI-105's 1.5 GB RSS growth is unverified here. Pinch:
`PinchEvent` and `Interactivity::on_pinch` (`interactive.rs:592-614`, `div.rs:410`; macOS emits it
from `magnifyWithEvent:` at `gpui_macos/src/window.rs:167`, `events.rs:259`), which retires KI-024.
`dynamic_textures.rs` offers mutable GPU textures for per-frame content (`Window::
create_dynamic_texture`).

## Embedded terminal

Level: own code on `rio-vt`, unchanged; a monospace grid with `paint_quad` and text runs. Retention
may skip rows that did not change if each row is its own view; dirty-rows-only drawing is the
bench's job as before.

## App folders and logging

Level: own code, same as 0.2.2. No `data_dir`, `app_support`, or logger in `crates/gpui` or the
platform crates (the only path APIs are `app_path` and `path_for_auxiliary_executable`,
`platform.rs:617-618`). GPUI logs through the `log` facade. `shared/app_log.rs` with
`dev.battle.gpui-fast` applies; keep the bundle id `dev.battle.gpui-fast`.

## Parity checklist

Everything a new bench app must match so it is identical to the existing three. Each line points
to the authoritative spec; when this list and a spec disagree, the spec wins and this list gets
fixed. Copy this file into the new app's research note ("Parity checklist") and tick items as
they land; the ledger cell for the item changes in the same commit.

The three existing apps are working references for every line: `apps/gpui-bench`,
`apps/cpui-bench`, `apps/rune-bench`. When behavior is unclear, run one of them
(`make run APP=gpui`) and match what it does, then check the spec.

### Sources of truth

| Spec                      | Defines                                                              |
| ------------------------- | -------------------------------------------------------------------- |
| `docs/test-app.md`        | Behavior: windows, menus, shortcuts, panels, CLI, phase 1 and 2      |
| `docs/design.md`          | Look: layout, sizes, labels, formatting, colors, motion, states      |
| `docs/scenario-schema.md` | Every scenario's JSON fields, units, and definitions                 |
| `docs/criteria.md`        | What is measured and how, and what each research section must answer |
| `assets/`                 | Fonts, themes, app icon, tray icons, DMG background (use as is)      |
| `shared/`                 | Source copied unchanged (`term_input.rs`, `app_log.rs`)              |
| `docs/LEDGER.md`          | The item list every app is tracked against                           |

### Identity and build

- [x] Folder `apps/<key>-bench`, standalone crate, binary `<key>-bench`, crate `<key>_bench`
- [x] Framework pinned exactly (`=x.y.z` or full git `rev`); `Cargo.lock` committed
- [x] Shared release profile (`docs/workflow.md` "Release profile"), Rust stable
- [x] Supporting crates at the same resolved versions as the other apps (`cargo tree -i <crate>`
      in every app): `rusqlite` (bundled), `ureq`, `tray-icon`, `global-hotkey` (if used),
      `csv`, `pulldown-cmark`, `syntect`, `notify`, `rio-vt`, `wry`, `log`, updater crate
- [x] `shared/term_input.rs` and `shared/app_log.rs` copied unchanged; `make check-shared` passes
- [ ] Bundle id `dev.battle.<key>`, display name `Battle <Name>`, version `0.1.0`
- [ ] Embedded fonts Allo and Obel Mono from `assets/fonts/`; themes from `assets/themes/`

### Command line contract (test-app.md phase 1 item 8, phase 2 items 15 and 17)

Flags, same names and meaning as the other apps:

- [x] `--exit-after-first-frame` prints `FIRST_FRAME_MS=<n>` and exits
- [x] `--scenario=<name>` runs the scenario, prints one JSON line, exits
- [x] `--duration=<seconds>` for `idle`, `scroll`, `tray-anim`, `chart-stream`
- [ ] `--db=<path>`, `--http-base=<url>`, `--update-url=<url>`, `--update-pubkey=<key>`
- [ ] `--state=<name>` and `--theme=light|dark` (screenshot states, then `STATE_READY`)
- [ ] `--native-titlebar`, `--no-embedded-fonts`, `--tray-only`, `--keep-running`,
      `--keymap=<file.json>`
- [ ] `--route=<path>`, `--sidebar=collapsed`, `--theme-file=<file.json>`
- [ ] Fixture folder flag: `--fixtures=<dir>` (as Rune and GPUI; CPUI splits it into
      `--editor-dir`, `--images-dir`, `--files-dir`)

Stdout lines scripts parse (exact spelling):

- [x] `PID=<pid>` at start
- [x] `WINDOW_ID=<CGWindowID> NAME=<main|child-N|fonts|about|editor|...>` for every window
- [x] `FIRST_FRAME_MS=<n>`, `STATE_READY`, and the scenario JSON line, nothing else on stdout
      during a scenario

Environment and folders (phase 2 item 21):

- [x] `APP_DATA_DIR`, `APP_LOG_DIR`, `RUST_LOG` honored through `app_log.rs`
- [ ] Without `--db`, `<data>/battle.db` is used if present
- [ ] Fixture lookup: flag, then `<data>/<name>`, then `results/tmp` above the cwd or executable
- [x] Log file `<logs>/<key>-bench.log` with the startup line and the events in item 21

### Phase 1 (test-app.md "Phase 1")

- [ ] 1 Main window 1024×768, custom titlebar 40 px (title + search box, traffic lights kept and
      repositioned, drag, double-click zoom), `--native-titlebar` fallback
- [ ] 1 Data grid: columns id (Obel Mono, right), name, category, price (right, 2 decimals),
      created_at, Trend sparkline (design.md); sticky header; sort asc/desc off the UI thread;
      column resize; virtual rows, alternating background; single selection; 10,000 rows at
      start, up to 100,000 after Load
- [ ] 1 Design applied (design.md layout, labels, empty/loading/error/disabled states)
- [ ] 1 Scrollbars on every scrollable area
- [ ] 2 Child window 400×300, up to 5, frameless, custom close/minimize, rounded, translucent;
      live light/dark switch
- [ ] 3 Tray: template icons from `assets/tray/`, menu (Show/Hide, Open Window, Check for Updates…,
      Options submenu with Hide from Dock and Keep Running When Closed, Quit) with design.md labels;
      busy icon; 10 fps animation with progress title and tooltip; ends on busy badge for 2 s
- [ ] 3 Tray-only mode at runtime and with `--tray-only`; regular (menu bar, Dock icon) while a
      window is open, tray-only again when the last window closes
- [ ] 3 Closing and quitting per the table in item 3: "Keep Running When Closed" (tray menu and
      Settings, `--keep-running`, saved as `keep_running` in `<data>/settings.json`); tray-only
      always keeps running; only tray Quit exits in tray-only mode; tray Show, the hotkey, a Dock
      icon click, and a deep link reopen main
- [ ] 3 Application menu exactly as listed (App, File with Recent, Edit, View, Window, Help with
      Documentation and Show Log Folder); dynamic state (Insert 10k disabled while writing,
      dark-mode checkmark)
- [ ] 3 Context menu on a row: Copy Name, Copy as JSON, Delete Row
- [ ] 3 Shortcuts: list navigation, Enter, Cmd+C, Esc, Tab order, chord Cmd+K Cmd+T, global hotkey
      Ctrl+Opt+Cmd+;, `--keymap` overrides shown in menus, text field wins when focused
- [ ] 3 About window (custom, Opt+click for the standard panel)
- [ ] 4 SQLite panel: Load, `LIKE` search, Insert 10k in one transaction, all off the UI thread
- [ ] 5 Fonts window: Allo, Obel Mono, Helvetica Neue, Menlo × Regular/Medium/Bold, mixed-script
      line
- [ ] 6 HTTP panel: Fetch, Fetch 100 with progress, cancelled on window close
- [ ] 7 Update check from main window and tray (verify signature, up to date / available)
- [x] 8 CLI and scenarios (above)
- [x] 9 Tests: filter, insert count, open child, closing main closes children, search filters,
      scroll to row 9,999, headless note; unsupported ones `#[ignore]` with a reason
- [x] 10 Gaps recorded, never faked
- [x] Hot reload tried (criteria.md "Hot reload"), result recorded

### Phase 2 (test-app.md "Phase 2")

- [ ] 1 Editor window, two tabs (plain textarea, code editor with `syntect`, line numbers,
      current line, undo/redo)
- [ ] 2 Layout window with RTL toggle; 3 Images window, 1,000 thumbnails
- [ ] 4 Accessibility roles and labels; 5 IME and mixed scripts
- [ ] 6 Clipboard and drag and drop; 7 Dialogs; 8 Notifications with Show action
- [ ] 9 Single instance and `battle-<key>://row/<id>`, `battle-<key>://route/<path>`, file open
      events
- [ ] 10 Dock badge, Dock menu, Launch at Login; 11 Keychain token
- [ ] 12 Every design.md "Motion" animation, Reduce Motion respected
- [ ] 13 Web view on browserleaks WebGL with both messages
- [ ] 14 `panic-bg` survives with an error banner
- [ ] 15 Sidebar routes (Home, Data, Files, Editor, Settings, About, `/item/<id>`), history,
      collapse rules (toggle, View menu, Ctrl+Cmd+S, drag below 120 px)
- [ ] 16 Files window: CSV table, Markdown, Watch, progress and Cancel
- [ ] 17 Themes: System, Light, Dark, High Contrast, accent, `--theme-file` reload
- [ ] 18 Charts window: live line chart, bar chart, 100,000-point scatter, grid sparkline
- [ ] 19 Terminal window with `rio-vt`, Obel Mono 13 px, 10,000 lines scrollback
- [ ] 21 App data and logs (above)

### Scenarios (docs/scenario-schema.md)

Every name below prints one JSON line that passes `scripts/check-schema.sh`, with `null` plus a
`notes` string for a field the framework cannot measure:

- [x] Phase 1: `idle`, `scroll`, `multiwindow`, `db-load`, `db-search`, `db-write`, `table-sort`,
      `table-resize`, `sidebar-toggle`, `http-load`, `http-concurrent`, `http-slow`,
      `update-check`, `tray-anim` (`soak` is optional: `bench-soak.sh` falls back to plain mode)
- [x] Phase 2: `routes`, `theme-switch`, `textarea-type`, `editor-open`, `editor-type`,
      `editor-scroll`, `input-latency`, `layout-stress`, `resize`, `images`, `panic-bg`,
      `csv-load`, `csv-sort`, `md-load`, `md-scroll`, `file-watch`, `chart-stream`,
      `chart-interact`, `term-flood`, `term-echo`, `term-resize`, `webview`
- [x] Packaging: `update-install` (driven by `scripts/update-e2e.sh`)
- [ ] "Visible" and frame times are stamped at the presented frame, as schema.md defines; if the
      framework cannot report presentation, say so in `notes` (see KI-140)

### Packaging (test-app.md "Packaging stage")

- [ ] `make bundles APP=<key>`: `.app` and `.dmg`, ad-hoc signature valid, DMG layout correct
- [x] `battle-<key>://` scheme and `.csv`, `.md`, `.json` file types registered
- [x] `make update-e2e APP=<key>` passes, tampered update rejected

### Screenshots (test-app.md "Screenshots")

- [ ] Every `--state` name in the table, light and dark, in `docs/screenshots/<key>/<light|dark>/`
- [ ] Reviewed against design.md and the other apps; differences caused by the framework recorded
      in `KNOWN_ISSUES.md`

### Records

- [ ] `docs/research/<key>.md`: every criteria.md section C feature with evidence, "DX notes"
      friction log, "App folders and logging", "Next steps"
- [ ] `docs/LEDGER.md` column complete; `KNOWN_ISSUES.md` entries for every gap
- [ ] `docs/VERIFY.md` column for the hands-on checks

Ticked on 2026-12-07 (phase 4, `apps/gpui-fast-bench`), with what was and was not run:

- Run: the release binary with `--exit-after-first-frame` (`PID=`, `WINDOW_ID=`, `FIRST_FRAME_MS=`),
  all 36 scenarios once each with `scripts/bench-scenario.sh --runs=1 --warmup=0` (every line passes
  `scripts/check-schema.sh`; `--duration=5` for `tray-anim` and `chart-stream`), `make test`
  (156 passed, 2 ignored), `make lint`, `make check-shared`, `scripts/parity-check.py` (shared
  crates equal, no hard difference), and `dx serve --hot-patch`.
- Not run: `STATE_READY` and every `--state`, `--tray-only`, `--keymap`, `--native-titlebar`,
  `--theme-file`, `--route`, and `--sidebar` (found in the source by `parity-check.py`), the menus,
  tray, Dock, and hotkey by hand, deep links and a second launch, the bundle (`make bundles`, bundle
  id, display name, file types), `update-install`, screenshots, and the Packaging, Screenshots, and
  Records parts. The phase 1 and phase 2 feature items stay unticked until a hands-on pass; the
  ledger column says which are `done` (covered by tests or scenarios) and which are `wip`.
- The scenario run was one pass for the schema, not a measurement: numbers (first frame 200 to 280
  ms, 60 Hz, `chart-stream` peak RSS 817 MB) are not comparable with the dated results.

## DX notes

Friction log from the research pass (no build was done, so there are no compiler errors yet). Times
are rough.

- **2026-12-07 resolving the pin.** `https://crates.io/api/v1/crates/gpui-fast-platform/0.1.21`
  returned 404 at 09:23 UTC while `gpui-fast 0.1.21` was already live; the release workflow
  published the crates over about 50 minutes (`gpui-fast` 08:42, `-macos` 09:22, `-linux`,
  `-windows`, `-web` 09:26, `-platform` 09:28). Recheck at 09:29 showed it. Cost: 10 minutes of
  verification; a person who depends on the day's release can hit a resolver error for an hour.
- **2026-12-07 reading the README snippet.** The README's dependency snippet still says
  `version = "0.1.0"` and omits `font-kit`; on macOS that builds a binary with a `NoopTextSystem`
  and "no text will be rendered" (`gpui_macos/src/platform.rs:222-233`). Found by reading, not by
  running. A build-then-blank-window surprise is likely for anyone following the README; an AI
  assistant following the README would write the wrong feature set.
- **2026-12-07 versions inside `vendor/`.** `crates/gpui/Cargo.toml` says `version = "0.2.2"`,
  `publish = false`, `repository = ".../sunli829/gpui-fast"`; the real versions come from the tag
  and `script/prepare-release.ts`. Reading the manifest suggests the wrong version. 5 minutes.
- **2026-12-07 finding examples.** Examples are in the git tag and `gpui_perf`, not in the
  published crate (`include` list, `script/prepare-release.ts:93`), and import the crate as
  `extern crate gpui_fast as gpui;` (`native_webview.rs:11`), which differs from the published
  library name (`gpui`). Copying an example into an app needs those lines removed. 5 minutes.
- **2026-12-07 deciding whether a feature exists.** Several APIs are marked by upstream wording
  only ("Only macOS shows native views so far"); `composition` and `NativeView` docs are long and
  precise, which helped; but the API surface for composition (`WindowComposition`,
  `WindowCompositionSurface`) has no standalone guide beyond README and the example. 20 minutes to
  assemble the web-view picture.
- **2026-12-07 `gh` and crates.io data.** `gh api contributors` returns 132 logins because upstream
  authors are merged in; the number is not a measure of the Longbridge team. Used commit authors of
  the last 30 days instead.
- **AI-assistant fit (reading only).** This note's tables rely on the 0.2.2 source and the tag side
  by side. Because gpui-fast follows Zed `main` and gpui 0.2.2 is 14 months older, an assistant
  trained on `main` will write APIs that match gpui-fast better than 0.2.2 (the opposite of the
  `gpui` log), but `gpui-fast`-only parts (composition, `set_native_titlebar_visibility`) are too
  new for training data. (The build session below confirmed it for the renames: the compiler's
  suggestions were enough for every one except `open_window`.)

### Build session (2026-12-07, phase 4)

Times are rough wall-clock for the work, including waiting for builds. Total about 4 hours from
the first `cargo check` to a committed app with tests, scenarios, accessibility labels, and the
hot-reload trial.

- **First `cargo check`: a framework crate does not compile (KI-150).** After the two dependency
  lines from the README (plus `font-kit`), `cargo check --release` failed in 25 s inside the
  published crate, before any of our code:

  ```text
  error[E0308]: arguments to this function are incorrect
     --> gpui-fast-apple-0.1.21/src/text_system.rs:309:9
  note: expected `&mut HashMap<Font, FontId>`, found `&mut HashMap<Font, FontId, _>`
  ```

  The Longbridge-only `fast/font_fallbacks.rs` takes the std `HashMap`; the file that calls it uses
  `FxHashMap`. The same code is on `main`, so there was nothing newer to try. Fixed by copying the
  1.7 MB crate into `apps/gpui-fast-bench/patches/` and making one function generic, used through
  `[patch.crates-io]`. About 40 minutes: 10 to find the cause (the vendored tag has the same code,
  so it is not a registry-copy problem), 10 to confirm it is the only break (`cargo check --config
  'patch.crates-io...'` pointed at a copy under `results/tmp`), 20 for the committed patch folder.
  A person following the README on macOS today cannot build; the README's `font-kit` omission
  (above) and this are two reasons the first hour fails.

- **Wiring broke in places the skill's table does not list.** `scripts/check-schema.sh` has an
  `enum:rune,cpui,gpui` for the `key` field and rejected `"key":"gpui-fast"`; `parity-check.py` and
  `summarize-results.py` have default key lists too. Found only when the first scenario line was
  checked. 15 minutes and a second chore commit. Hyphenated keys otherwise worked everywhere
  (`validate_key`, results file names, Makefile loops).

- **122 compile errors at the first full pass**, about 70 of them from five causes (the table under
  "API changes applied"). The structural one is `App::open_window`: it returns a `Task`, there is
  no synchronous variant outside the test platform, and the main window handle is stored in a
  global that the rest of startup, the tray, the hotkey, and the Dock handler read. Reworked into
  continuations (`open_window_then`, `open_main_window(.., done)`, `ensure_main(cx, done)`) and
  `launch` split in two. About 90 minutes with the compiler's help; the error text was accurate
  ("expected `Task<Result<WindowHandle<_>, Error>>`, found `Result<_, _>`") but never said "this API
  became asynchronous", which was found in `app.rs:1769-1776` (doc: "Dropping a pending task cancels
  the request").

- **Two behaviors that compile but change meaning.** `AsyncApp::update` and entity updates on async
  contexts return the value directly: a `?` on them is a type error, but a loop that used
  `.is_err()` to stop when the app was gone just stopped compiling, so the "app released" case is
  now a panic instead of a loop exit. And a `window.focus(&entity.read(cx).focus_handle_ref())`
  needs a clone before the call, because `focus` now takes `&mut App` while the argument borrows it.

- **A manual `impl IntoElement for X` is now an error** (`E0119`, "conflicting implementations ...
  upstream crates may add a new impl"): the 0.2.2 idiom (`type Element = Self`) that every custom
  element used is covered by a blanket impl. Deleting the impl is the fix; the error does not say
  so.

- **Tests: one build break per pattern, one fixed by the framework.** The 0.2.2 test platform
  could not answer `prompt_for_paths`, so one test was `#[ignore]`d with that reason; here it runs
  (`simulate_path_prompt_response`), about 10 minutes to write. The only red test after the port was
  the terminal one, because the test display is larger (139 rows of history, expected 150):
  an environment assumption in our test, not a framework bug.

- **Built-ins that replaced our code were quick and small.** Native menu checkmarks removed about 60
  lines (the text-prefix labels and their test) and `set_activation_policy` and `start_window_move`
  replaced two `objc2` blocks; 30 minutes in total. Accessibility roles and labels took 45 minutes,
  and the first attempt at a test needed `debug_a11y_tree_json`, which is documented only in a doc
  comment on `Window`.

- **Hot reload worked on the first try, and at 82 s for the first build and 5 to 7 s per edit.**
  Replacing our `subsecond::call` code with the crate's `hot-reload` feature deleted about 30 lines
  and two optional dependencies. The only surprise was `dx serve` needing `--hot-patch` (the
  old gpui log used `--hotpatch`; both spellings are in the wild). 15 minutes.

- **`KeyBinding::new(&'static str, ..)`** made the user-supplied keymap path (`--keymap`) fail with
  "borrowed data escapes outside of closure" at a macro call site; the message points at the macro
  expansion, not at the signature. Found `KeyBinding::load` by reading `keymap/binding.rs`. 10
  minutes.

- **Shared files and `sed`.** My identity rename (`gpui-bench` to `gpui-fast-bench`) also rewrote
  `src/app_log.rs`, a file that must stay a byte-for-byte copy; `make check-shared` caught it. The
  copy convention is easy to break with a global replace.

- **2026-12-07 bump to 0.1.22 (KI-150 fixed upstream).** The release notes were not read; the two
  published sources were diffed instead (see "Bump to 0.1.22"). Changed `=0.1.21` to `=0.1.22` on
  the two crates and in the dev-dependency, deleted the `[patch.crates-io]` block and the patch
  folder, `cargo build --release`: 1 min 35 s, no error, no API change. One test failed on purpose:
  `about_framework_version_matches_cargo_toml` ("update about::FRAMEWORK_VERSION to the pinned
  gpui-fast version"), a guard of ours. About 20 minutes including the full test and lint pass;
  the part that cost time in the first place (40 minutes, KI-150) did not come back. Pinning
  every crate with `=` made the bump a one-line change per crate; the siblings moved through the
  caret requirements.

- **Window menu listing, 2026-12-07 (parity check).** `addWindowsItem` for every visible
  window put an extra item "Item-0" into the Window menu: the tray icon's `NSStatusBarWindow`
  is a visible `NSApp.windows` entry with that title. Found by printing the title and class of
  each window; guard added with `canBecomeMainWindow`. 25 minutes, most of it two release builds.

- **What had to be written by hand** (nothing in the framework): the continuation helper for
  windows and the test helper `open_window_in`, about 90 lines of new code (until 0.1.22, also a
  hasher-generic `forget_cascades` patch).

- **Retained Mode and our code:** nothing needed a `cx.notify()` that was not already there (see
  "Retained Mode audit"); the existing code notifies after every mutation because 0.2.2's cached
  views already needed it. The cost of the contract is the audit, not code.

## Next steps

1. Decide the two open questions below.
2. Packaging is done (2026-12-30, 0.1.25): `make bundles`, `make update-e2e` (tampered update
   rejected), and, from the bundle with `open -a`, `battle-gpui-fast://route/files` cold,
   `battle-gpui-fast://row/12`, `data.csv`, and `doc.md` warm; `open -n` left one process. A link
   clicked in a browser was not tried. Screenshots are done. Still to do: the hands-on checks of
   `docs/VERIFY.md` and a comparison of every state with and without `GPUI_VIEW_RETENTION=0` to
   catch stale frames. The Keychain round trip passes (the ignored test, run by hand on
   2026-12-31).
3. The headline run (phase 6): retention and scroll layers on, as shipped; add a labeled
   `GPUI_VIEW_RETENTION=0` run. Check first whether the `scroll` scenario engages scroll layers
   (`scroll_to_item` once per frame may not count as a scroll).
4. KI-150 (the `font-kit` build break) is fixed in 0.1.22; nothing to report upstream.
5. Time-boxed trials not done: window composition with `wry` (the `webview` scenario runs with the
   same above-the-content overlay as gpui, KI-113), the blur fix (KI-142; screenshots),
   notifications from a bundle through `show_system_notification`, and VoiceOver on the labeled
   controls (KI-151).

Open questions for the person who owns the plan:

1. Separate drift from retention? Add a second variant `gpui-pre =0.3.16` (plain upstream at the
   same zed commit `344bcda`, crates.io, also `gpui-pre-platform`) so "gpui-fast vs upstream
   today" is one comparison and "gpui 0.2.2 vs upstream today" is another. Cost: one more app.
2. Which gpui-fast run is the headline: retention and scroll layers on (as shipped), with the
   `GPUI_VIEW_RETENTION=0` run as a labeled extra? Recommended: yes, both recorded.
3. Closed: the patched `gpui-fast-apple` is gone since the pin moved to 0.1.22 (KI-150 fixed).
