# R54 · Replaying a blank Deck return

[Decision and evidence](report.md) · [Camera residuals](evidence/summary.json) · [Original traces](evidence/traces.tar.gz)

Commands run from the repository root. The stock mirrored [west](../r48-deck-fallback/west.op) and [east](../r48-deck-fallback/east.op) Decks are editable. Only disposable copies are opened for saving. Chrome is a separate headless process and profile (Node 26 was used). Set `R11_CHROME` for another executable.

## Public reference, with no markers added

```sh
work="$(mktemp -d "${TMPDIR:-/tmp}/op-r54.XXXXXX")"
r48=docs/testing/r48-deck-fallback
for draft in west east; do
  for size in wide narrow; do
    node "$r48/pen-reference.mjs" "$work/pen-$draft-$size" "$draft" "$size" --r54
  done
done
node "$r48/pen-reference.mjs" "$work/pen-repeat-east-narrow" east narrow --r54 blank-above
```

Each lane uses the public anonymous editor. After the blank editor loads, the browser goes offline before creating three frames using real controls. No account or existing document is used. The two viewport sizes are 1298×1029 and 820×900 CSS px at DPR 2. The trial names and geometry are those in R48, plus the same blank split with the rail closed. The last command repeats the extra narrow edge-clipped case. It is not necessary for the six R48 cases.

Immediately before Present and again after stable Escape, the probe uses real bidirectional wheel steps to expose samples of the same painted frame edges. It inverts the motion, revisits the same edge, and restores the original pose before editing. A fitted camera uses delivered wheel deltas and screenshot pixels only. Source code, programmatic pan/zoom and private Pen state are not read. The left/right edge overshoot accounts for a wider board covering the entire aperture. The release run serializes wheel events with two observed rAFs per step instead of assuming event-correlation from command timing. Node output keeps separate measurements for the original pose, inverse, held-out steps and a repeated landing.

## File-bound CanvasKit

Stage `00567d0ee` from a separate local baseline checkout and stage the candidate from this branch. Use the same R32 stage command for both. For the candidate east lane:

```sh
bash docs/testing/r32-presentation-camera/stage.sh "$work/site"
mkdir "$work/east"
cp "$r48/east.op" "$work/east/deck.op"
bash "$r48/serve.sh" "$work/site" "$work/east/deck.op" 19157 east
```

From a second shell set the same `work` and `r48` values:

```sh
node "$r48/replay.mjs" http://127.0.0.1:19157 "$work/east/deck.op" "$work/fixed-east-wide" east wide --fixed --r54=composition
node "$r48/replay.mjs" http://127.0.0.1:19157 "$work/east/deck.op" "$work/fixed-east-narrow" east narrow --fixed --r54=composition
node "$r48/replay.mjs" http://127.0.0.1:19157 "$work/east/deck.op" "$work/reduced-east-narrow" east narrow --fixed --r54=composition --reduce
node "$r48/replay.mjs" http://127.0.0.1:19157 "$work/east/deck.op" "$work/compat-east-narrow" east narrow --fixed --compat
```

Repeat with west and its disposable fixture/server. Use `base-*` names and `--fixed --r54=fit` on the integrated baseline. Run `--r54=composition --case=blank-split-certified --save` last on a **separate** candidate copy. Copy the saved bytes to a new scratch path and start a fresh daemon with `serve.sh … east --reopened`. Use `replay.mjs … east narrow --fixed --r54=composition --case=blank-split-certified --reopened`. That verifies a new process and browser profile, not a page refresh with in-memory scene data.

For the independent routed Shader/SVG/mask Play regression, serve the candidate stage with `python3 -m http.server 19158 --bind 127.0.0.1 --directory "$work/site"` and run `node docs/testing/r15-play-frame-owner/replay.mjs http://127.0.0.1:19158 "$work/r15-play" --play-only`.

## Skia and offline trace verification

```sh
OPENPENCIL_R48_NATIVE_OUT="$work/native" cargo test --locked --offline -p op-host-native --features gl-host \
  --test r48_deck_fallback --test r43_deck_launch --test r37_deck_handoff \
  --test r32_presentation_zoom --test r27_presentation
cargo test --locked --offline --no-fail-fast -p op-editor-core -p op-editor-ui -p op-preview-core \
  -p op-host-native -p op-host-web --lib --features op-host-web/canvaskit,op-host-native/gl-host

mkdir "$work/raw"
tar -xzf docs/testing/r54-blank-return/evidence/traces.tar.gz -C "$work/raw"
node docs/testing/r54-blank-return/analyze.mjs "$work/raw" > "$work/recomputed.json"
node docs/testing/r54-blank-return/analyze.mjs "$work/raw" --compact > "$work/summary.json"
cmp "$work/summary.json" docs/testing/r54-blank-return/evidence/summary.json
```

The compressed files are measurements, input events, screen recording timestamps, product state receipts and concise build/test logs. The full frame sequences are reproduced by the commands above. The checked-in PNGs are selected full-size compositor and Skia frames. Native tests run the real host and raster on this machine, not a system window.
