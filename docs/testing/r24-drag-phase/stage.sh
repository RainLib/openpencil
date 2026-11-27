#!/usr/bin/env bash
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
out="${1:?Usage: stage.sh /absolute/new-output}"
case "$out" in /*) ;; *) echo 'Use an absolute output path.' >&2; exit 2 ;; esac
test ! -e "$out"
bash "$here/../r11-render-performance/stage.sh" "$out/stock"
for lane in phase gpu; do
    cp -R "$out/stock" "$out/$lane"
    python3 "$here/stage-probe.py" "$out/$lane" "$lane"
done
