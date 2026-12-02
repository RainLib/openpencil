# R26 · Relative PNGs in explicit local-daemon MP4 export

This extends the [unified MP4 proof](unified-mp4.md) with real local files.
It tests the existing authorization, request binding, renderer and save
paths without changing any production code. The separate FX-06 gate still
uses its original independent Web and native files.

## Editable fixture and grants

The receipt tool derives a two-page `.op` from `pen-dev-mask-export.op`.
Page 2 retains the animated, rotated/mirrored mask and backdrop board and
adds two 192×72 tiles. An ordinary image fill and a shader effect both
use `../素材/%E5%AE%9A%E4%BD%8D.png`. The asset is a generated 64×24 PNG,
red on the left and cyan on the right. The first fill is frontmost. It
has a solid underneath for a distinct missing-image result. The shader
effect's missing-texture path passes through a different solid.

The document lives at `fixture/project/板/r26-relative-motion.op`. An
explicit grant to `fixture/project` includes the `素材` sibling. The
default file-bound grant does not. Page 1 also contains a `../../外部/诱饵.png`
reference and an in-project symlink to that file. Neither URL may be
bound under either grant. They are not part of the selected clip.

Use a scratch receipt directory and the tools already installed for the
repo. The stage step alters only generated JS. It observes the initial
file-bound renderer pull, save and live-sync pushes, export request,
download Blob and any offscreen browser export surface. It does not
insert image bytes or substitute a response, a pixel or an encoder input.

```sh
r26="$PWD/target/r26-project-motion-receipts"
python3 scripts/render-parity/project-motion-proof.py "$r26" prepare
export CARGO_PROFILE_DEV_DEBUG=0
CARGO_TARGET_DIR="$PWD/target/fx04-wasm" cargo build --locked --offline \
  --target wasm32-unknown-unknown -p op-host-web --no-default-features --features canvaskit
mkdir -p "$r26/site/pkg"
wasm-bindgen --target web --out-dir "$r26/site/pkg" \
  target/fx04-wasm/wasm32-unknown-unknown/debug/op_host_web.wasm
bash tools/stage-web-assets.sh "$r26/site/pkg/assets"
python3 scripts/render-parity/project-motion-proof.py "$r26" stage

export CARGO_TARGET_DIR="$PWD/target/fx04-desktop"
cargo build --locked --offline -p op-host-desktop -p op-render-export \
  --features op-render-export/raster-trace --bin openpencil-desktop
```

Start the product daemon twice, on two unused loopback ports, each in a
separate shell with `r26` and `CARGO_TARGET_DIR` set. Only the first command
grants the project root. Keep both processes on the synthetic document.

```sh
OPENPENCIL_DEV_PROFILE_DIR="$r26/profile-granted" OPENPENCIL_DEV_INSTANCE_PORT=18961 \
  OPENPENCIL_WEB_BUNDLE_DIR="$r26/site/pkg" \
  OPENPENCIL_CANVASKIT_DIR="$PWD/crates/op-host-web/assets/canvaskit" \
  OP_R23_TRACE_MP4=1 "$CARGO_TARGET_DIR/debug/openpencil-desktop" --serve-web 18960 \
  "$r26/fixture/project/板/r26-relative-motion.op" --asset-root "$r26/fixture/project" \
  --host 127.0.0.1 > "$r26/daemon-granted.log" 2>&1
```

```sh
OPENPENCIL_DEV_PROFILE_DIR="$r26/profile-document-only" OPENPENCIL_DEV_INSTANCE_PORT=18963 \
  OPENPENCIL_WEB_BUNDLE_DIR="$r26/site/pkg" \
  OPENPENCIL_CANVASKIT_DIR="$PWD/crates/op-host-web/assets/canvaskit" \
  OP_R23_TRACE_MP4=1 "$CARGO_TARGET_DIR/debug/openpencil-desktop" --serve-web 18962 \
  "$r26/fixture/project/板/r26-relative-motion.op" \
  --host 127.0.0.1 > "$r26/daemon-document-only.log" 2>&1
```

## Export, persist and withdraw the binding

1. Open each daemon's `/` in its own isolated browser tab and wait for
   `html[data-op-smoke="ok"]` and the real file-bound document pull.
   Do not load a transformed copy of the document into the Web editor.
2. In the granted tab, switch from page 2 to page 1 and back. Wait for
   each real `/api/mcp/document` POST acknowledgement. Use **File → Save**
   and wait for `/api/file/save`. Both paths send a document without
   binding bytes. Save the actual file and observation log.

   ```sh
   cp "$r26/fixture/project/板/r26-relative-motion.op" "$r26/browser-saved.op"
   orca eval --page "$granted_page" --expect-url http://127.0.0.1:18960/ \
     --expression 'JSON.stringify(window.__r26.wire())' --json > "$r26/browser-save-sync.json"
   ```

3. In each tab select **Relative Texture Motion Board** on page 2, then
   use **File → Export → MP4**. Use 1×, Mount, 12 fps, automatic 1.00 s,
   white matte and reduced motion explicitly off (toggle it on and off).
   Arm `window.__r23.arm('granted')` or `window.__r23.arm('document-only')`
   and click **Export via Local Daemon**. Save each original disk download
   as `web-granted.mp4` or `web-document-only.mp4`. Store the actual capture
   from each tab. Run the second command against the tab for port 18962.

   ```sh
   orca eval --page "$granted_page" --expect-url http://127.0.0.1:18960/ \
     --expression 'window.__r23.receipt().then(JSON.stringify)' --json > "$r26/browser-granted.json"
   orca eval --page "$narrow_page" --expect-url http://127.0.0.1:18962/ \
     --expression 'window.__r23.receipt().then(JSON.stringify)' --json > "$r26/browser-document-only.json"
   ```

4. Run the independent desktop test on the same on-disk document and
   folders. It uses the native folder picker's resolver and the desktop
   file save action's exporter, without the GUI pickers or HTTP. It
   checks the single allowed key/PNG bytes and refuses a grant that does
   not contain the document. It writes one MP4 per grant.

   ```sh
   OP_R26_MP4_RECEIPTS="$r26" OP_R23_TRACE_MP4=1 cargo test --locked --offline \
     -p op-host-desktop -p op-render-export --features op-render-export/raster-trace \
     --test project_motion_receipt -- --ignored --nocapture
   ```

5. With the granted daemon still running, run the following request-only
   control. It drops **only** `projectImages` from the captured Web request
   before replaying it. The authorized daemon document snapshot is not
   changed. A read with the other loopback origin also sees the document
   without any project asset bytes.

   ```sh
   python3 scripts/render-parity/project-motion-proof.py "$r26" control
   ```

6. Stop the granted daemon, leaving its already-mounted editor tab open.
   Reopen the same export dialog, choose MP4, arm
   `window.__r23.arm('daemon-offline')` and click the same secondary action.
   Wait for the unavailable message. Save the receipt as
   `browser-daemon-offline.json` using the same `orca eval` expression.
   There should be only the failed health GET, no motion POST, Blob or
   CanvasKit export surface. Stop the second test daemon when finished.

```sh
python3 scripts/render-parity/project-motion-proof.py "$r26" verify \
  --ffmpeg "$ffmpeg_path" --ffprobe "$ffprobe_path"
```

`verify` uses pre-existing FFmpeg/ffprobe for observation only. It compares
actual disk downloads, browser Blobs, response bytes and native files,
checks all 13 PTS/durations, identifies both halves of the PNG at four
internal points across all frames and saves decoded frames 0, 6 and 12.
The RGB tolerance identifies a palette after H.264 decoding. It does not
replace binary equality or change the existing independent strict gate.

## Observed boundary

The granted Web/native files were identical (8,531 bytes) with red and
cyan on both tiles at 0, 0.5 and 1.0 s. The two ungranted files and the
removed-request-map control were also identical to each other (8,170
bytes), but have two solid tiles instead of the PNG. A successful MP4
container or completion message in those latter cases is **not** evidence
that relative assets rendered. The fallback behavior is unchanged.

The initial same-origin file-bound snapshot is intentionally allowed to
carry the authorized binding so the Web editor can draw its textures.
Neither the actual save to disk nor the two outgoing live-sync document
pushes carry it. Both keep the literal authored URL strings. These
observations cover one local Apple Silicon host, no audio, one granted
PNG and the test folders, not external sources, cold offline loading or
two independent raster backends agreeing byte for byte.
