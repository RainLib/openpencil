# R274 · Variant canvas

## Observed in Pen Web

Both anonymous scratch documents were opened at 1298 × 1029, DPR 2 and 100% canvas zoom. A single 137 × 72 reusable Frame produced a 334 × 112 wrapper with 20 px padding and gap, a 5 px radius and a 1 px purple `#D480FF` stroke with 4/2 px dashes. The unselected wrapper retained the dashed stroke and title. The selected wrapper or member showed a solid purple outline, four white corner handles and a size chip with an Add button next to it.

The Add button commits on mouse down. From the wrapper it created the 137 × 72 default source at local (334, 20) with variant value `Frame 1-3`. After changing the second member's width to 119, pressing its own Add button created a 119 × 72 source at (316, 20) with value `Frame 1-2-2`. Both new layers still displayed the name `Frame 1` and became selected. Mouse release did not create anything else. [Reference measurements](evidence/reference.json)

## Implemented

One reusable Frame creates a padded, horizontally laid out wrapper that hugs its members and keeps the first source in place. The border is authored geometry, not a selection-only effect. Native Skia and CanvasKit paint it even without selection. A selected wrapper or member gets a distinct violet outline, four corner handles, a compact size chip, and an actionable Add control. The title remains selectable on the canvas without using Layers.

Add duplicates the selected source or the set's default into another reusable source with new node IDs. Previously placed instances and rule links keep their original targets. The new source is selected on press, without a drag or duplicate insertion on release. Undo and Redo preserve exact authored content and IDs. Existing native Pen sets retain their imported chrome. This slice does not add structural mutations to the native Pen writer, which can still patch existing rules only.

## Scope and verification

The matched geometry here is the single-source group and the two tested Add paths. The remaining canvas differences include the top-right contextual badge, the hover wash and the behavior when making a set from multiple existing layers. Desktop verification uses the actual native widget host and headless Skia, not a macOS window capture.

```sh
node docs/testing/r274-variant-canvas/pen-reference.mjs
bash scripts/cargo-local-verify.sh test --locked -p op-host-native --features gl-host --lib native_variant_dashes_and_add
PYTHONDONTWRITEBYTECODE=1 python3 docs/testing/r274-variant-canvas/web-replay.py \
  --daemon target/debug/op-host-web-server --bundle target/web-package-build \
  --out target/pen-alignment-workspace/r274-release
```

The Web replay reads pixel bands from real Chrome screenshots. All 284 sampled columns were violet when selected. When unselected, 190 of the same 284 columns were violet and the measured period was 6 CSS px. The replay checks the visible title, the 19 × 19 button, both Add paths, one Undo and Redo, HTTP Save 200, and a new browser/daemon at 820 × 760. The narrow replay fits the selected member before pressing Add, then uses Enter on the semantic button. The fixture is disposable and has no dependency on a personal file or account.

The first optimized editor was 6,293,979 bytes gzip and exceeded the unchanged 6 MiB cap. The final editor is **6,286,758 bytes gzip**, leaving **4,698 bytes**. The same version-matched resource module now provides three unchanged built-in SkSL strings, cached on first use in the renderer. Native and standalone builds continue to embed their original sources. Exact source bytes and real Chrome output at 0.1 and 0.9 seconds were checked for Candlesticks, Spark Burst and Iridescent Glass. This moves bytes between package assets, with no claim about total network transfer. Both Wasm modules have zero `env.*` imports.

The same optimized Web package passed variant rules and overrides, component cards and placement, cross-page thumbnails, and the standalone native Pen round trip. The targeted native variant and ten Skia Shader tests passed. A wider native-host run had 1,146 passing, 14 failing and 6 ignored tests. These wider failures have not been attributed, and the whole native editor is not counted as having passed. Rust reused `target/` and `target/web-package-build`. No new worktrees were created and the existing previews on 4329 and 4336 did not change.

[Pen selected group](evidence/pen-selected-group.png) · [OpenPencil selected group](evidence/openpencil-selected-group.png) · [OpenPencil dashed group](evidence/openpencil-dashed-group.png) · [OpenPencil narrow reopen](evidence/openpencil-cold-narrow.png)

[Interaction receipt](evidence/product.json) · [Shader samples](evidence/sampled-runtime-presets.png) · [Release and broader-suite receipt](evidence/release.json)
