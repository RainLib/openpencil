# R218 · Integrated Shader catalogue

OpenPencil's **Goodies → Shaders** and **Shader Gallery…** on an active
Shader row now open the same catalogue. It presents the 75 families and
375 cards recorded from Pen, paints the original stills and visible AV1
clips in CanvasKit, and exposes the four editing actions. Layout, hit
testing and the accessibility tree share the same Rust rectangles.
[Pen layout](../r208-goodies-gallery/README.md) ·
[Pen action matrix](../r210-pen-gallery-actions/README.md) ·
[Pen motion behavior](../r216-goodies-motion/README.md).

## What ran in the actual optimized Web editor

| Replay | 1298 × 900 and 820 × 760 CSS at DPR 2 |
| --- | --- |
| Layout and keyboard | Dialog, scroll viewport, first two hero cards, the four hover controls and the late Tube card matched the measured Pen boxes within 0.04 CSS px. The trusted CSS wheel steps, end clamp, same layout from an active Shader row, Tab reveal and Escape focus return were replayed. A deliberately withheld scoped Effect request did not alter the document. |
| Editing | A trusted pointer inserted a clipped, 512 × 288 ASCII Echo example with all seven editable children in the reference paint order. With nothing selected, clicking the tile body produced the same example and Fill/Effect produced distinct simple frames. With a selection, body and Use Example appended a fill, Apply appended an effect or replaced only the active row. Each edit was undoable. |
| Property clipboard | A real Copy Fill click supplied one `text/html` item to the isolated browser's clipboard adapter. Pasting that payload in the same document appended a fill as one undoable edit. The test does not write to the user's OS clipboard. |
| Persistence | File menu Save acknowledged HTTP 200. A separate cold session restored the saved program without a request to Pen. The real ASCII Echo GLSL SHA-256 was `5a2e1f9de8ffc58e5aff11dd2266ddc9810077f0ac85b6fc8e7bef15534177a8`. |
| Motion | No media players before opening. The first visible AV1 clip returned HTTP 206 and changed real CanvasKit pixels without hover. Controls stayed above the movie. Wheel scroll-out, reduced motion and both close routes released decoders. Returning to the viewport or restoring the motion preference resumed playback. Opening and playing the catalogue did not change the document. |

[Wide hover in motion](wide-hover-foreground.png) ·
[Compact playback](compact-motion-b.png) ·
[Editable example](wide-editable-example.png) ·
[Compact owned Shader row](compact-applied-owned-row.png) ·
[Compact Components drop](compact-component-drop.png) ·
[Machine-readable receipts](release-receipt.jsonl).

The product size check uses the original **6,291,456-byte gzip ceiling**
and all original import checks. The integrated build ran at **6,229,076
gzip bytes**, with **62,380 bytes** of room and zero `env.*` imports.
The exact Wasm and each participating replay's digest are in the receipt.
Cargo used the existing `target` directory and staged to the existing
`target/web-package-build`; no worker created a new Cargo output tree.
The 30 targeted Rust tests (core, widgets, image runtime, desktop host)
passed, as did both browser transport suites. The same optimized package
passed the two-width Chat/Comments workspace replay, component and library
drag, saved linked-instance cold reopen and R206's Shader texture replay.

The [loopback preview](http://127.0.0.1:4336/?locale=zh-CN) served this exact
digest. A read-only browser smoke exercised Goodies → Shaders, the live
hero clip, Components and Libraries there. The pre-existing Tube sample
retained its original SHA-256. The prior package remains in `pkg.old`.

## Reproduce

```sh
node --test docs/testing/r214-catalog-ui/poster-transport.test.mjs
node --test docs/testing/r213-catalog-actions/transport.test.mjs
bash scripts/cargo-local-verify.sh test --locked -p op-editor-core --lib pen_shader_catalog
bash scripts/cargo-local-verify.sh test --locked -p op-editor-ui --lib goodies
bash scripts/cargo-local-verify.sh test --locked -p op-editor-ui --lib image_runtime
bash scripts/cargo-local-verify.sh test --locked -p op-host-desktop --bin openpencil-desktop r213_desktop
bash tools/check-wasm-bundle.sh
node docs/testing/r214-catalog-ui/replay.mjs "$OUT/layout" "$PKG" "$WEB_SERVER"
node docs/testing/r218-catalog-release/actions.mjs "$OUT/actions" "$PKG" "$WEB_SERVER"
node docs/testing/r218-catalog-release/motion.mjs "$OUT/motion" "$PKG" "$WEB_SERVER"
node tools/replay-left-assets.mjs "$OUT/components" "$PKG"
```

Keep build and staging paths fixed. The browser runs use fresh Chrome
profiles and copied synthetic documents. Only reviewed official resource
paths can leave loopback. The geometry replay holds reduced motion
through resizes and verifies decoded posters separately from the motion
replay. The action replay checks real source retrieval, saved model state
and offline reopen. It does not treat the existence of a card as proof
that its shader compiles.

Desktop retains still posters. Its targeted checks use the real loader
and Skia, not a physical macOS window. System file picking, actual OS
clipboard interoperability, cross-document paste, graphics/media
capabilities requiring companion assets, and support for every gallery
program remain separately scoped. This is catalogue parity for tested
paths, not full parity of the editor or of all shaders.
