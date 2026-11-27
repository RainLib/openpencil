#!/usr/bin/env bash
# Recompute from raw Chrome/Skia evidence, with no browser or network.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
raw="${1:?Usage: recompute.sh /absolute/raw /absolute/output}"
out="${2:?Choose a directory for the derived results}"
mkdir -p "$out"
export PYTHONDONTWRITEBYTECODE=1
python3 "$here/measure.py" "$out/geometry.json" \
  "$raw/pen-narrow-motion" "$raw/pen-narrow-reduce" "$raw/pen-wide-motion" "$raw/pen-wide-reduce" \
  "$raw/web-before-wide" "$raw/web-before-narrow" "$raw/web-after-wide" "$raw/web-after-narrow" \
  "$raw/web-reduce-wide" "$raw/web-reduce-narrow"
python3 "$here/check-evidence.py" "$raw" "$out/geometry.json" "$out/gate.json"
python3 "$here/../r24-drag-phase/verify-play.py" "$raw/r15-play" | python3 -c '
import json, sys
rows = json.load(sys.stdin)
print("[\n" + ",\n".join("  " + json.dumps(row, separators=(",", ":")) for row in rows) + "\n]")
' > "$out/r15-verified.json"
