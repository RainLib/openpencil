#!/usr/bin/env bash
# A disposable daemon, no provider access or public listener.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
repo="$(cd "$here/../../.." && pwd)"
site="${1:?Usage: serve.sh /absolute/site /absolute/scratch/deck.op port}"
doc="${2:?Use only a disposable copy of the R27 fixture outside the repo}"
port="${3:?Use a free loopback port}"
mode="${4:-fresh}"
case "$site:$doc" in /*:/*) ;; *) echo 'Use absolute paths.' >&2; exit 2 ;; esac
case "$doc" in "$repo"/*) echo 'Use a scratch copy outside the checkout.' >&2; exit 2 ;; esac
cd "$repo"
case "$mode" in
  fresh) cmp "$here/../r27-presentation/two-slides.op" "$doc" ;;
  reopened) test -f "$doc" ;; # Only the scratch copy just written by R27 Save.
  *) echo 'Expected fresh or reopened.' >&2; exit 2 ;;
esac
sed 's@src="/browser-probes.mjs"@src="/pkg/r27-browser-probes.mjs"@' "$site/r32-index.html" > "$site/pkg/r27.html"
cp "$site/browser-probes.mjs" "$site/pkg/r27-browser-probes.mjs"
cp "$site/build-manifest.json" "$site/pkg/r27-build.json"
cargo build --locked --offline -p op-host-web-server
export OPENPENCIL_WEB_BUNDLE_DIR="$site/pkg"
export OPENPENCIL_CANVASKIT_DIR="$site/canvaskit"
export OPENPENCIL_DEV_PROFILE_DIR="$(dirname "$doc")/profile"
export OPENPENCIL_DEV_INSTANCE_PORT="$port"
exec target/debug/op-host-web-server --serve-web "$port" "$doc" --host 127.0.0.1
