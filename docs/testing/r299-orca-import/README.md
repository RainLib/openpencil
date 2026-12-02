# R299 · Orca landing page capture

The desktop example at `https://orca.dev/` exposed two independent defects.
The hidden WKWebView held a running 200 ms opacity transition at time zero.
The whole demo then failed the visible-box check, including its editable
descendants. Also, the view measured transformed rectangles but submitted
unscaled CSS text metrics. The miniature `mac-mini` label reported a box
about 12.5 px high while still requesting 24 px text.

Whole-page capture can now recognize the endpoint of a running, finite CSS
opacity transition from zero to one. It changes only the recorded snapshot.
Explicitly hidden layers, paused animations and picked subtrees keep their
previous behavior. Nested positive uniform CSS scaling is applied to the
captured text size, line height, and tracking for plain and rich text runs.
Rotation, shear, and nonuniform scale do not use this shortcut.

Inline SVG retains browser-resolved CSS Color 4 paint as ordinary sRGB
attributes. The linked SVG importer resolves bounded flat paint classes and
safe inline paint declarations. It tests the measured image box against
the SVG's fractional intrinsic ratio before falling back to WebKit's rounded
`naturalWidth` and `naturalHeight`. External sources, unsupported CSS, and
resource reads blocked by the existing capture policy are not expanded.

The public site was replayed at 1280 × 900 and 480 × 848 CSS px. Both saved
documents contain editable text from the main product demo and reach the
footer. The desktop capture had 65 editable SVGs before and 209 after.
Transient site animations in the native preview and Chromium do not
necessarily present the same frame. Inter and JetBrains Mono were served as
variable webfonts and still used fallbacks in the reopened native capture.
The mobile sweep marked some resources incomplete even though the footer
was present. These checks are not a claim of pixel identity with Pen.

## Replay

Use an isolated output directory and the repository's fixed Cargo target.
The Swift witness runs the production JavaScript in a nonpersistent WebKit
guest. For the synthetic fixture, serve this directory on loopback and set
`fixture_url` to that origin.

```sh
out="$PWD/target/pen-alignment-workspace/r299-orca-import"
mkdir -p "$out/final-desktop" "$out/final-mobile" "$out/fixture"
swiftc docs/testing/r289-rainlib-browser/verify_live.swift -o "$out/webkit-capture"
OP_BROWSER_WITNESS_WIDTH=1280 OP_BROWSER_WITNESS_HEIGHT=900 \
  "$out/webkit-capture" https://orca.dev/ "$out/final-desktop" --single
"$out/webkit-capture" https://orca.dev/ "$out/final-mobile" --single
"$out/webkit-capture" "$fixture_url/fixture.html" "$out/fixture" --single --tree
bash scripts/cargo-local-verify.sh test --locked -p op-host-desktop --bin openpencil-desktop browser_presentation
for lane in desktop mobile; do
  dir="$out/final-$lane"
  OP_BROWSER_CAPTURE_REPLAY_WIRE="$dir/host.wire" OP_BROWSER_CAPTURE_REPLAY_OP="$dir/orca-imported.op" \
    bash scripts/cargo-local-verify.sh test --locked -p op-host-desktop --bin openpencil-desktop \
    replay_live_browser_witness_into_saved_design
done
```

Capture the same lanes with the R297 sources and store them as
`baseline-desktop` and `baseline-mobile` before running
`python3 docs/testing/r299-orca-import/verify.py "$out"`. For an independent
raster review, render the saved documents with Desktop's `--render-shots`
at 1× for desktop and 0.9× for mobile. The mobile page alone is taller than
the 16,384 px export-side limit at 1×.
