# Screenshots

The same screens for the four apps, light then dark, from
[`test-app.md`](../test-app.md#screenshots). Each table has the light shot in the first row and the
dark shot in the second. Images are 2x PNGs. Files are `<key>/light/<state>.png` and
`<key>/dark/<state>.png`.

How they were taken:

- Window states: `--state=<name> --theme=<light|dark>`, wait for `STATE_READY`, then
  `screencapture -o -x -l <WINDOW_ID>`. In dark, the window frame (traffic lights, titlebar) of
  some windows still follows the system appearance, which stayed light for these shots.
- Menu, tray, context, and `children` states: a screen region (`screencapture -x -R`) over a plain
  gradient backdrop, with the menu opened through System Events on the app's own process. The
  light set was taken with the system in light mode, the dark set with the system in dark mode.
  The apps ran from the packaged `.app` layout, so the app menu carries the product name.
- `dmg`: the mounted DMG window from `dist/`.
- GPUI Fast (all states) and the GPUI `editor` pair were taken on 2026-12-30 on the current pins,
  with the system appearance matching the theme; the menu bar shows the wallpaper. The other shots
  of Rune, CPUI, and GPUI are older and show the pins of that time.
- `context` (CPUI): a window capture; `--state=context` sends the right click to row 3 itself.

## main

Main window with the custom titlebar and the list loaded from SQLite.

| Rune                                    | CPUI                                    | GPUI                                    | GPUI Fast                                         |
| --------------------------------------- | --------------------------------------- | --------------------------------------- | ------------------------------------------------- |
| ![rune main light](rune/light/main.png) | ![cpui main light](cpui/light/main.png) | ![gpui main light](gpui/light/main.png) | ![gpui-fast main light](gpui-fast/light/main.png) |
| ![rune main dark](rune/dark/main.png)   | ![cpui main dark](cpui/dark/main.png)   | ![gpui main dark](gpui/dark/main.png)   | ![gpui-fast main dark](gpui-fast/dark/main.png)   |

## main-native

Main window with `--native-titlebar`.

| Rune                                                  | CPUI                                                  | GPUI                                                  | GPUI Fast                                                       |
| ----------------------------------------------------- | ----------------------------------------------------- | ----------------------------------------------------- | --------------------------------------------------------------- |
| ![rune main-native light](rune/light/main-native.png) | ![cpui main-native light](cpui/light/main-native.png) | ![gpui main-native light](gpui/light/main-native.png) | ![gpui-fast main-native light](gpui-fast/light/main-native.png) |
| ![rune main-native dark](rune/dark/main-native.png)   | ![cpui main-native dark](cpui/dark/main-native.png)   | ![gpui main-native dark](gpui/dark/main-native.png)   | ![gpui-fast main-native dark](gpui-fast/dark/main-native.png)   |

## children

Main window and three child windows (frameless, translucent), captured as a screen region.

| Rune                                            | CPUI                                            | GPUI                                            | GPUI Fast                                                 |
| ----------------------------------------------- | ----------------------------------------------- | ----------------------------------------------- | --------------------------------------------------------- |
| ![rune children light](rune/light/children.png) | ![cpui children light](cpui/light/children.png) | ![gpui children light](gpui/light/children.png) | ![gpui-fast children light](gpui-fast/light/children.png) |
| ![rune children dark](rune/dark/children.png)   | ![cpui children dark](cpui/dark/children.png)   | ![gpui children dark](gpui/dark/children.png)   | ![gpui-fast children dark](gpui-fast/dark/children.png)   |

## fonts

Fonts window.

| Rune                                      | CPUI                                      | GPUI                                      | GPUI Fast                                           |
| ----------------------------------------- | ----------------------------------------- | ----------------------------------------- | --------------------------------------------------- |
| ![rune fonts light](rune/light/fonts.png) | ![cpui fonts light](cpui/light/fonts.png) | ![gpui fonts light](gpui/light/fonts.png) | ![gpui-fast fonts light](gpui-fast/light/fonts.png) |
| ![rune fonts dark](rune/dark/fonts.png)   | ![cpui fonts dark](cpui/dark/fonts.png)   | ![gpui fonts dark](gpui/dark/fonts.png)   | ![gpui-fast fonts dark](gpui-fast/dark/fonts.png)   |

## menu-app

macOS app-name menu open.

| Rune                                            | CPUI                                            | GPUI                                            | GPUI Fast                                                 |
| ----------------------------------------------- | ----------------------------------------------- | ----------------------------------------------- | --------------------------------------------------------- |
| ![rune menu-app light](rune/light/menu-app.png) | ![cpui menu-app light](cpui/light/menu-app.png) | ![gpui menu-app light](gpui/light/menu-app.png) | ![gpui-fast menu-app light](gpui-fast/light/menu-app.png) |
| ![rune menu-app dark](rune/dark/menu-app.png)   | ![cpui menu-app dark](cpui/dark/menu-app.png)   | ![gpui menu-app dark](gpui/dark/menu-app.png)   | ![gpui-fast menu-app dark](gpui-fast/dark/menu-app.png)   |

## menu-file

File menu open with the Recent submenu expanded.

| Rune                                              | CPUI                                              | GPUI                                              | GPUI Fast                                                   |
| ------------------------------------------------- | ------------------------------------------------- | ------------------------------------------------- | ----------------------------------------------------------- |
| ![rune menu-file light](rune/light/menu-file.png) | ![cpui menu-file light](cpui/light/menu-file.png) | ![gpui menu-file light](gpui/light/menu-file.png) | ![gpui-fast menu-file light](gpui-fast/light/menu-file.png) |
| ![rune menu-file dark](rune/dark/menu-file.png)   | ![cpui menu-file dark](cpui/dark/menu-file.png)   | ![gpui menu-file dark](gpui/dark/menu-file.png)   | ![gpui-fast menu-file dark](gpui-fast/dark/menu-file.png)   |

## tray

Tray menu open.

| Rune                                                                                                                                                                                               | CPUI                                    | GPUI                                    | GPUI Fast                                         |
| -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | --------------------------------------- | --------------------------------------- | ------------------------------------------------- |
| not available: Rune opens the tray menu only on a secondary click; System Events exposes only a primary press on the item (show or hide), so a script cannot open the menu. Manual capture needed. | ![cpui tray light](cpui/light/tray.png) | ![gpui tray light](gpui/light/tray.png) | ![gpui-fast tray light](gpui-fast/light/tray.png) |
| not available: Rune opens the tray menu only on a secondary click; System Events exposes only a primary press on the item (show or hide), so a script cannot open the menu. Manual capture needed. | ![cpui tray dark](cpui/dark/tray.png)   | ![gpui tray dark](gpui/dark/tray.png)   | ![gpui-fast tray dark](gpui-fast/dark/tray.png)   |

## tray-only

Cmd+Tab switcher and Dock with the app in tray-only mode (absent).

| Rune                                                                                 | CPUI                                                                                 | GPUI                                                                                 | GPUI Fast |
| ------------------------------------------------------------------------------------ | ------------------------------------------------------------------------------------ | ------------------------------------------------------------------------------------ | --------- |
| not available: The Cmd+Tab switcher needs a global keystroke. Manual capture needed. | not available: The Cmd+Tab switcher needs a global keystroke. Manual capture needed. | not available: The Cmd+Tab switcher needs a global keystroke. Manual capture needed. | todo      |
| not available: The Cmd+Tab switcher needs a global keystroke. Manual capture needed. | not available: The Cmd+Tab switcher needs a global keystroke. Manual capture needed. | not available: The Cmd+Tab switcher needs a global keystroke. Manual capture needed. | todo      |

## context

Context menu on a list row.

| Rune                                          | CPUI                                          | GPUI                                          | GPUI Fast                                               |
| --------------------------------------------- | --------------------------------------------- | --------------------------------------------- | ------------------------------------------------------- |
| ![rune context light](rune/light/context.png) | ![cpui context light](cpui/light/context.png) | ![gpui context light](gpui/light/context.png) | ![gpui-fast context light](gpui-fast/light/context.png) |
| ![rune context dark](rune/dark/context.png)   | ![cpui context dark](cpui/dark/context.png)   | ![gpui context dark](gpui/dark/context.png)   | ![gpui-fast context dark](gpui-fast/dark/context.png)   |

## about

Custom About window.

| Rune                                      | CPUI                                      | GPUI                                      | GPUI Fast                                           |
| ----------------------------------------- | ----------------------------------------- | ----------------------------------------- | --------------------------------------------------- |
| ![rune about light](rune/light/about.png) | ![cpui about light](cpui/light/about.png) | ![gpui about light](gpui/light/about.png) | ![gpui-fast about light](gpui-fast/light/about.png) |
| ![rune about dark](rune/dark/about.png)   | ![cpui about dark](cpui/dark/about.png)   | ![gpui about dark](gpui/dark/about.png)   | ![gpui-fast about dark](gpui-fast/dark/about.png)   |

## editor

Code editor with `sample.rs`.

| Rune                                        | CPUI                                        | GPUI                                        | GPUI Fast                                             |
| ------------------------------------------- | ------------------------------------------- | ------------------------------------------- | ----------------------------------------------------- |
| ![rune editor light](rune/light/editor.png) | ![cpui editor light](cpui/light/editor.png) | ![gpui editor light](gpui/light/editor.png) | ![gpui-fast editor light](gpui-fast/light/editor.png) |
| ![rune editor dark](rune/dark/editor.png)   | ![cpui editor dark](cpui/dark/editor.png)   | ![gpui editor dark](gpui/dark/editor.png)   | ![gpui-fast editor dark](gpui-fast/dark/editor.png)   |

## layout

Layout demo, left to right.

| Rune                                        | CPUI                                        | GPUI                                        | GPUI Fast                                             |
| ------------------------------------------- | ------------------------------------------- | ------------------------------------------- | ----------------------------------------------------- |
| ![rune layout light](rune/light/layout.png) | ![cpui layout light](cpui/light/layout.png) | ![gpui layout light](gpui/light/layout.png) | ![gpui-fast layout light](gpui-fast/light/layout.png) |
| ![rune layout dark](rune/dark/layout.png)   | ![cpui layout dark](cpui/dark/layout.png)   | ![gpui layout dark](gpui/dark/layout.png)   | ![gpui-fast layout dark](gpui-fast/dark/layout.png)   |

## layout-rtl

Layout demo with the right-to-left toggle on.

| Rune                                                | CPUI                                                | GPUI                                                                                | GPUI Fast |
| --------------------------------------------------- | --------------------------------------------------- | ----------------------------------------------------------------------------------- | --------- |
| ![rune layout-rtl light](rune/light/layout-rtl.png) | ![cpui layout-rtl light](cpui/light/layout-rtl.png) | not available: The app has no `layout-rtl` state; the toggle is only in the window. | todo      |
| ![rune layout-rtl dark](rune/dark/layout-rtl.png)   | ![cpui layout-rtl dark](cpui/dark/layout-rtl.png)   | not available: The app has no `layout-rtl` state; the toggle is only in the window. | todo      |

## files-csv

CSV file in the sortable table.

| Rune                                              | CPUI                                              | GPUI                                              | GPUI Fast                                                   |
| ------------------------------------------------- | ------------------------------------------------- | ------------------------------------------------- | ----------------------------------------------------------- |
| ![rune files-csv light](rune/light/files-csv.png) | ![cpui files-csv light](cpui/light/files-csv.png) | ![gpui files-csv light](gpui/light/files-csv.png) | ![gpui-fast files-csv light](gpui-fast/light/files-csv.png) |
| ![rune files-csv dark](rune/dark/files-csv.png)   | ![cpui files-csv dark](cpui/dark/files-csv.png)   | ![gpui files-csv dark](gpui/dark/files-csv.png)   | ![gpui-fast files-csv dark](gpui-fast/dark/files-csv.png)   |

## files-md

Markdown document rendered.

| Rune                                            | CPUI                                            | GPUI                                            | GPUI Fast                                                 |
| ----------------------------------------------- | ----------------------------------------------- | ----------------------------------------------- | --------------------------------------------------------- |
| ![rune files-md light](rune/light/files-md.png) | ![cpui files-md light](cpui/light/files-md.png) | ![gpui files-md light](gpui/light/files-md.png) | ![gpui-fast files-md light](gpui-fast/light/files-md.png) |
| ![rune files-md dark](rune/dark/files-md.png)   | ![cpui files-md dark](cpui/dark/files-md.png)   | ![gpui files-md dark](gpui/dark/files-md.png)   | ![gpui-fast files-md dark](gpui-fast/dark/files-md.png)   |

## webview

Web view on `https://browserleaks.com/webgl`.

| Rune                                          | CPUI                                          | GPUI                                          | GPUI Fast                                               |
| --------------------------------------------- | --------------------------------------------- | --------------------------------------------- | ------------------------------------------------------- |
| ![rune webview light](rune/light/webview.png) | ![cpui webview light](cpui/light/webview.png) | ![gpui webview light](gpui/light/webview.png) | ![gpui-fast webview light](gpui-fast/light/webview.png) |
| ![rune webview dark](rune/dark/webview.png)   | ![cpui webview dark](cpui/dark/webview.png)   | ![gpui webview dark](gpui/dark/webview.png)   | ![gpui-fast webview dark](gpui-fast/dark/webview.png)   |

## charts

Charts window with the live chart running.

| Rune                                        | CPUI                                        | GPUI                                        | GPUI Fast                                             |
| ------------------------------------------- | ------------------------------------------- | ------------------------------------------- | ----------------------------------------------------- |
| ![rune charts light](rune/light/charts.png) | ![cpui charts light](cpui/light/charts.png) | ![gpui charts light](gpui/light/charts.png) | ![gpui-fast charts light](gpui-fast/light/charts.png) |
| ![rune charts dark](rune/dark/charts.png)   | ![cpui charts dark](cpui/dark/charts.png)   | ![gpui charts dark](gpui/dark/charts.png)   | ![gpui-fast charts dark](gpui-fast/dark/charts.png)   |

## terminal

Terminal window after `ls -la` with colored output.

| Rune                                            | CPUI                                            | GPUI                                            | GPUI Fast                                                 |
| ----------------------------------------------- | ----------------------------------------------- | ----------------------------------------------- | --------------------------------------------------------- |
| ![rune terminal light](rune/light/terminal.png) | ![cpui terminal light](cpui/light/terminal.png) | ![gpui terminal light](gpui/light/terminal.png) | ![gpui-fast terminal light](gpui-fast/light/terminal.png) |
| ![rune terminal dark](rune/dark/terminal.png)   | ![cpui terminal dark](cpui/dark/terminal.png)   | ![gpui terminal dark](gpui/dark/terminal.png)   | ![gpui-fast terminal dark](gpui-fast/dark/terminal.png)   |

## dmg

Mounted DMG window.

| Rune                                  | CPUI                                  | GPUI                                  | GPUI Fast                                       |
| ------------------------------------- | ------------------------------------- | ------------------------------------- | ----------------------------------------------- |
| ![rune dmg light](rune/light/dmg.png) | ![cpui dmg light](cpui/light/dmg.png) | ![gpui dmg light](gpui/light/dmg.png) | ![gpui-fast dmg light](gpui-fast/light/dmg.png) |
| ![rune dmg dark](rune/dark/dmg.png)   | ![cpui dmg dark](cpui/dark/dmg.png)   | ![gpui dmg dark](gpui/dark/dmg.png)   | ![gpui-fast dmg dark](gpui-fast/dark/dmg.png)   |
