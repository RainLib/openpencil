# R214 · Measured Shader catalogue UI

Ordinary Goodies → **Shaders** and the owned Shader row's **Shader Gallery…**
now share one Rust presentation over the staged 75-family registry. A
single `CatalogLayout` controls the painted headings, five media per family,
clip, wheel extent, focus reveal, semantic bounds and four hover actions.
The old category strip and bundled-preset gallery paint path are gone.
The Shader source dropdown and its local presets are independent.

The supplied anchors are the [R208 Chrome receipts](../r208-goodies-gallery/geometry.jsonl)
and the [R211 layout tests](../r211-goodies-catalog-layout/README.md). At
1298 × 900 the first two families share a row and the hero gets 2 × 2
actions. At 820 × 760 the variants move beside the hero and its actions
use 1 × 4. Wheel deltas translate by their fractional CSS-pixel distance,
up to 32362 / 25596 respectively. A viewport change clamps the stored
offset before paint, so restoring the old viewport cannot restore an
out-of-bounds scroll. R216 owns the exact breakpoint and caption data
changes and was present in the integrated release.

## Core handoff at the worker revision

- `SceneTemplateHit::ShaderCatalog(ShaderCatalogControl)` is the single
  UI hit. The control carries a zero-based catalogue tile ordinal
  (`family_index * 5 + tile_index`) and an optional `ShaderCatalogAction`
  for the four menu buttons. Body hits have no explicit button.
- `ShaderCatalogControl::resolve(has_selection)` maps a body press to
  Example without a selection and AddFill with one, including the
  targeted route. A body hit never means Effect. Keyboard and AccessKit
  use the same typed control. `goodies_catalog::{enabled,activate}` is
  the shared integration point for the R213 core dispatcher.
- Only **Apply Shader Effect** on a live, still-owned Shader row and a
  recipe without companion bitmaps is enabled here. It uses the
  pre-existing validated source broker. Ordinary Goodies also preserves
  a live Shader scope if opened over that card. Close and Escape leave
  the existing row and document intact. Pending scoped replies lose
  authority when the gallery closes.
- **Use Shader Example**, **Add Shader Fill**, **Copy Fill** and the
  tile's body authoring are disabled before R213. Ordinary Effect with
  no live row and bitmap-dependent scoped Effect are also disabled.
  Disabled commands are muted, expose no Click action and do not receive
  Tab focus. The tile remains focusable so a keyboard user can reveal
  its available menu. There is no example/file fetch, clipboard write or
  reference artwork in any editable sample in this change.

The index is a lazy same-origin staged file. The Web host claims up to
four current, intersecting poster URLs at a time with no offscreen
request queue. Desktop enqueues only from intersecting paint using the
existing remote-image cache. A poster must have the exact known origin,
validated content-name pathname, successful non-redirected WebP
response, at most 512 KiB streamed bytes and at most 4096 px on either
axis. Browser requests omit credentials and the referrer. Failed or
offline images leave the measured black media rectangle. No poster
bytes are added to Wasm. Video and motion playback were not implemented
here. The scrollbar is a visual extent indicator and the replay uses
the wheel, not a scrollbar drag.

## Verification

```sh
node --test docs/testing/r214-catalog-ui/poster-transport.test.mjs
bash scripts/cargo-local-verify.sh test --locked -p op-editor-ui --lib goodies
bash scripts/cargo-local-verify.sh test --locked -p op-editor-ui --lib image_runtime
bash tools/check-wasm-bundle.sh
node docs/testing/r214-catalog-ui/replay.mjs "$OUT" "$OPENPENCIL_WASM_PKG_DIR" \
  "$CARGO_TARGET_DIR/debug/op-host-web-server"
```

Run the Rust commands and release gate only on the coordinator's fixed
target directory. Use a newly staged package and a disposable output
directory. The replay opens two independent dark DPR 2 Chrome profiles
and a daemon on an ephemeral loopback port with a synthetic rectangle.
It measures first and second families at stable frames, pointer-revealed
buttons, intermediate wheel offsets, a late Tube family, the end of the
list and the wide → compact → wide clamp. It checks the seeded route
against the same top geometry, Tab focus and return to the owned row.
It proves a pointer hit on the enabled Effect by recording its **blocked**
source request with the document unchanged. Only the small R208
reviewed still set can leave the loopback origin. A pixel sample checks
the first poster is decoded. The remaining poster attempts are blocked
and recorded, and videos are not admitted. The replay writes its receipt
and screenshots to the requested output.

The scoped ASCII Echo and Tube replays in R199 and R205 use the measured
body and menu selectors now. Historical R91/R123/R128/R144 replays are
evidence for their original product-preset picker, not acceptance of the
new catalogue or of the deferred R213 actions.

The Node transport suite passed all three cases. A separate disposable
Chrome 158 smoke fetched exactly one reviewed still through that JS helper,
matched its recorded SHA-256 and decoded it to 512 × 288.
[Transport-only receipt](poster-smoke.json).
The worker did not run Rust checks or replay a staged editor containing
this commit. The full browser receipt and release size are integration
gates. The standalone widget-boundary script still reports the two
unchanged Web references in `web_shader_effect_source.rs` and
`mount_canvas_motion.rs`. The duplication check could not run without
`vendor/jian/crates` in this worker checkout.

R213 and R218 supersede the worker-only action and motion limits above.
The [integrated release receipt](../r218-catalog-release/README.md) covers
the actual staged editor, real assets, authoring, and a separate still
geometry replay with reduced motion fixed throughout each resize.
