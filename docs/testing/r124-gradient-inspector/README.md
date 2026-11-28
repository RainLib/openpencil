# R124 · Editable linear-gradient Inspector

Both editors rendered and edited the same R122 gradient. Changing the first stop
to `#FFB020` or moving it to `25%` repainted the Path, and Undo restored the
original paint in both. The parity gap is in the controls. Pen opens a live
gradient popover with a draggable stop rail. OpenPencil uses inline stop fields
beneath a static black/white type icon, and Tab leaves those fields for the
title bar. A separate OpenPencil stop-color picker also remained visible after
Escape cleared the selected layer.

## Scope and evidence

The comparison used fresh, disposable Chrome profiles, dark mode, and 100%
editor zoom at **1100 × 760** and **760 × 760** CSS px, both at **2× DPR**.
The run used Chrome `158.0.8127.37` and the OpenPencil assets verified at
`bdbc88a62`. The Pen entry chunk was `page-de931e5f62c3b46b.js`.
Pen was signed out on a fresh `untitled.pen`. Its real browser chooser imported
the byte-identical R122 SVG using the R122 public UI route. OpenPencil opened a
temp copy of R122's browser-saved `editable.op` through Home → Open File on an
ephemeral loopback server. No file was saved. Each path edit was performed via
trusted browser input, and the replays assert the resulting paint and Undo
from settled browser screenshots, without a private state or document API.

The specimen is the left-to-right 68 × 22 Path at `(22,98)` in the SVG's
260 × 150 viewport. It starts at `0% / #08BB68` and `100% / #D92BFC`, both
opaque. Replays check the fixture hashes, the sample bounds, and the original
R122 screenshot pixel witnesses before editing. The OpenPencil narrow lane
closed the left sidebar, set 100% zoom and panned left so that the right rail
did not hide the gradient's right edge. Its wide lane also closed the left
sidebar. [SVG](../r122-svg-import-reference/r122-editable-import.svg) ·
[OpenPencil document](../r122-svg-import-reference/editable.op) ·
[R122 receipts](../r122-svg-import-reference/receipts.json) ·
[R122 Pen replay](../r122-svg-import-reference/pen-reference.mjs)

| View | Pen | OpenPencil |
| --- | --- | --- |
| 1100 × 760 | [Gradient editor](evidence/pen-wide/editor.png) · [type menu](evidence/pen-wide/type-menu.png) · [receipt](evidence/pen-wide/receipt.json) | [Inline editor](evidence/openpencil-wide/editor.png) · [type menu](evidence/openpencil-wide/type-menu.png) · [receipt](evidence/openpencil-wide/receipt.json) |
| 760 × 760 | [Initially collapsed](evidence/pen-narrow/selected.png) · [expanded editor](evidence/pen-narrow/editor.png) · [color edit](evidence/pen-narrow/color-applied.png) · [receipt](evidence/pen-narrow/receipt.json) | [Inline editor](evidence/openpencil-narrow/editor.png) · [color edit](evidence/openpencil-narrow/color-applied.png) · [receipt](evidence/openpencil-narrow/receipt.json) |

## Entry, geometry and controls

Boxes below are `(x, y, width, height)` in CSS px. Pen boxes come from the
visible DOM. OpenPencil's Inspector comes from the visible accessibility
mirror. Its child boxes use the shared Rust paint/hit layout, checked against
the screenshots and the actual pointer targets. Both visible Inspector rails were
221 px wide and 8 px from the right edge. Pen's expanded DOM content height of
879 px is clipped to its visible 700 px rail. Pen starts collapsed at 760 px
with a 40 px high layer header. The header's panel button reveals the full
Inspector without changing selection. OpenPencil showed the full rail as soon
as the path was selected at either width.

| Control | Pen 1100 / 760 | OpenPencil 1100 / 760 |
| --- | --- | --- |
| Linear entry | Gradient thumbnail `16×16` at `(891,576)` / `(551,576)` within the `90×24` Linear field at `(887,572)` / `(547,572)`. Opens the fill editor. | Static black/white thumbnail `22×22` at `(887,492)` / `(547,492)`. Clicking it did nothing. The separate Linear dropdown is `77×30` at `(915,490)` / `(575,490)`. Its Solid, Linear, Radial, Image and Shader list is `77×150` and starts 4 px below the trigger. |
| Main gradient editor | `(603,467.5,264,233)` / `(263,467.5,264,233)`. The right edge is 4 px left of the Inspector. It centers on the fill row, and grows to 261 px high with a third stop. Top tabs are Color, Gradient, Image, Shader, with a neighboring blend button. The `238×24` Linear selector opens a list at `(612,522.5,236,120)` / `(272,522.5,236,120)` with Linear, Radial, Angular and Mesh. | No gradient popover. The inline Inspector is `(871,52,221,700)` / `(531,52,221,700)`. An editable `90°` angle row lies above Stops at `(887,526,189,30)` / `(547,526,189,30)`. |
| Rail and row geometry | The rail is `(616,573.5,238,24)` / `(276,573.5,238,24)`. The 20×24 endpoint handles project 10 px from each end and start 12 px above the rail. Rows are 28 px apart. Row 1 starts at y633.5 with a `56×24` position, a `93×24` hex field with swatch, a `56×24` opacity input, and a `24×24` minus. The Stops plus is `24×24`. The canvas also shows gradient handles while this editor is open. | No rail, stop-drag target, or gradient handles on this canvas. Rows are 34 px apart, hex `125×30` and position `56×30`, starting at y586. The color swatch is `16×16`, with no separate opacity input. The Stops plus has a `28×24` hit box. An × appears only once there are more than two stops. |
| Stop-color popup | The per-stop swatch opens a nested `RGBA` picker at `(575,335.5,226,298)` / `(235,335.5,226,298)`. | The per-stop swatch opens the generic **Gradient Stop** picker at `(624,416,240,336)` / `(284,416,240,336)`. It covers the paint witnesses and offers color controls plus painted RGB and hex boxes. Clicking its hex box did not focus a text input. |

## Editing and keyboard behavior

The following results reproduced at both widths. Paint witnesses are sampled
inside the Path at SVG positions `(32,106)`, `(52,106)` and `(80,106)`, away
from its outlines and on-canvas stop handles. The receipts include the actual
RGB triplets, trusted pointer/keydown events, and PNG hashes.
At all three points, Pen and OpenPencil differed by at most one 8-bit channel
value before and after each hex and position edit, and after both undos.

| Probe | Pen | OpenPencil |
| --- | --- | --- |
| Hex, Enter and Undo | First row `08BB68 → FFB020`. Typing alone did not repaint. Enter blurred the input (body focus), kept the popover, and repainted the Path. After closing the popover, Cmd+Z restored the original paint and hex. [Applied](evidence/pen-wide/color-applied.png) · [Undo](evidence/pen-wide/color-undo.png) | First row `#08BB68 → #FFB020`. Typing alone did not repaint. Enter blurred the input and updated both the stop swatch and the actual Path. Cmd+Z restored both. [Applied](evidence/openpencil-wide/color-applied.png) · [Undo](evidence/openpencil-wide/color-undo.png) |
| Position, Enter and Undo | First stop `0% → 25%` moved the rail handle and left a green plateau in the shape. Cmd+Z returned the stop and the paint. [Applied](evidence/pen-wide/offset-applied.png) · [Undo](evidence/pen-wide/offset-undo.png) | First stop `0% → 25%` via the inline percent field produced the same plateau. Cmd+Z restored the original interpolation. [Applied](evidence/openpencil-wide/offset-applied.png) · [Undo](evidence/openpencil-wide/offset-undo.png) |
| Rail and `+` insert | A rail click added `37% / #55869F`, interpolated from its neighbors, so the sampled paint barely changed. Dragging that handle to `60%` kept its hex and visibly changed the Path. One Cmd+Z after that sequence returned to two stops and original paint. Independently, `+` inserted `50% / #7173B2` between the two, and one Undo removed it. [Rail click](evidence/pen-wide/rail-added.png) · [drag](evidence/pen-wide/rail-dragged.png) · [Undo](evidence/pen-wide/rail-undo.png) · [plus](evidence/pen-wide/plus-added.png) | No rail. `+` appended `100% / #888888` after the existing `100% / #D92BFC`, with no change to the sampled interior. One Cmd+Z removed the third row. [Plus](evidence/openpencil-wide/plus-added.png) · [Undo](evidence/openpencil-wide/plus-undo.png) |
| Tab and draft Escape | Tab from hex went to that stop's opacity and Shift+Tab went back. With an uncommitted hex draft, Escape discarded it, closed the popover, retained selection, and left body focus. [Tab](evidence/pen-wide/color-tab.png) · [Escape](evidence/pen-wide/draft-escape.png) | Tab from hex moved to the `Title bar` accessibility banner, not the next stop field. Escape from the inline hex draft discarded it and kept the Path and inline controls. [Tab](evidence/openpencil-wide/color-tab.png) · [Escape](evidence/openpencil-wide/draft-escape.png) |
| Outside click and nested Escape | At `(110,210)`, the empty-canvas click kept both the popover and Path selection. Clicking the visible `Path` name field closed the popover and focused that field. Escape in the nested RGBA popup closed just that popup and restored focus to its swatch in the still-open gradient editor. [Canvas click](evidence/pen-wide/outside-canvas.png) · [name click](evidence/pen-wide/outside-name.png) · [nested picker](evidence/pen-wide/stop-color-picker.png) · [nested Escape](evidence/pen-wide/stop-color-escape.png) | With the stop-color picker open, the same empty-canvas click closed the picker and deselected the Path. Escape instead deselected the Path but left the picker painted until click-away. Escape from the *type* menu dismissed that menu and kept the Inspector. [Picker](evidence/openpencil-wide/stop-color-picker.png) · [canvas click](evidence/openpencil-wide/stop-color-outside.png) · [picker left after Escape](evidence/openpencil-wide/stop-color-escape.png) |

The rail drag was tested in sequence with insertion. The single Undo observed
there does not establish Pen's undo grouping for an isolated drag. No fill-type
conversion, stop removal, alpha editing, canvas-handle editing, or native-host
interaction was tested.

## Smallest supported implementation

1. Fix the primary Linear swatch and entry. The split black/white paint is in
   `paint_one_fill`. The resolved angle and stop colors are already supplied
   by the snapshot, and the render facade already paints rounded linear
   gradients. Use those stops for the thumbnail and a shared paint/hit box
   for the swatch to open a single anchored gradient editor. Keep Radial,
   image, shader and secondary fills out of the first change.
   [Fill paint](../../../crates/op-editor-ui/src/widgets/property_panel_fill.rs) ·
   [snapshot](../../../crates/op-editor-ui/src/widgets/property_panel_snapshot/fill_props.rs) ·
   [renderer](../../../crates/op-host-web/src/canvaskit/backend.rs)
2. Move the existing primary stop controls behind that entry and share one
   rect calculation for paint, input and hit testing. Reuse `GradientStopHex`
   and `GradientStopOffset` and the existing commit/history path. Add a rail
   with cursor-relative insertion and interpolated color, keeping the new
   stop's identity stable across offset drags. The tested two-stop `+` case
   calls for a midpoint, not today's `last + 0.1` clamped to 100% with a gray
   default. Preserve existing alpha and unrelated fills. Land per-stop
   opacity and on-canvas handles separately if in scope.
   [Inline paint](../../../crates/op-editor-ui/src/widgets/property_panel_fill_body.rs) ·
   [hit layout](../../../crates/op-editor-ui/src/widgets/property_panel_input_layout.rs) ·
   [draft commits](../../../crates/op-editor-ui/src/widgets/property_panel_commit.rs) ·
   [stop mutators](../../../crates/op-editor-core/src/fills/primary.rs)
3. Make this editor own keyboard focus and dismissal before canvas fallback.
   `apply_workspace_property_tab` currently defers to `has_ordered_tab_stops`,
   which does not cover the tested Path. Reuse ordered draft commits for the
   visible stop inputs. Handle nested color-picker Escape before dropping
   selection, return focus to its swatch, and match the observed distinction
   between clicking the Inspector's name and clicking empty canvas. The web
   generic color-picker currently consumes hex/RGB presses without editing.
   [Tab host](../../../crates/op-host-web/src/widget_host/property_input_dispatch.rs) ·
   [Escape host](../../../crates/op-host-web/src/widget_host/keyboard_escape.rs) ·
   [picker press](../../../crates/op-host-web/src/widget_host/color_picker_press.rs)

No importer, schema or renderer change is needed to account for the behavior
above. This is a read-only comparison and recommendation, not a parity patch.

## Replay

From this child worktree, with Node 22+ and Chrome available, point the replay at
the parent's verified R122 assets. The pinned wasm SHA-256 is
`7a917685f7e29d7e23393d175cd43b2e451db981851d9922c1475809415750d9`.

```sh
R124=docs/testing/r124-gradient-inspector
PARENT='../feat-对齐pen.dev'
OUT="$(mktemp -d /tmp/op-r124-replay.XXXXXX)"
node "$R124/replay.mjs" "$OUT" \
  "$PARENT/target/web-package-svg-preview" "$PARENT/target/release/op-host-web-server"
```

Optional arguments select `pen` or `openpencil`, then `wide` or `narrow`. The
script writes full screenshot series and receipts below `OUT`. The committed
subset preserves the original PNG bytes. Request-stage network rules in both
profiles admit only static UI GETs and deny application/provider endpoints
and sockets. Pen's blocked third-party font notice is allowed to settle before
capture. Neither the shared 4310–4315 previews, the parent checkout, nor a user
document/profile is used for interaction. No Cargo/app build or target directory
is needed.
