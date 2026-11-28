# R82 · Persistent Scale tool

The integrated release passed both product replays, including the actual save/open round trip. [Release measurements and captures](../r82-r84-release/README.md)

## Live Pen reference

The reference used `https://app.pen.dev/` in fresh anonymous Chrome profiles. Each page was taken offline before authoring the scratch geometry. The two lanes use `1298 × 1029` and `820 × 900` CSS pixels at DPR 2. No account, personal file, clipboard, internal editor state, or page code was accessed. Inputs go through Chrome and are checked for `isTrusted`. The existing [R80 receipt](../r80-canvas-tool-rail/README.md) covers Move Tools geometry, menu choices and Escape focus return.

| Gesture | Visible result |
| --- | --- |
| Move/V, bottom-right `(+60,+10)` on 120×80 | About 180×90 (one narrow sample measured 91 high). Stroke stays 8, corner radius stays 10. |
| Scale/K, same drag | 180×120 at the same top-left. Factor 1.5, stroke 12, corner radius 15. One Undo restores the original. |
| K, bottom-right `(-60,-10)` | 105×70. The larger width/height ratio also wins when shrinking. |
| K, bottom-right `(+10,+40)` or `(-30,+40)` | 180×120. The larger height ratio wins. |
| K, right outline above its midpoint, `(+60,0)` | 180×120. Left-edge center stays fixed and the top moves up 20. Four white corner grips are painted. The midpoints have no visible grip. |
| K, a drag from within the picked rectangle | Body translates by the pointer delta. Its dimensions and ink are unchanged. K remains armed when the selection is cleared and a different node is picked. |
| K, 200×150 frame title picked, bottom-right `(+100,+75)` | Frame 300×225. Occupant `(22,24,40,32)` becomes `(33,36,60,48)`. Plain Auto text moves from `(36,74)` to `(54,111)` and font size 16 becomes 24. The observed text bounds change from 62×22 to about 92×33. |

`evidence/reference.json` indexes the numeric fields, actual pointer positions, the SVG glyph and sample pixels. The PNGs show the sampled strokes, grips and live frame/text. The recorded artboard also includes the nested rectangle. The compact capture script repeats the standalone rectangle and frame-plus-text cases in fresh profiles. Numeric or corner-specific modifier behavior beyond the gestures above was not established by this replay.

## Product scope

R82 shares the Scale tool and gesture across the Rust Native and Web editor hosts. Move resize keeps the original path. The selection slot remembers Move or Scale while a different tool is active. Body picking, moving and marquee continue through the selection path. K adds the four-grip scale outline, edge hit area and persistent uniform rescaling. Escape, tool change or window focus loss drops the isolated preview. Dragging back to the original factor makes no Undo entry. Release applies one validated replacement and one normal history transaction.

The current transform is intentionally limited to a single selected fixed-size, unrotated rectangle or free-layout frame with supported descendants, or a single plain text node with a literal font size. Nested supported objects keep their relative tree positions and scale their local offsets. Numeric dimensions, stroke thickness/dashes, corner radii, font size and letter spacing scale. Unitless line height and Auto text growth remain unchanged. Solids, including referenced colors, retain their authored paint. Unsupported selections or descendants withhold Scale handles rather than applying part of a transformation or falling back to Move resize. This includes flex and keyword/expression sizing, rotated/flipped or masked geometry, animation/constraints, reusable components, instances and groups, paths/ellipses and other unsupported types, rich text, effects/non-solid paints, locked content, multiselection, and live collaboration. Drag factors clamp at 0.01 instead of flipping around the opposite anchor. These are product limits, not claims about Pen behavior.

The discrete factor/anchor seam is `op_editor_ui::widgets::selection_scale::capture(state, scene)` → `ScaleSelection::prepare(state, factor, ScaleAnchor { x, y })` → `ScaleEdit::commit(state)`. The anchor takes normalized coordinates in `0..=1`, so `(0.5, 0.5)` is the center and `(1, 0)` is top-right. It uses the same preflight, exact transform and undo as pointer release. The Scale-only numeric inspector, anchor controls and their focus/Enter choreography are outside this canvas change.

## Replays

From the repository root, using Node with `WebSocket` support and a system Chromium/Chrome:

```sh
proof=$(mktemp -d)
node docs/testing/r82-scale-tool/pen-reference.mjs "$proof/pen"
node docs/testing/r82-scale-tool/summarize-reference.mjs "$proof/pen" "$proof/pen-evidence"
OPENPENCIL_REPLAY_DAEMON="$PWD/target/release/op-host-web-server" \
  node docs/testing/r82-scale-tool/replay.mjs "$PWD/target/web-package" "$proof/r82"
```

The product replay starts the managed daemon with a disposable copy of `fixture.op` and drives CanvasKit through a disposable Chrome session. It verifies real pointer picking, menu focus, bare K/V and focused field ownership, visible draft pixels without a daemon edit, Escape without an Undo entry, stroke/radius versus V, one-step Undo, edge anchoring, and a scaled frame with an occupant and text. It exercises File → Save and File → Open against the same scratch file, checks the HTTP save and on-disk geometry, then checks reopened pixels and compares the editor’s downloaded copy to the managed file. `baseline` as the third argument verifies only Move resizing and the absence of Scale against the pre-R82 bundle.

The worker ran both baseline lanes against the existing parent release bundle, live anonymous Pen, JavaScript syntax checks, the 15-locale catalog gate, the Rust duplication ratchet and `git diff --check`. Rust compilation/tests, a freshly staged bundle, product Scale replay and native runtime verification belong to the coordinator. Targeted tests are in `selection_scale_tests.rs`, `toolbar.rs`, `resize_drag_tests.rs` and native `input_drag_tests.rs`.
