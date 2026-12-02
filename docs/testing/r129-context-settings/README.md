# R129 · Context settings and actual canvas snapping

Fresh signed-out Pen profiles measured the live editor at 1298 × 1029
and 820 × 760 CSS px, DPR 2. Only public GETs for editor assets were
admitted. Selection, drag, resize, menu, and Undo operations used trusted
Chrome events on new guest drafts.
[Pencil interface settings](https://docs.pen.dev/core-concepts/pencil-interface#settings)

## Menu behavior

- The Layers and empty-canvas context menus expose the same three checked
  preferences, all enabled by default. From top to bottom they control
  the pixel overlay, pixel snapping, and object snapping. The fourth row
  opens General settings and follows a separator.
- Each checkbox leaves **both menus open** and focuses the changed row.
  Reopening from the other context reads the same preference values.
- On a real Rectangle, End focuses Settings, Right opens the first
  checkbox, Down moves to the second, and Escape returns to Settings.
  A second Escape returns to the layer. Pointer hover also uses this
  two-step dismissal.
- The settled child is 160.406 × 129 CSS px. Its first three 28 px rows
  are contiguous and the fourth starts after a 9 px gap. The child
  attaches 4 px from its parent. The empty canvas flips the child left
  at 820 px while opening it to the right at 1298 px.

[Layers submenu](wide-settings.png) · [Compact canvas, flipped child](narrow-settings.png)

## Actual geometry change

Both widths had a **100% camera**. The Rectangles were placed horizontally
apart to measure one Y alignment at a time. The pixel snap switch was
off while measuring object snapping.

| Test | Setting off | Setting on |
| --- | --- | --- |
| Aim the second Rectangle at Y 2 px away from the first | It lands 2 px away | It aligns to the same Y |
| Repeated offsets around the snapping boundary | No adjustment in the checked off case | ±4.75 px snapped, ±5 px did not, at both widths |
| Move at 1298 from fractional (148.11, 27.68) by (+13, +7) | (161.11, 34.68) | (161, 35), size untouched |
| Resize bottom-right from 30.25 × 47.25 by (+11, +8) | 41.25 × 55.25 | 41 × 55, fractional origin untouched, at both widths |

One Undo followed each move or resize and restored the actual Inspector
fields. The boundary here is between 4.75 and 5 CSS px. The measurements
do not establish its value at other zooms or guide precedence when both
switches are enabled. Nested, rotated and multiple selections and
transient modifier overrides are not established by this fixture.

## OpenPencil gap

[R125's local measurement](../r125-shell-focus/README.md) found an existing
Layer actions child, not Pen's Settings child. OpenPencil has the real
Show pixel grid preference and compositor
[verified in R101](../r101-adaptive-pixel-grid/README.md). At the start of
R129 the source applied native smart-guide offsets after each incremental
drag (6 document pixels), while Web applied raw deltas.

The product test needs pointer and keyboard activation, actual snapped
movement and resize, preserved guide/selection behavior, preference
reload, and no document undo entry for menu or preference operations.
These are reference captures, not an implementation or a claim that
the two host gestures already agree.

```sh
OPENPENCIL_R129_GESTURES=1 OPENPENCIL_R129_RESIZE=1 \
  node docs/testing/r129-context-settings/pen.mjs target/pen-alignment-r129/pen-precision
```

[Machine receipt](evidence.json). The driver saves raw stage images to the
specified output directory.
