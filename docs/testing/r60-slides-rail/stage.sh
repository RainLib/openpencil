#!/usr/bin/env bash
# Reuse an existing release wasm. Assets can be shared across the stock
# and diagnostic sites without recompiling or duplicating the font pack.
set -euo pipefail
repo="$(cd "$(dirname "$0")/../../.." && pwd)"
cd "$repo"
site="${1:?Usage: stage.sh /new/absolute/site /path/to/op_host_web.wasm [/existing/assets]}"
wasm="${2:?Use an existing CanvasKit release wasm}"
assets="${3:-}"
case "$site" in /*) ;; *) exit 2 ;; esac
mkdir "$site"
mkdir -p "$site/pkg" "$site/fixtures"
wasm-bindgen --target web --out-dir "$site/pkg" "$wasm"
if [[ -n "$assets" ]]; then
  assets="$(cd "$assets" && pwd -P)"
  ln -s "$assets" "$site/pkg/assets"
else
  bash tools/stage-web-assets.sh "$site/pkg/assets"
fi
ln -s "$repo/crates/op-host-web/assets/canvaskit" "$site/canvaskit"
cp docs/testing/r11-render-performance/{index.html,browser-probes.mjs,workload.json} "$site/"
python3 docs/testing/r11-render-performance/stage_probe.py "$site"
python3 docs/testing/r15-play-frame-owner/stage-probe.py "$site"
cp "$site/r15-probe.js" "$site/pkg/r32-r15-probe.js"
cp "$site/browser-probes.mjs" "$site/pkg/r27-browser-probes.mjs"
cp "$site/build-manifest.json" "$site/pkg/r48-build.json"
sed -e 's@src="/r15-probe.js"@src="/pkg/r32-r15-probe.js"@' \
    -e 's@src="/browser-probes.mjs"@src="/pkg/r27-browser-probes.mjs"@' "$site/index.html" > "$site/pkg/r48.html"
