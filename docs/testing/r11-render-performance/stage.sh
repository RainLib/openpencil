#!/usr/bin/env bash
set -euo pipefail
repo="$(cd "$(dirname "$0")/../../.." && pwd)"
cd "$repo"
site="${1:?Usage: stage.sh /absolute/path/to/new-site}"
mkdir -p "$site/pkg" "$site/canvaskit" "$site/fixtures"
cargo build --locked --offline --release --target wasm32-unknown-unknown -p op-host-web --no-default-features --features canvaskit
wasm-bindgen --target web --out-dir "$site/pkg" target/wasm32-unknown-unknown/release/op_host_web.wasm
bash tools/stage-web-assets.sh "$site/pkg/assets"
cp -R crates/op-host-web/assets/canvaskit/. "$site/canvaskit/"
cp docs/testing/r11-render-performance/index.html docs/testing/r11-render-performance/browser-probes.mjs docs/testing/r11-render-performance/workload.json "$site/"
python3 docs/testing/r11-render-performance/stage_probe.py "$site"
