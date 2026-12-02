# Command Palette and Find layers replay

This replay covers the in-editor navigation surfaces in O01 and O02 of
`docs/pen-dev-audit/ux-rebuild-prep`. It runs the real loopback daemon and
CanvasKit editor in an Orca browser tab. The file under test is a disposable
copy of `fixtures/editor-ux-pair.op` without the slides scenario and with a
second matching rectangle name. No Pen account or user document is involved.

```sh
cargo build --locked -p op-host-web-server
cargo build --locked --release --target wasm32-unknown-unknown \
  -p op-host-web --no-default-features --features canvaskit
nav_audit=$(mktemp -d /tmp/openpencil-editor-nav.XXXXXX)
wasm-bindgen --target web --out-dir "$nav_audit/pkg" \
  target/wasm32-unknown-unknown/release/op_host_web.wasm
bash tools/stage-web-assets.sh "$nav_audit/pkg/assets"
python3 docs/testing/editor_navigation_replay.py \
  --daemon target/debug/op-host-web-server --bundle "$nav_audit/pkg" --out "$nav_audit/web"
OPENPENCIL_EDITOR_NAV_SHOT_DIR="$nav_audit/skia" cargo test --locked \
  -p op-host-native --features gl-host --test editor_navigation_capture
cargo test --locked -p op-editor-ui --lib editor_navigation
```

Use Orca with dark appearance. The replay asserts CSS viewports of 1298 × 1029
and 520 × 470, DPR 2, and browser zoom 1. To keep the generated UI labels
predictable it sets English in the isolated browser origin. It drives the
buttons and rows through trusted pointer events at their painted bounds,
operates Cmd+P/F, Esc, wheel and search with browser input, and uses the
daemon's read-only document and selection endpoints for assertions.

| Evidence | What the replay checks |
| --- | --- |
| `02`, `04`, `06` motion JSON and `-start` / `-mid` CanvasKit snapshots | The root scales around the top centre and has the same top edge. The field is the real browser combobox. Esc no longer owns the keyboard when the visual shell leaves. A delayed or throttled browser can skip an intermediate frame. The Rust tests verify the exact 100 ms curve rather than assuming event-to-present latency is the curve. |
| `03-command-palette.png`, `07-filtered-real-undo.png`, `receipts.json` | Fixed (369, 144.06, 560, 448) shell. Undo is disabled without history. After a real nudge, the filtered Undo restores the selected rectangle's x from 59 to 58. |
| `08`–`12` Find screenshots and JSON | The Inspector gives way and the initial selection clears. The highlighted result stays transient on cancel, a second Esc has no editor effect, and a click and an ArrowDown + Enter select real nodes. Normal nudge and Undo work after the search closes. |
| `13`–`15` narrow screenshots | The Palette keeps its shell and search header while the wheel reveals lower results. Clicking a real command is possible in the clipped list. Unmatched palette and layer queries remain open without executing anything. |
| `16-reduced-open.json`, `17-reduced-close.json` | The browser's media-query response is simulated for the reduced-motion case, then the replay asserts there are no scaled frames. |

The composition test dispatches `CompositionEvent` and `beforeinput` on
the real focused input, then checks the single CJK commit and actual selection
of the matching text node. Those composition events are synthetic and do not
verify OS candidate windows. The native integration test drives the actual
Rust input adapter and offscreen Skia at DPR 2 without opening or focusing a
system window.
