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
| Canvas tools | Width about 36 pt. In this capture Move, Hand, Comment, the diamond action and Find appear on a short floating rail, with More below. | Drawing mode uses a taller rail and a separately positioned fold affordance. The exact Pen state/conditions for the short set still need direct comparison. |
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
