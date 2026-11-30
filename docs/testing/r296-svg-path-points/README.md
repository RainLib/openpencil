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
bash scripts/cargo-local-verify.sh test --locked -p op-host-native --features widget-host widget_host::pen_press_tests
bash scripts/cargo-local-verify.sh test --locked -p op-host-native --features widget-host widget_host::canvas_select_drag_tests
bash scripts/cargo-local-verify.sh test --locked -p op-host-web --features canvaskit widget_host::pen_press_tests
```

On Native and Web, open a disposable copy of the RainLib capture and select the nested logo Path from Layers. Zoom until adjacent controls are distinguishable. Capture before and after entering mode, then drag an anchor, select another anchor and drag an existing control, leave via Done, and verify Ctrl/Cmd+Z and redo. Save a copy, reopen it, and confirm the geometry is unchanged from the post-edit canvas. Also check that a nested group without the selected Path drills one level, and that a File SVG with an even-odd cutout and styled stroke keeps its paint when entering edit mode.
