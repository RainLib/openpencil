# R156 · The Comments workspace dock

The user's current dark desktop reference places Comments in a separate
right-side card. At the reference's approximately 1280 × 1130 app points
it spans (992, 56) to (1272, 1122), replacing the Properties panel. The
header places three actions on the right. Open / Resolved sit on the next
row and the no-comments illustration starts about 112 points below the
top of the card. This work used geometry and palette observations only.
No user's artwork, screenshot or file names are included here.

OpenPencil already supported pinning, writing and resolving local comments
through a canvas popover. The previous combined release had no Comments
dock in either actual browser viewport. The shared dock now follows the
real Comment tool and `C`. It does not overwrite the Inspector preference
or change the selection or camera on entry/exit. Open shows pending threads
on the current page. Resolved includes addressed and archived threads. The
list reads the live document, not a duplicate store. The eye hides the
actual painted/hit-testable markers. The Refresh action resets the local
list scroll; it does not claim a cloud refresh. More can close the dock.
The list and its empty space own pointer and scroll input before the canvas.

Click a row to open its existing popover. Offscreen live anchors move into
the unobscured band without changing zoom. Replies, resolution, reopening
and storage use the existing comment command, validation and undo paths.
The first Escape closes the open menu or comment, the next leaves comment
mode. Cross-page review, missing-target rows, shared snapshot services,
attachments, applying feedback with AI and native OS pointer comparison
are separate. The baseline test and candidate concern the editor, not the
read-only share page.

## Final release replay

Real Chrome at 1280 × 1130 and 760 × 780 CSS px, DPR 2, used the same
optimized CanvasKit package. The wide dock bounds were 992 / 56 / 280 /
1066. Narrow bounds were 478.4 / 56 / 273.6 / 716. The row switch checked
both empty states. Trusted pointer and text input posted a comment and
resolved it from the actual popover. Showing and hiding markers changed
the sampled point from RGB (59, 130, 246) to (24, 24, 27). The same design
shape, selection and zoom survived. Both actual Save operations returned
HTTP 200, and both cold processes reopened the addressed thread in Resolved.
The original fixture did not change. The staged WASM measured 6,262,149
gzip bytes with zero `env.*` imports.

[Baseline](baseline.json) · [Release receipt](web-release.json)
· [Wide empty dock](wide-empty.png) · [Narrow resolved thread](narrow-resolved.png)
· [Pen's Comments interaction](https://docs.pen.dev/core-concepts/sharing#review-comments-as-the-owner).

```sh
out=$(mktemp -d)
node docs/testing/r156-comments-workspace/replay.mjs "$out/old" "$OLD_PACKAGE" "$WEB_SERVER" baseline
node docs/testing/r156-comments-workspace/replay.mjs "$out/new" "$PACKAGE" "$WEB_SERVER" candidate
bash scripts/cargo-local-verify.sh test --locked -p op-host-native --features gl-host --lib comments_tests
```

Three native Skia host tests also passed, including actual panel presses
and wheel routing, AccessKit tab activation, and restoration of the
original Inspector and selection. They do not drive macOS system input.
