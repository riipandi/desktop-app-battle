#!/usr/bin/env bash
# List the screenshot and screencast tools on this machine and recommend one for each job.
set -euo pipefail

# shellcheck source=scripts/lib.sh
source "$(dirname "${BASH_SOURCE[0]}")/lib.sh"

usage() {
  cat <<USAGE
Usage: $SCRIPT_NAME

Detect the operating system and the capture tools installed, then print three sections:
"screenshot" and "screencast" (one line per tool found, the recommended one first and marked
"recommended") and "missing" (better tools that are not installed, with how to get them).
Nothing is captured and nothing is installed.

Order of preference:
  macOS    screenshot: screencapture (window by id, no shadow, scriptable)
           screencast: Screendrop (agents can read and cut recordings through its MCP server),
                       then screencapture -v, ffmpeg (avfoundation), OBS, Kap, CleanShot X
  Linux    screenshot: grim (Wayland), maim or import (X11), gnome-screenshot, spectacle
           screencast: wf-recorder (Wayland), ffmpeg (x11grab), OBS, Kooha
  Windows  screenshot: PowerShell with System.Drawing, ShareX, Snipping Tool
           screencast: ffmpeg (gdigrab), OBS, ShareX, Snipping Tool

Exit status: 0, or 1 when no screenshot tool is found.

Options:
  -h, --help   Show this help
USAGE
}

case "${1:-}" in
  -h | --help)
    usage
    exit 0
    ;;
  "") ;;
  *)
    usage >&2
    exit 2
    ;;
esac

have() { command -v "$1" >/dev/null 2>&1; }
mac_app() { [[ -d "/Applications/$1.app" || -d "$HOME/Applications/$1.app" ]]; }

SHOT=()
CAST=()
MISSING=()

case "$(uname -s)" in
  Darwin)
    os="macOS $(sw_vers -productVersion)"
    have screencapture && SHOT+=("screencapture: screencapture -o -x -l <window id> out.png (window only, 2x PNG)")
    mac_app CleanShot\ X && SHOT+=("CleanShot X: interactive, annotations")
    mac_app Shottr && SHOT+=("Shottr: interactive")
    if mac_app Screendrop; then
      CAST+=("Screendrop: the user records; agents read and export clips through the Screendrop MCP server")
    else
      MISSING+=("Screendrop: the recommended screencast app on macOS (agents can read and cut its recordings through its MCP server)")
    fi
    have screencapture && CAST+=("screencapture -v: built in, screen or region (-R x,y,w,h), -V <seconds> to stop, -k shows clicks")
    have ffmpeg && CAST+=("ffmpeg: ffmpeg -f avfoundation -framerate 60 -i \"<screen index>:none\" out.mp4 (list devices with -list_devices true)")
    mac_app OBS && CAST+=("OBS: window capture, best for long or high-quality recordings")
    mac_app Kap && CAST+=("Kap: simple region recording to MP4 or GIF")
    mac_app CleanShot\ X && CAST+=("CleanShot X: region recording")
    ;;
  Linux)
    os="Linux (${XDG_SESSION_TYPE:-unknown session})"
    if [[ "${XDG_SESSION_TYPE:-}" == "wayland" ]]; then
      have grim && SHOT+=("grim: grim -g \"\$(slurp)\" out.png (region), or a window rect from the compositor")
      have grim || MISSING+=("grim and slurp: Wayland screenshots (package grim, slurp)")
      have wf-recorder && CAST+=("wf-recorder: wf-recorder -g \"\$(slurp)\" -f out.mp4")
      have wf-recorder || MISSING+=("wf-recorder: Wayland screencast (package wf-recorder)")
    else
      have maim && SHOT+=("maim: maim -i <window id> out.png (window id from xdotool)")
      have import && SHOT+=("import (ImageMagick): import -window <window id> out.png")
      have maim || have import || MISSING+=("maim: X11 window screenshots (package maim)")
      have ffmpeg && CAST+=("ffmpeg: ffmpeg -f x11grab -framerate 60 -i \$DISPLAY out.mp4")
    fi
    have gnome-screenshot && SHOT+=("gnome-screenshot: gnome-screenshot -w -f out.png (focused window)")
    have spectacle && SHOT+=("spectacle: spectacle -a -b -n -o out.png (active window)")
    have obs && CAST+=("OBS: window or screen capture")
    have kooha && CAST+=("Kooha: simple screen recording")
    ;;
  MINGW* | MSYS* | CYGWIN*)
    os="Windows"
    have powershell.exe && SHOT+=("PowerShell: System.Drawing CopyFromScreen with the window rect (no install)")
    have ffmpeg && CAST+=("ffmpeg: ffmpeg -f gdigrab -framerate 60 -i title=\"<window title>\" out.mp4")
    have obs64.exe && CAST+=("OBS: window capture")
    MISSING+=("ShareX: screenshots and recordings with a CLI (https://getsharex.com)")
    SHOT+=("Snipping Tool: interactive (Win+Shift+S); also records the screen")
    ;;
  *) die "unsupported OS: $(uname -s)" ;;
esac

if ! have ffmpeg; then
  MISSING+=("ffmpeg: scriptable screencast on every OS, and to trim or convert recordings")
fi

printf 'os: %s\n\nscreenshot:\n' "$os"
first=1
for t in ${SHOT[@]+"${SHOT[@]}"}; do
  if [[ $first -eq 1 ]]; then
    printf '  %s  [recommended]\n' "$t"
    first=0
  else
    printf '  %s\n' "$t"
  fi
done
[[ ${#SHOT[@]} -gt 0 ]] || printf '  (none found)\n'
printf '\nscreencast:\n'
first=1
for t in ${CAST[@]+"${CAST[@]}"}; do
  if [[ $first -eq 1 ]]; then
    printf '  %s  [recommended]\n' "$t"
    first=0
  else
    printf '  %s\n' "$t"
  fi
done
[[ ${#CAST[@]} -gt 0 ]] || printf '  (none found)\n'
if [[ ${#MISSING[@]} -gt 0 ]]; then
  printf '\nmissing:\n'
  printf '  %s\n' "${MISSING[@]}"
fi

[[ ${#SHOT[@]} -gt 0 ]]
