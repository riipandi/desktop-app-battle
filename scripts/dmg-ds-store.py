"""Write the Finder view of a mounted DMG into its .DS_Store, without Finder.

Usage (from scripts/package-macos.sh, which provides the packages through uv):
  uv run --with ds_store --with mac_alias python -I scripts/dmg-ds-store.py <mount> <app-name>

<mount> is the mounted volume (/Volumes/<Product>) and must hold .background/background.tiff,
<app-name> is the bundle file name ("Battle Rune.app"). The view matches docs/test-app.md
"Packaging stage": icon view, no toolbar or status bar, window {200,120,860,520}, icon size 128,
text size 12, not arranged, the background picture, the app at (165,190), Applications at
(495,190). Exits non-zero if the written file does not read back with those values.
"""

import os
import sys

from ds_store import DSStore
from mac_alias import Alias, Bookmark

BOUNDS = (200, 120, 860, 520)  # left, top, right, bottom
APP_POS = (165, 190)
APPS_POS = (495, 190)
BG = ".background/background.tiff"


def write(mount, app):
    bg = os.path.join(mount, BG)
    if not os.path.isfile(bg):
        sys.exit(f"missing {bg}")
    left, top, right, bottom = BOUNDS
    path = os.path.join(mount, ".DS_Store")
    if os.path.exists(path):
        os.remove(path)
    with DSStore.open(path, "w+") as d:
        d["."]["vSrn"] = ("long", 1)
        d["."]["bwsp"] = {
            "WindowBounds": f"{{{{{left}, {top}}}, {{{right - left}, {bottom - top}}}}}",
            "ShowToolbar": False,
            "ShowStatusBar": False,
            "ShowPathbar": False,
            "ShowSidebar": False,
            "ContainerShowSidebar": False,
            "ShowTabView": False,
            "PreviewPaneVisibility": False,
        }
        d["."]["icvp"] = {
            "viewOptionsVersion": 1,
            "arrangeBy": "none",
            "backgroundType": 2,  # 2 = picture
            "backgroundColorRed": 1.0,
            "backgroundColorGreen": 1.0,
            "backgroundColorBlue": 1.0,
            "backgroundImageAlias": Alias.for_file(bg).to_bytes(),
            "iconSize": 128.0,
            "textSize": 12.0,
            "labelOnBottom": True,
            "showItemInfo": False,
            "showIconPreview": True,
            "gridOffsetX": 0.0,
            "gridOffsetY": 0.0,
            "gridSpacing": 100.0,
            "scrollPositionX": 0.0,
            "scrollPositionY": 0.0,
        }
        d["."]["pBBk"] = Bookmark.for_file(bg)  # Finder 10.10+ reads the bookmark first
        d[app]["Iloc"] = APP_POS
        d["Applications"]["Iloc"] = APPS_POS
    return path


def check(path, app):
    with DSStore.open(path, "r") as d:
        icvp, bwsp = d["."]["icvp"], d["."]["bwsp"]
        ok = (
            icvp["backgroundType"] == 2
            and icvp["arrangeBy"] == "none"
            and icvp["iconSize"] == 128.0
            and icvp["textSize"] == 12.0
            and Alias.from_bytes(icvp["backgroundImageAlias"]).target.filename == "background.tiff"
            and bwsp["WindowBounds"] == "{{200, 120}, {660, 400}}"
            and not bwsp["ShowToolbar"]
            and not bwsp["ShowStatusBar"]
            and tuple(d[app]["Iloc"]) == APP_POS
            and tuple(d["Applications"]["Iloc"]) == APPS_POS
        )
    if not ok:
        sys.exit(f"{path} does not read back with the expected view")


if __name__ == "__main__":
    if len(sys.argv) != 3:
        sys.exit(__doc__)
    ds = write(sys.argv[1], sys.argv[2])
    check(ds, sys.argv[2])
