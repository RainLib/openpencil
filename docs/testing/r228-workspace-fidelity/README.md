# R228 · Workspace fidelity at 40%

**Highest unresolved visual difference.** The Pen reference shows Chat and
its composer in the same workspace as the short read-only rail. R223 opens
Chat and Comments on the editable canvas, which still has drawing tools.
Its authenticated reviewer has the correct short rail but replaces Chat
with Snapshot details and an access card. These are two verified OpenPencil
states, not one match for the Pen capture. Hiding tools in the editor when
Comments opens would not create read-only access.

## Measured at 1280 × 1130, DPR 2

The original 2560 × 2260 desktop raster was still available and was read
without copying it. The Pen card bounds below are approximations from the
[desktop reference](../workspace-layout-reference/README.md) and its
measured pixels. OpenPencil entries use CSS pixel boxes, with raster
outlines for the editor header and interior samples for the two left cards.
The [numeric receipt](receipt.json) retains these different measurement bases.

| Region | Pen desktop at 40% | R223 editable with Comments | Authenticated snapshot reviewer |
| --- | --- | --- | --- |
| Header | Three capsules, nominal widths 199 / 827 / 222 | 133 / 840 / 275, 8 px gaps, one bound file | 140.92 / 1031.08 / 76, read-only file chrome |
| Left body | Chat at (8, 56), about 378 × 967 | Chat interior (8, 56.5), 378 × 966.5 | Snapshot details at (8, 56), 378 × 966, no editing or AI tabs |
| Left footer | Composer at (8, 1031), about 378 × 91 | Composer interior (9, 1032), 376 × 89 | Access card at (8, 1030), 378 × 92, no composer |
| Toolbar | Five tools at about (394, 461), 36 × 164, More 8 px below | Full editing rail at (394, 363), 36 × 404, Rectangle, Pen, Text and Frame still present | Move, Hand, Comment, Variables and Find at (394, 461), 36 × 164, More at (394, 633) |
| Right pane | Comments at about (992, 56), 280 × 1066, `#27272a` | Same box and sampled swatch. Open and Resolved switch the empty state | Same box, `#242426`, pinned feedback allowed |

The reviewer’s 40% applies to a published 788 × 1440 raster. Its pictured
315.2 × 576 CSS extent is smaller than the editor’s 512 × 936 artboard at
40% of document units, so the screenshots compare chrome and roles, not
artwork scale parity. Pen's multiple files, account state, origin edit,
drag and override workflow, permission transition and reviewer actions
were not replayed. The [Pen toolbar evidence](../workspace-layout-reference/pen-toolbar-mode.md)
explains the short rail. [The R235 follow-up](../r235-pen-bundled-mode.md)
matches the artwork to the bundled HeroUI kit and distinguishes that mode
from published review. This is not a Pen import, native-window or live
collaboration comparison.

## Editable witness

[Open Release desk](release-desk.op) in an editor. It is an original
two-page `.op` with 86 authored nodes, seven reusable origins and 18
same-document refs before placement. The five-row release table has
Ready, In review, Blocked and Draft states. The filled/invalid fields,
select, checkboxes and switches, two cards and two dialogs are editable
frames, shapes and text, including linked row and control overrides.
The visuals are design states, not running release-management features.
No source artwork or screenshot is embedded in the fixture.

The replay dragged the Release action from Components at 40%. The marker
changed 1,984 device pixels around the actual pointer at CSS (832, 987).
With the board selected, the visible new `n1` stayed a root ref to
`rd-button` at document (840.5, 2190), without cloned children.
The separate purple **Queue draft** ref got its own width of 266 through the
Inspector. Editing the source from 184 to 234 grew the new blue instance's
measured fill from 72 to 93 CSS px. The purple override stayed distinct at
106 CSS px. File menu Save returned 200. A new daemon and browser profile
reopened the same saved file, recovered both relationships and painted
the 93 and 106 px fills again.

There is also an insertion caveat in the historical R223 build. With no selection,
the same drop appended the new ref **behind the board**. The link existed,
but its fill was hidden. One Undo removed it. Selecting the board before
the second drop made it visible. No corresponding Pen drop was observed.

The separate Owner profile published that saved page (201). The Viewer
could not download the source (403) or arm a drawing tool. A real pinned
comment returned 201 while both the published PNG and owner document
remained unchanged.

## R233 front-drop candidate

With no active selection, component insertion now places the root ref at
the front of the page. With a selection, it still inserts above the selected
root. Generic shape placement is unchanged. A regression using Release desk
fails against the old implementation and passes for both anchor cases.

At the same 1280 × 1130 viewport, DPR 2 and 40% zoom, a trusted drag at
(832, 987) paints the ref above the board without selecting the board first.
One Undo removes it and one Redo restores its pixels. The inherited fill
grows from 72 to 93 CSS px, while the independent override remains 106 px.
File → Save returns 200, then a fresh daemon and profile paint 93 and 106
CSS px again. Independent Viewer feedback remains authorized and does not
modify the published raster or the source. [Candidate receipt](front-drop.json).

The same Wasm and daemon also passed [R220 linked libraries](../r220-linked-web/README.md#front-order-regression)
and [R221 prototype links](../r221-prototype-link/README.md#same-candidate-regression).
The candidate had zero `env.*` imports but missed the 6 MiB gzip limit by
83,982 bytes. It did not replace the stable preview. This is a placement
and persistence fix, not the bundled Pen layout described above.

## Disposable replay

```sh
node docs/testing/r228-workspace-fidelity/replay.mjs
```

Defaults are the coordinator's exact R223 package and existing parent
`op-host-web-server`. Optional positional arguments replace the package,
binary and reference raster paths. A missing raster falls back to the
checked-in measured reference. Chrome 158 at DPR 2 used isolated profiles,
dynamic loopback listeners and a copy of the checked-in fixture. The
replay verifies served Wasm, JS and CanvasKit bytes and checks the parent
artifacts again at exit. No Cargo, package changes, external browser
delivery, stable preview participation or user document writes.

For the front-drop assertion, set `OPENPENCIL_R228_FRONT_DROP=1` and
`OPENPENCIL_R228_EXPECT_WASM` to the exact candidate SHA-256, and pass its
package path and daemon as positional arguments. Set `OPENPENCIL_R228_OUTPUT`
for a separate output directory. The candidate captures
`editable-no-selection-placed.png` instead of the historical hidden drop.

All generated evidence stays in `target/r228-workspace-fidelity`,
including `editable-chat-comments.png`, `editable-drop-behind-board.png`,
`editable-drop-marker.png`, `editable-cold.png`, `reviewer-40.png`,
`reviewer-feedback.png`, the saved test file and the numeric receipt.
