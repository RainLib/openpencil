# Workspace Inspector replay

Start from the synthetic [editable fixture](../../crates/op-host-native/tests/fixtures/r5-inspector.op).
The freeform Frame is 640 × 420 with one 220 × 120 Rectangle at (58,80).
It is safe to make a copy for this replay. Do not use a currently open
editor tab or an original design file.

## Native host and preview evidence

```sh
r5="$PWD/target/r5-inspector-receipts"
mkdir -p "$r5"
OPENPENCIL_UX_EVIDENCE_DIR="$r5" cargo test --locked -p op-host-native \
  --features gl-host --test editor_ux_reference -- --nocapture
```

The tests call the native pointer, keyboard, text draft, wheel, undo/redo,
and Skia authoring paths and capture the composed surface at DPR 2.
They are not captures from a macOS window and do not cover OS key delivery.

## Web CanvasKit replay

For the R5 and R7 integration smoke test, run `python3 scripts/r5-inspector/replay.py --daemon target/debug/op-host-web-server --bundle "$OPENPENCIL_WEB_BUNDLE_DIR" --out "$r5/inspector-smoke"` with Orca on PATH. It selects the real Rectangle from Find Layers, commits X with Tab, commits Y, undoes both edits, and scrolls a narrow Inspector. The manual steps below also cover Shader authoring and the source comparison.

Build the desktop or standalone web daemon and the CanvasKit WASM host.
Set `OPENPENCIL_WEB_BUNDLE_DIR` to a wasm-bindgen `--target web` bundle and
`OPENPENCIL_CANVASKIT_DIR` to `crates/op-host-web/assets/canvaskit`.
Stage bundle assets via `tools/stage-web-assets.sh`.

```sh
mkdir -p "$r5/scratch"
cp crates/op-host-native/tests/fixtures/r5-inspector.op "$r5/scratch/inspector.op"
python3 scripts/render-parity/project-texture-proof.py --output "$r5/texture-project" stage
cp -R "$r5/texture-project/fixture/project/board/素材" "$r5/scratch/"
target/debug/openpencil-desktop --serve-web 18935 "$r5/scratch/inspector.op" --host 127.0.0.1
```

Open `http://127.0.0.1:18935/?locale=en-US&theme=dark` in a new tab with
a 1298 × 1029 CSS viewport at DPR 2. Use logical screen coordinates.

1. With the first document fit still at 100%, middle-drag (690,433) to
   (979,895). The Frame should now start at (470,268). Select the Rectangle
   in Layers (103,241). Compare the header, Context, Alignment, Position,
   Layout, Appearance, Fill, Stroke and Effects. Code opens the existing
   functional code editor. Export retains its enabled formats and scales.
2. Click the Inspector button at (1264,72) twice. The body disappears
   immediately, the zoom controls move by 229 px, and the selected node
   and camera stay the same. Reopening restores the body.
3. Click X (1126,288), press Cmd+A, type 72, and press Tab. The outline
   moves 14 px and Y takes focus. Escape, then Cmd+Z restores X=58.
4. Resize the same tab to 820 × 700 at DPR 2. With the pointer at
   (735,566) wheel down. Verify the title stays pinned and the wheel
   reveals Code and Export without moving the artboard.
5. Resize back and scroll the Inspector to its top. The solid fill's
   detail button is at (1240,584). In the expanded first Fill row, open
   its paint type at (1130,585), choose Shader and then Custom SkSL.
   Use the Inspector source field to paste and apply this program:

   ```sksl
   uniform shader tex;
   half4 main(float2 p) { return tex.eval(p); }
   ```

6. Focus the Texture parameter, replace its value with
   `Image: ./素材/纹理.png` and press Enter. Check Undo and Redo. Paste
   `half4 main(float2 p) { return missingColor; }` as source and apply.
   The compiler should reject it and preserve the last good draft and
   binding. An ordinary image reference does not grant file access.
7. Click File (33,25) → Save (70,195). Verify the scratch file on disk.
   Stop and restart the same file-bound daemon and reload the tab. The
   restarted project resolver should find the synthetic PNG in its granted
   project directory. Reselect the Rectangle and verify the red/blue
   split, the same SkSL, and the unchanged UTF-8 URL.
8. Open an Effects + menu and try a preset above or below its trigger at
   a short viewport. Scroll the actual Inspector body to access its
   existing reorder and export controls.

For the independent anonymous Pen reference, recreate the same Frame and
child through normal editing. Verify the width, height and relative
coordinates before capturing both widths. An existing reference can also
be used from the audit directory. Keep the URL pinned when running any
browser actions and do not operate on a signed-in user's file.

Place the captures in the evidence directory with the names used by
`inspect-pixels.py`. It reports RGB differences in the shared bands and
artboard samples without imposing an identity requirement.
