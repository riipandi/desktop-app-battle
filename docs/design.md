# Design spec

The bench apps exist to measure frameworks, but they should look and read like a finished macOS
app. Every app follows this page, so a screenshot comparison shows the framework, not
different designs. Sizes and colors come from the theme tokens in `assets/themes/*.json`; text
comes from the tables below, word for word.

## Principles

- Follow the macOS Human Interface Guidelines: title case for menu items, buttons, and window
  titles; sentence case for descriptions, status text, and messages; an ellipsis (`…`, one
  character) on commands that open a window or need more input.
- One look in every app: same layout, spacing, type scale, colors, and labels. Where a
  framework cannot match the spec, record the difference in `KNOWN_ISSUES.md`; do not invent a
  different design.
- Every state is designed: empty, loading, loaded, error, disabled. No placeholder text, debug
  output, or default framework styling on screen.
- Keyboard and accessibility: visible focus ring (accent color, 2 px), every control reachable
  with Tab, every control labeled for VoiceOver.

## App identity

| Item                | Value                                              |
| ------------------- | -------------------------------------------------- |
| Product name        | `Battle Rune`, `Battle CPUI`, `Battle GPUI`        |
| Main window title   | The product name                                   |
| Bundle id           | `dev.battle.<key>`                                 |
| Version shown in UI | `0.1.0 (<git short hash>)`                         |
| Framework label     | Name and pin: `Rune <short rev>`, `GPUI <version>` |
| App icon            | `assets/icon/`                                     |
| Tray icon           | `assets/tray/` (see its README)                    |

## Layout

Main window, 1024×768, minimum 800×560:

```text
┌──────────────────────────────────────────────────────────────────────────────┐
│ ● ● ●  Battle GPUI            [ Search items                ]      GPUI 0.3.0 │  titlebar 40 px
├──────────────────────────────────────────────────────────────────────────────┤
│ [Load from Database] [Insert 10,000 Rows]  [Fetch from Server] [Fetch 100…]   │  toolbar 44 px
│                                              [Open Window] [Check for Updates…]│
├──────────────────────────────────────────────────────────────────────────────┤
│    ID ▾ │ Name               │ Category   │      Price │ Created              │  header 28 px
│      1  │ bravo-000001       │ books      │      80.19 │ Jan 1, 2024, 02:11   │  rows 28 px
│      2  │ charlie-000002     │ books      │      19.38 │ Jan 3, 2024, 11:46   │
│   …                                                                          │
├──────────────────────────────────────────────────────────────────────────────┤
│ 100,000 rows · Loaded from SQLite in 59 ms                    [■■■■■■□□□□]    │  status bar 28 px
└──────────────────────────────────────────────────────────────────────────────┘
```

- Titlebar: traffic lights, then the product name (body size, semibold), the search field
  centered (min 240 px, max 420 px), the framework label right-aligned in the secondary text color.
- Toolbar: buttons grouped by task (database, network, windows), 8 px between buttons in a
  group, 16 px between groups. Destructive or long-running buttons show a disabled state while
  their work runs.
- Data grid: column widths 80 / 240 / 140 / 110 / flexible (then Trend, 120 px); numbers
  right-aligned with tabular figures; header row in the secondary text color with a sort arrow on
  the sorted column; alternating row background (`surface` and `background`); selected row in
  `selection`.
- Trend column (phase 2, item 18): the last column, header `Trend`, 120 px, after `Created`. The
  sparkline is a 1.5 px line scaled to the min and max of its own 32 points, inset 4 px, colored
  by series `id % 4` in the order `accent`, `success`, `warning`, `danger` (the same order as the
  live chart's series).
- Status bar: row count, source, and last operation time on the left; a progress bar on the right
  only while work runs.
- Phase 2 adds a left sidebar (200 px) for routing; the layout above becomes the Home route. The
  sidebar collapses and expands: a toggle button in the titlebar right of the traffic lights
  (tooltip `Hide Sidebar` / `Show Sidebar`), View → `Hide Sidebar` / `Show Sidebar` (Ctrl+Cmd+S),
  and dragging the divider below 120 px collapses it. Collapsed width is 0; the content fills
  the window. The width animates over 200 ms (none with Reduce Motion), the selected route stays
  selected, and the state survives route changes and child windows opening.

Scrollbars: every scrollable area has one (data grid, sidebar, editor, Markdown, CSV table,
images, layout demo, terminal scrollback, About credits), vertical and horizontal where content
overflows (the data grid scrolls horizontally when columns are wider than the window). They follow
macOS: overlay scrollbars that fade out after scrolling by default, always visible when System
Settings → Appearance → "Show scroll bars" is "Always" (or a mouse is connected and the setting is
"Automatic"); thumb length proportional to the visible fraction, with a 24 px minimum; drag the
thumb to scroll; click the track to jump a page (Option-click jumps to the spot); thumb widens on
hover; colors from the theme (`text_muted` at 50% opacity on the thumb, no visible track in
overlay mode).

Child window, 400×300, frameless, 12 px corner radius: a 32 px drag area with custom close and
minimize buttons, then the content with 16 px padding.

The other windows have a native titlebar. Sizes are the content area, without the titlebar:

| Window      | Size     | Minimum       |
| ----------- | -------- | ------------- |
| Editor      | 900×640  | 480×320       |
| Layout Demo | 900×680  | 480×360       |
| Images      | 900×640  | 480×360       |
| Web View    | 1000×720 | 640×420       |
| Terminal    | 900×600  | 480×300       |
| Charts      | 980×760  | 640×560       |
| Fonts       | 720×560  | not set       |
| About       | 460×580  | not resizable |

## Motion

Small, fast animations that confirm an action without slowing the user down. Durations and easing
come from the theme's `motion` tokens (`fast_ms` 120, `normal_ms` 200, `slow_ms` 300, easing
`cubic-bezier(0.2, 0, 0, 1)`). With Reduce Motion on, movement and scaling are replaced by a
short opacity fade or dropped; color changes stay.

| Element                   | Animation                                                            | Duration    |
| ------------------------- | -------------------------------------------------------------------- | ----------- |
| Button, toolbar button    | Hover background fades in; press scales to `press_scale` and darkens | `fast_ms`   |
| Disabled → enabled        | Opacity fades from 40% to 100%                                       | `fast_ms`   |
| Focus ring                | Fades in and grows from 0 to 2 px                                    | `fast_ms`   |
| Checkbox, radio, toggle   | Check mark draws in; toggle knob slides                              | `fast_ms`   |
| Grid row hover, selection | Background fades; selection highlight follows the keyboard selection | `fast_ms`   |
| Sort arrow                | Rotates 180° when the sort direction flips                           | `fast_ms`   |
| Sidebar selection         | Highlight slides to the new row                                      | `normal_ms` |
| Sidebar collapse          | Width animates (see Layout)                                          | `normal_ms` |
| Tooltip                   | Fades in after `tooltip_delay_ms`, out at once                       | `fast_ms`   |
| Error banner, status text | Slides down 8 px and fades in; slides up to dismiss                  | `normal_ms` |
| Progress bar              | Value changes ease; indeterminate state shimmers                     | `normal_ms` |
| Long-running button       | Label swaps to a small spinner plus the loading text                 | `fast_ms`   |
| Child window open         | Fades and scales from 96% (see docs/test-app.md phase 2 item 12)     | `normal_ms` |
| Empty state → loaded rows | Rows fade in; no layout jump                                         | `normal_ms` |

Animations must be interruptible (a second hover or click starts from the current value) and must
not delay input handling. Measure their cost in the scenarios that already cover these views; a
micro-animation that drops frames is a finding, not something to hide.

## Type and spacing

Use the tokens in the theme files; this table is the mapping.

| Use                           | Font              | Token                        |
| ----------------------------- | ----------------- | ---------------------------- |
| Window and section titles     | Allo SemiBold     | `font_size.lg`               |
| Body, buttons, grid cells     | Allo Regular      | `font_size.md`               |
| Secondary text, status bar    | Allo Regular      | `font_size.sm`, `text_muted` |
| ID column, search field, code | Obel Mono Regular | `font_size.md`               |
| Padding inside controls       |                   | `spacing.sm` × `spacing.md`  |
| Window content padding        |                   | `spacing.lg`                 |
| Corner radius: controls       |                   | `radius.md`                  |

## Formatting

| Data      | Format                                          | Example              |
| --------- | ----------------------------------------------- | -------------------- |
| Counts    | Thousands separator                             | `100,000 rows`       |
| Price     | Two decimals, no currency symbol                | `80.19`              |
| Dates     | `MMM d, yyyy, HH:mm` (en-US)                    | `Jan 1, 2024, 02:11` |
| Durations | Under 1 s in ms, otherwise seconds, one decimal | `59 ms`, `1.4 s`     |
| Progress  | Whole percent                                   | `42%`                |

## Labels

Main window:

| Element               | Text                                                                                                                                          |
| --------------------- | --------------------------------------------------------------------------------------------------------------------------------------------- |
| Search placeholder    | `Search items`                                                                                                                                |
| Buttons               | `Load from Database`, `Insert 10,000 Rows`, `Fetch from Server`, `Fetch 100 Requests`, `Open Window`, `Check for Updates…`                    |
| Grid headers          | `ID`, `Name`, `Category`, `Price`, `Created`                                                                                                  |
| Empty state           | Title `No data loaded`; text `Load items from the database or fetch them from the server.`; buttons `Load from Database`, `Fetch from Server` |
| Loading (status bar)  | `Loading 100,000 rows…`, `Fetching items…`, `Inserting 10,000 rows…`                                                                          |
| Loaded (status bar)   | `<n> rows · Loaded from SQLite in <time>` or `… from the server in <time>`                                                                    |
| Search with no match  | `No items match “<query>”.`                                                                                                                   |
| Network error banner  | `Could not reach the server.` with button `Try Again`                                                                                         |
| Database error banner | `Could not open the database.` with button `Choose Database…`                                                                                 |
| Update results        | `You’re up to date.` / `Version <v> is available.` / `The update signature is not valid.`                                                     |

Child and utility windows:

| Window       | Title                 | Content                                                         |
| ------------ | --------------------- | --------------------------------------------------------------- |
| Child window | `Window <n>`          | `Window <n> of 5`, the open-time in ms, button `Close`          |
| Fonts        | `Fonts`               | One row per font and weight, labeled `Allo Regular`, …          |
| About        | `About Battle <Name>` | See docs/criteria.md "About window"; button `Copy Version Info` |

Tray menu:

| Item                                                                                    |
| --------------------------------------------------------------------------------------- |
| `Show Battle <Name>` / `Hide Battle <Name>` (one item, label follows state)             |
| `Open Window`                                                                           |
| `Check for Updates…`                                                                    |
| separator                                                                               |
| `Options` submenu: `Hide from Dock` (checkmark), `Keep Running When Closed` (checkmark) |
| separator                                                                               |
| `Quit Battle <Name>`                                                                    |

A framework whose tray has no submenus keeps the two checkmarks in the main tray menu, in the same
place, and records the gap.

What closing and quitting do in each mode is in [test-app.md](test-app.md) phase 1 item 3, "Closing
and quitting". Settings has the same `Keep Running When Closed` toggle, next to Launch at Login.

Menu bar labels are in docs/test-app.md item 3; use them exactly, with `<App>` replaced by
the product name.

## Review

Before a feature counts as done, take light and dark screenshots of the states it touches and
compare them with this page and with the other two apps. Record differences that the framework
causes in `KNOWN_ISSUES.md`.
