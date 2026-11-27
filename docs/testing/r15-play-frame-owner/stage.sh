#!/usr/bin/env bash
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
out="${1:?Usage: stage.sh /absolute/output [checkout]}"
product="${2:-$(cd "$here/../../.." && pwd)}"
case "$out" in /*) ;; *) echo "Use an absolute output path." >&2; exit 2 ;; esac
test ! -e "$out" || { echo "Choose a fresh output directory." >&2; exit 2; }
mkdir -p "$out/named-package"
(
  cd "$product"
  bash docs/testing/r11-render-performance/stage.sh "$out/stock"
  # Keep normal release optimization and change only stripping on the final
  # crate. Use this separate artifact for call paths, never for stock counts.
  cargo rustc --locked --offline --release --target wasm32-unknown-unknown \
    -p op-host-web --no-default-features --features canvaskit -- -C strip=none
  wasm-bindgen --target web --out-dir "$out/named-package" \
    target/wasm32-unknown-unknown/release/op_host_web.wasm
)
cp -R "$out/stock" "$out/names"
python3 "$here/stage-probe.py" "$out/stock"
python3 "$here/stage-probe.py" "$out/names" --named-package "$out/named-package"
