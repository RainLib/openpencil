# R270 · Editable component properties and `Any`

## Reference

In a fresh signed-out Pen document, creating variants from one frame gave two visible source boards and selected the new member. The variant set Inspector presented a property tree, not a text-serialized matrix. Clicking the plus beside Variant properties added a property with one `value`. The plus beside a property added `value-2`. Both operations kept the two existing source boards. On a member, the new property's list showed `Any`, `value`, and `value-2`, with `Any` selected. Assigning the second value left the sibling at `Any`. The reference replay uses 1298 × 1029, dark appearance and DPR 2. [Pen documentation](https://docs.pen.dev/design-systems/components#variants)

The signed-out run did not establish how Pen breaks ties between overlapping matching rules. It did not import, edit or save any user's file.

## Product change

- A variant set now has visible individual property and value fields and add/remove controls. Adding properties or values never clones or recreates a source. Existing frames match `Any` on a newly added property.
- A source member sets its rule in a dropdown that includes `Any`. A linked instance chooses actual values, not the wildcard. The menu overlays the Inspector, supports directional keys, Home, End, Enter and Escape, and doesn't interrupt the layout of the other properties.
- OpenPencil resolves exact or more specific matches before broader rules. Equal specificity follows member order in the set descriptor. A selected concrete value is saved even when the visible source is supplied by an `Any` rule. Linked Ref nodes and existing descendant overrides stay editable. When a source edit changes a winning match, choosing the new Ref target and preserving overrides is one undoable operation with the rule edit.

The canonical `.op` representation continues to use ordinary groups and references. Existing exact-only variant sets still load. This does not implement Pen's executable `.pen` `type: variants` import/export. Source-card insertion for a set, initial selection after duplicating a member, full Inspector position and styling, and platform-level desktop keyboard and pointer input are separate parity checks.

## Reproduce

```sh
node docs/testing/r270-component-variants/pen-reference.mjs \
  target/pen-alignment-workspace/r270-reference
PYTHONDONTWRITEBYTECODE=1 python3 docs/testing/r270-component-variants/replay.py \
  --daemon target/debug/op-host-web-server --bundle target/web-package-build \
  --out target/pen-alignment-workspace/r270-release
```

The first replay creates only a disposable reference document. The product replay uses a scratch copy of the existing component fixture, an actual CanvasKit view and an isolated local daemon.

## Verified on the optimized candidate

| Operation | Observed result |
| --- | --- |
| Create, add and rename | Create Variants lands two linked sources. Adding Size and three actual values keeps both origin IDs. The original rules default to `Any` for Size. |
| Member menu | End then Escape leaves the document unchanged. Concrete selection and `Any` are committed by the keyboard on the real Inspector. |
| Linked instance | `Compact` uses the specific source, while `Loose` uses the wildcard source. Both preserve the `Continue` text override. |
| Save and reopen | File Save returns 200. Fresh browser and daemon retain `Loose`; the real selector switches back to `Compact` with ArrowUp and Enter. |

[Pen property tree](evidence/pen-properties.png) · [Pen Any menu](evidence/pen-any.png) · [OpenPencil property tree](evidence/openpencil-properties.png) · [OpenPencil Any menu](evidence/openpencil-any.png) · [820 × 760 cold reopen](evidence/openpencil-cold-narrow.png)

[Reference control measurements](evidence/reference.json) · [Live product receipt](evidence/product.json) · [Editable specimen](evidence/example.op) · [Release checks](evidence/release.json)

The Web replay used 1298 × 1029 and 820 × 760, both DPR 2. Six focused core tests and both host Inspector tests passed. The same optimized Web package also passed bundled library, comments and the R269 Agent generation replay. The editor Wasm is 6,289,869 bytes gzip against the unchanged 6 MiB limit. The stable preview bundles were not replaced.
