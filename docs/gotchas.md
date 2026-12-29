# Gotchas: what each framework does not give you

Building the same app in several frameworks showed that "supported" has four levels. A feature can
be built into the framework, need an extra crate, need your own platform code (usually `objc2` calls
into AppKit), or be impossible at the pinned version. Feature lists and READMEs rarely say which;
this page does, for the features where the answer surprised us. Status per item is in
[LEDGER.md](LEDGER.md), and every KI number is in [KNOWN_ISSUES.md](../KNOWN_ISSUES.md).

Pins: Rune git `7db41ec`, CPUI crates.io `0.4.3`, GPUI crates.io `0.3.0`, GPUI Fast crates.io
`0.1.25`. macOS unless noted. GPUI Fast is a fork of a much newer GPUI; its column comes from
[research/gpui-fast.md](research/gpui-fast.md) and the port, and is not checked by hand yet.

| Level        | Meaning                                                                   |
| ------------ | ------------------------------------------------------------------------- |
| **built in** | An API of the framework (or its own companion crate) does it              |
| **crate**    | A third-party crate does it; the framework only has to cooperate          |
| **own code** | Platform calls (`objc2`, files, sockets) written in the app               |
| **no**       | Not possible at the pin; the app works without it and the gap is recorded |

## The matrix

| Feature                              | Rune                                                  | CPUI                                                 | GPUI                                                     | GPUI Fast                                                              |
| ------------------------------------ | ----------------------------------------------------- | ---------------------------------------------------- | -------------------------------------------------------- | ---------------------------------------------------------------------- |
| Tray icon and menu                   | built in                                              | crate (`tray-icon`, `muda`; KI-153)                  | crate (`tray-icon`, `muda`)                              | crate (`tray-icon`, `muda`)                                            |
| Tray submenu                         | built in (`TrayItem::Submenu`)                        | crate (`muda`)                                       | crate (`muda`)                                           | crate (`muda`)                                                         |
| Hide from Dock at runtime            | built in (`set_dock_icon`)                            | own code (activation policy)                         | built in (`set_activation_policy`)                       | built in (`set_activation_policy`)                                     |
| Native menu bar                      | built in; none on Linux (KI-019)                      | crate (`muda`); macOS only (KI-011)                  | built in, with checkmarks and enabled state              | built in, with checkmarks and enabled state                            |
| Context menu                         | built in                                              | crate (`muda`)                                       | own code (KI-013)                                        | own code                                                               |
| Global hotkey                        | built in                                              | crate (`global-hotkey`)                              | crate (`global-hotkey`)                                  | crate (`global-hotkey`)                                                |
| Single instance                      | built in (`open -n` slips past, KI-137)               | own code (Unix socket)                               | own code (Unix socket)                                   | own code (Unix socket)                                                 |
| Deep links and file open events      | built in                                              | own code (Apple Events)                              | built in (`on_open_urls`)                                | built in (`on_open_urls`)                                              |
| Web view                             | crate (`wry`) through the raw handle (KI-128)         | crate (`wry`), window found by title (KI-109)        | crate (`wry`); `NativeView` built in, not tried (KI-113) | crate (`wry`); native-view composition built in, unverified with `wry` |
| Syntax highlighting                  | built in                                              | crate (`syntect`)                                    | crate (`syntect`)                                        | crate (`syntect`)                                                      |
| Markdown view                        | built in, but parses on the UI thread (KI-111)        | own code on `pulldown-cmark`                         | own code on `pulldown-cmark`                             | own code on `pulldown-cmark`                                           |
| Notifications                        | built in (`rune-notify`)                              | built in (`cpui-notify`), no action buttons (KI-080) | built in, needs a bundle; `notify-rust` kept (KI-088)    | built in, needs a bundle; `notify-rust` kept                           |
| Keychain                             | crate (`security-framework`)                          | crate (`security-framework`)                         | crate (`security-framework`)                             | crate (`security-framework`)                                           |
| Dock badge and Dock menu             | built in                                              | own code                                             | own code                                                 | Dock menu built in; badge own code                                     |
| Launch at login                      | built in (`login_item`)                               | own code (LaunchAgent file)                          | own code                                                 | own code                                                               |
| Native alert, color and font pickers | alert built in, modal only (KI-098)                   | no native alert or pickers (KI-078)                  | file panels only, no filters (KI-082)                    | file panels only, no filters (KI-082)                                  |
| Blur behind a window                 | built in, flat in child windows (KI-020)              | own code (`NSVisualEffectView`)                      | built in, shows a sharp ghost (KI-142)                   | built in, new implementation, unverified (KI-142)                      |
| Accessibility tree                   | built in, partial (KI-093)                            | built in (AccessKit), partial (KI-070)               | built in (AccessKit), main window only (KI-053)          | built in (AccessKit), main window only (KI-151)                        |
| Hot reload                           | no: the `hot` feature does not compile (KI-017)       | crate (`subsecond`), works                           | no: `dx` hot patch fails to link (KI-016)                | built in (`hot-reload`), patch seen in the log only                    |
| App data and log folders             | built in (`AppDirs`)                                  | own code (shared `app_log.rs`)                       | own code (shared `app_log.rs`)                           | own code (shared `app_log.rs`)                                         |
| Logging to a file                    | own code (shared `app_log.rs`)                        | own code                                             | own code                                                 | own code                                                               |
| Packaging `.app` and `.dmg`          | crate tool (`cargo-packager`) + own DMG step (KI-138) | same                                                 | same                                                     | same                                                                   |
| Auto-update                          | crate (`cargo-packager-updater`)                      | same                                                 | same                                                     | same                                                                   |
| Custom tray popup panel              | built in (panel, `Tray::rect`)                        | own code (window tweaks, focus loss)                 | built in (`WindowKind::PopUp`)                           | not researched                                                         |

The last row is researched, not built: see [research/custom-tray.md](research/custom-tray.md).

## Gotchas worth knowing before you start

- **No framework packages your app.** All three need `cargo-packager` (or a hand-written script)
  for the `.app`, the `.dmg`, signing, and updates. `cargo-packager` builds the `.app`; the DMG
  needed our own `diskutil image` step and a headless `.DS_Store` writer, because its Finder
  automation lost the window layout on macOS 27 (KI-138).
- **A web view is always `wry` on top.** None of the frameworks has one. The `WKWebView` sits above
  the framework's surface, so nothing the framework draws can overlap it, and focus and shortcuts
  need care.
- **On macOS, no Dock icon means no menu bar.** An Accessory app has no menu bar at all. Tray-only
  apps switch to a regular app while a window is open, so the Dock icon comes back with it. This
  is macOS, not the frameworks.
- **"Has a tray" is not "has a tray menu like other apps".** Rich tray popups (toggles, rings,
  avatars) are hand-written AppKit in every framework; only a popover-style panel uses the
  framework's own rendering ([research/custom-tray.md](research/custom-tray.md)).
- **Presentation timing differs.** Rune and GPUI can tell when a frame reaches the screen; CPUI
  cannot, so its "visible" times are lower bounds (KI-140). Compare its numbers with that in mind.
- **A covered window can stop a framework.** Rune draws nothing while its window is covered, so
  a benchmark that waits for frames stalls behind another window (KI-074).
- **CPU rendering has a ceiling.** CPUI is fastest on forms and data, but a live chart with
  40,000 points runs at about 18 frames per second on a full core (KI-102).
- **Built-in can still be heavy.** Rune's Markdown widget takes 656 ms and 789 MB for a 1 MB
  document (KI-111); GPUI's per-frame paths grow memory by 1.5 GB in the live chart (KI-105).
- **Crate pins tell a story.** GPUI's crates.io releases are 14 months apart (0.2.2 in October 2025,
  0.3.0 in December 2026), with the work in between in the Zed repository only; Rune is git-only
  with a mandatory patch block; CPUI is on crates.io but weeks old. Each choice has an upgrade cost
  (`docs/dx-scores.md`, "Upgrade cost").
- **A published release can fail to build.** GPUI Fast 0.1.21 did not compile on macOS with the
  `font-kit` feature, and without that feature it draws no text; its README mentions neither. The
  app built from a one-function patch of `gpui-fast-apple` until 0.1.22 fixed it a few hours later
  (KI-150).
- **Retained rendering has a contract.** GPUI Fast reuses views that did not change, so state read
  outside entities, globals, and list or scroll state needs `cx.notify()` or the screen goes
  stale. The port needed no new calls, but every new view has to follow the rule.
- **A fork can close gaps the original has.** GPUI Fast had menu checkmarks, activation policy,
  and an accessibility tree before GPUI 0.3.0 published the same APIs, because it tracked a newer
  upstream. GPUI 0.3.0 now has those APIs; the remaining GPUI menu gap is the missing context-menu
  widget (KI-013).
- **Scripts cannot test everything.** Tray menu clicks in Rune, Cmd+W in tray-only mode, Dock
  clicks, IME, VoiceOver, and gestures need a person ([VERIFY.md](VERIFY.md)).
