# R264 · Stroke paints sharing one path

On the measured Pen path, Stroke + inserts an opaque-black paint with
body opacity 20% above the original stroke paint. The added row does
not get its own geometry. In [the reference](reference.json), the same
2,368 device pixels turn from purple to the darker composite and then
to the independently edited green-over-purple composite. The two Undo
operations restore the previous crops. The two paint rows are 24 CSS
pixels high with a 28-pixel pitch.

OpenPencil writes these colours into the existing PenStroke.fill array,
with index zero on top. The renderer composites supported literal Normal
paints back-to-front and shades the existing geometry once. This avoids
applying coverage and antialiasing once per layer. Weight, Position,
Join, Cap and dash data are not cloned. Indexed hex/picker, opacity, eye
and removal targets mutate only their own row.

The covered authoring scope is one eligible Path and the legacy literal
hex Normal fills. Non-Normal, variable and non-solid strokes retain their
previous policy. Different shape kinds, arbitrary CSS colour syntax,
stroke-paint reorder and independent paint blending are not established
by this lane. File SVG emits the resolved composite colour on one stroke
mask. The authored array remains separately editable after a native
document save and reopen.

The native Skia regression compares each of the five actual Pen crop
masks and cold-read data. The browser replay additionally measures the
actual row geometry, rewrites one hex and one opacity, hides and removes
only the selected paint, steps both ways through history, saves and opens
the same file in a new process.

The [release receipt](release-receipt.json) records the same optimized Web
package at 1100 × 760 and 1440 × 960. All seven masks match in each view,
including the independently hidden paint and the cold-opened file. The
comparison uses a three-level tolerance per RGB channel.

    bash scripts/cargo-local-verify.sh test --locked \
      -p op-editor-core -p op-editor-ui -p op-pen-loader --lib path_stroke
    bash scripts/cargo-local-verify.sh test --locked -p op-render-export \
      --test pen_stroke_parity plus_changes_only_the_shared_stroke_mask_color_and_reopens_editably
    node docs/testing/r264-stroke-paints/replay.mjs \
      target/web-package-build target/debug/op-host-web-server \
      target/pen-alignment-workspace/r264-stack-web 1100x760
