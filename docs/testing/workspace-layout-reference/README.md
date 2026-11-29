# Workspace layout — current desktop reference

The attached desktop screenshot shows an existing editor with Chat and
Comments open, not the signed-out blank Web surface used for the first
rebuild. Its raster is 2560 × 2260. The logical approximations below use
the previously recorded 1280 × 1130 desktop viewport and a 2× ratio.
The image and its personal file names are not stored in this workspace.

| Surface | What the reference shows | Existing baseline gap |
| --- | --- | --- |
| Header | Separate identity/control, document tabs, and app actions. About 8 pt exterior margins and 8 pt gaps, on top of the art. | The current flat workspace strip lacks the same segmented treatment and full file-tab workflow on every host. |
| Left workspace | Approximately x 8–386, from y 56 to 1023, with an independent input card around y 1031–1122. Header includes Chat, Layers, Slides, Components and Libraries. | The baseline has the separate composer and a comparable column width, but not a first-class Components or Libraries destination in that header. |
| Canvas tools | Width about 36 pt. In this capture Move, Hand, Comment, Variables and Find appear on a short floating rail, with More below. | Pen 1.2.27 filters drawing tools when the scene graph is read-only. The editable OpenPencil sample keeps the full drawing rail. A matching review surface needs a real read-only state. [Reference evidence](pen-toolbar-mode.md). |
| Right workspace | Comments x 992–1272, y 56–1122, replacing the Inspector, with an Open / Resolved row and marker controls. The panel swatch is #27272a. | Prior release had only the comment popover. R156 verifies the replacement panel at this width and at 760 CSS px. |
| Document | The central area is an authored design system example at a displayed 40% zoom, not editor chrome. | A workspace screenshot alone cannot prove component reuse. The comparison document below uses editable local sources and linked refs. |

The component test is source → insert a linked instance → edit the origin
→ verify propagation and instance override → save and reopen. A pile of
unlinked UI cells, a catalogue screenshot or a static row alone does not
pass this gate. Document Components and library browsing are separate.
The reference workflow is documented in
[Pen's Components guide](https://docs.pen.dev/design-systems/components)
and [design libraries guide](https://docs.pen.dev/design-systems/design-libraries).

```sh
node docs/testing/workspace-layout-reference/fixture.mjs /tmp/workspace-components.op
```

The generator outputs an original editable example. It contains five real
reusable sources, linked instances and independent label overrides. It
does not use the Pen screenshot, ask for the original library, or imply
complete library-format, cross-document or prototype parity.

[R156 implemented and verified right workspace](../r156-comments-workspace/README.md).

The R156 sample is open at [local 4326](http://127.0.0.1:4326/). It serves
the same verified package, with five scoped origins and eight linked
uses. The actual Chrome evidence counted visible component ink and
exercised the Comments controls without changing the sample. This
particular preview predates the new top bar and Components/Libraries
tabs. [Screenshot](comments-preview.png) · [Receipt](comments-preview.json).

## Integrated layout and reusable assets

[Preview on 4327](http://127.0.0.1:4327/) runs the chained R154–R157
changes. It uses a separate editable gallery file. The four-diamond tab
opens Components. The adjacent books tab opens Libraries. The toolbar's
Comment tool opens the right dock. This is not the user's original art.

The exact served CanvasKit build was SHA-256
`3412a6952e5ca79601ea883231e68bbc43c76d3ffabbe2621e7360612e5d7980`,
6,286,741 gzip bytes and zero `env.*` imports. Chrome at 1280 × 1130
and 820 × 760 (2×) exercised the new sidebar toggle, Home, Goodies,
Components and Libraries over the real gallery. A separate bound copy
verified New did not overwrite the old document. Wide Comments was
280 × 1066 at (992, 56). The six Chat pitches on the wide view were 38 px
apart. A real click on the last card filled the composer without sending.
R156's full comment and cold-open replay also passed on this exact build.

At 1298 × 1029 and 820 × 760, the assets replay exercised linked insert
by keyboard and pointer, one Undo, a physical kit import, Preview
isolation, Save HTTP 200 and cold reopen. The sample displays both
`Save` and `Next` overrides linked to the same authored button.
[Workspace receipt](workspace-receipt.json) ·
[Layout screenshot](wide-chat-comments.png) ·
[Components screenshot](wide-components.png) ·
[Reopened refs](left-assets-receipt.json) ·
[Components behavior](../editor-left-assets-r155.md).

Open differences include simultaneous document tabs, linked `.lib.pen`
libraries, drag placement and a grouped variant-axis picker. The Web
host intentionally has no simulated window controls. The newest Web
layout does not establish native window and OS-gesture parity.

## R158 polished view

[Local preview on 4328](http://127.0.0.1:4328/) resolves a visibility
problem in the earlier captures. On a dark canvas the end capsules
previously shared the background color with no visible boundary. The
three edges and the independent zoom control now keep their outlines.
The left dock starts at y 56, Chat uses its translated label, and Home
has a label when the file strip has room.

The exact served build is
`d5ee02c4e15e6763bce358884b36268b716f65d9a01f34cf0be517a097b09e68`,
6,287,770 gzip bytes with zero `env.*` imports. The wide replay sampled
all four outline edges and the transparent header gap. Home, Goodies,
the sidebar toggle and New were exercised again. Components and
Comments passed their saved-document and cold-open replays again on
this same build. 2,261 shared widget unit tests, 14 targeted Native
host tests and the desktop New persistence test passed. Rust reused
the coordinator's existing target. Earlier preview binaries and
documents were not replaced.

[Polished screenshot](polished-workspace.png) ·
[Polished Components screenshot](polished-components.png) ·
[Layout receipt](polished-layout-receipt.json) ·
[Linked-instance receipt](polished-assets-receipt.json).

A real read-only studio is distinct from the editable sample.
[Pen toolbar evidence](pen-toolbar-mode.md) explains why its controls
were fewer. [The library-file reference](linked-library-reference.md)
records where the real external-link workflow still differs.

## R159 drag and save

[Local preview on 4329](http://127.0.0.1:4329/) runs an independent editable
gallery. The four-diamond Components tab lists the original button, input,
card, toggle and dialog. A drag displays an actual CanvasKit insertion
marker, then commits a linked instance at that point. The adjacent
Libraries tab still opens the built-in and imported kit browser.

The exact served package `dcebf4f0014d0cd867198021b71202874a391bbb86f10782aa9c93f3d46d80a5`
passed the unchanged 6 MiB release gate at 6,289,503 gzip bytes with no
`env.*` imports. On the same package the wide and compact workspace,
comment persistence, linked placement and cold reopen all passed. R161
desktop-only tabs are not part of this Web preview.

[Placement screenshot](component-drop-target.png) ·
[Workspace layout receipt](drag-layout-receipt.json) ·
[Saved instance receipt](drag-assets-receipt.json) ·
[Drag and asset behavior](../editor-left-assets-r155.md#r159-drag-release).

## R161 native document sessions

[Desktop tabs](desktop-document-tabs.md) are mounted from real window
sessions. Opening or creating another file parks the previous editing
state. Two equally named files on separate paths were switched and saved
through the actual desktop action router. The Web gallery remains as a
single editing session.

## R164–R165 authenticated snapshot review

[The read-only review contract](snapshot-review.md) records the real
snapshot route, normalized pins, replies, owner resolution, and safe
inspection data. Two isolated browser profiles then verified the
floating short rail, anchored zoom and threaded Comments on that route
at both wide and compact sizes. It is separate from the editable Web
preview and does not turn the editable Comment tool into a viewer role.
[Review screenshot](snapshot-review-wide.png) ·
[Thread screenshot](snapshot-review-narrow-thread.png).

## R166 live viewer rail

The editor derives the short rail from the authenticated collaboration
session and its existing document-write gate. An editable document stays
on the full rail when its Comments dock opens. An authenticated viewer
instead gets a 36 × 164 group with Move, Hand, Comment, Variables and Find,
plus More 8 px below. Paint, pointer targets and accessibility use the
same slot geometry. Shape shortcuts cannot re-arm an editing tool under
that role.

The shared paint and accessibility tests checked both workspace sizes.
The native host test panned by (30, 40), then opened a real existing
document comment by its canvas pin. Comment mode wins over the previously
selected Hand tool, but Space still temporarily pans. The source
document was unchanged. The live collaboration protocol does not grant
new comment-writing authority here. Authorized snapshot comments use the
separate R164–R165 review route.

The native test enters the authenticated Viewer projection directly. It
does not claim a multi-device or remote sign-in replay.

## R162 pinned Chat and compact workspace

[The Chat header and compact layout](chat-header.md) separate the actual
title/session switch, the new Expand/Restore target and the right
Comments dock. The native replay used the real macOS accessibility
actions. Local component sources still appear in their own workspace tab.

## R167 local Pen library links

[Desktop external components](linked-pen-desktop.md) uses a paint-only
projection of two libraries and a separate authored consumer. The linked
`.pen` Open, supported edits, Save and Reopen are an additional workflow,
separate from both the Web gallery and the preview's same-document refs.
