---
name: capture
description: Take screenshots or screencasts of the bench apps for the docs and the report - detect which capture tools this machine has, recommend one, respect the user's preferred tool, then capture every app state the same way in light and dark. Works on macOS, Linux, and Windows. Use when asked for screenshots, a screen recording, a demo clip, or to refresh docs/screenshots.
argument-hint: "[screenshot | screencast] [state|all] [rune|cpui|gpui|gpui-fast|all] [light|dark|both]"
---

# Screenshots and screencasts

Captures in the report must be comparable: the same state, display, scale, framing, and theme for
every app. The tool may differ per machine and per user, so detect first, recommend, and then use
what the user has. The hint is `$ARGUMENTS`; defaults are `screenshot all all both`.

## References

| File                                         | Use it for                                                         |
| -------------------------------------------- | ------------------------------------------------------------------ |
| [references/states.md](references/states.md) | How to reach each state, window or region, what must be visible    |
| [references/tools.md](references/tools.md)   | Exact commands per tool and OS, finding windows, normalising clips |

## 1. Detect and agree on the tool

```sh
make capture-tools              # scripts/capture-tools.sh
```

Tell the user, in one short list: the OS, the recommended screenshot and screencast tool, the
other tools found, and any better tool that is missing. Then:

- If the user named a tool before, use it (and say so).
- If the recommended tool is present, use it without asking.
- Otherwise ask which installed tool to use. Never install a tool without the user's yes.

Recommended by default: macOS `screencapture` for screenshots and Screendrop for screencasts;
Wayland `grim` and `wf-recorder`; X11 `maim` and ffmpeg; Windows PowerShell and ffmpeg (details in
`references/tools.md`).

## 2. Prepare

- Permissions: the terminal needs Screen Recording (and Accessibility for menu clicks). A black or
  empty image means it is missing; ask the user to grant it.
- Hold the screen lock from `AGENTS.md` "UI automation" for the capture session of one app, and
  release it between apps.
- Release binaries up to date (`make build APP=<key>`), seed data present (`make seed`), an
  internet connection for `webview`, and `make serve` or `--http-base` for HTTP states.
- Note the display and scale; every app is shot on the same display.
- Record the current system appearance and restore it when done.

## 3. Screenshots

For each app, each state in `references/states.md`, each theme:

1. Launch with `--state=<state> --theme=<theme>` and wait for `STATE_READY`.
2. Window states: capture the `WINDOW_ID` of the named window. Region states: open the menu by path
   on the app's own process (by unix id), read its frame, capture the rectangle plus a 24 pt
   margin.
3. Write `docs/screenshots/<key>/<theme>/<state>.png`.
4. Quit the app by its own menu path or by signal, never with a global Cmd+Q.
5. Open the image and check it against "Checking an image" in `references/states.md`; retake on
   any failure.

Never retouch, crop, or scale one app's image differently from the others. A state an app cannot
show gets no file; `docs/screenshots/README.md` shows a placeholder with the reason and KI number.

## 4. Screencasts

Demos come from `docs/VERIFY.md` "Recordings": tray animation during Insert 10,000 Rows, live
resize, scrolling the grid and the Markdown view, theme switch with child windows open.

- Screendrop: the user records (agents cannot start a capture). Find the moments with
  `get_recording`, `get_input_events`, and `get_frame`, cut with `cut`, export with
  `export_video`.
- Command-line recorders (`screencapture -v`, `wf-recorder`, ffmpeg): start one only after the user
  agrees, because they record everything in the region.
- Same length (5 to 20 s), region size, and frame rate for every app; normalise with the ffmpeg
  command in `references/tools.md`.
- Clips go to `results/tmp/recordings/<key>-<demo>.mp4` and are not committed unless the user asks.

## 5. Commit and document

- One commit per framework: `docs(<key>): screenshots of <states or "all states">`, PNG only.
- Update `docs/screenshots/README.md` when a state is added, removed, or becomes a placeholder,
  and note the tool when it was not the recommended one.
- Run `make parity` afterwards: its "Screenshots" section should list only the known exceptions.

## Reporting back

| Part         | Content                                                                 |
| ------------ | ----------------------------------------------------------------------- |
| Tool         | Which tool was used and why (recommended, user preference, only option) |
| Written      | Files per app and theme, or clips exported with their paths             |
| Failed       | Each state that failed, with the reason                                 |
| For the user | States only a person can capture (Rune `tray`, every `tray-only`)       |
