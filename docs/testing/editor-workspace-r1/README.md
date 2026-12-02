# Editor workspace R1

R1 replaces the professional editor's shell. The canvas backing surface, the unobstructed editing band, and the animated chrome are separate. The sidebar and inspector can move or disappear without shifting the document camera. Rust resolves the sidebar, composer, inspector, zoom controls and toolbar for CanvasKit and native Skia. The pointer paths and accessibility tree use those same rectangles, including during the sidebar transition.

The baseline is `730c0a97a`. Product and native replay use disposable copies of the repository's [editable deck](../fixtures/editor-ux-pair.op), SHA-256 `32802c3b27170e101cd63d1fd5a7934bd950ac3753f1b7086fba570bb70832d1`. The wide comparison uses the public, offline Pen rectangle at 100% and the same white frame/gray rectangle positions, with a 1 CSS px raster-edge tolerance. The product sample intentionally has a second board and an empty page. Pen was captured in English and OpenPencil in its default Simplified Chinese. The narrow public reference is an anonymous **unselected** document. No account, installed Pen application, user document or OS input session was accessed for R1.

## Layout evidence

All values are CSS pixels `(x, y, width, height)`. Chrome captures use dark mode, browser zoom 100%, DPR 2. The archived wide Pen PNGs were exported at CSS size. The product and newly captured narrow PNGs retain the DPR 2 backing resolution. Bounds in `r1.json` are `[left, top, right, bottom]` from the actual accessibility mirror after paint. Baseline geometry was read from its rendered crops because that version's mirror did not expose region bounds. Native evidence is the Skia raster host at 2×, not a macOS window capture.

| 1298 × 1029, Rectangle selected | Public Pen | OpenPencil before | OpenPencil R1 |
| --- | --- | --- | --- |
| Canvas backing surface | 0, 0, 1298, 1029 | Same browser backing canvas, constrained drawing area | Same backing canvas, full drawing stage under the chrome |
| Left card, expanded | 8, 52, 378, 870 | 8, 52, 232, 969 | 8, 52, 378, 870 |
| Composer, expanded side | 8, 930, 378, 91 | Approximately 252, 893, 420, 124 | 8, 930, 378, 91 when idle |
| Composer, sidebar closed | 215, 973, 639, 44 | Canvas-left rather than centered | 214.5, 973, 640, 44 when idle |
| Rail outer frame, expanded / closed | x394 / x8, y312.5, 36 × 404 | x248 expanded, y334.5, 36 × 360 | x394 / x8, y312.5, 36 × 404 |
| Inspector | x1069, y52, w221. Two captures give h879 and a bottom at y1021 | x1070, y52, w220, h969 | x1069, y52, w221, h969. OpenPencil sections retain their own layout |
| Assets anchor / Play | 1186 / 1250, y12, 28 × 28 | Different order and row height | 1186 / 1250, y12, 28 × 28. Assets opens the existing Asset Center |
| Zoom group with Inspector | 949, 989, 112, 32 | Docked against the old canvas edge | 949, 989, 112, 32, plus an independent OpenPencil timeline slot to its left |

| 820 × 760 | Public Pen, unselected | OpenPencil before, selected | OpenPencil R1, selected |
| --- | --- | --- | --- |
| Sidebar, expanded | 8, 52, 378, 601 | 8, 52, 232, 700 | 8, 52, 378, 601 |
| Composer, expanded side | 8, 661, 378, 91 | Around 252, 624, 328, 124 | 8, 661, 378, 91 |
| Composer, sidebar closed | 90.5, 704, 639, 44 | — | 8, 668, 575, 44 |
| Inspector | No selection | 592, 52, 220, 700 | 591, 52, 221, 700 |
| Sidebar rail toggle, expanded | x398, y182, 28 × 28 | x252, y204, 28 × 28 | x398, y182, 28 × 28 |

At 820 × 760, the selected document still has a 205 px usable middle band and both inspector and zoom remain accessible. Closing the rail places the composer above the zoom group with an 8 px gap. Pen's narrower unselected sample retains its nominal composer and zoom bounds even when their boxes overlap. R1 deliberately separates them. Layout values do not establish full typography, visual content or interaction parity.

| Evidence | Before | R1 | Pen |
| --- | --- | --- | --- |
| 1298 × 1029 selected | [CanvasKit](evidence/baseline-1298-selected.png), [Skia](evidence/skia-baseline-1298-selected.png) | [CanvasKit](evidence/r1-1298-selected.png), [Skia](evidence/skia-r1-1298-selected.png) | [100% sample](evidence/pen-1298-selected.png) |
| 1298 × 1029 sidebar closed | — | [CanvasKit](evidence/r1-1298-closed.png) | [100% sample](evidence/pen-1298-closed.png) |
| 820 × 760 | [CanvasKit](evidence/baseline-820-selected.png) | [CanvasKit](evidence/r1-820-selected.png), [closed](evidence/r1-820-closed.png), [Skia](evidence/skia-r1-820-selected.png) | [Anonymous, unselected](evidence/pen-820-toggled.png) |
| Motion and geometry | [Baseline browser metadata](evidence/baseline.json) | [Browser rectangles and frame trace](evidence/r1.json), [headless Skia mid-transition](evidence/skia-r1-1298-half.png) | [Wide](evidence/pen-1298-metrics.json), [narrow](evidence/pen-820.json), [narrow closed](evidence/pen-820-initial.png) |

The wider reference geometry comes from the earlier UX-01 public comparison and the measured workspace/layout prep. The narrower sample uses a fresh headless Chrome profile, loads the [public Pen editor](https://app.pen.dev/), turns network access off after confirming the anonymous shell, then clicks the visible Sidebar button and reads its layout boxes. No private or original `.pen` data is read.

## Motion and focus

- Sidebar carrier, tool rail and composer use the measured 150 ms `cubic-bezier(0,0,0.2,1)` track. Both hosts sample one clock. The geometry does not jump on reversal or rebase the scene. Reduced motion snaps to the target. The closed rail does not keep the Layers keyboard region alive.
- Sidebar, Play, Asset Center and the zoom value use the 150 ms hover feedback where that time was captured. Chat/Layers/Slides use a separate 150 ms `ease` selection/hover wash. No modal inherits those timings. Inspector disclosure stays immediate because no inspector root transition was observed.
- Sidebar and inspector controls have stable accessible IDs and support Enter/Space. Tab reaches Sidebar, and the browser keeps that control focused through the move. Chat takes the real composer keyboard focus, Layers releases it, and collapsing the inspector retains the selection. Entering deck Play removes editor-only focus targets and input affordances. The Skia test sends host inputs and tests the same focus IDs, but does not exercise OS focus delivery.

## Replay

Make a disposable copy of `docs/testing/fixtures/editor-ux-pair.op` for each daemon. Use separate loopback ports and bundles for `730c0a97a` and R1. The Web replay starts an isolated Chrome profile. It checks actual backing resolution, focused editor inputs, visible accessible buttons, selected state, intermediate rail frames, reduced motion, the daemon's page/deck receipts and real Play renders. With `OPENPENCIL_R1_DOCUMENT_COPY` it imports a new editable SVG through the toolbar and browser chooser, then edits, saves and reopens the copy via the File menu. The save response is checked against the file on disk (Rectangle x moves from 58 to 59, two pages and the `slides` type survive).

```sh
cargo build --locked -p op-host-web --target wasm32-unknown-unknown --no-default-features --features canvaskit --release
wasm-bindgen --target web --out-dir crates/op-host-web/pkg target/wasm32-unknown-unknown/release/op_host_web.wasm
bash tools/stage-web-assets.sh crates/op-host-web/pkg/assets
cargo build --locked -p op-host-web-server
OPENPENCIL_SKIP_WASM_BUILD=1 OPENPENCIL_SKIP_SERVER_BUILD=1 OPENPENCIL_WEB_SERVER_BIN=target/debug/op-host-web-server OPENPENCIL_SERVE_PORT=18322 bash scripts/start-web-rust.sh /tmp/copy-of-editor-ux-pair.op
```

```sh
node tools/replay-editor-workspace.mjs http://127.0.0.1:18321/ /tmp/openpencil-baseline baseline
OPENPENCIL_R1_DOCUMENT_COPY=/tmp/copy-of-editor-ux-pair.op node tools/replay-editor-workspace.mjs http://127.0.0.1:18322/ /tmp/openpencil-r1
OPENPENCIL_UX_EVIDENCE_DIR=/tmp/openpencil-r1-skia cargo test --locked -p op-host-native --features gl-host --test editor_ux_reference
```

The [Chat](evidence/r1-820-chat.png), [SVG import](evidence/r1-820-import.png), [Play, slide 2](evidence/r1-820-play-two.png) and [reopen](evidence/r1-820-reopened.png) captures come from that replay. The SVG has actual editable descendants and is visible inside the narrow canvas. Chrome reported 9 intermediate rail bounds at 1298 px and 8 at 820 px, with the Sidebar control retaining focus. Reduced motion reported none at either width.

Run the Rust and bridge checks with the same source:

```sh
cargo test --locked -p op-editor-core -p op-editor-ui -p op-host-web -p op-host-native --features op-host-web/canvaskit,op-host-native/gl-host
cargo test --locked -p op-host-desktop
cargo test --locked -p op-host-services design_session
cargo check --locked --target wasm32-unknown-unknown -p op-host-web --no-default-features --features web
node --test crates/op-host-web/tests/op_ck_bridge_scale.test.mjs
python3 tools/check-duplication.py
bash tools/check-widget-boundary.sh
```

The editor tests also exercise native Skia shader editing and the CanvasKit shader bridge. The optimized package size workflow needs `wasm-opt`, which was unavailable locally. The CanvasKit release Wasm was built and run directly. Its import table contained no `env.*` imports, and the gzip size before optimization was 6,038,412 bytes.

## Boundaries

This is not a full Pen parity result. It does not establish matching inspector contents, pinned Chat contents, login or sync UX, Browser docking, Asset Center contents, actual Agent provider sends, or authored prototypes. Dedicated Browser, Goodies, Agent, component and prototype work remains separate. Primitives, Zoom and other popup-specific motions and focus choreography were not changed in R1. Known reference timings for those surfaces are not inherited from the sidebar. OS focus, the original HeroUI document and login-dependent states were not tested. Nothing was deployed, pushed or written to the Pen service.
