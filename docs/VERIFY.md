# Manual verification checklist

Checks that need a person at the machine (plan phase 4): real clicks, key presses, trackpad
gestures, and System Settings changes that scripts cannot make. Each row points to the KI entry in
[`KNOWN_ISSUES.md`](../KNOWN_ISSUES.md) ("Not yet verified") that it closes.

Mark each cell `pass`, `fail` (add a note), or `n/a`, then tell the main session; it moves the KI
entry and the ledger cell.

Cells marked `auto` need nobody: on 2026-12-30 and 2026-12-31 an agent ran the check on the four
bundles in `dist/` with a real pointer, real key presses, System Events, real changes in System
Settings (all put back afterwards), and screenshots. For Keep Running the Dock click was replaced by
`open -a`, which sends the same reopen event. `fail` and `n/a` cells have a note under their table.
An empty cell needs a person.

For the swipe, open another page from Home first, so there is a page to go back to. Files keeps
sideways scrolling for the CSV table.

## Before you start

1. `make bundles`, then open the apps from `dist/` (deep links and Dock items need the bundle).
2. `make seed fixtures-files`, and `make serve` in another terminal for the update and HTTP checks.
3. Make sure no other app uses Ctrl+Opt+Cmd+; (the global hotkey; Ctrl+Opt+Cmd+B was held by another
   process, KI-042).
4. Test one app at a time; quit the others (they register the same file types).

## Tray, Dock, and menus

| Check                                                                                                      | Rune | CPUI | GPUI | GPUI Fast | KI                             |
| ---------------------------------------------------------------------------------------------------------- | ---- | ---- | ---- | --------- | ------------------------------ |
| Tray menu: Show, Hide, Open Window, Check for Updates…, Hide from Dock                                     | auto | auto | auto | auto      | KI-040, KI-045                 |
| Tray icon readable on a dark menu bar                                                                      | auto | auto | auto | auto      | KI-041                         |
| Tray icon readable on a light menu bar                                                                     |      | pass | pass |           | KI-041                         |
| Tray-only mode: Show from the tray brings the window to the front                                          | auto | auto | auto | auto      | KI-044, KI-045                 |
| Dock: right-click → Open Window                                                                            | auto | auto | auto | auto      | KI-115, KI-117, KI-131         |
| Dock: the badge counts child windows                                                                       | auto | auto | auto | auto      | KI-115, KI-117, KI-131, KI-172 |
| Settings → Launch at Login, then log out and in                                                            |      |      |      |           | KI-117, KI-131                 |
| App menu → About with Option held opens the standard About panel                                           | auto | auto | auto | auto      | KI-046                         |
| Services submenu filled                                                                                    | auto | auto | auto | auto      | KI-040                         |
| Help search finds menu items                                                                               | auto | auto | auto | auto      | KI-040                         |
| Titlebar drag moves the window; double-click zooms                                                         | auto | auto | auto | auto      | KI-040                         |
| A second double-click on the titlebar restores the size                                                    | auto | auto | fail | fail      | KI-171                         |
| Tray-only: Cmd+W and Cmd+Q close the windows and keep the app; opening the app again reopens main          | auto | auto | auto | auto      | KI-143, KI-144                 |
| Tray-only: the close button and tray Show; tray Quit exits                                                 | auto | auto | auto | auto      | KI-143, KI-144                 |
| Tray-only with a window open: menu bar shows; Dock icon shows until the last window closes                 | auto | auto | auto | auto      |                                |
| Keep Running When Closed on, regular mode: close main keeps Dock and tray; Dock click reopens; Cmd+Q quits | auto | auto | auto | auto      |                                |

- GPUI and GPUI Fast: the first double-click fills the screen; a second one does not bring the old
  size back (KI-171).

## Keyboard

| Check                                                           | Rune | CPUI | GPUI | GPUI Fast | KI             |
| --------------------------------------------------------------- | ---- | ---- | ---- | --------- | -------------- |
| Ctrl+Opt+Cmd+; shows and hides the main window from another app | auto | auto | auto | auto      | KI-042         |
| Cmd+[ and Cmd+] go back and forward between routes              | auto | auto | auto | auto      | KI-058, KI-069 |
| Ctrl+Cmd+S hides and shows the sidebar                          | auto | auto | auto | auto      | KI-120         |
| Menu shortcuts work while the web view has focus                | auto | auto | auto | auto      | KI-110, KI-129 |

## Mouse and trackpad

| Check                                                     | Rune | CPUI | GPUI | GPUI Fast | KI                     |
| --------------------------------------------------------- | ---- | ---- | ---- | --------- | ---------------------- |
| Two-finger swipe goes back                                |      |      |      |           | KI-058, KI-069         |
| Mouse back button goes back                               | auto | n/a  | auto | auto      | KI-057, KI-058, KI-069 |
| Charts: pinch to zoom the scatter plot                    |      | n/a  | pass |           | KI-102, KI-122         |
| Charts: Cmd-scroll zooms and scroll pans the scatter plot | auto | auto | auto | auto      | KI-122                 |
| Sidebar divider dragged below 120 px collapses it         | auto | auto | auto | auto      | KI-087, KI-120         |
| Scrollbar thumb drag                                      | auto | auto | auto | auto      | KI-104, KI-125         |
| Scrollbar track click (page), Option-click (jump)         | auto | n/a  | auto | auto      | KI-104, KI-123         |

- CPUI has no mouse back button event (KI-057) and no scrollbar track in the grid (KI-123).
- CPUI has no pinch event (KI-102).

## System Settings while the app runs

| Check                                                                   | Rune | CPUI | GPUI | GPUI Fast | KI                     |
| ----------------------------------------------------------------------- | ---- | ---- | ---- | --------- | ---------------------- |
| Appearance light ↔ dark: every open window follows                      | auto | auto | auto | auto      | KI-043                 |
| Accent color change; Increase contrast picks High Contrast under System | auto | auto | auto | auto      | KI-060, KI-073         |
| Reduce Motion on: the sidebar jumps instead of sliding                  | auto | auto | auto | auto      | KI-087, KI-120, KI-135 |
| Reduce Motion on: banners, windows, and chart bars do not move or scale |      | pass | pass |           | KI-087, KI-120, KI-135 |
| Show scroll bars: When scrolling, Always                                | auto | n/a  | auto | auto      | KI-104, KI-123, KI-125 |
| Show scroll bars: Automatic (follows the pointing device)               |      | pass | pass |           | KI-104, KI-125         |

- CPUI has no always-visible scroll bar in the grid (KI-123).

## Files, dialogs, drag and drop, notifications

| Check                                                                                    | Rune | CPUI | GPUI | GPUI Fast | KI                     |
| ---------------------------------------------------------------------------------------- | ---- | ---- | ---- | --------- | ---------------------- |
| File → Open File… panel; the chosen CSV and Markdown open                                | auto | auto | auto | auto      | KI-096, KI-112         |
| File → Export… and Import… panels; Choose Database…                                      | auto | auto | auto | auto      | KI-065, KI-079, KI-173 |
| Drop a CSV from Finder on the window opens the Files page; a `.json` on the grid imports | auto | auto | auto | auto      | KI-076, KI-096, KI-097 |
| Drag a row out to Finder                                                                 | auto | n/a  | auto | auto      | KI-075, KI-097         |
| Delete Row asks for confirmation                                                         | auto | auto | auto | auto      | KI-097                 |
| Watch: an editor saving the open file reloads the view                                   | auto | auto | auto | auto      | KI-112                 |
| Insert 10,000 Rows shows a notification; its Show button opens the app                   |      | pass | pass |           | KI-081, KI-089, KI-097 |

- CPUI has no drag source (KI-075).

## Text input and accessibility

| Check                                                               | Rune | CPUI | GPUI | GPUI Fast | KI                     |
| ------------------------------------------------------------------- | ---- | ---- | ---- | --------- | ---------------------- |
| Japanese and Pinyin composition in the search box and the editor    |      | pass | pass |           | KI-071, KI-072, KI-093 |
| Terminal: type in the shell, select with the mouse, Cmd+C and Cmd+V | auto | auto | auto | auto      | KI-107, KI-127         |
| Terminal: Japanese and Pinyin composition                           |      | pass |      |           | KI-107, KI-127         |
| VoiceOver reads the toolbar, the search box, and the grid rows      |      | pass | pass |           | KI-053, KI-071, KI-093 |

## Update, links, and storage

| Check                                                                                                                                                     | Rune | CPUI | GPUI | GPUI Fast | KI                     |
| --------------------------------------------------------------------------------------------------------------------------------------------------------- | ---- | ---- | ---- | --------- | ---------------------- |
| Check for Updates… → Install and Relaunch (needs `make update-e2e` setup)                                                                                 | auto | auto | auto | auto      | KI-136                 |
| `battle-<key>://row/12` sent with `open -a <bundle>` opens the row in that app                                                                            | auto | auto | auto | auto      | KI-114, KI-117, KI-130 |
| The same link clicked in Safari                                                                                                                           |      | pass | pass |           | KI-114, KI-117, KI-130 |
| Second launch brings the first window forward from behind another app                                                                                     | auto | auto | auto | auto      | KI-114, KI-130         |
| Keychain token from the bundled app; access prompt if any                                                                                                 |      | pass | pass |           | KI-132                 |
| Installed app after `make install-data`: grid loads `battle.db`; Help → Show Log Folder opens `~/Library/Logs/dev.battle.<key>` with startup and DB lines |      | pass | pass |           |                        |

## Recordings

Recorded on 2026-12-30 for the four apps, five clips of 5 to 8 s each, with `screencapture -v` (the
Screendrop MCP server can edit and export recordings but not start one). The files are
`<key>-<clip>.mov` and `.mp4` in `results/tmp/recordings/`, which is not committed.

| Clip        | Shows                                                                                        |
| ----------- | -------------------------------------------------------------------------------------------- |
| `scroll`    | The data grid, driven by `--scenario=scroll`                                                 |
| `md-scroll` | The Markdown view, driven by `--scenario=md-scroll`                                          |
| `theme`     | View → Theme: Dark, Light, High Contrast, System, with three child windows open              |
| `resize`    | The main window from 800 x 600 to 1200 x 900 and back, sized by System Events, not by a drag |
| `tray`      | The menu bar icon during Insert 10,000 Rows                                                  |

The clips show behavior, not smoothness: the recorder itself drops frames. Performance numbers come
from the benchmark.
