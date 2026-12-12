#!/usr/bin/env bash
# This Source Code Form is subject to the terms of the Mozilla Public
# License, v. 2.0. If a copy of the MPL was not distributed with this
# file, You can obtain one at http://mozilla.org/MPL/2.0/.
#
# make-assets-car.sh - build ClipDove's macOS asset catalog.
#
# macOS bundles carry an Assets.car file next to the .icns. It is a compiled
# catalogue and only Apple's own tool (actool, part of Xcode) can write it, so
# this step has to run on a Mac. Windows and Linux builds do not need it.
#
#     ./gecko/scripts/make-assets-car.sh
#
# Run it before ./mach build, once. It writes
# gecko/branding/clipdove/Assets.car.

set -euo pipefail

say() { printf '\033[1;36m==>\033[0m %s\n' "$*"; }
die() { printf '\033[1;31m x\033[0m %s\n' "$*" >&2; exit 1; }

[ "$(uname -s)" = "Darwin" ] || die "this step needs macOS (actool is an Apple tool)"

command -v xcrun >/dev/null || die "xcrun not found; install Xcode or the command line tools"

HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
BRAND="$HERE/../branding/clipdove"
BRAND="$(cd "$BRAND" && pwd)"

[ -f "$BRAND/assets/clipdove-logo-master.png" ] || die "missing the master picture"

TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT

# The catalogue layout actool expects: an .xcassets folder holding an
# AppIcon.appiconset with one PNG per slot plus a Contents.json that lists them.
ICONSET="$TMP/ClipDove.xcassets/AppIcon.appiconset"
mkdir -p "$ICONSET"

python3 - "$BRAND" "$ICONSET" <<'PY'
import json, os, sys
from PIL import Image

brand, iconset = sys.argv[1], sys.argv[2]
master = Image.open(os.path.join(brand, "assets", "clipdove-logo-master.png")).convert("RGBA")

# size in points -> pixel sizes and the macOS slot names
slots = [
    (16,  [1, 2], "icon_16x16"),
    (32,  [1, 2], "icon_32x32"),
    (128, [1, 2], "icon_128x128"),
    (256, [1, 2], "icon_256x256"),
    (512, [1, 2], "icon_512x512"),
]

images = []
for pt, scales, base in slots:
    for scale in scales:
        px = pt * scale
        name = f"{base}{'@2x' if scale == 2 else ''}.png"
        master.resize((px, px), Image.LANCZOS).save(os.path.join(iconset, name))
        images.append({
            "filename": name,
            "idiom": "mac",
            "scale": f"{scale}x",
            "size": f"{pt}x{pt}",
        })

with open(os.path.join(iconset, "Contents.json"), "w") as fh:
    json.dump({"images": images, "info": {"author": "clipdove", "version": 1}}, fh, indent=2)
print(f"   {len(images)} icon files written")
PY

say "compiling the catalogue with actool"
xcrun actool "$TMP/ClipDove.xcassets" \
  --compile "$TMP" \
  --platform macosx \
  --minimum-deployment-target 11.0 \
  --app-icon AppIcon \
  --output-partial-info-plist "$TMP/partial.plist" \
  >/dev/null

[ -f "$TMP/Assets.car" ] || die "actool did not produce Assets.car"

cp "$TMP/Assets.car" "$BRAND/Assets.car"
say "wrote $BRAND/Assets.car ($(wc -c < "$BRAND/Assets.car") bytes)"
say "now run ./mach build"
