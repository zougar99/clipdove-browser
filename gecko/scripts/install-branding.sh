#!/usr/bin/env bash
# This Source Code Form is subject to the terms of the Mozilla Public
# License, v. 2.0. If a copy of the MPL was not distributed with this
# file, You can obtain one at http://mozilla.org/MPL/2.0/.
#
# install-branding.sh - put ClipDove's name and pictures into a Mozilla source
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
BRAND_SRC="$GECKO_DIR/branding/clipdove"
[ -d "$BRAND_SRC" ] || die "cannot find branding at $BRAND_SRC"

# The tree to patch is either given as an argument or is the current folder.
TREE="${1:-$PWD}"
TREE="$(cd "$TREE" 2>/dev/null && pwd)" || die "no such folder: ${1:-$PWD}"

[ -f "$TREE/moz.configure" ] || die "$TREE does not look like a Mozilla source tree (no moz.configure)"
[ -d "$TREE/browser" ]       || die "$TREE has no browser/ folder"

say "source tree: $TREE"
say "branding:    $BRAND_SRC"

# --- 1. the branding folder -------------------------------------------------
DEST="$TREE/gecko/branding/clipdove"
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
  cp -n "$CONFVARS" "$CONFVARS.clipdove-orig" 2>/dev/null || true
  # Replace the default branding value, keep every other line untouched.
  python3 - "$CONFVARS" <<'PY'
import re, sys
path = sys.argv[1]
text = open(path, encoding="utf-8").read()
new, n = re.subn(
    r"^MOZ_BRANDING_DIRECTORY=.*$",
    "MOZ_BRANDING_DIRECTORY=gecko/branding/clipdove",
    text,
    count=1,
    flags=re.M,
)
if n == 0:
    sys.exit("no MOZ_BRANDING_DIRECTORY= line to replace")
open(path, "w", encoding="utf-8").write(new)
print("   MOZ_BRANDING_DIRECTORY=gecko/branding/clipdove")
PY
else
  warn "browser/confvars.sh missing; --with-branding in the mozconfig still works"
fi

# --- 3. the product preferences --------------------------------------------
PREFS_DEST="$TREE/gecko/distribution/defaults/preferences"
say "copying product preferences -> ${PREFS_DEST#$TREE/}"
mkdir -p "$PREFS_DEST"
cp -a "$GECKO_DIR/distribution/defaults/preferences/." "$PREFS_DEST/"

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

ClipDove's name and pictures are in place.

Next:
  cd $TREE
  ./mach bootstrap        # once, installs the compiler and the SDKs
  ./mach build            # the long part (see gecko/README.md)
  ./mach run              # start the browser you just built

To undo steps 1-3:
  rm -rf $DEST
  mv $CONFVARS.clipdove-orig $CONFVARS 2>/dev/null || true
EOF
