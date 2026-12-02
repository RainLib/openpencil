#!/usr/bin/env bash
set -euo pipefail
repo="$(cd "$(dirname "$0")/../../.." && pwd)"
site="${1:?Usage: serve-bound.sh /absolute/staged/site /absolute/scratch/deck.op port}"
doc="${2:?Use only a writable copy of the repository deck fixture}"
port="${3:?Choose a free loopback port}"
cd "$repo"
cargo build --locked --offline -p op-host-web-server
cp "$site/index.html" "$site/pkg/presentation.html"
cp "$site/frame-clock.js" "$site/pkg/frame-clock.js"
export OPENPENCIL_WEB_BUNDLE_DIR="$site/pkg"
export OPENPENCIL_CANVASKIT_DIR="$site/canvaskit"
export OPENPENCIL_DEV_PROFILE_DIR="$(dirname "$doc")/profile"
export OPENPENCIL_DEV_INSTANCE_PORT="$port"
exec target/debug/op-host-web-server --serve-web "$port" "$doc" --host 127.0.0.1
