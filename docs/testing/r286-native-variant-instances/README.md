# R286 · Place and edit native Pen variant instances

## Authored behavior

The standalone Pen 2.26 fixture has a two-axis variant set, a blue default
member, and an earlier green wildcard which takes precedence over a later
red exact rule. The Components card uses the default member. The editor
renders real linked instances and writes them back as `type: ref` with
`ref` pointing to the authored `variants` wrapper, not the resolved
member. An unset default axis is omitted from the wire form. Plain instance
text is stored under the existing member's own descendant ID. Changing an
instance's text or choices does not change its source or a sibling instance.
The rule model is described in the [Pen format](https://docs.pen.dev/for-developers/the-pen-format).

The writer inserts objects at the existing native list boundary and checks
the reopened canonical shadow before replacing any file. It does not
serialize the shadow or copy the visual children into the reference. A new
instance can share a root gap with an ordinary local component. A new
Inspector instance stays beside its nested set in both freeform and simple
flow containers. Deleting unrelated authored layers or rewriting unknown
override fields is still not an allowed save. Existing text updates splice
the exact `content` value, preserving unrelated keys and their raw number
and escape spelling. One Undo of an otherwise unchanged placement restores
the original file bytes on the next Save. Redo restores the same reference.

## Native check

The desktop test used the normal Components rail, a semantic card tap and
physical pointer-event routing for a drag and release. It verified no early
mutation while captured, the native editor's independent default and large
instances, and Save through the desktop file-action router. After opening
the saved `.pen` in a fresh editor state, it edited and saved the large
caption again. An independent native process then opened the saved file
and produced the following unscaled Skia pixels.

- [Editable native file](placed-variants.pen) and [native receipt](native.json).
- [Default](native-default.png) is 148 × 52 and blue.
- [Accent and Large](native-large.png) is 202 × 64 and green and still has
  `Confirm and pay` as its own editable instance caption.

```sh
out="$PWD/target/pen-alignment-workspace/r286"
mkdir -p "$out/profile"
bash scripts/cargo-local-verify.sh test --locked -p op-host-services --lib linked_pen -- --test-threads=1
OP_R286_OUTPUT="$out" bash scripts/cargo-local-verify.sh test --locked -p op-host-desktop --bin openpencil-desktop document_tabs -- --test-threads=1
bash scripts/cargo-local-verify.sh build --locked -p op-host-desktop -p op-host-web-server
OPENPENCIL_DEV_PROFILE_DIR="$out/profile" target/debug/openpencil-desktop --render-shots "$out/placed-variants.pen" "$out/native-render" 1 --full-content
```

The checks use a scratch OpenPencil profile and no native system picker.
They do not exercise an authenticated Pen desktop or CLI reopen.

## Web replay

The browser fixture uses the project's bundled CanvasKit, the fixed staged
editor module and a disposable managed Web daemon at an ephemeral loopback
port. The harness drives actual mouse and keyboard input and verifies both
HTTP Save responses. It opens the output in a separate Chrome and a new
daemon, with a copied native file at the second path.

```sh
OPENPENCIL_WASM_PKG_DIR="$PWD/target/web-package-build" bash tools/check-wasm-bundle.sh
PYTHONDONTWRITEBYTECODE=1 python3 docs/testing/r286-native-variant-instances/web-replay.py \
  --daemon target/debug/op-host-web-server --bundle target/web-package-build \
  --out target/pen-alignment-workspace/r286/web
```

## Integration result

The same production CanvasKit candidate passed the wide and narrow replay.
At 1298 × 1029, a tile tap preserved the source selection and a drag created
one further instance, with one Undo and Redo. Sampling the same four-by-four
interior pixels gave blue before choosing Large and green afterward. The
real Inspector changed the caption, and the first Save returned 200. Removing
only the two inserted tokens and their own commas yielded the opening file
exactly. A separate daemon and Chrome at 820 × 760 reopened the file and saved
a second change, also 200. That second write changed just one `content`
literal. The [product receipt](product.json) records the exact loaded Wasm
and the pixel coordinates.

- [Native set card](web-components.png), [edited instance](web-edited.png),
  and [narrow cold open](web-reopened.png).
- [The Web-written `.pen`](web-reopened.pen) and the [release receipt](release.json).

The same candidate passed the R271 canonical component placement and R273
existing native-selector scenarios. Native checks passed 27 linked-file,
42 desktop tab, 309 loader library, 22 loader linked-file, and 32 locale
tests. The production package passed the original size limit at 6,284,689
gzip bytes with 6,767 bytes remaining and zero `env.*` imports in both
modules. It used the fixed Cargo and staging directories, without changing
ports 4329 or 4336. The new live Share text is now synchronized across all
15 catalogs, including the Rust and exporter key counts.

New native variant groups and member sources, library-backed variant sets,
compound layout with mixed absolute children, and arbitrary non-text
override writeback still need separate work and acceptance evidence.
