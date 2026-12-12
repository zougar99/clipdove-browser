#!/usr/bin/env bash
# This Source Code Form is subject to the terms of the Mozilla Public
# License, v. 2.0. If a copy of the MPL was not distributed with this
# file, You can obtain one at http://mozilla.org/MPL/2.0/.
#
# get-gecko.sh - bring down Mozilla's source and put ClipDove's name on it.
#
#     gecko/scripts/get-gecko.sh [/path/to/parent-folder]
#
# It clones the browser source (a shallow clone is used, about 2-3 GB), runs
# install-branding.sh inside it, and tells you what to type next. It does not
# start a build: a full build needs a toolchain from `mach bootstrap` and a
# few hours of machine time, and it is the one step that must happen on your
# own computer rather than in a small sandbox.

set -euo pipefail

say()  { printf '\033[1;36m==>\033[0m %s\n' "$*"; }
die()  { printf '\033[1;31m x\033[0m %s\n' "$*" >&2; exit 1; }

GECKO_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
PARENT="${1:-$(dirname "$GECKO_DIR")}"
TREE="$PARENT/firefox"

command -v git >/dev/null || die "git is not installed"

if [ -d "$TREE/.git" ]; then
  say "a source tree is already at $TREE; re-using it"
else
  say "cloning Mozilla's source into $TREE"
  say "(shallow: one commit of history, still most of the tree)"
  git clone --depth 1 https://github.com/mozilla-firefox/firefox.git "$TREE"
fi

say "installing ClipDove onto the tree"
"$GECKO_DIR/scripts/install-branding.sh" "$TREE"

cat <<EOF

Source tree:  $TREE
Your branding: $TREE/gecko/branding/clipdove

Build it on a machine with a real toolchain:
  cd $TREE
  ./mach bootstrap
  ./mach build
  ./mach run

Read $GECKO_DIR/README.md for what each step needs.
EOF
