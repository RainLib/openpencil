# R109 · Move multi-selection gestures

Move now has a separate, editable selection union for plain unrotated rectangle and text roots. The same resolved `LayoutScene` bounds drive the outline, resize hit regions and frozen gesture. This is not the R89 Scale transform. Move authors per-axis geometry and text sizing policy, leaving the font size, stroke, corner radius, content and untouched axes alone. A detached draft paints the gesture until release, when one history entry records only a real change. No change was made to the R95/R104 Inspector routing or text measurement.

## Reference results and decisions

The R107 rectangle and automatic-text fixtures are unchanged. Additional trusted inputs used three new anonymous Pen Chrome lanes at DPR 2, offline before editing. The loaded Pen editor assets remained `page-de931e5f62c3b46b.js` / `pencil.f261fc1f.wasm` from `dpl_HywFDUNmm7E3PCqzU4MWbiTngjWU`. The current OpenPencil negative control was separately replayed at both widths with both fixtures. All four private daemons served the same Wasm bytes as the then-live preview, SHA-256 `037ad3f2f61a3247572dcb0370249302cf4e4794a2d7b0cf5ffd4b30757fcfd0`. The rectangle corners do not resize in that build. The wide mixed corner happens to translate the two nodes because the hit overlaps the text, while the narrow lane did not write. Blank spots do not translate at either width. The independent Scale remains undoable. [R107 archive](../r107-move-selection/README.md) · [Compact R109 receipts](evidence.json)

| Probe | Measured and implemented behavior |
| --- | --- |
| Painted and active regions | `#3D99FF` connected outline plus rectangle member outlines. Text owns baseline strokes, not another text box. Four `8×8` square handles with `6×6` white centers, no visible side knobs, and a centered `19px` blue chip with white ink `6px` below the union. Those sizes stay in logical CSS px at 100% and 200%. |
| Hit regions | Pen returns a diagonal resize cursor through ±7 CSS px from each corner on the sampled diagonal. At bottom-right it also does so along both axes, and at ±8 on the diagonal it no longer reports resize. Mid-side normal sweeps switch to horizontal or vertical resize through ±7, without a painted handle. OpenPencil uses equivalent platform resize cursors. Pen's separate rotation ring outside the corners is not part of this change. |
| Blank tap versus drag | Plain clicks and 1–4 px horizontal motion clear on release. Shift keeps the pair. A `[3,3]` CSS displacement keeps the pair without editing. `[5,0]` or `[4,4]` translates from the original positions, including with Shift. OpenPencil defers the choice until release, does not arm a marquee on that blank hit, and hides selection chrome during live translation. Other nodes, frame labels, panels and tool modes still own their existing hits. |
| Free resize | For `(+60,+26)` at bottom-right, A stays at `(-196,-132)` and becomes `132×73`. Left/top movement and inward corner movement also match the measured per-axis math, with the opposite theoretical anchor unchanged. Member dimensions round to document pixels, so the authored outer edge can differ by up to a fractional pixel. |
| Shift resize | Corners use the larger of the two scale ratios, even while shrinking. The example becomes `132×79`. Shift on one side also preserves the ratio, anchoring the perpendicular axis at the original center. Right `(+42,+11)` yields A `[-196,-145.3333,122,73]` on rectangles. |
| Auto text resize | Free horizontal writes W and changes Auto width to Auto height (`fixed-width`), keeping H absent. Vertical freezes the resolved width and writes H, producing Fixed size. Corners and constrained sides write both. The measured 16px font stays unchanged. Translation leaves the policy and absent dimensions alone. The box comes from the renderer, not an Inter-specific guess. |
| Escape | Pen deselected and still committed the edit on pointer release in the extra samples. OpenPencil intentionally follows R109's cancel contract instead. Escape during the captured drag drops the draft before release. Escape at rest uses its original selection path. |

Unsupported selections retain legacy input and overlay behavior. This includes nested or instanced geometry, locked/hidden/transformed roots, protected geometry, constrained or bound sizes, rich text, and collaboration states that disallow the necessary writes. A selection that would need an unsupported collaborative text-policy write does not advertise the new resize grips. The scope is the professional pointer canvas, not touch, presentation or reader modes. Dragging through the opposite edge clamps to positive dimensions rather than reflecting nodes. Rotation, Alt-resize and snapping are not added here.

## Verification and handoff

`reference.mjs` records the exact hit sweep, Shift and negative cases with raw inputs, cursor assets, screenshots and author values from Pen. `replay.mjs baseline` records and verifies the four current-package lanes via R107's capture harness. `replay.mjs candidate` requires an independently built package. It checks the same authored geometry, live paint, cursor classes, actual selection, one Undo and the unchanged Scale control. The supplemental replay performs trusted blank clicks and threshold drags, Escape during translation and resize, and verifies an actual File → Save response, bytes on disk, an independent reopened daemon and unchanged saved bytes after Undo. Added editor-core and native-host tests cover the same transaction math, fallback, paint preview geometry and real pointer routing with a collapsed Inspector.

From this worker checkout set `R109_R107_DIR` to the coordinator archive if it is not available adjacent to this directory. No script creates a package or uses 4310 as an editing target. If the preview advanced, `R109_ARCHIVED_BASELINE=1` allows replay from a preserved package with the original SHA instead of checking 4310. `replay.mjs recorded-baseline CAPTURE_OUT` verifies an existing capture without opening a browser.

```sh
export R109_R107_DIR=/path/to/docs/testing/r107-move-selection
node docs/testing/r109-move-selection/reference.mjs /tmp/r109-ref rectangles wide
node docs/testing/r109-move-selection/reference.mjs /tmp/r109-ref rectangles narrow
node docs/testing/r109-move-selection/reference.mjs /tmp/r109-ref mixed wide
node docs/testing/r109-move-selection/replay.mjs baseline /tmp/r109-base "$CURRENT_PACKAGE" "$EXISTING_DAEMON"
node docs/testing/r109-move-selection/replay.mjs candidate /tmp/r109-candidate "$CANDIDATE_PACKAGE" "$EXISTING_DAEMON"
```

The worker ran three reference and four baseline browser lanes, direct changed-file `rustfmt`, the file line cap, whitespace, widget-boundary and duplication checks. The candidate replay and Rust tests were **not executed**. The coordinator owns builds, candidate browser confirmation, and preview promotion. From the stable target, the focused unit entry points are `bash scripts/cargo-local-verify.sh test --locked -p op-editor-core --lib selection_move` and `bash scripts/cargo-local-verify.sh test --locked -p op-host-native --features gl-host --lib move_selection_tests`.
