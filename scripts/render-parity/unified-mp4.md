# Explicit local-daemon MP4 export (R23)

Use **File → Export → MP4 → Export via Local Daemon** from the editor
served by your existing local `openpencil-desktop --serve-web` daemon.
The regular **Export** button is unchanged and still uses CanvasKit for
browser MP4 without audio. The secondary action is one-shot. Its success
and failure messages name the local route, and a failure does not create
a download or fall back to the browser renderer.

This path is intentionally limited to the page's existing numeric HTTP
loopback origin (`127.0.0.1` or `::1`). It does not look for other ports,
use a remote/managed daemon or accept a URL from the document. An explicit
click captures the current editor document, page, selected clip and
options before waiting. The existing health endpoint must report a local
OpenPencil web-canvas server with MP4 support at that exact port before
the snapshot is sent to the existing `/api/export/motion` endpoint.
Both requests are same-origin without credentials or redirects. No new
file endpoint, account, persistent preference or project grant is added.
MP4 requests now carry the white matte shown by the dialog, matching the
existing opaque MP4 rendering on both paths.

## Prepare a local, synthetic fixture and baseline

The probe derives an editable test document from `pen-dev-mask-export.op`.
It prepends a decoy page and rounds the existing board so the actual white
MP4 matte is visible at the corners. The source fixture, clocks and original
strict parity test are unchanged. Use a scratch daemon profile and an
unoccupied loopback port rather than replacing anyone's working document.

```sh
r23="$PWD/target/r23-unified-mp4-receipts"
python3 scripts/render-parity/unified-mp4-proof.py "$r23"
export CARGO_PROFILE_DEV_DEBUG=0
export CARGO_TARGET_DIR="$PWD/target/fx04-desktop"
cargo build --locked --offline --bin openpencil-desktop \
  -p op-host-desktop -p op-render-export --features op-render-export/raster-trace
OP_R23_TRACE_MP4=1 OP_R23_MP4_RECEIPTS="$r23" \
  cargo test --locked --offline -p op-render-export \
  --features raster-trace,op-host-native/gl-host --test unified_mp4_receipt \
  -- --ignored --nocapture > "$r23/desktop-traced.log" 2>&1
```

The native test independently reads `unified-source.op`, selects the board
from page 2 and calls `export_editor_state_to_path` once, the same function
as the desktop save action. There is no HTTP in that invocation and no
OS save dialog is needed. It writes `desktop-direct.mp4` and checks the
MP4 container, 13 encoded sample times, movement and the decoded corners.

With a scratch daemon holding `daemon-stale.op`, run the request contract
probe from a separate shell. The stale state deliberately has no
`effect-board`. The request lacking a document and the one targeting the
decoy page both fail. The supplied snapshot succeeds without changing the
daemon's working state. Keep this preflight separate from the one-click
browser encoder-count log.

```sh
OPENPENCIL_DEV_PROFILE_DIR="$r23/preflight-profile" OPENPENCIL_DEV_INSTANCE_PORT=18957 \
  "$CARGO_TARGET_DIR/debug/openpencil-desktop" --serve-web 18956 \
  "$r23/daemon-stale.op" --host 127.0.0.1
```

```sh
python3 scripts/render-parity/unified-mp4-proof.py "$r23" --daemon http://127.0.0.1:18956
cmp "$r23/daemon-request-control.mp4" "$r23/desktop-direct.mp4"
```

## Real Web File → Export and failure control

Stop the scratch preflight daemon. Build the editor from this checkout
with your existing matching wasm-bindgen CLI. The optional test staging
adds observers only to **generated JS in the scratch bundle**. It neither
replaces a response or download nor changes any WASM, pixel or encoder
input. Serve this bundle from the actual local daemon, not a proxy.

```sh
CARGO_TARGET_DIR="$PWD/target/fx04-wasm" cargo build --locked --offline \
  --target wasm32-unknown-unknown -p op-host-web --no-default-features --features canvaskit
mkdir -p "$r23/site/pkg"
wasm-bindgen --target web --out-dir "$r23/site/pkg" \
  target/fx04-wasm/wasm32-unknown-unknown/debug/op_host_web.wasm
bash tools/stage-web-assets.sh "$r23/site/pkg/assets"
python3 scripts/render-parity/unified-mp4-proof.py "$r23" --stage

OPENPENCIL_WEB_BUNDLE_DIR="$r23/site/pkg" \
  OPENPENCIL_CANVASKIT_DIR="$PWD/crates/op-host-web/assets/canvaskit" \
  OPENPENCIL_DEV_PROFILE_DIR="$r23/browser-daemon-profile" OPENPENCIL_DEV_INSTANCE_PORT=18957 \
  OP_R23_TRACE_MP4=1 "$CARGO_TARGET_DIR/debug/openpencil-desktop" --serve-web 18956 \
  "$r23/daemon-stale.op" --host 127.0.0.1 > "$r23/daemon-live.log" 2>&1
```

1. Open `http://127.0.0.1:18956/` in an isolated browser tab. Wait for
   `html[data-op-smoke="ok"]`. Evaluate `window.__r23.openFixture()` to
   deliver the synthetic `.op` through the real editor drop/ingest path.
2. Select **Mask Export Board** on the second page, then use the File menu
   to open the export dialog. Select 1×, MP4, Mount, 12 fps and the default
   1.00 s duration. White is the MP4 matte. Toggle reduced motion on and
   off to record the explicit `false` value rather than the document default.
3. Evaluate `window.__r23.arm('unified')`. Click **Export via Local Daemon**
   in that dialog. After the download, save the receipt. On Orca, using the
   tab's actual page id, this command preserves both the Blob passed to the
   real download and the daemon's original response bytes.

   ```sh
   orca eval --page "$page_id" --expect-url http://127.0.0.1:18956/ \
     --expression 'window.__r23.receipt().then(JSON.stringify)' --json > "$r23/browser-unified.json"
   ```

4. Stop only the scratch daemon, leaving the mounted tab open. Reopen the
   dialog with the same board and options. Arm `'unavailable'`, click the
   secondary action and save `browser-unavailable.json` once the failure
   message appears. No motion POST, Blob or browser export surface should
   appear. Reopen and arm `'default-offline'`, but click the regular
   **Export** button. Save `browser-default-offline.json` after the download.
   This time there should be one browser CPU export surface and no export
   daemon request. Keep the separate downloaded file even if it differs.

```sh
python3 scripts/render-parity/unified-mp4-proof.py "$r23" --verify
```

Also compare the actual saved browser download if the browser host writes
it to disk. The observed Blob is not a substitute for a failed download.

```sh
cmp "$browser_download_path" "$r23/web-local-daemon.mp4"
cmp "$browser_download_path" "$r23/desktop-direct.mp4"
```

For the stale-state replay of the **actual captured Web body**, restart the
same scratch daemon with `daemon-stale.op`, after closing the browser tab
so it cannot sync the fixture into the restarted process. Run the following
control separately from the live click log. It compares the replay result
to the real browser download and re-checks failure without the document or
with the wrong page index.

```sh
python3 scripts/render-parity/unified-mp4-proof.py "$r23" \
  --daemon http://127.0.0.1:18956 --replay-browser
```

## What the proof means

On the measured Apple Silicon host the Web button returned the same 7,982
bytes as the independent desktop file pipeline. The 384×240 H.264 file
has 13 samples at PTS `i/12`, one tick each, only the first a keyframe.
Decoded corner Y samples are 235 in all 13 frames. The daemon and desktop
invocations each initialized and finished one encoder. The Web unified
action made one motion POST and no local export surface. Its file is the
daemon response, with no second browser encode. Test logs record one
request and response size/latency, not a performance claim for other
machines, documents, codecs or audio cases.

This proves a **shared export implementation** for a fixed local daemon,
not two independent renderers producing the same raster. The normal
CanvasKit browser file is intentionally a separate artifact. Continue
using the two original independent downloads for the unchanged strict
gate in [FX-06 attribution](mp4-attribution.md). Never substitute the
unified download into that comparison.
