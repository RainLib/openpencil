#!/usr/bin/env bash
set -euo pipefail
repo="$(cd "$(dirname "$0")/../../.." && pwd)"
cd "$repo"
site="${1:?Usage: stage.sh /absolute/path/to/new-site}"
mkdir -p "$site/pkg" "$site/canvaskit"
cargo build --locked --offline --target wasm32-unknown-unknown -p op-host-web --no-default-features --features canvaskit
wasm-bindgen --target web --out-dir "$site/pkg" target/wasm32-unknown-unknown/debug/op_host_web.wasm
bash tools/stage-web-assets.sh "$site/pkg/assets"
cp -R crates/op-host-web/assets/canvaskit/. "$site/canvaskit/"
cp docs/testing/r6-presentation/harness.html "$site/index.html"
cp crates/op-host-web/tests/motion-parity.js "$site/frame-clock.js"
cp docs/testing/fixtures/editor-ux-pair.op "$site/deck.op"
cp crates/op-preview-core/tests/fixtures/motion/routed_shader_clock.op "$site/prototype.op"
