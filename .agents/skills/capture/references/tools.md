# Capture tools by OS

Exact commands for the tools `scripts/capture-tools.sh` can find. Use the recommended tool unless
the user prefers another; record the tool in the commit message when it is not the recommended
one.

## Finding the window

| OS            | Window id or rectangle                                                                                                                                      |
| ------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------- |
| macOS         | The app prints `WINDOW_ID=<CGWindowID> NAME=<name>`; use it directly                                                                                        |
| Linux X11     | `xdotool search --pid <pid>` or `xdotool search --name "Battle <Name>"`; geometry with `xdotool getwindowgeometry <id>`                                     |
| Linux Wayland | No ids for clients: sway `swaymsg -t get_tree`, Hyprland `hyprctl clients -j`, GNOME and KDE through their screenshot portal; otherwise select with `slurp` |
| Windows       | PowerShell: `(Get-Process <name>).MainWindowHandle`, then `GetWindowRect` through `Add-Type` user32                                                         |

## Screenshots

| Tool                                       | Window                                                       | Region                                              | Notes                                                           |
| ------------------------------------------ | ------------------------------------------------------------ | --------------------------------------------------- | --------------------------------------------------------------- |
| `screencapture` (macOS)                    | `screencapture -o -x -l <id> out.png`                        | `screencapture -x -R x,y,w,h out.png`               | Recommended on macOS. `-o` no shadow, `-x` silent; 2x on Retina |
| `grim` (Wayland)                           | `grim -g "<x>,<y> <w>x<h>" out.png` from the compositor rect | `grim -g "$(slurp)" out.png`                        | Recommended on Wayland                                          |
| `maim` (X11)                               | `maim -i <id> out.png`                                       | `maim -g <w>x<h>+<x>+<y> out.png`                   | Recommended on X11                                              |
| `import` (ImageMagick, X11)                | `import -window <id> out.png`                                | `import -window root -crop <w>x<h>+<x>+<y> out.png` |                                                                 |
| `gnome-screenshot`                         | `gnome-screenshot -w -f out.png` (focused window)            | `gnome-screenshot -a -f out.png` (interactive)      |                                                                 |
| `spectacle` (KDE)                          | `spectacle -a -b -n -o out.png` (active window)              | `spectacle -r -b -n -o out.png` (interactive)       |                                                                 |
| PowerShell (Windows)                       | `CopyFromScreen` over the `GetWindowRect` rectangle          | `CopyFromScreen` over a given rectangle             | No install; save with `Bitmap.Save(..., Png)`                   |
| CleanShot X, Shottr, ShareX, Snipping Tool | interactive                                                  | interactive                                         | When the user prefers them; keep the same framing for every app |

## Screencasts

| Tool                     | Command                                                                                                           | Notes                                                           |
| ------------------------ | ----------------------------------------------------------------------------------------------------------------- | --------------------------------------------------------------- |
| Screendrop (macOS)       | The user records; agents use the MCP tools `list_recordings`, `get_recording`, `get_frame`, `cut`, `export_video` | Recommended on macOS: agents can find moments and cut clips     |
| `screencapture` (macOS)  | `screencapture -v -V <seconds> -R x,y,w,h -k out.mov`                                                             | Built in; `-k` shows clicks; region or full screen              |
| ffmpeg (macOS)           | `ffmpeg -f avfoundation -framerate 60 -capture_cursor 1 -i "<screen>:none" out.mp4`                               | List devices: `ffmpeg -f avfoundation -list_devices true -i ""` |
| `wf-recorder` (Wayland)  | `wf-recorder -g "$(slurp)" -f out.mp4`                                                                            | Recommended on Wayland                                          |
| ffmpeg (X11)             | `ffmpeg -f x11grab -framerate 60 -video_size <w>x<h> -i $DISPLAY+<x>,<y> out.mp4`                                 | Recommended on X11                                              |
| ffmpeg (Windows)         | `ffmpeg -f gdigrab -framerate 60 -i title="Battle <Name>" out.mp4`                                                | Records one window by title                                     |
| OBS                      | Window capture source, recording to MP4                                                                           | Best for long or high-quality recordings, any OS                |
| Kap, CleanShot X, ShareX | interactive                                                                                                       | When the user prefers them                                      |

## Normalising clips

Make every app's clip comparable before sharing it:

```sh
# Trim to a window of time, scale to 1280 px wide, H.264, no audio:
ffmpeg -ss <start> -to <end> -i in.mov -vf "scale=1280:-2" -c:v libx264 -crf 20 -pix_fmt yuv420p -an out.mp4
```

Same length, same region size, same frame rate for every app in one comparison.
