# R287 · Append members to a native Pen variant set

The example is one standalone Pen 2.26 file, with no external library
imports. On the canvas, **Add variant** copies either the selected
member or the group's default. The new source has a new layer ID and new
descendant IDs, keeps its source's name and appearance, and is selected
on mouse down. Releasing the mouse does not insert a second source. The
same 19 × 19 CSS px control also works with Enter. This follows the
group and member interactions in the [R274 Pen measurements](../r274-variant-canvas/README.md).

The new source is a genuine editable child of `type: variants`. The
rule goes after the existing rules, and the original order, IDs, instance
targets, and overrides remain unchanged. When the selected green member
matches Any Tone, extending Size produces `Large-2` without an earlier
wildcard intercepting that value. The writer copies exact untouched raw
value tokens from the selected template. It checks the full editable
document after reloading the proposed bytes before replacing the file.
This preserves the native first-match semantics documented in the
[Pen file format](https://docs.pen.dev/for-developers/the-pen-format).

## Verification

- [Web after adding from the group](web-appended.png) and
  [narrow Web after cold reopen](web-reopened.png). Actual Chrome at
  1298 × 1029 and 820 × 760, DPR 2. Wide pointer down, selection, one
  Undo and Redo, and narrow keyboard Add were driven on the running
  CanvasKit editor. A fresh managed daemon and browser reopened a copy
  of the first saved native file. Both real Save requests returned 200.
  The [Web-written file](web-reopened.pen) and [product receipt](product.json)
  preserve the original sources and references, with two additional
  editable sources and their own rules.
- [Desktop-written file](appended-variants.pen), [independent Skia render](native-group.png),
  and [native receipt](native.json). The desktop widget host handled a
  physical canvas press, ordinary Save, and a separate cold open. An
  independent `openpencil-desktop` render confirmed the appended green
  layer to the right of the original three source layers. The old Accent
  and Large instance is still green and retains its own caption override.
- The file-service tests include exact Undo and Redo, editing copied source
  text, creating a genuine instance of the new member with an independent
  override, adding again after a cold open, and freeform append without
  moving previous members. The desktop tests also keep the Add control
  disabled for mounted external-library consumers. The
  [release receipt](release.json) records the gate, regression and suite results.

## Reproduce

```sh
out="$PWD/target/pen-alignment-workspace/r287"
mkdir -p "$out/profile"
bash scripts/cargo-local-verify.sh test --locked -p op-host-services --lib linked_pen -- --test-threads=1
OP_R287_OUTPUT="$out" bash scripts/cargo-local-verify.sh test --locked -p op-host-desktop --bin openpencil-desktop document_tabs -- --test-threads=1
bash scripts/cargo-local-verify.sh build --locked -p op-host-desktop -p op-host-web-server
OPENPENCIL_DEV_PROFILE_DIR="$out/profile" target/debug/openpencil-desktop --render-shots "$out/appended-variants.pen" "$out/native-render" 1 --full-content
OPENPENCIL_WASM_PKG_DIR="$PWD/target/web-package-build" bash tools/check-wasm-bundle.sh
PYTHONDONTWRITEBYTECODE=1 python3 docs/testing/r287-native-variant-members/web-replay.py \
  --daemon target/debug/op-host-web-server --bundle target/web-package-build \
  --out "$out/web"
```

The scratch profiles, test documents and loopback daemon are independent
of user documents and shared previews. This does not verify reopening in
the authenticated Pen desktop. Creating the *first* native variant group
from an ordinary Pen file, writing variant edits for library-backed
documents, and reordering or writing mixed absolute layouts are separate
work. This slice does not imply complete layout or interaction parity.
