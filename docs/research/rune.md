# Rune (`rune`)

Research notes for the benchmark. Paths are relative to the repo root; `vendor/rune/...` is a
shallow clone of <https://github.com/anomalyco/rune> (default branch `dev`). The first sections are
from source and docs only. The sections from "Bench app implementation" on come from building and
running `apps/rune-bench`; "unverified" marks claims without evidence.

## Bump to git `7db41ec` (2026-12-30)

The bench app pins `rune`, `rune-kit` and `rune-notify` at
`7db41ec006a6ab219e24e1d1e7263f150f0b42ee`. `rune-kit` is built with
`default-features = false` and the features `syntax`, `markdown`, `table`, `code-editor`,
`shell-layout`. `TrayItem::Submenu` exists, so the tray Options submenu is built (KI-148
fixed). The `[patch.crates-io]` block of the earlier pin is gone.

The sections below still describe the 2026-12-04 pin `7b09698` unless a later section says
otherwise.

## Summary

- Rune is a real Rust desktop GUI framework (not a game engine, not the Rune scripting language):
  "A native GPU-rendered Rust UI framework for macOS, Windows, Linux, iOS and the web, with its own
  renderer, text, layout and springs" (`vendor/rune/README.md:3`). It sits on `winit` (patched),
  `wgpu` (plus a native Metal backend on macOS), Taffy layout and Parley text
  (`vendor/rune/Cargo.toml:117-205`, `vendor/rune/crates/rune/README.md:140-152`).
- Library use: git dependency only, pinned to a `dev` rev, plus a mandatory `[patch.crates-io]`
  block of 9 crates in the app's own `Cargo.toml` (`vendor/rune/README.md:41-57`,
  `vendor/rune/crates/rune/README.md:15-38`). It is NOT on crates.io. The crate named `rune` on
  crates.io is an unrelated scripting language. `rune-ui` returns "does not exist" on the crates.io
  API (checked 2026-12-04). The README says maintainers can publish `0.0.0-dev.N` snapshots as
  `rune-ui`, but none exist yet (`vendor/rune/README.md:68-74`).
- Multi-window: yes (`SharedWindowSpec`, `Tx::open_shared_window`). Parent/child, modal and
  "closes with parent" are only implemented on Linux (`transient_for`, `modal`). On macOS and
  Windows the options are ignored (`TransientOutcome::Unsupported`). Partial.
- Tray: yes, built in (`rune::Tray`, `TraySpec`, `TrayItem`, `TrayEvent`). Native on macOS,
  Windows, Linux (StatusNotifierItem over D-Bus). No external crate. Dynamic icon, menu, tooltip
  and title updates are supported.
- Packaging: no official bundler, no `.dmg`/`.msi`/`.deb`/`.AppImage` tooling, no auto-update.
  There is a development-only macOS installer script (`scripts/mac-app`) that makes an ad-hoc
  signed `.app`, which the docs say "cannot be notarized". Plan on hand-rolling the `.app`/`.dmg`.
- Background work: built in (`rune::task::spawn`, `rune::Latest<T>`, `AppHandle::update`). A plain
  thread plus `AppHandle::update` also works, but there is no async runtime in the core.
- 10,000-row list: first-class (`El::virtual_rows`).
- First frame: `App::on_ready` (documented first-frame hook), `App::on_frame_presented`
  (real present timestamp on macOS Metal), `rune::process_age()` for time since process start, and
  `rune::marks` for per-step timings.
- Maturity: very young (repo created 2026-10-22), extremely active, MIT, no releases or tags,
  explicitly "pre-release".

## Version/commit

- Repo: <https://github.com/anomalyco/rune>, default branch `dev`, MIT (`gh repo view`:
  license `mit`; `vendor/rune/Cargo.toml:209`, `vendor/rune/README.md:111`).
- Cloned HEAD (use this to pin): `7b09698beec3f15107d7970187dd22cbfc801b01`,
  committed 2026-12-04 00:02:37 -0800, "feat(tooling): record deterministic headless clips (#3505)"
  (`git -C vendor/rune rev-parse HEAD`).
- Crate version in the tree is `0.0.1` (`vendor/rune/crates/rune/Cargo.toml:3`). Workspace edition
  2024 (`vendor/rune/Cargo.toml:208`). There are no releases and no tags
  (`gh release list` empty, tags API empty). `vendor/rune/CHANGELOG.md:3` says "Rune has no
  releases yet; consumers pin `dev` revs".
- The repo pins `channel = "1.99.1"` in `vendor/rune/rust-toolchain.toml:2`. This applies to the
  Rune repo only. The code uses let-chains (`if let ... && let ...`, for example
  `vendor/rune/examples/background/src/main.rs:296`), so the minimum rustc is at least 1.88
  (let-chains stabilisation; unverified for the exact MSRV). No `rust-version` is declared
  (grep of `Cargo.toml` and `crates/rune/Cargo.toml`).
- Pin for `apps/rune-bench/Cargo.toml`:

```toml
[dependencies]
rune = { git = "https://github.com/anomalyco/rune", rev = "7b09698beec3f15107d7970187dd22cbfc801b01" }

[patch.crates-io]
winit = { git = "https://github.com/anomalyco/rune", rev = "7b09698beec3f15107d7970187dd22cbfc801b01" }
sctk-adwaita = { git = "https://github.com/anomalyco/rune", rev = "7b09698beec3f15107d7970187dd22cbfc801b01" }
parley_engine = { git = "https://github.com/anomalyco/rune", rev = "7b09698beec3f15107d7970187dd22cbfc801b01" }
wgpu-hal = { git = "https://github.com/anomalyco/rune", rev = "7b09698beec3f15107d7970187dd22cbfc801b01" }
naga = { git = "https://github.com/anomalyco/rune", rev = "7b09698beec3f15107d7970187dd22cbfc801b01" }
accesskit_windows = { git = "https://github.com/anomalyco/rune", rev = "7b09698beec3f15107d7970187dd22cbfc801b01" }
accesskit_macos = { git = "https://github.com/anomalyco/rune", rev = "7b09698beec3f15107d7970187dd22cbfc801b01" }
accesskit_atspi_common = { git = "https://github.com/anomalyco/rune", rev = "7b09698beec3f15107d7970187dd22cbfc801b01" }
accesskit_unix = { git = "https://github.com/anomalyco/rune", rev = "7b09698beec3f15107d7970187dd22cbfc801b01" }
```

The nine names match the `[patch.crates-io]` entries in
`vendor/rune/Cargo.toml:120,128,140,151,158,171,180,186,205`. `vendor/rune/vendor/` also holds a
`tiny-skia-path` patch, but it is not in the root `[patch.crates-io]` list and not in the README
list. Re-read the root `Cargo.toml` at the pinned rev before building; the README says the list
changes between revs (`vendor/rune/README.md:44-47`, `vendor/rune/crates/rune/README.md:62-74`).
Every Rune line must use the same URL and the same rev or Cargo builds two copies / ignores the
patches (`vendor/rune/crates/rune/README.md:44-49`). `rune-cli` offers `rune check` to verify the
pins (`vendor/rune/crates/rune-cli/README.md`).

- Default features of `rune` (`vendor/rune/crates/rune/Cargo.toml:9`) include `accessibility`,
  `dbus`, `embedded-fonts` (about 1.25 MB of Inter, line 13-15 comments), `hunspell`,
  `metal-backend`, `ogg-audio`, `png`, `svg`, `web-video`, `x11`, plus the sub-crate defaults.
  Binary-size experiments can turn some off (`default-features = false`), at the cost of
  needing to supply fonts (`AppSpec::fonts`).
- Activity: 9,449 stars, 441 forks, 41 open issues, created 2026-10-22 (`gh repo view`,
  `gh api repos/anomalyco/rune`). The commits API returned the maximum 100 results for "since
  2026-11-27" (about one week), so the rate is 100+ commits per week. Latest commit is hours
  old. 14 contributors (`gh api .../contributors`). The README says "We don't take pull requests"
  (`vendor/rune/README.md:105-108`).

## Multi-window

Verdict: **partial**. Multiple native windows and shared state work. Parent/child, modal and
always-on-top-of-parent are not implemented on macOS and Windows.

Evidence:

- Two models (`vendor/rune/crates/rune/README.md:206-212`):
  - `App::window`, `rune::open_window`, `rune::run_windows`: independent typed windows (each with
    its own state type).
  - `App::shared_window`, `Tx::open_shared_window`, `AppHandle::open_shared_window` with
    `SharedWindowSpec<S>`: secondary windows over the primary app's state `S` with automatic
    cross-window dirty/wake sync. This is the right fit for the bench ("passing state between
    windows").
- Declaration: `vendor/rune/crates/rune/src/window/spec/shared.rs:21` (`SharedWindowSpec<S>`),
  constructor `shared.rs:81` `SharedWindowSpec::new(key, title, size, view: fn(&S,&mut Cx<S>)->El)`.
  The view is a plain `fn` pointer, not a closure; everything the window needs lives in `S`.
- Opening from a button handler: `Tx::open_shared_window(spec)`
  (`vendor/rune/crates/rune/src/el/tx/window.rs:57`). From any thread:
  `AppHandle::open_shared_window` (`vendor/rune/crates/rune/src/app/handle.rs:220`). The window
  starts at the end of the turn. "Its key must differ from every currently open window's key"
  (`tx/window.rs:50-52`), so use keys `child-0..child-4` for up to 5 children. No example in
  `examples/` uses `SharedWindowSpec` (grep of `examples/` found only the docs). Only the
  rustdoc and `window/host/shared_tests.rs` demonstrate it.
- Closing a child drops only that window, not `S` or the primary (`shared.rs:16-19`). With
  `SharedWindowSpec::keep_running()` (`shared.rs:310`) it hides instead and `WindowHandle::open`
  re-shows it.
- Window handle: `WindowHandle::{show, hide, open, close, set_always_on_top}`
  (`vendor/rune/crates/rune/src/window/handle.rs:402,613,614,635,644`).
- Options (`vendor/rune/crates/rune/src/window/spec/options.rs:10-48`): `transparent`,
  `borderless`, `click_through`, `always_on_top`, `visible`, `position`, `physical_size`,
  `min_size`, `max_size`, `resizable`. Configure with `SharedWindowSpec::options(..)` or
  `.configured_options(..)` (`shared.rs:163`).
- Parent/child and modal: `WindowOptions::transient_for(parent)` and `.modal(true)`
  (`window/spec/transient.rs:197,204`), with `TransientParent::Window(WindowHandle)` for "another
  Rune window in the same process" (`transient.rs:44-49`). The docs say: "Applied on Linux/BSD
  desktop backends (Wayland and X11) ... Ignored on other platforms (reporting
  `TransientOutcome::Unsupported`)" (`transient.rs:12-16`; `TransientOutcome::Unsupported` at
  `transient.rs:116-120`). A grep of `crates/rune/src` and `vendor/winit` for `addChildWindow`,
  `setParentWindow`, `GWLP_HWNDPARENT`, `beginSheet` found nothing, so there is no macOS child
  window or Windows owner relationship in the Rune path (grep evidence; winit's own
  `with_parent_window` is not used by Rune: unverified).
- "Closes with parent": `AppSpec`/`App::on_quit` docs describe the app ending when "the last main
  window" closes (`vendor/rune/crates/rune/src/app/hooks.rs`, `on_quit` doc, near line 217). Source
  confirms only that quitting drops *pending* shared-window requests
  (`window/host/any_host.rs:403`, `app/requests.rs:562`). Whether already-open shared windows
  close when the primary closes is **unverified**. Safest bench behaviour: in
  `App::on_close` for the main window, call `WindowHandle::close()` on each stored child handle.
- `Tx::open_shared_window` returns a `WindowHandle`, so the main state can store handles to
  close or hide children and to implement the tray "Open child" item via
  `AppHandle::open_shared_window`.
- Default minimum window size is 420x400 (`options.rs:6`, `tooling.rs:20`). A 400x300 child
  would be clamped. Set `SharedWindowSpec::min_size((0.0, 0.0))` or `(300.0, 200.0)`
  (`shared.rs:148`; `Some((0,0))` "removes the floor" per `options.rs:41`).
- Per-window frame hooks exist for shared windows (`on_ready`, `on_frame_drawn`,
  `on_frame_presented`; `shared.rs:63-69`), usable for "open time" of child windows.

## System tray

Verdict: **yes, built in**, no external crate.

- API (`vendor/rune/crates/rune/src/tray.rs`; re-exported in `lib.rs:640-645`):
  - `Tray::new(TraySpec, on_event: Fn(TrayEvent)+Send+Sync) -> Result<Tray, TrayError>` (line 171).
  - `TraySpec::new(id, title, TrayIcon).tooltip(..).menu(Vec<TrayItem>)` (lines 130-136).
  - `TrayItem::action(id,label)`, `TrayItem::check(id,label,checked)`, `TrayItem::Separator`,
    `.enabled(bool)` (lines 55-98).
  - `TrayEvent::Activate { token }` (primary click) and `TrayEvent::Menu(id)` (line 108-116).
  - Dynamic updates: `Tray::set_menu`, `set_tooltip`, `set_icon` (RGBA, `TrayIcon::rgba(w,h,vec)`,
    `.template(true)` for macOS template images), `set_title`, `set_icon_name` (Linux),
    `set_highlighted` (macOS), `rect()` (lines 178-296; `tray/icon.rs:114,288`).
- Backends: macOS `NSStatusItem` (`tray/macos.rs`), Windows notification icon (`tray/win32.rs`),
  Linux StatusNotifierItem + `com.canonical.dbusmenu` (`tray/sni.rs`; needs the `dbus` feature,
  default). `Tray::new` returns `TrayError::Unsupported` elsewhere (`tray.rs:~155`).
- Worked example: `examples/background` with `--tray`
  (`vendor/rune/examples/background/src/main.rs:281-335`), covering menu with check items,
  live icon swap, title, tooltip, `Activate` -> `AppHandle::open()`, "Quit" -> `AppHandle::quit()`.
  README says tray icons "belong in `App::on_ready`"
  (`vendor/rune/crates/rune/README.md:261-263`); the example creates it in `main` before `run`.
- Callback runs on the tray's thread, or the main thread on macOS ("keep it short and hand work to
  the app", `tray.rs:149`). So the callback should call `AppHandle` methods
  (`open`, `show`, `hide`, `quit`, `update`, `open_shared_window`; `app/handle.rs:34-90,147,220`),
  not touch state directly.
- Show/hide main window from tray: `AppHandle::show()/hide()/open()/focus()`
  (`app/handle.rs:34-48`). Keep the process alive when the last window hides or closes with
  `App::keep_running()` (`app/run.rs:30`).
- Inaccuracy in docs: the top-level README claims `App::tray` ("system status/tray items
  (`App::tray`...)", `vendor/rune/crates/rune/README.md:214`). No `App::tray` method exists
  in `crates/rune/src/app/` (grep). Use the standalone `rune::Tray`.

## Packaging & distribution

Verdict: **no** for official bundling and distribution. Partial for building blocks.

- No `cargo-bundle`/`cargo-packager`/Tauri-style CLI. `rune-cli`
  (`cargo install --git ... rune-cli`) offers `rune new`, `rune dev`, `rune check`, `rune doctor`
  only (`vendor/rune/crates/rune-cli/README.md`).
- macOS: `scripts/mac-app` stages and installs a development `.app` into `~/Applications`,
  writing `Info.plist`, optional `.icns`, and `codesign` with an ad-hoc identity or `MAC_APP_SIGN`
  (`vendor/rune/scripts/mac-app.md:1-45`). The doc states: "This is a development install and cannot
  be notarized. A distributable, notarizable release bundle needs real version keys ... signing with
  a `Developer ID Application` identity ... `xcrun notarytool` ... `xcrun stapler`"
  (`scripts/mac-app.md:44-54`). Rune provides none of that. It hardcodes version `0.0.1` and
  `LSMinimumSystemVersion` 13.0 (`mac-app.md:30-40`). `scripts/mac_app_bundle.py` is the helper.
  It is a Python script, and the bench rules require bash plus POSIX tools. For the bench, write
  a small bash script that builds `Rune Bench.app` by hand (copy binary into `Contents/MacOS`,
  write `Info.plist`, optional `iconutil` icon) then `hdiutil create` for `.dmg`.
- Windows: no `.msi`/`.exe` installer tooling. The only mention is advice about launching from a
  `*-setup.exe` produced elsewhere (`vendor/rune/crates/rune/README.md:268-271`).
  `WindowsWindowOptions` exists for window chrome, not for installers.
- Linux: no `.deb`/AppImage/Flatpak tooling. Rune only handles being run from an AppImage in
  `login_item` (`vendor/rune/changelog/unreleased/2026-12-03-linux-login-item-appimage.md`).
- Auto-update: none found (grep for `auto-update`/`autoupdate` found no updater; `mac-app` does an
  in-place bundle swap for developer relaunch, mentioned as usable "for remote updaters" in
  `mac-app.md:14-17`, which is not an update framework).
- Icons and metadata: window title via `AppSpec::new(title, ..)`; tray icon via RGBA; macOS dock
  visibility `AppHandle::set_dock_icon` (`app/handle.rs:100`); `.icns` via `scripts/mac-app --icon`.
  A programmatic window/app icon API was not found (grep of `app/*.rs` and `window/spec/*.rs` for
  `pub fn .*icon`): unverified.
- Related OS integration that exists: `rune::login_item` (launch at login), `rune::credentials`,
  `rune-notify` notifications, `App::single_instance`, deep links (`on_open_url`)
  (`vendor/rune/crates/rune/README.md:206-219`).
- Headless tooling (`--snap`, `--tree`, `--script`) is on in debug builds and opt-in in release
  with the `tooling` feature, which adds ~3.5 MB to a minimal exe
  (`vendor/rune/crates/rune/Cargo.toml:18-30`, comment "examples/hello: 3,480,576 B less").
  **Do not enable `tooling` in the bench binary** for the size metric. Without it Rune parses no
  process flags (everything goes to `extra_args`), which is what the bench's own `--db=`,
  `--scenario=` and `--exit-after-first-frame` flags need. In debug builds Rune does parse flags
  (unknown ones become `extra_args`, `tooling/args.rs:170-181`; malformed Rune flags error).

## Platform support

- Stated: macOS, Windows, Linux, iOS, web (`README.md:3`); Android examples exist
  (`examples/android-hello`, `ANDROID.md`).
- macOS: native Metal backend by default (`metal-backend` feature, README "Launching fast"),
  wgpu fallback via `RUNE_GPU_BACKEND=wgpu` (`examples/README.md`, `settings` row). Primary
  platform for presentation timestamps (`on_frame_presented` doc, `app/observability.rs:36-44`).
  Minimum macOS in the dev installer is 13.0 (`scripts/mac-app.md`).
- Windows: DX12 via wgpu with DXGI/DirectComposition, MSVC toolchain, `rust-lld` configured in
  `vendor/rune/.cargo/config.toml:1-8`. GNU toolchain needs MinGW binutils (`README.md:76-86`).
- Linux: Wayland and X11 (`x11` default feature; Wayland-only builds via
  `default-features = false`, `README.md` and `crates/rune/README.md:85-88`). Build deps:
  `libxkbcommon-dev`, `libwayland-dev` (`crates/rune/README.md:76-83`). Vulkan; falls back to
  CPU painter if no driver (`crates/rune/README.md:85-87`).
- Evidence for Windows/Linux is source and docs only (the test machine is macOS arm64).

## Maturity

- License MIT (`vendor/rune/Cargo.toml:209`); bundled third-party assets listed in
  `THIRD_PARTY_NOTICES.md` (`README.md:111`).
- No releases, no tags, no crates.io publication (see Version). README: "Rune is pre-release. Pin a
  rev of `dev`; `dev` is never rewritten" (`README.md:59-60`). Any rev can carry API changes.
  `CHANGELOG.md` lists behaviour-affecting changes per rev, but no semver.
- Activity: 100+ commits in the last week, 14 contributors, repo created 2026-10-22, 9.4k stars.
  The history is short, so API stability is low. External PRs are not accepted
  (`README.md:105-108`).
- Docs: long crate README (`crates/rune/README.md`, 367 lines), `ARCHITECTURE.md`, an examples
  index with 40 examples (`examples/README.md`), a hosted component gallery
  (<https://anoma.ly/rune/components/> per `README.md`: unverified, not fetched). The documentation
  is dense and written partly for coding agents ("Use it with your agent", `README.md:49-54`).
- Vendored patches of winit, wgpu-hal, naga, parley and accesskit (`vendor/*.patch`) mean the
  build is tied to Rune's patched forks, not the crates.io releases.
- Dependency count and build time: unverified (not built; the repo's patch set means a large tree
  with wgpu, winit, parley, ICU4X, accesskit, objc2).

## Notes for the bench app

### Cargo setup

- Pin rev `7b09698beec3f15107d7970187dd22cbfc801b01` and add all 9 `[patch.crates-io]` lines (see
  Version/commit). Keep `rune` default features at first. Do not add `tooling`.
- Add `rusqlite = { version = "=<pinned>", features = ["bundled"] }` per AGENTS.md.
- Copy the shared release profile from AGENTS.md. Note: the `vendor/rune` workspace has its own
  profiles, which do not apply to the app crate.
- `rustup` caveat: running `rustc`/`cargo` inside `vendor/rune` triggers `rust-toolchain.toml` and
  auto-installs 1.99.1 (this happened during this research, see the final notes). Run the bench
  app from `apps/rune-bench` with the shared `rust-toolchain.toml` of the benchmark repo.

### App skeleton (state, view, run)

- State is a plain struct `S`; `view` is a `fn(&S, &mut Cx<S>) -> El` pointer
  (`vendor/rune/examples/hello/src/main.rs`). Builder: `col()`, `row()`, `el()`, `text()`,
  `.on_press(|s: &mut S| ..)`, `.key("..")`, `.scroll(ScrollSpec{..})`, `.grow(1.0)`.
- Entry: `rune::App::new(AppSpec::new("Title", (1024.0, 768.0), init, view))` then builder methods
  then `.run()` (`app/run.rs:49`). `AppSpec` fields `setup`, `poll`, `min_size`
  (`crates/rune/src/tooling.rs:17-51`). `App::handle()` returns an `AppHandle<S>` before `run`
  (used in `examples/launch-floor/src/main.rs:~245`, `examples/background/src/main.rs:286`).
- Use plain `el().key("btn").on_press(..)` for buttons to avoid pulling `rune-kit`
  (themed components crate, `crates/rune-kit`). `rune-kit` is optional.
- Search box: `text_input(&s.query, TextStyle::new(14.0, 400.0)).on_edit(|s: &mut S| &mut s.query)
  .on_input_change(|s: &mut S, tx| ..)` (`el/input.rs:297,521`; `el/text/selection.rs:395`;
  example in `rune-core/src/latest.rs:81-91`). `TextEdit` is exported from `rune`.
- CLI flags: read with `rune::extra_args()` (`tooling.rs:194`). It returns every argument Rune did
  not recognise. Rune's own flags are only parsed in debug builds or with `tooling`. In debug
  builds a malformed Rune flag errors, so use release builds for all measurements anyway.

### 10,000-row virtual list

- `El::virtual_rows(count, estimated_row_height, key: Fn(&S,usize)->Cow<str>, build: Fn(&S,usize)->El)`
  (`crates/rune/src/el/virtual_rows.rs:99-110`). Requirements: the element must also have
  `.growth(GrowthSpec::default())`, sit inside a `.scroll(ScrollSpec { stick_bottom: false })`
  viewport, and hold no other children (`virtual_rows.rs:63-65`). Doc example at
  `virtual_rows.rs:87-97`:

```rust
col().scroll(ScrollSpec { stick_bottom: false }).grow(1.0).child(
    col().key("rows").growth(GrowthSpec::default()).virtual_rows(
        s.rows.len(), 28.0,
        |s: &State, i| s.rows[i].key.as_str().into(),   // stable key per row
        |s: &State, i| row().h(28.0).child(text(s.rows[i].label.clone())),
    ),
)
```

- Only the viewport plus up to two viewports of overscan are built (`virtual_rows.rs:48-52`).
  For a list that changes with `count` (load, filter), use `.virtual_rows_version(v)` and
  `.virtual_rows_append_only()` when rows only append (`virtual_rows.rs:223-228`). Bump the
  version on every new result set, otherwise unchanged-`count` replacements may reuse stale rows
  (semantics of `virtual_rows_version` not fully read: verify when implementing).
- Bound parents: in a flex column put `.h_full()` and `.min_h(0.0)` on every ancestor above the
  scroll viewport, or the scroll area collapses to 0 pt (`crates/rune/README.md:122-125`).
- Row handlers must use the row key/id, never the index `i` (`virtual_rows.rs:74-77`).
- Scroll automation for the `scroll` scenario: `Tx::scroll_key_to`, `Tx::scroll_center`,
  `Tx::scroll_into_view` (named in `virtual_rows.rs:59-63`; exact signatures not read), or
  `El::on_scroll_offset` / `ScrollPos` (`examples/frosted-bar`). Per-frame driving is possible
  from `AppSpec::poll` (called every frame with seconds since start; `tooling.rs:37-46`),
  returning `true` when state changed.

### Background work and pushing results to UI (SQLite)

Pattern to record: **framework worker pool + wake/queue into UI thread; no async runtime**.

1. One-off or streaming work: `rune::task::spawn(name, work)` runs `work` on a shared task thread
   (`vendor/rune/crates/rune-core/src/task.rs:152`). Long-lived service over a channel:
   `rune::task::serve(name, rx, each)` (`task.rs:185`).
2. Push results: `AppHandle::update(|s: &mut S, tx| ..)` is callable from any thread; the closure
   runs on the UI thread in call order and the next frame commits it
   (`app/handle.rs:147`). `update_if(..) -> bool` skips the redraw when nothing changed
   (`handle.rs:159`). For the 100,000-row load, send chunks (for example 5,000 rows per
   `update`) to get "first rows visible" early. Do not push one 100,000-row `Vec` per frame, and
   do not clone it into the view; keep rows in `S` and let `virtual_rows` index them.
3. Latest-wins search: `rune::Latest<Vec<Row>>` with `.debounce(Duration)`,
   `.request(query, |q| db_query(q))`, `.take()` from `poll`
   (`rune-core/src/latest.rs:105,292,302,310,412`; usage example `latest.rs:66-119`). It runs on
   a pool of at most 4 threads shared by every `Latest` in the process (`latest.rs:12-20`).
   Wire up in `AppSpec::setup: Some(|s, waker| s.results.set_waker(waker))` and `poll`.
   For the type-to-filter metric set the debounce to zero (or very small) so "keystroke to list
   update" is not inflated by the default debounce; note the choice in results.
4. SQLite connection: `rusqlite::Connection` is `Send` but not `Sync`. Open a separate connection
   inside each worker closure (path from `--db=`), or own one on a `task::serve` thread fed by an
   `mpsc` channel (cleanest for load/search/insert ordering).
5. Tell Rune the frame loop does not need to spin: `poll` must return `true` only when visible
   state changed (`crates/rune/README.md:264-267`). Use `tx.instant()` for state that lands as
   data, so it is not animated (`README.md:138-140,262`).
6. SQLite responsiveness metric: use `App::on_frame_presented`/`on_frame_encoded` to collect frame
   times (see below) while the worker runs; the render loop is single threaded and the DB work is
   off-thread, so any stall will come from state commits of large `Vec`s.

### First frame detection (`FIRST_FRAME_MS`)

- Documented first-frame hook: `App::on_ready(|&WindowHandle| ..)`, "First-frame readiness, once
  per native creation" (`app/hooks.rs:456`). README: tray, network, secondary windows belong in
  `on_ready` which "runs after frame 1" (`crates/rune/README.md:261-263`).
- Time since process start (includes dyld/loader): `rune::process_age()`
  (`crates/rune/src/tooling/perf_warn/launch.rs:114`; macOS via `proc_pidinfo`). Recipe, as in
  `examples/launch-floor/src/main.rs:211-214,245`:

```rust
fn main() {
    let age = rune::process_age().unwrap_or_default();
    let t0 = rune::time::now();
    let app = rune::App::new(spec);
    let handle = app.handle();
    app.on_ready(move |_| {
        let ms = (age + t0.elapsed()).as_secs_f64() * 1000.0;
        println!("FIRST_FRAME_MS={ms:.1}");
        if exit_after_first_frame { handle.quit(); }
    }).run();
}
```

  Print from `on_ready` and flush stdout. Quit via `AppHandle::quit()` (`handle.rs:90`) or
  `Tx::quit()`. Note that launch-floor delays its own report by 300 ms after `on_ready`
  (`examples/launch-floor/src/main.rs:~249-255`, `LAUNCH_FLOOR_SETTLE_MS`) to let a GPU hand-over
  settle. For the benchmark, report immediately in `on_ready`.

- Caveats: `on_ready` for a window that is not on screen (covered, occluded, hidden, other Space)
  runs "at its first frame skipped for that, or a second after it opens with no frame at all"
  (`hooks.rs:451-455`). `mac-app.md` also warns that an occluded first frame can prevent
  readiness (`scripts/mac-app.md:6-8`). Launch the bench in the foreground.
- Stricter "pixels on screen" signal: `App::on_frame_presented` gives the real present timestamp
  on macOS Metal (`MTLDrawable::addPresentedHandler`, `app/observability.rs:36-44`); the first
  `FramePresented` has `presented_at()` as `rune::time::Instant`. `rune::marks::marks()` records
  `frame.first.begin/done/gpu_done`, `gpu.*`, `renderer.*`, `text.fonts`, `loop.*` marks
  (names from `grep marks::mark(` in `crates/`; `launch-floor` prints them). `marks` is exported
  as `rune::marks` (`lib.rs:481`).
- Rune's own `scripts/bench-startup.py` uses `--first-pixels` (headless, needs `tooling`). Not
  usable for the real-window measure; use the above for the real window.

### Frame time metrics

- `App::on_frame_encoded(|&FrameEncoded|)` runs after every frame with outcome
  `Drawn | Unchanged | Skipped`, a per-window `seq()`, `at()` and `presents_at()`
  (`app/observability.rs:20`; types in `crates/rune/src/frame/encoded.rs`).
  `App::on_frame_presented(|&FramePresented|)` follows in order (`observability.rs:54`) and
  reports `presented_at()`; on platforms with no scanout clock it is never called. Frame time
  p50/p95/p99 can be computed from consecutive `presented_at()` deltas on macOS, or from
  `at()` deltas elsewhere. Rune only draws on change, so idle windows produce no frames, and
  frame-time stats are only meaningful while the scroll is being driven.
- Per-frame CPU stage timing: `App::on_frame_stage` (`observability.rs:~83`) and the
  `frame-profile` feature (`crates/rune/Cargo.toml:~35`), headless benchmark instrumentation,
  `tooling` required: do not enable for size measurements.
- Dropped frames: compare `presented_at()` against `FrameEncoded::presents_at()` (target);
  example in the rustdoc at `crates/rune/src/frame/presented.rs:40-60`.

### Multi-window recipe

```rust
fn child_view(s: &State, _: &mut Cx<State>) -> El { /* reads s.shared_counter etc. */ }

// in the "Open child" handler:
.on_press(|s: &mut State| s.want_child = true)  // or use a Tx handler:
.on_press_tx(|s: &mut State, tx| {
    let n = s.children_open; if n >= 5 { return; }
    let w = SharedWindowSpec::new(format!("child-{n}"), "Child", (400.0, 300.0), child_view)
        .min_size((0.0, 0.0));
    s.child_handles.push(tx.open_shared_window(w));
    s.children_open += 1;
})
```

  (`on_press_tx` at `crates/rune/README.md:98-100`; `Tx::open_shared_window`
  `el/tx/window.rs:57`.) The recipe is untested sketch code; verify types when implementing.
  Track open/closed keys (for example in `SharedWindowSpec::on_close`) so a closed key can be
  reopened and the 5-window cap works. A "modal"/"always on top of parent" child cannot be done
  with `transient_for` on macOS. The only portable partial is `WindowOptions { always_on_top: true,
  .. }` (always on top of everything, not just the parent; `options.rs:20`). Record this as a gap
  per AGENTS.md rule 6; do not fake modality.

- Multi-window overhead metric: each Rune window has its own surface, retained tree and
  accessibility tree (`shared.rs:6-8`). Open-time can be captured with the child's
  `SharedWindowSpec::on_ready` (`shared.rs:63`).

### Tray recipe

- Create the `Tray` in `App::on_ready` (or before `run` as in `examples/background`), keep it alive
  in a `Mutex<Option<Tray>>`/`Arc` captured by the callback
  (`examples/background/src/main.rs:281-335`). Items: `TrayItem::action("show","Show")`, `"hide"`,
  `"child"`, `"quit"`. Callback maps ids to `AppHandle::show()`, `hide()`, `open_shared_window(..)`,
  `quit()`. Use `App::keep_running()` if hide must not end the process. If `Tray::new` returns
  `Err`, log and continue without a tray (`examples/background/src/main.rs:333`).
- The tray icon must be built from raw RGBA bytes (`TrayIcon::rgba`), so embed a small RGBA
  array or decode a PNG yourself (the `png` feature is on by default; decoding API not read:
  unverified).

### Known pitfalls

1. Not on crates.io. The `rune` name there is a different project. The pinned git rev plus the
   9 `[patch.crates-io]` lines is mandatory, and must be repeated in the app's own `Cargo.toml`.
2. Dependencies pull Rune's patched forks of winit, wgpu-hal, naga, parley, accesskit via git.
   First build needs network and a full git checkout of the Rune repo.
3. Debug builds auto-include Rune's headless CLI flags and parse process arguments. Always
   benchmark release without `tooling`/`frame-profile`/`keys-overlay` features.
4. `view`, `poll`, `setup` are `fn` pointers (not closures). Closures are accepted on
   element handlers (`on_press(|s: &mut S| ..)`) but must not capture borrowed data. Pass shared
   handles (`AppHandle`, `Arc<..>`) through `S`.
5. Default minimum window size 420x400 clamps the 400x300 child unless `min_size` is set.
6. Parent/child, modal, close-with-parent exist only on Linux (`transient_for`); macOS/Windows are
   `Unsupported`.
7. Rune draws only when state changes (`poll` must return `true` only on change). A looping
   `poll` that always returns `true` would distort idle CPU and memory. The benchmark idle metrics
   depend on this.
8. `on_ready` does not fire promptly for an occluded or hidden window (see above).
9. Rustup side effect: `vendor/rune/rust-toolchain.toml` pins 1.99.1; `rustc -V` inside
   `vendor/rune` installs that toolchain through rustup auto-install. Avoid running cargo/rustc
   with `vendor/rune` as the working directory.
10. `README` mentions `App::tray`, which does not exist in the source at this rev. Prefer
    `rune::Tray`.

## Bench app implementation

`apps/rune-bench` (binary `rune-bench`), built and run on macOS arm64 with the repo toolchain
(`rustc 1.100.1` stable). The pin from the research works unchanged: `rune` at
`7b09698beec3f15107d7970187dd22cbfc801b01` plus the nine `[patch.crates-io]` lines. The app builds
with the stable toolchain; Rune's own `rust-toolchain.toml` (1.99.1) was never used, and nothing
was run inside `vendor/rune`. Every other dependency is pinned `"=x.y.z"`: `rusqlite 0.43.0`
(`bundled`), `ureq 3.5.2`, `cargo-packager-updater 0.2.3`, `semver`, `serde`, `serde_json`, `libc`,
and on macOS `objc2 0.6.5` / `objc2-app-kit 0.3.2` (only to read `NSWindow.windowNumber`).

Layout: `main.rs` (CLI, hooks, tray, global hotkey), `app.rs` (state, actions, views, menus),
`bench.rs` (frame recorder, scenarios, screenshot states), `db.rs`, `http.rs`, `update.rs`,
`keymap.rs`, `tests.rs`. About 3,300 lines including 340 lines of tests.

### Metric definitions

- `FIRST_FRAME_MS`: milliseconds from the **process start time** to the
  **presentation timestamp of the first frame**. Start time is `rune::process_age()`
  (`proc_pidinfo`, so dyld and loader time count) taken at `main` entry, plus a monotonic clock from
  `main` to `FramePresented::presented_at()` (`MTLDrawable::addPresentedHandler`). If the platform
  reports no presentation time, the app falls back to `App::on_ready` after 1 s. The fallback never
  fired on macOS.
- Frame time: interval between consecutive `presented_at()` timestamps of the main window inside a
  recorded window. Dropped frame: interval greater than 2 x the refresh interval (refresh from
  `FrameEncoded::refresh_hz()`, 59.99 Hz on the test display, so 33.3 ms). Percentiles are nearest
  rank. JSON field names match the other apps' `frame_ms_p50`, `frame_ms_p95`, `frame_ms_p99`,
  `frame_ms_max`, `dropped_frames`, `dropped_threshold_ms`, `frames`.
- Rune draws only when something changed, so a scenario that wants a frame stream (everything except
  `idle`) keeps drawing with `Tx::wake_after(Duration::ZERO)` in `poll` and a visible "frame tick"
  counter. `idle` requests nothing. The idle run still records 3 to 4 frames in its first 3 s (the
  window settling after the first frame), then none.
- "First rows visible": the time from the action to the presentation timestamp of the first frame
  encoded after the rows landed in state (`FrameEncoded::seq` matched to `FramePresented::seq`).
  Keystroke-to-update for `db-search` is measured from `Tx::send_key` to that same point and goes
  through the real text field.
- Scenario output follows `docs/scenario-schema.md` (`schema: 1`): one JSON line with the common
  fields (`first_frame_ms`, `rss_bytes`, `cpu_percent`, `window_ms`, `frames`, `frame_ms_*`,
  `dropped_frames`, `refresh_hz`, `notes`) plus the scenario's own (`rows_visible_ms`,
  `query_done_ms`, `write_done_ms`, `fetch_done_ms`, `key_to_visible_ms_*`, `open_ms_each`,
  `check_ms`, `verify_ms`, ...). A unit test (`scenario_json_has_every_common_field`) checks the
  common fields for every scenario. A failure prints `{"scenario":..,"error":..}` and exits 1.
  `PID=<pid>` is printed first, then `WINDOW_ID=<n> NAME=<key>` for each window that becomes ready,
  then `FIRST_FRAME_MS=<n>`.
- "Presented" is the `MTLDrawable::addPresentedHandler` timestamp (`FramePresented::presented_at`).
  `*_visible_ms` ends at the presented timestamp of the first frame encoded after the state
  changed; `*_done_ms` ends on the worker thread, before any frame. Settle: 1 s after the first
  frame, 5 s for `idle`. Children open one at a time, each timed from the request to its own first
  presented frame (`SharedWindowSpec::on_frame_presented`). `scroll` sweeps down and back up at
  2,000 rows/s over the 10,000 synthetic rows.
- **Heartbeat versus event-driven (KI-004).** The per-frame heartbeat gives frame-time stats but
  keeps a frame in flight, which adds about one refresh interval to every `*_visible_ms`. Measured
  on `db-search` typing `alpha-00`: with the heartbeat 57 to 74 ms per key (query 8 to 17 ms,
  35 ms for the cold first key, about 38 ms from encode to presented, although Metal predicted a
  present 20 ms after encode); event driven (no heartbeat) 41 to 49 ms per key, `key_to_done` about
  10 ms. So `idle`, `db-search` and `tray-anim` run without a heartbeat and report `frame_ms_*` and
  `dropped_frames` as `null`; the other scenarios keep it and say so in `notes`. Using
  `AppHandle::wake_urgent` as the `Latest` waker did not help (41 to 157 ms, noisier). There is no
  debounce: `Latest::default()` has none.

Sample single runs (not benchmark results; one run each on an M-series laptop with load average
above 16 from other builds, so only the shape matters): `db-load` first rows 41 ms, all rows read
55 ms; `db-write` 10,000 rows 12 to 20 ms done, 74 ms visible; `http-slow` 124 frames over 2.08 s;
`update-check` manifest 133 ms, payload download and verify 111 ms; `multiwindow` five children
107 to 124 ms each; `tray-anim` 10.07 icon updates per second, 8 % CPU, 2.8 MB RSS growth in 12 s.

### Screenshot states and window ids

`WINDOW_ID=<NSWindow.windowNumber> NAME=<main|child-N|fonts|settings>` prints when each window is
ready (`WindowHandle::with_raw_handle` gives the `NSView`; the number was checked against
`CGWindowListCopyWindowInfo`). `--state=<main|main-native|children|fonts|menu-app|menu-file|tray|
context>` with `--theme=light|dark` sets the state up and prints `STATE_READY`. Native menus and the
tray menu cannot be opened from app code, so `menu-app`, `menu-file` and `tray` only leave the main
window ready for a scripted click (System Events `click` on the menu item works, as used for the
menu checks). `context` opens the row popup after `STATE_READY` because the native menu tracks
until dismissed. `--dev-open-windows` (a debugging aid) opens a child and Fonts after the first
frame.

### Background work pattern

Framework worker pool plus wake into the UI thread, no async runtime.

- Load, insert, HTTP, update: `rune::task::spawn(name, work)` on Rune's shared task threads. Results
  go back with `AppHandle::update(|s, tx| ..)` (callable from any thread, runs on the UI thread, the
  next frame commits it). The handle lives in the state; `AppSpec::init` is a `fn() -> S`, so the
  app builds its state with `App::init(closure)` to capture the handle.
- Load streams 200 rows, then chunks of 5,000, so the first rows show early. The list uses
  `virtual_rows_append_only` while it grows.
- Search: `rune::Latest<Answer>` with the default zero debounce, `request` per keystroke, `take()`
  in `poll`. Latest-wins and the 4-thread pool work as documented.
- HTTP uses `ureq` blocking calls. "Fetch 100" spawns 8 `task::spawn` workers sharing an atomic
  counter. Cancel: a shared `AtomicBool` set from the main window's `on_close`; workers check it
  between requests (an in-flight request is not aborted, ureq has a 30 s global timeout).
- Gap: `AppHandle::update` is not drained by `App::headless_runtime`, so tests cannot await it. The
  search path (`Latest` + `poll`) is testable; load and insert are tested at the `db` level.

### What the research got wrong or missed

- `AppSpec::fonts` replaces Inter only when given; the default `embedded-fonts` feature keeps about
  1.25 MB of Inter in the binary either way. The bench passes Allo and Obel Mono and keeps the
  default features, so the binary carries both.
- Rune parses no process flags in release builds, but debug builds do. The app calls
  `App::args(empty)` so its own `--db=`, `--scenario=` flags never reach Rune's parser; without it
  `cargo build` + `target/debug/rune-bench --exit-after-first-frame` would depend on Rune's flag
  set. Debug builds also print lint warnings to stderr (accessibility names, slow first frame).
- `Chrome::DEFAULT` has `full_size_content: true`: a plain window draws its content under the
  traffic lights. Windows that want a normal titlebar must set `Chrome { full_size_content: false,
  .. }` (done for `--native-titlebar`, Fonts, Settings). Found only by looking at a screenshot.
- `Tx::scroll_key_to` exists (research listed it as "exact signature not read"), but the bench uses
  `Tx::scroll_to_y("list", y)` for the scroll scenario and `Tx::scroll_into_view("r<i>")` for the
  selection.
- Child "closes with parent": `App::on_close` for the main window closes child handles and cancels
  requests; closing the main window ends the app, which drops children anyway. The headless runtime
  has no request to close the primary window, so the test calls the hook directly.
- Modal and always-on-top-of-parent children stay impossible on macOS and Windows
  (`TransientOutcome::Unsupported`); the bench does not fake them.
- Default `min_size` 420x400 is a field of `AppSpec`; the children set
  `WindowOptions { min_size: Some((200, 150)), .. }` so 400x300 is not clamped (verified: the
  windows are 400x300).
- Rune's `README` mentions `App::tray`; it does not exist. The tray uses `rune::Tray`.

### Fonts

- Allo static weights are CFF `.otf`; they load and render (Regular, Medium, Bold visibly distinct
  in the Fonts window, screenshot checked). No fallback to `AlloVariable.ttf` was needed. Obel Mono
  static `.ttf` loads too.
- Medium faces are named "Allo Medium" in name ID 1 with family "Allo" in ID 16/17; Rune's alias
  table (`rune-text/src/fonts/aliases.rs`) registers them under the typographic family, so
  `TextStyle::new(size, 500.0).family(Family::Named("Allo"))` finds them.
- `AppSpec::families = ("Allo", "Obel Mono")` sets the `Sans` and `Mono` slots; the list id column
  and search box use `Family::Mono`. System fonts by name (`Family::Named("Helvetica Neue")`,
  `Family::Named("Menlo")`) load lazily on first use.
- `--no-embedded-fonts` passes `fonts: &[]` and families `("Helvetica Neue", "Menlo")`.
- Binary size: the six font files are 1.58 MB of the 32.9 MB binary. Startup cost of the embedded
  fonts: see "Embedded font startup cost" below.

## Testing

Verdict: **yes, a real headless harness**. 14 tests in `apps/rune-bench/src/tests.rs` (339 lines
including helpers, about 11% of the 3,277 lines of app code) pass with `cargo test --release`; none
are ignored.

What Rune offers (all used):

- `App::headless_runtime(size, Env)` builds a `Runtime<S>` for the real app (init, `setup`, `poll`,
  `on_key`, startup shared windows) with no window, GPU or display
  (`vendor/rune/crates/rune/src/playground/testing.rs:15`). The tests run on a headless machine
  path; only the text system is real.
- Simulated input on `Runtime`: `pointer_down/up(x, y)`, `key(KeyEvent)`, `wheel(x, y, dy)`
  (`runtime/input/api.rs:74,80,164,312`), `find(key)` for an element's centre, `presented(key)` for
  its rect (`runtime/api/elements.rs`). `frame(dt)` advances a virtual clock and runs `poll`.
- Windows: `shared_window_keys()`, `with_window(key, f)` (drives a child as a `&mut Runtime`),
  `request_close_window(key)` (`runtime/shared_state/headless.rs:230,253,271`).
- Async: nothing to await by hand. `rune::Latest` lands through `poll`, so a loop of `frame` plus a
  short sleep waits for it. The search test does that with a 5 s limit.
- `Tx` is `Default`, so a hook such as `App::on_close` can be called directly.
- Not used: `Runtime::accessibility_json` / `accessibility_action` (a11y tree for end-to-end tools,
  `README.md:245`), headless `--snap`/`--tree`/`--script` (need the `tooling` feature, +3.5 MB),
  `capture_subtree_pixels` (snapshots).

Cases (the shared list): filter by query (`db::search` and `Latest` landing), insert adds 10,000
rows in one transaction, click "Open child" (cap of 5, child reads shared state), closing main
closes children, typing in the search box with the async answer awaited, scrolling to row 9,999
renders `r9999` (and unmounts `r0`), list keys, Enter opens a row, chord toggles dark mode, Escape
closes a child, the search box keeps its editing keys, keymap file parsing and override, menu
construction.

Impossible or awkward:

- `AppHandle::update` is never drained in a headless runtime (the event loop owns the queue), so
  load, insert, HTTP and update flows cannot be tested through the UI. They are tested at the `db`
  level.
- The headless runtime has no request to close the primary window. "Closing main closes children"
  calls `App::on_close`'s function with `&mut Tx::default()`.
- Native menus, tray, global hotkey and real windows are not in the headless path. They were checked
  by hand (see their sections).
- Typing needs a click on the field first (`find("search")`, `pointer_down/up`) so it has focus.

Time: test build after a one-line change 47 s (thin LTO profile, release), clean test build about
1 min 8 s with deps already built; the test run itself 0.05 s.

## HTTP fetch

Verdict: **no built-in HTTP client**. A grep of `vendor/rune/crates` finds no
`ureq`/`reqwest`/client module, and `rune`'s features have no networking
(`crates/rune/Cargo.toml:9-75`). Rune only gives the executor (`rune::task::spawn`, `task::serve`,
`Latest`) and the UI wake (`AppHandle::update`). The bench uses `ureq 3.5.2` (default rustls) with a
fixed pool of 8 `task::spawn` workers, so there is nothing to compare between "Rune's client" and
ureq.

- Integration: blocking calls on task threads, results pushed with `AppHandle::update`. No async
  runtime, no futures. Easy and fast to write; blocking calls tie up a task thread each.
- Progress: "Fetch 100" updates the state after every request (100 `update` calls), the view shows
  `Fetching n/100`.
- Cancellation: not built in. The bench shares an `AtomicBool` set from the main window's
  `App::on_close` and checks it between requests. A request in flight finishes (30 s timeout).
  `Latest` cancels superseded work and drops its answers, but it does not abort a running closure.
- Sample runs against the local fixture server: `http-load` fetch 8 ms, first rows on screen 66 ms;
  `http-concurrent` 100 requests on 8 workers 30 ms; `http-slow` (2 s delay) kept 123 frames at
  p99 33 ms, so the UI did not freeze.

## Application update

Verdict: **no updater**. Rune has no manifest, signature check or installer. What exists is
`Tx::relaunch` (quit then start again with the same arguments) and `rune::RELAUNCH_DROPS` /
`rune::without_relaunch_drops` so an external updater can restart the app with Rune's own flag list
(`vendor/rune/CHANGELOG.md:2623`). The bench uses `cargo-packager-updater 0.2.3`, as AGENTS.md says
for apps without their own.

- Manifest: JSON with `version`, `notes`, `pub_date`, `platforms.<os>-<arch>.{url,signature,format}`
  (the updater's static format; key `macos-aarch64` here). Fixtures from
  `scripts/update-fixtures.sh` (`latest.json`, `current.json`, `tampered.json`, random minisign key
  per run).
- The check (`check_update`) fetches and parses the manifest and compares semver. It does not verify
  anything cryptographic: minisign verification of the payload happens in `Update::download`
  (`cargo-packager-updater-0.2.3/src/lib.rs:1187`). So "Check for updates" reports `up to date` /
  `update available: vX` after the manifest check; the `update-check` scenario additionally
  downloads the tiny fixture payload and verifies it (`payload_verify_ms`, `payload_signature_ok`).
  The tampered manifest is rejected (`payload_signature_ok: false`).
- "Install and Relaunch" (shown once an update is found) runs download, verify, install and
  `tx.relaunch()`. The button path was not clicked in a bundle. The same calls run in the
  windowless `--scenario=update-install` (`update::install_scenario`): check, `Update::download`,
  `Update::install`, one JSON line, then the process spawns its own executable with
  `--exit-after-first-frame` (stdout to `BATTLE_RELAUNCH_LOG`) instead of `tx.relaunch()`, as the
  contract in `docs/scenario-schema.md` asks. `scripts/update-e2e.sh rune` passes
  (`results/tmp/update-e2e/rune.json`, not committed): `download_ms` 142.18, `install_ms` 256.21,
  `relaunch_ok` true with `relaunch_first_frame_ms` 836.9, `bundle_version_after` 0.2.0,
  `signature_valid` true, `codesign_valid` true, `tamper_rejected` true (the tampered manifest gave
  `signature_valid` false, `installed` false, bundle still 0.1.0), `total_ms` 1830. A signature
  failure is told from a network failure by the error variant (`Minisign`, `Base64`,
  `SignatureUtf8`). The binary keeps `0.1.0` after the install; only `Info.plist` becomes `0.2.0`.
- Cost: **+1,501,872 bytes** (32,935,392 with the updater, 31,433,520 without, both stripped) and
  **+82 crates** (397 vs 315 in `cargo tree --prefix none -e normal | sort -u | wc -l`). It is a
  Cargo feature (`updater`, default on); `--no-default-features` builds without it.
- Time: manifest check about 115 ms, mostly reqwest and native root certificate setup (the local
  server answers in a few ms).
- Not covered: download progress UI (the crate has `download_extended` with a chunk callback; not
  wired), channels, rollback.

## Window customization

Rune covers most of this with built-in options. Evidence is in `crates/rune/src` of the pinned rev.

| Item                                                                            | macOS                                                                                                                                                      | Windows                                                                                                                                          | Linux                                                                                                      |
| ------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------ | ---------------------------------------------------------------------------------------------------------- |
| Custom titlebar (`App::titlebar(Titlebar::new(h))`, `window/titlebar.rs:22-77`) | built in; full-size content view, traffic lights kept and centred in the band (`.traffic_lights(x, y)` repositions), `Cx::chrome_insets()` gives the inset | built in; Rune draws caption buttons, keeps Aero Snap, resize edges                                                                              | Wayland without server-side frames (GNOME): Rune draws buttons; X11/KDE/Sway: native frame stays, insets 0 |
| Drag region, double-click zoom                                                  | `.window_drag()` (`el/layout/pointer.rs:19`), double press follows the system titlebar setting                                                             | same, maximizes                                                                                                                                  | same on Wayland GNOME                                                                                      |
| Frameless child with custom buttons                                             | `Titlebar::new(h).controls(false)` + own buttons (`tx.close_window()`, `tx.minimize()`)                                                                    | same                                                                                                                                             | same                                                                                                       |
| Transparency                                                                    | `WindowOptions { transparent: true }` (`window/spec/options.rs:19`)                                                                                        | same                                                                                                                                             | same                                                                                                       |
| Blur / vibrancy                                                                 | `El::system_material(SystemMaterial::Popover/Sidebar/Glass)` (`el/backdrop.rs:93`, `system_material/macos.rs`, NSVisualEffectView / NSGlassEffectView)     | `WindowBackdrop::Mica/MicaAlt/Acrylic` (`window/backdrop.rs:105`); element materials behind the off-by-default `windows-system-material` feature | Wayland only (`WindowBackdrop::Blur`, needs compositor support); X11 none                                  |
| Rounded corners                                                                 | native window corners; content radius via `El::radius`                                                                                                     | native on Windows 11                                                                                                                             | none for Rune's Wayland frame (square, no shadow)                                                          |
| Window shadow                                                                   | native                                                                                                                                                     | native                                                                                                                                           | none on Wayland GNOME                                                                                      |
| Min/max size, always on top, resizable                                          | `WindowOptions` fields                                                                                                                                     | same                                                                                                                                             | same                                                                                                       |
| Full screen                                                                     | `Tx::toggle_full_screen` / `set_full_screen`                                                                                                               | same                                                                                                                                             | same                                                                                                       |
| Light/dark                                                                      | `ColorScheme::{System, Light, Dark}` (`App::color_scheme`, `Tx::set_color_scheme`), `Cx::system_dark()`                                                    | same                                                                                                                                             | `_GTK_THEME_VARIANT` on X11, CSD on Wayland                                                                |
| Custom cursors                                                                  | named cursors via `El::cursor(Cursor)`; image cursors unverified                                                                                           | same                                                                                                                                             | same                                                                                                       |

What the bench does and what I observed on macOS 26 (arm64):

- Main window: `App::titlebar(Titlebar::new(40.0))`; the 40 px bar holds the app name and the search
  box, marked `.window_drag()`, with a leading padding of `chrome_insets().leading` (traffic lights
  stay native and centred). `--native-titlebar` switches to
  `Chrome { full_size_content: false, .. }` and no `Titlebar`. Screenshots checked both ways.
  Double-click-to-zoom is Rune's documented behavior; not clicked by hand.
- Children: 400x300, `transparent: true`, `Titlebar::new(34.0).controls(false)`, round close and
  minimize buttons, root element `radius(12)` with `system_material(Popover)` over a translucent
  fill. On macOS the material replaces the fill; in the screenshot it reads as a flat light grey
  panel. Whether a blur of content behind the window shows was not verified (nothing was behind it).
- Why not `borderless: true` for the children: `Tx::minimize` does nothing for a borderless window
  on macOS (`el/tx/window.rs:95-99`), so the custom minimize button would be dead.
- The view follows the system appearance and a forced scheme. The View menu toggle was verified live
  (screenshot dark after the toggle, checkmark set). A change of the macOS system appearance while
  the app runs was not verified here.
- Needs platform code: nothing so far. `WindowHandle::with_raw_handle` gives the `NSView` for
  anything else (used for `WINDOW_ID`).
- Impossible or unverified: parent/child, modal and always-on-top-of-parent (see Multi-window);
  Windows and Linux paths are source-only.

## Application menu

Verdict: **built in on macOS and Windows, unsupported on Linux**
(`native_menu/mod.rs:1-14`). No external crate (`muda`) was needed.

- API: `App::menu_item(MenuItem)` at startup, `AppHandle::set_menu(items)` to replace all custom
  items at runtime (enabled, checked, titles, submenu contents), `MenuItem::{new, with_action,
  submenu, separator, about, id, menu, after, key_equivalent, enabled, checked, alternate}`.
  Actions are `fn(&mut S, &mut Tx)` or closures; they run on the UI thread with a `Tx`.
- macOS: Rune builds the default menu bar (`native_menu/default_macos.rs`): app-name menu with
  About, Services (`setServicesMenu`), Hide, Hide Others, Show All, Quit; Edit with Undo, Redo, Cut,
  Copy, Paste, Select All, and the items the system adds (Start Dictation, Emoji & Symbols,
  AutoFill); Window (`setWindowsMenu`, window list, Zoom, Bring All to Front); Help. Custom items go
  into those menus by name (`.menu("File")`, `.after("selectAll:")`). Read back with System Events
  from the running app:
  - `rune-bench`: About, Check for Updates..., Settings..., Services, Hide, Hide Others, Show All,
    Quit
  - File: Open child, Load from DB, Fetch from HTTP, Insert 10k, Recent, Close Window
  - Edit: Undo, Redo, Cut, Copy, Paste, Select All, Find, Start Dictation, Emoji & Symbols, AutoFill
  - View: Toggle Dark Mode, Show Fonts Window, Zoom In, Zoom Out, Actual Size, Enter Full Screen
  - Window: Minimize, Zoom, Fill, Center, Move & Resize, Close, Bring All to Front, window list
  - Help: Documentation
- Checked by hand: clicking File > Open child through System Events opens a child; View > Toggle
  Dark Mode sets the checkmark and flips the UI; `--keymap` override shows in the menu (`Open child`
  shows Shift+Cmd+J). The macOS system adds Enter Full Screen to View itself (a second custom item
  would duplicate it, so the app adds its own only off macOS). "Close Window" in File duplicates the
  system "Close" in Window (both Cmd+W). The Help menu has no search field in the item list (not
  confirmed whether macOS adds it in a bundled app).
- Dynamic state: the app rebuilds the menu with `set_menu` from `poll` whenever a signature of
  (dark mode, write running, recent list) changes. "Insert 10k" is disabled while a write runs; the
  dark-mode item is checked; Recent shows the last 3 actions (as disabled informational items).
- Windows: each standard window gets its own Win32 menu bar, but **custom-titlebar windows keep the
  menu bar unattached** (`native_menu/mod.rs:5-9`). With the required custom titlebar there is no
  native menu bar on Windows, and Rune has no drawn menu bar. Not built, source only.
- Linux: `MenuError::Unsupported`; no menu bar at all. A custom-drawn menu would be app code.
- One app-wide menu on macOS ("one App owns the process-wide menu bar"); per-window menus on
  Windows.
- Context menu: `El::on_secondary_press` + `Tx::popup_menu(PopupMenu, anchor, on_pick)` (native
  NSMenu / Win32). Row menu: Copy Name, Copy as JSON, Delete Row. Implemented and wired to
  `--state=context`; the popup was not captured visually.
- Settings opens a small Settings window (there is no preferences UI to show otherwise). About uses
  the system About panel.

## Keyboard shortcuts

Mostly built in. Key routing is documented as a 13-step order (`crates/rune/README.md:171-203`):
OS keys go to global shortcuts and native menu key equivalents first, then `on_key_capture`, key
layers, `on_key_preview`, focused handlers, the focused text editor, then `AppSpec::on_key`.

| Requirement                  | How                                                                                                                                                              | Built in or by hand                             |
| ---------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------- | ----------------------------------------------- |
| Scopes: app, window, element | `AppSpec::on_key` / `SharedWindowSpec::on_key`, `El::on_key`, `key_layer`                                                                                        | built in                                        |
| Menu accelerators            | `MenuItem::key_equivalent(Shortcut)`                                                                                                                             | built in                                        |
| Chords as data               | `Keybind` / `Chord` (`input/chord.rs`): `"mod+shift+t"`, alternatives, per platform labels                                                                       | built in, single step only                      |
| Sequences (Cmd+K then Cmd+T) | pending flag with a 2 s timeout in `on_key` (`State::handle_chord`)                                                                                              | by hand (no multi-step type)                    |
| Text field wins              | the focused editor handles its keys before `AppSpec::on_key`; test `search_box_keeps_editing_keys`                                                               | built in                                        |
| Rebinding from a file        | `--keymap=<json>`: one `action -> shortcut text` table (`keymap.rs`) feeds menu accelerators and in-app handlers; unknown actions and bad shortcuts are errors   | by hand (Rune parses strings, no file format)   |
| Global hotkey                | `AppHandle::register_shortcut` (Carbon `RegisterEventHotKey`, no Accessibility permission)                                                                       | built in                                        |
| Layout independence          | `Keybind` characters are the unshifted key a layout types; macOS global shortcuts use US key positions (`shortcuts/README.md:73`). AZERTY/Dvorak not tested here | unverified                                      |
| Tab / Shift+Tab              | built in focus navigation (step 9 of the routing); buttons, search box and list are `focusable(true)`                                                            | built in                                        |
| List navigation              | selection state, Up/Down/PageUp/PageDown/Home/End/Enter/Cmd+C in `on_key`, `Tx::scroll_into_view("r<i>")`                                                        | by hand (a virtual list has no selection model) |
| Escape closes child          | `SharedWindowSpec::on_key`                                                                                                                                       | built in                                        |

- Global hotkey: Ctrl+Opt+Cmd+; (`ctrl+alt+super+semicolon`, key code 41, `shortcuts/macos.rs:406`)
  hides and shows the main window. It was Ctrl+Opt+Cmd+B, checked on the running app by posting the
  chord with System Events (window count went 1, 0, 1). The semicolon chord registered without error
  and, posted with System Events (key code 41 with Control, Option and Command down), toggled the
  window on screen 1, 0, 1. Registration logs an error if it fails; it did while another process
  held the chord. Ctrl+Opt+Space is reserved by macOS and was dropped from the spec.
- Gotchas: in `Keybind` strings a comma separates alternatives, so `"mod+,"` (Settings) does not
  parse as a `Keybind`; it parses as a `Shortcut` for the menu. The keymap validator accepts either.
  Menu key equivalents win over views on macOS unless `MenuItem::keys_first()` is set.
- Not run by hand: the keys themselves in a real window (tests drive `Runtime::key`), Tab cycling
  order on screen, the chord with a real keyboard.

## Tray icon

Built in (`rune::Tray`). The macOS template images from `assets/tray/macos/` load with
`TrayIcon::from_png` (Rune decodes PNG itself), the 2x file is added with `with_representation`,
`point_size(18.0, 18.0)` fixes the size and `template(true)` sets `NSImage.isTemplate`
(`tray/icon.rs:114-290`, `tray/macos.rs:420`). On Windows the app falls back to `tray-32.png`
because Rune cannot decode `.ico`; Linux uses the same PNG (unverified).

**Template rendering (KI-023, fixed).** The asset is black with alpha. With Rune running, the icon
renders white on the dark-tinted menu bar of the default wallpaper and black on a light menu bar
(checked by switching to a light solid wallpaper, comparing menu-bar captures with the app running
and not running, then restoring the wallpaper). The earlier "white on both" observation was the
wallpaper: macOS tints the menu bar from it regardless of the light or dark appearance. The icon
appeared between 4 and 9 s after launch on a machine with load average above 16 (not investigated;
other apps' icons were also shifting).

**Clicks.** A primary click sends `TrayEvent::Activate`; only a secondary or Control click opens
the menu (`tray/macos.rs:1-3`). The usual macOS behavior (a left click opens the menu) needs the
app to call `Tray::set_menu` on activate or to use a different crate. Synthetic mouse events (a
`CGEvent` right click or Control click) did not open the menu in testing, so tray menu picks were
not driven (KI-045).

### Dynamic tray icon

`Tray::set_icon`, `set_title` (macOS text next to the icon), `set_tooltip` and `set_menu` work from
any thread and update live. While a DB write, an HTTP fetch or "Fetch 100" runs, `tray::tick`
(called from `poll`) plays the eight frames of `assets/tray/macos/anim/` at 10 fps with the
template flag on every frame, sets the title to `42%` and the tooltip to `Rune Bench: 42%`; when
the work ends it shows the busy badge for 2 s, then the idle icon and an empty title. The state
machine is a pure function (`step_mode`) with two unit tests. Progress comes from the worker: rows
inserted every 500 rows, bytes read against `Content-Length` for the fetch, requests done for
"Fetch 100". `tick` schedules its own next wake-up with `Tx::wake_after`, so an idle app wakes
nothing.

Checked by capturing the menu bar three times during `--scenario=tray-anim`: different frames and
`13%` then `28%`, white on the dark bar. Cost, from a 12 s run: 10.07 icon updates per second,
7.96 % CPU, RSS +2.8 MB. Each 10 Hz wake also makes Rune draw the main window (about 11 frames per
second in the scenario's `frames`), although `poll` returns `false`; I did not find a way to make
a timer wake not draw. Flicker and long-run leaks are not measured yet (60 s run pending).

## Hidden from Dock and app switcher (tray-only mode)

Built in: `AppHandle::set_dock_icon(visible)` switches between the Regular and Accessory
activation policies at runtime (`platform/macos.rs:107-113`; it also installs the standard app
menu when the Dock icon returns), and `App::accessory()` starts as an accessory app (no Dock icon,
no default menu bar, launch does not activate). The bench app wires both: `--tray-only` calls
`accessory()`, and "Hide from Dock" (tray menu and View menu, both with checkmarks that follow the
state) calls `set_dock_icon`. No `objc2` is needed for the switch.

Verified with `NSRunningApplication.activationPolicy` (0 regular, 1 accessory): start with
`--tray-only` gives 1; View > Hide from Dock gives 1 and a second click gives 0, with the window
still on screen, the tray item still present (System Events) and the menu checkmark following.
Behavior in Accessory mode: the process lists its menu bar through System Events, but the system
menu bar stays with the previously active app because the app is not active; the main window stays
visible but is not key. Activation after a tray click did not happen under an `AXPress` click:
Rune's `AppHandle::open` shows the window but did not make the app active in accessory mode, so
`show_window` also calls `NSApplication.activate()` through `objc2` (macOS 14 deprecated
`activateIgnoringOtherApps`); whether that works with a real click is unverified, as is the global
hotkey in that mode (it is held by another process on the test machine) (KI-045). Windows and
Linux: `set_dock_icon` does nothing there; the menu item is macOS-only.

Closing the main window or quitting in tray-only mode (spec: windows close, process and tray
stay, only the tray Quit exits). Rune has the pieces, the bench app combines them:

- `App::keep_running()` (`app/run.rs:30`) is a build-time switch, so the app always uses it and a
  regular app quits from `on_close` with `Tx::quit()` (`el/tx/window.rs:82`) unless
  `rune::quitting()` (`quit.rs:454`) says the app is already ending. Tray-only skips that call.
- `App::on_quit_request_with_reason` (`app/quit_request.rs`) intercepts Cmd+Q and the app-menu
  Quit on macOS: tray-only closes the windows and returns `QuitResponse::Defer`; a logout or
  shutdown (`reason.is_session_end()`) still quits. `Tx::quit` and `AppHandle::quit` (the tray
  Quit) bypass the hook, as wanted.
- With `keep_running`, closing the main window only hides that host (`AppHandle::open` shows it
  again, so the window is reused, not recreated, and no new `WINDOW_ID` line prints). Shared
  windows (Settings, Fonts, ...) are not closed with it, unlike a quitting app, so the app keeps
  the handles from `on_ready` and closes them (`WindowHandle::new` is crate-private, so handles
  cannot be rebuilt from a key).

Verified with System Events on the release binary: `--tray-only` with a child, Settings and Fonts
open, File > Close Window and the app-menu Quit both leave the process running with no
window on screen, and clicking the tray item (`AXPress`) shows the main window again. A regular
run exits on File > Close Window and on the app-menu Quit. Not verified: the tray menu's own
Show/Hide/Quit items (the status item menu is not exposed to System Events) and the global hotkey
(held by another process on the test machine).

## About window

Hand-built (`about.rs`, 179 lines). `MenuItem::about(title, fn)` replaces the standard About item
in the macOS app menu (outside macOS the item goes to Help). The window is a `SharedWindowSpec`
with `WindowOptions { resizable: false, min_size = max_size }` and a standard titlebar: the zoom
button is disabled (checked through System Events). Contents: the app icon (`rune::image::
png_rgba_bytes` plus `Pixels::from_rgba`, no extra crate), version and build (a small `build.rs`
supplies the git short hash, `rustc -V` and the pinned Rune rev read from `Cargo.toml`), two
links through `Tx::open_url`, a scrollable credits and licenses list (MIT, the OFL texts of Allo
and Obel Mono) and "Copy version info" (`Tx::copy`). Single instance: `State::about` holds the
`WindowHandle`; a second request calls `makeKeyAndOrderFront` through `objc2` (`WindowHandle::raise`
does not give keyboard focus). Verified by clicking the app-menu item twice (one About window),
Esc (closes it) and Cmd+W (closes it, not the main window). Opt+click is wired through
`NSEvent.modifierFlags` and `orderFrontStandardAboutPanel:` but not exercised (KI-046).

Cmd+W needed a fix: a menu action's `Tx` belongs to the main window, so File > Close Window closed
the main window and quit the app while About was key. `keys_first()` on the item plus the same
`window_on_key` that handles Esc routes Cmd+W to the key window. A mouse click on the menu item
still closes the main window (KI-047). Text does not wrap by default (long credit lines were
clipped until I added `.wrap()`).

## Table / data grid

Built in, in `rune-kit` (the widget crate in the Rune repo, not re-exported by `rune`): `Table`
(`vendor/rune/crates/rune-kit/src/containers/table.rs`, 844 lines plus `table/view.rs`, 773). The
app adds it as a second git dependency at the same rev (`rune-kit`, `default-features = false` to
skip the 80 syntax lexers). It gives a sticky header, sort arrows and `on_sort`, resizable columns
(drag the header edge, double click resets), optional column reorder, virtualized rows (and
columns), zebra rows, single or multi select, keyboard navigation (Up, Down, Home, End, Page keys,
Return opens), a context hook per row (`Table::row`), column min and max widths, and accessible
names. State lives in a `TableState` in the app state (sort, widths, selection, cursor); rows are
named by an id string, so the selection follows a row through a re-sort.

What the bench app wrote: the column list and cell closure (about 85 lines in `ui.rs::grid`), the
sort worker, the row formatting and the data model. Sorting runs off the UI thread: the rows are
an `Arc<Vec<Row>>`, a task thread computes a `Vec<u32>` order over a shared reference, and only
the order comes back (`start_sort`, `resort`); 100,000 rows by price took 14.8 ms. `Table::on_sort`
fires after the header already shows the new sort, which is what lets the app sort lazily. The
`table-sort` scenario runs the same handler a header click runs (it does not synthesize a pointer
click); `table-resize` drives `TableState::set_column_width` every frame for 1 s (not a pointer
drag). Headless tests do click a header (`header_click_sorts_ascending_then_descending`), press
keys (`arrow_keys_move_the_grid_selection`) and scroll to the last row.

Caveats: the grid is hand-themed through `TableStyle` (it takes a `Kit`, Rune-kit's token set, so
colors come from the app's own tokens by filling the style); `--keymap` can no longer rebind list
navigation (KI-062); the row focus outline is the kit's, not measured against the 2 px spec
(KI-065). The in-app row generator was removed: every row comes from SQLite, the first 10,000 at
start (read on a task thread; headless tests read them synchronously because the headless runtime
does not drain `AppHandle::update`, KI-021).

## Design spec (`docs/design.md`)

Applied in `ui.rs` and `theme.rs`. Tokens: `assets/themes/{light,dark}.json` are embedded with
`include_str!` and parsed to Rune's linear `Color` with `rune::color::hex` (112 lines); the system
accent comes from `Cx::accent()` in views. Done: titlebar with product name, centered search field
and `Rune <rev>` label; one toolbar (six buttons in three groups, `flex_wrap`, disabled states with
`El::disabled`), data grid, status bar with row count, source, duration and a progress bar while
work runs; empty state, no-match text, error banners (`Try Again`, `Choose Database…` through
`Tx::open_file`), update results, child window (`Window n of 5`, open time from the first presented
frame, `Close`), Fonts rows labeled `Allo Regular` and so on, About labels, tray menu with one
Show/Hide item that follows the window, `Hide from Dock`, product name in the tooltip, number and
duration formatting, a 2 px accent focus ring on buttons and the search field
(`El::focus_ring`), and a label on every control. The scenario heartbeat no longer prints a
"frame tick" counter: a 1 px dot whose alpha flips gives Rune the change it needs.

Screenshots checked light and dark (`screencapture -o -x -l`, not committed): main, empty state
with the database banner, child window. Differences caused by the framework are in KNOWN_ISSUES
(KI-061 to KI-065); the About and Fonts windows were reviewed earlier.

## Screen and page routing

Verdict: **no router in Rune; hand-built** (`router.rs` 140 lines with tests, sidebar and pages in
`ui.rs` about 220 lines, navigation in `app.rs` about 90 lines). Verified by unit and headless UI
tests and by the `routes` scenario; a physical swipe, mouse button and Cmd+[ press were not made
(KI-069).

- Model: `Route` enum (Home, Data, Files, Editor, Settings, About, `Item(id)`) with `parse` and
  `path`, and `Router` (history `Vec` plus index; a new visit drops forward entries), the same
  semantics as the other two apps. `--route=<path>` sets the start route (unknown path: exit 2).
- Sidebar: the 200 px column uses Rune-kit's `Sidebar` and `SidebarRow`
  (`rune-kit/src/shell/ sidebar.rs`), one row per route, colored from the theme tokens (see Themes).
  Files and Editor are placeholders with a disabled action until items 16 and 3 give them content.
- Back and forward: `cmd+[` and `cmd+]` are `nav_back` and `nav_forward` in the keymap (rebindable
  with `--keymap`), handled by the main window's `on_key` after a focused field passes the key up.
  (Changed in KI-177: a handler must take a gesture from its first delta, or Rune gives it to the
  scroll views; now `shared/swipe.rs`.) Rune has no swipe-gesture event for the page: the root
  `El::on_wheel` accumulates horizontal precise scroll (120 px, only when `|dx| > 2|dy|`) and
  `El::on_button` takes the mouse Back and Forward buttons (`input/canvas_input.rs`). Rune's
  `on_edge_drag` is touch-only ("a mouse never starts an edge drag").
- Per-route state: the search text lives in the titlebar's `TextEdit` in `State`, so Home keeps it.
  The grid's scroll offset is not readable from outside `Table` (its viewport is internal), so
  leaving Home runs two `Tx::read_layout` reads (`viewport` and `rows`, key paths resolve by plain
  key) before the commit and stores `viewport.y - rows.y`; entering Home sets `home_restore`, and
  `poll` calls `Tx::scroll_to_y("list", y)` once the grid is mounted again (test: the saved offset
  is above 100 px after a wheel scroll, the restore request is consumed, text and applied query
  survive). Settings resets its draft text size on every entry and counts builds (test). About
  reuses the About window's body. `/item/<id>` is built from the loaded row, else one query on a
  task thread (`db::item_by_id`); a double click on a grid row opens it, Return still opens the
  child window.
- `routes` scenario: one pass visits Data, Files, Editor, Settings, About, `/item/1`, Home; 100
  passes. Each navigation calls `State::navigate` (what a sidebar click calls) and ends at the
  presented timestamp of the first frame drawn after it. It is event driven (no heartbeat, so
  `frame_ms_*` are null, KI-004). Sample single runs on the dev machine (60 Hz): cold 30 to 49 ms,
  warm p50 32.5 ms, p95 40.6 ms, RSS 118.3 MB to 130.8 MB over 700 navigations (growth 12.5 MB,
  not yet checked against a longer run). These are not benchmark results.
- Side effect: next to the sidebar the Home content is 823 px wide at 1024, so the toolbar wraps
  onto a second row.

## Editor

Verdict: **partial.** Both editors are Rune-kit widgets and the window, tabs and scenarios work;
the code editor is slow to edit at 10,000 lines and highlights only half of the file (KI-083,
KI-084). Nothing was hand-built for text editing, which is the opposite of the other two apps:
`TextArea` is the plain textarea and `CodeEditor` is the code editor, both over Rune's `TextEdit`
(selection, undo and redo, multi-caret type, IME composition, word and line movement all come
from it). The syntax highlighter is Rune's own (`rune-highlights`, 80 lexers, the `syntax` feature
of `rune-kit`), so `syntect` is not used.

- Where it lives: `editor.rs` (state, loading, the view, the window) and the Editor route of the
  main window show the same content; File > Open Editor (Cmd+E) opens the window. Both use the
  same `State::editor`, so text typed in one shows in the other. The two tabs are Rune-kit's
  `SegmentedControl` in `as_tabs()` mode. Fixtures come from `--fixtures=<results/tmp>` or the
  first `results/tmp` found above the working directory or the executable.
- Features, from the widget docs and checked in tests: line-number gutter, active-line highlight,
  bracket matching, indent and outdent with Tab, auto-indent on Enter, optional soft wrap, kit
  scroll bars (`scroll_bar(true)`), read-only mode, extra spans and line fills. Undo, redo and
  select all work through the keys (headless test: type, select all, Backspace, Cmd+Z restores).
  Missing or not tried: code folding, multiple cursors from the UI (`TextEdit` has secondary
  carets in the API), a minimap.
- Sizing: `CodeEditor::height` and `TextArea::max_height` need a number, so the view reads
  `Cx::window_size()` and subtracts the header; there is no "fill the parent" mode.
- Fonts: the code editor takes a `TextStyle` (Obel Mono 13 px on a 20 px line); the `TextArea`
  takes its style from `Kit::metrics.text_area`, which the app sets on a copy of the kit.
- Highlighter limits: colors only the first 128 KiB and 32,768 ranges of a buffer
  (`syntax.rs`), cached per buffer text on the UI thread (a thread-local cache). `sample.rs` is
  257 KB, so the lower half is plain (visible in a screenshot at line 7,534).
- Scenarios (`bench_editor.rs`): all drive the Editor route of the main window, because
  `Tx::send_key` goes to the window that runs the handler. Keys are sent on a 1/30 s schedule while
  earlier ones are still in flight, so each frame records the text length its view held
  (`view_doc_len`, read when the frame is encoded) and a key is timed to the first presented frame
  whose view held its character. `editor-open`: 3.4 ms to build the buffers and 240 ms to the first
  frame with the code editor (single run). `textarea-type`: key to frame p50 24 ms, p95 41 ms, 300
  keys. `editor-type`: see KI-084 (p50 1.4 s to 11 s over three runs); select all and delete took 40
  ms to show an empty buffer, undo 41 ms to show the text again. `editor-scroll`: 5 s at 2,000 lines
  per s, 55 fps, p50 16.7 ms, no frame over 33.3 ms. `input-latency`: 100 row selections p50 23.9
  ms, 100 keys p50 23.9 ms, p95 40.6 ms. These are single runs on a shared machine, not benchmark
  results.
- Input: no IME or pointer injection exists in the app API (KI-085).

## Layout system

Verdict: **done, with one gap in measurement.** Rune's layout model covers the whole demo with
built-ins and nothing is mirrored or placed by hand, unlike the other two apps. Engine: taffy
(`rune-taffy`), CSS-like.

- Model: flexbox rows and columns (`row()`, `col()`, `grow`, `shrink`, `gap`, `items_*`,
  `flex_wrap`), a grid with fractional tracks (`El::grid_columns(&[GridTrack::new(min, share)])`
  with `grid_place(col, cols, row, rows)` for spans and rows added as needed; the demo uses
  `1fr 2fr 1fr` and a two-track span), `min_w` and `max_w` (and heights), `w_full`, fractional
  shares, wrapping text (`.wrap()`), absolute children (`absolute` and `pin` to any edges), scroll
  containers (`scroll`, `scroll_x`) and auto-fill columns.
- Right to left: `El::dir(Direction::Rtl)` on the root mirrors rows, grid tracks, start and end
  alignment, padding, an edge-pinned overlay and the paragraph's bidi order; `Auto` takes the
  direction of the text. The toggle in `layout.rs` is one argument. Screenshot check: in RTL the
  columns read Inspector, Content, Sidebar, the overlay moves to the left corner, and the full
  stop of the paragraph moves to the start of its last line. Layout changes animate by default
  (a headless test needed 30 frames before the toggle reached its mirrored position).
- Not tried: percentage sizes beyond `w_full`, aspect ratio (`set_window_aspect_ratio` exists for
  windows), a layout debug overlay.
- `layout-stress`: 5,000 elements built by the same recipe as the other apps (sections of a
  four-column grid, cells of a column with two leaves and a row of two leaves, then single
  leaves); the main window shows the tree instead of the app. Rune cannot time layout apart from
  the frame, so `*_layout_ms` is `FrameEncoded::update_ms` of the first drawn frame that shows the
  change: events, `poll`, the view that builds the elements, layout and paint, an upper bound
  (KI-086). Single run on the dev machine: first layout 64.6 ms (visible 74.0 ms), resize to
  1200x800 13.0 ms (visible 73.9 ms), one leaf's text 28.6 ms (visible 56.2 ms).
- `resize`: one `Tx::resize_window_instant` per frame, 60 steps from 800x600 to 1600x1000 and
  back with the normal UI on screen; the window reached 1600x1000 on the test display. Presented
  timestamps arrive for only 3 of 122 drawn frames during a live resize, so the frame fields use
  the intervals between encode-complete timestamps (KI-087): p50 16.65 ms, p99 18.3 ms, none over
  33.3 ms in a single run. Artifacts (blank or stretched frames) are not counted by the app.

## Images

Verdict: **done with built-in pieces; nothing hand-built except listing the files and counting
what is ready.** Rune ships an image cache with its own decoder threads, so the app has no decoder,
no worker pool and no channel, unlike the other two apps. Checked by unit tests (listing, decode of
24 files to the done state off the UI thread, the empty state), headless UI tests, light and dark
screenshots, and the `images` scenario through `scripts/bench-scenario.sh` (schema check passes).

- Window: View > Images (`images.rs`, one instance, `--state=images`). `ImageCache::new(waker)`
  takes the waker `AppSpec::setup` hands over, so a finished decode wakes the loop;
  `file_scaled(path, 96, scale)` reads the file and decodes it on the process's decoder threads,
  downsampled to the device size with mipmaps, and returns an `Image` at once (`is_ready()`,
  `decoded_bytes()`, `pixels()`). The grid is `El::virtual_grid`, Rune's own 2D virtualised wrapped
  grid (columns derived from the width, only visible tiles built), inside a `scroll` viewport,
  with tiles drawn by `El::pixels_fit(.., SurfaceFit::Fill)` (cover) and rounded corners. A kit
  scroll bar was not attached. States follow docs/design.md: decoding (`Decoding 1,000 images…`
  and a progress bar), done (`1,000 images · Decoded in 175 ms`), empty (`No images found` with the
  command that creates them).
- `images` scenario: the grid replaces the page in the main window next to the sidebar.
  `decode_done_ms` ends at the first poll that finds every image ready (the cache's waker wakes
  the loop; the scenario also polls every 2 ms); `first_visible_ms` ends at the presented frame
  after the first thumbnail was ready. After 1 s the grid scrolls 20 rows per second (down and
  back) for `--duration` seconds with `Tx::scroll_to_y`, and the frame fields cover the scroll.
  Single runs on a busy machine at 60 Hz (not benchmark results): 1,000 images decoded in 175 to
  200 ms, first thumbnails visible after 74 ms, RSS 118 MB before and 348 MB after (the decoded
  mipmaps are 196.6 MB for 1,000 images, 196,600 bytes each), scroll p50 16.67 ms, p99 16.67 ms, no
  dropped frames over 300 frames.

## Accessibility

Verdict: **done in the tree, VoiceOver itself not listened to.** Rune builds an AccessKit tree
from the same elements it draws (role, name, state, actions, position in set), including for
virtualised rows, so labeling is one call per control (`El::role`, `El::label`); the debug build
also warns about a focusable control with no name (`a focusable text field has no name a screen
reader can say (give it El::label ...)`, silenced by `RUNE_A11Y_WARN=0`). The headless runtime
exposes the tree (`Runtime::accessibility_json`), so the checks are tests, not eyeballing.

- Tests (`tests.rs`): every focusable or pressable node has a name on all seven routes of the
  main window and in all seven windows (child, Fonts, Settings, About, Editor, Layout, Images);
  every node has a role; Tab visits the search box, the sidebar list (one stop that lands on the
  selected row), the six toolbar buttons in order, then the grid, and Shift+Tab goes back; the grid
  is a table with five column headers (each with a "Resize <column>" splitter), rows named by their
  cells (`1 bravo-000001 books 9.99 Jan 1, 2024, 00:00`) with `position`, and grid cells; the
  sidebar is a list named "Sections" of six items with a selected state; the image tiles are
  images named `Thumbnail <n>`.
- On a real window (System Events reading the AX tree of the running app, no keys sent):
  `AXTextField "Search items"`, six named `AXButton`s, `AXTable "Items"` with an `AXRow` header and
  `AXCell`s, `AXStaticText` for the status line and title, and the traffic lights. This is the
  native tree VoiceOver reads. Rune does not run on Linux or Windows here: AccessKit has adapters
  for both in the lock file (`accesskit_windows`, `accesskit_unix`), not tried.
- Focus order is the layout order (no `tabindex`); the focus ring is the accent color, 2 px
  (`focus_ring(2.0, 1.0, accent)`).
- Reduce motion and Increase Contrast: `Cx::system_reduced_motion` and `system_increased_contrast`
  exist; kit components shorten their springs under Reduce Motion, and the app maps Increase
  Contrast to the High Contrast tokens (see Themes). Neither setting was switched by hand (KI-093).
- Not done: a live VoiceOver session (announcements of rows while scrolling, the editor's text
  role, the progress bar) needs a person (KI-093).

## IME and internationalization

Verdict: **works; a live input source was not tried.** Text input, editing and shaping all come
from Rune (`TextEdit`, Parley shaping, fontique fallback); the app wrote only the test string and
the tests.

- Mixed-script line: the Fonts window starts with `ui::MIXED_SCRIPTS`, the same string in every
  app (Latin, Japanese, Chinese, Arabic, Devanagari, Thai and an emoji ZWJ family). In the
  screenshot the Han and kana come from the system fallback (neither Allo nor Obel Mono has them),
  the Arabic is joined and runs right to left inside the line, the Devanagari conjunct and the
  Thai marks are shaped, and the family is one glyph. No tofu boxes.
- Input methods: `Runtime::ime(Ime::Preedit(..))` and `Ime::Commit(..)` drive the same path the
  macOS input method uses. Tests: a Japanese composition in the search box (marked text is not in
  `TextEdit::text` until it is committed, then it is), Chinese and Arabic text, one Backspace
  removes a whole ZWJ family (carets move by grapheme), and a composition at the caret of the code
  editor. `Ime::Select` (reconversion), clause ranges and the candidate-window rectangle are in the
  API; the app does not use them beyond what `TextEdit` does itself.
- RTL: see Layout system (`El::dir`). Bidi inside one line is UAX #9 (`text_byte_order` turns it
  off for code).
- Not verified (KI-093): composition with a real input source (Hiragana, Pinyin) and where the
  candidate window sits; caret movement inside the right-to-left run was not looked at.

## Clipboard and drag and drop

Verdict: **built in, all four parts; a real drag to or from Finder was not made (KI-097).** Text,
images and files go through Rune's own clipboard and drop types; the app only decides what each
does (`interop.rs`).

- Copy a row: the context menu's "Copy Name" and "Copy as JSON" and Cmd+C call `Tx::copy` (plain
  text); the JSON is `Row::json()` (a test parses it back).
- Paste an image: the code editor's `CodeEditor::on_input_paste` hears every paste with the
  `ClipboardContent`; an image (`content.image()`, PNG bytes) is decoded by `ImageCache::load` and
  shown in a strip above the editor with its size and a "Remove Image" button. It is not saved and
  not inserted into the text; the callback returns true so the editor inserts nothing. `TextArea`
  has no such hook (it takes text only), so the plain tab does not take an image (KI-098). A
  headless test pastes with `Runtime::paste_content` and checks the strip and the untouched text.
- Drop a `.json` file on the list: `El::on_drop_files` with `accepts_extensions(&["json"])` on the
  grid (the drop target highlights through `on_drop_hover`, not used here); the first `.json` file
  is read on a task thread, parsed (`rows_from_json`, with an error naming the missing field) and
  appended. Tested with `Runtime::drop_files`; other extensions are ignored.
- Drag a row out as a file: `El::drag_out(|s| Some(DragItem::new().file(path)))` on each grid row;
  the closure writes `<temp>/battle-rune/row-<id>.json` and carries it. macOS only in Rune (the
  doc says other platforms behave as if there were no `drag_out`); the drag image is a snapshot of
  the row. A test checks the file the item names; the OS drag session itself was not run.

## Native dialogs

Verdict: **built in; one dialog is modal.** `Tx::save_file`, `open_file` and `open_folder` are
asynchronous (a sheet on macOS), take `FileDialogOptions` (title, directory, file name, filters)
and answer through a callback; `MessageDialog` is a blocking `NSAlert`.

- File > Export… (`items.json`, JSON filter) writes the rows in the grid's order on a task thread;
  File > Import… reads a JSON file of rows; Settings > Choose Folder… sets where both start;
  "Choose Database…" uses the same open dialog.
- Delete Row asks first with `MessageDialog::warning` (Cancel and a destructive Delete button).
  It runs the alert modally on the UI thread, so the window stops redrawing while it is up, unlike
  the file dialogs (KI-098). Where no dialog can show (headless, Linux without zenity or kdialog)
  the row is not deleted. The answer sits behind `State::confirm` so tests can answer it.
- Testing is the good part: `Runtime::file_dialog()` reports the pending dialog (kind and options)
  and `resolve_file_dialog(Some(path))` answers it, so the tests click the real button, check the
  dialog, answer and check the result: Export (a Save dialog named `items.json`, the file read back
  as rows), Import (an Open dialog), Settings > Choose Folder… (a Folder dialog) and Choose
  Database… (the rows reload from the chosen file). That exercises the Choose Database… path that
  KI-065 said had not been run. Not run: a real dialog on screen, and the native `NSAlert`.
- Not done: the color and font pickers (Rune-kit has an in-window color picker; no native one).

## Notifications

Verdict: **built in as the framework's `rune-notify` crate, with an action button; needs an app
bundle on macOS.** Same git rev as `rune` (a workspace crate, not re-exported by `rune`, so one
extra dependency line).

- When "Insert 10,000 Rows" finishes the app posts `Notification::new("insert-done", "Insert
  finished")` with the row count and time and `.action("show", "Show")`; a click on the banner or
  on Show runs `rune_notify::on_click`, which navigates to Home and brings the window back
  (`show_window`, also from tray-only mode). Posting again replaces it. Only the real app notifies:
  scenarios, `--state` runs and tests post nothing and ask nothing, so a permission prompt never
  enters a benchmark.
- Permission flow: `permission()` reads the state without asking (Settings shows Allowed, Off,
  Not asked yet with an "Allow Notifications" button that calls `request_permission()`, or "Run
  the bundled app to get notifications."). Unbundled runs report `Unavailable`; a screenshot
  shows that text.
- Not verified (KI-097): a real banner, the Show button and the permission prompt, which need the
  bundled app (`make bundles`) and a person to answer the prompt.

## Crash handling

Verdict: **done for background threads, with a panic hook the app wrote; main-thread panics are
Rune's opt-in `recover_panics`, which the app leaves off.** Checked by a headless test (banner,
alert role, the window still takes a click, Dismiss), a test that a panicking task does not take
its thread down, and the `panic-bg` scenario through `scripts/bench-scenario.sh` (schema check
passes).

- What Rune does: the shared task pool catches the unwind of a panicking task
  (`rune-core/src/task/pool.rs`: `catch_unwind(...).ok()`), so neither the thread nor the UI goes
  down, but nothing tells the app: the work just never reports back (KI-100). For panics on the UI
  thread Rune has `App::recover_panics`, `recover_panics_with` and `on_panic` (per window: a panic
  in `view`, `poll` or a handler is caught and a fallback UI is drawn until `Tx::recover_panic`).
  The app does not turn them on (a `catch_unwind` around every handler would sit in the
  measurements) and did not exercise them.
- What the app does (`crash.rs`): a `std::panic::set_hook` that runs the previous hook (the
  message on stderr), skips the thread named `main`, and posts a `Report` (thread, message,
  location) with `AppHandle::update`; `State::show_crash` stores it and the main window shows the
  banner `A background task (rune-task) failed: <message>` with a Dismiss button on every route
  (`role="alert"`, so a screen reader announces it). The report is also appended to
  `<temp>/battle-rune/crash.log`. No minidump or backtrace file is written.
- `panic-bg`: a task spawned with `rune::task::spawn` panics on purpose; `error_visible_ms` is the
  spawn to the presented frame with the banner (35.3 to 35.8 ms in three single runs on a 60 Hz
  display, event driven so no heartbeat frame is in it); `ui_alive` is true when 10 more frames are
  presented afterwards (a heartbeat drives them; they arrived at 16.67 ms each); `error_shown` is
  the banner being in the state the frame was built from.

## Collapsible sidebar

Verdict: **done; Rune-kit has the widget but it did not fit, so the pane is hand-built from
Rune's layout.** Checked by unit tests (`Pane`), headless UI tests (button and name, collapsed
width 0, route and selection kept, drag to resize and below 120 px to collapse, start collapsed),
light and dark screenshots, and the `sidebar-toggle` scenario through `scripts/bench-scenario.sh`.

- Rune-kit's `SplitView` is "a resizable, collapsible sidebar" with a `SidebarToggle`, grips that
  collapse below half the minimum width, `PaneState` and `PaneMotion` springs, and Reduce Motion
  snapping. It also brings a 48 px title band and a rounded card around the main pane, so the 40 px
  titlebar with the search box that the spec asks for would have been rebuilt around it. The app
  keeps its own titlebar and uses the same ideas with `sidebar.rs` (about 150 lines with tests).
- Toggle: a 28 px button right of the traffic lights (the glyph is drawn from two rectangles;
  Rune-kit's icon set was not used), named and with a tooltip `Hide Sidebar` or `Show Sidebar`
  through `El::help`; View > Hide Sidebar / Show Sidebar (Ctrl+Cmd+S, rebindable as
  `toggle_sidebar` in `--keymap`), rebuilt with the state like the other dynamic menu items.
- Divider: a 9 px grip (`El::on_drag`, `Cursor::ResizeColumn`) over the 1 px line; the width
  follows the pointer with no animation, is at most 360 px, and a drag below 120 px collapses the
  pane (the width is kept for the next open). Collapsed, the grip stays at the window's left edge
  so the pane can be dragged open again.
- Width and animation: `w(shown)` on a clipped wrapper around a fixed-width inner column (the rows
  slide instead of squashing). Rune animates a layout change on the curve a handler names, so the
  toggle calls `Tx::motion_curve(Curve::tween(0.2, Easing::cubic(0.2, 0.0, 0.0, 1.0)))`, the
  `normal_ms` and easing of the theme's motion tokens (the numbers are constants in `sidebar.rs`,
  the theme files' `motion` keys are not read yet). Under Reduce Motion (`Cx::is_reduced_motion`,
  stored by the view for the handler) it calls `Tx::instant()` instead.
- State: `State::sidebar` (open, width) lives next to the router, so routes and child windows do
  not touch it; the selected row is the route, so it stays selected. `--sidebar=collapsed` starts
  collapsed.
- `sidebar-toggle`: ten toggles through `State::toggle_sidebar`, each timed to the first presented
  frame whose sidebar width (read from the pane's `on_layout` hook when the frame was built)
  differs from the width before, then waited out until a frame shows the final width, 150 ms
  apart. Heartbeat on (adds up to a frame, KI-004). One run on a 60 Hz display: p50 56.3 ms,
  frame p50 16.67 ms, p99 16.67 ms, no dropped frames. Not a benchmark result.

## Scrollbars

Verdict: **built in (Rune-kit's `ScrollBar`); two places needed work in the app.** Applied to the
data grid (vertical and horizontal), the sidebar, the editor (both tabs, horizontal on the code
tab), the images grid, the layout demo (new scroll viewport) and the About credits; Markdown, CSV
and terminal views do not exist yet. Checked by tests (every viewport has its bar wrapper, the grid
scrolls sideways only when it does not fit) and by a screenshot with the bar forced visible.

- What the kit does (`rune-kit/src/scroll_bar.rs`, documented there): a bar over the viewport's end
  edge (or the bottom edge, `scroll_bars_xy` for both axes, leaving the corner clear) that follows
  the system "Show scroll bars" setting (`rune::system_scroll_bars`: shown always under Always or
  Automatic with a mouse, an overlay that fades after scrolling otherwise), drags by the thumb,
  pages toward a press on the track (jumps there under the "Click in the scroll bar to" setting;
  Option-click does the other), widens the thumb under the pointer (6 to 10 points), glides the
  thumb when content changes, scrolls with a wheel over the bar and mirrors for right to left.
  Everything runs through live values, so scrolling never rebuilds the view.
- What the app sets (`theme::scrollbar`): `ScrollBarStyle::from_kit` with the thumb in `text_muted`
  at 50% and 80% under the pointer, and `min_thumb(24.0)`; the theme file has no scrollbar keys
  at this commit, so the colors derive from existing tokens as docs/design.md says.
- Data grid: `Table::scroll_bar_styled` takes the style; `scroll_wide(true)` adds horizontal
  scrolling but then every column keeps its minimum width and the flexible one no longer fills the
  page (a screenshot showed a gap on the right and a truncated date), so the app turns it on only
  when the page is narrower than the sum of the minimums (746 px, the date column's minimum raised
  from 140 to 176 so a date fits).
- Sidebar: `Sidebar::build` has its own scroll viewport and no option for a bar, so the list is
  built by the app the way the kit builds it (a `focus_group` whose selection follows focus) in a
  viewport with the bar (KI-103). Tab, Up and Down behave as before (tests).
- Editor: `CodeEditor::scroll_bar_styled` and `TextArea::scroll_bar_styled`; the code tab shows the
  horizontal bar for long lines (no wrap). Images and layout demo: the viewport is wrapped with the
  trait method `scroll_bar_styled`. The credits list is a focusable viewport with padding and a
  fill; the wrapper keeps them.
- Not checked (KI-104): the three System Settings states of "Show scroll bars", a real thumb drag
  and track click, Option-click, and the horizontal bar on screen (the screenshot showed the
  vertical thumb at its 24 px minimum on 100,000 rows).

## Themes

Verdict: **partial.** Runtime-swappable tokens, View > Theme, a theme file with reload, the system
accent and the OS contrast setting all work in the app. The pieces Rune supplies are the accent
(`Cx::accent`), the contrast flag (`Cx::system_increased_contrast`) and `Tx::set_color_scheme`; the
token model, the file loader and the watcher are app code. Rune ships no theme system for apps
(`rune-kit` takes a `Kit`, not design tokens), so the app maps its tokens onto one.

- Tokens: `theme.rs` parses `assets/themes/{light,dark,high-contrast}.json` (embedded) and any
  `--theme-file` into `Tokens` behind an `Arc` (`Theme`). `State` holds `theme: ThemeChoice`,
  `file_theme: Option<Theme>` and `theme_gen`; every view calls `theme_for(s, cx)`, so a change of
  state repaints the main window and all children (`SharedWindowSpec` windows read the same state).
  A broken file is an error (exit 2 at start, a stderr line and the previous tokens on reload),
  never a panic.
- View > Theme: a `Theme` submenu with System, Light, Dark, High Contrast. Rune's `MenuItem` has a
  checkmark but no radio style, so the checked item is the current choice (none is checked while a
  theme file is active). `set_theme` also calls `Tx::set_color_scheme` so the native chrome
  follows light or dark (High Contrast is dark). "Toggle Dark Mode" and Cmd+K Cmd+T now go through
  the same path.
- System accent: tokens with `accent: "system"` use `Cx::accent()`, which Rune reads from
  `NSColor.controlAccentColor`, "kept up to date while a window is open" (`platform/accent.rs`), so
  there is no polling in the app. High Contrast has a fixed accent. A live change in System
  Settings was not made by hand (KI-073).
- Increase Contrast: with System selected, `Cx::system_increased_contrast()` selects the High
  Contrast tokens (tested with `resolve_theme(_, true)`); an explicit choice wins. Not toggled by
  hand (KI-073).
- Sidebar and grid: `theme::kit(tokens, accent)` fills the fields of `Kit::neutral` that the
  sidebar and `Table` read (page, layers, text, icon, border, hover, pressed as the selection
  fill, danger, type size), so rune-kit widgets follow the tokens without per-widget overrides.
  Controls built by the app read the tokens directly.
- `--theme-file`: `theme_file.rs` watches the file's directory with `notify` (FSEvents) and posts
  the parsed tokens with `AppHandle::update`. Rune has no file watcher of its own. A half-written
  file fails to parse and is skipped; the next event retries.
- Native menus and title bars follow light or dark only, not the tokens (a Rune and macOS limit).
- `theme-switch` scenario: opens the five children one at a time, then 20 switches (light and dark
  alternating) through `State::set_theme`, each timed to the last of the six windows presenting a
  frame drawn after the change (per-window `FrameEncoded` and `FramePresented` hooks keyed by
  window), then `file_load_ms` (read and parse) and `file_visible_ms` (rewrite, watcher, repaint).
  Event driven, so `frame_ms_*` are null (KI-004). Single runs on the dev machine (60 Hz, shared
  with other builds): switch p50 about 39.6 ms (2.4 frames, nearly constant because the trigger
  and the display refresh stay in phase), file load 0.3 ms, file visible 30 to 50 ms. These are
  not benchmark results.
- Covered windows: Rune does not draw a window another window covers, so a scenario that waits for
  presented frames stalls until it is uncovered (3 of 12 local runs sat idle for 16 to 20 s while
  other apps were in front; one of them hit the 90 s limit). This also explains the failed first
  `routes` run noted under Routing: `fail()` printed its JSON to stdout and exited 1 with nothing on
  stderr. `fail` now also writes the message to stderr (KI-074).

## File processing

The Files page (`files.rs`, `bench_files.rs`) is the sidebar's Files route; File > Open File…
(Opt+Cmd+O) shows a dialog, and a `.csv`, `.md` or `.markdown` file dropped anywhere on the main
window opens too (`El::on_drop_files` on the root, `accepts_extensions`).

- **CSV: Rune-kit `Table`**, 12 columns from the file's header, 100,000 rows, virtualized rows,
  sticky header, sort arrows, resizable columns, `scroll_wide` with bars on both axes. The app wrote
  the parsing (`csv` 1, RFC 4180 with quotes, doubled quotes and embedded newlines), the column
  widths and alignment (from the first 200 rows; a column of numbers is right-aligned) and the sort.
- **Parsing off the UI thread, with progress and Cancel.** `rune::task::spawn` reads the file and
  parses it in chunks of 4,096 rows; each chunk goes back with `AppHandle::update` and is appended
  to the table (the first rows are on screen while the rest still parse). The progress bar is the
  byte position of the reader. Cancel sets an `AtomicBool` the worker checks per row and bumps a
  sequence number, so a late answer is dropped. A new load (or a watcher reload) cancels the old one
  the same way.
- **Sort.** A header click runs `State::files_sort`: a task thread parses the key column to `f64`
  (numeric columns) or compares strings and returns an index order; the table maps row `i` to the
  file row through it, as the Home grid does.
- **Encoding.** A UTF-8 BOM is stripped before the CSV reader sees it; invalid bytes become U+FFFD
  per field (`String::from_utf8_lossy`) and the status line says "Invalid bytes replaced".
- **Markdown: Rune-kit `Markdown`** (feature `markdown`, pulldown-cmark 0.13 inside): headings,
  nested and task lists, GFM tables, fenced code highlighted by Rune's own lexers (`syntax`), links
  (`on_link_tx` opens the browser), emphasis, strikethrough, quotes and local images. No second
  Markdown crate and no syntect. Images are `ImageCache::file` handles created when the file is
  opened (the cache holds weak handles, so the state keeps them alive) and given to the widget with
  `Markdown::images`.
- **What Rune-kit's Markdown cannot do.** It parses on the UI thread: its parse cache is thread
  local (`Rc`), so there is no way to hand it a document parsed elsewhere. The task thread parses
  once itself with `rune_kit::markdown::parse` for the block count and the image list, then the
  widget parses again at the first build. It also builds the whole document as one element tree
  (nothing is virtualized), see KI-111.
- **Watch** (`notify` 9, FSEvents): the switch watches the file's folder (not the file, an editor
  that saves by renaming a new file over the old one replaces the inode) and filters events by file
  name; each event restarts a full read and parse (older reads still running are dropped), no
  debounce. A half-written file that fails to parse shows the error state until the next event.
- **Scenarios** (single runs on the dev machine, 60 Hz, not benchmark results): `csv-load` parse
  done 55.7 ms, first rows visible 65.6 ms, all rows visible 115.6 ms, RSS 108 to 214 MB; `csv-sort`
  (score, 100,000 rows) sort done 12.3 ms, visible 72.9 ms; `md-load` (1 MB, 6,430 blocks, 173
  images) parse done 34 ms but first visible 656 ms (the widget parse and the tree build) and RSS
  108 to 789 MB; `md-scroll` at 2,000 px/s over an 815,317 px tall tree: frame p50 117 ms, 43 of 44
  frames dropped (about 9 frames per second); `file-watch` 20 atomic rewrites: write to watcher
  event 12.2 ms p50, to parsed 12.5 ms, to the presented frame 56 ms p50 (57.7 ms max; the same Rune
  presentation latency as KI-004).
- `md-scroll` does not use the heartbeat (the view is not rebuilt per frame; the driver asks for
  each frame itself): with the heartbeat the numbers were the same (p50 117 ms), so the cost is
  layout and paint of the big tree, not rebuilding the widget.
- Tests: 9 in `files.rs` (quoted CSV, BOM, invalid bytes, sort order, Markdown counts, refused type,
  cancel, reload on change, the fixtures) and 3 headless UI tests (open and sort, drop on the
  window, empty and error states). The watcher itself needs `AppHandle::update`, which the headless
  runtime does not drain (KI-021), so the reload is tested through `files_changed`.
- Screenshots: `--state=files-csv` (sorted by `score`) and `--state=files-md`, light and dark.

## Charts and dynamic visualization

The Charts window (View > Charts, `charts.rs`) and the Trend column of the data grid draw with
Rune's own drawing API: `canvas_with` (a closure that returns a `Shape` for the laid-out size, run
at paint and cached per size) and `Shape::stroke`, `rect`, `rounded_rect` and `stroke_with`. Colors
come from the theme tokens (accent, then success, warning and danger). Rune-kit's `LineChart` and
`BarChart` exist (hover guide and readout, themed) and were not used, so the numbers measure the
framework; their cost for the same data was not measured.

- **Live line chart.** Four series of 10,000 points as four `Shape::stroke` polylines (round
  joints), rebuilt from a shared `Rc<RefCell<Vec<VecDeque<f32>>>>` at every paint; `poll` appends
  the rows of `metrics` after the first 10,000 at 60 points per second per series and drops the
  oldest. No decimation. Frames come from `Tx::wake_after(Duration::ZERO)` in `poll` while the
  window is open.
- **Bar chart.** Item counts per category (`SELECT category, COUNT(*)`), one `canvas_with` bar per
  row. Rune-kit's `BarChart` has no animation, so the grow animation is the app's: from the heights
  on screen to the new counts over the `slow_ms` token with the token's easing (`motion.rs`, the
  same cubic Bezier Rune's tweens use); Reduce Motion (`Cx::is_reduced_motion`) jumps to the end.
  The Reload button, and the first load, start it.
- **Scatter.** 100,000 `Shape::rect` ops of 2 pt, only the points inside the view. Hover: nearest
  point within 8 pt (brute force over the 100,000 points on each pointer move), a ring and a
  tooltip (`El::absolute`). Pan: two-finger scroll (`on_wheel`) and drag (`on_drag`). Zoom: trackpad
  pinch (`on_magnify`, which also carries Ctrl + wheel), about the pointer, 1x to 64x; Reset View.
  Rune is the only one of the three frameworks with a pinch event.
- **Sparklines.** Trend column of the Home grid: a `canvas_with` of 32 points of series `id % 4`
  from `t = id % 19968`, built only for the rows on screen (the grid is virtualized). `metrics`
  loads on a task thread at startup (about 30 ms of background work); `points` loads when the
  charts first show. The new column took 100 px, so the narrowest Created column is now 150 px
  (it was 176) to keep the grid from scrolling sideways at 1024 px.
- **Scenarios** (single runs on the dev machine, 60 Hz, not benchmark results). `chart-stream`
  shows the live chart alone in the main window: over 60 s, 3,500 frames, frame p50 16.67 ms, p95
  16.67 ms, p99 33.33 ms, 15 dropped, 29% of a core, RSS 153.6 MB at the start and +0.3 MB at the
  end. `chart-interact` shows the scatter alone: hover to the presented frame p50 39.6 ms, p95 52.4
  ms, max 57 ms (the same Rune presentation latency as KI-004; each hover rebuilds the view and the
  100,000-rect shape); pan then zoom at 4x for 2 s ran at 16.67 ms p99 16.7 ms with 0 dropped and
  16% of a core (at 4x about a sixteenth of the points are drawn; the zoom starts there so a pan has
  room). RSS is 566 MB before the first probe and 767 MB after the 100: drawing the 100,000 rects
  costs about 400 MB of memory, cause not traced (KI-121).
- Rune has `live_scale` and `live_offset` (a camera that pans and zooms a shape without relaying out
  or re-running the view, `rune/examples/canvas_input.rs`). The bench does not use it: the other two
  frameworks have to redraw the visible points on each pan and zoom step, and the comparison asks
  for the same work. It would make a pan nearly free at the cost of scaling the 2 pt dots.
- Rune cannot inject a pointer event (KI-085), so a probe calls the hover handler with the screen
  position of a data point, and pan and zoom call `pan` and `zoom_about` once per frame.
- Tests: 7 state tests in `charts.rs` (tables load, streaming appends and drops, zoom keeps the
  point under the pointer, hit testing, bars and Reduce Motion, sparkline bounds, missing tables)
  and 2 headless UI tests (scatter and tooltip, the grid's Trend column).

## Embedded terminal

The Terminal window (View > Terminal, Ctrl+Backquote; `terminal.rs`, `terminal_ui.rs`) runs the
user's login shell through `rio-vt` 0.6.0 (default features: PTY, reader thread) with the shared
key and mouse encoder (`term_input.rs`, copied unchanged, `make check-shared` passes). Obel Mono 13
px on a 17 px line, 10,000 lines of scrollback.

- **Rune ships the grid.** `rune::grid(cols, cell_w, cell_h, rows)` paints `Rc<GridRow>` rows: a
  line of styled spans (`Span`: color, weight, italic, underline), wide cells pinned to their column
  (`GridRow::cell`), background and selection runs (`GridRow::fill`) and a vector layer; a row is
  shaped once and drawn again from what it drew while the app hands back the same `Rc`, and the
  element is a `terminal` for accessibility (one text line per row, `grid_caret` for the cursor). So
  dirty-row drawing is the framework's own: the app keeps a `Vec<Rc<GridRow>>`, rebuilds the rows
  `Row::dirty` names (a test checks that an untouched row is the same `Rc` after typing) and nothing
  else. The cursor is a one-cell fill (block only), the selection a fill over the cells.
- **Wake-up.** The reader thread's listener sets an `AtomicBool` and calls the `Waker` that
  `AppSpec::setup` hands over; `poll` (every frame) checks `damaged()`, refreshes (clearing
  `damage_event_in_flight`) and rebuilds the dirty rows. Nothing waits on a timer.
- **Cell size.** Rune has no text measuring call, so the cell width is the most common `hmtx`
  advance of the embedded Obel Mono file read from its tables (`mono_advance`, about 25 lines, 7.8
  px at 13 px); rows and columns follow `Cx::window_size`, and a change goes to `Term::resize`
  (reflow) from `poll`.
- **Input.** The focused `terminal` element's `on_key` maps Rune keys to the encoder (text, Ctrl and
  Alt letters, arrows with application-cursor mode, Home, End, paging, function keys, Shift+PageUp
  and PageDown scroll the scrollback); Cmd+C copies the selection (`Tx::copy`), Cmd+V arrives
  through `El::on_paste` and is bracketed when the program asked. IME: the caret element has
  `ime_cursor()`, `ime_option_as_alt(true)` (Option is Meta) and `ImePurpose::Terminal`, and
  `on_ime` writes a commit to the PTY; the preedit text is not drawn. Mouse: `on_drag` selects
  (double click selects a word) unless the program turned mouse reporting on, then the encoder's
  press, drag and release go out; `on_wheel` scrolls the scrollback (the wheel is not reported to
  the program).
- **Scroll bar.** Rune-kit's `ScrollBar` wraps a scroll container, and the terminal scrolls inside
  the engine (`display_offset`), so the bar is hand-drawn (thumb length from lines over history,
  drag to scroll; no fade or hover widening). Recorded in KI-126.
- **Scenarios** (single runs on the dev machine, 60 Hz, not benchmark results): `term-flood` (10 MB
  `cat`) drain done 97 ms, first frame with the final screen 145 ms, 84% of a core, peak RSS 141 MB;
  `term-echo` (100 keys through `Tx::send_key`) key to glyph p50 56.0 ms, p95 57.6 ms, p99 58.0 ms;
  `term-resize` (10,000 scrollback lines, 102 to 61 columns) reflow 11.4 ms, call done 11.6 ms,
  visible 43 ms, RSS 136 MB with the scrollback full. The echo and resize visible times carry Rune's
  usual 2 to 3 frames of presentation latency (KI-004).
- Tests: 6 engine tests in `terminal.rs` (attributes and wide characters, dirty rows, echo,
  selection and scrollback, reflow, exit, the login shell), 5 in `terminal_ui.rs` and `tests.rs`
  (the grid element on screen, typing and paste with unchanged rows reused, resize reflow, key
  bytes, the accelerator, the font advance).

## Web view embedding

Rune has no web view (no `wry` or WebView in any of its crates), so the Web View window (View > Web
View, Cmd+Shift+W; `web.rs`, `web_ui.rs`) uses `wry` 0.58, as the other apps do. It is **embedded in
the native layout**, not a separate window.

- **How it is embedded.** `WindowHandle::with_raw_handle` lends the window's raw handle for the
  length of a call, and wry's `WebViewBuilder::build_as_child` takes the content `NSView` from it (a
  `WKWebView` added as a child view). The app's own `objc2` code only raises the view's layer (see
  Layout), and there is no window lookup by title, which the other two apps needed. The handle comes
  from `SharedWindowSpec`'s return value (the Web View window) or from the main window's `on_ready`
  (the scenario).
- **Layout.** A Rune toolbar (Back, Forward, Reload, the address, the page's report) sits above an
  empty element; the view's bounds are that element's area, written by the view from
  `Cx::window_size` and the known toolbar height (not read back from the layout) and applied in
  `poll`. The native view is above Rune's Metal surface, so Rune cannot draw over it (a Rune popup
  over that area would be hidden by it; not exercised). Since `7db41ec` Rune's content layer has
  `zPosition` 1, so the app raises the web view's layer to 2 (`raise_layer`); without that the page
  loads but the window stays blank (KI-158).
- **Messages.** Rust to JS: `evaluate_script` shows a banner in the page. JS to Rust:
  `window.ipc.postMessage` reports `navigator.userAgent` and the WebGL renderer string; the toolbar
  shows `WebGL: <renderer>`. Both directions came back true on `https://browserleaks.com/webgl`
  (renderer "Apple GPU"). The page is untrusted: messages are capped at 4 KiB, parsed strictly and
  control characters removed; only `http(s)` and `about:blank` navigations are allowed
  (`with_navigation_handler`).
- **Events.** wry's page-load, navigation and IPC handlers run on the main thread; they push to a
  channel and call the `Waker`, and `poll` takes them (no `AppHandle::update` needed).
- **Scenario** (single runs, needs the internet, 60 Hz): `webview` in the main window, load event
  1.07 to 2.41 s after the request (cache state), process count 2 to 5 (the app and WebKit's
  helpers, counted by name across the machine, one was already running), app RSS 121.6 to 141.7 MB
  plus 126.8 MB in the helpers, and the native UI drew 62 frames over the load with p50 16.67 ms,
  p99 66.67 ms and 2 dropped.
- **WebGL/GPU.** WebGL 1 and 2 are supported in the view (the page's own report).
- Cookies and storage: the default `WKWebView` data store, shared by every view of the app; not
  tested.
- Tests: the message parser and the URL filter (`web.rs`), and a headless test of the toolbar and
  the area (`tests.rs`). The view itself needs a native window, so it is covered by the scenario and
  the screenshot state.

## Single instance and deep links

`rune::single_instance` and `App::on_open_url` do the work (`deep_link.rs`); the app adds the link
format.

- **Single instance.** `rune::single_instance("dev.battle.rune")` runs before any window opens (only
  in the real app: scenarios and screenshot states skip it so they run beside it). A process started
  from a bundle gets this from Launch Services; an unbundled executable (a `target/release` build)
  claims a per-user socket in `/tmp/rune-<uid>` (mode 0700), and a later launch sends its links
  there and exits (`vendor/rune/crates/rune/src/open_url/instance.rs` module doc). Checked here,
  unbundled: with the app running, `rune-bench battle-rune://row/12` exited 0 at once, only one
  process stayed, and the first window showed `/item/12`; a launch without a link also exited 0 and
  left one process (Rune's default `on_reopen` brings the window forward; the focus itself was not
  seen).

- **Deep links.** `battle-rune://row/<id>` opens the row's page and `battle-rune://route/<path>`
  goes to a route (`battle-rune://route/data`, `battle-rune://route/item/7`); a bad link sets the
  notice "Could not open the link." and goes nowhere. `rune::url_schemes(["battle-rune"])` says
  which launch arguments are links, so a flag is never taken for one; the CLI skips `battle-rune://`
  arguments.

- **Scheme.** The scheme is `battle-<key>`, here `battle-rune`; plain `battle://` is no longer
  handled (a link with it is refused with a warning in the log). The checks and the table below ran
  with the old name; on 2026-12-06 `open -a <bundle> battle-rune://row/12` and
  `battle-rune://route/settings` opened `/item/12` and `/settings` with the app running and not
  running.

- **What needs the bundle.** `App::on_open_url` gets links from the system only when the app is
  bundled with `CFBundleURLTypes` in `Info.plist`; `scripts/package-macos.sh` writes it, so the
  app never calls `register_url_scheme`.

- **From the installed bundle** (`scripts/package-macos.sh --out=results/tmp/phase3/rune`, always
  `open -a <path>`; app stderr shows the route after each event; 2026-12-05):

  | Case                                | Cold (app not running) | Warm (running)                  |
  | ----------------------------------- | ---------------------- | ------------------------------- |
  | `battle-rune://row/12`              | `/item/12`             | `/item/12`                      |
  | `battle-rune://route/files`         | `/files`               | `/files`                        |
  | `data.csv` (`open -a <app> <file>`) | `/files`, loaded       | `/files`                        |
  | `doc.md`                            | not run cold           | `/files`, rendered (screenshot) |
  | second launch, `open -n -a <app>`   | n/a                    | exits at once, one process left |

  Launch Services delivers links and files to `on_open_url` and `on_open_files`, including the
  ones that launched the app. `on_open_files` was not wired before: the file types were declared
  in the bundle but nothing handled the event, so a CSV opened the app and showed nothing. It now
  opens CSV and Markdown on the Files page and imports `.json` (`deep_link::open_files`).

- **Single instance on macOS.** `rune::single_instance` returns true for a bundled process and
  leaves the rest to Launch Services (`open_url/instance.rs`, "macOS keeps one process per app
  bundle itself"). `open -n` bypasses Launch Services, so the second process opened its own window
  (two PIDs). The app adds `platform::activate_other_instance`: a bundled process looks for
  another `NSRunningApplication` with `dev.battle.rune`, activates it and exits. The second launch
  printed only `PID=` and exited; System Events reported the first process frontmost afterwards
  (it was probably frontmost already, so the raise itself was not told apart). A link or file given
  to the `-n` process is lost: it is not forwarded to the first one.

- Tests: the link parser (every shape accepted and refused) and a headless test that a row link, a
  route link and a bad link move the router (`deep_link.rs`).

## Dock and autostart

`dock.rs`, with Rune's own calls for all three.

- **Dock badge.** `WindowHandle::set_taskbar(Taskbar::new().badge(n, ..))` on the main window: on
  macOS it sets `NSDockTile.badgeLabel` (summed over the app's windows). The app sets it from `poll`
  when the number of open child windows changes. Read back through System Events: with one child
  open the Dock tile's `AXStatusLabel` was `1`.
- **Dock menu.** `rune::set_jump_list(JumpList::new().task(JumpItem::new("Open Window", ..)))`
  becomes the Dock icon's menu on macOS (the app's own menus put nothing there); a pick arrives as
  the link the entry carries, `battle-rune://action/open-window`, through `App::on_open_url`, so it
  shares the deep link path of item 9. Set once the window is ready. The menu was not opened and
  clicked (KI-131).
- **Launch at login.** `rune::login_item_status()` and `rune::set_login_item(bool)` (blocking, so
  they run on a task thread); the Settings page and window show a `Switch` and the status as a
  sentence. Unbundled, macOS reports `NotFound` (no service registration to make), so the switch is
  disabled with "Needs the installed app". With a bundle Rune registers through the login-items
  service (`SMAppService`), which may answer `RequiresApproval` until the person agrees in System
  Settings; not exercised.
- Tests: the badge count, the status text and which states allow the switch (`dock.rs`); a headless
  test of the switch against Rune's in-memory login item, and one that Settings has the row. A unit
  test outside a runtime would talk to the real system, so the switch test uses `Runtime`.

## Secure storage

Rune has no secret store, so `secure.rs` uses `security-framework` 3 (`set_generic_password`,
`get_generic_password`, `delete_generic_password`), as cpui does; macOS only here (Credential
Manager and the Secret Service are not wired).

- Settings has an "API token" row: Save Token stores a dummy token (`dev.battle.rune` / `api-token`)
  in the login keychain and reads it back, the row shows `Stored in the Keychain (••••9c21)` (the
  last four characters only), Remove Token deletes it (a missing item is not an error,
  errSecItemNotFound).
- The calls block, and the Keychain can ask the person to allow access, so they run on a task thread
  and report back with `AppHandle::update`.
- Unbundled and unsigned, the app wrote and read its own item without a prompt here (the real round
  trip runs with `cargo test --release -- --ignored real_keychain`, under another service name, and
  cleans up). A bundled, signed app and another process reading the item were not tried.
- Tests: the mask, the save, read back and remove sequence against an in-memory store, and a
  headless UI test that clicks Save Token and Remove Token. `State` starts with the real Keychain in
  the app and a map in tests, so no test touches the real one by accident.

### Tray menu Options submenu (gap)

design.md groups Hide from Dock and Keep Running When Closed in an "Options" submenu. At
`7b09698` Rune's `TrayItem` (`crates/rune/src/tray.rs:43-53`, `#[non_exhaustive]`) has three kinds,
`Action`, `Check` and `Separator`, and the macOS `build_menu` (`tray/macos.rs:428`) builds a flat
`NSMenu` from them; the only "submenu" in `tray.rs` is the root of the Linux dbusmenu. So the two
checkmarks stay in the main menu between two separators, in the same place (KI-148). The order is
covered by a unit test (`the_two_options_sit_between_separators_before_quit`); the menu itself was
not opened on screen, because System Events cannot read or open the status item menu.

### Menu bar while a window is open (tray-only)

An Accessory app has no menu bar, so a tray-only app is Regular while a window is open and
Accessory again when the last one closes. `State::sync_policy` (`app.rs`) compares
`dock_visible(hide_dock, open_window_count())` with the policy last applied and calls
`AppHandle::set_dock_icon`, then activates the app when it turns Regular. The count is the main
window (`main_shown`) plus the flags the app already keeps for each window and the children, so
no window registry was added; every window's `on_close` calls `sync_policy`, and so do `poll`,
`set_main_shown` and `set_hide_dock`. Each switch is logged with the window count. Verified by
unix id: `--tray-only` with the main window open has `background only` false and six menu bar
items; after File > Close Window it is true with the process alive; the tray item brings it back to
false; a second close goes back to true.

### Keep Running When Closed

The spec table (docs/test-app.md item 3) adds a regular-mode row where closing the main window
keeps the app. It reuses the tray-only wiring: the app is always `keep_running()`, and
`quits_when_main_closes(hide_dock, keep_running, already_quitting)` in `app.rs` decides whether
`on_close` calls `Tx::quit`. Cmd+Q and the app-menu Quit stay quits in regular mode
(`on_quit_request_with_reason` defers only for tray-only); the tray Quit is `AppHandle::quit` and
bypasses both. The setting lives in `settings.rs` (`<data>/settings.json`, other keys kept, a
broken file reads as off and logs a warning) and is toggled from a tray check item and a Settings
switch. A click on the Dock icon goes through `App::on_reopen` (`app/hooks.rs`, macOS): Rune's
default already shows the window it hid last, so the hook only sets the Show/Hide label state.

Verified with System Events on the release binary (temp data and log folders): with `--keep-running`
and with the setting saved on, File > Close Window leaves the process alive and the tray item
brings the main window back, and the app-menu Quit exits; with no setting, or a broken
`settings.json` (warning in the log), Close Window exits. Ticking the Settings switch wrote
`{"keep_running": true}` and unticking wrote `false`. Not verified: a click on the Dock icon (the
automation permission for the Dock process was denied in this session, so `on_reopen` ran only
through Rune's documented path), and the tray menu's own check item (the status item menu is not
exposed to System Events). The Settings window grew from 420x260 to 420x440: the old height
already hid the API token row, and the new switch needed room.

## App folders and logging

Built in: `rune::dirs::AppDirs` (re-exported at `vendor/rune/crates/rune/src/lib.rs:474`, defined
in `rune-core/src/dirs.rs`). `AppDirs::new("dev.battle.rune")` returns `config()`, `data()`,
`cache()`, `state()` and `logs()`, plus `home()` and `downloads()`. On macOS data is
`~/Library/Application Support/<id>` and logs are `~/Library/Logs/<id>` (`dirs.rs:11-15`), with
Windows and XDG paths in the same table. `RUNE_DIRS_ROOT` moves every folder under one root
(`dirs.rs:35`), which is what the tests of an app would use; `rune::prefs::Prefs` honours it too.
Nothing is created: the writer makes the folder.

Not built in: a logger. Rune has no log file, level, or rotation, and its own crates do not emit
records through the `log` facade (no `log::` call in `crates/rune/src` outside a test file), so the
log only holds what the app writes. The bench app uses `shared/app_log.rs` (file logger for the
`log` crate, 5 MB rotation, `RUST_LOG`) and `AppDirs` as the `builtin` folders; `APP_DATA_DIR` and
`APP_LOG_DIR` still win. Rune's panic hook is the app's own (`crash.rs`); the shared hook chains
to it.

What the app wrote: `init_logging` in `main.rs` (about 25 lines), one `log_op` helper in `app.rs`,
and about 25 `log::` calls at the operation sites. Default folders: `battle.db` and
`editor/`, `images/`, `files/` come from the data folder when no flag is given (`main.rs`,
`editor::fixture_dir`). Help > "Show Log Folder" runs `open <dir>`; Rune has no reveal-in-Finder
call.

Verified on the release binary with `APP_DATA_DIR` and `APP_LOG_DIR` pointing at temp folders
(`make install-data APP=rune` first) and no `--db`: the grid showed 10,000 rows from `battle.db`,
`rune-bench.log` held the start line, `database:`, `db initial load: 10000 rows in 7.8 ms`,
window open, the quit request and the close, and Help > Show Log Folder opened Finder on the log
folder.

## Animation and micro-interactions

Rune's motion is declarative: an element property (`opacity`, `scale`, `rotate`, a layout size,
hover and press tracks, a presence `Transition`) animates when it changes, on the curve the element
names (`opacity_motion`, `scale_motion`, `frame_motion`, `hover_motion`, `press_motion`,
`transition_motion`) or on Rune's default spring. That makes docs/design.md "Motion" mostly a matter
of passing the theme's `motion` tokens (`motion.rs`: durations, the cubic Bezier, `press_scale`,
`tooltip_delay_ms`) to these calls. Reduce Motion is Rune's: it turns `press_scale` off, shortens
timed curves to a crossfade and lands layout and transform changes at once (`Cx::is_reduced_motion`
tells the app, which the bar chart checks for its own hand-made tween). Every animation is
interruptible (a change starts from the value on screen).

| Element (design.md)        | How                                                                                                                               | Status  |
| -------------------------- | --------------------------------------------------------------------------------------------------------------------------------- | ------- |
| Button hover and press     | `hover_motion`, `press_scale(press_scale)`, `press_brightness(0.92)`, `press_motion`, `fast_ms`                                   | done    |
| Disabled to enabled        | `opacity` 0.4 / 1.0 with `opacity_motion(fast_ms)`                                                                                | done    |
| Focus ring                 | Rune draws it with its own motion; there is no hook for a duration (`focus_ring` takes width, offset, color)                      | gap     |
| Checkbox, radio, toggle    | Rune-kit's `Switch` on `Kit.motion.control`, set to `fast_ms` (`theme::kit`); the knob slide is the kit's                         | partial |
| Grid row hover, selection  | Rune-kit's `Table` on `Kit.motion.hover` (`fast_ms`); the selection fill is the kit's                                             | partial |
| Sort arrow rotation        | The kit draws the arrow itself; no rotation hook                                                                                  | gap     |
| Sidebar selection          | One highlight element with `matched(..)` and `matched_motion(normal_ms)` flies to the new row                                     | done    |
| Sidebar collapse           | `Tx::motion_curve` on the token curve (`normal_ms`), none under Reduce Motion                                                     | done    |
| Tooltip                    | `help_delay(tooltip_delay_ms)`; the fade is Rune's tooltip, on `Kit.motion.overlay`                                               | partial |
| Error banner, crash banner | `Transition::offset(0, -8)` plus `opacity`, `transition_motion(normal_ms)`; `Tx::animated()` because a task, not input, brings it | done    |
| Progress bar               | `frame_motion(normal_ms)` on the fill; the indeterminate shimmer is not built                                                     | partial |
| Long-running button        | Rune-kit `Spinner` plus the loading text, accessible name unchanged (`busy_button`)                                               | done    |
| Child window open          | Content `opacity` 0 to 1 and `scale` 0.96 to 1 on `normal_ms`, started at the first presented frame (`Tx::animated()`)            | done    |
| Empty state to loaded rows | `Transition::opacity` on the grid, `transition_motion(normal_ms)`, `Tx::animated()` on the first rows                             | done    |

- **Cause rule.** Rune plays an entrance or a change only in a commit that input caused; a poll, a
  wake or a task result lands at once unless the handler calls `Tx::animated()`. Every row above
  that is driven by a task needed it, which is easy to forget (the banner did not slide until `poll`
  called it).
- **Child window open and `multiwindow`.** `open_ms_each` ends at the first presented frame, which
  is now the first frame of the fade (the content is transparent in it); the five windows read 89.6
  ms for the first and about 105 ms for the others (no number from before the animation was taken in
  this batch).
- **Cost.** The scenarios still pass `scripts/check-schema.sh` (`multiwindow`, `routes`,
  `sidebar-toggle`, `db-load`, `scroll`, `panic-bg`, `theme-switch`); `routes` warm p50 was 23 to 39
  ms and p95 73 to 123 ms over several runs on a busy machine, with and without the sidebar
  highlight flight, so no animation is blamed for it. A micro-animation that costs frames is not
  visible in these numbers.
- **Idle.** Separately, and not caused by this item: `idle` recorded about 60 presented frames per
  second and 10 to 17% of a core on the Home route; fixed (KI-133, see "Quick benchmark follow-up").
- Tests: the tokens reach the kit's motion, a busy button shows a spinner and keeps its name, the
  child view's content element, and (earlier) the bar chart's Reduce Motion jump. What a transition
  looks like frame by frame was not captured.

## Hot reload

Rune has hot reload: `hot` feature (`crates/rune/Cargo.toml:42`, `crates/rune/src/hot.rs`) backed by
Dioxus `dx` 0.7.10 and `subsecond`, driven by `rune dev` (`rune-cli`) or `scripts/rune-dev`. It
patches function bodies and `const` values in place and keeps state; signature, struct, static,
import or dependency edits restart the app; `rune dev --mode restart` is a watch-and-restart
fallback (`crates/rune/README.md:342-366`, `crates/rune-cli/README.md:19-22`).

Setup cost (measured): `cargo install dioxus-cli --version =0.7.10 --locked` plus
`cargo install --git ... rune-cli` (dx about 10 minutes while other builds ran, `rune-cli` under a
minute); two stanzas in the app's `Cargo.toml` (`[features] hot = ["rune/hot"]` and
`[profile.rune-hot]`, which `rune new` generates). `rune doctor` reports all green. The experiment
ran in a scratch copy so the bench `Cargo.toml` has no hot dependencies.

**Result: it does not build at the pinned rev.** `rune dev --mode hot --patch src/app.rs` fails
after about 2 minutes with `error[E0308]: mismatched types` in Rune itself,
`crates/rune/src/hot.rs:134` (`headless(&spec, state, ..)`: expected `S`, found `Box<S>`) and `:332`
(`runtime_for_configured(spec, state, ..)`: expected `Box<S>`, found `S`).
`cargo check --features hot` reproduces it without `dx`. The `hot` feature has no test or CI
coverage that caught this at `7b09698`; the same call still reads the same at the `dev` branch head
(`79d3e19`, 2026-12-04), which I did not compile.

Because live patching cannot build, the numbers are for the fallback, `rune dev --mode restart`:
saving a label change (`text("Rune Bench")` to `text("Rune Bench (edited)")`) to the restarted
window's first frame took **10.6 s** (dev-like `rune-hot` profile, incremental, one run by hand;
first build and launch about 2 min). Compare the release rebuild plus restart in the time-cost
table (a thin-LTO release build of the app crate took 47 s to 2 min 5 s in this session, depending
on what else was compiling). State does not survive a restart unless the app uses
`App::dev_state(save, restore)` (not tried). Edit-to-screen with true hot reload: not measurable
here. A changed color was not tried separately: the label edit already needs a rebuild in this mode.

Platform limits (docs): macOS and Linux use `dx`; on Windows `rune dev` falls back to restart by
default because stock `dx` 0.7.10 has patching bugs (`crates/rune-cli/README.md:22`).

## Embedded font startup cost

Release binary, `--exit-after-first-frame`, 3 warm-up runs then 15 runs each, median first frame:
209.2 ms with the embedded Allo and Obel Mono, 207.6 ms with `--no-embedded-fonts` (system fonts
only). The difference is inside the run-to-run spread (about 17 ms from min to max), so the
embedded fonts add no measurable startup cost. The binary carries Inter regardless (default
`embedded-fonts` feature), so the six font files add 1.58 MB on top.

## DX notes

Friction log from building `apps/rune-bench`. Times are rough, from file timestamps and shell
history; the other agents were compiling at the same time on this machine.

- **Setup, about 11 min to first window.** Writing `Cargo.toml` with the git dependency and the
  nine patch lines came straight from the research doc. `cargo fetch` waited on the package-cache
  lock held by another agent, then cloned the repo and downloaded about 400 crates (about 5 min).
  The first release build of the full tree (wgpu, winit, parley, accesskit, rusqlite, ureq) took
  2 min 15 s of wall time on a trivial `main`. The app crate alone takes 47 s to 2 min per release
  build (thin LTO, one codegen unit); `cargo check --release` is 1 to 30 s.
- **API discoverability: good, with an AI assistant.** The rustdoc is long and written for coding
  agents (`README` says so). Almost every call I wrote from the docs compiled on the first try:
  `App::headless_runtime`, `Latest`, `virtual_rows`, `Tray`, `MenuItem`, `SharedWindowSpec`. The
  errors I did hit were mine: `rusqlite` `u64: FromSql` not implemented (use `i64`), moving an `Arc`
  into the spawned closure (`E0382`), a `Keybind` string `"mod+,"` that does not parse because a
  comma separates alternatives (caught by my own test as `settings: mod+,`).
- **Wrong guesses and doc drift.** `App::tray` is in the README but does not exist. `Tx::minimize`
  silently does nothing for borderless macOS windows, so "frameless child with minimize" needs
  `Titlebar::controls(false)` instead of `borderless`. `Chrome::DEFAULT` puts content under the
  traffic lights for every window; my Fonts window overlapped them until I looked at a screenshot.
  None of this produced an error.
- **Architecture fit.** The model (one state `S`, `view: fn(&S, &mut Cx<S>) -> El`, handlers take
  `&mut S`) maps well onto the app. Friction: `view`, `poll`, `setup`, `on_key` are `fn` pointers,
  so anything the view needs lives in `S`; `AppSpec::init` is a `fn() -> S`, so the `AppHandle` had
  to come in through `App::init(closure)`. A view cannot write state, so the system appearance seen
  by the view is copied into a `Cell` for the menu code. Row handlers must not use the index, which
  I only followed for the context menu (id) and not for selection (index, reset on every rebuild).
- **Runtime messages are useful.** Debug builds print `a focusable text field has no name a screen
  reader can say (give it El::label ...)` and `first frame took 2866 ms (setup 2077 ms ...)`; the
  first led to a real fix (`.label("Search")`), the second was the first-run Gatekeeper scan. They
  go to stderr only in debug builds (`RUNE_A11Y_WARN=0` silences).
- **Rune draws only on change.** Good for idle CPU, but every scenario that wants frame times
  needs a heartbeat (`wake_after(ZERO)`) and a visible change per frame, or the frame is
  `Unchanged` and not reported as `Drawn`. I would not have found that without reading
  `FrameOutcome`.
- **Testing was the smoothest part.** The headless runtime ran all 14 tests first try except two
  that were my expectations (system appearance in the headless `Env` is dark; the `"mod+,"` parse).
  The gap is `AppHandle::update` not draining, which pushed three flows down to the `db` layer.
- **Native menu and tray APIs are better than expected**: custom items go into the system-built
  menus by name, `set_menu` updates checkmarks live, and the tray has a template-image flag. The
  cost is that I could only check them with System Events and screen captures.
- **Hot reload failed to build at the pinned rev** (see Hot reload): `dx` and `rune-cli` installed
  and `rune doctor` was green, then `error[E0308]: mismatched types` inside `rune` (`hot.rs:134`).
  About 25 min spent on installs, a scratch copy and two build attempts.
- **Docs claims verified against source:** the 9-line `[patch.crates-io]` block still matches
  `vendor/rune/Cargo.toml`; `rustc 1.100.1` builds Rune (no need for 1.99.1).
- **What I wrote by hand that other frameworks may not need:** list selection and keyboard
  navigation, chord sequences, the keymap file, the HTTP client and updater (no built-in), cancel
  flags for HTTP, the heartbeat for frame stats.
- **Batch A (KI-004, schema, tray, tray-only, About).**
  - Search latency (about 1.5 h): suspected a debounce, read `Latest` (none), instrumented request,
    take, encode and present with timestamps; the answer was the heartbeat plus the presented
    handler, not the app. Rune's docs for `FrameEncoded::presents_at` and the "urgent frame"
    calls are what made the gap visible.
  - Schema rewrite (about 1 h): mostly bookkeeping; `SharedWindowSpec::on_frame_presented` made
    per-child first-presented times easy. A `Tx`-taking driver cannot call `start_update_check`
    while `bench` is taken from state (a bug I wrote, caught by reading my own code).
  - Tray template (about 40 min): the framework was right; the evidence needed a wallpaper change
    and System Events, and an easy mistake was reading another app's tray icon as ours (all three
    apps share the same icon). Time lost: about 20 min.
  - Tray-only (about 1 h): the API is one call (`set_dock_icon`). Most of the time went to
    driving it: `click menu bar item` does not open Rune's tray menu (only secondary click does,
    and synthetic ones did not), so only the View menu path was automated.
  - About (about 1 h): `MenuItem::about` and `WindowOptions::resizable` did what the docs said.
    Surprises: the menu action's `Tx` targets the main window (Cmd+W closed the app), text clips
    instead of wrapping, and `raise()` does not focus.
  - AI-assistant fit: 0 invented APIs in this batch (all calls were read from source first);
    1 wrong assumption (`Tx` in menu actions targets the focused window).
  - Compiler errors: only `E0133` for an `objc2::msg_send!` outside `unsafe`, and a clippy
    `collapsible_if`; no confusing messages.
- **Data grid and design pass.**
  - Looking for a table (about 10 min): `rune` has none, `rune-kit` has `Table`; the README of the
    main crate does not mention it, I found it by listing `vendor/rune/crates`. Adding it was one
    git dependency line; the lock file grew by 14 lines.
  - Grid (about 1.5 h, most of it the data model change): `Table` matched the spec almost
    word for word (sticky header, sort, resize, zebra, keyboard). Mistake of mine: a Python
    edit script matched `/// The search box` in a doc comment and duplicated about 800 lines of
    `app.rs`; recovered by hand. A second one: a global search and replace turned `db_path` into
    a function that called itself, and every UI test hung inside `State::new`; found with a
    symbolized `sample` of the test binary (a stripped release build shows only addresses).
  - Design pass (about 2 h): labels, states and banners were plain code. `El::disabled`,
    `El::focus_ring` and `Cx::accent` made the disabled state and focus ring short. Not possible
    without hacks: vertical alignment in a single-line `text_input` (KI-064), translucent child
    panels (KI-020), an app-menu name that is not the process name (KI-061).
  - AI-assistant fit: 0 invented APIs; 2 self-inflicted edit bugs (above); 1 wrong assumption
    (that `Tx::open_file` returns a path synchronously: it takes a callback).
- **Routing (batch B, item 15).**
  - Looking for a router (about 5 min): none in `rune` or `rune-kit`; `Sidebar` and `SidebarRow`
    exist in `rune-kit/src/shell`. Found by listing the crate, not from the README.
  - Scroll restore (about 25 min): the grid's viewport is internal and `El::on_scroll_offset`
    cannot be attached to it. `Tx::read_layout` ("after its viewports' scrolling") on `viewport`
    and `rows` gave the offset; the key paths worked on the first try in a headless test.
  - Build (about 1 h in total): the app compiled on the first `cargo check`; the first
    `cargo test` passed all 28. Two things only a screenshot showed: `--route=/item/3` never
    loaded the row (the load ran on navigation, not at start), and a button in a column
    stretched to the full width (wrap it in a `row()`).
  - A failed first `bench-scenario.sh rune routes` run (status 1, empty stderr) did not repeat in a
    second run or by hand. Later found to be the 90 s scenario timeout while another window covered
    Rune's (a covered window draws nothing, KI-074); `fail()` now prints the reason on stderr.
  - AI-assistant fit: 0 invented APIs; all calls were read from source first.
- **Themes (batch B, item 17).**
  - Looking for a theme system (about 10 min): none for apps; `Kit` is the token schema of
    `rune-kit` and `Kit::neutral` is the only built-in. All fields are public, so overriding about
    30 of them from the app's tokens was the whole integration (`theme::kit`).
  - Build (about 1.5 h, one cargo build of 3.5 min to add `notify`): the refactor from a static
    `tokens(dark)` to an `Arc` in state compiled on the first try. `Cx::accent`,
    `system_increased_contrast` and `set_color_scheme` were found by grepping `cx.rs`, not from the
    README.
  - `theme-switch` (about 1 h): per-window "shown" marks needed `SharedWindowSpec::on_frame_encoded`
    and `on_frame_presented`, which exist, so the timing is the same method for six windows.
  - A headless test mutated `rt.state` and saw no repaint until `Runtime::invalidate()` (found in
    `runtime/frame.rs`); direct state writes outside a handler do not mark the state dirty.
  - Lost about 25 min to runs that stalled: the window was covered by another app and Rune does not
    draw covered windows (KI-074). It also explains the failed first `routes` run (KI-069 area):
    `fail()` wrote only to stdout.
  - AI-assistant fit: 0 invented APIs; 1 self-inflicted bug (a helper script opened a file for
    writing before reading it and emptied `rune.md`; restored from the git index).
- **Editor (batch B, item 1).**
  - Looking for editors (about 5 min): `rune-kit` already had `TextArea` and `CodeEditor`, and
    `rune-highlights` behind the `syntax` feature, which the app had turned off with
    `default-features = false`. Enabling it was one Cargo line and a 3.5 min rebuild.
  - Build (about 2 h): the widgets matched the spec on the first try; the time went into the
    scenarios. `Tx::send_key` goes to the window that runs the handler, so the typing runs live on
    the Editor route of the main window, not in the Editor window. Overlapping keys needed a
    per-frame record of what the view held (see Editor).
  - Mistake of mine: `run_step` returns true when the scenario finished, and I returned true for
    "state changed", which dropped the run after its first step (no error, the process just
    waited). Found by printing the stage.
  - `editor-type` at 10,000 lines is slow in `CodeEditor` (KI-084); I tried switching off the
    language, the gutter, the active line and bracket matching: highlighting is the largest part
    but the widget is slow without it too (single runs on a busy machine).
  - AI-assistant fit: 0 invented APIs; 2 self-inflicted bugs (the return value above; a
    `byte_of_line` off by one, caught by its test).
- **Layout (batch B, item 2).**
  - Looking for layout features (about 10 min): everything the demo needs is in `rune`: the grid
    with fractional tracks is `grid_columns` (found by grepping `el/layout/place.rs`; the
    `grid()` function in `el/grid.rs` is a terminal screen, not a layout grid), and RTL is
    `El::dir`.
  - Build (about 1.5 h): the demo compiled and looked right at the first screenshot, including
    RTL. The time went into the two scenarios: timing layout (no API, KI-090) and finding that
    live resizes carry almost no presented timestamps (KI-091).
  - Tests: a headless RTL check failed until the frames were stepped further, because layout
    changes animate.
  - AI-assistant fit: 0 invented APIs; 1 wrong assumption (`.p(...)` is `.padding(...)`, a compile
    error that named the fix).
- **Images (batch B, item 3).**
  - Looking for image support (about 10 min): `rune` already has `ImageCache` with decoder threads,
    `El::pixels_fit` and `El::virtual_grid`; none of them is in the README, I found them by
    listing `rune-image/src` and `el/virtual_rows.rs`. The first build compiled and the first
    screenshot was right.
  - Mistakes of mine: none in the app code; `images_poll` had to be in `poll` (a decode that ends
    between frames only shows when something polls, which the cache's waker does).
  - AI-assistant fit: 0 invented APIs.
- **Accessibility and IME (batch B, items 4 and 5).**
  - Looking for how to check accessibility (about 10 min): `Runtime::accessibility_json` was in
    `runtime/api/a11y.rs`; with it the checks are ordinary tests and nothing was missing from the
    tree (the labels from batch A held). Reading the real AX tree with System Events worked
    without Accessibility prompts for a process we launched ourselves.
  - IME (about 15 min): `Runtime::ime(Ime::Preedit/Commit)` is in the headless API; all three
    tests passed on the first run.
  - Only app change: tile labels in the Images window and the mixed-script line.
  - AI-assistant fit: 0 invented APIs; 1 test bug (`window_runtime` has no `poll`, so a decode
    test waited for ever until it called `images_poll` itself).
- **Clipboard, dialogs and notifications (batch B, items 6 to 8).**
  - Looking for the pieces (about 15 min): everything was in `rune` already except notifications,
    which are the separate `rune-notify` crate (found by listing `crates/`; the main README does
    not mention it). Adding it was one git dependency line at the same rev.
  - Dialogs (about 30 min): `Runtime::file_dialog` and `resolve_file_dialog` make them testable
    headless; that also closed the "dialog not exercised" note of KI-065. `MessageDialog` blocks
    (KI-098), so the confirm sits behind a function pointer.
  - Notifications unbundled: `available()` is false and `permission()` calls back at once with
    `Unavailable`; the first screenshot said "Checking…" because the start route never ran the
    permission read (fixed: `State::new` reads it for `--route=/settings`).
  - AI-assistant fit: 0 invented APIs; 2 compile errors from private helpers I called across
    modules (`base`, `row_by_id`) and a wrong enum variant name (`NotAsked` for `NotDetermined`),
    each named by rustc.
- **Crash handling (batch B, item 14).**
  - Looking for crash handling (about 10 min): `task::spawn` catches panics in its pool and prints
    through the hook; `recover_panics` exists for the UI thread. Reading `pool.rs` showed why a
    panicking task is silent, so the app hooks the panic instead of wrapping each task.
  - Build (about 40 min): the hook and the banner compiled and worked at once; the scenario's
    "banner on screen" mark reuses the rows-landed mark.
  - AI-assistant fit: 0 invented APIs.
- **Collapsible sidebar (item 15b).**
  - Checking rune-kit first (about 10 min): `SplitView` does it all, but around its own title
    band, so the pane is hand-built (see Collapsible sidebar). `Tx::motion_curve` made the 200 ms
    tween one line; layout animates by default.
  - Build (about 1 h): the first screenshot was right. Tab order gained the toggle button as the
    first stop (the accessibility test changed with it).
  - AI-assistant fit: 0 invented APIs.
- **Scrollbars (item 1d).**
  - Checking rune-kit first (about 10 min): `ScrollBar` does the whole spec, per its module docs.
    Two things resisted: `Sidebar::build` has no bar option (rebuilt the list, KI-103) and
    `Table::scroll_wide` changes how columns fill (a screenshot showed it; now conditional). It also
    moves the vertical viewport inside the table: `Tx::scroll_to_y` with the table's own key then
    scrolls nothing and reports nothing; the key path `<key>/viewport-scroll-area/viewport` works.
    Without a scroll, a sort keeps the row that was on top in view instead of the first row.
  - Build (about 1 h): five one-line additions and the sidebar and layout wrappers. The bar's thumb
    is not in the accessibility tree, so the tests check the `-scroll-area` wrappers instead.
  - AI-assistant fit: 0 invented APIs; 1 visual regression found only by a screenshot.
- **Files page (item 16).**
  - Checking rune-kit first (about 10 min): `Table`, `Markdown` and `Switch` exist, so the page is
    layout around them. `Markdown` needs the `markdown` feature (pulldown-cmark comes with it).
  - Build (about 1.5 h): the first CSV screenshot showed the id column cut to "325..." because the
    width came from the first 200 rows, where ids have 3 digits (fixed with a floor for numeric
    columns); `scenario_json` and the schema check passed the first time.
  - Found by reading source: `Markdown`'s parse cache is thread local, so "parse off the UI thread"
    is not possible with the widget (KI-111); `ImageCache` keeps weak handles, so images vanish
    unless the state holds them.
  - Mistake of mine: `file-watch` waited for `writes + 1` rows instead of `writes + 2`, so the first
    run timed out at 90 s with a clear message (the `fail()` path from KI-074 works).
  - AI-assistant fit: 0 invented APIs; 1 off-by-one in my own scenario.
- **Charts window (item 18).**
  - Checking rune-kit first (about 10 min): `LineChart` and `BarChart` exist and take a `Vec<f32>`
    per series, so they are the "rebuild the whole element" reference; the task asks for the drawing
    API, so the charts are `canvas_with` shapes.
  - Build (about 3 h): the scenario hung for 28 s with no output: `bench::step` treats `true` from a
    scenario driver as "finished" and drops the run, and I returned `true` for "state changed"
    (the right call is `Run::set_dirty`). A `RUNE_BENCH_TRACE` print of the stage found it in two
    runs. The first Charts screenshot also showed that all bars were the same: the seed table has
    12,500 items per category, so that is the data.
  - Found by reading source: `ShapeBuilder` caches the shape per size and scale, but only for the
    same element (a rebuilt view makes a new builder, so a hover redraws all 100,000 rects);
    `on_magnify` carries Ctrl + wheel as well as pinch (`MagnifyEvent::wheel`).
  - Mistake of mine: the Trend column pushed the grid past 823 px, so the grid started to scroll
    sideways at 1024 px and two existing tests failed; the minimum widths were adjusted.
  - AI-assistant fit: 2 invented methods (`El::p`, `El::relative`; fixed from the compiler errors).
- **Terminal window (item 19).**
  - Checking Rune first (about 10 min): `rune::grid` and `GridRow` are a terminal screen with
    dirty-row reuse, wide cells and accessibility built in, found only by grepping `GridRow` (not in
    the docs I read first); `El::ime_cursor`, `ime_option_as_alt` and `ImePurpose::Terminal` exist
    for exactly this. That removed the biggest piece of work.
  - Build (about 2.5 h): the first run panicked with `capacity overflow`, no backtrace (a stripped
    release binary): the cell width came out as 0 (the `.notdef` glyph and combining marks have a
    zero advance, so my "most common advance" was 0), the column count became `usize::MAX`, and
    `CrosswordsSize::new` tried to allocate it. A unit test on the advance found it in one run.
  - An event-driven scenario drew nothing on its own, so the engine never started: the view measures
    the window, and a view only runs when state changes (`Run::set_dirty` fixes it).
  - Found by reading source: `rune::Waker` is a plain `Arc<dyn Fn()>` (call it, `.wake()` is not a
    method); `Tx::send_key` reaches the focused element's `on_key`, so the echo scenario uses the
    keyboard's own path.
  - AI-assistant fit: 1 wrong method (`Waker::wake`), 1 wrong guess about a font table.
- **Web view (item 13).**
  - Checking Rune first (about 5 min): no web view anywhere in the vendored crates;
    `with_raw_handle` is the way in and it is documented in `window/handle.rs`.
  - Build (about 1 h): the first build compiled and the scenario passed on its first run: a wry
    child view needs only a `HasWindowHandle`, and Rune's `WindowHandle::with_raw_handle` passes one
    in. One real problem: the native window does not exist on the frame the window is requested, so
    the first `build_as_child` failed with "window is closed"; the app retries on the next frame
    until it works and only keeps wry's own errors.
  - AI-assistant fit: 0 invented APIs.
- **Single instance and deep link (item 9).**
  - Checking Rune first (about 5 min): `single_instance`, `url_schemes` and `on_open_url` cover it,
    and the module doc says what an unbundled process gets (the socket).
  - Build (about 30 min): the first end-to-end check passed. `parse_cli` rejects unknown arguments,
    so a `battle-rune://` argument needed an explicit skip.
  - AI-assistant fit: 0 invented APIs.
  - Packaging stage (about 40 min): links and `.csv`/`.md` opens from the bundle needed
    `App::on_open_files`, which was missing from the app, and the `open -n` case needed an
    `NSRunningApplication` check with two extra `objc2-app-kit` features (`NSRunningApplication`,
    `libc`: the first compile failed with "no method named `processIdentifier` found for reference
    `&Retained<NSRunningApplication>`" because that method is behind `libc`) and a direct
    `objc2-foundation` dependency. `update-install` took about 25 min: the scenario is windowless,
    so it runs in `main` before the event loop. Scripts do not rebuild a stale binary by default:
    `make update-e2e` ran the old release binary until `--build` was passed (cost one run).
  - AI-assistant fit: 0 invented APIs.
- **Dock and autostart (item 10).**
  - Checking Rune first (about 10 min): `set_taskbar` (Dock badge), `set_jump_list` (Dock menu,
    picks return as links) and `login_item` all exist; the docs say where each one stops on macOS.
  - Build (about 1 h): a first unit test of the login switch failed because outside a headless
    runtime `set_login_item` goes to the real system (it returned an error here, nothing was
    registered); the test moved into a `Runtime`, where Rune keeps the state in memory.
  - AI-assistant fit: 0 invented APIs.
- **Secure storage (item 11).**
  - Checking Rune first (about 5 min): nothing in any vendored crate, so `security-framework` (same
    crate as cpui, same version in the lock).
  - Build (about 40 min): a trait for the store so the UI test does not write to the real Keychain;
    the real round trip passed on the first run with no prompt.
  - AI-assistant fit: 0 invented APIs.
- **Animation (item 12).**
  - Checking Rune first (about 15 min): the `El` motion calls cover almost every row of the table;
    the docs say which commits animate (`Tx::animated`) and what Reduce Motion does to each.
  - Build (about 2.5 h, 1 h of it chasing idle frames): the unprompted-commit rule cost a round (a
    banner brought by a task appeared without sliding). The child test failed because an element at
    opacity 0 is not in the accessibility tree: the test's window is not a tracked child, so it
    shows at once.
  - Chasing `idle` (about 1 h): after the motion work `idle` recorded 300 frames in 5 s. Switching
    off, one at a time, the sidebar highlight, the buttons' motion, the Trend sparklines, the kit
    tokens, the tooltip delay, the root drop handler, the Dock menu and each batch C poll changed
    nothing; a build of the commit before batch C (`c788d25`) showed the same 298 frames and 16%
    CPU, so it is older than this batch. The cause was found later by bisecting the commits (KI-133,
    "Quick benchmark follow-up"): a benchmark hook, not an animation.
  - AI-assistant fit: 0 invented APIs; one wrong a11y role string in a test ("progressbar", Rune
    says "progress-indicator").
- **Design review fixes (about 1 h 30 min, mostly 80 to 95 s release builds).**
  - Trend column last: `Table::column` order is the display order, so the fix moved one
    `.column(...)` block; a fixed 120 pt column after the flexible `Created` column works. The cell
    gets `cell_pad` on both sides (my `space_md`, 12 pt), so `canvas_with` draws into 96 x 28 and
    the 4 px inset is inside that. At 1024 pt the design's widths overflow by about 17 pt: Name is
    220 pt (KI-141). A first try with `Created` at 124 or 141 pt truncated the date with an
    ellipsis, which showed only in the screenshot.
  - Child cascade: `WindowOptions::position` is in physical pixels, and the main window's position
    is not in `State`. `App::on_placement` delivers a `WindowPlacement` with `logical_position()`,
    `logical_content_size()` and `logical_work_area()`; `SharedWindowSpec::logical_position` takes
    points. Found by grepping `vendor/rune` for `placement`.
  - File > Recent: `MenuItem::with_action` takes a closure that may capture, so each entry captures
    the action id its label maps to. The entries were disabled only because I wrote them that way.
  - Search field text sat on the top edge of the 28 px field: `text_input` is the text element
    itself, so it needs vertical padding (`.py(5.0)`) instead of centering.
  - AI-assistant fit: 0 invented APIs.
- **App folders and logging (about 50 min).**
  - Checking Rune first (5 min): `rune::dirs::AppDirs` matched the spec table exactly and needed no
    glue beyond mapping `data()` and `logs()` into the shared `AppPaths`. Found by grepping
    `vendor/rune` for `Application Support`.
  - Window closes: Rune keeps no list of its shared windows and `WindowHandle::new` is private, so
    "log every close" meant hooking each `on_close` (10 of them); only the main window and the
    children log their close (and the quit); every window logs its open from `announce_window`.
  - Build: no friction in the logger itself. Several `Err(_)` arms dropped the error text, so
    the result is logged before it is mapped to the error banner.
  - AI-assistant fit: 0 invented APIs.
- **2026-12-30, checks with a real pointer.** Three things the headless tests could not show:
  - Every file dialog did nothing. `tx.open_file` and `tx.save_file` need the feature
    `native-file-dialog`, which is off by default; without it the error goes to the callback only,
    and nothing is printed. The tests passed, because `resolve_file_dialog` answers for the panel.
  - `Tx::set_color_scheme` changes the window of the handler only. Child windows stayed light until
    the app used `AppHandle::set_color_scheme`.
  - `Tx::scroll_to_y` with a key that is not a scroll area does nothing and reports nothing. The
    grid needs the full key of its inner viewport (`list/viewport-scroll-area/viewport`), so the
    `scroll` scenario measured a still grid for three weeks (KI-166).

## Quick benchmark follow-up

The quick benchmark (`results/2026-12-05-quick/`, 3 runs per scenario) showed three Rune problems.
Check runs below: `RESULTS_DIR=results/tmp/rune-check scripts/bench-scenario.sh --runs=3 --warmup=1
rune <scenario>`, window in front (KI-074), nothing building at the same time, Apple M2 Pro, 60 Hz.
The check output is not committed (`results/tmp`); the quick-run files are the "before".

| Metric                                | Before (quick run) | After (`5e0d9d4`)            |
| ------------------------------------- | ------------------ | ---------------------------- |
| `idle` frames in 10 s                 | 345 to 516         | 0, 0, 0                      |
| `idle` CPU (%)                        | 11 to 15           | 0.02 to 0.36                 |
| `db-search` key to visible p50 (ms)   | 74 (57 to 74)      | 46, 56, 49                   |
| `db-search` key to done p50 (ms)      | 28 to 32           | 8, 9, 12                     |
| `db-search` CPU (%)                   | 36 to 41           | 9 to 17                      |
| `routes` warm p50 (ms)                | 39                 | 23, 23, 33                   |
| `db-load` query done / visible (ms)   | 36 / 57            | 21 / 40 to 56                |
| `table-sort` sorted rows visible (ms) | 74                 | 73, 73, 73                   |
| `multiwindow` open 5 children (ms)    | 607 to 658         | 573, 573, 590 (unchanged)    |

- **KI-133, idle frames.** Bisected over the app commits in a git worktree (`git worktree add
  results/tmp/rune-wt`, a copy-on-write copy of `target/` so only the app crate rebuilt, 1 min per
  step): `7016044`, `b4c6c44`, `d3f336f` 0 frames in 5 s; `7a6e3ce`, `47c002f`, `162f76c`, `67f7c53`
  150 to 300. `7a6e3ce` added `bench_editor::frame_presented`, which returned true whenever a
  presented frame had a pending record (every frame, in every scenario), and `main.rs` turns true
  into `AppHandle::wake()`. A wake draws a frame, the frame is encoded and presented, and the hook
  wakes again: a loop at the display rate. Rune is event driven as its notes say; the app's own
  measurement hook broke it. Fix: the recorder is off until an editor or input scenario starts.
  Why the earlier guesses failed: motion, polls, the Dock menu and the drop handler were innocent,
  and the loop needs only a wake from the presented hook, so no element was "requesting redraws".
  Why the sidebar halved it is not known (not checked). The bisect took about 25 min of builds and
  runs after about 1 h of guesses. A presented or encoded hook that wakes must be conditional.
- **`multiwindow` is not a regression.** Phase 1 opened the five children in one batch and
  `open_ms_total` was the time to the last of them (91 to 101 ms). `64eec79` opens them one at a
  time as the schema asks, so the total is five windows in a row: each one 89 to 106 ms (the phase 1
  per-window time was 89 to 101 ms). Per window that is 5 to 6 frames. Setting `transparent: false`
  on the child (an experiment, reverted) gave 72 to 89 ms per window, so the translucent background
  costs about one frame; the rest is Rune creating the window, its Metal layer and the first
  frame (KI-139). No per-child work added since phase 1 shows up.
- **`db-search`.** KI-004 reported 41 to 49 ms per key; the quick run read 74 ms because of the
  wake loop above (the main thread kept drawing, so the query took 28 to 32 ms instead of about
  10 and the frame that showed it waited behind another). After the fix it is 46 to 56 ms, in line
  with KI-004. What is left is about 10 ms of query and 2 to 3 frames of present latency inside Rune
  (the answer is encoded at the next refresh and the presented callback arrives about 35 ms later);
  the app already marks the result commit with `Tx::instant()` and runs no heartbeat, so there is
  nothing more to remove in the app. Where GPUI (30 ms) and CPUI (6.5 ms) stop their timers was
  not checked, so the gap to them is not all Rune.
- **DX notes.** Friction: Rune has `RUNE_FRAME_LOG` and `RUNE_PERF`, but both need the
  `frame-profile` feature or a tooling build, which the bench app does not enable, so there was no
  "why did this frame run" log; the bisect replaced it. About 1 h 30 min in total (25 min bisect,
  15 min `multiwindow` and `db-search` reading, the rest measuring and notes). AI-assistant fit: 0
  invented APIs; the wrong lead (an element that requests redraws) came from reading the symptom,
  not from the framework docs.

## Next steps

Batch C is done for Rune (Files, Charts, Terminal, Web view, single instance and deep links, Dock
and login item, Keychain, motion; the ledger has each cell and the KI number behind each `partial`).
What is left:

- **Idle frames (KI-133): fixed** in `5e0d9d4`; see "Quick benchmark follow-up". Rerun the full
  benchmark's `idle`, `db-search` and `routes` for Rune; the quick run's numbers for them were
  inflated.
- **Memory of the scatter and the Markdown tree (KI-111, KI-121).** The 1 MB Markdown document is
  one element tree (656 ms to the first frame, 789 MB, 9 frames per second while scrolling) and
  100,000 `Shape::rect` ops cost about 400 MB. A virtual list of per-block `Markdown` elements and a
  `live_scale` camera would show how much of that is the app's choice.
- Things that need a person or a bundle: KI-073 (live accent and Increase Contrast), KI-093
  (VoiceOver, a real input source), KI-097 (native Delete Row alert, Finder drags, a notification
  with its Show button), KI-120 (sidebar drag with a mouse, Reduce Motion), KI-104 ("Show scroll
  bars" settings), KI-112 (real Open panel and Finder drop for Files), KI-122 (trackpad pinch, bar
  growth with Reduce Motion), KI-127 (typing in the shell, selection, IME), KI-129 (shortcuts with
  the page focused), KI-130 (URL scheme from the installed app), KI-131 (Dock menu, login item),
  KI-132 (Keychain from a signed app), KI-135 (watching the transitions).
- Open performance finding: `CodeEditor` edits at 10,000 lines cost 0.4 to 1.4 s per frame (KI-084).
- Measurement hygiene: run scenarios with the window uncovered (KI-074); the `webview` scenario
  needs the internet; `term-flood` and the file scenarios need `scripts/file-fixtures.sh` output.
- Shared-crate versions: `csv`, `notify`, `pulldown-cmark`, `rio-vt` resolve to the same versions in
  the three lockfiles (checked); `rustc-hash` 2 is in the tree next to 1.1 through Rune.
