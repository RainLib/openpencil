# Desktop opens and inserts external Pen components without flattening the consumer

Native Open recognizes the declared local imports in a consumer `.pen`.
Each tab binds its own library files. It builds a resolved scene for paint
and hit-testing while keeping the original references, source aliases and
bytes separately for authoring and Save. The canvas projection is never
serialized back as the consumer. Reopening the file explicitly sees the
latest inherited library values. An already-mounted tab keeps its sources
stable.

The local fixture has two libraries with a master named `card`. The native
scene displays their different colors and text sizes in the same document.
The instance name and position can be edited, and ordinary local text can
be edited. Save writes those authored fields back to the original `.pen`.
The test compares the resulting bytes, including fractional positions,
unknown fields, the consumer's label override and both source libraries.
Opening a second copy in a separate tab keeps its own source, and Undo can
restore the exact bytes, including an omitted name field.

The first integration rejected valid saves because a mutable tree lookup
silently added `children: []` to unrelated nodes. The lookup now descends
only into a child list that exists. The full-document write gate still
rejects changes outside the supported fields rather than losing them.

Libraries now shows the declared source files separately from copied UI
kits, including unavailable sources. Components groups the available
reusable origins by library. Search covers the source and component name.
Click or keyboard activation places the instance at the viewport centre.
Dragging uses the drop point on the canvas. Both paths produce a native
`ref` to the original alias and source ID, not a copied subtree. Pen
describes the same source/instance distinction in its
[design library guide](https://docs.pen.dev/design-systems/design-libraries).

The desktop replay activates the real Components and Libraries controls
and uses the native pointer route for the drag. It places `v:card` and
`alt:card` without copying either source, then verifies their different
colors in the live native layout scene. Save writes both as refs. Undo,
Save, Redo, Save and a cold open preserve the exact original native
precision and escapes, two source digests and the existing instance
overrides. Other cases cover source refresh, tab and Home switching,
missing libraries and file conflicts.

Sixteen format tests, four native file-service tests and thirteen desktop
tab tests passed for the existing-library flow. A fresh macOS window
then showed both library rows and their separately named cards. Native
accessibility actions inserted both, opened the real File menu and
saved `consumer.pen`. Before Save, none of the three files changed.
After Save only the consumer changed, with two refs. On a cold launch
both cards appeared in Layers and the saved bytes were unchanged.
The background capture was only 133 × 154, so this verifies native
interactions, not full-size pixel parity or system pointer dragging.
[macOS interaction receipt](linked-pen-native-interaction.json) ·
[previous startup receipt](linked-pen-native-receipt.json).

The sources are local and consumer-relative. This works with files that
already declare links. Creating a new link with Libraries +, relinking
or locating a missing source, file watching, Save As, Web authoring and
faithful Preview/export/share of the linked scene remain separate.

To try it with a spare copy, copy the entire
`crates/op-pen-loader/fixtures/linked-pen/` directory and open its
`consumer.pen` through File → Open in the desktop app. Keep both `.lib.pen`
files in their original relative locations. In the desktop left rail,
open Libraries to see the declarations and Components to find and insert
their source components. The editable Web gallery still demonstrates
same-document sources and linked instances only.

```sh
bash scripts/cargo-local-verify.sh test --locked -p op-pen-loader --no-default-features --test linked_pen
bash scripts/cargo-local-verify.sh test --locked -p op-host-services --lib doc_io::linked_pen::tests
bash scripts/cargo-local-verify.sh test --locked -p op-host-desktop \
  --bin openpencil-desktop document_tabs -- --test-threads=1
```
