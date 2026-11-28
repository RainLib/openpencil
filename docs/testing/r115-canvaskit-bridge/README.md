# R115 · CanvasKit bridge split

The original 2,115-line `op_ck_bridge.js` is now four native JavaScript modules. The entry still exposes the same 13 exports. It returns the same 78 plain own methods, in the same order and with the same parameter lists. The R112 line-range implementation moved with its font registry and was not rewritten.

| Module | Lines | Owns |
| --- | ---: | --- |
| `op_ck_bridge.js` | 490 | Public entry and factories, live surface, frame/resize/export, clips and compositing, image bridge |
| `op_ck_bridge_geometry.js` | 642 | Shape and SVG draws, parsed path cache, gradients, RuntimeEffect helpers |
| `op_ck_bridge_raster_text.js` | 258 | Browser fallback bitmaps, tint and scale buckets, DPR invalidation |
| `op_ck_bridge_text.js` | 785 | Registered faces, fallback dispatch, text draw/measure, R112 emergency ranges |

Geometry and text resolve the current CanvasKit canvas through the entry's own closure. They do not capture the original target. Resize, export and texture redirects still share the same surface owner, and geometry and text share the existing paint caches. Test instrumentation found all 78 method bodies unchanged after normalizing that target lookup, all 84 Rust binding signatures and attributes unchanged, and the same property names, arity and ownership at runtime. No compiled artifacts were added or refreshed.

## Package routing

- `canvaskit/bindings.rs` explicitly associates the new local modules with their existing instance methods. The pinned wasm-bindgen 0.2.117 encodes each declared local file in the Rust macro and emits it next to `op_ck_bridge.js` under `snippets/<op-host-web-id>/src/`. These remain structural method calls on the `OpCk` receiver. Nothing relies on wasm-bindgen following a relative import or importing a nonexistent JavaScript class.
- `init_backend` still installs the separate image-cache, texture and adaptive-contrast factories before `opCkInit(canvas_id)`. Factory names, argument order and the `/canvaskit/` URL seam remain unchanged. `src/package.json` only makes source imports explicit for Node. The wasm-bindgen crate root, published entry points and package format are unchanged.
- Dev and CI already use `tools/check-wasm-bundle.sh`. It now checks the generated entry and exact snippet graph after bindgen. The daemon already serves nested `/pkg/snippets/…/*.js`. Both Docker assembly routes still copy the whole bundle directory and now check that its reachable graph is complete. Copy-mode still accepts a complete older monolith. The Web SDK reuses `init_backend`, and its sync and DSH bundling already copy/use the whole snippet directory and the unchanged entry URL seams.
- The R25/R29/R105/R108/R112 source probes follow the owner of each observation seam. R112's optional in-memory overlay responds to all four module URLs under the old pinned bundle's existing snippet path. Frame and export taps stay on the entry. The R63 shadow tap follows its geometry implementation. The native Web source assertions inspect those owners and the Node subprocess tests use real ESM imports instead of a `data:` copy of the entry.
- The integrated R112 bridge source at `5c6d48c9d` is identical to the source split here. R114 `c41730236` edits mount/keyboard/input behavior, none of which R115 touches. The R109 `wasm-opt` feature-flag patch in `tools/check-wasm-bundle.sh` is a separate hunk and was not changed. A three-way apply check against integrated `2f4c8ce13` passed using a scratch Git index.

## Verified without a build

The Node suite passed 28 tests. Its rendering checks used the vendored CanvasKit raster for shader reflection and pixels, texture composition, adaptive grid contrast, blur/shadow and text export/restore/resize. The byte-matched R112 probe compared 90 untracked fixed-width cases against the R112 bridge at both the raw and snapped budgets and confirmed the exact ranges at W68, W68.01 and W74.01. Tests also loaded the actual source ESM through a model of the emitted snippet paths, rejected a missing sibling, and checked the in-memory response routing. The layout-only check read the existing pre-R115 product package and accepted its complete single-file graph. This is not a new generated artifact or browser verification.

```sh
scratch=$(mktemp -d /tmp/op-r115.XXXXXX)
git show 058d9a6f6:crates/op-host-web/src/op_ck_bridge.js > "$scratch/before.mjs"
OPENPENCIL_R115_BEFORE_JS="$scratch/before.mjs" \
  OPENPENCIL_R115_PUBLIC_INTER=/tmp/op-r112.UVXWgG/pen-final/inter.ttf \
  node --test crates/op-host-web/tests/*.test.mjs \
    docs/testing/r108-long-word-wrap/evidence.test.mjs docs/testing/r112-wrap-metric/evidence.test.mjs
node docs/testing/r115-canvaskit-bridge/audit-source.mjs 058d9a6f6
node tools/check-canvaskit-bridge-modules.mjs
bash tools/check-file-line-cap.sh
bash tools/check-rust-release-auth-workflow.sh
bash -n tools/check-wasm-bundle.sh
git diff --name-only -z 058d9a6f6 HEAD -- '*.rs' \
  | xargs -0 rustfmt --edition 2021 --config skip_children=true --check
git diff --check 058d9a6f6 HEAD
```

The R112 public font SHA-256 is `0be2399ea925f1f83ff974764761da9860ec50742ed29a5d4c1ffd0c5c7ac3a8`. The optional exact comparison needs those bytes and the original source file from the command above. The other Node gates do not need them.

## Build-owner replay commands

Run the standard bundle gate and native Web CanvasKit tests using the existing integration target. Check the emitted bundle and both smoke mounts against a private daemon. Then run the R105/R112 exact-line replay and R25/R29 trace replays on the compiled candidate, the texture/shader WebGL proof, and the R114 pointer smoke on the integrated branch. The source-only test does not validate emitted Rust/Wasm imports or a real browser's fetches. The Docker build/copy and generated Web SDK/DSH artifacts were not rebuilt here. The historical R112 in-memory Chrome metric replay still requires the exact pinned R103–R106 baseline artifact.

```sh
node tools/check-canvaskit-bridge-modules.mjs "$candidate"
OPENPENCIL_SKIP_WASM_BUILD=1 OPENPENCIL_SKIP_SERVER_BUILD=1 \
  OPENPENCIL_WEB_SERVER_BIN="$daemon" OPENPENCIL_WEB_BUNDLE_DIR="$candidate" \
  bash tools/check-web-browser-smoke.sh
export OPENPENCIL_REPLAY_DAEMON="$daemon"
OPENPENCIL_R105_PUBLIC_INTER="$inter" node docs/testing/r105-intrinsic-text/replay.mjs \
  "$candidate" "$scratch/r105" --r112
node docs/testing/r108-long-word-wrap/openpencil.mjs "$candidate" "$inter" "$scratch/r112" --r112
node tools/replay-text-metrics.mjs "$scratch/r25" "$candidate" verify
OPENPENCIL_R29_PUBLIC_INTER="$inter" OPENPENCIL_R29_VERIFY=1 \
  node tools/replay-auto-leading-product.mjs "$scratch/r29" "$candidate"
```

## Integrated product result

The build-owning worktree compiled `2828e5e36` in the single root `target`
with the fixed `web-package-next` staging directory. The final optimized Wasm
is `8ec92e18270880040b4eaea0cf8319ec79018fa2ab28bbc3d36915aabc8f93ca`,
with 0 `env.*` imports and 6,273,654 gzip bytes against a 6,291,456-byte cap.
No secondary hash-named staging directory was left by the second build. All
four generated snippets exactly matched source. The legacy-copy and generated
Docker package graph checks were exercised locally without rebuilding a Linux
container or publishing the SDK.

The exact editor package mounted the pure CanvasKit smoke and the daemon
editor. Browser replays passed 40 R112 text cases, 22 R114 held-pointer
cases at two widths, 36 R116 input cases across two matched-font lanes and
one stock lane, R104 at both widths and both automatic sizes, R105, R25 and
39 R29 cases. R101 passed at both DPRs, with 67/68 exact swatches at both
checked zoom stops and at most one channel code of difference. The changed
Web paint order and shader source tests passed 22 and 4 cases respectively.
The first product run caught a pixel-rounding issue between the loader and
paint, fixed in `2828e5e36`, before this final run.

A separately generated SDK from `972076bc4` requested all four identical
modules and rendered a real document through the `Viewer` API in private
Chrome. The pixel check sampled 4,968 points at the expected rectangle color.
This checks emitted SDK Wasm and its browser seam, not a published npm
package. [SDK receipt](sdk-observed.json) · [Editor receipt](integrated-observed.json)

```sh
bash scripts/cargo-local-verify.sh build --locked --release -p op-web-sdk \
  --target wasm32-unknown-unknown --features canvaskit
wasm-bindgen --target web --out-dir target/pen-alignment-r115-r116/sdk/pkg \
  target/wasm32-unknown-unknown/release/op_web_sdk.wasm
node docs/testing/r115-canvaskit-bridge/sdk-browser.mjs \
  target/pen-alignment-r115-r116/sdk/pkg target/pen-alignment-r115-r116/sdk-browser.json
```

The verified editor bundle was moved to `target/web-package-latest` and is
served at `http://127.0.0.1:4312/` with a separate sample document and
configuration. The editor packages on 4310 and 4311 were not replaced.
[Preview mount and asset pin](preview-observed.json)
