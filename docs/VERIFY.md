# Manual verification checklist

Checks that need a person at the machine (plan phase 4): real clicks, key presses, trackpad
gestures, and System Settings changes that scripts cannot make. Each row points to the KI entry in
[`KNOWN_ISSUES.md`](../KNOWN_ISSUES.md) ("Not yet verified") that it closes.

Mark each cell `pass`, `fail` (add a note), or `n/a`, then tell the main session; it moves the KI
entry and the ledger cell.

Cells marked `auto` need nobody: on 2026-12-30 an agent ran the check on the four bundles in `dist/`
with key events sent to the app's process, System Events, and screenshots. For Keep Running the Dock
click was replaced by `open -a`, which sends the same reopen event. An empty cell needs a person.

## Before you start

1. `make bundles`, then open the apps from `dist/` (deep links and Dock items need the bundle).
2. `make seed fixtures-files`, and `make serve` in another terminal for the update and HTTP checks.
3. Make sure no other app uses Ctrl+Opt+Cmd+; (the global hotkey; Ctrl+Opt+Cmd+B was held by another
   process, KI-042).
4. Test one app at a time; quit the others (they register the same file types).

## Tray, Dock, and menus

| Check                                                                                                      | Rune | CPUI | GPUI | GPUI Fast | KI                     |
| ---------------------------------------------------------------------------------------------------------- | ---- | ---- | ---- | --------- | ---------------------- |
| Tray menu: Show, Hide, Open Window, Check for Updates…, Hide from Dock                                     |      |      |      |           | KI-040, KI-045         |
| Tray icon readable on a light and a dark menu bar                                                          |      |      |      |           | KI-041                 |
| Tray-only mode: Show from the tray brings the window to the front                                          |      |      |      |           | KI-044, KI-045         |
| Dock: right-click → Open Window; badge counts child windows                                                |      |      |      |           | KI-115, KI-117, KI-131 |
| Settings → Launch at Login, then log out and in                                                            |      |      |      |           | KI-117, KI-131         |
| App menu → About with Option held opens the standard About panel                                           |      |      |      |           | KI-046                 |
| Services submenu filled                                                                                    | auto | auto | auto | auto      | KI-040                 |
| Help search finds menu items                                                                               |      |      |      |           | KI-040                 |
| Titlebar drag moves the window; double-click zooms                                                         |      |      |      |           | KI-040                 |
| Tray-only: Cmd+W and Cmd+Q close the windows and keep the app; opening the app again reopens main          | auto | auto | auto | auto      | KI-143, KI-144         |
| Tray-only: the close button and tray Show; tray Quit exits                                                 |      |      |      |           | KI-143, KI-144         |
| Tray-only with a window open: menu bar shows; Dock icon shows until the last window closes                 |      |      |      |           |                        |
| Keep Running When Closed on, regular mode: close main keeps Dock and tray; Dock click reopens; Cmd+Q quits | auto | auto | auto | auto      |                        |

## Keyboard

| Check                                                           | Rune | CPUI | GPUI | GPUI Fast | KI             |
| --------------------------------------------------------------- | ---- | ---- | ---- | --------- | -------------- |
| Ctrl+Opt+Cmd+; shows and hides the main window from another app | auto | auto | auto | auto      | KI-042         |
| Cmd+[ and Cmd+] go back and forward between routes              | auto | auto | auto | auto      | KI-058, KI-069 |
| Ctrl+Cmd+S hides and shows the sidebar                          | auto | auto | auto | auto      | KI-120         |
| Menu shortcuts work while the web view has focus                |      |      |      |           | KI-110, KI-129 |

## Mouse and trackpad

| Check                                                         | Rune | CPUI | GPUI | GPUI Fast | KI             |
| ------------------------------------------------------------- | ---- | ---- | ---- | --------- | -------------- |
| Two-finger swipe goes back; mouse back button goes back       |      |      |      |           | KI-058, KI-069 |
| Charts: pinch to zoom and scroll to pan the scatter plot      |      |      |      |           | KI-122         |
| Sidebar divider dragged below 120 px collapses it             |      |      |      |           | KI-087, KI-120 |
| Scrollbar thumb drag, track click (page), Option-click (jump) |      |      |      |           | KI-104, KI-125 |

## System Settings while the app runs

| Check                                                                   | Rune | CPUI | GPUI | GPUI Fast | KI                     |
| ----------------------------------------------------------------------- | ---- | ---- | ---- | --------- | ---------------------- |
| Appearance light ↔ dark: every open window follows                      | auto | auto | auto | auto      | KI-043                 |
| Accent color change; Increase contrast picks High Contrast under System |      |      |      |           | KI-060, KI-073         |
| Reduce Motion on: no movement or scaling, fades only                    |      |      |      |           | KI-087, KI-120, KI-135 |
| Show scroll bars: Automatic, When scrolling, Always                     |      |      |      |           | KI-104, KI-125         |

## Files, dialogs, drag and drop, notifications

| Check                                                                  | Rune | CPUI | GPUI | GPUI Fast | KI                     |
| ---------------------------------------------------------------------- | ---- | ---- | ---- | --------- | ---------------------- |
| File → Open File… panel; the chosen CSV and Markdown open              |      |      |      |           | KI-096, KI-112         |
| File → Export… and Import… panels; Choose Database…                    |      |      |      |           | KI-065, KI-079         |
| Drop a CSV from Finder on the Files window; a `.json` on the grid      |      |      |      |           | KI-076, KI-096, KI-097 |
| Drag a row out to Finder                                               |      |      |      |           | KI-097                 |
| Delete Row asks for confirmation                                       |      |      |      |           | KI-097                 |
| Watch: an editor saving the open file reloads the view                 |      |      |      |           | KI-112                 |
| Insert 10,000 Rows shows a notification; its Show button opens the app |      |      |      |           | KI-081, KI-089, KI-097 |

## Text input and accessibility

| Check                                                                    | Rune | CPUI | GPUI | GPUI Fast | KI                     |
| ------------------------------------------------------------------------ | ---- | ---- | ---- | --------- | ---------------------- |
| Japanese and Pinyin composition in the search box and the editor         |      |      |      |           | KI-071, KI-072, KI-093 |
| Terminal: type in the shell, select with the mouse, Cmd+C and Cmd+V, IME |      |      |      |           | KI-107, KI-127         |
| VoiceOver reads the toolbar, the search box, and the grid rows           |      |      |      |           | KI-053, KI-071, KI-093 |

## Update, links, and storage

| Check                                                                                                                                                     | Rune | CPUI | GPUI | GPUI Fast | KI                     |
| --------------------------------------------------------------------------------------------------------------------------------------------------------- | ---- | ---- | ---- | --------- | ---------------------- |
| Check for Updates… → Install and Relaunch (needs `make update-e2e` setup)                                                                                 |      |      |      |           | KI-136                 |
| `battle-<key>://row/12` sent with `open -a <bundle>` opens the row in that app                                                                            | auto | auto | auto | auto      | KI-114, KI-117, KI-130 |
| The same link clicked in Safari (with one copy of the app on the machine, KI-164)                                                                         |      |      |      |           | KI-114, KI-117, KI-130 |
| Second launch brings the first window forward from behind another app                                                                                     | auto | auto | auto | auto      | KI-114, KI-130         |
| Keychain token from the bundled app; access prompt if any                                                                                                 |      |      |      |           | KI-132                 |
| Installed app after `make install-data`: grid loads `battle.db`; Help → Show Log Folder opens `~/Library/Logs/dev.battle.<key>` with startup and DB lines |      |      |      |           |                        |

## Recordings (Screendrop)

Record each with Screendrop, one app at a time; agents cut clips through the Screendrop MCP
server.

- Tray animation during "Insert 10,000 Rows".
- Live resize of the main window.
- Scrolling the data grid and the Markdown view.
- Theme switch (View → Theme) with child windows open.
