---
name: capture
description: Take screenshots or screencasts of the bench apps for the docs and the report - detect which capture tools this machine has, recommend one, then capture every app state the same way in light and dark. Works on macOS, Linux, and Windows with whatever tool is installed. Use when asked for screenshots, a screen recording, a demo clip, or to refresh docs/screenshots.
argument-hint: "[screenshot | screencast] [state|all] [rune|cpui|gpui|all] [light|dark|both]"
---

# Screenshots and screencasts

Captures for the report must look the same across apps: same display, same scale, window only,
same theme. The tool does not have to be the same on every machine, so detect first, recommend,
and then use what the user has. The hint is `$ARGUMENTS`.

## 1. Detect the tools

```sh
make capture-tools                # scripts/capture-tools.sh
```

It prints the OS, every screenshot and screencast tool found (best first, marked
`recommended`), and better tools that are missing. Tell the user what was found and what you
recommend, in one short list. Ask before using anything other than the recommended tool, and
never install a tool without the user's yes.

Recommendations, by OS:

| OS      | Screenshot                                                                 | Screencast                                                                                                                      |
| ------- | -------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------- |
| macOS   | `screencapture -o -x -l <window id>`: built in, window only, no shadow, 2x | Screendrop if installed (agents read and cut recordings through its MCP server); otherwise `screencapture -v`, then ffmpeg, OBS |
| Linux   | Wayland `grim` (+ `slurp`); X11 `maim -i <id>` or `import -window <id>`    | Wayland `wf-recorder`; X11 `ffmpeg -f x11grab`; OBS                                                                             |
| Windows | PowerShell `CopyFromScreen` with the window rect; ShareX                   | `ffmpeg -f gdigrab -i title=<title>`; OBS; ShareX                                                                               |

The user's own preference wins over this table when they state one (CleanShot X, Kap, Shottr,
Snipping Tool, and so on): use it and record which tool made the files.

## 2. Screenshots of app states

States and file names are fixed by `docs/test-app.md` "Screenshots": `main`, `main-native`,
`children`, `fonts`, `menu-app`, `menu-file`, `tray`, `tray-only`, `context`, `about`, `editor`,
`layout`, `files-csv`, `files-md`, `webview`, `charts`, `terminal`, `dmg`, in light and dark, into
`docs/screenshots/<key>/<state>-<light|dark>.png`.

Per app, per state, per theme (hold the screen lock from `AGENTS.md` "UI automation"):

1. Start the release binary: `apps/<key>-bench/target/release/<key>-bench --state=<state>
   --theme=<theme> --db=results/tmp/seed.db` (add `--http-base` for states that fetch).
2. Read stdout until `STATE_READY`; take the `WINDOW_ID=<id> NAME=...` line of the window to
   capture.
3. Capture the window by id with the chosen tool. On macOS:
   `screencapture -o -x -l <id> docs/screenshots/<key>/<state>-<theme>.png`.
4. Menus, the tray menu, the context menu, and the mounted DMG are not windows of the app: capture
   a screen region around them (`screencapture -x -R x,y,w,h` on macOS, `grim -g` on Wayland).
5. Quit the app (by its own menu path or by signal, never a global Cmd+Q).

Rules:

- Same display and scale for every app; record the scale in the commit message if it changed.
- Never retouch or crop an image differently per app. A state an app cannot show gets no file;
  `docs/screenshots/README.md` shows a placeholder and the KI number.
- `tray-only` needs Cmd+Tab and the Dock on screen: ask the user to take it, or capture the Dock
  region and say Cmd+Tab was not captured.
- Look at every image before committing it (open it, or read it as an image). A blank, half-drawn,
  or wrong-theme shot is retaken, not committed.
- Commit per framework: `docs(<key>): screenshots of <states>`, and update
  `docs/screenshots/README.md` when a state is added.

## 3. Screencasts

Demos listed in `docs/VERIFY.md` "Recordings": tray animation during Insert 10,000 Rows, live
resize, scrolling the grid and the Markdown view, theme switch with child windows open.

- Screendrop (macOS): the user records; agents can not start a capture. Ask the user to record,
  then use the Screendrop MCP tools: `list_recordings`, `get_recording`, `get_frame` to find the
  moments, `cut` and `export_video` to make the clip.
- `screencapture -v -V <seconds> -R x,y,w,h out.mov` (macOS), `wf-recorder -g "<geometry>" -f
  out.mp4` (Wayland), or ffmpeg on any OS: agents may start these only after the user agrees,
  because they record the whole screen region including anything else on it.
- Keep clips short (5 to 20 s), the same length and region for every app, and convert to MP4 (H.264)
  with ffmpeg when the tool wrote another format.
- Clips do not go into git unless the user asks; put them in `results/tmp/recordings/` and link
  or attach them where the user wants.

## 4. Report back

List the files written (or the clips exported), the tool used, any state that failed and why,
and anything the user must capture by hand.
