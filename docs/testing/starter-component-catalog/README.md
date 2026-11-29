# Editable starter component catalog

Open **File → Open bundled library** in the macOS editor. A fresh mount
lands at 40% in the wide review workspace. Select the Comment tool to
show Chat and Local Comments together. The four-diamond Components tab
lists the actual document origins. Use **File → Save As** for an editable
copy where those origins can be placed as linked instances.

- [Real macOS review workspace at 40%](native-review-40.png)
- [Real macOS Components and Local Comments at 40%](native-components-40.png)
- [Editable catalog source](../../../crates/op-host-desktop/assets/starter-library.op)

## Authored and reusable

The first explicit page, **Components**, uses an authored `#F5F5F5` canvas
background rather than a light app-theme override. The new catalog
contains 162 authored nodes, 22 reusable Frame masters, 20 Ref instances
and three variant groups. The five original origins and all 35 original
Field notes nodes stay on page one without changed IDs or coordinates.
Existing profile notes and point anchors still belong to the library, not
to a saved copy.

The seven-row table uses one reusable origin plus six linked examples,
with independent labels, owners, dates and statuses. The lavender slot
uses an editable clipped vector Path. Cards and dialogs bind nested
action refs. Surface Treatment, Alert Tone and Button Style use the real
variant descriptor and paired text descendants. These are design
specimens, not running form controls or application pagination.

## Matched review aperture

The real macOS foreground-independent capture is 1280 × 1130 logical,
DPR 2, dark chrome, English and 40%. File and Comment actions used the
product's accessibility controls in the isolated test window. Chat stayed
selected when Comments opened. A second capture selected Components
while the right dock remained open. It exposed the search field and the
real table and form origins.

| Sample | Supplied Pen reference | OpenPencil |
| --- | --- | --- |
| Canvas sample (780, 550) | RGB 245/245/245 | RGB 245/245/245 |
| Right panel sample (1020, 530) | RGB 39/39/42 | RGB 39/39/42 |
| Records table outline, x/y/w/h | 456 / 298.5 / 278.5 / 152 | 456 / 298.5 / 278.5 / 152 |
| Purple slot envelope, x/y/w/h | 459.5 / 156.5 / 271 / 112 | 459.5 / 156.5 / 271.5 / 112 |
| White stepper region, clipped at right | 886.5 / 62.5 / 103.5 / 14 | 886.5 / 64 / 103.5 / 13.5 |

These [raster measurements](raster-receipt.json) use selected color
bounds from both 2560 × 2260 images. They do not measure overall pixel
identity. The supplied raster is not distributed. The measured aperture
uses a first data-lane anchor at (456, 78.5), computed from the actual
usable band and the authored lane, not a forced camera after every paint.
At 1280 wide the emitted pan is (438.4, −339.1). The Comments dock covers
the right edge of the forms like the reference. The full form is visible
with the dock closed. Narrow windows fit only the first lane. Reopening
a parked library restores the user's camera, and Fit and panning remain
available. Pan upward for the original Field notes and catalogue title.

## Interaction and regression evidence

The fixed Cargo target built the native app. Eleven desktop tests include
a live catalogue registry and ref resolution, narrow/wide opening
camera, parked navigation, variant remapping in a Save As copy and disk
reopen, and unchanged local note isolation. Six native `bundled_` tests
passed, including read-only insertion denial and actual Comments rail
state. There were also five deterministic no-build catalogue tests.

For local verification:

```sh
python3 tools/test_starter_catalog.py -v
bash scripts/cargo-local-verify.sh test --locked -p op-host-desktop --bin openpencil-desktop bundled_
bash scripts/cargo-local-verify.sh test --locked -p op-host-native --features gl-host --lib bundled_
```

The Web replay opens a scratch copy of the same source as a normal
editable file. It uses the actual component search, pointer input and
Save menu with a disposable Chrome and daemon. No separate Web read-only
catalogue mount or cloud identity is introduced by this work.
Two runs passed on the exact optimized R245 package. The user gesture
placed a root `ref` targeting `cat-table`, with no cloned children.
An actual Save returned 200 and a fresh browser and daemon recovered
the same linked instance from disk. The source asset was not changed.
[Web receipt](web-receipt.json).

```sh
node docs/testing/starter-component-catalog/replay-web.mjs "$EVIDENCE" "$BUNDLE" "$WEB_SERVER"
```

The top-right account/command cluster, complete copy/hover and animation
comparison, Web built-in entry, and signed-in review behavior are
separate gaps. This is a first-screen and editable-component result,
not a full Pen product or panel-interaction match.
