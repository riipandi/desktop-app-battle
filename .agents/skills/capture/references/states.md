# Screenshot states

How to reach and capture each state, so every app is shot the same way. The list and the file layout
come from `docs/test-app.md` "Screenshots": `docs/screenshots/<key>/<light|dark>/<state>.png`.

Start every window state with:

```sh
apps/<key>-bench/target/release/<key>-bench --state=<state> --theme=<light|dark> \
  --db=results/tmp/seed.db [--http-base=http://127.0.0.1:<port>]
```

Wait for `STATE_READY` on stdout (30 s limit), then use the `WINDOW_ID=<id> NAME=<name>` line
named below. For region captures, also switch the system appearance to match the theme (System
Settings → Appearance, or `osascript -e 'tell app "System Events" to tell appearance preferences
to set dark mode to true'`) and restore it afterwards, because menus and window frames follow the
system, not `--theme`.

| State         | Capture               | Window or region                                                     | Must be visible                                                |
| ------------- | --------------------- | -------------------------------------------------------------------- | -------------------------------------------------------------- |
| `main`        | window                | `NAME=main`                                                          | custom titlebar with search, grid with 10,000 rows, status bar |
| `main-native` | window                | `NAME=main` (started with `--native-titlebar`)                       | the standard titlebar                                          |
| `children`    | region                | main window plus three child windows, over a plain backdrop          | frameless, rounded, translucent children                       |
| `fonts`       | window                | `NAME=fonts`                                                         | four families × three weights, the mixed-script line           |
| `menu-app`    | region                | the open app-name menu, opened by menu path through System Events    | every item of `docs/test-app.md` item 3, with shortcuts        |
| `menu-file`   | region                | File menu open with Recent expanded                                  | Recent with up to 3 entries                                    |
| `tray`        | region                | the open tray menu under the status item                             | the items and labels of `docs/design.md` "Tray menu"           |
| `tray-only`   | region, by the user   | Dock and the Cmd+Tab switcher with the app running in tray-only mode | the app absent from both                                       |
| `context`     | region (CPUI: window) | the context menu on row 3                                            | Copy Name, Copy as JSON, Delete Row                            |
| `about`       | window                | `NAME=about`                                                         | icon, version and build, framework and pin, links, credits     |
| `editor`      | window                | `NAME=editor`, code tab with `sample.rs`                             | line numbers, highlighting, current line                       |
| `layout`      | window                | `NAME=layout`; also `layout-rtl` with the RTL toggle on              | nested flex, grid, wrapping text, overlay                      |
| `files-csv`   | window                | `NAME=files`, CSV sorted by a visible column                         | the sort arrow on that column                                  |
| `files-md`    | window                | `NAME=files`, the Markdown document from the top                     | headings, a table, a highlighted code block, an image          |
| `webview`     | window                | `NAME=webview` (needs internet)                                      | the WebGL test page, the renderer string in the toolbar        |
| `charts`      | window                | `NAME=charts`, after a few seconds of the live chart                 | live lines moving, bar chart, scatter                          |
| `terminal`    | window                | `NAME=terminal`, after `ls -la`                                      | colored output in Obel Mono                                    |
| `dmg`         | region                | the mounted `.dmg` Finder window from `dist/`                        | background, app icon left, Applications right                  |

Known exceptions (keep them until fixed, and show a placeholder in `docs/screenshots/README.md`):

- Rune `tray`: Rune opens its tray menu only on a secondary click, which System Events cannot
  send to a status item; the user captures it by hand.
- `tray-only` in every app: needs Cmd+Tab held open; the user captures it.
- CPUI `context`: `--state=context` sends the right click itself, so it is a window capture.

## Region captures

1. Put a plain backdrop behind the app (a solid or gradient desktop), the same for every app.
2. Open the menu by path on the app's own process (target it by unix id when an installed copy
   with the same name may run): `tell process id <pid>` … `click menu bar item "File" of menu bar
   1`.
3. Read the menu's position and size from System Events (`position` and `size` of `menu 1`), add
   a 24 pt margin, and capture that rectangle (`screencapture -x -R x,y,w,h`).
4. Close the menu with a click elsewhere on your own window, not with Esc unless your app is
   frontmost.

## Checking an image

Open every image before committing it. Retake it when:

- it is blank, black, half drawn, or shows a loading state the state should be past;
- the theme is wrong (a light window frame in a dark shot is expected for window captures, noted
  in the README; a light menu in a dark region shot is not);
- the size differs from the same state in the other apps for a reason other than the framework.
