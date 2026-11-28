# R84 · One Layout section for an active Frame

The integrated release passed both CanvasKit replays, the archived R75 bounds and Native property-panel tests. [Release measurements and captures](../r82-r84-release/README.md)

The biggest confirmed gap was in an active Vertical frame. Pen put alignment,
gap and padding between the direction selector and Dimensions. OpenPencil
already painted a direction selector in Layout, then appended a standalone
Flex Layout heading, a second direction selector and the advanced controls
after Dimensions. That pushed Appearance and Fill **126 CSS px** down at
both widths. The freeform frame and rectangle already had matching section
starts through Code. No panel-head adjustment was needed.

## Evidence

Both browsers used fresh profiles, dark chrome and DPR 2 at 1298 × 1029 and
820 × 900. Pen started as a new public anonymous document, went offline before
the first draw, and used real Frame, Rectangle, Move and Vertical inputs. A
single Undo restored the freeform state in Pen. The product used a managed
loopback daemon, an isolated copy of [the fixture](fixture.op), and real
Layers selection. Sources and captures contain no account or file identifiers
from an existing document. Images are 232 CSS px right-edge browser crops
without coordinate or color transforms. The baseline release files were read
in place. See [measurement details](measurements.json) for bounds and hashes.

| Selection | 1298 × 1029 | 820 × 900 |
| --- | --- | --- |
| Active Vertical frame | [Pen](pen/pen-1298-frame-vertical.png) · [baseline](baseline/product-1298-frame-vertical.png) | [Pen](pen/pen-820-frame-vertical.png) · [baseline](baseline/product-820-frame-vertical.png) |
| Freeform frame | [Pen](pen/pen-1298-frame.png) · [baseline](baseline/product-1298-frame.png) | [Pen](pen/pen-820-frame.png) · [baseline](baseline/product-820-frame.png) |
| Nested rectangle | [Pen](pen/pen-1298-rectangle.png) · [baseline](baseline/product-1298-rectangle.png) | [Pen](pen/pen-820-rectangle.png) · [baseline](baseline/product-820-rectangle.png) |

The table uses absolute CSS y at initial scroll. Pen values come from DOM
bounds. Baseline values come from the painted CanvasKit dividers and surfaces.
Both widths report the same y coordinates. The last column is the new Rust
geometry and replay expectation, not a post-build observation.

| Active Vertical frame | Pen | Product baseline | R84 target |
| --- | ---: | ---: | ---: |
| Layout section starts | 345 | 345 | 345 |
| Numeric gap field top | 428 | 613 | 428 |
| First padding field top | 522 | 727 | 522 |
| Width / Height field top | 568 | 433 | 568 |
| Appearance starts | 651 | 777 | 651 |
| Fill starts | 749 | 875 | 749 |
| Layout height | 306 | 432 | 306 |

The shared Frame prefix now has one direction selector. Its advanced body
shares rectangles across paint, hit testing, popup anchoring, ordered input
Tab stops and the IME anchor. Width / Height, Fill and Hug follow the body. The
first and last alignment cells still edit their real axes, with one Undo for
the combined edit. Grid gutters take no action. Layout disclosure and opening
the padding menu do not write the document. Choosing a padding mode still
uses the existing serialization and Undo path, including the second input
row for individual sides. Distributed gap still disables numeric input
without clearing its saved value. The browser replay checks the authored
document and the real Code and PNG export paths.

The result does not match Pen universally. Its Vertical settings show two
padding values in this case. OpenPencil still chooses Single, Axis or
Individual from existing state and authored padding shape. The Frame Layout
trigger is an OpenPencil disclosure, not Pen's add/remove mode command. Mode
icons, measured button edges, and Code contents still differ. OpenPencil's Code
block is 100 CSS px vs Pen's 136 and continues to open the existing editor.
The general Inspector AccessKit group remains unchanged. The added keyboard/
IME geometry is not a screen-reader review of the individual icon buttons.
Touch, other container kinds, rectangle layout, mixed selections and the
scoped R75 horizontal Path routes are outside this visual change.

## Replay and verification

Run from the OpenPencil checkout using its project Chrome replay helper.
The scripts never build or stage a bundle. Point them at the coordinator's
already built `op-host-web-server` and matching CanvasKit package. The worker
ran Pen, managed product `observe`, and the R75 baseline `appearance-layout`
replay. Product `verify` and Rust tests are for the rebuilt integration
candidate.

```sh
out="$(mktemp -d)"
node docs/testing/r84-inspector/pen.mjs "$out/pen"
export OPENPENCIL_REPLAY_DAEMON="$PWD/target/release/op-host-web-server"
node docs/testing/r84-inspector/product.mjs "$out/r84" "$PWD/target/web-package" verify
bash scripts/cargo-local-verify.sh test --locked -p op-editor-ui --lib property_panel
OPENPENCIL_R56_DPR=2 node tools/replay-open-cap-product.mjs "$out/r75" "$PWD/target/web-package" appearance-layout
node docs/testing/r84-inspector/check-path-receipt.mjs "$out/r75/canvas.ndjson"
```

On the pre-change bundle use `observe` in place of `verify`. Both modes
measure selected layers on both sizes, run to the actual last Export row,
download the PNG, and open Code. `verify` adds disclosure, gutter,
alignment/Undo and Gap → Padding → Width focus/edit checks at real input
locations. The two product viewports have independent managed processes and
scratch directories. The archived [R75 receipt](../editor-open-path-appearance-r75/README.md)
uses 820 × 700 for its narrow comparison and remains a separate baseline.
