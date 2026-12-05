# Gotchas: what each framework does not give you

Building the same app three times showed that "supported" has four levels. A feature can be built
into the framework, need an extra crate, need your own platform code (usually `objc2` calls into
AppKit), or be impossible at the pinned version. Feature lists and READMEs rarely say which; this
page does, for the features where the answer surprised us. Status per item is in
[LEDGER.md](LEDGER.md), and every KI number is in [KNOWN_ISSUES.md](../KNOWN_ISSUES.md).

Pins: Rune git `7b09698`, CPUI git `f4a1586`, GPUI crates.io `0.2.2`. macOS unless noted.

| Level        | Meaning                                                                   |
| ------------ | ------------------------------------------------------------------------- |
| **built in** | An API of the framework (or its own companion crate) does it              |
| **crate**    | A third-party crate does it; the framework only has to cooperate          |
| **own code** | Platform calls (`objc2`, files, sockets) written in the app               |
| **no**       | Not possible at the pin; the app works without it and the gap is recorded |

## The matrix

| Feature                              | Rune                                                  | CPUI                                                 | GPUI                                                  |
| ------------------------------------ | ----------------------------------------------------- | ---------------------------------------------------- | ----------------------------------------------------- |
| Tray icon and menu                   | built in                                              | crate (`tray-icon`, `muda`)                          | crate (`tray-icon`, `muda`)                           |
| Tray submenu                         | no (flat items only)                                  | crate (`muda`)                                       | crate (`muda`)                                        |
| Hide from Dock at runtime            | built in (`set_dock_icon`)                            | own code (activation policy)                         | own code (activation policy)                          |
| Native menu bar                      | built in; none on Linux (KI-019)                      | crate (`muda`); macOS only (KI-011)                  | built in, but no checkmarks or enabled state (KI-013) |
| Context menu                         | built in                                              | crate (`muda`)                                       | own code (KI-013)                                     |
| Global hotkey                        | built in                                              | crate (`global-hotkey`)                              | crate (`global-hotkey`)                               |
| Single instance                      | built in (`open -n` slips past, KI-137)               | own code (Unix socket)                               | own code (Unix socket)                                |
| Deep links and file open events      | built in                                              | own code (Apple Events)                              | built in (`on_open_urls`)                             |
| Web view                             | crate (`wry`) through the raw handle (KI-128)         | crate (`wry`), window found by title (KI-109)        | crate (`wry`) (KI-113)                                |
| Syntax highlighting                  | built in                                              | crate (`syntect`)                                    | crate (`syntect`)                                     |
| Markdown view                        | built in, but parses on the UI thread (KI-111)        | own code on `pulldown-cmark`                         | own code on `pulldown-cmark`                          |
| Notifications                        | built in (`rune-notify`)                              | built in (`cpui-notify`), no action buttons (KI-080) | crate (`notify-rust`)                                 |
| Keychain                             | crate (`security-framework`)                          | crate (`security-framework`)                         | crate (`security-framework`)                          |
| Dock badge and Dock menu             | built in                                              | own code                                             | own code                                              |
| Launch at login                      | built in (`login_item`)                               | own code (LaunchAgent file)                          | own code                                              |
| Native alert, color and font pickers | alert built in, modal only (KI-098)                   | no native alert or pickers (KI-078)                  | file panels only, no filters (KI-082)                 |
| Blur behind a window                 | built in, flat in child windows (KI-020)              | own code (`NSVisualEffectView`)                      | built in, shows a sharp ghost (KI-142)                |
| Accessibility tree                   | built in, partial (KI-093)                            | built in (AccessKit), partial (KI-070)               | no (KI-053)                                           |
| Hot reload                           | no: the `hot` feature does not compile (KI-017)       | crate (`subsecond`), works                           | no: `dx` hot patch fails to link (KI-016)             |
| App data and log folders             | built in (`AppDirs`)                                  | own code (shared `app_log.rs`)                       | own code (shared `app_log.rs`)                        |
| Logging to a file                    | own code (shared `app_log.rs`)                        | own code                                             | own code                                              |
| Packaging `.app` and `.dmg`          | crate tool (`cargo-packager`) + own DMG step (KI-138) | same                                                 | same                                                  |
| Auto-update                          | crate (`cargo-packager-updater`)                      | same                                                 | same                                                  |
| Custom tray popup panel              | built in (panel, `Tray::rect`)                        | own code (window tweaks, focus loss)                 | built in (`WindowKind::PopUp`)                        |

The last row is researched, not built: see [research/custom-tray.md](research/custom-tray.md).

## Gotchas worth knowing before you start

- **No framework packages your app.** All three need `cargo-packager` (or a hand-written script)
  for the `.app`, the `.dmg`, signing, and updates. The DMG window layout needed an extra Finder
  step on top (KI-138).
- **A web view is always `wry` on top.** None of the three has one. The `WKWebView` sits above the
  framework's surface, so nothing the framework draws can overlap it, and focus and shortcuts need
  care.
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
- **Crate pins tell a story.** GPUI's crates.io release is from October 2025, and current work is
  git-only in the Zed repository; Rune is git-only with a mandatory patch block; CPUI is on
  crates.io but weeks old. Each choice has an upgrade cost (`docs/dx-scores.md`, "Upgrade cost").
- **Scripts cannot test everything.** Tray menu clicks in Rune, Cmd+W in tray-only mode, Dock
  clicks, IME, VoiceOver, and gestures need a person ([VERIFY.md](VERIFY.md)).
