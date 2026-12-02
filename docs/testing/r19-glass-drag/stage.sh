#!/usr/bin/env bash
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
out="${1:?Usage: stage.sh /absolute/output [checkout]}"
checkout="${2:-$(cd "$here/../../.." && pwd)}"
case "$out" in /*) ;; *) echo 'Use an absolute output path.' >&2; exit 2 ;; esac
test ! -e "$out"
mkdir -p "$out/named-package"
(
    cd "$checkout"
    bash docs/testing/r11-render-performance/stage.sh "$out/stock"
    cargo rustc --locked --offline --release --target wasm32-unknown-unknown \
        -p op-host-web --no-default-features --features canvaskit -- -C strip=none
    wasm-bindgen --target web --out-dir "$out/named-package" \
        target/wasm32-unknown-unknown/release/op_host_web.wasm
)
cp -R "$out/stock" "$out/attribution"
cp -R "$out/stock" "$out/gpu"
python3 "$here/stage-probe.py" "$out/attribution" --named-package "$out/named-package"
python3 "$here/stage-probe.py" "$out/gpu" --gpu
