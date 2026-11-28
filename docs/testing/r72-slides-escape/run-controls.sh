#!/usr/bin/env bash
# Reuse the existing Play, file-mirror and Deck tests on a disposable site.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
repo="$(cd "$here/../../.." && pwd)"
site="${1:?Usage: run-controls.sh /r32-staged/site /new-output [play-port] [blank-port]}"
out="${2:?Use a new output outside the repo}"
play_port="${3:-19472}"
blank_port="${4:-19473}"
case "$site:$out" in /*:/*) ;; *) exit 2 ;; esac
mkdir "$out"
prefix="$(cd "$out" && pwd)"
case "$prefix" in "$repo"|"$repo"/*) exit 2 ;; esac
for port in "$play_port" "$blank_port"; do
  if lsof -nP -iTCP:"$port" -sTCP:LISTEN -t >/dev/null; then
    echo "Choose an unused loopback port instead of $port" >&2
    exit 2
  fi
done
cd "$repo"
pids=()
finish() {
  for pid in "${pids[@]}"; do kill "$pid" 2>/dev/null || true; done
}
trap finish EXIT
ready() {
  local url="$1" pid="$2"
  for ((retry=0;retry<125;retry++)); do
    if curl -fsS "$url" >/dev/null 2>&1; then return; fi
    kill -0 "$pid"
    sleep 1
  done
  curl -fsS "$url" >/dev/null
}
python3 -m http.server "$play_port" --bind 127.0.0.1 --directory "$site" >"$out/play-server.log" 2>&1 &
pids+=("$!")
ready "http://127.0.0.1:$play_port/build-manifest.json" "${pids[0]}"
node docs/testing/r15-play-frame-owner/replay.mjs "http://127.0.0.1:$play_port" "$out/play" --play-only >"$out/play.log" 2>&1
python3 "$here/check-play.py" "$out/play" >"$out/play-summary.json"

node docs/testing/r66-slides-selection/replay.mjs "$site/pkg" "$out/r66" "${OPENPENCIL_R66_MODE:-verify}" >"$out/r66.log" 2>&1
node docs/testing/r68-file-selection/replay.mjs "$site/pkg" "$out/r68" >"$out/r68.log" 2>&1

r48=docs/testing/r48-deck-fallback
mkdir "$out/blank"
cp "$r48/east.op" "$out/blank/deck.op"
bash "$r48/serve.sh" "$site" "$out/blank/deck.op" "$blank_port" east >"$out/blank-server.log" 2>&1 &
pids+=("$!")
ready "http://127.0.0.1:$blank_port/pkg/r48-build.json" "${pids[1]}"
for size in wide narrow; do
  node "$r48/replay.mjs" "http://127.0.0.1:$blank_port" "$out/blank/deck.op" "$out/blank-$size" \
    east "$size" --fixed --r54=composition --case=blank-split-certified >"$out/blank-$size.log" 2>&1
done
