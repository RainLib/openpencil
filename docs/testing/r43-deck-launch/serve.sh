#!/usr/bin/env bash
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
repo="$(cd "$here/../../.." && pwd)"
site="${1:?Usage: serve.sh /r32-staged/site /scratch/deck.op port [fresh|reopened]}"
doc="${2:?Use only a disposable copy of the R43 fixture outside the repo}"
port="${3:?Use a free loopback port}"
case "$site:$doc" in /*:/*) ;; *) echo 'Use absolute paths.' >&2; exit 2 ;; esac
case "$doc" in "$repo"/*) echo 'Use a scratch copy outside the checkout.' >&2; exit 2 ;; esac
case "${4:-fresh}" in
  fresh) cmp "$here/two-positions.op" "$doc" ;;
  reopened) test -f "$doc" ;; # Only the scratch copy just written by the replay.
  *) echo 'Expected fresh or reopened.' >&2; exit 2 ;;
esac
sed 's@src="/browser-probes.mjs"@src="/pkg/r27-browser-probes.mjs"@' "$site/r32-index.html" > "$site/pkg/r27.html"
cp "$site/browser-probes.mjs" "$site/pkg/r27-browser-probes.mjs"
cp "$site/build-manifest.json" "$site/pkg/r27-build.json"
cd "$repo"
cargo build --locked --offline -p op-host-web-server
export OPENPENCIL_WEB_BUNDLE_DIR="$site/pkg"
export OPENPENCIL_CANVASKIT_DIR="$site/canvaskit"
export OPENPENCIL_DEV_PROFILE_DIR="$(dirname "$doc")/profile"
export OPENPENCIL_DEV_INSTANCE_PORT="$port"
exec target/debug/op-host-web-server --serve-web "$port" "$doc" --host 127.0.0.1
