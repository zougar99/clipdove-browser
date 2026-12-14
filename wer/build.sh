#!/usr/bin/env bash
# Builds and lints the WER Shield extension.
#
# Both steps run every time on purpose. A package that lints clean is a package
# Firefox will install; a package that was only built is a guess. The tests are
# excluded from the zip - they are for us, not for the browser.
set -euo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
cd "$here"

WEB_EXT="${WEB_EXT:-web-ext}"
if ! command -v "$WEB_EXT" >/dev/null 2>&1; then
  echo "web-ext is not installed. npm install -g web-ext, or set WEB_EXT=/path/to/web-ext" >&2
  exit 1
fi

echo "== tests =="
node --test "test/core.test.js" "test/manifest.test.js"

echo "== lint =="
"$WEB_EXT" lint --source-dir "$here" --ignore-files "test/**" "dist/**" "build.sh"

echo "== package =="
"$WEB_EXT" build \
  --source-dir "$here" \
  --artifacts-dir "$here/dist" \
  --overwrite-dest \
  --ignore-files "test/**" "dist/**" "build.sh"

ls -l "$here/dist"
