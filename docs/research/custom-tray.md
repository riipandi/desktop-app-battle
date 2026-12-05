# Custom tray popups

Can the bench apps show a richer tray popup than a plain menu, as many macOS menu bar apps do?
Researched on 2026-12-06 from source only, for the pinned versions: Rune git `7b09698`
(`vendor/rune/`), CPUI git `f4a1586` (`vendor/cpui/`), GPUI crates.io `0.2.2`, and the
`tray-icon` 0.28.0 and `muda` 0.22.1 crates that CPUI and GPUI use. Nothing was built or run for
this note.

**Decision (2026-12-06): documented, not implemented.** The test app keeps the native tray menu
from [test-app.md](../test-app.md) item 3. This note records what each framework would need, so
the work can be picked up later.

## The two styles

| Style                    | What it looks like                                                                                                                                                                                                                                         | Examples                   |
| ------------------------ | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | -------------------------- |
| A. Menu with custom rows | A native `NSMenu` whose rows are custom views (`NSMenuItem.view`): a header with icon, title, and status, a toggle, rows with an avatar and a chevron, a progress ring with a timer, then normal items and separators. The system draws the menu material. | Tailscale, Theine, Rex     |
| B. Popover-style panel   | A borderless, translucent window anchored under the status item, with any UI (rings, bar grids, sparklines, buttons). It closes when it loses focus or when the icon is clicked again.                                                                     | Stats ("Combined modules") |

## Verdict

| Framework | Style A                                          | Style B                                                  |
| --------- | ------------------------------------------------ | -------------------------------------------------------- |
| Rune      | Not supported; pure AppKit only. Effort: large   | Mostly built in. Effort: small to medium (100–200 lines) |
| CPUI      | Not supported; pure AppKit only. Effort: large   | Partly built in, the rest with objc2. Effort: medium     |
| GPUI      | Not supported; pure AppKit only. Effort: large   | Mostly built in. Effort: small to medium                 |

Style B is the one worth comparing: each framework renders the popup with its own widgets, and
the differences (panel type, placement, blur, focus events) are framework differences. Style A is
the same hand-written AppKit code in every app, because no framework can draw into an
`NSMenuItem.view`; it would measure nothing about the frameworks, and it exists only on macOS.

```mermaid
flowchart LR
  click["Tray icon click"] --> left{"Left or right?"}
  left -->|right| menu["Native menu (today)"]
  left -->|left| rect["Icon rect in screen px"]
  rect --> place["Convert to points, place panel under the icon"]
  place --> panel["Panel window: framework widgets, blur, rounded"]
  panel -->|"focus lost or second click"| hide["Hide panel"]
```

## Style A: menu with custom rows

None of the frameworks can render into a menu row:

- Rune: the tray menu is flat. `build_menu` creates plain `NSMenuItem`s with a title, an enabled
  flag, and a checkmark (`vendor/rune/crates/rune/src/tray/macos.rs:428-496`); `TrayItem` has
  action, check, and separator kinds (`tray.rs:55-98`). There is no `setView` outside iOS
  (`platform/ios/host.rs:312`) and no accessor for the native `NSStatusItem` or `NSMenu`.
- CPUI and GPUI: `muda` has check items and icon items but no custom views (`setImage` at
  `muda-0.22.1/src/platform_impl/macos/mod.rs:1033`, `setState` at `:374`, no `setView`).
  `ContextMenu::ns_menu()` (`muda-0.22.1/src/context_menu.rs:132-134`) exposes the raw `NSMenu`,
  so objc2 code could insert custom `NSMenuItem`s; whether they survive muda's later index-based
  edits is unverified.
- Embedding a framework surface in a foreign `NSView` is not possible: CPUI's renderer needs its
  own winit window (`vendor/cpui/crates/cpui-render/src/renderer.rs:515`), and GPUI creates its
  own Metal layer view inside its window (`gpui-0.2.2/src/platform/mac/window.rs:742-765`).

So every row (header, `NSSwitch`, avatar row, `CAShapeLayer` ring) would be hand-written AppKit
through objc2, about 500 lines or more per app, fed with state from the app through a channel.
Custom-view rows also lose the automatic highlight, keyboard navigation, and click-to-dismiss of
normal items. While a menu is open, the run loop is in `NSEventTrackingRunLoopMode`; native rows
can animate with an `NSTimer` in the common modes, which sidesteps whether the framework renders in
that mode (unverified for all three).

## Style B: popover-style panel

What the panel needs, and where each framework provides it:

| Need                             | Rune                                                                                                                                                     | CPUI                                                                                              | GPUI                                                                                                                      |
| -------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------- |
| Left click without the menu      | `TrayEvent::Activate` on primary click; secondary click opens the menu (`tray.rs:558-566`)                                                               | `tray-icon` `menu_on_left_click(false)` (`tray-icon-0.28.0/src/lib.rs:222-227`)                   | same as CPUI                                                                                                              |
| Icon position                    | `Tray::rect()`, physical px, top-left origin (`tray.rs:278-299`)                                                                                         | Click event `rect` (`tray-icon-0.28.0/src/lib.rs:796-800`), `TrayIcon::rect()` (`:741`)           | same as CPUI                                                                                                              |
| Panel window                     | `WindowOptions::launcher_panel()`: hidden, borderless, transparent `NSPanel` that takes keys without activating the app (`window/spec/options.rs:72-77`) | Frameless, transparent, always on top, unfocused at creation (`app.rs:400-433`); not an `NSPanel` | `WindowKind::PopUp`: non-activating `NSPanel`, level 101, joins all Spaces (`platform/mac/window.rs:622-625`, `:790-811`) |
| Placement                        | `WindowHandle::place(..., OverlayPlacement::Rect)` (`window/handle.rs:526`)                                                                              | `Options::position`, `Ui::set_window_position` (`window.rs:223`)                                  | `WindowBounds::Windowed` in display coordinates (`window.rs:655-660`)                                                     |
| Blur material                    | `El::system_material` with `Glass` or `Popover`: `NSGlassEffectView` on macOS 26, `NSVisualEffectView` before (`system_material/macos.rs:348-355`)       | None built in; add an `NSVisualEffectView` with objc2                                             | `WindowBackgroundAppearance::Blurred` (`mac/window.rs:1286-1305`); see KI-142                                             |
| Close on focus loss              | `App::on_focus` (as in `examples/window-panel.rs`)                                                                                                       | No public focus event; observe `NSApplicationDidResignActive` or poll `isKeyWindow`               | `observe_window_activation` (`app/context.rs:447`)                                                                        |
| Keep the icon pressed while open | `Tray::set_highlighted(true)`                                                                                                                            | objc2 on `ns_status_item()` (`tray-icon-0.28.0/src/lib.rs:753-758`)                               | same as CPUI                                                                                                              |
| Native window for tweaks         | `WindowHandle::with_raw_handle` (`window/handle.rs:647`)                                                                                                 | No public handle; the bench finds the `NSWindow` by title (`apps/cpui-bench/src/platform.rs`)     | `HasWindowHandle` returns the `NSView` (`window.rs:4845`)                                                                 |
| Out of Cmd+Tab and the Dock      | Accessory policy, already used for tray-only mode                                                                                                        | same                                                                                              | same                                                                                                                      |

Rune paths are under `vendor/rune/crates/rune/src/`, CPUI paths under
`vendor/cpui/crates/cpui/src/`, and GPUI paths under `gpui-0.2.2/src/`.

### Risks to test if it is built

- **Second click to close.** Clicking the icon first takes focus from the panel (which hides it),
  then delivers the click (which opens it again). Ignore a click that arrives within about 150 ms
  of a focus-loss hide.
- **Text input in a non-activating panel.** Rune's `KeyPolicy` and GPUI's `PopUp` are meant for
  it; unverified for the tray case. CPUI's window is not an `NSPanel`, so typing may need the app
  activated.
- **Multiple displays.** Rune's `rect()` uses the primary screen height and the button's scale
  (`tray/macos.rs:136-143`); mixed-DPI setups may misplace the panel. Clamp it to the display.
- **Rendering cost.** CPUI draws a transparent window twice per frame to recover alpha and redraws
  the whole frame on any change (`app.rs:658-659`), so an animated ring costs a full redraw at
  60 fps.
- **Blur in GPUI.** `Blurred` is the path behind KI-142 (a sharp ghost under the blur); a
  transparent window with a hand-added `NSVisualEffectView` avoids it.

## Other platforms

- Windows: style B works the same way; `tray-icon` and Rune report the icon rect
  (`Shell_NotifyIconGetRect`). GPUI's popup uses `WS_EX_TOOLWINDOW` and acrylic blur.
- Linux: no reliable anchor. AppIndicator sends no click events, KSNI gives no rect, and Wayland
  does not let apps place windows. Rune offers layer-shell overlays with
  `ext_background_effect_v1` blur.
- Style A has no equivalent outside macOS.

## If it is picked up later

Add it to [test-app.md](../test-app.md) as a new phase 2 item: left click opens a panel with the
app status, the progress of a running operation, Settings, and Quit; right click keeps the native
menu. Measure the time from the click to the panel's first presented frame as a new scenario, and
add the panel to the screenshot states.
