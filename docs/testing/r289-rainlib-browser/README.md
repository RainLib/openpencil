# R289 · RainLib Browser capture and Pen reference

The real comparison uses the public RainLib home page loaded in a new
nonpersistent system WebKit view at 480 × 848 CSS px. It does not use the
user's existing Browser session or modify a user document. Independent Skia
processes reopen the saved designs.

## What Pen's shipped code does

The read-only reference is Pen 1.2.27, with ASAR SHA-256
`bd2358de18503aeced02246c3e586f4162c692de0861938ee923748c4d14189f`.
REA retained a partial JavaScript inspection of the capture entry points.
The selected packed members used below independently match their ASAR
hashes. No shipped code was added to OpenPencil.

| Behavior | Shipped member and line range |
| --- | --- |
| Capture the live guest, report progress, persist resource files and submit structured DOM plus image and font references to the editor. | `out/browser-node-capture.js` 527–548. `out/browser-import/browser-view-capture.js` 38–76. |
| Run bounded pre-scroll and derive the full document extent, not just the visible body box. | `node_modules/@ha/browser-inject/src/page-pre-scroll.ts` 89–167 and `dom-crawl.ts` 2373–2391. |
| Measure actual text rectangles, distinguish blank Canvas backing stores, and collect individual painted regions for effects that cannot be reconstructed. | `node_modules/@ha/browser-inject/src/dom-crawl.ts` 334–369, 775–799 and 2139–2155. `node_modules/@ha/electron-browser-import/src/web-contents-capture.ts` 346–412 and 570–592. |
| Pass SVG source to the vector importer, including data URI images and resolution of external SVG use references. | `node_modules/@ha/browser-inject/src/inline-svg-images.ts` 7–23 and `svg-use-expansion.ts` 12–86. `node_modules/@ha/electron-browser-import/src/pen-capturer.ts` 200–267. |

The reference therefore combines structured layers with selected compositor
images, not a flat screenshot of the page. The [official desktop import
guide](https://docs.pen.dev/core-concepts/import-and-export#web-pages-desktop-app)
also explicitly separates editable import from Screenshot and says imported
layers do not retain the underlying page's JavaScript interactions.

## OpenPencil result on the real page

| Problem observed | Evidence after capture, save and independent reopen |
| --- | --- |
| Whole page stopped at the first screen. | Browser root is 848 px tall, but document scroll height is 4549 px. The saved 480 × 4549 artboard includes the footer and its editable text. Capturing the website before and after a manual scroll yielded the same nodes. |
| CJK lines overlapped. | The original second range included a zero-width caret on the previous line. Measuring the nonempty paint fragments places the lead lines at y419.5 and y445.5, both 20 px high. |
| Three visible copies of the SVG mark were image layers. | All three now land as an SVG frame with four independent paths. The same-origin asset is read from the configured Browser, validated and converted through the SVG importer. The fixture replay also verifies an externally linked SVG made of a rectangle and ellipse. |
| Live pastel waves were replaced by near-black pixels. | The raw WebGL buffer was exactly 394,944 opaque-black pixels. One 480 × 680 decorative group is now captured from the WebKit compositor. The logo, heading, text, buttons and remaining page stay independent. The ready-to-import background matches live-browser pixels at stable points and retains the color of the sampled moving waves. |
| Import could finish before any visible busy frame. | The Browser displays genuine capture, conversion, and placement phases in its page area. It blocks repeat actions until placement and keeps the active guest intact. A timing test confirms quick phases can paint before advancing. Delivered screenshot-operation loading remains separate. |

Verified via a live WebKit replay of the bundled extraction, a composited
backdrop crop, compiled Desktop conversion and an independent cold render.
The native Browser save path embedded four captured fonts. A separate
native editor backend opened the saved file and measured the editable hero
title against its embedded 900-weight face. Other weights could not all be
matched on that page and were reported as fallbacks. The generic headless
node PNG export does not mount document-owned fonts, so its title typography
is not the authority for this comparison.
The foreground toolbar animation timing has not been certified. The public
site's waves are a single time sample, not editable or animated shader code.
Unsupported CSS scroll containers and nonstandard border paint still report
approximation. Restricted or complex linked images retain their regular
image representation. Unbounded or offscreen compositor groups and arbitrary
dynamically paginated pages are not covered by this acceptance case.

## Replay on macOS

`verify_live.swift` opens only the supplied public URL in an independent
nonpersistent profile. It reads the production extraction scripts, writes the
composited crop and a two-part receipt, and restores temporary paint isolation.
Do not run it on private pages. Run the optional supplied-witness test to use
the native capture conversion, font staging, placement and save path.

```sh
witness_dir="$PWD/target/pen-alignment-workspace/r289-rainlib/replay"
mkdir -p "$witness_dir"
swift docs/testing/r289-rainlib-browser/verify_live.swift https://blog.rainlib.com/ "$witness_dir"
OP_BROWSER_CAPTURE_REPLAY_WIRE="$witness_dir/host.wire" \
OP_BROWSER_CAPTURE_REPLAY_OP="$witness_dir/rainlib.op" \
  bash scripts/cargo-local-verify.sh test --locked -p op-host-desktop \
  --bin openpencil-desktop replay_live_browser_witness_into_saved_design -- --nocapture
OP_BROWSER_CAPTURE_REPLAY_OP="$witness_dir/rainlib.op" \
OP_BROWSER_CAPTURE_REPLAY_TEXT=RainLib \
  bash scripts/cargo-local-verify.sh test --locked -p op-host-desktop \
  --bin openpencil-desktop replay_live_browser_witness_cold_font -- --nocapture
OPENPENCIL_DEV_PROFILE_DIR="$witness_dir/cold" target/debug/openpencil-desktop \
  --render-shots "$witness_dir/rainlib.op" "$witness_dir/skia" 1 --full-content
```
