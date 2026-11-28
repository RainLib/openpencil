#!/usr/bin/env bash
set -euo pipefail
here="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd -P)"
if [[ $# != 3 ]]; then
  printf 'Usage: %s OUT WEB_PACKAGE EXISTING_DAEMON\n' "$0" >&2
  exit 2
fi
out="$1"
bundle="$2"
export OPENPENCIL_REPLAY_DAEMON="$3"
export R107_REPO="${R107_REPO:-$PWD}"
for width in narrow wide; do
  for fixture in rectangles mixed; do
    node "$here/capture.mjs" pen "$out" "$width" "$fixture"
    node "$here/capture.mjs" op "$out" "$width" "$fixture" "$bundle"
  done
done
uv run --isolated --no-project --with 'pillow==13.0.0' python "$here/measure.py" "$out"
