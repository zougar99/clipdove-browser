#!/usr/bin/env bash
# This Source Code Form is subject to the terms of the Mozilla Public
# License, v. 2.0. If a copy of the MPL was not distributed with this
# file, You can obtain one at http://mozilla.org/MPL/2.0/.
#
# install-branding.sh - put WER's name and pictures into a Mozilla source
# tree.
#
# A Gecko browser is not a program you write from nothing: it is Mozilla's
# engine, rebuilt with your own name on it. This script does the "your own
# name" part. Run it inside a clone of the firefox source:
#
#     git clone --depth 1 https://github.com/mozilla-firefox/firefox.git firefox
#     cd firefox
#     /path/to/clipdove-browser/gecko/scripts/install-branding.sh
#
# After that, see gecko/README.md for the build itself.
#
# Nothing here needs root, and nothing is downloaded.

set -euo pipefail

say()  { printf '\033[1;36m==>\033[0m %s\n' "$*"; }
warn() { printf '\033[1;33m  !\033[0m %s\n' "$*"; }
die()  { printf '\033[1;31m x\033[0m %s\n' "$*" >&2; exit 1; }

# --- where are we -----------------------------------------------------------
GECKO_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
BRAND_SRC="$GECKO_DIR/browser/branding/wer"
[ -d "$BRAND_SRC" ] || die "cannot find branding at $BRAND_SRC"

# The tree to patch is either given as an argument or is the current folder.
TREE="${1:-$PWD}"
TREE="$(cd "$TREE" 2>/dev/null && pwd)" || die "no such folder: ${1:-$PWD}"

[ -f "$TREE/moz.configure" ] || die "$TREE does not look like a Mozilla source tree (no moz.configure)"
[ -d "$TREE/browser" ]       || die "$TREE has no browser/ folder"

say "source tree: $TREE"
say "branding:    $BRAND_SRC"

# --- 1. the branding folder -------------------------------------------------
DEST="$TREE/browser/branding/wer"
say "copying branding -> ${DEST#$TREE/}"
mkdir -p "$DEST"
# -a keeps the pictures byte for byte; the master art and the tools are ours to
# keep, so they come along too.
cp -a "$BRAND_SRC/." "$DEST/"

# --- 2. nothing about "Firefox" in the product name -------------------------
# Mozilla's own confvars.sh keeps its defaults. We only make sure our folder
# is the one the platform treats as the default branding for a plain
# `mach build` that does not pass --with-branding.
CONFVARS="$TREE/browser/confvars.sh"
if [ -f "$CONFVARS" ]; then
  say "pointing browser/confvars.sh at our branding"
  cp -n "$CONFVARS" "$CONFVARS.wer-orig" 2>/dev/null || true
  # Replace the default branding value, keep every other line untouched.
  #
  # Only the first line matters. Mozilla's confvars.sh also carries
  # MOZ_OFFICIAL_BRANDING_DIRECTORY=..., which points at the folder used for
  # release builds; rewriting that too would put our unofficial name on a
  # build that is supposed to stay distinguishable from it.
  python3 - "$CONFVARS" <<'PY'
import re, sys
path = sys.argv[1]
text = open(path, encoding="utf-8").read()
new, n = re.subn(
    r"^MOZ_BRANDING_DIRECTORY=.*$",
    "MOZ_BRANDING_DIRECTORY=browser/branding/wer",
    text,
    count=1,
    flags=re.M,
)
if n == 0:
    sys.exit("no MOZ_BRANDING_DIRECTORY= line to replace")
open(path, "w", encoding="utf-8").write(new)
print("   MOZ_BRANDING_DIRECTORY=browser/branding/wer")
PY
else
  warn "browser/confvars.sh missing; --with-branding in the mozconfig still works"
fi

# The product preferences travel with the branding folder: Mozilla's branding
# hook packs pref/firefox-branding.js into browser/defaults/preferences/, and
# that is the only path a build made from source reads. A distribution/ folder
# is for repackagers and is not picked up by `mach build`.

# --- 4. a build configuration to start from --------------------------------
say "installing a mozconfig (does not overwrite one you already have)"
for plat in linux macos windows; do
  src="$GECKO_DIR/mozconfig/mozconfig-$plat"
  dst="$TREE/mozconfig-$plat"
  [ -f "$src" ] && [ ! -f "$dst" ] && cp "$src" "$dst"
done
if [ ! -f "$TREE/.mozconfig" ]; then
  case "$(uname -s)" in
    Darwin) cp "$GECKO_DIR/mozconfig/mozconfig-macos"   "$TREE/.mozconfig" ;;
    MINGW*|MSYS*|CYGWIN*) cp "$GECKO_DIR/mozconfig/mozconfig-windows" "$TREE/.mozconfig" ;;
    *)      cp "$GECKO_DIR/mozconfig/mozconfig-linux"   "$TREE/.mozconfig" ;;
  esac
  say "wrote .mozconfig"
else
  warn ".mozconfig already exists; left alone"
fi

cat <<EOF

WER's name and pictures are in place.

Next:
  cd $TREE
  ./mach bootstrap        # once, installs the compiler and the SDKs
  ./mach build            # the long part (see gecko/README.md)
  ./mach run              # start the browser you just built

To undo steps 1-3:
  rm -rf $DEST
  mv $CONFVARS.wer-orig $CONFVARS 2>/dev/null || true
EOF
