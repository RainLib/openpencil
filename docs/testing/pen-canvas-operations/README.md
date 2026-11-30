# Pen canvas operations

Scope is the professional authoring canvas on Desktop and Web, starting at OpenPencil `c39d488cc`. This is a transform and selection change. It does not modify the titlebar, left sidebar, chat composer, Browser-layer activation, or capture.

## Reference and verification boundary

Pen **1.2.27** was installed on macOS when checked on 2026-11-30. The bundled renderer member was read without launching, attaching to, or changing a user window or file. `app.asar` SHA-256 is `bd2358de18503aeced02246c3e586f4162c692de0861938ee923748c4d14189f`. The renderer member SHA-256 `78a6db99580bad6c2eade66b92ec2911e68854747ad347c521a866a843bcb0c6` matches its package header. The inspection script prints these hashes and byte locations for the control dispatcher, resize/rotate math, the Scale property transform, and the marquee state. This is **installed package evidence**, not an installed-app UI replay. A disposable loopback-only renderer boot with synthetic host IPC reached the canvas but not a usable signed-out authoring UI. It is not used as gesture evidence.

```sh
python3 docs/testing/pen-canvas-operations/inspect-installed.py /Applications/Pen.app
```

The installed selection controller uses the same corner and edge regions in Move and Scale. It paints 8 CSS px corner grips, has 15 CSS px resize regions along corners and edges, and offers outer-corner rotation regions. In Scale it compares the magnitudes of the two local axis ratios and retains their signs. Option/Alt makes the center the pivot. Shift snaps rotation to 15° increments. The transfer also scales size-dependent ink and layout properties. These are observations from the pinned renderer, independent of how the Rust editor implements them.

The current official editing guide describes numeric scale and anchor selection, proportional width/height and corner drag, and scaling text, strokes, corners, spacing, and effects. The shortcut and interface pages describe tool activation, direct selection and marquee, Arrange, pixel-grid settings, and camera gestures. [Drawing and editing](https://docs.pen.dev/core-concepts/drawing-and-editing#scale) · [Keyboard shortcuts](https://docs.pen.dev/core-concepts/keyboard-shortcuts) · [Interface](https://docs.pen.dev/core-concepts/pencil-interface)

Earlier repository replays cover visible anonymous Pen interactions and prior integrated OpenPencil builds. Their results are useful witnesses, but do not verify the new commit. [R82 rectangle and frame](../r82-scale-tool/README.md) · [R89 rotated and multiple selection](../r89-scale-complex/README.md) · [R109 Move union](../r109-move-selection/README.md)

## Operation matrix

**Verified (prior)** means an existing interaction receipt, scoped to the build and fixture in its link. **Improved** means the implementation and a focused check are present here, but fixed-target integration has not executed them. **Remaining** means matching behavior or evidence is still missing. No row implies end-to-end product parity on this commit.

| Operation | Check | OpenPencil status and limits |
| --- | --- | --- |
| Select / clear | Click a standalone shape, then blank canvas. Repeat on overlapping layers and check the topmost visible selection and absence of Undo. | **Verified (prior)** for the R82 scratch rectangle and clear/reselect. **Remaining** for overlapping, hidden, and locked-body click conventions across both hosts. |
| Drill-down / keyboard hierarchy | Use Cmd/Ctrl-click on a nested child. Compare ordinary click, double-click, Enter on a container, and Shift+Enter from its child. | **Improved** for a modified click versus drag on the same nested layer. Ordinary one-level double-click and text-edit fast path are unchanged. **Remaining** for exact keyboard hierarchy and component drill order. |
| Multiselect / marquee | Shift-click a selected and an unselected peer. Drag a box starting on a child with Cmd/Ctrl held. Check partial vs fully enclosed groups, locked descendants, and no document translation. | **Improved** for direct marquee and modified tap in a flat-axis frame or group. It resolves on release. **Remaining** for Pen’s live marquee selection, transformed or clipped nested bounds, live modifier updates, and ordinary Shift-marquee toggle semantics. |
| Move | Drag a shape body and the blank interior of a two-shape union. Check dimensions and ink stay fixed. Try Shift, Alt duplicate, and Escape with the button held. | **Verified (prior)** in the R82 Scale-body and R109 Move-union fixtures. Dragging and reparenting paths are otherwise unchanged. **Remaining** for modifier and container drop policy across all layer kinds. |
| Resize (Move) | Grab a quarter-edge away from the midpoint, then a corner. Check for four visible corner grips and no separate side grip. On a 120×80 frame, right-edge travel +24 changes width to 144 without stretching its child. | **Improved** with shared hit regions and hover/paint agreement for the measured cases. Existing Move resizing still uses its own geometry-only mutator. **Remaining** for Shift/Option resize of a single node, flip-on-crossing in Move, and resize in transformed parent planes. |
| Scale (K) | Scale a 120×80 shape from its right edge or bottom-right grip. Option-drag by (+30,+10) and check a 180×120 box with the center pinned. Drag past the opposing pivot and check the flip flags, not negative ink. | **Improved** for ratio, signed reflection, centered Option/Alt and overlay alignment. Multi-selection previews use the same transient geometry as the edit. Release persists one edit, Escape discards the Scale draft. |
| Scale ink / descendants | Scale a fixed-size flex frame with literal padding/gap, an ellipse with a shadow, a polygon, and a boxed Path. Compare both geometry and ink, then Undo. Scale a free group with an inset child and verify the pinned visual box. | **Improved** for these shapes, simple groups, literal spacing, and blur/shadow dimensions. Fixed paths keep their authored vector geometry and scale their box. **Remaining** for resolved variable values, selected Fill/Hug and layout-driven sizing, rich text, masks, lines, and unsupported subtree or component overrides. |
| Rotate | Hover beyond a resize region, keep the cursor outside the body, drag around a single shape, and repeat with Shift. On the Web also check a click in the rotation zone leaves Undo empty. | **Improved** for single-selection Move and supported Scale, with shared capture/maths and 15° Shift snapping. **Remaining** for multi-selection rotation, nested parent transforms, exact rotated chip/cursor appearance, and held-Escape parity. |
| Snapping | Enable pixel grid and object guides, drag a supported root near a witness edge, then switch snapping off and repeat. Check grid snapping in local axes and no stale guide after release or Escape. | **Improved** in Scale. Object candidates reuse the existing eligible free-root set and guides. **Remaining** for raw Ctrl snap bypass, full rotated/multi/flex smart guides, and measurement at physical fractional input. |
| Alignment | Compare the six edge/center actions and Option/Alt+W/A/S/D/H/V on free siblings, then repeat on flex children. | **Remaining** for shortcut and flex applicability replay. The existing normal align commands and tool surfaces were not changed. [Arrange shortcuts](https://docs.pen.dev/core-concepts/keyboard-shortcuts#arrange) |
| Locked / hidden / group / frame / component | Try a locked selected layer and a locked child, scale a free group, compare ordinary frame reflow with Scale, and compare reusable and instance behavior. | **Improved** for suppressing a locked or hidden single transform, preserving all-or-nothing Scale on protected descendants, and the group/fixed-frame cases above. **Remaining** for complete component and variant override semantics, locks inherited in all Move paths, and general flow sizing. |
| Zoom / pan | Try Space-drag, middle mouse, Cmd/Ctrl wheel, Shift wheel, 100%, Fit, and Zoom to Selection. Repeat with a trackpad and browser pinch. | **Verified (prior)** for the measured wheel packets and pose in R81/R102. **Remaining** for a current cross-host physical gesture/shortcut replay. This change does not modify the camera curves. [R81](../r81-canvas-wheel-pose/README.md) · [R102](../r102-canvas-wheel/README.md) |
| Modifier / pointer ownership | Compare bare K/V, held Shift, Option/Alt, platform direct-select, click without travel, Escape, Space and focus or pointer loss. | **Improved** for Option Scale, Shift rotation, platform direct marquee, and clearing a detached Scale draft on capture cancellation. **Remaining** for exhaustive cross-host modifier changes while held and raw Ctrl snapping. |

## Integration checks

Run in the integration checkout using its existing fixed Cargo target. No Cargo compile, runtime candidate replay, or publishing was done in the child worktree.

The child checks the installed renderer fingerprint, Rust formatting, diff whitespace, file lengths and the duplication ratchet against the dispatch base. The repository's older stored duplication baseline already reports four unrelated failures at the base. The base-to-candidate comparison found no growth.

```sh
bash scripts/cargo-local-verify.sh test --locked -p op-editor-core selection_scale
bash scripts/cargo-local-verify.sh test --locked -p op-editor-ui scale_
bash scripts/cargo-local-verify.sh test --locked -p op-editor-ui canvas_viewport
bash scripts/cargo-local-verify.sh test --locked -p op-host-web resize_drag_tests
bash scripts/cargo-local-verify.sh test --locked -p op-host-native --features gl-host input_drag_tests
```

Use disposable fixtures and an independent profile for a UI pass. At 100% zoom, check identical corner and off-midpoint affordances in K and V, the numeric readout during the drag, Option around center, Scale past the pivot, Shift rotation, nested marquee from a child, Undo, and saving then reopening the same scratch fixture. Repeat while zoomed and on a two-shape union so any stale scale outline can be seen independently of the authored document.
