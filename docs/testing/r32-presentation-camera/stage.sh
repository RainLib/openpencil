#!/usr/bin/env bash
# Stage a release editor with the existing test-only R15 submit observer.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
site="${1:?Usage: stage.sh /absolute/site [local-checkout]}"
product="${2:-$(cd "$here/../../.." && pwd)}"
case "$site" in /*) ;; *) echo 'Use an absolute site path.' >&2; exit 2 ;; esac
bash "$product/docs/testing/r11-render-performance/stage.sh" "$site"
python3 "$here/../r15-play-frame-owner/stage-probe.py" "$site"
# The file-bound daemon serves the review page and probe under /pkg. Keep
# the root probe too so the same tested bundle can run the R15 static replay.
cp "$site/r15-probe.js" "$site/pkg/r32-r15-probe.js"
cp "$site/r15-manifest.json" "$site/pkg/r32-probe-manifest.json"
sed 's@src="/r15-probe.js"@src="/pkg/r32-r15-probe.js"@' "$site/index.html" > "$site/r32-index.html"
