# Screenshots

The same screens for the three apps, light then dark, from
[`AGENTS.md`](../../AGENTS.md) "Screenshots". Each table has the light shot in the first row and
the dark shot in the second. Images are 2x PNGs.

How they were taken:

- Window states: `--state=<name> --theme=<light|dark>`, wait for `STATE_READY`, then
  `screencapture -o -x -l <WINDOW_ID>`. In dark, the window frame (traffic lights, titlebar) of
  some windows still follows the system appearance, which stayed light for these shots.
- Menu, tray, context, and `children` states: a screen region (`screencapture -x -R`) over a plain
  gradient backdrop, with the menu opened through System Events on the app's own process. The
  light set was taken with the system in light mode, the dark set with the system in dark mode.
  The apps ran from the packaged `.app` layout, so the app menu carries the product name.
- `dmg`: the mounted DMG window from `dist/`.

## main

Main window with the custom titlebar and the list loaded from SQLite.

| Rune                                    | CPUI                                    | GPUI                                    |
| --------------------------------------- | --------------------------------------- | --------------------------------------- |
| ![rune main light](rune/main-light.png) | ![cpui main light](cpui/main-light.png) | ![gpui main light](gpui/main-light.png) |
| ![rune main dark](rune/main-dark.png)   | ![cpui main dark](cpui/main-dark.png)   | ![gpui main dark](gpui/main-dark.png)   |

## main-native

Main window with `--native-titlebar`.

| Rune                                                  | CPUI                                                  | GPUI                                                  |
| ----------------------------------------------------- | ----------------------------------------------------- | ----------------------------------------------------- |
| ![rune main-native light](rune/main-native-light.png) | ![cpui main-native light](cpui/main-native-light.png) | ![gpui main-native light](gpui/main-native-light.png) |
| ![rune main-native dark](rune/main-native-dark.png)   | ![cpui main-native dark](cpui/main-native-dark.png)   | ![gpui main-native dark](gpui/main-native-dark.png)   |

## children

Main window and three child windows (frameless, translucent), captured as a screen region.

| Rune                                            | CPUI                                            | GPUI                                            |
| ----------------------------------------------- | ----------------------------------------------- | ----------------------------------------------- |
| ![rune children light](rune/children-light.png) | ![cpui children light](cpui/children-light.png) | ![gpui children light](gpui/children-light.png) |
| ![rune children dark](rune/children-dark.png)   | ![cpui children dark](cpui/children-dark.png)   | ![gpui children dark](gpui/children-dark.png)   |

## fonts

Fonts window.

| Rune                                      | CPUI                                      | GPUI                                      |
| ----------------------------------------- | ----------------------------------------- | ----------------------------------------- |
| ![rune fonts light](rune/fonts-light.png) | ![cpui fonts light](cpui/fonts-light.png) | ![gpui fonts light](gpui/fonts-light.png) |
| ![rune fonts dark](rune/fonts-dark.png)   | ![cpui fonts dark](cpui/fonts-dark.png)   | ![gpui fonts dark](gpui/fonts-dark.png)   |

## menu-app

macOS app-name menu open.

| Rune                                            | CPUI                                            | GPUI                                            |
| ----------------------------------------------- | ----------------------------------------------- | ----------------------------------------------- |
| ![rune menu-app light](rune/menu-app-light.png) | ![cpui menu-app light](cpui/menu-app-light.png) | ![gpui menu-app light](gpui/menu-app-light.png) |
| ![rune menu-app dark](rune/menu-app-dark.png)   | ![cpui menu-app dark](cpui/menu-app-dark.png)   | ![gpui menu-app dark](gpui/menu-app-dark.png)   |

## menu-file

File menu open with the Recent submenu expanded.

| Rune                                              | CPUI                                              | GPUI                                              |
| ------------------------------------------------- | ------------------------------------------------- | ------------------------------------------------- |
| ![rune menu-file light](rune/menu-file-light.png) | ![cpui menu-file light](cpui/menu-file-light.png) | ![gpui menu-file light](gpui/menu-file-light.png) |
| ![rune menu-file dark](rune/menu-file-dark.png)   | ![cpui menu-file dark](cpui/menu-file-dark.png)   | ![gpui menu-file dark](gpui/menu-file-dark.png)   |

## tray

Tray menu open.

| Rune                                                                                                                                                                                               | CPUI                                    | GPUI                                    |
| -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | --------------------------------------- | --------------------------------------- |
| not available: Rune opens the tray menu only on a secondary click; System Events exposes only a primary press on the item (show or hide), so a script cannot open the menu. Manual capture needed. | ![cpui tray light](cpui/tray-light.png) | ![gpui tray light](gpui/tray-light.png) |
| not available: Rune opens the tray menu only on a secondary click; System Events exposes only a primary press on the item (show or hide), so a script cannot open the menu. Manual capture needed. | ![cpui tray dark](cpui/tray-dark.png)   | ![gpui tray dark](gpui/tray-dark.png)   |

## tray-only

Cmd+Tab switcher and Dock with the app in tray-only mode (absent).

| Rune                                                                                 | CPUI                                                                                 | GPUI                                                                                 |
| ------------------------------------------------------------------------------------ | ------------------------------------------------------------------------------------ | ------------------------------------------------------------------------------------ |
| not available: The Cmd+Tab switcher needs a global keystroke. Manual capture needed. | not available: The Cmd+Tab switcher needs a global keystroke. Manual capture needed. | not available: The Cmd+Tab switcher needs a global keystroke. Manual capture needed. |
| not available: The Cmd+Tab switcher needs a global keystroke. Manual capture needed. | not available: The Cmd+Tab switcher needs a global keystroke. Manual capture needed. | not available: The Cmd+Tab switcher needs a global keystroke. Manual capture needed. |

## context

Context menu on a list row.

| Rune                                          | CPUI                                                                                                                                                                         | GPUI                                          |
| --------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | --------------------------------------------- |
| ![rune context light](rune/context-light.png) | not available: System Events listed only the three window buttons for the window, so a script cannot right-click a row; the state only selects row 2. Manual capture needed. | ![gpui context light](gpui/context-light.png) |
| ![rune context dark](rune/context-dark.png)   | not available: System Events listed only the three window buttons for the window, so a script cannot right-click a row; the state only selects row 2. Manual capture needed. | ![gpui context dark](gpui/context-dark.png)   |

## about

Custom About window.

| Rune                                      | CPUI                                      | GPUI                                      |
| ----------------------------------------- | ----------------------------------------- | ----------------------------------------- |
| ![rune about light](rune/about-light.png) | ![cpui about light](cpui/about-light.png) | ![gpui about light](gpui/about-light.png) |
| ![rune about dark](rune/about-dark.png)   | ![cpui about dark](cpui/about-dark.png)   | ![gpui about dark](gpui/about-dark.png)   |

## editor

Code editor with `sample.rs`.

| Rune                                        | CPUI                                        | GPUI                                        |
| ------------------------------------------- | ------------------------------------------- | ------------------------------------------- |
| ![rune editor light](rune/editor-light.png) | ![cpui editor light](cpui/editor-light.png) | ![gpui editor light](gpui/editor-light.png) |
| ![rune editor dark](rune/editor-dark.png)   | ![cpui editor dark](cpui/editor-dark.png)   | ![gpui editor dark](gpui/editor-dark.png)   |

## layout

Layout demo, left to right.

| Rune                                        | CPUI                                        | GPUI                                        |
| ------------------------------------------- | ------------------------------------------- | ------------------------------------------- |
| ![rune layout light](rune/layout-light.png) | ![cpui layout light](cpui/layout-light.png) | ![gpui layout light](gpui/layout-light.png) |
| ![rune layout dark](rune/layout-dark.png)   | ![cpui layout dark](cpui/layout-dark.png)   | ![gpui layout dark](gpui/layout-dark.png)   |

## layout-rtl

Layout demo with the right-to-left toggle on.

| Rune                                                | CPUI                                                | GPUI                                                                                |
| --------------------------------------------------- | --------------------------------------------------- | ----------------------------------------------------------------------------------- |
| ![rune layout-rtl light](rune/layout-rtl-light.png) | ![cpui layout-rtl light](cpui/layout-rtl-light.png) | not available: The app has no `layout-rtl` state; the toggle is only in the window. |
| ![rune layout-rtl dark](rune/layout-rtl-dark.png)   | ![cpui layout-rtl dark](cpui/layout-rtl-dark.png)   | not available: The app has no `layout-rtl` state; the toggle is only in the window. |

## files-csv

CSV file in the sortable table.

| Rune                                              | CPUI                                              | GPUI                                              |
| ------------------------------------------------- | ------------------------------------------------- | ------------------------------------------------- |
| ![rune files-csv light](rune/files-csv-light.png) | ![cpui files-csv light](cpui/files-csv-light.png) | ![gpui files-csv light](gpui/files-csv-light.png) |
| ![rune files-csv dark](rune/files-csv-dark.png)   | ![cpui files-csv dark](cpui/files-csv-dark.png)   | ![gpui files-csv dark](gpui/files-csv-dark.png)   |

## files-md

Markdown document rendered.

| Rune                                            | CPUI                                            | GPUI                                            |
| ----------------------------------------------- | ----------------------------------------------- | ----------------------------------------------- |
| ![rune files-md light](rune/files-md-light.png) | ![cpui files-md light](cpui/files-md-light.png) | ![gpui files-md light](gpui/files-md-light.png) |
| ![rune files-md dark](rune/files-md-dark.png)   | ![cpui files-md dark](cpui/files-md-dark.png)   | ![gpui files-md dark](gpui/files-md-dark.png)   |

## webview

Web view on `https://browserleaks.com/webgl`.

| Rune                                          | CPUI                                          | GPUI                                          |
| --------------------------------------------- | --------------------------------------------- | --------------------------------------------- |
| ![rune webview light](rune/webview-light.png) | ![cpui webview light](cpui/webview-light.png) | ![gpui webview light](gpui/webview-light.png) |
| ![rune webview dark](rune/webview-dark.png)   | ![cpui webview dark](cpui/webview-dark.png)   | ![gpui webview dark](gpui/webview-dark.png)   |

## charts

Charts window with the live chart running.

| Rune                                        | CPUI                                        | GPUI                                        |
| ------------------------------------------- | ------------------------------------------- | ------------------------------------------- |
| ![rune charts light](rune/charts-light.png) | ![cpui charts light](cpui/charts-light.png) | ![gpui charts light](gpui/charts-light.png) |
| ![rune charts dark](rune/charts-dark.png)   | ![cpui charts dark](cpui/charts-dark.png)   | ![gpui charts dark](gpui/charts-dark.png)   |

## terminal

Terminal window after `ls -la` with colored output.

| Rune                                            | CPUI                                            | GPUI                                            |
| ----------------------------------------------- | ----------------------------------------------- | ----------------------------------------------- |
| ![rune terminal light](rune/terminal-light.png) | ![cpui terminal light](cpui/terminal-light.png) | ![gpui terminal light](gpui/terminal-light.png) |
| ![rune terminal dark](rune/terminal-dark.png)   | ![cpui terminal dark](cpui/terminal-dark.png)   | ![gpui terminal dark](gpui/terminal-dark.png)   |

## dmg

Mounted DMG window.

| Rune                                  | CPUI                                  | GPUI                                  |
| ------------------------------------- | ------------------------------------- | ------------------------------------- |
| ![rune dmg light](rune/dmg-light.png) | ![cpui dmg light](cpui/dmg-light.png) | ![gpui dmg light](gpui/dmg-light.png) |
| ![rune dmg dark](rune/dmg-dark.png)   | ![cpui dmg dark](cpui/dmg-dark.png)   | ![gpui dmg dark](gpui/dmg-dark.png)   |
