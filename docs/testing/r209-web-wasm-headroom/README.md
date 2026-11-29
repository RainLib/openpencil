# R209 Web Wasm headroom

One compact Serde writer now serves both periodic live sync and the
uncapped VS Code open/save/backup snapshot. The Code panel's selected roots
and referenced components and the generator's child fingerprint use the
same typed node encoder on Web. No file format, release setting, package
layout, import, daemon route, or browser request is added.

The writer budget remains a runtime input. Periodic sync still rejects a
chunk before appending bytes past 2 MiB, retains its existing oversize latch
and warning, and hashes exactly the same compact document bytes. Explicit
bridge operations still capture unbounded bytes and retain the existing
editor metadata, image table, conflict handling, generation and revision.
Selection resolution, raw/sanitized ZIP entries, asset extraction, model
dispatch, cancellation, and generated downloads are unchanged. Native
codegen and generator fingerprints still use `serde_json::to_string`.
The shared writer neither touches boot nor alters Components, Design Systems,
or any of their asset loaders. It also needs no new request when offline.

## Attribution before rebuilding

The `1a6c1a7e1` package read SHA-256
`4511f21a0bccfa344a68c7918af24c1374be82689ca5a6d9f6af40b09b518965`.
`gzip -c` on the final `op_host_web_bg.wasm` produced 6,289,042 B. The gate
uses `op_host_web_bg.opt.wasm` before renaming it, so its gzip filename adds
four bytes, yielding 6,289,046 B and 2,410 B of headroom.

The live integration output was rebuilt during inspection. The following
object sizes are from the pre-R209 archive with SHA-256
`9f5b5c66337960226831ca6cd24dab192a2287912219d14321fe9b19307d8d92`.
The release object contains two different local `PenNode::serialize`
implementations reached from capped sync and uncapped snapshot capture.
Three other uncapped callers in that object resolve to the AI bundle export,
generator output hash, and Code panel's input during repaint. Replacing only
the snapshot entry would leave the recursive node serializer live in those
other callers.

| Object-code group | Functions | Bytes | Object gzip proxy |
| --- | ---: | ---: | ---: |
| Capped sync root and its private dependencies | 97 | 127,047 | 26,658 |
| Capture root with the other uncapped callers still live | 14 | 28,511 | 6,473 |
| Capture branch with all three additional node call edges replaced | 80 | 124,537 | 25,124 |

The last row models dead code from direct relocation edges and keeps every
other incoming reference. It includes the old entry wrapper and excludes
ThinLTO, Binaryen and the new wrappers. These are attribution figures, not
additive savings or a measured release delta. With about 24.5 KiB of gzip
object code identified on the redundant side, 10 KiB is the conservative
integration target. Measure both optimized packages with the same gate and
toolchain before claiming that amount. The read-only model can be replayed
against a preserved pre-R209 archive on macOS without Cargo.

```sh
python3 docs/testing/r209-web-wasm-headroom/measure.py \
  "$CARGO_TARGET_DIR/wasm32-unknown-unknown/release/libop_host_web.rlib"
```

The phase/domain corpus and Style Guides were not candidates. Production
`canvaskit` already enables `op-editor-ui/runtime-style-guides` alongside
`slim-corpus` and stages `style-guides-v1.json`. The embedded shadcn kit is
3.7 KiB gzip by itself and would trade startup/offline behavior for little
headroom. The larger transliteration map is used by Jian Preview's action
generation, so deleting it would not be an equivalent change.

## Integration replay

On the integration checkout, use only its fixed `CARGO_TARGET_DIR` and
staging path `OPENPENCIL_WASM_PKG_DIR`. Run these serially without overriding
the gzip limit or optimizer.

```sh
bash scripts/cargo-local-verify.sh test --locked -p op-editor-core --lib compact_pen_json::tests
bash scripts/cargo-local-verify.sh test --locked -p op-editor-host-core --lib codegen::tests
bash scripts/cargo-local-verify.sh test --locked -p op-host-web \
  --no-default-features --features canvaskit --lib capped_serializer
bash scripts/cargo-local-verify.sh test --locked -p op-host-web \
  --no-default-features --features canvaskit --lib codegen_bundle::tests
bash tools/check-wasm-bundle.sh
OPENPENCIL_REPLAY_DAEMON="$CARGO_TARGET_DIR/debug/op-host-web-server" \
  node docs/testing/r209-web-wasm-headroom/replay.mjs "$OPENPENCIL_WASM_PKG_DIR"
```

The Rust tests pin byte parity against the stock serializer, accept the exact
byte boundary and reject the next byte before appending it, assert the actual
2 MiB background rejection, and compare a selected-image ZIP and an input's
referenced components to their previous encoding. The browser replay mounts
the served Wasm and uses the real managed bridge to open a document above
the periodic cap. It confirms the daemon received it, turns the network off,
and requires a complete backup response with the same document and metadata.
It passed on pre-R209 package SHA-256
`308950a70529647c3c79c81f8f8ed97a6fc8c99b60dd8ecd2a61ebfafb5e53fe`,
returning a 2,120,340-byte offline snapshot. The post-change run and actual
release gzip delta remain integration checks.

For a targeted Code panel browser comparison, use one scratch document with
a component instance and a second unselected node. In the regular browser
editor select the instance, open Code, select HTML, then go offline. Click
**Export AI Bundle** before generation and compare `manifest.json`,
`views/raw.json`, `views/sanitized.json`, and any image entry with the
baseline ZIP. Click **Generate** and save the generated HTML, confirming the
referenced component resolves and the output opens without a service.

## Integrated release result

The prior candidate with the Image and color changes was 6,312,407 gzip
bytes. With the shared encoder the same unchanged gate recorded 6,290,576
bytes, 880 bytes below its 6,291,456-byte cap, with zero `env.*` imports.
The second candidate also stages the catalogue index, which is not inside
the Wasm. The served Wasm SHA-256 is
`3e175069456da908544c42c3ebca3103ff7661c97575045d1a7a0ffa51cdfda7`.
The four focused Rust suites passed 13 tests. A real managed browser opened
the >2 MiB file, pushed it to the daemon, then returned a 2,120,340-byte
uncapped VS Code backup with the network disconnected. The document text
and editor metadata round-tripped. [Browser receipt](release-receipt.json).

The same candidate passed the 1280 × 1130 and 820 × 760 workspace replay
with the editable components fixture. At the screenshot's wide viewport
Comments remained 280 × 1066 at (992, 56), and all six prompt buttons were
38 px apart. The last example populated the separate composer without
sending. Components and Libraries both opened from the rail. A separate
1298 × 1029 and 820 × 760 replay dragged a real linked Button instance onto
the canvas and reopened that same instance and its reference after saving.

[Workspace receipt](workspace-receipt.json) · [Wide Chat and Comments](workspace-wide.png) ·
[Linked drop and reopen](components-receipt.json) · [Compact Components](components-compact.png).
These are the scratch fixture and the editable Web shell, not the original
native document or the authenticated review rail.

The verified artifact was atomically swapped into the existing [4336 local
preview](http://127.0.0.1:4336/?locale=zh-CN) without restarting the server
or changing its Tube scratch file. The served hash matches the above.
Fresh dark-theme Chrome mounted CanvasKit and showed both Chinese asset
tabs at 1298 × 900. [Served fingerprint](local-preview.json).
