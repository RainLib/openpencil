# R296 SVG point editing

In Select, select a raw SVG Path in Layers. A plain click on the artwork keeps it selected, and double-click or Enter opens point editing. The selection box is replaced by anchor dots on every contour. Click an anchor to show its existing curve controls. Drag an anchor or control to edit geometry. Escape or Done keeps the same layer selected and returns to the ordinary selection box.

The checked-in `rainlib_logo_path.d` fixture is the unmodified `d` of `n88` from the provided public-site RainLib capture. It has 5 independently closed contours, 67 cubic segments, 6 lines, and 73 individually addressable anchors after joining coincident closing endpoints. The first test enters without changing the original `d`, paint, bounds, document revision, or history. Drag tests check the other contours, undo/redo, and `.op` round-trip.

An edit writes portable SVG `d` rather than the legacy one-contour `anchors` field. Relative and shorthand line and curve commands become explicit absolute segments on the first actual edit. The SVG fill rule, contours, arc radii and flags stay authored. Arc endpoints are editable but there are no radius or rotation handles. This mode moves existing SVG anchors and controls. Insertion, deletion, and point-type changes are not offered for preserved SVG paths. Layout-driven bounds and pivots continue to follow the editor's existing auto-layout rules.

The geometry, control overlay, and hit-testing are shared. Native's legacy in-progress Pen tool and collaboration edit policy remain separate. Web uses the same new control editor via the CanvasKit widget host and retains its pre-existing Pen-authoring difference.

## Integration verification

Run in the fixed-target integration worktree after combining the R296 changes:

```sh
bash scripts/cargo-local-verify.sh test --locked -p op-editor-core svg_path_point_edit
bash scripts/cargo-local-verify.sh test --locked -p op-editor-core svg_import_tests
bash scripts/cargo-local-verify.sh test --locked -p op-editor-ui svg_path_point_edit
bash scripts/cargo-local-verify.sh test --locked -p op-host-native --features gl-host widget_host::pen_press_tests
bash scripts/cargo-local-verify.sh test --locked -p op-host-native --features gl-host widget_host::canvas_select_drag_tests
bash scripts/cargo-local-verify.sh test --locked -p op-host-web --features canvaskit widget_host::pen_press_tests
OPENPENCIL_PERSIST_WEB_CREDENTIALS_SERVER=0 \
  node docs/testing/r296-svg-path-points/replay.mjs "$WEB_PACKAGE" "$NEW_EDITOR_OUTPUT"
```

The browser replay follows the nested Path from Layers, locates the ink and
anchor markers from screenshots, sends trusted clicks, drags an existing
point, and verifies Undo and Redo against the authored `d`. It uses the
real Save action, checks the on-disk document, then opens it in a fresh
daemon and Chrome profile. It does not reconfigure an open user document.
The production-bundle run distinguished 66 separated on-screen anchor
markers (nearby markers can touch), dragged one with no contour loss,
confirmed exact Undo and Redo, and re-entered the point editor after a
cold open. The shared overlay test counts all 73 rendered anchors.
