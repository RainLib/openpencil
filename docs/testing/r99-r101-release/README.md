# R99–R101 local Web release

This release keeps the existing 4310 daemon and original preview project. The source includes the professional camera, floating model picker and adaptive pixel grid. It still uses native Skia and Web CanvasKit. No renderer replacement, installer, publishing or remote push was made.

| Slice | Verified behavior | Evidence |
| --- | --- | --- |
| R99 floating chooser | Two viewport widths with empty and saved model catalogs. Search, Space/Enter, keyboard and pointer choice, unchanged draft on return, no provider calls or sends. Chinese and French labels rendered through the normal saved locale. | [Model receipts](../r99-composer-model/README.md) |
| R100 camera | 2%–25,600%, exact fit and adjacent stops, measured anchors to within 0.5 CSS px, real geometry at 2% and artwork at 256×. Replayed on the combined build. | [Pen and baseline measurements](../r100-zoom/README.md) |
| R101 adaptive overlay | 68 Pen swatches at 800% and 1600% at each of two display DPRs. 67 match exactly per pair, and only `#EB0000` differs, by at most one channel code. Real low-zoom fade, settings, pan and fractional coverage. | [Grid receipts and native checks](../r101-adaptive-pixel-grid/README.md) |

The R94 dock, R95 alignment and R96 setting/overlay regressions passed against the combined bytes. The R15 test ran three actual A → B → A Play trials with the same Wasm and observed CanvasKit bridge. Each animation rAF contained at most one submission, and closing Play left no idle submissions. The fixed-target release tests covered five locale-integrity checks, 10 viewport checks, two shared model checks, 15 native model regressions, 31 native Play regressions, two adaptive native Skia raster checks, and the professional grid raster integration. All 16 CanvasKit bridge tests passed.

Tested source `5f42471b0`, Jian `18bf67767e4ea8282ab1f774bb7931d376003743`. Use [Jian reconstruction instructions](../r101-adaptive-pixel-grid/README.md) in another checkout that does not have the local submodule object. The fixed `target` used `target/web-package-next` for staging and `target/web-package` for the live package.

All 319 files in the formal rebuild match the replayed bytes and the live directory. The Wasm has SHA-256 `7ac2a104be4262b2c618aca41dd8ecb369571a2d1eadf083e7ed562b9ac76fea`, 6,245,151 gzip bytes and zero `env.*` imports. The [rebuild manifest](package.sha256) is the digest list. A cold browser fetched the installed Wasm, both bridge JS assets matched the served digests, and the original preview project hash was unchanged. See the [promotion receipt](preview.json).

Wheel gain and scroll-mode matching, context attachments and draft-chip behavior, the separate Image/SVG provider sections and authenticated workflows are not claimed as complete. No native GUI or high-DPR motion-performance benchmark was run for the new blend.
