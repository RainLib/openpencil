#!/usr/bin/env bash
# The staged harness mounts the release editor, not a slideshow imitation.
set -euo pipefail
repo="$(cd "$(dirname "$0")/../../.." && pwd)"
site="${1:?Usage: serve.sh /absolute/staged/site /absolute/scratch/deck.op port}"
doc="${2:?Pass a disposable, writable copy of two-slides.op}"
port="${3:?Use a free loopback port}"
case "$site:$doc" in /*:/*) ;; *) echo 'Use absolute paths.' >&2; exit 2 ;; esac
case "$doc" in "$repo"/*) echo 'Use a scratch copy outside the checkout.' >&2; exit 2 ;; esac
cd "$repo"
test -f "$site/build-manifest.json" && test -f "$doc"
sed 's@src="/browser-probes.mjs"@src="/pkg/r27-browser-probes.mjs"@' "$site/index.html" > "$site/pkg/r27.html"
cp "$site/browser-probes.mjs" "$site/pkg/r27-browser-probes.mjs"
cp "$site/build-manifest.json" "$site/pkg/r27-build.json"
cargo build --locked --offline -p op-host-web-server
export OPENPENCIL_WEB_BUNDLE_DIR="$site/pkg"
export OPENPENCIL_CANVASKIT_DIR="$site/canvaskit"
export OPENPENCIL_DEV_PROFILE_DIR="$(dirname "$doc")/profile"
export OPENPENCIL_DEV_INSTANCE_PORT="$port"
exec target/debug/op-host-web-server --serve-web "$port" "$doc" --host 127.0.0.1
