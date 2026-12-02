#!/usr/bin/env bash
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
repo="$(cd "$here/../../.." && pwd)"
site="${1:?Usage: serve.sh /r32-staged/site /scratch/deck.op port west|east}"
doc="${2:?Use a disposable fixture copy outside the repo}"
port="${3:?Use a free loopback port}"
layout="${4:?west or east}"
case "$site:$doc" in /*:/*) ;; *) exit 2 ;; esac
doc="$(node -p 'require("node:fs").realpathSync(process.argv[1])' "$doc")"
case "$doc" in "$repo"/*) exit 2 ;; esac
case "$layout" in west|east) ;; *) exit 2 ;; esac
if [[ "${5:-}" == --reopened ]]; then
  node -e 'const fs=require("node:fs"), assert=require("node:assert/strict");
    const [fixture,saved]=process.argv.slice(1).map(p=>JSON.parse(fs.readFileSync(p)));
    assert.deepEqual(saved.pages,fixture.pages);assert.equal(saved.editorMeta.scenario,"slides")' "$here/$layout.op" "$doc"
else
  cmp "$here/$layout.op" "$doc"
fi
sed 's@src="/browser-probes.mjs"@src="/pkg/r27-browser-probes.mjs"@' "$site/r32-index.html" > "$site/pkg/r48.html"
cp "$site/browser-probes.mjs" "$site/pkg/r27-browser-probes.mjs"
cp "$site/build-manifest.json" "$site/pkg/r48-build.json"
cd "$repo"
if [[ -z "${OPENPENCIL_REPLAY_DAEMON:-}" ]]; then
  cargo build --locked --offline -p op-host-web-server
fi
export OPENPENCIL_WEB_BUNDLE_DIR="$site/pkg"
export OPENPENCIL_CANVASKIT_DIR="$site/canvaskit"
export OPENPENCIL_DEV_PROFILE_DIR="$(dirname "$doc")/profile"
export OPENPENCIL_DEV_INSTANCE_PORT="$port"
exec "${OPENPENCIL_REPLAY_DAEMON:-target/debug/op-host-web-server}" --serve-web "$port" "$doc" --host 127.0.0.1
