#!/usr/bin/env bash
# tools/check-wasm-bundle.sh — Step 1b §6 + §7.1 local bundle gate.
#
# What this script enforces (matches the CanvasKit production bundle gate
# and the env.* import count guard):
#   1. Required local tools are available: cargo, wasm-bindgen, wasm-opt,
#      node, python3, and gzip. CanvasKit needs no EMSDK / skia-safe / libc shim.
#   2. cargo build → wasm-bindgen → converged wasm-opt -Oz produces the
#      editor and its matched browser-local Figma companion in one package.
#      `wasm-opt` uses the core WebAssembly features emitted by current rustc.
#      The editor shares similar function bodies and its generated import
#      keys are compacted as a matched JS/Wasm pair.
#   3. Post-bindgen bridge snippets match the declared source module graph.
#   4. Post-bindgen bundle has 0 env.* imports
#      (i.e. all imports come from `./op_host_web_bg.js`,
#      the wasm-bindgen JS shim). Any env.* import = LinkError at
#      load time → regression → fail.
#   5. Post-optimization gzip size ≤ STEP1B_SHELL_WASM_GZIP_LIMIT_BYTES
#      (default 6 291 456 bytes = 6 MiB for the editor module).
#
# This script is the local counterpart to
# `.github/workflows/wasm-bundle-build.yml`; keep the two recipes aligned.
#
# Exit semantics:
#   0   all checks PASS.
#   1   any check FAILED — message names which one.
#   2   prerequisite missing (cargo / wasm-bindgen / wasm-opt / node / python3 / gzip).

set -euo pipefail

CRATE_DIR="crates/op-host-web"
# An explicit staging directory keeps side-by-side checks from replacing a
# developer's running web bundle. Releases use the original default path.
PKG_DIR="${OPENPENCIL_WASM_PKG_DIR:-${CRATE_DIR}/pkg}"
WASM_RAW="${PKG_DIR}/op_host_web_bg.wasm"
WASM_OPT="${PKG_DIR}/op_host_web_bg.opt.wasm"
EDITOR_JS="${PKG_DIR}/op_host_web.js"
EDITOR_OPT_JS="${PKG_DIR}/op_host_web.opt.js"
FIGMA_JS="${PKG_DIR}/op_web_figma_codec.js"
FIGMA_RAW="${PKG_DIR}/op_web_figma_codec_bg.wasm"
FIGMA_OPT="${PKG_DIR}/op_web_figma_codec_bg.opt.wasm"
# Honour CARGO_TARGET_DIR: a hardcoded `target/` measured a stale bundle
# whenever the build went to another target directory, so the size gate
# reported the previous build's numbers.
TARGET_WASM="${CARGO_TARGET_DIR:-target}/wasm32-unknown-unknown/release/op_host_web.wasm"
TARGET_FIGMA_WASM="${CARGO_TARGET_DIR:-target}/wasm32-unknown-unknown/release/op_web_figma_codec.wasm"
# The wasm feature flags rustc emits for wasm32-unknown-unknown that wasm-opt
# must be told to accept. Kept as CANDIDATES because binaryen versions disagree
# on their spelling: newer binaryen (dev machines, v117+) split bulk-memory into
# `bulk-memory` (memory.init/data.drop) + `bulk-memory-opt` (memory.copy/fill),
# while older binaryen (e.g. Ubuntu's apt `binaryen`) predates the split and its
# single `--enable-bulk-memory` already covers memory.copy/fill. Passing an
# unknown flag hard-fails wasm-opt ("Unknown option"), so we filter the list
# down to only the flags the installed wasm-opt actually advertises in --help.
WASM_OPT_CANDIDATE_FEATURES=(
  --enable-bulk-memory
  --enable-bulk-memory-opt
  --enable-nontrapping-float-to-int
)

# Ceiling for the CanvasKit production bundle's gzipped wasm. It is far above
# the retired skia raster path's 1 MiB (spec §6) because this bundle carries the
# core app logic absorbed from the skia path (codegen AI pipeline,
# AI/live-sync, collaboration) plus the remaining embedded product assets.
#
# Re-baselined from 8 MiB to 6 MiB once the ~2.4 MiB of preview JPEGs moved out
# of the binary and behind the runtime `/pkg/assets/` fetch (step 4 above;
# `op_editor_core::web_assets`). The bundle measures ~5.35 MiB today, so the
# ceiling is still a runaway-regression tripwire rather than a budget — but a
# tripwire 3 MiB above the real number catches nothing, which is why it moves
# down with the bundle. The Figma conversion module is prepared separately
# and its additional package bytes are reported below. Override via env.
LIMIT="${STEP1B_SHELL_WASM_GZIP_LIMIT_BYTES:-6291456}"

step() { printf '\n[step %d/%d] %s\n' "$1" "$2" "$3"; }
fail() { printf 'FAIL: %s\n' "$1" >&2; exit 1; }
need() { command -v "$1" >/dev/null 2>&1 || { printf 'missing prerequisite: %s\n' "$1" >&2; exit 2; }; }

step 1 7 "Verify prerequisites"
need cargo
need wasm-bindgen
need wasm-opt
need node
need python3
need gzip
# CanvasKit needs NO EMSDK / skia-safe / libc shim — the editor renders through
# the official CanvasKit skia WASM (loaded separately from /canvaskit/) and the
# Rust bundle is pure logic. (The retired skia raster path needed EMSDK.)

step 2 7 "Verify CanvasKit bridge scale bucketing and Figma preparation"
node --test crates/op-host-web/tests/op_ck_bridge_scale.test.mjs \
  crates/op-host-web/tests/figma_codec_package.test.mjs \
  crates/op-host-web/tests/compact_wasm_imports.test.mjs

# `canvaskit` is the production browser feature set: the editor renders through
# CanvasKit on the GPU and bundles the full app logic absorbed from the retired
# skia raster path — daemon-backed AI chat (`web_chat`), live-sync, browser file
# IO, icon search, system fonts, and the codegen pipeline. Local Figma work
# uses the companion from the same fixed Cargo target directory.
step 3 7 "Build the CanvasKit editor and Figma companion for wasm32-unknown-unknown"
cargo build -p op-host-web \
  --target wasm32-unknown-unknown --no-default-features --features canvaskit --release --locked >/dev/null
cargo build -p op-web-figma-codec \
  --target wasm32-unknown-unknown --release --locked >/dev/null

step 4 7 "wasm-bindgen --target web → ${PKG_DIR}/ and verify bridge snippets"
wasm-bindgen --target web --out-dir "${PKG_DIR}" "${TARGET_WASM}" >/dev/null
wasm-bindgen --target web --no-typescript --out-dir "${PKG_DIR}" "${TARGET_FIGMA_WASM}" >/dev/null
# The binding attributes emit each local module, including the siblings that
# the bridge imports itself. Fail here if the generated graph is incomplete.
node tools/check-canvaskit-bridge-modules.mjs "${PKG_DIR}"

step 5 7 "Stage runtime product assets into ${PKG_DIR}/assets/"
# The wasm bundle no longer embeds the preview JPEGs, template documents, icon
# catalog, or 13 non-default locale catalogs: the browser fetches each on demand
# from `/pkg/assets/…`, which the daemon already serves out of the resolved
# bundle directory. Staging them here is what makes those routes resolve. Keep
# in sync with `.github/workflows/wasm-bundle-build.yml` and Dockerfile.web-rust.
bash tools/stage-web-assets.sh "${PKG_DIR}/assets"

step 6 7 "Verify 0 env.* imports (spec §7.1 import guard)"
env_count="$(node -e '
const fs = require("fs");
const buf = fs.readFileSync(process.argv[1]);
WebAssembly.compile(buf).then(mod => {
  const imps = WebAssembly.Module.imports(mod);
  const env = imps.filter(i => i.module === "env");
  console.log(env.length);
}).catch(e => { console.error("compile failed:", e); process.exit(1); });
' "${WASM_RAW}")"
if [ "${env_count}" != "0" ]; then
  fail "env.* import count = ${env_count} (must be 0); the CanvasKit bundle has no libc shim, so an env.* import means a dep pulled non-wasm-clean code — find and gate it out"
fi
printf '  ✓ 0 env.* imports\n'

step 7 7 "Verify gzip size ≤ ${LIMIT} bytes (spec §6 ceiling)"
# Keep only the candidate feature flags this wasm-opt understands (see the
# WASM_OPT_CANDIDATE_FEATURES note) so an older binaryen doesn't hard-fail on
# `--enable-bulk-memory-opt`. `--enable-bulk-memory` alone still covers
# memory.copy/fill on those versions.
if ! wasm_opt_help="$(wasm-opt --help 2>&1)"; then
  fail "wasm-opt could not start: ${wasm_opt_help%%$'\n'*}"
fi
WASM_OPT_FEATURES=()
for flag in "${WASM_OPT_CANDIDATE_FEATURES[@]}"; do
  # A quiet grep can close a pipe early. Under pipefail a long help output
  # then yields SIGPIPE from printf even when the flag was found.
  if grep -Eq -- "^[[:space:]]*${flag}([[:space:]]|$)" <<< "${wasm_opt_help}"; then
    WASM_OPT_FEATURES+=("${flag}")
  fi
done
# Run the size passes to a fixed point while keeping the Rust release
# optimization profile and the existing gzip limit unchanged.
trap 'rm -f -- "$WASM_OPT" "$EDITOR_OPT_JS" "$FIGMA_OPT"' EXIT
wasm-opt ${WASM_OPT_FEATURES[@]+"${WASM_OPT_FEATURES[@]}"} -Oz --converge "${FIGMA_RAW}" -o "${FIGMA_OPT}" >/dev/null
mv -f "${FIGMA_OPT}" "${FIGMA_RAW}"
node tools/figma-codec-package.mjs stamp "${PKG_DIR}"
# Share similar editor functions and avoid duplicating small wrappers at every
# call site. Leave the Rust release profile and the separate codec unchanged.
wasm-opt ${WASM_OPT_FEATURES[@]+"${WASM_OPT_FEATURES[@]}"} --merge-similar-functions \
  --always-inline-max-function-size=1 --one-caller-inline-max-function-size=30 \
  -Oz --converge "${WASM_RAW}" -o "${WASM_OPT}" >/dev/null
node tools/compact-web-wasm-imports.mjs "${WASM_OPT}" "${EDITOR_JS}" "${EDITOR_OPT_JS}"
gz_bytes="$(gzip -c "${WASM_OPT}" | wc -c | tr -d ' ')"
figma_wasm_gz="$(gzip -c "${FIGMA_RAW}" | wc -c | tr -d ' ')"
figma_glue_gz="$(gzip -c "${FIGMA_JS}" | wc -c | tr -d ' ')"
printf '  editor Wasm gzip: %d bytes; Figma prepare adds %d Wasm + %d JS gzip bytes (%d combined; not network transfer)\n' \
  "$gz_bytes" "$figma_wasm_gz" "$figma_glue_gz" "$((gz_bytes + figma_wasm_gz + figma_glue_gz))"
if [ "${gz_bytes}" -gt "${LIMIT}" ]; then
  fail "shell-web wasm gzip size ${gz_bytes} bytes > ceiling ${LIMIT} bytes"
fi
# Promote the matched JS and Wasm after the gate without leaving extra files.
mv -f "${EDITOR_OPT_JS}" "${EDITOR_JS}"
mv -f "${WASM_OPT}" "${WASM_RAW}"
trap - EXIT
pct=$(( (gz_bytes * 100) / LIMIT ))
printf '  ✓ gzip size %s bytes (%d%% of %s ceiling)\n' "${gz_bytes}" "${pct}" "${LIMIT}"

printf '\nAll Step 1b §6 + §7.1 bundle gates PASS.\n'
